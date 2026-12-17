//! Runs one child process in a Windows Job Object and an AppContainer with no capabilities.
//!
//! [`spawn`] creates the child suspended, already inside a new job (`PROC_THREAD_ATTRIBUTE_JOB_LIST`), in the
//! AppContainer of a [`profile::Profile`] (`PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`), inheriting exactly its
//! three pipe ends (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), with an environment of `SystemRoot` and `LOCALAPPDATA` alone and System32 as its
//! working folder, image loads only from local files that are not low-integrity, and no child process (the child
//! process policy, on top of the job's limit of one); then resumes it. The job kills the child when the [`Child`] is dropped, ends it on an unhandled
//! exception instead of showing a dialog, lets it start no other process, caps its committed memory and, optionally,
//! its user CPU time, and takes every UI right away. The AppContainer, with no capability, has no network and reads
//! only what grants all application packages (System32) or the profile (the exe, [`profile::Profile::grant_read_execute`]).
//!
//! Elsewhere than Windows every call fails with [`std::io::ErrorKind::Unsupported`].

use std::time::Duration;

#[cfg(windows)]
mod turn;
#[cfg(windows)]
#[allow(unsafe_code)]
mod win;
#[cfg(windows)]
pub use win::{Child, IoCanceller, handle_count, profile, spawn};

#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::{Child, IoCanceller, handle_count, profile, spawn};

/// The most stderr bytes a [`Child`] keeps; the rest is read and dropped, so the child never blocks on it.
pub const STDERR_CAP: usize = 64 << 10;

/// The exit code Windows gives a process the job ended for its CPU time (`STATUS_QUOTA_EXCEEDED`).
pub const CPU_LIMIT_CODE: u32 = 0xC000_0044;

/// The exit code [`Child::terminate`] gives (no NTSTATUS Windows uses).
pub const TERMINATED_CODE: u32 = 0xDEAD_0001;

/// What the Rust allocator prints before it aborts on a failed allocation: under the job's memory cap, the sign that
/// the cap was hit.
const OOM_MARKER: &[u8] = b"memory allocation of";

/// What a jailed child may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Committed memory of the process, in bytes.
    pub memory: usize,
    /// User-mode CPU time of the process; Windows checks it only every few seconds, so it is a coarse bound.
    pub cpu_time: Option<Duration>,
}

/// How a child ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// It exited by itself with this code.
    Ok(u32),
    /// The job's memory cap stopped it.
    MemoryLimit,
    /// The job's CPU-time cap stopped it.
    CpuLimit,
    /// [`Child::terminate`] stopped it.
    Terminated,
    /// It crashed (an NTSTATUS error code: an access violation, an abort, ...).
    Crash(u32),
}

/// The [`Exit`] for an exit `code`, the child's `stderr` and whether it was terminated.
pub fn classify(code: u32, stderr: &[u8], terminated: bool) -> Exit {
    if terminated {
        Exit::Terminated
    } else if code == CPU_LIMIT_CODE {
        Exit::CpuLimit
    } else if stderr.windows(OOM_MARKER.len()).any(|w| w == OOM_MARKER) {
        Exit::MemoryLimit
    } else if code >= 0xC000_0000 {
        Exit::Crash(code)
    } else {
        Exit::Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exits_are_classified() {
        assert_eq!(classify(0, b"", false), Exit::Ok(0));
        assert_eq!(classify(3, b"", false), Exit::Ok(3));
        assert_eq!(classify(CPU_LIMIT_CODE, b"", false), Exit::CpuLimit);
        assert_eq!(
            classify(0xC000_0409, b"memory allocation of 8 bytes failed\n", false),
            Exit::MemoryLimit
        );
        assert_eq!(classify(0xC000_0005, b"", false), Exit::Crash(0xC000_0005));
        assert_eq!(classify(0, b"", true), Exit::Terminated);
    }
}
