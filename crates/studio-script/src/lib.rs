//! Sandboxed script steps for archive recipes.
//!
//! A recipe may carry a script, in Rhai or as a WebAssembly module, for whatever its declarative steps cannot say.
//! Scripts come from strangers, so they are treated as hostile: they see nothing but the [`Inputs`] given to them (no
//! file, network, process, environment or clock), run on a deterministic fuel budget, within memory caps, and any
//! failure of theirs ends in a [`ScriptError`], never a panic of the host.
//!
//! The WebAssembly ABI is described in [`wasm`] and in `docs/script-abi.md`; the Rhai functions in [`rhai_host`].
//!
//! Where scripts run is a process-wide setting ([`Isolation`]): in a jailed child of the program's own exe
//! ([`isolate_with`], which the apps call at start; the child runs [`host_main`]), or in this process when a program
//! asks for that by name (tests). Until it is set, every script is refused. The same [`decode`], [`encode`],
//! [`check`] and [`has_encode`] serve both.

use std::collections::BTreeMap;
use std::io::Write;

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

mod child;
mod host;
mod ipc;
mod isolate;
mod rhai_bytes;
pub mod rhai_host;
mod scan;
mod text;
pub mod wasm;

pub use child::host_main;
pub use host::{IO_BYTES_PER_FUEL, MAX_ENTRY_NAME, MAX_PRIMITIVE_PARAM, ReadAt};
pub use isolate::{
    CLEANUP_ARG, COMPILE_HEADROOM, DEADLINE_MARGIN, HOST_ARG, HOST_BASELINE, HostOptions,
    HostScope, HostSession, Isolation, PROFILE, cleanup, host_scope, isolate_with, isolation,
    set_isolation,
};
pub use rhai_bytes::BUFFER_OVERHEAD;

/// The language of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Lang {
    Rhai,
    Wasm,
}

/// A script: Rhai source text or a WebAssembly module's bytes.
#[derive(Clone, Copy)]
pub enum Code<'a> {
    Rhai(&'a str),
    Wasm(&'a [u8]),
}

impl<'a> Code<'a> {
    pub fn lang(&self) -> Lang {
        match self {
            Code::Rhai(_) => Lang::Rhai,
            Code::Wasm(_) => Lang::Wasm,
        }
    }

    /// The code of a script in `lang`, from its stored bytes (Rhai source must be UTF-8).
    pub fn new(lang: Lang, bytes: &'a [u8]) -> Result<Self, ScriptError> {
        match lang {
            Lang::Wasm => Ok(Code::Wasm(bytes)),
            Lang::Rhai => std::str::from_utf8(bytes)
                .map(Code::Rhai)
                .map_err(|_| ScriptError::Invalid("the Rhai source is not UTF-8".into())),
        }
    }
}

impl std::fmt::Debug for Code<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Code::Rhai(s) => write!(f, "Code::Rhai({} bytes)", s.len()),
            Code::Wasm(b) => write!(f, "Code::Wasm({} bytes)", b.len()),
        }
    }
}

/// Which layer of the archive a script works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// The index file (`data.sah`).
    Sah,
    /// The data file (`data.saf`).
    Saf,
    /// One entry inside the archive.
    Entry,
}

impl Level {
    /// The number a WebAssembly `decode`/`encode` receives.
    pub fn code(self) -> i32 {
        match self {
            Level::Sah => 0,
            Level::Saf => 1,
            Level::Entry => 2,
        }
    }

    /// The name a Rhai `decode`/`encode` receives.
    pub fn name(self) -> &'static str {
        match self {
            Level::Sah => "sah",
            Level::Saf => "saf",
            Level::Entry => "entry",
        }
    }
}

/// A named parameter of a recipe step, or an extra field of an entry.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamValue {
    Str(String),
    Int(i64),
    Bytes(Vec<u8>),
}

impl std::fmt::Debug for ParamValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParamValue::Str(s) => write!(f, "Str({s:?})"),
            ParamValue::Int(i) => write!(f, "Int({i})"),
            // Byte parameters may be key-like: their length only.
            ParamValue::Bytes(b) => write!(f, "Bytes({} bytes)", b.len()),
        }
    }
}

/// The entry a script at [`Level::Entry`] works on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryMeta {
    pub name: String,
    pub path: String,
    pub offset: u64,
    pub size: u64,
    pub index: u64,
    pub extra: BTreeMap<String, ParamValue>,
}

static NO_PARAMS: BTreeMap<String, ParamValue> = BTreeMap::new();

/// Everything a script may see.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    /// The bytes the script decodes (the archive file, or the entry's stored bytes at [`Level::Entry`]).
    pub archive: &'a dyn ReadAt,
    pub file_name: &'a str,
    pub rel_path: &'a str,
    /// The user's keys, each with the role the recipe gives it.
    pub keys: &'a [(String, &'a [u8])],
    /// The paired file: the `data.saf` of a `data.sah`, or the other way round.
    pub companion: Option<&'a dyn ReadAt>,
    pub entry: Option<&'a EntryMeta>,
    pub params: &'a BTreeMap<String, ParamValue>,
    pub level: Level,
    /// The plaintext an `encode` turns back into stored bytes; `None` when decoding.
    pub input: Option<&'a dyn ReadAt>,
    /// Cipher primitives the host offers (AES, ChaCha, ...); `None` offers none.
    pub primitives: Option<&'a dyn Primitives>,
}

/// Cipher primitives the host offers to scripts, so this crate needs no cipher of its own. Scripts reach them with
/// Rhai's `bytes.apply(name, key_index, params)` or WebAssembly's `primitive` import; the host charges the I/O
/// budget (and, in Rhai, fuel) one per byte.
pub trait Primitives {
    /// Transforms `data` in place with the primitive called `name`, using `key` (the run's key the script named, if
    /// any) and `params` (IVs, nonces, counters; byte values at most [`MAX_PRIMITIVE_PARAM`] bytes). The error text is
    /// shown to the user only when the run holds no keys.
    fn apply(
        &self,
        name: &str,
        key: Option<&[u8]>,
        params: &[ParamValue],
        data: &mut [u8],
    ) -> Result<(), String>;
}

impl<'a> Inputs<'a> {
    /// Inputs with only the archive: no keys, companion, entry, parameters or plaintext.
    pub fn new(archive: &'a dyn ReadAt, level: Level) -> Self {
        Inputs {
            archive,
            file_name: "",
            rel_path: "",
            keys: &[],
            companion: None,
            entry: None,
            params: &NO_PARAMS,
            level,
            input: None,
            primitives: None,
        }
    }
}

/// What a script made.
pub enum Output {
    /// The plaintext (or, from `encode`, the stored bytes) for the level.
    Bytes(Zeroizing<Vec<u8>>),
    /// The output went to the sink given to [`decode`]: this many bytes.
    Streamed(u64),
    /// Named files, when the decoded result is not an archive container.
    Entries(Vec<(String, Vec<u8>)>),
}

impl std::fmt::Debug for Output {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Output::Bytes(b) => write!(f, "Bytes({} bytes)", b.len()),
            Output::Streamed(n) => write!(f, "Streamed({n} bytes)"),
            Output::Entries(e) => write!(f, "Entries({} entries)", e.len()),
        }
    }
}

/// How much one run of a script may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Deterministic work budget: `wasmi` fuel (about one unit per instruction, plus bytes moved by bulk-memory
    /// instructions, plus [`wasm::HOST_CALL_FUEL`] per host call), or [`rhai_host::FUEL_PER_OP`] per Rhai operation,
    /// [`rhai_host::ASK_FUEL`] per host round trip and one per byte a `Bytes` function touches. Host I/O (reads, output, entries) draws on a separate budget of
    /// `fuel * IO_BYTES_PER_FUEL` bytes. About 1 ns of work per unit; see `docs/script-abi.md`.
    pub fuel: u64,
    /// WebAssembly linear memory (and table) cap; also the bound on all Rhai values together: 3/4 for `Bytes`
    /// buffers, the rest for strings and other values (see `docs/script-abi.md`, Rhai memory).
    pub max_memory: usize,
    /// Most bytes a script may write when its output streams to a sink.
    pub max_output: u64,
    /// Most bytes held in memory: output without a sink, plus each entry's bytes, name and 128 bytes of bookkeeping.
    pub max_buffered: usize,
    pub max_entries: usize,
    /// A wall-clock safety net behind the fuel, for both languages despite the name (kept so callers compile):
    /// Rhai reads the clock every few operations, WebAssembly between fuel slices and in host calls that move 64 KiB
    /// or more or call a primitive.
    pub rhai_backstop: std::time::Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            fuel: 4_000_000_000,
            max_memory: 256 << 20,
            max_output: 4 << 30,
            max_buffered: 64 << 20,
            max_entries: 65_536,
            rhai_backstop: std::time::Duration::from_secs(30),
        }
    }
}

/// Why a script failed. Messages are sanitized and capped and never carry key bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptError {
    OutOfFuel,
    OutOfMemory,
    OutputTooLarge,
    /// The script broke a rule while running (a bad pointer, a runtime error, ...).
    Trap(String),
    /// The script is not acceptable: it does not compile, imports what it may not, lacks `decode`, ...
    Invalid(String),
    /// The script gave up, through `fail(msg)` or a nonzero result.
    Failed(String),
    /// Reading the inputs or writing the sink failed on the host side.
    Io(String),
    /// The isolated script host failed: it could not start, or the script broke its memory or time bound there.
    Host(String),
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScriptError::OutOfFuel => f.write_str("the script ran out of fuel"),
            ScriptError::OutOfMemory => f.write_str("the script used too much memory"),
            ScriptError::OutputTooLarge => f.write_str("the script's output is too large"),
            ScriptError::Trap(m) => write!(f, "the script trapped: {m}"),
            ScriptError::Invalid(m) => write!(f, "the script is invalid: {m}"),
            ScriptError::Failed(m) => write!(f, "the script failed: {m}"),
            ScriptError::Io(m) => write!(f, "input/output failed: {m}"),
            ScriptError::Host(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for ScriptError {}

/// Runs the script's `decode` on `inputs`. With a `sink`, its output streams there (up to [`Limits::max_output`])
/// and the result is [`Output::Streamed`]; without, it is buffered (up to [`Limits::max_buffered`]).
pub fn decode(
    code: Code<'_>,
    inputs: &Inputs<'_>,
    limits: &Limits,
    sink: Option<&mut dyn Write>,
) -> Result<Output, ScriptError> {
    run(code, "decode", inputs, limits, sink)
}

/// Runs the script's `encode`: `inputs.input` holds the plaintext, the result is the stored form.
pub fn encode(code: Code<'_>, inputs: &Inputs<'_>, limits: &Limits) -> Result<Output, ScriptError> {
    needs_input(inputs)?;
    run(code, "encode", inputs, limits, None)
}

/// [`encode`] with its output streamed to `sink` (up to [`Limits::max_output`]): the result is [`Output::Streamed`].
pub fn encode_to(
    code: Code<'_>,
    inputs: &Inputs<'_>,
    limits: &Limits,
    sink: &mut dyn Write,
) -> Result<Output, ScriptError> {
    needs_input(inputs)?;
    run(code, "encode", inputs, limits, Some(sink))
}

pub(crate) fn needs_input(inputs: &Inputs<'_>) -> Result<(), ScriptError> {
    match inputs.input {
        Some(_) => Ok(()),
        None => Err(ScriptError::Invalid(
            "encode needs the plaintext as input".into(),
        )),
    }
}

fn run(
    code: Code<'_>,
    func: &str,
    inputs: &Inputs<'_>,
    limits: &Limits,
    sink: Option<&mut dyn Write>,
) -> Result<Output, ScriptError> {
    match isolate::set()? {
        Isolation::InProcess => run_in_process(code, func, inputs, limits, sink),
        Isolation::Child(options) => {
            let func = if func == "encode" {
                ipc::Func::Encode
            } else {
                ipc::Func::Decode
            };
            match isolate::run(&options, code, func, inputs, limits, sink)? {
                isolate::Reply::Output(o) => Ok(o),
                isolate::Reply::HasEncode(_) => Err(ScriptError::Host(
                    "the script host answered out of turn".into(),
                )),
            }
        }
    }
}

pub(crate) fn run_in_process(
    code: Code<'_>,
    func: &str,
    inputs: &Inputs<'_>,
    limits: &Limits,
    sink: Option<&mut dyn Write>,
) -> Result<Output, ScriptError> {
    let inputs: Inputs<'_> = *inputs;
    let sink = sink.map(|s| -> &mut dyn Write { s });
    let session = host::Session::new(&inputs, limits, sink);
    match code {
        Code::Rhai(src) => rhai_host::run(src, func, session),
        Code::Wasm(bytes) => wasm::run(bytes, func, session),
    }
}

pub(crate) fn has_encode_in_process(code: Code<'_>) -> Result<bool, ScriptError> {
    match code {
        Code::Rhai(src) => rhai_host::has_encode(src),
        Code::Wasm(bytes) => wasm::check(bytes).map(|m| m.has_encode),
    }
}

/// Whether the script can encode (has `encode`); an invalid script is an error.
pub fn has_encode(code: Code<'_>) -> Result<bool, ScriptError> {
    match isolate::set()? {
        Isolation::InProcess => has_encode_in_process(code),
        Isolation::Child(options) => {
            let empty: &[u8] = &[];
            let inputs = Inputs::new(&empty, Level::Sah);
            let limits = Limits::default();
            match isolate::run(&options, code, ipc::Func::Check, &inputs, &limits, None)? {
                isolate::Reply::HasEncode(has) => Ok(has),
                isolate::Reply::Output(_) => Err(ScriptError::Host(
                    "the script host answered out of turn".into(),
                )),
            }
        }
    }
}

/// Compiles and validates the script without running any of it.
pub fn check(code: Code<'_>) -> Result<(), ScriptError> {
    has_encode(code).map(|_| ())
}
