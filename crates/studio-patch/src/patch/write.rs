//! Writing a new patch, its update.saf sealed through its server's recipes when it has them (P2-A2b): each
//! file by a recipe for entries, the whole of update.saf by a recipe for a whole data.saf, or both.

use std::fs::File;
use std::io::{BufWriter, Seek as _, SeekFrom, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use super::zip::{self, CENTRAL_LEN, Crc, END_LEN, LOCAL_CRC, LOCAL_LEN};
use super::{Patch, SAF, SAH, refused, stopped};
use crate::error::{FormatError, Result};
use crate::file_name::decode_ansi;
use crate::fileio::read_exact_at;
use crate::sah::build::{PIECE, Sink, Step, Written};
use crate::sah::encryption::doc::Target;
use crate::sah::encryption::saf::{EntryAt, SafCrypt};
use crate::sah::saf_store::{MemSaf, RawSaf};
use crate::sah::{Folder, Sah, SahKey, name_text};

/// Writes the patch of `index` (EP4's form, laid out from 0: `sah::build::of_files`) as the new file `target`, Stored,
/// dated `at` (`2026-12-11 14.05.33`): `update.sah`, then `update.saf` of the bytes `read` gives `sink` for each
/// file by its place in [`Sah::files`] (they must be its size). Written as a `.part` file beside `target`, read back
/// whole ([`Patch::open`]'s checks, each file's SHA-256 against the bytes given), then renamed to `target`, never over
/// a file. Refused before a byte is written: `target` is there, the index is not of that form, the patch would pass
/// 4 GiB. A failure, or a Cancel between files, leaves nothing; `progress` hears each file.
pub fn write_new(
    index: &Sah,
    target: &Path,
    at: &str,
    read: impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    cancel: &AtomicBool,
    progress: impl FnMut(Step, usize, usize),
) -> Result<Written> {
    write_new_with_keys(index, &[], target, at, read, cancel, progress)
}

/// [`write_new`] of a patch its server opens with `keys` ([`Patch::open_with_keys`]): each file sealed by their recipe
/// for entries where it is stored (the patch's update.sah then lists its stored size and place), and update.saf
/// written through their recipe for a whole data.saf. `index` lists each file's plain size. Before it is kept, the new
/// patch is opened with `keys`, and each file must open to the bytes `read` gave. Its update.sah is written plain.
/// With no recipe for a data.saf among `keys`, it is [`write_new`].
///
/// A new patch holds nothing to prove `keys` by ([`SafCrypt::proof`] asks files stored under them), and reading it back
/// uses the same ones, so a wrong key under a recipe with no tag is not noticed here: prove them on the server's client
/// first, as a save of it does. No part of the app calls this yet.
pub fn write_new_with_keys(
    index: &Sah,
    keys: &[SahKey],
    target: &Path,
    at: &str,
    mut read: impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Step, usize, usize),
) -> Result<Written> {
    let end = laid_out(index)?;
    // The least the patch can be: its plain bytes alone.
    within_4_gib(index.to_bytes()?.len() as u64, end)?;
    let folder = new_target(target)?;
    let _host = studio_script::host_scope();
    let _budget = crate::sah::encryption::Operation::begin();
    let not_written = |why: String| refused(format!("its recipe {why}, so nothing was written"));
    let sealer = SafCrypt::create(index, keys, &MemSaf::default())
        .map_err(|why| not_written(format!("does not run: {why}")))?;
    if let Some(why) = sealer.as_ref().and_then(SafCrypt::read_only_reason) {
        return Err(not_written(format!("cannot write: {why}")));
    }
    let entries = sealer.as_ref().filter(|c| c.per_entry());
    let whole = keys
        .iter()
        .any(|k| k.recipe().is_some_and(|d| d.target == Target::Saf));
    let plain_sizes: Vec<u32> = index.files().iter().map(|(_, f)| f.size).collect();
    let count = plain_sizes.len();
    let stored = match entries {
        Some(c) => match sealed_layout(index, c, &mut read, cancel)? {
            Some(stored) => stored,
            None => return Ok(stopped(0)),
        },
        None => index.clone(),
    };
    let stored_end = laid_out(&stored)?;
    let stored_files = stored.files();
    let mut plain_sums: Vec<[u8; 32]> = Vec::with_capacity(count);
    // File `i`'s bytes as update.saf stores them, given to `sink`; the SHA-256 of its plain bytes kept.
    let mut feed = |i: usize, sink: &mut Sink<'_>| -> Result<()> {
        let (name, file) = &stored_files[i];
        let mut hasher = Sha256::new();
        match entries {
            None => {
                let mut got = 0u64;
                read(i, &mut |piece: &[u8]| {
                    got += piece.len() as u64;
                    hasher.update(piece);
                    sink(piece)
                })?;
                same_size(name, got, plain_sizes[i])?;
            }
            Some(c) => {
                let plain = given(&mut read, i, name, plain_sizes[i])?;
                hasher.update(&plain);
                let at = EntryAt {
                    path: name,
                    offset: file.offset,
                    size: u64::from(file.size),
                    index: i as u64,
                    time: Some(u64::from(file.kept)),
                };
                let sealed = c
                    .seal_entry(&plain, at)
                    .map_err(|why| unsealed(name, &why))?;
                if sealed.bytes.len() as u64 != u64::from(file.size) {
                    return Err(unsealed(name, "it sealed to another size the second time"));
                }
                sink(&sealed.bytes)?;
            }
        }
        plain_sums.push(hasher.finalize().into());
        Ok(())
    };
    // Through a recipe for the whole file, update.saf is made first, in a temporary file beside the patch.
    let body = match whole {
        true => match sealed_body(
            &stored,
            keys,
            folder,
            count,
            &mut feed,
            cancel,
            &mut progress,
        )? {
            Some(body) => Some(body),
            None => return Ok(stopped(0)),
        },
        false => None,
    };
    let saf_len = match &body {
        Some(b) => b
            .as_file()
            .metadata()
            .map_err(|e| FormatError::io(b.path(), e))?
            .len(),
        None => stored_end,
    };
    let sah = stored.to_bytes()?;
    within_4_gib(sah.len() as u64, saf_len)?;
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |e| FormatError::io(&path, e)
    };
    let name = target.file_name().unwrap_or_default();
    let mut temp = tempfile::Builder::new()
        .prefix(&format!("{}.", name.to_string_lossy()))
        .suffix(".part")
        .tempfile_in(folder)
        .map_err(io(folder))?;
    let when = zip::dos_time(at);
    let mut sah_crc = Crc::default();
    sah_crc.update(&sah);
    let mut entries_written = [
        zip::Written {
            name: SAH.as_bytes(),
            crc: sah_crc.value(),
            size: sah.len() as u32,
            local: 0,
        },
        zip::Written {
            name: SAF.as_bytes(),
            crc: 0,
            size: saf_len as u32,
            local: (LOCAL_LEN + SAH.len() as u64 + sah.len() as u64) as u32,
        },
    ];
    let part = temp.path().to_path_buf();
    {
        let mut out = BufWriter::with_capacity(PIECE, temp.as_file_mut());
        let mut put = |bytes: &[u8]| out.write_all(bytes).map_err(io(&part));
        put(&zip::local_header(&entries_written[0], when))?;
        put(&sah)?;
        put(&zip::local_header(&entries_written[1], when))?;
        let mut saf_crc = Crc::default();
        match &body {
            Some(b) => {
                let mut buf = vec![0u8; PIECE];
                let mut pos = 0u64;
                while pos < saf_len {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(stopped(count));
                    }
                    let n = (saf_len - pos).min(PIECE as u64) as usize;
                    read_exact_at(b.as_file(), pos, &mut buf[..n]).map_err(io(b.path()))?;
                    saf_crc.update(&buf[..n]);
                    put(&buf[..n])?;
                    pos += n as u64;
                }
            }
            None => {
                for i in 0..count {
                    if cancel.load(Ordering::Relaxed) {
                        return Ok(stopped(i));
                    }
                    feed(i, &mut |piece: &[u8]| {
                        saf_crc.update(piece);
                        put(piece)
                    })?;
                    progress(Step::Writing, i + 1, count);
                }
            }
        }
        entries_written[1].crc = saf_crc.value();
        let directory =
            u64::from(entries_written[1].local) + LOCAL_LEN + SAF.len() as u64 + saf_len;
        put(&zip::central(&entries_written, directory as u32, when))?;
        out.flush().map_err(io(&part))?;
    }
    drop(body);
    // update.saf's CRC-32 is known only now: it goes into its local header, written before its bytes.
    let file = temp.as_file_mut();
    file.seek(SeekFrom::Start(
        u64::from(entries_written[1].local) + LOCAL_CRC,
    ))
    .and_then(|_| file.write_all(&entries_written[1].crc.to_le_bytes()))
    .and_then(|()| file.sync_all())
    .map_err(io(&part))?;
    {
        // Opened as its server's client opens it, each file to the bytes given.
        let back = Patch::read(temp.reopen().map_err(io(&part))?, &part, keys)?;
        if back.index != stored || back.deflated {
            return Err(refused(
                "the new patch did not read back as it was written, so none was kept".to_owned(),
            ));
        }
        for (i, (name, file)) in back.index.files().iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Ok(stopped(count));
            }
            let mut hasher = Sha256::new();
            back.pieces(file, &mut |piece| {
                hasher.update(piece);
                Ok(())
            })?;
            if plain_sums.get(i) != Some(&<[u8; 32]>::from(hasher.finalize())) {
                return Err(refused(format!(
                    "{} did not read back from the new patch as written, so none was kept",
                    decode_ansi(name)
                )));
            }
            progress(Step::ReadingBack, i + 1, count);
        }
    }
    temp.persist_noclobber(target)
        .map_err(|e| FormatError::io(target, e.error))?;
    Ok(Written {
        files: count,
        bytes: end,
        cancelled: false,
    })
}

/// The end of `index`'s files; refused unless it is a patch's (EP4's form, laid out from 0).
fn laid_out(index: &Sah) -> Result<u64> {
    if index.read_only_reason().is_some()
        || index.protection.is_some()
        || index.version != 0
        || !name_text(&index.root.name).is_empty()
    {
        return Err(refused(
            "a patch is written in EP4's form (version 0, an unnamed top folder), so nothing was written".to_owned(),
        ));
    }
    let mut end = 0u64;
    for (_, file) in &index.files() {
        if file.offset != end {
            return Err(refused(
                "the patch's update.sah is not laid out from offset 0, so nothing was written"
                    .to_owned(),
            ));
        }
        end += u64::from(file.size);
    }
    Ok(end)
}

/// Refused when a patch of an index of `sah` bytes and an update.saf of `saf` would pass 4 GiB.
fn within_4_gib(sah: u64, saf: u64) -> Result<()> {
    let names = (SAH.len() + SAF.len()) as u64;
    let total = 2 * LOCAL_LEN + 2 * CENTRAL_LEN + 2 * names + END_LEN + sah + saf;
    if total > u64::from(u32::MAX) {
        return Err(refused(format!(
            "the patch would be {total} bytes: past 4 GiB a ZIP needs the ZIP64 form, which EP4's updater is not \
             known to read, so nothing was written"
        )));
    }
    Ok(())
}

/// The folder of `target`; refused when `target` is there already or is no file in a folder.
fn new_target(target: &Path) -> Result<&Path> {
    match target.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => {
            return Err(refused(format!(
                "{} is there already: a patch is never written over a file, so nothing was written",
                target.display()
            )));
        }
        Err(e) => return Err(FormatError::io(target, e)),
    }
    match (target.parent(), target.file_name()) {
        (Some(folder), Some(_)) => Ok(folder),
        _ => Err(refused(format!(
            "{} is no file in a folder",
            target.display()
        ))),
    }
}

/// Refused when `read` gave `got` bytes of `name` where the index lists `size`.
fn same_size(name: &[u8], got: u64, size: u32) -> Result<()> {
    if got == u64::from(size) {
        return Ok(());
    }
    Err(refused(format!(
        "{} gave {got} bytes where {size} were listed: it changed while the patch was written, so none was kept",
        decode_ansi(name)
    )))
}

fn unsealed(name: &[u8], why: &str) -> FormatError {
    refused(format!(
        "{} could not be sealed by its recipe ({why}), so nothing was written",
        decode_ansi(name)
    ))
}

/// The `size` bytes `read` gives of file `i` (`name`), in memory: a recipe for entries seals a file whole.
fn given(
    read: &mut impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    i: usize,
    name: &[u8],
    size: u32,
) -> Result<Vec<u8>> {
    let mut plain = Vec::new();
    plain
        .try_reserve_exact(size as usize)
        .map_err(|_| unsealed(name, "there is not the memory to hold it"))?;
    read(i, &mut |piece: &[u8]| {
        // Never more than listed: a file that grows is refused below, not held.
        if plain.len() + piece.len() <= size as usize {
            plain.extend_from_slice(piece);
        } else {
            plain.resize(size as usize + 1, 0);
        }
        Ok(())
    })?;
    same_size(name, plain.len() as u64, size)?;
    Ok(plain)
}

/// `index` with each file at the place and size the recipe for entries stores it (each sealed once to learn it, its
/// bytes not kept; sealed again with the size it made when that size keys it); none when cancelled.
fn sealed_layout(
    index: &Sah,
    crypt: &SafCrypt,
    read: &mut impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    cancel: &AtomicBool,
) -> Result<Option<Sah>> {
    let mut sizes = Vec::new();
    let mut offset = 0u64;
    for (i, (name, file)) in index.files().iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let plain = given(read, i, name, file.size)?;
        let mut size = plain.len() as u64;
        let mut stable = false;
        for _ in 0..2 {
            let at = EntryAt {
                path: name,
                offset,
                size,
                index: i as u64,
                time: Some(u64::from(file.kept)),
            };
            let sealed = crypt
                .seal_entry(&plain, at)
                .map_err(|why| unsealed(name, &why))?;
            stable = sealed.bytes.len() as u64 == size;
            size = sealed.bytes.len() as u64;
            if stable {
                break;
            }
        }
        if !stable {
            return Err(unsealed(name, "it seals to another size each time"));
        }
        let size =
            u32::try_from(size).map_err(|_| unsealed(name, "it seals to more than 4 GiB"))?;
        sizes.push((offset, size));
        offset += u64::from(size);
    }
    let mut stored = index.clone();
    let mut next = sizes.into_iter();
    place(&mut stored.root, &mut next);
    Ok(Some(stored))
}

/// Each file of `folder`, in [`Sah::files`]' order, given the next place and size.
fn place(folder: &mut Folder, next: &mut impl Iterator<Item = (u64, u32)>) {
    for file in &mut folder.files {
        if let Some((offset, size)) = next.next() {
            file.offset = offset;
            file.size = size;
        }
    }
    for child in &mut folder.folders {
        place(child, next);
    }
}

/// update.saf through the recipe for a whole data.saf among `keys`, in a temporary file in `folder` that goes when it
/// is dropped: each file's stored bytes as `feed` gives them, in order; none when cancelled.
#[allow(clippy::too_many_arguments)]
fn sealed_body(
    stored: &Sah,
    keys: &[SahKey],
    folder: &Path,
    count: usize,
    feed: &mut impl FnMut(usize, &mut Sink<'_>) -> Result<()>,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(Step, usize, usize),
) -> Result<Option<tempfile::NamedTempFile>> {
    let temp = tempfile::Builder::new()
        .prefix("update.saf.")
        .suffix(".part")
        .tempfile_in(folder)
        .map_err(|e| FormatError::io(folder, e))?;
    let at = |e| FormatError::io(temp.path(), e);
    let handle: File = temp.reopen().map_err(at)?;
    let raw = RawSaf::one(handle, temp.path()).map_err(at)?;
    let crypt = SafCrypt::create(stored, keys, &raw)
        .map_err(|why| refused(format!("its recipe for update.saf does not run: {why}")))?
        .ok_or_else(|| refused("its recipe for update.saf was not found".to_owned()))?;
    let mut pos = 0u64;
    for i in 0..count {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        feed(i, &mut |piece: &[u8]| {
            crypt
                .write(&raw, pos, piece)
                .map_err(|why| refused(format!("update.saf could not be sealed: {why}")))?;
            pos += piece.len() as u64;
            Ok(())
        })?;
        progress(Step::Writing, i + 1, count);
    }
    crypt
        .flush(&raw)
        .map_err(|why| refused(format!("update.saf could not be sealed: {why}")))?;
    raw.sync().map_err(at)?;
    Ok(Some(temp))
}
