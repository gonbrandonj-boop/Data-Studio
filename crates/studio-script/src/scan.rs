//! A WebAssembly module's compile cost, read before `wasmi` compiles it.
//!
//! `wasmi` keeps a record of every operator it reads (code and constant expressions), every element item and
//! every item of a section, at many times the bytes it was read from. Rather than refuse shapes one by one, the
//! scan counts all of them across the whole module (every section, repeated sections included) against fixed
//! caps, so the compile peak is bounded by construction: at most [`MAX_OPERATORS`] times the worst measured
//! cost of an operator unit, plus about three times the [`MAX_LOADED_BYTES`] of everything else. An operator that
//! moves values weighs one unit plus one per value it moves: a branch, `else`, `end` or `return` copies the
//! target's results, a call its parameters and results, a `br_table` its results once per target (`wasmi` emits a
//! copy per value moved). `wasmparser` reads with bounded LEB128s and returns errors, never panics, on malformed
//! input.

use std::fmt;

use wasmparser::{
    BinaryReader, BlockType, ConstExpr, DataKind, ElementItems, ElementKind, FunctionBody,
    Operator, OperatorsReader, Parser, Payload, TableInit, TypeRef,
};

use crate::ScriptError;

/// The most bytes of code (all code sections together). Real decryptors are far smaller (the test fixture: 53 KiB
/// in release, 165 KiB unoptimised; 26,890 and 75,432 operator units).
pub const MAX_CODE_BYTES: usize = 2 << 20;
/// The most bytes of all sections but custom ones (debug info and names are skipped, not compiled).
pub const MAX_LOADED_BYTES: usize = 8 << 20;
/// The most operator units in the module: every operator of every function body and constant expression, each
/// weighted by the values it moves (see the module docs), and every element item. See `docs/script-abi.md` for the
/// measured cost of a unit and the test fixture's counts.
pub const MAX_OPERATORS: u64 = 512 * 1024;
/// The most results of a function or block type (and parameters of a block type): every branch to a label copies its
/// values. Compilers use 0 or 1.
pub const MAX_RESULTS: u32 = 4;
/// The most locals all functions declare together; each costs compile time when its function is translated.
pub const MAX_LOCALS: u64 = 1 << 20;
/// The most operators in one constant expression, its `end` included (compilers emit 2: a constant and `end`).
pub const MAX_CONST_OPERATORS: u64 = 16;
/// The most items in one element segment, and in all of them.
pub const MAX_SEGMENT_ITEMS: u64 = 64 * 1024;
pub const MAX_ELEMENT_ITEMS: u64 = 256 * 1024;
/// A function whose blocks (`block`, `loop`, `if`) nest deeper than this is refused; the compiler keeps about 160
/// bytes per open block. Compilers nest a block per `match` arm (the fixture: 58 deep).
pub const MAX_NESTING: usize = 4096;
/// The most items (types, imports, exports, ...) one section may declare; `wasmi`'s strict limits already cap
/// functions (10,000), globals (1,000) and segments (1,000).
pub const MAX_ITEMS: u32 = 10_000;
/// The most parameters or results of a function type (`wasmi`'s strict limit, checked here before it reads them).
const MAX_PARAMS: u32 = 32;

fn invalid(why: impl fmt::Display) -> ScriptError {
    ScriptError::Invalid(why.to_string())
}

fn not_valid(e: &dyn fmt::Display) -> ScriptError {
    ScriptError::Invalid(crate::text::sanitize(
        &format!("not a valid module: {e}"),
        std::iter::empty(),
    ))
}

/// What the module has used of the caps so far.
#[derive(Default)]
struct Totals {
    operators: u64,
    element_items: u64,
    code_bytes: usize,
    loaded_bytes: usize,
    locals: u64,
    /// (parameters, results) of every type.
    types: Vec<(u32, u32)>,
    /// The type of every function, imported ones first.
    funcs: Vec<u32>,
    imported: usize,
    bodies: usize,
}

/// An open block: the values a branch to it moves, and the results its `else`/`end` leaves.
struct Label {
    branch: u32,
    results: u32,
}

impl Totals {
    fn operators(&mut self, n: u64) -> Result<(), ScriptError> {
        self.operators = self.operators.saturating_add(n);
        if self.operators > MAX_OPERATORS {
            return Err(invalid(format_args!(
                "the module has more than {MAX_OPERATORS} operators"
            )));
        }
        Ok(())
    }

    /// Reads all of `ops`, each one unit (constant expressions: no branches); the count.
    fn read(&mut self, mut ops: OperatorsReader<'_>) -> Result<u64, ScriptError> {
        let mut n = 0u64;
        while !ops.eof() {
            ops.read().map_err(|e| not_valid(&e))?;
            n += 1;
        }
        self.operators(n)?;
        Ok(n)
    }

    fn ty(&self, index: u32) -> Result<(u32, u32), ScriptError> {
        self.types
            .get(index as usize)
            .copied()
            .ok_or_else(|| not_valid(&"a type index out of range"))
    }

    fn func(&self, index: u32) -> Result<(u32, u32), ScriptError> {
        let ty = self
            .funcs
            .get(index as usize)
            .ok_or_else(|| not_valid(&"a function index out of range"))?;
        self.ty(*ty)
    }

    /// (parameters, results) of a block type, capped at [`MAX_RESULTS`].
    fn block(&self, bt: BlockType) -> Result<(u32, u32), ScriptError> {
        let (params, results) = match bt {
            BlockType::Empty => (0, 0),
            BlockType::Type(_) => (0, 1),
            BlockType::FuncType(i) => self.ty(i)?,
        };
        if params > MAX_RESULTS {
            return Err(invalid(format_args!(
                "a block takes more than {MAX_RESULTS} values"
            )));
        }
        Ok((params, results))
    }

    /// Reads a function body: its locals against [`MAX_LOCALS`], its nesting, and its operators, each weighted by the
    /// values it moves.
    fn body(&mut self, body: &FunctionBody<'_>) -> Result<(), ScriptError> {
        for local in body.get_locals_reader().map_err(|e| not_valid(&e))? {
            let (count, _) = local.map_err(|e| not_valid(&e))?;
            self.locals = self.locals.saturating_add(u64::from(count));
            if self.locals > MAX_LOCALS {
                return Err(invalid(format_args!(
                    "the functions declare more than {MAX_LOCALS} locals"
                )));
            }
        }
        let index = self.imported + self.bodies;
        self.bodies += 1;
        let returns = self.func(u32::try_from(index).unwrap_or(u32::MAX))?.1;
        let mut labels: Vec<Label> = Vec::new();
        let target = |labels: &[Label], depth: u32| -> Result<u32, ScriptError> {
            let depth = depth as usize;
            match labels.len().checked_sub(depth + 1) {
                Some(i) => Ok(labels.get(i).map_or(0, |l| l.branch)),
                None if depth == labels.len() => Ok(returns),
                None => Err(not_valid(&"a branch out of range")),
            }
        };
        let mut ops = body.get_operators_reader().map_err(|e| not_valid(&e))?;
        let mut units = 0u64;
        while !ops.eof() {
            let weight = match ops.read().map_err(|e| not_valid(&e))? {
                op @ (Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. }) => {
                    let (bt, is_loop) = match op {
                        Operator::Block { blockty } | Operator::If { blockty } => (blockty, false),
                        Operator::Loop { blockty } => (blockty, true),
                        _ => (BlockType::Empty, false),
                    };
                    let (params, results) = self.block(bt)?;
                    labels.push(Label {
                        branch: if is_loop { params } else { results },
                        results,
                    });
                    if labels.len() > MAX_NESTING {
                        return Err(invalid(format_args!(
                            "a function nests blocks deeper than {MAX_NESTING}"
                        )));
                    }
                    1 + params
                }
                Operator::Else => 1 + labels.last().map_or(returns, |l| l.results),
                Operator::End => 1 + labels.pop().map_or(returns, |l| l.results),
                Operator::Br { relative_depth } | Operator::BrIf { relative_depth } => {
                    1 + target(&labels, relative_depth)?
                }
                Operator::BrTable { targets } => {
                    let arity = target(&labels, targets.default())?;
                    targets
                        .len()
                        .saturating_add(1)
                        .saturating_mul(arity)
                        .saturating_add(1)
                }
                Operator::Return => 1 + returns,
                Operator::Call { function_index } | Operator::ReturnCall { function_index } => {
                    let (p, r) = self.func(function_index)?;
                    1 + p + r
                }
                Operator::CallIndirect { type_index, .. }
                | Operator::ReturnCallIndirect { type_index, .. } => {
                    let (p, r) = self.ty(type_index)?;
                    1 + p + r
                }
                _ => 1,
            };
            units += u64::from(weight);
            // Count as we go, so a huge body stops at the cap, not after it is read.
            if units >= 4096 {
                self.operators(std::mem::take(&mut units))?;
            }
        }
        self.operators(units)
    }

    fn const_expr(&mut self, expr: &ConstExpr<'_>) -> Result<(), ScriptError> {
        if self.read(expr.get_operators_reader())? > MAX_CONST_OPERATORS {
            return Err(invalid(format_args!(
                "a constant expression has more than {MAX_CONST_OPERATORS} operators"
            )));
        }
        Ok(())
    }

    fn element_items(&mut self, n: u64) -> Result<(), ScriptError> {
        self.element_items = self.element_items.saturating_add(n);
        if n > MAX_SEGMENT_ITEMS || self.element_items > MAX_ELEMENT_ITEMS {
            return Err(invalid(format_args!(
                "the element segments have more than {MAX_SEGMENT_ITEMS} items in one or {MAX_ELEMENT_ITEMS} in all"
            )));
        }
        self.operators(n)
    }
}

/// Checks every type is a plain function type of at most [`MAX_PARAMS`] parameters and results, from the raw
/// bytes: `wasmparser` would read a whole recursion group (up to a million types) before `wasmi` refused it.
fn types(bytes: &[u8], offset: usize, out: &mut Vec<(u32, u32)>) -> Result<(), ScriptError> {
    let bad = || invalid("the module declares a type that is not a plain function type");
    let mut r = BinaryReader::new(bytes, offset);
    let count = r.read_var_u32().map_err(|e| not_valid(&e))?;
    for _ in 0..count {
        if r.read_u8().map_err(|e| not_valid(&e))? != 0x60 {
            return Err(bad());
        }
        let mut counts = [0u32; 2];
        for (i, cap) in [MAX_PARAMS, MAX_RESULTS].into_iter().enumerate() {
            let n = r.read_var_u32().map_err(|e| not_valid(&e))?;
            if n > cap {
                return Err(invalid(format_args!(
                    "a function type has more than {MAX_PARAMS} parameters or {MAX_RESULTS} results"
                )));
            }
            if let Some(c) = counts.get_mut(i) {
                *c = n;
            }
            for _ in 0..n {
                // i32, i64, f32, f64, v128, funcref, externref: the only value types without the GC proposal.
                if !matches!(
                    r.read_u8().map_err(|e| not_valid(&e))?,
                    0x7b..=0x7f | 0x70 | 0x6f
                ) {
                    return Err(bad());
                }
            }
        }
        let [params, results] = counts;
        out.push((params, results));
    }
    Ok(())
}

/// Refuses a module whose compile cost would exceed the caps above; the operator units it used.
pub(crate) fn scan(bytes: &[u8]) -> Result<u64, ScriptError> {
    let mut t = Totals::default();
    for payload in Parser::new(0).parse_all(bytes) {
        let payload = payload.map_err(|e| not_valid(&e))?;
        if let Some((id, range)) = payload.as_section()
            && id != 0
        {
            t.loaded_bytes = t.loaded_bytes.saturating_add(range.len());
            if t.loaded_bytes > MAX_LOADED_BYTES {
                return Err(invalid(format_args!(
                    "the module has more than {MAX_LOADED_BYTES} bytes outside custom sections"
                )));
            }
        }
        let items = match &payload {
            Payload::TypeSection(r) => Some(("types", r.count())),
            Payload::ImportSection(r) => Some(("imports", r.count())),
            Payload::FunctionSection(r) => Some(("functions", r.count())),
            Payload::TableSection(r) => Some(("tables", r.count())),
            Payload::MemorySection(r) => Some(("memories", r.count())),
            Payload::TagSection(r) => Some(("tags", r.count())),
            Payload::GlobalSection(r) => Some(("globals", r.count())),
            Payload::ExportSection(r) => Some(("exports", r.count())),
            Payload::ElementSection(r) => Some(("element segments", r.count())),
            Payload::DataSection(r) => Some(("data segments", r.count())),
            _ => None,
        };
        if let Some((what, count)) = items
            && count > MAX_ITEMS
        {
            return Err(invalid(format_args!(
                "the module declares more than {MAX_ITEMS} {what}"
            )));
        }
        match payload {
            Payload::TypeSection(r) => {
                let range = r.range();
                types(
                    bytes.get(range.clone()).unwrap_or_default(),
                    range.start,
                    &mut t.types,
                )?;
            }
            Payload::ImportSection(r) => {
                for import in r {
                    if let TypeRef::Func(ty) = import.map_err(|e| not_valid(&e))?.ty {
                        t.funcs.push(ty);
                        t.imported += 1;
                    }
                }
            }
            Payload::FunctionSection(r) => {
                for ty in r {
                    t.funcs.push(ty.map_err(|e| not_valid(&e))?);
                }
            }
            Payload::GlobalSection(r) => {
                for g in r {
                    t.const_expr(&g.map_err(|e| not_valid(&e))?.init_expr)?;
                }
            }
            Payload::TableSection(r) => {
                for table in r {
                    if let TableInit::Expr(e) = table.map_err(|e| not_valid(&e))?.init {
                        t.const_expr(&e)?;
                    }
                }
            }
            Payload::ElementSection(r) => {
                for e in r {
                    let e = e.map_err(|e| not_valid(&e))?;
                    if let ElementKind::Active { offset_expr, .. } = &e.kind {
                        t.const_expr(offset_expr)?;
                    }
                    match e.items {
                        ElementItems::Functions(f) => t.element_items(u64::from(f.count()))?,
                        ElementItems::Expressions(_, exprs) => {
                            t.element_items(u64::from(exprs.count()))?;
                            for expr in exprs {
                                t.const_expr(&expr.map_err(|e| not_valid(&e))?)?;
                            }
                        }
                    }
                }
            }
            Payload::DataSection(r) => {
                for d in r {
                    if let DataKind::Active { offset_expr, .. } = d.map_err(|e| not_valid(&e))?.kind
                    {
                        t.const_expr(&offset_expr)?;
                    }
                }
            }
            Payload::CodeSectionStart { size, .. } => {
                t.code_bytes = t.code_bytes.saturating_add(size as usize);
                if t.code_bytes > MAX_CODE_BYTES {
                    return Err(invalid(format_args!(
                        "the module has more than {MAX_CODE_BYTES} bytes of code"
                    )));
                }
            }
            Payload::CodeSectionEntry(body) => t.body(&body)?,
            _ => {}
        }
    }
    Ok(t.operators)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_real_module_fixtures_keep_a_wide_margin() {
        for (name, module, margin) in [
            (
                "release",
                &include_bytes!("../tests/fixtures/real-module-release.wasm")[..],
                10,
            ),
            (
                "big",
                &include_bytes!("../tests/fixtures/real-module-big.wasm")[..],
                5,
            ),
        ] {
            let units = scan(module).unwrap();
            println!("{name}: {units} operator units");
            assert!(units * margin < MAX_OPERATORS, "{name}: {units}");
        }
    }
}
