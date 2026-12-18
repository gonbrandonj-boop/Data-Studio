//! A client's `data.spk` (version 3), read only as the client it packs, so it opens in the same view as a `data.sah`
//! does ([`super::client`]). Its keys come only from the user's own key notes ([`SpkKeys::from_notes`]): none is in
//! the studio, and none is ever shown or logged.
//!
//! Header, 128 bytes, little endian: 0 magic; 4 version << 16; 8 index offset; 16 index packed size; 24 index plain
//! size; 32 records; 36 piece size; 40 the index's nonce and 52 its tag; 68 the first 16 bytes of HMAC-SHA256(header
//! key, bytes 0..68); 108 the number of pieces. The piece table (32 bytes each) lies just before the index. The index
//! is AES-128-GCM then zstd: 96-byte records of name hash, offset, packed size, plain size, flags (1 whole, 3 split,
//! 0x8000 no data), first piece, nonce, tag and pieces. Names are not stored: a name's hash is the first 8 bytes (LE)
//! of HMAC-SHA256(path key, its lower-case path with `/` and no leading `data/`). A file is AES-128-GCM, then zstd
//! when it starts with zstd's magic. A split file is its zstd stream in pieces, each sealed alone; a piece's nonce is
//! not stored but found back from its tag (J0 = AES⁻¹(tag xor GHASH), which must end 00 00 00 01).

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
use super::pack::{ClientArchive, Entry};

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

/// The four keys of a `data.spk`, from the user's key notes. They are never shown, logged or kept on the disk.
pub struct SpkKeys {
    header: Zeroizing<[u8; 16]>,
    index: Zeroizing<[u8; 16]>,
    content: Zeroizing<[u8; 16]>,
    path: Zeroizing<[u8; 32]>,
}

impl SpkKeys {
    /// The keys named in a key notes file: one line each, naming its role (`header`, `index`, `content`, `path`) and
    /// holding it in hex (16 bytes; the path key 32). Other text on the line is passed over. No key is ever put in a
    /// message.
    pub fn from_notes(path: &Path) -> Result<Self> {
        let raw = Zeroizing::new(std::fs::read(path).map_err(|e| FormatError::io(path, e))?);
        if raw.len() > 64 << 10 {
            return Err(FormatError::Key(
                "the key notes for data.spk hold at most 64 KiB of text".into(),
            ));
        }
        Self::from_text(&String::from_utf8_lossy(&raw))
    }

    fn from_text(text: &str) -> Result<Self> {
        let find = |role: &str, len: usize| -> Result<Zeroizing<Vec<u8>>> {
            text.lines()
                .filter(|l| l.to_ascii_lowercase().contains(role))
                .find_map(|l| hex_run(l, len))
                .ok_or_else(|| {
                    FormatError::Key(format!(
                        "the key notes name no {role} key of {len} bytes in hex for data.spk"
                    ))
                })
        };
        let fixed = |v: Zeroizing<Vec<u8>>| -> Zeroizing<[u8; 16]> {
            let mut k = Zeroizing::new([0u8; 16]);
            k.copy_from_slice(&v);
            k
        };
        let path_key = find("path", 32)?;
        let mut path = Zeroizing::new([0u8; 32]);
        path.copy_from_slice(&path_key);
        Ok(Self {
            header: fixed(find("header", 16)?),
            index: fixed(find("index", 16)?),
            content: fixed(find("content", 16)?),
            path,
        })
    }

    /// The hash a `data.spk` files a name under (`name` as an index names it, `\` between its parts).
    fn hash(&self, name: &[u8]) -> u64 {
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
        let digest = mac16(&self.path[..], &path);
        u64::from_le_bytes(arr(&digest, 0))
    }
}

/// The last run of hex digits on `line` that is exactly `len` bytes (spaces inside it allowed, a `0x` before it
/// passed over).
fn hex_run(line: &str, len: usize) -> Option<Zeroizing<Vec<u8>>> {
    let squeezed: Zeroizing<String> = Zeroizing::new(line.chars().filter(|c| *c != ' ').collect());
    squeezed
        .split(|c: char| !c.is_ascii_hexdigit() && c != 'x')
        .flat_map(|t| t.split("0x"))
        .filter(|t| t.len() == len * 2 && t.bytes().all(|b| b.is_ascii_hexdigit()))
        .filter_map(|t| hex::decode(t).ok().map(Zeroizing::new))
        .last()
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
                "The key notes' header key is not this data.spk's: nothing was read".into(),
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
                "The key notes' index key does not open this data.spk's index".into(),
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
    /// The client packed in `path`, a `data.spk`, read only with the user's `keys`. Its files are named from `known`,
    /// the names (and index version) of other clients' indexes: a file whose name hash none of them gives is listed in
    /// `unnamed` by its hash. The index version is the one most named files came from (Episode 8's when none).
    pub fn from_spk(path: &Path, keys: &SpkKeys, known: &[(Vec<u8>, u32)]) -> Result<Self> {
        let held = super::client::hold(path).map_err(|e| FormatError::io(path, e))?;
        let mut spk = Spk::open(path, keys, held)?;
        let by_hash: HashMap<u64, (&[u8], u32)> = known
            .iter()
            .map(|(n, v)| (keys.hash(n), (n.as_slice(), *v)))
            .collect();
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
                    *versions.entry(*version).or_default() += 1;
                    name.to_vec()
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
        })
    }
}

/// The folder part of `name`, empty at the top.
fn folder_path(name: &[u8]) -> &[u8] {
    name.iter()
        .rposition(|&b| b == b'\\')
        .map_or(&[][..], |at| &name[..at])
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

    const NOTES: &str = "| Role | Address | Bytes | Key |\n|---|---|---|---|\n\
        | Header authentication | `0x1234` | 16 | `00112233445566778899aabbccddeeff` |\n\
        | File content AES-GCM | `0x5678` | 16 | `0x 0f0e0d0c0b0a09080706050403020100` |\n\
        | Index AES-GCM | `0x9abc` | 16 | `ffeeddccbbaa99887766554433221100` |\n\
        | Path hashing | `0xdef0` | 32 | `000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f` |\n";

    #[test]
    fn key_notes_give_each_role_and_never_the_address() {
        let keys = SpkKeys::from_text(NOTES).unwrap();
        assert_eq!(keys.header[0], 0x00);
        assert_eq!(keys.header[15], 0xff);
        assert_eq!(keys.content[0], 0x0f);
        assert_eq!(keys.index[0], 0xff);
        assert_eq!(keys.path[31], 0x1f);
        let missing = SpkKeys::from_text(&NOTES.replace("Path", "Name"))
            .err()
            .unwrap()
            .to_string();
        assert!(missing.contains("path key"), "{missing}");
        assert!(
            !missing.contains("0001"),
            "a message names no key: {missing}"
        );
    }

    #[test]
    fn a_name_hashes_in_lower_case_with_slashes_and_no_data_folder() {
        let keys = SpkKeys::from_text(NOTES).unwrap();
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
            records: Vec::new(),
            pieces: vec![(0, sealed.len() as u32, tag.into())],
            by_offset: HashMap::new(),
        };
        assert_eq!(spk.piece(0).unwrap(), b"a piece of a split file");
    }

    /// A real `data.spk` (`STUDIO_SPK`) with its key notes (`STUDIO_SPK_KEYS`), named from the `data.sah` files listed
    /// in `STUDIO_SPK_NAMES` (`;` between them): every file with bytes reads, at its recorded size.
    #[test]
    #[ignore = "needs a real data.spk and its key notes"]
    fn every_file_of_a_real_spk_reads() {
        let var = |n: &str| std::env::var_os(n).unwrap_or_else(|| panic!("{n} is not set"));
        let keys = SpkKeys::from_notes(Path::new(&var("STUDIO_SPK_KEYS"))).unwrap();
        let mut known = Vec::new();
        for sah in var("STUDIO_SPK_NAMES").to_string_lossy().split(';') {
            let index = Sah::parse(&std::fs::read(sah).unwrap()).unwrap();
            known.extend(index.files().into_iter().map(|(n, _)| (n, index.version)));
        }
        let pack = ClientArchive::from_spk(Path::new(&var("STUDIO_SPK")), &keys, &known).unwrap();
        let named = pack
            .entries()
            .iter()
            .filter(|e| !e.name.starts_with(b"unnamed\\"))
            .count();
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
}
