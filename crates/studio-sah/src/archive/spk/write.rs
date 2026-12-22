//! A changed copy of a `data.spk` of version 3. The source is only read; the copy is a new file beside which nothing
//! else is touched, written under another name and given its own only after it reads back.
//!
//! The copy keeps the source's sealed bytes where they lie, so the record of every file left alone, the piece table
//! and the header's bytes 84 to 100 (whose meaning is not known) are the source's own. It adds each changed or new
//! file after the source's data, packed as the source's packer does (zstd level 3, then AES-128-GCM under a new
//! nonce, as one whole file); the index again (zstd level 19, sealed under a new nonce); the header's places and its
//! MAC; and the trailer with the MAC of the whole file. A file left out is only dropped from the index. The bytes of
//! a file replaced or left out stay in the copy, unreferenced.
//!
//! What a real file showed (`docs/FORMAT_MATRIX.md`), beside what [`super`] reads: a record's bytes 24 to 32 repeat
//! its packed size and 80 to 96 are zero; a whole file's first piece is `0xFFFFFFFF`; the header's bytes 100 to 108
//! are the piece table's place and 112 to 128 zero; the file ends with 64 bytes: a magic, the version, eight zero
//! bytes, HMAC-SHA256(header key, every byte before them) and sixteen zero bytes. A file is kept whole when it packs
//! to the piece size or less, and in pieces above it. How the game finds the nonce of a piece is not known, so a
//! copy never makes pieces: a changed file that packs above the piece size is kept whole when the caller says so,
//! and refused otherwise.

use std::collections::{BTreeMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::*;

/// The trailer: its length, its magic, and where its MAC lies.
pub(super) const TRAILER: usize = 64;
pub(super) const TRAILER_MAGIC: [u8; 4] = [0x21, 0x8e, 0xa5, 0x47];
const TRAILER_MAC: std::ops::Range<usize> = 16..48;
/// A whole file's first piece.
const NO_PIECE: u32 = u32::MAX;
/// The levels the source's packer packs a file and the index with: the studio's zstd gives a real file's bytes back
/// at these and at no other.
const FILE_LEVEL: i32 = 3;
const INDEX_LEVEL: i32 = 19;
/// How much is copied at a time.
const CHUNK: usize = 8 << 20;
/// The largest file a copy takes: the reader lists a file's size in 32 bits.
const MAX_FILE: u64 = u32::MAX as u64;

/// Where a changed file's new bytes are.
pub enum SpkPut {
    Bytes(Vec<u8>),
    /// Read when the copy is made.
    File(PathBuf),
}

/// One change of a copy: the file named `name` (as an index names it: `\` between its parts, any case, with or
/// without `data\` before it) gets `put`, or is left out when there is none.
pub struct SpkChange {
    pub name: Vec<u8>,
    pub put: Option<SpkPut>,
}

/// A copy to make.
pub struct SpkCopy<'a> {
    pub source: &'a Path,
    pub dest: &'a Path,
    /// The key sets to try, in order: the copy is made with the one the source opens with.
    pub sets: &'a [SpkKeys],
    pub changes: &'a [SpkChange],
    /// A changed file that packs above the piece size is kept whole (the source's packer would cut it in pieces).
    /// Refused when false.
    pub whole_above_piece: bool,
}

/// What a copy was made of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpkSaved {
    /// Files the copy's index names.
    pub files: usize,
    pub replaced: usize,
    pub added: usize,
    pub removed: usize,
    /// The changed files kept whole above the piece size, as their changes name them.
    pub whole_above_piece: Vec<Vec<u8>>,
    /// Bytes of replaced and left out files that stay in the copy, unreferenced.
    pub left_behind: u64,
    /// The copy's length.
    pub bytes: u64,
}

/// What a copy is doing, for a progress line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpkStep {
    /// Packing the changed files: files done, of how many.
    Packing,
    /// Writing the copy: bytes done, of how many.
    Writing,
    /// Reading the copy back: bytes done, of how many.
    Checking,
}

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out).map_err(|e| FormatError::invalid(format!("no random nonce: {e}")))?;
    Ok(out)
}

pub(super) fn seal(key: &[u8; 16], nonce: &[u8; 12], data: &mut [u8]) -> Result<[u8; 16]> {
    let gcm = <aes_gcm::Aes128Gcm as aes_gcm::aead::KeyInit>::new_from_slice(key)
        .map_err(|_| FormatError::invalid("a data.spk key of the wrong length"))?;
    gcm.encrypt_inout_detached(&(*nonce).into(), &[], data.into())
        .map(Into::into)
        .map_err(|_| FormatError::invalid("a file too large to seal"))
}

pub(super) fn hmac(key: &[u8]) -> Result<Hmac<Sha256>> {
    <Hmac<Sha256> as hmac::KeyInit>::new_from_slice(key).map_err(|_| FormatError::invalid("no MAC"))
}

/// The piece size of the `data.spk` at `path`: a file that packs above it is one the source's packer keeps in pieces.
pub fn spk_piece_size(path: &Path) -> Result<u64> {
    let file = super::super::client::hold(path).map_err(|e| FormatError::io(path, e))?;
    let mut head = [0u8; HEADER];
    read_exact_at(&file, 0, &mut head)
        .map_err(|_| FormatError::invalid("data.spk is shorter than its header"))?;
    if head[..4] != MAGIC || u32_at(&head, 4) >> 16 != VERSION {
        return Err(FormatError::invalid("This is not a data.spk of version 3"));
    }
    Ok(u64::from(u32_at(&head, 36)))
}

fn refused(why: impl std::fmt::Display) -> FormatError {
    FormatError::invalid(format!("{why}: nothing was saved"))
}

/// The source as a copy needs it: its header, its records by name hash, its piece table and its trailer.
struct Source<'a> {
    file: File,
    keys: &'a SpkKeys,
    head: [u8; HEADER],
    table_at: u64,
    table: Vec<u8>,
    /// The index as it lies in the file, sealed: part of what the trailer's MAC is of.
    sealed_index: Vec<u8>,
    records: BTreeMap<u64, [u8; RECORD]>,
    trailer: [u8; TRAILER],
}

impl<'a> Source<'a> {
    fn open(path: &Path, sets: &'a [SpkKeys]) -> Result<Self> {
        let io = |e| FormatError::io(path, e);
        let file = super::super::client::hold(path).map_err(io)?;
        let len = file.metadata().map_err(io)?.len();
        let mut head = [0u8; HEADER];
        read_exact_at(&file, 0, &mut head)
            .map_err(|_| FormatError::invalid("data.spk is shorter than its header"))?;
        if head[..4] != MAGIC || u32_at(&head, 4) >> 16 != VERSION {
            return Err(FormatError::invalid("This is not a data.spk of version 3"));
        }
        let keys = sets
            .iter()
            .find(|k| mac16(&k.header[..], &head[..68])[..] == head[68..84])
            .ok_or_else(|| {
                FormatError::Key(
                    "This data.spk is made with other keys than the official client's or the data.spk key file set \
                     under Keys: nothing was saved"
                        .into(),
                )
            })?;
        let (index_at, packed, plain) = (u64_at(&head, 8), u64_at(&head, 16), u64_at(&head, 24));
        let (count, pieces) = (u64::from(u32_at(&head, 32)), u64::from(u32_at(&head, 108)));
        let table_at = u64_at(&head, 100);
        // Laid out as the real one: header, data, piece table, index, trailer, with nothing between or after.
        let as_seen = packed <= MAX_INDEX
            && plain <= MAX_INDEX
            && plain == count * RECORD as u64
            && table_at >= HEADER as u64
            && table_at.checked_add(pieces * PIECE as u64) == Some(index_at)
            && index_at
                .checked_add(packed)
                .and_then(|end| end.checked_add(TRAILER as u64))
                == Some(len);
        let mut trailer = [0u8; TRAILER];
        if as_seen {
            read_exact_at(&file, len - TRAILER as u64, &mut trailer).map_err(io)?;
        }
        if !as_seen || trailer[..4] != TRAILER_MAGIC || u32_at(&trailer, 4) >> 16 != VERSION {
            return Err(refused(
                "This data.spk is not laid out as the ones the studio has seen (header, files, piece table, index \
                 and a 64-byte end), so a copy of it would be a guess",
            ));
        }
        let mut sealed_index = vec![0u8; packed as usize];
        read_exact_at(&file, index_at, &mut sealed_index).map_err(io)?;
        let mut index = sealed_index.clone();
        if !gcm_open(&keys.index, &arr(&head, 40), &mut index, &arr(&head, 52)) {
            return Err(FormatError::Key(
                "This data.spk's index does not open with the keys its header opens with".into(),
            ));
        }
        let index = unzstd(&index, plain)
            .filter(|i| i.len() as u64 == plain)
            .ok_or_else(|| FormatError::invalid("data.spk's index does not unpack"))?;
        let mut table = vec![0u8; (pieces as usize) * PIECE];
        read_exact_at(&file, table_at, &mut table).map_err(io)?;
        let mut records = BTreeMap::new();
        for r in index.as_chunks::<RECORD>().0 {
            if records.insert(u64_at(r, 0), *r).is_some() {
                return Err(refused("This data.spk names a file twice"));
            }
        }
        Ok(Self {
            file,
            keys,
            head,
            table_at,
            table,
            sealed_index,
            records,
            trailer,
        })
    }
}

/// A changed file, sealed in the spool: its record, but for its place.
struct Packed {
    record: [u8; RECORD],
    sha256: [u8; 32],
}

/// The bytes a change puts, read now.
fn bytes_of(put: &SpkPut) -> Result<std::borrow::Cow<'_, [u8]>> {
    match put {
        SpkPut::Bytes(b) => Ok(b.as_slice().into()),
        SpkPut::File(path) => {
            let io = |e| FormatError::io(path, e);
            if std::fs::metadata(path).map_err(io)?.len() > MAX_FILE {
                return Err(refused(format!(
                    "{} is larger than a data.spk file can be",
                    crate::error::shown(path)
                )));
            }
            Ok(std::fs::read(path).map_err(io)?.into())
        }
    }
}

/// `dest`'s folder and whether `dest` is the file `source` is.
fn folder_of_dest(source: &Path, dest: &Path) -> Result<PathBuf> {
    let dest = std::path::absolute(dest).map_err(|e| FormatError::io(dest, e))?;
    let (Some(folder), Some(name)) = (dest.parent(), dest.file_name()) else {
        return Err(refused("The copy needs the path of a file"));
    };
    let real = |p: &Path| std::fs::canonicalize(p).map_err(|e| FormatError::io(p, e));
    let there = real(folder)?.join(name);
    let same = |a: &Path, b: &Path| a.as_os_str().eq_ignore_ascii_case(b.as_os_str());
    if same(&there, &real(source)?)
        || std::fs::canonicalize(&dest).is_ok_and(|d| real(source).is_ok_and(|s| same(&d, &s)))
    {
        return Err(refused(
            "A data.spk is never changed in place: the copy needs another name or folder than the file it is made from",
        ));
    }
    Ok(folder.to_path_buf())
}

/// Makes the copy `job` asks for. `None` when `cancel` was set: nothing is left then, as after a refusal. `progress`
/// is told the step and how far it is.
pub fn save_spk_copy(
    job: &SpkCopy<'_>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(SpkStep, u64, u64),
) -> Result<Option<SpkSaved>> {
    let folder = folder_of_dest(job.source, job.dest)?;
    let source = Source::open(job.source, job.sets)?;
    let keys = source.keys;
    let piece_size = u64::from(u32_at(&source.head, 36));
    let mut records = source.records.clone();
    let mut saved = SpkSaved::default();
    let stopped = || cancel.load(Ordering::Relaxed);
    let in_folder = |what: &str| {
        tempfile::Builder::new()
            .prefix("data.spk.")
            .suffix(what)
            .tempfile_in(&folder)
            .map_err(|e| FormatError::io(&folder, e))
    };

    // The changed files, packed and sealed into a spool beside the copy: every size and tag is known before the
    // copy's first byte, and a file the copy cannot hold refuses it before anything large is written.
    let mut spool = in_folder(".files.part")?;
    let mut packed: Vec<Packed> = Vec::new();
    let mut seen = HashSet::new();
    let mut too_large = Vec::new();
    let total = job.changes.len() as u64;
    for (n, change) in job.changes.iter().enumerate() {
        if stopped() {
            return Ok(None);
        }
        progress(SpkStep::Packing, n as u64, total);
        let hash = listed_hash(&keys.path[..], &change.name);
        let shown = || String::from_utf8_lossy(&change.name).into_owned();
        if !seen.insert(hash) {
            return Err(refused(format!("{} is changed twice", shown())));
        }
        let old = records.remove(&hash);
        let old_bytes = old
            .filter(|r| u32_at(r, 40) != NO_DATA)
            .map(|r| u64_at(&r, 16));
        let Some(put) = &change.put else {
            if old.is_none() {
                return Err(refused(format!(
                    "{} is not in this data.spk, so it cannot be left out",
                    shown()
                )));
            }
            saved.removed += 1;
            saved.left_behind += old_bytes.unwrap_or(0);
            continue;
        };
        let plain = bytes_of(put)?;
        let mut data = zstd::bulk::compress(&plain, FILE_LEVEL)
            .map_err(|e| refused(format!("{} did not pack ({e})", shown())))?;
        if data.len() as u64 > piece_size {
            too_large.push(change.name.clone());
            if !job.whole_above_piece {
                continue;
            }
        }
        let nonce: [u8; 12] = random()?;
        let tag = seal(&keys.content, &nonce, &mut data)?;
        let mut record = [0u8; RECORD];
        record[0..8].copy_from_slice(&hash.to_le_bytes());
        record[16..24].copy_from_slice(&(data.len() as u64).to_le_bytes());
        record[24..32].copy_from_slice(&(data.len() as u64).to_le_bytes());
        record[32..40].copy_from_slice(&(plain.len() as u64).to_le_bytes());
        record[40..44].copy_from_slice(&WHOLE.to_le_bytes());
        record[44..48].copy_from_slice(&NO_PIECE.to_le_bytes());
        record[48..60].copy_from_slice(&nonce);
        record[60..76].copy_from_slice(&tag);
        spool
            .write_all(&data)
            .map_err(|e| FormatError::io(spool.path(), e))?;
        packed.push(Packed {
            record,
            sha256: crate::crypto::sha256(&plain),
        });
        match old {
            Some(_) => saved.replaced += 1,
            None => saved.added += 1,
        }
        saved.left_behind += old_bytes.unwrap_or(0);
    }
    if !too_large.is_empty() && !job.whole_above_piece {
        let names: Vec<String> = too_large
            .iter()
            .take(5)
            .map(|n| String::from_utf8_lossy(n).into_owned())
            .collect();
        let more = too_large.len().saturating_sub(names.len());
        return Err(refused(format!(
            "{} of the changed files pack to more than {piece_size} bytes ({}{}). This data.spk keeps such a file in \
             pieces, and how the game unlocks a piece is not known",
            too_large.len(),
            names.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        )));
    }
    saved.whole_above_piece = too_large;
    progress(SpkStep::Packing, total, total);

    // Each new file's place, after the source's data; then the index, the header and what the copy is long.
    let mut at = source.table_at;
    for p in &mut packed {
        p.record[8..16].copy_from_slice(&at.to_le_bytes());
        at += u64_at(&p.record, 16);
        records.insert(u64_at(&p.record, 0), p.record);
    }
    let (spooled, table_at) = (at - source.table_at, at);
    let plain_index: Vec<u8> = records.values().flatten().copied().collect();
    let mut index = zstd::bulk::compress(&plain_index, INDEX_LEVEL)
        .map_err(|e| refused(format!("The new index did not pack ({e})")))?;
    if index.len() as u64 > MAX_INDEX
        || plain_index.len() as u64 > MAX_INDEX
        || records.len() > u32::MAX as usize
    {
        return Err(refused(
            "The new index would be larger than a data.spk's index can be",
        ));
    }
    let index_nonce: [u8; 12] = random()?;
    let index_tag = seal(&keys.index, &index_nonce, &mut index)?;
    let index_at = table_at + source.table.len() as u64;
    let mut head = source.head;
    head[8..16].copy_from_slice(&index_at.to_le_bytes());
    head[16..24].copy_from_slice(&(index.len() as u64).to_le_bytes());
    head[24..32].copy_from_slice(&(plain_index.len() as u64).to_le_bytes());
    head[32..36].copy_from_slice(&(records.len() as u32).to_le_bytes());
    head[40..52].copy_from_slice(&index_nonce);
    head[52..68].copy_from_slice(&index_tag);
    let mac = mac16(&keys.header[..], &head[..68]);
    head[68..84].copy_from_slice(&mac);
    head[100..108].copy_from_slice(&table_at.to_le_bytes());
    let body = index_at + index.len() as u64;
    saved.bytes = body + TRAILER as u64;
    saved.files = records
        .values()
        .filter(|r| u32_at(*r, 40) != NO_DATA)
        .count();

    // The copy, in one pass from its first byte, with its MAC and the source's taken as the bytes go by.
    let mut out = in_folder(".part")?;
    let out_path = out.path().to_path_buf();
    let wrote = |e| FormatError::io(&out_path, e);
    let (mut mac_out, mut mac_source) = (hmac(&keys.header[..])?, hmac(&keys.header[..])?);
    out.write_all(&head).map_err(wrote)?;
    mac_out.update(&head);
    mac_source.update(&source.head);
    let mut buf = vec![0u8; CHUNK];
    let mut done = HEADER as u64;
    while done < source.table_at {
        if stopped() {
            return Ok(None);
        }
        let n = (source.table_at - done).min(CHUNK as u64) as usize;
        read_exact_at(&source.file, done, &mut buf[..n])
            .map_err(|e| FormatError::io(job.source, e))?;
        out.write_all(&buf[..n]).map_err(wrote)?;
        mac_out.update(&buf[..n]);
        mac_source.update(&buf[..n]);
        done += n as u64;
        progress(SpkStep::Writing, done, saved.bytes);
    }
    mac_source.update(&source.table);
    mac_source.update(&source.sealed_index);
    if mac_source.finalize().into_bytes()[..] != source.trailer[TRAILER_MAC] {
        return Err(FormatError::Integrity(
            "this data.spk's own seal does not fit its bytes: it is damaged or was changed by another program, so \
             nothing was saved"
                .into(),
        ));
    }
    let spool_file = spool.as_file();
    let mut from = 0u64;
    while from < spooled {
        if stopped() {
            return Ok(None);
        }
        let n = (spooled - from).min(CHUNK as u64) as usize;
        read_exact_at(spool_file, from, &mut buf[..n])
            .map_err(|e| FormatError::io(spool.path(), e))?;
        out.write_all(&buf[..n]).map_err(wrote)?;
        mac_out.update(&buf[..n]);
        from += n as u64;
        progress(SpkStep::Writing, done + from, saved.bytes);
    }
    for part in [&source.table[..], &index[..]] {
        out.write_all(part).map_err(wrote)?;
        mac_out.update(part);
    }
    let mac_out = mac_out.finalize().into_bytes();
    let mut trailer = [0u8; TRAILER];
    trailer[..4].copy_from_slice(&TRAILER_MAGIC);
    trailer[4..8].copy_from_slice(&(VERSION << 16).to_le_bytes());
    trailer[TRAILER_MAC].copy_from_slice(&mac_out);
    out.write_all(&trailer).map_err(wrote)?;
    out.as_file().sync_all().map_err(wrote)?;
    drop(spool);

    // Read back from the disk: the same MAC, an index that opens, and every changed file with the bytes it was given.
    let again = out.reopen().map_err(wrote)?;
    if again.metadata().map_err(wrote)?.len() != saved.bytes {
        return Err(FormatError::Integrity(
            "the copy is not as long as it was written: nothing was saved".into(),
        ));
    }
    let mut mac_read = hmac(&keys.header[..])?;
    let mut done = 0u64;
    while done < body {
        if stopped() {
            return Ok(None);
        }
        let n = (body - done).min(CHUNK as u64) as usize;
        read_exact_at(&again, done, &mut buf[..n]).map_err(wrote)?;
        mac_read.update(&buf[..n]);
        done += n as u64;
        progress(SpkStep::Checking, done, body);
    }
    if mac_read.finalize().into_bytes() != mac_out {
        return Err(FormatError::Integrity(
            "the copy does not read back as it was written: nothing was saved".into(),
        ));
    }
    let copy = Spk::open(&out_path, keys, again)?;
    let by_hash: HashMap<u64, &Record> = copy.records.iter().map(|r| (r.hash, r)).collect();
    for p in &packed {
        let read = by_hash
            .get(&u64_at(&p.record, 0))
            .ok_or_else(|| {
                FormatError::Integrity("the copy lacks a changed file: nothing was saved".into())
            })
            .and_then(|r| copy.read_record(r))?;
        if crate::crypto::sha256(&read) != p.sha256 {
            return Err(FormatError::Integrity(
                "a changed file does not read back from the copy as it was given: nothing was saved".into(),
            ));
        }
    }
    drop(copy);
    if stopped() {
        return Ok(None);
    }
    out.persist(job.dest)
        .map_err(|e| FormatError::io(job.dest, e.error))?;
    Ok(Some(saved))
}

#[cfg(test)]
#[path = "write_tests.rs"]
pub(super) mod tests;
