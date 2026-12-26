//! One editable document of a clip (`.ANI`), shared by every view that changes it.
//!
//! The document keeps the clip file as its client's change list had it when its steps began, and the steps made
//! since ([`ClipOp`]): a part kept, another length, one bone's key. A step is a value; the clip the views play is
//! the first file with the steps in effect made on it, one after another, so undo is the same clip as before the
//! step and not a second change. What goes into the change list or into a new file is that clip written as the
//! game's reader reads it ([`ani_write::write`]); a clip no step changed is its first file, byte for byte.
//!
//! Before its steps go into the change list the file there must still be the one they were made on, or the one this
//! document put there ([`stage`]). Whenever the list may hold another file, the document looks ([`look`]): one with
//! no step in effect starts again on that file, one with steps says that they can no longer go into the list.
//!
//! Locks: the change list is read or held first and the documents are locked after, never the other way round.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::edit::clip::{self, ClipOp};
use studio_formats::legacy::{ani, ani_write};
use studio_formats::model::Animation;
use tauri::{AppHandle, Emitter};

use super::changes::{self, ClientChanges};
use super::paint_doc::new_file_only;
use super::route::bytes_now;
use super::step_keep::{self, Keeper, KeptSteps};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, on_state};

/// A view's name for itself is no longer than this.
const MOST_HOLDER: usize = 200;
/// The most steps a document keeps.
pub(crate) const MOST_STEPS: usize = 200;
/// The event every change of a document is told by.
const CHANGED: &str = "clip-doc";

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

fn not_open(id: u64) -> CommandError {
    CommandError::not_found(format!(
        "clip document {id} is not open: its client was closed or read again"
    ))
}

#[derive(Debug, Clone)]
struct Step {
    op: ClipOp,
    words: String,
    notes: Vec<String>,
}

/// The clip of the file `bytes`, as the game's reader reads it.
fn read(title: &str, bytes: &[u8]) -> CommandResult<Animation> {
    ani::read(bytes).map_err(|e| refuse(format!("{title}: {e}")))
}

/// What a document says of its steps after they were discarded for closing and the studio stayed open.
pub(crate) const DISCARDED_FOR_CLOSING: &str = "These steps are not kept on disk: they were discarded for closing the \
     studio, which then stayed open. The next step keeps them again.";

#[derive(Debug)]
pub(crate) struct ClipDoc {
    pub archive_id: u64,
    archive: Weak<OpenArchive>,
    pub entry: usize,
    pub title: String,
    /// The file the steps are made on, and the clip read from it.
    original: Vec<u8>,
    first: Animation,
    steps: Vec<Step>,
    done: usize,
    /// `first` with the steps in effect made.
    now: Animation,
    /// What the change list held for the file when the steps began, or what this document put there.
    listed: [u8; 32],
    /// With this many steps in effect the clip is what the list holds; `None` when no number of them is.
    listed_done: Option<usize>,
    stale: bool,
    /// Why its last look at the change list failed, in the words it shows; none when it looked.
    unchecked: Option<String>,
    revision: u64,
    holders: BTreeSet<String>,
    notes: Vec<String>,
    /// The SHA-256 of `original`: what kept steps are told by.
    base: [u8; 32],
    /// Where the steps are kept on disk (`clip_doc_keep.rs`), and what a studio that stopped left of this clip.
    keeper: Keeper,
    found: Vec<KeptSteps>,
}

/// A document as its views show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipDocView {
    pub doc_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    /// One more whenever the clip changes.
    pub revision: u64,
    /// The steps in words, the first `done` of them in effect.
    pub steps: Vec<String>,
    pub done: usize,
    /// The steps in effect are not what the change list holds.
    pub changed: bool,
    /// The change list holds another file than the one the steps were made on: they cannot go into it.
    pub stale: bool,
    pub notes: Vec<String>,
    pub holders: Vec<String>,
    pub most_steps: usize,
    pub last_frame: u32,
    pub seconds: f32,
    pub bones: usize,
    pub rotation_keys: usize,
    pub position_keys: usize,
    /// The file has the `ANI_V2` signature.
    pub signed: bool,
    /// Steps a studio that stopped left of this clip: brought back or discarded when asked.
    pub kept: Vec<KeptSteps>,
    /// Why the steps are not kept on disk now.
    pub unkept: Option<String>,
    /// Why the last look at the change list failed, when it did: `changed` and `stale` are then what the document
    /// knew before, and nothing of it goes into the list until a look worked.
    pub unchecked: Option<String>,
}

impl ClipDoc {
    fn new(
        archive_id: u64,
        archive: &Arc<OpenArchive>,
        entry: usize,
        bytes: Vec<u8>,
    ) -> CommandResult<Self> {
        let title = archive.pack.display_name(entry);
        let first = read(&title, &bytes)?;
        Ok(Self {
            archive_id,
            archive: Arc::downgrade(archive),
            entry,
            title,
            listed: sha256(&bytes),
            base: sha256(&bytes),
            original: bytes,
            now: first.clone(),
            first,
            steps: Vec::new(),
            done: 0,
            listed_done: Some(0),
            stale: false,
            unchecked: None,
            revision: 0,
            holders: BTreeSet::new(),
            notes: Vec::new(),
            keeper: Keeper::none(keep::WHAT),
            found: Vec::new(),
        })
    }

    fn of(&self, archive: &OpenArchive, archive_id: u64, entry: usize) -> bool {
        self.archive_id == archive_id
            && self.entry == entry
            && std::ptr::eq(self.archive.as_ptr(), std::ptr::from_ref(archive))
    }

    /// Closing its views would lose steps: the steps in effect are not in the change list, or were and the list
    /// holds another file by now.
    pub(crate) fn changed(&self) -> bool {
        self.listed_done != Some(self.done) || (self.stale && self.done > 0)
    }

    /// Its steps, for the question a closing studio asks.
    pub(crate) fn steps_made(&self) -> usize {
        self.steps.len()
    }

    /// Its own file of kept steps is removed: the steps are discarded on purpose ([`Keeper::discard_own`]).
    pub(crate) fn discard_kept_own(&mut self) -> Result<(), String> {
        let done = self.keeper.discard_own();
        self.keeper.say_unkept(DISCARDED_FOR_CLOSING);
        done
    }

    /// The studio closes and its steps stay on disk, named as kept on purpose ([`Keeper::close_kept`]).
    pub(crate) fn close_kept(&mut self) -> Result<(), String> {
        self.keeper.close_kept()
    }

    /// `first` with the first `done` steps made. A step that was made once is made again the same.
    fn replayed(&self, done: usize) -> CommandResult<Animation> {
        let mut clip = self.first.clone();
        for step in &self.steps[..done] {
            clip = clip::apply(&clip, &step.op)
                .map_err(|e| refuse(format!("{}: {e}", self.title)))?
                .clip;
        }
        Ok(clip)
    }

    /// Starts again on the file `bytes`, which the change list holds.
    fn begin_on(&mut self, bytes: Vec<u8>) -> CommandResult<()> {
        let first = read(&self.title, &bytes)?;
        self.listed = sha256(&bytes);
        self.base = self.listed;
        // Its steps are gone, and what was left of the clip is said against the file it shows now.
        self.keeper.nothing();
        self.found = step_keep::found(&self.keeper, &self.base);
        self.original = bytes;
        self.now = first.clone();
        self.first = first;
        self.steps.clear();
        self.done = 0;
        self.listed_done = Some(0);
        self.stale = false;
        self.revision += 1;
        Ok(())
    }

    /// The clip as a file: the first file itself with no step in effect.
    fn baked(&self) -> CommandResult<Vec<u8>> {
        if self.done == 0 {
            return Ok(self.original.clone());
        }
        ani_write::write(&self.now).map_err(|e| {
            refuse(format!(
                "{} is not written with these steps made: {e} Nothing was written.",
                self.title
            ))
        })
    }

    fn view(&self, id: u64) -> ClipDocView {
        let count = |keys: fn(&studio_formats::model::anim::Track) -> usize| {
            self.now.tracks.iter().map(keys).sum()
        };
        ClipDocView {
            doc_id: id,
            archive_id: self.archive_id,
            entry: self.entry,
            title: self.title.clone(),
            revision: self.revision,
            steps: self.steps.iter().map(|s| s.words.clone()).collect(),
            done: self.done,
            changed: self.changed(),
            stale: self.stale,
            notes: self.notes.clone(),
            holders: self.holders.iter().cloned().collect(),
            most_steps: MOST_STEPS,
            last_frame: self.now.last_frame,
            seconds: self.now.duration_seconds,
            bones: self.now.tracks.len(),
            rotation_keys: count(|t| t.rotations.len()),
            position_keys: count(|t| t.translations.len()),
            signed: self.now.key_offset == 1,
            kept: self.found.clone(),
            unkept: self.keeper.unkept(),
            unchecked: self.unchecked.clone(),
        }
    }
}

/// The clip the views of the file at `entry` play, when a document has steps on it that are not in the change list.
pub(crate) fn shown(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
) -> Option<Animation> {
    let docs = state.clip_docs();
    let d = (docs.values()).find(|d| d.of(archive, archive_id, entry) && d.changed())?;
    Some(d.now.clone())
}

struct Place {
    archive_id: u64,
    entry: usize,
    listed: [u8; 32],
}

fn place(state: &AppState, id: u64) -> CommandResult<Place> {
    let (of, place) = {
        let docs = state.clip_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        let place = Place {
            archive_id: d.archive_id,
            entry: d.entry,
            listed: d.listed,
        };
        (d.archive.clone(), place)
    };
    match state.archive(place.archive_id) {
        Ok(now) if std::ptr::eq(of.as_ptr(), Arc::as_ptr(&now)) => Ok(place),
        _ => Err(not_open(id)),
    }
}

/// Looks at the file the change list holds for the document `id` now. True: the look changed what it says.
///
/// A look that fails is kept in the document, which shows why ([`super::list_look`]); the next one that works takes
/// that away again. Failed, the document is as it was.
pub(crate) fn look(state: &AppState, id: u64) -> CommandResult<bool> {
    look_found(state, id).map(|(moved, again)| moved || again)
}

/// [`look`], with the two things it can change told apart: whether the list holds another file for the document
/// than it knew of, and whether a look that had failed worked again. Only the first stands in the way of a step.
fn look_found(state: &AppState, id: u64) -> CommandResult<(bool, bool)> {
    let looked = look_now(state, id);
    let mut docs = state.clip_docs();
    let Some(d) = docs.get_mut(&id) else {
        return looked.map(|moved| (moved, false));
    };
    match looked {
        Ok(moved) => Ok((moved, d.unchecked.take().is_some())),
        Err(e) => {
            d.unchecked = Some(super::list_look::unchecked(&d.title, &e.message));
            Err(e)
        }
    }
}

/// [`look`] for a view that is shown whether the list reads or not: true when what the document says changed, a
/// look that failed for another reason than before among it.
pub(crate) fn look_said(state: &AppState, id: u64) -> bool {
    let unchecked = |state: &AppState| state.clip_docs().get(&id).and_then(|d| d.unchecked.clone());
    let was = unchecked(state);
    let moved = look(state, id).unwrap_or_else(|e| {
        tracing::warn!(
            "clip document {id}: the change list was not read: {}",
            e.message
        );
        false
    });
    moved || was != unchecked(state)
}

fn look_now(state: &AppState, id: u64) -> CommandResult<bool> {
    let at = place(state, id)?;
    let in_list = bytes_now(state, at.archive_id, at.entry)?;
    let sha = sha256(&in_list);
    let mut docs = state.clip_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.listed != at.listed {
        return Ok(false);
    }
    if sha == d.listed {
        let moved = d.stale;
        d.stale = false;
        return Ok(moved);
    }
    // The list went back to the file the steps began on: they are made on it, and none of them is in it.
    if sha == sha256(&d.original) {
        d.listed = sha;
        d.listed_done = Some(0);
        d.stale = false;
        return Ok(true);
    }
    if d.done == 0 {
        let gone = d.steps.len();
        d.begin_on(in_list).map_err(|e| {
            refuse(format!(
                "{} in the change list is no clip that is changed here any more ({}).",
                d.title, e.message
            ))
        })?;
        d.notes = vec![match gone {
            0 => "The change list has another file here now: the document shows that one.".to_owned(),
            _ => "The change list has another file here now: the document shows that one, and the steps undone \
                  before, which were made on the earlier file, are gone."
                .to_owned(),
        }];
        return Ok(true);
    }
    let moved = !d.stale;
    d.stale = true;
    Ok(moved)
}

fn answer(state: &AppState, id: u64) -> CommandResult<ClipDocView> {
    let docs = state.clip_docs();
    Ok(docs.get(&id).ok_or_else(|| not_open(id))?.view(id))
}

/// The document of the clip at `entry` of the client `archive_id`, opened for the view `holder`.
pub(crate) fn open(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    holder: &str,
) -> CommandResult<ClipDocView> {
    if holder.is_empty() || holder.len() > MOST_HOLDER {
        return Err(refuse("A view names itself to open a clip document"));
    }
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let held_now = |docs: &mut std::collections::HashMap<u64, ClipDoc>| {
        let (id, d) = (docs.iter_mut()).find(|(_, d)| d.of(&archive, archive_id, entry))?;
        d.holders.insert(holder.to_owned());
        Some(*id)
    };
    let held = held_now(&mut state.clip_docs());
    if let Some(id) = held {
        // It says what it knows, and that it could not look, when the list does not read now.
        look_said(state, id);
        return answer(state, id);
    }
    let bytes = bytes_now(state, archive_id, entry)?;
    let mut doc = ClipDoc::new(archive_id, &archive, entry, bytes).map_err(|e| {
        CommandError::new(
            e.code,
            format!(
                "This file is not changed here: {} Nothing was opened.",
                e.message
            ),
        )
    })?;
    let mut docs = state.clip_docs();
    docs.retain(|_, d| d.archive.strong_count() > 0);
    let id = match held_now(&mut docs) {
        Some(id) => id,
        None => {
            if !(state.archive(archive_id)).is_ok_and(|now| Arc::ptr_eq(&now, &archive)) {
                return Err(CommandError::not_found(
                    "This client was closed: no clip document was opened.",
                ));
            }
            let id = state.next_id();
            doc.holders.insert(holder.to_owned());
            doc.keeper = Keeper::of(state, &archive, &doc.title, keep::WHAT, keep::FOLDER);
            doc.found = step_keep::found(&doc.keeper, &doc.base);
            docs.insert(id, doc);
            id
        }
    };
    Ok(docs.get(&id).ok_or_else(|| not_open(id))?.view(id))
}

/// `op` made on `clip`. What cannot be written is not made: the game's reader reads the file before the step
/// stands.
fn made_on(clip: &Animation, op: &ClipOp) -> CommandResult<clip::Made> {
    let made = clip::apply(clip, op).map_err(|e| refuse(e.to_string()))?;
    ani_write::write(&made.clip).map_err(|e| {
        refuse(format!(
            "The clip is not written with this step made: {e} Nothing was changed."
        ))
    })?;
    Ok(made)
}

/// One step on the document `id`.
pub(crate) fn step(state: &AppState, id: u64, op: &ClipOp) -> CommandResult<ClipDocView> {
    // A step on a file the list no longer holds would be made on what cannot go into it: said before it is made.
    // A look that failed before and works now, with the list as the document knew it, is no reason to refuse.
    if look_found(state, id)?.0 {
        return Err(refuse(
            "The change list holds another file for this clip than a moment ago: the document says what it is now. \
             Nothing was changed: make the step again on the clip as it shows now.",
        ));
    }
    let mut docs = state.clip_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.done >= MOST_STEPS {
        return Err(refuse(format!(
            "A clip document keeps {MOST_STEPS} steps: put the clip into the change list or save it as a file, and \
             go on from there. Nothing was changed."
        )));
    }
    let made = made_on(&d.now, op)?;
    // The steps undone before are gone: a clip that was in the list with some of them made is so no longer.
    if d.steps.len() > d.done && d.listed_done.is_some_and(|n| n > d.done) {
        d.listed_done = None;
    }
    d.steps.truncate(d.done);
    d.steps.push(Step {
        op: op.clone(),
        words: made.words,
        notes: made.notes.clone(),
    });
    d.done += 1;
    d.now = made.clip;
    d.revision += 1;
    d.notes = made.notes;
    d.keep_step();
    Ok(d.view(id))
}

/// The document with `done` of its steps in effect.
fn moved_to(state: &AppState, id: u64, back: bool) -> CommandResult<ClipDocView> {
    let mut docs = state.clip_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let done = match back {
        true if d.done == 0 => return Err(refuse("There is no step to undo.")),
        true => d.done - 1,
        false if d.done == d.steps.len() => return Err(refuse("There is no step to make again.")),
        false => d.done + 1,
    };
    d.now = d.replayed(done)?;
    d.done = done;
    d.revision += 1;
    d.keep_done();
    d.notes = match back {
        true => Vec::new(),
        false => d.steps[done - 1].notes.clone(),
    };
    Ok(d.view(id))
}

pub(crate) fn undo(state: &AppState, id: u64) -> CommandResult<ClipDocView> {
    moved_to(state, id, true)
}

pub(crate) fn redo(state: &AppState, id: u64) -> CommandResult<ClipDocView> {
    moved_to(state, id, false)
}

/// The document starts again on the file the change list holds now: its steps are gone.
pub(crate) fn start_over(state: &AppState, id: u64) -> CommandResult<ClipDocView> {
    let at = place(state, id)?;
    let in_list = bytes_now(state, at.archive_id, at.entry)?;
    let mut docs = state.clip_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let gone = d.steps.len();
    d.begin_on(in_list)?;
    d.notes = vec![match gone {
        0 => "The document shows the file as the change list has it.".to_owned(),
        1 => "The document shows the file as the change list has it; its one step is gone."
            .to_owned(),
        n => format!(
            "The document shows the file as the change list has it; its {n} steps are gone."
        ),
    }];
    Ok(d.view(id))
}

/// What putting a clip into the change list did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipStaged {
    pub doc: Option<ClipDocView>,
    pub client: ClientChanges,
}

fn steps_made(done: usize) -> String {
    match done {
        1 => "its one step".to_owned(),
        n => format!("its {n} steps"),
    }
}

/// Puts the document's clip, its steps in effect made, into its client's change list as one Replace of the file.
/// Refused when the file there is no longer the one the steps were made on; refused, nothing is staged.
pub(crate) fn stage(state: &AppState, id: u64, seen: &str) -> CommandResult<ClipStaged> {
    let Place {
        archive_id, entry, ..
    } = place(state, id)?;
    // A document goes into the list only after it looked at it: one whose last look failed looks again here.
    let unchecked =
        (state.clip_docs().get(&id)).and_then(|d| d.unchecked.as_ref().map(|_| d.title.clone()));
    if let Some(title) = unchecked
        && let Err(e) = look(state, id)
    {
        return Err(refuse(super::list_look::not_staged(&title, &e.message)));
    }
    let archive = changes::client_seen(state, archive_id, seen)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, archive_id, seen)?;
    let was = match bytes_now(state, archive_id, entry) {
        Ok(in_list) => sha256(&in_list),
        Err(e) => {
            // The list stopped reading between the look and here: the document says so, and nothing was added.
            let mut docs = state.clip_docs();
            let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
            d.unchecked = Some(super::list_look::unchecked(&d.title, &e.message));
            return Err(refuse(super::list_look::not_staged(&d.title, &e.message)));
        }
    };
    // The list is held from here on. The clip is written as it is now, whatever a view does meanwhile.
    let (bytes, done, written, title) = {
        let mut docs = state.clip_docs();
        let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
        let title = d.title.clone();
        if was != d.listed && was != sha256(&d.original) {
            d.stale = true;
            return Err(refuse(format!(
                "{title} in the change list is not the file these steps were made on any more (the list replaced it \
                 or took a replacement back). Nothing was added: Save as gives the changed clip as a new file, and \
                 Start over reads the file as it is now."
            )));
        }
        (d.baked()?, d.done, d.revision, title)
    };
    let now = sha256(&bytes);
    if now == was {
        // Only a document as it was when its clip was written says that the list has its steps.
        if let Some(d) = state.clip_docs().get_mut(&id)
            && d.revision == written
        {
            d.listed = now;
            d.listed_done = Some(done);
            d.stale = false;
            d.keep_listed();
        }
        return Err(refuse(format!(
            "The change list has {title} as this document has it: nothing was added."
        )));
    }
    let client = super::own_format::replace_in_list(&work, &archive, archive_id, entry, &bytes)?;
    let mut docs = state.clip_docs();
    let doc = docs.get_mut(&id).map(|d| {
        d.listed = now;
        // A view that changed the steps while the clip was written: the list has the clip as it was then, and the
        // document does not say its steps of now are in it.
        d.listed_done = (d.revision == written).then_some(done);
        d.stale = false;
        d.revision += 1;
        // Kept with the steps: a studio that opens this clip after a stop finds the Replace in the list, and tells
        // the steps made after it by that.
        d.keep_listed();
        d.notes = vec![format!(
            "{title} is in the client's change list with {} made; data.sah and data.saf get it when you save the \
             list. How it plays in the game is seen in the game only.",
            steps_made(done)
        )];
        d.view(id)
    });
    Ok(ClipStaged { doc, client })
}

/// Saves the document's clip, its steps in effect made, as the new file `target`; never into a client.
pub(crate) fn save_as(state: &AppState, id: u64, target: &Path) -> CommandResult<Vec<String>> {
    new_file_only(state, target, "a clip")?;
    let (bytes, done) = {
        let docs = state.clip_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (d.baked()?, d.done)
    };
    crate::file_io::write_new(target, &bytes)?;
    tracing::info!("changed clip saved as a new file: {}", target.display());
    Ok(vec![match done {
        0 => "The file is the clip with no step made: the document has none in effect.".to_owned(),
        n => format!(
            "The file has the document's clip with {} made.",
            steps_made(n)
        ),
    }])
}

/// The view `holder` is gone: a document no view has open goes, with its steps. Answers the documents other views
/// still have.
pub(crate) fn release(state: &AppState, holder: &str) -> Vec<ClipDocView> {
    let mut left = Vec::new();
    state.clip_docs().retain(|id, d| {
        if d.holders.remove(holder) && !d.holders.is_empty() {
            left.push(d.view(*id));
        }
        !d.holders.is_empty()
    });
    left
}

fn tell(app: &AppHandle, doc: &ClipDocView) {
    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Changed<'a> {
        doc_id: u64,
        archive_id: u64,
        entry: usize,
        revision: u64,
        changed: bool,
        stale: bool,
        /// Why the last look at the change list failed: no step moves `revision` for it, and a view shows it.
        unchecked: Option<&'a str>,
        holders: &'a [String],
    }
    let _ = app.emit(
        CHANGED,
        Changed {
            doc_id: doc.doc_id,
            archive_id: doc.archive_id,
            entry: doc.entry,
            revision: doc.revision,
            changed: doc.changed,
            stale: doc.stale,
            unchecked: doc.unchecked.as_deref(),
            holders: &doc.holders,
        },
    );
}

/// The clip documents of the client `archive_id` look at its change list, which changed: those that say something
/// else now.
pub(crate) fn looked(state: &AppState, archive_id: u64) -> Vec<ClipDocView> {
    let ids: Vec<u64> = {
        let docs = state.clip_docs();
        (docs.iter())
            .filter(|(_, d)| d.archive_id == archive_id)
            .map(|(id, _)| *id)
            .collect()
    };
    (ids.into_iter())
        // One whose look failed says so from now on: its views are told like those of any other change.
        .filter(|id| look_said(state, *id))
        .filter_map(|id| answer(state, id).ok())
        .collect()
}

/// [`looked`], and each document that says something else now is told to its views, shown or not: a tab that is not
/// shown says what closing it would lose all the same.
pub(crate) async fn look_all(app: &AppHandle, archive_id: u64) -> CommandResult<()> {
    for doc in on_state(app, move |state| Ok(looked(state, archive_id))).await? {
        tell(app, &doc);
    }
    Ok(())
}

/// Runs `change` and tells the views of the document it answers with. Refused, the document `doc_id` is told as it
/// is all the same: a refusal can come after a look at the change list changed what the document says.
async fn changed(
    app: AppHandle,
    doc_id: u64,
    change: impl FnOnce(&AppState) -> CommandResult<ClipDocView> + Send + 'static,
) -> CommandResult<ClipDocView> {
    match on_state(&app, change).await {
        Ok(doc) => {
            tell(&app, &doc);
            Ok(doc)
        }
        Err(refused) => {
            if let Ok(doc) = on_state(&app, move |state| answer(state, doc_id)).await {
                tell(&app, &doc);
            }
            Err(refused)
        }
    }
}

/// The document of the clip at `entry` of the client `archive_id`, opened for the view `holder`.
#[tauri::command]
pub async fn clip_doc_open(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    holder: String,
) -> CommandResult<ClipDocView> {
    on_state(&app, move |state| open(state, archive_id, entry, &holder)).await
}

/// The document `doc_id` as it is now, after a look at the change list.
#[tauri::command]
pub async fn clip_doc_view(app: AppHandle, doc_id: u64) -> CommandResult<ClipDocView> {
    let (doc, moved) = on_state(&app, move |state| {
        // A look that failed is said in the document: the view gets it either way.
        let moved = look_said(state, doc_id);
        Ok((answer(state, doc_id)?, moved))
    })
    .await?;
    if moved {
        tell(&app, &doc);
    }
    Ok(doc)
}

#[tauri::command]
pub async fn clip_doc_step(app: AppHandle, doc_id: u64, op: ClipOp) -> CommandResult<ClipDocView> {
    changed(app, doc_id, move |state| step(state, doc_id, &op)).await
}

#[tauri::command]
pub async fn clip_doc_undo(app: AppHandle, doc_id: u64) -> CommandResult<ClipDocView> {
    changed(app, doc_id, move |state| undo(state, doc_id)).await
}

#[tauri::command]
pub async fn clip_doc_redo(app: AppHandle, doc_id: u64) -> CommandResult<ClipDocView> {
    changed(app, doc_id, move |state| redo(state, doc_id)).await
}

#[tauri::command]
pub async fn clip_doc_start_over(app: AppHandle, doc_id: u64) -> CommandResult<ClipDocView> {
    changed(app, doc_id, move |state| start_over(state, doc_id)).await
}

/// Puts the document's clip into its client's change list; `seen`: the client as the page saw it.
#[tauri::command]
pub async fn clip_doc_stage(
    app: AppHandle,
    doc_id: u64,
    seen: String,
) -> CommandResult<ClipStaged> {
    let staged = on_state(&app, move |state| stage(state, doc_id, &seen)).await?;
    if let Some(doc) = &staged.doc {
        tell(&app, doc);
    }
    Ok(staged)
}

#[tauri::command]
pub async fn clip_doc_save_as(
    app: AppHandle,
    doc_id: u64,
    target: PathBuf,
) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| save_as(state, doc_id, &target)).await
}

/// The view `holder` closed.
#[tauri::command]
pub async fn clip_doc_release(app: AppHandle, holder: String) -> CommandResult<()> {
    let left = on_state(&app, move |state| Ok(release(state, &holder))).await?;
    for doc in &left {
        tell(&app, doc);
    }
    Ok(())
}

/// What making the frames `first` to `last` of the document's clip `frames` frames apart would do, counted on the
/// clip as it is now. Nothing is made.
pub(crate) fn span_seen(
    state: &AppState,
    id: u64,
    first: u32,
    last: u32,
    frames: u32,
) -> CommandResult<clip::span::SpanSeen> {
    let docs = state.clip_docs();
    let d = docs.get(&id).ok_or_else(|| not_open(id))?;
    clip::span::seen(&d.now, first, last, frames).map_err(|e| refuse(e.to_string()))
}

#[tauri::command]
pub async fn clip_doc_span_seen(
    app: AppHandle,
    doc_id: u64,
    first: u32,
    last: u32,
    frames: u32,
) -> CommandResult<clip::span::SpanSeen> {
    on_state(&app, move |state| {
        span_seen(state, doc_id, first, last, frames)
    })
    .await
}

#[path = "clip_doc_keep.rs"]
pub(crate) mod keep;
#[cfg(test)]
#[path = "clip_doc_tests.rs"]
mod tests;
