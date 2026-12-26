//! What a model document keeps on disk: its source project ([`studio_formats::edit::project`]), written a record at
//! a time as its steps are made, so that a studio that stops takes none of them with it; and the same project written
//! whole as a `.shmodel` file somebody keeps.
//!
//! - The files are in `%LOCALAPPDATA%\<studio>\journal\models`, never in or under a client's folder. One is named
//!   after the client's path and the file's name in it, the moment it was started and the process that started it.
//! - A file in use is held open so that no other program opens it for writing. One that does open so was left by a
//!   studio that stopped: a document opened on the same file is told of it ([`found`]) and brings its steps back
//!   ([`bring_back`]) or discards them ([`discard`]). Nothing is brought back unasked.
//! - A file that cannot be written **never refuses a step**: the document says that its steps are not kept
//!   ([`MeshDocView::unkept`]) and the next step tries again with the whole project.
//! - A document that closes, or starts over, removes its file: its steps were added to the change list, saved as a
//!   file, or given up by whoever closed it.
//! - Steps brought back are made again by the code that made them the first time, on the file they began on, and
//!   only when that file is the one the change list holds now.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::edit::Kind;
use studio_formats::edit::project::{self, Head, Project, SourceStep};
use studio_formats::legacy::convert;
use tauri::AppHandle;

use super::super::kept_names::{self, LeftHow};
use super::{
    MOST_STEPS, MOST_TAKEN, Made, MeshDoc, MeshDocView, Step, Taken, called, changed, look,
    not_open, refuse,
};
use crate::error::CommandResult;
use crate::state::{AppState, OpenArchive, on_state};
use crate::table_journal::{past_a_moment, remove_held};

const FOLDER: &str = "models";
const SUFFIX: &str = ".shmodel";
/// The largest project the studio keeps or reads.
pub(crate) const MOST_FILE: u64 = 256 << 20;
/// Windows' word for a file that another handle holds without sharing it.
const IN_USE: i32 = 32;

/// The folder of the kept projects; none in a studio without a profile.
pub(super) fn dir(state: &AppState) -> Option<PathBuf> {
    let profile = state.profile.as_deref()?;
    Some(crate::table_journal::Journals::dir(profile).join(FOLDER))
}

/// The part of a kept project's name that says which file it is of.
pub(super) fn key(archive: &OpenArchive, title: &str) -> String {
    crate::table_journal::Journals::key(&archive.canonical, title)
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Opens `path` anew so that no other program opens it for writing while this one holds it.
pub(crate) fn held(path: &Path) -> std::io::Result<File> {
    let mut how = OpenOptions::new();
    how.read(true).write(true).create(true).truncate(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_READ: u32 = 1;
        how.share_mode(SHARE_READ);
    }
    how.open(path)
}

/// How a file is opened to find out whether a studio holds it: for writing, and shared with nobody.
fn alone() -> OpenOptions {
    let mut how = OpenOptions::new();
    how.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        how.share_mode(0);
    }
    how
}

/// Whether no studio holds the file at `path` now, past a moment's hold on it. Nothing of it is read.
pub(crate) fn unheld(path: &Path) -> bool {
    match past_a_moment(|| alone().open(path)) {
        Ok(_) => true,
        // Held by a studio, or gone since the folder was listed: neither is left for anyone.
        Err(e) => e.raw_os_error() != Some(IN_USE) && e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The bytes of the kept project at `path` when no studio holds it; `None` while one does. A hold of a moment
/// (another program reading it) is waited out.
pub(crate) fn left(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match past_a_moment(|| alone().open(path)) {
        Ok(mut file) => {
            if file.metadata()?.len() > MOST_FILE {
                return Err(std::io::Error::other(format!(
                    "it is larger than any project the studio keeps ({} MiB)",
                    MOST_FILE >> 20
                )));
            }
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut bytes)?;
            Ok(Some(bytes))
        }
        Err(e) if e.raw_os_error() == Some(IN_USE) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A document's own file of kept steps.
#[derive(Debug)]
pub(super) struct Keeper {
    path: PathBuf,
    file: Option<File>,
    len: u64,
    /// A record did not go into it whole, or was left out of it: nothing more is appended to it. It stays, held, as
    /// far as it is whole, until a whole new file takes its place.
    broken: bool,
    /// The studio closes and leaves it on purpose: it does not go with its keeper.
    stays: bool,
}

#[cfg(test)]
impl Keeper {
    /// The file takes its bytes through `file` from now on: for the tests of a file that takes nothing more.
    pub(super) fn swap(&mut self, file: File) {
        self.file = Some(file);
    }
}

impl Drop for Keeper {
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

fn source(step: &Step) -> SourceStep {
    match step {
        Step::Reshape(edit) => SourceStep::Reshape(*edit),
        Step::Edit(op) => SourceStep::Edit((**op).clone()),
        Step::Replace(taken) => SourceStep::Replace {
            from: taken.from.clone(),
            bytes: taken.bytes.clone(),
        },
    }
}

/// A step read from a project, for a document of kind `kind`.
pub(super) fn step_of(kind: Kind, step: SourceStep) -> CommandResult<Step> {
    Ok(match step {
        SourceStep::Reshape(edit) => Step::Reshape(edit),
        SourceStep::Edit(op) => Step::Edit(Arc::new(op)),
        SourceStep::Replace { from, bytes } => {
            if kind != Kind::Item {
                return Err(refuse(format!(
                    "a mesh taken from {from} is a step of an item mesh, and this is a {}",
                    called(kind)
                )));
            }
            let counts = convert::item_counts(&bytes)?;
            Step::Replace(Arc::new(Taken {
                bytes,
                from,
                counts,
            }))
        }
    })
}

impl MeshDoc {
    fn head(&self) -> Head {
        Head {
            kind: self.kind,
            title: self.title.clone(),
            studio: env!("CARGO_PKG_VERSION").to_owned(),
            base: String::new(),
            at: now_ms(),
        }
    }

    /// The document as a project: the file its steps began on, every step, and how many are in effect.
    fn project(&self) -> CommandResult<Vec<u8>> {
        let project = Project {
            head: self.head(),
            base: self.original.to_vec(),
            steps: self.steps.iter().map(source).collect(),
            done: self.done,
            listed: self.put_in_list(),
        };
        Ok(project::whole(&project)?)
    }

    /// The SHA-256 of what this document put into the change list, when the list holds another file than the one
    /// the steps began on.
    fn put_in_list(&self) -> Option<[u8; 32]> {
        (self.listed != sha256(&self.original)).then_some(self.listed)
    }

    /// Writes `more` after what the document's file holds, or the whole project into a new file when it has none
    /// (its first step, or a file that could not be written before).
    fn write_kept(&mut self, more: CommandResult<Vec<u8>>) -> Result<(), String> {
        let Some(dir) = self.keep_in.clone() else {
            return Ok(());
        };
        let said = |e: std::io::Error| e.to_string();
        let more = match more {
            Ok(more) => more,
            Err(e) => {
                // The step is in no file: nothing is put after the place it would have had.
                if let Some(k) = &mut self.kept {
                    k.broken = true;
                }
                return Err(e.message);
            }
        };
        if let Some(k) = &mut self.kept {
            let may = !k.broken && k.len + more.len() as u64 <= MOST_FILE;
            if may && let Some(file) = k.file.as_mut() {
                match file.write_all(&more).and_then(|()| file.sync_data()) {
                    Ok(()) => {
                        k.len += more.len() as u64;
                        return Ok(());
                    }
                    Err(e) => tracing::warn!("{}: a step was not kept: {e}", k.path.display()),
                }
            }
            // What the file lacks now it never gets: a record after a hole would be read as if nothing were missing.
            k.broken = true;
        }
        // Anew and whole: the first step, a file that failed, or one grown past what is kept (its undone steps go).
        let whole = self.project().map_err(|e| e.message)?;
        if whole.len() as u64 > MOST_FILE {
            return Err(format!(
                "the project is larger than the studio keeps ({} MiB)",
                MOST_FILE >> 20
            ));
        }
        std::fs::create_dir_all(&dir).map_err(said)?;
        // No two files of one studio have one name, whatever the clock says.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir.join(format!(
            "{}-{}-{}-{}{SUFFIX}",
            self.keep_key,
            now_ms(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = held(&path).map_err(said)?;
        let wrote = file.write_all(&whole).and_then(|()| file.sync_data());
        // A file that was not written whole goes with its keeper; the one before it stays until the new one is.
        let mut keeper = Keeper {
            path,
            file: Some(file),
            len: whole.len() as u64,
            broken: false,
            stays: false,
        };
        match wrote {
            Ok(()) => {
                self.kept = Some(keeper);
                Ok(())
            }
            Err(e) => {
                keeper.file = None;
                Err(said(e))
            }
        }
    }

    fn kept_now(&mut self, more: CommandResult<Vec<u8>>) {
        self.unkept = self.write_kept(more).err().map(|why| {
            format!(
                "These steps are not kept on disk ({why}): a studio that stops now would lose them."
            )
        });
    }

    /// The step just made, the last of the steps, is kept.
    pub(super) fn keep_step(&mut self) {
        let more = match self.steps.last() {
            Some(step) => project::step(self.steps.len() - 1, &source(step)).map_err(Into::into),
            None => return,
        };
        self.kept_now(more);
    }

    /// How many steps are in effect now is kept.
    pub(super) fn keep_done(&mut self) {
        let more = project::done(self.done).map_err(Into::into);
        self.kept_now(more);
    }

    /// What the change list holds for this document now is kept: a studio that opens the file after a stop finds
    /// the list's file there, not the one the steps began on, and tells these steps by it. A document without steps
    /// keeps no file, and none is begun for this.
    pub(super) fn keep_listed(&mut self) {
        if self.steps.is_empty() {
            return;
        }
        let more = match self.kept {
            // The whole project is written anew, and says it itself.
            None => Vec::new(),
            Some(_) => project::listed(&self.listed),
        };
        self.kept_now(Ok(more));
    }

    /// The steps are put on disk once more when they are not there, as a whole new project: asked before the studio
    /// closes, so that what it says of them is true then.
    pub(crate) fn keep_again(&mut self) {
        // Steps that are not kept have no file, or one that takes nothing more: nothing is appended here.
        if self.unkept.is_some() && !self.steps.is_empty() {
            if let Some(k) = &mut self.kept {
                k.broken = true;
            }
            self.kept_now(Ok(Vec::new()));
        }
    }

    /// Why the steps are not on disk now, when they are not.
    pub(crate) fn unkept(&self) -> Option<String> {
        self.unkept.clone()
    }

    /// The document has no steps any more: its file goes.
    pub(super) fn keep_nothing(&mut self) {
        self.kept = None;
        self.unkept = None;
    }

    /// The document's steps are discarded on purpose: its own file is removed now. Refused in words when it is not,
    /// and then it stays as a studio that stopped would leave it.
    pub(super) fn discard_own(&mut self) -> Result<(), String> {
        let Some(mut keeper) = self.kept.take() else {
            return Ok(());
        };
        keeper.file = None;
        // What becomes of it is said here, not by its going.
        keeper.stays = true;
        match remove_held(&keeper.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{}: {e}", keeper.path.display())),
        }
    }

    /// The studio closes with steps the change list lacks: the file stays, and its name says that it was kept on
    /// purpose and not left by a studio that stopped.
    pub(crate) fn close_kept(&mut self) -> Result<(), String> {
        let Some(mut keeper) = self.kept.take() else {
            return Ok(());
        };
        keeper.file = None;
        keeper.stays = true;
        kept_names::mark(&keeper.path, SUFFIX, LeftHow::Closed)
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", keeper.path.display()))
    }
}

/// A project a studio that stopped left of the file a document is open on.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptFound {
    /// Its name in the folder of kept projects.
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
    /// A record of it was not whole: it and what follows it are not among the steps.
    pub torn: bool,
    /// How it came to be left: by a studio that stopped, by one that was closed, or set aside after a bring-back.
    pub how: LeftHow,
    /// Which record of it is not whole and where, in words; its steps before that record can be brought back.
    pub damage: Option<String>,
}

fn described(file: String, read: Result<project::Read, String>, d: &MeshDoc) -> KeptFound {
    let how = kept_names::how(&file, SUFFIX);
    match read {
        Ok(read) => {
            let p = &read.project;
            let shows = sha256(&d.original);
            let why = if p.head.kind != d.kind {
                Some(format!("it is of a {}", called(p.head.kind)))
            } else if p.head.base != project::hex(&shows) && p.listed != Some(shows) {
                Some(
                    "its steps began on another file than the one the change list holds now"
                        .to_owned(),
                )
            } else {
                None
            };
            KeptFound {
                file,
                at: p.head.at,
                studio: p.head.studio.clone(),
                steps: p.steps.len(),
                done: p.done,
                fits: why.is_none(),
                why,
                torn: read.torn,
                how,
                damage: read.unread.as_ref().map(project::Unread::words),
            }
        }
        Err(why) => KeptFound {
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

/// The projects left of the document's file by a studio that stopped, oldest first. One a running studio holds is
/// not among them.
pub(super) fn found(d: &MeshDoc) -> Vec<KeptFound> {
    let Some(dir) = &d.keep_in else {
        return Vec::new();
    };
    let files = match std::fs::read_dir(dir) {
        Ok(files) => files,
        Err(e) => {
            // No folder yet: nothing was ever kept. Any other failure is one line that says so, under no file's
            // name ([`told`] brings nothing back and removes nothing through it).
            return (crate::legacy::step_keep::unlisted(&e).into_iter())
                .map(|why| described(String::new(), Err(why), d))
                .collect();
        }
    };
    let prefix = format!("{}-", d.keep_key);
    let mut names: Vec<String> = (files.flatten())
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(SUFFIX))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let read = match left(&dir.join(&name)) {
            Ok(None) => continue,
            Ok(Some(bytes)) => project::read(&bytes).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        out.push(described(name, read, d));
    }
    out
}

/// The document `id` takes the steps of `project`, each made again on the file they began on. It must have none of
/// its own, and that file must be the one it shows. A step that is refused ends it there: those before it are taken.
/// Whether all of it was taken: false when a step was refused, and it and those after it were left out, or when a
/// record of the file was not whole.
fn take(d: &mut MeshDoc, read: project::Read, from: &str) -> CommandResult<bool> {
    let p = read.project;
    if !d.steps.is_empty() {
        return Err(refuse(format!(
            "This document has steps of its own: nothing was brought back. Add them to the change list or start \
             the document over first; {from} stays where it is."
        )));
    }
    // The file the document shows is the one the steps began on, or the one the document that made them last put
    // into the change list. Either way the steps are made again on the file they began on, which the project
    // carries: no step is ever made on a file it was not made on the first time.
    let on_base = p.base == *d.original;
    let on_listed = !on_base && p.listed == Some(sha256(&d.original));
    if p.head.kind != d.kind || !(on_base || on_listed) {
        return Err(refuse(format!(
            "The steps of {from} began on another file than the one {} is now: nothing was brought back.",
            d.title
        )));
    }
    let base = Made {
        bytes: p.base.clone(),
        mesh: None,
        notes: Vec::new(),
    };
    let (mut at, mut steps, mut taken) = (base, Vec::new(), 0usize);
    let mut at_done = None;
    let mut stopped = None;
    let of = p.steps.len();
    for step in p.steps {
        if steps.len() == p.done {
            at_done = Some(Made {
                bytes: at.bytes.clone(),
                mesh: at.mesh.clone(),
                notes: Vec::new(),
            });
        }
        if steps.len() >= MOST_STEPS {
            stopped = Some(format!("a document keeps {MOST_STEPS} steps"));
            break;
        }
        let made = step_of(d.kind, step).and_then(|step| {
            if let Step::Replace(t) = &step {
                taken = taken.saturating_add(t.bytes.len());
            }
            if taken > MOST_TAKEN {
                return Err(refuse(format!(
                    "a document keeps {MOST_TAKEN} bytes of meshes taken from model files"
                )));
            }
            let next = step.on(
                d.kind,
                Made {
                    bytes: at.bytes.clone(),
                    mesh: at.mesh.clone(),
                    notes: Vec::new(),
                },
            )?;
            Ok((step, next))
        });
        match made {
            Ok((step, next)) => {
                steps.push(step);
                at = next;
            }
            Err(e) => {
                stopped = Some(e.message);
                break;
            }
        }
    }
    if steps.is_empty() {
        return Err(refuse(format!(
            "None of the steps of {from} was made again ({}): nothing was brought back. They can be discarded.",
            stopped
                .as_deref()
                .unwrap_or("the file holds none")
                .trim_end_matches('.')
        )));
    }
    let done = p.done.min(steps.len());
    let now = match at_done {
        Some(made) if done == p.done => made,
        _ => at,
    };
    let brought = steps.len();
    let every = stopped.is_none() && read.unread.is_none();
    d.steps = steps;
    d.done = done;
    d.ids += 1;
    if on_listed {
        // The document is as it was before the stop: on the file the steps began on, with the list holding what
        // it put there (`listed` is that file's already, since it is the one the document was opened on).
        d.original = Arc::new(p.base);
    }
    d.set(now, None);
    let some = |n: usize| format!("{n} {}", if n == 1 { "step" } else { "steps" });
    let mut notes = vec![format!(
        "{} of {from} {} brought back, {} in effect. {}",
        some(brought),
        if brought == 1 { "was" } else { "were" },
        done,
        match (on_listed, d.changed()) {
            (false, _) => "Nothing is in the change list until you add it.",
            (true, true) =>
                "The change list holds the file as this document last put it there: what was made since is not \
                 in it until you add it.",
            (true, false) => "The change list holds the file as these steps make it.",
        }
    )];
    if let Some(why) = stopped {
        notes.push(format!(
            "It holds {}: step {} was refused ({}), and it and those after it were not brought back.",
            some(of),
            brought + 1,
            why.trim_end_matches('.')
        ));
    }
    if let Some(unread) = &read.unread {
        notes.push(format!(
            "The kept file is not whole. {} Only the steps before that record were brought back.",
            unread.words()
        ));
    }
    d.notes = notes;
    Ok(every)
}

/// A name the document was told of ([`found`]), as a path in its folder: nothing else is read or removed.
fn told(d: &MeshDoc, file: &str) -> CommandResult<PathBuf> {
    if file.is_empty() {
        // The line that says the folder could not be listed: it names no file.
        return Err(refuse(
            "The folder of kept steps could not be listed, so no kept file is named here: nothing was done.",
        ));
    }
    let known = d.found.iter().any(|f| f.file == file);
    match (&d.keep_in, known) {
        (Some(dir), true) => Ok(dir.join(file)),
        _ => Err(refuse(
            "These kept steps are not among those this document was told of: nothing was done.",
        )),
    }
}

/// Brings the steps of the kept project `file` back into the document `id`. Once the document keeps them in a file
/// of its own, the left file is removed when all of it was brought back, and set aside unchanged when not
/// ([`kept_names::settle`]); refused, everything is as it was.
pub(crate) fn bring_back(state: &AppState, id: u64, file: &str) -> CommandResult<MeshDocView> {
    look(state, id)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let path = told(d, file)?;
    let bytes = left(&path)
        .map_err(|e| {
            refuse(format!(
                "The kept steps were not read ({e}): nothing was brought back."
            ))
        })?
        .ok_or_else(|| {
            refuse("Another studio holds these kept steps now: nothing was brought back.")
        })?;
    let read = project::read(&bytes)?;
    let every = take(d, read, "the kept steps")?;
    d.keep_nothing();
    d.kept_now(Ok(Vec::new()));
    if d.unkept.is_some() {
        // The left file is the one copy on disk.
        d.notes.push(
            "The kept file stays where it is, unchanged: this document's own steps are not on disk yet.".to_owned(),
        );
    } else {
        d.notes
            .extend(kept_names::settle(&path, SUFFIX, every).words());
    }
    d.found = found(d);
    Ok(d.view(id))
}

/// Removes the kept project `file` the document `id` was told of.
pub(crate) fn discard(state: &AppState, id: u64, file: &str) -> CommandResult<MeshDocView> {
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let path = told(d, file)?;
    match left(&path) {
        Ok(None) => {
            return Err(refuse(
                "Another studio holds these kept steps now: nothing was removed.",
            ));
        }
        Ok(Some(_)) | Err(_) => remove_held(&path)
            .or_else(|e| match e.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(e),
            })
            .map_err(|e| refuse(format!("The kept steps were not removed: {e}.")))?,
    }
    d.found.retain(|f| f.file != file);
    d.notes = vec!["The kept steps were discarded.".to_owned()];
    Ok(d.view(id))
}

/// Saves the document as a source project, the new file `target`: the file its steps began on and every step, those
/// undone too. Never into a client.
pub(crate) fn save_project(state: &AppState, id: u64, target: &Path) -> CommandResult<Vec<String>> {
    super::super::convert::new_file_only(state, target)?;
    let (whole, steps, done) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (d.project()?, d.steps.len(), d.done)
    };
    crate::file_io::write_new(target, &whole)?;
    tracing::info!("model source project saved: {}", target.display());
    Ok(vec![format!(
        "The project holds the file the steps began on and {steps} {}, {done} in effect. It is no game file: the \
         client reads what Add to the change list or Save as writes.",
        if steps == 1 { "step" } else { "steps" }
    )])
}

/// Brings the steps of the source project `source` into the document `id` ([`take`]). The project is only read.
pub(crate) fn load_project(state: &AppState, id: u64, source: &Path) -> CommandResult<MeshDocView> {
    look(state, id)?;
    let name = source.file_name().map_or_else(
        || "the project".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let io = |e: std::io::Error| {
        refuse(format!(
            "{name} was not read ({e}): nothing was brought back."
        ))
    };
    let size = std::fs::metadata(source).map_err(io)?.len();
    if size > MOST_FILE {
        return Err(refuse(format!(
            "{name} is larger than any project the studio reads ({} MiB): nothing was brought back.",
            MOST_FILE >> 20
        )));
    }
    let bytes = std::fs::read(source).map_err(io)?;
    let read = project::read(&bytes)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    take(d, read, &name)?;
    d.keep_nothing();
    d.kept_now(Ok(Vec::new()));
    Ok(d.view(id))
}

/// Brings the kept steps `file` back into the document.
#[tauri::command]
pub async fn mesh_doc_bring_back(
    app: AppHandle,
    doc_id: u64,
    file: String,
) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| {
        bring_back(state, doc_id, &file)
    })
    .await
}

/// Discards the kept steps `file`.
#[tauri::command]
pub async fn mesh_doc_discard_kept(
    app: AppHandle,
    doc_id: u64,
    file: String,
) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| {
        discard(state, doc_id, &file)
    })
    .await
}

/// Saves the document as the new source project `target`.
#[tauri::command]
pub async fn mesh_doc_save_project(
    app: AppHandle,
    doc_id: u64,
    target: PathBuf,
) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| save_project(state, doc_id, &target)).await
}

/// Brings the steps of the source project `source` into the document.
#[tauri::command]
pub async fn mesh_doc_load_project(
    app: AppHandle,
    doc_id: u64,
    source: PathBuf,
) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| {
        load_project(state, doc_id, &source)
    })
    .await
}
