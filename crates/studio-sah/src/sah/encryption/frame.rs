//! Reading and writing by a [`Recipe`]: the header, the IV or nonce, the encrypted data in one piece or in chunks
//! (their nonces, tags and stored sizes), the additional data, the padding and the size field. The cipher of each
//! piece is [`Engine`]'s.

use zeroize::Zeroizing;

use super::cipher::{self, BLOCK};
use super::doc::MAX_OUTPUT;
use super::engine::Engine;
use super::recipe::{
    Chunk, Iv, MAX_CHUNK, MAX_CHUNKS, NonceOp, NonceRule, Pad, Pos, Recipe, SizeCounts, SizeTable,
    Step, Tags,
};
use crate::error::{FormatError, Result};

/// One chunk of the data: its own IV or nonce, its bytes, its tag.
struct Part<'a> {
    iv: Option<&'a [u8]>,
    data: &'a [u8],
    tag: Option<&'a [u8]>,
}

/// How [`Recipe::encrypt`] makes the key, and an IV that comes from the key ([`Recipe::key_iv`]), from the file as
/// written so far.
pub(crate) type Derive<'a> =
    &'a dyn Fn(&[u8]) -> Option<(Zeroizing<Vec<u8>>, Option<super::recipe::KeyIv>)>;

impl Recipe {
    /// The plain bytes of `file`, with `key` (the cipher's key, after [`Self::key`]); `None` when they do not decrypt
    /// (a tag that does not check, padding that is not there, a file too short, a size field that disagrees).
    pub(crate) fn decrypt(
        &self,
        file: &[u8],
        key: &[u8],
        key_iv: Option<&[u8]>,
    ) -> Option<Zeroizing<Vec<u8>>> {
        let file = &*super::text::inner(self.text, file)?;
        if let std::borrow::Cow::Owned(r) = self.for_file(file).ok()? {
            return r.decrypt_inner(file, key, key_iv);
        }
        self.decrypt_inner(file, key, key_iv)
    }

    /// The first XTS data unit's number.
    fn first_unit(&self) -> u64 {
        self.xts.map_or(0, |x| x.first)
    }

    /// [`Self::decrypt`] of the sealed bytes (past any text form), by a recipe that reads nothing from them.
    fn decrypt_inner(
        &self,
        file: &[u8],
        key: &[u8],
        key_iv: Option<&[u8]>,
    ) -> Option<Zeroizing<Vec<u8>>> {
        let engine = Engine::new(self, key).ok()?;
        let end = file.len().checked_sub(self.trailer)?;
        let data = file.get(self.header..end)?;
        let aad = self.aad_for(file)?;
        let mut plain = Zeroizing::new(Vec::with_capacity(data.len()));
        // Each chunk's tag covers the additional data again: bounded in all, before any is checked.
        let chunks = self.chunk.map_or(1, |c| data.len() / c.size.max(1) + 1);
        if aad.len().saturating_mul(chunks) > MAX_AAD_WORK {
            return None;
        }
        match self.chunk {
            None if self.aead() => {
                let tag = self.tag_at()?.bytes(file, self.tag_len())?;
                let iv = self.iv(file, key_iv)?;
                plain.extend_from_slice(&engine.open(&iv, &aad, data, tag)?);
            }
            // No bytes open to none in a mode that keeps the length (an empty entry); in any other, they are no
            // sealed file.
            None if data.is_empty()
                && !matches!(
                    self.mode,
                    super::recipe::Mode::Ctr
                        | super::recipe::Mode::Cfb
                        | super::recipe::Mode::Ofb
                        | super::recipe::Mode::Stream
                ) =>
            {
                return None;
            }
            None => {
                let iv = self.iv(file, key_iv)?;
                plain.extend(self.run_part(&engine, &iv, data, false, self.first_unit())?);
            }
            Some(chunk) => {
                let base = match chunk.nonce {
                    Step::Stored => vec![0; self.iv_len()],
                    _ => self.iv(file, key_iv)?,
                };
                for (k, part) in self.split(chunk, data, file)?.into_iter().enumerate() {
                    let n = (k as u64).checked_add(chunk.first)?;
                    let iv = match part.iv {
                        Some(iv) => iv.to_vec(),
                        None => step_iv(&base, chunk, n)?,
                    };
                    if self.aead() {
                        plain.extend_from_slice(&engine.open(&iv, &aad, part.data, part.tag?)?);
                    } else {
                        plain.extend(self.run_part(&engine, &iv, part.data, false, n)?);
                    }
                }
            }
        }
        match self.pad() {
            Some(Pad::Std(p)) => {
                let len = studio_crypt::pad::unpad_len(&plain, self.bs(), p).ok()?;
                plain.truncate(len);
            }
            Some(Pad::ZeroFill) | None => {}
        }
        if let Some(size) = self.size {
            let at = size.pos.offset(file.len())?;
            let want = size
                .int()
                .read(file.get(at..at.checked_add(size.width)?)?)?;
            let want = usize::try_from(want).ok()?;
            match size.counts {
                // A size field says how long the plain bytes are: past it only a block's zero filling may follow.
                SizeCounts::Plain => {
                    let extra = plain.len().checked_sub(want)?;
                    if extra >= BLOCK.max(self.bs()) || plain[want..].iter().any(|&b| b != 0) {
                        return None;
                    }
                    plain.truncate(want);
                }
                SizeCounts::Cipher if want != data.len() => return None,
                SizeCounts::Rest
                    if Some(want) != file.len().checked_sub(at.checked_add(size.width)?) =>
                {
                    return None;
                }
                SizeCounts::Cipher | SizeCounts::Rest => {}
            }
        }
        Some(plain)
    }

    /// The IV (or the nonce, [`Self::iv_len`] bytes) of `file`; `key_iv` from [`Self::key_iv`].
    pub(super) fn iv(&self, file: &[u8], key_iv: Option<&[u8]>) -> Option<Vec<u8>> {
        let n = self.iv_len();
        match self.iv {
            Iv::At { pos } => Some(pos.bytes(file, n)?.to_vec()),
            Iv::Zero => Some(vec![0; n]),
            _ => key_iv?.get(..n).map(<[u8]>::to_vec),
        }
    }

    /// One piece's run in an untagged mode: whole blocks for the whole-block modes.
    fn run_part(
        &self,
        engine: &Engine,
        iv: &[u8],
        data: &[u8],
        encrypt: bool,
        unit: u64,
    ) -> Option<Vec<u8>> {
        let bs = self.bs();
        if self.mode.whole_blocks() && !data.len().is_multiple_of(bs) {
            let tail = self.tail?;
            let (whole, rest) = data.split_at(data.len() - data.len() % bs);
            let mut out = engine.crypt(iv, whole, unit, encrypt)?;
            match tail {
                super::recipe::Tail::Plain => out.extend_from_slice(rest),
                super::recipe::Tail::Xor => {
                    // The last whole ciphertext block: what was written, or what was read.
                    let cipher = if encrypt { &out[..] } else { whole };
                    let mut mask = match cipher.len().checked_sub(bs) {
                        Some(at) => cipher[at..].to_vec(),
                        None if self.mode == super::recipe::Mode::Cbc => iv.get(..bs)?.to_vec(),
                        None => vec![0; bs],
                    };
                    engine.encrypt_block(&mut mask)?;
                    out.extend(rest.iter().zip(&mask).map(|(a, b)| a ^ b));
                }
            }
            return Some(out);
        }
        engine.crypt(iv, data, unit, encrypt)
    }

    /// The data's chunks, as `chunk` lays them out: `None` when it does not divide so (every chunk but the last
    /// full, the last not empty unless it is the only one; stored sizes that agree with the data).
    fn split<'a>(&self, chunk: Chunk, data: &'a [u8], file: &[u8]) -> Option<Vec<Part<'a>>> {
        let nl = if chunk.nonce == Step::Stored {
            self.iv_len()
        } else {
            0
        };
        let tl = if self.aead() { self.tag_len() } else { 0 };
        let size = chunk.plain_size(tl);
        let lens = match chunk.table {
            Some(t) => Some(read_table(file, t, data.len())?),
            None => None,
        };
        let (mut rest, tags_end) = if chunk.tags == Tags::End && tl > 0 {
            let n = match &lens {
                Some(l) => l.len().max(1),
                None => data
                    .len()
                    .div_ceil(size.checked_add(nl)?.checked_add(tl)?.max(1))
                    .max(1),
            };
            let (r, t) = data.split_at_checked(data.len().checked_sub(n.checked_mul(tl)?)?)?;
            (r, Some(t))
        } else {
            (data, None)
        };
        let mut parts = Vec::new();
        loop {
            let k = parts.len();
            if k >= MAX_CHUNKS {
                return None;
            }
            let (stated, r) = match chunk.prefix {
                Some(p) => {
                    let (field, r) = rest.split_at_checked(p.width)?;
                    (Some(usize::try_from(p.read(field)?).ok()?), r)
                }
                None => (None, rest),
            };
            let (iv, r) = r.split_at_checked(nl)?;
            let (early, r) = match chunk.tags {
                Tags::AfterNonce if tl > 0 => {
                    let (t, r) = r.split_at_checked(tl)?;
                    (Some(t), r)
                }
                _ => (None, r),
            };
            let late = if early.is_none() && tags_end.is_none() {
                tl
            } else {
                0
            };
            let take = match (stated, &lens) {
                (Some(n), _) => n,
                (_, Some(l)) => *l.get(k)?,
                _ => r.len().checked_sub(late)?.min(size),
            };
            let (d, r) = r.split_at_checked(take)?;
            let (tag, r) = match (early, tags_end) {
                (Some(t), _) => (Some(t), r),
                (None, Some(all)) => (all.get(k * tl..(k + 1) * tl), r),
                (None, None) => {
                    let (t, r) = r.split_at_checked(late)?;
                    ((tl > 0).then_some(t), r)
                }
            };
            parts.push(Part {
                iv: (nl > 0).then_some(iv),
                data: d,
                tag,
            });
            rest = r;
            if rest.is_empty() {
                break;
            }
        }
        let (last, full) = parts.split_last()?;
        let shaped = match (&lens, chunk.prefix) {
            (Some(l), _) => l.len() == parts.len() || (l.is_empty() && parts.len() == 1),
            (_, Some(_)) => parts.iter().all(|p| p.data.len() <= MAX_CHUNK),
            _ => {
                full.iter().all(|p| p.data.len() == size)
                    && last.data.len() <= size
                    && (!last.data.is_empty() || parts.len() == 1)
            }
        };
        shaped.then_some(parts)
    }

    /// `plain` written in this recipe (the sealed bytes, before [`Self::outer`]), its key from `derive` (given the
    /// file as written so far): the header and trailer as `head` and `tail` have them (the original file's), a new
    /// nonce or IV where the file keeps it (and a new salt, [`Self::fresh_salt`]), the tags, the chunk sizes and the
    /// size field set.
    pub(crate) fn encrypt(
        &self,
        head: &[u8],
        tail: &[u8],
        derive: Derive<'_>,
        plain: &[u8],
    ) -> Result<Vec<u8>> {
        let bad = |why: &str| {
            FormatError::Key(format!("data.sah: it could not be encrypted again: {why}"))
        };
        // Only a recipe its own check passes is written.
        self.check().map_err(|e| bad(&e))?;
        // What the recipe reads from the header, it reads from the header kept.
        if let std::borrow::Cow::Owned(r) = self.for_file(head).map_err(|e| bad(&e))? {
            return r.encrypt(head, tail, derive, plain);
        }
        let aead = self.aead();
        let bs = self.bs();
        let stream: Zeroizing<Vec<u8>> = match self.pad() {
            Some(Pad::Std(p)) => Zeroizing::new({
                let mut failed = false;
                let padded = studio_crypt::pad::pad(plain, bs, p, &mut |b| {
                    failed |= getrandom::fill(b).is_err();
                })
                .map_err(|e| bad(&e.to_string()))?;
                if failed {
                    return Err(bad("no random bytes for its padding"));
                }
                padded
            }),
            Some(Pad::ZeroFill) => {
                let mut s = Zeroizing::new(plain.to_vec());
                s.resize(plain.len().div_ceil(bs) * bs, 0);
                s
            }
            None => Zeroizing::new(plain.to_vec()),
        };
        let tl_all = if aead { self.tag_len() } else { 0 };
        let pieces: Vec<&[u8]> = match self.chunk {
            Some(_) if stream.is_empty() => vec![&[]],
            Some(c) => stream.chunks(c.plain_size(tl_all).max(1)).collect(),
            None => vec![&stream[..]],
        };
        if pieces.len() > MAX_CHUNKS {
            return Err(bad("it would be in more chunks than a reader takes"));
        }
        let stored = self.chunk.is_some_and(|c| c.nonce == Step::Stored);
        let iv_len = self.iv_len();
        let nl = if stored { iv_len } else { 0 };
        let tl = if self.chunk.is_some() { tl_all } else { 0 };
        let pw = self.chunk.and_then(|c| c.prefix).map_or(0, |p| p.width);
        let body_len = pieces
            .len()
            .checked_mul(nl + tl + pw)
            .and_then(|x| x.checked_add(stream.len()))
            .filter(|&b| b <= MAX_OUTPUT * 2)
            .ok_or_else(|| bad("it would be too large"))?;
        let len = head.len() + body_len + tail.len();
        let mut out = Vec::with_capacity(len);
        out.extend_from_slice(head);
        out.resize(head.len() + body_len, 0);
        out.extend_from_slice(tail);
        let body = head.len()..head.len() + body_len;
        // The fields written here must lie in the header or trailer, never in the data, nor over each other.
        let placed = std::cell::RefCell::new(Vec::<std::ops::Range<usize>>::new());
        let overlap = |a: &std::ops::Range<usize>, b: &std::ops::Range<usize>| {
            a.start < b.end && b.start < a.end
        };
        let place = |pos: Pos, n: usize| -> Result<std::ops::Range<usize>> {
            let at = pos
                .offset(len)
                .ok_or_else(|| bad("a field lies outside the file"))?;
            let range = at..at
                .checked_add(n)
                .ok_or_else(|| bad("a field lies outside the file"))?;
            if range.end > len || overlap(&range, &body) {
                return Err(bad("a field lies in the encrypted data"));
            }
            if placed.borrow().iter().any(|p| overlap(p, &range)) {
                return Err(bad("its size, nonce or tag fields overlap"));
            }
            placed.borrow_mut().push(range.clone());
            Ok(range)
        };
        if let Some(size) = self.size {
            let range = place(size.pos, size.width)?;
            let value = match size.counts {
                SizeCounts::Plain => plain.len(),
                SizeCounts::Cipher => body_len,
                SizeCounts::Rest => len - range.end,
            };
            let bytes = size
                .int()
                .write(value as u64)
                .ok_or_else(|| bad("its size does not fit its field"))?;
            out[range].copy_from_slice(&bytes);
        }
        if let Some(t) = self.chunk.and_then(|c| c.table) {
            let table = write_table(t, &pieces)
                .ok_or_else(|| bad("its chunk count does not fit its table"))?;
            out[place(t.pos, table.len())?].copy_from_slice(&table);
        }
        let mut iv = match self.iv {
            Iv::At { pos } => {
                let mut fresh = vec![0u8; iv_len];
                cipher::fill_random(&mut fresh)?;
                if let Some(c) = self.chunk
                    && c.rule.is_none()
                {
                    agree(&mut fresh, pieces.len() as u64 + c.first);
                }
                out[place(pos, iv_len)?].copy_from_slice(&fresh);
                fresh
            }
            _ => vec![0; iv_len],
        };
        if let Some(s) = self.kdf.salt() {
            let range = place(s.pos, s.len)?;
            if self.fresh_salt {
                let fresh: [u8; 32] = cipher::random()?;
                for (i, b) in out[range].iter_mut().enumerate() {
                    *b = fresh[i % fresh.len()] ^ (i / fresh.len()) as u8;
                }
            }
        }
        // The key is derived from the file as its text form holds it.
        let as_file = match self.text {
            Some(t) => std::borrow::Cow::Owned(t.encode(&out)),
            None => std::borrow::Cow::Borrowed(&out[..]),
        };
        let (key, derived_iv) =
            derive(&as_file).ok_or_else(|| bad("its key could not be derived"))?;
        let engine = Engine::new(self, &key).map_err(|e| bad(&e))?;
        if self.iv.from_key() {
            let from = derived_iv.ok_or_else(|| bad("its key gives no IV"))?;
            iv = from
                .get(..iv_len)
                .ok_or_else(|| bad("its key gives too short an IV"))?
                .to_vec();
        }
        let tag_at = match (aead, self.chunk) {
            (true, None) => {
                let at = self.tag_at().ok_or_else(|| bad("its tag has no place"))?;
                Some(place(at, tl_all)?)
            }
            _ => None,
        };
        // The HMAC is written last, in the header or trailer, over no other field.
        let mac_at = match self.mac {
            Some(m) => Some(place(m.at, super::mac::LEN)?),
            None => None,
        };
        let aad = self
            .aad_for(&out)
            .ok_or_else(|| bad("its additional data lies outside the file or past its bound"))?;
        if aad.len().saturating_mul(pieces.len()) > MAX_AAD_WORK {
            return Err(bad(
                "its additional data, once for each chunk, is past its bound",
            ));
        }
        if let Some(a) = &self.aad {
            for r in &a.ranges {
                let r = r
                    .resolve(len)
                    .ok_or_else(|| bad("its additional data lies outside the file"))?;
                if overlap(&r, &body) {
                    return Err(bad("its additional data lies in the encrypted data"));
                }
                // The HMAC, written after the tag, would change what the tag covered.
                if mac_at.as_ref().is_some_and(|m| overlap(&r, m)) {
                    return Err(bad("its additional data covers its HMAC"));
                }
            }
        }
        let mut data = Vec::with_capacity(body_len);
        let mut tags = Vec::new();
        for (k, piece) in pieces.iter().enumerate() {
            let n = (k as u64).saturating_add(self.chunk.map_or(0, |c| c.first));
            let piece_iv = match self.chunk {
                None => iv.clone(),
                Some(_) if stored => {
                    let mut fresh = vec![0u8; nl];
                    cipher::fill_random(&mut fresh)?;
                    fresh
                }
                Some(c) => {
                    step_iv(&iv, c, n).ok_or_else(|| bad("a chunk's nonce does not step"))?
                }
            };
            if let Some(p) = self.chunk.and_then(|c| c.prefix) {
                data.extend(
                    p.write(piece.len() as u64)
                        .ok_or_else(|| bad("a chunk does not fit its length field"))?,
                );
            }
            if stored {
                data.extend_from_slice(&piece_iv);
            }
            if aead {
                let (ct, tag) = engine.seal(&piece_iv, &aad, piece).ok_or_else(|| {
                    bad("it does not seal (its nonce or data does not fit the mode)")
                })?;
                match (self.chunk.map(|c| c.tags), &tag_at) {
                    (None, Some(range)) => out
                        .get_mut(range.clone())
                        .filter(|o| o.len() == tag.len())
                        .ok_or_else(|| bad("its tag is not as long as said"))?
                        .copy_from_slice(&tag),
                    (Some(Tags::AfterNonce), _) => data.extend(&tag),
                    _ => {}
                }
                data.extend(ct);
                match self.chunk.map(|c| c.tags) {
                    Some(Tags::AfterChunk) => data.extend(tag),
                    Some(Tags::End) => tags.extend(tag),
                    _ => {}
                }
            } else {
                let unit = if self.chunk.is_some() {
                    n
                } else {
                    self.first_unit()
                };
                data.extend(
                    self.run_part(&engine, &piece_iv, piece, true, unit)
                        .ok_or_else(|| {
                            bad("its data does not fit the mode (whole blocks, a block at least)")
                        })?,
                );
            }
        }
        data.extend(tags);
        if data.len() != body_len {
            return Err(bad("its data did not come out the length it was given"));
        }
        out[body].copy_from_slice(&data);
        Ok(out)
    }

    /// The additional data of `file` (whole, as written): its ranges ([`Self::aad`]), else the header when it is
    /// authenticated.
    pub(crate) fn aad_for(&self, file: &[u8]) -> Option<Vec<u8>> {
        let Some(a) = &self.aad else {
            return Some(self.aad(file.get(..self.header)?, file.len()));
        };
        if !a.outer.is_empty() && self.outer_aad.is_none() {
            return None;
        }
        let len = file.len();
        let tag = self
            .tag_at()
            .and_then(|t| t.offset(len))
            .and_then(|at| Some(at..at.checked_add(self.tag_len())?));
        let zero: Vec<std::ops::Range<usize>> = a
            .zero
            .iter()
            .map(|z| z.resolve(len))
            .collect::<Option<_>>()?;
        let mut out = match &a.hex {
            Some(h) => hex::decode(h).ok()?,
            None => Vec::new(),
        };
        out.extend(self.outer_aad.iter().flatten());
        for r in &a.ranges {
            let r = r.resolve(len)?;
            if out.len().saturating_add(r.len()) > MAX_AAD {
                return None;
            }
            let start = out.len();
            out.extend_from_slice(file.get(r.clone())?);
            for z in zero.iter().chain(&tag) {
                for i in z.start.max(r.start)..z.end.min(r.end) {
                    out[start + i - r.start] = 0;
                }
            }
        }
        Some(out)
    }

    /// The additional data of the header (`head`, of a file of `len` bytes) when it is authenticated: a tag that lies
    /// in it zero there, as a tag cannot cover itself, and the size field zero when the recipe says so.
    pub(crate) fn aad(&self, head: &[u8], len: usize) -> Vec<u8> {
        if !self.aad_header {
            return Vec::new();
        }
        let mut aad = head.to_vec();
        let tl = self.tag_len();
        if let Some(at) = self.tag_at().and_then(|t| t.offset(len))
            && let Some(tag) = aad.get_mut(at..at.saturating_add(tl))
        {
            tag.fill(0);
        }
        if self.aad_zero_size
            && let Some(size) = self.size
            && let Some(at) = size.pos.offset(len)
            && let Some(field) = aad.get_mut(at..at.saturating_add(size.width))
        {
            field.fill(0);
        }
        aad
    }
}

/// The chunk sizes a table in `file` gives, bounded by the data (`data` bytes) before anything is allocated.
fn read_table(file: &[u8], t: SizeTable, data: usize) -> Option<Vec<usize>> {
    let at = t.pos.offset(file.len())?;
    let count = t
        .count
        .read(file.get(at..at.checked_add(t.count.width)?)?)?;
    let count = usize::try_from(count).ok()?;
    if count > MAX_CHUNKS || count > data.saturating_add(1) {
        return None;
    }
    let from = at.checked_add(t.count.width)?;
    let entries = file.get(from..from.checked_add(count.checked_mul(t.entry.width)?)?)?;
    entries
        .chunks(t.entry.width)
        .map(|e| {
            usize::try_from(t.entry.read(e)?)
                .ok()
                .filter(|&n| n <= data)
        })
        .collect()
}

/// A table of `pieces`' sizes.
fn write_table(t: SizeTable, pieces: &[&[u8]]) -> Option<Vec<u8>> {
    let mut out = t.count.write(pieces.len() as u64)?;
    for p in pieces {
        out.extend(t.entry.write(p.len() as u64)?);
    }
    Some(out)
}

/// Clears as many low bits of a new chunked IV as the chunk numbers up to `last` take, so that adding a chunk's
/// number to it and xoring it into its last 8 bytes give the same IVs: a file with few chunks cannot tell
/// [`Step::XorBe`] from [`Step::AddBe`], and written this way it reads under either.
fn agree(iv: &mut [u8], last: u64) {
    let bits = u64::BITS - last.leading_zeros();
    let len = iv.len();
    let Some(low) = iv.get_mut(len.saturating_sub(8)..len) else {
        return;
    };
    let mut wide = [0u8; 8];
    wide[8 - low.len()..].copy_from_slice(low);
    let cleared = u64::from_be_bytes(wide) & u64::MAX.checked_shl(bits).unwrap_or(0);
    let n = low.len();
    low.copy_from_slice(&cleared.to_be_bytes()[8 - n..]);
}

/// Chunk number `n`'s IV or nonce, from the file's `base`, by the chunk's rule or step.
pub(super) fn step_iv(base: &[u8], chunk: Chunk, n: u64) -> Option<Vec<u8>> {
    // A mode with no IV (ECB, XTS, RC4, SIV with no nonce): each chunk alike.
    if base.is_empty() {
        return Some(Vec::new());
    }
    match chunk.rule {
        Some(rule) => apply_rule(base, rule, n),
        None => step_vec(base, chunk.nonce, n),
    }
}

/// A [`NonceRule`] applied to `base` for chunk `n`.
fn apply_rule(base: &[u8], rule: NonceRule, n: u64) -> Option<Vec<u8>> {
    let mut iv = base.to_vec();
    let field = iv.get_mut(rule.at..rule.at.checked_add(rule.width)?)?;
    let mut wide = [0u8; 16];
    let w = field.len();
    match rule.big_endian {
        true => wide[16 - w..].copy_from_slice(field),
        false => wide[..w].copy_from_slice(field),
    }
    let v = match rule.big_endian {
        true => u128::from_be_bytes(wide),
        false => u128::from_le_bytes(wide),
    };
    let v = match rule.op {
        NonceOp::Xor => v ^ u128::from(n),
        NonceOp::Add => v.wrapping_add(u128::from(n)),
    };
    match rule.big_endian {
        true => field.copy_from_slice(&v.to_be_bytes()[16 - w..]),
        false => field.copy_from_slice(&v.to_le_bytes()[..w]),
    }
    Some(iv)
}

/// A [`Step`] applied to `base` (at least 8 bytes) for chunk `n`.
fn step_vec(base: &[u8], step: Step, n: u64) -> Option<Vec<u8>> {
    let mut iv = base.to_vec();
    let len = iv.len();
    if len < 8 && step != Step::Stored {
        return None;
    }
    match step {
        Step::XorBe => iv[len - 8..]
            .iter_mut()
            .zip(n.to_be_bytes())
            .for_each(|(a, b)| *a ^= b),
        Step::XorLe => iv[..8]
            .iter_mut()
            .zip(n.to_le_bytes())
            .for_each(|(a, b)| *a ^= b),
        Step::AddBe => {
            let mut carry = u128::from(n);
            for byte in iv.iter_mut().rev() {
                let sum = u128::from(*byte) + (carry & 0xFF);
                *byte = sum as u8;
                carry = (carry >> 8) + (sum >> 8);
            }
        }
        Step::Stored => {}
    }
    Some(iv)
}

/// Chunk number `n`'s IV (of `len` bytes: 12 for GCM's nonce, 16), from the file's `base`, as the search takes it.
pub(super) fn step(base: [u8; BLOCK], len: usize, step: Step, n: u64) -> [u8; BLOCK] {
    let len = len.clamp(8, BLOCK);
    let stepped = step_vec(&base[..len], step, n).unwrap_or_default();
    let mut out = base;
    out[..len].copy_from_slice(&stepped);
    out
}

/// The most additional data a tag covers, and that times the chunks it is covered in.
pub(crate) const MAX_AAD: usize = 1 << 20;
const MAX_AAD_WORK: usize = 64 << 20;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// After `agree`, adding a chunk's number and xoring it in give the same nonce for every chunk.
    #[test]
    fn an_agreed_nonce_steps_alike_by_adding_or_xoring() {
        for chunks in [1u64, 2, 3, 25, 1000] {
            for len in [12, BLOCK] {
                let mut base = vec![0xFFu8; len];
                agree(&mut base, chunks);
                for i in 0..chunks {
                    assert_eq!(
                        step_vec(&base, Step::XorBe, i),
                        step_vec(&base, Step::AddBe, i),
                        "{chunks} {i}"
                    );
                }
                assert_eq!(base[..4], [0xFF; 4], "only the low bits cleared");
            }
        }
    }

    /// A rule reads as the named steps do where they agree: xor of the last 8 bytes big-endian, xor of the first 8
    /// little-endian.
    #[test]
    fn a_nonce_rule_steps_as_the_named_steps() {
        let base: Vec<u8> = (1..=12).collect();
        let rule = |op, big_endian, at, width| NonceRule {
            op,
            big_endian,
            at,
            width,
        };
        for n in [0u64, 1, 255, 256, 70000] {
            assert_eq!(
                apply_rule(&base, rule(NonceOp::Xor, true, 4, 8), n),
                step_vec(&base, Step::XorBe, n)
            );
            assert_eq!(
                apply_rule(&base, rule(NonceOp::Xor, false, 0, 8), n),
                step_vec(&base, Step::XorLe, n)
            );
            assert_eq!(
                apply_rule(&base, rule(NonceOp::Add, true, 0, 12), n),
                step_vec(&base, Step::AddBe, n)
            );
        }
        // An addition carries within its own bytes only.
        let got =
            apply_rule(&[0xFF, 0xFF, 7], rule(NonceOp::Add, false, 0, 2), 1).expect("in range");
        assert_eq!(got, vec![0, 0, 7]);
        assert!(apply_rule(&base, rule(NonceOp::Add, false, 10, 4), 1).is_none());
    }
}
