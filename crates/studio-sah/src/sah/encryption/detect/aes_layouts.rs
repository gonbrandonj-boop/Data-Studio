//! The AES layout search's second half: a hit grown into whole layouts and recipes, their lengths, tags and chunks.

use super::*;

/// The layouts a hit may belong to: where the data starts, its IV, its chunks. In one piece first, then chunks of each
/// size smaller than the data (one of the sizes at least as large stands for the rest, all alike for this file).
fn layouts(hit: Hit, len: usize) -> Vec<(usize, Iv, Option<Chunk>)> {
    let Hit {
        mode,
        d,
        iv,
        first,
        nonce_len,
    } = hit;
    // EAX and a nonce of its own length: data in one piece.
    if mode == Mode::Eax || nonce_len.is_some() {
        return vec![(d, iv, None)];
    }
    let gcm = mode == Mode::Gcm;
    let n = iv_len(mode, None);
    let data = len - d;
    let mut sizes: Vec<usize> = CHUNK_BITS
        .flat_map(|k| {
            let s = 1usize << k;
            // GCM's chunk size may count its tag, and a stored nonce too.
            if gcm {
                vec![s, s - TAG, s - TAG - NONCE]
            } else {
                vec![s]
            }
        })
        .collect();
    sizes.sort_unstable();
    let whole = sizes.iter().position(|&s| s >= data).unwrap_or(sizes.len());
    // The sizes the file tells apart; for a stepped IV (no one-piece layout) also the first that holds it whole.
    let told = &sizes[..whole];
    let with_whole = &sizes[..(whole + 1).min(sizes.len())];
    let tags: &[Tags] = if gcm {
        &[Tags::AfterChunk, Tags::End]
    } else {
        &[Tags::AfterChunk]
    };
    let chunk = |size, nonce, first, tags| {
        Some(Chunk {
            first,
            tags,
            ..Chunk::new(size, nonce)
        })
    };
    let mut out = Vec::new();
    match first {
        Some(step) => {
            for &s in with_whole {
                for &t in tags {
                    out.push((d, iv, chunk(s, step, 1, t)));
                }
            }
        }
        None => {
            out.push((d, iv, None));
            if mode == Mode::Ecb {
                return out;
            }
            for &s in told {
                for step in [Step::XorBe, Step::XorLe, Step::AddBe] {
                    for &t in tags {
                        out.push((d, iv, chunk(s, step, 0, t)));
                    }
                }
            }
            let before = |k: usize| {
                d.checked_sub(k).is_some_and(|at| {
                    iv == Iv::At {
                        pos: Pos::start(at),
                    }
                })
            };
            // Chunks that store their own IV: one chunk too, as what GCM's tag covers (the header before it) differs.
            if before(n) {
                for &s in with_whole {
                    for &t in tags {
                        out.push((d - n, Iv::Zero, chunk(s, Step::Stored, 0, t)));
                    }
                }
            }
            if gcm && before(n + TAG) {
                for &s in with_whole {
                    out.push((
                        d - n - TAG,
                        Iv::Zero,
                        chunk(s, Step::Stored, 0, Tags::AfterNonce),
                    ));
                }
            }
        }
    }
    out
}

/// The data from `start` decrypted as `chunk` lays it out, with no check: as far as the file goes.
fn lenient(
    file: &[u8],
    cipher: &Cipher,
    mode: Mode,
    n: usize,
    start: usize,
    base: [u8; BLOCK],
    chunk: Option<Chunk>,
) -> Option<Zeroizing<Vec<u8>>> {
    let gcm = mode.aead();
    let run = |iv: [u8; BLOCK], part: &[u8]| {
        if gcm {
            cipher::aead_crypt(cipher, mode, &iv[..n], part)
        } else {
            let whole = if matches!(mode, Mode::Ecb | Mode::Cbc) {
                part.len() / BLOCK * BLOCK
            } else {
                part.len()
            };
            cipher::run(cipher, mode, iv, &part[..whole], false)
        }
    };
    let mut rest = file.get(start..)?;
    let mut out = Zeroizing::new(Vec::with_capacity(rest.len()));
    let Some(c) = chunk else {
        out.extend(run(base, rest));
        return Some(out);
    };
    let mut k = c.first;
    while !rest.is_empty() {
        let iv = if c.nonce == Step::Stored {
            let (iv, r) = rest.split_at_checked(n)?;
            rest = if c.tags == Tags::AfterNonce {
                r.get(TAG..)?
            } else {
                r
            };
            cipher::block_of(iv)
        } else {
            frame::step(base, n, c.nonce, k)
        };
        let (part, r) = rest.split_at(c.size.min(rest.len()));
        out.extend(run(iv, part));
        rest = if gcm && c.tags == Tags::AfterChunk {
            r.get(TAG.min(r.len())..)?
        } else {
            r
        };
        k += 1;
    }
    Some(out)
}

/// The recipes a hit gives under `kdf`: each layout's index length gives its padding, trailer, size field and tags.
pub(super) fn expand(
    file: &[u8],
    cipher: &Cipher,
    kdf: &Kdf,
    ivs: &KeyIvs,
    hit: Hit,
) -> Vec<Recipe> {
    let len = file.len();
    let mode = hit.mode;
    let gcm = mode.aead();
    let n = iv_len(mode, hit.nonce_len);
    let Some(base) = source(file, hit.iv, n.max(1), ivs).or(Some([0; BLOCK])) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (start, iv, chunk) in layouts(hit, len) {
        // The salt lies in the header.
        if let Some(s) = kdf.salt()
            && (s.pos.from_end || s.pos.at + s.len > start)
        {
            continue;
        }
        let Some(plain) = lenient(file, cipher, mode, n, start, base, chunk) else {
            continue;
        };
        let stored = chunk.is_some_and(|c| c.nonce == Step::Stored);
        let per_chunk = if stored { n } else { 0 } + if gcm && chunk.is_some() { TAG } else { 0 };
        let (found, index) = lengths(&plain, mode, len - start, chunk.is_none() && !gcm, iv);
        for (p, p2, padded) in found {
            let chunks = chunk.map_or(0, |c| p2.div_ceil(c.size).max(1));
            let Some(end) = start
                .checked_add(p2 + chunks * per_chunk)
                .filter(|&e| e <= len)
            else {
                continue;
            };
            let trailer = len - end;
            if trailer > MAX_TRAILER {
                continue;
            }
            if let Iv::At {
                pos: Pos { at, from_end: true },
            } = iv
                && at > trailer
            {
                continue;
            }
            let mut r = Recipe {
                mode,
                kdf: kdf.clone(),
                header: start,
                trailer,
                iv,
                tag: None,
                aad_header: false,
                aad_zero_size: false,
                padded,
                fresh_salt: false,
                chunk,
                size: None,
                nonce_len: hit.nonce_len,
                text: None,
                mac: None,
                ..Recipe::default()
            };
            // A size field holds the plain length: this reading's, its blocks', or the index's alone.
            r.size = [Some(p), Some(p2), index]
                .into_iter()
                .flatten()
                .find_map(|n| size_field(&r, file, n));
            if gcm {
                let checked = gcm_variants(file, cipher, base, r, p2);
                let proven = chunk.is_none() && !checked.is_empty();
                out.extend(checked);
                // The one tag covers all of it: no shorter reading checks.
                if proven {
                    break;
                }
            } else if r.check().is_ok() {
                out.push(r);
            }
        }
    }
    out
}

/// The plain lengths the decrypted bytes `plain` allow, each with the length its blocks take and whether it is padded:
/// where the index read from them ends, or the zeros after it (then PKCS#7 padding, or zeros to a whole block); and, for data in one piece
/// with no tag (`whole`, of `avail` bytes to the file's end), the data running to the end or to an IV in the trailer,
/// for an index with more after its free list than padding.
fn lengths(
    plain: &[u8],
    mode: Mode,
    avail: usize,
    whole: bool,
    iv: Iv,
) -> (Vec<(usize, usize, bool)>, Option<usize>) {
    let blocks = matches!(mode, Mode::Ecb | Mode::Cbc);
    let mut out = Vec::new();
    let index = index_end(plain);
    let ends = index.map_or_else(Vec::new, |p| {
        // The index, or it and the zeros after it (space a server left), which may be part of its plain bytes.
        let zeros = plain[p..].iter().take_while(|&&b| b == 0).count();
        // Zeros after the index: a run of several is its own (a trailer decrypts to noise), so the longer reading
        // first; a zero byte or a few may be noise (one time in 256 each), so not. A tag tells which are its own, and
        // the run's last few may be noise too (the tag itself, read as data), so each length down to there is tried.
        match (zeros, mode) {
            (0, _) => vec![p],
            (z, m) if m.aead() => (0..=z)
                .rev()
                .take(OWN_ZEROS)
                .chain([0])
                .map(|z| p + z)
                .collect(),
            (z, _) if z >= OWN_ZEROS => vec![p + zeros, p],
            _ => vec![p, p + zeros],
        }
    });
    for p in ends {
        for padded in if blocks {
            &[true, false][..]
        } else {
            &[false][..]
        } {
            let p2 = match (blocks, *padded) {
                (true, true) => (p / BLOCK + 1) * BLOCK,
                (true, false) => p.next_multiple_of(BLOCK),
                _ => p,
            };
            let Some(fill) = plain.get(p..p2) else {
                continue;
            };
            let filled = if *padded {
                fill.iter().all(|&b| usize::from(b) == p2 - p)
            } else {
                fill.iter().all(|&b| b == 0)
            };
            if filled && !out.contains(&(p, p2, *padded)) {
                out.push((p, p2, *padded));
            }
        }
    }
    if whole {
        let mut trailers = vec![0];
        if let Iv::At {
            pos: Pos { at, from_end: true },
        } = iv
        {
            trailers.push(at);
        }
        for t in trailers {
            let Some(p2) = avail
                .checked_sub(t)
                .filter(|&n| n > 0 && (!blocks || n % BLOCK == 0))
            else {
                continue;
            };
            let Some(data) = plain.get(..p2) else {
                continue;
            };
            let mut found = vec![(p2, p2, false)];
            if blocks && let Some(p) = cipher::pkcs7_len(data) {
                found.insert(0, (p, p2, true));
            }
            for f in found {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
        }
    }
    // PKCS#7 bytes that check are evidence; a zero fill or an unpadded end is not: those readings first, in order.
    out.sort_by_key(|&(_, _, padded)| !padded);
    (out, index)
}

/// GCM's choices for `r`: what the tags cover (nothing, the header, the header with its size field zero), and in one
/// piece where the tag lies; kept only where the tag checks (in chunks, the first and the last).
fn gcm_variants(
    file: &[u8],
    cipher: &Cipher,
    base: [u8; BLOCK],
    r: Recipe,
    plain: usize,
) -> Vec<Recipe> {
    let len = file.len();
    let mut out = Vec::new();
    let covers = [(false, false), (true, false), (true, true)];
    for (aad_header, aad_zero_size) in covers {
        if aad_zero_size && r.size.is_none_or(|s| s.pos.from_end) {
            continue;
        }
        let mut v = Recipe {
            aad_header,
            aad_zero_size,
            ..r.clone()
        };
        let aad = v.aad(&file[..v.header], len);
        match v.chunk {
            None => {
                let e = v.header + plain;
                let tag = cipher::aead_tag(
                    cipher,
                    v.mode,
                    &base[..v.iv_len()],
                    &aad,
                    &file[v.header..e],
                );
                let at = (e..=len.saturating_sub(TAG))
                    .find(|&t| file[t..t + TAG] == tag)
                    .map(|t| Pos::end(len - t))
                    .or_else(|| {
                        (0..v.header.saturating_sub(TAG - 1))
                            .find(|&t| file[t..t + TAG] == tag)
                            .map(Pos::start)
                    });
                // A tag in the header cannot be covered by it.
                if at.is_some_and(|p| !p.from_end) && aad_header {
                    continue;
                }
                v.tag = at;
                if v.tag.is_some() && v.check().is_ok() {
                    out.push(v);
                }
            }
            Some(c) => {
                // The last chunk's tag too: it alone tells where the data ends, for far less work than opening it all.
                let last = plain.div_ceil(c.size).max(1) - 1;
                let checks = |k| chunk_tag_checks(file, cipher, base, &v, c, plain, &aad, k);
                if checks(0) && (last == 0 || checks(last)) && v.check().is_ok() {
                    out.push(v);
                }
            }
        }
    }
    out
}

/// Whether the tag of chunk `k` (counted from 0) checks, where the layout puts it.
#[allow(clippy::too_many_arguments)]
fn chunk_tag_checks(
    file: &[u8],
    cipher: &Cipher,
    base: [u8; BLOCK],
    r: &Recipe,
    c: Chunk,
    plain: usize,
    aad: &[u8],
    k: usize,
) -> bool {
    let len = file.len();
    let stored = c.nonce == Step::Stored;
    let around = if stored { NONCE } else { 0 } + if c.tags == Tags::End { 0 } else { TAG };
    let mut at = r.header + k * (c.size + around);
    let nonce_bytes = if stored {
        let Some(n) = file.get(at..at + NONCE) else {
            return false;
        };
        at += NONCE;
        cipher::block_of(n)
    } else {
        frame::step(base, NONCE, c.nonce, c.first + k as u64)
    };
    let chunks = plain.div_ceil(c.size).max(1);
    let size = c.size.min(plain.saturating_sub(k * c.size));
    let (tag_at, data_at) = match c.tags {
        Tags::AfterNonce => (at, at + TAG),
        Tags::AfterChunk => (at + size, at),
        Tags::End => ((len - r.trailer).saturating_sub((chunks - k) * TAG), at),
    };
    let (Some(tag), Some(data)) = (
        file.get(tag_at..tag_at + TAG),
        file.get(data_at..data_at + size),
    ) else {
        return false;
    };
    cipher::gcm_tag(cipher, &nonce_bytes[..NONCE], aad, data) == tag
}

/// A field in the header or trailer that holds the plain index's size, 8 bytes or 4, little-endian, clear of the
/// recipe's other fields: written again with the new size when the index is.
pub(super) fn size_field(recipe: &Recipe, file: &[u8], plain_len: usize) -> Option<SizeField> {
    if plain_len == 0 {
        return None;
    }
    let len = file.len();
    let mut taken: Vec<std::ops::Range<usize>> = Vec::new();
    let mut take = |pos: Pos, n: usize| {
        let at = if pos.from_end {
            len.saturating_sub(pos.at)
        } else {
            pos.at
        };
        taken.push(at..at + n);
    };
    if let Iv::At { pos } = recipe.iv {
        take(pos, recipe.iv_len());
    }
    if let Some(pos) = recipe.tag {
        take(pos, TAG);
    }
    if let Some(s) = recipe.kdf.salt() {
        take(s.pos, s.len);
    }
    let clear =
        |r: &std::ops::Range<usize>| taken.iter().all(|t| t.end <= r.start || r.end <= t.start);
    let tail = len - recipe.trailer;
    for width in [8, 4] {
        let mut want = (plain_len as u64).to_le_bytes().to_vec();
        want.truncate(width);
        if width == 4 && plain_len > u32::MAX as usize {
            continue;
        }
        let places =
            (0..recipe.header.saturating_sub(width - 1)).chain(tail..len.saturating_sub(width - 1));
        for at in places {
            let r = at..at + width;
            if r.end <= len && file[r.clone()] == want[..] && clear(&r) {
                let pos = if at >= tail {
                    Pos::end(len - at)
                } else {
                    Pos::start(at)
                };
                return Some(SizeField::le(pos, width));
            }
        }
    }
    None
}

// The search's own PBKDF2-HMAC-SHA256: the same function as `studio_crypt`'s (checked in its test), its rounds done as
// two SHA-256 compressions from precomputed states, as the search runs millions of them.

fn mac(key: &[u8]) -> Hmac<Sha256> {
    // HMAC takes a key of any length.
    let Ok(mac) = Hmac::<Sha256>::new_from_slice(key) else {
        unreachable!("HMAC accepts any key length")
    };
    mac
}

/// PBKDF2-HMAC-SHA256's first 32 bytes of `input` and `salt` after `rounds` rounds. Each round is HMAC-SHA256 of a
/// 32-byte block: two SHA-256 block compressions from the key's two padded states, done directly (the search runs
/// millions of them).
pub(super) fn pbkdf2_block(input: &[u8], salt: &[u8], rounds: u32) -> Zeroizing<[u8; 32]> {
    let mut first = mac(input);
    first.update(salt);
    first.update(&1u32.to_be_bytes());
    let mut u: Zeroizing<[u8; 32]> = Zeroizing::new(first.finalize().into_bytes().into());
    let mut t = u.clone();
    let key = Zeroizing::new(if input.len() > 64 {
        Sha256::digest(input).to_vec()
    } else {
        input.to_vec()
    });
    let inner = keyed(&key, 0x36);
    let outer = keyed(&key, 0x5C);
    for _ in 1..rounds {
        let mid = finish(&inner, &u);
        *u = *finish(&outer, &mid);
        t.iter_mut().zip(u.iter()).for_each(|(a, b)| *a ^= b);
    }
    t
}

const SHA256_START: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// SHA-256's state after the HMAC key xor `pad`, a block.
fn keyed(key: &[u8], pad: u8) -> Zeroizing<[u32; 8]> {
    let mut block = Zeroizing::new([pad; 64]);
    block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
    let mut state = Zeroizing::new(SHA256_START);
    sha2::block_api::compress256(&mut state, &[*block]);
    state
}

/// SHA-256 of a block already hashed into `state`, then the 32 bytes of `message`.
fn finish(state: &[u32; 8], message: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    let mut block = Zeroizing::new([0u8; 64]);
    block[..32].copy_from_slice(message);
    block[32] = 0x80;
    block[56..].copy_from_slice(&((64u64 + 32) * 8).to_be_bytes());
    let mut s = Zeroizing::new(*state);
    sha2::block_api::compress256(&mut s, &[*block]);
    let mut out = Zeroizing::new([0u8; 32]);
    for (chunk, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(s.iter()) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod fast_pbkdf2_tests {
    /// The search's PBKDF2 is `studio_crypt`'s, for short and long keys and any rounds.
    #[test]
    fn the_fast_pbkdf2_is_studio_crypts() {
        let limits = studio_crypt::kdf::Limits::DEFAULT;
        let theirs = |input: &[u8], salt: &[u8], rounds| {
            studio_crypt::kdf::pbkdf2(
                studio_crypt::hash::HashId::Sha256,
                input,
                salt,
                rounds,
                32,
                &limits,
            )
            .unwrap_or_default()
        };
        for rounds in [1, 3, 1000] {
            let got = super::super::pbkdf2_block(b"secret", b"saltsalt", rounds);
            assert_eq!(
                &got[..],
                &theirs(b"secret", b"saltsalt", rounds)[..],
                "{rounds}"
            );
        }
        let long = [7u8; 80];
        assert_eq!(
            &super::super::pbkdf2_block(&long, b"s", 5)[..],
            &theirs(&long, b"s", 5)[..]
        );
    }
}
