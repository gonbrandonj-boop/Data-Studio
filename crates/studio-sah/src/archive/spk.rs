//! A client's `data.spk` (version 3), read as the client it packs and never changed in place, so it opens in the same view as a `data.sah`
//! does ([`super::client`]), with the keys the official client holds ([`SpkKeys::built_in`]), or with the four keys of
//! a key file the user gives for a private server's `data.spk` ([`SpkKeys::read_file`]), which the studio never holds.
//!
//! Header, 128 bytes, little endian: 0 magic; 4 version << 16; 8 index offset; 16 index packed size; 24 index plain
//! size; 32 records; 36 piece size; 40 the index's nonce and 52 its tag; 68 the first 16 bytes of HMAC-SHA256(header
//! key, bytes 0..68); 108 the number of pieces. The piece table (32 bytes each) lies just before the index. The index
//! is AES-128-GCM then zstd: 96-byte records of name hash, offset, packed size, plain size, flags (1 whole, 3 split,
//! 0x8000 no data), first piece, nonce, tag and pieces. Names are not stored: a name's hash is the first 8 bytes (LE)
//! of HMAC-SHA256(path key, its lower-case path with `/` and no leading `data/`). A file is AES-128-GCM, then zstd
//! when it starts with zstd's magic. A split file is its zstd stream in pieces, each sealed alone; a piece's nonce is
//! not stored but found back from its tag (J0 = AES⁻¹(tag xor GHASH), which must end 00 00 00 01).
//!
//! What else a real file holds, and the changed copy the studio can write of one (never in place): [`write`].

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::path::Path;

use aes::cipher::{BlockCipherDecrypt as _, BlockCipherEncrypt as _, KeyInit as _};
use aes_gcm::aead::AeadInOut as _;
use ghash::GHash;
use ghash::universal_hash::UniversalHash as _;
use hmac::{Hmac, Mac as _};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::error::{FormatError, Result};
use crate::file_name::{basename, fold, folder_of, id_of};
use crate::fileio::read_exact_at;
use crate::sah::{Folder, Sah, SahFile};

use super::client::{OpenedClient, Source};
use super::pack::{ClientArchive, Entry, folder_path};

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod write;
pub use write::{SpkChange, SpkCopy, SpkPut, SpkSaved, SpkStep, save_spk_copy, spk_piece_size};

const MAGIC: [u8; 4] = [0x4c, 0xd3, 0x7b, 0x9e];
const VERSION: u32 = 3;
const HEADER: usize = 128;
const RECORD: usize = 96;
const PIECE: usize = 32;
/// The largest index read, packed or plain.
const MAX_INDEX: u64 = 256 << 20;
/// Record flags.
const WHOLE: u32 = 1;
const SPLIT: u32 = 3;
const NO_DATA: u32 = 0x8000;
const ZSTD: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// The four keys of a `data.spk`.
pub struct SpkKeys {
    header: Zeroizing<[u8; 16]>,
    index: Zeroizing<[u8; 16]>,
    content: Zeroizing<[u8; 16]>,
    path: Zeroizing<[u8; 32]>,
}

/// The bytes a `data.spk` key file holds: the header, index, content and path keys, in that order.
pub const KEY_FILE_BYTES: usize = 16 + 16 + 16 + 32;
/// The most bytes a `data.spk` key file is read to (hex text with spaces and line breaks fits).
const MAX_KEY_FILE: u64 = 4096;

impl SpkKeys {
    /// The keys the official client's `data.spk` of version 3 is made with ([`super::spk_keys`]).
    pub fn built_in() -> Self {
        use super::spk_keys as k;
        Self::new(k::HEADER, k::INDEX, k::CONTENT, k::PATH)
    }

    /// The four keys as they are.
    pub fn new(header: [u8; 16], index: [u8; 16], content: [u8; 16], path: [u8; 32]) -> Self {
        Self {
            header: Zeroizing::new(header),
            index: Zeroizing::new(index),
            content: Zeroizing::new(content),
            path: Zeroizing::new(path),
        }
    }

    /// The keys of the user's key file at `path`: [`KEY_FILE_BYTES`] bytes (header, index, content, path), written
    /// as hex digits (spaces, line breaks and `0x` items allowed) or as the raw bytes. Anything else is refused with
    /// nothing kept.
    pub fn read_file(path: &Path) -> Result<Self> {
        use std::io::Read as _;
        let refused = || {
            FormatError::Key(format!(
                "{}: a data.spk key file holds its four keys, {KEY_FILE_BYTES} bytes (header 16, index 16, content \
                 16, path 32), as hex digits or as raw bytes",
                crate::error::shown(path)
            ))
        };
        // Room for the most it reads, made first: a growing buffer would leave copies of the key in freed memory.
        let mut raw = Zeroizing::new(Vec::with_capacity(MAX_KEY_FILE as usize + 1));
        // Read through a cap, so a file that grows after it is opened cannot make it read more.
        File::open(path)
            .and_then(|f| f.take(MAX_KEY_FILE + 1).read_to_end(&mut raw))
            .map_err(|e| FormatError::io(path, e))?;
        if raw.len() as u64 > MAX_KEY_FILE {
            return Err(refused());
        }
        // Text of hex digits is read as hex even at 80 bytes (a raw key of only such bytes does not happen), so
        // a 40-byte key written as hex is refused for its length, not taken as 80 raw bytes.
        let text = raw
            .iter()
            .all(|b| b.is_ascii_hexdigit() || b.is_ascii_whitespace() || b"x,{};".contains(b));
        let bytes = if raw.len() == KEY_FILE_BYTES && !text {
            raw
        } else {
            crate::sah::envelope::hex_bytes(raw.trim_ascii()).ok_or_else(refused)?
        };
        if bytes.len() != KEY_FILE_BYTES {
            return Err(refused());
        }
        // Each key copied straight into its wiped place, never through a plain array on the stack.
        let mut keys = Self::new([0; 16], [0; 16], [0; 16], [0; 32]);
        keys.header.copy_from_slice(&bytes[0..16]);
        keys.index.copy_from_slice(&bytes[16..32]);
        keys.content.copy_from_slice(&bytes[32..48]);
        keys.path.copy_from_slice(&bytes[48..KEY_FILE_BYTES]);
        Ok(keys)
    }

    /// The hash a `data.spk` files a name under (`name` as an index names it, `\` between its parts).
    fn hash(&self, name: &[u8]) -> u64 {
        name_hash(&self.path[..], name)
    }
}

/// [`SpkKeys::hash`] with the path key `key`.
fn name_hash(key: &[u8], name: &[u8]) -> u64 {
    let mut path: Vec<u8> = name
        .iter()
        .map(|&b| {
            if b == b'\\' {
                b'/'
            } else {
                b.to_ascii_lowercase()
            }
        })
        .collect();
    if path.starts_with(b"data/") {
        path.drain(..5);
    }
    let digest = mac16(key, &path);
    u64::from_le_bytes(arr(&digest, 0))
}

/// The hash the file listed as `name` is filed under. A name the reader made up for a file no name is known of
/// (`unnamed\<its hash, 16 hex digits>`, with or without `data\` before it) is that hash again.
fn listed_hash(key: &[u8], name: &[u8]) -> u64 {
    let lower = name.to_ascii_lowercase();
    let below = lower.strip_prefix(br"data\").unwrap_or(&lower);
    below
        .strip_prefix(br"unnamed\")
        .filter(|hex| hex.len() == 16)
        .and_then(|hex| std::str::from_utf8(hex).ok())
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        .unwrap_or_else(|| name_hash(key, name))
}

/// The names of the files in a client's `data.spk`, each one found by its hash in the client's own archive: lower case,
/// `\` between parts, no `data\` before them.
fn built_in_names() -> Result<Vec<Vec<u8>>> {
    const NAMES: &[u8] = include_bytes!("spk_names.zst");
    const MAX: u64 = 8 << 20;
    let text = unzstd(NAMES, MAX)
        .ok_or_else(|| FormatError::invalid("the studio's data.spk names do not unpack"))?;
    Ok(text
        .split(|&b| b == b'\n')
        .filter(|n| !n.is_empty())
        .map(|n| {
            n.iter()
                .map(|&b| if b == b'/' { b'\\' } else { b })
                .collect()
        })
        .collect())
}

/// Every folder `names` hold, by its lower-case spelling: its spelling there.
fn folders_by_case<'a>(names: impl Iterator<Item = &'a [u8]>) -> HashMap<Vec<u8>, Vec<u8>> {
    let mut out = HashMap::new();
    for name in names {
        for (at, _) in name.iter().enumerate().filter(|(_, b)| **b == b'\\') {
            out.entry(name[..at].to_ascii_lowercase())
                .or_insert_with(|| name[..at].to_vec());
        }
    }
    out
}

/// `name` with its folder spelled as `cased` spells it (the longest folder there), so a lower-case built-in name lands
/// in the folder a client's own name opened, not in a second one.
fn in_case_of(cased: &HashMap<Vec<u8>, Vec<u8>>, name: &[u8]) -> Vec<u8> {
    let slashes = name
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\\')
        .map(|(at, _)| at)
        .rev();
    for at in slashes {
        if let Some(folder) = cased.get(&name[..at].to_ascii_lowercase()) {
            return [folder.as_slice(), &name[at..]].concat();
        }
    }
    name.to_vec()
}

/// One file of the index.
#[derive(Clone, Copy)]
struct Record {
    hash: u64,
    offset: u64,
    packed: u64,
    plain: u64,
    flags: u32,
    first_piece: u32,
    nonce: [u8; 12],
    tag: [u8; 16],
    pieces: u32,
}

/// An opened `data.spk`: the file, held against other programs' changes, its records and its piece table.
pub(super) struct Spk {
    file: File,
    content: Zeroizing<[u8; 16]>,
    /// The key names are hashed with: a file of a folder is found here by its name, known to the studio or not.
    path: Zeroizing<[u8; 32]>,
    records: Vec<Record>,
    pieces: Vec<(u64, u32, [u8; 16])>,
    /// A record by its entry's stand-in offset.
    by_offset: HashMap<u64, usize>,
}

/// The `N` bytes at `at` (the caller has checked they are there).
fn arr<const N: usize>(b: &[u8], at: usize) -> [u8; N] {
    let mut out = [0u8; N];
    out.copy_from_slice(&b[at..at + N]);
    out
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(arr(b, at))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(arr(b, at))
}

/// The first 16 bytes of HMAC-SHA256(`key`, `data`). HMAC takes a key of any length, so it never fails.
fn mac16(key: &[u8], data: &[u8]) -> [u8; 16] {
    <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).map_or([0; 16], |mut mac| {
        mac.update(data);
        arr(&mac.finalize().into_bytes(), 0)
    })
}

fn gcm_open(key: &[u8; 16], nonce: &[u8; 12], sealed: &mut [u8], tag: &[u8; 16]) -> bool {
    let Ok(gcm) = <aes_gcm::Aes128Gcm as aes_gcm::aead::KeyInit>::new_from_slice(key) else {
        return false;
    };
    gcm.decrypt_inout_detached(&(*nonce).into(), &[], sealed.into(), &(*tag).into())
        .is_ok()
}

/// A zstd frame of at most `max` bytes.
fn unzstd(bytes: &[u8], max: u64) -> Option<Vec<u8>> {
    zstd::bulk::decompress(bytes, usize::try_from(max).ok()?).ok()
}

impl Spk {
    fn open(path: &Path, keys: &SpkKeys, held: File) -> Result<Self> {
        let io = |e| FormatError::io(path, e);
        let len = held.metadata().map_err(io)?.len();
        let mut head = [0u8; HEADER];
        read_exact_at(&held, 0, &mut head)
            .map_err(|_| FormatError::invalid("data.spk is shorter than its header"))?;
        if head[..4] != MAGIC || u32_at(&head, 4) >> 16 != VERSION {
            return Err(FormatError::invalid("This is not a data.spk of version 3"));
        }
        if mac16(&keys.header[..], &head[..68])[..] != head[68..84] {
            return Err(FormatError::Key(
                "This data.spk is made with other keys than the official client's or the data.spk key file set under \
                 Keys: nothing was read"
                    .into(),
            ));
        }
        let (index_at, packed, plain) = (u64_at(&head, 8), u64_at(&head, 16), u64_at(&head, 24));
        let (count, pieces) = (u64::from(u32_at(&head, 32)), u64::from(u32_at(&head, 108)));
        let table_at = index_at.checked_sub(pieces * PIECE as u64);
        let fits = packed <= MAX_INDEX
            && plain <= MAX_INDEX
            && plain == count * RECORD as u64
            && index_at.checked_add(packed).is_some_and(|end| end <= len)
            && table_at.is_some_and(|t| t >= HEADER as u64);
        let (Some(table_at), true) = (table_at, fits) else {
            return Err(FormatError::invalid(
                "data.spk's header names an index outside the file",
            ));
        };
        let mut index = vec![0u8; packed as usize];
        read_exact_at(&held, index_at, &mut index).map_err(io)?;
        let (nonce, tag) = (arr(&head, 40), arr(&head, 52));
        if !gcm_open(&keys.index, &nonce, &mut index, &tag) {
            return Err(FormatError::Key(
                "This data.spk's index does not open with the keys its header opens with".into(),
            ));
        }
        let index = unzstd(&index, plain)
            .filter(|i| i.len() as u64 == plain)
            .ok_or_else(|| FormatError::invalid("data.spk's index does not unpack"))?;
        let mut table = vec![0u8; pieces as usize * PIECE];
        read_exact_at(&held, table_at, &mut table).map_err(io)?;
        let pieces: Vec<(u64, u32, [u8; 16])> = table
            .as_chunks::<PIECE>()
            .0
            .iter()
            .map(|p| (u64_at(p, 0), u32_at(p, 8), arr(p, 16)))
            .collect();
        if pieces
            .iter()
            .any(|&(o, s, _)| o.checked_add(u64::from(s)).is_none_or(|e| e > table_at))
        {
            return Err(FormatError::invalid(
                "data.spk's piece table names bytes outside the file",
            ));
        }
        let records: Vec<Record> = index
            .as_chunks::<RECORD>()
            .0
            .iter()
            .map(|r| Record {
                hash: u64_at(r, 0),
                offset: u64_at(r, 8),
                packed: u64_at(r, 16),
                plain: u64_at(r, 32),
                flags: u32_at(r, 40),
                first_piece: u32_at(r, 44),
                nonce: arr(r, 48),
                tag: arr(r, 60),
                pieces: u32_at(r, 76),
            })
            .collect();
        for r in &records {
            let bad = match r.flags {
                WHOLE => r.offset.checked_add(r.packed).is_none_or(|e| e > table_at),
                // A split file's pieces add up to its packed size, which the file holds: a crafted index cannot make one
                // file read more than that.
                SPLIT => {
                    let (first, count) = (r.first_piece as usize, r.pieces as usize);
                    first
                        .checked_add(count)
                        .is_none_or(|end| end > pieces.len())
                        || r.packed > table_at
                        || pieces[first..first + count]
                            .iter()
                            .map(|p| u64::from(p.1))
                            .sum::<u64>()
                            != r.packed
                }
                _ => false,
            };
            if bad {
                return Err(FormatError::invalid(format!(
                    "data.spk's file {:016x} lies outside the file",
                    r.hash
                )));
            }
        }
        Ok(Self {
            file: held,
            content: Zeroizing::new(*keys.content),
            path: Zeroizing::new(*keys.path),
            records,
            pieces,
            by_offset: HashMap::new(),
        })
    }

    /// A sealed run of the file.
    fn bytes(&self, at: u64, size: u64) -> Result<Vec<u8>> {
        let mut out =
            vec![0u8; usize::try_from(size).map_err(|_| FormatError::invalid("a file too large"))?];
        read_exact_at(&self.file, at, &mut out)
            .map_err(|e| FormatError::invalid(format!("data.spk did not read: {e}")))?;
        Ok(out)
    }

    /// Piece `i` of a split file, opened: its nonce found back from its tag.
    fn piece(&self, i: usize) -> Result<Vec<u8>> {
        let (at, size, tag) = self.pieces[i];
        let mut sealed = self.bytes(at, u64::from(size))?;
        let aes = aes::Aes128::new(&(*self.content).into());
        let mut h = aes::Block::from([0u8; 16]);
        aes.encrypt_block(&mut h);
        let mut g = GHash::new(&h);
        g.update_padded(&sealed);
        let mut lengths = [0u8; 16];
        lengths[8..].copy_from_slice(&(sealed.len() as u64 * 8).to_be_bytes());
        g.update_padded(&lengths);
        let s: [u8; 16] = g.finalize().into();
        let mut j0 = aes::Block::from(std::array::from_fn::<u8, 16, _>(|k| tag[k] ^ s[k]));
        aes.decrypt_block(&mut j0);
        let nonce: [u8; 12] = arr(&j0, 0);
        if j0[12..] != [0, 0, 0, 1] || !gcm_open(&self.content, &nonce, &mut sealed, &tag) {
            return Err(FormatError::invalid(format!(
                "piece {i} of data.spk does not open"
            )));
        }
        Ok(sealed)
    }

    fn read(&self, offset: u64) -> Result<Vec<u8>> {
        let r = self
            .by_offset
            .get(&offset)
            .map(|&i| self.records[i])
            .ok_or_else(|| FormatError::invalid("no such file in data.spk"))?;
        self.read_record(&r)
    }

    /// The bytes of the file of record `r`, opened and unpacked.
    fn read_record(&self, r: &Record) -> Result<Vec<u8>> {
        let mut data = match r.flags {
            WHOLE => {
                let mut sealed = self.bytes(r.offset, r.packed)?;
                if !gcm_open(&self.content, &r.nonce, &mut sealed, &r.tag) {
                    return Err(FormatError::invalid(format!(
                        "data.spk's file {:016x} does not open",
                        r.hash
                    )));
                }
                sealed
            }
            SPLIT => {
                let first = r.first_piece as usize;
                let mut all = Vec::new();
                for i in first..first + r.pieces as usize {
                    all.extend(self.piece(i)?);
                    if all.len() as u64 > r.packed {
                        return Err(FormatError::invalid(format!(
                            "data.spk's file {:016x} holds more than its packed size",
                            r.hash
                        )));
                    }
                }
                all
            }
            other => {
                return Err(FormatError::invalid(format!(
                    "data.spk's file of kind {other:#x} has no bytes to read"
                )));
            }
        };
        // A file that only starts like zstd stays as it is when its size is already the plain one.
        if data.starts_with(&ZSTD) {
            match unzstd(&data, r.plain) {
                Some(plain) => data = plain,
                None if data.len() as u64 == r.plain => {}
                None => {
                    return Err(FormatError::invalid(format!(
                        "data.spk's file {:016x} does not unpack",
                        r.hash
                    )));
                }
            }
        }
        if data.len() as u64 != r.plain {
            return Err(FormatError::invalid(format!(
                "data.spk's file {:016x} gives {} bytes, not {}",
                r.hash,
                data.len(),
                r.plain
            )));
        }
        Ok(data)
    }
}

/// Every stand-in offset is below this, as an extracted folder's are.
const OFFSETS: u64 = 1 << 62;

impl ClientArchive {
    /// Where the file named `name` would be listed in this `data.spk` (an entry's `offset`), whatever the studio lists
    /// it as: by its name's hash, so a file the studio knows no name for is found by its real name too. `None` for a
    /// client that is no `data.spk`.
    pub fn spk_place_of(&self, name: &[u8]) -> Option<u64> {
        match &self.client.source {
            Source::Spk { spk, .. } => Some(listed_hash(&spk.path[..], name) & (OFFSETS - 1)),
            _ => None,
        }
    }

    /// The client packed in `path`, a `data.spk`, read only with the user's `keys`. Its files are named from `known`,
    /// the names (and index version) of other clients' indexes: a file whose name hash none of them gives is listed in
    /// `unnamed` by its hash. The index version is the one most named files came from (Episode 8's when none).
    /// The `data.spk` at `path` opened with the first of `sets` it was made with ([`Self::from_spk`]), tried in
    /// order; when none opens it, the last set's refusal. A refusal that is not of the keys ends it at once.
    pub fn from_spk_first(path: &Path, sets: &[SpkKeys], known: &[(Vec<u8>, u32)]) -> Result<Self> {
        let Some((last, before)) = sets.split_last() else {
            return Err(FormatError::Key(
                "No keys to open this data.spk with".into(),
            ));
        };
        for keys in before {
            match Self::from_spk(path, keys, known) {
                Err(FormatError::Key(_)) => {}
                other => return other,
            }
        }
        Self::from_spk(path, last, known)
    }

    pub fn from_spk(path: &Path, keys: &SpkKeys, known: &[(Vec<u8>, u32)]) -> Result<Self> {
        let held = super::client::hold(path).map_err(|e| FormatError::io(path, e))?;
        let mut spk = Spk::open(path, keys, held)?;
        // The clients' own names first (they keep their case and give the version), then the built-in ones.
        let mut by_hash: HashMap<u64, (Vec<u8>, Option<u32>)> = known
            .iter()
            .map(|(n, v)| (keys.hash(n), (n.clone(), Some(*v))))
            .collect();
        let under_data = known
            .iter()
            .filter(|(n, _)| n.to_ascii_lowercase().starts_with(br"data\"))
            .count();
        let prefix: &[u8] = if under_data * 2 > known.len() {
            br"data\"
        } else {
            b""
        };
        let cased = folders_by_case(known.iter().map(|(n, _)| n.as_slice()));
        for name in built_in_names()? {
            let name = in_case_of(&cased, &[prefix, &name].concat());
            by_hash.entry(keys.hash(&name)).or_insert((name, None));
        }
        let mut versions: BTreeMap<u32, usize> = BTreeMap::new();
        // Each named file by its folded name, then its name: its record and its name.
        type Named = BTreeMap<(Vec<u8>, Vec<u8>), (usize, Vec<u8>)>;
        let mut files = Named::new();
        for (i, r) in spk.records.iter().enumerate() {
            if r.flags == NO_DATA {
                continue;
            }
            // shortcut: an unnamed file is listed with no extension, so its kind is not guessed from its bytes;
            // upgrade when those files need their own views.
            let name = match by_hash.get(&r.hash) {
                Some((name, version)) => {
                    if let Some(v) = version {
                        *versions.entry(*v).or_default() += 1;
                    }
                    name.clone()
                }
                None => format!("unnamed\\{:016x}", r.hash).into_bytes(),
            };
            files.insert((fold(&name), name.clone()), (i, name));
        }
        let version = versions
            .iter()
            .max_by_key(|(_, n)| **n)
            .map_or(1, |(v, _)| *v);
        let mut root = Tree::default();
        let mut entries = Vec::new();
        let mut plain = 0u64;
        for (i, name) in files.into_values() {
            let r = spk.records[i];
            let size = u32::try_from(r.plain)
                .map_err(|_| FormatError::invalid("a data.spk file above 4 GiB"))?;
            let offset = r.hash & (OFFSETS - 1);
            spk.by_offset.insert(offset, i);
            plain += r.plain;
            root.at(folder_path(&name)).files.push(SahFile {
                name: [basename(&name), b"\0"].concat(),
                offset,
                size,
                kept: 0,
            });
        }
        let index = Sah {
            version,
            reserved: [0; 40],
            root: root.folder(b""),
            tail: vec![0; 8],
            keyed: None,
            protection: None,
        };
        // Entries in the index's own order, as a data.sah's are.
        for (name, file) in index.files() {
            entries.push(Entry {
                id: id_of(&name),
                size: u64::from(file.size),
                folder: folder_of(&name).to_vec(),
                name,
                offset: file.offset,
            });
        }
        let mut pin = Vec::new();
        for r in &spk.records {
            pin.extend_from_slice(&r.hash.to_le_bytes());
            pin.extend_from_slice(&r.tag);
        }
        Ok(Self {
            path: path.to_path_buf(),
            client: OpenedClient {
                source: Source::Spk { spk, plain },
                index,
                index_sha256: crate::crypto::sha256(&pin),
            },
            entries,
            folders: Default::default(),
        })
    }
}

/// A folder while the index is made: files in the order their names fold (they come in that order), folders by name.
#[derive(Default)]
struct Tree {
    files: Vec<SahFile>,
    folders: BTreeMap<(Vec<u8>, Vec<u8>), Tree>,
}

impl Tree {
    fn at(&mut self, path: &[u8]) -> &mut Self {
        let mut node = self;
        for part in path.split(|&b| b == b'\\').filter(|p| !p.is_empty()) {
            node = node.folders.entry((fold(part), part.to_vec())).or_default();
        }
        node
    }

    fn folder(self, name: &[u8]) -> Folder {
        Folder {
            name: [name, b"\0"].concat(),
            files: self.files,
            folders: self
                .folders
                .into_iter()
                .map(|((_, n), t)| t.folder(&n))
                .collect(),
        }
    }
}

/// Reads entry `entry` of an opened `data.spk`, its first `max` bytes.
pub(super) fn read(spk: &Spk, entry: &Entry, max: u64) -> Result<Vec<u8>> {
    let mut data = spk.read(entry.offset)?;
    data.truncate(usize::try_from(max).unwrap_or(usize::MAX));
    Ok(data)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_built_in_name_takes_the_case_of_a_known_folder() {
        let cased = folders_by_case(
            [&br"data\Character\Human\a.3dc"[..], br"data\Item\b.sdata"].into_iter(),
        );
        assert_eq!(
            in_case_of(&cased, br"data\character\human\dds\c.dds"),
            br"data\Character\Human\dds\c.dds"
        );
        assert_eq!(in_case_of(&cased, br"data\item\c.dds"), br"data\Item\c.dds");
        assert_eq!(in_case_of(&cased, br"data\new\c.dds"), br"data\new\c.dds");
        assert_eq!(in_case_of(&cased, b"top.dds"), b"top.dds");
    }

    /// Keys made up for a test: no client's.
    fn made_up(seed: u8) -> SpkKeys {
        fn k<const N: usize>(seed: u8, n: u8) -> [u8; N] {
            std::array::from_fn(|i| seed.wrapping_mul(31).wrapping_add(n).wrapping_add(i as u8))
        }
        SpkKeys::new(k(seed, 1), k(seed, 2), k(seed, 3), k(seed, 4))
    }

    #[test]
    fn a_name_hashes_in_lower_case_with_slashes_and_no_data_folder() {
        let keys = SpkKeys::built_in();
        assert_eq!(
            keys.hash(br"Data\Item\Item.SData"),
            keys.hash(b"item/item.sdata")
        );
        assert_ne!(
            keys.hash(br"Item\Item.SData"),
            keys.hash(br"Item\Other.SData")
        );
    }

    /// A split piece's nonce is found back from its tag alone, and the piece opens.
    #[test]
    fn a_piece_opens_with_the_nonce_its_tag_gives() {
        let key = [7u8; 16];
        let nonce = [3u8; 12];
        let mut sealed = b"a piece of a split file".to_vec();
        let tag = <aes_gcm::Aes128Gcm as aes_gcm::aead::KeyInit>::new_from_slice(&key)
            .unwrap()
            .encrypt_inout_detached(&nonce.into(), &[], sealed.as_mut_slice().into())
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p");
        std::fs::write(&path, &sealed).unwrap();
        let spk = Spk {
            file: File::open(&path).unwrap(),
            content: Zeroizing::new(key),
            path: Zeroizing::new([0; 32]),
            records: Vec::new(),
            pieces: vec![(0, sealed.len() as u32, tag.into())],
            by_offset: HashMap::new(),
        };
        assert_eq!(spk.piece(0).unwrap(), b"a piece of a split file");
    }

    /// A real `data.spk` (`STUDIO_SPK`; with the built-in keys, or a private server's key file `STUDIO_SPK_KEY`),
    /// named from the `data.sah` files listed in `STUDIO_SPK_NAMES` (`;` between them, or none): every file with
    /// bytes reads, at its recorded size.
    #[test]
    #[ignore = "needs a real data.spk"]
    fn every_file_of_a_real_spk_reads() {
        let var = |n: &str| std::env::var_os(n).unwrap_or_else(|| panic!("{n} is not set"));
        let keys = std::env::var_os("STUDIO_SPK_KEY").map_or_else(SpkKeys::built_in, |k| {
            SpkKeys::read_file(Path::new(&k)).unwrap()
        });
        let mut known = Vec::new();
        let names = std::env::var("STUDIO_SPK_NAMES").unwrap_or_default();
        for sah in names.split(';').filter(|s| !s.is_empty()) {
            let index = Sah::parse(&std::fs::read(sah).unwrap()).unwrap();
            known.extend(index.files().into_iter().map(|(n, _)| (n, index.version)));
        }
        let pack = ClientArchive::from_spk(Path::new(&var("STUDIO_SPK")), &keys, &known).unwrap();
        let named = pack
            .entries()
            .iter()
            .filter(|e| !e.name.starts_with(b"unnamed\\"))
            .count();
        // No folder is listed twice in two spellings.
        let mut spelled: HashMap<Vec<u8>, Vec<u8>> = HashMap::new();
        for e in pack.entries() {
            let folder = e.name[..e.name.iter().rposition(|b| *b == b'\\').unwrap_or(0)].to_vec();
            let was = spelled
                .entry(folder.to_ascii_lowercase())
                .or_insert_with(|| folder.clone());
            assert_eq!(
                String::from_utf8_lossy(was),
                String::from_utf8_lossy(&folder),
                "one folder in two spellings"
            );
        }
        println!(
            "{} files, {named} named, version {}",
            pack.entries().len(),
            pack.client().index().version
        );
        let mut bytes = 0u64;
        for (i, e) in pack.entries().iter().enumerate() {
            let data = pack
                .read_entry(i)
                .unwrap_or_else(|err| panic!("{}: {err}", pack.display_name(i)));
            assert_eq!(data.len() as u64, e.size, "{}", pack.display_name(i));
            bytes += e.size;
        }
        assert_eq!(bytes, pack.client().saf_len());
        println!("{bytes} bytes read");
    }

    /// A key file of hex text (spaces, line breaks) and one of raw bytes give the same keys; any other length is
    /// refused and says what a key file holds.
    #[test]
    fn a_key_file_reads_as_hex_or_raw_bytes_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let bytes: Vec<u8> = (0..KEY_FILE_BYTES as u8).collect();
        let raw = dir.path().join("raw.key");
        std::fs::write(&raw, &bytes).unwrap();
        let text = dir.path().join("hex.txt");
        let hex: Vec<String> = bytes.chunks(16).map(hex::encode).collect();
        std::fs::write(&text, hex.join("\n")).unwrap();
        let (a, b) = (
            SpkKeys::read_file(&raw).unwrap(),
            SpkKeys::read_file(&text).unwrap(),
        );
        assert_eq!(a.hash(b"a.txt"), b.hash(b"a.txt"));
        assert_eq!(*a.content, *b.content);

        let short = dir.path().join("short.txt");
        std::fs::write(&short, hex::encode(&bytes[..79])).unwrap();
        let why = SpkKeys::read_file(&short).err().unwrap().to_string();
        assert!(
            why.contains("80 bytes (header 16, index 16, content 16, path 32)"),
            "{why}"
        );
        let words = dir.path().join("words.txt");
        std::fs::write(&words, "not a key at all").unwrap();
        assert!(matches!(
            SpkKeys::read_file(&words),
            Err(FormatError::Key(_))
        ));

        // A trailing line break is fine; a 40-byte key as hex (80 characters) is refused for its length, not read
        // as 80 raw bytes; a file past the cap is refused unread.
        let newline = dir.path().join("newline.key");
        std::fs::write(&newline, format!("{}\r\n", hex::encode(&bytes))).unwrap();
        assert_eq!(*SpkKeys::read_file(&newline).unwrap().content, *a.content);
        let half = dir.path().join("half.key");
        std::fs::write(&half, hex::encode(&bytes[..40])).unwrap();
        let why = SpkKeys::read_file(&half).err().unwrap().to_string();
        assert!(why.contains("80 bytes"), "{why}");
        let big = dir.path().join("big.key");
        std::fs::write(&big, vec![b'0'; MAX_KEY_FILE as usize + 2]).unwrap();
        assert!(matches!(SpkKeys::read_file(&big), Err(FormatError::Key(_))));
    }

    /// A `data.spk` of version 3 made here, with made-up keys, holding one whole file at `name`: its bytes.
    fn made_spk(keys: &SpkKeys, name: &[u8], plain: &[u8]) -> Vec<u8> {
        use aes_gcm::aead::KeyInit as _;
        let seal = |key: &[u8; 16], nonce: [u8; 12], data: &mut Vec<u8>| -> [u8; 16] {
            let gcm = aes_gcm::Aes128Gcm::new_from_slice(key).unwrap();
            gcm.encrypt_inout_detached(&nonce.into(), &[], data.as_mut_slice().into())
                .unwrap()
                .into()
        };
        let mut data = plain.to_vec();
        let (file_nonce, index_nonce) = ([5u8; 12], [9u8; 12]);
        let file_tag = seal(&keys.content, file_nonce, &mut data);
        let mut record = vec![0u8; RECORD];
        record[0..8].copy_from_slice(&keys.hash(name).to_le_bytes());
        record[8..16].copy_from_slice(&(HEADER as u64).to_le_bytes());
        record[16..24].copy_from_slice(&(data.len() as u64).to_le_bytes());
        record[32..40].copy_from_slice(&(plain.len() as u64).to_le_bytes());
        record[40..44].copy_from_slice(&WHOLE.to_le_bytes());
        record[48..60].copy_from_slice(&file_nonce);
        record[60..76].copy_from_slice(&file_tag);
        let mut index = zstd::bulk::compress(&record, 3).unwrap();
        let index_tag = seal(&keys.index, index_nonce, &mut index);
        let index_at = (HEADER + data.len()) as u64;
        let mut head = vec![0u8; HEADER];
        head[0..4].copy_from_slice(&MAGIC);
        head[4..8].copy_from_slice(&(VERSION << 16).to_le_bytes());
        head[8..16].copy_from_slice(&index_at.to_le_bytes());
        head[16..24].copy_from_slice(&(index.len() as u64).to_le_bytes());
        head[24..32].copy_from_slice(&(RECORD as u64).to_le_bytes());
        head[32..36].copy_from_slice(&1u32.to_le_bytes());
        head[40..52].copy_from_slice(&index_nonce);
        head[52..68].copy_from_slice(&index_tag);
        let mac = mac16(&keys.header[..], &head[..68]);
        head[68..84].copy_from_slice(&mac);
        [head, data, index].concat()
    }

    /// A `data.spk` opens with the user's keys and reads its file by name; with any other keys nothing is read.
    #[test]
    fn a_spk_opens_with_its_own_keys_and_with_no_others() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.spk");
        let keys = made_up(1);
        let name = br"data\Item\Item.SData";
        std::fs::write(&path, made_spk(&keys, name, b"the bytes of a file")).unwrap();

        let known = vec![(name.to_vec(), 0x0103)];
        let pack = ClientArchive::from_spk(&path, &keys, &known).unwrap();
        let at = pack.entries().iter().position(|e| e.name == name).unwrap();
        assert_eq!(pack.read_entry(at).unwrap(), b"the bytes of a file");
        drop(pack);

        let other = ClientArchive::from_spk(&path, &made_up(2), &known)
            .err()
            .unwrap();
        assert!(matches!(other, FormatError::Key(_)), "{other}");
        assert!(other.to_string().contains("set under Keys"), "{other}");
    }

    /// Several key sets are tried in order: a private server's `data.spk` opens with its key file before the built-in
    /// keys, an official one with the built-in keys after a key file that is not its own, and one made with neither is
    /// refused in the last set's words.
    #[test]
    fn a_spk_opens_with_the_first_key_set_it_was_made_with() {
        let dir = tempfile::tempdir().unwrap();
        let name = br"data\Item\Item.SData";
        let known = vec![(name.to_vec(), 0x0103)];
        let read = |path: &Path, sets: &[SpkKeys]| {
            let pack = ClientArchive::from_spk_first(path, sets, &known)?;
            let at = pack.entries().iter().position(|e| e.name == name).unwrap();
            pack.read_entry(at)
        };
        let private = dir.path().join("private.spk");
        std::fs::write(&private, made_spk(&made_up(3), name, b"private")).unwrap();
        let official = dir.path().join("official.spk");
        std::fs::write(&official, made_spk(&SpkKeys::built_in(), name, b"official")).unwrap();

        let sets = [made_up(3), SpkKeys::built_in()];
        assert_eq!(read(&private, &sets).unwrap(), b"private");
        assert_eq!(read(&official, &sets).unwrap(), b"official");
        assert_eq!(
            read(&official, &[SpkKeys::built_in()]).unwrap(),
            b"official"
        );
        let neither = read(&private, &[made_up(4), SpkKeys::built_in()])
            .err()
            .unwrap();
        assert!(matches!(neither, FormatError::Key(_)), "{neither}");
        assert!(matches!(
            ClientArchive::from_spk_first(&private, &[], &known),
            Err(FormatError::Key(_))
        ));
    }
}
