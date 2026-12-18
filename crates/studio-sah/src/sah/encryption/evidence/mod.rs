//! Evidence sources: what the owner can give besides the key that says how an encrypted `data.sah` / `data.saf` is
//! protected. Each source reads only the bytes it is handed, is bounded in time and memory, and returns ranked,
//! weighted [`Found`] hints. A hint never verifies anything: the search still has to open the archive with a key.
//!
//! - [`Reference`]: an unencrypted copy of the same archive, or of a similar one.
//! - [`ClientScan`]: the game client's exe or dll, read only as bytes (constant tables, strings, blobs, integers).
//! - [`Siblings`]: other encrypted archives from the same client (fixed fields, per-file fields, size fields).
//!
//! [`propose_for_siblings`] carries a recipe found for one sibling to the others.

mod adapter;
mod bytewise;
mod client;
mod reference;
mod siblings;
mod tables;
mod tables_lit;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod corpus_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tables_tests;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

pub use bytewise::{Bytewise, prior, solve_bytewise};
pub use client::ClientScan;
pub use reference::{Aligned, Reference, align};
pub use siblings::{Proposal, Siblings, propose_for_siblings};

/// The most hints one field keeps, best first.
pub const MAX_PER_FIELD: usize = 32;
/// How long one source may run on one target.
pub const SOURCE_BUDGET: Duration =
    Duration::from_secs(if cfg!(debug_assertions) { 20 } else { 4 });

/// A run of bytes: `len` bytes at `offset` (of the target unless the field says otherwise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub offset: usize,
    pub len: usize,
}

/// A field in the header that holds a length tracking the file's: `value = file length - overhead`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SizeHint {
    pub offset: usize,
    /// 4 or 8 bytes.
    pub width: u8,
    pub big_endian: bool,
    /// The file's length minus the value, in the target.
    pub overhead: i64,
}

/// Bytes xored over the data at `offset`: recovered keystream, or one period of a repeating xor pattern. A recovered
/// secret: zeroized on drop and never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Keystream {
    pub offset: usize,
    pub bytes: Zeroizing<Vec<u8>>,
    /// Set when the bytes repeat with this period (an xor key or pad of this length).
    pub period: Option<usize>,
}

impl std::fmt::Debug for Keystream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keystream")
            .field("offset", &self.offset)
            .field("len", &self.bytes.len())
            .field("period", &self.period)
            .finish_non_exhaustive()
    }
}

/// A string in the client that may be a KDF label, salt, info or password. Its ASCII bytes (UTF-16 narrowed) are kept
/// for the search to try, zeroized on drop and never shown by `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Label {
    /// File offset in the client.
    pub offset: usize,
    pub utf16: bool,
    pub text: Zeroizing<Vec<u8>>,
}

impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Label")
            .field("offset", &self.offset)
            .field("utf16", &self.utf16)
            .field("len", &self.text.len())
            .finish_non_exhaustive()
    }
}

/// One hint: a value, how much the source believes it (0..=1), and the source that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked<T> {
    pub value: T,
    pub weight: f32,
    pub source: &'static str,
}

/// Everything a source found, each field ranked best first. Cipher, mode and codec names are `space.json` ids (`aes`,
/// `tripleDes`, `chacha20`, `ecb`, `zlib`, `lz4Frame`, `none` ...); a few modes are not ids (`xor`, a repeating xor with
/// no cipher; `padded block`) and stay out of [`Hints`](super::detect::hints::Hints).
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The source that found these (`reference`, `client`, `siblings`).
    pub source: &'static str,
    pub ciphers: Vec<Ranked<&'static str>>,
    pub modes: Vec<Ranked<&'static str>>,
    pub nonce_offsets: Vec<Ranked<Span>>,
    pub salt_offsets: Vec<Ranked<Span>>,
    pub header_len: Vec<Ranked<usize>>,
    pub trailer_len: Vec<Ranked<usize>>,
    pub chunk_size: Vec<Ranked<usize>>,
    pub compression: Vec<Ranked<&'static str>>,
    pub size_fields: Vec<Ranked<SizeHint>>,
    pub keystream: Option<Keystream>,
    pub fixed_fields: Vec<Ranked<Span>>,
    /// Hashes, KDFs and codecs the client carries (`SHA-256`, `MD5`, `CRC32`, `EVP_BytesToKey` ...).
    pub primitives: Vec<Ranked<&'static str>>,
    /// Client strings that may be labels, salts or passwords.
    pub labels: Vec<Ranked<Label>>,
    /// High-entropy blobs in the client (offsets there, never the bytes): candidate embedded IVs, salts or keys.
    pub blobs: Vec<Ranked<Span>>,
    /// Client integers that look like iteration counts.
    pub iterations: Vec<Ranked<u32>>,
    pub notes: Vec<String>,
}

/// Adds `value` with `weight` to `list`, keeping the larger weight for a value already there.
fn add<T: PartialEq>(list: &mut Vec<Ranked<T>>, value: T, weight: f32, source: &'static str) {
    let weight = weight.clamp(0.0, 1.0);
    match list.iter_mut().find(|r| r.value == value) {
        Some(r) => r.weight = r.weight.max(weight),
        None => list.push(Ranked {
            value,
            weight,
            source,
        }),
    }
}

fn rank<T>(list: &mut Vec<Ranked<T>>) {
    list.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    list.truncate(MAX_PER_FIELD);
}

impl Found {
    /// Sorts every field best first and keeps at most [`MAX_PER_FIELD`] of each.
    fn finish(mut self) -> Self {
        rank(&mut self.ciphers);
        rank(&mut self.modes);
        rank(&mut self.nonce_offsets);
        rank(&mut self.salt_offsets);
        rank(&mut self.header_len);
        rank(&mut self.trailer_len);
        rank(&mut self.chunk_size);
        rank(&mut self.compression);
        rank(&mut self.size_fields);
        rank(&mut self.fixed_fields);
        rank(&mut self.primitives);
        rank(&mut self.labels);
        rank(&mut self.blobs);
        rank(&mut self.iterations);
        self
    }
}

/// A wall-clock stop for one source run.
#[derive(Clone, Copy)]
struct Deadline(Instant);

impl Deadline {
    fn new() -> Self {
        Self(Instant::now() + SOURCE_BUDGET)
    }

    fn passed(self) -> bool {
        Instant::now() >= self.0
    }
}

/// The unsigned integer of `width` bytes at `at`, if the bytes are there.
fn read_uint(bytes: &[u8], at: usize, width: usize, big_endian: bool) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(width)?)?;
    let mut value = 0u64;
    for i in 0..width {
        let b = if big_endian {
            field[i]
        } else {
            field[width - 1 - i]
        };
        value = (value << 8) | u64::from(b);
    }
    Some(value)
}

/// How far into a file a size field may sit, and the most a file may hold besides the counted bytes.
const SIZE_FIELD_SCAN: usize = 1024;
const MAX_OVERHEAD: u64 = 8192;

/// Header fields of one file whose value is the file length less a small overhead, with a weight each. A u64 whose
/// other half is zero also shows as the u32 inside it: both are kept, the u64 slightly ahead (four random header bytes
/// are rarely all zero).
fn size_candidates(file: &[u8]) -> Vec<(SizeHint, f32)> {
    let total = file.len() as u64;
    let mut out = Vec::new();
    let end = SIZE_FIELD_SCAN.min(file.len());
    for offset in 0..end {
        for width in [8usize, 4] {
            for big_endian in [false, true] {
                let Some(value) = read_uint(file, offset, width, big_endian) else {
                    continue;
                };
                if value < 16 || value > total || total - value > MAX_OVERHEAD {
                    continue;
                }
                let weight = if width == 8 { 0.52 } else { 0.5 };
                out.push((
                    SizeHint {
                        offset,
                        width: width as u8,
                        big_endian,
                        overhead: (total - value) as i64,
                    },
                    weight,
                ));
            }
        }
    }
    out
}

/// Shannon entropy in bits per byte.
fn entropy(bytes: &[u8]) -> f64 {
    super::help::entropy(bytes)
}
