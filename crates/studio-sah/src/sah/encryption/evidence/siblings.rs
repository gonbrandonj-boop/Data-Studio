//! Sibling files: other encrypted archives from the same client (other parts, older versions), all under the same
//! recipe. Bytes every file shares at the same offset are fixed fields (magic, version, the header); a span that
//! differs in every file inside them is a per-file salt or nonce; a header field whose value tracks each file's length
//! is a size field (its overhead says what it counts); the same per-file bytes in two files is a reused nonce; and how
//! the overhead grows with the size gives the chunk size.

use zeroize::Zeroizing;

use super::{Deadline, Found, Keystream, SizeHint, Span, add, read_uint, size_candidates};

const SOURCE: &str = "siblings";
/// How far into the files fixed and per-file fields are looked for.
const MAX_HEADER_SCAN: usize = 8192;
/// The most files compared (the target and its siblings together).
const MAX_FILES: usize = 64;
/// The shortest run of shared bytes counted as a fixed field, with two files and with more.
const MIN_FIXED_TWO: usize = 4;
const MIN_FIXED_MANY: usize = 2;
/// Nonce lengths tried where a per-file span's length is unknown, likeliest first.
const NONCE_LENS: [usize; 4] = [16, 12, 8, 24];
/// Chunk sizes tried when solving the size overheads.
const CHUNK_SIZES: [usize; 9] = [
    1000,
    4096,
    5000,
    16384,
    40000,
    65536,
    100_000,
    262_144,
    1 << 20,
];

/// The other encrypted archives and, where known, their plaintext.
pub struct Siblings<'a> {
    pub others: &'a [&'a [u8]],
    /// The plaintext of `others[i]` (the bytes the cipher saw), when the owner has it.
    pub plains: &'a [Option<&'a [u8]>],
}

/// A recipe proposed for one sibling and whether it opened that sibling.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal<R> {
    pub index: usize,
    pub recipe: R,
    pub opened: bool,
}

/// Once the search finds `recipe` for one sibling, proposes it for every other: `opens` tries it on sibling `i` (the
/// caller verifies, with the key). Every sibling gets a proposal; `opened` says whether it held.
pub fn propose_for_siblings<R: Clone>(
    recipe: &R,
    siblings: &[&[u8]],
    mut opens: impl FnMut(&R, usize, &[u8]) -> bool,
) -> Vec<Proposal<R>> {
    siblings
        .iter()
        .enumerate()
        .map(|(index, file)| Proposal {
            index,
            recipe: recipe.clone(),
            opened: opens(recipe, index, file),
        })
        .collect()
}

/// Size fields at the same place in every file whose overhead (file length minus value) stays within `spread`.
fn shared_size_fields(files: &[&[u8]], found: &mut Found) -> Vec<(SizeHint, Vec<i64>)> {
    let mut out = Vec::new();
    let lens_vary = files.iter().any(|f| f.len() != files[0].len());
    for (hint, _) in size_candidates(files[0]) {
        let mut overheads = Vec::with_capacity(files.len());
        for f in files {
            let Some(v) = read_uint(f, hint.offset, usize::from(hint.width), hint.big_endian)
            else {
                break;
            };
            if v == 0 || v > f.len() as u64 {
                break;
            }
            overheads.push(f.len() as i64 - v as i64);
        }
        if overheads.len() != files.len() {
            continue;
        }
        let spread = overheads.iter().max().unwrap_or(&0) - overheads.iter().min().unwrap_or(&0);
        // Padding and per-chunk tags let the overhead grow a little with the size.
        let longest = files.iter().map(|f| f.len()).max().unwrap_or(0) as i64;
        if spread > 64 + longest / 64 {
            continue;
        }
        let mut weight = if spread == 0 {
            0.9
        } else {
            0.75 - spread.min(64) as f32 / 256.0
        };
        if !lens_vary {
            weight *= 0.5;
        }
        weight += if hint.width == 8 { 0.02 } else { 0.0 };
        add(&mut found.size_fields, hint, weight, SOURCE);
        out.push((hint, overheads));
    }
    out
}

/// For each prefix byte, whether every file holds the same value there.
fn fixed_mask(files: &[&[u8]]) -> Vec<bool> {
    let n = files
        .iter()
        .map(|f| f.len())
        .min()
        .unwrap_or(0)
        .min(MAX_HEADER_SCAN);
    (0..n)
        .map(|i| files.iter().all(|f| f[i] == files[0][i]))
        .collect()
}

/// Runs of equal values in `mask`: (start, len, value).
fn runs(mask: &[bool]) -> Vec<(usize, usize, bool)> {
    let mut out: Vec<(usize, usize, bool)> = Vec::new();
    for (i, &m) in mask.iter().enumerate() {
        match out.last_mut() {
            Some(r) if r.2 == m => r.1 += 1,
            _ => out.push((i, 1, m)),
        }
    }
    out
}

/// Bytes a chunk's size may count beyond its plain bytes: none, or a tag (and nonce) inside it.
const CHUNK_INNER: [i64; 6] = [0, 8, 12, 16, 24, 28];

/// Chunk size and per-chunk overhead that explain every file's overhead as `base + per * ceil(value / plain)`, where
/// `plain` is the chunk size less what it counts beyond plain bytes. Every fit is kept, its weight shared with the rest.
fn solve_chunks(files: &[&[u8]], hint: SizeHint, overheads: &[i64], found: &mut Found) {
    let values: Vec<i64> = files
        .iter()
        .zip(overheads)
        .map(|(f, o)| f.len() as i64 - o)
        .collect();
    let mut fits: Vec<(usize, i64, i64)> = Vec::new();
    for size in CHUNK_SIZES {
        for inner in CHUNK_INNER {
            let plain = size as i64 - inner;
            let counts: Vec<i64> = values.iter().map(|&v| (v + plain - 1) / plain).collect();
            let (lo, hi) = (
                counts.iter().min().copied().unwrap_or(0),
                counts.iter().max().copied().unwrap_or(0),
            );
            if lo == hi {
                continue;
            }
            if let Some(per) = (1..=64i64).find(|&per| {
                let base = overheads[0] - per * counts[0];
                overheads
                    .iter()
                    .zip(&counts)
                    .all(|(o, c)| o - per * c == base)
            }) && !fits.iter().any(|f| f.0 == size)
            {
                fits.push((size, inner, per));
            }
        }
    }
    for &(size, inner, per) in &fits {
        add(&mut found.chunk_size, size, 0.6 / fits.len() as f32, SOURCE);
        found.notes.push(format!(
            "siblings: size field at {} fits chunks of {size} ({inner} of them not plain) with {per} bytes each \
             ({} sizes fit)",
            hint.offset,
            fits.len()
        ));
    }
}

impl Siblings<'_> {
    /// Ranked hints for `target` from its siblings.
    pub fn found(&self, target: &[u8]) -> Found {
        let deadline = Deadline::new();
        let mut found = Found {
            source: SOURCE,
            ..Found::default()
        };
        let mut files: Vec<&[u8]> = vec![target];
        // `index[i]` is the sibling `files[i]` came from (empty siblings are left out).
        let mut index = vec![usize::MAX];
        for (i, f) in self
            .others
            .iter()
            .enumerate()
            .filter(|(_, f)| !f.is_empty())
            .take(MAX_FILES - 1)
        {
            files.push(f);
            index.push(i);
        }
        if files.len() < 2 || target.is_empty() {
            return found;
        }
        let sizes = shared_size_fields(&files, &mut found);
        let mut mask = fixed_mask(&files);
        // A size field's bytes are header bytes even where they differ.
        let best_size = found
            .size_fields
            .iter()
            .max_by(|a, b| a.weight.total_cmp(&b.weight))
            .map(|r| r.value);
        if let Some(h) = best_size {
            let end = (h.offset + usize::from(h.width)).min(mask.len());
            mask.get_mut(h.offset..end)
                .into_iter()
                .flatten()
                .for_each(|m| *m = true);
        }
        let min_fixed = if files.len() == 2 {
            MIN_FIXED_TWO
        } else {
            MIN_FIXED_MANY
        };
        let all = runs(&mask);
        let fixed: Vec<(usize, usize)> = all
            .iter()
            .filter(|r| r.2 && r.1 >= min_fixed)
            .map(|r| (r.0, r.1))
            .collect();
        for &(offset, len) in &fixed {
            add(
                &mut found.fixed_fields,
                Span { offset, len },
                0.6 + (len.min(64) as f32) / 160.0,
                SOURCE,
            );
        }
        // Per-file spans bounded by fixed bytes on both sides: salts or nonces of exactly that length.
        for w in fixed.windows(2) {
            let (start, end) = (w[0].0 + w[0].1, w[1].0);
            let len = end - start;
            if (4..=64).contains(&len) {
                let span = Span { offset: start, len };
                add(&mut found.salt_offsets, span, 0.7, SOURCE);
                add(&mut found.nonce_offsets, span, 0.55, SOURCE);
            }
        }
        // The header ends where the last fixed run gives way to per-file bytes for good.
        if let Some(&(offset, len)) = fixed.last() {
            let header = offset + len;
            let weight = if header < mask.len() { 0.8 } else { 0.4 };
            add(&mut found.header_len, header, weight, SOURCE);
            for &(o, l) in fixed.iter().rev().skip(1).take(3) {
                add(&mut found.header_len, o + l, 0.3, SOURCE);
            }
            for (i, nlen) in NONCE_LENS.into_iter().enumerate() {
                add(
                    &mut found.nonce_offsets,
                    Span {
                        offset: header,
                        len: nlen,
                    },
                    0.5 - 0.05 * i as f32,
                    SOURCE,
                );
                if let Some((h, _)) = sizes.first()
                    && let Some(v) = read_uint(target, h.offset, usize::from(h.width), h.big_endian)
                {
                    let at = header.saturating_add(v as usize);
                    if at + nlen <= target.len() {
                        add(
                            &mut found.nonce_offsets,
                            Span {
                                offset: at,
                                len: nlen,
                            },
                            0.4 - 0.05 * i as f32,
                            SOURCE,
                        );
                    }
                }
            }
        }
        for (hint, overheads) in &sizes {
            let spread =
                overheads.iter().max().unwrap_or(&0) - overheads.iter().min().unwrap_or(&0);
            if spread > 0 && spread < 16 {
                add(&mut found.modes, "padded block", 0.5, SOURCE);
            }
            if deadline.passed() {
                break;
            }
            // Within padding's reach the overheads say nothing of chunks.
            if spread < 16 {
                continue;
            }
            solve_chunks(&files, *hint, overheads, &mut found);
        }
        self.reuse(&files, &index, &mask, &mut found);
        found.finish()
    }

    /// Equal per-file bytes (at least 8 in a row, not fixed in all files) at the same offset in the target and one
    /// sibling: a reused nonce. With that sibling's plaintext, the cipher text xor plain text is keystream for both.
    fn reuse(&self, files: &[&[u8]], index: &[usize], mask: &[bool], found: &mut Found) {
        let target = files[0];
        for (i, other) in files.iter().enumerate().skip(1) {
            let n = target.len().min(other.len()).min(MAX_HEADER_SCAN);
            let mut run = 0;
            let mut hit = None;
            for at in 0..n {
                let shared = mask.get(at).copied().unwrap_or(false);
                if !shared && target[at] == other[at] {
                    run += 1;
                    if run == 8 {
                        hit = Some(at + 1 - run);
                        break;
                    }
                } else {
                    run = 0;
                }
            }
            let Some(start) = hit else { continue };
            let len = (start..n).take_while(|&a| target[a] == other[a]).count();
            add(
                &mut found.nonce_offsets,
                Span {
                    offset: start,
                    len: len.min(32),
                },
                0.8,
                SOURCE,
            );
            found.notes.push(format!(
                "siblings: sibling {} shares {len} per-file bytes at {start} with the target: a reused nonce",
                index[i]
            ));
            let body = start + len;
            if let Some(Some(plain)) = self.plains.get(index[i])
                && found.keystream.is_none()
                && body < other.len()
            {
                let n = (other.len() - body)
                    .min(plain.len())
                    .min(target.len().saturating_sub(body));
                let ks: Zeroizing<Vec<u8>> = Zeroizing::new(
                    other[body..body + n]
                        .iter()
                        .zip(&plain[..n])
                        .map(|(c, p)| c ^ p)
                        .collect(),
                );
                found.keystream = Some(Keystream {
                    offset: body,
                    bytes: ks,
                    period: None,
                });
            }
        }
    }
}
