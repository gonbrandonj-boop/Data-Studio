//! Cheap tests of a candidate's first plain bytes: do they start an index (`SAH` and a version), or a compressed stream
//! (zlib, raw deflate, gzip, zstd, LZ4 frame) whose output starts one? A pass is never a verification: it only lets the
//! candidate be decrypted whole and checked ([`super::verify`]).

use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};

use super::space::Transform;

/// How the plain bytes start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Start {
    Sah,
    Zlib,
    Deflate,
    Gzip,
    Zstd,
    Lz4Frame,
}

impl Start {
    /// Whether only a longer run of plain bytes can tell (a compressed stream's output must be inflated).
    pub fn needs_confirm(self) -> bool {
        matches!(self, Self::Zlib | Self::Deflate | Self::Gzip)
    }
}

/// How many plain bytes [`quick`] reads, and [`confirm`] at most.
pub const QUICK: usize = 16;
pub const CONFIRM: usize = 512;

const ZSTD: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const LZ4: [u8; 4] = [0x04, 0x22, 0x4D, 0x18];

/// Whether `p` (at least [`QUICK`] bytes) may start an index or a compressed one, for the transforms `allowed`.
#[cfg(test)]
pub fn quick(p: &[u8], allowed: &[Transform]) -> Option<Start> {
    let p: [u8; QUICK] = p.get(..QUICK)?.try_into().ok()?;
    Accept::new(allowed).test(u128::from_le_bytes(p))
}

/// [`quick`] for one set of transforms, made once and run on 16 plain bytes held as a little-endian `u128` (byte 0 the
/// lowest): a table of the first two bytes turns most candidates away before any other test.
pub struct Accept {
    pub allowed: Vec<Transform>,
    mask: u8,
    /// Bit `w` set: plain bytes starting with the little-endian `u16` `w` may pass.
    first2: Box<[u64; 1024]>,
    /// Bit `b` set: some plain bytes starting with byte `b` may pass.
    first1: [u64; 4],
}

const SAH24: u128 = 0x48_41_53;

impl Accept {
    const NONE: u8 = 1;
    const ZSTD: u8 = 2;
    const LZ4: u8 = 4;
    const GZIP: u8 = 8;
    const ZLIB: u8 = 16;
    const DEFLATE: u8 = 32;

    pub fn new(allowed: &[Transform]) -> Self {
        let mask = allowed.iter().fold(0u8, |m, t| {
            m | match t {
                Transform::None => Self::NONE,
                Transform::Zstd => Self::ZSTD,
                Transform::Lz4Frame => Self::LZ4,
                Transform::Gzip => Self::GZIP,
                Transform::Zlib => Self::ZLIB,
                Transform::Deflate => Self::DEFLATE,
            }
        });
        let mut first2 = Box::new([0u64; 1024]);
        let mut first1 = [0u64; 4];
        for w in 0..=u16::MAX {
            if Self::may2(mask, w) {
                first2[usize::from(w >> 6)] |= 1 << (w & 63);
                let b0 = w as u8;
                first1[usize::from(b0 >> 6)] |= 1 << (b0 & 63);
            }
        }
        Self {
            allowed: allowed.to_vec(),
            mask,
            first2,
            first1,
        }
    }

    /// Whether plain bytes starting with `w` (little-endian) may pass [`Self::test`].
    fn may2(mask: u8, w: u16) -> bool {
        let [b0, b1] = w.to_le_bytes();
        let on = |m: u8| mask & m != 0;
        (on(Self::NONE) && [b0, b1] == *b"SA")
            || (on(Self::ZSTD) && [b0, b1] == ZSTD[..2])
            || (on(Self::LZ4) && [b0, b1] == LZ4[..2])
            || (on(Self::GZIP) && [b0, b1] == [0x1F, 0x8B])
            || (on(Self::ZLIB) && zlib_header(&[b0, b1]))
            || (on(Self::DEFLATE)
                && match (b0 >> 1) & 3 {
                    0 => true,
                    1 => (w >> 3) & 0xFF == u16::from(FIXED_SAH as u8),
                    2 => (w >> 3) & 31 <= 29 && (w >> 8) & 31 <= 29,
                    _ => false,
                })
    }

    /// Whether plain bytes starting with byte `b` may pass.
    pub fn first1_ok(&self, b: u8) -> bool {
        self.first1[usize::from(b >> 6)] >> (b & 63) & 1 == 1
    }

    /// Whether plain bytes starting with the little-endian `w` may pass.
    pub fn first2_ok(&self, w: u16) -> bool {
        self.first2[usize::from(w >> 6)] >> (w & 63) & 1 == 1
    }

    /// How the 16 plain bytes `p` start, as [`quick`] tells it.
    #[inline]
    pub fn test(&self, p: u128) -> Option<Start> {
        let w = p as u16;
        if self.first2[usize::from(w >> 6)] >> (w & 63) & 1 == 0 {
            return None;
        }
        let on = |m: u8| self.mask & m != 0;
        let low32 = p as u32;
        if on(Self::NONE) && p & 0x00FF_FFFF_00FF_FFFF == SAH24 && (p >> 24) as u8 <= 2 {
            return Some(Start::Sah);
        }
        if on(Self::ZSTD) && low32 == u32::from_le_bytes(ZSTD) {
            return Some(Start::Zstd);
        }
        if on(Self::LZ4) && low32 == u32::from_le_bytes(LZ4) {
            return Some(Start::Lz4Frame);
        }
        if on(Self::GZIP) && low32 & 0x00FF_FFFF == 0x08_8B1F && (low32 >> 24) & 0xE0 == 0 {
            return Some(Start::Gzip);
        }
        if on(Self::ZLIB) && zlib_header(&[p as u8, (p >> 8) as u8]) && deflate_bits(p >> 16) {
            return Some(Start::Zlib);
        }
        if on(Self::DEFLATE) && deflate_bits(p) {
            return Some(Start::Deflate);
        }
        None
    }
}

/// `b` with its bits in reverse order.
const fn rev8(b: u8) -> u8 {
    b.reverse_bits()
}

/// A fixed-Huffman block's first three literals `S`, `A`, `H` (8-bit codes from 0x30, sent most significant bit
/// first), as the 24 bits after the block header.
const FIXED_SAH: u32 =
    rev8(0x30 + b'S') as u32 | (rev8(0x30 + b'A') as u32) << 8 | (rev8(0x30 + b'H') as u32) << 16;

/// Three 3-bit code lengths (the first the lowest bits): their Kraft sum in 128ths, and (from bit 16) how many are not 0.
const KRAFT3: [u32; 512] = {
    let mut t = [0u32; 512];
    let mut x = 0;
    while x < 512 {
        let mut i = 0;
        while i < 3 {
            let l = (x >> (3 * i)) & 7;
            if l > 0 {
                t[x] += (1 << (7 - l)) | 1 << 16;
            }
            i += 1;
        }
        x += 1;
    }
    t
};

/// [`deflate_start`] on at least 14 bytes held as a little-endian `u128` (the stream's first bit its lowest).
#[inline]
fn deflate_bits(v: u128) -> bool {
    match (v >> 1) & 3 {
        0 => {
            let (l, n) = ((v >> 8) as u16, (v >> 24) as u16);
            l == !n && l >= 7 && (v >> 40) & 0xFF_FFFF == SAH24
        }
        1 => (v >> 3) as u32 & 0xFF_FFFF == FIXED_SAH,
        2 => {
            let (hlit, hdist, hclen) = ((v >> 3) & 31, (v >> 8) & 31, (v >> 13) & 15);
            if hlit > 29 || hdist > 29 {
                return false;
            }
            // The code lengths it has, those past them cleared (a length of 0 adds nothing), three at a time.
            let field = (v >> 17) as u64 & ((1 << (3 * (hclen + 4))) - 1);
            let sum: u32 = (0..7)
                .map(|i| KRAFT3[(field >> (9 * i)) as usize & 511])
                .sum();
            let (kraft, any) = (sum & 0xFFFF, sum >> 16);
            kraft == 128 || (any == 1 && kraft == 64)
        }
        _ => false,
    }
}

/// How many plain bytes [`head_ok`] needs at least.
pub const HEAD: usize = 5;

/// Whether the first plain bytes `p` (at least [`HEAD`], at most 16 read) may start one of the `allowed` transforms'
/// plain bytes: a byte-at-a-time mode makes these first and stops when none may.
pub fn head_ok(p: &[u8], allowed: &[Transform]) -> bool {
    if p.len() < HEAD {
        return true;
    }
    let p = &p[..p.len().min(QUICK)];
    let mut w = [0u8; QUICK];
    w[..p.len()].copy_from_slice(p);
    let (v, bits) = (u128::from_le_bytes(w), 8 * p.len() as u32);
    allowed.iter().any(|t| match t {
        Transform::None => {
            &p[..3] == b"SAH" && p[3] <= 2 && p.iter().skip(4).take(3).all(|&b| b == 0)
        }
        Transform::Zstd => p[..4] == ZSTD,
        Transform::Lz4Frame => p[..4] == LZ4,
        Transform::Gzip => p[..3] == [0x1F, 0x8B, 0x08] && p[3] & 0xE0 == 0,
        Transform::Zlib => zlib_header(p) && deflate_known(v >> 16, bits - 16),
        Transform::Deflate => deflate_known(v, bits),
    })
}

/// [`deflate_bits`] on a stream's first `bits` bits, the rest unknown: false only when those bits already rule it out
/// (a dynamic block's code-length code over full counts as soon as it is).
fn deflate_known(v: u128, bits: u32) -> bool {
    if bits < 3 {
        return true;
    }
    match (v >> 1) & 3 {
        0 => {
            let (l, n) = ((v >> 8) as u16, (v >> 24) as u16);
            if bits >= 40 && !(l == !n && l >= 7) {
                return false;
            }
            // `SAH` from byte 5, as far as known.
            let known = (bits.saturating_sub(40) / 8).min(3);
            let mask = (1u128 << (8 * known)) - 1;
            (v >> 40) & mask == SAH24 & mask
        }
        1 => {
            let known = (bits - 3).min(24);
            let mask = (1u32 << known) - 1;
            ((v >> 3) as u32 ^ FIXED_SAH) & mask == 0
        }
        2 => {
            let (hlit, hdist, hclen) = ((v >> 3) & 31, (v >> 8) & 31, (v >> 13) & 15);
            if (bits >= 8 && hlit > 29) || (bits >= 13 && hdist > 29) {
                return false;
            }
            if bits < 17 {
                return true;
            }
            let all = hclen as u32 + 4;
            let known = ((bits - 17) / 3).min(all);
            let field = (v >> 17) as u64 & ((1 << (3 * known)) - 1);
            let sum: u32 = (0..7)
                .map(|i| KRAFT3[(field >> (9 * i)) as usize & 511])
                .sum();
            let (kraft, any) = (sum & 0xFFFF, sum >> 16);
            match known == all {
                true => kraft == 128 || (any == 1 && kraft == 64),
                false => kraft <= 128,
            }
        }
        _ => false,
    }
}

/// `SAH` and a little-endian version of 0, 1 or 2.
pub fn sah(p: &[u8]) -> bool {
    p.len() >= 7 && &p[..3] == b"SAH" && p[4..7] == [0, 0, 0] && p[3] <= 2
}

fn zlib_header(p: &[u8]) -> bool {
    let (cmf, flg) = (p[0], p[1]);
    cmf & 0x0F == 8
        && cmf >> 4 <= 7
        && flg & 0x20 == 0
        && (u16::from(cmf) << 8 | u16::from(flg)) % 31 == 0
}

/// Bits of a deflate stream, least significant first.
#[cfg(test)]
struct Bits<'a> {
    p: &'a [u8],
    at: usize,
}

#[cfg(test)]
impl Bits<'_> {
    fn take(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for i in 0..n {
            let byte = *self.p.get((self.at + i) / 8)?;
            v |= u32::from(byte >> ((self.at + i) % 8) & 1) << i;
        }
        self.at += n;
        Some(v)
    }

    /// `n` bits as a Huffman code is read: the first bit the most significant.
    fn code(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            v = v << 1 | self.take(1)?;
        }
        Some(v)
    }
}

#[cfg(test)]
/// Whether `p` may start a raw deflate stream whose output starts with `SAH`: a stored block holding it, a fixed block
/// whose first literals are it, or a dynamic block whose code-length code is whole (then [`confirm`] decides).
fn deflate_start(p: &[u8]) -> bool {
    let mut b = Bits { p, at: 0 };
    let Some(head) = b.take(3) else {
        return false;
    };
    match head >> 1 {
        0 => {
            let len = p.get(1..5).map(|x| {
                (
                    u16::from_le_bytes([x[0], x[1]]),
                    u16::from_le_bytes([x[2], x[3]]),
                )
            });
            len.is_some_and(|(l, n)| l == !n && l >= 7) && p.get(5..8) == Some(b"SAH")
        }
        // A fixed block: literals 0..=143 are 8-bit codes from 0x30.
        1 => b"SAH"
            .iter()
            .all(|&c| b.code(8) == Some(0x30 + u32::from(c))),
        2 => {
            let (Some(hlit), Some(hdist), Some(hclen)) = (b.take(5), b.take(5), b.take(4)) else {
                return false;
            };
            if hlit > 29 || hdist > 29 {
                return false;
            }
            let mut kraft = 0u32;
            let mut any = 0;
            for _ in 0..hclen + 4 {
                let Some(l) = b.take(3) else {
                    return false;
                };
                if l > 0 {
                    kraft += 1 << (7 - l);
                    any += 1;
                }
            }
            kraft == 128 || (any == 1 && kraft == 64)
        }
        _ => false,
    }
}

/// Whether the compressed stream `p` begins (its first [`CONFIRM`] bytes or fewer) inflates to bytes that start an
/// index. Streams too short to tell pass.
pub fn confirm(p: &[u8], start: Start) -> bool {
    inflate_head(&p[..p.len().min(CONFIRM)], start).is_some_and(|(_, ok)| ok)
}

/// How many plain bytes [`confirm_early`] reads: they settle nearly every stream that does not start an index.
pub const STAGE: usize = 64;

/// [`confirm`]'s answer from the stream's first bytes `p` alone, when they settle it: the stream fails in them, or
/// they inflate to enough bytes to tell. `None`: more bytes may tell.
pub fn confirm_early(p: &[u8], start: Start) -> Option<bool> {
    match inflate_head(p, start) {
        Some((true, ok)) => Some(ok),
        _ => None,
    }
}

thread_local! {
    /// One decompressor per thread, reset for each stream: made afresh, it was most of a confirmation's time.
    static INFLATER: std::cell::RefCell<Box<DecompressorOxide>> = std::cell::RefCell::default();
}

/// Inflates the start of the stream `p` (more may follow): whether what it read settles [`confirm`] (it failed, or
/// made 7 or more bytes), and [`confirm`]'s answer on these bytes. `None` when a gzip header does not end in `p`.
fn inflate_head(p: &[u8], start: Start) -> Option<(bool, bool)> {
    let (body, flags) = match start {
        Start::Zlib => (p, inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER),
        Start::Deflate => (p, 0),
        Start::Gzip => (gzip_body(p)?, 0),
        _ => return Some((true, true)),
    };
    let flags = flags
        | inflate_flags::TINFL_FLAG_HAS_MORE_INPUT
        | inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF
        | inflate_flags::TINFL_FLAG_IGNORE_ADLER32;
    let mut out = [0u8; 16];
    let (status, n) = INFLATER.with(|r| {
        let mut r = r.borrow_mut();
        r.init();
        let (status, _, n) = decompress(&mut r, body, &mut out, 0, flags);
        (status, n)
    });
    let ok = match n {
        0 => false,
        n if n >= 7 => sah(&out),
        // Too few bytes came out to tell: what came out must agree.
        n => b"SAH\0\0\0\0"[..n.min(3)] == out[..n.min(3)],
    };
    Some(((status as i32) < 0 || n >= 7, ok))
}

/// A gzip member's deflate data: past its header and the optional fields its flags name.
fn gzip_body(p: &[u8]) -> Option<&[u8]> {
    let flg = *p.get(3)?;
    let mut at = 10usize;
    if flg & 4 != 0 {
        let x = p.get(at..at + 2)?;
        at += 2 + usize::from(u16::from_le_bytes([x[0], x[1]]));
    }
    for bit in [8u8, 16] {
        if flg & bit != 0 {
            at += p.get(at..)?.iter().position(|&b| b == 0)? + 1;
        }
    }
    if flg & 2 != 0 {
        at += 2;
    }
    p.get(at..)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Write as _;

    const ALL: [Transform; 6] = [
        Transform::None,
        Transform::Zlib,
        Transform::Deflate,
        Transform::Gzip,
        Transform::Zstd,
        Transform::Lz4Frame,
    ];

    fn index() -> Vec<u8> {
        let mut v = b"SAH\x01\0\0\0\x05\0\0\0".to_vec();
        v.extend((0..2000u32).map(|i| (i * 7 % 13) as u8));
        v
    }

    #[test]
    fn each_compressed_index_start_is_told_and_confirmed() {
        let plain = index();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&plain).unwrap();
        let z = z.finish().unwrap();
        let mut d = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        d.write_all(&plain).unwrap();
        let d = d.finish().unwrap();
        let mut g = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        g.write_all(&plain).unwrap();
        let g = g.finish().unwrap();
        for (bytes, want) in [
            (plain.clone(), Start::Sah),
            (z, Start::Zlib),
            (d, Start::Deflate),
            (g, Start::Gzip),
        ] {
            assert_eq!(quick(&bytes, &ALL), Some(want));
            assert!(head_ok(&bytes, &ALL), "{want:?}");
            assert!(confirm(&bytes, want), "{want:?}");
            assert_ne!(
                confirm_early(&bytes[..bytes.len().min(STAGE)], want),
                Some(false),
                "{want:?}"
            );
        }
        let mut fixed = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        fixed.write_all(b"SAH\0\0\0\0\0\0\0\0").unwrap();
        let fixed = fixed.finish().unwrap();
        assert_eq!(
            quick(&[&fixed[..], &[0; 16]].concat(), &ALL),
            Some(Start::Deflate)
        );
    }

    /// The table-and-bits test agrees with the byte-by-byte one it replaced, on random and on made-to-pass bytes.
    #[test]
    fn the_fast_test_agrees_with_the_reference() {
        let reference = |p: &[u8], allowed: &[Transform]| -> Option<Start> {
            let on = |t| allowed.contains(&t);
            if on(Transform::None) && sah(p) {
                return Some(Start::Sah);
            }
            if on(Transform::Zstd) && p[..4] == ZSTD {
                return Some(Start::Zstd);
            }
            if on(Transform::Lz4Frame) && p[..4] == LZ4 {
                return Some(Start::Lz4Frame);
            }
            if on(Transform::Gzip) && p[..3] == [0x1F, 0x8B, 0x08] && p[3] & 0xE0 == 0 {
                return Some(Start::Gzip);
            }
            if on(Transform::Zlib) && zlib_header(p) && deflate_start(&p[2..]) {
                return Some(Start::Zlib);
            }
            if on(Transform::Deflate) && deflate_start(p) {
                return Some(Start::Deflate);
            }
            None
        };
        let sets: [&[Transform]; 4] = [
            &ALL,
            &[Transform::Deflate],
            &[Transform::Zlib],
            &[Transform::None, Transform::Gzip],
        ];
        // Each set's table made once: made for every test ([`quick`]), it was all of this test's time.
        let sets = sets.map(|set| (set, Accept::new(set)));
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut passed = 0;
        for i in 0..400_000u32 {
            let mut p = [0u8; QUICK];
            p.iter_mut().for_each(|b| *b = next() as u8);
            // Some made to pass the cheap parts: a SAH head, a zlib head, a dynamic or stored block.
            match i % 5 {
                1 => p[..7].copy_from_slice(b"SAH\x01\0\0\0"),
                2 => p[..2].copy_from_slice(&[0x78, 0x9C]),
                3 => p[0] = (p[0] & !6) | 4,
                4 => {
                    p[0] &= !6;
                    let l = 7 + (next() as u16 % 100);
                    p[1..3].copy_from_slice(&l.to_le_bytes());
                    p[3..5].copy_from_slice(&(!l).to_le_bytes());
                    p[5..8].copy_from_slice(b"SAH");
                }
                _ => {}
            }
            for (set, accept) in &sets {
                let want = reference(&p, set);
                passed += usize::from(want.is_some());
                if want.is_some() {
                    for n in HEAD..=QUICK {
                        assert!(head_ok(&p[..n], set), "{n} {p:02x?} {set:?}");
                    }
                }
                let got = accept.test(u128::from_le_bytes(p));
                assert_eq!(got, want, "{p:02x?} {set:?}");
            }
        }
        assert!(passed > 1000, "{passed}");
        let fixed = {
            let mut d = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
            d.write_all(b"SAH\0\0\0\0\0\0\0\0").unwrap();
            [&d.finish().unwrap()[..], &[0; 16]].concat()
        };
        assert_eq!(quick(&fixed, &[Transform::Deflate]), Some(Start::Deflate));
    }

    #[test]
    fn random_bytes_rarely_pass_and_never_confirm() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let (mut passed, mut confirmed, mut heads) = (0, 0, 0usize);
        for _ in 0..20_000 {
            let block: Vec<u8> = (0..CONFIRM)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 7;
                    x ^= x << 17;
                    x as u8
                })
                .collect();
            // The head test never refuses what the whole test takes.
            assert!(quick(&block, &ALL).is_none() || head_ok(&block, &ALL));
            heads += usize::from(head_ok(&block, &[Transform::Deflate]));
            if let Some(s) = quick(&block, &ALL) {
                passed += 1;
                if s.needs_confirm() && confirm(&block, s) {
                    confirmed += 1;
                }
                // An early answer is the whole one.
                if let Some(early) = confirm_early(&block[..STAGE], s) {
                    assert_eq!(early, confirm(&block, s));
                }
            }
        }
        assert!(passed < 1_000, "{passed}");
        assert!(confirmed < 5, "{confirmed}");
        // Raw deflate's first byte lets 3 in 4 through; its first five bytes about 1 in 4.
        assert!(heads < 6_000, "{heads}");
    }
}
