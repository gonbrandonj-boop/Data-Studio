//! Lock files that tell the processes of one Windows user about each other: whose turn it is to make or remove a
//! profile, and which profiles have a child running in them. They lie in a folder of the user's own, are opened without
//! being emptied, and a link in their place is not used. Without them everything goes on as if no one else were there.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// `FILE_FLAG_OPEN_REPARSE_POINT`: a link is opened itself, not what it points to.
const NOT_THROUGH_A_LINK: u32 = 0x0020_0000;

/// How long a lock another process holds is waited for.
const WAIT: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(50);

const RUNNING: &str =
    "a script is running in it: close the studio, or wait until the script is done, and try again";

fn open(name: &str) -> Option<File> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    if !local.is_absolute() {
        return None;
    }
    let dir = local.join("studio-jail");
    std::fs::create_dir_all(&dir).ok()?;
    if std::fs::symlink_metadata(&dir).ok()?.is_symlink() {
        return None;
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(NOT_THROUGH_A_LINK)
        .open(dir.join(name))
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

fn open_for(profile: &str) -> Option<File> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
    if !profile.chars().all(plain) {
        return None;
    }
    open(&format!("run-{profile}.lock"))
}

/// The file once `lock` has it; `None` when it cannot be had, or not within [`WAIT`].
fn wait(file: File, lock: fn(&File) -> Result<(), TryLockError>) -> Option<File> {
    let until = Instant::now() + WAIT;
    loop {
        match lock(&file) {
            Ok(()) => return Some(file),
            Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(STEP),
            Err(_) => return None,
        }
    }
}

/// Waits until no other process makes or removes a profile; the next may once the file is dropped.
pub fn take() -> Option<File> {
    wait(open("profiles.lock")?, File::try_lock)
}

/// Says that a child runs in `profile`, until the file is dropped. Waits while the profile is being removed.
pub fn running(profile: &str) -> Option<File> {
    wait(open_for(profile)?, File::try_lock_shared)
}

/// Keeps children from starting in `profile` until the file is dropped; an error while one runs in it.
pub fn idle(profile: &str) -> io::Result<Option<File>> {
    let Some(file) = open_for(profile) else {
        return Ok(None);
    };
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(io::ErrorKind::ResourceBusy, RUNNING)),
        Err(TryLockError::Error(_)) => Ok(None),
    }
}
