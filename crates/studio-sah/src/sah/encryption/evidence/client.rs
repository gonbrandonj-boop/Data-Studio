//! Client binary static scan: the game client's exe or dll, read only as bytes. Finds crypto and codec constant tables
//! (in both byte orders, at 8/16/32/64-bit word widths, in one pass), strings that may be KDF labels, high-entropy
//! blobs that may be embedded IVs, salts or keys (offsets only), and integers that look like iteration counts.

use std::collections::HashMap;

use zeroize::Zeroizing;

use super::tables::{self, Kind};
use super::{Deadline, Found, Label, Span, add};

const SOURCE: &str = "client";
/// How many bytes of each rendered table the single pass keys on and how many it then compares.
const KEY: usize = 8;
const SHORT_KEY: usize = 4;
/// A table found within this distance of a client offset makes what sits there likelier.
const NEAR: usize = 64 * 1024;
/// The most candidates of each kind collected before ranking (bounds memory on a hostile file).
const MAX_CANDIDATES: usize = 4096;
const MIN_STRING: usize = 6;
const MAX_STRING: usize = 96;

/// The client binary's bytes.
pub struct ClientScan<'a> {
    pub client: &'a [u8],
}

/// One table rendered at one width and byte order.
struct Pattern {
    table: usize,
    bytes: Vec<u8>,
    /// Where in `bytes` the scan's key window sits (a window with some variety, so zero runs do not all match).
    key_at: usize,
}

struct Index {
    patterns: Vec<Pattern>,
    long: HashMap<u64, Vec<usize>>,
    short: HashMap<u32, Vec<usize>>,
    /// A one-bit-per-hash prefilter over both maps.
    bloom: Vec<u64>,
}

const BLOOM_BITS: u32 = 20;

fn bloom_slot(key: u64) -> usize {
    (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - BLOOM_BITS)) as usize
}

/// Renders `words` at `width` bytes each; `split` writes a u64 as two u32 halves, high first.
fn render(words: &[u64], width: usize, big_endian: bool, split: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(words.len() * width);
    for &w in words {
        if split {
            let (hi, lo) = ((w >> 32) as u32, w as u32);
            let (a, b) = if big_endian { (lo, hi) } else { (hi, lo) };
            for half in [a, b] {
                out.extend_from_slice(&if big_endian {
                    half.to_be_bytes()
                } else {
                    half.to_le_bytes()
                });
            }
        } else if big_endian {
            out.extend_from_slice(&w.to_be_bytes()[8 - width..]);
        } else {
            out.extend_from_slice(&w.to_le_bytes()[..width]);
        }
    }
    out
}

fn index() -> &'static Index {
    static INDEX: std::sync::OnceLock<Index> = std::sync::OnceLock::new();
    INDEX.get_or_init(build_index)
}

fn build_index() -> Index {
    let mut patterns: Vec<Pattern> = Vec::new();
    for (table, t) in tables::all().iter().enumerate() {
        let mut variants = Vec::new();
        for width in [1usize, 2, 4, 8] {
            if width < usize::from(t.width) {
                continue;
            }
            for big_endian in [false, true] {
                variants.push(render(&t.words, width, big_endian, false));
            }
        }
        if t.width == 8 {
            variants.push(render(&t.words, 8, false, true));
            variants.push(render(&t.words, 8, true, true));
        }
        for bytes in variants {
            if patterns
                .iter()
                .any(|p| p.table == table && p.bytes == bytes)
            {
                continue;
            }
            let key_at = (0..bytes.len().saturating_sub(KEY - 1))
                .step_by(KEY)
                .find(|&k| {
                    let w = &bytes[k..k + KEY];
                    w.iter().any(|&b| b != w[0])
                })
                .unwrap_or(0);
            patterns.push(Pattern {
                table,
                bytes,
                key_at,
            });
        }
    }
    let mut long: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut short: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut bloom = vec![0u64; (1usize << BLOOM_BITS) / 64];
    for (i, p) in patterns.iter().enumerate() {
        let key = if p.bytes.len() >= p.key_at + KEY {
            let k = u64::from_le_bytes(
                p.bytes[p.key_at..p.key_at + KEY]
                    .try_into()
                    .unwrap_or_default(),
            );
            long.entry(k).or_default().push(i);
            k
        } else {
            let k = u32::from_le_bytes(p.bytes[..SHORT_KEY].try_into().unwrap_or_default());
            short.entry(k).or_default().push(i);
            u64::from(k) | (1 << 63)
        };
        let slot = bloom_slot(key);
        bloom[slot / 64] |= 1 << (slot % 64);
    }
    Index {
        patterns,
        long,
        short,
        bloom,
    }
}

/// A table found at `offset` of the client, `matched` of its bytes in a row.
struct Hit {
    table: usize,
    offset: usize,
    matched: usize,
    full: usize,
}

fn bloom_has(bloom: &[u64], key: u64) -> bool {
    let slot = bloom_slot(key);
    bloom[slot / 64] & (1 << (slot % 64)) != 0
}

/// One pass over `data` for every rendered table.
fn scan_tables(data: &[u8], deadline: Deadline) -> Vec<Hit> {
    let index = index();
    let mut hits: Vec<Hit> = Vec::new();
    let check = |ids: &[usize], start: usize, hits: &mut Vec<Hit>| {
        for &id in ids {
            let p = &index.patterns[id];
            let Some(start) = start.checked_sub(p.key_at) else {
                continue;
            };
            let matched = p
                .bytes
                .iter()
                .zip(&data[start..])
                .take_while(|(a, b)| a == b)
                .count();
            let table = &tables::all()[p.table];
            let entries = matched * table.words.len() / p.bytes.len().max(1);
            if entries < table.words.len().min(4) || matched < p.bytes.len().min(16) {
                continue;
            }
            if hits.len() < MAX_CANDIDATES
                && !hits.iter().any(|h| h.table == p.table && h.offset == start)
            {
                hits.push(Hit {
                    table: p.table,
                    offset: start,
                    matched,
                    full: p.bytes.len(),
                });
            }
        }
    };
    for (n, at) in (0..data.len()).enumerate() {
        if n % (1 << 22) == 0 && deadline.passed() {
            break;
        }
        if let Some(w) = data.get(at..at + KEY) {
            let k = u64::from_le_bytes(w.try_into().unwrap_or_default());
            if bloom_has(&index.bloom, k)
                && let Some(ids) = index.long.get(&k)
            {
                check(ids, at, &mut hits);
            }
        }
        if let Some(w) = data.get(at..at + SHORT_KEY) {
            let k = u32::from_le_bytes(w.try_into().unwrap_or_default());
            if bloom_has(&index.bloom, u64::from(k) | (1 << 63))
                && let Some(ids) = index.short.get(&k)
            {
                check(ids, at, &mut hits);
            }
        }
    }
    hits
}

/// Left-rotation amounts by which ChaCha's quarter round (16, 12, 8, 7) and Salsa20's (7, 9, 13, 18) differ: all of
/// one set in one stretch of code names the family. 7 is in both.
const CHACHA_ROTATIONS: [u8; 3] = [16, 12, 8];
const SALSA_ROTATIONS: [u8; 3] = [9, 13, 18];
/// Bytes of code one quarter-round loop spans, unrolled.
const ROTATION_WINDOW: usize = 512;

/// The stream cipher family whose quarter-round rotations the client's x86 code carries: `rol`/`ror r32, imm8`
/// (`C1 /0`, `C1 /1`, register form) and SSE `pslld xmm, imm8` (`66 0F 72 /6`), as left rotations.
fn quarter_round_family(
    data: &[u8],
    deadline: Deadline,
) -> Option<(&'static [&'static str], usize)> {
    let mut rotations: Vec<(usize, u8)> = Vec::new();
    for (i, w) in data.windows(4).enumerate() {
        if i % (1 << 22) == 0 && deadline.passed() {
            break;
        }
        let left = match *w {
            [0xC1, modrm, imm, _] if modrm >> 6 == 3 && (modrm >> 3) & 7 == 0 => imm & 31,
            [0xC1, modrm, imm, _] if modrm >> 6 == 3 && (modrm >> 3) & 7 == 1 => {
                (32 - (imm & 31)) & 31
            }
            [0x0F, 0x72, modrm, imm] if i > 0 && data[i - 1] == 0x66 && modrm >> 3 == 0x1E => {
                imm & 31
            }
            _ => continue,
        };
        rotations.push((i, left));
    }
    let has_all = |set: &[u8]| -> Option<usize> {
        rotations.iter().enumerate().find_map(|(k, &(at, _))| {
            let window = rotations[k..]
                .iter()
                .take_while(|r| r.0 < at + ROTATION_WINDOW);
            let seen: Vec<u8> = window.map(|r| r.1).collect();
            set.iter().all(|v| seen.contains(v)).then_some(at)
        })
    };
    match (has_all(&CHACHA_ROTATIONS), has_all(&SALSA_ROTATIONS)) {
        (Some(at), None) => Some((&["chacha20", "xchacha20"], at)),
        (None, Some(at)) => Some((&["salsa20"], at)),
        _ => None,
    }
}

/// A printable string: offset, whether UTF-16LE, its ASCII bytes.
struct Text {
    offset: usize,
    utf16: bool,
    text: Zeroizing<Vec<u8>>,
}

fn printable(b: u8) -> bool {
    (0x20..0x7f).contains(&b)
}

/// ASCII and UTF-16LE runs of at least [`MIN_STRING`] printable characters, NUL- or edge-terminated.
fn strings(data: &[u8], deadline: Deadline) -> Vec<Text> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() && out.len() < MAX_CANDIDATES * 4 {
        if i % (1 << 22) == 0 && deadline.passed() {
            break;
        }
        if !printable(data[i]) {
            i += 1;
            continue;
        }
        // UTF-16LE: char, 0, char, 0 ...
        let wide = data[i..]
            .as_chunks::<2>()
            .0
            .iter()
            .take_while(|c| printable(c[0]) && c[1] == 0)
            .count();
        if wide >= MIN_STRING {
            if wide <= MAX_STRING {
                let text = data[i..i + 2 * wide].iter().step_by(2).copied().collect();
                out.push(Text {
                    offset: i,
                    utf16: true,
                    text: Zeroizing::new(text),
                });
            }
            i += 2 * wide;
            continue;
        }
        let run = data[i..].iter().take_while(|&&b| printable(b)).count();
        if (MIN_STRING..=MAX_STRING).contains(&run) {
            out.push(Text {
                offset: i,
                utf16: false,
                text: Zeroizing::new(data[i..i + run].to_vec()),
            });
        }
        i += run.max(1);
    }
    out
}

/// How much a string looks like a key label, salt or password rather than an API name, path or message: identifier
/// characters with a separator or digits, no spaces, no file extension, no format specifier.
fn label_score(text: &[u8]) -> f32 {
    let ident = text
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b));
    if !ident || text.contains(&b'%') {
        return 0.05;
    }
    let lower: Vec<u8> = text.to_ascii_lowercase();
    let has = |w: &[u8]| lower.windows(w.len()).any(|x| x == w);
    if [
        &b".dll"[..],
        b".exe",
        b".ini",
        b".sah",
        b".saf",
        b".txt",
        b".cfg",
    ]
    .iter()
    .any(|e| lower.ends_with(e))
    {
        return 0.05;
    }
    let mut score = 0.2f32;
    if text.iter().any(|&b| b == b'_' || b == b'-') {
        score += 0.25;
    }
    if text.iter().any(u8::is_ascii_digit) {
        score += 0.15;
    }
    if text.iter().any(u8::is_ascii_lowercase) && text.iter().any(u8::is_ascii_uppercase) {
        score += 0.05;
    }
    let words: [&[u8]; 12] = [
        b"key", b"salt", b"seed", b"secret", b"pass", b"iv", b"nonce", b"hkdf", b"pbkdf", b"info",
        b"crypt", b"aes",
    ];
    if words.iter().any(|w| has(w)) {
        score += 0.2;
    }
    score
}

/// Whether the `len` bytes at `at` follow at least four zero bytes and start 8-aligned: how compilers lay out a
/// constant in `.rdata`.
fn padded_item(data: &[u8], at: usize) -> bool {
    at.is_multiple_of(8)
        && at >= 4
        && data[at - 4..at].iter().all(|&b| b == 0)
        && data
            .get(at..at + 4)
            .is_some_and(|w| w.iter().any(|&b| b != 0))
}

/// Where a PE image's headers end (`SizeOfHeaders`), so their alignment and size fields are not taken for constants;
/// 0 for anything else or a malformed header.
fn headers_end(data: &[u8]) -> usize {
    if !data.starts_with(b"MZ") {
        return 0;
    }
    let Some(pe) = super::read_uint(data, 0x3c, 4, false).map(|v| v as usize) else {
        return 0;
    };
    if data.get(pe..pe.saturating_add(4)) != Some(&b"PE\0\0"[..]) {
        return 0;
    }
    // COFF header (20 bytes) after the signature, then SizeOfHeaders at +60 of the optional header.
    pe.checked_add(24 + 60)
        .and_then(|at| super::read_uint(data, at, 4, false))
        .map_or(0, |v| (v as usize).min(data.len()))
}

/// Whether `at` lies inside one of the sorted `(offset, len)` runs.
fn inside(taken: &[(usize, usize)], at: usize) -> bool {
    let end = taken.partition_point(|&(o, _)| o <= at);
    taken[end.saturating_sub(8)..end]
        .iter()
        .any(|&(o, l)| at < o + l)
}

fn near(hits: &[usize], at: usize) -> bool {
    hits.iter().any(|&h| h.abs_diff(at) <= NEAR)
}

/// 16/24/32-byte windows of high entropy right after zero padding, not inside a table or string found already.
fn blobs(
    data: &[u8],
    taken: &[(usize, usize)],
    hits: &[usize],
    deadline: Deadline,
    found: &mut Found,
) {
    let mut seen = 0;
    for at in (headers_end(data).max(8)..data.len().saturating_sub(16)).step_by(8) {
        if at % (1 << 22) == 0 && deadline.passed() {
            break;
        }
        if !padded_item(data, at) || inside(taken, at) {
            continue;
        }
        // A long zero run before is section or file alignment: code or a header follows, not a constant.
        let boundary = at >= 64 && data[at - 64..at].iter().all(|&b| b == 0);
        for len in [16usize, 24, 32] {
            let Some(w) = data.get(at..at + len) else {
                break;
            };
            let mut distinct = [false; 256];
            w.iter().for_each(|&b| distinct[b as usize] = true);
            let count = distinct.iter().filter(|&&d| d).count();
            if count * 8 < len * 7 || w.windows(2).any(|p| p == [0, 0]) {
                break;
            }
            let weight = 0.3 + if near(hits, at) { 0.35 } else { 0.0 }
                - (len as f32 - 16.0) / 200.0
                - if boundary { 0.25 } else { 0.0 };
            add(&mut found.blobs, Span { offset: at, len }, weight, SOURCE);
            seen += 1;
        }
        if seen > MAX_CANDIDATES {
            break;
        }
    }
}

/// How human-chosen a number looks: round in decimal, a power of two, or a repdigit or run like 7777 / 12345.
fn round_score(v: u32) -> f32 {
    let digits = v.to_string().into_bytes();
    let rep = digits.iter().all(|&d| d == digits[0]);
    let run = digits.windows(2).all(|p| p[1] == p[0] + 1);
    if v.is_multiple_of(1000) || (v.is_power_of_two() && v >= 256) {
        0.6
    } else if v.is_multiple_of(50) || (digits.len() >= 3 && (rep || run)) {
        0.45
    } else {
        0.1
    }
}

/// u32 values in 100..=10^7 right after zero padding: candidate iteration counts (and chunk sizes).
fn integers(
    data: &[u8],
    taken: &[(usize, usize)],
    hits: &[usize],
    deadline: Deadline,
    found: &mut Found,
) {
    for at in (headers_end(data).max(8)..data.len().saturating_sub(8)).step_by(8) {
        if at % (1 << 22) == 0 && deadline.passed() {
            break;
        }
        if inside(taken, at) {
            continue;
        }
        let Some(&[a, b, c, d, e, f, g, h]) = data
            .get(at..at + 8)
            .and_then(|w| <&[u8; 8]>::try_from(w).ok())
        else {
            continue;
        };
        // A little-endian u32 (a little-endian u64 under 2^32 reads the same); big-endian only where little-endian
        // reads out of range, since most values read both ways; or a big-endian u64's low half.
        let mut readings = Vec::with_capacity(1);
        if padded_item(data, at) {
            let le = u32::from_le_bytes([a, b, c, d]);
            readings.push(if (100..=10_000_000).contains(&le) {
                (le, 1.0)
            } else {
                (u32::from_be_bytes([a, b, c, d]), 0.8)
            });
        } else if [a, b, c, d] == [0; 4]
            && [e, f, g, h] != [0; 4]
            && at >= 4
            && data[at - 4..at] == [0; 4]
        {
            readings.push((u32::from_be_bytes([e, f, g, h]), 0.8));
        }
        for (v, form) in readings {
            if !(100..=10_000_000).contains(&v) {
                continue;
            }
            let weight = form * round_score(v) * if near(hits, at) { 1.0 } else { 0.6 };
            add(&mut found.iterations, v, weight, SOURCE);
            if v >= 1000 && (v.is_power_of_two() || v.is_multiple_of(1000)) {
                add(&mut found.chunk_size, v as usize, weight * 0.4, SOURCE);
            }
        }
        if found.iterations.len() > MAX_CANDIDATES {
            break;
        }
    }
}

/// Printable runs of at least four bytes in the target's first bytes (its header).
fn header_texts(target: &[u8]) -> Vec<(usize, &[u8])> {
    let head = &target[..target.len().min(4096)];
    let mut out = Vec::new();
    let mut i = 0;
    while i < head.len() && out.len() < 32 {
        let run = head[i..].iter().take_while(|&&b| printable(b)).count();
        if run >= 4 {
            out.push((i, &head[i..i + run]));
        }
        i += run.max(1);
    }
    out
}

impl ClientScan<'_> {
    /// Ranked hints from the client for `target` (the encrypted archive; only its header is read, to match magic
    /// strings the client also holds).
    pub fn found(&self, target: &[u8]) -> Found {
        let deadline = Deadline::new();
        let data = self.client;
        let mut found = Found {
            source: SOURCE,
            ..Found::default()
        };
        let hits = scan_tables(data, deadline);
        let mut taken: Vec<(usize, usize)> = hits.iter().map(|h| (h.offset, h.matched)).collect();
        let hit_offsets: Vec<usize> = hits.iter().map(|h| h.offset).collect();
        for h in &hits {
            let t = &tables::all()[h.table];
            let weight = t.weight * (0.6 + 0.4 * h.matched as f32 / h.full as f32);
            match t.kind {
                Kind::Cipher(names) => {
                    for (i, name) in names.iter().enumerate() {
                        add(&mut found.ciphers, *name, weight - 0.05 * i as f32, SOURCE);
                    }
                }
                Kind::Shared(names) => {
                    for name in names {
                        add(&mut found.ciphers, *name, weight, SOURCE);
                    }
                }
                Kind::Primitive(name) => add(&mut found.primitives, name, weight, SOURCE),
                Kind::Codec(name) => add(&mut found.compression, name, weight * 0.6, SOURCE),
            }
            if found.notes.len() < 64 {
                found.notes.push(format!(
                    "client: {} at {:#x} ({} bytes)",
                    t.name, h.offset, h.matched
                ));
            }
        }
        if let Some((family, at)) = quarter_round_family(data, deadline) {
            for name in family {
                add(&mut found.ciphers, *name, 0.9, SOURCE);
            }
            found.notes.push(format!(
                "client: {} quarter-round rotations at {at:#x}",
                family.join("/")
            ));
        }
        let texts = strings(data, deadline);
        for s in &texts {
            taken.push((s.offset, s.text.len() * if s.utf16 { 2 } else { 1 }));
            let lower = s.text.to_ascii_lowercase();
            if lower.windows(8).any(|w| w == b"salted__") {
                add(&mut found.primitives, "EVP_BytesToKey", 0.6, SOURCE);
            }
            for (needle, name) in [
                (&b"pbkdf2"[..], "PBKDF2"),
                (b"hkdf", "HKDF"),
                (b"scrypt", "scrypt"),
                (b"argon2", "Argon2"),
            ] {
                if lower.windows(needle.len()).any(|w| w == needle) {
                    add(&mut found.primitives, name, 0.5, SOURCE);
                }
            }
            let score = label_score(&s.text)
                + if near(&hit_offsets, s.offset) {
                    0.1
                } else {
                    0.0
                };
            if score > 0.3 {
                let label = Label {
                    offset: s.offset,
                    utf16: s.utf16,
                    text: s.text.clone(),
                };
                found.labels.push(super::Ranked {
                    value: label,
                    weight: score.min(1.0),
                    source: SOURCE,
                });
            }
        }
        // Magic strings the client and the target's header share.
        for (at, text) in header_texts(target) {
            if texts
                .iter()
                .any(|s| s.text.windows(text.len()).any(|w| w == text))
            {
                add(
                    &mut found.fixed_fields,
                    Span {
                        offset: at,
                        len: text.len(),
                    },
                    0.7,
                    SOURCE,
                );
                found.notes.push(format!(
                    "client: the target's header text at {at:#x} ({} bytes) is in the client",
                    text.len()
                ));
            }
        }
        taken.sort_unstable();
        blobs(data, &taken, &hit_offsets, deadline, &mut found);
        integers(data, &taken, &hit_offsets, deadline, &mut found);
        if deadline.passed() {
            found
                .notes
                .push("client: scan stopped at its time limit".into());
        }
        found.finish()
    }
}
