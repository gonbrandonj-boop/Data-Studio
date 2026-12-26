//! The process table, read through `sysinfo` (a safe API; the crate forbids `unsafe`) behind [`ProcSource`], so the
//! Test route's busy checks can be tested on a fixed table; the runner's kills are tested the same way through
//! [`kill_checked`].
//!
//! - [`ProcInfo`]: name, command line, folder, exe, parent and start time; any of them may be unreadable for a process
//!   of another user (`None`).
//! - [`kill_order`]: the descendants of a root that started after their parent (a parent pid handed to a newer process
//!   is not followed), leaves first, sparing the shared build servers [`SPARED`].
//! - [`SysProcs::kill_tree`]: kills that order from one listing kept alive until the last kill, so no listed pid can be
//!   handed to another process meanwhile, and checks each pid again just before its kill ([`still_same`],
//!   [`kill_checked`]).

/// One process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub pid: u32,
    pub parent: Option<u32>,
    /// The image name, e.g. `cmake.exe`.
    pub name: String,
    /// The command line, `None` when it cannot be read.
    pub cmd: Option<Vec<String>>,
    /// The working folder, `None` when it cannot be read.
    pub cwd: Option<std::path::PathBuf>,
    pub exe: Option<std::path::PathBuf>,
    /// Seconds since the Unix epoch.
    pub start_s: u64,
}

/// Shared servers a kill never takes down: other builds use them. And the console host, which ends by itself
/// with the last process on its console: each kill starts a `taskkill`, which takes about a second.
pub const SPARED: [&str; 4] = ["sccache.exe", "mspdbsrv.exe", "vctip.exe", "conhost.exe"];

/// The order to kill `root`'s tree in: every descendant that started no earlier than its parent, deepest first, then
/// `root`; processes named in [`SPARED`] (and what they started) are left alone. A `root` missing from `procs` gives an
/// empty list.
pub fn kill_order(procs: &[ProcInfo], root: u32) -> Vec<u32> {
    let Some(top) = procs.iter().find(|p| p.pid == root) else {
        return Vec::new();
    };
    let spared = |p: &ProcInfo| SPARED.iter().any(|s| p.name.eq_ignore_ascii_case(s));
    // Breadth-first from the root, so a later entry is never an ancestor of an earlier one.
    let mut found: Vec<&ProcInfo> = vec![top];
    let mut i = 0;
    while i < found.len() {
        let parent = found[i];
        let children: Vec<&ProcInfo> = procs
            .iter()
            .filter(|c| {
                c.parent == Some(parent.pid)
                    && c.pid != parent.pid
                    && c.start_s >= parent.start_s
                    && !spared(c)
                    && !found.iter().any(|f| f.pid == c.pid)
            })
            .collect();
        found.extend(children);
        i += 1;
    }
    found.iter().rev().map(|p| p.pid).collect()
}

/// Whether `now`, a fresh look at a listed pid just before its kill, still shows the `listed` process: the same name,
/// parent and start time. A process that ended can have its pid handed to a new one (a `cl.exe` of another
/// build, say), which must not be killed. A start time of 0 (sysinfo could not open the process) proves nothing, so it
/// never matches.
pub fn still_same(listed: &ProcInfo, now: &ProcInfo) -> bool {
    listed.start_s != 0
        && now.pid == listed.pid
        && now.start_s == listed.start_s
        && now.parent == listed.parent
        && now.name == listed.name
}

/// What a tree kill did with each process of its [`kill_order`], by pid.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct KillReport {
    /// The kill was sent.
    pub killed: Vec<u32>,
    /// Still the listed process, but the kill was not sent (refused, or it was ending anyway).
    pub missed: Vec<u32>,
    /// Ended before its turn: no process holds the pid any more.
    pub gone: Vec<u32>,
    /// Left alone: the pid now names another process ([`still_same`] is false).
    pub changed: Vec<u32>,
}

/// Kills `root`'s tree from one listing `procs`: each process of [`kill_order`]`(procs, root)`, leaves first, but only
/// when `now(pid)`, a fresh look at that pid, shows [`still_same`]. `kill(pid, &held)` then sends the kill, given what
/// `now` returned beside the process (for the real table, the `System` whose handle keeps the pid from being handed
/// to another process until the kill is sent). `None` when `procs` does not hold `root`.
pub fn kill_checked<H>(
    procs: &[ProcInfo],
    root: u32,
    mut now: impl FnMut(u32) -> Option<(ProcInfo, H)>,
    mut kill: impl FnMut(u32, &H) -> bool,
) -> Option<KillReport> {
    let order = kill_order(procs, root);
    if order.is_empty() {
        return None;
    }
    let mut report = KillReport::default();
    for pid in order {
        // kill_order names only listed pids.
        let Some(listed) = procs.iter().find(|p| p.pid == pid) else {
            continue;
        };
        match now(pid) {
            None => report.gone.push(pid),
            Some((seen, _)) if !still_same(listed, &seen) => report.changed.push(pid),
            Some((_, held)) if kill(pid, &held) => report.killed.push(pid),
            Some(_) => report.missed.push(pid),
        }
    }
    Some(report)
}

/// One `sysinfo` process as a [`ProcInfo`]; what the refresh did not read is `None` (an empty command line too).
fn info(pid: sysinfo::Pid, p: &sysinfo::Process) -> ProcInfo {
    let cmd: Vec<String> = p
        .cmd()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    ProcInfo {
        pid: pid.as_u32(),
        parent: p.parent().map(|pp| pp.as_u32()),
        name: p.name().to_string_lossy().into_owned(),
        cmd: (!cmd.is_empty()).then_some(cmd),
        cwd: p.cwd().map(std::path::Path::to_path_buf),
        exe: p.exe().map(std::path::Path::to_path_buf),
        start_s: p.start_time(),
    }
}

/// The real table, through `sysinfo`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SysProcs;

impl SysProcs {
    /// Kills `root`'s tree ([`kill_checked`]) so that no pid handed to a new process mid-kill is killed. One listing
    /// that reads only pid, parent, name and start time (the quickest) is kept alive until the last kill: sysinfo holds
    /// a handle to each listed process it could open, and Windows does not hand a pid on while a handle to its process
    /// is open. Just before its kill each pid is listed again on its own, by a second `System` (refreshing the first
    /// would keep its old name and start time), and the kill (`taskkill /PID <pid> /F`) is sent through that second
    /// listing, whose handle holds the pid it has just checked. `None` when the table does not hold `root`.
    pub fn kill_tree(&self, root: u32) -> Option<KillReport> {
        use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
        let mut listing = System::new().ok()?;
        listing.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let procs: Vec<ProcInfo> = listing
            .processes()
            .iter()
            .map(|(pid, p)| info(*pid, p))
            .collect();
        let report = kill_checked(
            &procs,
            root,
            |pid| {
                let target = Pid::from_u32(pid);
                let mut now = System::new().ok()?;
                now.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[target]),
                    true,
                    ProcessRefreshKind::nothing(),
                );
                let seen = info(target, now.process(target)?);
                Some((seen, now))
            },
            |pid, now| {
                now.process(Pid::from_u32(pid))
                    .is_some_and(sysinfo::Process::kill)
            },
        );
        // Only now are the listed pids free to be handed on.
        drop(listing);
        report
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: Option<u32>, name: &str, start_s: u64) -> ProcInfo {
        ProcInfo {
            pid,
            parent,
            name: name.into(),
            cmd: None,
            cwd: None,
            exe: None,
            start_s,
        }
    }

    #[test]
    fn kill_order_spares_shared_servers() {
        let procs = [
            p(10, Some(1), "cmake.exe", 100),
            p(11, Some(10), "ninja.exe", 101),
            p(12, Some(11), "cl.exe", 102),
            p(13, Some(12), "link.exe", 103),
            p(14, Some(12), "sccache.exe", 104),
            p(15, Some(13), "mspdbsrv.exe", 105),
            p(16, Some(11), "vctip.exe", 106),
            p(18, Some(10), "conhost.exe", 100),
            // Its recorded parent (10) is newer than it: the pid was handed on, so it is not 10's child.
            p(17, Some(10), "explorer.exe", 50),
        ];
        assert_eq!(kill_order(&procs, 10), vec![13, 12, 11, 10]);
    }

    #[test]
    fn a_missing_root_kills_nothing() {
        assert!(kill_order(&[p(10, None, "cmake.exe", 1)], 99).is_empty());
    }

    #[test]
    fn a_pid_handed_to_another_process_is_not_the_listed_one() {
        let listed = p(12, Some(11), "cl.exe", 102);
        assert!(still_same(&listed, &listed.clone()));
        assert!(
            !still_same(&listed, &p(12, Some(11), "cl.exe", 103)),
            "a later start"
        );
        assert!(
            !still_same(&listed, &p(12, Some(11), "ninja.exe", 102)),
            "another name"
        );
        assert!(
            !still_same(&listed, &p(12, Some(40), "cl.exe", 102)),
            "another parent"
        );
        let unread = p(12, Some(11), "cl.exe", 0);
        assert!(
            !still_same(&unread, &unread.clone()),
            "an unreadable start time proves nothing"
        );
    }

    #[test]
    fn a_tree_kill_leaves_alone_a_pid_that_changed_hands() {
        let procs = [
            p(10, Some(1), "cmake.exe", 100),
            p(11, Some(10), "ninja.exe", 101),
            p(12, Some(11), "cl.exe", 102),
            p(13, Some(11), "link.exe", 102),
            p(14, Some(11), "rc.exe", 103),
        ];
        // At kill time 12 names another build's cl.exe (a later start), 13 another image, and 14 has ended.
        let now = |pid: u32| match pid {
            12 => Some((p(12, Some(11), "cl.exe", 109), ())),
            13 => Some((p(13, Some(11), "ninja.exe", 102), ())),
            14 => None,
            _ => procs
                .iter()
                .find(|q| q.pid == pid)
                .cloned()
                .map(|q| (q, ())),
        };
        let mut sent = Vec::new();
        let report = kill_checked(&procs, 10, now, |pid, _| {
            sent.push(pid);
            pid != 11
        })
        .unwrap();
        assert_eq!(sent, vec![11, 10]);
        assert_eq!(
            report,
            KillReport {
                killed: vec![10],
                missed: vec![11],
                gone: vec![14],
                changed: vec![13, 12],
            }
        );
        assert!(kill_checked(&procs, 99, now, |_, _| true).is_none());
    }

    /// The names alone, as `kill_tree` lists them: `list` also reads every command line, which takes seconds on a PC
    /// with many processes.
    fn names() -> Vec<ProcInfo> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut system = System::new().unwrap();
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let procs = system.processes().iter();
        procs.map(|(pid, p)| info(*pid, p)).collect()
    }

    #[test]
    fn the_real_tree_kill_takes_cmd_and_its_ping() {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let cmd = std::path::PathBuf::from(
            std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()),
        )
        .join("System32")
        .join("cmd.exe");
        // On Linux a shell and its sleep: the shell stays, as another command follows.
        let (shell, args, inner) = match cfg!(windows) {
            true => (cmd, ["/c", "ping -n 30 127.0.0.1"], "ping.exe"),
            false => ("sh".into(), ["-c", "sleep 30; true"], "sleep"),
        };
        let mut child = Command::new(shell)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let root = child.id();
        let deadline = Instant::now() + Duration::from_secs(10);
        let ping = loop {
            let found = names()
                .into_iter()
                .find(|q| q.parent == Some(root) && q.name.eq_ignore_ascii_case(inner));
            if let Some(found) = found {
                break found;
            }
            assert!(Instant::now() < deadline, "ping never started");
            std::thread::sleep(Duration::from_millis(100));
        };
        let report = SysProcs.kill_tree(root).unwrap();
        assert!(report.changed.is_empty(), "{report:?}");
        assert!(report.killed.contains(&ping.pid), "{report:?}");
        // cmd may end by itself once its ping is gone, before its own turn.
        assert!(
            [&report.killed, &report.missed, &report.gone]
                .iter()
                .any(|l| l.contains(&root)),
            "{report:?}"
        );
        child.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while names().iter().any(|q| still_same(&ping, q)) {
            assert!(Instant::now() < deadline, "ping still runs");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
