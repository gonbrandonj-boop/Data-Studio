//! A clip document's steps kept on disk ([`super::super::step_keep`]): each step as it is made, how many are in
//! effect after an undo, and the steps a studio that stopped left of the clip brought back or discarded.

use tauri::AppHandle;

use studio_formats::crypto::sha256;

use super::super::step_keep::{self, Keeper, Staged, Whole};
use super::{
    ClipDoc, ClipDocView, ClipOp, MOST_STEPS, Step, changed, look, made_on, not_open, read, refuse,
};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, on_state};

pub(super) const WHAT: &str = "clip";
pub(super) const FOLDER: &str = "clips";

/// A step as it is kept: the step itself, which is made again by the code that made it.
fn kept(op: &ClipOp) -> Vec<u8> {
    // A step that were not written would be refused when it is read: it and those after it are not brought back.
    serde_json::to_vec(op).unwrap_or_default()
}

fn whole(steps: &[Step], done: usize) -> Whole {
    Whole {
        steps: steps.iter().map(|s| kept(&s.op)).collect(),
        done,
    }
}

impl ClipDoc {
    /// The step just made, the last of the steps, is kept.
    pub(super) fn keep_step(&mut self) {
        let Some(last) = self.steps.last() else {
            return;
        };
        let (step, steps, done) = (kept(&last.op), &self.steps, self.done);
        self.keeper.step(&step, &self.base, || whole(steps, done));
    }

    /// How many steps are in effect now is kept.
    pub(super) fn keep_done(&mut self) {
        let (steps, done) = (&self.steps, self.done);
        self.keeper.done(done, &self.base, || whole(steps, done));
    }

    /// The steps are put on disk once more when they are not there ([`Keeper::again`]).
    pub(crate) fn keep_again(&mut self) {
        if self.steps.is_empty() {
            return;
        }
        let (steps, done) = (&self.steps, self.done);
        self.keeper.again(&self.base, || whole(steps, done));
    }

    /// Why the steps are not on disk now, when they are not.
    pub(crate) fn unkept(&self) -> Option<String> {
        self.keeper.unkept()
    }

    /// What the change list holds for this clip now is kept with its steps: a studio that opens the clip after a
    /// stop finds that file in the list, not the one the steps began on, and tells the steps by it.
    pub(super) fn keep_listed(&mut self) {
        if self.steps.is_empty() {
            return;
        }
        let (steps, done) = (&self.steps, self.done);
        self.keeper.listed(
            &self.original,
            (self.listed, self.listed_done),
            &self.base,
            || whole(steps, done),
        );
    }

    /// The clip as a file with the first `done` steps made: what [`ClipDoc::baked`] gives with that many in effect.
    fn baked_at(&self, done: usize) -> CommandResult<Vec<u8>> {
        if done == 0 {
            return Ok(self.original.clone());
        }
        studio_formats::legacy::ani_write::write(&self.replayed(done)?)
            .map_err(|e| refuse(format!("{}: {e}", self.title)))
    }
}

/// Brings the steps of the kept file `file` back into the document `id`, each made again on the file they began on.
/// The document must have no step of its own. A step that is refused ends it there: those before it are taken.
/// Once the document keeps the steps in a file of its own, the left file is removed when all of it was brought
/// back, and set aside unchanged when not ([`step_keep::settled`]); refused, everything is as it was.
pub(crate) fn bring_back(state: &AppState, id: u64, file: &str) -> CommandResult<ClipDocView> {
    look(state, id)?;
    let mut docs = state.clip_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if !d.steps.is_empty() {
        return Err(refuse(
            "This document has steps of its own: nothing was brought back. Add them to the change list or start \
             the document over first; the kept steps stay where they are.",
        ));
    }
    let (path, left) = step_keep::take(&d.keeper, &d.found, file, &d.base)?;
    let of = left.steps.len();
    // The steps of a document that had put its clip into the change list: this one was opened on what the list
    // holds, and the steps are made again on the file they began on, which the kept file carries.
    let began = match &left.staged {
        Some(staged) if left.on_listed(&d.base) => {
            let first = read(&d.title, &staged.base).map_err(|e| {
                refuse(format!(
                    "The file the kept steps began on is not read ({}): nothing was brought back.",
                    e.message
                ))
            })?;
            Some((staged.clone(), first))
        }
        _ => None,
    };
    let first = began.as_ref().map_or(&d.first, |(_, first)| first);
    let (mut clip, mut steps, mut at_done, mut stopped) = (first.clone(), Vec::new(), None, None);
    for bytes in &left.steps {
        if steps.len() == left.done {
            at_done = Some(clip.clone());
        }
        if steps.len() >= MOST_STEPS {
            stopped = Some(format!("a clip document keeps {MOST_STEPS} steps"));
            break;
        }
        let made = serde_json::from_slice::<ClipOp>(bytes)
            .map_err(|e| format!("it is not read: {e}"))
            .and_then(|op| match made_on(&clip, &op) {
                Ok(made) => Ok((op, made)),
                Err(e) => Err(e.message),
            });
        match made {
            Ok((op, made)) => {
                steps.push(Step {
                    op,
                    words: made.words,
                    notes: made.notes,
                });
                clip = made.clip;
            }
            Err(why) => {
                stopped = Some(why);
                break;
            }
        }
    }
    if steps.is_empty() {
        return Err(refuse(format!(
            "None of the kept steps was made again ({}): nothing was brought back. They can be discarded.",
            stopped
                .as_deref()
                .unwrap_or("the file holds none")
                .trim_end_matches('.')
        )));
    }
    let done = left.done.min(steps.len());
    d.now = match at_done {
        Some(then) if done == left.done => then,
        _ => clip,
    };
    let taken = steps.len();
    // Every record read and every step made: only then is nothing of the left file lost by its going.
    let every = stopped.is_none() && left.unread.is_none();
    d.steps = steps;
    d.done = done;
    d.revision += 1;
    d.notes = step_keep::brought(of, taken, done, stopped, left.unread.as_ref());
    if let Some((staged, first)) = began {
        // The document is as it was before the stop: on the file the steps began on, with the list holding what
        // it put there (`listed` is that file's already: the document was opened on it).
        d.original = staged.base.to_vec();
        d.first = first;
        d.base = sha256(&d.original);
        // Said only when it is seen to be so: the clip with that many steps made is the file the list holds.
        d.listed_done = (staged.done.filter(|n| *n <= d.steps.len()))
            .filter(|n| d.baked_at(*n).is_ok_and(|b| sha256(&b) == d.listed));
        d.keeper.set_staged(Some(Staged {
            base: staged.base,
            listed: d.listed,
            done: d.listed_done,
        }));
        let changed = d.changed();
        step_keep::brought_on_listed(&mut d.notes, changed);
    }
    let all = whole(&d.steps, d.done);
    d.keeper.anew(&d.base, all);
    d.found = step_keep::settled(&d.keeper, &path, every, &d.base, &mut d.notes);
    Ok(d.view(id))
}

/// Removes the kept file `file` the document `id` was told of.
pub(crate) fn discard(state: &AppState, id: u64, file: &str) -> CommandResult<ClipDocView> {
    let mut docs = state.clip_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    step_keep::discard(&d.keeper, &d.found, file)?;
    d.found.retain(|f| f.file != file);
    d.notes = vec!["The kept steps were discarded.".to_owned()];
    Ok(d.view(id))
}

/// How many files of kept steps a studio that stopped left of the clip at `entry` of the client `archive_id`.
pub(crate) fn waiting(state: &AppState, archive_id: u64, entry: usize) -> CommandResult<usize> {
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    let keeper = Keeper::of(state, &archive, &title, WHAT, FOLDER);
    Ok(step_keep::waiting(&keeper))
}

/// [`waiting`], for a clip's tab: with some left, it opens the document to offer them.
#[tauri::command]
pub async fn clip_doc_left(app: AppHandle, archive_id: u64, entry: usize) -> CommandResult<usize> {
    on_state(&app, move |state| waiting(state, archive_id, entry)).await
}

/// Brings the steps a studio that stopped left of the clip back into its document.
#[tauri::command]
pub async fn clip_doc_bring_back(
    app: AppHandle,
    doc_id: u64,
    file: String,
) -> CommandResult<ClipDocView> {
    changed(app, doc_id, move |state| bring_back(state, doc_id, &file)).await
}

/// Discards the steps a studio that stopped left of the clip.
#[tauri::command]
pub async fn clip_doc_discard_kept(
    app: AppHandle,
    doc_id: u64,
    file: String,
) -> CommandResult<ClipDocView> {
    changed(app, doc_id, move |state| discard(state, doc_id, &file)).await
}
