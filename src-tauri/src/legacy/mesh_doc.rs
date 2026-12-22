//! One editable document of an item mesh (`.3DO`), shared by every view of the file.
//!
//! The document keeps the file's bytes as its client's change list had them when its steps began (`original`), the
//! edits made since, in order (`steps`), how many of them are in effect (`done`: the rest can be made again) and a
//! preview: an edit that is shown and not made. Every view of the file, its own tab or a table row drawn from it,
//! reads the mesh through the document ([`shown`]), so all of them show the same thing. What goes into the change
//! list or into a new file is the steps in effect, never the preview.
//!
//! What names what: an item mesh is one part. Its vertices and triangles are named by their place in the file
//! ([`ItemCounts`]), which no step here changes: a step moves or turns positions and normals and changes UVs. The
//! file has no bones, no material of its own (the row that draws it names its texture) and no clips; its vertex
//! frames move with its vertices.
//!
//! Before its steps go into the change list the file there must still be the one they were made on ([`stage`]).
//! Whenever the list may hold another file, the document looks ([`look`]): one with no step starts again on that
//! file, one with steps says that they can no longer go into the list.
//!
//! Locks: the change list is read or held first and the documents are locked after, never the other way round.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::legacy::convert::{self, ItemCounts, Reshape};
use studio_formats::legacy::{Reader, reader_of};
use tauri::{AppHandle, Emitter};

use super::changes::{self, ClientChanges};
use super::convert::ReshapeAsked;
use super::route::bytes_now;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive, on_state};

/// The most steps a document keeps: each undo makes the mesh again from the first one.
pub(crate) const MOST_STEPS: usize = 200;
/// The longest name a view gives itself.
const MOST_HOLDER: usize = 200;
/// The event every change of a document is told by, to the views that did not make it.
const CHANGED: &str = "mesh-doc";

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

fn not_open(id: u64) -> CommandError {
    CommandError::not_found(format!(
        "model document {id} is not open: open the file again"
    ))
}

pub struct MeshDoc {
    pub(crate) archive_id: u64,
    /// The client it was opened in: one opened again at the same id (a folder read again) is another.
    archive: Weak<OpenArchive>,
    pub(crate) entry: usize,
    pub(crate) title: String,
    /// The one part's vertices, triangles and vertex frames: no step changes how many there are.
    counts: ItemCounts,
    /// The file as the change list had it when the steps began.
    original: Arc<Vec<u8>>,
    /// The SHA-256 of the file as the change list holds it for this document: the original's, then that of what the
    /// document last put there.
    listed: [u8; 32],
    steps: Vec<Reshape>,
    /// How many of the steps are in effect.
    done: usize,
    preview: Option<Reshape>,
    /// The original with the steps in effect made, and its SHA-256.
    now: Arc<Vec<u8>>,
    now_sha: [u8; 32],
    /// `now` with the preview made: what every view draws.
    shown: Arc<Vec<u8>>,
    /// One more with every change of what is shown.
    revision: u64,
    /// The views that have it open, each by the name it gave.
    holders: BTreeSet<String>,
    /// What the last change said.
    notes: Vec<String>,
    /// The change list held another file than `listed` when the document last looked ([`look`]).
    stale: bool,
}

/// A document as its views show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshDocView {
    pub doc_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub revision: u64,
    /// The one part's vertices, triangles and vertex frames, each named by its place in the file.
    pub vertices: usize,
    pub triangles: usize,
    pub frames: usize,
    /// Every step in words, in order; the first `done` are in effect.
    pub steps: Vec<String>,
    pub done: usize,
    /// The edit shown and not made, in words.
    pub preview: Option<String>,
    /// The steps in effect are not what the change list holds.
    pub changed: bool,
    /// The change list holds another file than the one the steps were made on: they cannot go into it.
    pub stale: bool,
    pub notes: Vec<String>,
    /// How many views have it open, and the name each gave.
    pub views: usize,
    pub holders: Vec<String>,
    pub most_steps: usize,
}

/// A step in words: only what it changes.
pub(crate) fn words(edit: &Reshape) -> String {
    let three = |v: [f32; 3]| format!("{}, {}, {}", v[0], v[1], v[2]);
    let mut parts = Vec::new();
    if edit.turned != [0.0; 3] {
        parts.push(format!(
            "turned {} degrees about X, Y, Z",
            three(edit.turned)
        ));
    }
    if edit.moved != [0.0; 3] {
        parts.push(format!("moved {}", three(edit.moved)));
    }
    let mut uv = Vec::new();
    if edit.flip_u {
        uv.push("U flipped".to_owned());
    }
    if edit.flip_v {
        uv.push("V flipped".to_owned());
    }
    if edit.uv_scaled != [1.0; 2] {
        uv.push(format!(
            "scaled {} by {}",
            edit.uv_scaled[0], edit.uv_scaled[1]
        ));
    }
    if edit.uv_moved != [0.0; 2] {
        uv.push(format!("moved {}, {}", edit.uv_moved[0], edit.uv_moved[1]));
    }
    if !uv.is_empty() {
        parts.push(format!("UVs: {}", uv.join(", ")));
    }
    let all = parts.join("; ");
    let mut letters = all.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => "Nothing".to_owned(),
    }
}

/// `original` with `steps` made, one after the other.
fn made(original: &[u8], steps: &[Reshape]) -> CommandResult<Vec<u8>> {
    let mut bytes = original.to_vec();
    for step in steps {
        bytes = convert::reshape(&bytes, step)?.bytes;
    }
    Ok(bytes)
}

impl MeshDoc {
    fn new(
        archive_id: u64,
        archive: &Arc<OpenArchive>,
        entry: usize,
        bytes: Vec<u8>,
        counts: ItemCounts,
    ) -> Self {
        let sha = sha256(&bytes);
        let original = Arc::new(bytes);
        Self {
            archive_id,
            archive: Arc::downgrade(archive),
            entry,
            title: archive.pack.display_name(entry),
            counts,
            listed: sha,
            steps: Vec::new(),
            done: 0,
            preview: None,
            now: Arc::clone(&original),
            now_sha: sha,
            shown: Arc::clone(&original),
            original,
            revision: 0,
            holders: BTreeSet::new(),
            notes: Vec::new(),
            stale: false,
        }
    }

    /// It is the document of entry `entry` of the open client `archive`.
    fn of(&self, archive: &OpenArchive, archive_id: u64, entry: usize) -> bool {
        self.archive_id == archive_id
            && self.entry == entry
            && std::ptr::eq(self.archive.as_ptr(), archive)
    }

    /// Closing its views would lose something: the steps in effect are not what the change list holds, as far as the
    /// document knows (it went there, or it looked).
    pub(crate) fn changed(&self) -> bool {
        self.now_sha != self.listed || (self.stale && self.done > 0)
    }

    /// Its views draw it in place of the file: it shows something the change list may not hold. One with nothing made
    /// and nothing shown leaves them the file itself, whatever the list holds by now.
    fn drawn(&self) -> bool {
        self.done > 0 || self.preview.is_some() || self.now_sha != self.listed
    }

    /// The mesh is `bytes` now. `preview` stays shown on it when it can be made there.
    fn set(&mut self, bytes: Vec<u8>, preview: Option<Reshape>) {
        self.now_sha = sha256(&bytes);
        self.now = Arc::new(bytes);
        let shown = preview.and_then(|p| Some((p, convert::reshape(&self.now, &p).ok()?.bytes)));
        match shown {
            Some((p, bytes)) => {
                self.preview = Some(p);
                self.shown = Arc::new(bytes);
            }
            None => {
                self.preview = None;
                self.shown = Arc::clone(&self.now);
            }
        }
        self.revision += 1;
    }

    /// The document starts again on `bytes`, the file as the change list has it: no step.
    fn start(&mut self, bytes: Vec<u8>, counts: ItemCounts, preview: Option<Reshape>) {
        self.original = Arc::new(bytes.clone());
        self.counts = counts;
        self.steps.clear();
        self.done = 0;
        self.set(bytes, preview);
        self.listed = self.now_sha;
        self.stale = false;
    }

    fn view(&self, id: u64) -> MeshDocView {
        MeshDocView {
            doc_id: id,
            archive_id: self.archive_id,
            entry: self.entry,
            title: self.title.clone(),
            revision: self.revision,
            vertices: self.counts.vertices,
            triangles: self.counts.triangles,
            frames: self.counts.frames,
            steps: self.steps.iter().map(words).collect(),
            done: self.done,
            preview: self.preview.as_ref().map(words),
            changed: self.changed(),
            stale: self.stale,
            notes: self.notes.clone(),
            views: self.holders.len(),
            holders: self.holders.iter().cloned().collect(),
            most_steps: MOST_STEPS,
        }
    }
}

/// What the views of entry `entry` of the client `archive` draw in place of the file, when the file has a document
/// that shows a step or a preview.
pub(crate) fn shown(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
) -> Option<Arc<Vec<u8>>> {
    let docs = state.mesh_docs();
    (docs.values())
        .find(|d| d.of(archive, archive_id, entry) && d.drawn())
        .map(|d| Arc::clone(&d.shown))
}

/// Where the document `id` is: its client, still the one it was opened in, its entry there, what the list held for it
/// and its revision.
struct Place {
    archive_id: u64,
    entry: usize,
    listed: [u8; 32],
    revision: u64,
}

fn place(state: &AppState, id: u64) -> CommandResult<Place> {
    let (of, place) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        let place = Place {
            archive_id: d.archive_id,
            entry: d.entry,
            listed: d.listed,
            revision: d.revision,
        };
        (d.archive.clone(), place)
    };
    // A client closed, or read again at the same id, has this document no longer.
    match state.archive(place.archive_id) {
        Ok(now) if std::ptr::eq(of.as_ptr(), Arc::as_ptr(&now)) => Ok(place),
        _ => Err(not_open(id)),
    }
}

/// Looks at the file the change list holds for the document `id` now. A document with no step in effect starts
/// again on it: nothing in effect was made on the earlier one, the steps undone before were, and go; what is typed
/// stays shown. One with steps in effect is stale for as long as the list holds another file than the one they
/// were made on, unless it holds the very mesh they give. True: the look changed what the document says.
pub(crate) fn look(state: &AppState, id: u64) -> CommandResult<bool> {
    let at = place(state, id)?;
    // Read before the documents are locked: the change list first, then documents, as everywhere.
    let in_list = bytes_now(state, at.archive_id, at.entry)?;
    let sha = sha256(&in_list);
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    // It went into the list or started over while the file was read: that is the newer reading.
    if d.listed != at.listed {
        return Ok(false);
    }
    if sha == d.listed {
        let moved = d.stale;
        d.stale = false;
        return Ok(moved);
    }
    // The list holds the mesh the document has, put there by another way (its saved file, say): it is in the list.
    if sha == d.now_sha {
        d.listed = sha;
        d.stale = false;
        return Ok(true);
    }
    if d.done == 0 {
        // Refused, the document says why nothing can be shown or made on it; it is as it was.
        let counts = convert::item_counts(&in_list).map_err(|e| {
            refuse(format!(
                "{} in the change list is no item mesh any more ({e}): nothing can be made on it here.",
                d.title
            ))
        })?;
        let gone = d.steps.len();
        let preview = d.preview.take();
        d.start(in_list, counts, preview);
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

/// The document `id` as its views show it, as it is.
fn answer(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    let docs = state.mesh_docs();
    Ok(docs.get(&id).ok_or_else(|| not_open(id))?.view(id))
}

/// The document `id` as its views show it, after a [`look`] at the change list.
#[cfg(test)]
pub(crate) fn view(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    look(state, id)?;
    answer(state, id)
}

/// Every document of the client `archive_id` looks at the change list ([`look`]): those it changed. The page asks
/// this whenever the list changed, so a tab that is not shown knows too what closing it would lose.
pub(crate) fn look_all(state: &AppState, archive_id: u64) -> Vec<MeshDocView> {
    let ids: Vec<u64> = {
        let docs = state.mesh_docs();
        (docs.iter())
            .filter(|(_, d)| d.archive_id == archive_id)
            .map(|(id, _)| *id)
            .collect()
    };
    (ids.into_iter())
        .filter(|id| {
            look(state, *id).unwrap_or_else(|e| {
                // Its views hear of it when they next show or change it; here nobody asked.
                tracing::warn!(
                    "model document {id}: the change list was not read: {}",
                    e.message
                );
                false
            })
        })
        .filter_map(|id| answer(state, id).ok())
        .collect()
}

/// Opens the document of entry `entry` of the client `archive_id` for the view `holder`: the one the file has
/// already, or a new one on the file as the change list has it.
pub(crate) fn open(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    holder: &str,
) -> CommandResult<MeshDocView> {
    if holder.is_empty() || holder.len() > MOST_HOLDER {
        return Err(refuse("A view names itself to open a model document"));
    }
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    if reader_of(&title) != Some(Reader::Item) {
        return Err(refuse(format!(
            "{title} is no .3DO item mesh: move, turn and UV steps are made on those. Nothing was opened."
        )));
    }
    let held_now = |docs: &mut std::collections::HashMap<u64, MeshDoc>| {
        let (id, d) = (docs.iter_mut()).find(|(_, d)| d.of(&archive, archive_id, entry))?;
        d.holders.insert(holder.to_owned());
        Some(*id)
    };
    // The documents are let go before the look: it reads the change list, then locks them itself.
    let held = held_now(&mut state.mesh_docs());
    if let Some(id) = held {
        // It says what it knows when the list does not read now: the view is open either way.
        if let Err(e) = look(state, id) {
            tracing::warn!(
                "model document {id}: the change list was not read: {}",
                e.message
            );
        }
        return answer(state, id);
    }
    let bytes = bytes_now(state, archive_id, entry)?;
    let counts = convert::item_counts(&bytes)?;
    let mut docs = state.mesh_docs();
    // Documents of a client that closed or was read again are no file's any more.
    docs.retain(|_, d| d.archive.strong_count() > 0);
    // Another view may have opened it while the file was read: its document is the one.
    let id = match held_now(&mut docs) {
        Some(id) => id,
        None => {
            // The client may have closed meanwhile: its documents were dropped then, and none is added after.
            if !(state.archive(archive_id)).is_ok_and(|now| Arc::ptr_eq(&now, &archive)) {
                return Err(CommandError::not_found(
                    "This client was closed: no model document was opened.",
                ));
            }
            let id = state.next_id();
            let mut doc = MeshDoc::new(archive_id, &archive, entry, bytes, counts);
            doc.holders.insert(holder.to_owned());
            docs.insert(id, doc);
            id
        }
    };
    Ok(docs.get(&id).ok_or_else(|| not_open(id))?.view(id))
}

/// [`open`] for the file `path` of the client, as a row names it.
pub(crate) fn open_path(
    state: &AppState,
    archive_id: u64,
    path: &str,
    holder: &str,
) -> CommandResult<MeshDocView> {
    let archive = state.archive(archive_id)?;
    let entry = super::row_files::entry_now(state, &archive, path)
        .ok_or_else(|| CommandError::not_found(format!("{path} is not in this client")))?;
    open(state, archive_id, entry, holder)
}

/// Shows `edit` on the document `id` without making it; `None`, or an edit of nothing, shows the steps alone.
/// Refused, the document shows what it showed.
pub(crate) fn preview(
    state: &AppState,
    id: u64,
    edit: Option<Reshape>,
) -> CommandResult<MeshDocView> {
    // Before anything is shown: a document with no step shows the file the list has now.
    look(state, id)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let edit = edit.filter(|e| *e != Reshape::default());
    if edit != d.preview {
        let shown = match &edit {
            Some(e) => Arc::new(convert::reshape(&d.now, e)?.bytes),
            None => Arc::clone(&d.now),
        };
        d.shown = shown;
        d.preview = edit;
        d.revision += 1;
    }
    Ok(d.view(id))
}

/// Makes `edit` the document's next step: the steps undone before it can no longer be made again. The preview goes:
/// the step is what was shown.
pub(crate) fn apply(state: &AppState, id: u64, edit: Reshape) -> CommandResult<MeshDocView> {
    if edit == Reshape::default() {
        return Err(refuse("This edit changes nothing: no step was added."));
    }
    // Before the first step is made: it is made on the file the list has now.
    look(state, id)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.done >= MOST_STEPS {
        return Err(refuse(format!(
            "This document has {MOST_STEPS} steps, the most it keeps. Add it to the change list, then start it \
             over (it keeps what the list has) to go on. No step was added."
        )));
    }
    let made = convert::reshape(&d.now, &edit)?;
    if made.bytes == *d.now {
        return Err(refuse(
            "This edit changes no byte of the mesh: no step was added.",
        ));
    }
    d.steps.truncate(d.done);
    d.steps.push(edit);
    d.done += 1;
    d.set(made.bytes, None);
    d.notes = made.notes;
    Ok(d.view(id))
}

/// Takes the last step in effect back: the mesh is made again from the first one, so it is the bytes it was. What is
/// previewed stays shown.
pub(crate) fn undo(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.done == 0 {
        return Err(refuse("This document has no step to undo."));
    }
    let bytes = made(&d.original, &d.steps[..d.done - 1])?;
    d.done -= 1;
    d.set(bytes, d.preview);
    d.notes = vec![format!("Undone: {}.", words(&d.steps[d.done]))];
    Ok(d.view(id))
}

/// Makes the step last undone again. What is previewed stays shown.
pub(crate) fn redo(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let Some(step) = d.steps.get(d.done).copied() else {
        return Err(refuse("This document has no undone step to make again."));
    };
    let bytes = convert::reshape(&d.now, &step)?.bytes;
    d.done += 1;
    d.set(bytes, d.preview);
    d.notes = vec![format!("Made again: {}.", words(&step))];
    Ok(d.view(id))
}

/// Starts the document over on the file as the change list has it: its steps and its preview go.
pub(crate) fn start_over(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    let at = place(state, id)?;
    let bytes = bytes_now(state, at.archive_id, at.entry)?;
    let counts = convert::item_counts(&bytes)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    // A step made while the file was read would go unasked, and a file put into the list meanwhile is not this one.
    if d.revision != at.revision || d.listed != at.listed {
        return Err(refuse(
            "The document changed while its file was read: it was not started over. Start it over again.",
        ));
    }
    let gone = d.steps.len();
    d.start(bytes, counts, None);
    d.notes = vec![match gone {
        0 => "The document shows the file as the change list has it.".to_owned(),
        1 => "Its one step is gone: the document shows the file as the change list has it."
            .to_owned(),
        n => format!(
            "Its {n} steps are gone: the document shows the file as the change list has it."
        ),
    }];
    Ok(d.view(id))
}

/// What [`stage`] answers: the document (none: its last view closed meanwhile), and the client's change list with its
/// new Replace.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshStaged {
    pub doc: Option<MeshDocView>,
    pub client: ClientChanges,
}

/// Puts the document's mesh, its steps in effect made and no preview, into its client's change list as one Replace of
/// the file. Refused when the file there is no longer the one the steps were made on; refused, nothing is staged.
pub(crate) fn stage(state: &AppState, id: u64, seen: &str) -> CommandResult<MeshStaged> {
    let Place {
        archive_id, entry, ..
    } = place(state, id)?;
    let archive = changes::client_seen(state, archive_id, seen)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, archive_id, seen)?;
    // The list is held from here on: what the document has now is what goes in, whatever a view does meanwhile.
    let (listed, now, now_sha, done, previewing, title) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (
            d.listed,
            Arc::clone(&d.now),
            d.now_sha,
            d.done,
            d.preview.is_some(),
            d.title.clone(),
        )
    };
    let was = sha256(&bytes_now(state, archive_id, entry)?);
    if was == now_sha {
        // However it came there: the document's mesh is in the list, and it says so from now on.
        if let Some(d) = state.mesh_docs().get_mut(&id) {
            d.listed = now_sha;
            d.stale = false;
        }
        return Err(refuse(format!(
            "The change list has {title} as this document has it: nothing was added."
        )));
    }
    if was != listed {
        if let Some(d) = state.mesh_docs().get_mut(&id) {
            d.stale = true;
        }
        return Err(refuse(format!(
            "{title} in the change list is not the file these steps were made on any more (the list replaced it or \
             took a replacement back). Nothing was added: Save as gives the steps as a new file, and Start over \
             reads the file as it is now."
        )));
    }
    let client = super::own_format::replace_in_list(&work, &archive, archive_id, entry, &now)?;
    // The Replace is in the list: nothing after it fails the answer.
    let mut docs = state.mesh_docs();
    let doc = docs.get_mut(&id).map(|d| {
        d.listed = now_sha;
        d.stale = false;
        d.notes = vec![format!(
            "{title} is in the client's change list with {} made; data.sah and data.saf get it when you save the \
             list.{}",
            match done {
                0 => "no step".to_owned(),
                1 => "its one step".to_owned(),
                n => format!("its {n} steps"),
            },
            if previewing {
                " The preview shown is not in it."
            } else {
                ""
            }
        )];
        d.view(id)
    });
    Ok(MeshStaged { doc, client })
}

/// Saves the document's mesh, its steps in effect made and no preview, as the new file `target`, never into a client.
pub(crate) fn save_as(state: &AppState, id: u64, target: &Path) -> CommandResult<Vec<String>> {
    super::convert::new_file_only(state, target)?;
    let (now, done, previewing) = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        (Arc::clone(&d.now), d.done, d.preview.is_some())
    };
    crate::file_io::write_new(target, &now)?;
    tracing::info!("mesh document saved as a new file: {}", target.display());
    let mut notes = vec![match done {
        0 => "The file is the mesh with no step made: the document has none in effect.".to_owned(),
        1 => "The file has the document's one step made.".to_owned(),
        n => format!("The file has the document's {n} steps made."),
    }];
    if previewing {
        notes.push("The preview shown is not in the file.".to_owned());
    }
    Ok(notes)
}

/// The view `holder` is gone: a document no view has open goes, with its steps. One other views still have shows
/// its steps alone from now on (the preview was the closing view's; another view's is asked for again when that
/// view is shown). Answers those documents.
pub(crate) fn release(state: &AppState, holder: &str) -> Vec<MeshDocView> {
    let mut left = Vec::new();
    state.mesh_docs().retain(|id, d| {
        if d.holders.remove(holder) && !d.holders.is_empty() {
            if d.preview.take().is_some() {
                d.shown = Arc::clone(&d.now);
                d.revision += 1;
            }
            left.push(d.view(*id));
        }
        !d.holders.is_empty()
    });
    left
}

/// Tells every view what the document `doc` is now: what it shows (`revision`), whether closing its views would lose
/// steps, and who has it open.
fn tell(app: &AppHandle, doc: &MeshDocView) {
    #[derive(Clone, Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Changed<'a> {
        doc_id: u64,
        archive_id: u64,
        entry: usize,
        revision: u64,
        changed: bool,
        stale: bool,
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
            holders: &doc.holders,
        },
    );
}

/// Runs `change` on the app state and tells the views of the document it answers with. Refused, the document
/// `doc_id` is told as it is all the same: a refusal can come after a look at the change list changed what the
/// document says, and its views must not go on showing what it said before.
async fn changed(
    app: AppHandle,
    doc_id: Option<u64>,
    change: impl FnOnce(&AppState) -> CommandResult<MeshDocView> + Send + 'static,
) -> CommandResult<MeshDocView> {
    match on_state(&app, change).await {
        Ok(doc) => {
            tell(&app, &doc);
            Ok(doc)
        }
        Err(refused) => {
            tell_as_it_is(&app, doc_id).await;
            Err(refused)
        }
    }
}

/// Tells the views of the document `doc_id` what it is now, if it is still open.
async fn tell_as_it_is(app: &AppHandle, doc_id: Option<u64>) {
    let Some(id) = doc_id else { return };
    if let Ok(doc) = on_state(app, move |state| answer(state, id)).await {
        tell(app, &doc);
    }
}

/// The document of the item mesh at `entry` of the client `archive_id`, or of its file `path` as a row names it,
/// opened for the view `holder`.
#[tauri::command]
pub async fn mesh_doc_open(
    app: AppHandle,
    archive_id: u64,
    entry: Option<usize>,
    path: Option<String>,
    holder: String,
) -> CommandResult<MeshDocView> {
    changed(app, None, move |state| match (entry, path) {
        (Some(entry), None) => open(state, archive_id, entry, &holder),
        (None, Some(path)) => open_path(state, archive_id, &path, &holder),
        _ => Err(refuse("Give the file's entry or its path, and one only")),
    })
    .await
}

/// The document `doc_id` as it is now.
#[tauri::command]
pub async fn mesh_doc_view(app: AppHandle, doc_id: u64) -> CommandResult<MeshDocView> {
    let (doc, moved) = on_state(&app, move |state| {
        let moved = look(state, doc_id)?;
        Ok((answer(state, doc_id)?, moved))
    })
    .await?;
    // Only a look that changed it is told: a view that asks because it was told is not told again.
    if moved {
        tell(&app, &doc);
    }
    Ok(doc)
}

/// The documents of the client `archive_id` look at its change list, which changed: those that say something else now.
#[tauri::command]
pub async fn mesh_doc_look(app: AppHandle, archive_id: u64) -> CommandResult<Vec<MeshDocView>> {
    let moved = on_state(&app, move |state| Ok(look_all(state, archive_id))).await?;
    for doc in &moved {
        tell(&app, doc);
    }
    Ok(moved)
}

/// Shows `edit` on the document without making it; none shows the steps alone.
#[tauri::command]
pub async fn mesh_doc_preview(
    app: AppHandle,
    doc_id: u64,
    edit: Option<ReshapeAsked>,
) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| {
        preview(state, doc_id, edit.map(Reshape::from))
    })
    .await
}

/// Makes `edit` the document's next step.
#[tauri::command]
pub async fn mesh_doc_apply(
    app: AppHandle,
    doc_id: u64,
    edit: ReshapeAsked,
) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| {
        apply(state, doc_id, edit.into())
    })
    .await
}

#[tauri::command]
pub async fn mesh_doc_undo(app: AppHandle, doc_id: u64) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| undo(state, doc_id)).await
}

#[tauri::command]
pub async fn mesh_doc_redo(app: AppHandle, doc_id: u64) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| redo(state, doc_id)).await
}

/// Starts the document over on the file as the change list has it.
#[tauri::command]
pub async fn mesh_doc_start_over(app: AppHandle, doc_id: u64) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| start_over(state, doc_id)).await
}

/// Puts the document's mesh into its client's change list; `seen`: the client as the page saw it.
#[tauri::command]
pub async fn mesh_doc_stage(
    app: AppHandle,
    doc_id: u64,
    seen: String,
) -> CommandResult<MeshStaged> {
    match on_state(&app, move |state| stage(state, doc_id, &seen)).await {
        Ok(staged) => {
            if let Some(doc) = &staged.doc {
                tell(&app, doc);
            }
            Ok(staged)
        }
        Err(refused) => {
            tell_as_it_is(&app, Some(doc_id)).await;
            Err(refused)
        }
    }
}

/// Saves the document's mesh as the new file `target`.
#[tauri::command]
pub async fn mesh_doc_save_as(
    app: AppHandle,
    doc_id: u64,
    target: PathBuf,
) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| save_as(state, doc_id, &target)).await
}

/// The view `holder` closed.
#[tauri::command]
pub async fn mesh_doc_release(app: AppHandle, holder: String) -> CommandResult<()> {
    let left = on_state(&app, move |state| Ok(release(state, &holder))).await?;
    for doc in &left {
        tell(&app, doc);
    }
    Ok(())
}

#[cfg(test)]
#[path = "mesh_doc_tests.rs"]
mod tests;
