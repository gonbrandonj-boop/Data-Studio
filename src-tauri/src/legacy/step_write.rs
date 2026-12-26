//! The writing of a document's kept steps ([`super::step_keep`]), apart from the making of them.
//!
//! A step is made under the one lock all documents of a kind share. Writing it, and waiting until the disk has it,
//! takes as long as the disk likes: a stroke over a large picture is many megabytes. Done under that lock, every
//! other picture waits for it.
//!
//! So a document only **puts what it made into a line** while it holds that lock ([`Writer::put`]), which gives
//! the line the order the steps were made in. Whoever [`Writer::flush`]es writes the line out in that order, with
//! or without the documents' lock held, and holds only this writer's own file meanwhile. A command that made a step
//! flushes after it let the documents go, and answers when its step is on disk; if another command of the same
//! document wrote it on the way, it finds the line empty once that one is done.
//!
//! Locks are taken in one order only: the documents, then a writer's file, then its line. Nothing here takes the
//! documents' lock.

use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::kept_names::{self, LeftHow};
use super::mesh_doc::keep::{held, now_ms};
use super::step_keep::{
    BASE, DONE, HEAD, Head, LISTED, MAGIC, MOST_FILE, STEP, SUFFIX, Staged, Whole, record,
};
use crate::table_journal::remove_held;

/// Every step so far is in the file.
const WHOLE: u8 = 0;
/// A record did not go into the file: everything is written anew as soon as the document can say what it has.
const LACKS: u8 = 1;
/// A whole new file was not written: the next step tries again with all of them.
const FAILED: u8 = 2;

/// What a document made and the disk does not have yet.
#[derive(Debug)]
pub(super) enum Job {
    /// One more record after those the file has: a step (`STEP`) or how many are in effect (`DONE`).
    Record { kind: u8, bytes: Vec<u8> },
    /// Everything the document has, into a new file of its own in `dir` that takes the old one's place.
    Anew {
        dir: PathBuf,
        key: String,
        head: Head,
        whole: Whole,
        /// What the document put into the change list, with the file its steps began on.
        staged: Option<Box<Staged>>,
    },
    /// The document has no steps any more: its file goes.
    Nothing,
}

/// A document's own file of kept steps; it goes when its writer does.
#[derive(Debug)]
pub(super) struct Open {
    pub path: PathBuf,
    pub file: Option<File>,
    len: u64,
    /// A record did not go into it whole, or was left out of it: nothing more is appended to it. It stays, held, as
    /// far as it is whole, until a whole new file takes its place.
    broken: bool,
    /// The studio closes and leaves it on purpose: it does not go with its writer.
    stays: bool,
}

impl Drop for Open {
    fn drop(&mut self) {
        // Closed first: a held file is not removed.
        self.file = None;
        if self.stays {
            return;
        }
        if let Err(e) = remove_held(&self.path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(
                "{}: the kept steps were not removed: {e}",
                self.path.display()
            );
        }
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The file of one document's kept steps and what waits to go into it.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    line: Mutex<VecDeque<Job>>,
    disk: Mutex<Option<Open>>,
    /// Why the steps are not on disk now; said to whoever looks at the document.
    unkept: Mutex<Option<String>>,
    state: AtomicU8,
    /// For the tests of a write that takes long: the next write says that it began and waits to be let go on.
    #[cfg(test)]
    pause: Mutex<Option<Pause>>,
}

#[cfg(test)]
type Pause = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);

impl Writer {
    /// `job` waits to be written, after everything put before it. Put under the documents' lock, so in the order
    /// the steps were made in.
    pub(super) fn put(&self, job: Job) {
        lock(&self.line).push_back(job);
    }

    /// Writes what waits, in order, and returns when the disk has it or the document says why not. Called while
    /// another flush writes, it waits for that one and finds done what that one wrote.
    pub(crate) fn flush(&self) {
        let mut disk = lock(&self.disk);
        loop {
            // The line is let go before the write: a document puts its next step into it meanwhile.
            let Some(job) = lock(&self.line).pop_front() else {
                return;
            };
            self.run(&mut disk, job);
        }
    }

    /// Why the steps are not on disk now, when they are not.
    pub(super) fn unkept(&self) -> Option<String> {
        lock(&self.unkept).clone()
    }

    pub(super) fn say_unkept(&self, why: Option<String>) {
        *lock(&self.unkept) = why;
    }

    /// The file lacks a step and a whole new one was not tried yet.
    pub(super) fn lacks(&self) -> bool {
        self.state.load(Ordering::SeqCst) == LACKS
    }

    /// The next thing to keep is everything: the file lacks a step, or a whole new one failed.
    pub(super) fn wants_whole(&self) -> bool {
        self.state.load(Ordering::SeqCst) != WHOLE
    }

    fn failed(&self, state: u8, why: &str) {
        self.state.store(state, Ordering::SeqCst);
        self.say_unkept(Some(format!(
            "These steps are not kept on disk ({why}): a studio that stops now would lose them."
        )));
    }

    fn run(&self, disk: &mut Option<Open>, job: Job) {
        #[cfg(test)]
        if let Some((began, go_on)) = lock(&self.pause).take() {
            let _ = began.send(());
            let _ = go_on.recv();
        }
        match job {
            Job::Record { kind, bytes } => {
                // A file that lacks a step gets none after it; what is said of it stays as it is.
                if self.wants_whole() {
                    return;
                }
                if let Err(why) = append(disk, &record(kind, &bytes)) {
                    self.failed(LACKS, &why);
                }
            }
            Job::Anew {
                dir,
                key,
                head,
                whole,
                staged,
            } => match anew(&dir, &key, &head, &whole, staged.as_deref()) {
                Ok(open) => {
                    // The old file goes now that the new one is whole.
                    *disk = Some(open);
                    self.state.store(WHOLE, Ordering::SeqCst);
                    self.say_unkept(None);
                }
                Err(why) => {
                    // The one before it stays as far as it is whole, and takes nothing more.
                    if let Some(open) = disk {
                        open.broken = true;
                    }
                    self.failed(FAILED, &why);
                }
            },
            Job::Nothing => {
                *disk = None;
                self.state.store(WHOLE, Ordering::SeqCst);
                self.say_unkept(None);
            }
        }
    }

    /// The document's steps are discarded on purpose: its own file is removed now. Refused in words when it is not,
    /// and then it stays as a studio that stopped would leave it.
    pub(super) fn discard_own(&self) -> Result<(), String> {
        self.flush();
        let Some(mut open) = lock(&self.disk).take() else {
            return Ok(());
        };
        open.file = None;
        // What becomes of it is said here, not by its going.
        open.stays = true;
        match remove_held(&open.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: {e}", open.path.display())),
        }
    }

    /// The studio closes with steps the change list lacks: the file stays, and its name says that it was kept on
    /// purpose and not left by a studio that stopped.
    pub(super) fn close_kept(&self) -> Result<(), String> {
        self.flush();
        let Some(mut open) = lock(&self.disk).take() else {
            return Ok(());
        };
        open.file = None;
        open.stays = true;
        kept_names::mark(&open.path, SUFFIX, LeftHow::Closed)
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", open.path.display()))
    }

    /// The next write tells `began` that it is under way and goes on when `go_on` hears something or is dropped.
    #[cfg(test)]
    pub(crate) fn pause(
        &self,
        began: std::sync::mpsc::Sender<()>,
        go_on: std::sync::mpsc::Receiver<()>,
    ) {
        *lock(&self.pause) = Some((began, go_on));
    }

    /// The file takes its bytes through `file` from now on, or through nothing: for the tests of a file that takes
    /// nothing more.
    #[cfg(test)]
    pub(crate) fn swap(&self, file: Option<File>) {
        if let Some(open) = lock(&self.disk).as_mut() {
            open.file = file;
        }
    }
}

/// `more` goes after what the document's file has, and the disk has it when this answers.
fn append(disk: &mut Option<Open>, more: &[u8]) -> Result<(), String> {
    let Some(open) = disk else {
        return Err("their file was not begun".to_owned());
    };
    if open.broken {
        return Err("an earlier step did not go into their file".to_owned());
    }
    if open.len + more.len() as u64 > MOST_FILE {
        // What the file lacks now it never gets: a record after a hole would be read as if nothing were missing.
        open.broken = true;
        return Err(format!(
            "their file would grow past what the studio keeps ({} MiB)",
            MOST_FILE >> 20
        ));
    }
    let wrote = match open.file.as_mut() {
        Some(file) => file.write_all(more).and_then(|()| file.sync_data()),
        None => Err(std::io::Error::other("the file is not open")),
    };
    match wrote {
        Ok(()) => {
            open.len += more.len() as u64;
            Ok(())
        }
        Err(e) => {
            tracing::warn!("{}: a step was not kept: {e}", open.path.display());
            open.broken = true;
            Err(e.to_string())
        }
    }
}

/// A new file in `dir` with the head and everything in `whole`: held, written and on disk when this answers.
fn anew(
    dir: &std::path::Path,
    key: &str,
    head: &Head,
    whole: &Whole,
    staged: Option<&Staged>,
) -> Result<Open, String> {
    let said = |e: std::io::Error| e.to_string();
    let head = serde_json::to_vec(head).map_err(|e| e.to_string())?;
    let mut all = MAGIC.to_vec();
    all.extend(record(HEAD, &head));
    for step in &whole.steps {
        all.extend(record(STEP, step));
    }
    all.extend(record(
        DONE,
        &(whole.done.min(u32::MAX as usize) as u32).to_le_bytes(),
    ));
    if let Some(staged) = staged {
        all.extend(record(BASE, &staged.base));
        all.extend(record(LISTED, &staged.listed_bytes()));
    }
    if all.len() as u64 > MOST_FILE {
        return Err(format!(
            "they are larger than the studio keeps ({} MiB)",
            MOST_FILE >> 20
        ));
    }
    std::fs::create_dir_all(dir).map_err(said)?;
    // No two files of one studio have one name, whatever the clock says.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = dir.join(format!(
        "{key}-{}-{}-{}{SUFFIX}",
        now_ms(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = held(&path).map_err(said)?;
    let wrote = file.write_all(&all).and_then(|()| file.sync_data());
    // A file that was not written whole goes at once.
    let mut open = Open {
        path,
        file: Some(file),
        len: all.len() as u64,
        broken: false,
        stays: false,
    };
    match wrote {
        Ok(()) => Ok(open),
        Err(e) => {
            open.file = None;
            Err(said(e))
        }
    }
}
