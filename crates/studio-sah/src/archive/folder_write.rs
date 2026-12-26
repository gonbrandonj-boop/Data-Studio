//! Writing into a folder of extracted files. Every file of a write is put in place, or none is; every old version is kept
//! in the project first. A file is moved away before the new one takes its name, so a version another program puts there
//! meanwhile is never overwritten.

use std::collections::HashSet;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use studio_base::error::in_use;
use studio_base::share::{self, Hold as Share, Temporary};

use tempfile::NamedTempFile;

use crate::crypto::{sha256, sha256_reader};
use crate::error::{FormatError, Result};
use crate::file_name::{basename, decode_ansi, fold, name_problem};

use super::folder::FolderFile;
use super::folder_held::{self, Hold};
pub use super::folder_held::{PATIENCE, STEP};

/// What the names of the studio's temporary files start with.
pub(super) const TEMPORARY: &str = ".studio-save-";
/// Held open by the studio that writes into the folder ([`FolderLock`]).
pub const LOCK: &str = ".studio-save-lock";
/// How long a write tries to remove the files it moved away: a sync or virus program may have one open for a moment.
const REMOVING: Duration = Duration::from_secs(1);

/// Why a file is not one of the game's, whatever is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Own {
    Lock,
    Temporary,
    Key,
}

/// What the names of key files end with.
const KEY_ENDS: [&[u8]; 3] = [b".key", b".dpapi", b".p8"];

/// `name` is its path below the folder.
pub(super) fn own_file(name: &[u8]) -> Option<Own> {
    let lower = name.to_ascii_lowercase();
    if lower == LOCK.as_bytes() {
        Some(Own::Lock)
    } else if basename(&lower).starts_with(TEMPORARY.as_bytes()) {
        Some(Own::Temporary)
    } else if KEY_ENDS.iter().any(|end| lower.ends_with(end)) {
        Some(Own::Key)
    } else {
        None
    }
}

/// One file to write.
#[derive(Debug, Clone)]
pub struct FolderChange {
    /// Its path below the folder, ANSI, parts split by `\`.
    pub name: Vec<u8>,
    /// Its new bytes; `None` deletes it.
    pub bytes: Option<Arc<[u8]>>,
}

/// What is on the disk under a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub sha256: [u8; 32],
}

/// Where old versions go: `<project>\backup\<time>\<name>` and, deleted, `<project>\deleted\<time>\<name>`. A folder of
/// that time that is there already is left alone, and `<time> 2` is taken.
#[derive(Debug, Clone, Copy)]
pub struct Kept<'a> {
    pub project: &'a Path,
    pub time: &'a str,
}

/// What a write did.
#[derive(Debug, Default)]
pub struct Written {
    /// The files it wrote, as the folder lists them now.
    pub files: Vec<FolderFile>,
    /// The names it deleted, and those that were gone already.
    pub deleted: Vec<Vec<u8>>,
    /// Temporary files that could not be removed.
    pub left: Vec<PathBuf>,
    /// The files that were opened again in their places and read whole, each holding the bytes it was given.
    pub read_back: usize,
}

/// A new version read back before it takes its file's place.
const NEW: &str = "new";
/// A new version read back in its file's place.
const PLACED: &str = "placed";

/// A test's hand on a new version: given the stage ([`NEW`] or [`PLACED`]) and the file.
#[cfg(test)]
type Spoil = Box<dyn Fn(&str, &Path)>;

#[cfg(test)]
thread_local! {
    /// A test's hand on a new version just before it is read back.
    static SPOIL: std::cell::RefCell<Option<Spoil>> = const { std::cell::RefCell::new(None) };
}

struct Held {
    change: FolderChange,
    shown: String,
    path: PathBuf,
    old: Option<(File, Found)>,
}

/// The lock file, held: made for this hold and gone after it, or one that was there and stays.
enum LockFile {
    Made(#[allow(dead_code)] Temporary),
    There(#[allow(dead_code)] File),
}

/// Held by the one writing job of a folder (a save, a build, an extraction), whatever project the studio has open, for
/// as long as it writes: no other job, of this studio or of another one, writes in, above or below it.
pub struct FolderLock {
    // Closed first, then the hold is given back.
    _file: LockFile,
    hold: Hold,
}

impl FolderLock {
    /// From now on the holds of this process are noted in `notes` (the studio's `%LOCALAPPDATA%\Data Studio\held`),
    /// where every studio of this Windows account sees them. The studio gives it once, at its start; a
    /// process that does not (a test) sees holds within itself only, and writes nothing into the user's profile.
    pub fn note_holds_in(notes: PathBuf) {
        folder_held::note_in(notes);
    }

    /// Why other studios may not see this hold, or may hold a folder above or below it unseen, in words, when the
    /// notes of held folders could not be made, written or read: the caller tells it and logs it.
    pub fn unnoted(&self) -> Option<&str> {
        self.hold.unnoted.as_deref()
    }

    /// `None` while another job holds the folder, or one above or below it ([`Self::take_for`]), for a save.
    pub fn take(root: &Path) -> Result<Option<Self>> {
        Ok(Self::take_for(root, "a save of a folder project")?.ok())
    }

    /// The lock of the folder `root` for `what` (`"a build"`), or, in words, what holds it or a folder above or below
    /// it (`"an extraction in this studio"`). A folder whose final path Windows cannot give is refused.
    pub fn take_for(root: &Path, what: &str) -> Result<std::result::Result<Self, String>> {
        Self::take_in(root, what, folder_held::notes())
    }

    /// [`Self::take_for`], with the holds of every studio noted in `notes`, or seen within this process only.
    pub(super) fn take_in(
        root: &Path,
        what: &str,
        notes: Option<&Path>,
    ) -> Result<std::result::Result<Self, String>> {
        let real = std::fs::canonicalize(root).map_err(|e| FormatError::io(root, e))?;
        let hold = match Hold::take(&real, what, notes) {
            Ok(hold) => hold,
            Err(by) => return Ok(Err(by)),
        };
        // Only a file made here goes away as it closes. One that is there is looked at through the handle that keeps
        // every other program out of it: with content it is the user's; an empty one, left by a power cut, stays.
        let path = real.join(LOCK);
        let made = folder_held::settled(|| share::temporary(&path, Share::Alone));
        let opened = match made {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => Err(e),
            Ok(file) => {
                return Ok(Ok(Self {
                    _file: LockFile::Made(file),
                    hold,
                }));
            }
            Err(_) => folder_held::settled(|| {
                share::open(OpenOptions::new().read(true), &path, Share::Alone)
            }),
        };
        let io = |e| FormatError::io(root.join(LOCK), e);
        match opened {
            Ok(file) if file.metadata().map_err(io)?.len() == 0 => Ok(Ok(Self {
                _file: LockFile::There(file),
                hold,
            })),
            Ok(_) => Err(FormatError::invalid(format!(
                "{} has the name of the studio's lock file and has content, so it is not the studio's: move or \
                     rename it first. Nothing was changed",
                root.join(LOCK).display()
            ))),
            // Gone since: another job held it until just now.
            Err(e) if e.kind() == ErrorKind::NotFound || in_use(&e) => Ok(Err(
                "another studio or program, which holds its lock file".to_owned(),
            )),
            Err(e) => Err(io(e)),
        }
    }

    /// [`Self::take_for`], asked again while the folder is held, for as long as a save waits ([`PATIENCE`]).
    pub fn take_waiting(root: &Path, what: &str) -> Result<std::result::Result<Self, String>> {
        let until = Instant::now() + PATIENCE;
        loop {
            let taken = Self::take_for(root, what)?;
            if taken.is_ok() || Instant::now() >= until {
                return Ok(taken);
            }
            std::thread::sleep(STEP);
        }
    }
}

/// The files of one write, held until it is done: no program can write into one meanwhile.
pub struct FolderWrite {
    root: PathBuf,
    files: Vec<Held>,
}

fn refuse(shown: &str, why: &str) -> FormatError {
    FormatError::invalid(format!("{shown} {why}"))
}

fn failed(shown: &str, e: &io::Error) -> FormatError {
    match e {
        e if in_use(e) => refuse(
            shown,
            "is open in another program: close it there, then try again",
        ),
        _ => refuse(shown, &format!("could not be written: {e}")),
    }
}

/// Refuses `name` below `root` when a part of its path is a link, a folder in it is a file, or it is a folder itself.
fn check_path(root: &Path, name: &str) -> Result<()> {
    let mut path = root.to_path_buf();
    let mut parts = name.split('\\').peekable();
    while let Some(part) = parts.next() {
        path = studio_base::disk::below(&path, part);
        let meta = match path.symlink_metadata() {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(failed(name, &e)),
        };
        if meta.is_symlink() {
            return Err(refuse(
                name,
                &format!(
                    "was not written: {part} is a link to another place, and a link is never followed"
                ),
            ));
        }
        if meta.is_dir() != parts.peek().is_some() {
            let what = if meta.is_dir() { "folder" } else { "file" };
            return Err(refuse(
                name,
                &format!("was not written: {part} is a {what}"),
            ));
        }
    }
    Ok(())
}

impl Held {
    fn open(root: &Path, change: FolderChange) -> Result<Self> {
        let shown = decode_ansi(&change.name);
        if let Some(problem) = name_problem(&change.name) {
            return Err(FormatError::invalid(format!("{shown}: {problem}")));
        }
        if let Some(own) = own_file(&change.name) {
            let why = match own {
                Own::Key => "is a key's name: the studio writes no keys",
                Own::Lock | Own::Temporary => "is a name the studio keeps for itself",
            };
            return Err(refuse(&shown, why));
        }
        // `~` and a digit is how Windows spells a long name short (8.3, `NPCQUE~1.SDA`), and
        // that long name may be one the studio refuses by its name.
        let short = |w: &[u8]| w[0] == b'~' && w[1].is_ascii_digit();
        if change.name.windows(2).any(short) {
            let why = "was not written: ~ and a digit make a short (8.3) name, which may stand for a file the \
                       studio never writes; use the file's full name";
            return Err(refuse(&shown, why));
        }
        check_path(root, &shown)?;
        let path = studio_base::disk::below(root, &shown);
        let mut options = OpenOptions::new();
        options.read(true);
        let old = match share::open(&mut options, &path, Share::ReaderMovable) {
            Ok(file) => {
                let at = |e: io::Error| failed(&shown, &e);
                let meta = file.metadata().map_err(at)?;
                if meta.permissions().readonly() {
                    return Err(refuse(
                        &shown,
                        "is read-only: take that away in its Windows properties, then try again",
                    ));
                }
                let found = Found {
                    size: meta.len(),
                    modified: meta.modified().ok(),
                    sha256: sha256_reader(&mut &file).map_err(at)?,
                };
                Some((file, found))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(failed(&shown, &e)),
        };
        Ok(Self {
            change,
            shown,
            path,
            old,
        })
    }

    /// Whether the disk is already as the change wants it.
    fn is_done(&self) -> bool {
        match (&self.change.bytes, &self.old) {
            (Some(new), Some((_, old))) => sha256(new) == old.sha256,
            (None, None) => true,
            _ => false,
        }
    }

    /// The name of this file's old or new version while the write `tag` runs: [`super::folder_repair`] reads it.
    ///
    /// shortcut: it holds the file's own name, so one of more than 214 letters cannot be written; no game file is near that.
    fn temporary(&self, tag: &str, version: &str) -> PathBuf {
        let file = decode_ansi(basename(&self.change.name));
        self.path
            .with_file_name(format!("{TEMPORARY}{tag}-{version}-{file}.tmp"))
    }

    /// The new version in a temporary file beside its target. Folders made for it are added to `made`.
    fn prepare(
        &self,
        root: &Path,
        tag: &str,
        made: &mut Vec<PathBuf>,
    ) -> Result<Option<NamedTempFile>> {
        let Some(bytes) = &self.change.bytes else {
            return Ok(None);
        };
        let at = |e: io::Error| failed(&self.shown, &e);
        let folder = self.path.parent().unwrap_or(root);
        let missing = folder.ancestors().take_while(|f| !f.exists());
        for folder in missing.collect::<Vec<_>>().into_iter().rev() {
            std::fs::create_dir(folder).map_err(at)?;
            made.push(folder.to_path_buf());
        }
        let name = self.temporary(tag, "new");
        let mut temp = tempfile::Builder::new()
            .prefix(name.file_name().unwrap_or_default())
            .rand_bytes(0)
            .tempfile_in(folder)
            .map_err(at)?;
        temp.write_all(bytes).map_err(at)?;
        temp.as_file().sync_all().map_err(at)?;
        // Read again before any file of the folder is touched: a disk that did not take the bytes stops the write here.
        self.reads_back(temp.path(), NEW)?;
        Ok(Some(temp))
    }

    /// The new version opened again at `at` and read whole: refused unless it holds the bytes it was given. A program
    /// that has it open for a moment (a virus or sync program) is waited for, as a removal waits ([`REMOVING`]).
    fn reads_back(&self, at: &Path, stage: &'static str) -> Result<()> {
        let Some(bytes) = &self.change.bytes else {
            return Ok(());
        };
        #[cfg(test)]
        SPOIL.with(|spoil| {
            if let Some(spoil) = spoil.borrow().as_ref() {
                spoil(stage, at);
            }
        });
        let until = Instant::now() + REMOVING;
        let read = loop {
            let read = File::open(at).and_then(|mut file| sha256_reader(&mut file));
            match &read {
                Err(e) if in_use(e) && Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => break read,
            }
        };
        match read {
            Ok(held) if held == sha256(bytes) => Ok(()),
            Ok(_) if stage == NEW => Err(refuse(
                &self.shown,
                "does not read back as it was written, so nothing was changed",
            )),
            Ok(_) => Err(refuse(
                &self.shown,
                "does not read back from its place as it was written",
            )),
            Err(e) => Err(refuse(
                &self.shown,
                &format!("could not be read again after it was written: {e}"),
            )),
        }
    }

    /// Copies the old version to the folder of its kind, which is made once a write.
    fn keep(&self, kept: &Kept, folders: &mut [Option<PathBuf>; 2]) -> Result<()> {
        let Some((mut file, found)) = self.old.as_ref().map(|(file, found)| (file, found)) else {
            return Ok(());
        };
        let kind = usize::from(self.change.bytes.is_none());
        let base = kept.project.join(["backup", "deleted"][kind]);
        let folder = match &folders[kind] {
            Some(folder) => folder,
            None => folders[kind].insert(new_folder(&base, kept.time)?),
        };
        let copy = studio_base::disk::below(folder, &self.shown);
        let at = |e: io::Error| {
            let why = "could not be kept, so nothing was written";
            FormatError::invalid(format!("{} {why}: {}: {e}", self.shown, copy.display()))
        };
        if let Some(parent) = copy.parent() {
            std::fs::create_dir_all(parent).map_err(at)?;
        }
        let mut to = File::create_new(&copy).map_err(at)?;
        file.rewind().map_err(at)?;
        if io::copy(&mut file, &mut to).map_err(at)? != found.size {
            return Err(at(ErrorKind::UnexpectedEof.into()));
        }
        to.sync_all().map_err(at)
    }

    /// Puts `new` (or nothing) in the old version's place; the old one is moved to `away`.
    fn place(&self, new: Option<NamedTempFile>, away: &Path, done: &mut Placed) -> Result<()> {
        let at = |e: &io::Error| failed(&self.shown, e);
        if let Some((held, _)) = &self.old {
            std::fs::rename(&self.path, away).map_err(|e| at(&e))?;
            done.away = Some(away.to_path_buf());
            let same = |a: Metadata, b: Metadata| {
                (a.len(), a.modified().ok()) == (b.len(), b.modified().ok())
            };
            let moved = away.symlink_metadata().map_err(|e| at(&e))?;
            if !same(moved, held.metadata().map_err(|e| at(&e))?) {
                return Err(refuse(
                    &self.shown,
                    "was changed by another program just now: try again",
                ));
            }
        }
        if let Some(new) = new {
            new.persist_noclobber(&self.path)
                .map_err(|e| at(&e.error))?;
            done.new = true;
        }
        Ok(())
    }
}

/// How far one file's change got.
struct Placed {
    path: PathBuf,
    away: Option<PathBuf>,
    new: bool,
}

impl Placed {
    /// Puts the old version back; what is wrong when that fails.
    fn undo(&self) -> Option<String> {
        let Some(away) = &self.away else {
            let gone = !self.new || std::fs::remove_file(&self.path).is_ok();
            return (!gone).then(|| format!("{} could not be taken away", self.path.display()));
        };
        // A file another program put there meanwhile stays.
        let free = self.new || self.path.symlink_metadata().is_err();
        let back = free && std::fs::rename(away, &self.path).is_ok();
        (!back).then(|| {
            let (path, away) = (self.path.display(), away.display());
            format!("{path} could not be put back: it is {away} now, rename it")
        })
    }
}

/// Names one write: its time in nanoseconds, 16 hex digits.
fn new_tag() -> String {
    let time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let nanos = time.map_or(0, |t| u64::try_from(t.as_nanos()).unwrap_or(0));
    format!("{nanos:016x}")
}

/// Removes `file`, tried until then. True: it is gone.
fn remove(file: &Path, until: Instant) -> bool {
    loop {
        match share::remove_unheld(file) {
            Ok(()) => return true,
            Err(e) if e.kind() == ErrorKind::NotFound => return true,
            Err(_) if Instant::now() >= until => return false,
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

/// A new folder `<base>\<time>`, or `<time> 2` and so on when that is there.
pub(super) fn new_folder(base: &Path, time: &str) -> Result<PathBuf> {
    let at = |path: &Path, e: io::Error| {
        let path = path.display();
        FormatError::invalid(format!(
            "The old version could not be kept, so nothing was written: {path}: {e}"
        ))
    };
    std::fs::create_dir_all(base).map_err(|e| at(base, e))?;
    let mut number = 1;
    loop {
        let folder = base.join(match number {
            1 => time.to_owned(),
            n => format!("{time} {n}"),
        });
        match std::fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(at(&folder, e)),
        }
    }
}

impl FolderWrite {
    /// Checks every name and path and opens the files that are there. Nothing is written yet.
    pub fn hold(root: &Path, changes: Vec<FolderChange>) -> Result<Self> {
        // The long form of the path: a name may be longer than Windows' old limit.
        let root = std::fs::canonicalize(root).map_err(|e| FormatError::io(root, e))?;
        let mut seen = HashSet::new();
        let mut files = Vec::with_capacity(changes.len());
        for change in changes {
            if !seen.insert(fold(&change.name)) {
                let shown = decode_ansi(&change.name);
                return Err(refuse(&shown, "would be written twice"));
            }
            files.push(Held::open(&root, change)?);
        }
        Ok(Self { root, files })
    }

    /// What the disk holds for change `at`.
    pub fn found(&self, at: usize) -> Option<&Found> {
        self.files.get(at)?.old.as_ref().map(|(_, found)| found)
    }

    /// Keeps the old versions and puts every change in place. After an error the folder is as it was; a version that was
    /// kept already stays kept.
    pub fn write(self, kept: &Kept) -> Result<Written> {
        let mut made = Vec::new();
        let tag = new_tag();
        let left = self.put_in_place(kept, &tag, &mut made);
        if left.is_err() {
            for folder in made.iter().rev() {
                let _ = std::fs::remove_dir(folder);
            }
        }
        let mut out = Written::default();
        // The files are closed first: Windows settles a file's time when it is closed.
        let changes: Vec<_> = self.files.into_iter().map(|f| (f.change, f.path)).collect();
        let (left, read_back) = left?;
        out.read_back = read_back;
        let until = Instant::now() + REMOVING;
        out.left
            .extend(left.into_iter().filter(|away| !remove(away, until)));
        for (change, path) in changes {
            let Some(bytes) = change.bytes else {
                out.deleted.push(change.name);
                continue;
            };
            let size = bytes.len() as u64;
            // One that was changed again already has another time than listed, so a refresh tells it.
            let meta = path.symlink_metadata().ok().filter(|m| m.len() == size);
            out.files.push(FolderFile {
                name: change.name,
                size,
                modified: meta.and_then(|m| m.modified().ok()),
            });
        }
        Ok(out)
    }

    /// Gives the files that were moved away, and how many new files were read back in their places.
    fn put_in_place(
        &self,
        kept: &Kept,
        tag: &str,
        made: &mut Vec<PathBuf>,
    ) -> Result<(Vec<PathBuf>, usize)> {
        let files: Vec<&Held> = self.files.iter().filter(|f| !f.is_done()).collect();
        let mut new = Vec::with_capacity(files.len());
        for file in &files {
            new.push(file.prepare(&self.root, tag, made)?);
        }
        let mut folders = [None, None];
        for file in &files {
            file.keep(kept, &mut folders)?;
        }
        // The temporary files hold their folders in place from here on.
        for file in &files {
            check_path(&self.root, &file.shown)?;
        }
        let mut done: Vec<Placed> = Vec::with_capacity(files.len());
        // Every file placed so far goes back, the last first; what could not is said after the reason.
        let back = |e: FormatError, done: &[Placed]| {
            let wrong: Vec<String> = done.iter().rev().filter_map(Placed::undo).collect();
            match wrong.is_empty() {
                true => e,
                false => FormatError::invalid(format!("{e}. {}", wrong.join(". "))),
            }
        };
        for (file, new) in files.iter().zip(new) {
            let away = file.temporary(tag, "old");
            let mut placed = Placed {
                path: file.path.clone(),
                away: None,
                new: false,
            };
            let result = file.place(new, &away, &mut placed);
            done.push(placed);
            if let Err(e) = result {
                return Err(back(e, &done));
            }
        }
        // Each new file is opened again where it now lies and read whole. The old versions are still beside them, so
        // one that does not hold its bytes takes the whole write back, as a failed rename does.
        let mut read_back = 0;
        for file in &files {
            if let Err(e) = file.reads_back(&file.path, PLACED) {
                return Err(back(e, &done));
            }
            read_back += usize::from(file.change.bytes.is_some());
        }
        Ok((done.into_iter().filter_map(|p| p.away).collect(), read_back))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::archive::folder::list_folder;
    use crate::archive::folder_repair::{CutOff, repair};

    const NAME: &str = r"tables\item.tbl";
    const B: &str = r"tables\b.tbl";

    struct Folder {
        dir: tempfile::TempDir,
        root: PathBuf,
        project: PathBuf,
    }

    impl Folder {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = std::fs::canonicalize(dir.path()).unwrap();
            let out = Self {
                dir,
                root: path.join("client"),
                project: path.join("project"),
            };
            std::fs::create_dir_all(out.root.join("tables")).unwrap();
            std::fs::write(studio_base::disk::below(&out.root, NAME), b"old").unwrap();
            std::fs::write(studio_base::disk::below(&out.root, B), b"old b").unwrap();
            out
        }

        fn file(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(studio_base::disk::below(&self.root, name)).ok()
        }

        /// A write of both tables as far as it got when the studio was killed: the first `moved` files were moved away,
        /// the first `placed` have their new version.
        fn killed(&self, new: Option<&[u8]>, moved: usize, placed: usize) {
            let held = [NAME, B].map(|name| {
                let bytes = new.map(Into::into);
                let name = name.as_bytes().to_vec();
                Held::open(&self.root, FolderChange { name, bytes }).unwrap()
            });
            let (tag, mut folders) = (new_tag(), [None, None]);
            let kept = Kept {
                project: &self.project,
                time: "then",
            };
            for (at, held) in held.iter().enumerate() {
                let new = held.prepare(&self.root, &tag, &mut Vec::new()).unwrap();
                held.keep(&kept, &mut folders).unwrap();
                let mut done = Placed {
                    path: held.path.clone(),
                    away: None,
                    new: false,
                };
                let now = if at < placed { new } else { left(new) };
                if at < moved {
                    let away = held.temporary(&tag, "old");
                    held.place(now, &away, &mut done).unwrap();
                }
            }
        }

        /// The version of `name` the repair kept.
        fn kept(&self, name: &str) -> Option<Vec<u8>> {
            std::fs::read(studio_base::disk::below(
                &self.project.join("backup").join("now"),
                name,
            ))
            .ok()
        }

        fn repair(&self) -> Vec<CutOff> {
            let found = list_folder(&self.root).unwrap().temporary;
            repair(&self.root, &self.project, &found, "now").unwrap()
        }

        fn temporary(&self) -> usize {
            list_folder(&self.root).unwrap().left_out
        }
    }

    /// Nobody is left to remove it.
    fn left(new: Option<NamedTempFile>) -> Option<NamedTempFile> {
        if let Some(new) = new {
            new.keep().unwrap();
        }
        None
    }

    #[test]
    fn a_write_cut_off_between_the_renames_is_put_back_and_the_new_version_is_kept() {
        let f = Folder::new();
        f.killed(Some(b"new"), 1, 0);
        assert_eq!(f.file(NAME), None);
        let [cut, other] = &f.repair()[..] else {
            panic!()
        };
        assert_eq!((&*cut.name, cut.back, cut.missing), (NAME, true, true));
        assert_eq!((cut.whole, other.missing), (Some(true), false));
        assert!(cut.at_ms > 1_700_000_000_000);
        assert_eq!(f.file(NAME).unwrap(), b"old");
        assert_eq!(f.file(B).unwrap(), b"old b");
        for name in [NAME, B] {
            assert_eq!(f.kept(name).unwrap(), b"new");
        }
        assert_eq!((f.temporary(), f.repair().len()), (0, 0));
    }

    /// The second file was not written yet: it is not missing, and its new version is told all the same.
    #[test]
    fn a_write_of_two_files_that_ended_half_done_is_told() {
        let f = Folder::new();
        f.killed(Some(b"new"), 1, 1);
        let [cut] = &f.repair()[..] else { panic!() };
        assert_eq!((&*cut.name, cut.missing), (B, false));
        assert_eq!((cut.whole, f.kept(B).unwrap()), (Some(true), b"new".into()));
        assert_eq!(f.file(B).unwrap(), b"old b");
        assert_eq!((f.file(NAME).unwrap(), f.temporary()), (b"new".into(), 0));
    }

    #[cfg(windows)]
    #[test]
    fn a_new_version_that_cannot_be_kept_stays_and_nothing_is_removed() {
        let f = Folder::new();
        f.killed(Some(b"new"), 2, 1);
        let found = list_folder(&f.root).unwrap().temporary;
        let new = found.iter().find(|n| n.contains("-new-")).unwrap();
        let mut options = OpenOptions::new();
        let held = share::open(
            options.read(true),
            &studio_base::disk::below(&f.root, new),
            Share::Alone,
        );
        let [cut] = &f.repair()[..] else { panic!() };
        assert_eq!((cut.missing, cut.back, cut.whole), (true, true, None));
        assert_eq!(f.file(B).unwrap(), b"old b");
        // The new version, and the old one of the other file.
        assert_eq!(f.temporary(), 2);
        drop(held);
        let [cut] = &f.repair()[..] else { panic!() };
        assert_eq!((cut.missing, cut.whole), (false, Some(true)));
        assert_eq!((f.kept(B).unwrap(), f.temporary()), (b"new".into(), 0));
    }

    #[test]
    fn a_cut_off_deletion_is_put_back() {
        let f = Folder::new();
        f.killed(None, 2, 2);
        assert_eq!(f.repair().iter().filter(|c| c.back).count(), 2);
        assert_eq!(f.file(NAME).unwrap(), b"old");
        assert_eq!(f.temporary(), 0);
    }

    #[test]
    fn without_the_kept_version_nothing_is_changed() {
        let f = Folder::new();
        f.killed(Some(b"new"), 1, 0);
        std::fs::write(
            studio_base::disk::below(&f.project.join("backup/then"), NAME),
            b"another",
        )
        .unwrap();
        let before = f.temporary();
        for _ in 0..2 {
            let [cut] = &f.repair()[..] else { panic!() };
            assert_eq!((&*cut.name, cut.back), (NAME, false));
        }
        assert_eq!((f.file(NAME), f.temporary()), (None, before));
    }

    #[test]
    fn what_a_finished_write_left_is_removed_once_it_is_kept() {
        let f = Folder::new();
        f.killed(Some(b"new"), 2, 2);
        assert_eq!((f.repair().len(), f.temporary()), (0, 0));
        assert_eq!(f.file(NAME).unwrap(), b"new");
        // One that nobody kept stays.
        f.killed(Some(b"newer"), 1, 1);
        std::fs::remove_dir_all(f.project.join("backup")).unwrap();
        assert!(f.repair().iter().all(|c| !c.missing));
        let old = list_folder(&f.root).unwrap().temporary;
        assert!(old.iter().any(|n| n.contains("-old-item.tbl")), "{old:?}");
        assert_eq!(f.file(NAME).unwrap(), b"newer");
    }

    #[test]
    fn the_new_version_of_a_write_that_had_changed_nothing_yet_is_kept() {
        let f = Folder::new();
        f.killed(Some(b"half"), 0, 0);
        let cut = f.repair();
        let told = |c: &CutOff| (c.back, c.missing, c.whole) == (true, false, Some(false));
        assert!(cut.len() == 2 && cut.iter().all(told), "{cut:?}");
        assert_eq!((f.repair().len(), f.temporary()), (0, 0));
        assert_eq!(f.file(NAME).unwrap(), b"old");
        assert_eq!(f.kept(NAME).unwrap(), b"half");
    }

    #[test]
    fn two_cut_off_writes_of_one_file_are_both_kept() {
        let f = Folder::new();
        f.killed(Some(b"first"), 0, 0);
        std::thread::sleep(Duration::from_millis(1)); // another name
        f.killed(Some(b"second"), 0, 0);
        assert_eq!((f.repair().len(), f.temporary()), (4, 0));
        let mut kept = ["now", "now 2"].map(|time| {
            std::fs::read(
                f.project
                    .join("backup")
                    .join(time)
                    .join(studio_base::disk::relative(NAME)),
            )
            .unwrap()
        });
        kept.sort();
        assert_eq!(kept, [b"first".to_vec(), b"second".to_vec()]);
    }

    /// The user did as the message says, and gave the old version its name back.
    #[test]
    fn a_new_version_is_kept_after_the_old_one_was_renamed_by_hand() {
        let f = Folder::new();
        f.killed(Some(b"new"), 1, 0);
        std::fs::remove_dir_all(f.project.join("backup")).unwrap();
        let [cut] = &f.repair()[..] else { panic!() };
        assert!(!cut.back);
        std::fs::rename(
            studio_base::disk::below(&f.root, &cut.left),
            studio_base::disk::below(&f.root, NAME),
        )
        .unwrap();
        assert_eq!(f.repair().len(), 2);
        assert_eq!(f.kept(NAME).unwrap(), b"new");
        assert_eq!(f.file(NAME).unwrap(), b"old");
    }

    #[test]
    fn a_file_another_program_has_open_for_a_moment_is_still_removed() {
        let f = Folder::new();
        let path = studio_base::disk::below(&f.root, NAME);
        let mut options = OpenOptions::new();
        let held = share::open(options.read(true), &path, Share::Reader).unwrap();
        assert!(!remove(&path, Instant::now()));
        std::thread::scope(|s| {
            s.spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                drop(held);
            });
            // Not `REMOVING`: on a busy PC the other thread can be late.
            assert!(remove(&path, Instant::now() + Duration::from_secs(30)));
        });
        assert!(f.file(NAME).is_none() && remove(&path, Instant::now()));
    }

    #[test]
    fn one_studio_writes_at_a_time() {
        let f = Folder::new();
        let lock = FolderLock::take(&f.root).unwrap().unwrap();
        assert!(FolderLock::take(&f.root).unwrap().is_none());
        assert_eq!(f.temporary(), 0, "the lock is never shown");
        drop(lock);
        assert!(!f.root.join(LOCK).exists());
        assert!(FolderLock::take(&f.root).unwrap().is_some());
        assert!(FolderLock::take(&f.dir.path().join("none")).is_err());
    }

    /// Both tables written with `new`, through the door a save takes.
    fn write(f: &Folder, new: &[u8]) -> Result<Written> {
        let changes = [NAME, B].map(|name| FolderChange {
            name: name.as_bytes().to_vec(),
            bytes: Some(new.into()),
        });
        FolderWrite::hold(&f.root, changes.into())?.write(&Kept {
            project: &f.project,
            time: "then",
        })
    }

    /// While it lives, the new version of `B` is written over with other bytes just before it is read back at `stage`.
    struct Spoil;

    impl Spoil {
        fn at(stage: &'static str) -> Self {
            SPOIL.with(|s| {
                *s.borrow_mut() = Some(Box::new(move |at, path| {
                    if at == stage && path.to_string_lossy().contains("b.tbl") {
                        std::fs::write(path, b"bad").unwrap();
                    }
                }));
            });
            Self
        }
    }

    impl Drop for Spoil {
        fn drop(&mut self) {
            SPOIL.with(|s| *s.borrow_mut() = None);
        }
    }

    #[test]
    fn a_new_version_that_does_not_read_back_before_it_is_placed_changes_nothing() {
        let f = Folder::new();
        let spoil = Spoil::at(NEW);
        let why = write(&f, b"new").unwrap_err().to_string();
        assert!(
            why.contains(r"tables\b.tbl does not read back as it was written"),
            "{why}"
        );
        assert_eq!(f.file(NAME).unwrap(), b"old");
        assert_eq!(f.file(B).unwrap(), b"old b");
        assert_eq!(f.temporary(), 0, "no new version is left behind");
        assert!(
            !f.project.join("backup").exists(),
            "nothing was to be replaced, so nothing was kept"
        );
        drop(spoil);
        // The same write with a disk that gives back what it was given: both files are read again, twice each.
        let written = write(&f, b"new").unwrap();
        assert_eq!((written.files.len(), written.read_back), (2, 2));
        assert_eq!(f.file(NAME).unwrap(), b"new");
        assert_eq!(f.file(B).unwrap(), b"new");
    }

    #[test]
    fn a_file_that_does_not_read_back_in_its_place_puts_every_file_back() {
        let f = Folder::new();
        let _spoil = Spoil::at(PLACED);
        let why = write(&f, b"new").unwrap_err().to_string();
        assert!(
            why.contains(r"tables\b.tbl does not read back from its place as it was written"),
            "{why}"
        );
        // The first file had passed its own check, and went back with the second.
        assert_eq!(f.file(NAME).unwrap(), b"old");
        assert_eq!(f.file(B).unwrap(), b"old b");
        assert_eq!(f.temporary(), 0, "no old or new version is left behind");
        // What was kept before anything was placed stays kept.
        let kept = f.project.join("backup").join("then");
        assert_eq!(
            std::fs::read(studio_base::disk::below(&kept, B)).unwrap(),
            b"old b"
        );
    }

    #[test]
    fn a_deletion_has_nothing_to_read_back_and_a_file_as_wanted_is_not_written() {
        let f = Folder::new();
        let changes = vec![
            FolderChange {
                name: NAME.as_bytes().to_vec(),
                bytes: None,
            },
            FolderChange {
                name: B.as_bytes().to_vec(),
                bytes: Some((*b"old b").into()),
            },
        ];
        let held = FolderWrite::hold(&f.root, changes).unwrap();
        let written = held
            .write(&Kept {
                project: &f.project,
                time: "then",
            })
            .unwrap();
        assert_eq!((written.read_back, written.deleted.len()), (0, 1));
        assert_eq!((f.file(NAME), f.file(B).unwrap()), (None, b"old b".into()));
    }
}
