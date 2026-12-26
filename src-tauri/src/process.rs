//! The only place the studio starts a process: [`spawn_piped`] starts the game view's tool with its stdin and stdout
//! piped to the studio and its stderr in the studio's log, and [`show_folder`] opens a folder in Windows' file window.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// `CREATE_NO_WINDOW`: a console child opens no window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
pub(crate) fn no_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn no_window(_command: &mut Command) {}

/// Appends `raw` to the command line as written.
#[cfg(windows)]
fn raw_arg(command: &mut Command, raw: &str) {
    use std::os::windows::process::CommandExt as _;
    command.raw_arg(raw);
}

#[cfg(not(windows))]
fn raw_arg(command: &mut Command, raw: &str) {
    command.arg(raw);
}

/// Kills process `pid` and every process it started: each process of [`crate::procs::kill_order`] (descendants that
/// started after their parent, leaves first, the shared build servers spared) through
/// [`crate::procs::SysProcs::kill_tree`], which holds every listed pid until the last kill and skips one that no
/// longer names the listed process; else, when the table does not hold `pid`, `taskkill /PID <pid> /T /F`
/// (`System32\taskkill.exe`, no window). Call it only while the handle of the process `pid` names is held, so the pid cannot have been handed to another process.
pub fn kill_tree(pid: u32) {
    let Some(report) = crate::procs::SysProcs.kill_tree(pid) else {
        taskkill_tree(pid);
        return;
    };
    if !report.changed.is_empty() {
        tracing::warn!(
            "process tree {pid}: {:?} left alone: the pid now names another process",
            report.changed
        );
    }
    if report.missed.is_empty() {
        tracing::info!(
            "killed process tree {pid} ({} killed, {} had ended)",
            report.killed.len(),
            report.gone.len()
        );
    } else {
        tracing::warn!("process tree {pid}: no kill sent to {:?}", report.missed);
    }
}

/// A child [`spawn_piped`] started. Its pid is in `AppState.children` under its own job id while this is held;
/// dropping it kills the tree if it still runs (under the `children` lock, as [`AppState::cancel_job`] does), forgets
/// the pid, then lets go of the process's handle.
pub struct PipedChild {
    /// The process, with its stdin and stdout piped (take them; the child itself stays here).
    pub child: Child,
    job: u64,
    children: Arc<Mutex<HashMap<u64, u32>>>,
}

/// How long a killed child is waited for before its handle is let go.
const KILLED_WAIT: Duration = Duration::from_secs(2);

impl PipedChild {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
}

impl Drop for PipedChild {
    fn drop(&mut self) {
        let pid = self.child.id();
        let mut children = self.children.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(self.child.try_wait(), Ok(None)) {
            kill_tree(pid);
            let _ = self.child.kill();
            let until = Instant::now() + KILLED_WAIT;
            while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        children.remove(&self.job);
    }
}

/// Starts `exe args` with no window, stdin and stdout piped, stderr read into the studio's log line by line, and
/// `env` added to the studio's environment (tests give their fake tool its part here, never through `set_var`).
pub fn spawn_piped(
    state: &AppState,
    exe: &Path,
    args: &[OsString],
    env: &[(&str, &str)],
) -> CommandResult<PipedChild> {
    let mut command = Command::new(exe);
    command
        .args(args)
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| CommandError::new("io", format!("{} does not start: {e}", exe.display())))?;
    let pid = child.id();
    let job = state.next_id();
    state.children().insert(job, pid);
    tracing::info!("{} started (pid {pid})", exe.display());
    if let Some(pipe) = child.stderr.take() {
        let name = exe
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(pipe);
            let mut line = Vec::new();
            while reader
                .read_until(b'\n', &mut line)
                .is_ok_and(|read| read > 0)
            {
                let text = String::from_utf8_lossy(&line);
                tracing::info!("{name} {pid}: {}", text.trim_end());
                line.clear();
            }
        });
    }
    Ok(PipedChild {
        child,
        job,
        children: state.children.clone(),
    })
}

fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

/// `dir` as Explorer takes a folder and nothing else: in quotes, with a backslash at its end.
fn folder_argument(dir: &Path) -> String {
    let path = dir.display().to_string().replace('/', "\\");
    format!("\"{}\\\"", path.trim_end_matches('\\'))
}

/// Opens the existing folder `dir` in Windows' file window. A path that is no folder is refused: Explorer would run it.
pub(crate) fn show_folder(dir: &Path) -> CommandResult<()> {
    if !dir.is_dir() {
        return Err(CommandError::not_found(dir.display().to_string()));
    }
    let mut explorer = if cfg!(windows) {
        let mut explorer = Command::new(windows_dir().join("explorer.exe"));
        raw_arg(&mut explorer, &folder_argument(dir));
        explorer
    } else {
        let mut opener = Command::new("xdg-open");
        opener.arg(dir);
        opener
    };
    explorer
        .spawn()
        .map(drop)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", dir.display())))
}

/// `taskkill /PID <pid> /T /F`. Its exit code 128 is "no such process": the process ended by itself, and as the caller
/// holds its handle ([`kill_tree`]) the pid named no other.
fn taskkill_tree(pid: u32) {
    let taskkill = windows_dir().join("System32").join("taskkill.exe");
    let mut command = Command::new(&taskkill);
    command
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_window(&mut command);
    match command.status() {
        Ok(status) if status.success() => tracing::info!("killed process tree {pid}"),
        Ok(status) if status.code() == Some(128) => {
            tracing::info!("process {pid} had ended; taskkill found nothing to kill")
        }
        Ok(status) => tracing::warn!("taskkill /PID {pid} /T /F: {status}"),
        Err(e) => tracing::warn!("{} does not start: {e}", taskkill.display()),
    }
}
