//! Recipes for a `data.saf` ([`Target::Saf`], [`Target::Entry`]). A data.saf may be gigabytes, so it is never read
//! whole: a recipe over the whole file is read and written in pieces of at most [`PIECE`] bytes, each of its layers
//! from any byte (CTR and the stream ciphers by their keystream's position, ECB by its block, CBC and CFB from the
//! ciphertext before the piece, xor and the position-keyed bytewise ciphers by their key's phase), a header (its IV,
//! a salt) at the start of each cipher's bytes; a chained mode's write re-encrypts from it to the end, in pieces. A
//! recipe over each entry runs whole over that entry, the entry's name, path, offset, size and number in its context.
//!
//! OFB runs from the keystream state kept every [`PIECE`] bytes. AEAD in chunks (the innermost layer) reads and checks
//! by its tag each chunk a read reaches; its stored bytes are longer than its plain bytes.
//!
//! A save only appends: new bytes go after the last, the last block of a whole-block cipher zero-filled, and a chunk
//! is sealed once, when full or at the save's end ([`SafCrypt::flush`], its last zero-filled), so no byte before the
//! old end is written and cutting the file back takes a failed save back.

use std::sync::Arc;

use studio_crypt::bytewise::{self, ByteScheme};
use studio_crypt::keytext::SecretBytes;
use studio_crypt::pad::Padding;
use zeroize::Zeroizing;

use super::doc::{Context, EntryInfo, Kept, MAX_OUTPUT, Target};
use super::engine::Engine;
use super::layers::{Combine, Gen, Layer, Ranges, Scheme, derive, fresh, sbox_of};
use super::recipe::{Chunk, Iv, MAX_CHUNK, Mode, Pos, Recipe, StreamSpec, Tags};
use super::steps::{Bytes, KeyStep, Run, bytes_of, each_bytes, fresh_spans, run_steps_once};
use super::{Bound, SahKey};
use crate::sah::Sah;
use crate::sah::saf_store::Store;

/// The most bytes read or written through a whole data.saf's layers at once (each level holds about twice this).
pub const PIECE: usize = 1 << 20;
#[path = "saf_carry.rs"]
mod carry;
#[path = "saf_chunk.rs"]
mod chunk;
pub use chunk::NONCE_REUSE;
#[path = "saf_proof.rs"]
mod proof;
pub use proof::Proof;
pub(crate) use proof::signature;
#[path = "saf_seal.rs"]
mod seal;
#[path = "saf_tag.rs"]
mod tag;
#[path = "saf_whole.rs"]
mod whole_pass;

/// The most layers a whole data.saf runs through.
const MAX_LEVELS: usize = 8;

/// Why a layer does not run over a whole data.saf: then its recipe is one for each entry.
fn per_entry(what: &str) -> String {
    format!(
        "{what} cannot be read from any byte of a whole data.saf: state it in a recipe for its entries (target \
         \"entry\")"
    )
}

/// The layers of a whole-data.saf recipe, groups opened.
fn flat(layers: &[Layer]) -> Vec<&Layer> {
    layers
        .iter()
        .flat_map(|l| match l {
            Layer::Group { layers } => flat(layers),
            other => vec![other],
        })
        .collect()
}

/// Refused unless a whole data.saf's recipe ([`Target::Saf`]) has 1 to [`MAX_LEVELS`] layers. Each runs from any byte
/// where it can; one that cannot ([`in_memory`]) runs over all its bytes at once (`saf_whole.rs`).
pub(crate) fn levels_ok(layers: &[Layer]) -> Result<(), String> {
    let all = flat(layers);
    if all.is_empty() || all.len() > MAX_LEVELS {
        return Err(format!(
            "a recipe for a whole data.saf has 1 to {MAX_LEVELS} layers"
        ));
    }
    Ok(())
}

/// Why layer `i` of a whole data.saf's layers `all` does not run from any byte, when it does not: then it runs over all
/// its bytes at once, in memory ([`whole_pass::Pass::Layer`]). A script runs over all its bytes too, streamed.
fn in_memory(all: &[&Layer], i: usize) -> Option<String> {
    let l = all[i];
    if matches!(l, Layer::Script { .. }) {
        return None;
    }
    if let Err(why) = shape(l, true) {
        return Some(why);
    }
    // Its plain bytes are held until a chunk fills, so no layer runs over them before it is sealed; new ones go after
    // the last, so it is the innermost.
    let anew_beside = all
        .iter()
        .enumerate()
        .any(|(j, o)| j != i && (sealed_anew(o) || shape(o, true).is_err()));
    if chunked(l) && (anew_beside || i + 1 != all.len()) {
        return Some(
            "a cipher in chunks that is not the innermost layer, or beside a layer written anew"
                .into(),
        );
    }
    if i > 0 && matches!(l, Layer::Cipher { recipe, .. } if tagged(recipe)) {
        return Some("an AEAD with one tag over all its bytes inside another layer".into());
    }
    None
}

/// Whether a layer's cipher is padded or has a trailer, or the layer runs over all its bytes at once (a script): a
/// save writes the whole data.saf anew (`saf_seal.rs`, `saf_whole.rs`).
fn sealed_anew(layer: &Layer) -> bool {
    matches!(layer, Layer::Script { .. })
        || matches!(layer, Layer::Cipher { recipe, .. }
        if recipe.trailer != 0
            || matches!(recipe.pad(), Some(super::recipe::Pad::Std(p)) if p != Padding::None)
            || (recipe.stream.is_none() && matches!(recipe.mode, Mode::Pcbc | Mode::Ige)))
}

/// Whether a layer is a cipher in AEAD chunks.
fn chunked(layer: &Layer) -> bool {
    matches!(layer, Layer::Cipher { recipe, .. } if recipe.chunk.is_some() && recipe.aead())
}

/// The unit a layer runs in over a whole data.saf (bytes its pieces start at multiples of); why it cannot run so.
fn shape(layer: &Layer, top: bool) -> Result<u64, String> {
    match layer {
        Layer::Cipher {
            recipe, key, iv, ..
        } => cipher_shape(recipe, key, iv, top),
        Layer::Xor {
            with: Bytes::File { .. },
        } => Err(per_entry("a xor whose pattern is read from the file")),
        Layer::Xor { .. } => Ok(1),
        Layer::Bytewise { scheme, key } => {
            if super::steps::reads_file(key) {
                return Err(per_entry(
                    "a bytewise cipher whose key is read from the file",
                ));
            }
            match scheme {
                Scheme::XorChain { .. } | Scheme::AddChain { .. } if !top => Err(per_entry(
                    "a chained bytewise cipher inside a partial layer",
                )),
                // Each byte from the stored byte before it ([`Kind::ByteChain`]), or a generator's kept states.
                Scheme::XorChain { .. }
                | Scheme::AddChain { .. }
                | Scheme::Lcg { .. }
                | Scheme::Xorshift32 { .. }
                | Scheme::Mt19937 { .. }
                | Scheme::Prng { .. } => Ok(1),
                _ => period_of(scheme, 1).map(|_| 1),
            }
        }
        // Runs of a few bytes each (an `Every` of 2 bytes, say) run their inner layers once per run, a piece at a time:
        // slow on a large data.saf, but bounded by its size (the recipe's own; documented, not refused).
        Layer::Partial {
            ranges,
            joined: _,
            layers,
        } if top => {
            match ranges {
                Ranges::First { .. } => {}
                Ranges::From { pos } if !pos.from_end => {}
                Ranges::Every { block, len, .. } if (1..=*block).contains(len) => {}
                _ => {
                    return Err(per_entry(
                        "a partial layer of a list, of ranges from the end or of runs longer than their block",
                    ));
                }
            }
            for l in flat(layers) {
                if shape(l, false)? != 1 {
                    return Err(per_entry("a block cipher inside a partial layer"));
                }
            }
            Ok(1)
        }
        Layer::Partial { .. } => Err(per_entry("a partial layer inside another")),
        Layer::Group { layers } => {
            let all = flat(layers);
            all.iter().try_fold(1, |u, l| Ok(u.max(shape(l, top)?)))
        }
        Layer::Codec { .. } => Err(per_entry("compression")),
        Layer::Reverse { .. } => Err(per_entry("a reversal")),
        Layer::Armor { .. } => Err(per_entry("text armor")),
        Layer::Shuffle { .. } => Err(per_entry("a shuffle")),
        // Over all its bytes at once, its plain bytes spilled ([`whole_pass`]); a save writes data.saf anew.
        Layer::Script { .. } if top => Ok(1),
        Layer::Script { .. } => Err(per_entry("a script inside a partial layer")),
        Layer::Frame { .. } => Err(per_entry("a frame")),
        Layer::MinSize { .. } => Err(per_entry("layers by size")),
    }
}

/// Whether `r` is an AEAD over all its bytes with one tag, in its trailer ([`tag::Tagged`]).
fn tagged(r: &Recipe) -> bool {
    r.chunk.is_none() && tag::streams(r) && tag::tag_in_trailer(r).is_some()
}

/// Why a [`tagged`] cipher is not run: what it states besides its tag and nonce.
fn tagged_shape(r: &Recipe) -> Result<(), String> {
    let other = r.size.is_some()
        || r.text.is_some()
        || r.mac.is_some()
        || r.aad.is_some()
        || r.tail.is_some()
        || r.padded
        || r.padding.is_some_and(|p| p != Padding::None);
    if other {
        return Err(per_entry(
            "an AEAD over all its bytes with a size field, text form, MAC, padding or additional data other than its \
             header",
        ));
    }
    if let Iv::At { pos } = r.iv
        && (pos.from_end || pos.at.checked_add(r.iv_len()).is_none_or(|e| e > r.header))
    {
        return Err("its nonce lies outside its header".into());
    }
    Ok(())
}

fn cipher_shape(r: &Recipe, key: &[KeyStep], iv: &[KeyStep], top: bool) -> Result<u64, String> {
    // AEAD in chunks: each chunk read and checked by itself, new ones appended.
    let in_chunks = r.chunk.is_some() && r.aead();
    // An AEAD with one tag in its trailer: its keystream read from any byte, its tag made by a pass over the file.
    let is_tagged = top && tagged(r);
    if is_tagged {
        tagged_shape(r)?;
    }
    // A trailer (its IV, a salt) and padding: read from any byte, written by sealing the file anew (`saf_seal.rs`).
    let sealed_anew = top && !r.aead() && r.chunk.is_none() && r.tag.is_none() && r.mac.is_none();
    let framed = !is_tagged
        && ((r.trailer != 0 && !sealed_anew)
        || r.tag.is_some()
        || r.aead() != in_chunks
        || r.chunk.is_some() != in_chunks
        || r.size.is_some()
        || r.text.is_some()
        || r.mac.is_some()
        || ((r.padded || r.padding.is_some_and(|p| p != Padding::None))
            && !(sealed_anew && matches!(r.mode, Mode::Ecb | Mode::Cbc | Mode::Pcbc | Mode::Ige)))
        || r.aad.is_some()
        // shortcut: a kept short last block (`tail`) is not run over a whole data.saf yet; upgrade with a sealed-anew level.
        || r.tail.is_some());
    if framed {
        // Its stored bytes are not its plain bytes one for one, so a plain position has no place on the disk to read
        // from alone (chunked AEAD included: shortcut: not run over a whole data.saf, upgrade with a chunk level).
        return Err(per_entry(
            "a cipher with a trailer, a tag over all its bytes (an AEAD mode not in chunks), chunks without an AEAD \
             mode, a size field, text form, MAC or padding",
        ));
    }
    if let Some(c) = r.chunk.filter(|_| in_chunks) {
        chunk_shape(r, c, top)?;
    }
    if !top && r.header != 0 {
        return Err(per_entry("a cipher with a header inside a partial layer"));
    }
    // What it reads of its file is its header, from the start.
    let within = |pos: Pos, len: usize| match pos.from_end {
        false => pos.at.checked_add(len).is_some_and(|e| e <= r.header),
        // In its trailer: from the end, all of it there.
        true => pos.at <= r.trailer && len <= pos.at,
    };
    if let Iv::At { pos } = r.iv
        && !within(pos, r.iv_len())
    {
        return Err("its IV lies outside its header".into());
    }
    let mut outside = false;
    for steps in [key, iv] {
        each_bytes(steps, &mut |b| {
            if let Bytes::File { pos, len, .. } = b {
                outside |= !within(*pos, *len);
            }
        });
    }
    if let Some(s) = r.kdf.salt() {
        outside |= !within(s.pos, s.len);
    }
    if outside || r.kdf_reads_file() && r.header == 0 {
        return Err("its key reads bytes outside its header and trailer".into());
    }
    let bs = r.bs() as u64;
    if in_chunks || is_tagged {
        return Ok(1);
    }
    match (r.mode, &r.stream) {
        (Mode::Stream, Some(s)) if s.aead().is_none() => Ok(1),
        (Mode::Ctr, None) => Ok(1),
        (Mode::Ecb | Mode::Cbc, None) if top => Ok(bs),
        // Each block from the plain and stored block before it: read from kept chain states, written anew.
        (Mode::Pcbc | Mode::Ige, None) if top => Ok(bs),
        (Mode::Cfb, None) if top => {
            let seg = r.segment.unwrap_or(r.bs()) as u64;
            match seg > 0 && bs.is_multiple_of(seg) && (PIECE as u64).is_multiple_of(seg) {
                true => Ok(seg),
                false => Err("its CFB segment does not divide its block".into()),
            }
        }
        // XTS by its sectors: each whole sector runs alone, numbered from `first`.
        (Mode::Xts, None) if top => match r.xts {
            Some(x)
                if x.sector >= 16
                    && x.sector.is_multiple_of(16)
                    && PIECE.is_multiple_of(x.sector) =>
            {
                Ok(x.sector as u64)
            }
            _ => Err(per_entry(
                "XTS without a sector size of whole 16-byte blocks that divides 1 MiB",
            )),
        },
        (Mode::Ecb | Mode::Cbc | Mode::Cfb | Mode::Xts, None) => {
            Err(per_entry("a block mode inside a partial layer"))
        }
        // Each keystream block is the encryption of the one before: read from kept states ([`chunk::Ofb`]).
        (Mode::Ofb, None) => Ok(1),
        _ => Err(per_entry(
            "this mode (PCBC, IGE, ciphertext stealing or a tagged mode)",
        )),
    }
}

/// Why AEAD chunks `c` do not run over a whole data.saf, if they do not: each chunk's place follows from its number
/// alone, and new ones go after the last.
fn chunk_shape(r: &Recipe, c: Chunk, top: bool) -> Result<(), String> {
    if !top {
        return Err(per_entry("a cipher in chunks inside a partial layer"));
    }
    if c.table.is_some() || c.prefix.is_some() || c.size_at.is_some() {
        return Err(per_entry(
            "chunks whose sizes are stated in a table, a prefix or a header field",
        ));
    }
    if c.tags == Tags::End {
        return Err(per_entry(
            "chunks with all their tags after the last (a new chunk would move them)",
        ));
    }
    let p = c.plain_size(r.tag_len());
    if p == 0 || p > MAX_CHUNK {
        return Err(format!(
            "its chunks hold 1 to {MAX_CHUNK} plain bytes, not {p}"
        ));
    }
    Ok(())
}

/// How many bytes a seekable bytewise cipher's key takes to repeat (with `key_len` bytes); why it is not seekable.
fn period_of(scheme: &Scheme, key_len: usize) -> Result<usize, String> {
    let n = key_len.max(1);
    match scheme {
        Scheme::Xor | Scheme::Add | Scheme::Sub | Scheme::RotateByKey => Ok(n),
        Scheme::RotateLeft { .. } => Ok(1),
        // The key's and the position byte's phases together.
        Scheme::PositionXor => Ok(n / gcd(n, 256) * 256),
        _ => Err(per_entry(
            "a chained bytewise cipher inside a partial layer",
        )),
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// A layer that changes each byte by its position alone: any window of it runs by itself.
enum Pure {
    /// CTR or a stream cipher, by its keystream's position.
    Keystream {
        engine: Engine,
        iv: Vec<u8>,
    },
    Ecb {
        engine: Engine,
    },
    /// XTS: each `sector` bytes one data unit, the first numbered `first`.
    Xts {
        engine: Engine,
        sector: u64,
        first: u64,
    },
    /// A bytewise cipher (xor included), its key's phase from the position.
    Bytes {
        scheme: ByteScheme,
        period: u64,
    },
    /// OFB, its keystream from the state kept nearest before.
    Ofb(chunk::Ofb),
    /// RC4 past its drop, its keystream from the state kept nearest before.
    Rc4(chunk::Rc4),
    /// An AEAD with one tag over all its bytes, in its trailer: read by its keystream, its tag checked when data.saf
    /// opens and made when a save seals it anew.
    Tagged(Box<tag::Tagged>),
    /// A random-number bytewise cipher, its generator from the state kept nearest before.
    Prng(chunk::Prng),
    /// Inner layers over some runs, each run from its own start or all of them `joined`.
    Partial {
        ranges: Ranges,
        joined: bool,
        inner: Vec<Pure>,
    },
}

impl Pure {
    fn unit(&self) -> u64 {
        match self {
            Self::Ecb { engine } => engine.block_size() as u64,
            Self::Xts { sector, .. } => *sector,
            _ => 1,
        }
    }

    /// `data`, the bytes from `pos`, opened or written in place.
    fn apply(&self, pos: u64, data: &mut [u8], encrypt: bool) -> Result<(), String> {
        let ran = || "it does not run over these bytes".to_string();
        match self {
            Self::Keystream { engine, iv } => engine.crypt_at(iv, pos, data).ok_or_else(ran),
            Self::Ofb(ofb) => ofb.apply(pos, data),
            Self::Rc4(rc4) => rc4.apply(pos, data),
            Self::Tagged(t) => t.apply(pos, data),
            Self::Prng(prng) => prng.apply(pos, data, encrypt),
            Self::Ecb { engine } => {
                let out = engine.crypt(&[], data, 0, encrypt).ok_or_else(ran)?;
                data.copy_from_slice(&out);
                Ok(())
            }
            Self::Xts {
                engine,
                sector,
                first,
            } => {
                // Whole sectors, the last perhaps shorter (IEEE 1619's stealing, at least a block).
                if !pos.is_multiple_of(*sector) {
                    return Err(ran());
                }
                let n = first.checked_add(pos / sector).ok_or_else(ran)?;
                let out = engine.crypt(&[], data, n, encrypt).ok_or_else(ran)?;
                data.copy_from_slice(&out);
                Ok(())
            }
            Self::Bytes { scheme, period } => {
                // The key's phase: run over as many bytes before as put the first in its place.
                let off = usize::try_from(pos % period).map_err(|_| ran())?;
                let mut buf = Zeroizing::new(vec![0u8; off + data.len()]);
                buf[off..].copy_from_slice(data);
                match encrypt {
                    true => bytewise::encrypt(scheme, &mut buf),
                    false => bytewise::decrypt(scheme, &mut buf),
                }
                .map_err(|e| e.to_string())?;
                data.copy_from_slice(&buf[off..]);
                Ok(())
            }
            Self::Partial {
                ranges,
                joined,
                inner,
            } => {
                for (at, run_pos, len) in runs(ranges, *joined, pos, data.len() as u64) {
                    let part = &mut data[at..at + len];
                    if encrypt {
                        inner
                            .iter()
                            .rev()
                            .try_for_each(|l| l.apply(run_pos, part, true))?;
                    } else {
                        inner
                            .iter()
                            .try_for_each(|l| l.apply(run_pos, part, false))?;
                    }
                }
                Ok(())
            }
        }
    }
}

/// The runs of `ranges` within the `n` bytes from `pos`: where each lies in them, its position within its run (or
/// among all of them, `joined`), and its length.
fn runs(ranges: &Ranges, joined: bool, pos: u64, n: u64) -> Vec<(usize, u64, usize)> {
    let end = pos + n;
    let mut out = Vec::new();
    let mut take = |start: u64, stop: u64, before: u64| {
        let (a, b) = (start.max(pos), stop.min(end));
        if a < b {
            let within = a - start + if joined { before } else { 0 };
            out.push(((a - pos) as usize, within, (b - a) as usize));
        }
    };
    match ranges {
        Ranges::First { len } => take(0, *len as u64, 0),
        Ranges::From { pos: p } => take(p.at as u64, u64::MAX, 0),
        Ranges::Every { block, len, start } => {
            let (block, len, start) = (*block as u64, *len as u64, *start as u64);
            let mut k = pos.saturating_sub(start) / block.max(1);
            loop {
                let a = start + k * block;
                if a >= end {
                    break;
                }
                take(a, a + len, k * len);
                k += 1;
            }
        }
        Ranges::List { .. } => {}
    }
    out
}

enum Kind {
    Pure(Pure),
    /// CBC or CFB: a piece runs from the ciphertext before it (the IV for the first).
    Chained {
        engine: Engine,
        iv: Vec<u8>,
        unit: u64,
    },
    /// AEAD in chunks: its stored bytes are longer than its plain bytes.
    Chunked(Box<chunk::Chunked>),
    /// A chained bytewise cipher: each byte from the stored byte before it (`seed` for the first).
    ByteChain {
        key: Zeroizing<Vec<u8>>,
        seed: u8,
        add: bool,
    },
    /// A layer over all its bytes at once (a script): its plain bytes made when data.saf opened.
    Whole(Box<whole_pass::WholePass>),
    /// PCBC or IGE: a piece runs from the chain state before it ([`carry::Carry`]); a save writes data.saf anew.
    Carried(Box<carry::Carry>),
}

struct Level {
    /// The cipher's header before its bytes (none for any other layer).
    head: u64,
    /// Its trailer after them.
    tail: u64,
    /// Its padding: the last block says how many of its bytes are plain.
    pad: Option<Padding>,
    kind: Kind,
    /// What a whole data.saf written anew holds of it ([`seal::Sealing`]).
    seal: seal::Sealing,
    /// The fewest bytes a last partial unit may hold and still be read: CFB any (a short last segment), XTS 16 (its
    /// last data unit shorter, IEEE 1619's stealing past a whole block); else a whole unit (none is partial).
    min_tail: u64,
}

impl Level {
    fn unit(&self) -> u64 {
        match &self.kind {
            Kind::Pure(p) => p.unit(),
            Kind::Chained { unit, .. } => *unit,
            Kind::Chunked(c) => c.plain(),
            Kind::Carried(c) => c.engine.block_size() as u64,
            Kind::ByteChain { .. } | Kind::Whole(_) => 1,
        }
    }

    /// Of `d` stored bytes, those read: whole units, and a last partial one of at least [`Self::min_tail`] bytes
    /// (never cut from a stream-capable mode).
    fn readable(&self, d: u64) -> u64 {
        let r = d % self.unit();
        if r >= self.min_tail { d } else { d - r }
    }

    /// Whether a save writes the whole data.saf anew for it (a padded or trailer cipher, a layer over all its bytes).
    fn anew(&self) -> bool {
        self.pad.is_some()
            || self.tail > 0
            || matches!(self.kind, Kind::Whole(_) | Kind::Carried(_))
    }

    /// Whether its last unit may be partial.
    fn partial_tail(&self) -> bool {
        self.min_tail < self.unit()
    }
}

/// A whole data.saf's layers, outermost (on the disk) first.
/// The second field: a new data.saf is being written from its start (a padded or trailer cipher's save).
struct Levels(Vec<Level>, bool);

fn io_err(e: std::io::Error) -> String {
    format!("data.saf could not be read or written ({e})")
}

fn round_up(v: u64, unit: u64) -> u64 {
    v.div_ceil(unit) * unit
}

impl Levels {
    /// The bytes the first `k` layers open to: of each, its whole units after its header (a save killed part way
    /// leaves a partial last block, which is not read; the next save writes over it).
    fn len(&self, k: usize, raw: &dyn Store) -> u64 {
        let mut n = raw.len();
        for (i, l) in self.0[..k].iter().enumerate() {
            let d = n.saturating_sub(l.head + l.tail);
            n = match &l.kind {
                Kind::Chunked(c) => self.chunked_len(i, raw, c, l.head, d),
                Kind::Whole(w) => w.len(),
                _ if l.pad.is_some() => self.padded_len(i, raw, d - d % l.unit()),
                _ => l.readable(d),
            };
        }
        n
    }

    /// The plain bytes of `d` stored bytes of chunks (level `i`'s, after `head`): a short last chunk counts only when
    /// it checks by its tag (else a killed save left it; it is not read, and the next save writes over it).
    fn chunked_len(&self, i: usize, raw: &dyn Store, c: &chunk::Chunked, head: u64, d: u64) -> u64 {
        let (s, over) = (c.stored(), c.over());
        let (whole, r) = (d / s, d % s);
        let full = whole * c.plain();
        if r <= over {
            return full;
        }
        let known = c.tail.lock().ok().and_then(|t| t.filter(|t| t.0 == d));
        let ok = known.map_or_else(
            || {
                let mut st = Zeroizing::new(vec![0u8; r as usize]);
                // Not read (cancelled, an I/O error): counted, not kept, so no save takes it for a killed one and
                // cuts it away (a save after a short chunk is refused).
                if self.read(i, raw, head + whole * s, &mut st).is_err() {
                    return true;
                }
                let ok = c.open(whole, &st).is_ok();
                if let Ok(mut t) = c.tail.lock() {
                    *t = Some((d, ok));
                }
                ok
            },
            |t| t.1,
        );
        if ok { full + r - over } else { full }
    }

    /// The bytes of `raw` its layers read: past them, only a partial block or chunk a killed save left.
    fn used(&self, raw: &dyn Store) -> u64 {
        // A file written anew by each save: nothing past its end is a killed save's.
        if self.0.iter().any(Level::anew) {
            return raw.len();
        }
        let mut n = self.len(self.0.len(), raw);
        for l in self.0.iter().rev() {
            n = l.head
                + match &l.kind {
                    Kind::Chunked(c) => c.stored_of(n),
                    _ if l.partial_tail() => n,
                    _ => round_up(n, l.unit()),
                };
        }
        n.min(raw.len())
    }

    /// `buf` filled from `pos` of chunks' plain bytes (level `k`'s): each chunk it reaches read and checked by itself.
    fn read_chunked(
        &self,
        k: usize,
        raw: &dyn Store,
        c: &chunk::Chunked,
        pos: u64,
        buf: &mut [u8],
    ) -> Result<(), String> {
        let len = self.len(k, raw);
        if pos.saturating_add(buf.len() as u64) > len {
            return Err("a read past the last chunk of data.saf".into());
        }
        let (p, s, head) = (c.plain(), c.stored(), self.0[k - 1].head);
        let mut done = 0;
        while done < buf.len() {
            super::budget::not_cancelled()?;
            let at = pos + done as u64;
            let (n, off) = (at / p, at % p);
            let here = (len - n * p).min(p);
            let mut st = Zeroizing::new(vec![0u8; (c.over() + here) as usize]);
            self.read(k - 1, raw, head + n * s, &mut st)?;
            let plain = c.open(n, &st)?;
            if plain.len() as u64 != here {
                return Err(format!("chunk {n} of data.saf does not hold its bytes"));
            }
            let take = ((here - off) as usize).min(buf.len() - done);
            buf[done..done + take].copy_from_slice(&plain[off as usize..off as usize + take]);
            done += take;
        }
        Ok(())
    }

    /// `data` written at `pos` of chunks' plain bytes (level `k`'s, the innermost): only after the last, held until a
    /// chunk fills, each chunk sealed once and appended.
    fn write_chunked(
        &self,
        k: usize,
        raw: &dyn Store,
        c: &chunk::Chunked,
        pos: u64,
        data: &[u8],
    ) -> Result<(), String> {
        let len = self.len(k, raw);
        let mut pending = c.pending.lock().map_err(|_| "its held bytes were lost")?;
        // A write at the end starts anew: what a failed save held is dropped.
        if pos == len {
            pending.clear();
        }
        if pos < len {
            return Err(
                "a chunk of data.saf is sealed once: bytes before its end are not written again"
                    .into(),
            );
        }
        if pos != len + pending.len() as u64 {
            return Err("a write would leave a gap in data.saf".into());
        }
        if !len.is_multiple_of(c.plain()) {
            return Err("data.saf ends in a chunk shorter than its others, which another program wrote: a chunk is \
                 sealed once, so nothing is appended after it"
                .into());
        }
        let p = c.plain() as usize;
        let mut at = len;
        let mut rest = data;
        while !rest.is_empty() {
            super::budget::not_cancelled()?;
            let take = (p - pending.len()).min(rest.len());
            if pending.capacity() < p {
                pending
                    .try_reserve_exact(p)
                    .map_err(|_| "there is not the memory to hold a chunk")?;
            }
            pending.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if pending.len() == p {
                self.seal_chunk(k, raw, c, at, &pending)?;
                pending.clear();
                at += p as u64;
            }
        }
        Ok(())
    }

    /// `plain` (a whole chunk's) sealed as the chunk at plain position `at` of level `k` and written after the last.
    fn seal_chunk(
        &self,
        k: usize,
        raw: &dyn Store,
        c: &chunk::Chunked,
        at: u64,
        plain: &[u8],
    ) -> Result<(), String> {
        let n = at / c.plain();
        let sealed = c.seal(n, plain)?;
        self.write(k - 1, raw, self.0[k - 1].head + n * c.stored(), &sealed)
    }

    /// The bytes a chunked innermost level holds sealed, its last chunk filled with zeros.
    fn flush(&self, raw: &dyn Store) -> Result<(), String> {
        if self.1 {
            return self.seal_flush(raw);
        }
        let k = self.0.len();
        let Some(Kind::Chunked(c)) = self.0.last().map(|l| &l.kind) else {
            return Ok(());
        };
        let len = self.len(k, raw);
        let mut pending = c.pending.lock().map_err(|_| "its held bytes were lost")?;
        if pending.is_empty() {
            return Ok(());
        }
        let mut whole = Zeroizing::new(vec![0u8; c.plain() as usize]);
        whole[..pending.len()].copy_from_slice(&pending);
        self.seal_chunk(k, raw, c, len, &whole)?;
        pending.clear();
        Ok(())
    }

    /// `buf` filled from `pos` of what the first `k` layers open to.
    fn read(&self, k: usize, raw: &dyn Store, pos: u64, buf: &mut [u8]) -> Result<(), String> {
        let Some(level) = k.checked_sub(1).map(|i| &self.0[i]) else {
            return raw.read_at(pos, buf).map_err(io_err);
        };
        super::budget::not_cancelled()?;
        if let Kind::Chunked(c) = &level.kind {
            return self.read_chunked(k, raw, c, pos, buf);
        }
        if let Kind::Whole(w) = &level.kind {
            return w.read(pos, buf);
        }
        let unit = level.unit();
        let mut done = 0;
        while done < buf.len() {
            super::budget::not_cancelled()?;
            let p = pos + done as u64;
            let a = p - p % unit;
            let want = (buf.len() - done).min(PIECE);
            // Whole units: a read lies within the bytes, so within their whole units (padding included); a partial
            // last one where the mode reads one (CFB, XTS).
            let mut b = round_up(p + want as u64, unit);
            if level.partial_tail() {
                b = b.min(self.len(k, raw));
            }
            let mut piece = Zeroizing::new(vec![0u8; (b - a) as usize]);
            self.read(k - 1, raw, a + level.head, &mut piece)?;
            match &level.kind {
                Kind::Pure(op) => op.apply(a, &mut piece, false)?,
                Kind::Chunked(_) => return Err("chunks are read by themselves".into()),
                Kind::Whole(_) => return Err("its bytes are read by themselves".into()),
                Kind::Chained { engine, .. } => {
                    let prev = self.before(k, raw, a)?;
                    let out = engine
                        .crypt(&prev, &piece, 0, false)
                        .ok_or("it does not decrypt these bytes")?;
                    piece.copy_from_slice(&out);
                }
                Kind::ByteChain { key, add, .. } => {
                    let prev = self.byte_before(k, raw, a)?;
                    byte_chain(key, *add, a, prev, &mut piece, false)?;
                }
                Kind::Carried(c) => {
                    let state = self.carried_at(k, raw, c, a)?;
                    let (plain, next) = c.open(&state, &piece)?;
                    piece.copy_from_slice(&plain);
                    c.remember(b, next);
                }
            }
            let from = (p - a) as usize;
            buf[done..done + want].copy_from_slice(&piece[from..from + want]);
            done += want;
        }
        Ok(())
    }

    /// The block of the IV and ciphertext before `pos` of layer `k`'s bytes: what a chained mode's piece runs from.
    fn before(&self, k: usize, raw: &dyn Store, pos: u64) -> Result<Vec<u8>, String> {
        let level = &self.0[k - 1];
        let Kind::Chained { engine, iv, .. } = &level.kind else {
            return Ok(Vec::new());
        };
        let bs = engine.block_size() as u64;
        let mut out = vec![0u8; bs as usize];
        if pos >= bs {
            self.read(k - 1, raw, level.head + pos - bs, &mut out)?;
        } else {
            let n = pos as usize;
            out[..bs as usize - n].copy_from_slice(iv.get(n..).ok_or("its IV is short")?);
            self.read(k - 1, raw, level.head, &mut out[bs as usize - n..])?;
        }
        Ok(out)
    }

    /// `data` written at `pos` (no further than the end) of what the first `k` layers open to.
    fn write(&self, k: usize, raw: &dyn Store, pos: u64, data: &[u8]) -> Result<(), String> {
        let Some(level) = k.checked_sub(1).map(|i| &self.0[i]) else {
            return raw.write_at(pos, data).map_err(io_err);
        };
        super::budget::not_cancelled()?;
        if self.1 {
            return self.seal_write(k, raw, pos, data);
        }
        if level.anew() {
            return Err(seal::ANEW.into());
        }
        if let Kind::Chunked(c) = &level.kind {
            return self.write_chunked(k, raw, c, pos, data);
        }
        let len = self.len(k, raw);
        if pos > len {
            return Err("a write would leave a gap in data.saf".into());
        }
        match &level.kind {
            Kind::Pure(op) => self.write_pure(k, raw, op, level.head, len, pos, data),
            Kind::Chained { engine, unit, .. } => {
                self.write_chained(k, raw, engine, *unit, len, pos, data)
            }
            Kind::Chunked(_) => Err("chunks are written by themselves".into()),
            Kind::Whole(_) | Kind::Carried(_) => Err(seal::ANEW.into()),
            Kind::ByteChain { key, add, .. } => {
                // Each byte after runs from the one before: the write reaches the end, or the bytes after would not open.
                if pos + (data.len() as u64) < len {
                    return Err("a chained bytewise cipher is written only to its end".into());
                }
                let mut prev = self.byte_before(k, raw, pos)?;
                for (i, part) in data.chunks(PIECE).enumerate() {
                    super::budget::not_cancelled()?;
                    let at = pos + (i * PIECE) as u64;
                    let mut piece = Zeroizing::new(part.to_vec());
                    byte_chain(key, *add, at, prev, &mut piece, true)?;
                    self.write(k - 1, raw, level.head + at, &piece)?;
                    prev = piece[piece.len() - 1];
                }
                Ok(())
            }
        }
    }

    /// The stored byte before `pos` of chained bytewise level `k` (its seed for the first).
    fn byte_before(&self, k: usize, raw: &dyn Store, pos: u64) -> Result<u8, String> {
        let level = &self.0[k - 1];
        let Kind::ByteChain { seed, .. } = &level.kind else {
            return Ok(0);
        };
        if pos == 0 {
            return Ok(*seed);
        }
        let mut b = [0u8];
        self.read(k - 1, raw, level.head + pos - 1, &mut b)?;
        Ok(b[0])
    }

    #[allow(clippy::too_many_arguments)]
    fn write_pure(
        &self,
        k: usize,
        raw: &dyn Store,
        op: &Pure,
        head: u64,
        len: u64,
        pos: u64,
        data: &[u8],
    ) -> Result<(), String> {
        let unit = op.unit();
        let mut done = 0;
        while done < data.len() {
            super::budget::not_cancelled()?;
            let p = pos + done as u64;
            let a = p - p % unit;
            let want = (data.len() - done).min(PIECE);
            let end = p + want as u64;
            let b = round_up(end, unit);
            let mut piece = Zeroizing::new(vec![0u8; (b - a) as usize]);
            // What lies there already around the new bytes; past the end, zeros fill the block.
            if a < p {
                self.read(k, raw, a, &mut piece[..(p - a) as usize])?;
            }
            let old_end = len.min(b);
            if end < old_end {
                self.read(
                    k,
                    raw,
                    end,
                    &mut piece[(end - a) as usize..(old_end - a) as usize],
                )?;
            }
            piece[(p - a) as usize..(end - a) as usize].copy_from_slice(&data[done..done + want]);
            op.apply(a, &mut piece, true)?;
            self.write(k - 1, raw, a + head, &piece)?;
            done += want;
        }
        Ok(())
    }

    /// A chained mode's write: every block from the one `pos` lies in to the end is encrypted again, piece by piece,
    /// each old piece opened before it is written over.
    #[allow(clippy::too_many_arguments)]
    fn write_chained(
        &self,
        k: usize,
        raw: &dyn Store,
        engine: &Engine,
        unit: u64,
        len: u64,
        pos: u64,
        data: &[u8],
    ) -> Result<(), String> {
        let head = self.0[k - 1].head;
        let bs = engine.block_size();
        let end = pos + data.len() as u64;
        let a = pos - pos % unit;
        let stop = round_up(len.max(end), unit);
        let mut prev_old = self.before(k, raw, a)?;
        let mut prev_new = prev_old.clone();
        let last = |prev: &[u8], c: &[u8]| -> Vec<u8> {
            let joined = [prev, c].concat();
            joined[joined.len() - bs..].to_vec()
        };
        let mut cur = a;
        while cur < stop {
            super::budget::not_cancelled()?;
            let w_end = (cur + PIECE as u64).min(stop);
            let mut plain = Zeroizing::new(vec![0u8; (w_end - cur) as usize]);
            let old_end = len.min(w_end);
            if old_end > cur {
                let mut c = vec![0u8; (old_end - cur) as usize];
                self.read(k - 1, raw, head + cur, &mut c)?;
                let p = engine
                    .crypt(&prev_old, &c, 0, false)
                    .ok_or("it does not decrypt these bytes")?;
                plain[..p.len()].copy_from_slice(&p);
                prev_old = last(&prev_old, &c);
            }
            let (lo, hi) = (cur.max(pos), w_end.min(end));
            if lo < hi {
                plain[(lo - cur) as usize..(hi - cur) as usize]
                    .copy_from_slice(&data[(lo - pos) as usize..(hi - pos) as usize]);
            }
            let c = engine
                .crypt(&prev_new, &plain, 0, true)
                .ok_or("it does not encrypt these bytes")?;
            self.write(k - 1, raw, head + cur, &c)?;
            prev_new = last(&prev_new, &c);
            cur = w_end;
        }
        Ok(())
    }
}

/// A random-number bytewise cipher's generator, seed (`None`: from its key) and how it combines with each byte.
fn prng_of(scheme: &Scheme) -> Option<(Gen, Option<u32>, Combine)> {
    Some(match *scheme {
        Scheme::Lcg {
            mul,
            inc,
            seed,
            shift,
        } => (Gen::Lcg { mul, inc, shift }, Some(seed), Combine::Xor),
        Scheme::Xorshift32 { seed } => (Gen::Xorshift32, Some(seed), Combine::Xor),
        Scheme::Mt19937 { seed } => (Gen::Mt19937, Some(seed), Combine::Xor),
        Scheme::Prng {
            generator,
            seed,
            combine,
        } => (generator, seed, combine),
        _ => return None,
    })
}

/// `data`, the bytes from `pos` of a chained bytewise cipher under `key` (xor, or `add`), opened or written; `prev`
/// the stored byte before them.
fn byte_chain(
    key: &[u8],
    add: bool,
    pos: u64,
    prev: u8,
    data: &mut [u8],
    encrypt: bool,
) -> Result<(), String> {
    if key.is_empty() {
        return Err("a bytewise key is 1 to 4096 bytes".into());
    }
    // The key turned to its phase at `pos`, and the chain begun from the byte before.
    let off = (pos % key.len() as u64) as usize;
    let turned = Zeroizing::new([&key[off..], &key[..off]].concat());
    let key = SecretBytes::new(&turned).map_err(|_| "a bytewise key is 1 to 4096 bytes")?;
    let scheme = match add {
        true => ByteScheme::AddChain { key, seed: prev },
        false => ByteScheme::XorChain { key, seed: prev },
    };
    match encrypt {
        true => bytewise::encrypt(&scheme, data),
        false => bytewise::decrypt(&scheme, data),
    }
    .map_err(|e| e.to_string())
}

/// A new header for a cipher over a whole data.saf: zeros, its IV and the salts its key steps read made at random.
fn fresh_head(recipe: &Recipe, key: &[KeyStep], iv: &[KeyStep]) -> Result<Vec<u8>, String> {
    // Its header then its trailer, as a level reads them ([`level_of`]): a position from the end lies in the trailer.
    let mut head = vec![0u8; recipe.header + recipe.trailer];
    let mut spans = Vec::new();
    fresh_spans(key, &mut spans);
    fresh_spans(iv, &mut spans);
    if let Iv::At { pos } = recipe.iv {
        spans.push((pos, recipe.iv_len()));
    }
    for (pos, len) in spans {
        let start = pos
            .offset(head.len())
            .ok_or("a salt or IV lies outside its header")?;
        let at = head
            .get_mut(start..start.saturating_add(len))
            .ok_or("a salt or IV lies outside its header")?;
        super::cipher::fill_random(at).map_err(|e| e.to_string())?;
    }
    Ok(head)
}

/// One layer keyed: a cipher's from its header and trailer, `head` (the trailer after the header).
fn level_of(layer: &Layer, head: &[u8], run: &Run) -> Result<Level, String> {
    if let Layer::Cipher {
        recipe,
        key,
        iv,
        sbox,
    } = layer
    {
        let (_, d) = derive(recipe, key, iv, head, run)?;
        let mut r = recipe.clone();
        if let Some(s) = sbox_of(sbox, run, head)? {
            r.sbox = Some(s);
        }
        let engine = Engine::new(&r, &d.key)?;
        let iv = r
            .iv(head, d.iv.as_deref().map(|v| &v[..]))
            .ok_or("its IV does not fit its header")?;
        let kind = match r.mode {
            _ if tagged(&r) => {
                let aad = match r.aad_header {
                    true => head.get(..r.header).unwrap_or_default().to_vec(),
                    false => Vec::new(),
                };
                Kind::Pure(Pure::Tagged(Box::new(tag::Tagged::new(
                    &r, engine, iv, aad,
                )?)))
            }
            _ if r.chunk.is_some() && r.aead() => {
                let c = r.chunk.ok_or("its chunks are not stated")?;
                let base = match c.nonce {
                    super::recipe::Step::Stored => Vec::new(),
                    _ => iv,
                };
                Kind::Chunked(Box::new(chunk::Chunked::new(&r, c, engine, base)?))
            }
            Mode::Ofb => Kind::Pure(Pure::Ofb(chunk::Ofb::new(engine, iv))),
            // Its state past its drop made once ([`super::budget::rc4`]), then kept every piece.
            Mode::Stream if matches!(r.stream, Some(StreamSpec::Rc4 { .. })) => {
                let first = engine.rc4().ok_or("RC4 is not keyed")?;
                Kind::Pure(Pure::Rc4(chunk::Rc4::new(first)))
            }
            Mode::Pcbc | Mode::Ige => {
                Kind::Carried(Box::new(carry::Carry::new(engine, iv, r.mode == Mode::Ige)))
            }
            Mode::Cbc | Mode::Cfb => Kind::Chained {
                unit: match r.mode {
                    Mode::Cfb => r.segment.unwrap_or(r.bs()) as u64,
                    _ => r.bs() as u64,
                },
                engine,
                iv,
            },
            Mode::Ecb => Kind::Pure(Pure::Ecb { engine }),
            Mode::Xts => {
                let x = r
                    .xts
                    .ok_or("XTS over a whole data.saf states its sector size")?;
                Kind::Pure(Pure::Xts {
                    engine,
                    sector: x.sector as u64,
                    first: x.first,
                })
            }
            _ => Kind::Pure(Pure::Keystream { engine, iv }),
        };
        let pad = match r.pad() {
            Some(super::recipe::Pad::Std(p)) if p != Padding::None => Some(p),
            _ => None,
        };
        return Ok(Level {
            head: recipe.header as u64,
            tail: recipe.trailer as u64,
            pad,
            kind,
            seal: seal::Sealing::new(head.get(recipe.header..).unwrap_or_default()),
            min_tail: match r.mode {
                Mode::Cfb => 1,
                Mode::Xts => 16,
                _ => u64::MAX,
            },
        });
    }
    let kind = match layer {
        Layer::Bytewise {
            scheme: scheme @ (Scheme::XorChain { seed } | Scheme::AddChain { seed }),
            key,
        } => Kind::ByteChain {
            key: run_steps_once(key, run, &[], true)?,
            seed: *seed,
            add: matches!(scheme, Scheme::AddChain { .. }),
        },
        _ => Kind::Pure(pure_of(layer, run)?),
    };
    Ok(Level {
        head: 0,
        tail: 0,
        pad: None,
        kind,
        seal: seal::Sealing::new(&[]),
        min_tail: u64::MAX,
    })
}

fn pure_of(layer: &Layer, run: &Run) -> Result<Pure, String> {
    Ok(match layer {
        Layer::Cipher { .. } => match level_of(layer, &[], run)?.kind {
            Kind::Pure(p) => p,
            Kind::Chained { .. } | Kind::Carried(_) => {
                return Err(per_entry("a chained mode inside a partial layer"));
            }
            Kind::Chunked(_) => return Err(per_entry("a cipher in chunks inside a partial layer")),
            Kind::ByteChain { .. } | Kind::Whole(_) => {
                return Err("a cipher is never a bytewise chain or a script".into());
            }
        },
        Layer::Xor { with } => {
            let key = bytes_of(with, run, &[])?;
            Pure::Bytes {
                period: key.len().max(1) as u64,
                scheme: ByteScheme::Xor {
                    key: SecretBytes::new(&key).map_err(|_| "a xor pattern is 1 to 4096 bytes")?,
                },
            }
        }
        Layer::Bytewise { scheme, key } if prng_of(scheme).is_some() => {
            let Some((generator, seed, combine)) = prng_of(scheme) else {
                return Err("not a random-number bytewise cipher".into());
            };
            let seed = match seed {
                Some(s) => s,
                None => {
                    let k = run_steps_once(key, run, &[], true)?;
                    u32::from_le_bytes(
                        k.get(..4)
                            .and_then(|k| k.try_into().ok())
                            .ok_or("a generator's seed from its key takes 4 key bytes")?,
                    )
                }
            };
            Pure::Prng(chunk::Prng::new(generator, seed, combine)?)
        }
        Layer::Bytewise { scheme, key } => {
            let k = match scheme.keyed() {
                true => Some(run_steps_once(key, run, &[], true)?),
                false => None,
            };
            let period = period_of(scheme, k.as_ref().map_or(1, |k| k.len()))? as u64;
            let secret = k
                .map(|k| SecretBytes::new(&k).map_err(|_| "a bytewise key is 1 to 4096 bytes"))
                .transpose()?;
            Pure::Bytes {
                scheme: scheme
                    .with(secret)
                    .ok_or("this bytewise cipher takes no such key")?,
                period,
            }
        }
        Layer::Partial {
            ranges,
            joined,
            layers,
        } => Pure::Partial {
            ranges: ranges.clone(),
            joined: *joined,
            inner: flat(layers)
                .into_iter()
                .map(|l| pure_of(l, run))
                .collect::<Result<_, _>>()?,
        },
        _ => return Err(per_entry("this layer")),
    })
}

/// A whole data.saf's recipe keyed for one file.
struct Whole {
    bound: Arc<Bound>,
    levels: Levels,
    /// Why it cannot be written: a recipe that combines its key with the data, its key writes not allowed.
    read_only: Option<String>,
}

impl Whole {
    /// Keyed from the headers `raw` holds; a new (empty) one is given new headers first when `create`.
    fn new(bound: &Arc<Bound>, raw: &dyn Store, create: bool) -> Result<Self, String> {
        let doc = &bound.doc;
        levels_ok(&doc.layers)?;
        let ctx = saf_context(bound);
        let _host = studio_script::host_scope();
        let run = Run::new(&ctx, &doc.params).naming(doc.role_names());
        let all = flat(&doc.layers);
        let whole: Vec<Option<String>> = (0..all.len()).map(|i| in_memory(&all, i)).collect();
        let mut levels = Levels(
            Vec::new(),
            create
                && all
                    .iter()
                    .zip(&whole)
                    .any(|(l, w)| sealed_anew(l) || w.is_some()),
        );
        let mut read_only = None;
        for (layer, why) in all.into_iter().zip(whole) {
            let k = levels.0.len();
            let pass = match (layer, why) {
                (_, Some(why)) => Some(whole_pass::Pass::Layer { layer, why }),
                (
                    Layer::Script {
                        source,
                        lang,
                        roles,
                    },
                    None,
                ) => Some(whole_pass::Pass::Script(whole_pass::Script {
                    source,
                    lang: *lang,
                    roles,
                })),
                _ => None,
            };
            if let Some(pass) = pass {
                // Its plain bytes made now, by one pass over the bytes below it (none in a new data.saf).
                let len = if create { 0 } else { levels.len(k, raw) };
                let read = |pos: u64, buf: &mut [u8]| levels.read(k, raw, pos, buf);
                let pass = whole_pass::WholePass::open(bound, pass, len, &read)?;
                read_only = read_only.or_else(|| pass.read_only_reason());
                levels.0.push(Level {
                    head: 0,
                    tail: 0,
                    pad: None,
                    kind: Kind::Whole(Box::new(pass)),
                    seal: seal::Sealing::new(&[]),
                    min_tail: u64::MAX,
                });
                continue;
            }
            let mut head = Vec::new();
            // Its header alone: a new data.saf no save has sealed yet (its trailer, a tag among it, comes with the
            // first save), read as empty.
            let mut unsealed = false;
            if let Layer::Cipher {
                recipe, key, iv, ..
            } = layer
            {
                if create && (levels.1 || levels.len(k, raw) == 0) {
                    head = fresh_head(recipe, key, iv)?;
                    levels.write(k, raw, 0, &head[..recipe.header])?;
                } else {
                    let len = levels.len(k, raw);
                    head = vec![0u8; recipe.header + recipe.trailer];
                    unsealed = recipe.trailer > 0 && len == recipe.header as u64;
                    if len < head.len() as u64 && !unsealed {
                        return Err(
                            "data.saf is shorter than its recipe's header and trailer".into()
                        );
                    }
                    levels.read(k, raw, 0, &mut head[..recipe.header])?;
                    if !unsealed {
                        levels.read(
                            k,
                            raw,
                            len - recipe.trailer as u64,
                            &mut head[recipe.header..],
                        )?;
                    }
                }
            }
            let level = level_of(layer, &head, &run)?;
            if let Kind::Pure(Pure::Tagged(t)) = &level.kind
                && !create
                && !unsealed
            {
                check_tag(t, &levels, k, raw, &head, &level)?;
            }
            levels.0.push(level);
        }
        if !create {
            levels.check_padding(raw)?;
            // Chunk numbers that already held bytes (a killed save's partial chunk among them).
            for (i, l) in levels.0.iter().enumerate() {
                if let Kind::Chunked(c) = &l.kind {
                    let d = levels.len(i, raw).saturating_sub(l.head);
                    c.sealed_before(d.div_ceil(c.stored()));
                }
            }
        }
        let read_only = (doc.exposes_keys() && !bound.key_writes)
            .then(|| super::doc::KEY_WRITES.to_string())
            .or_else(|| doc.read_only_reason())
            .or(read_only);
        Ok(Self {
            bound: Arc::clone(bound),
            levels,
            read_only,
        })
    }

    fn len(&self, raw: &dyn Store) -> u64 {
        self.levels.len(self.levels.0.len(), raw)
    }

    fn read(&self, raw: &dyn Store, pos: u64, buf: &mut [u8]) -> Result<(), String> {
        self.levels.read(self.levels.0.len(), raw, pos, buf)
    }

    fn write(&self, raw: &dyn Store, pos: u64, data: &[u8]) -> Result<(), String> {
        if let Some(why) = &self.read_only {
            return Err(why.clone());
        }
        self.levels.write(self.levels.0.len(), raw, pos, data)
    }

    fn flush(&self, raw: &dyn Store) -> Result<(), String> {
        if let Some(why) = &self.read_only {
            return Err(why.clone());
        }
        self.levels.flush(raw)
    }

    /// Whether its innermost layer is AEAD in chunks, each checked by its tag.
    fn in_chunks(&self) -> bool {
        matches!(
            self.levels.0.last().map(|l| &l.kind),
            Some(Kind::Chunked(_))
        )
    }
}

/// Refused unless the tag in `head` (its header and trailer) is the one the stored bytes of level `k` (from `levels`)
/// make: not its key, or data.saf was changed.
fn check_tag(
    t: &tag::Tagged,
    levels: &Levels,
    k: usize,
    raw: &dyn Store,
    head: &[u8],
    level: &Level,
) -> Result<(), String> {
    let d = levels.len(k, raw).saturating_sub(level.head + level.tail);
    let made = t.tag(d, &mut |pos, buf| {
        levels.read(k, raw, level.head + pos, buf)
    })?;
    let at = level.head as usize + t.at;
    let stored = head
        .get(at..at + t.tag_len())
        .ok_or("its tag does not fit its trailer")?;
    match tag::same(&made, stored) {
        true => Ok(()),
        false => Err(
            "its tag does not check: data.saf is not sealed with this key, or it was changed"
                .into(),
        ),
    }
}

fn saf_context(bound: &Bound) -> Context<'_> {
    Context {
        scripts: bound.scripts,
        key_writes: bound.key_writes,
        index: bound.index.as_deref(),
        ..Context::new(&bound.roles, "data.saf")
    }
}

/// An index's file, for a per-entry recipe's context.
struct Named {
    offset: u64,
    size: u64,
    index: u64,
    path: Vec<u8>,
    /// The index's field after its size (its time), when known.
    time: Option<u64>,
}

/// A per-entry recipe and the index's files by offset.
struct Entries {
    bound: Arc<Bound>,
    files: Vec<Named>,
    /// The bytes of a path that are the root folder's name and its `\\` (0 when the root has none).
    root: usize,
    /// Its key bytes that do not depend on the entry, made once.
    keys: super::KeyCache,
    /// The entries opened whose plain size is not confirmed, by offset and stored size, and why.
    unconfirmed: std::sync::Mutex<Vec<(u64, u64, String)>>,
}

/// An entry opened, or sealed with what its owner should be told.
enum Ran {
    /// Its plain bytes, and why their size is not confirmed when it is not.
    /// Then whether it proved its key ([`proof::proves`]).
    Opened(Zeroizing<Vec<u8>>, Option<String>, bool),
    Sealed(super::doc::Saved),
}

/// The most bytes an entry of a per-entry recipe is stored in: its plain bytes are at most [`MAX_OUTPUT`], and a
/// recipe's frames, tags and text form add to them (base64 a third).
pub const MAX_ENTRY_STORED: u64 = 2 * MAX_OUTPUT as u64;

fn too_large(n: u64) -> String {
    format!(
        "an entry of {n} bytes is larger than a recipe for entries opens or seals ({} MiB plain, {} MiB stored)",
        MAX_OUTPUT >> 20,
        MAX_ENTRY_STORED >> 20
    )
}

/// `n` zero bytes, or why there is not the memory for them (never an abort).
fn zeros(n: u64) -> Result<Vec<u8>, String> {
    let n = usize::try_from(n).map_err(|_| "more bytes than this machine addresses")?;
    let mut v = Vec::new();
    v.try_reserve_exact(n)
        .map_err(|_| format!("there is not the memory to read {n} bytes"))?;
    v.resize(n, 0);
    Ok(v)
}

impl Entries {
    /// The file stored at `offset`, `size` bytes or more of it: of those, the shortest. Files an index lays over each
    /// other (the same offset and size) share the first's context: its path, name and number key them all. One search of the files
    /// sorted by offset and size (however many files a crafted index puts at one offset).
    fn at(&self, offset: u64, size: u64) -> Option<&Named> {
        let i = self
            .files
            .partition_point(|f| (f.offset, f.size) < (offset, size));
        self.files.get(i).filter(|f| f.offset == offset)
    }

    /// `stored` (an entry's bytes) opened as the entry `info`, and whether a check under its key proved that
    /// ([`proof::proves`]).
    fn open(&self, info: &Named, stored: &[u8]) -> Result<(Zeroizing<Vec<u8>>, bool), String> {
        if stored.len() as u64 > MAX_ENTRY_STORED {
            return Err(too_large(stored.len() as u64));
        }
        // An entry the index gives 0 bytes stores nothing, so its plain bytes are none (no header, IV or frame
        // to read them from); [`Self::seal`] stores an empty file so.
        if stored.is_empty() {
            return Ok((Zeroizing::new(Vec::new()), false));
        }
        // Detection never reaches here: these are entries of an archive whose recipe was chosen, so a codec stream cut
        // short is read as far as it goes (labelled, never verified) once the strict open fails.
        let ran = self
            .run(info, stored, true, false)
            .or_else(|why| self.run(info, stored, true, true).map_err(|_| why));
        // An entry that does not open (a codec stream cut short among them) is not refused for its archive: its size
        // is not confirmed, so no save rewrites or moves it, and saves that keep it go ahead.
        let (plain, unconfirmed) = match ran {
            Ok(Ran::Opened(plain, why, proven)) => (Ok((plain, proven && why.is_none())), why),
            Ok(Ran::Sealed(s)) => (Ok((Zeroizing::new(s.bytes), false)), None),
            Err(why) => {
                let label = format!(
                    "{}: it does not open ({why})",
                    super::doc::PLAIN_SIZE_UNCONFIRMED
                );
                (Err(why), Some(label))
            }
        };
        if let Some(why) = unconfirmed {
            let mut seen = self
                .unconfirmed
                .lock()
                .map_err(|_| "its entries' labels were lost")?;
            if !seen
                .iter()
                .any(|(o, n, _)| (*o, *n) == (info.offset, info.size))
            {
                seen.push((info.offset, info.size, why));
            }
        }
        plain
    }

    /// `plain` (an entry's bytes) sealed as the entry `info`.
    fn seal(&self, info: &Named, plain: &[u8]) -> Result<super::doc::Saved, String> {
        if plain.len() > MAX_OUTPUT {
            return Err(too_large(plain.len() as u64));
        }
        if plain.is_empty() {
            return Ok(super::doc::Saved {
                bytes: Vec::new(),
                warnings: Vec::new(),
            });
        }
        self.run(info, plain, false, false).map(|r| match r {
            Ran::Sealed(s) => s,
            Ran::Opened(plain, ..) => super::doc::Saved {
                bytes: plain.to_vec(),
                warnings: Vec::new(),
            },
        })
    }

    /// `data` (an entry's bytes) opened or sealed as the entry `info`.
    fn run(&self, info: &Named, data: &[u8], open: bool, salvage: bool) -> Result<Ran, String> {
        let name_at = info
            .path
            .iter()
            .rposition(|&b| b == b'\\')
            .map_or(0, |i| i + 1);
        let (name, path) = (
            crate::file_name::decode_ansi(&info.path[name_at..]),
            crate::file_name::decode_ansi(&info.path),
        );
        let b = &self.bound;
        let ctx = Context {
            scripts: b.scripts,
            key_writes: b.key_writes,
            path: &path,
            keys: Some(&self.keys),
            index: b.index.as_deref(),
            salvage,
            ..Context::new(&b.roles, &name)
        }
        .with_entry(EntryInfo {
            name: &info.path[name_at..],
            path: &info.path,
            offset: info.offset,
            size: info.size,
            index: info.index,
            time: info.time,
            root: self.root,
        });
        let doc = &b.doc;
        if open {
            // The opened bytes themselves, never copied.
            let opened = doc.decrypt(data, &ctx)?;
            let why = super::doc::Kept::unconfirmed(&opened.kept);
            // Nothing came out, so nothing was checked (a codec's stated size of 0 stands with no stream).
            let proven = !opened.plain.is_empty() && proof::proves(doc, opened.verification);
            return Ok(Ran::Opened(opened.plain, why, proven));
        }
        if doc.exposes_keys() && !b.key_writes {
            return Err(super::doc::KEY_WRITES.into());
        }
        let kept: Vec<Kept> = doc.layers.iter().map(fresh).collect();
        doc.encrypt_noting(data, &ctx, &kept).map(Ran::Sealed)
    }
}

/// A data.saf opened with its recipes: over the whole file ([`Target::Saf`]), over each entry ([`Target::Entry`]), or
/// both (the entry's within the whole's). `Debug` shows no key.
pub struct SafCrypt {
    whole: Option<Whole>,
    entries: Option<Entries>,
}

impl std::fmt::Debug for SafCrypt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "SafCrypt(whole: {}, entries: {})",
            self.whole.is_some(),
            self.entries.is_some()
        )
    }
}

/// A data.saf entry a save writes: its place in the new index, path, and where and how long it is stored.
#[derive(Debug, Clone, Copy)]
pub struct EntryAt<'a> {
    pub path: &'a [u8],
    pub offset: u64,
    pub size: u64,
    pub index: u64,
    /// The index's field after the entry's size (its time), when the index has one.
    pub time: Option<u64>,
}

impl SafCrypt {
    /// The recipes of `keys` for the data.saf of `index`, keyed from its bytes in `raw`; none when no key has a
    /// recipe for a data.saf. The first key with a recipe for the whole file and the first with one for its entries
    /// are taken.
    pub fn attach(index: &Sah, keys: &[SahKey], raw: &dyn Store) -> Result<Option<Self>, String> {
        Self::open(index, None, keys, raw, false)
    }

    /// [`Self::attach`], its recipes given `stored`, the client's data.sah as stored ([`Context::index`]).
    pub fn attach_with_index(
        index: &Sah,
        stored: &[u8],
        keys: &[SahKey],
        raw: &dyn Store,
    ) -> Result<Option<Self>, String> {
        Self::open(index, Some(stored), keys, raw, false)
    }

    /// [`Self::create`], its recipes given `stored`, the client's data.sah as stored ([`Context::index`]).
    pub fn create_with_index(
        index: &Sah,
        stored: &[u8],
        keys: &[SahKey],
        raw: &dyn Store,
    ) -> Result<Option<Self>, String> {
        Self::open(index, Some(stored), keys, raw, true)
    }

    /// [`Self::attach`] to a new, empty data.saf: each cipher over the whole file is given a new header.
    pub fn create(index: &Sah, keys: &[SahKey], raw: &dyn Store) -> Result<Option<Self>, String> {
        Self::open(index, None, keys, raw, true)
    }

    fn open(
        index: &Sah,
        stored: Option<&[u8]>,
        keys: &[SahKey],
        raw: &dyn Store,
        create: bool,
    ) -> Result<Option<Self>, String> {
        let pick = |t: Target| {
            keys.iter()
                .filter_map(|k| k.recipe.as_ref())
                .find(|b| b.doc.target == t)
                .map(|b| match stored {
                    Some(s) => Arc::new(Bound {
                        index: Some(Arc::from(s)),
                        ..Bound::clone(b)
                    }),
                    None => Arc::clone(b),
                })
        };
        let (whole, entry) = (pick(Target::Saf), pick(Target::Entry));
        if whole.is_none() && entry.is_none() {
            return Ok(None);
        }
        let whole = whole
            .map(|b| Whole::new(&b, raw, create))
            .transpose()
            .map_err(|why| format!("data.saf's recipe: {why}"))?;
        let entries = entry.map(|bound| {
            let mut files: Vec<Named> = index
                .files()
                .into_iter()
                .enumerate()
                .map(|(i, (path, f))| Named {
                    offset: f.offset,
                    size: u64::from(f.size),
                    index: i as u64,
                    path,
                    time: Some(u64::from(f.kept)),
                })
                .collect();
            files.sort_by_key(|f| (f.offset, f.size));
            let root = crate::sah::name_text(&index.root.name);
            Entries {
                bound,
                files,
                root: if root.is_empty() { 0 } else { root.len() + 1 },
                keys: super::KeyCache::default(),
                unconfirmed: Default::default(),
            }
        });
        Ok(Some(Self { whole, entries }))
    }

    /// Whether it opens each entry by itself (an entry's stored bytes are not its plain bytes, nor as long).
    pub fn per_entry(&self) -> bool {
        self.entries.is_some()
    }

    /// The bytes of `raw` its recipe reads; past them lies only a partial block a killed save left, which a save
    /// cuts away before it appends.
    pub fn used_len(&self, raw: &dyn Store) -> u64 {
        self.whole
            .as_ref()
            .map_or_else(|| raw.len(), |w| w.levels.used(raw))
    }

    /// The plain bytes of the whole data.saf: an entry's offset counts in them. Through a layer of whole units (a block
    /// mode, XTS sectors) it is whole units: up to a unit less one of zeros lie past the last byte a save wrote. The
    /// index names none of them and an entry reads only its own bytes, so they never change what an entry reads back;
    /// the next save appends after them. (No recipe field states the exact length, so none is kept.)
    pub fn len(&self, raw: &dyn Store) -> u64 {
        self.whole
            .as_ref()
            .map_or_else(|| raw.len(), |w| w.len(raw))
    }

    /// `size` bytes from `offset` of the whole data.saf's plain bytes, an entry's stored bytes.
    pub fn read_stored(&self, raw: &dyn Store, offset: u64, size: u64) -> Result<Vec<u8>, String> {
        // Inside the file before a byte is allotted.
        let len = self.len(raw);
        if offset.checked_add(size).is_none_or(|end| end > len) {
            return Err(format!(
                "{size} bytes at offset {offset} lie past the end of data.saf ({len} bytes)"
            ));
        }
        let mut out = zeros(size)?;
        match &self.whole {
            Some(w) => w.read(raw, offset, &mut out)?,
            None => raw.read_at(offset, &mut out).map_err(io_err)?,
        }
        Ok(out)
    }

    /// The plain bytes of the entry stored at `offset`, opened by its recipe when it has one. For a per-entry recipe
    /// `size` is the index's (stored) size: when it is the entry's, all its plain bytes, however many its recipe
    /// yields (never cut to the stored size); when it is less, only that many of its first plain bytes (a prefix
    /// a caller asked for).
    pub fn read(&self, raw: &dyn Store, offset: u64, size: u64) -> Result<Vec<u8>, String> {
        let Some(entries) = &self.entries else {
            return self.read_stored(raw, offset, size);
        };
        let info = entries
            .at(offset, size)
            .ok_or_else(|| format!("no entry of the index lies at offset {offset}"))?;
        if info.size > MAX_ENTRY_STORED {
            return Err(too_large(info.size));
        }
        let stored = self.read_stored(raw, offset, info.size)?;
        let (mut plain, _) = entries.open(info, &stored)?;
        // Moved out, not copied.
        let mut plain = std::mem::take(&mut *plain);
        if size < info.size {
            plain.truncate(usize::try_from(size).unwrap_or(usize::MAX));
        }
        Ok(plain)
    }

    /// Why the plain size of the entry stored at `offset` (`size` stored bytes) is not confirmed
    /// ([`super::doc::PLAIN_SIZE_UNCONFIRMED`]), when an open of it found so: it reads as its recipe yields, and no
    /// save rewrites or moves it.
    pub fn unconfirmed(&self, offset: u64, size: u64) -> Option<String> {
        let seen = self.entries.as_ref()?.unconfirmed.lock().ok()?;
        seen.iter()
            .find(|(o, n, _)| (*o, *n) == (offset, size))
            .map(|(_, _, why)| why.clone())
    }

    /// Why a save cannot write through it, if it cannot.
    pub fn read_only_reason(&self) -> Option<String> {
        let whole = self.whole.as_ref().and_then(|w| w.read_only.clone());
        whole.or_else(|| {
            let e = self.entries.as_ref()?;
            (e.bound.doc.exposes_keys() && !e.bound.key_writes)
                .then(|| super::doc::KEY_WRITES.to_string())
                .or_else(|| e.bound.doc.read_only_reason())
        })
    }

    /// `plain` (an entry's bytes) as its recipe stores it for `at`; and what its owner should be told. As they are
    /// when there is no per-entry recipe.
    pub fn seal_entry(&self, plain: &[u8], at: EntryAt) -> Result<super::doc::Saved, String> {
        let Some(entries) = &self.entries else {
            return Ok(super::doc::Saved {
                bytes: plain.to_vec(),
                warnings: Vec::new(),
            });
        };
        let info = Named {
            offset: at.offset,
            size: at.size,
            index: at.index,
            path: at.path.to_vec(),
            time: at.time,
        };
        entries.seal(&info, plain)
    }

    /// `stored` (an entry's bytes as stored for `at`) opened, and whether a check under its key proved the key; as they
    /// are when there is no per-entry recipe.
    pub fn open_entry(&self, stored: &[u8], at: EntryAt) -> Result<(Vec<u8>, bool), String> {
        let Some(entries) = &self.entries else {
            return Ok((stored.to_vec(), false));
        };
        let info = Named {
            offset: at.offset,
            size: at.size,
            index: at.index,
            path: at.path.to_vec(),
            time: at.time,
        };
        let (mut plain, proven) = entries.open(&info, stored)?;
        Ok((std::mem::take(&mut *plain), proven))
    }

    /// The last bytes [`Self::write`] held (a cipher in chunks seals a chunk once it is full) sealed, the last chunk
    /// filled with zeros: a save calls it once after its writes and before it syncs. Nothing for any other recipe.
    pub fn flush(&self, raw: &dyn Store) -> Result<(), String> {
        self.whole.as_ref().map_or(Ok(()), |w| w.flush(raw))
    }

    /// Whether a save writes the whole data.saf anew (a padded or trailer cipher over it) rather than appending: then
    /// it is written beside the old one through [`Self::create`], read back, and put in its place.
    pub fn writes_anew(&self) -> bool {
        self.whole
            .as_ref()
            .is_some_and(|w| w.levels.0.iter().any(Level::anew))
    }

    /// What a save through it should tell its owner: [`NONCE_REUSE`] when it sealed a chunk number again.
    pub fn warnings(&self) -> Vec<String> {
        let reused = self.whole.as_ref().is_some_and(|w| {
            w.levels
                .0
                .iter()
                .any(|l| matches!(&l.kind, Kind::Chunked(c) if c.reused()))
        });
        reused
            .then(|| NONCE_REUSE.to_string())
            .into_iter()
            .collect()
    }

    /// How the whole data.saf's bytes are known to be right as they are read: each chunk checked by its tag when its
    /// recipe is AEAD in chunks ([`super::doc::Verification::VerifiedChunks`]: a chunk cut from the end is not told);
    /// `None` for any other recipe (nothing over the whole file checks its bytes).
    pub fn verification(&self) -> Option<super::doc::Verification> {
        self.whole
            .as_ref()
            .filter(|w| w.in_chunks())
            .map(|_| super::doc::Verification::VerifiedChunks)
    }

    /// `data` written at `pos` of the whole data.saf's plain bytes (no further than their end), through its recipe.
    pub fn write(&self, raw: &dyn Store, pos: u64, data: &[u8]) -> Result<(), String> {
        match &self.whole {
            Some(w) => w.write(raw, pos, data),
            None => raw.write_at(pos, data).map_err(io_err),
        }
    }
}

#[cfg(test)]
#[path = "saf_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "saf_chunk_tests.rs"]
mod chunk_tests;
#[cfg(test)]
#[path = "saf_tag_tests.rs"]
mod tag_tests;

#[cfg(test)]
#[path = "saf_layers_tests.rs"]
mod layers_tests;
#[cfg(test)]
#[path = "saf_seal_tests.rs"]
mod seal_tests;
