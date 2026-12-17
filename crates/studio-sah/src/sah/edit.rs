//! Saving changes into an old client without writing over a byte it holds. New and replaced files are appended to
//! `data.saf`; the new index is written as `data.sah.new`, read back with every file it moved, and only then takes
//! `data.sah`'s place; the index from before is kept beside it as `data.sah.before-<date time>`. A failure cuts
//! `data.saf` back and removes what the save made only while `data.sah` still reads as the index the client was opened
//! with; otherwise it keeps them all and says what is on the disk. The tail is written as read and no space is reused:
//! the old bytes of a replaced or deleted file stay where they are, named by nothing.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};

use crate::crypto::sha256;
use crate::error::{FormatError, Result};
use crate::file_name::decode_ansi;
use crate::fileio::read_exact_at;

use super::edit_plan::{Planned, plan};
use super::encryption::saf::{EntryAt, SafCrypt};
use super::saf_store::{RawSaf, Store as _};
use super::{MAX_INDEX_BYTES, Sah};

#[path = "edit_anew.rs"]
mod anew;
#[path = "edit_verify.rs"]
mod verify;

/// Windows: the file is open in another program (a sharing or lock violation).
const IN_USE: [i32; 2] = [32, 33];
/// Windows: access is denied (a read-only file, or one this account may not write).
const DENIED: i32 = 5;
/// The most bytes a 32-bit offset reaches.
const FOUR_GIB: u64 = 1 << 32;

/// One change, made against the index as the client was opened. A path is a full name as [`Sah::files`] gives it:
/// folders split by `\`, the root's name first when it has one (EP8's `data`). An entry is a file's place in that list,
/// as the store numbers it. Names are bytes in the client's code page.
///
/// shortcut: a save holds every new file's bytes in memory; upgrade to reading them from their kept copies when saves
/// of several gigabytes are wanted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// A new file `path` holding `bytes`; folders on its way that are not there are made.
    Add { path: Vec<u8>, bytes: Vec<u8> },
    /// New bytes for file `entry`.
    Replace { entry: usize, bytes: Vec<u8> },
    /// File `entry` takes the name `name` in its folder.
    RenameFile { entry: usize, name: Vec<u8> },
    /// Folder `path` takes the name `name` in its folder.
    RenameFolder { path: Vec<u8>, name: Vec<u8> },
    /// File `entry` leaves the index; its bytes stay in `data.saf`.
    DeleteFile { entry: usize },
    /// Folder `path` leaves the index with everything in it.
    DeleteFolder { path: Vec<u8> },
    /// An empty folder `path`; folders on its way that are not there are made.
    CreateFolder { path: Vec<u8> },
}

/// What a save did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    /// The index from before the save, kept beside `data.sah`.
    pub kept: PathBuf,
    /// The bytes appended to `data.saf`.
    pub appended: u64,
    /// What its owner should be told of the index written: a recipe that writes data combined directly with its key,
    /// saved with key writes allowed, says so ([`super::encryption::doc::KEY_WRITES_SAVED`]).
    pub warnings: Vec<String>,
}

/// [`apply`] into a client whose encrypted index opens with one of `keys` ([`Sah::keys`] of the open client); it is
/// written back sealed with the same key.
pub fn apply_with_keys(
    sah: &Path,
    episode: Option<u32>,
    opened: &[u8; 32],
    at: &str,
    edits: &[Edit],
    keys: &[super::SahKey],
) -> Result<Saved> {
    save_keyed(sah, episode, opened, at, edits, DISK, keys)
}

/// [`apply_with_keys`], stopped when `cancel` is set before its new index takes the old one's place: data.saf is then
/// cut back and data.sah left as it was. Once the index is in place, the save is done. (A caller may instead hold
/// [`super::encryption::cancel_scope`] around [`apply_with_keys`]; this does so.)
pub fn apply_cancellable(
    sah: &Path,
    episode: Option<u32>,
    opened: &[u8; 32],
    at: &str,
    edits: &[Edit],
    keys: &[super::SahKey],
    cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<Saved> {
    let _cancel = super::encryption::cancel_scope(cancel);
    save_keyed(sah, episode, opened, at, edits, DISK, keys)
}

/// What a save is doing, as [`progress_scope`] reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SaveStage {
    /// Each file read through its recipes before anything is written, to check those the save keeps after.
    Hashing,
    /// The changed files written to data.saf, or data.saf written anew with them ([`SafCrypt::writes_anew`]).
    Writing,
    /// The new data.saf read back whole against the old one's bytes (only when it was written anew).
    CheckingCopy,
    /// Each file the save kept read back as it was before.
    CheckingFiles,
}

/// How far a save is: `done` of `total` bytes of its `stage`. Stages come in the order of [`SaveStage`], each from 0
/// up to its total; a save skips those it has no work for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveProgress {
    pub stage: SaveStage,
    pub done: u64,
    pub total: u64,
}

/// A held progress report.
type Report = std::rc::Rc<dyn Fn(SaveProgress)>;

thread_local! {
    static PROGRESS: std::cell::RefCell<Vec<Report>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Reports a save's progress to `report` while held, on this thread: hold it around [`apply`], [`apply_with_keys`]
/// or [`apply_cancellable`]. `report` is called between pieces of work, so it should return quickly.
#[cfg(test)]
#[must_use = "progress is reported only while the scope is held"]
pub fn progress_scope(report: impl Fn(SaveProgress) + 'static) -> ProgressScope {
    PROGRESS.with(|p| p.borrow_mut().push(std::rc::Rc::new(report)));
    ProgressScope {
        _thread_bound: std::marker::PhantomData,
    }
}

/// A held [`progress_scope`].
#[cfg(test)]
pub struct ProgressScope {
    _thread_bound: std::marker::PhantomData<*const ()>,
}

#[cfg(test)]
impl Drop for ProgressScope {
    fn drop(&mut self) {
        PROGRESS.with(|p| p.borrow_mut().pop());
    }
}

/// Tells the innermost [`progress_scope`], if one is held.
fn progress(stage: SaveStage, done: u64, total: u64) {
    // Taken out first, so a report that saves again (and reports) does not find it borrowed.
    let report = PROGRESS.with(|p| p.borrow().last().cloned());
    if let Some(report) = report {
        report(SaveProgress { stage, done, total });
    }
}

/// The bytes the `moved` files of `edits` take.
/// The bytes a save writes after `old_len`: each moved file's, and the zeros before each that align it.
fn written_len(
    edits: &[Edit],
    moved: &[(usize, usize)],
    files: &[(Vec<u8>, &super::SahFile)],
    old_len: u64,
) -> u64 {
    moved.last().map_or(0, |&(place, edit)| {
        files[place].1.offset + bytes_of(&edits[edit]).len() as u64 - old_len
    })
}

/// Refused once the save is cancelled ([`apply_cancellable`]).
fn not_cancelled() -> Result<()> {
    super::encryption::not_cancelled().map_err(FormatError::invalid)
}

/// How a save reads its bytes back and puts the new index in place (a test gives ones that fail).
#[derive(Clone, Copy)]
pub(super) struct Io {
    pub(super) read_at: fn(&File, u64, &mut [u8]) -> io::Result<()>,
    pub(super) rename: fn(&Path, &Path) -> io::Result<()>,
}

pub(super) const DISK: Io = Io {
    read_at: read_exact_at,
    rename: |from, to| std::fs::rename(from, to),
};

#[cfg(test)]
pub(super) fn save(
    sah: &Path,
    episode: Option<u32>,
    opened: &[u8; 32],
    at: &str,
    edits: &[Edit],
    io: Io,
) -> Result<Saved> {
    save_keyed(sah, episode, opened, at, edits, io, &[])
}

/// [`save`] into a client whose encrypted index opens with one of `keys`.
pub(super) fn save_keyed(
    sah: &Path,
    episode: Option<u32>,
    opened: &[u8; 32],
    at: &str,
    edits: &[Edit],
    io: Io,
    keys: &[super::SahKey],
) -> Result<Saved> {
    // One script host child for the whole save, however many entries its recipes seal and read back.
    let _host = studio_script::host_scope();
    // One work budget for the whole save, however many entries it seals and reads back.
    let _budget = super::encryption::Operation::begin();
    let saf_path = sah.with_extension("saf");
    // A save before this one stopped while putting its files in place: finished before data.sah is read.
    super::saf_store::finish_reseal(&saf_path).map_err(|e| FormatError::io(&saf_path, e))?;
    // Held first and alone until the save ends: no other program reads or writes it meanwhile, and no second save runs.
    // With no data.saf, its numbered parts are held, and only the last grows.
    let raw = hold_saf(&saf_path)?.reading_with(io.read_at);
    // Held for writing too, so a read-only index is found before anything is written.
    let held_index = hold(sah)?;
    let old_bytes = read_held(&held_index, sah)?;
    if sha256(&old_bytes) != *opened {
        return Err(FormatError::invalid(format!(
            "{} was changed by another program since the client was opened. Nothing was saved: open the client again.",
            shown(sah)
        )));
    }
    check_time(at)?;
    if edits.is_empty() {
        return Err(FormatError::invalid("There are no changes to save"));
    }
    let mut old = Sah::parse_for_saf(&old_bytes, keys, raw.len(), &Default::default())?;
    // A recipe for data.saf or its entries: the save writes through it, offsets in its plain bytes.
    let crypt =
        SafCrypt::attach_with_index(&old, &old_bytes, keys, &raw).map_err(FormatError::Key)?;
    old.confirm_places(&old_bytes, crypt.as_ref(), &raw);
    if let Some(why) = crypt.as_ref().and_then(SafCrypt::read_only_reason) {
        return Err(FormatError::Key(format!(
            "data.saf's recipe cannot write it: {why}. Nothing was saved."
        )));
    }
    // Past what its recipe reads lies only a partial block a killed save left: cut away before appending.
    let raw_len = crypt.as_ref().map_or(raw.len(), |c| c.used_len(&raw));
    let old_len = crypt.as_ref().map_or(raw_len, |c| c.len(&raw));
    old.check_within(old_len)?;
    let (stored, mut warnings) = match &crypt {
        Some(c) if c.per_entry() => sealed_edits(c, &old, edits, old_len)?,
        _ => (edits.to_vec(), Vec::new()),
    };
    #[allow(unused_mut)]
    let mut planned = plan(&old, &stored, old_len)?;
    #[cfg(test)]
    verify::skew(&mut planned.index, &planned.moved);
    // Every file's plain bytes as this open reads them, before a byte is written: what each file the save keeps must
    // read back as afterwards (a reference apart from the bytes the caller gives).
    let before = crypt
        .as_ref()
        .map(|c| verify::hashes(c, &raw, &old))
        .transpose()?;
    if let Some(c) = &crypt {
        verify::check_unconfirmed(c, &old, &planned.index, &planned.moved)?;
    }
    check_reach(episode, old_len, planned.end, &saf_path)?;
    // A keyed index is refused here, before anything is written.
    let (new_bytes, index_warnings) = planned.index.to_bytes_noting()?;
    for w in index_warnings {
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }
    if new_bytes.len() as u64 > MAX_INDEX_BYTES {
        return Err(FormatError::invalid(format!(
            "The new {} would be {} bytes: an index above 32 MiB is not read. Nothing was saved.",
            shown(sah),
            new_bytes.len()
        )));
    }
    let kept = with_suffix(sah, &format!(".before-{at}"));
    let mut writing = Writing {
        sah,
        saf_path,
        raw,
        crypt,
        keys,
        index: Some(held_index),
        opened,
        old_len,
        raw_len,
        edits: &stored,
        plain: edits,
        io,
        made: Vec::new(),
        anew: None,
        resealed: false,
        before,
    };
    let ran = writing.run(&old_bytes, &new_bytes, &planned, &kept);
    // What the recipe said while it wrote (a chunk sealed again under its nonce).
    for w in writing
        .crypt
        .as_ref()
        .map(SafCrypt::warnings)
        .unwrap_or_default()
    {
        if !warnings.contains(&w) {
            warnings.push(w);
        }
    }
    match ran {
        Ok(()) => Ok(Saved {
            kept,
            appended: planned.end - old_len,
            warnings,
        }),
        Err(e) => Err(writing.put_back(&e, &new_bytes)),
    }
}

/// Refuses a save that would take `data.saf` from `old_len` to `end` bytes where its game may not read:
/// Episode 4's and 5's games were never seen reading past 4 GiB, so no byte of theirs goes past it; Episode 6's and 8's
/// read past it (their samples are 4.6 and 6.6 GB). A client of an episode not known never newly passes 4 GiB, and may
/// grow on once it is past.
fn check_reach(episode: Option<u32>, old_len: u64, end: u64, saf: &Path) -> Result<()> {
    let why = match episode {
        Some(4 | 5) if end > old_len && end > FOUR_GIB => {
            "Episode 4's and 5's games were never seen reading past 4 GiB"
        }
        None if end > FOUR_GIB && old_len <= FOUR_GIB => {
            "the client's episode is not known, and only Episode 6's and 8's games are known to read past 4 GiB"
        }
        Some(4 | 5 | 6 | 8) | None => return Ok(()),
        Some(other) => {
            return Err(FormatError::invalid(format!(
                "Episode {other} is not one the studio knows. Nothing was saved."
            )));
        }
    };
    Err(FormatError::invalid(format!(
        "This save would make {} {end} bytes, past 4 GiB, and {why}. Nothing was saved.",
        shown(saf)
    )))
}

/// Refuses a time that is not digits, spaces, dots and dashes: it becomes part of a file name beside the client.
fn check_time(at: &str) -> Result<()> {
    let fits = (1..=32).contains(&at.len())
        && at
            .bytes()
            .all(|b| b.is_ascii_digit() || b" .-".contains(&b))
        && at.ends_with(|c: char| c.is_ascii_digit());
    if fits {
        Ok(())
    } else {
        Err(FormatError::invalid(format!(
            "{at:?} is not a date and time such as 2026-12-11 14.05.33. Nothing was saved."
        )))
    }
}

/// `path` opened for this save alone, for reading and writing: refused while any other program has it open, or when
/// it cannot be written.
fn hold(path: &Path) -> Result<File> {
    hold_io(path).map_err(|e| held_err(path, e))
}

fn hold_io(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(path)
}

fn held_err(path: &Path, e: io::Error) -> FormatError {
    match plain(path, &e) {
        Some(words) => FormatError::invalid(format!("{words}. Nothing was saved.")),
        None => FormatError::io(path, e),
    }
}

/// `data.saf` held as [`hold`] holds it; with no such file, each of its numbered parts.
fn hold_saf(path: &Path) -> Result<RawSaf> {
    // Written as the file it is, never through a link to another.
    match super::saf_store::not_a_link(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(held_err(path, e)),
        Ok(()) => {}
    }
    match hold_io(path) {
        Ok(file) => RawSaf::one(file, path).map_err(|e| FormatError::io(path, e)),
        Err(e) if e.kind() == ErrorKind::NotFound => match RawSaf::split(path, hold_io) {
            Ok(Some(raw)) => Ok(raw),
            Ok(None) => Err(held_err(path, e)),
            Err(e) => Err(held_err(path, e)),
        },
        Err(e) => Err(held_err(path, e)),
    }
}

/// The edits with each new or replaced file's bytes as its per-entry recipe stores them where the save puts it, and
/// what its owner should be told. A recipe keyed by the stored size seals again with the size it made, once.
fn sealed_edits(
    crypt: &SafCrypt,
    old: &Sah,
    edits: &[Edit],
    old_len: u64,
) -> Result<(Vec<Edit>, Vec<String>)> {
    let bad = |why: String| FormatError::Key(format!("{why}. Nothing was saved."));
    let first = plan(old, edits, old_len)?;
    let files = first.index.files();
    // The other edits as they are; each moved file's bytes only once sealed, one at a time.
    let mut out: Vec<Edit> = edits
        .iter()
        .map(|e| match e {
            Edit::Add { path, .. } => Edit::Add {
                path: path.clone(),
                bytes: Vec::new(),
            },
            Edit::Replace { entry, .. } => Edit::Replace {
                entry: *entry,
                bytes: Vec::new(),
            },
            other => other.clone(),
        })
        .collect();
    let mut warnings = Vec::new();
    let mut offset = old_len;
    let mut places = Vec::new();
    let align = super::edit_plan::alignment(old);
    for &(place, edit) in &first.moved {
        let path = &files[place].0;
        offset = super::edit_plan::align_up(offset, align)
            .ok_or_else(|| bad("the new files do not fit in data.saf's 64-bit offsets".into()))?;
        let plain = bytes_of(&edits[edit]);
        let mut size = plain.len() as u64;
        let mut sealed = None;
        for _ in 0..2 {
            let at = EntryAt {
                path,
                offset,
                size,
                index: place as u64,
                time: Some(u64::from(files[place].1.kept)),
            };
            let saved = crypt.seal_entry(plain, at).map_err(|why| {
                bad(format!(
                    "{} could not be written through its entries' recipe: {why}",
                    decode_ansi(path)
                ))
            })?;
            if saved.bytes.len() as u64 == size {
                sealed = Some(saved);
                break;
            }
            size = saved.bytes.len() as u64;
        }
        let saved = sealed.ok_or_else(|| {
            bad(format!(
                "{} is stored at another size each time its entries' recipe seals it",
                decode_ansi(path)
            ))
        })?;
        for w in saved.warnings {
            if !warnings.contains(&w) {
                warnings.push(w);
            }
        }
        places.push((place, offset, size));
        offset += size;
        out[edit] = match &edits[edit] {
            Edit::Add { path, .. } => Edit::Add {
                path: path.clone(),
                bytes: saved.bytes,
            },
            Edit::Replace { entry, .. } => Edit::Replace {
                entry: *entry,
                bytes: saved.bytes,
            },
            other => other.clone(),
        };
    }
    // Planned again with the stored bytes, every file lies where and as long as it was sealed for.
    let again = plan(old, &out, old_len)?;
    let files = again.index.files();
    let same = again.moved.len() == places.len()
        && again
            .moved
            .iter()
            .zip(&places)
            .all(|(&(p, _), &(place, at, size))| {
                p == place && files[p].1.offset == at && u64::from(files[p].1.size) == size
            });
    if !same {
        return Err(bad(
            "the new files would not lie where their entries' recipe sealed them for".into(),
        ));
    }
    Ok((out, warnings))
}

/// Windows' refusal of `path` in plain words, when another program holds it or it cannot be written.
fn plain(path: &Path, e: &io::Error) -> Option<String> {
    let name = shown(path);
    match e.raw_os_error() {
        Some(code) if IN_USE.contains(&code) => Some(format!(
            "{name} is open in another program: close it there, then save again"
        )),
        Some(DENIED) => Some(format!(
            "{name} cannot be changed: it is read-only, or Windows does not let this account write it"
        )),
        _ => None,
    }
}

/// Windows' refusal to put the new index in the place of `sah`, in plain words. A read-only index was refused
/// before the save wrote anything, so error 5 here is another program's hold too; any other error names the file, not
/// its whole path.
fn renamed(sah: &Path, e: &io::Error) -> FormatError {
    let name = shown(sah);
    match e.raw_os_error() {
        Some(code) if IN_USE.contains(&code) || code == DENIED => FormatError::invalid(format!(
            "{name} is open in another program: close it there, then save again"
        )),
        _ => FormatError::invalid(format!("{name} could not be replaced ({e})")),
    }
}

/// The bytes of the held index; one above [`MAX_INDEX_BYTES`] is refused before it is read.
fn read_held(mut file: &File, path: &Path) -> Result<Vec<u8>> {
    let len = file.metadata().map_err(|e| FormatError::io(path, e))?.len();
    if len > MAX_INDEX_BYTES {
        return Err(FormatError::invalid(format!(
            "{} is {len} bytes: an index above 32 MiB is not read",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| FormatError::io(path, e))?;
    Ok(bytes)
}

fn shown(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// A save while it writes, with what it made so a failure can take it back.
struct Writing<'a> {
    sah: &'a Path,
    saf_path: PathBuf,
    /// `data.saf` or its parts, held, read through the save's [`Io`].
    raw: RawSaf,
    /// Its recipes, when it has them: written and read back through them.
    crypt: Option<SafCrypt>,
    keys: &'a [super::SahKey],
    /// `data.sah`, held until the new index takes its place.
    index: Option<File>,
    opened: &'a [u8; 32],
    /// data.saf's plain bytes before the save (its bytes on the disk when it has no recipe).
    old_len: u64,
    /// Its bytes on the disk before the save: what a failure cuts it back to.
    raw_len: u64,
    /// The edits as written (a per-entry recipe's stored bytes).
    edits: &'a [Edit],
    /// The edits as made: what each moved file must read back as.
    plain: &'a [Edit],
    io: Io,
    /// Each file the save made, with what it holds.
    made: Vec<(PathBuf, &'static str)>,
    /// The new data.saf a recipe that writes it anew is written to, beside the old ([`anew`]).
    anew: Option<anew::Anew>,
    /// The new data.saf is in the old one's place: nothing is cut back.
    resealed: bool,
    /// Each file's hash before the save, through its recipes ([`verify`]); none without a recipe.
    before: Option<verify::Hashes>,
}

impl Writing<'_> {
    fn run(&mut self, old: &[u8], new: &[u8], planned: &Planned, kept: &Path) -> Result<()> {
        self.put(kept, old, "the index from before the save")?;
        match self.crypt.as_ref().is_some_and(SafCrypt::writes_anew) {
            true => self.write_anew(&planned.moved, &planned.index, new)?,
            false => self.append(&planned.moved, &planned.index)?,
        }
        let new_path = with_suffix(self.sah, ".new");
        // A `.new` a killed save left has this save's name: removed and made anew, never written through.
        match std::fs::remove_file(&new_path) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(FormatError::io(&new_path, e)),
            _ => {}
        }
        self.put(&new_path, new, "this save's index")?;
        // The moved files are read back at the offsets the index on the disk gives them.
        let index = planned.index.reparse(new)?;
        // What the disk holds must be the index that was planned, or the original stays in place. Its encryption is
        // compared apart: reopened, an equal recipe may be found named another way (a chunk step).
        let bare = |s: &Sah| Sah {
            protection: None,
            ..s.clone()
        };
        if bare(&index) != bare(&planned.index)
            || index.protection.is_some() != planned.index.protection.is_some()
        {
            return Err(FormatError::invalid(format!(
                "The new {} does not read back as the index that was planned",
                shown(self.sah)
            )));
        }
        index.check_within(planned.end)?;
        let files = index.files();
        // Read back as a new open: the recipes keyed again from what data.saf holds now.
        let reopened = SafCrypt::attach_with_index(&index, new, self.keys, self.active())
            .map_err(FormatError::Key)?;
        for &(place, edit) in &planned.moved {
            let (name, file) = &files[place];
            let back = self.read_back(reopened.as_ref(), name, place, file)?;
            if back != bytes_of(&self.plain[edit]) {
                return Err(FormatError::invalid(format!(
                    "{} does not read back from {} as it was written",
                    decode_ansi(name),
                    shown(&self.saf_path)
                )));
            }
        }
        // Every file it kept reads back as the open before the save read it.
        if let (Some(c), Some(before)) = (reopened.as_ref(), &self.before) {
            verify::check_kept(c, self.active(), &index, &planned.moved, before)?;
        }
        // The last moment a cancel takes the save back.
        not_cancelled()?;
        // Written anew: data.saf and data.sah swapped together under the save journal. Appended in place: data.saf
        // keeps every old byte at its place under the same headers, so the old index still reads it should a crash
        // come before data.sah is renamed after it.
        if self.anew.is_some() {
            return self.put_anew_in_place(self.sah);
        }
        self.index = None;
        (self.io.rename)(&new_path, self.sah).map_err(|e| renamed(self.sah, &e))
    }

    /// Writes `bytes`, which are `holds`, to the new file `path`, then reads them back.
    fn put(&mut self, path: &Path, bytes: &[u8], holds: &'static str) -> Result<()> {
        let at = |e| FormatError::io(path, e);
        let mut options = OpenOptions::new();
        let opened = options.write(true).create_new(true).open(path);
        let mut file = opened.map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => FormatError::invalid(format!(
                "{} is there already: try again in a moment",
                shown(path)
            )),
            _ => at(e),
        })?;
        self.made.push((path.to_path_buf(), holds));
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(at)?;
        drop(file);
        if std::fs::read(path).map_err(at)? != bytes {
            return Err(FormatError::invalid(format!(
                "{} does not read back as it was written",
                shown(path)
            )));
        }
        Ok(())
    }

    /// The plain bytes of the moved file `file` (number `place`, path `name`) as data.saf holds them now.
    fn read_back(
        &self,
        crypt: Option<&SafCrypt>,
        name: &[u8],
        place: usize,
        file: &super::SahFile,
    ) -> Result<Vec<u8>> {
        let size = u64::from(file.size);
        let Some(c) = crypt else {
            let mut back = vec![0; file.size as usize];
            self.active()
                .read_at(file.offset, &mut back)
                .map_err(|e| FormatError::io(&self.saf_path, e))?;
            return Ok(back);
        };
        let key = |why: String| {
            FormatError::Key(format!("{} does not read back: {why}", decode_ansi(name)))
        };
        let stored = c
            .read_stored(self.active(), file.offset, size)
            .map_err(key)?;
        let at = EntryAt {
            path: name,
            offset: file.offset,
            size,
            index: place as u64,
            time: Some(u64::from(file.kept)),
        };
        c.open_entry(&stored, at).map(|(b, _)| b).map_err(key)
    }

    /// The moved files' bytes after data.saf's end, through its recipe when it has one, in bounded pieces.
    fn append(&mut self, moved: &[(usize, usize)], index: &Sah) -> Result<()> {
        if self.raw.len() > self.raw_len {
            self.raw
                .cut_back(self.raw_len)
                .map_err(|e| FormatError::io(&self.saf_path, e))?;
        }
        let mut pos = self.old_len;
        let files = index.files();
        let total = written_len(self.edits, moved, &files, self.old_len);
        progress(SaveStage::Writing, 0, total);
        for &(place, edit) in moved {
            not_cancelled()?;
            // Zeros up to where the plan aligned it, then its bytes.
            let gap = vec![0u8; (files[place].1.offset - pos) as usize];
            for bytes in [gap.as_slice(), bytes_of(&self.edits[edit])] {
                match &self.crypt {
                    Some(c) => c.write(&self.raw, pos, bytes).map_err(|why| {
                        FormatError::Key(format!(
                            "{} could not be written through its recipe: {why}",
                            shown(&self.saf_path)
                        ))
                    })?,
                    None => self
                        .raw
                        .write_at(pos, bytes)
                        .map_err(|e| FormatError::io(&self.saf_path, e))?,
                }
                pos += bytes.len() as u64;
            }
            progress(SaveStage::Writing, pos - self.old_len, total);
        }
        if let Some(c) = &self.crypt {
            c.flush(&self.raw).map_err(|why| {
                FormatError::Key(format!(
                    "{} could not be written through its recipe: {why}",
                    shown(&self.saf_path)
                ))
            })?;
        }
        self.raw
            .sync()
            .map_err(|e| FormatError::io(&self.saf_path, e))
    }

    /// `data.saf` cut back and every file the save made removed, only when `data.sah` reads as the index the client was
    /// opened with; the words of `e` with what could not be put back.
    fn put_back(mut self, e: &FormatError, new: &[u8]) -> FormatError {
        // Under the save journal: nothing is removed, and the next open puts the new files in place together.
        if self.resealed {
            return FormatError::invalid(format!(
                "{e}. The new {} and {} are written and checked, and are put in place together the next time \
                 the client is opened",
                shown(&self.saf_path),
                shown(self.sah)
            ));
        }
        let mut now = self.hold_index();
        // Another program has data.sah open, so it cannot be held. This save's index goes first, so
        // no late rename can put it in place; then data.sah is read through that program's sharing, and the index kept
        // from before stays beside it.
        let shared = now
            .as_ref()
            .is_err_and(|err| err.raw_os_error().is_some_and(|c| IN_USE.contains(&c)));
        if shared {
            let new_path = with_suffix(self.sah, ".new");
            match std::fs::remove_file(&new_path) {
                Err(gone) if gone.kind() != ErrorKind::NotFound => {
                    return self.leave(e, Err(gone), new);
                }
                _ => self.made.retain(|(path, _)| *path != new_path),
            }
            now = std::fs::read(self.sah);
        }
        if !now
            .as_ref()
            .is_ok_and(|bytes| sha256(bytes) == *self.opened)
        {
            return self.leave(e, now, new);
        }
        #[cfg(test)]
        super::edit_guard_tests::put_back_held();
        let saf = shown(&self.saf_path);
        let mut left = Vec::new();
        // The new data.saf, unfinished, goes with the other files the save made.
        self.anew = None;
        if let Err(cut) = self.raw.cut_back(self.raw_len) {
            left.push(format!(
                "{saf} could not be cut back to {} bytes ({cut}), but data.sah names none of the bytes after them",
                self.raw_len
            ));
        }
        for (path, _) in self.made.iter().rev() {
            match std::fs::remove_file(path) {
                Err(gone) if gone.kind() != ErrorKind::NotFound => {
                    left.push(format!("{} could not be removed ({gone})", shown(path)));
                }
                _ => {}
            }
        }
        let how = if left.is_empty() {
            format!(
                "{saf} is back to {} bytes and {} is as it was",
                self.raw_len,
                shown(self.sah)
            )
        } else {
            left.join("; ")
        };
        FormatError::invalid(format!("{e}. Nothing was saved: {how}."))
    }

    /// `data.sah` as it is now, held with no sharing to the end of the put-back (the save's own hold while it still has
    /// it), so no late rename or other program replaces it between the check and the removals.
    fn hold_index(&mut self) -> io::Result<Vec<u8>> {
        let held = match self.index.take() {
            Some(held) => held,
            None => OpenOptions::new().read(true).share_mode(0).open(self.sah)?,
        };
        let mut file: &File = self.index.insert(held);
        file.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        file.take(MAX_INDEX_BYTES + 1).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Nothing is put back: `data.sah` is not the index the client was opened with, so it may name the appended bytes.
    /// The words of `e` with what is on the disk.
    fn leave(self, e: &FormatError, now: io::Result<Vec<u8>>, new: &[u8]) -> FormatError {
        let sah = shown(self.sah);
        let index = match now {
            Ok(bytes) if bytes == new => format!("{sah} is already this save's index"),
            Ok(_) => format!("{sah} was changed by another program during the save"),
            Err(err) if err.raw_os_error().is_some_and(|c| IN_USE.contains(&c)) => {
                format!("{sah} is open in another program, so it could not be read")
            }
            Err(err) => format!("{sah} could not be read ({err})"),
        };
        let saf = shown(&self.saf_path);
        let mut there = vec![format!(
            "{saf} is {} bytes ({} before the save)",
            self.raw.len(),
            self.raw_len
        )];
        for (path, holds) in &self.made {
            if path.exists() {
                there.push(format!("{} holds {holds}", shown(path)));
            }
        }
        FormatError::invalid(format!(
            "{e}. Nothing was put back, as {index}: {}.",
            there.join("; ")
        ))
    }
}

fn bytes_of(edit: &Edit) -> &[u8] {
    match edit {
        Edit::Add { bytes, .. } | Edit::Replace { bytes, .. } => bytes,
        _ => &[],
    }
}

/// Saves `edits`, in order, into the client whose index is `sah`, the `.saf` beside it. `opened` is the SHA-256 of the
/// index the edits were made against ([`crate::archive::client::OpenedClient::index_sha256`]); `at` is the local date
/// and time that names the kept index, such as `2026-12-11 14.05.33`. Refused, with nothing written, while another
/// program has `data.saf` or `data.sah` open (the studio's own open client too: it lets go of both first), when the
/// index changed since it was opened, and when any edit is refused.
///
/// `episode` is the client's episode (4, 5, 6 or 8) as the caller knows it: the open client's detected episode, or a
/// build's own target; `None` when it is not known. It decides how far `data.saf` may grow ([`check_reach`]).
///
/// An entry means a file of the index `opened` names only: a save puts added files last in their folders, so after one
/// (or after a failure that already replaced `data.sah`) a change list is made again against the new index, never
/// pinned to it with its old numbers.
pub fn apply(
    sah: &Path,
    episode: Option<u32>,
    opened: &[u8; 32],
    at: &str,
    edits: &[Edit],
) -> Result<Saved> {
    apply_with_keys(sah, episode, opened, at, edits, &[])
}
