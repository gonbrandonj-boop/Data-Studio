//! The Win32 side: every `unsafe` of the workspace that is not in a dependency lives in this module. Each block
//! calls one documented Win32 function with pointers to locals or to buffers owned by a guard that outlives the call;
//! every handle, SID and attribute list is owned by an RAII guard and released on every path.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read};
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::SECURITY_CAPABILITIES;
use windows_sys::Win32::System::IO::CancelSynchronousIo;
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
    JOB_OBJECT_LIMIT_PROCESS_TIME, JOBOBJECT_BASIC_UI_RESTRICTIONS,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::SystemServices::JOB_OBJECT_UILIMIT_ALL;
use windows_sys::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
    GetCurrentThread, GetExitCodeProcess, GetProcessHandleCount, INFINITE,
    InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows_sys::Win32::System::WindowsProgramming::PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;

use crate::{Exit, Limits, STDERR_CAP, TERMINATED_CODE, classify, turn};

/// `Ok` when a `BOOL` result is nonzero, else the thread's last error.
fn ok(result: i32) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// `text` as UTF-16 with a terminating NUL; an interior NUL is refused.
fn wide(text: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = text.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a NUL inside a path or argument",
        ));
    }
    w.push(0);
    Ok(w)
}

/// Sets the job's limits: kill on close, die on an unhandled exception, one process, the memory cap and, if given,
/// the user CPU time.
fn set_limits(job: &OwnedHandle, limits: &Limits) -> io::Result<()> {
    let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let basic = &mut info.BasicLimitInformation;
    basic.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    basic.ActiveProcessLimit = 1;
    if let Some(cpu) = limits.cpu_time {
        basic.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_TIME;
        // In 100 ns units.
        basic.PerProcessUserTimeLimit = i64::try_from(cpu.as_nanos() / 100).unwrap_or(i64::MAX);
    }
    info.ProcessMemoryLimit = limits.memory;
    // SAFETY: `job` is a live job handle; the buffer is the struct this information class names, with its exact size,
    // and outlives the call.
    ok(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of_val(&info) as u32,
        )
    })
}

fn new_job(limits: &Limits) -> io::Result<OwnedHandle> {
    // SAFETY: null attributes and a null name ask for an unnamed job with the default security.
    let raw = unsafe { CreateJobObjectW(null(), null()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a fresh, valid handle that nothing else owns.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    set_limits(&job, limits)?;
    let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: JOB_OBJECT_UILIMIT_ALL,
    };
    // SAFETY: as in `set_limits`, for the UI-restrictions class and its struct.
    ok(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectBasicUIRestrictions,
            (&raw const ui).cast(),
            size_of_val(&ui) as u32,
        )
    })?;
    Ok(job)
}

fn inheritable(handle: &OwnedHandle) -> io::Result<()> {
    // SAFETY: `handle` is live; only its inherit flag changes.
    ok(unsafe {
        SetHandleInformation(
            handle.as_raw_handle(),
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    })
}

/// A process/thread attribute list. The values it points at are borrowed for `'a`, so they outlive it.
struct AttrList<'a> {
    /// `usize`s for the alignment Windows expects.
    buf: Vec<usize>,
    _values: PhantomData<&'a ()>,
}

impl<'a> AttrList<'a> {
    fn new(count: u32) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: a null list with a size pointer only asks for the size; the call "fails" with
        // ERROR_INSUFFICIENT_BUFFER by design.
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut list = AttrList {
            buf: vec![0; size.div_ceil(size_of::<usize>())],
            _values: PhantomData,
        };
        // SAFETY: the buffer is at least `size` bytes, aligned, and owned by `list`, which deletes the list on drop.
        let r = unsafe { InitializeProcThreadAttributeList(list.ptr(), count, 0, &mut size) };
        if r == 0 {
            // Not initialised: nothing to delete.
            list.buf = Vec::new();
            return Err(io::Error::last_os_error());
        }
        Ok(list)
    }

    fn ptr(&mut self) -> *mut core::ffi::c_void {
        self.buf.as_mut_ptr().cast()
    }

    fn set<T: ?Sized>(&mut self, attribute: u32, value: &'a T) -> io::Result<()> {
        // SAFETY: the list was initialised in `new`; `value` stays borrowed (so alive and unmoved) for the list's
        // whole life, and the size passed is its exact size.
        ok(unsafe {
            UpdateProcThreadAttribute(
                self.ptr(),
                0,
                attribute as usize,
                (value as *const T).cast(),
                size_of_val(value),
                null_mut(),
                null(),
            )
        })
    }
}

impl Drop for AttrList<'_> {
    fn drop(&mut self) {
        if !self.buf.is_empty() {
            // SAFETY: the list was initialised in `new` and is deleted once, here.
            unsafe { DeleteProcThreadAttributeList(self.ptr()) };
        }
    }
}

/// `"exe" arg ...`, each argument quoted; an argument with a quote is refused (none of ours has one).
fn command_line(exe: &Path, args: &[&str]) -> io::Result<Vec<u16>> {
    let mut line = format!("\"{}\"", exe.display());
    for arg in args {
        if arg.contains('"') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a quote in an argument",
            ));
        }
        line.push_str(&format!(" \"{arg}\""));
    }
    wide(OsStr::new(&line))
}

/// The child's environment: `SystemRoot` (Windows' own DLLs want it) and `LOCALAPPDATA` (creating an AppContainer
/// process fails without it, `ERROR_ENVVAR_NOT_FOUND`; Windows only needs it to be set, so it is a fixed path that
/// names no user), nothing else.
fn environment() -> Vec<u16> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut block = Vec::new();
    for (name, value) in [
        ("SystemRoot", root.clone()),
        ("LOCALAPPDATA", LOCALAPPDATA.into()),
    ] {
        block.extend(OsStr::new(name).encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide().filter(|&c| c != 0));
        block.push(0);
    }
    block.push(0);
    block
}

/// What the child's `LOCALAPPDATA` says: a path of no one's, which it cannot read anyway.
const LOCALAPPDATA: &str = r"C:\ProgramData\StudioJail";

/// Image loads only from local, non-low-integrity files (`PROCESS_CREATION_MITIGATION_POLICY_IMAGE_LOAD_NO_REMOTE_ALWAYS_ON`
/// and `..._NO_LOW_LABEL_ALWAYS_ON`, winnt.h; windows-sys has no constants for them).
const MITIGATIONS: u64 = (1 << 52) | (1 << 56);

/// Spawns one at a time: the child's pipe ends are inheritable only inside this lock, so a second `spawn` on another
/// thread never hands them to its child. (A `std::process::Command` elsewhere in the process does not take it.)
static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// System32, which every AppContainer may read; the exe's folder when `SystemRoot` is unset.
fn working_folder(exe: &Path) -> io::Result<Vec<u16>> {
    match std::env::var_os("SystemRoot") {
        Some(root) => wide(Path::new(&root).join("System32").as_os_str()),
        None => wide(exe.parent().unwrap_or(exe).as_os_str()),
    }
}

/// Starts `exe args` jailed: in a new job with `limits`, in `profile`'s AppContainer, with only its three pipe ends.
pub fn spawn(
    exe: &Path,
    args: &[&str],
    limits: &Limits,
    profile: &profile::Profile,
) -> io::Result<Child> {
    let running = turn::running(profile.name());
    let job = new_job(limits)?;
    let (in_r, in_w) = io::pipe()?;
    let (out_r, out_w) = io::pipe()?;
    let (err_r, err_w) = io::pipe()?;
    let ends: [OwnedHandle; 3] = [in_r.into(), out_w.into(), err_w.into()];
    let spawning = SPAWN_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    for end in &ends {
        inheritable(end)?;
    }
    let raw_ends: [HANDLE; 3] = [
        ends[0].as_raw_handle(),
        ends[1].as_raw_handle(),
        ends[2].as_raw_handle(),
    ];
    let raw_job: HANDLE = job.as_raw_handle();
    let caps = SECURITY_CAPABILITIES {
        AppContainerSid: profile.sid_ptr(),
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let app = wide(exe.as_os_str())?;
    let mut line = command_line(exe, args)?;
    let env = environment();
    let cwd = working_folder(exe)?;

    let mitigations: u64 = MITIGATIONS;
    let child_policy: u32 = PROCESS_CREATION_CHILD_PROCESS_RESTRICTED;

    let mut attrs = AttrList::new(5)?;
    attrs.set(PROC_THREAD_ATTRIBUTE_JOB_LIST, &raw_job)?;
    attrs.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &caps)?;
    attrs.set(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &mitigations)?;
    attrs.set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &child_policy)?;
    attrs.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &raw_ends)?;
    let mut si = STARTUPINFOEXW::default();
    si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = raw_ends[0];
    si.StartupInfo.hStdOutput = raw_ends[1];
    si.StartupInfo.hStdError = raw_ends[2];
    si.lpAttributeList = attrs.ptr();
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: every pointer is to a live local: NUL-terminated `app`, `line` (writable, as CreateProcessW wants) and
    // `cwd`, the double-NUL environment block, `si` with its initialised attribute list (whose values `attrs`
    // borrows), and `pi` for the result. Only the three handles in the list are inherited.
    ok(unsafe {
        CreateProcessW(
            app.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT
                | CREATE_SUSPENDED
                | DETACHED_PROCESS
                | CREATE_UNICODE_ENVIRONMENT,
            env.as_ptr().cast(),
            cwd.as_ptr(),
            (&raw const si).cast(),
            &mut pi,
        )
    })?;
    // SAFETY: CreateProcessW succeeded, so both are fresh handles owned by nobody else.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(pi.hProcess),
            OwnedHandle::from_raw_handle(pi.hThread),
        )
    };
    drop(attrs);
    drop(ends);
    drop(spawning);
    let child = Child::new(process, job, in_w, out_r, err_r, running);
    // SAFETY: `thread` is the live handle of the child's suspended main thread.
    if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        let e = io::Error::last_os_error();
        let _ = child.terminate();
        return Err(e);
    }
    Ok(child)
}

/// A jailed child. Dropping it closes the job, which kills the child.
pub struct Child {
    /// The child's stdin, for the caller to take.
    pub stdin: Option<File>,
    /// The child's stdout, for the caller to take.
    pub stdout: Option<File>,
    process: OwnedHandle,
    job: OwnedHandle,
    terminated: AtomicBool,
    /// The first [`STDERR_CAP`] bytes of stderr, read by `stderr_reader` as they come.
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_reader: Mutex<Option<JoinHandle<()>>>,
    /// Keeps the profile from being removed under the child; the last field, so it is let go once the job is closed.
    _running: Option<File>,
}

impl Child {
    /// The most memory the child has committed.
    pub fn peak_memory(&self) -> io::Result<usize> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: `job` is live; the buffer is the struct this class names, with its exact size.
        ok(unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                null_mut(),
            )
        })?;
        Ok(info.PeakProcessMemoryUsed)
    }

    fn new(
        process: OwnedHandle,
        job: OwnedHandle,
        stdin: io::PipeWriter,
        stdout: io::PipeReader,
        stderr: io::PipeReader,
        running: Option<File>,
    ) -> Self {
        let kept = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&kept);
        let reader = std::thread::Builder::new()
            .name("jail-stderr".into())
            .spawn(move || drain(stderr, &sink))
            .ok();
        Child {
            stdin: Some(File::from(OwnedHandle::from(stdin))),
            stdout: Some(File::from(OwnedHandle::from(stdout))),
            process,
            job,
            terminated: AtomicBool::new(false),
            stderr: kept,
            stderr_reader: Mutex::new(reader),
            _running: running,
        }
    }

    /// Waits up to `timeout` (forever with `None`) for the child to end; its exit code, or `None` if it still runs.
    pub fn wait(&self, timeout: Option<Duration>) -> io::Result<Option<u32>> {
        let ms = timeout.map_or(INFINITE, |t| {
            u32::try_from(t.as_millis()).unwrap_or(INFINITE - 1)
        });
        // SAFETY: `process` is a live process handle.
        match unsafe { WaitForSingleObject(self.process.as_raw_handle(), ms) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(io::Error::last_os_error()),
        }
        let mut code = 0u32;
        // SAFETY: as above; `code` is a local out value.
        ok(unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) })?;
        Ok(Some(code))
    }

    /// Waits up to `timeout` for the child to end, then says how it ended (`None` if it still runs).
    pub fn exit(&self, timeout: Option<Duration>) -> io::Result<Option<Exit>> {
        let Some(code) = self.wait(timeout)? else {
            return Ok(None);
        };
        Ok(Some(classify(
            code,
            &self.stderr(),
            self.terminated.load(Ordering::SeqCst),
        )))
    }

    /// Ends the child (the whole job) now.
    pub fn terminate(&self) -> io::Result<()> {
        self.terminated.store(true, Ordering::SeqCst);
        // SAFETY: `job` is a live job handle.
        ok(unsafe { TerminateJobObject(self.job.as_raw_handle(), TERMINATED_CODE) })
    }

    /// What the child wrote to stderr, up to [`STDERR_CAP`] bytes. Once it has ended, all of that.
    pub fn stderr(&self) -> Vec<u8> {
        // Once the child has ended its stderr is closed: let the reader finish (a second at most, in case a copy of
        // the pipe's write end lives on elsewhere), so nothing written is missed.
        if matches!(self.wait(Some(Duration::ZERO)), Ok(Some(_))) {
            let mut reader = self
                .stderr_reader
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for _ in 0..100 {
                if reader.as_ref().is_none_or(JoinHandle::is_finished) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            if reader.as_ref().is_some_and(JoinHandle::is_finished)
                && let Some(r) = reader.take()
            {
                let _ = r.join();
            }
        }
        self.stderr
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Changes the job's limits while the child runs (the memory cap for the next request, say).
    pub fn set_limits(&self, limits: &Limits) -> io::Result<()> {
        set_limits(&self.job, limits)
    }
}

/// Reads `from` to its end, keeping the first [`STDERR_CAP`] bytes in `kept`.
fn drain(mut from: io::PipeReader, kept: &Mutex<Vec<u8>>) {
    let mut buf = [0u8; 4096];
    while let Ok(n @ 1..) = from.read(&mut buf) {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        let room = STDERR_CAP.saturating_sub(kept.len());
        kept.extend_from_slice(&buf[..n.min(room)]);
    }
}

/// Cancels a thread's blocking read or write (a pipe whose writer never closes), from another thread.
pub struct IoCanceller(OwnedHandle);

impl IoCanceller {
    /// For the calling thread.
    pub fn for_current_thread() -> io::Result<Self> {
        let mut raw: HANDLE = null_mut();
        // SAFETY: the pseudo-handles of the current process and thread are always valid; `raw` is a local out value,
        // owned below.
        ok(unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                GetCurrentThread(),
                GetCurrentProcess(),
                &mut raw,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        })?;
        // SAFETY: DuplicateHandle succeeded: a fresh handle owned by nobody else.
        Ok(IoCanceller(unsafe { OwnedHandle::from_raw_handle(raw) }))
    }

    /// Cancels the thread's pending synchronous I/O, if any.
    pub fn cancel(&self) {
        // SAFETY: the thread handle is live; with no pending I/O the call just fails.
        unsafe { CancelSynchronousIo(self.0.as_raw_handle()) };
    }
}

/// AppContainer profiles: [`ensure`](profile::ensure), [`remove`](profile::remove), and read/execute rights on a file
/// for one ([`Profile::grant_read_execute`](profile::Profile::grant_read_execute)).
pub mod profile {
    use super::*;
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        EXPLICIT_ACCESS_W, GetNamedSecurityInfoW, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW,
        SetNamedSecurityInfoW, TRUSTEE_IS_GROUP, TRUSTEE_IS_SID, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::Isolation::{
        CreateAppContainerProfile, DeleteAppContainerProfile,
        DeriveAppContainerSidFromAppContainerName,
    };
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, EqualSid, FreeSid, GetAce,
        GetLengthSid, PSID,
    };

    /// `ACCESS_ALLOWED_ACE_TYPE`.
    const ALLOWED: u8 = 0;

    /// `FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`.
    const FILE_READ_EXECUTE: u32 = 0x0012_00A9;

    /// An AppContainer profile: its name and a copy of its SID.
    #[derive(Debug, Clone)]
    pub struct Profile {
        name: String,
        /// The SID's bytes, in `u32`s for a SID's alignment.
        sid: Vec<u32>,
    }

    impl Profile {
        pub fn name(&self) -> &str {
            &self.name
        }

        pub(crate) fn sid_ptr(&self) -> PSID {
            self.sid.as_ptr().cast_mut().cast()
        }

        /// Whether `acl` (live, not NULL) already lets this profile read and run the file.
        fn allowed_in(&self, acl: *const ACL) -> bool {
            // SAFETY: the caller passes a live ACL.
            let count = unsafe { (*acl).AceCount };
            (0..u32::from(count)).any(|i| {
                let mut ace: *mut core::ffi::c_void = null_mut();
                // SAFETY: `acl` is live and `i` below its count; `ace` is a local out pointer into the ACL.
                if unsafe { GetAce(acl, i, &mut ace) } == 0 || ace.is_null() {
                    return false;
                }
                let ace = ace.cast::<ACCESS_ALLOWED_ACE>();
                // SAFETY: `ace` points at an ACE inside the live ACL; an allowed ACE has this layout, its SID
                // starting at `SidStart`, and both SIDs are valid.
                unsafe {
                    (*ace).Header.AceType == ALLOWED
                        && (*ace).Mask & FILE_READ_EXECUTE == FILE_READ_EXECUTE
                        && EqualSid(
                            std::ptr::addr_of_mut!((*ace).SidStart).cast(),
                            self.sid_ptr(),
                        ) != 0
                }
            })
        }

        /// Lets the profile's processes read and execute `path` (a file: the exe the child runs). The rule is
        /// written into the file's own access list and stays; when it is there already nothing is written. A file
        /// with no access list at all (everyone may use it) is refused: a list holding only this rule would lock its
        /// owner out.
        pub fn grant_read_execute(&self, path: &Path) -> io::Result<()> {
            let path = wide(path.as_os_str())?;
            let mut old: *mut ACL = null_mut();
            let mut descriptor = null_mut();
            // SAFETY: `path` is NUL-terminated; the out pointers are locals; the descriptor Windows allocates is freed
            // by `Local` below, and `old` points into it.
            let status = unsafe {
                GetNamedSecurityInfoW(
                    path.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    &mut old,
                    null_mut(),
                    &mut descriptor,
                )
            };
            if status != 0 {
                return Err(failed("GetNamedSecurityInfoW", status));
            }
            let _descriptor = Local(descriptor);
            // A NULL DACL lets everyone in; the list made from it would hold only the profile's rule and lock the
            // owner out of their own file.
            if old.is_null() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the file has no access list (everyone may use it): not changed",
                ));
            }
            if self.allowed_in(old) {
                return Ok(());
            }
            let entry = EXPLICIT_ACCESS_W {
                grfAccessPermissions: FILE_READ_EXECUTE,
                grfAccessMode: SET_ACCESS,
                grfInheritance: 0,
                Trustee: TRUSTEE_W {
                    pMultipleTrustee: null_mut(),
                    MultipleTrusteeOperation: 0,
                    TrusteeForm: TRUSTEE_IS_SID,
                    TrusteeType: TRUSTEE_IS_GROUP,
                    ptstrName: self.sid_ptr().cast(),
                },
            };
            let mut new: *mut ACL = null_mut();
            // SAFETY: `entry` points at this profile's live SID; `old` lies in the live descriptor; `new` is a local
            // out pointer, freed by `Local` below.
            let status = unsafe { SetEntriesInAclW(1, &entry, old, &mut new) };
            if status != 0 {
                return Err(failed("SetEntriesInAclW", status));
            }
            let _new = Local(new.cast());
            // SAFETY: `path` and `new` are live; only the DACL is written.
            let status = unsafe {
                SetNamedSecurityInfoW(
                    path.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    new,
                    null(),
                )
            };
            if status != 0 {
                return Err(failed("SetNamedSecurityInfoW", status));
            }
            Ok(())
        }
    }

    /// A `LocalAlloc` block, freed on drop.
    struct Local(*mut core::ffi::c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the block came from a Win32 call that allocates with LocalAlloc; it is freed once, here.
                unsafe { LocalFree(self.0) };
            }
        }
    }

    /// A SID Windows allocated, freed with `FreeSid` on drop.
    struct OsSid(PSID);

    impl Drop for OsSid {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the SID came from CreateAppContainerProfile or DeriveAppContainerSidFromAppContainerName,
                // whose SIDs are freed with FreeSid; once, here.
                unsafe { FreeSid(self.0) };
            }
        }
    }

    /// A Windows error with the call that gave it.
    fn failed(call: &str, code: u32) -> io::Error {
        let e = io::Error::from_raw_os_error(code as i32);
        io::Error::new(e.kind(), format!("{call}: {e}"))
    }

    fn hresult(call: &str, hr: i32) -> io::Error {
        let code = hr as u32;
        if code >> 16 == 0x8007 {
            failed(call, code & 0xFFFF)
        } else {
            io::Error::other(format!("{call}: HRESULT 0x{code:08X}"))
        }
    }

    /// How many times [`ensure`] tries to create a profile before it gives up.
    const ENSURE_TRIES: u32 = 12;
    /// The wait after a failed try, times the try's number (about 1.3 s over all tries).
    const ENSURE_BACKOFF: Duration = Duration::from_millis(20);

    /// Creates the AppContainer profile `name`, or finds it if it is there; its SID. Processes that create the same
    /// profile at once break each other: Windows fails some for a moment (`E_UNEXPECTED`), and can leave the profile's
    /// registry key open to the AppContainer alone, after which every create fails with `ERROR_ACCESS_DENIED` until the
    /// profile is deleted. So one process does it at a time, and a failure is tried again, a little later each time; if
    /// access is still denied halfway, what is there is deleted once (the SID comes from the name and stays the same),
    /// unless a child runs in it.
    pub fn ensure(name: &str) -> io::Result<Profile> {
        let w = wide(OsStr::new(name))?;
        let _turn = turn::take();
        let mut in_use = None;
        let mut try_number = 1;
        let sid = loop {
            let mut sid: PSID = null_mut();
            // SAFETY: the name (used for the display name and description too) is NUL-terminated; no capabilities;
            // `sid` is a local out pointer, owned by `OsSid` below.
            let mut hr = unsafe {
                CreateAppContainerProfile(w.as_ptr(), w.as_ptr(), w.as_ptr(), null(), 0, &mut sid)
            };
            let mut call = "CreateAppContainerProfile";
            if hr as u32 == 0x8007_0000 | ERROR_ALREADY_EXISTS {
                call = "DeriveAppContainerSidFromAppContainerName";
                // SAFETY: as above; a failed create gave no SID to free.
                hr = unsafe { DeriveAppContainerSidFromAppContainerName(w.as_ptr(), &mut sid) };
            }
            let sid = OsSid(sid);
            if hr >= 0 {
                break sid;
            }
            if try_number == ENSURE_TRIES {
                let e = hresult(call, hr);
                return Err(match in_use {
                    Some(why) => io::Error::new(e.kind(), format!("{e}; {why}")),
                    None => e,
                });
            }
            if try_number == ENSURE_TRIES / 2 && hr as u32 == 0x8007_0000 | ERROR_ACCESS_DENIED {
                match turn::idle(name) {
                    Ok(_idle) => {
                        // SAFETY: the name is NUL-terminated. If this fails too, the next create says why.
                        unsafe { DeleteAppContainerProfile(w.as_ptr()) };
                    }
                    Err(why) => in_use = Some(why),
                }
            }
            std::thread::sleep(ENSURE_BACKOFF * try_number);
            try_number += 1;
        };
        if sid.0.is_null() {
            return Err(io::Error::other("Windows gave no AppContainer SID"));
        }
        // SAFETY: `sid.0` is a valid SID Windows just returned.
        let len = unsafe { GetLengthSid(sid.0) } as usize;
        let mut copy = vec![0u32; len.div_ceil(4)];
        // SAFETY: the source SID is `len` bytes long and `copy` holds at least `len` bytes; they do not overlap.
        unsafe {
            std::ptr::copy_nonoverlapping(sid.0.cast::<u8>(), copy.as_mut_ptr().cast::<u8>(), len)
        };
        Ok(Profile {
            name: name.to_owned(),
            sid: copy,
        })
    }

    /// Deletes the AppContainer profile `name` (and the folders Windows made for it); a missing one is no error.
    /// Refused while a child runs in it.
    pub fn remove(name: &str) -> io::Result<()> {
        let w = wide(OsStr::new(name))?;
        let _turn = turn::take();
        let _idle = turn::idle(name)?;
        // SAFETY: `w` is NUL-terminated.
        let hr = unsafe { DeleteAppContainerProfile(w.as_ptr()) };
        if hr < 0 {
            return Err(hresult("DeleteAppContainerProfile", hr));
        }
        Ok(())
    }
}

/// How many handles this process holds (to find leaks).
pub fn handle_count() -> io::Result<u32> {
    let mut count = 0u32;
    // SAFETY: the pseudo-handle of the current process is always valid; `count` is a local out value.
    ok(unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) })?;
    Ok(count)
}
