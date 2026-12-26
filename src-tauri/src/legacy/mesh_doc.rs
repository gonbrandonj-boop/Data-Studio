//! One editable document of an item mesh (`.3DO`) or a character mesh (`.3DC`), shared by every view of the file.
//!
//! The document keeps the file's bytes as its client's change list had them when its steps began (`original`), the
//! edits made since, in order (`steps`), how many of them are in effect (`done`: the rest can be made again) and a
//! preview: an edit that is shown and not made. Every view of the file, its own tab or a table row drawn from it,
//! reads the mesh through the document ([`shown`]), so all of them show the same thing. What goes into the change
//! list or into a new file is the steps in effect, never the preview.
//!
//! What names what: an item mesh is one part. Its vertices and triangles are named by their place in the file
//! ([`ItemCounts`]). A step of the first kind moves or turns positions and normals and changes UVs, and changes no
//! count; a step of the second kind takes the whole mesh from a model file ([`replace_from`]), so the counts after
//! it are that file's, and those before it come back with Undo. The file has no bones, no material of its own (the
//! row that draws it names its texture) and no clips; its vertex frames move with its vertices, and a mesh taken
//! from a model file has none. A step of the third kind edits points and faces ([`editing`]): those are named by ids
//! of the source mesh the file is read as, which the document carries from its first such step on, and the file is
//! written from that mesh after each. A character mesh has steps of the third kind only.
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
use studio_formats::edit::ops::Op;
use studio_formats::edit::{EditMesh, Kind};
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
/// The most bytes of meshes taken from model files a document keeps among its steps.
const MOST_TAKEN: usize = 64 * 1024 * 1024;

/// One step of a document.
#[derive(Debug, Clone)]
enum Step {
    /// Positions, normals and UVs moved: no count changes.
    Reshape(Reshape),
    /// The whole mesh taken from a model file.
    Replace(Arc<Taken>),
    /// Points and faces of the source mesh edited, each named by its id there.
    Edit(Arc<Op>),
}

/// A mesh taken from a model file.
#[derive(Debug)]
struct Taken {
    bytes: Vec<u8>,
    /// The model file's name, without its folders.
    from: String,
    counts: ItemCounts,
}

/// A mesh's vertices and triangles in words: "3 vertices, 1 triangle".
fn sized(counts: &ItemCounts) -> String {
    let some = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    format!(
        "{}, {}",
        some(counts.vertices, "vertex", "vertices"),
        some(counts.triangles, "triangle", "triangles")
    )
}

impl Step {
    fn words(&self) -> String {
        match self {
            Step::Reshape(edit) => words(edit),
            Step::Replace(taken) => {
                format!("Replaced from {}: {}", taken.from, sized(&taken.counts))
            }
            Step::Edit(op) => op.words(),
        }
    }

    /// `at` with the step made.
    fn on(&self, kind: Kind, at: Made) -> CommandResult<Made> {
        Ok(match self {
            Step::Reshape(edit) => {
                let made = convert::reshape(&at.bytes, edit)?;
                // The source mesh keeps its ids and reads its numbers again where its corners lie in the file.
                let mesh = match at.mesh {
                    Some(mut mesh) => {
                        studio_formats::edit::file::follow(&mut mesh, &made.bytes)?.then_some(mesh)
                    }
                    None => None,
                };
                Made {
                    bytes: made.bytes,
                    mesh,
                    notes: made.notes,
                }
            }
            Step::Replace(taken) => Made {
                bytes: taken.bytes.clone(),
                mesh: None,
                notes: Vec::new(),
            },
            Step::Edit(op) => editing::edited(kind, at, op)?.0,
        })
    }
}

/// A mesh along its steps: the file, and from the first edit of its points and faces on the source mesh whose ids
/// those edits name. A mesh taken from a model file starts without one again, so that the same steps made anew from
/// the first file give the same ids.
pub(crate) struct Made {
    pub(crate) bytes: Vec<u8>,
    pub(crate) mesh: Option<EditMesh>,
    /// What the last step said of what it made.
    pub(crate) notes: Vec<String>,
}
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
    kind: Kind,
    /// The one part's vertices, triangles and vertex frames with the steps in effect, and a character mesh's bones.
    counts: ItemCounts,
    bones: usize,
    /// The file as the change list had it when the steps began.
    original: Arc<Vec<u8>>,
    /// The SHA-256 of the file as the change list holds it for this document: the original's, then that of what the
    /// document last put there.
    listed: [u8; 32],
    steps: Vec<Step>,
    /// How many of the steps are in effect.
    done: usize,
    preview: Option<Reshape>,
    /// The original with the steps in effect made, and its SHA-256.
    now: Arc<Vec<u8>>,
    now_sha: [u8; 32],
    /// The source mesh of `now`, once a step in effect edited points or faces ([`Made`]).
    mesh: Option<Arc<EditMesh>>,
    /// One more whenever the ids of points and faces start anew: a mesh taken from a model file, made or taken back,
    /// and the document started again.
    ids: u64,
    /// Where its steps are kept on disk and under what name ([`keep`]); none in a studio without a profile.
    keep_in: Option<PathBuf>,
    keep_key: String,
    kept: Option<keep::Keeper>,
    /// Why its steps are not kept on disk, when they are not.
    unkept: Option<String>,
    /// The steps a studio that stopped left of this file.
    found: Vec<keep::KeptFound>,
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
    /// Why its last look at the change list failed, in the words it shows; none when it looked.
    unchecked: Option<String>,
}

/// A document as its views show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshDocView {
    pub doc_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    /// An item mesh or a character mesh.
    pub kind: Kind,
    /// The bones a character mesh's points are weighted to; 0 for an item mesh.
    pub bones: usize,
    /// One more whenever the ids of points and faces start anew: a selection made before means nothing after.
    pub ids: u64,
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
    /// The steps a studio that stopped left of this file: brought back or discarded when asked, never unasked.
    pub kept: Vec<keep::KeptFound>,
    /// Why this document's steps are not kept on disk, when they are not.
    pub unkept: Option<String>,
    /// Why the last look at the change list failed, when it did: `changed` and `stale` are then what the document
    /// knew before, and nothing of it goes into the list until a look worked.
    pub unchecked: Option<String>,
}

/// A step in words: only what it changes.
pub(crate) fn words(edit: &Reshape) -> String {
    edit.words()
}

/// `original` with `steps` made, one after the other.
fn made(kind: Kind, original: &[u8], steps: &[Step]) -> CommandResult<Made> {
    let mut at = Made {
        bytes: original.to_vec(),
        mesh: None,
        notes: Vec::new(),
    };
    for step in steps {
        at = step.on(kind, at)?;
    }
    Ok(at)
}

/// The counts of the mesh `bytes` of kind `kind` and the bones of its palette, read as the client's reader takes it.
fn counts_of(kind: Kind, bytes: &[u8]) -> CommandResult<(ItemCounts, usize)> {
    Ok(match kind {
        Kind::Item => (convert::item_counts(bytes)?, 0),
        Kind::Character => {
            let c = studio_formats::edit::file::counts(kind, bytes)?;
            let counts = ItemCounts {
                vertices: c.vertices,
                triangles: c.triangles,
                frames: c.frames,
            };
            (counts, c.bones)
        }
    })
}

/// What a file of kind `kind` is called.
fn called(kind: Kind) -> &'static str {
    match kind {
        Kind::Item => "item mesh",
        Kind::Character => "character mesh",
    }
}

impl MeshDoc {
    fn new(
        archive_id: u64,
        archive: &Arc<OpenArchive>,
        entry: usize,
        kind: Kind,
        bytes: Vec<u8>,
        (counts, bones): (ItemCounts, usize),
    ) -> Self {
        let sha = sha256(&bytes);
        let original = Arc::new(bytes);
        Self {
            archive_id,
            archive: Arc::downgrade(archive),
            entry,
            title: archive.pack.display_name(entry),
            kind,
            counts,
            bones,
            listed: sha,
            steps: Vec::new(),
            done: 0,
            preview: None,
            now: Arc::clone(&original),
            now_sha: sha,
            mesh: None,
            ids: 0,
            keep_in: None,
            keep_key: String::new(),
            kept: None,
            unkept: None,
            found: Vec::new(),
            shown: Arc::clone(&original),
            original,
            revision: 0,
            holders: BTreeSet::new(),
            notes: Vec::new(),
            stale: false,
            unchecked: None,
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

    /// The mesh as it is now, for a step to be made on.
    fn at(&self) -> Made {
        Made {
            bytes: self.now.to_vec(),
            mesh: self.mesh.as_deref().cloned(),
            notes: Vec::new(),
        }
    }

    /// The mesh is `made` now. `preview` stays shown on it when it can be made there.
    fn set(&mut self, made: Made, preview: Option<Reshape>) {
        let bytes = made.bytes;
        match counts_of(self.kind, &bytes) {
            Ok((counts, bones)) => (self.counts, self.bones) = (counts, bones),
            // Every step reads what it made again before it answers: this is a mesh the studio wrote and cannot count.
            Err(e) => tracing::warn!("{}: its mesh was not counted: {}", self.title, e.message),
        }
        self.mesh = made.mesh.map(Arc::new);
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
    fn start(&mut self, bytes: Vec<u8>, preview: Option<Reshape>) {
        self.original = Arc::new(bytes.clone());
        self.steps.clear();
        self.done = 0;
        self.keep_nothing();
        self.ids += 1;
        let made = Made {
            bytes,
            mesh: None,
            notes: Vec::new(),
        };
        self.set(made, preview);
        self.listed = self.now_sha;
        self.stale = false;
        // What a stopped studio left is said against the file the document is on now.
        self.found = keep::found(self);
    }

    /// Refused for a character mesh: the steps that move, turn or take the whole mesh at once are an item mesh's.
    fn whole_mesh_steps(&self) -> CommandResult<()> {
        match self.kind {
            Kind::Item => Ok(()),
            Kind::Character => Err(refuse(format!(
                "{} is a character mesh: the steps on a whole mesh at once (move, turn, UVs, a mesh from a model \
                 file) are made on item meshes. Its points and faces are edited where they are selected. Nothing \
                 changed.",
                self.title
            ))),
        }
    }

    /// The counts of the mesh with the steps in effect.
    fn counts_now(&self) -> ItemCounts {
        self.counts
    }

    fn view(&self, id: u64) -> MeshDocView {
        let counts = self.counts_now();
        MeshDocView {
            doc_id: id,
            archive_id: self.archive_id,
            entry: self.entry,
            title: self.title.clone(),
            kind: self.kind,
            bones: self.bones,
            ids: self.ids,
            revision: self.revision,
            vertices: counts.vertices,
            triangles: counts.triangles,
            frames: counts.frames,
            steps: self.steps.iter().map(Step::words).collect(),
            done: self.done,
            preview: self.preview.as_ref().map(words),
            changed: self.changed(),
            stale: self.stale,
            notes: self.notes.clone(),
            views: self.holders.len(),
            holders: self.holders.iter().cloned().collect(),
            most_steps: MOST_STEPS,
            kept: self.found.clone(),
            unkept: self.unkept.clone(),
            unchecked: self.unchecked.clone(),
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

impl MeshDoc {
    /// Its steps, for the question a closing studio asks.
    pub(crate) fn steps_made(&self) -> usize {
        self.steps.len()
    }

    /// Its own kept project is removed: the steps are discarded on purpose.
    pub(crate) fn discard_kept_own(&mut self) -> Result<(), String> {
        let done = self.discard_own();
        self.unkept = Some(super::clip_doc::DISCARDED_FOR_CLOSING.to_owned());
        done
    }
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
///
/// A look that fails is kept in the document, which shows why ([`super::list_look`]); the next one that works takes
/// that away again. Failed, the document is as it was.
pub(crate) fn look(state: &AppState, id: u64) -> CommandResult<bool> {
    let looked = look_now(state, id);
    let mut docs = state.mesh_docs();
    let Some(d) = docs.get_mut(&id) else {
        return looked;
    };
    match looked {
        Ok(moved) => Ok(d.unchecked.take().is_some() || moved),
        Err(e) => {
            d.unchecked = Some(super::list_look::unchecked(&d.title, &e.message));
            Err(e)
        }
    }
}

/// [`look`] for a view that is shown whether the list reads or not: true when what the document says changed, a
/// look that failed for another reason than before among it.
pub(crate) fn look_said(state: &AppState, id: u64) -> bool {
    let unchecked = |state: &AppState| state.mesh_docs().get(&id).and_then(|d| d.unchecked.clone());
    let was = unchecked(state);
    let moved = look(state, id).unwrap_or_else(|e| {
        tracing::warn!(
            "model document {id}: the change list was not read: {}",
            e.message
        );
        false
    });
    moved || was != unchecked(state)
}

fn look_now(state: &AppState, id: u64) -> CommandResult<bool> {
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
        d.keep_listed();
        return Ok(true);
    }
    if d.done == 0 {
        // Refused, the document says why nothing can be shown or made on it; it is as it was.
        counts_of(d.kind, &in_list).map_err(|e| {
            refuse(format!(
                "{} in the change list is no {} any more ({}): nothing can be made on it here.",
                d.title,
                called(d.kind),
                e.message
            ))
        })?;
        let gone = d.steps.len();
        let preview = d.preview.take();
        d.start(in_list, preview);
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
        // One whose look failed says so from now on: its views are told like those of any other change.
        .filter(|id| look_said(state, *id))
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
    let kind = match reader_of(&title) {
        Some(Reader::Item) => Kind::Item,
        Some(Reader::Character) => Kind::Character,
        _ => {
            return Err(refuse(format!(
                "{title} is no .3DO item mesh and no .3DC character mesh: a model document is one of those. Nothing \
                 was opened."
            )));
        }
    };
    let held_now = |docs: &mut std::collections::HashMap<u64, MeshDoc>| {
        let (id, d) = (docs.iter_mut()).find(|(_, d)| d.of(&archive, archive_id, entry))?;
        d.holders.insert(holder.to_owned());
        Some(*id)
    };
    // The documents are let go before the look: it reads the change list, then locks them itself.
    let held = held_now(&mut state.mesh_docs());
    if let Some(id) = held {
        // It says what it knows, and that it could not look, when the list does not read now: the view is open
        // either way.
        look_said(state, id);
        return answer(state, id);
    }
    let bytes = bytes_now(state, archive_id, entry)?;
    let counts = counts_of(kind, &bytes)?;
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
            let mut doc = MeshDoc::new(archive_id, &archive, entry, kind, bytes, counts);
            doc.keep_in = keep::dir(state);
            doc.keep_key = keep::key(&archive, &title);
            doc.found = keep::found(&doc);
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
    if edit.is_some() {
        d.whole_mesh_steps()?;
    }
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
    d.whole_mesh_steps()?;
    let step = Step::Reshape(edit);
    let mut made = step.on(d.kind, d.at())?;
    if made.bytes == *d.now {
        return Err(refuse(
            "This edit changes no byte of the mesh: no step was added.",
        ));
    }
    d.steps.truncate(d.done);
    d.steps.push(step);
    d.done += 1;
    d.notes = std::mem::take(&mut made.notes);
    d.set(made, None);
    d.keep_step();
    Ok(d.view(id))
}

/// Makes the mesh of the model file `source` the document's next step: the whole mesh is that file's from then on,
/// and Undo gives the one before back with its steps. A `.glb` is read as it is and an `.fbx` in the jailed child
/// ([`super::glb_replace::item_mesh`]); nothing goes into the change list until the document is added to it. The
/// steps undone before it can no longer be made again, and the preview goes. Refused, the document is as it was.
pub(crate) fn replace_from(state: &AppState, id: u64, source: &Path) -> CommandResult<MeshDocView> {
    // Before the step is made: it is made in a document that shows the file the list has now.
    look(state, id)?;
    let at = place(state, id)?;
    let title = {
        let docs = state.mesh_docs();
        let d = docs.get(&id).ok_or_else(|| not_open(id))?;
        d.whole_mesh_steps()?;
        d.title.clone()
    };
    let from = source.file_name().map_or_else(
        || "a model file".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    // Read and made before the documents are locked: a large file, and an .fbx in its child, take their time.
    let taken = super::glb_replace::item_mesh(state, &title, source).map_err(|mut e| {
        e.message = format!(
            "{from} was not taken as the mesh of {title}: {}. The model is as it was.",
            e.message.trim_end_matches('.')
        );
        e
    })?;
    // What was made is read again as the client reads it, before it is a step.
    let counts = convert::item_counts(&taken.bytes).map_err(|e| {
        refuse(format!(
            "The model file does not give an item mesh the studio reads back ({e}): nothing was replaced."
        ))
    })?;
    // The file may have taken its time: a document with no step starts again on what the list holds by now, and that
    // is then another document than the one the step was asked for (refused below, by its revision).
    look(state, id)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    if d.revision != at.revision || d.listed != at.listed {
        return Err(refuse(
            "The document changed while the model file was read: nothing was replaced. Replace it again.",
        ));
    }
    if d.done >= MOST_STEPS {
        return Err(refuse(format!(
            "This document has {MOST_STEPS} steps, the most it keeps. Add it to the change list, then start it \
             over (it keeps what the list has) to go on. Nothing was replaced."
        )));
    }
    if taken.bytes == *d.now {
        return Err(refuse(
            "The model file gives the mesh as the document has it: no step was added.",
        ));
    }
    let kept: usize = (d.steps[..d.done].iter())
        .map(|s| match s {
            Step::Replace(t) => t.bytes.len(),
            Step::Reshape(_) | Step::Edit(_) => 0,
        })
        .sum();
    if kept.saturating_add(taken.bytes.len()) > MOST_TAKEN {
        return Err(refuse(format!(
            "This document already keeps {kept} bytes of meshes taken from model files, and keeps at most \
             {MOST_TAKEN}. Add it to the change list, then start it over to go on. Nothing was replaced."
        )));
    }
    let frames = d.counts_now().frames;
    let mut notes = vec![format!(
        "{title} is the mesh of {from} in this document now: {}. It is not in the change list until you add it; \
         Undo gives the mesh before back.",
        sized(&counts)
    )];
    if frames > 0 {
        notes.push(format!(
            "{title} had {frames} vertex {} that moved it: a mesh taken from a model file stands still. Undo gives {} \
             back.",
            if frames == 1 { "frame" } else { "frames" },
            if frames == 1 { "it" } else { "them" },
        ));
    }
    notes.extend(taken.notes);
    d.steps.truncate(d.done);
    d.steps.push(Step::Replace(Arc::new(Taken {
        bytes: taken.bytes.clone(),
        from,
        counts,
    })));
    d.done += 1;
    d.ids += 1;
    let made = Made {
        bytes: taken.bytes,
        mesh: None,
        notes: Vec::new(),
    };
    d.set(made, None);
    d.keep_step();
    d.notes = notes;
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
    let before = made(d.kind, &d.original, &d.steps[..d.done - 1])?;
    d.done -= 1;
    if matches!(d.steps[d.done], Step::Replace(_)) {
        d.ids += 1;
    }
    d.set(before, d.preview);
    d.keep_done();
    d.notes = vec![format!("Undone: {}.", d.steps[d.done].words())];
    Ok(d.view(id))
}

/// Makes the step last undone again. What is previewed stays shown.
pub(crate) fn redo(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    let Some(step) = d.steps.get(d.done).cloned() else {
        return Err(refuse("This document has no undone step to make again."));
    };
    let again = step.on(d.kind, d.at())?;
    d.done += 1;
    if matches!(step, Step::Replace(_)) {
        d.ids += 1;
    }
    d.set(again, d.preview);
    d.keep_done();
    d.notes = vec![format!("Made again: {}.", step.words())];
    Ok(d.view(id))
}

/// Starts the document over on the file as the change list has it: its steps and its preview go.
pub(crate) fn start_over(state: &AppState, id: u64) -> CommandResult<MeshDocView> {
    let at = place(state, id)?;
    let bytes = bytes_now(state, at.archive_id, at.entry)?;
    let mut docs = state.mesh_docs();
    let d = docs.get_mut(&id).ok_or_else(|| not_open(id))?;
    counts_of(d.kind, &bytes)?;
    // A step made while the file was read would go unasked, and a file put into the list meanwhile is not this one.
    if d.revision != at.revision || d.listed != at.listed {
        return Err(refuse(
            "The document changed while its file was read: it was not started over. Start it over again.",
        ));
    }
    let gone = d.steps.len();
    d.start(bytes, None);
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
    // A document goes into the list only after it looked at it: one whose last look failed looks again here.
    let unchecked =
        (state.mesh_docs().get(&id)).and_then(|d| d.unchecked.as_ref().map(|_| d.title.clone()));
    if let Some(title) = unchecked
        && let Err(e) = look(state, id)
    {
        return Err(refuse(super::list_look::not_staged(&title, &e.message)));
    }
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
    let was = match bytes_now(state, archive_id, entry) {
        Ok(in_list) => sha256(&in_list),
        Err(e) => {
            // The list stopped reading between the look and here: the document says so, and nothing was added.
            if let Some(d) = state.mesh_docs().get_mut(&id) {
                d.unchecked = Some(super::list_look::unchecked(&title, &e.message));
            }
            return Err(refuse(super::list_look::not_staged(&title, &e.message)));
        }
    };
    if was == now_sha {
        // However it came there: the document's mesh is in the list, and it says so from now on.
        if let Some(d) = state.mesh_docs().get_mut(&id) {
            d.listed = now_sha;
            d.stale = false;
            d.keep_listed();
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
        // Kept with the steps: a studio that opens this file after a stop finds the Replace in the list, and tells
        // the steps made after it by that.
        d.keep_listed();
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

/// The document of the item or character mesh at `entry` of the client `archive_id`, or of its file `path` as a row names it,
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
        // A look that failed is said in the document: the view gets it either way.
        let moved = look_said(state, doc_id);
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
    // The client's clips and painted pictures look too: their steps go into the same list.
    super::clip_doc::look_all(&app, archive_id).await?;
    super::paint_doc::look_all(&app, archive_id).await?;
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

/// Makes the mesh of the model file `source` (a `.glb`, `.gltf`, `.fbx` or `.obj`) the document's next step.
#[tauri::command]
pub async fn mesh_doc_replace_from(
    app: AppHandle,
    doc_id: u64,
    source: PathBuf,
) -> CommandResult<MeshDocView> {
    changed(app, Some(doc_id), move |state| {
        replace_from(state, doc_id, &source)
    })
    .await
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

#[path = "mesh_doc_edit.rs"]
pub(crate) mod editing;
#[path = "mesh_doc_keep.rs"]
pub(crate) mod keep;

#[cfg(test)]
#[path = "mesh_doc_tests.rs"]
mod tests;
