//! `Bytes`: Rhai's only container, for whole archive levels (a 1.5 MB `data.sah`) and streamed pieces of a
//! `data.saf`.
//!
//! Rhai is built without arrays, blobs and maps, so a script's values are numbers, strings (capped) and `Bytes`
//! handles. Every buffer is charged, before it is allocated, to one byte budget per run
//! ([`crate::rhai_host::bytes_budget`]) and given back when its last handle drops. Handles share their buffer;
//! changing one that is shared copies it first (charged like any new buffer). So however many handles a script
//! keeps, all buffers together stay within the budget.
//!
//! Everything that touches the bytes costs one fuel per byte.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use rhai::{Dynamic, Engine};
use zeroize::Zeroizing;

use crate::ParamValue;
use crate::host::Src;
use crate::rhai_host::{Budget, Ctx, R, Req, ask, get, read_args, set, too_large};

/// A buffer as handles and the host share it.
pub(crate) type Shared = Arc<Zeroizing<Vec<u8>>>;

/// Bytes charged per buffer on top of its capacity: the two small allocations that hold it (a guard and the shared
/// vector's header, about 72 bytes) with room to spare.
pub const BUFFER_OVERHEAD: usize = 128;

/// What one buffer has taken from the budget; gives it back when the last handle drops.
struct Guard {
    charged: Cell<usize>,
    budget: Rc<Budget>,
}

impl Guard {
    fn new(budget: &Rc<Budget>, n: usize) -> R<Rc<Self>> {
        budget.take_bytes(n)?;
        Ok(Rc::new(Guard {
            charged: Cell::new(n),
            budget: Rc::clone(budget),
        }))
    }

    fn add(&self, n: usize) -> R<()> {
        self.budget.take_bytes(n)?;
        self.charged.set(self.charged.get().saturating_add(n));
        Ok(())
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.budget.release(self.charged.get());
    }
}

/// A byte buffer handle. Clones share the buffer; a change to a shared buffer copies it first.
#[derive(Clone)]
pub struct Bytes {
    data: Shared,
    guard: Rc<Guard>,
}

fn index(len: usize, i: i64) -> R<usize> {
    usize::try_from(i)
        .ok()
        .filter(|&i| i < len)
        .ok_or_else(|| "an index past the end of the bytes".into())
}

fn byte(v: i64) -> R<u8> {
    u8::try_from(v).map_err(|_| "a byte value outside 0..=255".into())
}

impl Bytes {
    /// `len` bytes made by `fill`, charged before they are allocated.
    fn make(budget: &Rc<Budget>, len: usize, fill: impl FnOnce(&mut Vec<u8>)) -> R<Self> {
        let guard = Guard::new(
            budget,
            len.checked_add(BUFFER_OVERHEAD).ok_or_else(too_large)?,
        )?;
        budget.charge(len);
        let mut v = Vec::with_capacity(len);
        fill(&mut v);
        guard.add(v.capacity().saturating_sub(len))?;
        Ok(Bytes {
            data: Arc::new(Zeroizing::new(v)),
            guard,
        })
    }

    /// Wraps `v`, made under `guard` (which was charged for `charged_len` bytes of it).
    fn adopt(guard: Rc<Guard>, charged_len: usize, v: Vec<u8>) -> R<Self> {
        guard.add(v.capacity().saturating_sub(charged_len))?;
        Ok(Bytes {
            data: Arc::new(Zeroizing::new(v)),
            guard,
        })
    }

    fn len(&self) -> usize {
        self.data.len()
    }

    fn budget(&self) -> Rc<Budget> {
        Rc::clone(&self.guard.budget)
    }

    /// The buffer to change in place: copied first (and charged) when another handle shares it.
    fn unique(&mut self) -> R<&mut Vec<u8>> {
        if Rc::strong_count(&self.guard) != 1 || Arc::strong_count(&self.data) != 1 {
            let data = Arc::clone(&self.data);
            *self = Bytes::make(&self.budget(), data.len(), |v| v.extend_from_slice(&data))?;
        }
        Arc::get_mut(&mut self.data)
            .map(|z| &mut **z)
            .ok_or_else(|| "the bytes are in use".into())
    }

    /// The buffer, unique, with room for `more` bytes (doubling when it can, so appends stay linear). A larger
    /// buffer is a new allocation, charged in full while the old one is still held, then the old one is released:
    /// the copy in between is within the budget too.
    fn room(&mut self, more: usize) -> R<&mut Vec<u8>> {
        let (len, cap) = {
            let v = self.unique()?;
            (v.len(), v.capacity())
        };
        let need = len.checked_add(more).ok_or_else(too_large)?;
        if need > cap {
            // Double, or near the end of the budget take what is left: growing by the exact need each time would
            // copy the whole buffer on every append.
            let left = self.guard.budget.bytes_left.get();
            let target = need.max(cap.saturating_mul(2).min(left));
            self.guard.add(target)?;
            let mut grown = Vec::with_capacity(target);
            let old = self.unique()?;
            grown.extend_from_slice(old);
            // The old buffer is zeroed before it is freed.
            drop(Zeroizing::new(std::mem::replace(old, grown)));
            self.guard.budget.release(cap);
            self.guard
                .charged
                .set(self.guard.charged.get().saturating_sub(cap));
            let now = self.unique()?.capacity();
            self.guard.add(now.saturating_sub(target))?;
        }
        self.unique()
    }

    /// `self` xor `pattern`, the pattern repeated.
    fn xor(&mut self, pattern: &[u8]) -> R<()> {
        self.guard.budget.charge(self.len());
        if pattern.is_empty() {
            return Ok(());
        }
        for (d, k) in self.unique()?.iter_mut().zip(pattern.iter().cycle()) {
            *d ^= k;
        }
        Ok(())
    }
}

fn param(v: Dynamic) -> R<ParamValue> {
    if let Ok(i) = v.as_int() {
        return Ok(ParamValue::Int(i));
    }
    if v.is_string() {
        return Ok(ParamValue::Str(v.to_string()));
    }
    if let Some(b) = v.try_cast::<Bytes>() {
        if b.len() > crate::MAX_PRIMITIVE_PARAM {
            return Err("a primitive parameter is too long".into());
        }
        return Ok(ParamValue::Bytes(b.data.to_vec()));
    }
    Err("a primitive parameter must be an int, a string or bytes".into())
}

/// A recipe parameter or entry field as a Rhai value: bytes become `Bytes` (charged), a string longer than the
/// string cap is refused before it is copied.
fn value(c: &Ctx, budget: &Rc<Budget>, v: Option<&ParamValue>) -> R<Dynamic> {
    Ok(match v {
        None => Dynamic::UNIT,
        Some(ParamValue::Int(i)) => (*i).into(),
        Some(ParamValue::Str(s)) => c.text(s)?.into(),
        Some(ParamValue::Bytes(b)) => Dynamic::from(Bytes::make(budget, b.len(), |v| {
            v.extend_from_slice(b);
        })?),
    })
}

fn hex(s: &str) -> R<Vec<u8>> {
    let digits: Vec<u8> = s.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    if !digits.len().is_multiple_of(2) {
        return Err("an odd number of hex digits".into());
    }
    digits
        .chunks(2)
        .map(|p| {
            std::str::from_utf8(p)
                .ok()
                .and_then(|p| u8::from_str_radix(p, 16).ok())
                .ok_or_else(|| "not a hex digit".into())
        })
        .collect()
}

/// Runs the host primitive `name` on `b` in place. On failure `b` is left empty.
fn apply(c: &Ctx, b: &mut Bytes, name: &str, key: i64, params: Vec<Dynamic>) -> R<()> {
    let params = params.into_iter().map(param).collect::<R<Vec<_>>>()?;
    b.guard.budget.charge(b.len());
    let data = std::mem::take(b.unique()?);
    let back = ask(
        c,
        Req::Apply(name.to_owned(), usize::try_from(key).ok(), params, data),
    )?;
    *b.unique()? = back;
    Ok(())
}

/// Reads `len` bytes at `offset` of `src` into new bytes (shorter at the end).
fn read(ctx: &Ctx, budget: &Rc<Budget>, src: Src, offset: i64, len: i64) -> R<Bytes> {
    let (offset, len) = read_args(ctx, src, offset, len)?;
    let guard = Guard::new(
        budget,
        len.checked_add(BUFFER_OVERHEAD).ok_or_else(too_large)?,
    )?;
    budget.charge(len);
    let v = ask(ctx, Req::Read(src, offset, len))?;
    Bytes::adopt(guard, len, v)
}

/// Registers the `Bytes` type and its functions, `key(i)`, `param(name)` and `entry_field(name)`.
pub(crate) fn register(e: &mut Engine, ctx: &Rc<Ctx>, budget: &Rc<Budget>) {
    e.register_type_with_name::<Bytes>("Bytes");
    let show = |b: &mut Bytes| format!("Bytes({} bytes)", b.len());
    e.register_fn("to_string", show)
        .register_fn("to_debug", show)
        .register_fn("len", |b: &mut Bytes| b.len() as i64)
        .register_fn("is_empty", |b: &mut Bytes| b.len() == 0);
    let bud = Rc::clone(budget);
    e.register_fn("bytes", move |n: i64| -> R<Bytes> {
        let n = usize::try_from(n).map_err(|_| "a negative length")?;
        Bytes::make(&bud, n, |v| v.resize(n, 0))
    });
    let bud = Rc::clone(budget);
    e.register_fn("bytes", move |s: &str| -> R<Bytes> {
        Bytes::make(&bud, s.len(), |v| v.extend_from_slice(s.as_bytes()))
    });
    let bud = Rc::clone(budget);
    e.register_fn("from_hex", move |s: &str| -> R<Bytes> {
        let h = hex(s)?;
        Bytes::make(&bud, h.len(), |v| v.extend_from_slice(&h))
    });
    e.register_fn("get", |b: &mut Bytes, i: i64| -> R<i64> {
        Ok(i64::from(b.data[index(b.len(), i)?]))
    })
    .register_fn("set", |b: &mut Bytes, i: i64, v: i64| -> R<()> {
        let i = index(b.len(), i)?;
        let v = byte(v)?;
        if let Some(d) = b.unique()?.get_mut(i) {
            *d = v;
        }
        Ok(())
    });
    e.register_fn("slice", |b: &mut Bytes, start: i64, len: i64| -> R<Bytes> {
        let start = usize::try_from(start).map_err(|_| "a negative start")?;
        let len = usize::try_from(len).map_err(|_| "a negative length")?;
        let part = start
            .checked_add(len)
            .and_then(|end| b.data.get(start..end))
            .ok_or("a slice past the end of the bytes")?;
        Bytes::make(&b.budget(), len, |v| v.extend_from_slice(part))
    });
    let join = |a: &mut Bytes, b: Bytes| -> R<Bytes> {
        let len = a.len().checked_add(b.len()).ok_or_else(too_large)?;
        Bytes::make(&a.budget(), len, |v| {
            v.extend_from_slice(&a.data);
            v.extend_from_slice(&b.data);
        })
    };
    e.register_fn("+", join).register_fn("concat", join);
    fn append(a: &mut Bytes, more: &[u8]) -> R<()> {
        a.guard.budget.charge(more.len());
        a.room(more.len())?.extend_from_slice(more);
        Ok(())
    }
    e.register_fn("append", |a: &mut Bytes, b: Bytes| append(a, &b.data))
        .register_fn("+=", |a: &mut Bytes, b: Bytes| append(a, &b.data))
        .register_fn("append", |a: &mut Bytes, v: i64| append(a, &[byte(v)?]))
        .register_fn("reverse", |b: &mut Bytes| -> R<()> {
            b.guard.budget.charge(b.len());
            b.unique()?.reverse();
            Ok(())
        })
        .register_fn("xor", |b: &mut Bytes, k: Bytes| b.xor(&k.data))
        .register_fn("xor", |b: &mut Bytes, k: i64| b.xor(&[byte(k)?]));
    for (width, w) in [(2usize, "16"), (4, "32"), (8, "64")] {
        for (le, end) in [(true, "le"), (false, "be")] {
            e.register_fn(
                format!("get_u{w}_{end}"),
                move |b: &mut Bytes, offset: i64| get(&b.data, offset, width, le),
            );
            e.register_fn(
                format!("set_u{w}_{end}"),
                move |b: &mut Bytes, offset: i64, v: i64| set(b.unique()?, offset, v, width, le),
            );
        }
    }
    for (name, src) in [
        ("archive_bytes", Src::Archive),
        ("companion_bytes", Src::Companion),
        ("input_bytes", Src::Input),
    ] {
        let (c, bud) = (Rc::clone(ctx), Rc::clone(budget));
        e.register_fn(name, move |offset: i64, len: i64| {
            read(&c, &bud, src, offset, len)
        });
    }
    let c = Rc::clone(ctx);
    e.register_fn("output", move |b: &mut Bytes| {
        ask(&c, Req::Write(Arc::clone(&b.data))).map(|_| ())
    });
    for name in ["emit", "add_entry"] {
        let c = Rc::clone(ctx);
        e.register_fn(name, move |n: &str, b: Bytes| {
            ask(&c, Req::Entry(n.to_owned(), Arc::clone(&b.data))).map(|_| ())
        });
    }
    // `apply(b, name, key_index, params...)`: up to three parameters, there being no lists.
    let c = Rc::clone(ctx);
    e.register_fn("apply", move |b: &mut Bytes, n: &str, k: i64| {
        apply(&c, b, n, k, Vec::new())
    });
    let c = Rc::clone(ctx);
    e.register_fn(
        "apply",
        move |b: &mut Bytes, n: &str, k: i64, p: Dynamic| apply(&c, b, n, k, vec![p]),
    );
    let c = Rc::clone(ctx);
    e.register_fn(
        "apply",
        move |b: &mut Bytes, n: &str, k: i64, p: Dynamic, q: Dynamic| {
            apply(&c, b, n, k, vec![p, q])
        },
    );
    let c = Rc::clone(ctx);
    e.register_fn(
        "apply",
        move |b: &mut Bytes, n: &str, k: i64, p: Dynamic, q: Dynamic, r: Dynamic| {
            apply(&c, b, n, k, vec![p, q, r])
        },
    );
    let (c, bud) = (Rc::clone(ctx), Rc::clone(budget));
    e.register_fn("key", move |i: i64| -> R<Bytes> {
        let k = usize::try_from(i)
            .ok()
            .and_then(|i| c.meta.keys.get(i))
            .ok_or("no such key")?;
        Bytes::make(&bud, k.1.len(), |v| v.extend_from_slice(&k.1))
    });
    let (c, bud) = (Rc::clone(ctx), Rc::clone(budget));
    e.register_fn("param", move |name: &str| {
        value(&c, &bud, c.meta.params.get(name))
    });
    let (c, bud) = (Rc::clone(ctx), Rc::clone(budget));
    e.register_fn("entry_field", move |name: &str| {
        value(
            &c,
            &bud,
            c.meta.entry.as_ref().and_then(|m| m.extra.get(name)),
        )
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn hex_reads_pairs_and_skips_spaces() {
        assert_eq!(super::hex("00 ff 1A").ok(), Some(vec![0, 255, 26]));
        assert!(super::hex("0").is_err());
        assert!(super::hex("zz").is_err());
        assert!(super::hex("é1").is_err());
    }
}
