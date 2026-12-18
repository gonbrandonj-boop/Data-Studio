//! The modes the search knows, as `space.json` names them, and the first plain bytes of a candidate under each
//! ([`prefix`]): a few blocks, never the whole file, and no tag checked (that is the engine's, on survivors).

use studio_crypt::block::Block;
use studio_crypt::mode::{self, Counter};
use studio_crypt::stream::{self, Rounds, StreamCipher};

use super::space::{CounterKind, ModeSpec, StreamId, TagAt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModeId {
    Ecb,
    Cbc,
    CbcCts,
    Pcbc,
    Ige,
    Cfb8,
    Cfb128,
    Ofb,
    Ctr(CounterKind),
    Gcm,
    Ccm,
    Eax,
    Ocb,
    Siv(TagAt),
    GcmSiv,
    /// A stream cipher alone.
    Stream,
    /// A stream cipher with Poly1305 (ChaCha20-Poly1305, XChaCha20-Poly1305).
    Poly1305,
}

impl ModeId {
    /// The modes `spec` names (one per counter or tag place); none when its id is unknown.
    pub fn of(spec: &ModeSpec) -> Vec<ModeId> {
        match spec.id.as_str() {
            "ecb" => vec![Self::Ecb],
            "cbc" => vec![Self::Cbc],
            "cbcCts" => vec![Self::CbcCts],
            "pcbc" => vec![Self::Pcbc],
            "ige" => vec![Self::Ige],
            "cfb8" => vec![Self::Cfb8],
            "cfb128" => vec![Self::Cfb128],
            "ofb" => vec![Self::Ofb],
            "ctr" if spec.counters.is_empty() => vec![Self::Ctr(CounterKind::Be128)],
            "ctr" => spec.counters.iter().map(|&c| Self::Ctr(c)).collect(),
            "gcm" => vec![Self::Gcm],
            "ccm" => vec![Self::Ccm],
            "eax" => vec![Self::Eax],
            "ocb" => vec![Self::Ocb],
            "siv" if spec.tag_at.is_empty() => vec![Self::Siv(TagAt::First)],
            "siv" => spec.tag_at.iter().map(|&t| Self::Siv(t)).collect(),
            "gcmSiv" => vec![Self::GcmSiv],
            "stream" => vec![Self::Stream],
            "poly1305" => vec![Self::Poly1305],
            _ => Vec::new(),
        }
    }

    /// Whether it runs on a stream cipher (else a block cipher).
    pub fn on_stream(self) -> bool {
        matches!(self, Self::Stream | Self::Poly1305)
    }

    /// Whether it needs a 128-bit block.
    pub fn needs_128(self) -> bool {
        matches!(
            self,
            Self::Gcm
                | Self::Ccm
                | Self::Eax
                | Self::Ocb
                | Self::Siv(_)
                | Self::GcmSiv
                | Self::Ctr(CounterKind::N64be | CounterKind::N64le)
        )
    }

    /// Whether the first plain block is the block cipher's decryption of the first data block (with the IV mixed in).
    pub fn decrypts(self) -> bool {
        matches!(
            self,
            Self::Ecb | Self::Cbc | Self::CbcCts | Self::Pcbc | Self::Ige | Self::Ocb
        )
    }

    pub fn aead(self) -> bool {
        matches!(
            self,
            Self::Gcm
                | Self::Ccm
                | Self::Eax
                | Self::Ocb
                | Self::Siv(_)
                | Self::GcmSiv
                | Self::Poly1305
        )
    }

    /// Whether it takes whole blocks and a padding.
    pub fn padded(self) -> bool {
        matches!(self, Self::Ecb | Self::Cbc | Self::Pcbc | Self::Ige)
    }

    /// The IV or nonce lengths it takes with block `bs` (a stream cipher's: its own), from the space's list.
    pub fn nonce_lens(self, spec: &ModeSpec, bs: usize, stream: Option<StreamId>) -> Vec<usize> {
        match self {
            Self::Ecb => vec![0],
            Self::Ige => vec![2 * bs],
            Self::Ctr(CounterKind::N64be | CounterKind::N64le) => vec![8],
            Self::Cbc
            | Self::CbcCts
            | Self::Pcbc
            | Self::Cfb8
            | Self::Cfb128
            | Self::Ofb
            | Self::Ctr(_) => vec![bs],
            Self::Stream | Self::Poly1305 => match stream {
                Some(StreamId::Chacha20) => vec![12],
                Some(StreamId::Xchacha20) => vec![24],
                Some(StreamId::Salsa20) => vec![8],
                _ => vec![0],
            },
            _ if spec.nonces.is_empty() => vec![12],
            _ => spec.nonces.clone(),
        }
    }
}

/// The stream cipher `id` as `studio_crypt` runs it, its counter starting where its AEAD's data starts.
pub fn stream_cipher(id: StreamId, aead: bool) -> StreamCipher {
    let counter = u32::from(aead);
    match id {
        StreamId::Chacha20 => StreamCipher::ChaCha {
            rounds: Rounds::R20,
            counter,
        },
        StreamId::Xchacha20 => StreamCipher::XChaCha20 { counter },
        StreamId::Salsa20 => StreamCipher::Salsa {
            rounds: Rounds::R20,
            counter: 0,
        },
        StreamId::Rc4 => StreamCipher::Rc4 { drop: 0 },
    }
}

/// The first `n` plain bytes of `data` (the encrypted data from its start) in mode `m` with block cipher `b` (`b2`: SIV's
/// CTR key) and IV or nonce `iv` (SIV: its tag; GCM-SIV: the nonce, its tag in `tag`). `None` when the mode cannot run so.
pub fn prefix(
    m: ModeId,
    b: &dyn Block,
    iv: &[u8],
    tag: Option<&[u8]>,
    data: &[u8],
    n: usize,
) -> Option<Vec<u8>> {
    let bs = b.block_size();
    let n = n.min(data.len());
    // CFB-8 runs byte by byte: only the bytes asked for.
    let whole = if m == ModeId::Cfb8 {
        n
    } else {
        n.div_ceil(bs) * bs
    };
    let mut p = data.get(..whole.min(data.len()))?.to_vec();
    if m != ModeId::Cfb8 {
        p.truncate(p.len() / bs * bs);
    }
    let ok = match m {
        ModeId::Ecb => mode::ecb_decrypt(b, &mut p),
        ModeId::Cbc | ModeId::CbcCts => mode::cbc_decrypt(b, iv, &mut p),
        ModeId::Pcbc => mode::pcbc_decrypt(b, iv, &mut p),
        ModeId::Ige => mode::ige_decrypt(b, iv, &mut p),
        ModeId::Cfb8 => mode::cfb_decrypt(b, iv, 1, &mut p),
        ModeId::Cfb128 => mode::cfb_decrypt(b, iv, bs, &mut p),
        ModeId::Ofb => mode::ofb_apply(b, iv, &mut p),
        ModeId::Ctr(c) => {
            let (block, counter) = counter_block(c, iv, bs)?;
            mode::ctr_apply(b, &block, counter, 0, &mut p)
        }
        // GCM with a 96-bit nonce counts from nonce || 2, big-endian in its last 4 bytes: no GHASH needed.
        ModeId::Gcm if iv.len() == 12 => {
            let mut c = iv.to_vec();
            c.extend(2u32.to_be_bytes());
            let counter = Counter {
                offset: 12,
                width: 4,
                big_endian: true,
            };
            mode::ctr_apply(b, &c, counter, 0, &mut p)
        }
        ModeId::Gcm => {
            let ks = mode::gcm_seal(b, iv, &[], &vec![0; p.len()], 16).ok()?.0;
            keystream(&mut p, ks)
        }
        // CCM counts from flags || nonce || 1, its counter the last 15 - nonce bytes.
        ModeId::Ccm if (7..=13).contains(&iv.len()) => {
            let l = 15 - iv.len();
            let mut c = vec![(l - 1) as u8];
            c.extend_from_slice(iv);
            c.extend(std::iter::repeat_n(0, l - 1));
            c.push(1);
            let counter = Counter {
                offset: 16 - l.min(8),
                width: l.min(8),
                big_endian: true,
            };
            mode::ctr_apply(b, &c, counter, 0, &mut p)
        }
        ModeId::Ccm => return None,
        // EAX counts from N' = CMAC(0^15 || 0 || nonce): the tags are not needed.
        ModeId::Eax => {
            let mut m = vec![0u8; 16];
            m.extend_from_slice(iv);
            let n = mode::cmac(b, &m).ok()?;
            mode::ctr_apply(b, &n, Counter::full_be(16), 0, &mut p)
        }
        ModeId::Ocb => {
            ocb_open_prefix(b, iv, &mut p);
            Ok(())
        }
        ModeId::Siv(_) => {
            let mut q = iv.get(..16)?.to_vec();
            q[8] &= 0x7f;
            q[12] &= 0x7f;
            mode::ctr_apply(b, &q, Counter::full_be(16), 0, &mut p)
        }
        ModeId::GcmSiv => {
            let mut c = tag?.get(..16)?.to_vec();
            c[15] |= 0x80;
            let counter = Counter {
                offset: 0,
                width: 4,
                big_endian: false,
            };
            mode::ctr_apply(b, &c, counter, 0, &mut p)
        }
        ModeId::Stream | ModeId::Poly1305 => return None,
    };
    ok.ok()?;
    p.truncate(n);
    Some(p)
}

/// The first `n` plain bytes of `data` under stream cipher `id` with `key` and `nonce`.
pub fn stream_prefix(
    id: StreamId,
    aead: bool,
    key: &[u8],
    nonce: &[u8],
    data: &[u8],
    n: usize,
) -> Option<Vec<u8>> {
    let mut p = data.get(..n.min(data.len()))?.to_vec();
    stream::apply(key, nonce, &stream_cipher(id, aead), 0, &mut p).ok()?;
    Some(p)
}

fn keystream(p: &mut [u8], ks: Vec<u8>) -> studio_crypt::Result<()> {
    p.iter_mut().zip(ks).for_each(|(a, k)| *a ^= k);
    Ok(())
}

/// CTR's first counter block and counter field: the whole block big-endian, or a 64-bit nonce then a 64-bit counter.
pub fn counter_block(c: CounterKind, iv: &[u8], bs: usize) -> Option<(Vec<u8>, Counter)> {
    match c {
        CounterKind::Be128 => Some((iv.get(..bs)?.to_vec(), Counter::full_be(bs))),
        CounterKind::N64be | CounterKind::N64le => {
            let mut block = vec![0u8; 16];
            block[..8].copy_from_slice(iv.get(..8)?);
            let counter = Counter {
                offset: 8,
                width: 8,
                big_endian: c == CounterKind::N64be,
            };
            (bs == 16).then_some((block, counter))
        }
    }
}

/// GCM's GF(2^128) product (its bit order: the first bit the most significant of a big-endian `u128`).
fn gf_mul(x: u128, h: u128) -> u128 {
    const R: u128 = 0xE1 << 120;
    let (mut z, mut v) = (0u128, h);
    for i in (0..128).rev() {
        if x >> i & 1 == 1 {
            z ^= v;
        }
        v = if v & 1 == 1 { (v >> 1) ^ R } else { v >> 1 };
    }
    z
}

/// GF(2^128) doubling, as OCB and CMAC take it.
fn dbl(b: &[u8; 16]) -> [u8; 16] {
    let v = u128::from_be_bytes(*b);
    let out = (v << 1) ^ if v >> 127 == 1 { 0x87 } else { 0 };
    out.to_be_bytes()
}

/// OCB3's (RFC 7253) plain blocks of `p` in place, with a 16-byte tag: its offsets from the nonce, no tag checked.
fn ocb_open_prefix(b: &dyn Block, nonce: &[u8], p: &mut [u8]) {
    if !(1..=15).contains(&nonce.len()) {
        return;
    }
    let mut star = [0u8; 16];
    b.encrypt_block(&mut star);
    let dollar = dbl(&star);
    let mut l = vec![dbl(&dollar)];
    for _ in 0..8 {
        let next = dbl(l.last().unwrap_or(&[0; 16]));
        l.push(next);
    }
    let mut n = [0u8; 16];
    n[0] = ((128 % 128) as u8) << 1;
    n[15 - nonce.len()] |= 1;
    n[16 - nonce.len()..].copy_from_slice(nonce);
    let bottom = usize::from(n[15] & 0x3f);
    n[15] &= 0xc0;
    b.encrypt_block(&mut n);
    let mut stretch = [0u8; 24];
    stretch[..16].copy_from_slice(&n);
    for i in 0..8 {
        stretch[16 + i] = n[i] ^ n[i + 1];
    }
    let (byte, bit) = (bottom / 8, bottom % 8);
    let mut off = [0u8; 16];
    for (i, o) in off.iter_mut().enumerate() {
        let hi = stretch[i + byte];
        *o = if bit == 0 {
            hi
        } else {
            (hi << bit) | (stretch[i + byte + 1] >> (8 - bit))
        };
    }
    let (blocks, _) = p.as_chunks_mut::<16>();
    for (i, c) in blocks.iter_mut().enumerate() {
        let k = ((i + 1) as u64).trailing_zeros() as usize;
        let Some(li) = l.get(k) else {
            return;
        };
        off.iter_mut().zip(li).for_each(|(o, x)| *o ^= x);
        c.iter_mut().zip(&off).for_each(|(a, o)| *a ^= o);
        b.decrypt_block(&mut c[..]);
        c.iter_mut().zip(&off).for_each(|(a, o)| *a ^= o);
    }
}

/// What a 128-bit keyed cipher's first-block shortcuts share: E(0) (OCB's L_*, CMAC's L) and what follows from it.
pub struct Fast {
    /// OCB's L_0 (doubled twice from E(0)).
    ocb_l0: [u8; 16],
    /// CMAC's L = E(0) and its subkeys K1, K2.
    e0: [u8; 16],
    k1: [u8; 16],
    k2: [u8; 16],
}

impl Fast {
    pub fn new(b: &dyn Block) -> Option<Self> {
        if b.block_size() != 16 {
            return None;
        }
        let mut e0 = [0u8; 16];
        b.encrypt_block(&mut e0);
        let k1 = dbl(&e0);
        Some(Self {
            ocb_l0: dbl(&dbl(&e0)),
            e0,
            k1,
            k2: dbl(&k1),
        })
    }
}

fn xor16(a: &[u8; 16], b: &[u8]) -> [u8; 16] {
    let mut out = *a;
    out.iter_mut().zip(b).for_each(|(o, x)| *o ^= x);
    out
}

fn enc(b: &dyn Block, mut x: [u8; 16]) -> [u8; 16] {
    b.encrypt_block(&mut x);
    x
}

/// The first 16 plain bytes of `c` (the encrypted data's first block) in mode `m` under the 128-bit cipher `b`, with
/// IV or nonce `iv`, as [`prefix`] gives them, without allocating: `dec` is `c` decrypted, for the modes that decrypt
/// it. `None` for the modes it does not shortcut (GCM other than with a 12-byte nonce, GCM-SIV, the streams).
pub fn first_block(
    m: ModeId,
    b: &dyn Block,
    f: &Fast,
    iv: &[u8],
    c: &[u8; 16],
    dec: Option<&[u8; 16]>,
) -> Option<[u8; 16]> {
    let block = |at: usize| -> Option<[u8; 16]> { iv.get(at..at + 16)?.try_into().ok() };
    let ks = match m {
        ModeId::Ecb => return dec.copied(),
        ModeId::Cbc | ModeId::CbcCts | ModeId::Pcbc => return Some(xor16(dec?, iv.get(..16)?)),
        ModeId::Ige => {
            let mut x = xor16(c, iv.get(16..32)?);
            b.decrypt_block(&mut x);
            return Some(xor16(&x, iv.get(..16)?));
        }
        ModeId::Ofb | ModeId::Cfb128 | ModeId::Ctr(CounterKind::Be128) => enc(b, block(0)?),
        ModeId::Ctr(_) => {
            let mut x = [0u8; 16];
            x[..8].copy_from_slice(iv.get(..8)?);
            enc(b, x)
        }
        ModeId::Gcm if iv.len() == 12 => {
            let mut x = [0u8; 16];
            x[..12].copy_from_slice(iv);
            x[15] = 2;
            enc(b, x)
        }
        // Any other nonce: J0 is its GHASH (with its bit length), the first counter J0 + 1 in its last 32 bits.
        ModeId::Gcm if !iv.is_empty() => {
            let h = u128::from_be_bytes(f.e0);
            let mut y = 0u128;
            for chunk in iv.chunks(16) {
                let mut x = [0u8; 16];
                x[..chunk.len()].copy_from_slice(chunk);
                y = gf_mul(y ^ u128::from_be_bytes(x), h);
            }
            y = gf_mul(y ^ (iv.len() as u128 * 8), h);
            let low = (y as u32).wrapping_add(1);
            enc(b, ((y >> 32 << 32) | u128::from(low)).to_be_bytes())
        }
        ModeId::Ccm if (7..=13).contains(&iv.len()) => {
            let l = 15 - iv.len();
            let mut x = [0u8; 16];
            x[0] = (l - 1) as u8;
            x[1..1 + iv.len()].copy_from_slice(iv);
            x[15] = 1;
            enc(b, x)
        }
        // N' = CMAC(0^16 || nonce): its first block is E(0); its last the nonce, padded or not.
        ModeId::Eax if !iv.is_empty() && iv.len() <= 16 => {
            let mut last = [0u8; 16];
            last[..iv.len()].copy_from_slice(iv);
            let sub = if iv.len() == 16 {
                &f.k1
            } else {
                last[iv.len()] = 0x80;
                &f.k2
            };
            let n = enc(b, xor16(&xor16(&f.e0, &last), sub));
            enc(b, n)
        }
        ModeId::Ocb => return Some(ocb_first(b, &ocb_offset1(b, f, iv)?, c)),
        ModeId::Cfb8 => {
            let iv: [u8; 16] = iv.try_into().ok()?;
            return cfb8_first(b, &iv, c, &enc(b, iv), 16, |_| true);
        }
        ModeId::Siv(_) => {
            let mut q = block(0)?;
            q[8] &= 0x7f;
            q[12] &= 0x7f;
            enc(b, q)
        }
        _ => return None,
    };
    Some(xor16(&ks, c))
}

/// IGE's first plain block of `c` under a 64-bit block cipher and `iv` (16 bytes: x0 then y0).
pub fn ige_first8(b: &dyn Block, iv: &[u8], c: &[u8]) -> Option<[u8; 8]> {
    let (x, y, c) = (iv.get(..8)?, iv.get(8..16)?, c.get(..8)?);
    let mut p = [0u8; 8];
    p.iter_mut()
        .zip(c.iter().zip(y))
        .for_each(|(o, (a, b))| *o = a ^ b);
    b.decrypt_block(&mut p);
    p.iter_mut().zip(x).for_each(|(o, a)| *o ^= a);
    Some(p)
}

/// OCB3's offset for the first block under `nonce` (1 to 15 bytes, a 16-byte tag): the same for every start.
pub fn ocb_offset1(b: &dyn Block, f: &Fast, nonce: &[u8]) -> Option<[u8; 16]> {
    (1..=15)
        .contains(&nonce.len())
        .then(|| xor16(&ocb_offset0(b, nonce), &f.ocb_l0))
}

/// OCB's first plain block of `c` at offset `off` ([`ocb_offset1`]).
pub fn ocb_first(b: &dyn Block, off: &[u8; 16], c: &[u8; 16]) -> [u8; 16] {
    let mut x = xor16(c, off);
    b.decrypt_block(&mut x);
    xor16(&x, off)
}

/// CFB-8's first 16 plain bytes of `c` under `iv`, `e0` being E(iv) (the same for every start with this IV). It makes a
/// byte per block operation, so it stops (`None`) where `keep` refuses the first `head` bytes.
pub fn cfb8_first(
    b: &dyn Block,
    iv: &[u8; 16],
    c: &[u8; 16],
    e0: &[u8; 16],
    head: usize,
    keep: impl Fn(&[u8]) -> bool,
) -> Option<[u8; 16]> {
    let mut p = [0u8; 16];
    p[0] = e0[0] ^ c[0];
    let mut reg = *iv;
    for i in 1..16 {
        if i == head && !keep(&p[..head]) {
            return None;
        }
        reg.copy_within(1.., 0);
        reg[15] = c[i - 1];
        p[i] = enc(b, reg)[0] ^ c[i];
    }
    Some(p)
}

/// CFB-8's first 16 plain bytes of `c` under `iv` (one block of any size up to 16), a block operation per byte; it
/// stops (`None`) as soon as the bytes made rule out every start `acc` takes: after one, two and five bytes. `e0` is
/// `iv` encrypted's first byte, when made already (the same for every start with this IV).
pub fn cfb8_head(
    b: &dyn Block,
    iv: &[u8],
    c: &[u8],
    acc: &super::probe::Accept,
    e0: Option<u8>,
) -> Option<[u8; 16]> {
    let bs = b.block_size();
    if iv.len() != bs || bs > 16 || c.len() < 16 {
        return None;
    }
    let mut reg = [0u8; 16];
    reg[..bs].copy_from_slice(iv);
    let mut p = [0u8; 16];
    for i in 0..16 {
        let k = match (i, e0) {
            (0, Some(k)) => k,
            _ => {
                let mut x = reg;
                b.encrypt_block(&mut x[..bs]);
                x[0]
            }
        };
        p[i] = k ^ c[i];
        let ok = match i {
            0 => acc.first1_ok(p[0]),
            1 => acc.first2_ok(u16::from_le_bytes([p[0], p[1]])),
            // Five bytes tell most heads; eight and eleven most dynamic deflate blocks' code-length codes.
            4 | 7 | 10 => super::probe::head_ok(&p[..=i], &acc.allowed),
            _ => true,
        };
        if !ok {
            return None;
        }
        reg.copy_within(1..bs, 0);
        reg[bs - 1] = c[i];
    }
    Some(p)
}

/// OCB3's Offset_0 for `nonce` (1 to 15 bytes) with a 16-byte tag.
fn ocb_offset0(b: &dyn Block, nonce: &[u8]) -> [u8; 16] {
    let mut n = [0u8; 16];
    n[15 - nonce.len()] |= 1;
    n[16 - nonce.len()..].copy_from_slice(nonce);
    let bottom = usize::from(n[15] & 0x3f);
    n[15] &= 0xc0;
    b.encrypt_block(&mut n);
    let mut stretch = [0u8; 24];
    stretch[..16].copy_from_slice(&n);
    for i in 0..8 {
        stretch[16 + i] = n[i] ^ n[i + 1];
    }
    let (byte, bit) = (bottom / 8, bottom % 8);
    let mut off = [0u8; 16];
    for (i, o) in off.iter_mut().enumerate() {
        let hi = stretch[i + byte];
        *o = if bit == 0 {
            hi
        } else {
            (hi << bit) | (stretch[i + byte + 1] >> (8 - bit))
        };
    }
    off
}

/// GCM-SIV's first keystream block under the message-encryption cipher `e` with `tag` (its first 16 bytes), as a
/// little-endian `u128`: the counter is the tag with its top bit set.
pub fn gcm_siv_ks(e: &dyn Block, tag: &[u8]) -> Option<u128> {
    let mut c: [u8; 16] = tag.get(..16)?.try_into().ok()?;
    c[15] |= 0x80;
    e.encrypt_block(&mut c);
    Some(u128::from_le_bytes(c))
}

/// GCM-SIV's (RFC 8452) message-encryption key for `nonce` (12 bytes) under the key-generating cipher `kg`, of
/// `len` (16 or 32) bytes.
pub fn gcm_siv_key(
    kg: &dyn Block,
    nonce: &[u8],
    len: usize,
) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    if nonce.len() != 12 || !matches!(len, 16 | 32) || kg.block_size() != 16 {
        return None;
    }
    let mut keys = zeroize::Zeroizing::new(Vec::with_capacity(len));
    for i in 2..(2 + len / 8) as u32 {
        let mut blk = zeroize::Zeroizing::new([0u8; 16]);
        blk[..4].copy_from_slice(&i.to_le_bytes());
        blk[4..].copy_from_slice(nonce);
        kg.encrypt_block(blk.as_mut_slice());
        keys.extend_from_slice(&blk[..8]);
    }
    Some(keys)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use studio_crypt::block::{BlockSpec, CipherId, new_block};

    fn plain() -> Vec<u8> {
        (0..96u8).map(|i| i.wrapping_mul(29) ^ 0x5A).collect()
    }

    #[test]
    fn a_short_block_ige_first_block_matches_its_prefix() {
        let b = new_block(&BlockSpec::new(CipherId::TripleDes), &[6; 24]).unwrap();
        let iv: Vec<u8> = (0..16u8).map(|i| i.wrapping_mul(41) ^ 0x6b).collect();
        let data: Vec<u8> = (0..32u8).map(|i| i.wrapping_mul(13) ^ 0x22).collect();
        let want = prefix(ModeId::Ige, b.as_ref(), &iv, None, &data, 16).unwrap();
        assert_eq!(
            ige_first8(b.as_ref(), &iv, &data).unwrap().to_vec(),
            want[..8]
        );
    }

    #[test]
    fn gcm_siv_keystream_matches_its_prefix() {
        let b = new_block(&BlockSpec::new(CipherId::Aes), &[5; 16]).unwrap();
        let tag: Vec<u8> = (0..16u8).map(|i| i.wrapping_mul(53) ^ 0x3c).collect();
        let ks = prefix(
            ModeId::GcmSiv,
            b.as_ref(),
            &[7; 12],
            Some(&tag),
            &[0; 16],
            16,
        )
        .unwrap();
        assert_eq!(
            gcm_siv_ks(b.as_ref(), &tag).unwrap().to_le_bytes().to_vec(),
            ks
        );
    }

    #[test]
    fn first_blocks_match_prefixes() {
        let b = new_block(&BlockSpec::new(CipherId::Aes), &[3; 16]).unwrap();
        let f = Fast::new(b.as_ref()).unwrap();
        let data: Vec<u8> = (0..64u8)
            .map(|i| i.wrapping_mul(37).wrapping_add(11))
            .collect();
        let c: [u8; 16] = data[..16].try_into().unwrap();
        let mut dec = c;
        b.decrypt_block(&mut dec);
        let iv32: Vec<u8> = (0..32u8).map(|i| i.wrapping_mul(91) ^ 0x5a).collect();
        let mut checked = 0;
        let modes = [
            ModeId::Ecb,
            ModeId::Cbc,
            ModeId::CbcCts,
            ModeId::Pcbc,
            ModeId::Ige,
            ModeId::Ofb,
            ModeId::Cfb128,
            ModeId::Ctr(CounterKind::Be128),
            ModeId::Ctr(CounterKind::N64be),
            ModeId::Ctr(CounterKind::N64le),
            ModeId::Gcm,
            ModeId::Ccm,
            ModeId::Eax,
            ModeId::Ocb,
            ModeId::Cfb8,
            ModeId::Siv(TagAt::First),
        ];
        for m in modes {
            for nl in [0usize, 7, 8, 12, 13, 15, 16, 32] {
                let iv = &iv32[..nl];
                let fast = first_block(m, b.as_ref(), &f, iv, &c, Some(&dec));
                let slow = prefix(m, b.as_ref(), iv, None, &data, 16);
                // Where both run, they agree (the slow one refuses some nonce lengths the fast one takes).
                if let (Some(fast), Some(slow)) = (fast, slow) {
                    assert_eq!(fast.to_vec(), slow, "{m:?} nonce {nl}");
                    checked += 1;
                }
            }
        }
        assert!(checked >= 20, "only {checked} cases ran");
    }

    #[test]
    fn prefixes_match_each_modes_full_decryption() {
        let b = new_block(&BlockSpec::new(CipherId::Aes), &[3; 16]).unwrap();
        let p = plain();
        let nonce12 = [9u8; 12];
        let (gcm, _) = mode::gcm_seal(b.as_ref(), &nonce12, b"", &p, 16).unwrap();
        assert_eq!(
            prefix(ModeId::Gcm, b.as_ref(), &nonce12, None, &gcm, 40).unwrap(),
            p[..40]
        );
        let (ccm, _) = mode::ccm_seal(b.as_ref(), &[4; 13], b"", &p, 16).unwrap();
        assert_eq!(
            prefix(ModeId::Ccm, b.as_ref(), &[4; 13], None, &ccm, 16).unwrap(),
            p[..16]
        );
        let (ocb, _) = mode::ocb3_seal(b.as_ref(), &nonce12, b"", &p, 16).unwrap();
        assert_eq!(
            prefix(ModeId::Ocb, b.as_ref(), &nonce12, None, &ocb, 96).unwrap(),
            p
        );
        let mut cbc = p.clone();
        mode::cbc_encrypt(b.as_ref(), &[7; 16], &mut cbc).unwrap();
        assert_eq!(
            prefix(ModeId::Cbc, b.as_ref(), &[7; 16], None, &cbc, 20).unwrap(),
            p[..20]
        );
        let mut ige = p.clone();
        mode::ige_encrypt(b.as_ref(), &[5; 32], &mut ige).unwrap();
        assert_eq!(
            prefix(ModeId::Ige, b.as_ref(), &[5; 32], None, &ige, 32).unwrap(),
            p[..32]
        );
        let k2 = new_block(&BlockSpec::new(CipherId::Aes), &[8; 16]).unwrap();
        let (siv, v) = mode::siv_seal(b.as_ref(), k2.as_ref(), &[&[1u8; 16][..]], &p).unwrap();
        assert_eq!(
            prefix(ModeId::Siv(TagAt::First), k2.as_ref(), &v, None, &siv, 16).unwrap(),
            p[..16]
        );
        let factory = |k: &[u8]| new_block(&BlockSpec::new(CipherId::Aes), k);
        let (gs, tag) = mode::gcm_siv_seal(b.as_ref(), &factory, 16, &nonce12, b"", &p).unwrap();
        let enc = new_block(
            &BlockSpec::new(CipherId::Aes),
            &gcm_siv_key(b.as_ref(), &nonce12, 16).unwrap(),
        )
        .unwrap();
        assert_eq!(
            prefix(ModeId::GcmSiv, enc.as_ref(), &nonce12, Some(&tag), &gs, 16).unwrap(),
            p[..16]
        );
    }
}
