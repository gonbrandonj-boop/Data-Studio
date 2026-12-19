//! Safe extraction of pack entries to a folder.
//!
//! Output paths come only from names that pass the entry-name rules (no drive, no `..`, no reserved device names,
//! no separators other than `\`), so an entry can never write outside the chosen folder; an entry whose folder a link
//! already there leads outside it, or into key material, fails. Each file is written to a
//! temporary name and renamed into place, and an existing file is never overwritten unless asked.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{FormatError, Result};
use crate::file_name::{decode_ansi, name_problem};
use crate::sdata::envelope;

use super::pack::ClientArchive;

/// The relative output path of entry `i`.
pub fn output_relative_path(pack: &ClientArchive, i: usize) -> Result<PathBuf> {
    let raw =
        (pack.entry_name_bytes(i)).ok_or_else(|| FormatError::invalid(format!("no entry {i}")))?;
    if let Some(problem) = name_problem(raw) {
        return Err(FormatError::invalid(format!(
            "refusing to extract {}: {}",
            decode_ansi(raw),
            windows_words(raw, problem)
        )));
    }
    let mut out = PathBuf::new();
    for part in raw.split(|&b| b == b'\\') {
        out.push(decode_ansi(part));
    }
    Ok(out)
}

/// Why Windows cannot hold the old client's name `raw`, which [`name_problem`] refused with `problem`.
fn windows_words(raw: &[u8], problem: &str) -> String {
    if let Some(&c) = raw.iter().find(|c| b"<>:\"/|?*".contains(c)) {
        return format!("Windows cannot hold a {} in a file name", char::from(c));
    }
    match problem {
        "reserved file name" => "Windows keeps one of its names for a device".to_owned(),
        "unsafe file name" => {
            "Windows cannot hold one of its names (empty, ending in a dot or a space, or over 32 folders deep)"
                .to_owned()
        }
        _ if raw.len() > 240 => "its path is over 240 bytes".to_owned(),
        _ => "its name is empty or holds a control character".to_owned(),
    }
}

/// What [`extract_entries`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractReport {
    pub written: usize,
    pub skipped_existing: usize,
    pub bytes: u64,
    pub cancelled: bool,
    /// Entries that could not be read or written, why the first one could not, and the name of each.
    pub failed: usize,
    pub first_failure: Option<String>,
    pub failed_names: Vec<String>,
    /// An old client's earlier copies of a path it holds again: not written, as the game reads the later one.
    pub shadowed: usize,
    /// Enveloped SData asked to be decrypted whose envelope does not open: written as stored.
    pub as_stored: Vec<String>,
    /// Why the extraction ended before its last entry, other than a Cancel: a full disk.
    pub stopped: Option<String>,
}

/// How [`extract_entries_with`] writes each entry.
#[derive(Debug, Clone, Default)]
pub struct ExtractOptions {
    /// A file already there is written over; else it is left and counted.
    pub overwrite: bool,
    /// The root folder every entry's name starts with, left out of the paths written: an EP8 client's `data`.
    pub strip_root: Vec<u8>,
    /// An enveloped `.SData` is written decrypted; a plain one, and every other file, as stored.
    pub decrypt_sdata: bool,
    /// Whether a folder, as Windows resolves it, is key material by the caller's rule, which this crate cannot
    /// see; an entry whose folder is fails, and nothing is written for it. `None`: no folder is.
    pub key_material: Option<fn(&Path) -> bool>,
}

impl ExtractOptions {
    /// Each entry as stored, over a file already there when `overwrite`.
    pub fn overwrite(overwrite: bool) -> Self {
        Self {
            overwrite,
            ..Self::default()
        }
    }
}

/// Extracts `indices` into `root`. `progress(done, total)` runs after each entry; `cancel` stops between entries. An
/// entry that fails is counted and named, and the rest go on; a full disk ends the extraction ([`ExtractReport::stopped`]).
pub fn extract_entries_with(
    pack: &ClientArchive,
    indices: &[usize],
    root: &Path,
    options: &ExtractOptions,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> Result<ExtractReport> {
    std::fs::create_dir_all(root).map_err(|e| FormatError::io(root, e))?;
    // The long form (`\\?\`) writes a path past Windows' 260 characters whole; every name part is checked already.
    let root = std::fs::canonicalize(root).map_err(|e| FormatError::io(root, e))?;
    let mut report = ExtractReport::default();
    let mut made = HashMap::new();
    for (done, &i) in indices.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        if pack.is_shadowed(i) {
            report.shadowed += 1;
            progress(done + 1, indices.len());
            continue;
        }
        match extract_one(pack, i, &root, options, &mut made) {
            Ok(Wrote::File(bytes, as_stored)) => {
                report.written += 1;
                report.bytes += bytes;
                if as_stored {
                    report.as_stored.push(pack.display_name(i));
                }
            }
            Ok(Wrote::There) => report.skipped_existing += 1,
            Err(e) => {
                report.failed += 1;
                report.first_failure.get_or_insert_with(|| e.to_string());
                report.failed_names.push(pack.display_name(i));
                if let FormatError::Io { source, .. } = &e
                    && source.kind() == std::io::ErrorKind::StorageFull
                {
                    report.stopped = Some(e.to_string());
                    break;
                }
            }
        }
        progress(done + 1, indices.len());
    }
    Ok(report)
}

/// What [`extract_one`] did.
enum Wrote {
    /// The bytes written, and whether an envelope asked to be opened was written as stored.
    File(u64, bool),
    /// A file is there already.
    There,
}

/// Writes entry `i` under `root`, or leaves the file already there. `made` holds the files this extraction wrote, by
/// the name Windows knows them by, with the entry's name.
fn extract_one(
    pack: &ClientArchive,
    i: usize,
    root: &Path,
    options: &ExtractOptions,
    made: &mut HashMap<String, String>,
) -> Result<Wrote> {
    let path = output_relative_path(pack, i)?;
    let under = PathBuf::from(decode_ansi(&options.strip_root));
    let path = path.strip_prefix(&under).unwrap_or(&path);
    // shortcut: Unicode lower case stands for NTFS's fold of names; a pair only NTFS folds is counted as there already.
    let key = path.to_string_lossy().to_lowercase();
    if let Some(other) = made.get(&key) {
        return Err(FormatError::invalid(format!(
            "{}: another file of this extraction has the same Windows name, {other}",
            pack.display_name(i)
        )));
    }
    let target = root.join(path);
    // A link already in the folder never leads an entry outside it, nor into key material.
    if !leads_inside(root, &target, options.key_material) {
        return Err(FormatError::invalid(format!(
            "{}: its folder leads, through a link, outside the extraction folder or into a folder holding key \
             material, so nothing was written for it",
            pack.display_name(i)
        )));
    }
    if !options.overwrite && target.exists() {
        return Ok(Wrote::There);
    }
    let mut bytes = pack.read_entry(i)?;
    let sdata = target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sdata"));
    let mut as_stored = false;
    if options.decrypt_sdata && sdata && envelope::is_enveloped(&bytes) {
        // The legacy envelope, else Episode 8's `DB*` one; one that opens neither way is written as it is.
        match envelope::open(&bytes).or_else(|_| envelope::open_db(&bytes)) {
            Ok(plain) => bytes = plain,
            Err(_) => as_stored = true,
        }
    }
    if options.overwrite {
        write_atomically(&target, &bytes)?;
    } else if !write_new(&target, &bytes)? {
        return Ok(Wrote::There);
    }
    made.insert(key, pack.display_name(i));
    Ok(Wrote::File(bytes.len() as u64, as_stored))
}

/// Whether the folder `target` is written in lies, as Windows resolves it, in `root` (resolved already) and is no
/// key material by `key_material`: its nearest folder that is there, resolved, then the folders still to be made. A
/// link that leads nowhere does not.
fn leads_inside(root: &Path, target: &Path, key_material: Option<fn(&Path) -> bool>) -> bool {
    let Some(folder) = target.parent() else {
        return false;
    };
    let mut to_make = Vec::new();
    for at in folder.ancestors() {
        match std::fs::symlink_metadata(at) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match at.file_name() {
                Some(name) => to_make.push(name),
                None => return false,
            },
            Err(_) => return false,
            Ok(_) => {
                let Ok(real) = std::fs::canonicalize(at) else {
                    return false;
                };
                let real = to_make
                    .iter()
                    .rev()
                    .fold(real, |path, name| path.join(name));
                return real.starts_with(root) && !key_material.is_some_and(|is_key| is_key(&real));
            }
        }
    }
    false
}

/// [`write_atomically`], never over a file (the rename itself refuses one): false when one is there.
pub fn write_new(target: &Path, bytes: &[u8]) -> Result<bool> {
    let parent = target
        .parent()
        .ok_or_else(|| FormatError::invalid(format!("{}: no parent folder", target.display())))?;
    std::fs::create_dir_all(parent).map_err(|e| FormatError::io(parent, e))?;
    persist_new(written(parent, target, bytes)?, target)
}

fn persist_new(temp: tempfile::NamedTempFile, target: &Path) -> Result<bool> {
    match temp.persist_noclobber(target) {
        Ok(_) => Ok(true),
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(FormatError::io(target, e.error)),
    }
}

/// Writes `bytes` beside `target` under a temporary name, then renames it into place.
pub fn write_atomically(target: &Path, bytes: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| FormatError::invalid(format!("{}: no parent folder", target.display())))?;
    std::fs::create_dir_all(parent).map_err(|e| FormatError::io(parent, e))?;
    persist(written(parent, target, bytes)?, target)
}

/// As [`write_atomically`], with the new file checked before it takes `target`'s place: written under its temporary
/// name and flushed, it is read again, must hold `bytes`, and must pass `check`. One that fails is removed, and
/// `target` is as it was.
pub fn write_checked(
    target: &Path,
    bytes: &[u8],
    check: impl FnOnce(&[u8]) -> Result<()>,
) -> Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| FormatError::invalid(format!("{}: no parent folder", target.display())))?;
    std::fs::create_dir_all(parent).map_err(|e| FormatError::io(parent, e))?;
    let temp = written(parent, target, bytes)?;
    let back = std::fs::read(temp.path()).map_err(|e| FormatError::io(target, e))?;
    if back != bytes {
        return Err(FormatError::invalid(
            "read again, the new file holds other bytes than were saved",
        ));
    }
    check(&back)?;
    persist(temp, target)
}

#[cfg(test)]
std::thread_local! {
    /// How many more files a test's disk takes before it is full.
    pub(crate) static ROOM_FOR: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// `bytes` in a temporary file in `folder`.
fn written(folder: &Path, target: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    #[cfg(test)]
    if let Some(room) = ROOM_FOR.get() {
        ROOM_FOR.set(room.checked_sub(1));
        if room == 0 {
            return Err(FormatError::io(
                target,
                std::io::ErrorKind::StorageFull.into(),
            ));
        }
    }
    let mut temp =
        tempfile::NamedTempFile::new_in(folder).map_err(|e| FormatError::io(folder, e))?;
    temp.write_all(bytes)
        .map_err(|e| FormatError::io(target, e))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| FormatError::io(target, e))?;
    Ok(temp)
}

fn persist(temp: tempfile::NamedTempFile, target: &Path) -> Result<()> {
    temp.persist(target)
        .map_err(|e| FormatError::io(target, e.error))?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod checked_tests {
    use super::*;

    #[test]
    fn a_new_file_that_fails_its_check_takes_no_files_place_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        let names = || -> Vec<_> {
            let mut all: Vec<_> = (std::fs::read_dir(dir.path()).unwrap())
                .map(|e| e.unwrap().file_name())
                .collect();
            all.sort();
            all
        };
        // Nothing there yet: a refused file leaves the folder empty.
        let why = write_checked(&target, b"new", |_| Err(FormatError::invalid("not a map")));
        assert_eq!(why.unwrap_err().to_string(), "not a map");
        assert!(names().is_empty());
        // A file there: it stays, byte for byte, and no temporary file is left beside it.
        std::fs::write(&target, b"good").unwrap();
        let why = write_checked(&target, b"bad", |back| {
            assert_eq!(back, b"bad", "the check is given the bytes read again");
            Err(FormatError::invalid("not a map"))
        });
        assert!(why.is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"good");
        assert_eq!(names(), ["map.wld"]);
        // One that passes takes its place.
        write_checked(&target, b"better", |_| Ok(())).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"better");
        assert_eq!(names(), ["map.wld"]);
    }
}

#[cfg(test)]
mod over_tests {}
