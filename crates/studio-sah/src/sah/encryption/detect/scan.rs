//! The cheap pass: under one derived key, every cipher, mode, IV source and data start of the space, tested on the
//! first plain bytes only ([`super::probe`]). What passes is a [`Hit`], grown into whole recipes by [`super::build`].

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use studio_crypt::block::{Block, BlockSpec, new_search_block};

use super::keys::Unit;
use super::modes::{self, ModeId};
use super::probe::{self, Start};
use super::space::{ModeSpec, NonceSource, Op, Space, StreamId, TagAt, Transform};

mod first;
mod special;

/// Where a candidate's IV or nonce (SIV: its tag) comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum IvSrc {
    None,
    Zero,
    KeyFileTail,
    KdfTail,
    /// In the file at this offset.
    At {
        at: usize,
    },
}

/// A base nonce stepped for the first chunk: its last `width` bytes, read `big_endian` or not, with `n` added or xored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stepped {
    pub op: Op,
    pub width: usize,
    pub big_endian: bool,
    pub n: u64,
}

impl Stepped {
    pub fn apply(self, base: &[u8]) -> Option<Vec<u8>> {
        let mut iv = base.to_vec();
        self.apply_in(&mut iv)?;
        Some(iv)
    }

    /// [`Self::apply`] in place.
    pub fn apply_in(self, iv: &mut [u8]) -> Option<()> {
        let at = iv.len().checked_sub(self.width)?;
        let field = iv.get_mut(at..)?;
        let mut wide = [0u8; 16];
        let w = field.len().min(16);
        let v = if self.big_endian {
            wide[16 - w..].copy_from_slice(&field[..w]);
            u128::from_be_bytes(wide)
        } else {
            wide[..w].copy_from_slice(&field[..w]);
            u128::from_le_bytes(wide)
        };
        let v = match self.op {
            Op::Xor => v ^ u128::from(self.n),
            Op::Add => v.wrapping_add(u128::from(self.n)),
        };
        if self.big_endian {
            field[..w].copy_from_slice(&v.to_be_bytes()[16 - w..]);
        } else {
            field[..w].copy_from_slice(&v.to_le_bytes()[..w]);
        }
        Some(())
    }
}

/// A candidate whose first plain bytes start an index (or a compressed one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub unit: Unit,
    pub cipher: usize,
    pub key_len: usize,
    pub mode: ModeId,
    pub nonce_len: usize,
    /// Where the encrypted data starts.
    pub d: usize,
    pub iv: IvSrc,
    pub step: Option<Stepped>,
    /// GCM-SIV's and SIV-at-the-end's tag, where it lies.
    pub tag_at: Option<usize>,
    pub start: Start,
}

/// The first three bytes of a block at each data start (the encrypted data, or its decryption under one key), by
/// value: what start a strong pattern (a magic) may lie at, under a keystream or IV, is found in one lookup.
#[derive(Default)]
pub(super) struct Heads(std::collections::HashMap<[u8; 3], Vec<u32>>);

impl Heads {
    /// The heads of `blocks[k]`, for each start `k`.
    pub fn of<'b>(blocks: impl Iterator<Item = Option<&'b [u8]>>) -> Self {
        let mut map: std::collections::HashMap<[u8; 3], Vec<u32>> =
            std::collections::HashMap::new();
        for (k, b) in blocks.enumerate() {
            if let Some(h) = b.and_then(|b| b.get(..3)) {
                map.entry([h[0], h[1], h[2]]).or_default().push(k as u32);
            }
        }
        Self(map)
    }

    /// The starts (their place in the plan's list) where the head, xored with `mask`, is one of `patterns`.
    pub fn find(&self, mask: &[u8], patterns: &[[u8; 3]]) -> Vec<usize> {
        let mut out = Vec::new();
        let Some(m) = mask.get(..3) else {
            return out;
        };
        for p in patterns {
            let key = [p[0] ^ m[0], p[1] ^ m[1], p[2] ^ m[2]];
            if let Some(ks) = self.0.get(&key) {
                out.extend(ks.iter().map(|&k| k as usize));
            }
        }
        out
    }
}

/// The first 16 bytes of `b` as a block.
fn c16(b: &[u8]) -> Option<[u8; 16]> {
    b.get(..16)?.try_into().ok()
}

/// The first bytes a strong transform's plain bytes start with.
pub(super) fn patterns(strong: &[Transform]) -> Vec<[u8; 3]> {
    strong
        .iter()
        .filter_map(|t| match t {
            Transform::None => Some(*b"SAH"),
            Transform::Zstd => Some([0x28, 0xB5, 0x2F]),
            Transform::Lz4Frame => Some([0x04, 0x22, 0x4D]),
            Transform::Gzip => Some([0x1F, 0x8B, 0x08]),
            _ => None,
        })
        .collect()
}

/// What one scan tries, for one file.
pub(super) struct Plan<'a> {
    pub space: &'a Space,
    pub file: &'a [u8],
    pub modes: Vec<(ModeId, &'a ModeSpec)>,
    /// The space's ciphers, in the order tried.
    pub ciphers: Vec<usize>,
    /// The data starts tried, likeliest first.
    pub starts: Vec<usize>,
    /// How far before the file's end an IV, nonce or tag may lie (its first byte).
    pub ends: Vec<usize>,
    pub allowed: Vec<Transform>,
    /// The strong transforms' first bytes.
    pub patterns: Vec<[u8; 3]>,
    /// The encrypted data's heads at each start.
    pub heads: Heads,
    /// The tests of the first plain bytes for `allowed` and for `strong`.
    pub acc: probe::Accept,
    pub acc_strong: probe::Accept,
    /// The encrypted data's first 16 bytes at each start, and the 16 bytes before it (an IV there), little-endian.
    pub cblk: Vec<Option<u128>>,
    pub prev: Vec<Option<u128>>,
    pub steps: Vec<Option<Stepped>>,
    /// Costly sources too: nonces after the header stepped, GCM-SIV nonces after the header.
    pub deep: bool,
    pub cancel: &'a AtomicBool,
    pub meter: Option<&'a super::Meter>,
    /// Where hints say a nonce lies (from the file's start): tried as fixed IVs.
    pub nonce_at: Vec<usize>,
    /// When the search's time is up: a unit stops part way rather than run on past it.
    pub deadline: Option<std::time::Instant>,
}

/// One derived key's material: its bytes and the key file's IV tail, if its reading has one.
pub(super) struct Material<'a> {
    pub unit: Unit,
    pub bytes: &'a [u8],
    pub tail: Option<&'a [u8]>,
    /// The derivation gives the key file's bytes as they are, or bytes made at their exact length: the key is exactly
    /// them, or (`iv_after`) the key then an IV from the derivation.
    pub exact: bool,
    pub iv_after: bool,
}

impl Plan<'_> {
    fn src(&self, s: NonceSource) -> bool {
        self.space.nonce_sources.contains(&s)
    }

    /// The hits under `m`'s key material, of the modes of pass `pass`.
    pub fn scan(&self, m: &Material, pass: u8) -> Vec<Hit> {
        let mut out = Vec::new();
        let any = |stream: bool| {
            self.modes
                .iter()
                .any(|(id, spec)| spec.pass == pass && id.on_stream() == stream)
        };
        let (blocks, streams) = (any(false), any(true));
        for &ci in &self.ciphers {
            let Some(c) = self.space.ciphers.get(ci) else {
                continue;
            };
            if !(if c.block.is_some() { blocks } else { streams }) {
                continue;
            }
            for &kl in &c.keys {
                if self.cancel.load(Ordering::Relaxed)
                    || self
                        .deadline
                        .is_some_and(|d| std::time::Instant::now() >= d)
                {
                    return out;
                }
                let t = self.meter.and_then(|m| m.start());
                let mut s = Scan {
                    plan: self,
                    m,
                    cipher: ci,
                    kl,
                    pass,
                    out: &mut out,
                };
                match (c.block, c.stream) {
                    (Some(id), _) => s.block(&BlockSpec::new(id)),
                    (_, Some(id)) => s.stream(id),
                    _ => {}
                }
                if let Some(meter) = self.meter {
                    meter.add(|| format!("scan cipher {}", c.id), t);
                }
            }
        }
        out
    }
}

struct Scan<'p, 'a, 'm, 'o> {
    plan: &'p Plan<'a>,
    m: &'m Material<'m>,
    cipher: usize,
    kl: usize,
    /// Only the modes of this pass.
    pass: u8,
    out: &'o mut Vec<Hit>,
}

impl Scan<'_, '_, '_, '_> {
    fn file(&self) -> &[u8] {
        self.plan.file
    }

    /// The key of `len` bytes from the material (SIV's second half from `from`), when it gives one.
    fn key(&self, from: usize, len: usize) -> Option<&[u8]> {
        let b = self.m.bytes;
        if self.m.exact && b.len() != from + len && !(self.m.iv_after && from == 0 && len < b.len())
        {
            return None;
        }
        b.get(from..from + len)
    }

    /// The IVs not from the file's data start: (source, bytes) for a nonce of `nl` bytes after a key of `used` bytes.
    fn fixed_ivs(&self, nl: usize, used: usize) -> Vec<(IvSrc, Vec<u8>)> {
        let mut v = Vec::new();
        if nl == 0 {
            v.push((IvSrc::None, Vec::new()));
            return v;
        }
        if self.plan.src(NonceSource::Zero) {
            v.push((IvSrc::Zero, vec![0; nl]));
        }
        if self.plan.src(NonceSource::KeyFileTail)
            && let Some(t) = self.m.tail.and_then(|t| t.get(..nl))
        {
            v.push((IvSrc::KeyFileTail, t.to_vec()));
        }
        if self.plan.src(NonceSource::KdfTail)
            && (!self.m.exact || (self.m.iv_after && used + nl == self.m.bytes.len()))
            && let Some(t) = self.m.bytes.get(used..used + nl)
        {
            v.push((IvSrc::KdfTail, t.to_vec()));
        }
        for &at in &self.plan.nonce_at {
            if let Some(n) = self.file().get(at..at + nl) {
                v.push((IvSrc::At { at }, n.to_vec()));
            }
        }
        v
    }

    /// The IVs of `nl` bytes that lie near the file's end, for a mode whose tags are at most `tl` bytes: only a tag
    /// and the trailer may follow one.
    fn end_ivs(&self, nl: usize, tl: usize) -> Vec<(IvSrc, Vec<u8>)> {
        let f = self.file();
        if !self.plan.src(NonceSource::BeforeEndTag) || nl == 0 {
            return Vec::new();
        }
        let far = self.plan.space.trailer_max + tl + nl;
        self.plan
            .ends
            .iter()
            .filter(|&&x| x <= far)
            .filter_map(|&x| {
                let at = f.len().checked_sub(x)?;
                Some((IvSrc::At { at }, f.get(at..at + nl)?.to_vec()))
            })
            .collect()
    }

    /// The longest tag of `mode` in the space (none for a mode without one).
    fn tag_max(&self, mode: ModeId) -> usize {
        if !mode.aead() {
            return 0;
        }
        self.plan
            .modes
            .iter()
            .filter(|(m, _)| *m == mode)
            .flat_map(|(_, s)| s.tags.iter().copied())
            .max()
            .unwrap_or(16)
    }

    fn push(&mut self, what: Found, d: usize, start: Start) {
        let Found {
            mode,
            nl,
            iv,
            step,
            tag_at,
        } = what;
        self.out.push(Hit {
            unit: self.m.unit,
            cipher: self.cipher,
            key_len: self.kl,
            mode,
            nonce_len: nl,
            d,
            iv,
            step,
            tag_at,
            start,
        });
    }

    /// The nonce steps to try for `mode`: a first chunk's (numbered from 1) for the modes data is chunked in, and not
    /// for a nonce at the end in a quick search.
    fn steps_for(&self, mode: ModeId, at_end: bool) -> &[Option<Stepped>] {
        if mode.aead() && (self.plan.deep || !at_end) {
            &self.plan.steps
        } else {
            &self.plan.steps[..1]
        }
    }

    /// Whether `plain` (the first plain bytes at `d`; `more(n)` the first `n` when asked) starts an index.
    fn test(
        &self,
        plain: &[u8],
        allowed: &[Transform],
        more: impl Fn(usize) -> Option<Vec<u8>>,
    ) -> Option<Start> {
        let p: [u8; probe::QUICK] = plain.get(..probe::QUICK)?.try_into().ok()?;
        let p = u128::from_le_bytes(p);
        if allowed == self.plan.acc.allowed.as_slice() {
            self.test128(p, &self.plan.acc, more)
        } else if allowed == self.plan.acc_strong.allowed.as_slice() {
            self.test128(p, &self.plan.acc_strong, more)
        } else {
            self.test128(p, &probe::Accept::new(allowed), more)
        }
    }

    /// [`Self::test`] on the 16 plain bytes as a little-endian `u128`.
    #[inline]
    fn test128(
        &self,
        p: u128,
        acc: &probe::Accept,
        more: impl Fn(usize) -> Option<Vec<u8>>,
    ) -> Option<Start> {
        let s = acc.test(p)?;
        if !s.needs_confirm() {
            return Some(s);
        }
        let t = self.plan.meter.and_then(|m| m.start());
        // The first bytes settle nearly every stream: all of them are made only when they do not.
        let ok = match more(probe::STAGE).and_then(|p| probe::confirm_early(&p, s)) {
            Some(ok) => ok,
            None => more(probe::CONFIRM).is_some_and(|p| probe::confirm(&p, s)),
        };
        if let Some(m) = self.plan.meter {
            m.add(|| format!("confirm {s:?}"), t);
        }
        ok.then_some(s)
    }

    fn block(&mut self, spec: &BlockSpec) {
        let Some(key) = self.key(0, self.kl) else {
            // A key read as it is, twice the cipher's: SIV's two keys only.
            if self.m.exact && self.m.bytes.len() == 2 * self.kl {
                for &(mode, mspec) in &self.plan.modes {
                    if matches!(mode, ModeId::Siv(_)) && mspec.pass == self.pass {
                        for nl in mode.nonce_lens(mspec, 16, None) {
                            self.siv(spec, mode, nl);
                        }
                    }
                }
            }
            return;
        };
        let Ok(b) = new_search_block(spec, key) else {
            return;
        };
        let bs = b.block_size();
        let f = self.plan.file;
        // The first data block decrypted, at each start: shared by the modes that decrypt it.
        let decs: Vec<Option<Vec<u8>>> = self
            .plan
            .starts
            .iter()
            .map(|&d| {
                let mut blk = f.get(d..d + bs)?.to_vec();
                b.decrypt_block(&mut blk);
                Some(blk)
            })
            .collect();
        let dec_heads = Heads::of(decs.iter().map(|d| d.as_deref()));
        let fast = modes::Fast::new(b.as_ref());
        let cache = KeyCache::new(b.as_ref(), f, &self.plan.starts, &decs);
        for &(mode, mspec) in &self.plan.modes {
            if mode.on_stream() || (mode.needs_128() && bs != 16) || mspec.pass != self.pass {
                continue;
            }
            let t = self.plan.meter.and_then(|m| m.start());
            for nl in mode.nonce_lens(mspec, bs, None) {
                match mode {
                    ModeId::Siv(_) => self.siv(spec, mode, nl),
                    ModeId::GcmSiv => self.gcm_siv(spec, b.as_ref(), nl),
                    _ => self.mode(
                        b.as_ref(),
                        mode,
                        nl,
                        &decs,
                        &dec_heads,
                        fast.as_ref(),
                        &cache,
                    ),
                }
            }
            if let Some(meter) = self.plan.meter {
                meter.add(|| format!("scan mode {mode:?}"), t);
            }
        }
    }
}

/// What one key's block cipher has made, shared by its modes: each start's first 16 plain bytes in CBC with a zero
/// IV (a 64-bit block: its first two blocks), ECB's and PCBC's likewise, and (made when first asked) the 16 bytes
/// before each start encrypted, the first keystream block of OFB, CFB-128 and CTR with their IV there, and a 64-bit
/// block's CFB first 16 plain bytes less the first block's keystream.
pub(super) struct KeyCache {
    pub dec16: Vec<Option<u128>>,
    ecb16: Vec<Option<u128>>,
    pcbc16: Vec<Option<u128>>,
    enc_prev: std::cell::OnceCell<Vec<Option<u128>>>,
    cfb16: std::cell::OnceCell<Vec<Option<u128>>>,
}

/// The low 64 bits.
pub(super) const LOW64: u128 = u64::MAX as u128;

impl KeyCache {
    fn new(b: &dyn Block, f: &[u8], starts: &[usize], decs: &[Option<Vec<u8>>]) -> Self {
        let mut s = Self {
            dec16: Vec::new(),
            ecb16: Vec::new(),
            pcbc16: Vec::new(),
            enc_prev: std::cell::OnceCell::new(),
            cfb16: std::cell::OnceCell::new(),
        };
        match b.block_size() {
            16 => {
                s.dec16 = decs
                    .iter()
                    .map(|d| d.as_deref().and_then(c16).map(u128::from_le_bytes))
                    .collect();
            }
            // The second block decrypted too: CBC's is it xor the first encrypted block, PCBC's that and the first
            // plain block (the IV's part is xored in for each IV).
            8 => {
                let lo = |x: &[u8]| {
                    let mut w = [0u8; 8];
                    w.copy_from_slice(x.get(..8)?);
                    Some(u128::from(u64::from_le_bytes(w)))
                };
                for (&d, dec) in starts.iter().zip(decs) {
                    let both = dec.as_deref().zip(f.get(d..d + 16)).and_then(|(d0, c)| {
                        let mut d1 = [0u8; 8];
                        d1.copy_from_slice(&c[8..]);
                        b.decrypt_block(&mut d1);
                        Some((lo(d0)?, lo(&d1)?, lo(c)?))
                    });
                    s.ecb16.push(both.map(|(d0, d1, _)| d0 | d1 << 64));
                    s.dec16.push(both.map(|(d0, d1, c0)| d0 | (d1 ^ c0) << 64));
                    s.pcbc16
                        .push(both.map(|(d0, d1, c0)| d0 | (d1 ^ c0 ^ d0) << 64));
                }
            }
            _ => {}
        }
        s
    }

    pub fn enc_prev(&self, b: &dyn Block, prev: &[Option<u128>]) -> &[Option<u128>] {
        self.enc_prev.get_or_init(|| {
            prev.iter()
                .map(|p| {
                    p.map(|p| {
                        let mut x = p.to_le_bytes();
                        b.encrypt_block(&mut x);
                        u128::from_le_bytes(x)
                    })
                })
                .collect()
        })
    }

    /// A 64-bit block's CFB first 16 plain bytes at each start, less the first block's keystream (`E(IV)`).
    pub fn cfb16(&self, b: &dyn Block, f: &[u8], starts: &[usize]) -> &[Option<u128>] {
        self.cfb16.get_or_init(|| {
            starts
                .iter()
                .map(|&d| {
                    let c: [u8; 16] = f.get(d..d + 16)?.try_into().ok()?;
                    let mut e = [0u8; 8];
                    e.copy_from_slice(&c[..8]);
                    b.encrypt_block(&mut e);
                    let c = u128::from_le_bytes(c);
                    Some(c ^ u128::from(u64::from_le_bytes(e)) << 64)
                })
                .collect()
        })
    }

    /// The cached first 16 plain bytes (with a zero IV) of a mode that decrypts its first block, and what `iv` xors
    /// into them: none where they are not cached.
    pub fn plain16(&self, mode: ModeId, bs: usize, iv: &[u8]) -> Option<(&[Option<u128>], u128)> {
        let mut w = [0u8; 16];
        w.iter_mut().zip(iv).for_each(|(a, b)| *a = *b);
        let iv = u128::from_le_bytes(w);
        match (bs, mode) {
            (16, ModeId::Ecb | ModeId::Cbc | ModeId::CbcCts | ModeId::Pcbc) => {
                Some((&self.dec16, iv))
            }
            (8, ModeId::Ecb) => Some((&self.ecb16, 0)),
            (8, ModeId::Cbc | ModeId::CbcCts) => Some((&self.dec16, iv & LOW64)),
            (8, ModeId::Pcbc) => Some((&self.pcbc16, (iv & LOW64) * (1 | 1 << 64))),
            _ => None,
        }
    }
}

/// What a hit is, less its start and its first bytes.
#[derive(Clone, Copy)]
struct Found {
    mode: ModeId,
    nl: usize,
    iv: IvSrc,
    step: Option<Stepped>,
    tag_at: Option<usize>,
}

/// The data starts to try in `file`, likeliest first: those a size field in the header points to (the data ends where
/// it says, give or take a trailer, a nonce, tags and padding), then every other up to the space's header bound.
pub(super) fn starts(space: &Space, file: &[u8]) -> (Vec<usize>, Vec<usize>) {
    let n = file.len();
    let max_start = (space.header_max + 64).min(n.saturating_sub(probe::QUICK));
    let slack = space.trailer_max + 24 + 16 + 16;
    let mut likely: Vec<usize> = Vec::new();
    for p in 0..=max_start.min(n.saturating_sub(4)) {
        for &w in &space.size_fields.widths {
            let Some(bytes) = file.get(p..p + w) else {
                continue;
            };
            for be in [false, true] {
                let mut wide = [0u8; 8];
                let v = if be {
                    wide[8 - w..].copy_from_slice(bytes);
                    u64::from_be_bytes(wide)
                } else {
                    wide[..w].copy_from_slice(bytes);
                    u64::from_le_bytes(wide)
                };
                let Ok(v) = usize::try_from(v) else { continue };
                if v < probe::QUICK || v > n {
                    continue;
                }
                // Chunk tags and nonces: at most one of each per smallest chunk.
                let per = space
                    .chunks
                    .sizes
                    .iter()
                    .min()
                    .copied()
                    .unwrap_or(usize::MAX)
                    .max(1);
                let overhead = v.div_ceil(per) * 40 + slack;
                let lo = (n - v).saturating_sub(overhead).max(p + w);
                for d in lo..=(n - v).min(max_start) {
                    if !likely.contains(&d) {
                        likely.push(d);
                    }
                }
            }
        }
        if likely.len() > 4 * max_start {
            break;
        }
    }
    likely.sort_unstable();
    let rest = (0..=max_start)
        .filter(|d| likely.binary_search(d).is_err())
        .collect();
    (likely, rest)
}

/// How far before the end an IV, nonce or tag may start: within the trailer, after a tag of the space's lengths.
pub(super) fn ends(space: &Space) -> Vec<usize> {
    let tag_max = space
        .modes
        .iter()
        .flat_map(|m| m.tags.iter().copied())
        .max()
        .unwrap_or(16);
    let nonce_max = 24;
    let mut v: Vec<usize> = (1..=space.trailer_max + tag_max + nonce_max).collect();
    v.retain(|&x| x >= 8);
    v
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use studio_crypt::block::CipherId;

    /// A 64-bit block's cached first 16 plain bytes, with an IV's part xored in, are those the mode gives.
    #[test]
    fn short_block_caches_match_prefixes() {
        let f: Vec<u8> = (0..200u32).map(|i| (i * 167 + 13) as u8).collect();
        let starts: Vec<usize> = (0..190).collect();
        let iv: Vec<u8> = (0..8u8).map(|i| i.wrapping_mul(71) ^ 0xa5).collect();
        for (id, kl) in [(CipherId::TripleDes, 24), (CipherId::Blowfish, 16)] {
            let b = new_search_block(&BlockSpec::new(id), &vec![9; kl]).unwrap();
            let decs: Vec<Option<Vec<u8>>> = starts
                .iter()
                .map(|&d| {
                    let mut x = f.get(d..d + 8)?.to_vec();
                    b.decrypt_block(&mut x);
                    Some(x)
                })
                .collect();
            let cache = KeyCache::new(b.as_ref(), &f, &starts, &decs);
            let mut e = iv.clone();
            b.encrypt_block(&mut e);
            let e = u128::from(u64::from_le_bytes(e.try_into().unwrap()));
            for (k, &d) in starts.iter().enumerate() {
                let want = |m: ModeId, iv: &[u8]| {
                    modes::prefix(m, b.as_ref(), iv, None, &f[d..], 16)
                        .and_then(|p| <[u8; 16]>::try_from(p).ok())
                        .map(u128::from_le_bytes)
                };
                for m in [ModeId::Ecb, ModeId::Cbc, ModeId::CbcCts, ModeId::Pcbc] {
                    let (xs, x) = cache.plain16(m, 8, &iv).unwrap();
                    assert_eq!(xs[k].map(|c| c ^ x), want(m, &iv), "{id:?} {m:?} {d}");
                }
                let cfb = cache.cfb16(b.as_ref(), &f, &starts)[k].map(|c| c ^ e);
                assert_eq!(cfb, want(ModeId::Cfb128, &iv), "{id:?} cfb {d}");
            }
        }
    }
}
