//! WebAssembly scripts, run by the `wasmi` interpreter with fuel metering and store limits.
//!
//! # ABI
//!
//! The module exports `memory` and `decode(level: i32) -> i32` (0 for success; any other value is a failure, shown
//! as a fixed message without the number, since the number could carry key bytes), and
//! may export `encode(level: i32) -> i32`. `level` is 0 for `data.sah`, 1 for `data.saf`, 2 for an entry. It may
//! import only these functions, from the namespace `studio` (`ptr`/`len` are an `i32` address and byte count in the
//! module's memory; an out-of-range one traps):
//!
//! | function | returns |
//! |---|---|
//! | `archive_len() -> i64` | the length of the bytes to decode |
//! | `archive_read(offset: i64, ptr, len) -> i32` | bytes read (fewer at the end, 0 past it), or -1 on a negative offset; a failing reader stops the run (`Io`) |
//! | `companion_len() -> i64`, `companion_read(offset, ptr, len) -> i32` | the same for the paired file; -1 when there is none |
//! | `input_len() -> i64`, `input_read(offset, ptr, len) -> i32` | the same for the plaintext an `encode` works on; -1 in `decode` |
//! | `key_count() -> i32` | the number of keys |
//! | `key_len(i) -> i32` | key `i`'s length, -1 when there is no such key |
//! | `key_read(i, ptr, len) -> i32`, `key_role(i, ptr, len) -> i32` | copies up to `len` bytes of key `i` / its role; returns the full length or -1 |
//! | `name(ptr, len) -> i32`, `path(ptr, len) -> i32` | the file name / relative path (UTF-8), copied the same way |
//! | `entry_present() -> i32` | 1 at entry level, else 0 |
//! | `entry_offset() -> i64`, `entry_size() -> i64`, `entry_index() -> i64` | the entry's numbers, -1 when there is no entry |
//! | `entry_name(ptr, len) -> i32`, `entry_path(ptr, len) -> i32` | copied the same way, -1 when there is no entry |
//! | `entry_field_kind(nptr, nlen) -> i32`, `entry_field_read(nptr, nlen, ptr, len) -> i32` | an extra field of the entry, like a parameter |
//! | `param_kind(nptr, nlen) -> i32` | 0 absent, 1 string, 2 integer, 3 bytes |
//! | `param_len(nptr, nlen) -> i32`, `param_read(nptr, nlen, ptr, len) -> i32` | the value's bytes (UTF-8, 8-byte little-endian i64, raw), copied the same way; -1 when absent |
//! | `output_write(ptr, len) -> i32` | appends to the output; 0, or a trap past the output cap |
//! | `entry_add(nptr, nlen, ptr, len) -> i32` | adds a named entry instead of output; 0, or a trap |
//! | `primitive(nptr, nlen, key, pptr, plen, offset: i64, ptr, len) -> i32` | runs the host's cipher primitive named at `nptr` on `ptr..ptr+len` in place, with key `key` (-1 for none) and parameters `[bytes at pptr, offset]`; 0, or -1 when refused or it failed |
//! | `fail(ptr, len)` | stops with this message (capped and cleaned; withheld whole when the run has keys) |
//!
//! "Copied the same way": up to `len` bytes are written at `ptr`, and the full length is returned, so `len = 0`
//! asks for the length. Everything else (WASI, other namespaces, unknown names, wrong signatures) is refused.
//! A `start` function runs on the same fuel. Memory grows only up to [`crate::Limits::max_memory`]. Every host call
//! costs [`HOST_CALL_FUEL`] ([`HOST_ALLOC_FUEL`] when it reads a name or calls a primitive) on top of one fuel per
//! [`crate::IO_BYTES_PER_FUEL`] bytes it moves, and the module runs in slices of fuel with a look at the clock
//! between them, and in host calls that move [`CLOCK_BYTES`] or call a primitive: past
//! [`crate::Limits::rhai_backstop`] of wall time it stops (the same backstop as Rhai). Before compiling, a module is
//! refused when its operators, items or nesting would make compiling cost more memory than a fixed bound (see
//! [`MAX_OPERATORS`] and the caps beside it).

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;
use std::time::{Duration, Instant};

use wasmi::errors::HostError;
use wasmi::{
    Caller, CompilationMode, Config, CustomFuelCosts, EnforcedLimits, Engine, Error, ExternType,
    Linker, Module, Store, StoreLimits, StoreLimitsBuilder, TrapCode, TypedResumableCall, ValType,
};

use crate::ParamValue;
use crate::host::{Session, Src};
use crate::{Output, ScriptError};

/// A module larger than this is refused before it is parsed. Custom sections (debug info, names) take most of a
/// debug build and cost nothing to compile, so this stays well above [`MAX_LOADED_BYTES`].
pub const MAX_MODULE_BYTES: usize = 16 << 20;
pub use crate::scan::{
    MAX_CODE_BYTES, MAX_CONST_OPERATORS, MAX_ELEMENT_ITEMS, MAX_ITEMS, MAX_LOADED_BYTES,
    MAX_LOCALS, MAX_NESTING, MAX_OPERATORS, MAX_RESULTS, MAX_SEGMENT_ITEMS,
};
/// Bytes `memory.{copy,fill,init}` and `table.*` move per unit of fuel (`wasmi`'s default, 64, measured 5 to 8 ns
/// a unit; 8 keeps them near the fuel's 1 ns, also in a `start` function, which has no clock check).
const BYTES_COPIED_PER_FUEL: u32 = 8;
/// A host call that moves this many bytes or more looks at the clock.
pub const CLOCK_BYTES: usize = 64 << 10;
/// The import namespace.
pub const NAMESPACE: &str = "studio";

const I32: ValType = ValType::I32;
const I64: ValType = ValType::I64;

/// Every import a module may have: name, parameters, results.
const IMPORTS: &[(&str, &[ValType], &[ValType])] = &[
    ("archive_len", &[], &[I64]),
    ("archive_read", &[I64, I32, I32], &[I32]),
    ("companion_len", &[], &[I64]),
    ("companion_read", &[I64, I32, I32], &[I32]),
    ("input_len", &[], &[I64]),
    ("input_read", &[I64, I32, I32], &[I32]),
    ("key_count", &[], &[I32]),
    ("key_len", &[I32], &[I32]),
    ("key_read", &[I32, I32, I32], &[I32]),
    ("key_role", &[I32, I32, I32], &[I32]),
    ("name", &[I32, I32], &[I32]),
    ("path", &[I32, I32], &[I32]),
    ("entry_present", &[], &[I32]),
    ("entry_offset", &[], &[I64]),
    ("entry_size", &[], &[I64]),
    ("entry_index", &[], &[I64]),
    ("entry_name", &[I32, I32], &[I32]),
    ("entry_path", &[I32, I32], &[I32]),
    ("entry_field_kind", &[I32, I32], &[I32]),
    ("entry_field_read", &[I32, I32, I32, I32], &[I32]),
    ("param_kind", &[I32, I32], &[I32]),
    ("param_len", &[I32, I32], &[I32]),
    ("param_read", &[I32, I32, I32, I32], &[I32]),
    ("output_write", &[I32, I32], &[I32]),
    ("entry_add", &[I32, I32, I32, I32], &[I32]),
    ("fail", &[I32, I32], &[]),
    (
        "primitive",
        &[I32, I32, I32, I32, I32, I64, I32, I32],
        &[I32],
    ),
];

/// What [`check`] learned of a valid module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModuleInfo {
    pub has_encode: bool,
}

/// A script's stop, carried through `wasmi` as a host error.
#[derive(Debug)]
struct Stop(ScriptError);

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl HostError for Stop {}

fn stop(e: ScriptError) -> Error {
    Error::host(Stop(e))
}

fn trap(why: &str) -> Error {
    stop(ScriptError::Trap(why.into()))
}

struct State<'s> {
    session: Session<'s>,
    limits: StoreLimits,
    /// Host-call fuel the current slice could not pay (see [`pay`]).
    debt: u64,
    started: Instant,
    backstop: Duration,
}

type Call<'c, 's> = Caller<'c, State<'s>>;

fn engine() -> Engine {
    let mut config = Config::default();
    config
        .consume_fuel(true)
        .compilation_mode(CompilationMode::Eager)
        .ignore_custom_sections(true)
        // Constant expressions of one constant: the extended form lets one expression run to millions of operators.
        .wasm_extended_const(false)
        .fuel_cost(CustomFuelCosts {
            bytes_copied_per_fuel: BYTES_COPIED_PER_FUEL,
            // wasmi's defaults; compilation is eager, so these are never charged at run time.
            fuel_per_bytes_translated: 7,
            fuel_per_bytes_validated: 2,
        })
        .enforced_limits(EnforcedLimits::strict())
        .wasm_multi_memory(false)
        .wasm_memory64(false);
    Engine::new(&config)
}

/// Validates the module: size, structure, imports, and exports.
pub fn check(bytes: &[u8]) -> Result<ModuleInfo, ScriptError> {
    load(&engine(), bytes).map(|(_, info)| info)
}

fn load(engine: &Engine, bytes: &[u8]) -> Result<(Module, ModuleInfo), ScriptError> {
    if bytes.len() > MAX_MODULE_BYTES {
        return Err(ScriptError::Invalid(format!(
            "the module is {} bytes, over the {MAX_MODULE_BYTES}-byte cap",
            bytes.len()
        )));
    }
    crate::scan::scan(bytes)?;
    let module = Module::new(engine, bytes).map_err(|e| {
        ScriptError::Invalid(crate::text::sanitize(
            &format!("not a valid module: {e}"),
            std::iter::empty(),
        ))
    })?;
    for import in module.imports() {
        let known = IMPORTS.iter().find(|(name, _, _)| *name == import.name());
        let fits = match (import.module(), known, import.ty()) {
            (NAMESPACE, Some((_, params, results)), ExternType::Func(ty)) => {
                ty.params() == *params && ty.results() == *results
            }
            _ => false,
        };
        if !fits {
            return Err(ScriptError::Invalid(crate::text::sanitize(
                &format!(
                    "the module may not import {}::{}",
                    import.module(),
                    import.name()
                ),
                std::iter::empty(),
            )));
        }
    }
    let mut info = ModuleInfo { has_encode: false };
    let mut has = (false, false);
    for export in module.exports() {
        match (export.name(), export.ty()) {
            ("memory", ExternType::Memory(_)) => has.0 = true,
            (name @ ("decode" | "encode"), ExternType::Func(ty)) => {
                if ty.params() != [I32] || ty.results() != [I32] {
                    return Err(ScriptError::Invalid(format!(
                        "`{name}` must be (i32) -> i32"
                    )));
                }
                if name == "decode" {
                    has.1 = true;
                } else {
                    info.has_encode = true;
                }
            }
            _ => {}
        }
    }
    match has {
        (false, _) => Err(ScriptError::Invalid(
            "the module does not export `memory`".into(),
        )),
        (_, false) => Err(ScriptError::Invalid(
            "the module does not export `decode`".into(),
        )),
        _ => Ok((module, info)),
    }
}

/// Fuel every host call costs on top of the bytes it moves: a call does tens of nanoseconds of host work, so a loop
/// of calls must still end near the fuel's 1 ns a unit.
pub const HOST_CALL_FUEL: u64 = 1_000;
/// Fuel for a host call that allocates (a name read from the module, a copied value) or crosses to a primitive.
pub const HOST_ALLOC_FUEL: u64 = 5_000;
/// Fuel handed to the module at a time; between slices the host checks the clock (see [`crate::Limits`]).
const SLICE_FUEL: u64 = 10_000_000;

pub(crate) fn run(bytes: &[u8], func: &str, session: Session<'_>) -> Result<Output, ScriptError> {
    let started = Instant::now();
    let engine = engine();
    let (module, info) = load(&engine, bytes)?;
    if func == "encode" && !info.has_encode {
        return Err(ScriptError::Invalid("the module has no `encode`".into()));
    }
    let level = session.inputs.level.code();
    let (fuel, backstop) = (session.limits.fuel, session.limits.rhai_backstop);
    let limits = StoreLimitsBuilder::new()
        .memory_size(session.limits.max_memory)
        // A table element is 8 bytes: this keeps a full table at an eighth of `max_memory`.
        .table_elements(session.limits.max_memory / 64)
        .instances(1)
        .tables(1)
        .memories(1)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(
        &engine,
        State {
            session,
            limits,
            debt: 0,
            started,
            backstop,
        },
    );
    store.limiter(|state| &mut state.limits);
    let fuel_error = |e: Error| ScriptError::Trap(e.to_string());
    // shortcut: a `start` function runs on the whole fuel with no clock check between instructions (wasmi starts it
    // in one call); fuel bounds its own work and host calls look at the clock as in `decode`.
    store.set_fuel(fuel).map_err(fuel_error)?;
    let linker =
        linker(&engine).map_err(|e| ScriptError::Trap(format!("host setup failed: {e}")))?;
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| failure(&store, &e))?;
    let entry = instance
        .get_typed_func::<i32, i32>(&store, func)
        .map_err(|_| ScriptError::Invalid(format!("the module has no `{func}`")))?;
    let mut left = store
        .get_fuel()
        .map_err(fuel_error)?
        .saturating_sub(std::mem::take(&mut store.data_mut().debt));
    let slice = left.min(SLICE_FUEL);
    left -= slice;
    store.set_fuel(slice).map_err(fuel_error)?;
    let mut call = entry
        .call_resumable(&mut store, level)
        .map_err(|e| failure(&store, &e))?;
    let code = loop {
        match call {
            TypedResumableCall::Finished(code) => break code,
            TypedResumableCall::HostTrap(t) => return Err(failure(&store, t.host_error())),
            TypedResumableCall::OutOfFuel(paused) => {
                left = left.saturating_add(store.get_fuel().map_err(fuel_error)?);
                let debt = std::mem::take(&mut store.data_mut().debt);
                left = left.checked_sub(debt).ok_or(ScriptError::OutOfFuel)?;
                if started.elapsed() > backstop {
                    return Err(past(backstop));
                }
                let need = paused.required_fuel();
                let slice = need.max(SLICE_FUEL).min(left);
                if slice < need {
                    return Err(ScriptError::OutOfFuel);
                }
                left -= slice;
                store.set_fuel(slice).map_err(fuel_error)?;
                call = paused.resume(&mut store).map_err(|e| failure(&store, &e))?;
            }
        }
    };
    if code != 0 {
        // The code is the script's choice and could carry key bytes: never shown.
        return Err(ScriptError::Failed(format!(
            "{func} returned a nonzero code"
        )));
    }
    store.into_data().session.finish()
}

fn past(backstop: Duration) -> ScriptError {
    ScriptError::Trap(format!(
        "it ran past the {}-second backstop",
        backstop.as_secs()
    ))
}

/// Charges fuel for `bytes` a host call moved, one per [`crate::IO_BYTES_PER_FUEL`], and stops the run past the
/// backstop when the call moved [`CLOCK_BYTES`] or more, or `look` asks (a primitive's time is the host's).
fn moved(c: &mut Call<'_, '_>, bytes: usize, look: bool) -> Result<(), Error> {
    pay(c, bytes as u64 / crate::IO_BYTES_PER_FUEL)?;
    let state = c.data();
    if (look || bytes >= CLOCK_BYTES) && state.started.elapsed() > state.backstop {
        return Err(stop(past(state.backstop)));
    }
    Ok(())
}

/// The [`ScriptError`] for an error out of `wasmi`.
fn failure(store: &Store<State<'_>>, e: &Error) -> ScriptError {
    if let Some(Stop(err)) = e.downcast_ref::<Stop>() {
        return err.clone();
    }
    match e.as_trap_code() {
        Some(TrapCode::OutOfFuel) => return ScriptError::OutOfFuel,
        Some(TrapCode::GrowthOperationLimited) => return ScriptError::OutOfMemory,
        // The engine's own fixed wording, nothing the script chose.
        Some(code) => return ScriptError::Trap(code.to_string()),
        None => {}
    }
    let text = e.to_string();
    if text.contains("resource limiter denied") || text.contains("out of bounds memory growth") {
        return ScriptError::OutOfMemory;
    }
    ScriptError::Trap(store.data().session.sanitize(&text))
}

/// Charges a host call's flat fuel. What the current slice cannot pay becomes a debt, paid from the next slice
/// (the module stops for fuel at its next instruction).
fn pay(c: &mut Call<'_, '_>, cost: u64) -> Result<(), Error> {
    let have = c.get_fuel()?;
    c.set_fuel(have.saturating_sub(cost))?;
    if cost > have {
        let state = c.data_mut();
        state.debt = state.debt.saturating_add(cost - have);
    }
    Ok(())
}

fn memory<'c, 's>(
    caller: &'c mut Call<'_, 's>,
) -> Result<(&'c mut [u8], &'c mut State<'s>), Error> {
    let memory = caller
        .get_export("memory")
        .and_then(|e| e.into_memory())
        .ok_or_else(|| trap("the module has no memory"))?;
    Ok(memory.data_and_store_mut(caller))
}

/// `ptr..ptr + len` in a memory of `size` bytes, or a trap.
fn range(ptr: i32, len: i32, size: usize) -> Result<Range<usize>, Error> {
    let start = ptr as u32 as usize;
    let len = usize::try_from(len).map_err(|_| trap("a negative length"))?;
    start
        .checked_add(len)
        .filter(|&end| end <= size)
        .map(|end| start..end)
        .ok_or_else(|| trap("a pointer out of the module's memory"))
}

fn slice(mem: &mut [u8], ptr: i32, len: i32) -> Result<&mut [u8], Error> {
    let r = range(ptr, len, mem.len())?;
    mem.get_mut(r)
        .ok_or_else(|| trap("a pointer out of the module's memory"))
}

/// Copies up to `len` bytes of the value `pick` finds to `ptr`, without copying it first; the full length, or -1
/// when there is none.
fn copy_out(
    caller: &mut Call<'_, '_>,
    ptr: i32,
    len: i32,
    pick: impl for<'a> FnOnce(&'a Session<'_>) -> Option<Cow<'a, [u8]>>,
) -> Result<i32, Error> {
    pay(caller, HOST_CALL_FUEL)?;
    let (mem, state) = memory(caller)?;
    let dst = slice(mem, ptr, len)?;
    let Some(value) = pick(&state.session) else {
        return Ok(-1);
    };
    let n = dst.len().min(value.len());
    let full = value.len();
    if let (Some(d), Some(v)) = (dst.get_mut(..n), value.get(..n)) {
        d.copy_from_slice(v);
    }
    drop(value);
    state.session.charge(full).map_err(stop)?;
    moved(caller, n, false)?;
    i32::try_from(full).map_err(|_| trap("a value longer than 2 GiB"))
}

/// A read. An absent input or a negative offset is -1 for the module to handle; a failing reader stops the run, so
/// a decode cannot pass on truncated input.
fn read(
    caller: &mut Call<'_, '_>,
    src: Src,
    offset: i64,
    ptr: i32,
    len: i32,
) -> Result<i32, Error> {
    pay(caller, HOST_CALL_FUEL)?;
    let (mem, state) = memory(caller)?;
    let dst = slice(mem, ptr, len)?;
    let Ok(offset) = u64::try_from(offset) else {
        return Ok(-1);
    };
    if state.session.source(src).is_none() {
        return Ok(-1);
    }
    let n = state.session.read(src, offset, dst).map_err(stop)?;
    moved(caller, n, false)?;
    i32::try_from(n).map_err(|_| trap("a read over 2 GiB"))
}

fn len_of(c: &mut Call<'_, '_>, src: Src) -> Result<i64, Error> {
    pay(c, HOST_CALL_FUEL)?;
    Ok(c.data()
        .session
        .source(src)
        .map_or(-1, |s| i64::try_from(s.len()).unwrap_or(i64::MAX)))
}

/// A name in the module's memory (charged as an allocating call).
fn name_at(caller: &mut Call<'_, '_>, ptr: i32, len: i32) -> Result<String, Error> {
    pay(caller, HOST_ALLOC_FUEL)?;
    let (mem, _) = memory(caller)?;
    let bytes = slice(mem, ptr, len)?;
    if bytes.len() > crate::host::MAX_ENTRY_NAME {
        return Err(trap("a name longer than the name cap"));
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| trap("a name that is not UTF-8"))
}

fn value_bytes(v: &ParamValue) -> Cow<'_, [u8]> {
    match v {
        ParamValue::Str(s) => Cow::Borrowed(s.as_bytes()),
        ParamValue::Int(i) => Cow::Owned(i.to_le_bytes().to_vec()),
        ParamValue::Bytes(b) => Cow::Borrowed(b),
    }
}

fn kind(v: Option<&ParamValue>) -> i32 {
    match v {
        None => 0,
        Some(ParamValue::Str(_)) => 1,
        Some(ParamValue::Int(_)) => 2,
        Some(ParamValue::Bytes(_)) => 3,
    }
}

fn param<'a>(s: &'a Session<'_>, name: &str) -> Option<&'a ParamValue> {
    s.inputs.params.get(name)
}

fn field<'a>(s: &'a Session<'_>, name: &str) -> Option<&'a ParamValue> {
    s.inputs.entry.and_then(|e| e.extra.get(name))
}

/// Key `i`'s role and bytes, borrowed (no copy).
fn key<'a>(s: &'a Session<'_>, i: i32) -> Option<(&'a str, &'a [u8])> {
    let (role, key) = s.inputs.keys.get(usize::try_from(i).ok()?)?;
    Some((role.as_str(), *key))
}

fn entry_num(c: &mut Call<'_, '_>, f: impl Fn(&crate::EntryMeta) -> u64) -> Result<i64, Error> {
    pay(c, HOST_CALL_FUEL)?;
    Ok(c.data()
        .session
        .inputs
        .entry
        .map_or(-1, |e| i64::try_from(f(e)).unwrap_or(i64::MAX)))
}

fn len32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn borrowed(b: &[u8]) -> Option<Cow<'_, [u8]>> {
    Some(Cow::Borrowed(b))
}

fn linker<'s>(engine: &Engine) -> Result<Linker<State<'s>>, Error> {
    let mut l = Linker::<State<'s>>::new(engine);
    let ns = NAMESPACE;
    for (name, src) in [
        ("archive", Src::Archive),
        ("companion", Src::Companion),
        ("input", Src::Input),
    ] {
        l.func_wrap(ns, &format!("{name}_len"), move |mut c: Call<'_, '_>| {
            len_of(&mut c, src)
        })?;
        l.func_wrap(
            ns,
            &format!("{name}_read"),
            move |mut c: Call<'_, '_>, o: i64, p: i32, n: i32| read(&mut c, src, o, p, n),
        )?;
    }
    l.func_wrap(ns, "key_count", |mut c: Call<'_, '_>| {
        pay(&mut c, HOST_CALL_FUEL)?;
        Ok(len32(c.data().session.inputs.keys.len()))
    })?;
    l.func_wrap(ns, "key_len", |mut c: Call<'_, '_>, i: i32| {
        pay(&mut c, HOST_CALL_FUEL)?;
        Ok(key(&c.data().session, i).map_or(-1, |(_, k)| len32(k.len())))
    })?;
    l.func_wrap(
        ns,
        "key_read",
        |mut c: Call<'_, '_>, i: i32, p: i32, n: i32| {
            copy_out(&mut c, p, n, |s| key(s, i).and_then(|(_, k)| borrowed(k)))
        },
    )?;
    l.func_wrap(
        ns,
        "key_role",
        |mut c: Call<'_, '_>, i: i32, p: i32, n: i32| {
            copy_out(&mut c, p, n, |s| {
                key(s, i).and_then(|(r, _)| borrowed(r.as_bytes()))
            })
        },
    )?;
    l.func_wrap(ns, "name", |mut c: Call<'_, '_>, p: i32, n: i32| {
        copy_out(&mut c, p, n, |s| borrowed(s.inputs.file_name.as_bytes()))
    })?;
    l.func_wrap(ns, "path", |mut c: Call<'_, '_>, p: i32, n: i32| {
        copy_out(&mut c, p, n, |s| borrowed(s.inputs.rel_path.as_bytes()))
    })?;
    l.func_wrap(ns, "entry_present", |mut c: Call<'_, '_>| {
        pay(&mut c, HOST_CALL_FUEL)?;
        Ok(i32::from(c.data().session.inputs.entry.is_some()))
    })?;
    l.func_wrap(ns, "entry_offset", |mut c: Call<'_, '_>| {
        entry_num(&mut c, |e| e.offset)
    })?;
    l.func_wrap(ns, "entry_size", |mut c: Call<'_, '_>| {
        entry_num(&mut c, |e| e.size)
    })?;
    l.func_wrap(ns, "entry_index", |mut c: Call<'_, '_>| {
        entry_num(&mut c, |e| e.index)
    })?;
    l.func_wrap(ns, "entry_name", |mut c: Call<'_, '_>, p: i32, n: i32| {
        copy_out(&mut c, p, n, |s| {
            s.inputs.entry.and_then(|e| borrowed(e.name.as_bytes()))
        })
    })?;
    l.func_wrap(ns, "entry_path", |mut c: Call<'_, '_>, p: i32, n: i32| {
        copy_out(&mut c, p, n, |s| {
            s.inputs.entry.and_then(|e| borrowed(e.path.as_bytes()))
        })
    })?;
    l.func_wrap(
        ns,
        "entry_field_kind",
        |mut c: Call<'_, '_>, np: i32, nl: i32| {
            let name = name_at(&mut c, np, nl)?;
            Ok(kind(field(&c.data().session, &name)))
        },
    )?;
    l.func_wrap(
        ns,
        "entry_field_read",
        |mut c: Call<'_, '_>, np: i32, nl: i32, p: i32, n: i32| {
            let name = name_at(&mut c, np, nl)?;
            copy_out(&mut c, p, n, |s| field(s, &name).map(value_bytes))
        },
    )?;
    l.func_wrap(ns, "param_kind", |mut c: Call<'_, '_>, np: i32, nl: i32| {
        let name = name_at(&mut c, np, nl)?;
        Ok(kind(param(&c.data().session, &name)))
    })?;
    l.func_wrap(ns, "param_len", |mut c: Call<'_, '_>, np: i32, nl: i32| {
        let name = name_at(&mut c, np, nl)?;
        let len = param(&c.data().session, &name).map(|v| value_bytes(v).len());
        Ok(len.map_or(-1, len32))
    })?;
    l.func_wrap(
        ns,
        "param_read",
        |mut c: Call<'_, '_>, np: i32, nl: i32, p: i32, n: i32| {
            let name = name_at(&mut c, np, nl)?;
            copy_out(&mut c, p, n, |s| param(s, &name).map(value_bytes))
        },
    )?;
    l.func_wrap(ns, "output_write", |mut c: Call<'_, '_>, p: i32, n: i32| {
        pay(&mut c, HOST_CALL_FUEL)?;
        let (mem, state) = memory(&mut c)?;
        let data = slice(mem, p, n)?;
        state.session.write(data).map_err(stop)?;
        let len = data.len();
        moved(&mut c, len, false)?;
        Ok(0i32)
    })?;
    l.func_wrap(
        ns,
        "entry_add",
        |mut c: Call<'_, '_>, np: i32, nl: i32, p: i32, n: i32| {
            let name = name_at(&mut c, np, nl)?;
            let (mem, state) = memory(&mut c)?;
            let data = slice(mem, p, n)?;
            state.session.add_entry(&name, data).map_err(stop)?;
            let len = data.len();
            moved(&mut c, len, false)?;
            Ok(0i32)
        },
    )?;
    l.func_wrap(
        ns,
        "primitive",
        |mut c: Call<'_, '_>,
         np: i32,
         nl: i32,
         key: i32,
         pp: i32,
         pl: i32,
         offset: i64,
         p: i32,
         n: i32|
         -> Result<i32, Error> {
            let name = name_at(&mut c, np, nl)?;
            let (mem, state) = memory(&mut c)?;
            let iv = slice(mem, pp, pl)?;
            if iv.len() > crate::host::MAX_PRIMITIVE_PARAM {
                return Err(trap("a primitive parameter longer than its cap"));
            }
            let mut params = [ParamValue::Bytes(iv.to_vec()), ParamValue::Int(offset)];
            let data = slice(mem, p, n)?;
            let len = data.len();
            let done = state
                .session
                .apply(&name, usize::try_from(key).ok(), &params, data);
            crate::host::wipe(&mut params);
            moved(&mut c, len, true)?;
            match done {
                Ok(()) => Ok(0),
                Err(ScriptError::Io(_)) => Ok(-1),
                Err(e) => Err(stop(e)),
            }
        },
    )?;
    l.func_wrap(
        ns,
        "fail",
        |mut c: Call<'_, '_>, p: i32, n: i32| -> Result<(), Error> {
            pay(&mut c, HOST_CALL_FUEL)?;
            let (mem, state) = memory(&mut c)?;
            let r = range(p, n.min(4096), mem.len())?;
            let msg = String::from_utf8_lossy(mem.get(r).unwrap_or_default()).into_owned();
            Err(stop(ScriptError::Failed(state.session.sanitize(&msg))))
        },
    )?;
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_checked_against_the_memory() {
        assert!(range(0, 10, 10).is_ok());
        assert!(range(1, 10, 10).is_err());
        assert!(range(-1, 1, 10).is_err());
        assert!(range(0, -1, 10).is_err());
        assert!(range(i32::MAX, i32::MAX, usize::MAX).is_ok());
    }
}
