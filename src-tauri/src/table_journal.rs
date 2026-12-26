//! The journal of each open table of a client (ADR-03): every step, written to a file of the local profile as it is
//! made, so that a studio that stops takes none of them with it. What a journal holds and how it is brought back is
//! the session's ([`studio_formats::tables::session`], journal.rs); this is where the files are, what happens when
//! one cannot be written, and what a table opened again is offered.
//!
//! - The files are in `%LOCALAPPDATA%\<studio>\journal`, never in or under a client's folder. One is named after the
//!   client's path and the table's name, the moment it was started and the process that started it.
//! - A journal in use is held open so that no other program opens it for writing: one that does open so was left by
//!   a studio that stopped, and is offered ([`Journals::found`]).
//! - A step is in the file before the edit's command answers; the disk is asked to hold it at most
//!   [`SYNC_EVERY`] later. A file that cannot be written **never refuses an edit**: the steps wait in memory, the
//!   table says so until it is put right ([`Session::steps_trouble`]), and [`Journals::retry`] tries again.
//! - A save tells the journal the bytes it is about to write, before it writes them ([`Journals::saving`]).
//! - Text typed into a value and not entered yet is no step. The window sends it as it is typed
//!   ([`Journals::keep_typed`]); it is kept in a file beside the journal and, after a stop, shown to be copied. It is
//!   never put into the table by the studio itself.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::error::in_use;
use studio_formats::share::{self, Hold as Share};
use studio_formats::tables::Step;
use studio_formats::tables::session::{
    BeforeStep, Brought, GroupTable, JournalHead, JournalPart, Marks, RECORD_AGAIN, RECORD_BACK,
    RECORD_BROKE, RECORD_SAVING, RECORD_STEP, Session, StepGroup, StepSink, journal_frame,
    journal_part, journal_read, journal_record, journal_saving, journal_saving_sha, journal_since,
    journal_start, journal_whole, journal_whole_record,
};

use crate::commands::tables::{TableState, doc_state, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, TableDoc};

/// The folder of the journals in the studio's own folder of the local profile.
const FOLDER: &str = "journal";
const SUFFIX: &str = ".wal";
/// The disk is asked to hold what was written at most this long after it was.
const SYNC_EVERY: Duration = Duration::from_millis(250);
/// A journal stops at this size: what it holds stays, and no further step is kept until the table is saved.
const MOST: u64 = 64 << 20;
/// How far past [`MOST`] a journal's file can be: the step that passed it, and its head.
const SLACK: u64 = MOST;
/// What a file of typed text is named: its journal's name and this.
const TYPED: &str = ".typed";
/// The file of the journals' folder that names the actions over several tables a journal held a whole part of
/// when it went: one line to each. A journal goes when its table is saved or closed, and what it knew of an action
/// would go with it while another table's journal still hangs on it.
const SAID: &str = "whole.said";
/// The most lines that file keeps: past it the older half goes.
const SAID_MOST: usize = 2000;
/// The most actions noted as not yet said to be whole ([`Journals::whole_later`]); the oldest goes first.
const NOT_WHOLE_MOST: usize = 64;
/// The most typed text kept of one table, in bytes; more is refused, and said.
const TYPED_MOST: usize = 1 << 20;
/// The most places of the window that hold typed text of one table (the grid's editor, Quick edit's record).
const TYPED_PLACES: usize = 8;

/// Text typed into the value at `path` and not entered yet. `was`: what the value showed when the typing began.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedOne {
    pub path: Vec<Step>,
    pub text: String,
    #[serde(default)]
    pub was: Option<String>,
}

/// What a file of typed text holds: when it was written, and the text of each place of the window that holds some.
#[derive(Debug, Default, Serialize, Deserialize)]
struct TypedFile {
    at: u64,
    typed: BTreeMap<String, Vec<TypedOne>>,
}

/// Typed text left by a studio that stopped, as the window is told of it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypedFound {
    /// Its file's name: what [`table_typed_drop`] takes.
    pub file: String,
    pub at: u64,
    pub typed: Vec<TypedOne>,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Opens `path` so that no other program opens it for writing while this one holds it.
fn held(path: &Path, new: bool) -> std::io::Result<File> {
    let mut how = OpenOptions::new();
    how.read(true).write(true);
    match new {
        true => how.create_new(true),
        false => how.create(true),
    };
    share::open(&mut how, path, Share::Writer)
}

/// What a record takes in the file beside its own bytes: its length and its sum.
const FRAME: u64 = 12;
/// How old a temporary file in the journals' folder is before it is taken for one a stop left.
const TEMP_LEFT_AFTER: Duration = Duration::from_secs(600);

/// Removes the temporary files a stop left in the journals' folder between their making and their renaming (the text
/// typed and not entered is written so): no studio reads them again, and they hold what was typed. A young one may
/// be another window's, being written now, and stays. Journals and kept text are never touched here.
fn sweep_temps(dir: &Path) {
    let Ok(files) = std::fs::read_dir(dir) else {
        return;
    };
    for file in files.flatten() {
        let temp = file.file_name().to_string_lossy().starts_with(".tmp");
        let age =
            (file.metadata().and_then(|m| m.modified()).ok()).and_then(|at| at.elapsed().ok());
        if temp
            && age.is_some_and(|age| age > TEMP_LEFT_AFTER)
            && let Err(e) = remove_held(file.path())
        {
            tracing::warn!(
                "{}: a temporary file left there was not removed: {e}",
                file.path().display()
            );
        }
    }
}

/// How often, and how far apart, a held file is asked for again before it is taken for held. The studio's own thread
/// that asks the disk to hold the journals has each open for a moment at a time, and so has a studio that is closing.
const HELD_TRIES: u32 = 5;
const HELD_WAIT: Duration = Duration::from_millis(10);

/// What `ask` answers once the file is not held for a moment any more; its last answer when it stays held.
pub(crate) fn past_a_moment<T>(mut ask: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut tries = HELD_TRIES;
    loop {
        match ask() {
            Err(e) if in_use(&e) && tries > 1 => {
                tries -= 1;
                std::thread::sleep(HELD_WAIT);
            }
            done => return done,
        }
    }
}

/// Removes a file of the journals' folder, past a moment's hold on it.
pub(crate) fn remove_held(path: impl AsRef<Path>) -> std::io::Result<()> {
    past_a_moment(|| share::remove_unheld(path.as_ref()))
}

/// When the file of typed text at `path` was written, if it holds some, as [`Journals::found_typed`] would offer
/// it. Only read.
fn typed_left(path: &Path) -> Option<u64> {
    let small = std::fs::metadata(path).is_ok_and(|m| m.len() <= 4 * TYPED_MOST as u64);
    let read = small.then(|| std::fs::read(path).ok()).flatten();
    let file = read.and_then(|b| serde_json::from_slice::<TypedFile>(&b).ok())?;
    let some = file.typed.values().any(|texts| !texts.is_empty());
    some.then_some(file.at)
}

/// The bytes of the journal at `path` when no studio holds it; `None` while one does.
fn left(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let mut how = OpenOptions::new();
    how.read(true).write(true);
    match past_a_moment(|| share::open(&mut how, path, Share::Alone)) {
        Ok(mut file) => {
            // Never read whole into memory on its own word: no journal the studio writes is larger than this.
            if file.metadata()?.len() > MOST + SLACK {
                return Err(std::io::Error::other(format!(
                    "it is larger than any journal the studio writes ({} MiB)",
                    MOST >> 20
                )));
            }
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut bytes)?;
            Ok(Some(bytes))
        }
        Err(e) if in_use(&e) => Ok(None),
        Err(e) => Err(e),
    }
}

/// One journal's file and what is known of it.
#[derive(Debug)]
struct Writer {
    dir: PathBuf,
    key: String,
    path: PathBuf,
    file: Option<File>,
    head: JournalHead,
    /// The SHA-256 of the bytes the table is of now: the journal's own base, or those of the save it was told of.
    base: [u8; 32],
    /// The bytes of the file that are whole.
    good: u64,
    /// The frames that are not in the file yet: it could not be written.
    waiting: Vec<u8>,
    /// Why steps are not being kept, in words for whoever edits the table.
    trouble: Option<String>,
    /// No further step is kept until the table is saved: the journal is at its size, or has no place.
    stopped: bool,
    unsynced: bool,
    /// The save the journal was told of last: its bytes' SHA-256 and the revision they hold.
    saving: Option<([u8; 32], u64)>,
    /// A step was made after that save's revision.
    later: bool,
    /// The save at this revision is of some of the table's changes (`table_stage_only`).
    some_at: Option<u64>,
    /// The save told of last was such a one: its Undo comes after it, into the same file.
    saved_some: bool,
    /// What is not being kept beside the steps (the text typed and not entered), in words. It stops no step.
    notice: Option<String>,
    /// The journal has no place to be kept in (it would be inside the client's folder): a save does not start it.
    no_place: bool,
    /// The steps kept in it (not the notes).
    steps: usize,
    /// It holds a mark of an action over several tables: before its file goes, what it says of them is written
    /// down ([`remember_whole`]).
    marked: bool,
    /// The text typed and not entered, by the place of the window that holds it.
    typed: BTreeMap<String, Vec<TypedOne>>,
}

impl Writer {
    /// A name no file has: a journal started again within the millisecond would otherwise get the name of the one
    /// before it, which still stands there.
    fn path_in(dir: &Path, key: &str) -> PathBuf {
        let (mut at, id) = (crate::project::now_ms(), std::process::id());
        loop {
            let path = dir.join(format!("{key}.{at}-{id}{SUFFIX}"));
            if path.symlink_metadata().is_err() {
                return path;
            }
            at += 1;
        }
    }

    fn typed_path(&self) -> PathBuf {
        let mut name = self.path.clone().into_os_string();
        name.push(TYPED);
        name.into()
    }

    /// Writes the typed text beside the journal, whole, or removes its file when there is none.
    fn write_typed(&mut self) {
        let path = self.typed_path();
        let done = match self.typed.is_empty() {
            true => match remove_held(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
            false => {
                let file = TypedFile {
                    at: crate::project::now_ms(),
                    typed: self.typed.clone(),
                };
                let bytes = serde_json::to_vec(&file).map_err(std::io::Error::other);
                bytes.and_then(|bytes| {
                    std::fs::create_dir_all(&self.dir)?;
                    studio_formats::archive::extract::write_atomically(&path, &bytes)
                        .map_err(|e| std::io::Error::other(e.to_string()))
                })
            }
        };
        self.notice = done.err().map(|e| {
            tracing::warn!("the typed text beside {} could not be written: {e}", self.path.display());
            format!(
                "The text you are typing is not being kept for crash recovery: it could not be written in {} ({e}).                  Entered values are not touched by this.",
                self.dir.display()
            )
        });
    }

    fn failed(&mut self, what: &str, why: &std::io::Error) {
        tracing::warn!(
            "the journal {} could not be {what}: {why}",
            self.path.display()
        );
        self.trouble = Some(format!(
            "Crash recovery is off for this table: its steps could not be {what} in {} ({why}). Your edits are in the \
             table and nothing is lost while the studio stays open. Try again once the disk is back, or save the table.",
            self.dir.display()
        ));
    }

    /// Puts what waits into the file, which is made first when there is none.
    fn flush(&mut self) {
        if self.stopped || self.waiting.is_empty() {
            return;
        }
        if self.file.is_none() {
            // A journal's first bytes go into a file made for them: never into one that stood there under its name.
            let made =
                std::fs::create_dir_all(&self.dir).and_then(|()| held(&self.path, self.good == 0));
            match made {
                Ok(file) => self.file = Some(file),
                Err(e) => return self.failed("written", &e),
            }
        }
        let Some(file) = self.file.as_mut() else {
            return;
        };
        // What an earlier write left half done is cut off; a file shorter than what was whole lost steps.
        let whole = file.metadata().and_then(|m| match m.len() < self.good {
            true => Err(std::io::Error::other("the file is shorter than it was")),
            false => file.set_len(self.good),
        });
        let written = whole
            .and_then(|()| file.seek(SeekFrom::End(0)))
            .and_then(|_| file.write_all(&self.waiting));
        match written {
            Ok(()) => {
                self.good += self.waiting.len() as u64;
                self.waiting = Vec::new();
                self.trouble = None;
                self.unsynced = true;
                if self.good > MOST {
                    self.stop(format!(
                        "Crash recovery holds this table's steps up to here only: they passed {} MiB. Save the table \
                         to start it again.",
                        MOST >> 20
                    ));
                }
            }
            Err(e) => {
                self.file = None;
                self.failed("written", &e);
            }
        }
    }

    fn stop(&mut self, why: String) {
        self.stopped = true;
        self.waiting = Vec::new();
        self.trouble = Some(why);
    }

    fn keep(&mut self, record: &[u8]) {
        if self.stopped {
            return;
        }
        if let Some((kind, revision)) = journal_record(record) {
            let step = matches!(kind, RECORD_STEP | RECORD_BACK | RECORD_AGAIN);
            self.steps += usize::from(step);
            self.later |=
                kind != RECORD_SAVING && self.saving.is_some_and(|(_, saved)| revision > saved);
        }
        self.marked |= is_mark(record);
        self.waiting.extend_from_slice(&journal_frame(record));
        if self.waiting.len() as u64 > MOST {
            return self.stop(format!(
                "Crash recovery is off for this table until it is saved: more than {} MiB of its steps could not be \
                 written in {}.",
                MOST >> 20,
                self.dir.display()
            ));
        }
        // After a failure nothing is tried by itself: the next step would fail the same way, once for every key.
        if self.trouble.is_none() {
            self.flush();
        }
    }

    fn sync(&mut self) {
        if let Some(file) = self.file.as_ref().filter(|_| self.unsynced) {
            self.unsynced = false;
            if let Err(e) = file.sync_data() {
                self.failed("put on the disk", &e);
                // Asked again at the next try: the disk has not said it holds them.
                self.unsynced = true;
            }
        }
    }

    /// Everything given to the journal is in its file, and the disk said it holds it.
    fn holds_all(&mut self) -> bool {
        self.sync();
        !self.stopped && self.trouble.is_none() && self.waiting.is_empty() && self.file.is_some()
    }

    /// Starts the journal again in a new file, of the bytes `base` and the steps that lead from them to `session`.
    /// Where no steps lead from the saved bytes to the table any more, no journal of them can be whole: none is
    /// started, the table says so until it is saved, and the file there was stays where it is.
    fn restart(&mut self, session: &Session, base: [u8; 32]) {
        if self.no_place {
            self.base = base;
            return;
        }
        let Some(since) = session.unsaved_as_records() else {
            self.base = base;
            return self.stop(
                "Crash recovery is off for this table until it is saved: it differs from what is saved in a way no \
                 kept step leads to. Your edits are in the table; save it to have crash recovery again."
                    .to_owned(),
            );
        };
        // More than a journal may hold (and more than one is read back from): none is started, and the file there
        // was stays, as above.
        let size: u64 = since.iter().map(|record| record.len() as u64 + FRAME).sum();
        if size > MOST {
            self.base = base;
            return self.stop(format!(
                "Crash recovery is off for this table until it is saved: its unsaved steps are more than the {} MiB \
                 a journal holds. Your edits are in the table; save it to have crash recovery again.",
                MOST >> 20
            ));
        }
        let before = (self.file.take(), self.path.clone(), self.marked);
        drop(before.0);
        self.marked = since.iter().any(|record| is_mark(record));
        let typed = self.typed_path();
        self.head = session.journal_head(
            &base,
            self.head.name.clone(),
            self.head.studio.clone(),
            crate::project::now_ms(),
        );
        self.base = base;
        self.path = Self::path_in(&self.dir, &self.key);
        (self.good, self.steps, self.unsynced) = (0, 0, false);
        (self.saving, self.later, self.some_at) = (None, false, None);
        (self.stopped, self.trouble, self.saved_some) = (false, None, false);
        self.waiting = match journal_start(&self.head) {
            Ok(start) => start,
            Err(e) => return self.stop(format!("Crash recovery is off for this table: {e}")),
        };
        for record in &since {
            // The marks of an action over several tables are records beside its step, and no steps.
            self.steps += usize::from(is_step(&record.as_slice()));
            self.waiting.extend_from_slice(&journal_frame(record));
        }
        self.flush();
        // The old file is of bytes that are no more. It goes once the disk holds the new one, and not before: a stop
        // in between must find one of the two.
        let durable = (self.file.as_ref()).is_some_and(|file| file.sync_data().is_ok());
        if durable && before.1 != self.path && is_of(&file_name(&before.1), &self.key) {
            // The parts it held are in the saved file now, and another table's journal may hang on its word.
            if before.2 {
                remember_whole_at(&self.dir, &before.1);
            }
            let _ = remove_held(before.1);
        }
        // The typed text goes with the journal it is beside.
        if typed != self.typed_path() && !self.typed.is_empty() {
            let _ = remove_held(typed);
            if !self.stopped {
                self.write_typed();
            }
        }
    }
}

/// A journal as a session's sink, and as the app's hold on it.
#[derive(Debug, Clone)]
pub(crate) struct Handle(Arc<Mutex<Writer>>);

impl StepSink for Handle {
    fn keep(&mut self, record: Vec<u8>) {
        lock(&self.0).keep(&record);
    }

    fn hold(&mut self) {
        lock(&self.0).sync();
    }

    fn trouble(&self) -> Option<String> {
        let writer = lock(&self.0);
        writer.trouble.clone().or_else(|| writer.notice.clone())
    }

    /// Whether the disk holds every step told: a notice about the text typed and not entered stops no step, and
    /// does not count here.
    fn holds(&mut self) -> bool {
        lock(&self.0).holds_all()
    }
}

/// The journals of the open tables, by table id.
#[derive(Default)]
pub(crate) struct Journals {
    /// Actions over several tables whose journals were not told that the action is whole, because the disk did not
    /// hold every table's part then: each with its tables. Told once it does ([`Journals::tell_whole_late`]).
    not_whole: Mutex<Vec<(u64, Vec<u64>)>>,
    open: Mutex<HashMap<u64, Handle>>,
    /// Every journal there is, for the thread that asks the disk to hold them.
    all: Arc<Mutex<Vec<Weak<Mutex<Writer>>>>>,
    syncing: OnceLock<()>,
    /// Held while left journals are opened to be read ([`Journals::found`], [`Journals::left_seen`]): each opens
    /// them alone, and would take the other's hold for another window's.
    scan: Mutex<()>,
}

/// A journal left by a studio that stopped, as the window is told of it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Its file's name: what [`table_journal_recover`] and [`table_journal_drop`] take.
    pub file: String,
    /// When it was started, in milliseconds since 1970.
    pub at: u64,
    /// The studio that wrote it.
    pub studio: String,
    /// The steps it would bring back onto the table as it is now.
    pub steps: usize,
    /// Whether it is of this table as it is on disk now. A journal that is not is never brought back.
    pub fits: bool,
    /// Why it does not fit, or does not read.
    pub why: Option<String>,
    /// Its last step was cut short by the stop: that one is not brought back.
    pub torn: bool,
    /// The actions over several tables the stop cut off before every table had its part: this table's part of
    /// each is not among `steps` and is not brought back.
    pub cut_off: Vec<Part>,
    /// What it would bring back hangs on a journal that does not read just now (`why` names it): an action over
    /// several tables may or may not have been whole. Brought back as it is, nothing comes; the person may bring
    /// its steps back without those actions' parts.
    pub unsure: bool,
}

/// An action over several tables, as a journal names this table's part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub name: String,
    /// Every table the action changed or was to change, this one too.
    pub tables: Vec<String>,
}

/// What studios that stopped left of one table of an open client, as told before that table is opened
/// ([`left_now`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOf {
    /// The open client the table is of.
    pub archive_id: u64,
    /// The table's place among that client's files.
    pub entry: usize,
    /// The table's name in the client.
    pub table: String,
    /// When the newest of its left journals was started, in milliseconds since 1970; 0 when none of them reads.
    pub at: u64,
    /// The steps its left journals would bring back onto the table as its bytes are now. `None`: not known before
    /// the table is opened (its bytes are none a journal names, or could not be read, or a journal does not read).
    pub steps: Option<usize>,
    /// Why a left journal of it does not read.
    pub unread: Option<String>,
}

/// One left journal of a table of an open client, as the journal alone says it ([`Journals::left_seen`]).
#[derive(Debug)]
pub(crate) struct LeftSeen {
    pub archive_id: u64,
    pub entry: usize,
    pub at: u64,
    /// The steps it would bring back for each of the bytes it can be of: its own base, and each save it names.
    pub counts: Vec<([u8; 32], usize)>,
    /// Whether those counts are what the table's own look would offer. `false`: they are the most there can be.
    pub exact: bool,
    /// Whether text typed and not entered was left beside it.
    pub typed: bool,
    /// Why it does not read.
    pub unread: Option<String>,
}

/// What [`table_journal_recover`] did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recovered {
    pub brought: usize,
    pub of: usize,
    /// Why it stopped before the last step; the journal then stays where it is.
    pub stopped: Option<String>,
    /// Edits of the earlier run that failed part way, and may have left values no step holds.
    pub broke: usize,
    /// The save of some changes that the stop cut short left the others taken back, and an edit was made after it:
    /// they are still taken back, and Undo gives them back.
    pub taken_back: bool,
    /// Actions over several tables the stop cut off: this table's part of each was not brought back, so that no
    /// table holds a part of an action that is not whole by this journal's word.
    pub cut_off: Vec<Part>,
    /// Steps brought back that are this table's part of an action over several tables: the other tables have
    /// theirs only once their own steps are brought back. Until then Undo asks before it takes this table's part
    /// back alone; after it, one Undo takes the action back in all of them ([`tie_again`]).
    pub parts: Vec<Part>,
    /// Actions that the studio stopped while they were taken back or made again table by table: the tables stand
    /// on different sides of them, so each table's step of such an action is its own again ([`tie_again`]).
    pub apart: Vec<Part>,
    pub state: TableState,
    /// The actions whose step here was tied again, for [`tie_again`].
    #[serde(skip)]
    pub(crate) tied: Vec<StepGroup>,
}

fn refuse(what: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", what)
}

impl Journals {
    /// The folder of the journals in `profile` (`%LOCALAPPDATA%`).
    pub(crate) fn dir(profile: &Path) -> PathBuf {
        profile.join(crate::edition::NAME).join(FOLDER)
    }

    /// The part of a journal's name that says which table it is of: the client's file and the table's name in it.
    pub(crate) fn key(archive: &Path, title: &str) -> String {
        let of = format!("{}\n{title}", archive.to_string_lossy()).to_lowercase();
        hex::encode(&sha256(of.as_bytes())[..8])
    }

    fn handle(&self, table: u64) -> Option<Handle> {
        lock(&self.open).get(&table).cloned()
    }

    /// Starts the journal of the table `doc`, opened as `table` from the client at `archive`. A table that is not
    /// edited, or not of bytes a save checks, has none.
    pub(crate) fn start(&self, profile: &Path, archive: &Path, table: u64, doc: &mut TableDoc) {
        let Some(base) = doc
            .on_disk
            .filter(|_| doc.older.is_none() && doc.session.editable())
        else {
            return;
        };
        let dir = Self::dir(profile);
        let key = Self::key(archive, &doc.title);
        let studio = env!("CARGO_PKG_VERSION").to_owned();
        let head = doc
            .session
            .journal_head(&base, doc.title.clone(), studio, 0);
        let mut writer = Writer {
            path: dir.join(&key),
            dir,
            key,
            file: None,
            head,
            base,
            good: 0,
            waiting: Vec::new(),
            trouble: None,
            stopped: false,
            unsynced: false,
            saving: None,
            later: false,
            some_at: None,
            saved_some: false,
            notice: None,
            no_place: false,
            steps: 0,
            marked: false,
            typed: BTreeMap::new(),
        };
        // The studio never writes into a client's folder, a journal no more than anything else.
        let client = archive.parent().unwrap_or(archive);
        if crate::project::depth_below(&writer.dir, client).is_some() {
            writer.no_place = true;
            writer.stop(format!(
                "Crash recovery is off for this table: its steps would be kept in {}, which is inside the client's \
                 folder, and the studio never writes there.",
                writer.dir.display()
            ));
        } else {
            sweep_temps(&writer.dir);
            writer.restart(&doc.session, base);
        }
        let writer = Arc::new(Mutex::new(writer));
        lock(&self.all).push(Arc::downgrade(&writer));
        let handle = Handle(writer);
        doc.session.keep_steps(Box::new(handle.clone()));
        lock(&self.open).insert(table, handle);
        self.keep_syncing();
    }

    /// Before an edit of `doc`: a journal that is no more of the table as it is starts again. The table's session was
    /// read anew (another code page), or the table was saved by a way that told the journal nothing.
    pub(crate) fn settle(&self, table: u64, doc: &mut TableDoc) {
        let (Some(handle), Some(base)) = (self.handle(table), doc.on_disk) else {
            return;
        };
        let kept = doc.session.keeps_steps();
        {
            let mut writer = lock(&handle.0);
            // Of the same bytes, and read the same way: a code page changed in place leaves the bytes as they are,
            // and steps kept under the old page's head would be refused when they are brought back.
            if kept && writer.base == base && doc.session.journal_fits(&writer.head).is_ok() {
                return;
            }
            // The save it was told of is done. Steps made since are after its record in the same file; with none,
            // the journal starts again of the saved bytes, and the file of the bytes before goes.
            // After a save of some changes the journal is never started again here: its Undo is still to come, and
            // until it is written the journal that knows of the save is the only thing that gives the others back.
            let told = kept && writer.saving.is_some_and(|(sha, _)| sha == base);
            // A journal that keeps nothing has nothing to protect there: it starts again of the saved bytes.
            if told && !writer.stopped && (writer.later || writer.saved_some) {
                writer.base = base;
                return;
            }
            writer.restart(&doc.session, base);
        }
        if !kept {
            doc.session.keep_steps(Box::new(handle));
        }
    }

    /// The save of the table as it was at `revision` is about to write bytes whose SHA-256 is `sha`: said in the
    /// journal, and on the disk, before they are written.
    pub(crate) fn saving(&self, table: u64, sha: [u8; 32], revision: u64) {
        let Some(handle) = self.handle(table) else {
            return;
        };
        let mut writer = lock(&handle.0);
        let some = writer.some_at.take() == Some(revision);
        writer.keep(&journal_saving(&sha, revision, some));
        (writer.saving, writer.later, writer.saved_some) = (Some((sha, revision)), false, some);
        writer.sync();
    }

    /// A test's failing disk: the table's journal has no file any more, and none can be made at `path`.
    #[cfg(test)]
    pub(crate) fn lose_file(&self, table: u64, path: PathBuf) {
        if let Some(handle) = self.handle(table) {
            let mut writer = lock(&handle.0);
            (writer.file, writer.path, writer.good) = (None, path, 0);
        }
    }

    /// The next save of the table, at `revision`, is of some of its changes: the step made there took the others back.
    pub(crate) fn some_next(&self, table: u64, revision: u64) {
        if let Some(handle) = self.handle(table) {
            lock(&handle.0).some_at = Some(revision);
        }
    }

    /// The journals of tables that are not in `tables` any more (their client was closed) go as a closed table's does.
    pub(crate) fn prune(&self, tables: &HashMap<u64, TableDoc>) {
        let gone: Vec<u64> = lock(&self.open)
            .keys()
            .filter(|id| !tables.contains_key(id))
            .copied()
            .collect();
        for table in gone {
            self.close(table);
        }
    }

    /// The table was closed: its journal has nothing to bring back, and goes.
    pub(crate) fn close(&self, table: u64) {
        let Some(handle) = lock(&self.open).remove(&table) else {
            return;
        };
        let mut writer = lock(&handle.0);
        writer.stopped = true;
        drop(writer.file.take());
        // Also one that could not be written to the end. Never the name a journal with no place stands for.
        if is_of(&file_name(&writer.path), &writer.key) {
            if writer.marked {
                remember_whole_at(&writer.dir, &writer.path);
            }
            if let Err(e) = remove_held(&writer.path)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(
                    "the journal {} could not be removed: {e}",
                    writer.path.display()
                );
            }
            let _ = remove_held(writer.typed_path());
        }
    }

    /// Keeps `typed`, the text typed and not entered in the place `source` of the window (the grid's editor, Quick
    /// edit's record), in place of what that place held before; none: it holds none any more. A table with no
    /// journal keeps none.
    pub(crate) fn keep_typed(
        &self,
        table: u64,
        source: String,
        typed: Vec<TypedOne>,
    ) -> CommandResult<()> {
        let Some(handle) = self.handle(table) else {
            return Ok(());
        };
        let mut writer = lock(&handle.0);
        let others = writer.typed.iter().filter(|(k, _)| **k != source);
        // Everything that is written counts: the text, what it stood for, and where it was typed.
        let step = |s: &Step| match s {
            Step::Field(name) => name.len(),
            Step::Index(_) => 8,
        };
        let size = |t: &TypedOne| {
            let path: usize = t.path.iter().map(step).sum();
            path + t.text.len() + t.was.as_ref().map_or(0, String::len) + 64
        };
        let places = others.clone().count() + 1;
        let held: usize = others.flat_map(|(_, t)| t).chain(&typed).map(size).sum();
        if held > TYPED_MOST || source.len() > 64 || places > TYPED_PLACES {
            return Err(refuse(format!(
                "More than {} KiB of text is typed and not entered: the studio keeps none of it for crash recovery \
                 until it is entered.",
                TYPED_MOST >> 10
            )));
        }
        match typed.is_empty() {
            true => drop(writer.typed.remove(&source)),
            false => drop(writer.typed.insert(source, typed)),
        }
        if !writer.stopped || writer.file.is_some() {
            writer.write_typed();
        }
        Ok(())
    }

    /// The text typed and not entered that a studio that stopped left of the table.
    pub(crate) fn found_typed(&self, table: u64) -> Vec<TypedFound> {
        let Some(handle) = self.handle(table) else {
            return Vec::new();
        };
        let (dir, key, own) = {
            let writer = lock(&handle.0);
            (writer.dir.clone(), writer.key.clone(), writer.typed_path())
        };
        let Ok(files) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for path in files.flatten().map(|f| f.path()) {
            let name = file_name(&path);
            let Some(journal) = name
                .strip_suffix(TYPED)
                .filter(|j| is_of(j, &key) && path != own)
            else {
                continue;
            };
            // Its journal is in use: another window of the studio is typing it.
            if matches!(self.alone(&dir.join(journal)), Ok(None)) {
                continue;
            }
            // Asked its size before it is read: no file of typed text the studio writes is larger.
            let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= 4 * TYPED_MOST as u64);
            let read = small.then(|| std::fs::read(&path).ok()).flatten();
            let Some(file) = read.and_then(|b| serde_json::from_slice::<TypedFile>(&b).ok()) else {
                continue;
            };
            let typed: Vec<_> = file.typed.into_values().flatten().collect();
            if typed.is_empty() {
                let _ = remove_held(&path);
                continue;
            }
            found.push(TypedFound {
                file: name,
                at: file.at,
                typed,
            });
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.at));
        found
    }

    /// Removes the left typed text `file` of the table.
    pub(crate) fn drop_typed(&self, table: u64, file: &str) -> CommandResult<()> {
        let handle = self
            .handle(table)
            .ok_or_else(|| refuse("this table keeps no typed text for crash recovery"))?;
        let (path, own, key) = {
            let writer = lock(&handle.0);
            (
                writer.dir.join(file),
                writer.typed_path(),
                writer.key.clone(),
            )
        };
        let journal = file.strip_suffix(TYPED).filter(|j| is_of(j, &key));
        if journal.is_none() || file.contains(['/', '\\', ':']) || path == own {
            return Err(refuse(format!(
                "{file} is not typed text left of this table"
            )));
        }
        // Its journal is in use: another window of the studio is typing it.
        if let Some(journal) = journal
            && matches!(self.alone(&path.with_file_name(journal)), Ok(None))
        {
            return Err(refuse("another window of the studio is typing this text"));
        }
        remove_held(&path).map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
    }

    /// The studio closes: the journals of the tables with nothing unsaved go. One with unsaved work stays, whatever
    /// was answered at the close: it is offered when its table is opened again, and dropped there.
    pub(crate) fn close_saved(&self, state: &AppState) {
        let saved: Vec<u64> = {
            let tables = state.tables();
            let open = lock(&self.open);
            let clean = |id: &&u64| tables.get(id).is_none_or(|doc| !doc.session.dirty());
            open.keys().filter(clean).copied().collect()
        };
        for table in saved {
            self.close(table);
        }
        self.sync_all();
    }

    /// Tries again to keep the steps of `doc` that wait. A file that is gone, or shorter than it was, cannot take
    /// them: the journal starts again from the table as it is.
    pub(crate) fn retry(&self, table: u64, doc: &TableDoc) {
        let (Some(handle), Some(base)) = (self.handle(table), doc.on_disk) else {
            return;
        };
        let mut writer = lock(&handle.0);
        if writer.stopped {
            return;
        }
        writer.trouble = None;
        writer.flush();
        if writer.trouble.is_some() && writer.base == base {
            writer.restart(&doc.session, base);
        }
        // The disk is asked again whatever it was asked before: the trouble may have been its answer.
        writer.unsynced |= writer.file.is_some();
        writer.sync();
    }

    /// Asks the disk to hold what every journal wrote. The files are synced outside their locks: an edit never waits
    /// for the disk.
    pub(crate) fn sync_all(&self) {
        sync_all(&self.all);
    }

    fn keep_syncing(&self) {
        self.syncing.get_or_init(|| {
            let all = Arc::downgrade(&self.all);
            let run = move || {
                while let Some(all) = all.upgrade() {
                    sync_all(&all);
                    drop(all);
                    std::thread::sleep(SYNC_EVERY);
                }
            };
            if let Err(e) = std::thread::Builder::new()
                .name("table-journal".to_owned())
                .spawn(run)
            {
                tracing::warn!("the journals are put on the disk only as Windows sees fit: {e}");
            }
        });
    }

    /// The journals left of the table `doc` by a studio that stopped. One with no step in it is removed here.
    pub(crate) fn found(&self, table: u64, doc: &TableDoc) -> Vec<Found> {
        let (Some(handle), Some(base)) = (self.handle(table), doc.on_disk) else {
            return Vec::new();
        };
        let (dir, key, own) = {
            let writer = lock(&handle.0);
            (writer.dir.clone(), writer.key.clone(), writer.path.clone())
        };
        let Ok(files) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let said = std::cell::OnceCell::new();
        for path in files.flatten().map(|f| f.path()) {
            let name = file_name(&path);
            if path == own || !is_of(&name, &key) {
                continue;
            }
            let bytes = match self.alone(&path) {
                Ok(Some(bytes)) => bytes,
                // In use: another window of the studio has the table open.
                Ok(None) => continue,
                // Not skipped in silence: it may hold edits, and the person decides what becomes of it.
                Err(e) => {
                    found.push(Found {
                        file: name,
                        at: 0,
                        studio: String::new(),
                        steps: 0,
                        fits: false,
                        why: Some(format!("It could not be read: {e}.")),
                        torn: false,
                        cut_off: Vec::new(),
                        unsure: false,
                    });
                    continue;
                }
            };
            // The other journals are read once for all the journals left of this table.
            let elsewhere = || whole_elsewhere(said.get_or_init(|| said_in(&dir)), &path);
            let one = look(&doc.session, &base, name, &bytes, &elsewhere);
            // One that says an action was cut off stays until the person has read that; one whose steps hang on
            // a journal that did not read holds them still.
            let nothing = one.steps == 0 && !one.torn && one.cut_off.is_empty() && !one.unsure;
            if one.fits && nothing {
                // Its steps are in the saved table; what it says of an action may be all another journal has.
                remember_whole(&dir, &bytes);
                let _ = remove_held(&path);
                continue;
            }
            found.push(one);
        }
        found.sort_by_key(|f| std::cmp::Reverse(f.at));
        found
    }

    /// What studios that stopped left of the tables of the clients `open`, as far as the journals alone say it:
    /// what is told before a table is opened ([`left_now`] settles the counts against the tables' bytes). Nothing
    /// is brought back, removed or judged here; [`Journals::found`] does that once the table is open.
    ///
    /// Only the journals of tables of those clients are opened: a journal's name starts with the key of its
    /// client's file and its table's name ([`Journals::key`]), and the keys of every file of `open` are known.
    /// Left out: this studio's own journals, one in use by another window, and one that holds no step under any
    /// save it names and has no typed text beside it. One that does not read is told as such, never taken for
    /// nothing.
    pub(crate) fn left_seen(
        &self,
        profile: &Path,
        open: &[(u64, Arc<crate::state::OpenArchive>)],
    ) -> std::io::Result<Vec<LeftSeen>> {
        let dir = Self::dir(profile);
        let files = match std::fs::read_dir(&dir) {
            Ok(files) => files,
            // No journal was ever kept on this PC.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let own: HashSet<PathBuf> = {
            let open = lock(&self.open);
            let path = |h: &Handle| lock(&h.0).path.clone();
            open.values().map(path).collect()
        };
        let mut journals = Vec::new();
        // Typed text whose journal is gone (its table took the journal over, and the text was left for later).
        let mut alone = Vec::new();
        for file in files {
            let path = file?.path();
            let name = file_name(&path);
            if name.ends_with(SUFFIX) && !own.contains(&path) {
                journals.push((path, name));
            } else if let Some(journal) = name.strip_suffix(TYPED) {
                let of = path.with_file_name(journal);
                if journal.ends_with(SUFFIX) && !own.contains(&of) && !of.exists() {
                    alone.push((path, name));
                }
            }
        }
        if journals.is_empty() && alone.is_empty() {
            return Ok(Vec::new());
        }
        let mut of: HashMap<String, (u64, usize)> = HashMap::new();
        for (id, archive) in open {
            for row in &archive.rows {
                let name = archive.pack.display_name(row.index);
                // A name the client lists twice: the later file is the one the game reads, and the one told.
                of.insert(Self::key(&archive.canonical, &name), (*id, row.index));
            }
        }
        let mut seen = Vec::new();
        for (path, name) in alone {
            let key = name.split_once('.').map_or("", |(key, _)| key);
            if let (Some(&(archive_id, entry)), Some(at)) = (of.get(key), typed_left(&path)) {
                seen.push(LeftSeen {
                    archive_id,
                    entry,
                    at,
                    counts: Vec::new(),
                    exact: false,
                    typed: true,
                    unread: None,
                });
            }
        }
        for (path, name) in journals {
            let key = name.split_once('.').map_or("", |(key, _)| key);
            let Some(&(archive_id, entry)) = of.get(key) else {
                continue;
            };
            let typed = typed_left(&path.with_file_name(format!("{name}{TYPED}"))).is_some();
            let unread = |why: String| LeftSeen {
                archive_id,
                entry,
                at: 0,
                counts: Vec::new(),
                exact: false,
                typed,
                unread: Some(why),
            };
            // One journal at a time, in turn with every other reader of left journals ([`Journals::alone`]).
            let bytes = match self.alone(&path) {
                Ok(Some(bytes)) => bytes,
                // In use: another window of the studio has the table open.
                Ok(None) => continue,
                // Gone since the folder was listed: its table took it over, or gave it up.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => {
                    seen.push(unread(e.to_string()));
                    continue;
                }
            };
            let read = match journal_read(&bytes) {
                Ok(read) => read,
                Err(why) => {
                    seen.push(unread(why.to_string()));
                    continue;
                }
            };
            // The bytes the journal can be of: its own base, and those of each save it names.
            let mut bases: Vec<[u8; 32]> = Vec::new();
            let own_base = hex::decode(&read.head.base).ok();
            bases.extend(own_base.and_then(|b| <[u8; 32]>::try_from(b).ok()));
            bases.extend(read.records.iter().filter_map(|r| journal_saving_sha(r)));
            bases.dedup();
            let count = |base: &[u8; 32]| {
                journal_since(&read, base).map_or(0, |since| {
                    since.steps.iter().filter(|r| is_step(r)).count()
                        + usize::from(since.took_back.is_some())
                })
            };
            let counts: Vec<([u8; 32], usize)> = bases.iter().map(|b| (*b, count(b))).collect();
            if !typed && counts.iter().all(|(_, steps)| *steps == 0) {
                continue;
            }
            // A part of an action over several tables may be cut off, which only the table's own look settles
            // ([`Parts`]): the count above is then the most there can be, and is not said as a number.
            let parted = read.records.iter().any(|r| journal_part(r).is_some());
            seen.push(LeftSeen {
                archive_id,
                entry,
                at: read.head.at,
                counts,
                exact: !parted,
                typed,
                unread: None,
            });
        }
        Ok(seen)
    }

    /// The bytes of the left journal at `path` ([`left`]), read in turn with every other reader of left journals
    /// of this studio: each opens a journal alone, and one that met another's hold would take the journal for one
    /// in use by another window.
    fn alone(&self, path: &Path) -> std::io::Result<Option<Vec<u8>>> {
        let _scan = lock(&self.scan);
        left(path)
    }

    fn path_of(&self, table: u64, file: &str) -> CommandResult<(PathBuf, Handle)> {
        let handle = self
            .handle(table)
            .ok_or_else(|| refuse("this table keeps no steps for crash recovery"))?;
        let writer = lock(&handle.0);
        let path = writer.dir.join(file);
        // The name comes from the window: only a left journal of this very table is touched.
        if !is_of(file, &writer.key) || file.contains(['/', '\\', ':']) || path == writer.path {
            return Err(refuse(format!(
                "{file} is not a journal left of this table"
            )));
        }
        drop(writer);
        Ok((path, handle))
    }

    /// Brings the steps of the left journal `file` back onto `doc`, which must be as it was opened. They are copied
    /// into the table's own journal first, so a second stop loses none of them; the left journal goes once all of
    /// them are in the table.
    pub(crate) fn recover(
        &self,
        table: u64,
        doc: &mut TableDoc,
        file: &str,
        without: bool,
    ) -> CommandResult<Recovered> {
        let (path, handle) = self.path_of(table, file)?;
        let base = doc
            .on_disk
            .ok_or_else(|| refuse("this table keeps no steps for crash recovery"))?;
        if doc.session.dirty() || doc.session.can_undo() || doc.session.can_redo() {
            return Err(refuse(
                "The table was edited since it was opened. Kept steps are brought back onto the table as it was opened: \
                 close it without saving, open it again, and bring them back first.",
            ));
        }
        let bytes = self
            .alone(&path)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))?
            .ok_or_else(|| refuse("another window of the studio has this journal in use"))?;
        let read = journal_read(&bytes)?;
        doc.session.journal_fits(&read.head)?;
        let since = journal_since(&read, &base).ok_or_else(|| {
            refuse(
                "These steps are of other bytes than the table has now: nothing was brought back.",
            )
        })?;
        let last = read
            .records
            .iter()
            .filter_map(|r| journal_record(r))
            .map(|r| r.1)
            .max();
        let parts = Parts::of(&since.steps, &|| {
            whole_elsewhere(&said_in(path.parent().unwrap_or(&path)), &path)
        });
        // Whether a part is brought back hangs on a journal that did not read: nothing is decided on a guess, and
        // the left journal stays as it is. `without`: the person chose to have the steps without those parts, as
        // a journal that never reads would otherwise hold every edit of this one for good.
        if !parts.unsure.is_empty() && !without {
            return Err(refuse(format!(
                "Nothing was brought back: {} could not be read just now, and may say whether an action over several \
                 tables was whole when the studio stopped. Try again.",
                parts.unsure.join(", ")
            )));
        }
        let mut copy: Vec<Vec<u8>> = Vec::new();
        if let Some(taken) = since.took_back {
            doc.session.bring_back_taken(taken)?;
            let at = journal_record(taken).map_or(0, |r| r.1);
            copy.extend([taken.to_vec(), journal_saving(&base, at, true)]);
        }
        let (mut brought, mut broke, mut stopped) = (0, 0, None::<String>);
        let mut open: Option<OpenPart> = None;
        let mut tied: Vec<StepGroup> = Vec::new();
        let mut after_step = false;
        for (at, record) in since.steps.iter().enumerate() {
            // This table's part of an action the stop cut off: left out, and said.
            if parts.left_out.contains(&at) {
                after_step = false;
                continue;
            }
            let before = open.as_ref().map(|_| doc.session.before_step());
            match doc.session.bring_back(record) {
                Ok(Brought::Step) => {
                    brought += 1;
                    if let (Some(open), Some(before)) = (open.as_mut(), before) {
                        open.made.push(before);
                    }
                }
                Ok(Brought::Broke) => broke += 1,
                Ok(Brought::Mark) => {
                    if let Some(part) = journal_part(record) {
                        open = match open.take() {
                            // The mark after a part: its step is a part of the action again, as it was when it was
                            // made. A part with no step of its own is the edit before it, which the action took
                            // as its part (a number typed, and what followed it in the other tables).
                            Some(was) if was.group == part.group => {
                                let own = !was.made.is_empty();
                                let taken = was.after_step && doc.session.undo_group().is_none();
                                let group = group_again(table, doc, part);
                                if (own || taken) && doc.session.tie(group.clone()) {
                                    tied.push(group);
                                }
                                None
                            }
                            _ => Some(OpenPart {
                                name: part.name,
                                group: part.group,
                                made: Vec::new(),
                                copied: copy.len(),
                                after_step,
                            }),
                        };
                    }
                }
                Err(why) => {
                    stopped = Some(why.to_string());
                    break;
                }
            }
            // The word that an earlier action is whole may come late, between an edit and the marks of the action
            // that took the edit as its part: it is no record of the table's steps, and changes nothing here.
            if journal_whole(record).is_none() {
                after_step = journal_record(record).is_some_and(|r| r.0 == RECORD_STEP);
            }
            copy.push(record.to_vec());
        }
        // A stop inside this table's part of an action: what was brought back of the part is taken back, and the
        // part is in no journal. Its opening mark is never copied without its closing one: every edit made from
        // then on would be behind it, and would count as the cut-off part at the next stop.
        if let (Some(why), Some(part)) = (stopped.as_mut(), open) {
            let sink = doc.session.stop_keeping();
            let mut left = part.made.len();
            for before in part.made.into_iter().rev() {
                if !matches!(doc.session.undo_for_good(before), Ok(true)) {
                    break;
                }
                left -= 1;
                brought -= 1;
            }
            if let Some(sink) = sink {
                doc.session.keep_steps(sink);
            }
            let name = &part.name;
            if left == 0 {
                copy.truncate(part.copied);
                why.push_str(&format!(
                    ". It is inside this table's part of \u{ab}{name}\u{bb}: none of that part was brought back"
                ));
            } else {
                // What could not be taken back is in the table: it is kept as steps of this table alone.
                copy.remove(part.copied);
                why.push_str(&format!(
                    ". It is inside this table's part of \u{ab}{name}\u{bb}, and what was brought back of that \
                     part could not be taken back: check the rows it touched"
                ));
            }
        }
        // What another journal said is whole is said here too: that journal goes once its own table is saved.
        if stopped.is_none() {
            for group in parts.said_whole.iter().filter_map(|r| journal_whole(r)) {
                doc.session.mark_whole(group);
            }
            copy.extend(parts.said_whole.iter().cloned());
        }
        let copied = {
            let mut writer = lock(&handle.0);
            for record in &copy {
                writer.keep(record);
            }
            if let Some(taken) = since.took_back {
                writer.saving = journal_record(taken).map(|r| (base, r.1));
                writer.saved_some = true;
            }
            writer.holds_all()
        };
        // The steps made from now on are named after those of the journal taken over.
        doc.session.revision_at_least(last.unwrap_or(0));
        // The save's own Undo, which the stop cut off: the changes that were not picked come back as unsaved ones.
        let alone = since.took_back.is_some() && since.steps.is_empty();
        if alone {
            doc.session.undo()?;
        }
        // The save's Undo was the first thing after it, and came back with the steps: the others are given back.
        let first = since.steps.first().and_then(|r| journal_record(r));
        let given_back = first.is_some_and(|(kind, _)| kind == RECORD_BACK);
        let kept = |(at, r): &(usize, &&[u8])| is_step(r) && !parts.left_out.contains(at);
        let of = since.steps.iter().enumerate().filter(kept).count();
        // The left journal goes only once the table's own journal holds its steps on the disk: where that could not
        // be written, the left one is still the only copy, and it stays.
        if stopped.is_none() && copied {
            let _ = remove_held(&path);
        }
        let whole = match stopped {
            None => parts.whole,
            Some(_) => Vec::new(),
        };
        tracing::info!(
            "{}: {brought} of {of} kept steps brought back{}",
            doc.title,
            stopped
                .as_ref()
                .map_or(String::new(), |why| format!(", stopped: {why}"))
        );
        Ok(Recovered {
            brought,
            of,
            stopped,
            broke,
            taken_back: since.took_back.is_some() && !alone && !given_back,
            cut_off: parts.cut_off,
            parts: whole,
            apart: Vec::new(),
            state: doc_state(doc),
            tied,
        })
    }

    /// Notes an action over the tables `ids` whose journals were not told it is whole.
    pub(crate) fn whole_later(&self, group: u64, ids: &[u64]) {
        let mut waiting = lock(&self.not_whole);
        waiting.push((group, ids.to_vec()));
        // A table whose steps are never kept would add one to every action of the run.
        if waiting.len() > NOT_WHOLE_MOST {
            waiting.remove(0);
        }
    }

    /// Tells the journals of each action noted by [`Journals::whole_later`] that it is whole, where the disk now
    /// holds every table's part: in its journal (a journal's trouble went away with Try again), or in the table's
    /// saved file (the table whose journal was in trouble was saved, which is what its trouble says to do). Asked
    /// after every command on a table and before a table is closed. An action one of whose tables was closed
    /// before that is never whole in the journals: the tables left drop their parts of it after a stop, and say so.
    pub(crate) fn tell_whole_late(&self, tables: &mut HashMap<u64, TableDoc>) {
        let mut waiting = lock(&self.not_whole);
        if waiting.is_empty() {
            return;
        }
        waiting.retain(|(group, ids)| {
            if ids.iter().any(|id| !tables.contains_key(id)) {
                return false;
            }
            let held = |id: &u64| {
                tables
                    .get_mut(id)
                    .is_some_and(|d| d.session.group_saved(*group) || d.session.steps_on_disk())
            };
            if !ids.iter().all(held) {
                return true;
            }
            for id in ids {
                if let Some(doc) = tables.get_mut(id) {
                    doc.session.tell_whole(*group);
                }
            }
            false
        });
    }

    /// Removes the left journal `file` of the table: its steps are given up.
    pub(crate) fn drop_found(&self, table: u64, file: &str) -> CommandResult<()> {
        let (path, _) = self.path_of(table, file)?;
        if self.alone(&path).ok().flatten().is_none() {
            return Err(refuse(
                "another window of the studio has this journal in use",
            ));
        }
        remove_held(&path).map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
    }
}

fn sync_all(all: &Mutex<Vec<Weak<Mutex<Writer>>>>) {
    let writers: Vec<_> = {
        let mut all = lock(all);
        all.retain(|w| w.strong_count() > 0);
        all.iter().filter_map(Weak::upgrade).collect()
    };
    for writer in writers {
        // What the file held when the disk was asked: only that much is said to be held, and only once the disk
        // has answered. A step written meanwhile, or another file by then, is asked about the next time.
        let (file, asked) = {
            let writer = lock(&writer);
            let file = (writer.file.as_ref().filter(|_| writer.unsynced)).map(File::try_clone);
            (file, (writer.path.clone(), writer.good))
        };
        let synced = match file {
            Some(Ok(file)) => file.sync_data(),
            Some(Err(e)) => Err(e),
            None => continue,
        };
        let mut writer = lock(&writer);
        match synced {
            Ok(()) if (&writer.path, writer.good) == (&asked.0, asked.1) => writer.unsynced = false,
            Ok(()) => {}
            Err(e) => writer.failed("put on the disk", &e),
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether the file name `name` is a journal of the table `key`.
fn is_of(name: &str, key: &str) -> bool {
    name.strip_prefix(key)
        .is_some_and(|rest| rest.starts_with('.') && rest.ends_with(SUFFIX))
}

/// An action over several tables as a journal names it: its number, its name and its tables. Another journal's
/// word that an action is whole answers for a part only where all three are the same.
type Action = (u64, String, Vec<String>);

/// A mark of an action over several tables: of a table's part, or the word that the action is whole.
fn is_mark(record: &[u8]) -> bool {
    journal_part(record).is_some() || journal_whole(record).is_some()
}

/// A line of the file [`SAID`].
#[derive(Serialize, Deserialize)]
struct SaidWhole {
    group: u64,
    name: String,
    tables: Vec<String>,
}

/// One writer of [`SAID`] at a time in this studio; another window's lines are whole lines of their own.
static SAYING: Mutex<()> = Mutex::new(());

/// The actions [`SAID`] names in the journals' folder `dir`; none where there is no such file. A line that does
/// not read (the last one, cut by a stop) names none.
fn said_whole(dir: &Path) -> std::io::Result<HashSet<Action>> {
    let text = match past_a_moment(|| std::fs::read_to_string(dir.join(SAID))) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashSet::new()),
        Err(e) => return Err(e),
    };
    let lines = text
        .lines()
        .filter_map(|line| serde_json::from_str::<SaidWhole>(line).ok());
    Ok(lines.map(|s| (s.group, s.name, s.tables)).collect())
}

/// Writes down that a journal of `dir` held a whole part of each of `actions`, where the file does not say so
/// yet. A failure is logged and nothing more: the journal that goes is of a table that is saved or closed.
fn say_whole(dir: &Path, actions: HashSet<Action>) {
    if actions.is_empty() {
        return;
    }
    let _one = lock(&SAYING);
    let path = dir.join(SAID);
    let known = said_whole(dir).unwrap_or_default();
    let mut new = String::new();
    for (group, name, tables) in actions.into_iter().filter(|a| !known.contains(a)) {
        let line = SaidWhole {
            group,
            name,
            tables,
        };
        if let Ok(line) = serde_json::to_string(&line) {
            new.push_str(&line);
            new.push('\n');
        }
    }
    if new.is_empty() {
        return;
    }
    let written = (|| {
        // Past its size the older half goes: an action that old is in no journal left any more.
        if known.len() >= SAID_MOST {
            let text = std::fs::read_to_string(&path)?;
            let lines: Vec<&str> = text.lines().collect();
            let kept = lines[lines.len() / 2..].join("\n") + "\n";
            let temp = path.with_extension("said.tmp");
            std::fs::write(&temp, kept)?;
            std::fs::rename(&temp, &path)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(&path)?;
        file.write_all(new.as_bytes())?;
        file.sync_data()
    })();
    if let Err(e) = written {
        tracing::warn!(
            "{}: what was whole could not be written down: {e}",
            path.display()
        );
    }
}

/// Before a journal of `dir` with these `bytes` goes: the actions it holds a whole part of are written down.
fn remember_whole(dir: &Path, bytes: &[u8]) {
    if let Ok(read) = journal_read(bytes) {
        say_whole(
            dir,
            Parts::of(&read.records, &Elsewhere::default).whole_actions,
        );
    }
}

/// [`remember_whole`] of the journal at `path`, which no one holds any more.
fn remember_whole_at(dir: &Path, path: &Path) {
    match past_a_moment(|| std::fs::read(path)) {
        Ok(bytes) => remember_whole(dir, &bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("{}: not read before it goes: {e}", path.display()),
    }
}

/// A table's part of an action while its steps are brought back: between its two marks.
struct OpenPart {
    group: u64,
    name: String,
    /// What each step brought back since the opening mark took from the table, to take it back by.
    made: Vec<BeforeStep>,
    /// How many records were copied before the opening mark.
    copied: usize,
    /// The record before the opening mark was a step made.
    after_step: bool,
}

/// What the other journals of the folder say of actions over several tables.
#[derive(Debug, Default, Clone)]
struct Elsewhere {
    whole: HashSet<Action>,
    /// The journals that could not be read just now: what they say is not known.
    unread: Vec<String>,
}

/// What the records of a journal say of actions over several tables.
#[derive(Debug, Default)]
struct Parts {
    /// The places in the records of what is not brought back: this table's part of an action the stop cut off,
    /// with the marks around it.
    left_out: HashSet<usize>,
    cut_off: Vec<Part>,
    /// The parts of actions that were whole when the studio stopped, or that work went on after.
    whole: Vec<Part>,
    /// Records saying so, for the parts this journal itself has no such word for: the journal that takes these
    /// steps over holds them, so the part stays whole once the journal that said it is gone.
    said_whole: Vec<Vec<u8>>,
    /// The actions of [`Parts::whole`], as their marks name them.
    whole_actions: HashSet<Action>,
    /// The journals that did not read, where a part is cut off only if they say nothing of it: not known.
    unsure: Vec<String>,
}

impl Parts {
    /// A table's part of an action is between two marks of it: the first is written before any record of the part,
    /// the second after the last. A part is cut off when no journal holds the word that every table had its part
    /// and nothing was made after it: the stop came while the action was written. With only the first mark, the
    /// stop came inside this table's part, and everything after the mark is of it. The word is written to each
    /// table's journal only once the disk holds every table's part, so where any journal has it, every table's
    /// part is to be had; `elsewhere` reads the other journals for it, and is asked only where this one does not
    /// have it. A part with steps after it that are themselves brought back stays, whatever became of the others:
    /// the work after it was made on top of it. Another journal that holds such a part of the action answers for
    /// it as one that holds the word does: all of this table's part is here, and all of that one's there.
    fn of(records: &[&[u8]], elsewhere: &dyn Fn() -> Elsewhere) -> Self {
        let mut out = Self::default();
        let whole: HashSet<u64> = records.iter().filter_map(|r| journal_whole(r)).collect();
        let mut others: Option<Elsewhere> = None;
        let mut seen = HashSet::new();
        let marks = records.iter().enumerate();
        let firsts: Vec<(usize, JournalPart)> = marks
            .filter_map(|(at, record)| Some((at, journal_part(record)?)))
            .filter(|(_, part)| seen.insert(part.group)) // not its second mark
            .collect();
        // The last action first: whether work went on after a part is asked of the steps that are not left out
        // themselves, as the steps of a later action are that the stop cut off.
        for (first, part) in firsts.into_iter().rev() {
            let same = |r: &&[u8]| journal_part(r).is_some_and(|p| p.group == part.group);
            let last = records.iter().rposition(same).unwrap_or(first);
            let closed = last > first;
            let kept = |(at, r): (usize, &&[u8])| is_step(r) && !out.left_out.contains(&at);
            let went_on = closed && records.iter().enumerate().skip(last + 1).any(kept);
            let said = Part {
                name: part.name.clone(),
                tables: part.tables.clone(),
            };
            let at = journal_record(records[first]).map_or(0, |r| r.1);
            let action = (part.group, part.name, part.tables);
            if whole.contains(&action.0) || went_on {
                out.whole.push(said);
                out.whole_actions.insert(action);
                continue;
            }
            let others = others.get_or_insert_with(elsewhere);
            if closed && others.whole.contains(&action) {
                out.said_whole.push(journal_whole_record(at, action.0));
                out.whole.push(said);
                out.whole_actions.insert(action);
                continue;
            }
            if closed && !others.unread.is_empty() {
                out.unsure.clone_from(&others.unread);
            }
            let end = if closed { last + 1 } else { records.len() };
            out.left_out.extend(first..end);
            out.cut_off.push(said);
        }
        // As the journal has them.
        out.whole.reverse();
        out.cut_off.reverse();
        out.said_whole.reverse();
        out
    }
}

/// What each journal of `dir` says of actions over several tables: the actions it holds a whole part of, each as
/// that journal names it; `None` for one that is there and cannot be read just now. With them what [`SAID`] names,
/// and the folder itself where it does not list: a journal in it may hold the word.
type SaidIn = Vec<(PathBuf, Option<HashSet<Action>>)>;

/// The actions over several tables that a journal other than `but` holds a whole part of. A journal that is no
/// journal says nothing; one that cannot be read just now is named, and what it says is not taken as nothing.
fn whole_elsewhere(all: &SaidIn, but: &Path) -> Elsewhere {
    let mut out = Elsewhere::default();
    for (path, said) in all.iter().filter(|(path, _)| path != but) {
        match said {
            Some(whole) => out.whole.extend(whole.iter().cloned()),
            None => out.unread.push(file_name(path)),
        }
    }
    out
}

fn said_in(dir: &Path) -> SaidIn {
    let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) if gone(&e) => return Vec::new(),
        Err(_) => return vec![(dir.to_path_buf(), None)],
    };
    let mut out: SaidIn = vec![(dir.join(SAID), said_whole(dir).ok())];
    for file in files {
        let Ok(file) = file else {
            out.push((dir.to_path_buf(), None));
            continue;
        };
        let path = file.path();
        if !file_name(&path).ends_with(SUFFIX) {
            continue;
        }
        // No journal the studio writes is larger: such a file is none. One that went meanwhile says nothing more.
        let size = past_a_moment(|| std::fs::metadata(&path)).map(|m| m.len());
        let bytes = match size {
            Ok(size) if size > MOST + SLACK => continue,
            Ok(_) => past_a_moment(|| std::fs::read(&path)),
            Err(e) => Err(e),
        };
        match bytes {
            Ok(bytes) => {
                if let Ok(read) = journal_read(&bytes) {
                    let there = Parts::of(&read.records, &Elsewhere::default);
                    out.push((path, Some(there.whole_actions)));
                }
            }
            Err(e) if gone(&e) => {}
            Err(_) => out.push((path, None)),
        }
    }
    out
}

fn is_step(record: &&[u8]) -> bool {
    matches!(
        journal_record(record),
        Some((RECORD_STEP | RECORD_BACK | RECORD_AGAIN, _))
    )
}

/// What the left journal `name`, holding `bytes`, is to the table `session` of the bytes `base`; and whether what
/// it would bring back is not known for now, because it hangs on a journal that did not read.
fn look(
    session: &Session,
    base: &[u8; 32],
    name: String,
    bytes: &[u8],
    elsewhere: &dyn Fn() -> Elsewhere,
) -> Found {
    let none = |name, why: String| Found {
        file: name,
        at: 0,
        studio: String::new(),
        steps: 0,
        fits: false,
        why: Some(why),
        torn: false,
        cut_off: Vec::new(),
        unsure: false,
    };
    let read = match journal_read(bytes) {
        Ok(read) => read,
        Err(why) => return none(name, why.to_string()),
    };
    let since = match session.journal_fits(&read.head) {
        Ok(()) => journal_since(&read, base),
        Err(why) => return none(name, why.to_string()),
    };
    let parts = since.as_ref().map(|s| Parts::of(&s.steps, elsewhere));
    let parts = parts.unwrap_or_default();
    let steps = since.as_ref().map_or(0, |s| {
        let kept = |(at, r): &(usize, &&[u8])| is_step(r) && !parts.left_out.contains(at);
        s.steps.iter().enumerate().filter(kept).count() + usize::from(s.took_back.is_some())
    });
    let broke = read
        .records
        .iter()
        .any(|r| journal_record(r).is_some_and(|r| r.0 == RECORD_BROKE));
    Found {
        unsure: !parts.unsure.is_empty(),
        file: name,
        at: read.head.at,
        studio: read.head.studio.clone(),
        steps,
        fits: since.is_some(),
        why: match since {
            None => Some(
                "These steps are of other bytes than the table has now: the table was saved or replaced since."
                    .to_owned(),
            ),
            // Said before anything else: until they read, nothing of this journal is brought back.
            Some(_) if !parts.unsure.is_empty() => Some(format!(
                "{} could not be read just now, and may say whether an action over several tables was whole when \
                 the studio stopped: until it reads, nothing is brought back. Look again in a moment; if it never \
                 reads, the steps can be brought back without this table's part of such an action.",
                parts.unsure.join(", ")
            )),
            Some(_) if broke => Some(
                "An edit failed part way in that run: values it changed before it failed are in no step.".to_owned(),
            ),
            Some(_) => None,
        },
        torn: read.torn > 0,
        // Not known while a journal that may hold the word does not read: no part is called cut off on a guess.
        cut_off: match parts.unsure.is_empty() {
            true => parts.cut_off,
            false => Vec::new(),
        },
    }
}

/// The journals a studio that stopped left of the table.
#[tauri::command]
pub async fn table_journal_found(
    app: tauri::AppHandle,
    table_id: u64,
) -> CommandResult<Vec<Found>> {
    crate::state::on_state(&app, move |state| found(state, table_id)).await
}

pub(crate) fn found(state: &AppState, table: u64) -> CommandResult<Vec<Found>> {
    with_doc(state, table, |doc| Ok(state.journals.found(table, doc)))
}

/// What studios that stopped left of the tables of the open clients, for Home and a client's page: said before
/// any of those tables is opened.
#[tauri::command]
pub async fn table_journals_left(app: tauri::AppHandle) -> CommandResult<Vec<LeftOf>> {
    crate::state::on_state(&app, left_now).await
}

/// The tables of the open clients that left journals hold steps of, newest first. A journal that names a save can
/// be of the bytes before it or after it, and holds different steps for each: the table's bytes as they are now
/// (its staged copy, else the client's own) say which, as [`look`] would once the table is open. Bytes no journal
/// names, or that do not read, leave the count unknown; such a table is listed all the same, never left out.
pub(crate) fn left_now(state: &AppState) -> CommandResult<Vec<LeftOf>> {
    let Some(profile) = &state.profile else {
        return Ok(Vec::new());
    };
    let open: Vec<(u64, Arc<crate::state::OpenArchive>)> = state
        .archives
        .read()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
        .iter()
        .map(|(id, archive)| (*id, archive.clone()))
        .collect();
    let seen = state.journals.left_seen(profile, &open).map_err(|e| {
        CommandError::new(
            "io",
            format!("the folder of kept edits could not be read: {e}"),
        )
    })?;
    let mut left: Vec<LeftOf> = Vec::new();
    // Each table's bytes are read once, however many journals were left of it.
    let mut read: HashMap<(u64, usize), Option<[u8; 32]>> = HashMap::new();
    for one in seen {
        let Some((_, archive)) = open.iter().find(|(id, _)| *id == one.archive_id) else {
            continue;
        };
        // Asked only for a table a journal holds steps of: its bytes as a table opened now would read them.
        let now = || {
            let bytes = match state.staged_replacement(one.archive_id, one.entry) {
                Some(staged) => std::fs::read(staged).ok(),
                None => archive.pack.read_entry(one.entry).ok(),
            };
            bytes.map(|bytes| sha256(&bytes))
        };
        let most = match one.unread {
            Some(_) => None,
            None => {
                (*read.entry((one.archive_id, one.entry)).or_insert_with(now)).and_then(|sha| {
                    let of = |(base, steps): &([u8; 32], usize)| (*base == sha).then_some(*steps);
                    one.counts.iter().find_map(of)
                })
            }
        };
        // Of the table's bytes as they are, and every step is in them: nothing is left to bring back, unless
        // typed text was left beside it.
        if most == Some(0) && !one.typed {
            continue;
        }
        // Said as a number only where the table's own look would offer that many.
        let steps = most.filter(|steps| one.exact && *steps > 0);
        let same = |l: &&mut LeftOf| l.archive_id == one.archive_id && l.entry == one.entry;
        match left.iter_mut().find(same) {
            Some(had) => {
                had.steps = had.steps.zip(steps).map(|(a, b)| a + b);
                had.at = had.at.max(one.at);
                had.unread = had.unread.take().or(one.unread);
            }
            None => left.push(LeftOf {
                archive_id: one.archive_id,
                entry: one.entry,
                table: archive.pack.display_name(one.entry),
                at: one.at,
                steps,
                unread: one.unread,
            }),
        }
    }
    left.sort_by(|a, b| (b.at, &a.table).cmp(&(a.at, &b.table)));
    Ok(left)
}

/// Brings the steps of the left journal `file` back onto the table.
#[tauri::command]
pub async fn table_journal_recover(
    app: tauri::AppHandle,
    table_id: u64,
    file: String,
    without_unsure: Option<bool>,
) -> CommandResult<Recovered> {
    let without = without_unsure.unwrap_or(false);
    crate::state::on_state(&app, move |state| {
        recover_as(state, table_id, &file, without)
    })
    .await
}

#[cfg(test)]
pub(crate) fn recover(state: &AppState, table: u64, file: &str) -> CommandResult<Recovered> {
    recover_as(state, table, file, false)
}

/// `without`: where a part's fate hangs on a journal that does not read, the steps come back without that part
/// ([`Found::unsure`]).
pub(crate) fn recover_as(
    state: &AppState,
    table: u64,
    file: &str,
    without: bool,
) -> CommandResult<Recovered> {
    let mut back = crate::commands::tables::with_edit(state, table, |doc| {
        state.journals.recover(table, doc, file, without)
    })?;
    if !back.tied.is_empty() {
        let mut tables = state.tables();
        for group in &back.tied {
            if !tie_again(&mut tables, group) {
                back.apart.push(Part {
                    name: group.name.clone(),
                    tables: group.tables.iter().map(|t| t.title.clone()).collect(),
                });
            }
        }
        if let Some(doc) = tables.get(&table) {
            back.state = doc_state(doc);
        }
    }
    Ok(back)
}

/// The action a brought-back part belongs to, as this table alone knows it: itself, and the other tables by their
/// names, none of them known to have its part yet.
fn group_again(table: u64, doc: &TableDoc, part: JournalPart) -> StepGroup {
    // Two clients' tables may have one name: this table is the first of its name, and [`tie_again`] gives each
    // name's place to one table.
    let mut mine = Some(table);
    let of = |title: String| GroupTable {
        id: match title == doc.title {
            true => mine.take().unwrap_or(GroupTable::NOT_BACK),
            false => GroupTable::NOT_BACK,
        },
        title,
    };
    StepGroup {
        id: part.group,
        name: part.name,
        tables: part.tables.into_iter().map(of).collect(),
        archives: Vec::new(),
        files: None,
        marks: Marks::Parts,
    }
}

/// Ties the brought-back step of an action to the steps the same action has in the other open tables: each table
/// that has its part names the others, so one Undo or Redo takes the action in all of them, as before the stop. A
/// table of the action whose part is not back stays named as such, and a step then asks before it goes in the
/// others alone ([`crate::undo_group::step`]). The action's number is its own ([`crate::undo_group`]), so a table
/// that holds a step of it is a table of it; each of the action's table names is given to one such table.
///
/// `false`: the tables do not stand on one side of the action. It was taken back in some of them and not in the
/// others (the studio stopped between two tables' Undo, or one table's Undo was asked for alone), so no one Undo
/// or Redo is the action's any more: tied, each table would refuse the step for the other's sake. The step is
/// then each table's own.
fn tie_again(tables: &mut HashMap<u64, TableDoc>, group: &StepGroup) -> bool {
    let holds = |(_, d): &(&u64, &TableDoc)| d.session.holds_group(group.id);
    let mut have: Vec<(u64, String)> = (tables.iter().filter(holds))
        .map(|(id, d)| (*id, d.title.clone()))
        .collect();
    have.sort_unstable();
    let side = |(id, _): &(u64, String)| tables.get(id)?.session.group_undone(group.id);
    let sides: HashSet<bool> = have.iter().filter_map(side).collect();
    if sides.len() > 1 {
        for (id, _) in &have {
            if let Some(doc) = tables.get_mut(id) {
                doc.session.untie_group(group.id);
            }
        }
        return false;
    }
    let mut of = |t: &GroupTable| {
        let at = have.iter().position(|(_, title)| *title == t.title);
        GroupTable {
            id: at.map_or(GroupTable::NOT_BACK, |at| have.remove(at).0),
            title: t.title.clone(),
        }
    };
    let whole = StepGroup {
        tables: group.tables.iter().map(&mut of).collect(),
        ..group.clone()
    };
    for id in whole.tables.iter().map(|t| t.id) {
        if let Some(doc) = tables.get_mut(&id) {
            doc.session.retie(&whole);
        }
    }
    true
}

/// Gives up the steps of the left journal `file` of the table.
#[tauri::command]
pub async fn table_journal_drop(
    app: tauri::AppHandle,
    table_id: u64,
    file: String,
) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| {
        state.journals.drop_found(table_id, &file)
    })
    .await
}

/// Tries again to keep the table's steps after a failure; the state says whether it holds now.
#[tauri::command]
pub async fn table_journal_retry(
    app: tauri::AppHandle,
    table_id: u64,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| retry(state, table_id)).await
}

pub(crate) fn retry(state: &AppState, table: u64) -> CommandResult<TableState> {
    with_doc(state, table, |doc| {
        state.journals.retry(table, doc);
        Ok(())
    })?;
    // An action over several tables that waited for this table's steps to be held is said to be whole now.
    state.journals.tell_whole_late(&mut state.tables());
    with_doc(state, table, |doc| Ok(doc_state(doc)))
}

/// Keeps the text typed and not entered in the place `source` of the window; an empty list: none any more.
#[tauri::command]
pub async fn table_typed_keep(
    app: tauri::AppHandle,
    table_id: u64,
    source: String,
    typed: Vec<TypedOne>,
) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| {
        state.journals.keep_typed(table_id, source, typed)
    })
    .await
}

/// The text typed and not entered that a studio that stopped left of the table.
#[tauri::command]
pub async fn table_typed_found(
    app: tauri::AppHandle,
    table_id: u64,
) -> CommandResult<Vec<TypedFound>> {
    crate::state::on_state(&app, move |state| Ok(state.journals.found_typed(table_id))).await
}

/// Gives up the left typed text `file` of the table.
#[tauri::command]
pub async fn table_typed_drop(
    app: tauri::AppHandle,
    table_id: u64,
    file: String,
) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| {
        state.journals.drop_typed(table_id, &file)
    })
    .await
}

#[cfg(test)]
#[path = "table_journal_tests.rs"]
mod tests;
