//! The parent side of isolation: where scripts run ([`Isolation`]), the script host child ([`HostSession`]) and the
//! per-operation reuse of one child ([`host_scope`]).
//!
//! The child is the studio's own exe started with [`HOST_ARG`] inside a Job Object and an AppContainer with no
//! capabilities (`studio-jail`). It runs each request with the in-process sandbox; the parent serves its reads, its
//! cipher primitives and its output, rebuilding the output through the same checks as an in-process run. The job's
//! memory cap and the parent's wall-clock deadline are the hard bounds; the in-process caps stay the first ones.

use std::cell::RefCell;
use std::fs::File;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError, RwLock};
use std::time::Duration;

use studio_jail::{Child, Exit, profile};
use zeroize::Zeroizing;

use crate::host::{self, Session, Src};
use crate::ipc::{
    self, ACK, APPLY, CHUNK, DATA, DONE, Dec, ENTRY, Enc, FAIL, Func, HELLO, MAGIC, OUT, READ, RUN,
    VERSION, WRITE,
};
use crate::{Code, Inputs, Limits, MAX_PRIMITIVE_PARAM, Output, ParamValue, ScriptError};

/// The argument that starts an exe as the script host ([`crate::host_main`]).
pub const HOST_ARG: &str = "--script-host";
/// The argument that removes the AppContainer profile ([`cleanup`]), for the uninstaller.
pub const CLEANUP_ARG: &str = "--script-host-cleanup";
/// The AppContainer profile the script host runs in.
pub const PROFILE: &str = "DataStudio.ScriptHost";

/// Memory beyond a request's own caps for compiling the script (the scan keeps compile far below this).
pub const COMPILE_HEADROOM: usize = 64 << 20;
/// The script host's own committed memory before any request, with room to spare (measured: 1.2 MiB after a tiny
/// request, `tests/isolated.rs` in release).
pub const HOST_BASELINE: usize = 16 << 20;
/// How far past a request's [`Limits::rhai_backstop`] the parent waits before it ends the child.
pub const DEADLINE_MARGIN: Duration = Duration::from_secs(5);
/// How long the child has to start and say hello.
const START_DEADLINE: Duration = Duration::from_secs(10);
/// How long a child that broke off has to finish dying before it is ended.
const EXIT_GRACE: Duration = Duration::from_secs(2);
/// How often a read or write still pending after the child was ended is cancelled.
const CANCEL_EVERY: Duration = Duration::from_millis(200);

const MEMORY: &str = "the script used more than its memory limit";
const TIME: &str = "the script ran past its time limit";
const STOPPED: &str = "the script host stopped unexpectedly";

/// How a script host child is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostOptions {
    /// The exe to start with [`HOST_ARG`]: the running program's own.
    pub exe: PathBuf,
    /// The job's memory cap for every request, instead of the one sized from its limits (tests).
    pub job_memory: Option<usize>,
    /// The wall-clock deadline for every request, instead of its backstop plus [`DEADLINE_MARGIN`] (tests).
    pub deadline: Option<Duration>,
}

impl HostOptions {
    pub fn new(exe: impl Into<PathBuf>) -> Self {
        HostOptions {
            exe: exe.into(),
            job_memory: None,
            deadline: None,
        }
    }
}

/// Where scripts run: one of these, set by the program before its first script. Until it is set no script runs
/// ([`NOT_SET`]), so a program that forgets the jail is refused, never run without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Isolation {
    /// In this process, behind the sandbox's own caps only, with no jail around them: asked for by name, for tests.
    InProcess,
    /// In a jailed script host child. If the child cannot start, the script fails with the reason.
    Child(HostOptions),
}

static ISOLATION: RwLock<Option<Isolation>> = RwLock::new(None);

/// Why a script is refused in a program that has not said where its scripts run.
const NOT_SET: &str = "this program has not set where scripts run: it calls `isolate_with` to run them in a jailed \
                       child, or `set_isolation(Isolation::InProcess)` to run them without one";

/// Sets where every script of this process runs from now on.
pub fn set_isolation(isolation: Isolation) {
    *ISOLATION.write().unwrap_or_else(PoisonError::into_inner) = Some(isolation);
}

/// Where scripts run now; `None` until it is set.
pub fn isolation() -> Option<Isolation> {
    ISOLATION
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// [`isolation`], or the refusal of a script when it is not set.
pub(crate) fn set() -> Result<Isolation, ScriptError> {
    isolation().ok_or_else(|| ScriptError::Host(NOT_SET.into()))
}

/// Runs every script of this process from now on in a script host child started from `exe` (the program's own,
/// which must call [`crate::host_main`] when started with [`HOST_ARG`]). Its AppContainer profile is made when the
/// first script runs, not here: a process that runs no script (a recipe with no script layer) never touches it, and
/// if it cannot be made, each script fails with the reason. The `Result` stays for callers; it is always `Ok`.
pub fn isolate_with(exe: impl Into<PathBuf>) -> Result<(), ScriptError> {
    set_isolation(Isolation::Child(HostOptions::new(exe)));
    Ok(())
}

/// Removes the script host's AppContainer profile (the uninstaller's [`CLEANUP_ARG`]).
pub fn cleanup() -> io::Result<()> {
    profile::remove(PROFILE)
}

/// The profile, made once per exe, and why granting the exe to it failed, if it did (Program Files already lets
/// every AppContainer read it, and refuses the write).
#[allow(clippy::type_complexity)]
static PREPARED: Mutex<Option<(PathBuf, profile::Profile, Option<String>)>> = Mutex::new(None);

fn prepare(exe: &std::path::Path) -> Result<(profile::Profile, Option<String>), ScriptError> {
    let mut prepared = PREPARED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((path, p, grant)) = prepared.as_ref()
        && path == exe
    {
        return Ok((p.clone(), grant.clone()));
    }
    let p = profile::ensure(PROFILE).map_err(|e| {
        ScriptError::Host(format!(
            "the script host could not start: its AppContainer profile could not be made ({e})"
        ))
    })?;
    // Program Files lets every AppContainer read and run what it holds, and refuses the write anyway.
    let grant = if in_program_files(exe) {
        None
    } else {
        p.grant_read_execute(exe).err().map(|e| e.to_string())
    };
    *prepared = Some((exe.to_owned(), p.clone(), grant.clone()));
    Ok((p, grant))
}

fn in_program_files(exe: &std::path::Path) -> bool {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .any(|dir| !dir.is_empty() && exe.starts_with(dir))
}

/// The job's memory cap for a request: twice its WebAssembly memory (a primitive's bytes are copied out of it and
/// back), its buffered output, [`COMPILE_HEADROOM`] and [`HOST_BASELINE`].
fn job_memory(options: &HostOptions, limits: &Limits) -> usize {
    options.job_memory.unwrap_or_else(|| {
        limits
            .max_memory
            .saturating_mul(2)
            .saturating_add(limits.max_buffered)
            .saturating_add(COMPILE_HEADROOM)
            .saturating_add(HOST_BASELINE)
    })
}

/// What a request gave back.
pub(crate) enum Reply {
    Output(Output),
    HasEncode(bool),
}

/// One script host child, answering requests one at a time. Dropping it ends the child.
pub struct HostSession {
    options: HostOptions,
    child: Child,
    stdin: File,
    stdout: File,
    alive: bool,
}

impl HostSession {
    /// [`crate::encode`] in the child.
    pub fn encode(
        &mut self,
        code: Code<'_>,
        inputs: &Inputs<'_>,
        limits: &Limits,
    ) -> Result<Output, ScriptError> {
        crate::needs_input(inputs)?;
        output(self.run(code, Func::Encode, inputs, limits, None))
    }

    /// [`crate::decode`] in the child.
    pub fn decode(
        &mut self,
        code: Code<'_>,
        inputs: &Inputs<'_>,
        limits: &Limits,
        sink: Option<&mut dyn Write>,
    ) -> Result<Output, ScriptError> {
        output(self.run(code, Func::Decode, inputs, limits, sink))
    }

    /// The most memory the child has committed so far.
    pub fn peak_memory(&self) -> io::Result<usize> {
        self.child.peak_memory()
    }

    /// Whether the child can take another request.
    pub fn is_alive(&self) -> bool {
        self.alive
    }

    /// Starts a child and waits for its hello.
    pub fn start(options: &HostOptions) -> Result<Self, ScriptError> {
        let (profile, grant) = prepare(&options.exe)?;
        let limits = studio_jail::Limits {
            memory: HOST_BASELINE + COMPILE_HEADROOM,
            cpu_time: None,
        };
        let started = studio_jail::spawn(&options.exe, &[HOST_ARG], &limits, &profile);
        let mut child = started.map_err(|e| {
            let also = grant.map_or(String::new(), |g| {
                format!("; letting it run {} failed too: {g}", options.exe.display())
            });
            ScriptError::Host(format!("the script host could not start: {e}{also}"))
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(ScriptError::Host(STOPPED.into()));
        };
        let mut session = HostSession {
            options: options.clone(),
            child,
            stdin,
            stdout,
            alive: true,
        };
        let hello = session.guarded(START_DEADLINE, |_, stdout| {
            ipc::read_frame(stdout, 64)?.ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
        })?;
        let mut d = Dec(&hello);
        let ok = d.u8().ok() == Some(HELLO) && d.bytes().ok() == Some(&MAGIC[..]);
        match d.u32() {
            Ok(VERSION) if ok => Ok(session),
            Ok(v) if ok => Err(ScriptError::Host(format!(
                "the script host speaks protocol {v}, the studio {VERSION}: restart the studio"
            ))),
            _ => Err(ScriptError::Host(
                "the script host did not introduce itself".into(),
            )),
        }
    }

    /// Runs `f` on the pipes, ending the child if it takes past `deadline`; a failure becomes the clean reason.
    fn guarded<T>(
        &mut self,
        deadline: Duration,
        f: impl FnOnce(&mut File, &mut File) -> io::Result<T>,
    ) -> Result<T, ScriptError> {
        let timed_out = AtomicBool::new(false);
        let child = &self.child;
        // Ending the child closes its pipe ends, which ends a pending read; should a copy of one live on elsewhere,
        // the read is cancelled too.
        let canceller = studio_jail::IoCanceller::for_current_thread().ok();
        let canceller = canceller.as_ref();
        let (stdin, stdout) = (&mut self.stdin, &mut self.stdout);
        let result = std::thread::scope(|s| {
            let (tx, rx) = mpsc::channel::<()>();
            let timed_out = &timed_out;
            s.spawn(move || {
                if rx.recv_timeout(deadline) == Err(RecvTimeoutError::Timeout) {
                    timed_out.store(true, Ordering::SeqCst);
                    let _ = child.terminate();
                    // Until `f` returns (the channel closes), cancel its I/O now and then.
                    while rx.recv_timeout(CANCEL_EVERY) == Err(RecvTimeoutError::Timeout) {
                        if let Some(c) = canceller {
                            c.cancel();
                        }
                    }
                }
            });
            let result = f(stdin, stdout);
            drop(tx);
            result
        });
        let timed_out = timed_out.load(Ordering::SeqCst);
        match result {
            // Ended just as it finished: the answer stands, the child is gone.
            Ok(v) => {
                self.alive &= !timed_out;
                Ok(v)
            }
            Err(e) => Err(self.breach(timed_out, &e)),
        }
    }

    /// Why the child broke off, as a clean error; the session is dead after it.
    fn breach(&mut self, timed_out: bool, e: &io::Error) -> ScriptError {
        self.alive = false;
        if timed_out {
            return ScriptError::Host(TIME.into());
        }
        // A garbled answer from a live child: end it at once. A closed pipe: it is dying, let it finish.
        if e.kind() == io::ErrorKind::InvalidData {
            let _ = self.child.terminate();
        }
        let exit = match self.child.exit(Some(EXIT_GRACE)) {
            Ok(Some(exit)) => Some(exit),
            _ => {
                let _ = self.child.terminate();
                None
            }
        };
        ScriptError::Host(
            match exit {
                Some(Exit::MemoryLimit) => MEMORY,
                Some(Exit::CpuLimit) => TIME,
                _ => STOPPED,
            }
            .into(),
        )
    }

    pub(crate) fn run(
        &mut self,
        code: Code<'_>,
        func: Func,
        inputs: &Inputs<'_>,
        limits: &Limits,
        sink: Option<&mut dyn Write>,
    ) -> Result<Reply, ScriptError> {
        if !self.alive {
            return Err(ScriptError::Host(STOPPED.into()));
        }
        let job = studio_jail::Limits {
            memory: job_memory(&self.options, limits),
            cpu_time: None,
        };
        if let Err(e) = self.child.set_limits(&job) {
            self.alive = false;
            return Err(ScriptError::Host(format!(
                "the script host's limits could not be set ({e})"
            )));
        }
        let request = request(code, func, inputs, limits, sink.is_some());
        if request.0.len() > ipc::MAX_REQUEST {
            return Err(ScriptError::Invalid(format!(
                "the script and its inputs are over {} MiB, more than the script host takes",
                ipc::MAX_REQUEST >> 20
            )));
        }
        let deadline = self
            .options
            .deadline
            .unwrap_or_else(|| limits.rhai_backstop.saturating_add(DEADLINE_MARGIN));
        let inputs: Inputs<'_> = *inputs;
        let sink = sink.map(|s| -> &mut dyn Write { s });
        let mut served = Served {
            session: Session::new(&inputs, limits, sink),
            limits,
            first_error: None,
        };
        let done = self.guarded(deadline, |stdin, stdout| {
            ipc::write_frame(stdin, &[&request.0])?;
            served.serve(stdin, stdout)
        })?;
        let Served {
            session,
            first_error,
            ..
        } = served;
        // The parent's own finding outranks what the child says.
        if let Some(e) = first_error {
            return Err(e);
        }
        match done {
            Err(e) => Err(e),
            Ok(Some(has)) if func == Func::Check => Ok(Reply::HasEncode(has)),
            Ok(_) if func == Func::Check => Err(ScriptError::Host(STOPPED.into())),
            Ok(_) => session.finish().map(Reply::Output),
        }
    }
}

fn request(code: Code<'_>, func: Func, inputs: &Inputs<'_>, limits: &Limits, sink: bool) -> Enc {
    let (lang, bytes) = match code {
        Code::Rhai(s) => (ipc::lang_code(crate::Lang::Rhai), s.as_bytes()),
        Code::Wasm(b) => (ipc::lang_code(crate::Lang::Wasm), b),
    };
    let mut e = Enc::tag(RUN);
    e.u32(VERSION)
        .u8(func as u8)
        .u8(lang)
        .bytes(bytes)
        .str(inputs.file_name)
        .str(inputs.rel_path)
        .u32(inputs.keys.len() as u32);
    for (role, key) in inputs.keys {
        e.str(role).bytes(key);
    }
    e.params(inputs.params.iter());
    ipc::encode_entry(&mut e, inputs.entry);
    e.u8(ipc::level_code(inputs.level))
        .limits(limits)
        .u64(inputs.archive.len())
        .opt_u64(inputs.companion.map(|c| c.len()))
        .opt_u64(inputs.input.map(|c| c.len()))
        .u8(u8::from(inputs.primitives.is_some()))
        .u8(u8::from(sink));
    e
}

/// The parent's half of one request: it answers the child's reads and primitive calls and takes its output through
/// a [`Session`] of its own, so every cap and name check of an in-process run holds whatever the child sends.
struct Served<'a, 's> {
    session: Session<'s>,
    limits: &'a Limits,
    /// The first error the parent itself found; it is the run's error.
    first_error: Option<ScriptError>,
}

impl Served<'_, '_> {
    /// Serves until the child's DONE: `Ok(has_encode)` (`None` unless a check), or the child's error.
    #[allow(clippy::type_complexity)]
    fn serve(
        &mut self,
        stdin: &mut File,
        stdout: &mut File,
    ) -> io::Result<Result<Option<bool>, ScriptError>> {
        let limits = *self.limits;
        loop {
            let mut frame = ipc::read_frame_by(stdout, |tag| frame_cap(tag, &limits))?
                .ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
            if frame[0] == APPLY {
                self.apply(&mut frame, stdin)?;
                continue;
            }
            let mut d = Dec(&frame);
            match d.u8()? {
                READ => self.read(&mut d, stdin)?,
                WRITE => {
                    let data = d.bytes()?;
                    d.end()?;
                    let ok = self.keep(|s| s.write(data));
                    let reply: &[u8] = if ok { &[ACK] } else { &[FAIL, 0] };
                    ipc::write_frame(stdin, &[reply])?;
                }
                OUT => {
                    let data = d.bytes()?;
                    d.end()?;
                    self.keep(|s| s.write(data));
                }
                ENTRY => {
                    let name = d.str()?;
                    let data = d.bytes()?;
                    d.end()?;
                    self.keep(|s| s.add_entry(name, data));
                }
                DONE => {
                    let result = match d.u8()? {
                        0 => Ok(match d.u8()? {
                            2 => None,
                            flag => Some(flag == 1),
                        }),
                        1 => Err(self.clean(d.error()?)),
                        _ => return Err(ipc::bad("an unknown result")),
                    };
                    d.end()?;
                    return Ok(result);
                }
                _ => return Err(ipc::bad("an unknown message from the child")),
            }
        }
    }

    /// Runs `f` on the session unless an error was found already; whether it succeeded.
    fn keep(&mut self, f: impl FnOnce(&mut Session<'_>) -> Result<(), ScriptError>) -> bool {
        if self.first_error.is_some() {
            return false;
        }
        match f(&mut self.session) {
            Ok(()) => true,
            Err(e) => {
                self.first_error = Some(e);
                false
            }
        }
    }

    fn read(&mut self, d: &mut Dec<'_>, stdin: &mut File) -> io::Result<()> {
        let src = match d.u8()? {
            0 => Src::Archive,
            1 => Src::Companion,
            2 => Src::Input,
            _ => return Err(ipc::bad("an unknown input")),
        };
        let offset = d.u64()?;
        let len = d.u32()? as usize;
        d.end()?;
        if len > CHUNK {
            return Err(ipc::bad("a read is too long"));
        }
        // Charged here too: the child's own count is the child's word.
        if !self.keep(|s| s.charge(len)) {
            return ipc::write_frame(stdin, &[&[FAIL, ipc::kind_code(io::ErrorKind::Other)]]);
        }
        let Some(source) = self.session.source(src) else {
            return ipc::write_frame(stdin, &[&[DATA], &0u32.to_le_bytes()]);
        };
        let mut buf = Zeroizing::new(vec![0u8; len]);
        match source.read_at(offset, &mut buf) {
            Ok(n) => {
                let n = n.min(len);
                ipc::write_frame(stdin, &[&[DATA], &(n as u32).to_le_bytes(), &buf[..n]])
            }
            Err(e) => ipc::write_frame(stdin, &[&[FAIL, ipc::kind_code(e.kind())]]),
        }
    }

    /// A primitive call, run in place on the frame's last field (no copy) through the parent's own [`Session`]:
    /// charged, its parameters and key index checked, its error cleaned.
    fn apply(&mut self, frame: &mut [u8], stdin: &mut File) -> io::Result<()> {
        let mut d = Dec(frame);
        d.u8()?;
        let name = d.str()?.to_owned();
        let index = d.u32()?;
        let count = d.u32()?;
        let mut params: Vec<ParamValue> = Vec::new();
        for _ in 0..count {
            params.push(d.param_within(MAX_PRIMITIVE_PARAM)?);
        }
        let len = d.bytes()?.len();
        d.end()?;
        let key = (index != u32::MAX).then_some(index as usize);
        let at = frame.len() - len;
        let data = &mut frame[at..];
        let result = if self.first_error.is_some() {
            Err(String::new())
        } else {
            match self.session.apply(&name, key, &params, data) {
                Ok(()) => Ok(()),
                // The child's session words a primitive's failure itself: pass on only the inner text.
                Err(ScriptError::Io(m)) => Err(m
                    .strip_prefix(&format!("the primitive {name} failed: "))
                    .unwrap_or(&m)
                    .to_owned()),
                Err(e) => {
                    self.first_error = Some(e);
                    Err(String::new())
                }
            }
        };
        host::wipe(&mut params);
        match result {
            Ok(()) => {
                ipc::write_frame(stdin, &[&[DATA], &(len as u32).to_le_bytes(), &frame[at..]])
            }
            Err(m) => {
                let mut e = Enc::tag(FAIL);
                e.str(&m);
                ipc::write_frame(stdin, &[&e.0])
            }
        }
    }

    /// An error from the child. In a keyed run its text is withheld whole ([`Session::sanitize`]): the child's word
    /// that it wrote the text itself counts for nothing. Otherwise it is already cut and blanked by [`Dec::error`],
    /// and the host's own longer messages (a module's validation error) stay readable.
    fn clean(&self, e: ScriptError) -> ScriptError {
        let keyed = self.session.keyed();
        let clean = |m: String| if keyed { self.session.sanitize(&m) } else { m };
        match e {
            ScriptError::Trap(m) => ScriptError::Trap(clean(m)),
            ScriptError::Invalid(m) => ScriptError::Invalid(clean(m)),
            ScriptError::Failed(m) => ScriptError::Failed(clean(m)),
            ScriptError::Io(m) => ScriptError::Io(clean(m)),
            ScriptError::Host(m) => ScriptError::Host(clean(m)),
            other => other,
        }
    }
}

/// The most bytes a frame from the child may hold, by its tag: a frame is checked against it before it is allocated.
fn frame_cap(tag: u8, limits: &Limits) -> usize {
    const SLACK: usize = 64 << 10;
    match tag {
        READ => 32,
        WRITE | OUT => CHUNK + 16,
        APPLY => limits.max_memory.saturating_add(SLACK),
        ENTRY => limits.max_buffered.saturating_add(SLACK),
        DONE => SLACK,
        _ => 0,
    }
}

/// The child reused by every isolated run of this thread while a [`HostScope`] is held.
struct Scoped {
    depth: usize,
    session: Option<HostSession>,
}

thread_local! {
    static SCOPE: RefCell<Option<Scoped>> = const { RefCell::new(None) };
}

/// While held, isolated runs on this thread share one script host child (one per open or save, say); without one,
/// each run starts its own. Scopes nest; the child ends with the outermost.
#[must_use = "the scope ends when dropped"]
pub struct HostScope {
    _thread_bound: PhantomData<*const ()>,
}

/// Opens a [`HostScope`].
pub fn host_scope() -> HostScope {
    SCOPE.with(|s| {
        let mut s = s.borrow_mut();
        match s.as_mut() {
            Some(scope) => scope.depth += 1,
            None => {
                *s = Some(Scoped {
                    depth: 1,
                    session: None,
                })
            }
        }
    });
    HostScope {
        _thread_bound: PhantomData,
    }
}

impl Drop for HostScope {
    fn drop(&mut self) {
        let ended = SCOPE.with(|s| {
            let mut s = s.borrow_mut();
            let last = s.as_mut().is_some_and(|scope| {
                scope.depth -= 1;
                scope.depth == 0
            });
            if last { s.take() } else { None }
        });
        // The child ends here, outside the borrow.
        drop(ended);
    }
}

/// Runs a request in this thread's scoped child, or in a new one.
pub(crate) fn run(
    options: &HostOptions,
    code: Code<'_>,
    func: Func,
    inputs: &Inputs<'_>,
    limits: &Limits,
    sink: Option<&mut dyn Write>,
) -> Result<Reply, ScriptError> {
    let pooled = SCOPE.with(|s| {
        s.borrow_mut()
            .as_mut()
            .and_then(|scope| scope.session.take())
    });
    let mut session = match pooled {
        Some(s) if s.alive && s.options == *options => s,
        _ => HostSession::start(options)?,
    };
    let result = session.run(code, func, inputs, limits, sink);
    if session.alive {
        SCOPE.with(|s| {
            if let Some(scope) = s.borrow_mut().as_mut() {
                scope.session = Some(session);
            }
        });
    }
    result
}

fn output(reply: Result<Reply, ScriptError>) -> Result<Output, ScriptError> {
    match reply? {
        Reply::Output(o) => Ok(o),
        Reply::HasEncode(_) => Err(ScriptError::Host(STOPPED.into())),
    }
}
