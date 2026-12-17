//! Finding how an index was encrypted, with only its key file: the [`Recipe`]s under which it decrypts to an index.
//!
//! Each way the key file's bytes may give the AES key is tried, cheapest first: as they are; SHA-256; HKDF-SHA256 with
//! no salt or a salt of 8, 16 or 32 bytes anywhere in the first 256 of the file, its `info` empty, a common label or a
//! label the header holds between zero bytes; then PBKDF2-HMAC-SHA256 with such a salt and 1000, 4096, 10000 or
//! 100000 rounds. Every key file is taken through a stage before any goes on to the next ([`super::super::open`]). Each key of 16, 24 or 32 bytes is tried in parallel.
//!
//! Under each key the first block is checked, for each place the data may start (the first [`MAX_HEADER`] bytes),
//! against every IV or nonce the file could hold: any 16 or 12 bytes before the data, near its end, after the key in
//! its key file, or zero, and each of those stepped once (chunks numbered from 1). That costs a few AES blocks per
//! place. A place where the index's first bytes (`SAH` and a version) appear is then decrypted whole, in one piece and
//! in chunks of each power of two (whose IVs step from the first or are stored before each), and the index read from
//! it says how long the plain bytes are: which gives the padding, the trailer, a size field holding that length, and
//! for GCM where its tags lie and what they cover. Only recipes built that way are decrypted and checked by
//! [`super::super::open`].
//!
//! shortcut: a key derived otherwise (another hash, a passphrase, an `info` that is not in the file or the list), a
//! nonce of another size and data transformed before it was encrypted are not guessed: a recipe states them.

use std::sync::atomic::{AtomicUsize, Ordering};

use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use super::super::cipher::{self, BLOCK, Cipher, NONCE, TAG};
use super::super::frame;
use super::super::kdf;
use super::super::kdf::Hash;
use super::super::recipe::{Chunk, Iv, Kdf, Mode, Pos, Recipe, SizeField, Span, Step, Tags};
use crate::sah::read::index_end;

/// The furthest the data may start (a 256-byte header, a chunk's own nonce and tag after it).
const MAX_HEADER: usize = 256 + 64;
/// How near the end an IV or nonce may be, and the longest trailer.
const MAX_FROM_END: usize = 256 + BLOCK;
const MAX_TRAILER: usize = 4096;
/// Salts are this long, and end within the first [`SALT_END`] bytes.
const SALT_LENS: [usize; 3] = [8, 16, 32];
const SALT_END: usize = 256;
const KEY_LENS: [usize; 3] = [16, 24, 32];
/// The `info` labels HKDF is tried with, beside none and those the header holds.
const LABELS: [&str; 7] = [
    "data.sah", "sah", "aes", "key", "file-key", "archive", "index",
];
/// Header labels: printable bytes between two zeros, at most this long, at most this many.
const MAX_LABEL: usize = 64;
const MAX_LABELS: usize = 16;
const ROUNDS: [u32; 4] = [1000, 4096, 10_000, 100_000];
/// PBKDF2 by other digests, or giving an IV too (OpenSSL's `-pbkdf2`, .NET's `Rfc2898DeriveBytes`): these rounds, with
/// a salt at a 4-byte boundary in the first [`NEAR_SALT_END`] bytes.
const WIDE_ROUNDS: [u32; 3] = [1000, 10_000, 100_000];
const NEAR_SALT_END: usize = 64;
/// The digests a key file's bytes may be hashed with, beside SHA-256.
const DIGESTS: [Hash; 3] = [Hash::Md5, Hash::Sha1, Hash::Sha512];
/// Chunks of 2^9 to 2^24 bytes.
const CHUNK_BITS: std::ops::RangeInclusive<u32> = 9..=24;
/// The most places one IV or nonce value is tried at.
const PLACES_PER_VALUE: usize = 4;
/// The highest index version the reader takes ([`crate::sah::Sah::parse`]).
/// A run of this many zeros after an index is taken for its own bytes before noise (a chance of 2^-32).
const OWN_ZEROS: usize = 4;
const MAX_VERSION: u32 = 2;

/// How the key file's bytes may give keys: each gives one or more.
#[derive(Debug, Clone)]
enum Derivation {
    Raw,
    Sha256,
    Digest(Hash),
    Evp {
        hash: Hash,
        salt: Option<Span>,
    },
    Hkdf {
        salt: Option<Span>,
        info: String,
    },
    Pbkdf2 {
        salt: Span,
        rounds: u32,
    },
    /// PBKDF2 whose output gives an IV too, or by another digest.
    WidePbkdf2 {
        salt: Span,
        rounds: u32,
        prf: Hash,
    },
}

/// How many stages the search has, cheapest first: [`stage`] runs one.
pub(in crate::sah::encryption) const STAGES: usize = 5 + ROUNDS.len() + WIDE_ROUNDS.len();
/// The first stages, cheap enough to run for every reading of every key before the rest.
pub(in crate::sah::encryption) const CHEAP_STAGES: usize = 3;

/// The recipes `file` may have been encrypted in with the key file bytes `input` (and the IV after them) that stage
/// `n` of the search finds (none past the last).
pub(in crate::sah::encryption) fn stage(
    file: &[u8],
    input: &[u8],
    key_iv: Option<[u8; BLOCK]>,
    n: usize,
) -> Vec<Recipe> {
    let Some(group) = groups(file, input.len()).into_iter().nth(n) else {
        return Vec::new();
    };
    let probes = Probes::of(file, key_iv);
    let mut found: Vec<Recipe> = Vec::new();
    for r in par_flat_map(&group, |d| search(file, input, key_iv, &probes, d)) {
        if !found.contains(&r) {
            found.push(r);
        }
    }
    found
}

fn groups(file: &[u8], input_len: usize) -> Vec<Vec<Derivation>> {
    let mut infos: Vec<String> = std::iter::once(String::new())
        .chain(LABELS.iter().map(|l| (*l).to_owned()))
        .collect();
    for label in header_labels(file) {
        if !infos.contains(&label) {
            infos.push(label);
        }
    }
    let salts: Vec<Span> = SALT_LENS
        .iter()
        .flat_map(|&n| {
            (0..=SALT_END.min(file.len()).saturating_sub(n)).map(move |at| Span {
                pos: Pos::start(at),
                len: n,
            })
        })
        .collect();
    let mut out = Vec::new();
    out.push(if matches!(input_len, 16 | 24 | 32) {
        vec![Derivation::Raw]
    } else {
        Vec::new()
    });
    let mut cheap = vec![Derivation::Sha256];
    cheap.extend(DIGESTS.map(Derivation::Digest));
    // OpenSSL's `EVP_BytesToKey`: no salt, its salt after `Salted__`, or an 8-byte salt the file starts with.
    for salt in [None, Some(0), Some(8)] {
        cheap.extend([Hash::Md5, Hash::Sha256].map(|hash| Derivation::Evp {
            hash,
            salt: salt.map(|at| Span {
                pos: Pos::start(at),
                len: 8,
            }),
        }));
    }
    out.push(cheap);
    out.push(
        infos
            .iter()
            .map(|info| Derivation::Hkdf {
                salt: None,
                info: info.clone(),
            })
            .collect(),
    );
    out.push(
        salts
            .iter()
            .flat_map(|s| {
                infos.iter().map(|info| Derivation::Hkdf {
                    salt: Some(*s),
                    info: info.clone(),
                })
            })
            .collect(),
    );
    // Fewer rounds first: a chain is run again for more (a sixth more work in all), not kept.
    for rounds in ROUNDS {
        out.push(
            salts
                .iter()
                .map(|s| Derivation::Pbkdf2 { salt: *s, rounds })
                .collect(),
        );
    }
    let near: Vec<Span> = salts
        .iter()
        .filter(|s| s.pos.at % 4 == 0 && s.pos.at + s.len <= NEAR_SALT_END)
        .copied()
        .collect();
    for rounds in WIDE_ROUNDS {
        out.push(
            near.iter()
                .flat_map(|s| {
                    [Hash::Sha256, Hash::Sha1, Hash::Sha512].map(|prf| Derivation::WidePbkdf2 {
                        salt: *s,
                        rounds,
                        prf,
                    })
                })
                .collect(),
        );
    }
    // Last: `EVP_BytesToKey` with an 8-byte salt anywhere else.
    out.push(
        salts
            .iter()
            .filter(|s| s.len == 8 && !matches!(s.pos.at, 0 | 8))
            .flat_map(|s| {
                [Hash::Md5, Hash::Sha256].map(|hash| Derivation::Evp {
                    hash,
                    salt: Some(*s),
                })
            })
            .collect(),
    );
    out
}

/// Labels the header holds as `0 label 0`.
fn header_labels(file: &[u8]) -> Vec<String> {
    let head = &file[..file.len().min(MAX_HEADER)];
    let mut out: Vec<String> = Vec::new();
    for at in 1..head.len() {
        if head[at - 1] != 0 || !(0x20..0x7F).contains(&head[at]) {
            continue;
        }
        let run = head[at..]
            .iter()
            .take_while(|b| (0x20..0x7F).contains(*b))
            .count();
        if run <= MAX_LABEL && head.get(at + run) == Some(&0) {
            let label = String::from_utf8_lossy(&head[at..at + run]).into_owned();
            if !out.contains(&label) {
                out.push(label);
            }
        }
        if out.len() >= MAX_LABELS {
            break;
        }
    }
    out
}

/// A key the search tries: its [`Kdf`], its bytes, and the 16 bytes its derivation gives after it, when it does.
type Derived = (Kdf, Zeroizing<Vec<u8>>, Option<[u8; BLOCK]>);

/// The keys `d` gives.
fn keys_of(file: &[u8], input: &[u8], d: &Derivation) -> Vec<Derived> {
    let salt = |s: &Span| s.pos.bytes(file, s.len);
    let lens = |kdf: &dyn Fn(usize) -> Kdf, bytes: &[u8]| -> Vec<Derived> {
        KEY_LENS
            .iter()
            .filter(|&&n| n <= bytes.len())
            .map(|&n| {
                let tail = bytes.get(n..n + BLOCK).map(cipher::block_of);
                (kdf(n), Zeroizing::new(bytes[..n].to_vec()), tail)
            })
            .collect()
    };
    match d {
        Derivation::Raw => vec![(Kdf::Raw, Zeroizing::new(input.to_vec()), None)],
        Derivation::Sha256 => lens(&|len| Kdf::Sha256 { len }, &kdf::sha256(input, 32)),
        Derivation::Digest(hash) => lens(
            &|len| Kdf::Digest { hash: *hash, len },
            &kdf::digest(*hash, input),
        ),
        Derivation::Evp { hash, salt: s } => {
            let Some(bytes) = s.as_ref().map_or(Some(&[][..]), salt) else {
                return Vec::new();
            };
            lens(
                &|len| Kdf::Evp {
                    hash: *hash,
                    salt: *s,
                    len,
                },
                &kdf::evp_bytes_to_key(*hash, input, bytes, 32 + BLOCK),
            )
        }
        Derivation::WidePbkdf2 {
            salt: s,
            rounds,
            prf,
        } => {
            let Some(bytes) = salt(s) else {
                return Vec::new();
            };
            lens(
                &|len| Kdf::Pbkdf2 {
                    salt: Some(*s),
                    iterations: *rounds,
                    len,
                    prf: *prf,
                },
                &kdf::pbkdf2_by(*prf, input, bytes, *rounds, 32 + BLOCK),
            )
        }
        Derivation::Hkdf { salt: s, info } => {
            let Some(bytes) = s.as_ref().map_or(Some(&[][..]), salt) else {
                return Vec::new();
            };
            let out = kdf::hkdf(input, bytes, info.as_bytes(), 32 + BLOCK);
            lens(
                &|len| Kdf::Hkdf {
                    salt: *s,
                    info: info.clone(),
                    info_by: None,
                    len,
                },
                &out,
            )
        }
        Derivation::Pbkdf2 { salt: s, rounds } => {
            let Some(bytes) = salt(s) else {
                return Vec::new();
            };
            let out = pbkdf2_block(input, bytes, *rounds);
            lens(
                &|len| Kdf::Pbkdf2 {
                    salt: Some(*s),
                    iterations: *rounds,
                    len,
                    prf: Hash::Sha256,
                },
                &out[..],
            )
        }
    }
}

/// The recipes found under each key `d` gives.
fn search(
    file: &[u8],
    input: &[u8],
    key_iv: Option<[u8; BLOCK]>,
    probes: &Probes,
    d: &Derivation,
) -> Vec<Recipe> {
    let mut out = Vec::new();
    let md5 = cipher::block_of(&kdf::digest(Hash::Md5, input));
    let head = (input.len() >= BLOCK).then(|| cipher::block_of(input));
    for (kdf, key, tail) in keys_of(file, input, d) {
        let Some(cipher) = Cipher::new(&key) else {
            continue;
        };
        let ivs = KeyIvs {
            from_key: key_iv,
            tail,
            key_head: (key.len() >= BLOCK).then(|| cipher::block_of(&key)),
            key_md5: Some(md5),
            input_head: head,
        };
        let own: Vec<Probe> = [Iv::KdfTail, Iv::KeyHead, Iv::KeyMd5, Iv::InputHead]
            .into_iter()
            .filter_map(|iv| {
                Some(Probe {
                    iv,
                    first: None,
                    block: ivs.get(iv)?,
                })
            })
            .collect();
        for hit in scan(file, &cipher, probes, &own) {
            out.extend(expand(file, &cipher, &kdf, &ivs, hit));
        }
    }
    out
}

/// The IVs a key may give rather than the file ([`Iv::from_key`]).
struct KeyIvs {
    from_key: Option<[u8; BLOCK]>,
    tail: Option<[u8; BLOCK]>,
    key_head: Option<[u8; BLOCK]>,
    key_md5: Option<[u8; BLOCK]>,
    input_head: Option<[u8; BLOCK]>,
}

impl KeyIvs {
    fn get(&self, iv: Iv) -> Option<[u8; BLOCK]> {
        match iv {
            Iv::FromKey => self.from_key,
            Iv::KdfTail => self.tail,
            Iv::KeyHead => self.key_head,
            Iv::KeyMd5 => self.key_md5,
            Iv::InputHead => self.input_head,
            Iv::At { .. } | Iv::Zero => None,
        }
    }
}

/// `f` of each item on every core, the results in the items' order.
fn par_flat_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Vec<R> + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(items.len());
    if threads <= 1 {
        return items.iter().flat_map(&f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, Vec<R>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else {
                            break mine;
                        };
                        mine.push((i, f(item)));
                    }
                })
            })
            .collect();
        // A worker that panicked loses only its own results.
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_default())
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().flat_map(|(_, r)| r).collect()
}

/// The IVs and nonces the file could hold, each as it is and stepped once (chunks numbered from 1), at most
/// [`PLACES_PER_VALUE`] places per value: 16-byte ones and 12-byte ones (GCM's nonce).
struct Probes {
    iv: Vec<Probe>,
    nonce: Vec<Probe>,
    /// 8-byte nonces (pycryptodome's CTR), the counter after them from zero.
    short: Vec<Probe>,
}

#[derive(Clone, Copy)]
struct Probe {
    iv: Iv,
    first: Option<Step>,
    block: [u8; BLOCK],
}

impl Probes {
    fn of(file: &[u8], key_iv: Option<[u8; BLOCK]>) -> Self {
        let len = file.len();
        let mut sources = vec![Iv::Zero];
        if key_iv.is_some() {
            sources.push(Iv::FromKey);
        }
        sources.extend((0..len.min(MAX_HEADER)).map(|at| Iv::At {
            pos: Pos::start(at),
        }));
        sources.extend((NONCE..=MAX_FROM_END.min(len)).map(|at| Iv::At { pos: Pos::end(at) }));
        let of = |n: usize| {
            let mut seen: std::collections::HashMap<[u8; BLOCK], usize> =
                std::collections::HashMap::new();
            let mut out = Vec::new();
            let ivs = KeyIvs {
                from_key: key_iv,
                tail: None,
                key_head: None,
                key_md5: None,
                input_head: None,
            };
            for &iv in &sources {
                let Some(block) = source(file, iv, n, &ivs) else {
                    continue;
                };
                let stepped = [Step::XorLe, Step::XorBe, Step::AddBe]
                    .map(|s| (Some(s), frame::step(block, n, s, 1)));
                for (first, block) in std::iter::once((None, block)).chain(stepped) {
                    let count = seen.entry(block).or_insert(0);
                    *count += 1;
                    if *count <= PLACES_PER_VALUE {
                        out.push(Probe { iv, first, block });
                    }
                }
            }
            out
        };
        Self {
            iv: of(BLOCK),
            nonce: of(NONCE),
            short: of(8),
        }
    }
}

/// The `n` bytes of an IV source in `file`, zero-filled to a block.
fn source(file: &[u8], iv: Iv, n: usize, ivs: &KeyIvs) -> Option<[u8; BLOCK]> {
    let mut block = match iv {
        Iv::At { pos } => cipher::block_of(pos.bytes(file, n)?),
        Iv::Zero => [0; BLOCK],
        _ => ivs.get(iv)?,
    };
    block[n..].fill(0);
    Some(block)
}

/// Whether an IV of `n` bytes at `iv` lies outside data that starts at `d`.
fn fits(iv: Iv, d: usize, n: usize, len: usize) -> bool {
    match iv {
        Iv::At {
            pos: Pos {
                at,
                from_end: false,
            },
        } => at + n <= d,
        Iv::At {
            pos: Pos { at, from_end: true },
        } => at >= n && len - at > d,
        _ => true,
    }
}

/// A place where the first block decrypts to an index's start.
#[derive(Debug, Clone, Copy)]
struct Hit {
    mode: Mode,
    d: usize,
    iv: Iv,
    /// The chunk numbering from 1 that stepped the IV, when it was.
    first: Option<Step>,
    /// The nonce's length, when not the mode's own ([`Recipe::nonce_len`]).
    nonce_len: Option<usize>,
}

/// The first 7 bytes, as a number.
fn seven(bytes: &[u8]) -> u64 {
    let mut b = [0u8; 8];
    b[..7].copy_from_slice(&bytes[..7]);
    u64::from_le_bytes(b)
}

fn scan(file: &[u8], cipher: &Cipher, probes: &Probes, own: &[Probe]) -> Vec<Hit> {
    let len = file.len();
    let Some(last_d) = len.checked_sub(BLOCK).map(|n| n.min(MAX_HEADER)) else {
        return Vec::new();
    };
    // For each place and version: what the keystream's first 7 bytes must be, and what D(C) xor the IV's must be.
    let mut stream: Vec<(u64, usize)> = Vec::with_capacity((last_d + 1) * 3);
    let mut chained: Vec<(u64, usize)> = Vec::with_capacity((last_d + 1) * 3);
    for d in 0..=last_d {
        let c = cipher::block_of(&file[d..d + BLOCK]);
        let dc = cipher.decrypt(c);
        for version in 0..=MAX_VERSION {
            let mut start = [0u8; BLOCK];
            start[..3].copy_from_slice(b"SAH");
            start[3..7].copy_from_slice(&version.to_le_bytes());
            stream.push((seven(&cipher::xor(c, &start)), d));
            chained.push((seven(&cipher::xor(dc, &start)), d));
        }
    }
    stream.sort_unstable();
    chained.sort_unstable();
    let places = |table: &[(u64, usize)], key: u64| {
        let from = table.partition_point(|(k, _)| *k < key);
        table[from..]
            .iter()
            .take_while(move |(k, _)| *k == key)
            .map(|(_, d)| *d)
            .collect::<Vec<_>>()
    };
    let mut hits = Vec::new();
    let hit = |mode, d, p: &Probe, nonce_len| Hit {
        mode,
        d,
        iv: p.iv,
        first: p.first,
        nonce_len,
    };
    // A keystream's first block, where the data may start under it: each place that fits an IV of `n` bytes.
    let streamed = |first: [u8; BLOCK], p: &Probe, n: usize| -> Vec<usize> {
        let iv = p.iv;
        places(&stream, seven(&first))
            .into_iter()
            .filter(|&d| fits(iv, d, n, len))
            .collect()
    };
    for d in places(&chained, 0) {
        hits.push(Hit {
            mode: Mode::Ecb,
            d,
            iv: Iv::Zero,
            first: None,
            nonce_len: None,
        });
    }
    for p in probes.iv.iter().chain(own) {
        for d in streamed(cipher.encrypt(p.block), p, BLOCK) {
            for mode in [Mode::Ctr, Mode::Cfb, Mode::Ofb] {
                hits.push(hit(mode, d, p, None));
            }
        }
        for d in places(&chained, seven(&p.block)) {
            if fits(p.iv, d, BLOCK, len) {
                hits.push(hit(Mode::Cbc, d, p, None));
            }
        }
        // In one piece only: GCM with a 16-byte nonce, and EAX (pycryptodome's defaults).
        if p.first.is_none() {
            for d in streamed(cipher::gcm_first(cipher, &p.block), p, BLOCK) {
                hits.push(hit(Mode::Gcm, d, p, Some(BLOCK)));
            }
            for d in streamed(cipher::eax_first(cipher, &p.block), p, BLOCK) {
                hits.push(hit(Mode::Eax, d, p, None));
            }
        }
    }
    for p in probes.nonce.iter().chain(own) {
        let first = cipher::gcm_first(cipher, &p.block[..NONCE]);
        for d in streamed(first, p, NONCE) {
            hits.push(hit(Mode::Gcm, d, p, None));
        }
    }
    // CTR whose nonce is 8 or 12 bytes, the counter after it from zero.
    for (list, n) in [(&probes.short, 8), (&probes.nonce, NONCE)] {
        for p in list.iter().filter(|p| p.first.is_none()) {
            for d in streamed(cipher.encrypt(p.block), p, n) {
                hits.push(hit(Mode::Ctr, d, p, Some(n)));
            }
        }
    }
    hits.sort_by_key(|h| h.d);
    hits
}

/// The IV's or nonce's length for a mode (and a nonce of its own length).
fn iv_len(mode: Mode, nonce_len: Option<usize>) -> usize {
    match (mode, nonce_len) {
        (Mode::Ecb, _) => 0,
        (_, Some(n)) => n,
        (Mode::Gcm, None) => NONCE,
        _ => BLOCK,
    }
}

#[path = "aes_layouts.rs"]
mod layouts_part;
use layouts_part::{expand, pbkdf2_block};
