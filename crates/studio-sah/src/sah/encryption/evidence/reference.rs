//! Reference plaintext: an unencrypted copy of the same archive, or of a similar one (same server, many of the same
//! files). Without a key it can still say whether the archive was compressed and with what (the reference compresses
//! to about the target's length), whether a block cipher ran in ECB (equal plain blocks give equal cipher blocks), and
//! whether the only layer is a repeating xor (cipher text xor reference is periodic). [`align`] then compares a
//! candidate decryption with the reference: where it starts, a repeating xor left over (a pattern xored before or
//! after a stream cipher), the IV a CBC decryption with the wrong IV implies, and where its structure stops (a chunk
//! boundary or the end of the right key's reach). None of it verifies: recovered keystream is a hint only.

use std::collections::HashSet;

use studio_crypt::codec::{self, Codec};
use zeroize::Zeroizing;

use super::bytewise::{Bytewise, minimal_period, prior, solve_bytewise, xor_score};
use super::{Deadline, Found, Keystream, add, entropy, size_candidates};

const SOURCE: &str = "reference";
/// The most reference bytes compressed to compare lengths, and the most target bytes searched for equal blocks.
const MAX_COMPRESS: usize = 64 << 20;
const MAX_BLOCK_SCAN: usize = 4 << 20;
/// Data starts tried when aligning, and the longest xor period looked for.
const MAX_START: usize = 1024;
const MAX_PERIOD: usize = 64;
/// Bytes compared per alignment.
const WINDOW: usize = 512;
const LONG_WINDOW: usize = 4096;

/// Plain bytes of the same or a similar archive: a whole plain archive, or one known entry.
pub struct Reference<'a> {
    pub plain: &'a [u8],
    /// For a known entry: its path as the index stores it (any separators). Its name components are known plain bytes
    /// of the index.
    pub path: Option<&'a [u8]>,
}

/// How a candidate decryption lines up with the reference.
#[derive(Debug, Clone, Default)]
pub struct Aligned {
    /// Where in the candidate the reference's first byte lines up best.
    pub offset: usize,
    /// The share of compared bytes equal there.
    pub match_fraction: f32,
    /// A repeating xor between the candidate (from `offset`) and the reference: a pattern applied before or after a
    /// stream cipher, or a pad.
    pub xor: Option<Keystream>,
    /// The IV that a CBC decryption run with a zero IV implies: its first block xor the reference's, when only the first
    /// block differs.
    pub iv_guess: Option<Keystream>,
    /// How many leading bytes look structured before the candidate turns random (a chunk boundary, or where a wrong
    /// layout stops working). The candidate's length when it never does.
    pub structured_len: usize,
    /// Any repeating bytewise key over the candidate (xor, add, sub; after a position xor or chain), from its first
    /// byte. `xor` holds the plain-xor case as keystream too.
    pub bytewise: Option<Bytewise>,
    /// The codec the candidate's start decodes under, its output starting like the reference: decisive for the
    /// compression on a right decryption.
    pub codec: Option<&'static str>,
    /// Where a name from the known entry's path lies in the candidate (after undoing `bytewise`).
    pub path_at: Option<usize>,
}

/// The smallest period `p <= MAX_PERIOD` at which `x` repeats (non-zero bytes only, so equal plain bytes do not count),
/// with the per-position majority pattern and the share of positions that repeat.
fn xor_period(x: &[u8]) -> Option<(usize, Zeroizing<Vec<u8>>, f32)> {
    if x.len() < 4 * MAX_PERIOD {
        return None;
    }
    let rate = |p: usize| {
        let hits = (0..x.len() - p)
            .filter(|&i| x[i] != 0 && x[i] == x[i + p])
            .count();
        hits as f32 / (x.len() - p) as f32
    };
    let rates: Vec<f32> = (1..=MAX_PERIOD).map(rate).collect();
    let best = rates.iter().copied().fold(0.0f32, f32::max);
    // Random bytes repeat at 1/256; a real pattern on partly matching plain text stays well above.
    if best < 0.04 {
        return None;
    }
    let period = rates.iter().position(|&r| r >= best * 0.8)? + 1;
    let mut pattern = Zeroizing::new(vec![0u8; period]);
    for (j, slot) in pattern.iter_mut().enumerate() {
        let mut counts = [0u32; 256];
        x.iter()
            .skip(j)
            .step_by(period)
            .for_each(|&b| counts[b as usize] += 1);
        // The pattern byte is the commonest; equal plain bytes (x = pattern there) dominate a residue class.
        *slot = (0..=255u8).max_by_key(|&b| counts[b as usize]).unwrap_or(0);
    }
    Some((period, pattern, rates[period - 1]))
}

fn xor_bytes(a: &[u8], b: &[u8]) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(a.iter().zip(b).map(|(x, y)| x ^ y).collect())
}

fn match_fraction(a: &[u8], b: &[u8]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    a.iter().zip(b).filter(|(x, y)| x == y).count() as f32 / n as f32
}

/// The first offset from which the candidate stays random (entropy of 256-byte windows at least 7.0 bits per byte for
/// the next four windows, or to the end).
fn structured_len(candidate: &[u8]) -> usize {
    const W: usize = 256;
    let windows: Vec<bool> = candidate
        .chunks(W)
        .take(1 << 16)
        .map(|w| w.len() == W && entropy(w) >= 7.0)
        .collect();
    for i in 0..windows.len() {
        let rest = &windows[i..windows.len().min(i + 4)];
        if rest.len() >= 2 && rest.iter().all(|&r| r) {
            return i * W;
        }
    }
    candidate.len()
}

/// Compares a candidate decryption (all of it, header included or not) with the reference plaintext.
pub fn align(candidate: &[u8], reference: &[u8]) -> Aligned {
    align_with(candidate, reference, false)
}

/// [`align`]; `entry` when the reference is one known entry, whose byte statistics are not the archive's.
fn align_with(candidate: &[u8], reference: &[u8], entry: bool) -> Aligned {
    let mut out = Aligned {
        structured_len: structured_len(candidate),
        codec: codec_of(candidate, if entry { &[] } else { reference }),
        ..Aligned::default()
    };
    let head = &reference[..reference.len().min(WINDOW)];
    for offset in 0..=MAX_START.min(candidate.len()) {
        let f = match_fraction(&candidate[offset..], head);
        if f > out.match_fraction {
            out.offset = offset;
            out.match_fraction = f;
        }
    }
    // Under a repeating xor nothing matches directly: line up where the difference repeats best instead.
    let n = WINDOW.min(reference.len());
    if out.match_fraction < 0.3 && candidate.len() >= n {
        let mut best = 0.0f32;
        for offset in 0..=MAX_START.min(candidate.len().saturating_sub(n)) {
            let x = xor_bytes(&candidate[offset..offset + n], &reference[..n]);
            if let Some((_, _, rate)) = xor_period(&x)
                && rate > best
            {
                best = rate;
                out.offset = offset;
            }
        }
    }
    // Exact when the reference holds the same plain bytes: the difference is the pattern.
    let at = out.offset;
    let n = LONG_WINDOW
        .min(reference.len())
        .min(candidate.len().saturating_sub(at));
    let x = xor_bytes(&candidate[at..at + n], &reference[..n]);
    if let Some((_, mut pattern, _)) = xor_period(&x)
        && pattern.iter().any(|&b| b != 0)
    {
        minimal_period(&mut pattern);
        out.xor = Some(Keystream {
            offset: at,
            period: Some(pattern.len()),
            bytes: pattern,
        });
    }
    // By statistics when the reference is only similar (or a single entry): needs no alignment. Of the two keys, keep
    // the one under which the candidate reads most like plain bytes.
    let logp = prior(if entry { &[] } else { reference });
    out.bytewise = solve_bytewise(candidate, &logp);
    if let Some(b) = out
        .bytewise
        .as_ref()
        .filter(|b| b.scheme == "xor" && b.pre == "none")
    {
        let exact = out.xor.as_ref().map_or(f64::NEG_INFINITY, |x| {
            xor_score(candidate, &x.bytes, x.offset, &logp)
        });
        if xor_score(candidate, &b.key, 0, &logp) > exact {
            // Phased from the candidate's first byte: a found statistic has no other anchor.
            out.xor = Some(Keystream {
                offset: 0,
                bytes: b.key.clone(),
                period: Some(b.key.len()),
            });
        }
    }
    // CBC with the wrong IV garbles only the first block.
    for block in [16usize, 8] {
        let (Some(c), Some(r)) = (candidate.get(..block * 5), reference.get(..block * 5)) else {
            continue;
        };
        if match_fraction(&c[..block], &r[..block]) < 0.5
            && match_fraction(&c[block..], &r[block..]) >= 0.6
        {
            out.iv_guess = Some(Keystream {
                offset: 0,
                bytes: xor_bytes(&c[..block], &r[..block]),
                period: None,
            });
            break;
        }
    }
    out
}

/// Bytes decoded from a candidate's start to recognise its codec, and how many of the first must equal the reference's.
const CODEC_PROBE: usize = 64;
const CODEC_AGREE: usize = 12;
/// Bytes decoded from a candidate to look for a known entry's path names in.
const PATH_PROBE: usize = 4 << 20;
/// The most distinct bytes in a probe's output, with no reference start, for it to count as structured.
const CODEC_DISTINCT: usize = 40;

/// The codecs tried on a candidate: those with a stream header first, raw deflate (none) last.
fn codecs() -> [(&'static str, Codec); 5] {
    [
        ("gzip", Codec::Gzip { level: None }),
        ("zstd", Codec::Zstd { level: None }),
        ("lz4Frame", Codec::Lz4Frame),
        ("zlib", Codec::Zlib { level: None }),
        ("deflate", Codec::Deflate { level: None }),
    ]
}

/// Up to `n` bytes `codec` decodes from the candidate's start (an LZ4 frame's first block may be megabytes long).
fn decode_prefix(c: &Codec, candidate: &[u8], n: usize) -> Vec<u8> {
    use std::io::Read;
    let head = &candidate[..candidate.len().min(8 << 20)];
    let Ok(reader) = codec::decoder(c, Box::new(head), 2 * n as u64) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(n.min(1 << 20));
    let _ = reader.take(n as u64).read_to_end(&mut out);
    out
}

/// The codec the candidate's start decodes under, its output starting like the reference (`want`, empty when unknown).
/// Decisive on a right decryption.
fn codec_of(candidate: &[u8], want: &[u8]) -> Option<&'static str> {
    let want = &want[..want.len().min(16)];
    codecs().into_iter().find_map(|(name, c)| {
        let out = decode_prefix(&c, candidate, CODEC_PROBE);
        let agree = out.iter().zip(want).filter(|(a, b)| a == b).count();
        let mut seen = [false; 256];
        out.iter().for_each(|&b| seen[b as usize] = true);
        let structured =
            out.len() == CODEC_PROBE && seen.iter().filter(|&&s| s).count() <= CODEC_DISTINCT;
        // The magic must match exactly: random bits decode as runs of zeros too. A stream header that decodes is
        // evidence enough; raw deflate has none, so needs a matching or structured start.
        let confirmed = if want.len() >= 16 {
            out.get(..4) == want.get(..4) && agree >= CODEC_AGREE
        } else {
            name != "deflate" || structured
        };
        (out.len() >= 16 && confirmed).then_some(name)
    })
}

/// The candidate with a found bytewise key undone.
fn undo_bytewise(candidate: &[u8], b: &Bytewise) -> Vec<u8> {
    let mut prev = 0u8;
    candidate
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let k = b.key[i % b.key.len()];
            let v = match b.scheme {
                "add" => c.wrapping_sub(k),
                _ => c ^ k,
            };
            let p = match b.pre {
                "position-xor" => v ^ i as u8,
                "chain" => v ^ prev,
                _ => v,
            };
            prev = c;
            p
        })
        .collect()
}

/// Aligned blocks of `size` at `start` that repeat within the target's first bytes.
fn repeated_blocks(data: &[u8], size: usize, start: usize) -> usize {
    let data = &data[..data.len().min(MAX_BLOCK_SCAN)];
    let mut seen = HashSet::new();
    data.get(start..)
        .unwrap_or_default()
        .chunks_exact(size)
        .filter(|b| !seen.insert(*b))
        .count()
}

/// Codecs of the declared common space and how close the reference's compressed length is to the target's.
fn compression(reference: &[u8], target_len: usize, deadline: Deadline, found: &mut Found) {
    let reference = &reference[..reference.len().min(MAX_COMPRESS)];
    let mut sizes = vec![("none", reference.len())];
    // Each codec at its common levels; the level nearest the target's length counts.
    let levels = |l: [u32; 3]| l.map(Some);
    let mut tries: Vec<(&'static str, Codec)> = Vec::new();
    for level in levels([1, 6, 9]) {
        tries.push(("zlib", Codec::Zlib { level }));
        tries.push(("deflate", Codec::Deflate { level }));
        tries.push(("gzip", Codec::Gzip { level }));
    }
    for level in levels([1, 3, 9]) {
        tries.push(("zstd", Codec::Zstd { level }));
    }
    tries.push(("lz4Frame", Codec::Lz4Frame));
    for (name, codec) in tries {
        if deadline.passed() {
            break;
        }
        if let Ok(packed) = codec::encode(&codec, reference) {
            sizes.push((name, packed.len()));
        }
    }
    for (name, len) in sizes {
        let distance = ((target_len.max(1) as f64) / (len.max(1) as f64))
            .ln()
            .abs();
        add(
            &mut found.compression,
            name,
            (-4.0 * distance).exp() as f32,
            SOURCE,
        );
    }
    found.notes.push(
        "reference: zlib, raw deflate and gzip differ by a few header bytes; only a decryption's stream header \
         (`align`) tells them apart"
            .into(),
    );
}

impl Reference<'_> {
    /// [`align`], and for a known entry, where one of its path's names lies in the candidate.
    pub fn align(&self, candidate: &[u8]) -> Aligned {
        let mut out = align_with(candidate, self.plain, self.path.is_some());
        let Some(path) = self.path else { return out };
        let decoded;
        let plain = match &out.bytewise {
            Some(b) => {
                decoded = undo_bytewise(candidate, b);
                &decoded[..]
            }
            None => candidate,
        };
        let mut names: Vec<&[u8]> = path
            .split(|&b| b == b'/' || b == b'\\')
            .filter(|n| n.len() >= 4)
            .collect();
        names.sort_by_key(|n| std::cmp::Reverse(n.len()));
        let find = |bytes: &[u8]| {
            names
                .iter()
                .find_map(|n| bytes.windows(n.len()).position(|w| w == *n))
        };
        out.path_at = find(plain);
        // Compressed before encryption: a codec whose output holds one of the path's names is decisive.
        if out.codec.is_none() && out.path_at.is_none() {
            out.codec = codecs()
                .into_iter()
                .find(|(_, c)| find(&decode_prefix(c, plain, PATH_PROBE)).is_some())
                .map(|(name, _)| name);
        }
        out
    }

    /// Ranked hints for the encrypted `target` from the reference plaintext.
    pub fn found(&self, target: &[u8]) -> Found {
        let deadline = Deadline::new();
        let mut found = Found {
            source: SOURCE,
            ..Found::default()
        };
        if self.plain.is_empty() || target.is_empty() {
            return found;
        }
        let sizes = size_candidates(target);
        for &(hint, weight) in &sizes {
            add(&mut found.size_fields, hint, weight * 0.6, SOURCE);
        }
        // The likeliest size field gives the body's length; else the whole file stands in for it.
        let body = sizes
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(target.len(), |(h, _)| {
                target.len() - h.overhead.max(0) as usize
            });
        // A single known entry says nothing of the whole index's compressed length.
        if self.path.is_none() {
            compression(self.plain, body, deadline, &mut found);
        }
        self.ecb(target, &mut found);
        self.pure_xor(target, deadline, &mut found);
        found.finish()
    }

    /// Equal cipher blocks at one alignment: ECB (or a codebook-like layer) with that block size; the alignment is the
    /// header length modulo the block size.
    fn ecb(&self, target: &[u8], found: &mut Found) {
        let mut best: Option<(usize, usize, usize)> = None;
        for size in [16usize, 8] {
            for start in 0..size {
                let n = repeated_blocks(target, size, start);
                if n >= 2 && best.is_none_or(|(b, _, _)| n > b) {
                    best = Some((n, size, start));
                }
            }
            if best.is_some() {
                break;
            }
        }
        if let Some((n, size, start)) = best {
            add(
                &mut found.modes,
                "ecb",
                (0.5 + n as f32 / 50.0).min(0.95),
                SOURCE,
            );
            found.notes.push(format!(
                "reference: {n} repeated {size}-byte cipher blocks; data starts at {start} modulo {size}"
            ));
        } else {
            let plain_repeats = (0..16)
                .map(|s| repeated_blocks(self.plain, 16, s))
                .max()
                .unwrap_or(0);
            if plain_repeats >= 4 {
                found.notes.push(format!(
                    "reference: {plain_repeats} repeated plain blocks but no repeated cipher blocks: not ECB, or compressed first"
                ));
            }
        }
    }

    /// A target that is the reference xored with a short repeating pattern (no cipher), at some data start.
    fn pure_xor(&self, target: &[u8], deadline: Deadline, found: &mut Found) {
        let n = WINDOW.min(self.plain.len());
        if target.len() < n {
            return;
        }
        let mut best: Option<(f32, usize, usize, Zeroizing<Vec<u8>>)> = None;
        for start in 0..=MAX_START.min(target.len().saturating_sub(n)) {
            if start % 64 == 0 && deadline.passed() {
                break;
            }
            let x = xor_bytes(&target[start..start + n], &self.plain[..n]);
            if let Some((period, pattern, rate)) = xor_period(&x)
                && best.as_ref().is_none_or(|b| rate > b.0)
            {
                best = Some((rate, start, period, pattern));
            }
        }
        if let Some((rate, start, period, pattern)) = best {
            add(&mut found.modes, "xor", (rate * 2.0).min(0.9), SOURCE);
            add(&mut found.header_len, start, (rate * 2.0).min(0.9), SOURCE);
            found.keystream = Some(Keystream {
                offset: start,
                bytes: pattern,
                period: Some(period),
            });
            found.notes.push(format!(
                "reference: a {period}-byte repeating xor from offset {start}"
            ));
        }
    }
}
