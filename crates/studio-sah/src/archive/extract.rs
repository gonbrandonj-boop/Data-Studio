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

use crate::error::{FormatError, Result, TriedAgain};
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
    let under = studio_base::disk::relative(&decode_ansi(&options.strip_root));
    let path = path.strip_prefix(&under).unwrap_or(&path);
    // shortcut: Unicode lower case stands for NTFS's fold of names; a pair only NTFS folds is counted as there already.
    let key = path.to_string_lossy().to_lowercase();
    if let Some(other) = made.get(&key) {
        return Err(FormatError::invalid(format!(
            "{}: another file of this extraction has the same Windows name, {other}",
            pack.display_name(i)
        )));
    }
    let target = studio_base::disk::below(root, path);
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
    persist_new(written(parent, target, bytes, false)?, target)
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
    let parent = folder_of(target)?;
    persist(written(parent, target, bytes, false)?, target).map(drop)
}

/// The folder `target` is written in, made when it is not there.
fn folder_of(target: &Path) -> Result<&Path> {
    let parent = target
        .parent()
        .ok_or_else(|| FormatError::invalid(format!("{}: no parent folder", target.display())))?;
    std::fs::create_dir_all(parent).map_err(|e| FormatError::io(parent, e))?;
    Ok(parent)
}

/// How many times a file is put in its place when that fails (another program holds it a moment), and the wait
/// before each next try.
pub const REPLACE_TRIES: u32 = 5;
const REPLACE_WAIT: std::time::Duration = std::time::Duration::from_millis(150);

/// What the temporary file of a checked save ends in: `<file>.<random>.saving`, so one a stopped save left is known
/// for what it is ([`unfinished`]).
const SAVING: &str = ".saving";
/// How many random letters and digits a temporary file's name is given.
const RANDOM_LEN: usize = 6;

/// A save that did not happen: why, and whether the file is as it was before it (false only when the new file was in
/// its place, failed there, and what was there before could not be put back).
#[derive(Debug)]
pub struct NotSaved {
    pub why: FormatError,
    pub as_it_was: bool,
}

impl From<FormatError> for NotSaved {
    fn from(why: FormatError) -> Self {
        Self {
            why,
            as_it_was: true,
        }
    }
}

/// As [`write_atomically`], with the new file checked on both sides of the rename: written under its temporary name
/// and flushed, it is read again, must hold `bytes`, and must pass `check`; in `target`'s place it is read once more
/// and must pass again. One that fails before the rename is removed; one that fails after it gives its place back to
/// what was there. A temporary file an earlier save of `target` left when the program stopped is removed first. How
/// many tries the rename took ([`REPLACE_TRIES`] at most).
pub fn write_checked(
    target: &Path,
    bytes: &[u8],
    check: impl Fn(&[u8]) -> Result<()>,
) -> std::result::Result<u32, NotSaved> {
    let parent = folder_of(target)?;
    clear_unfinished(target)?;
    let old = read_if_there(target)?;
    let temp = staged(parent, target, bytes, &check)?;
    put(temp, target, bytes, old.as_deref(), &check)
}

/// What [`write_kept`] kept of the file it replaced.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// `target` held these very bytes already: nothing was written.
    pub same: bool,
    /// `<target>.orig`, and whether this save made it (else one was there, and it is as it was).
    pub orig: Option<(PathBuf, bool)>,
    /// `<target>.bak`: what `target` held before this save.
    pub bak: Option<PathBuf>,
    /// How many tries putting the new file in place took.
    pub tries: u32,
    /// What the file held and the backups made of it, for [`Kept::take_back`]; `None` when no file was there.
    was: Option<(Vec<u8>, Backups)>,
}

impl Kept {
    /// Undoes the save of `target` this came from, for a save of several files one of which was not saved: `target`
    /// holds what it held again (or goes), and then its backups are taken back. What could not be, in words.
    pub fn take_back(self, target: &Path) -> Option<String> {
        if self.same {
            return None;
        }
        match self.was {
            None => gone(target).err().map(|e| e.to_string()),
            Some((old, backups)) => match write_atomically(target, &old) {
                Ok(()) => backups.take_back(),
                // Its backup is then the only place that holds it: it stays.
                Err(e) => Some(format!(
                    "{e}; what it held is kept as {}",
                    backups.bak.display()
                )),
            },
        }
    }
}

/// `path` removed; one that is not there is no failure.
fn gone(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(FormatError::io(path, e)),
        _ => Ok(()),
    }
}

/// [`write_checked`] over a file that is kept: once the new file is written and passed under its temporary name,
/// what `target` held goes to `<target>.bak`, and to `<target>.orig` when none is there yet ([`keep_backups`]); then
/// the new file takes its place. A save that fails takes both back, so the folder is as it was. A `target` that
/// holds `bytes` already is left alone, with its backups.
pub fn write_kept(
    target: &Path,
    bytes: &[u8],
    check: impl Fn(&[u8]) -> Result<()>,
) -> std::result::Result<Kept, NotSaved> {
    let parent = folder_of(target)?;
    clear_unfinished(target)?;
    let Some(old) = read_if_there(target)? else {
        let temp = staged(parent, target, bytes, &check)?;
        let tries = put(temp, target, bytes, None, &check)?;
        return Ok(Kept {
            tries,
            ..Kept::default()
        });
    };
    if old == bytes {
        return Ok(Kept {
            same: true,
            ..Kept::default()
        });
    }
    // The new file first: one that cannot be written, or does not pass, never moves the `.bak` on.
    let temp = staged(parent, target, bytes, &check)?;
    let backups = keep_backups(target, &old, &old)?;
    match put(temp, target, bytes, Some(&old), &check) {
        Ok(tries) => Ok(Kept {
            same: false,
            orig: Some((backups.orig.clone(), backups.made)),
            bak: Some(backups.bak.clone()),
            tries,
            was: Some((old, backups)),
        }),
        Err(e) if e.as_it_was => Err(backups.undo(e.why).into()),
        // The file is not as it was: the backups just made are what is left of it.
        Err(e) => Err(NotSaved {
            why: FormatError::invalid(format!(
                "{}; what it held before is kept as {}",
                e.why,
                backups.bak.display()
            )),
            as_it_was: false,
        }),
    }
}

/// The `.orig` and `.bak` one save keeps ([`keep_backups`]).
#[derive(Debug, PartialEq, Eq)]
pub struct Backups {
    pub orig: PathBuf,
    /// This save made `orig`.
    pub made: bool,
    pub bak: PathBuf,
    /// What `bak` held before this save.
    bak_was: Option<Vec<u8>>,
}

/// Keeps `<target>.orig` and `<target>.bak` beside where `target` is or would be: `first` as the `.orig` only when
/// none is there (made once, never written over), `previous` as the `.bak` in the place of the one before.
pub fn keep_backups(target: &Path, first: &[u8], previous: &[u8]) -> Result<Backups> {
    let beside = |end: &str| {
        let mut name = target.file_name().unwrap_or_default().to_os_string();
        name.push(end);
        target.with_file_name(name)
    };
    let (orig, bak) = (beside(".orig"), beside(".bak"));
    let bak_was = read_if_there(&bak)?;
    let made = write_new(&orig, first)?;
    let kept = Backups {
        orig,
        made,
        bak,
        bak_was,
    };
    match write_atomically(&kept.bak, previous) {
        Ok(()) => Ok(kept),
        Err(why) => Err(kept.undo(why)),
    }
}

impl Backups {
    /// Takes the backups of a save that failed back: an `.orig` it made goes, and the `.bak` holds what it held (or
    /// goes). What could not be taken back, in words.
    pub fn take_back(self) -> Option<String> {
        let mut left = Vec::new();
        if self.made
            && let Err(e) = gone(&self.orig)
        {
            left.push(e.to_string());
        }
        let back = match &self.bak_was {
            Some(was) => write_atomically(&self.bak, was),
            None => gone(&self.bak),
        };
        if let Err(e) = back {
            left.push(e.to_string());
        }
        (!left.is_empty()).then(|| left.join("; "))
    }

    /// [`Backups::take_back`]: `why`, with what could not be taken back.
    fn undo(self, why: FormatError) -> FormatError {
        match self.take_back() {
            None => why,
            Some(left) => FormatError::invalid(format!(
                "{why}; a backup made for this save could not be taken back ({left})"
            )),
        }
    }
}

/// The temporary files a save of `target` left beside it when the program stopped before the rename: none of them
/// is `target`, which is whole either way. A folder that is not there holds none; one that cannot be listed is a
/// failure, never "none".
pub fn unfinished(target: &Path) -> Result<Vec<PathBuf>> {
    let name = target.file_name().and_then(|n| n.to_str());
    let (Some(folder), Some(name)) = (target.parent(), name) else {
        return Ok(Vec::new());
    };
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(FormatError::io(folder, e)),
    };
    let ours = |file: &str| {
        // `<name>.<random>.saving`, the random part the six letters and digits a temporary name is given: never the
        // temporary file of `<name>.bak`, nor a file of the user's that only ends alike.
        let middle = file.strip_prefix(name)?.strip_prefix('.')?;
        let middle = middle.strip_suffix(SAVING)?;
        (middle.len() == RANDOM_LEN && middle.bytes().all(|b| b.is_ascii_alphanumeric()))
            .then_some(())
    };
    let mut left = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| FormatError::io(folder, e))?;
        if entry.file_name().to_str().and_then(ours).is_some() {
            left.push(entry.path());
        }
    }
    Ok(left)
}

/// Removes them ([`unfinished`]); how many there were.
pub fn clear_unfinished(target: &Path) -> Result<usize> {
    let left = unfinished(target)?;
    for file in &left {
        match std::fs::remove_file(file) {
            // Gone already: another reading of the folder removed it meanwhile.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(FormatError::io(file, e));
            }
            _ => {}
        }
    }
    Ok(left.len())
}

/// What `path` holds, `None` when no file is there; one that cannot be read (another program holds it) is tried again
/// as a file put in its place is.
fn read_if_there(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut found = None;
    retried((), |()| match std::fs::read(path) {
        Ok(bytes) => {
            found = Some(bytes);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err((e, ())),
    })
    .map_err(|e| FormatError::io(path, e))?;
    Ok(found)
}

/// What a checked save's new file must be when it is read again: `bytes`, and what `check` takes.
fn passes(
    bytes: &[u8],
    check: &dyn Fn(&[u8]) -> Result<()>,
    back: &[u8],
    place: &str,
) -> Result<()> {
    if back != bytes {
        return Err(FormatError::invalid(format!(
            "read again {place}, the new file holds other bytes than were saved"
        )));
    }
    check(back)
}

/// The first half of [`write_checked`]: `bytes` under `target`'s temporary name in `parent`, flushed, read again and
/// passed. One that fails is removed, and nothing else was touched.
fn staged(
    parent: &Path,
    target: &Path,
    bytes: &[u8],
    check: &dyn Fn(&[u8]) -> Result<()>,
) -> Result<tempfile::NamedTempFile> {
    let temp = written(parent, target, bytes, true)?;
    let back = std::fs::read(temp.path()).map_err(|e| FormatError::io(temp.path(), e))?;
    passes(bytes, check, &back, "before it took its place")?;
    Ok(temp)
}

/// The second half: `temp` ([`staged`]) put in `target`'s place and read once more there; one that fails there gives
/// the place back to `old`, what `target` held.
fn put(
    temp: tempfile::NamedTempFile,
    target: &Path,
    bytes: &[u8],
    old: Option<&[u8]>,
    check: &dyn Fn(&[u8]) -> Result<()>,
) -> std::result::Result<u32, NotSaved> {
    let tries = persist(temp, target)?;
    let mut now = Vec::new();
    let read = retried((), |()| {
        now = std::fs::read(target).map_err(|e| (e, ()))?;
        Ok(())
    });
    let Err(why) = read
        .map_err(|e| FormatError::io(target, e))
        .and_then(|_| passes(bytes, check, &now, "in its place"))
    else {
        return Ok(tries);
    };
    let back = match old {
        Some(old) => write_atomically(target, old),
        None => gone(target),
    };
    Err(match back {
        Ok(()) => NotSaved {
            why: FormatError::invalid(format!("{why}; so what was there before was put back")),
            as_it_was: true,
        },
        Err(e) => NotSaved {
            why: FormatError::invalid(format!(
                "{why}; and what was there before could not be put back ({e})"
            )),
            as_it_was: false,
        },
    })
}

#[cfg(test)]
std::thread_local! {
    /// How many more files a test's disk takes before it is full.
    pub(crate) static ROOM_FOR: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    /// A test's file held by another program: the file name, and how many more times putting a file in its place
    /// fails.
    pub(crate) static HELD: std::cell::Cell<(&'static str, u32)> = const { std::cell::Cell::new(("", 0)) };
}

/// `bytes` in a temporary file in `folder`, flushed; with `saving`, one named as a checked save's ([`SAVING`]).
fn written(
    folder: &Path,
    target: &Path,
    bytes: &[u8],
    saving: bool,
) -> Result<tempfile::NamedTempFile> {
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
    let made = match (saving, target.file_name()) {
        (true, Some(name)) => {
            let mut prefix = name.to_os_string();
            prefix.push(".");
            (tempfile::Builder::new().prefix(&prefix).suffix(SAVING)).tempfile_in(folder)
        }
        _ => tempfile::NamedTempFile::new_in(folder),
    };
    let mut temp = made.map_err(|e| FormatError::io(folder, e))?;
    // The temporary file's own path: an error here is not about `target`, which is only replaced by the rename.
    let at = temp.path().to_path_buf();
    temp.write_all(bytes).map_err(|e| FormatError::io(&at, e))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| FormatError::io(&at, e))?;
    Ok(temp)
}

/// Whether `e` may be another program holding the file a moment: the one failure another try can get past. Windows
/// refuses a file that may not be written (read-only, or no right to its folder) in the same way, so the words of the
/// last try name both.
fn is_held(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied || crate::error::in_use(e)
}

/// `step` tried until it passes, while its failure is a held file ([`is_held`]): [`REPLACE_TRIES`] times at most and
/// [`REPLACE_WAIT`] apart. What it works on goes into each try and comes back from one that failed. How many tries
/// it took, else the failure: any other kind at once and as it is, the last of a held file saying it was tried again.
fn retried<T>(
    mut held: T,
    mut step: impl FnMut(T) -> std::result::Result<(), (std::io::Error, T)>,
) -> std::io::Result<u32> {
    let mut tries = 1;
    loop {
        match step(held) {
            Ok(()) => return Ok(tries),
            Err((e, _)) if !is_held(&e) => return Err(e),
            Err((e, _)) if tries >= REPLACE_TRIES => {
                return Err(std::io::Error::new(
                    e.kind(),
                    TriedAgain {
                        last: e,
                        tries: REPLACE_TRIES,
                    },
                ));
            }
            Err((_, back)) => {
                held = back;
                tries += 1;
                std::thread::sleep(REPLACE_WAIT);
            }
        }
    }
}

/// `from` renamed to `to`, tried again as a file put in its place is ([`REPLACE_TRIES`]).
pub fn rename_retried(from: &Path, to: &Path) -> std::io::Result<()> {
    retried((), |()| {
        studio_base::share::replace(from, to).map_err(|e| (e, ()))
    })
    .map(drop)
}

/// The temporary file renamed over `target`, tried again when that fails; how many tries it took.
fn persist(temp: tempfile::NamedTempFile, target: &Path) -> Result<u32> {
    let put = |temp: tempfile::NamedTempFile| {
        #[cfg(test)]
        {
            let (name, left) = HELD.get();
            if left > 0 && target.file_name().is_some_and(|n| n == name) {
                HELD.set((name, left - 1));
                return Err((std::io::ErrorKind::PermissionDenied.into(), temp));
            }
        }
        if let Err(e) = studio_base::share::replaceable(target) {
            return Err((e, temp));
        }
        (temp.persist(target).map(drop)).map_err(|e| (e.error, e.file))
    };
    retried(temp, put).map_err(|e| FormatError::io(target, e))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod checked_tests {
    use super::*;

    /// The names in `dir`, in order.
    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<_> = (std::fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        all.sort();
        all
    }

    fn no(_: &[u8]) -> Result<()> {
        Err(FormatError::invalid("not a map"))
    }

    fn yes(_: &[u8]) -> Result<()> {
        Ok(())
    }

    #[test]
    fn a_new_file_that_fails_its_check_takes_no_files_place_and_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        // Nothing there yet: a refused file leaves the folder empty.
        let why = write_checked(&target, b"new", no).unwrap_err();
        assert_eq!(why.why.to_string(), "not a map");
        assert!(why.as_it_was && names(dir.path()).is_empty());
        // A file there: it stays, byte for byte, and no temporary file or backup is left beside it.
        std::fs::write(&target, b"good").unwrap();
        for kept in [false, true] {
            let check = |back: &[u8]| {
                assert_eq!(back, b"bad", "the check is given the bytes read again");
                no(back)
            };
            let why = match kept {
                true => write_kept(&target, b"bad", check).unwrap_err(),
                false => write_checked(&target, b"bad", check).unwrap_err(),
            };
            assert!(why.as_it_was);
            assert_eq!(std::fs::read(&target).unwrap(), b"good");
            assert_eq!(names(dir.path()), ["map.wld"]);
        }
        // One that passes takes its place.
        assert_eq!(write_checked(&target, b"better", yes).unwrap(), 1);
        assert_eq!(std::fs::read(&target).unwrap(), b"better");
        assert_eq!(names(dir.path()), ["map.wld"]);
    }

    #[test]
    fn a_kept_save_makes_the_orig_once_and_the_bak_each_time() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        let (orig, bak) = (
            dir.path().join("map.wld.orig"),
            dir.path().join("map.wld.bak"),
        );
        // Nothing there: nothing to keep.
        let first = write_kept(&target, b"one", yes).unwrap();
        assert_eq!((first.orig, first.bak, first.tries), (None, None, 1));
        assert_eq!(names(dir.path()), ["map.wld"]);
        // Over it: the file that was there is the .orig and the .bak.
        let second = write_kept(&target, b"two", yes).unwrap();
        assert_eq!(second.orig, Some((orig.clone(), true)));
        assert_eq!(second.bak, Some(bak.clone()));
        assert_eq!(
            names(dir.path()),
            ["map.wld", "map.wld.bak", "map.wld.orig"]
        );
        assert_eq!(std::fs::read(&orig).unwrap(), b"one");
        assert_eq!(std::fs::read(&bak).unwrap(), b"one");
        // Again: the .orig is as it was, the .bak is the save before.
        let third = write_kept(&target, b"three", yes).unwrap();
        assert_eq!(third.orig, Some((orig.clone(), false)));
        assert_eq!(std::fs::read(&orig).unwrap(), b"one");
        assert_eq!(std::fs::read(&bak).unwrap(), b"two");
        assert_eq!(std::fs::read(&target).unwrap(), b"three");
        // The same bytes again: nothing is written, so the .bak is not lost to a second click.
        let same = write_kept(&target, b"three", yes).unwrap();
        assert!(same.same && same.bak.is_none());
        assert_eq!(std::fs::read(&bak).unwrap(), b"two");
    }

    /// The target with `good`, a save of `bad` that must fail: the bytes and the folder are as they were.
    fn refused(dir: &Path, save: impl FnOnce(&Path) -> NotSaved) -> NotSaved {
        let target = dir.join("map.wld");
        std::fs::write(&target, b"good").unwrap();
        let before = names(dir);
        let why = save(&target);
        assert!(why.as_it_was, "{}", why.why);
        assert_eq!(std::fs::read(&target).unwrap(), b"good");
        assert_eq!(names(dir), before, "{}", why.why);
        why
    }

    #[test]
    fn a_replacement_that_fails_every_try_leaves_the_file_and_no_backup() {
        let dir = tempfile::tempdir().unwrap();
        HELD.set(("map.wld", u32::MAX));
        let why = refused(dir.path(), |t| write_kept(t, b"new", yes).unwrap_err());
        HELD.set(("", 0));
        let words = why.why.to_string();
        assert!(words.contains("5 tries were made"), "{words}");
        // With backups of earlier saves beside it: they are as they were too.
        std::fs::write(dir.path().join("map.wld.orig"), b"first").unwrap();
        std::fs::write(dir.path().join("map.wld.bak"), b"before").unwrap();
        HELD.set(("map.wld", u32::MAX));
        refused(dir.path(), |t| write_kept(t, b"new", yes).unwrap_err());
        HELD.set(("", 0));
        assert_eq!(
            std::fs::read(dir.path().join("map.wld.orig")).unwrap(),
            b"first"
        );
        assert_eq!(
            std::fs::read(dir.path().join("map.wld.bak")).unwrap(),
            b"before"
        );
        // The backup itself held: the save is refused before the file is touched, and its .orig is taken back.
        std::fs::remove_file(dir.path().join("map.wld.orig")).unwrap();
        HELD.set(("map.wld.bak", u32::MAX));
        refused(dir.path(), |t| write_kept(t, b"new", yes).unwrap_err());
        HELD.set(("", 0));
        assert_eq!(
            std::fs::read(dir.path().join("map.wld.bak")).unwrap(),
            b"before"
        );
    }

    #[test]
    fn a_replacement_that_passes_on_a_later_try_saves_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        std::fs::write(&target, b"good").unwrap();
        HELD.set(("map.wld", 2));
        let kept = write_kept(&target, b"new", yes).unwrap();
        assert_eq!(HELD.get().1, 0);
        assert_eq!(kept.tries, 3);
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert_eq!(
            std::fs::read(dir.path().join("map.wld.bak")).unwrap(),
            b"good"
        );
        assert_eq!(
            std::fs::read(dir.path().join("map.wld.orig")).unwrap(),
            b"good"
        );
        assert_eq!(
            names(dir.path()),
            ["map.wld", "map.wld.bak", "map.wld.orig"]
        );
    }

    /// Windows refuses a rename over a file another program holds without sharing it.
    #[cfg(windows)]
    #[test]
    fn a_file_another_program_holds_is_left_as_it_is_and_saved_once_it_is_let_go() {
        use std::os::windows::fs::OpenOptionsExt;
        // Held whole (0: it cannot even be read), and held by a reader (1: it reads, and cannot be replaced).
        for sharing in [0, 1] {
            let dir = tempfile::tempdir().unwrap();
            let hold = |target: &Path| {
                (std::fs::OpenOptions::new().read(true).share_mode(sharing))
                    .open(target)
                    .unwrap()
            };
            let why = refused(dir.path(), |t| {
                let _held = hold(t);
                write_kept(t, b"new", yes).unwrap_err()
            });
            // Held whole, the words say what to close; the tries and Windows' own code stay in the error inside.
            let words = why.why.to_string();
            let FormatError::Io { source, .. } = &why.why else {
                panic!("{sharing}: {words}");
            };
            assert!(
                source.to_string().contains("5 tries were made"),
                "{sharing}: {source}"
            );
            assert!(
                crate::error::in_use(source) || crate::error::denied(source),
                "{sharing}: {source}"
            );
            let plain = words.contains("is open in another program");
            assert_eq!(plain, crate::error::in_use(source), "{sharing}: {words}");
            // Let go after the first try: a later one saves it. The one that lets go is a thread of this test's: on
            // a machine so busy that it wakes only once the last try is over, the refusal says nothing of the save,
            // and it is done again (a refused save left everything as it was). Let go in time and refused is a fault.
            const LATE_RUNS: usize = 4;
            const LATE: std::time::Duration = std::time::Duration::from_millis(20);
            let target = dir.path().join("map.wld");
            let saved = (0..LATE_RUNS).find_map(|_| {
                let held = hold(&target);
                let (kept, ended, let_go) = std::thread::scope(|s| {
                    let letting = s.spawn(move || {
                        std::thread::sleep(REPLACE_WAIT);
                        drop(held);
                        std::time::Instant::now()
                    });
                    let kept = write_kept(&target, b"new", yes);
                    let ended = std::time::Instant::now();
                    (kept, ended, letting.join().unwrap())
                });
                if let Err(why) = &kept {
                    assert!(let_go + LATE > ended, "{sharing}: {}", why.why);
                }
                kept.ok()
            });
            let Some(kept) = saved else {
                panic!("{sharing}: the file was let go too late every time");
            };
            assert_eq!(std::fs::read(&target).unwrap(), b"new", "{sharing}");
            assert_eq!(kept.bak, Some(dir.path().join("map.wld.bak")));
            assert_eq!(
                std::fs::read(dir.path().join("map.wld.bak")).unwrap(),
                b"good"
            );
            assert_eq!(
                names(dir.path()),
                ["map.wld", "map.wld.bak", "map.wld.orig"]
            );
        }
    }

    #[test]
    fn a_file_that_fails_in_its_place_gives_the_place_back() {
        let dir = tempfile::tempdir().unwrap();
        // Passes under its temporary name, fails once it is in place.
        let seen = std::cell::Cell::new(0);
        let second = |_: &[u8]| {
            seen.set(seen.get() + 1);
            if seen.get() == 2 { no(b"") } else { Ok(()) }
        };
        let why = refused(dir.path(), |t| write_kept(t, b"new", second).unwrap_err());
        assert!(why.why.to_string().contains("was put back"), "{}", why.why);
        assert_eq!(seen.get(), 2);
        // With nothing there before, the new file goes again.
        let fresh = dir.path().join("fresh.wld");
        seen.set(0);
        assert!(write_checked(&fresh, b"new", second).unwrap_err().as_it_was);
        assert!(!fresh.exists());
    }

    #[test]
    fn what_a_stopped_save_left_is_found_and_removed_and_the_file_is_whole() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        std::fs::write(&target, b"good").unwrap();
        // A save stopped before its rename: half a file under the temporary name. Another file's, and a backup's,
        // are not this file's.
        let left = dir.path().join("map.wld.Ab3xZ9.saving");
        std::fs::write(&left, b"ha").unwrap();
        std::fs::write(dir.path().join("map.wld.bak.Qq1.saving"), b"x").unwrap();
        std::fs::write(dir.path().join("other.wld.Qq1.saving"), b"x").unwrap();
        // Nor is a file of the user's that only ends alike.
        std::fs::write(dir.path().join("map.wld.old.saving"), b"mine").unwrap();
        assert_eq!(unfinished(&target).unwrap(), std::slice::from_ref(&left));
        assert_eq!(std::fs::read(&target).unwrap(), b"good");
        assert_eq!(clear_unfinished(&target).unwrap(), 1);
        assert!(unfinished(&target).unwrap().is_empty());
        assert_eq!(
            names(dir.path()),
            [
                "map.wld",
                "map.wld.bak.Qq1.saving",
                "map.wld.old.saving",
                "other.wld.Qq1.saving"
            ]
        );
        // A folder that is not there holds none.
        assert!(
            unfinished(&dir.path().join("no").join("map.wld"))
                .unwrap()
                .is_empty()
        );
        // The next save removes one too, and its own temporary file is named the same way.
        std::fs::write(&left, b"ha").unwrap();
        let seen = std::cell::RefCell::new(Vec::new());
        write_checked(&target, b"new", |_| {
            seen.borrow_mut().push(unfinished(&target).unwrap().len());
            Ok(())
        })
        .unwrap();
        // The first check: the save's own temporary file alone, not the stopped one's. The second: none.
        assert_eq!(*seen.borrow(), [1, 0]);
        assert!(unfinished(&target).unwrap().is_empty());
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
    }

    #[test]
    fn a_new_file_that_does_not_pass_never_reaches_the_backups() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        std::fs::write(&target, b"good").unwrap();
        // A `.bak` no save could write: the save is refused for its own file before it gets there.
        std::fs::create_dir(dir.path().join("map.wld.bak")).unwrap();
        let why = write_kept(&target, b"new", no).unwrap_err();
        assert_eq!(why.why.to_string(), "not a map");
        assert_eq!(names(dir.path()), ["map.wld", "map.wld.bak"]);
        // One that passes is refused at the backup, and leaves nothing of itself.
        let why = write_kept(&target, b"new", yes).unwrap_err();
        assert!(why.as_it_was, "{}", why.why);
        assert_eq!(std::fs::read(&target).unwrap(), b"good");
        assert_eq!(names(dir.path()), ["map.wld", "map.wld.bak"]);
    }

    #[test]
    fn a_kept_save_is_taken_back_with_its_backups() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("map.wld");
        let (orig, bak) = (
            dir.path().join("map.wld.orig"),
            dir.path().join("map.wld.bak"),
        );
        // The first file ever there: taken back, it goes.
        let first = write_kept(&target, b"one", yes).unwrap();
        assert_eq!(first.take_back(&target), None);
        assert!(names(dir.path()).is_empty());
        // Over a file: taken back, the file and the folder are as they were, the .orig this save made gone.
        std::fs::write(&target, b"one").unwrap();
        let second = write_kept(&target, b"two", yes).unwrap();
        assert_eq!(second.take_back(&target), None);
        assert_eq!(std::fs::read(&target).unwrap(), b"one");
        assert_eq!(names(dir.path()), ["map.wld"]);
        // Over a file with backups of earlier saves: both hold what they held.
        write_kept(&target, b"two", yes).unwrap();
        let third = write_kept(&target, b"three", yes).unwrap();
        assert_eq!(std::fs::read(&bak).unwrap(), b"two");
        assert_eq!(third.take_back(&target), None);
        assert_eq!(std::fs::read(&target).unwrap(), b"two");
        assert_eq!(std::fs::read(&bak).unwrap(), b"one");
        assert_eq!(std::fs::read(&orig).unwrap(), b"one");
        // The same bytes saved again wrote nothing: nothing is taken back.
        let same = write_kept(&target, b"two", yes).unwrap();
        assert_eq!(same.take_back(&target), None);
        assert_eq!(std::fs::read(&target).unwrap(), b"two");
    }

    #[test]
    fn a_failure_no_other_try_gets_past_is_said_at_once_and_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let began = std::time::Instant::now();
        let why = rename_retried(&dir.path().join("none"), &dir.path().join("to")).unwrap_err();
        assert_eq!(why.kind(), std::io::ErrorKind::NotFound);
        assert!(!why.to_string().contains("tries were made"), "{why}");
        assert!(began.elapsed() < REPLACE_WAIT, "it was not tried again");
    }
}

#[cfg(test)]
mod over_tests {}
