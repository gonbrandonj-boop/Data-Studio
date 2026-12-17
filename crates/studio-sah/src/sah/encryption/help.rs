//! Help for a file no recipe opens: what its bytes say about how it was made ([`hints`]), and, given the same index
//! in plain form (an old client's data.sah, or one the server owner gave), what a stream cipher or xor did to it
//! ([`compare`]): the keystream, whether it repeats, and how much of the file it opens.
//!
//! Nothing here reads keys, and nothing it reports quotes more than a few bytes of either file.

use zeroize::Zeroizing;

const BLOCK: usize = 16;
/// The longest repeating xor pattern looked for.
const MAX_PERIOD: usize = 4096;
/// Bytes per window when finding where the random bytes start and end.
const WINDOW: usize = 64;

/// What a file's bytes say.
#[derive(Debug, Clone, PartialEq)]
pub struct Hints {
    pub len: usize,
    /// Bits per byte over the whole file (8 is random, as AES output is).
    pub entropy: f64,
    pub whole_blocks: bool,
    /// Where the random bytes seem to start and end: a header and trailer of plainer bytes.
    pub random_from: usize,
    pub random_to: usize,
    /// Known markers and where they are.
    pub markers: Vec<(usize, &'static str)>,
    /// 16-byte blocks that repeat (ECB repeats on repeated plain blocks; CBC and the stream modes do not).
    pub repeated_blocks: usize,
    pub words: Vec<String>,
}

const MARKERS: &[(&[u8], &str)] = &[
    (b"SAH", "a plain SAH index"),
    (b"Salted__", "OpenSSL's salted format (its salt after)"),
    (&[0x78, 0x9C], "zlib"),
    (&[0x78, 0xDA], "zlib"),
    (&[0x28, 0xB5, 0x2F, 0xFD], "zstd"),
    (&[0x04, 0x22, 0x4D, 0x18], "an LZ4 frame"),
    (&[0x1F, 0x8B], "gzip"),
    (b"PK\x03\x04", "zip"),
];

/// Bits per byte of `bytes`.
pub fn entropy(bytes: &[u8]) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    let mut counts = [0usize; 256];
    for &b in bytes {
        counts[b as usize] += 1;
    }
    let n = bytes.len() as f64;
    counts
        .iter()
        .filter(|&&c| c > 0)
        .map(|&c| {
            let p = c as f64 / n;
            -p * p.log2()
        })
        .sum()
}

/// Whether a window looks random: many distinct bytes (64 random bytes have about 56).
fn random_window(w: &[u8]) -> bool {
    let mut seen = [false; 256];
    w.iter().for_each(|&b| seen[b as usize] = true);
    seen.iter().filter(|&&s| s).count() >= w.len() * 3 / 4
}

pub fn hints(file: &[u8]) -> Hints {
    let len = file.len();
    let windows: Vec<bool> = file.chunks(WINDOW).map(random_window).collect();
    let first = windows.iter().position(|&r| r).unwrap_or(windows.len());
    let last = windows.iter().rposition(|&r| r).map_or(first, |i| i + 1);
    let (random_from, random_to) = ((first * WINDOW).min(len), (last * WINDOW).min(len));
    let markers: Vec<(usize, &'static str)> = MARKERS
        .iter()
        .filter_map(|(m, what)| {
            // A marker counts at the start, or within a header (the first 512 bytes).
            let head = &file[..len.min(512)];
            head.windows(m.len())
                .position(|w| w == *m)
                .filter(|&at| m.len() >= 3 || at == 0)
                .map(|at| (at, *what))
        })
        .collect();
    // Repeated plain blocks may encrypt to a part that reads less random, so to the end; filler of one byte is not counted.
    let mut blocks: Vec<&[u8; BLOCK]> = file[random_from..]
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .filter(|b| b.iter().any(|&x| x != b[0]))
        .collect();
    let total = blocks.len();
    blocks.sort_unstable();
    blocks.dedup();
    let repeated_blocks = total - blocks.len();
    let mut h = Hints {
        len,
        entropy: entropy(file),
        whole_blocks: len.is_multiple_of(BLOCK),
        random_from,
        random_to,
        markers,
        repeated_blocks,
        words: Vec::new(),
    };
    h.words = words(&h);
    h
}

fn words(h: &Hints) -> Vec<String> {
    let mut w = Vec::new();
    w.push(format!("{} bytes, {:.2} bits a byte", h.len, h.entropy));
    if h.entropy < 7.0 && h.len > 4096 {
        w.push("not random enough for AES output over the whole file: maybe only part is encrypted, or it is xored or compressed".into());
    }
    if h.random_from > 0 {
        w.push(format!(
            "plainer bytes before {}: maybe a header of that size",
            h.random_from
        ));
    }
    if h.random_to < h.len {
        w.push(format!(
            "plainer bytes after {}: maybe a trailer of {} bytes",
            h.random_to,
            h.len - h.random_to
        ));
    }
    let data = h.random_to - h.random_from;
    w.push(if data.is_multiple_of(BLOCK) {
        "its random part is whole 16-byte blocks: any mode".into()
    } else {
        format!("its random part is not whole blocks ({} over): a stream mode (CTR, CFB, OFB, GCM), or a header or tag not yet found", data % BLOCK)
    });
    if h.repeated_blocks > 0 {
        w.push(format!(
            "{} repeated 16-byte blocks: ECB",
            h.repeated_blocks
        ));
    }
    for (at, what) in &h.markers {
        w.push(format!("{what} at byte {at}"));
    }
    w
}

/// The most bytes of a plain form compared, and of each offset's keystream scored when looking for the header's size.
const MAX_COMPARE: usize = 1 << 20;
const SCORED: usize = 64 << 10;
/// The most header sizes tried.
const MAX_OFFSET: usize = 512;

/// What comparing a file with its plain form showed.
#[derive(Clone, PartialEq, Eq)]
pub struct Compared {
    /// Where the plain index starts in the file (its header's size) under the xor found.
    pub offset: usize,
    /// The repeating xor's length when the keystream repeats; none when it does not (a stream cipher's).
    pub period: Option<usize>,
    /// How many bytes of the file the keystream opens (all its plain bytes when it repeats).
    pub opened: usize,
    /// The keystream for the bytes the plain form covers.
    pub keystream: Zeroizing<Vec<u8>>,
    pub words: Vec<String>,
}

/// The keystream that turns `plain` (the index in plain form) into `file` at the offset where it fits best, and
/// whether it repeats; none when no offset gives a keystream that repeats or the index's own bytes.
pub fn compare(file: &[u8], plain: &[u8]) -> Option<Compared> {
    // Its first MAX_COMPARE bytes are enough to tell a pattern or a keystream.
    let plain = &plain[..plain.len().min(MAX_COMPARE)];
    let n = plain.len().min(file.len());
    if n < BLOCK {
        return None;
    }
    let ks_at = |offset: usize, span: usize| -> Zeroizing<Vec<u8>> {
        Zeroizing::new(
            file[offset..offset + span]
                .iter()
                .zip(plain)
                .map(|(a, b)| a ^ b)
                .collect(),
        )
    };
    // A header's size: where the xor of the first bytes repeats soonest, scored on their first SCORED bytes.
    let mut best: Option<(usize, Option<usize>)> = None;
    for offset in 0..=(file.len() - n).min(MAX_OFFSET) {
        let span = (file.len() - offset).min(plain.len());
        let period = period(&ks_at(offset, span.min(SCORED)));
        let better = match (best, period) {
            (None, _) => true,
            (Some((_, q)), Some(p)) => q.is_none_or(|q| p < q),
            (Some(_), None) => false,
        };
        if better {
            best = Some((offset, period));
        }
        if period.is_some_and(|p| p <= 64) {
            break;
        }
    }
    // Then over all it compares, once.
    let (offset, _) = best?;
    let span = (file.len() - offset).min(plain.len());
    let keystream = ks_at(offset, span);
    let period = period(&keystream);
    let opened = match period {
        Some(_) => file.len() - offset,
        None => span,
    };
    let mut c = Compared {
        offset,
        period,
        opened,
        keystream,
        words: Vec::new(),
    };
    c.words = match c.period {
        Some(p) => vec![
            format!(
                "a {p}-byte xor pattern after a {}-byte header opens the whole file",
                c.offset
            ),
            "a recipe: a header of that size, then an xor layer with the pattern".into(),
        ],
        None => vec![
            format!(
                "a keystream that does not repeat after a {}-byte header: a stream cipher (CTR, OFB, CFB, GCM)",
                c.offset
            ),
            format!(
                "it opens the first {} bytes of any file made with the same key and IV",
                c.keystream.len()
            ),
            "a recipe needs the key: compare a second file made with the same key to tell its mode"
                .into(),
        ],
    };
    Some(c)
}

/// The shortest period of `ks`, up to [`MAX_PERIOD`] and at most half its length: its length less its longest border
/// (a prefix that is also a suffix), by the failure function, in one pass.
fn period(ks: &[u8]) -> Option<usize> {
    let mut border = vec![0usize; ks.len()];
    for i in 1..ks.len() {
        let mut k = border[i - 1];
        while k > 0 && ks[i] != ks[k] {
            k = border[k - 1];
        }
        if ks[i] == ks[k] {
            k += 1;
        }
        border[i] = k;
    }
    let p = ks.len() - border.last().copied().unwrap_or(0);
    ((1..=MAX_PERIOD).contains(&p) && p <= ks.len() / 2).then_some(p)
}

/// Never the keystream's bytes: its length only.
impl std::fmt::Debug for Compared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Compared")
            .field("offset", &self.offset)
            .field("period", &self.period)
            .field("opened", &self.opened)
            .field(
                "keystream",
                &format_args!("[{} bytes]", self.keystream.len()),
            )
            .field("words", &self.words)
            .finish()
    }
}

/// The plain bytes `keystream` opens in `other` (another file made with the same keystream), as far as it reaches.
#[cfg(test)]
pub fn open_with(
    other: &[u8],
    offset: usize,
    keystream: &[u8],
    period: Option<usize>,
) -> Zeroizing<Vec<u8>> {
    let body = other.get(offset..).unwrap_or_default();
    Zeroizing::new(match period {
        Some(p) if p > 0 && p <= keystream.len() => body
            .iter()
            .zip(keystream[..p].iter().cycle())
            .map(|(a, b)| a ^ b)
            .collect(),
        _ => body.iter().zip(keystream).map(|(a, b)| a ^ b).collect(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn noise(n: usize, seed: u64) -> Vec<u8> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (s >> 56) as u8
            })
            .collect()
    }

    fn index() -> Vec<u8> {
        let mut p = b"SAH".to_vec();
        p.extend([0u8; 48]);
        p.extend((0..2000u32).flat_map(|i| format!("file{i}.dds\0").into_bytes()));
        p
    }

    #[test]
    fn an_xored_file_gives_its_pattern_and_header() {
        let plain = index();
        let pattern = noise(13, 1);
        let mut file = vec![0xEE; 24];
        file.extend(plain.iter().zip(pattern.iter().cycle()).map(|(a, b)| a ^ b));
        let c = compare(&file, &plain).unwrap();
        assert_eq!((c.offset, c.period), (24, Some(13)));
        assert_eq!(
            open_with(&file, c.offset, &c.keystream, c.period)[..],
            plain[..]
        );
    }

    #[test]
    fn a_stream_cipher_gives_a_keystream_that_opens_its_twin() {
        let plain = index();
        let ks = noise(plain.len() + 100, 2);
        let file: Vec<u8> = plain.iter().zip(&ks).map(|(a, b)| a ^ b).collect();
        let c = compare(&file, &plain).unwrap();
        assert_eq!((c.offset, c.period), (0, None));
        // Another index under the same keystream opens as far as the keystream reaches.
        let other_plain: Vec<u8> = plain.iter().rev().copied().collect();
        let other: Vec<u8> = other_plain.iter().zip(&ks).map(|(a, b)| a ^ b).collect();
        assert_eq!(
            open_with(&other, 0, &c.keystream, None)[..],
            other_plain[..]
        );
    }

    #[test]
    fn hints_find_a_header_ecb_and_markers() {
        let mut file = b"Salted__".to_vec();
        file.extend([0u8; 120]);
        let block = noise(16, 3);
        file.extend(noise(4096, 4));
        file.extend(block.iter().chain(&block).chain(&block));
        let h = hints(&file);
        assert_eq!(h.random_from, 128);
        assert!(
            h.markers
                .iter()
                .any(|m| m.0 == 0 && m.1.starts_with("OpenSSL"))
        );
        assert_eq!(h.repeated_blocks, 2);
        assert!(h.words.iter().any(|w| w.contains("ECB")));
        assert!(hints(&[]).len == 0);
        assert!(compare(&[1, 2], &[1]).is_none());
    }
}
