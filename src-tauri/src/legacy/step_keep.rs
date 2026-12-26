//! What a clip document and a picture document keep on disk of their steps, so that a studio that stops takes none
//! of them with it. The same rules as a model document's kept project (`mesh_doc_keep.rs`):
//!
//! - The files are in `%LOCALAPPDATA%\<studio>\journal\clips` and `...\pictures`, never in or under a client's
//!   folder. One is named after the client's path and the file's name in it, the moment it was started and the
//!   process that started it.
//! - A file in use is held open so that no other program opens it for writing. One that does open so was left by a
//!   studio that stopped: a document opened on the same file is told of it ([`found`]) and brings its steps back or
//!   discards them. Nothing is brought back unasked.
//! - A file that cannot be written **never refuses a step**: the document says that its steps are not kept
//!   ([`Keeper::unkept`]) and the next step tries again with all of them.
//! - The writing itself is [`super::step_write`]'s: a step is on disk when its command answers, written in the
//!   order the steps were made in, and a large one is written without holding up the other documents.
//! - A document that closes, or starts over, removes its file. A studio that is closed with steps the change list
//!   lacks leaves the file, named as one kept on purpose ([`super::kept_names`]); one told to discard them removes
//!   it and says so when it cannot.
//! - A file is removed after a bring-back only when every record of it was read and every step made. Otherwise it is
//!   set aside, unchanged, and what was wrong with it and where is said ([`Left::unread`]).
//!
//! A file is the eight bytes `SHSTEPS1` and then records, each its length, a kind, its bytes and four bytes of their
//! SHA-256: a head, then a step (a new step takes the place of those undone before it) or how many steps are in
//! effect. A record that is not whole ends the reading: no step after it is made, since each builds on the one
//! before.
//!
//! A document that put its file into the change list keeps two more records ([`Staged`]): the file its steps began
//! on, once, and the SHA-256 of what it put into the list. The next studio opens the document on what the list
//! holds, which is no longer the file the steps began on; it tells the steps by that SHA-256 and makes them again on
//! the file they began on, which the kept file carries. No step is ever made on a file it was not made on before.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::edit::project::Unread;

use super::kept_names::{self, LeftHow, Settled};
use super::mesh_doc::keep::{left, now_ms, unheld};
use super::step_write::{Job, Writer};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};
use crate::table_journal::remove_held;

pub(super) const MAGIC: &[u8; 8] = b"SHSTEPS1";
pub(super) const SUFFIX: &str = ".shsteps";
/// The layout of the head and the records, written into every head.
const LAYOUT: u32 = 1;
/// The largest file of kept steps that is written or read.
pub(super) const MOST_FILE: u64 = 256 << 20;
/// The most steps one file is read with: far above what a document keeps, far below what would fill memory.
const MOST_READ_STEPS: usize = 100_000;
pub(super) const HEAD: u8 = 0;
pub(super) const STEP: u8 = 1;
pub(super) const DONE: u8 = 2;
/// The file the steps began on.
pub(super) const BASE: u8 = 3;
/// The SHA-256 of what the document put into the change list, and with how many steps in effect it is that file
/// (a word; all bits set: with no number of them).
pub(super) const LISTED: u8 = 4;

/// What a document that put its file into the change list keeps beside its steps.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Staged {
    /// The file the steps began on.
    pub base: Arc<Vec<u8>>,
    /// The SHA-256 of the file the document put into the list.
    pub listed: [u8; 32],
    /// With this many steps in effect the document is what the list holds; `None` when no number of them is.
    pub done: Option<usize>,
}

impl Staged {
    /// The bytes of its `LISTED` record.
    pub(super) fn listed_bytes(&self) -> Vec<u8> {
        let done = self
            .done
            .map_or(u32::MAX, |n| n.min(u32::MAX as usize - 1) as u32);
        [&self.listed[..], &done.to_le_bytes()].concat()
    }
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// Whose steps a file holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Head {
    layout: u32,
    /// "clip" or "picture".
    what: String,
    /// The SHA-256 of the file the steps began on, in hex.
    base: String,
    /// When the file was started, in milliseconds since 1970.
    at: u64,
    studio: String,
}

/// Everything a document keeps: its steps, each as the bytes the document makes of it, and how many are in effect.
#[derive(Debug)]
pub(crate) struct Whole {
    pub steps: Vec<Vec<u8>>,
    pub done: usize,
}

pub(super) fn record(kind: u8, bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(bytes.len() + 1);
    body.push(kind);
    body.extend_from_slice(bytes);
    let mut out = (body.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(&sha256(&body)[..4]);
    out.extend_from_slice(&body);
    out
}

/// Where a document keeps its steps, and whether it does. What it makes is written by its [`Writer`], at once
/// ([`Self::step`], [`Self::done`]) or after the documents' lock is let go ([`Self::step_later`],
/// [`Self::done_later`], then [`Writer::flush`] and [`Self::settle`]).
#[derive(Debug)]
pub(crate) struct Keeper {
    dir: Option<PathBuf>,
    key: String,
    what: &'static str,
    /// A file was begun for the steps the document has now.
    begun: bool,
    /// What the document put into the change list, once it did ([`Self::listed_later`]).
    staged: Option<Staged>,
    /// The file the document has now holds the file its steps began on.
    based: bool,
    writer: Arc<Writer>,
}

impl Keeper {
    /// A keeper that keeps nothing: a document before it is opened for a view, and a studio without a profile.
    pub(crate) fn none(what: &'static str) -> Self {
        Self {
            dir: None,
            key: String::new(),
            what,
            begun: false,
            staged: None,
            based: false,
            writer: Arc::default(),
        }
    }

    /// The keeper of the steps of the file `title` of `archive`; `what` is "clip" or "picture", `folder` theirs.
    pub(crate) fn of(
        state: &AppState,
        archive: &OpenArchive,
        title: &str,
        what: &'static str,
        folder: &str,
    ) -> Self {
        let dir = (state.profile.as_deref())
            .map(|profile| crate::table_journal::Journals::dir(profile).join(folder));
        Self {
            dir,
            key: crate::table_journal::Journals::key(&archive.canonical, title),
            ..Self::none(what)
        }
    }

    fn head(&self, base: &[u8; 32]) -> Head {
        Head {
            layout: LAYOUT,
            what: self.what.to_owned(),
            base: hex::encode(base),
            at: now_ms(),
            studio: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    /// Why the steps are not on disk now, when they are not; said to whoever looks at the document.
    pub(crate) fn unkept(&self) -> Option<String> {
        self.writer.unkept()
    }

    /// The document says `why` its steps are not on disk, until they are again.
    pub(crate) fn say_unkept(&self, why: &str) {
        self.writer.say_unkept(Some(why.to_owned()));
    }

    /// The writer of this document's file, to [`Writer::flush`] after the documents' lock is let go.
    pub(crate) fn writer(&self) -> Arc<Writer> {
        Arc::clone(&self.writer)
    }

    fn whole_job(&mut self, base: &[u8; 32], whole: Whole) -> Option<Job> {
        let dir = self.dir.clone()?;
        self.begun = true;
        self.based = self.staged.is_some();
        Some(Job::Anew {
            dir,
            key: self.key.clone(),
            head: self.head(base),
            whole,
            staged: self.staged.clone().map(Box::new),
        })
    }

    /// The document put the file of the SHA-256 `listed` into its client's change list, and with `done` of its steps
    /// in effect it is that file. This waits to be written, like a step ([`Self::step_later`]): the file the steps
    /// began on (`original`) once, then what the list holds. Asked only of a document that has steps.
    pub(crate) fn listed_later(
        &mut self,
        original: &[u8],
        (listed, done): ([u8; 32], Option<usize>),
        base: &[u8; 32],
        whole: impl FnOnce() -> Whole,
    ) {
        if self.dir.is_none() {
            return;
        }
        let staged = Staged {
            base: match &self.staged {
                Some(before) => Arc::clone(&before.base),
                None => Arc::new(original.to_vec()),
            },
            listed,
            done,
        };
        let record = staged.listed_bytes();
        let first = (!self.based).then(|| Arc::clone(&staged.base));
        self.staged = Some(staged);
        if !self.begun || self.writer.wants_whole() {
            if let Some(job) = self.whole_job(base, whole()) {
                self.writer.put(job);
            }
            return;
        }
        if let Some(bytes) = first {
            self.writer.put(Job::Record {
                kind: BASE,
                bytes: bytes.to_vec(),
            });
            self.based = true;
        }
        self.writer.put(Job::Record {
            kind: LISTED,
            bytes: record,
        });
    }

    /// [`Self::listed_later`], on disk when this answers.
    pub(crate) fn listed(
        &mut self,
        original: &[u8],
        listed: ([u8; 32], Option<usize>),
        base: &[u8; 32],
        whole: impl Fn() -> Whole,
    ) {
        self.listed_later(original, listed, base, &whole);
        self.writer.flush();
        self.settle(base, whole);
    }

    /// The document was brought back as one that had put its file into the change list: its own file says so too.
    pub(crate) fn set_staged(&mut self, staged: Option<Staged>) {
        self.staged = staged;
    }

    /// The record `bytes` of `kind` waits to be written: after those the file has, or, for the first step and for a
    /// file that lacks one, as part of everything in a new file (`whole` is then asked, and taken).
    fn later<W: FnOnce() -> Whole>(
        &mut self,
        kind: u8,
        bytes: Vec<u8>,
        base: &[u8; 32],
        whole: &mut Option<W>,
    ) {
        if self.dir.is_none() {
            return;
        }
        let job = match whole.take_if(|_| !self.begun || self.writer.wants_whole()) {
            Some(whole) => self.whole_job(base, whole()),
            None => Some(Job::Record { kind, bytes }),
        };
        if let Some(job) = job {
            self.writer.put(job);
        }
    }

    /// The step `step`, just made, waits to be written. `whole`: everything the document has, the step among it,
    /// for a file that is begun anew; `base`: the file the steps began on. The caller flushes the [`Self::writer`]
    /// once it let the documents go, and [`Self::settle`]s when it has them again.
    pub(crate) fn step_later(
        &mut self,
        step: Vec<u8>,
        base: &[u8; 32],
        whole: impl FnOnce() -> Whole,
    ) {
        self.later(STEP, step, base, &mut Some(whole));
    }

    /// How many steps are in effect now waits to be written ([`Self::step_later`]).
    pub(crate) fn done_later(
        &mut self,
        done: usize,
        base: &[u8; 32],
        whole: impl FnOnce() -> Whole,
    ) {
        let bytes = (done.min(u32::MAX as usize) as u32).to_le_bytes().to_vec();
        self.later(DONE, bytes, base, &mut Some(whole));
    }

    /// After a flush: a file that a record did not go into is replaced by a whole new one, now, with everything the
    /// document has. One that could not be written whole is left for the next step to try.
    pub(crate) fn settle(&mut self, base: &[u8; 32], whole: impl FnOnce() -> Whole) {
        if self.writer.lacks()
            && let Some(job) = self.whole_job(base, whole())
        {
            self.writer.put(job);
            self.writer.flush();
        }
    }

    fn kept<W: FnOnce() -> Whole>(&mut self, kind: u8, bytes: Vec<u8>, base: &[u8; 32], whole: W) {
        let mut whole = Some(whole);
        self.later(kind, bytes, base, &mut whole);
        self.writer.flush();
        if let Some(whole) = whole {
            self.settle(base, whole);
        }
    }

    /// The step `step`, just made, is kept, and on disk when this answers. `whole`: everything the document has,
    /// the step among it, for a file that is begun anew; `base`: the file the steps began on.
    pub(crate) fn step(&mut self, step: &[u8], base: &[u8; 32], whole: impl FnOnce() -> Whole) {
        self.kept(STEP, step.to_vec(), base, whole);
    }

    /// How many steps are in effect now is kept.
    pub(crate) fn done(&mut self, done: usize, base: &[u8; 32], whole: impl FnOnce() -> Whole) {
        let bytes = (done.min(u32::MAX as usize) as u32).to_le_bytes().to_vec();
        self.kept(DONE, bytes, base, whole);
    }

    /// Everything the document has is written into a new file of its own.
    pub(crate) fn anew(&mut self, base: &[u8; 32], whole: Whole) {
        if let Some(job) = self.whole_job(base, whole) {
            self.writer.put(job);
            self.writer.flush();
        }
    }

    /// Everything the document has is written into a new file of its own when its steps are not on disk now: asked
    /// before the studio closes, so that what it says of them is true then.
    pub(crate) fn again(&mut self, base: &[u8; 32], whole: impl FnOnce() -> Whole) {
        self.writer.flush();
        if self.unkept().is_some() {
            self.anew(base, whole());
        }
    }

    /// The document has no steps any more: its file goes.
    pub(crate) fn nothing(&mut self) {
        self.begun = false;
        // It starts again on the file the list holds: nothing it put there is told apart from that file any more.
        self.staged = None;
        self.based = false;
        self.writer.put(Job::Nothing);
        self.writer.flush();
    }

    /// The document's steps are discarded on purpose: its own file is removed now. Refused in words when it is not,
    /// and then it stays as a studio that stopped would leave it.
    pub(crate) fn discard_own(&mut self) -> Result<(), String> {
        self.begun = false;
        self.writer.discard_own()
    }

    /// The studio closes with steps the change list lacks: the file stays, and its name says that it was kept on
    /// purpose and not left by a studio that stopped.
    pub(crate) fn close_kept(&mut self) -> Result<(), String> {
        self.begun = false;
        self.writer.close_kept()
    }

    /// A keeper in the folder `dir`, for the tests of this file.
    #[cfg(test)]
    pub(crate) fn at(dir: PathBuf, key: &str, what: &'static str) -> Self {
        Self {
            dir: Some(dir),
            key: key.to_owned(),
            ..Self::none(what)
        }
    }
}

/// The steps a file holds, as far as it is whole.
#[derive(Debug, PartialEq)]
pub(crate) struct Left {
    pub head: Head,
    pub steps: Vec<Vec<u8>>,
    pub done: usize,
    /// A record was not whole: it and what follows it are not among the steps.
    pub torn: bool,
    /// Which record that is, where, and whether it is cut off or damaged.
    pub unread: Option<Unread>,
    /// What the document had put into the change list, with the file its steps began on.
    pub staged: Option<Staged>,
}

impl Left {
    /// Whether these steps are those of a document that shows the file of the SHA-256 `shows`: they began on it,
    /// or the document that made them put it into the change list and the file they began on is kept here.
    pub(crate) fn fits(&self, shows: &[u8; 32]) -> bool {
        self.head.base == hex::encode(shows) || self.on_listed(shows)
    }

    /// The document shows what the steps' document put into the list, not the file they began on.
    pub(crate) fn on_listed(&self, shows: &[u8; 32]) -> bool {
        self.head.base != hex::encode(shows)
            && self.staged.as_ref().is_some_and(|s| s.listed == *shows)
    }
}

/// The record `rest` begins with and what follows it; or whether it is cut off (`Err(true)`) or all there and not
/// matching its sum (`Err(false)`).
fn next(rest: &[u8]) -> Result<(&[u8], &[u8]), bool> {
    let (lead, body) = rest.split_at_checked(8).ok_or(true)?;
    let len = u32::from_le_bytes([lead[0], lead[1], lead[2], lead[3]]) as usize;
    let (body, after) = body.split_at_checked(len).ok_or(true)?;
    if len > 0 && sha256(body)[..4] == lead[4..8] {
        Ok((body, after))
    } else {
        Err(false)
    }
}

/// Reads a file of kept steps. Refused when it is no such file or of a layout this studio does not read.
pub(crate) fn read(bytes: &[u8]) -> Result<Left, String> {
    let Some(mut rest) = bytes.strip_prefix(MAGIC) else {
        return Err("it is no file of kept steps".to_owned());
    };
    let (mut head, mut steps, mut done) = (None::<Head>, Vec::new(), 0usize);
    let (mut began_on, mut listed) = (None, None);
    let (mut record, mut unread) = (1usize, None);
    while !rest.is_empty() {
        let (body, after) = match next(rest) {
            Ok(whole) => whole,
            Err(cut) => {
                let at = bytes.len() - rest.len();
                unread = Some(Unread::at(record, at, bytes.len(), cut));
                break;
            }
        };
        rest = after;
        record += 1;
        match (body[0], &body[1..]) {
            (HEAD, bytes) if head.is_none() => {
                let read: Head = serde_json::from_slice(bytes)
                    .map_err(|e| format!("its head is not read: {e}"))?;
                if read.layout > LAYOUT {
                    return Err(format!(
                        "it is in layout {}, written by a later studio; this one reads up to layout {LAYOUT}",
                        read.layout
                    ));
                }
                head = Some(read);
            }
            (STEP, bytes) if head.is_some() => {
                if done >= MOST_READ_STEPS {
                    return Err(format!(
                        "it holds more than {MOST_READ_STEPS} steps, which no document keeps"
                    ));
                }
                steps.truncate(done);
                steps.push(bytes.to_vec());
                done = steps.len();
            }
            (DONE, &[a, b, c, d]) if head.is_some() => {
                done = (u32::from_le_bytes([a, b, c, d]) as usize).min(steps.len());
            }
            (BASE, bytes) => match &head {
                Some(head) if head.base == hex::encode(sha256(bytes)) => {
                    began_on = Some(Arc::new(bytes.to_vec()));
                }
                _ => {
                    return Err(
                        "the file it says its steps began on is not the one its head names"
                            .to_owned(),
                    );
                }
            },
            (LISTED, bytes) if head.is_some() && bytes.len() == 36 => {
                let mut sha = [0u8; 32];
                sha.copy_from_slice(&bytes[..32]);
                let n = u32::from_le_bytes([bytes[32], bytes[33], bytes[34], bytes[35]]);
                listed = Some((sha, (n != u32::MAX).then_some(n as usize)));
            }
            _ => return Err("it holds a record this studio does not know".to_owned()),
        }
    }
    let head = head.ok_or_else(|| match &unread {
        Some(unread) => format!("its head was not read. {}", unread.words()),
        None => "it has no head: the studio stopped before it wrote one".to_owned(),
    })?;
    // What went into the list is of use only with the file the steps began on beside it.
    let staged = began_on
        .zip(listed)
        .map(|(base, (listed, done))| Staged { base, listed, done });
    Ok(Left {
        head,
        steps,
        done,
        torn: unread.is_some(),
        unread,
        staged,
    })
}

/// A file of steps a studio that stopped left of the file a document is open on.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptSteps {
    /// Its name in the folder of kept steps.
    pub file: String,
    /// When it was started, in milliseconds since 1970.
    pub at: u64,
    pub studio: String,
    pub steps: usize,
    pub done: usize,
    /// Its steps began on the file the document shows: they can be brought back.
    pub fits: bool,
    /// Why it cannot be brought back.
    pub why: Option<String>,
    pub torn: bool,
    /// How it came to be left: by a studio that stopped, by one that was closed, or set aside after a bring-back.
    pub how: LeftHow,
    /// Which record of it is not whole and where, in words; its steps before that record can be brought back.
    pub damage: Option<String>,
}

fn described(file: String, read: Result<Left, String>, what: &str, base: &[u8; 32]) -> KeptSteps {
    let how = kept_names::how(&file, SUFFIX);
    match read {
        Ok(left) => {
            let why = if left.head.what != what {
                Some(format!("it is of a {}", left.head.what))
            } else if !left.fits(base) {
                Some(
                    "its steps began on another file than the one the change list holds now"
                        .to_owned(),
                )
            } else {
                None
            };
            KeptSteps {
                file,
                at: left.head.at,
                studio: left.head.studio,
                steps: left.steps.len(),
                done: left.done,
                fits: why.is_none(),
                why,
                torn: left.torn,
                how,
                damage: left.unread.as_ref().map(Unread::words),
            }
        }
        Err(why) => KeptSteps {
            file,
            at: 0,
            studio: String::new(),
            steps: 0,
            done: 0,
            fits: false,
            why: Some(why),
            torn: false,
            how,
            damage: None,
        },
    }
}

/// Settles the left file at `path` after its steps were brought back into a document that keeps them itself
/// ([`kept_names::settle`]). `all`: every record of it was read and every step made.
pub(crate) fn settle(path: &std::path::Path, all: bool) -> Settled {
    kept_names::settle(path, SUFFIX, all)
}

/// The end of a bring-back from the left file at `path`, once the document has written the steps into a file of its
/// own: the left file is settled, what became of it is added to `notes`, and the files left now are answered.
/// `all`: every record of the left file was read and every step made. While the document's own steps are not on
/// disk the left file is not touched: it is the one copy.
pub(crate) fn settled(
    keeper: &Keeper,
    path: &std::path::Path,
    all: bool,
    base: &[u8; 32],
    notes: &mut Vec<String>,
) -> Vec<KeptSteps> {
    if keeper.unkept().is_some() {
        notes.push(
            "The kept file stays where it is, unchanged: this document's own steps are not on disk yet.".to_owned(),
        );
    } else {
        notes.extend(settle(path, all).words());
    }
    found(keeper, base)
}

/// Why the folder of kept steps could not be listed, in the words of a kept file that cannot be brought back. None:
/// the folder is not there, which is what a studio that never kept a step leaves.
pub(crate) fn unlisted(e: &std::io::Error) -> Option<String> {
    (e.kind() != std::io::ErrorKind::NotFound).then(|| {
        format!(
            "the folder of kept steps could not be listed ({e}): what a studio left of this file there, if it \
             left anything, is not shown"
        )
    })
}

/// The files left of the keeper's file by a studio that stopped, oldest first, each said against `base`, the file
/// the document shows. One a running studio holds is not among them. A folder that cannot be listed is one line
/// that says so, under no file's name: nothing is brought back or removed through it.
pub(crate) fn found(keeper: &Keeper, base: &[u8; 32]) -> Vec<KeptSteps> {
    let Some(dir) = &keeper.dir else {
        return Vec::new();
    };
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) => {
            // No folder yet: nothing was ever kept. Any other failure is not "nothing was left".
            return (unlisted(&e).into_iter())
                .map(|why| described(String::new(), Err(why), keeper.what, base))
                .collect();
        }
    };
    let prefix = format!("{}-", keeper.key);
    let mut names: Vec<String> = (files.flatten())
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(SUFFIX))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let read = match left(&dir.join(&name)) {
            Ok(None) => continue,
            Ok(Some(bytes)) => read(&bytes),
            Err(e) => Err(e.to_string()),
        };
        out.push(described(name, read, keeper.what, base));
    }
    out
}

/// How many files a studio that stopped left of the keeper's file: asked before a document is opened, so that its
/// view opens one to offer them.
pub(crate) fn waiting(keeper: &Keeper) -> usize {
    let Some(dir) = &keeper.dir else {
        return 0;
    };
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        // What cannot be listed is said by the document ([`found`]): it is opened for that.
        Err(e) => return usize::from(unlisted(&e).is_some()),
    };
    let prefix = format!("{}-", keeper.key);
    (files.flatten())
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(SUFFIX))
        .filter(|n| unheld(&dir.join(n)))
        .count()
}

/// A name the document was told of ([`found`]), as a path in its folder: nothing else is read or removed.
fn told(keeper: &Keeper, known: &[KeptSteps], file: &str) -> CommandResult<PathBuf> {
    if file.is_empty() {
        // The line that says the folder could not be listed: it names no file.
        return Err(refuse(
            "The folder of kept steps could not be listed, so no kept file is named here: nothing was done.",
        ));
    }
    match (&keeper.dir, known.iter().any(|f| f.file == file)) {
        (Some(dir), true) => Ok(dir.join(file)),
        _ => Err(refuse(
            "These kept steps are not among those this document was told of: nothing was done.",
        )),
    }
}

/// The steps of the kept file `file`, which began on `base`, and where it is. Refused when a studio holds it, when
/// it is not read, or when its steps began on another file.
pub(crate) fn take(
    keeper: &Keeper,
    known: &[KeptSteps],
    file: &str,
    base: &[u8; 32],
) -> CommandResult<(PathBuf, Left)> {
    let path = told(keeper, known, file)?;
    let bytes = left(&path)
        .map_err(|e| {
            refuse(format!(
                "The kept steps were not read ({e}): nothing was brought back."
            ))
        })?
        .ok_or_else(|| {
            refuse("Another studio holds these kept steps now: nothing was brought back.")
        })?;
    let read = read(&bytes).map_err(|why| {
        refuse(format!(
            "The kept steps were not read ({why}): nothing was brought back."
        ))
    })?;
    if read.head.what != keeper.what || !read.fits(base) {
        return Err(refuse(
            "The kept steps began on another file than the one the change list holds now: nothing was brought back.",
        ));
    }
    Ok((path, read))
}

/// Removes the kept file `file` the document was told of.
pub(crate) fn discard(keeper: &Keeper, known: &[KeptSteps], file: &str) -> CommandResult<()> {
    let path = told(keeper, known, file)?;
    match left(&path) {
        Ok(None) => Err(refuse(
            "Another studio holds these kept steps now: nothing was removed.",
        )),
        Ok(Some(_)) | Err(_) => remove_held(&path)
            .or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
            .map_err(|e| refuse(format!("The kept steps were not removed: {e}."))),
    }
}

/// What a document says after steps were brought back: how many, how many in effect, and what was left out.
pub(crate) fn brought(
    of: usize,
    taken: usize,
    done: usize,
    stopped: Option<String>,
    unread: Option<&Unread>,
) -> Vec<String> {
    let some = |n: usize| format!("{n} {}", if n == 1 { "step" } else { "steps" });
    let mut notes = vec![format!(
        "{} of the kept steps {} brought back, {done} in effect. Nothing is in the change list until you add it.",
        some(taken),
        if taken == 1 { "was" } else { "were" },
    )];
    if let Some(why) = stopped {
        notes.push(format!(
            "The file holds {}: step {} was refused ({}), and it and those after it were not brought back.",
            some(of),
            taken + 1,
            why.trim_end_matches('.')
        ));
    }
    if let Some(unread) = unread {
        notes.push(format!(
            "The kept file is not whole. {} Only the steps before that record were brought back.",
            unread.words()
        ));
    }
    notes
}

/// The first of [`brought`]'s lines for steps of a document that had put its file into the change list: the list is
/// not empty of it. `changed`: the steps in effect are not what the list holds.
pub(crate) fn brought_on_listed(notes: &mut [String], changed: bool) {
    const NOTHING: &str = "Nothing is in the change list until you add it.";
    if let Some(first) = notes.first_mut() {
        *first = first.replace(
            NOTHING,
            if changed {
                "The change list holds the file as this document last put it there: what was made since is not in \
                 it until you add it."
            } else {
                "The change list holds the file as these steps make it."
            },
        );
    }
}

/// One byte inside record `record` (counted from 1, the head first) of a kept file's `bytes` is changed, as a disk
/// that went bad would: for the tests of the documents that keep their steps here.
#[cfg(test)]
pub(crate) fn damage(bytes: &mut [u8], record: usize) {
    let mut at = MAGIC.len();
    for _ in 1..record {
        let len = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        at += 8 + len as usize;
    }
    bytes[at + 9] ^= 0x20;
}

#[cfg(test)]
#[path = "step_keep_tests.rs"]
mod tests;
