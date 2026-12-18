//! Rhai scripts.
//!
//! A script defines `fn decode(level)` and may define `fn encode(level)`; `level` is `"sah"`, `"saf"` or `"entry"`.
//! Rhai is built without arrays, blobs, indexing and object maps (`no_index`, `no_object`), so a script holds only
//! numbers, booleans, characters, strings and `Bytes` handles; calls are written in function style (`len(b)`,
//! `xor(b, k)`; a variable passed first is changed in place). It runs with no module resolver, no `import`, `eval`,
//! `print`, `debug` or `sleep`, no clock, no closures, `Fn` or `curry`, an operation budget from the fuel, and caps
//! on call depth, expression depth, variables and string size chosen so that everything the script can hold fits in
//! [`Limits::max_memory`] (see [`live_values`] and [`string_cap`]).
//!
//! Functions it can call (`int` is Rhai's i64; a catchable error is thrown on a bad argument):
//!
//! - `archive_len()`, `companion_len()`, `input_len()` (-1 when absent); reading, keys, parameters and output go
//!   through `Bytes` (see `crate::rhai_bytes`).
//! - `key_count()`, `key_role(i)`; `name()`, `path()`; `entry_present()`, `entry_name()`, `entry_path()`,
//!   `entry_offset()`, `entry_size()`, `entry_index()` (`()` / -1 outside entry level); `fail(msg)` stops.
//! - `rotl8/rotr8`, `rotl32/rotr32`, `rotl64/rotr64(value, n)`.
//!
//! The script runs on its own thread (with a large stack) and reaches the inputs through a channel, so the host
//! keeps the borrowed inputs and any panic inside the engine ends as a [`ScriptError::Trap`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use rhai::{AST, Dynamic, Engine, EvalAltResult, OptimizationLevel, Position, Scope};
use zeroize::Zeroizing;

use crate::host::{Session, Src};
use crate::rhai_bytes::Shared;
use crate::{EntryMeta, Level, Limits, Output, ParamValue, ScriptError};

/// Fuel one Rhai operation costs (measured: about 100 ns for a simple statement, release build).
pub const FUEL_PER_OP: u64 = 100;
/// Fuel each round trip to the host costs on top of its bytes (a channel hop to the host thread and back).
pub const ASK_FUEL: u64 = 20_000;
/// Fuel for a host string copied into the script (`name()`, `param(..)`, ...), plus one per byte.
pub const HOST_STRING_FUEL: u64 = 500;
/// A longer source is refused before it is compiled.
pub const MAX_SOURCE_BYTES: usize = 1 << 20;
const STACK_BYTES: usize = 64 << 20;
/// Script function frames (Rhai counts the first call as level 1).
const MAX_CALL_DEPTH: usize = 8;
/// Expression depth per function body (each nesting of a call or operator takes about two).
const MAX_EXPR_DEPTH: usize = 32;
/// The longest string a script may make, when the budget allows it.
pub const MAX_STRING: usize = 2048;
/// A script whose string cap would fall below this is refused as too complex.
pub const MIN_STRING: usize = 64;
const MAX_FUNCTIONS: usize = 512;
/// The most arguments one call may pass: Rhai's search for a native function costs time that grows with the
/// argument count, outside the operation count.
pub const MAX_CALL_ARGS: usize = 16;
/// Variables per call frame (Rhai checks the count within the current function).
const MAX_VARIABLES: usize = 32;
/// What one live value costs beyond its string bytes: the reference-counted header of a string (40 bytes), or the
/// box of a `Bytes` handle, function pointer or range (at most 48).
pub const VALUE_HEADER: usize = 64;
/// Strings and other values get `max_memory / STRINGS_SHARE`; `Bytes` buffers get the rest ([`bytes_budget`]).
pub const STRINGS_SHARE: usize = 4;

pub(crate) type R<T> = Result<T, Box<EvalAltResult>>;

pub(crate) enum Req {
    Read(Src, u64, usize),
    /// Output (shared with the script: the host reads it before it answers, no copy).
    Write(Shared),
    Entry(String, Shared),
    /// A host cipher primitive: name, key index, parameters, and the data, sent and given back.
    Apply(String, Option<usize>, Vec<ParamValue>, Vec<u8>),
}

type Resp = Result<Vec<u8>, ScriptError>;

/// What the script thread knows of the inputs, owned.
pub(crate) struct Meta {
    pub(crate) keys: Vec<(String, Zeroizing<Vec<u8>>)>,
    /// Whether the run holds key material (see `Session::keyed`): then none of the script's text is shown.
    keyed: bool,
    name: String,
    path: String,
    pub(crate) entry: Option<EntryMeta>,
    pub(crate) params: BTreeMap<String, ParamValue>,
    level: Level,
    pub(crate) lens: [Option<u64>; 3],
}

impl Drop for Meta {
    /// Parameters and entry fields may be secrets: zeroed before they are freed (keys are `Zeroizing`).
    fn drop(&mut self) {
        for v in self.params.values_mut() {
            crate::host::wipe(std::slice::from_mut(v));
        }
        if let Some(e) = self.entry.as_mut() {
            for v in e.extra.values_mut() {
                crate::host::wipe(std::slice::from_mut(v));
            }
        }
    }
}

pub(crate) struct Ctx {
    pub(crate) meta: Meta,
    tx: Sender<Req>,
    rx: Receiver<Resp>,
    stop: RefCell<Option<ScriptError>>,
    budget: Rc<Budget>,
    /// The run's string cap: host strings longer than this are refused before they are copied.
    string_cap: usize,
}

impl Ctx {
    /// A host string for the script, refused (as Rhai refuses a long string) before it is copied.
    pub(crate) fn text(&self, s: &str) -> R<String> {
        if s.len() > self.string_cap {
            return Err(too_large());
        }
        self.budget
            .charge_fuel(HOST_STRING_FUEL.saturating_add(s.len() as u64));
        Ok(s.to_owned())
    }
}

/// The most values a run can hold at once when one function body keeps at most `pending` values waiting while it
/// evaluates another (see `pending`): per call frame (and the top level) its variables, the waiting values and
/// the one being made, and one more for an operation in flight (a value being copied or formatted).
pub fn live_values(pending: usize) -> usize {
    (MAX_CALL_DEPTH + 1)
        .saturating_mul(MAX_VARIABLES.saturating_add(pending).saturating_add(1))
        .saturating_add(1)
}

/// The string cap for a script that keeps at most `pending` values waiting, so that [`live_values`] values of at
/// most `3 * cap + VALUE_HEADER` bytes (a string with spare capacity, and the old buffer while it grows) fit in
/// `max_memory / STRINGS_SHARE`; `None` when that is under [`MIN_STRING`].
pub fn string_cap(limits: &Limits, pending: usize) -> Option<usize> {
    let per_value = limits.max_memory / STRINGS_SHARE / live_values(pending);
    let cap = per_value.saturating_sub(VALUE_HEADER) / 3;
    (cap >= MIN_STRING).then_some(cap.min(MAX_STRING))
}

/// The bytes all `Bytes` buffers of a run may hold together, their per-buffer overhead included.
pub fn bytes_budget(limits: &Limits) -> usize {
    limits.max_memory - limits.max_memory / STRINGS_SHARE
}

/// The most values one function body (or the top level) keeps waiting at once, from the shape of the code: along
/// every path from a statement down to a leaf, each call or operator holds the operands it has already worked out
/// (all but the one being worked out), a string literal holds what it has built so far, and a `for` or `switch`
/// holds the value it walks. Conditions, blocks and `&&`/`||` hold nothing.
fn pending(ast: &AST) -> usize {
    use rhai::{ASTNode, Expr, Stmt};
    // Per open node: what it holds per extra child (`None`: one in all), its children, the deepest below it.
    struct Open {
        holds: Option<bool>,
        children: usize,
        below: usize,
    }
    fn close(node: Open) -> usize {
        let held = match node.holds {
            None => 1,
            Some(true) => node.children.saturating_sub(1),
            Some(false) => 0,
        };
        held.saturating_add(node.below)
    }
    fn holds(node: &ASTNode<'_>) -> Option<bool> {
        match node {
            ASTNode::Expr(Expr::InterpolatedString(..)) => None,
            ASTNode::Expr(Expr::And(..) | Expr::Or(..) | Expr::Coalesce(..) | Expr::Stmt(..)) => {
                Some(false)
            }
            ASTNode::Expr(_) => Some(true),
            ASTNode::Stmt(Stmt::For(..) | Stmt::Switch(..)) => None,
            ASTNode::Stmt(Stmt::FnCall(..) | Stmt::Assignment(..) | Stmt::Var(..)) => Some(true),
            ASTNode::Stmt(_) => Some(false),
            // A node kind added later: assume it holds every operand.
            _ => Some(true),
        }
    }
    fn fold(open: &mut Vec<Open>, most: &mut usize) {
        if let Some(node) = open.pop() {
            let p = close(node);
            match open.last_mut() {
                Some(parent) => parent.below = parent.below.max(p),
                None => *most = (*most).max(p),
            }
        }
    }
    let mut open: Vec<Open> = Vec::new();
    let mut most = 0usize;
    ast.walk(&mut |path: &[ASTNode]| {
        while open.len() >= path.len() {
            fold(&mut open, &mut most);
        }
        if let Some(parent) = open.last_mut() {
            parent.children += 1;
        }
        if let Some(node) = path.last() {
            open.push(Open {
                holds: holds(node),
                children: 0,
                below: 0,
            });
        }
        true
    });
    while !open.is_empty() {
        fold(&mut open, &mut most);
    }
    most
}

/// The most arguments any call in the script passes. Rhai's search for a native function costs time that grows
/// with the argument count (measured: 28,000 arguments took 19 s for about 100 fuel), so calls are capped at
/// [`MAX_CALL_ARGS`].
fn most_args(ast: &AST) -> usize {
    use rhai::{ASTNode, Expr, Stmt};
    let mut most = 0usize;
    ast.walk(&mut |path: &[ASTNode]| {
        if let Some(ASTNode::Expr(Expr::FnCall(call, _)) | ASTNode::Stmt(Stmt::FnCall(call, _))) =
            path.last()
        {
            most = most.max(call.args.len());
        }
        true
    });
    most
}

/// The work a run has done beyond Rhai's own operation count, why it was stopped, and the bytes its `Bytes`
/// buffers may still take.
#[derive(Default)]
pub(crate) struct Budget {
    /// Fuel charged by helpers for the bytes they touch.
    extra: Cell<u64>,
    stopped: Cell<Option<&'static str>>,
    pub(crate) bytes_left: Cell<usize>,
}

const OUT_OF_FUEL: &str = "fuel";
const BACKSTOP: &str = "backstop";
/// Operations between looks at the clock (one look costs about as much as a cheap operation).
const CLOCK_EVERY: u64 = 16;

/// Rhai's (uncatchable) data-too-large error, which ends as [`ScriptError::OutOfMemory`].
pub(crate) fn too_large() -> Box<EvalAltResult> {
    EvalAltResult::ErrorDataTooLarge("Bytes".into(), Position::NONE).into()
}

impl Budget {
    /// Takes `n` bytes of the `Bytes` budget, or fails with [`too_large`].
    pub(crate) fn take_bytes(&self, n: usize) -> R<()> {
        let left = self.bytes_left.get();
        if n > left {
            return Err(too_large());
        }
        self.bytes_left.set(left - n);
        Ok(())
    }

    pub(crate) fn release(&self, n: usize) {
        self.bytes_left.set(self.bytes_left.get().saturating_add(n));
    }

    /// One fuel per byte a helper touches.
    pub(crate) fn charge(&self, bytes: usize) {
        self.charge_fuel(bytes as u64);
    }

    pub(crate) fn charge_fuel(&self, fuel: u64) {
        self.extra.set(self.extra.get().saturating_add(fuel));
    }
}

fn engine(limits: &Limits, budget: Rc<Budget>) -> Engine {
    let mut e = Engine::new();
    e.set_optimization_level(OptimizationLevel::None)
        .set_max_operations((limits.fuel / FUEL_PER_OP).max(1))
        .set_max_call_levels(MAX_CALL_DEPTH)
        .set_max_expr_depths(MAX_EXPR_DEPTH, MAX_EXPR_DEPTH)
        .set_max_string_size(MAX_STRING)
        .set_max_functions(MAX_FUNCTIONS)
        .set_max_variables(MAX_VARIABLES);
    // `Fn` and `curry` make function pointers holding a name or values outside the count.
    for symbol in ["eval", "print", "debug", "import", "export", "Fn", "curry"] {
        e.disable_symbol(symbol);
    }
    // A character stream holds a copy of its string (4 bytes a character) as a value of its own: refused.
    let refused = || -> Box<EvalAltResult> { "chars is not available".into() };
    e.register_fn("chars", move |_: &str| -> R<()> { Err(refused()) })
        .register_fn("chars", move |_: &str, _: i64| -> R<()> { Err(refused()) })
        .register_fn("chars", move |_: &str, _: i64, _: i64| -> R<()> {
            Err(refused())
        })
        .register_fn("chars", move |_: &str, _: std::ops::Range<i64>| -> R<()> {
            Err(refused())
        })
        .register_fn(
            "chars",
            move |_: &str, _: std::ops::RangeInclusive<i64>| -> R<()> { Err(refused()) },
        );
    e.on_print(|_| {}).on_debug(|_, _, _| {});
    // Rhai's own `sleep` would stall the host outside the fuel count; these take its place.
    e.register_fn("sleep", |_: i64| -> R<()> {
        Err("sleep is not available".into())
    });
    e.register_fn("sleep", |_: f64| -> R<()> {
        Err("sleep is not available".into())
    });
    let (fuel, backstop) = (limits.fuel, limits.rhai_backstop);
    let start = Instant::now();
    let b = Rc::clone(&budget);
    e.on_progress(move |ops| {
        let why = if ops
            .saturating_mul(FUEL_PER_OP)
            .saturating_add(b.extra.get())
            > fuel
        {
            OUT_OF_FUEL
        } else if ops % CLOCK_EVERY == 0 && start.elapsed() > backstop {
            BACKSTOP
        } else {
            return None;
        };
        b.stopped.set(Some(why));
        Some(Dynamic::UNIT)
    });
    budget.bytes_left.set(bytes_budget(limits));
    helpers(&mut e);
    e
}

/// Runs `f` on a thread with a large stack, so a deep parse or call cannot overflow the host's.
fn on_big_stack<T: Send>(
    f: impl FnOnce() -> Result<T, ScriptError> + Send,
) -> Result<T, ScriptError> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, f)
            .map_err(|e| {
                ScriptError::Io(format!("could not start the script thread ({})", e.kind()))
            })?
            .join()
            .unwrap_or_else(|_| Err(ScriptError::Trap("the script engine panicked".into())))
    })
}

/// Compiles `src` and works out its string cap under `limits`.
fn compile(engine: &Engine, src: &str, limits: &Limits) -> Result<(AST, usize), ScriptError> {
    if src.len() > MAX_SOURCE_BYTES {
        return Err(ScriptError::Invalid(format!(
            "the source is {} bytes, over the {MAX_SOURCE_BYTES}-byte cap",
            src.len()
        )));
    }
    let ast = engine.compile(src).map_err(|e| {
        ScriptError::Invalid(crate::text::sanitize(
            &format!("it does not compile: {e}"),
            std::iter::empty(),
        ))
    })?;
    if !has(&ast, "decode") {
        return Err(ScriptError::Invalid(
            "the script has no `fn decode(level)`".into(),
        ));
    }
    if most_args(&ast) > MAX_CALL_ARGS {
        return Err(ScriptError::Invalid(format!(
            "a call passes more than {MAX_CALL_ARGS} arguments"
        )));
    }
    let cap = string_cap(limits, pending(&ast)).ok_or_else(|| {
        ScriptError::Invalid(
            "it keeps too many values waiting at once for the memory limit (nest fewer calls)"
                .into(),
        )
    })?;
    Ok((ast, cap))
}

fn has(ast: &AST, name: &str) -> bool {
    ast.iter_functions()
        .any(|f| f.name == name && f.params.len() == 1)
}

pub(crate) fn has_encode(src: &str) -> Result<bool, ScriptError> {
    on_big_stack(|| {
        let limits = Limits::default();
        compile(&engine(&limits, Rc::default()), src, &limits).map(|(ast, _)| has(&ast, "encode"))
    })
}

/// Runs `func`. Messages the script wrote or chose are cleaned on the script thread (see [`clean`]); messages the
/// host writes reach the caller as they are.
pub(crate) fn run(src: &str, func: &str, mut session: Session<'_>) -> Result<Output, ScriptError> {
    let inputs = session.inputs;
    let meta = Meta {
        keys: inputs
            .keys
            .iter()
            .map(|(role, k)| (role.clone(), Zeroizing::new(k.to_vec())))
            .collect(),
        keyed: session.keyed(),
        name: inputs.file_name.to_owned(),
        path: inputs.rel_path.to_owned(),
        entry: inputs.entry.map(|e| EntryMeta {
            extra: owned(&e.extra),
            name: e.name.clone(),
            path: e.path.clone(),
            ..*e
        }),
        params: owned(inputs.params),
        level: inputs.level,
        lens: [Src::Archive, Src::Companion, Src::Input]
            .map(|s| session.source(s).map(|r| r.len())),
    };
    let limits = session.limits;
    let (req_tx, req_rx) = channel::<Req>();
    let (resp_tx, resp_rx) = channel::<Resp>();
    let result = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, move || {
                script(src, func, &limits, meta, req_tx, resp_rx)
            })
            .map_err(|e| {
                ScriptError::Io(format!("could not start the script thread ({})", e.kind()))
            })?;
        // Serves the script until it drops its end of the channel.
        for req in req_rx {
            let resp = serve(&mut session, req, limits.max_memory);
            if resp_tx.send(resp).is_err() {
                break;
            }
        }
        thread
            .join()
            .unwrap_or_else(|_| Err(ScriptError::Trap("the script engine panicked".into())))
    });
    result.and_then(|()| session.finish())
}

/// The script's copy of parameters or entry fields. A string longer than any string cap can never reach the
/// script, so it is not copied: a stand-in just over [`MAX_STRING`] bytes keeps it refused (as too large).
fn owned(values: &BTreeMap<String, ParamValue>) -> BTreeMap<String, ParamValue> {
    values
        .iter()
        .map(|(k, v)| {
            let v = match v {
                ParamValue::Str(s) if s.len() > MAX_STRING => {
                    ParamValue::Str(" ".repeat(MAX_STRING + 1))
                }
                other => other.clone(),
            };
            (k.clone(), v)
        })
        .collect()
}

fn serve(session: &mut Session<'_>, req: Req, cap: usize) -> Resp {
    match req {
        Req::Read(src, offset, len) => {
            let mut buf = vec![0u8; len.min(cap)];
            let n = session.read(src, offset, &mut buf)?;
            buf.truncate(n);
            Ok(buf)
        }
        Req::Write(data) => session.write(&data).map(|()| Vec::new()),
        Req::Entry(name, data) => session.add_entry(&name, &data).map(|()| Vec::new()),
        Req::Apply(name, key, mut params, data) => {
            // Zeroed on every path, the error path included.
            let mut data = Zeroizing::new(data);
            let done = session.apply(&name, key, &params, &mut data);
            crate::host::wipe(&mut params);
            done.map(|()| std::mem::take(&mut *data))
        }
    }
}

fn script(
    src: &str,
    func: &str,
    limits: &Limits,
    meta: Meta,
    tx: Sender<Req>,
    rx: Receiver<Resp>,
) -> Result<(), ScriptError> {
    let level = meta.level.name();
    let budget = Rc::new(Budget::default());
    let mut engine = engine(limits, Rc::clone(&budget));
    let (ast, cap) = compile(&engine, src, limits)?;
    if !has(&ast, func) {
        return Err(ScriptError::Invalid(format!(
            "the script has no `fn {func}(level)`"
        )));
    }
    engine.set_max_string_size(cap);
    strings(&mut engine, cap);
    let ctx = Rc::new(Ctx {
        meta,
        tx,
        rx,
        stop: RefCell::new(None),
        budget: Rc::clone(&budget),
        string_cap: cap,
    });
    capabilities(&mut engine, &ctx);
    crate::rhai_bytes::register(&mut engine, &ctx, &budget);
    let result = engine.call_fn::<Dynamic>(&mut Scope::new(), &ast, func, (level,));
    if let Some(e) = ctx.stop.borrow_mut().take() {
        return Err(e);
    }
    match budget.stopped.get() {
        Some(OUT_OF_FUEL) => Err(ScriptError::OutOfFuel),
        Some(_) => Err(ScriptError::Trap(format!(
            "it ran past the {}-second backstop",
            limits.rhai_backstop.as_secs()
        ))),
        None => result.map(|_| ()).map_err(|e| failed(&e, &ctx)),
    }
}

/// The [`ScriptError`] for an error out of the engine. A thrown value and the engine's own errors (which quote
/// names, values and indexes the script chose) are the script's text: cleaned.
fn failed(e: &EvalAltResult, ctx: &Ctx) -> ScriptError {
    match e {
        EvalAltResult::ErrorTooManyOperations(_) => ScriptError::OutOfFuel,
        EvalAltResult::ErrorDataTooLarge(..) => ScriptError::OutOfMemory,
        EvalAltResult::ErrorStackOverflow(_) => ScriptError::Trap("it called too deep".into()),
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => failed(inner, ctx),
        EvalAltResult::ErrorRuntime(v, _) => ScriptError::Failed(clean(ctx, v)),
        other => ScriptError::Trap(clean(ctx, other)),
    }
}

/// Text the script wrote or chose, safe to show: nothing of it when the run holds keys (see [`crate::text`]).
fn clean(ctx: &Ctx, v: &impl std::fmt::Display) -> String {
    if ctx.meta.keyed {
        return crate::text::WITHHELD.into();
    }
    crate::text::sanitize(&crate::text::bounded(v), std::iter::empty())
}

/// Stops the script with `e` (not catchable by its `try`).
fn halt(ctx: &Ctx, e: ScriptError) -> Box<EvalAltResult> {
    ctx.stop.borrow_mut().get_or_insert(e);
    EvalAltResult::ErrorTerminated(Dynamic::UNIT, Position::NONE).into()
}

/// Sends `req` to the host, for [`ASK_FUEL`]. A refused or failed primitive is an error the script may catch;
/// anything else (a reader or sink that failed, a cap, the budget) stops it, so neither a truncated input nor a
/// truncated output can pass for a finished decode.
pub(crate) fn ask(ctx: &Ctx, req: Req) -> R<Vec<u8>> {
    if let Some(e) = ctx.stop.borrow().clone() {
        return Err(halt(ctx, e));
    }
    ctx.budget.charge_fuel(ASK_FUEL);
    let catchable = matches!(req, Req::Apply(..));
    let gone = || halt(ctx, ScriptError::Trap("the host stopped serving".into()));
    ctx.tx.send(req).map_err(|_| gone())?;
    match ctx.rx.recv().map_err(|_| gone())? {
        Ok(bytes) => Ok(bytes),
        Err(ScriptError::Io(m)) if catchable => Err(m.into()),
        Err(e) => Err(halt(ctx, e)),
    }
}

/// A read's offset and length, checked: the input exists, neither is negative.
pub(crate) fn read_args(ctx: &Ctx, src: Src, offset: i64, len: i64) -> R<(u64, usize)> {
    if ctx.meta.lens.get(src as usize).copied().flatten().is_none() {
        return Err("there is no such input here".into());
    }
    let offset = u64::try_from(offset).map_err(|_| "a negative offset")?;
    let len = usize::try_from(len).map_err(|_| "a negative length")?;
    Ok((offset, len))
}

pub(crate) fn signed(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn capabilities(e: &mut Engine, ctx: &Rc<Ctx>) {
    for (name, src) in [
        ("archive", Src::Archive),
        ("companion", Src::Companion),
        ("input", Src::Input),
    ] {
        let c = Rc::clone(ctx);
        e.register_fn(format!("{name}_len"), move || {
            c.meta
                .lens
                .get(src as usize)
                .copied()
                .flatten()
                .map_or(-1, signed)
        });
    }
    let c = Rc::clone(ctx);
    e.register_fn("key_count", move || signed(c.meta.keys.len() as u64));
    let c = Rc::clone(ctx);
    e.register_fn("key_role", move |i: i64| -> R<String> {
        let k = usize::try_from(i)
            .ok()
            .and_then(|i| c.meta.keys.get(i))
            .ok_or("no such key")?;
        c.text(&k.0)
    });
    let c = Rc::clone(ctx);
    e.register_fn("name", move || c.text(&c.meta.name));
    let c = Rc::clone(ctx);
    e.register_fn("path", move || c.text(&c.meta.path));
    let c = Rc::clone(ctx);
    e.register_fn("entry_present", move || c.meta.entry.is_some());
    for (name, text) in [
        (
            "entry_name",
            (|m: &EntryMeta| m.name.as_str()) as fn(&EntryMeta) -> &str,
        ),
        ("entry_path", |m: &EntryMeta| m.path.as_str()),
    ] {
        let c = Rc::clone(ctx);
        e.register_fn(name, move || -> R<Dynamic> {
            match c.meta.entry.as_ref() {
                None => Ok(Dynamic::UNIT),
                Some(m) => c.text(text(m)).map(Dynamic::from),
            }
        });
    }
    for (name, num) in [
        (
            "entry_offset",
            (|m: &EntryMeta| m.offset) as fn(&EntryMeta) -> u64,
        ),
        ("entry_size", |m: &EntryMeta| m.size),
        ("entry_index", |m: &EntryMeta| m.index),
    ] {
        let c = Rc::clone(ctx);
        e.register_fn(name, move || {
            c.meta.entry.as_ref().map_or(-1, |m| signed(num(m)))
        });
    }
    let c = Rc::clone(ctx);
    e.register_fn("fail", move |msg: &str| -> R<()> {
        Err(halt(&c, ScriptError::Failed(clean(&c, &msg))))
    });
}

fn at(b: &[u8], offset: i64, width: usize) -> R<std::ops::Range<usize>> {
    let start = usize::try_from(offset).map_err(|_| "a negative offset")?;
    start
        .checked_add(width)
        .filter(|&end| end <= b.len())
        .map(|end| start..end)
        .ok_or_else(|| "an offset past the end of the bytes".into())
}

pub(crate) fn get(b: &[u8], offset: i64, width: usize, le: bool) -> R<i64> {
    let bytes = b.get(at(b, offset, width)?).unwrap_or_default();
    let mut v: u64 = 0;
    for i in 0..width {
        let byte = bytes
            .get(if le { width - 1 - i } else { i })
            .copied()
            .unwrap_or(0);
        v = (v << 8) | u64::from(byte);
    }
    Ok(v as i64)
}

pub(crate) fn set(b: &mut [u8], offset: i64, value: i64, width: usize, le: bool) -> R<()> {
    let r = at(b, offset, width)?;
    let bytes = b.get_mut(r).unwrap_or_default();
    let v = value as u64;
    for (i, byte) in bytes.iter_mut().enumerate() {
        let shift = 8 * if le { i } else { width - 1 - i };
        *byte = (v >> shift) as u8;
    }
    Ok(())
}

/// Rhai's string functions whose result can outgrow their input, with the result's size checked before it is
/// built (Rhai checks only after): `replace` can make cap x cap bytes, `pad` four bytes per character, case
/// changes three. `to_debug` of a string (escapes up to ten bytes a byte) is refused.
fn strings(e: &mut Engine, cap: usize) {
    use rhai::ImmutableString as S;
    fn fits(cap: usize, n: usize) -> R<()> {
        if n > cap { Err(too_large()) } else { Ok(()) }
    }
    fn replaced(cap: usize, s: &mut S, find: &str, with: &str) -> R<()> {
        let hits = s.matches(find).count();
        let n = (s.len() - hits * find.len()).saturating_add(hits.saturating_mul(with.len()));
        fits(cap, n)?;
        *s = s.replace(find, with).into();
        Ok(())
    }
    e.register_fn("replace", move |s: &mut S, f: &str, w: &str| {
        replaced(cap, s, f, w)
    })
    .register_fn("replace", move |s: &mut S, f: &str, w: char| {
        replaced(cap, s, f, w.encode_utf8(&mut [0; 4]))
    })
    .register_fn("replace", move |s: &mut S, f: char, w: &str| {
        replaced(cap, s, f.encode_utf8(&mut [0; 4]), w)
    })
    .register_fn("replace", move |s: &mut S, f: char, w: char| {
        replaced(
            cap,
            s,
            f.encode_utf8(&mut [0; 4]),
            w.encode_utf8(&mut [0; 4]),
        )
    });
    fn padded(cap: usize, s: &mut S, len: i64, with: &str) -> R<()> {
        let have = s.chars().count();
        let Ok(len) = usize::try_from(len) else {
            return Ok(());
        };
        if len <= have || with.is_empty() {
            return Ok(());
        }
        let widest = with.chars().map(char::len_utf8).max().unwrap_or(1);
        fits(
            cap,
            s.len().saturating_add((len - have).saturating_mul(widest)),
        )?;
        let mut out = s.to_string();
        out.extend(with.chars().cycle().take(len - have));
        *s = out.into();
        Ok(())
    }
    e.register_fn("pad", move |s: &mut S, len: i64, w: char| {
        padded(cap, s, len, w.encode_utf8(&mut [0; 4]))
    })
    .register_fn("pad", move |s: &mut S, len: i64, w: &str| {
        padded(cap, s, len, w)
    });
    fn cased(cap: usize, s: &str, upper: bool) -> R<String> {
        let wide = |c: char| -> usize {
            if upper {
                c.to_uppercase().map(char::len_utf8).sum()
            } else {
                c.to_lowercase().map(char::len_utf8).sum()
            }
        };
        fits(cap, s.chars().map(wide).sum())?;
        Ok(if upper {
            s.to_uppercase()
        } else {
            s.to_lowercase()
        })
    }
    e.register_fn("to_upper", move |s: &str| cased(cap, s, true))
        .register_fn("to_lower", move |s: &str| cased(cap, s, false))
        .register_fn("make_upper", move |s: &mut S| -> R<()> {
            *s = cased(cap, s, true)?.into();
            Ok(())
        })
        .register_fn("make_lower", move |s: &mut S| -> R<()> {
            *s = cased(cap, s, false)?.into();
            Ok(())
        })
        .register_fn("to_debug", |_: &str| -> R<()> {
            Err("to_debug of a string is not available".into())
        });
}

fn helpers(e: &mut Engine) {
    e.register_fn("rotl8", |x: i64, n: i64| {
        i64::from((x as u8).rotate_left((n & 7) as u32))
    });
    e.register_fn("rotr8", |x: i64, n: i64| {
        i64::from((x as u8).rotate_right((n & 7) as u32))
    });
    e.register_fn("rotl32", |x: i64, n: i64| {
        i64::from((x as u32).rotate_left((n & 31) as u32))
    });
    e.register_fn("rotr32", |x: i64, n: i64| {
        i64::from((x as u32).rotate_right((n & 31) as u32))
    });
    e.register_fn("rotl64", |x: i64, n: i64| {
        (x as u64).rotate_left((n & 63) as u32) as i64
    });
    e.register_fn("rotr64", |x: i64, n: i64| {
        (x as u64).rotate_right((n & 63) as u32) as i64
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_read_and_write_in_both_byte_orders() {
        let mut b = vec![0u8; 8];
        set(&mut b, 0, 0x0102_0304, 4, true).ok();
        assert_eq!(&b[..4], &[4, 3, 2, 1]);
        assert_eq!(get(&b, 0, 4, true).ok(), Some(0x0102_0304));
        assert_eq!(get(&b, 0, 4, false).ok(), Some(0x0403_0201));
        set(&mut b, 0, -1, 8, false).ok();
        assert_eq!(get(&b, 0, 8, true).ok(), Some(-1));
        assert!(get(&b, 5, 4, true).is_err());
        assert!(get(&b, -1, 2, true).is_err());
        assert!(set(&mut b, i64::MAX, 1, 8, true).is_err());
    }

    #[test]
    fn the_string_cap_keeps_every_live_value_within_its_share() {
        for max_memory in [1 << 20, 16 << 20, 256 << 20] {
            let limits = Limits {
                max_memory,
                ..Limits::default()
            };
            for pending in [0, 2, 10, 100] {
                if let Some(cap) = string_cap(&limits, pending) {
                    assert!(
                        live_values(pending) * (3 * cap + VALUE_HEADER)
                            <= max_memory / STRINGS_SHARE
                    );
                    assert!((MIN_STRING..=MAX_STRING).contains(&cap));
                }
            }
        }
        assert!(string_cap(&Limits::default(), 100_000).is_none());
    }
}
