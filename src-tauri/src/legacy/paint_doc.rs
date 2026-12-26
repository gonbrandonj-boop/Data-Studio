//! One editable document of a picture a model wears, shared by every view that paints on it.
//!
//! The document keeps the picture as its client's change list had it when its strokes began, and the brush strokes
//! made since ([`Painted`]). A stroke is drawn by the page and arrives here whole when the brush is lifted: one
//! gesture is one step. What goes into the change list or into a new file is that first file with only the painted
//! parts written over ([`Painted::baked`]); a picture no stroke changed goes nowhere.
//!
//! Before its strokes go into the change list the file there must still be the one they were made on, or the one
//! this document put there ([`stage`]). Whenever the list may hold another file, the document looks ([`look`]): one
//! with no stroke in effect starts again on that file, one with strokes says that they can no longer go into the
//! list.
//!
//! Locks: the change list is read or held first and the documents are locked after, never the other way round.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::texture::region::Rect;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter};

use super::changes::{self, ClientChanges};
use super::painted::{MOST_STROKES, Painted};
use super::route::bytes_now;
use super::step_keep::{self, Keeper, KeptSteps};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, on_state};

/// A view's name for itself is no longer than this.
const MOST_HOLDER: usize = 200;
/// The event every change of a document is told by.
const CHANGED: &str = "paint-doc";

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

fn not_open(id: u64) -> CommandError {
    CommandError::not_found(format!(
        "picture document {id} is not open: its client was closed or read again"
    ))
}

#[derive(Debug)]
pub(crate) struct PaintDoc {
    pub archive_id: u64,
    archive: Weak<OpenArchive>,
    pub entry: usize,
    pub title: String,
    painted: Painted,
    /// What the change list held for the file when the strokes began, or what this document put there.
    listed: [u8; 32],
    /// With this many strokes in effect the picture is what the list holds; `None` when no number of them is.
    listed_done: Option<usize>,
    stale: bool,
    /// Why its last look at the change list failed, in the words it shows; none when it looked.
    unchecked: Option<String>,
    revision: u64,
    holders: BTreeSet<String>,
    notes: Vec<String>,
    /// The SHA-256 of the file the strokes began on: what kept strokes are told by.
    base: [u8; 32],
    /// Where the strokes are kept on disk (`paint_doc_keep.rs`), and what a studio that stopped left of this
    /// picture.
    keeper: Keeper,
    found: Vec<KeptSteps>,
}

/// A document as its views show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintDocView {
    pub doc_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub width: u32,
    pub height: u32,
    /// Strokes a studio that stopped left of this picture: brought back or discarded when asked.
    pub kept: Vec<KeptSteps>,
    /// Why the strokes are not kept on disk now.
    pub unkept: Option<String>,
    /// Why the last look at the change list failed, when it did: `changed` and `stale` are then what the document
    /// knew before, and nothing of it goes into the list until a look worked.
    pub unchecked: Option<String>,
    /// One more whenever the pixels change.
    pub revision: u64,
    pub steps: usize,
    pub done: usize,
    /// The strokes in effect are not what the change list holds.
    pub changed: bool,
    /// The change list holds another file than the one the strokes were made on: they cannot go into it.
    pub stale: bool,
    pub notes: Vec<String>,
    pub holders: Vec<String>,
    pub most_steps: usize,
}

impl PaintDoc {
    fn new(
        archive_id: u64,
        archive: &Arc<OpenArchive>,
        entry: usize,
        bytes: Vec<u8>,
    ) -> CommandResult<Self> {
        let listed = sha256(&bytes);
        Ok(Self {
            archive_id,
            archive: Arc::downgrade(archive),
            entry,
            title: archive.pack.display_name(entry),
            painted: Painted::of(bytes)?,
            listed,
            listed_done: Some(0),
            stale: false,
            unchecked: None,
            revision: 0,
            holders: BTreeSet::new(),
            notes: Vec::new(),
            base: listed,
            keeper: Keeper::none(keep::WHAT),
            found: Vec::new(),
        })
    }

    fn of(&self, archive: &Arc<OpenArchive>, archive_id: u64, entry: usize) -> bool {
        self.archive_id == archive_id
            && self.entry == entry
            && std::ptr::eq(self.archive.as_ptr(), Arc::as_ptr(archive))
    }

    /// Closing its views would lose strokes: the strokes in effect are not in the change list, or were and the list
    /// holds another file by now.
    pub(crate) fn changed(&self) -> bool {
        let done = self.painted.steps().1;
        self.listed_done != Some(done) || (self.stale && done > 0)
    }

    /// Its strokes, for the question a closing studio asks.
    pub(crate) fn steps_made(&self) -> usize {
        self.painted.steps().0
    }

    /// Its own file of kept strokes is removed: they are discarded on purpose ([`Keeper::discard_own`]).
    pub(crate) fn discard_kept_own(&mut self) -> Result<(), String> {
        let done = self.keeper.discard_own();
        self.keeper
            .say_unkept(super::clip_doc::DISCARDED_FOR_CLOSING);
        done
    }

    /// The studio closes and its strokes stay on disk, named as kept on purpose ([`Keeper::close_kept`]).
    pub(crate) fn close_kept(&mut self) -> Result<(), String> {
        self.keeper.close_kept()
    }

    fn moved(&mut self) {
        self.revision += 1;
        self.notes.clear();
    }

    fn view(&self, id: u64) -> PaintDocView {
        let (w, h) = self.painted.size();
        let (steps, done) = self.painted.steps();
        PaintDocView {
            doc_id: id,
            archive_id: self.archive_id,
            entry: self.entry,
            title: self.title.clone(),
            width: w,
            height: h,
            revision: self.revision,
            steps,
            done,
            changed: self.changed(),
            stale: self.stale,
            notes: self.notes.clone(),
            holders: self.holders.iter().cloned().collect(),
            most_steps: MOST_STROKES,
            kept: self.found.clone(),
            unkept: self.keeper.unkept(),
            unchecked: self.unchecked.clone(),
        }
    }
}

/// The pixels the views of the picture at `entry` draw, when a document has strokes on it that are not in the
/// change list: its width, height and RGBA.
pub(crate) fn shown(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    archive_id: u64,
    entry: usize,
) -> Option<(u32, u32, Vec<u8>)> {
    let docs = state.paint_docs();
    let d = (docs.values()).find(|d| d.of(archive, archive_id, entry) && d.changed())?;
    let (w, h) = d.painted.size();
    Some((w, h, d.painted.pixels().to_vec()))
}

struct Place {
    archive_id: u64,
    entry: usize,
    listed: [u8; 32],
}

fn place(state: &AppState, id: u64) -> CommandResult<Place> {
    let (of, place) = {
        let docs = state.paint_docs();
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
/// than it knew of, and whether a look that had failed worked again. Only the first stands in the way of a stroke.
fn look_found(state: &AppState, id: u64) -> CommandResult<(bool, bool)> {
    let looked = look_now(state, id);
    let mut docs = state.paint_docs();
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
    let unchecked = |state: &AppState| {
        state
            .paint_docs()
            .get(&id)
            .and_then(|d| d.unchecked.clone())
    };
    let was = unchecked(state);
    let moved = look(state, id).unwrap_or_else(|e| {
        tracing::warn!(
            "picture document {id}: the change list was not read: {}",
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
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.listed != at.listed {
        return Ok(false);
    }
    if sha == d.listed {
        let moved = d.stale;
        d.stale = false;
        return Ok(moved);
    }
    // The list went back to the file the strokes began on: they are made on it, and none of them is in it.
    if sha == sha256(d.painted.original()) {
        d.listed = sha;
        // The list holds the picture with no stroke made, whatever the document has in effect.
        d.listed_done = Some(0);
        d.stale = false;
        return Ok(true);
    }
    if d.painted.steps().1 == 0 {
        let gone = d.painted.steps().0;
        d.painted = Painted::of(in_list).map_err(|e| {
            refuse(format!(
                "{} in the change list is no picture that is painted here any more ({}).",
                d.title, e.message
            ))
        })?;
        d.listed = sha;
        d.listed_done = Some(0);
        d.stale = false;
        d.revision += 1;
        d.begun_on(sha);
        d.notes = vec![match gone {
            0 => "The change list has another file here now: the document shows that one.".to_owned(),
            _ => "The change list has another file here now: the document shows that one, and the strokes \
                  undone before, which were made on the earlier file, are gone."
                .to_owned(),
        }];
        return Ok(true);
    }
    let moved = !d.stale;
    d.stale = true;
    Ok(moved)
}

fn answer(state: &AppState, id: u64) -> CommandResult<PaintDocView> {
    let docs = state.paint_docs();
    Ok(docs.get(&id).ok_or_else(|| not_open(id))?.view(id))
}

/// The document of the picture at `entry` of the client `archive_id`, opened for the view `holder`.
pub(crate) fn open(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    holder: &str,
) -> CommandResult<PaintDocView> {
    if holder.is_empty() || holder.len() > MOST_HOLDER {
        return Err(refuse("A view names itself to open a picture document"));
    }
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let held_now = |docs: &mut std::collections::HashMap<u64, PaintDoc>| {
        let (id, d) = (docs.iter_mut()).find(|(_, d)| d.of(&archive, archive_id, entry))?;
        d.holders.insert(holder.to_owned());
        Some(*id)
    };
    let held = held_now(&mut state.paint_docs());
    if let Some(id) = held {
        // It says what it knows, and that it could not look, when the list does not read now.
        look_said(state, id);
        return answer(state, id);
    }
    let bytes = bytes_now(state, archive_id, entry)?;
    let title = archive.pack.display_name(entry);
    let mut doc = PaintDoc::new(archive_id, &archive, entry, bytes).map_err(|e| {
        CommandError::new(
            e.code,
            format!(
                "{title} is not painted here: {} Nothing was opened.",
                e.message
            ),
        )
    })?;
    let mut docs = state.paint_docs();
    docs.retain(|_, d| d.archive.strong_count() > 0);
    let id = match held_now(&mut docs) {
        Some(id) => id,
        None => {
            if !(state.archive(archive_id)).is_ok_and(|now| Arc::ptr_eq(&now, &archive)) {
                return Err(CommandError::not_found(
                    "This client was closed: no picture document was opened.",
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

/// The document's pixels for its views: its revision (8 bytes), width and height (4 each), then RGBA.
pub(crate) fn pixels(state: &AppState, id: u64) -> CommandResult<Vec<u8>> {
    let docs = state.paint_docs();
    let d = docs.get(&id).ok_or_else(|| not_open(id))?;
    let (w, h) = d.painted.size();
    let mut out = Vec::with_capacity(16 + d.painted.pixels().len());
    out.extend_from_slice(&d.revision.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&h.to_le_bytes());
    out.extend_from_slice(d.painted.pixels());
    Ok(out)
}

/// One stroke on the document `id`: `rect` has the pixels `rgba` from now on.
pub(crate) fn stroke(
    state: &AppState,
    id: u64,
    rect: Rect,
    rgba: &[u8],
) -> CommandResult<PaintDocView> {
    // A stroke on a file the list no longer holds would be made on what cannot go into it: said before it is made.
    // A look that failed before and works now, with the list as the document knew it, is no reason to refuse.
    if look_found(state, id)?.0 {
        return Err(refuse(
            "The change list holds another file for this picture than a moment ago: the document says what it is \
             now. Nothing was painted: paint again on the picture as it shows now.",
        ));
    }
    let writer = {
        let mut docs = state.paint_docs();
        let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
        let (steps, done) = d.painted.steps();
        d.painted.stroke(rect, rgba)?;
        // The strokes undone before are gone: a picture that was in the list with some of them made is so no
        // longer.
        if steps > done && d.listed_done.is_some_and(|n| n > done) {
            d.listed_done = None;
        }
        d.moved();
        d.keep_step()
    };
    // The pixels go to disk with the documents let go: another picture's command does not wait for them.
    keep::kept_outside(state, id, &writer)
}

pub(crate) fn undo(state: &AppState, id: u64) -> CommandResult<PaintDocView> {
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.painted.undo().is_none() {
        return Err(refuse("There is no stroke to undo."));
    }
    d.moved();
    let writer = d.keep_done();
    drop(docs);
    keep::kept_outside(state, id, &writer)
}

pub(crate) fn redo(state: &AppState, id: u64) -> CommandResult<PaintDocView> {
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.painted.redo().is_none() {
        return Err(refuse("There is no stroke to make again."));
    }
    d.moved();
    let writer = d.keep_done();
    drop(docs);
    keep::kept_outside(state, id, &writer)
}

/// The document starts again on the file the change list holds now: its strokes are gone.
pub(crate) fn start_over(state: &AppState, id: u64) -> CommandResult<PaintDocView> {
    let at = place(state, id)?;
    let in_list = bytes_now(state, at.archive_id, at.entry)?;
    let sha = sha256(&in_list);
    let painted = Painted::of(in_list)?;
    let mut docs = state.paint_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let gone = d.painted.steps().0;
    d.painted = painted;
    d.listed = sha;
    d.listed_done = Some(0);
    d.stale = false;
    d.moved();
    d.begun_on(sha);
    d.notes = vec![match gone {
        0 => "The document shows the file as the change list has it.".to_owned(),
        1 => "The document shows the file as the change list has it; its one stroke is gone."
            .to_owned(),
        n => format!(
            "The document shows the file as the change list has it; its {n} strokes are gone."
        ),
    }];
    Ok(d.view(id))
}

/// What putting a picture into the change list did.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintStaged {
    pub doc: Option<PaintDocView>,
    pub client: ClientChanges,
}

/// Puts the document's picture, its strokes in effect made, into its client's change list as one Replace of the
/// file. Refused when the file there is no longer the one the strokes were made on; refused, nothing is staged.
pub(crate) fn stage(state: &AppState, id: u64, seen: &str) -> CommandResult<PaintStaged> {
    let Place {
        archive_id, entry, ..
    } = place(state, id)?;
    // A document goes into the list only after it looked at it: one whose last look failed looks again here.
    let unchecked =
        (state.paint_docs().get(&id)).and_then(|d| d.unchecked.as_ref().map(|_| d.title.clone()));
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
            let mut docs = state.paint_docs();
            let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
            d.unchecked = Some(super::list_look::unchecked(&d.title, &e.message));
            return Err(refuse(super::list_look::not_staged(&d.title, &e.message)));
        }
    };
    // The list is held from here on. The picture is baked as it is now, whatever a view does meanwhile.
    let (baked, done, written, title) = {
        let mut docs = state.paint_docs();
        let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
        let title = d.title.clone();
        if was != d.listed && was != sha256(d.painted.original()) {
            d.stale = true;
            return Err(refuse(format!(
                "{title} in the change list is not the file these strokes were made on any more (the list replaced \
                 it or took a replacement back). Nothing was added: Save as gives the painted picture as a new \
                 file, and Start over reads the file as it is now."
            )));
        }
        (d.painted.baked()?, d.painted.steps().1, d.revision, title)
    };
    let now = sha256(&baked.bytes);
    if now == was {
        // Only a document as it was when its picture was written says that the list has its strokes.
        let writer = (state.paint_docs().get_mut(&id))
            .filter(|d| d.revision == written)
            .map(|d| {
                d.listed = now;
                d.listed_done = Some(done);
                d.stale = false;
                d.keep_listed()
            });
        if let Some(writer) = writer {
            // What it says of its file is in the document's own view; the refusal below is the answer here.
            let _ = keep::kept_outside(state, id, &writer);
        }
        return Err(refuse(format!(
            "The change list has {title} as this document has it: nothing was added."
        )));
    }
    let client =
        super::own_format::replace_in_list(&work, &archive, archive_id, entry, &baked.bytes)?;
    let mut docs = state.paint_docs();
    let writer = docs.get_mut(&id).map(|d| {
        d.listed = now;
        // A view that painted while the picture was written: the list has the picture as it was then.
        d.listed_done = (d.revision == written).then_some(done);
        d.stale = false;
        d.revision += 1;
        d.notes = vec![format!(
            "{title} is in the client's change list with {} made; data.sah and data.saf get it when you save the \
             list.",
            match done {
                1 => "its one stroke".to_owned(),
                n => format!("its {n} strokes"),
            }
        )];
        d.notes.extend(baked.notes);
        // Kept with the strokes: a studio that opens this picture after a stop finds the Replace in the list, and
        // tells the strokes made after it by that.
        d.keep_listed()
    });
    drop(docs);
    // The file the strokes began on goes to disk with the documents let go, as a stroke's pixels do.
    let doc = writer.and_then(|writer| keep::kept_outside(state, id, &writer).ok());
    Ok(PaintStaged { doc, client })
}

/// Refuses a `target` that `what` (a picture, a clip) is never saved to: a place holding key material, a client's
/// own folder, a file that is there already.
pub(crate) fn new_file_only(state: &AppState, target: &Path, what: &str) -> CommandResult<()> {
    super::import::refuse_key(target).map_err(|_| {
        refuse(format!(
            "A place holding key material was chosen: the studio never writes {what} there. Nothing was written."
        ))
    })?;
    crate::project::refuse_export_into(state, target, "The file")?;
    if target.exists() {
        return Err(refuse(format!(
            "{} is there already: {what} is saved from here as a new file only. Nothing was written: pick another \
             name.",
            crate::file_io::shown(target)
        )));
    }
    Ok(())
}

/// Saves the document's picture, its strokes in effect made, as the new file `target`, in the form of the file it
/// began on; never into a client.
pub(crate) fn save_as(state: &AppState, id: u64, target: &Path) -> CommandResult<Vec<String>> {
    new_file_only(state, target, "a painted picture")?;
    let (baked, done) = {
        let docs = state.paint_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (d.painted.baked()?, d.painted.steps().1)
    };
    crate::file_io::write_new(target, &baked.bytes)?;
    tracing::info!("painted picture saved as a new file: {}", target.display());
    let mut notes = vec![match done {
        0 => "The file is the picture with no stroke made: the document has none in effect."
            .to_owned(),
        1 => "The file has the document's one stroke made.".to_owned(),
        n => format!("The file has the document's {n} strokes made."),
    }];
    notes.extend(baked.notes);
    Ok(notes)
}

/// The view `holder` is gone: a document no view has open goes, with its strokes. Answers the documents other
/// views still have.
pub(crate) fn release(state: &AppState, holder: &str) -> Vec<PaintDocView> {
    let mut left = Vec::new();
    state.paint_docs().retain(|id, d| {
        if d.holders.remove(holder) && !d.holders.is_empty() {
            left.push(d.view(*id));
        }
        !d.holders.is_empty()
    });
    left
}

fn tell(app: &AppHandle, doc: &PaintDocView) {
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

/// The picture documents of the client `archive_id` look at its change list, which changed: those that say something
/// else now.
pub(crate) fn looked(state: &AppState, archive_id: u64) -> Vec<PaintDocView> {
    let ids: Vec<u64> = {
        let docs = state.paint_docs();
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
    change: impl FnOnce(&AppState) -> CommandResult<PaintDocView> + Send + 'static,
) -> CommandResult<PaintDocView> {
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

/// The document of the picture `slot` of the open model `model_id`, opened for the view `holder`.
#[tauri::command]
pub async fn paint_doc_open(
    app: AppHandle,
    model_id: u64,
    slot: usize,
    holder: String,
) -> CommandResult<PaintDocView> {
    on_state(&app, move |state| {
        let at = crate::commands::models::texture_located(state, model_id, slot)?;
        open(state, at.archive_id, at.entry, &holder)
    })
    .await
}

/// The document `doc_id` as it is now, after a look at the change list.
#[tauri::command]
pub async fn paint_doc_view(app: AppHandle, doc_id: u64) -> CommandResult<PaintDocView> {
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
pub async fn paint_doc_pixels(app: AppHandle, doc_id: u64) -> CommandResult<Response> {
    on_state(&app, move |state| pixels(state, doc_id))
        .await
        .map(Response::new)
}

/// One stroke. The request's body is the stroke's RGBA; its headers `doc`, `x`, `y`, `width` and `height` say where
/// it goes.
#[tauri::command]
pub async fn paint_doc_stroke(app: AppHandle, request: Request<'_>) -> CommandResult<PaintDocView> {
    let number = |name: &str| {
        (request.headers().get(name))
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
    };
    let side = |name: &str| number(name).and_then(|v| u32::try_from(v).ok());
    let (Some(id), Some(x), Some(y), Some(width), Some(height), InvokeBody::Raw(rgba)) = (
        number("doc"),
        side("x"),
        side("y"),
        side("width"),
        side("height"),
        request.body(),
    ) else {
        return Err(refuse(
            "The stroke did not arrive whole: nothing was painted.",
        ));
    };
    let (rect, rgba) = (
        Rect {
            x,
            y,
            width,
            height,
        },
        rgba.clone(),
    );
    changed(app, id, move |state| stroke(state, id, rect, &rgba)).await
}

#[tauri::command]
pub async fn paint_doc_undo(app: AppHandle, doc_id: u64) -> CommandResult<PaintDocView> {
    changed(app, doc_id, move |state| undo(state, doc_id)).await
}

#[tauri::command]
pub async fn paint_doc_redo(app: AppHandle, doc_id: u64) -> CommandResult<PaintDocView> {
    changed(app, doc_id, move |state| redo(state, doc_id)).await
}

#[tauri::command]
pub async fn paint_doc_start_over(app: AppHandle, doc_id: u64) -> CommandResult<PaintDocView> {
    changed(app, doc_id, move |state| start_over(state, doc_id)).await
}

/// Puts the document's picture into its client's change list; `seen`: the client as the page saw it.
#[tauri::command]
pub async fn paint_doc_stage(
    app: AppHandle,
    doc_id: u64,
    seen: String,
) -> CommandResult<PaintStaged> {
    let staged = on_state(&app, move |state| stage(state, doc_id, &seen)).await?;
    if let Some(doc) = &staged.doc {
        tell(&app, doc);
    }
    Ok(staged)
}

#[tauri::command]
pub async fn paint_doc_save_as(
    app: AppHandle,
    doc_id: u64,
    target: PathBuf,
) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| save_as(state, doc_id, &target)).await
}

/// The view `holder` closed.
#[tauri::command]
pub async fn paint_doc_release(app: AppHandle, holder: String) -> CommandResult<()> {
    let left = on_state(&app, move |state| Ok(release(state, &holder))).await?;
    for doc in &left {
        tell(&app, doc);
    }
    Ok(())
}

#[path = "paint_doc_keep.rs"]
pub(crate) mod keep;
#[cfg(test)]
#[path = "paint_doc_tests.rs"]
mod tests;
