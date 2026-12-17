//! The jail, proven on itself: this test binary is also the child it spawns (its first argument picks a probe), so
//! the probes run exactly as a jailed script host would. Tests that need an AppContainer profile skip, saying why,
//! when Windows refuses to create one.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use studio_jail::{Exit, Limits, profile};

const PROFILE: &str = "StudioJail.Tests";
/// A probe's exit code when the jail blocked what it tried.
const BLOCKED: i32 = 0;
/// ... and when it was allowed.
const ALLOWED: i32 = 1;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(code) = probe(&args) {
        std::process::exit(code);
    }
    tests();
}

/// The child side: `None` when this run is the test runner.
fn probe(args: &[String]) -> Option<i32> {
    let arg = |i: usize| args.get(i).map(String::as_str).unwrap_or("");
    Some(match arg(1) {
        "--echo" => {
            let mut data = Vec::new();
            std::io::stdin().read_to_end(&mut data).unwrap();
            std::io::stdout().write_all(&data).unwrap();
            0
        }
        "--alloc" => {
            let mib: usize = arg(2).parse().unwrap();
            let v = vec![1u8; mib << 20];
            i32::from(v.iter().step_by(4096).all(|&b| b == 1))
        }
        "--spawn" => verdict(
            std::process::Command::new("cmd.exe")
                .args(["/c", "exit 0"])
                .status()
                .is_ok(),
        ),
        "--read" => verdict(std::fs::read(arg(2)).is_ok()),
        "--connect" => verdict(
            std::net::TcpStream::connect_timeout(
                &format!("127.0.0.1:{}", arg(2)).parse().unwrap(),
                Duration::from_secs(2),
            )
            .is_ok(),
        ),
        // Not jailed: makes (or finds) profile `arg(2)` and lets it run file `arg(3)`, as each app process does at start.
        "--ensure" => {
            match profile::ensure(arg(2)).and_then(|p| p.grant_read_execute(arg(3).as_ref())) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("{e}");
                    3
                }
            }
        }
        "--sleep" => {
            std::thread::sleep(Duration::from_secs(600));
            0
        }
        _ => return None,
    })
}

fn verdict(allowed: bool) -> i32 {
    if allowed { ALLOWED } else { BLOCKED }
}

const LIMITS: Limits = Limits {
    memory: 64 << 20,
    cpu_time: None,
};

struct Jail {
    exe: PathBuf,
    profile: profile::Profile,
}

impl Jail {
    fn spawn(&self, args: &[&str]) -> studio_jail::Child {
        studio_jail::spawn(&self.exe, args, &LIMITS, &self.profile).unwrap()
    }

    /// Runs a probe to its end (stdin closed at once); how it ended.
    fn run(&self, args: &[&str]) -> Exit {
        let mut child = self.spawn(args);
        drop(child.stdin.take());
        child.exit(Some(Duration::from_secs(20))).unwrap().unwrap()
    }
}

fn tests() {
    let exe = std::env::current_exe().unwrap();
    let profile = match profile::ensure(PROFILE) {
        Ok(p) => p,
        Err(e) => {
            println!("SKIPPED: Windows refused to create the AppContainer profile {PROFILE}: {e}");
            return;
        }
    };
    if let Err(e) = profile.grant_read_execute(&exe) {
        println!("SKIPPED: could not let the AppContainer run this test exe: {e}");
        return;
    }
    let jail = Jail { exe, profile };
    let mut failed = 0;
    type Test = (&'static str, fn(&Jail));
    let tests: [Test; 13] = [
        (
            "granting twice is harmless and the granted copy runs",
            grant_once,
        ),
        ("echo round trip", echo_round_trip),
        ("the memory limit kills the child", memory_limit),
        ("no child process", no_child_process),
        ("no file under the user profile", no_user_file),
        ("no TCP connection", no_tcp),
        ("terminate", terminate),
        ("no handle leaks across 200 spawns", no_handle_leaks),
        ("eight processes make one profile at once", parallel_ensure),
        ("a profile Windows left half made is made again", half_made),
        (
            "a profile is not removed or repaired while a child runs in it",
            in_use,
        ),
        ("a lock held for ever is not waited for for ever", held_lock),
        ("a link in the lock's place is not used", linked_lock),
    ];
    for (name, test) in tests {
        let start = Instant::now();
        match std::panic::catch_unwind(|| test(&jail)) {
            Ok(()) => println!("test {name} ... ok ({:?})", start.elapsed()),
            Err(_) => {
                println!("test {name} ... FAILED");
                failed += 1;
            }
        }
    }
    println!("{} passed; {failed} failed", tests.len() - failed);
    if failed > 0 {
        std::process::exit(101);
    }
}

fn echo_round_trip(jail: &Jail) {
    let mut child = jail.spawn(&["--echo"]);
    let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(&data).map(|()| data));
    let mut back = Vec::new();
    stdout.read_to_end(&mut back).unwrap();
    let data = writer.join().unwrap().unwrap();
    assert!(back == data, "the echo differs");
    assert_eq!(
        child.exit(Some(Duration::from_secs(10))).unwrap(),
        Some(Exit::Ok(0))
    );
}

fn memory_limit(jail: &Jail) {
    let exit = jail.run(&["--alloc", "256"]);
    assert_eq!(exit, Exit::MemoryLimit, "{exit:?}");
    // Under the cap the same probe works.
    assert_eq!(jail.run(&["--alloc", "8"]), Exit::Ok(1));
}

fn no_child_process(jail: &Jail) {
    assert_eq!(jail.run(&["--spawn"]), Exit::Ok(BLOCKED as u32));
}

fn no_user_file(jail: &Jail) {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").expect("USERPROFILE"));
    let dir = std::env::temp_dir();
    assert!(
        dir.starts_with(&home),
        "the temp folder should lie under the user profile"
    );
    let file = dir.join(format!("studio-jail-secret-{}.txt", std::process::id()));
    std::fs::write(&file, b"secret").unwrap();
    // The parent reads it; the jailed child may not.
    assert!(std::fs::read(&file).is_ok());
    let exit = jail.run(&["--read", file.to_str().unwrap()]);
    let _ = std::fs::remove_file(&file);
    assert_eq!(exit, Exit::Ok(BLOCKED as u32));
}

fn no_tcp(jail: &Jail) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    // The parent connects; the jailed child may not.
    assert!(
        std::net::TcpStream::connect(("127.0.0.1", listener.local_addr().unwrap().port())).is_ok()
    );
    assert_eq!(jail.run(&["--connect", &port]), Exit::Ok(BLOCKED as u32));
}

fn terminate(jail: &Jail) {
    let child = jail.spawn(&["--sleep"]);
    assert_eq!(child.wait(Some(Duration::from_millis(100))).unwrap(), None);
    child.terminate().unwrap();
    assert_eq!(
        child.exit(Some(Duration::from_secs(5))).unwrap(),
        Some(Exit::Terminated)
    );
}

fn no_handle_leaks(jail: &Jail) {
    // One spawn first, so lazily made handles (the pipe namespace, the thread pool) are counted in the base.
    jail.run(&["--echo"]);
    let before = studio_jail::handle_count().unwrap();
    for _ in 0..200 {
        jail.run(&["--echo"]);
    }
    // Dropped children's stderr threads may still be ending.
    std::thread::sleep(Duration::from_millis(200));
    let after = studio_jail::handle_count().unwrap();
    assert!(
        after <= before + 8,
        "handles: {before} before, {after} after"
    );
    println!("  handles: {before} before, {after} after 200 spawns");
}

fn grant_once(jail: &Jail) {
    let copy = jail
        .exe
        .with_file_name(format!("jail-copy-{}.exe", std::process::id()));
    std::fs::copy(&jail.exe, &copy).unwrap();
    let first = jail.profile.grant_read_execute(&copy);
    let again = jail.profile.grant_read_execute(&copy);
    let started = studio_jail::spawn(&copy, &["--echo"], &LIMITS, &jail.profile).map(|mut c| {
        drop(c.stdin.take());
        c.exit(Some(Duration::from_secs(10))).unwrap()
    });
    let _ = std::fs::remove_file(&copy);
    first.unwrap();
    again.unwrap();
    assert_eq!(started.unwrap(), Some(Exit::Ok(0)));
}

/// Eight processes at once make a profile that is not there yet and grant it one file, as parallel app or CLI starts
/// do; every one must succeed (each round starts with the profile removed).
fn parallel_ensure(jail: &Jail) {
    const RACE: &str = "StudioJail.Tests.Race";
    let dir = tempfile_dir();
    let file = dir.join("granted.bin");
    std::fs::write(&file, b"x").unwrap();
    for round in 0..6 {
        profile::remove(RACE).unwrap();
        let children: Vec<_> = (0..8)
            .map(|_| {
                std::process::Command::new(&jail.exe)
                    .args(["--ensure", RACE, file.to_str().unwrap()])
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .unwrap()
            })
            .collect();
        for child in children {
            let out = child.wait_with_output().unwrap();
            assert!(
                out.status.success(),
                "round {round}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    profile::remove(RACE).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Gives the profile's registry key rights for the AppContainer alone, as a lost race leaves it: Windows then refuses to
/// make the profile, however often it is asked.
fn shut(profile: &str) {
    let script = format!(
        r"$a = New-Object System.Security.AccessControl.RegistrySecurity
$a.SetSecurityDescriptorSddlForm('D:P(A;OICI;KA;;;AC)')
$path = 'Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Storage\{profile}'
$user = [Microsoft.Win32.Registry]::CurrentUser
$user.DeleteSubKeyTree($path, $false)
[void]$user.CreateSubKey($path, 'ReadWriteSubTree', $a)"
    );
    let made = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .unwrap();
    assert!(made.success());
}

fn half_made(_: &Jail) {
    const HALF: &str = "StudioJail.Tests.HalfMade";
    profile::remove(HALF).unwrap();
    shut(HALF);
    let ensured = profile::ensure(HALF);
    let removed = profile::remove(HALF);
    ensured.unwrap();
    removed.unwrap();
}

fn in_use(jail: &Jail) {
    const USED: &str = "StudioJail.Tests.InUse";
    profile::remove(USED).unwrap();
    let used = Jail {
        exe: jail.exe.clone(),
        profile: profile::ensure(USED).unwrap(),
    };
    used.profile.grant_read_execute(&used.exe).unwrap();
    let host = used.spawn(&["--sleep"]);
    let removed = profile::remove(USED);
    shut(USED);
    let repaired = profile::ensure(USED);
    let alive = host.wait(Some(Duration::from_millis(100)));
    drop(host);
    // With the child gone both work again.
    let ensured = profile::ensure(USED);
    let removed_after = profile::remove(USED);
    for refused in [removed, repaired.map(|_| ())] {
        let e = refused.unwrap_err().to_string();
        assert!(e.contains("a script is running in it"), "{e}");
    }
    assert_eq!(alive.unwrap(), None, "the child went on");
    ensured.unwrap();
    removed_after.unwrap();
}

/// Runs `--ensure` in another process whose own folder is `local`.
fn ensure_with(jail: &Jail, name: &str, local: &std::path::Path) -> Duration {
    let file = local.join("granted.bin");
    std::fs::write(&file, b"x").unwrap();
    let start = Instant::now();
    let out = std::process::Command::new(&jail.exe)
        .args(["--ensure", name, file.to_str().unwrap()])
        .env("LOCALAPPDATA", local)
        .output()
        .unwrap();
    let took = start.elapsed();
    profile::remove(name).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    took
}

fn held_lock(jail: &Jail) {
    let dir = tempfile_dir();
    std::fs::create_dir(dir.join("studio-jail")).unwrap();
    let path = dir.join("studio-jail").join("profiles.lock");
    std::fs::write(&path, b"kept").unwrap();
    let lock = std::fs::File::open(&path).unwrap();
    lock.lock().unwrap();
    let took = ensure_with(jail, "StudioJail.Tests.Held", &dir);
    drop(lock);
    let held = std::fs::read(&path).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(
        took >= Duration::from_secs(4) && took < Duration::from_secs(20),
        "{took:?}"
    );
    assert_eq!(held, b"kept", "the file is never emptied");
}

fn linked_lock(jail: &Jail) {
    let dir = tempfile_dir();
    let elsewhere = dir.join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let linked = std::process::Command::new("cmd.exe")
        .args(["/c", "mklink", "/J"])
        .args([dir.join("studio-jail"), elsewhere.clone()])
        .output()
        .unwrap();
    assert!(linked.status.success());
    ensure_with(jail, "StudioJail.Tests.Linked", &dir);
    let made = std::fs::read_dir(&elsewhere).unwrap().count();
    std::fs::remove_dir(dir.join("studio-jail")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(made, 0, "nothing is made behind a link");
}

/// A new empty folder under the temp folder.
fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("studio-jail-race-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
