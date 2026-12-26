//! A scene being built: a model's source project open in the studio.
//!
//! The document is the history of a scene (`studio_formats::scene::history`): every step made on it, undo, redo and
//! named checkpoints. It belongs to no client. It is saved as a `.shmodel` file wherever the user says, and what the
//! game gets of it is exported as a new mesh file or linked to a row of a client (`scene_link.rs`).
//!
//! **Saving.** A project file only grows: a save adds the records made since the last one to its end
//! ([`save`]), after looking that the file is still what this document last saw there. A file somebody else changed
//! is not written to: the document says so and is saved as a new file instead. A project opened from layout 1, or
//! from a file whose end was not whole, is never written back to the file it came from ([`SceneDoc::appendable`]):
//! that file stays as it is, byte for byte, and the save makes a new one.
//!
//! **Pictures** are named by where their files lie, beside the project file where they can be
//! (`studio_formats::scene::refs`), so a project folder that is moved still finds them. A project that is saved to
//! another folder names them from there ([`rebased`]).
//!
//! **Kept steps.** While a document holds what its project file does not, its whole log is kept in a file of the
//! studio's own (`scene_doc_keep.rs`), so a studio that stops loses nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::edit::curve::Curve;
use studio_formats::edit::ops::{Op, Outcome};
use studio_formats::edit::{EditMesh, Kind, check, wire};
use studio_formats::scene::Scene;
use studio_formats::scene::history::History;
use studio_formats::scene::join::{self, Seen};
use studio_formats::scene::mesh::{MeshNow, MeshStep};
use studio_formats::scene::ops::SceneOp;
use studio_formats::scene::place::{Place, Pose, degrees_of};
use studio_formats::scene::project::{self, Head};
use studio_formats::scene::refs::{self, Found, Reference};
use studio_formats::scene::{MeshId, ObjectId, RefId};

use crate::error::{CommandError, CommandResult};
use crate::legacy::mesh_doc;
use crate::state::AppState;

#[path = "scene_doc_built.rs"]
pub(crate) mod built;
#[path = "scene_doc_cmd.rs"]
pub(crate) mod cmd;
#[path = "scene_doc_keep.rs"]
pub(crate) mod keep;

/// The layout that held one mesh and its steps.
const LAYOUT_1: u32 = studio_formats::edit::project::VERSION;
/// The largest project file the studio opens.
const MOST_FILE: u64 = 1 << 30;
/// The largest mesh or picture file a scene takes in.
const MOST_SOURCE: u64 = 64 << 20;
pub(crate) const SUFFIX: &str = ".shmodel";

pub(crate) fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

fn not_open(id: u64) -> CommandError {
    refuse(format!("scene {id} is not open: open the project again"))
}

/// The project file a document is saved to, as the document last saw it.
#[derive(Debug, Clone)]
pub(crate) struct FileAt {
    pub(crate) path: PathBuf,
    /// How many entries of the log it holds.
    pub(crate) entries: usize,
    len: u64,
    sha: [u8; 32],
}

pub struct SceneDoc {
    pub(crate) title: String,
    pub(crate) head: Head,
    pub(crate) history: History,
    pub(crate) file: Option<FileAt>,
    /// The file it was opened from when that is not one it saves to: a layout 1 project, or one whose end was not
    /// whole. Shown, never written.
    pub(crate) came_from: Option<PathBuf>,
    /// The folder its pictures are named from while it has no project file of its own: the folder of the file it
    /// was opened from, or of the project file its kept steps were last saved to. A picture named beside that file
    /// is still found there.
    pub(crate) named_from: Option<PathBuf>,
    /// The layout of the file it was opened from; 2 for a new scene.
    layout: u32,
    /// How many entries of the log the last save or the opening held.
    pub(crate) saved: usize,
    pub(crate) keeper: keep::Keeper,
    revision: u64,
    notes: Vec<String>,
    /// What the opening could not read of the file, in words.
    damage: Option<String>,
    /// A number for each mesh that changes whenever the mesh does: what a view draws is asked for again then.
    stamps: BTreeMap<MeshId, (Arc<MeshNow>, u64)>,
    next_stamp: u64,
    /// What its objects are built into by their modifiers, for the view (`scene_doc_built.rs`).
    shapes: built::Shapes,
    /// The document was closed. Whatever still waited for it when it went finds it so, and is refused.
    closed: bool,
    /// The largest project file this document is saved as: what the studio opens again ([`MOST_FILE`]).
    most_file: u64,
}

/// An open scene behind a lock of its own, so that a scene that is saving, or keeping its steps on a slow disk,
/// holds up nothing but itself.
pub struct Slot {
    doc: std::sync::Mutex<SceneDoc>,
    /// The file the scene is of, as it was named and as the disk names it: asked when a file is opened, without
    /// waiting for a scene that is busy.
    at: std::sync::Mutex<Option<(PathBuf, Option<PathBuf>)>>,
}

impl Slot {
    pub(crate) fn of(doc: SceneDoc) -> Arc<Self> {
        let slot = Self {
            doc: std::sync::Mutex::new(doc),
            at: std::sync::Mutex::new(None),
        };
        slot.noted(&slot.doc());
        Arc::new(slot)
    }

    /// The document, when no other work is on it (a poisoned lock is recovered, as for tables).
    pub(crate) fn doc(&self) -> std::sync::MutexGuard<'_, SceneDoc> {
        self.doc
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The file the document is of is remembered as it is now.
    fn noted(&self, doc: &SceneDoc) {
        let at = (doc.file.as_ref().map(|f| &f.path))
            .or(doc.came_from.as_ref())
            .map(|at| (at.clone(), std::fs::canonicalize(at).ok()));
        *self
            .at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = at;
    }

    /// Whether the scene is of the file `path` (`known`: that path as the disk names it).
    fn is_of(&self, path: &Path, known: Option<&Path>) -> bool {
        let at = self
            .at
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match &*at {
            Some((_, Some(mine))) if known.is_some() => known == Some(mine.as_path()),
            Some((named, _)) => named == path,
            None => false,
        }
    }
}

/// Every open scene, to be asked one after the other: the list of scenes is not held meanwhile.
pub(crate) fn slots(state: &AppState) -> Vec<(u64, Arc<Slot>)> {
    let mut all: Vec<(u64, Arc<Slot>)> = (state.scene_docs().iter())
        .map(|(id, slot)| (*id, Arc::clone(slot)))
        .collect();
    all.sort_by_key(|(id, _)| *id);
    all
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectView {
    pub id: ObjectId,
    pub name: String,
    pub parent: Option<ObjectId>,
    /// How deep it hangs in the tree.
    pub depth: usize,
    pub mesh: Option<MeshId>,
    pub kind: Option<Kind>,
    /// One more whenever its mesh changes.
    pub stamp: u64,
    /// The other objects that show the same mesh.
    pub linked: Vec<ObjectId>,
    pub place: Place,
    /// Its turn as degrees about X, then Y, then Z.
    pub degrees: [f32; 3],
    /// Where it stands in the scene: three rows of four.
    pub world: Pose,
    pub hidden: bool,
    pub locked: bool,
    pub exported: bool,
    pub picture: Option<RefId>,
    pub vertices: usize,
    pub triangles: usize,
    /// The vertex frames of an item mesh and the bones of a character mesh; 0 for the other kind.
    pub frames: usize,
    pub bones: usize,
    /// Where its mesh came from, in words.
    pub from: String,
    /// What is built on its mesh, in order (`studio_formats::scene::stack`).
    pub modifiers: Vec<built::ModifierView>,
    /// A curve object's curve; such an object has no mesh of its own.
    pub curve: Option<Curve>,
    /// The view draws it as its modifiers or its curve build it, not as its own mesh: one more whenever what is
    /// built changes ([`built::built`] answers it).
    pub built: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionView {
    pub id: u32,
    pub name: String,
    pub objects: Vec<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefView {
    pub id: RefId,
    pub path: String,
    pub size: u64,
    /// How many objects are drawn with it.
    pub users: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckView {
    pub id: u32,
    pub name: String,
    /// When it was made, in milliseconds since 1970.
    pub at: u64,
    pub steps: usize,
}

/// A scene as its view shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneView {
    pub doc_id: u64,
    pub title: String,
    pub revision: u64,
    /// The project file a save goes to.
    pub file: Option<String>,
    /// The file it was opened from, when a save does not go there.
    pub came_from: Option<String>,
    /// The layout of the file it was opened from.
    pub layout: u32,
    /// The document holds what its project file does not.
    pub changed: bool,
    /// Every object, as the outliner lists them.
    pub objects: Vec<ObjectView>,
    pub collections: Vec<CollectionView>,
    pub refs: Vec<RefView>,
    /// Every step in words, in order; the first `done` are in effect.
    pub steps: Vec<String>,
    pub done: usize,
    pub checkpoints: Vec<CheckView>,
    pub notes: Vec<String>,
    /// Why this document's steps are not kept on disk, when they are not.
    pub unkept: Option<String>,
    /// What the opening could not read of the file.
    pub damage: Option<String>,
}

/// A step made: the scene after it, and what the step made or left selected.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneStepped {
    pub view: SceneView,
    pub objects: Vec<ObjectId>,
    pub points: Vec<u32>,
    pub faces: Vec<u32>,
    /// What an edit of points and faces says of its own result, a line each.
    pub notes: Vec<String>,
    /// What such an edit did to the joins, the seams, the weights and the vertex frames, a line each.
    pub review: Vec<String>,
}

fn title_of(path: &Path) -> String {
    (path.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Scene".to_owned())
}

impl SceneDoc {
    fn of(state: &AppState, title: String, head: Head, history: History) -> Self {
        let saved = history.log().len();
        Self {
            title,
            head,
            history,
            file: None,
            came_from: None,
            named_from: None,
            layout: project::VERSION,
            saved,
            keeper: keep::Keeper::of(state),
            revision: 0,
            notes: Vec::new(),
            damage: None,
            stamps: BTreeMap::new(),
            next_stamp: 0,
            shapes: built::Shapes::default(),
            closed: false,
            most_file: MOST_FILE,
        }
    }

    /// The studio closes: work that still waits for the document is refused from now on.
    pub(crate) fn set_closed(&mut self) {
        self.closed = true;
    }

    /// The document holds what its project file does not.
    pub(crate) fn changed(&self) -> bool {
        self.history.log().len() != self.saved
    }

    /// How many entries of its log no project file holds.
    pub(crate) fn unsaved(&self) -> usize {
        self.history.log().len().saturating_sub(self.saved)
    }

    /// The folder pictures are named from: the project file's, and of a scene with no project file the folder of
    /// the file it came from ([`Self::named_from`]).
    fn folder(&self) -> Option<&Path> {
        match &self.file {
            Some(file) => file.path.parent(),
            None => self.named_from.as_deref(),
        }
    }

    /// The steps no project file holds are put on disk once more when they are not there: asked before the studio
    /// closes, so that what it says of them is true then.
    pub(crate) fn keep_again(&mut self) {
        if self.changed() && !self.keeper.whole() {
            self.keep();
        }
    }

    fn stamp(&mut self, id: MeshId, mesh: &Arc<MeshNow>) -> u64 {
        match self.stamps.get(&id) {
            Some((seen, stamp)) if Arc::ptr_eq(seen, mesh) => *stamp,
            _ => {
                self.next_stamp += 1;
                self.stamps.insert(id, (Arc::clone(mesh), self.next_stamp));
                self.next_stamp
            }
        }
    }

    fn objects(&mut self) -> CommandResult<Vec<ObjectView>> {
        let scene = self.history.scene().clone();
        let mut out = Vec::with_capacity(scene.objects.len());
        for (id, depth) in scene.tree() {
            let object = scene.object(id)?;
            let mut view = ObjectView {
                id,
                name: object.name.clone(),
                parent: object.parent,
                depth,
                mesh: object.mesh,
                kind: None,
                stamp: 0,
                linked: Vec::new(),
                place: object.place,
                degrees: degrees_of(object.place.turned),
                world: scene.world(id)?,
                hidden: object.hidden,
                locked: object.locked,
                exported: object.exported,
                picture: object.picture,
                vertices: 0,
                triangles: 0,
                frames: 0,
                bones: 0,
                from: String::new(),
                modifiers: (object.modifiers.iter())
                    .map(built::ModifierView::of)
                    .collect(),
                curve: object.curve.clone(),
                built: self.shape_of(&scene, id).map(|(_, stamp)| stamp),
            };
            if object.curve.is_some() {
                view.kind = Some(Kind::Item);
                view.from = "A curve".to_owned();
            }
            if let Some(mesh_id) = object.mesh {
                let mesh = scene.mesh(mesh_id)?;
                let counts = studio_formats::edit::file::counts(mesh.kind, &mesh.bytes)?;
                view.kind = Some(mesh.kind);
                view.stamp = self.stamp(mesh_id, mesh);
                view.linked = (scene.users(mesh_id).into_iter())
                    .filter(|other| *other != id)
                    .collect();
                view.vertices = counts.vertices;
                view.triangles = counts.triangles;
                view.frames = counts.frames;
                view.bones = counts.bones;
                view.from.clone_from(&mesh.from);
            }
            out.push(view);
        }
        self.stamps.retain(|id, _| scene.meshes.contains_key(id));
        self.shapes_of(&scene);
        Ok(out)
    }

    pub(crate) fn view(&mut self, id: u64) -> CommandResult<SceneView> {
        let objects = self.objects()?;
        let scene = self.history.scene();
        let (steps, done) = self.history.steps();
        Ok(SceneView {
            doc_id: id,
            title: self.title.clone(),
            revision: self.revision,
            file: self.file.as_ref().map(|f| crate::file_io::shown(&f.path)),
            came_from: self.came_from.as_deref().map(crate::file_io::shown),
            layout: self.layout,
            changed: self.changed(),
            objects,
            collections: (scene.collections.iter())
                .map(|(id, c)| CollectionView {
                    id: *id,
                    name: c.name.clone(),
                    objects: c.objects.iter().copied().collect(),
                })
                .collect(),
            refs: (scene.refs.iter())
                .map(|(id, r)| RefView {
                    id: *id,
                    path: r.path.clone(),
                    size: r.size,
                    users: (scene.objects.values())
                        .filter(|o| o.picture == Some(*id))
                        .count(),
                })
                .collect(),
            steps: steps.to_vec(),
            done,
            checkpoints: (self.history.checkpoints())
                .map(|(id, c)| CheckView {
                    id,
                    name: c.name.clone(),
                    at: c.at,
                    steps: c.steps,
                })
                .collect(),
            notes: self.notes.clone(),
            unkept: self.keeper.unkept(),
            damage: self.damage.clone(),
        })
    }

    /// The log grew: what is shown is new, and the steps no project file holds are kept on disk.
    fn moved(&mut self, notes: Vec<String>) {
        self.revision += 1;
        self.notes = notes;
        self.keep();
    }

    /// Keeps the log on disk while a project file lacks some of it; nothing is kept of a document that lacks none.
    pub(crate) fn keep(&mut self) {
        if self.changed() {
            let head = Head {
                kept_of: self
                    .file
                    .as_ref()
                    .map(|f| f.path.to_string_lossy().into_owned()),
                // A scene with a project file names its pictures from that file's folder.
                named_from: (self.named_from.as_ref())
                    .filter(|_| self.file.is_none())
                    .map(|f| f.to_string_lossy().into_owned()),
                ..self.head.clone()
            };
            self.keeper.keep(&head, &self.history);
        } else if let Err(why) = self.keeper.nothing() {
            tracing::warn!("{}: {why}", self.title);
        }
    }

    /// Whether a save adds to the file the document has: one it wrote or read whole in this layout.
    pub(crate) fn appendable(&self) -> bool {
        self.file.is_some()
    }
}

/// Runs `work` on the document `id`, alone on it: other work on the same scene waits, work on another does not.
pub(crate) fn with<T>(
    state: &AppState,
    id: u64,
    work: impl FnOnce(&mut SceneDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    // The list of scenes is let go before the scene is waited for.
    let slot = (state.scene_docs().get(&id).cloned()).ok_or_else(|| not_open(id))?;
    let mut doc = slot.doc();
    if doc.closed {
        return Err(not_open(id));
    }
    let out = work(&mut doc);
    slot.noted(&doc);
    out
}

/// The document is open from now on, as `id`.
pub(crate) fn opened(state: &AppState, id: u64, doc: SceneDoc) {
    let slot = Slot::of(doc);
    state.scene_docs().insert(id, slot);
}

pub(crate) fn view(state: &AppState, id: u64) -> CommandResult<SceneView> {
    with(state, id, |d| d.view(id))
}

/// A new scene with nothing in it.
pub(crate) fn new(state: &AppState) -> CommandResult<SceneView> {
    let head = Head {
        title: "Scene".to_owned(),
        studio: env!("CARGO_PKG_VERSION").to_owned(),
        at: crate::legacy::mesh_doc::keep::now_ms(),
        kept_of: None,
        named_from: None,
    };
    let id = state.next_id();
    let mut doc = SceneDoc::of(state, head.title.clone(), head, History::new());
    let view = doc.view(id)?;
    opened(state, id, doc);
    Ok(view)
}

fn read_whole(path: &Path, most: u64) -> CommandResult<Vec<u8>> {
    crate::legacy::import::refuse_key(path)?;
    let shown = crate::file_io::shown(path);
    let io = |e: std::io::Error| crate::file_io::io_error(&shown, &e);
    if std::fs::metadata(path).map_err(io)?.len() > most {
        return Err(refuse(format!(
            "{shown} is larger than the studio takes here ({} MiB). Nothing was opened.",
            most >> 20
        )));
    }
    std::fs::read(path).map_err(io)
}

/// The document a project's bytes give. `at`: the file they were read from.
pub(crate) fn of_bytes(state: &AppState, bytes: &[u8], at: &Path) -> CommandResult<SceneDoc> {
    let read = project::read(bytes)?;
    // As far as it can be made: a step that reads and can no longer be made stops the making there, and what
    // stood before it opens (`History::from_log_through`).
    let made = History::from_log_through(read.log, read.blobs);
    let title = match read.head.title.trim() {
        "" | "Scene" => title_of(at),
        _ if read.layout != LAYOUT_1 => title_of(at),
        title => title_of(Path::new(title)),
    };
    let mut doc = SceneDoc::of(state, title, read.head, made.history);
    doc.head.kept_of = None;
    doc.head.named_from = None;
    doc.layout = read.layout;
    // The step that stopped the making lies before whatever was not read: it is said first.
    let stopped = made.stop.as_ref().map(|stop| {
        format!(
            "{}. The steps before it are opened; it and everything after it were not made, since every step builds \
             on the one before. The file itself is as it was.",
            stop.words().trim_end_matches('.')
        )
    });
    doc.damage = match (stopped, read.unread.as_ref().map(|u| u.words())) {
        (Some(stopped), Some(unread)) => Some(format!("{stopped} {unread}")),
        (stopped, unread) => stopped.or(unread),
    };
    if read.layout == project::VERSION && doc.damage.is_none() {
        doc.file = Some(FileAt {
            path: at.to_path_buf(),
            entries: doc.history.log().len(),
            len: bytes.len() as u64,
            sha: sha256(bytes),
        });
    } else {
        doc.came_from = Some(at.to_path_buf());
        // Its pictures were named beside that file, and are still looked for there.
        doc.named_from = at.parent().map(Path::to_path_buf);
        // Nothing of it is in a file the document saves to: every entry is still to be saved.
        doc.saved = 0;
        if doc.damage.is_some() {
            doc.notes.push(
                "This file does not read to its end. What reads is opened as a recovered copy, and the file stays \
                 as it is, to its last byte: a save writes a new file."
                    .to_owned(),
            );
        }
        match read.layout {
            project::VERSION => {}
            LAYOUT_1 => doc.notes.push(format!(
                "This project is in layout 1, which held one mesh and its steps. It is opened as a scene with that \
                 mesh as its one object and every step it had. The file itself stays as it is: a save writes a new \
                 file in layout {}.",
                project::VERSION
            )),
            earlier => doc.notes.push(format!(
                "This project is in layout {earlier}, an earlier studio's. It is opened with every step it had. \
                 The file itself stays as it is: a save writes a new file in layout {}.",
                project::VERSION
            )),
        }
    }
    Ok(doc)
}

/// Opens the project file at `path`. One that is open already is shown, not opened twice.
pub(crate) fn open(state: &AppState, path: &Path) -> CommandResult<SceneView> {
    // The file as the disk names it: asked once, before any lock is taken.
    let known = std::fs::canonicalize(path).ok();
    let of_it = |docs: &std::collections::HashMap<u64, Arc<Slot>>| {
        let mut found: Vec<u64> = (docs.iter())
            .filter(|(_, slot)| slot.is_of(path, known.as_deref()))
            .map(|(id, _)| *id)
            .collect();
        found.sort_unstable();
        found.first().copied()
    };
    let open = of_it(&state.scene_docs());
    if let Some(id) = open {
        return view(state, id);
    }
    let bytes = read_whole(path, MOST_FILE)?;
    let mut doc = of_bytes(state, &bytes, path)?;
    let id = state.next_id();
    // A project opened from a file it does not save to holds what no project file of its own does.
    doc.keep();
    let shown = doc.view(id)?;
    let slot = Slot::of(doc);
    // The file was read with no lock held, so the same file may have been opened meanwhile: then that scene is the
    // one shown, and this one goes with what it kept.
    let first = {
        let mut docs = state.scene_docs();
        let first = of_it(&docs);
        if first.is_none() {
            docs.insert(id, Arc::clone(&slot));
        }
        first
    };
    match first {
        None => Ok(shown),
        Some(first) => {
            if let Err(why) = slot.doc().keeper.nothing() {
                tracing::warn!("a scene opened twice at once: {why}");
            }
            view(state, first)
        }
    }
}

/// The source mesh `op` edits the points and faces of, as it is in `scene`; none when `op` is no such step.
fn edited_mesh(scene: &Scene, op: &SceneOp) -> Option<Arc<EditMesh>> {
    let SceneOp::Mesh {
        object,
        step: MeshStep::Edit { .. },
    } = op
    else {
        return None;
    };
    let mesh = scene.objects.get(object)?.mesh?;
    scene.mesh(mesh).ok()?.source().ok()
}

fn stepped(doc: &mut SceneDoc, id: u64, op: SceneOp) -> CommandResult<SceneStepped> {
    // An edit of points and faces is said against the mesh as it was (`check::review`).
    let before = edited_mesh(doc.history.scene(), &op);
    let asked = before.is_some().then(|| op.clone());
    let made = doc.history.step(op)?;
    let after = asked.and_then(|op| edited_mesh(doc.history.scene(), &op));
    let review = match (&before, &after) {
        (Some(before), Some(after)) => mesh_doc::editing::reviewed(before, after),
        _ => Vec::new(),
    };
    doc.moved(made.notes);
    let Outcome {
        points,
        faces,
        notes,
    } = made.outcome.unwrap_or_default();
    Ok(SceneStepped {
        view: doc.view(id)?,
        objects: made.objects,
        points,
        faces,
        notes,
        review,
    })
}

/// What the edit `op` would make of the mesh of `object`, with nothing made: no step, the scene as it was. It goes
/// the way the step goes (`scene::ops::apply`), so what is shown is what the step would be, and what the step would
/// be refused for is said here in the same words. Answered as [`mesh_doc::editing::seen_as`] packs it.
pub(crate) fn would_edit(
    state: &AppState,
    id: u64,
    object: ObjectId,
    op: Op,
    seen: Option<u64>,
) -> CommandResult<Vec<u8>> {
    let (now, blobs) = with(state, id, |d| {
        seen_now(d, seen)?;
        Ok((d.history.scene().clone(), d.history.blobs().clone()))
    })?;
    // Made with no lock held: a large mesh takes its time, and nothing of the scene is changed.
    // As the step would be asked: by the rules of now.
    let step = SceneOp::Mesh {
        object,
        step: MeshStep::Edit { op },
    }
    .as_asked_now();
    studio_formats::scene::ops::asked(&now, &step)?;
    let made = studio_formats::scene::ops::apply(&now, &step, &blobs)?;
    let (Some(before), Some(after)) = (edited_mesh(&now, &step), edited_mesh(&made.scene, &step))
    else {
        return Err(refuse("That object has no mesh to edit."));
    };
    let outcome = made.outcome.unwrap_or_default();
    // The step would be refused for it (`History::step`); here the edit's own words are the reason.
    if studio_formats::scene::ops::edit_left_as_it_was(&now, &made.scene, &step) {
        return Err(mesh_doc::editing::nothing_to_make(&outcome.notes));
    }
    let mut notes = outcome.notes;
    notes.extend(made.notes);
    let said = mesh_doc::editing::Said {
        points: outcome.points,
        faces: outcome.faces,
        notes,
        review: mesh_doc::editing::reviewed(&before, &after),
    };
    mesh_doc::editing::seen_as(&said, &after)
}

/// What a source mesh of the scene is checked for (`check::report`).
pub(crate) fn checked(state: &AppState, id: u64, mesh: MeshId) -> CommandResult<check::Report> {
    let now = with(state, id, |d| Ok(Arc::clone(d.history.scene().mesh(mesh)?)))?;
    // Read and checked outside the lock.
    Ok(check::report(&*now.source()?))
}

/// The step was asked of a scene that has changed since: what it names may be something else now.
fn seen_now(doc: &SceneDoc, seen: Option<u64>) -> CommandResult<()> {
    match seen {
        Some(seen) if seen != doc.revision => Err(CommandError::new(
            "stale",
            "The scene changed since this was asked of it. Nothing was changed: look at it as it is now and ask again.",
        )),
        _ => Ok(()),
    }
}

/// Makes `op` the scene's next step. Refused, nothing is changed. `seen`: the revision the page asked it of.
pub(crate) fn step(
    state: &AppState,
    id: u64,
    op: SceneOp,
    seen: Option<u64>,
) -> CommandResult<SceneStepped> {
    with(state, id, |d| {
        seen_now(d, seen)?;
        stepped(d, id, op)
    })
}

/// Where an object would stand.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stands {
    pub id: ObjectId,
    pub world: Pose,
}

/// Where the objects would stand after `op`, with nothing changed: those that would stand elsewhere than now. What
/// a drag shows before it is a step is this, so it shows what the step will make, or says why it is refused.
pub(crate) fn would_stand(state: &AppState, id: u64, op: &SceneOp) -> CommandResult<Vec<Stands>> {
    let (now, blobs) = with(state, id, |d| {
        Ok((d.history.scene().clone(), d.history.blobs().clone()))
    })?;
    // As the step would be asked: by the rules of now, and refused for what the step would be refused for.
    let op = op.clone().as_asked_now();
    studio_formats::scene::ops::asked(&now, &op)?;
    let made = studio_formats::scene::ops::apply(&now, &op, &blobs)?;
    let mut out = Vec::new();
    for id in made.scene.objects.keys() {
        let world = made.scene.world(*id)?;
        if now.objects.contains_key(id) && now.world(*id)? == world {
            continue;
        }
        out.push(Stands { id: *id, world });
    }
    Ok(out)
}

fn kind_of(path: &Path) -> CommandResult<Kind> {
    let ext = (path.extension()).map(|e| e.to_string_lossy().to_ascii_lowercase());
    match ext.as_deref() {
        Some("3do") => Ok(Kind::Item),
        Some("3dc") => Ok(Kind::Character),
        _ => Err(refuse(
            "A scene takes the game's own mesh files here: an item mesh (.3DO) or a character mesh (.3DC). Nothing \
             was added.",
        )),
    }
}

/// A new object of the mesh file at `path` on disk.
pub(crate) fn add_file(state: &AppState, id: u64, path: &Path) -> CommandResult<SceneStepped> {
    let kind = kind_of(path)?;
    let bytes = read_whole(path, MOST_SOURCE)?;
    add_bytes(
        state,
        id,
        kind,
        bytes,
        &title_of(path),
        &crate::file_io::name_of(path),
    )
}

/// A new object of `bytes`, a mesh file named `from`.
pub(crate) fn add_bytes(
    state: &AppState,
    id: u64,
    kind: Kind,
    bytes: Vec<u8>,
    name: &str,
    from: &str,
) -> CommandResult<SceneStepped> {
    // Looked at before it is kept: a file the game's reader refuses leaves nothing in the log.
    MeshNow::of_file(kind, Arc::new(bytes.clone()), from)?;
    with(state, id, |d| {
        // The file is kept for the step to name. A step that is refused leaves nothing of it behind: a log that grew
        // by a file no step names would say that the scene has something to save.
        let was = d.history.clone();
        let blob = d.history.keep_blob(bytes);
        let op = SceneOp::AddFile {
            kind,
            name: name.to_owned(),
            from: from.to_owned(),
            blob,
        };
        let made = stepped(d, id, op);
        if made.is_err() {
            d.history = was;
        }
        made
    })
}

pub(crate) fn go(state: &AppState, id: u64, to: Go) -> CommandResult<SceneView> {
    with(state, id, |d| {
        let moved = match to {
            Go::Undo => d.history.undo()?,
            Go::Redo => d.history.redo()?,
            Go::To(n) => {
                let before = d.history.steps().1;
                d.history.go(n)?;
                before != n
            }
        };
        if moved {
            d.moved(Vec::new());
        }
        d.view(id)
    })
}

pub(crate) enum Go {
    Undo,
    Redo,
    To(usize),
}

pub(crate) fn checkpoint(state: &AppState, id: u64, name: &str) -> CommandResult<SceneView> {
    with(state, id, |d| {
        d.history
            .checkpoint(name, crate::legacy::mesh_doc::keep::now_ms())?;
        d.moved(Vec::new());
        d.view(id)
    })
}

pub(crate) fn restore(state: &AppState, id: u64, checkpoint: u32) -> CommandResult<SceneView> {
    with(state, id, |d| {
        let made = d.history.restore(checkpoint)?;
        d.moved(made.notes);
        d.view(id)
    })
}

pub(crate) fn drop_checkpoint(
    state: &AppState,
    id: u64,
    checkpoint: u32,
) -> CommandResult<SceneView> {
    with(state, id, |d| {
        d.history.drop_checkpoint(checkpoint)?;
        d.moved(Vec::new());
        d.view(id)
    })
}

/// A source mesh of the scene as the editing view takes it: the mesh's stamp, then a number that is one more
/// whenever the ids of its points and faces start anew (two words each, low first), then the mesh ([`wire::pack`]).
pub(crate) fn mesh(state: &AppState, id: u64, mesh: MeshId) -> CommandResult<Vec<u8>> {
    let (stamp, now) = with(state, id, |d| {
        let now = Arc::clone(d.history.scene().mesh(mesh)?);
        Ok((d.stamp(mesh, &now), now))
    })?;
    // Read outside the lock: a large file takes its time.
    let source = now.source()?;
    let mut out = Vec::new();
    out.extend_from_slice(&stamp.to_le_bytes());
    out.extend_from_slice(&u64::from(now.era).to_le_bytes());
    out.extend_from_slice(&wire::pack(&source));
    Ok(out)
}

/// What the export would be, with nothing written.
pub(crate) fn export_seen(state: &AppState, id: u64) -> CommandResult<Seen> {
    let scene = with(state, id, |d| Ok(d.history.scene().clone()))?;
    Ok(join::look(&scene)?.seen)
}

/// The file the game gets of the scene, and what was said of it. Refused when something stops it.
pub(crate) fn exported(state: &AppState, id: u64) -> CommandResult<(Kind, Arc<Vec<u8>>, Seen)> {
    let scene = with(state, id, |d| Ok(d.history.scene().clone()))?;
    let look = join::look(&scene)?;
    match (look.bytes, look.seen.kind) {
        (Some(bytes), Some(kind)) => Ok((kind, bytes, look.seen)),
        _ => Err(refuse(format!(
            "The scene is not exported as it is: {} Nothing was written.",
            look.seen.stops.join(" ")
        ))),
    }
}

pub(crate) fn extension(kind: Kind) -> &'static str {
    match kind {
        Kind::Item => "3DO",
        Kind::Character => "3DC",
    }
}

/// Writes what the game gets of the scene as the new file `target`, never into a client.
pub(crate) fn export(state: &AppState, id: u64, target: &Path) -> CommandResult<Seen> {
    let (kind, bytes, seen) = exported(state, id)?;
    let ext = (target.extension()).map(|e| e.to_string_lossy().to_ascii_uppercase());
    if ext.as_deref() != Some(extension(kind)) {
        return Err(refuse(format!(
            "This scene exports as a .{} file: name the file so. Nothing was written.",
            extension(kind)
        )));
    }
    crate::legacy::convert::new_file_only(state, target)?;
    crate::file_io::write_new(target, &bytes)?;
    tracing::info!("scene exported as a new mesh file: {}", target.display());
    Ok(seen)
}

/// The scene's pictures named from `folder` instead of where they are named from now, in every step that names one
/// ([`History::retold`]). Refused, the document is as it was.
fn rebased(doc: &mut SceneDoc, folder: &Path) -> CommandResult<()> {
    let from = doc.folder().map(Path::to_path_buf);
    // A picture as it is named from `folder`, when that is another name than it has.
    let renamed = |reference: &Reference| -> Option<Reference> {
        let at = match &from {
            Some(from) => refs::resolved(from, &reference.path),
            None => PathBuf::from(&reference.path),
        };
        let path = refs::named(folder, &at);
        (path != reference.path).then(|| Reference {
            path,
            ..reference.clone()
        })
    };
    // Every step that names a picture names it from the new folder: the ones in effect, the undone ones, and those
    // a checkpoint was made of. So the save is no step that Undo could take back, and the scene at any step or
    // checkpoint finds its pictures from where the project lies now.
    doc.history = doc.history.retold(|op| match op {
        SceneOp::RefAdd { reference } => {
            renamed(reference).map(|reference| SceneOp::RefAdd { reference })
        }
        SceneOp::RefRelink { id, reference } => {
            renamed(reference).map(|reference| SceneOp::RefRelink { id: *id, reference })
        }
        _ => None,
    })?;
    Ok(())
}

fn project_name(target: &Path) -> CommandResult<()> {
    let ext = (target.extension()).map(|e| e.to_string_lossy().to_ascii_lowercase());
    if ext.as_deref() != Some("shmodel") {
        return Err(refuse(
            "A source project is a .shmodel file: name the file so. Nothing was written.",
        ));
    }
    Ok(())
}

/// Saves the project as the new file `target`, and saves there from now on. Never into a client, never over a file.
pub(crate) fn save_as(state: &AppState, id: u64, target: &Path) -> CommandResult<SceneView> {
    project_name(target)?;
    crate::legacy::convert::new_file_only(state, target)?;
    with(state, id, |d| {
        let folder = target.parent().unwrap_or(Path::new("."));
        let was = d.history.clone();
        let head = Head {
            title: title_of(target),
            kept_of: None,
            named_from: None,
            ..d.head.clone()
        };
        // Everything that can refuse runs on the history as the new folder names it; whichever of it fails, the
        // document has the history, the names and the file it had before, and no file is left behind.
        let written = rebased(d, folder).and_then(|()| {
            // Counted before a byte of the file is built: a project larger than the studio opens is not written.
            let len = project::start(&head)?.len() as u64 + project::added_len(&d.history, 0)?;
            if len > d.most_file {
                return Err(too_large_to_save(len, d.most_file));
            }
            let bytes = project::whole(&head, &d.history)?;
            crate::file_io::write_new(target, &bytes)?;
            // Read back: what is on the disk is what was meant, or the save did not happen.
            match std::fs::read(target) {
                Ok(now) if now == bytes => Ok(bytes),
                read => {
                    let gone = std::fs::remove_file(target);
                    Err(CommandError::new(
                        "io",
                        format!(
                            "{} was written and does not read back as written{}: the disk or the folder does not \
                             keep what it is given. {} The scene holds every step still: save it as a new file \
                             elsewhere.",
                            crate::file_io::shown(target),
                            read.err().map(|e| format!(" ({e})")).unwrap_or_default(),
                            match gone {
                                Ok(()) => "The new file was removed again.",
                                Err(_) => "The new file could not be removed: do not trust it.",
                            }
                        ),
                    ))
                }
            }
        });
        let bytes = match written {
            Ok(bytes) => bytes,
            Err(e) => {
                d.history = was;
                return Err(e);
            }
        };
        d.head = head;
        d.title = title_of(target);
        d.file = Some(FileAt {
            path: target.to_path_buf(),
            entries: d.history.log().len(),
            len: bytes.len() as u64,
            sha: sha256(&bytes),
        });
        d.came_from = None;
        d.named_from = None;
        d.layout = project::VERSION;
        d.damage = None;
        d.saved = d.history.log().len();
        d.moved(vec!["Saved as a new project file.".to_owned()]);
        tracing::info!("scene saved as a new project file: {}", target.display());
        d.view(id)
    })
}

/// What a project too large to be opened again says when it is to be saved.
fn too_large_to_save(len: u64, most: u64) -> CommandError {
    CommandError::new(
        "too_large",
        format!(
            "The project file would be {} MiB, more than the studio opens ({} MiB). Nothing was written. The \
             scene and its steps are as they were: what the game gets of it can still be exported.",
            len.div_ceil(1 << 20),
            most >> 20
        ),
    )
}

/// A project file opened for a save, held from the check of what it holds to the last byte written: while the
/// studio has it, no other program can write to it, replace it, rename it or remove it (Windows keeps to that; the
/// others may read). So what was checked is what is written to.
///
/// Opened to read and to write, not only to append: a file opened for appending alone may not be cut back to the
/// length it had (Windows refuses `set_len` on it), and then a failed save would leave its half-written end behind.
fn opened_for_save(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ alone: no sharing of writing or of deleting, which is also what a rename needs.
        options.share_mode(1);
    }
    options.open(path)
}

/// Everything the held file holds, read from its start.
fn held_bytes(file: &mut std::fs::File) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek};
    file.seek(std::io::SeekFrom::Start(0))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// A sharing violation: another program has the file open in a way that does not go with a save.
fn held_elsewhere(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33))
}

/// The project file `file` gains `added` at its end, held against every other writer from the check to the last
/// byte. Answers the file as it is afterwards (its length and SHA-256), read back and compared with what was
/// meant. Refused, the file is as it was, or it is said that it may not be.
fn saved_into(file: &FileAt, added: &[u8]) -> CommandResult<(u64, [u8; 32])> {
    let shown = crate::file_io::shown(&file.path);
    let mut held = match opened_for_save(&file.path) {
        Ok(held) => held,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(CommandError::new(
                "changed_outside",
                format!(
                    "{shown} is no longer there: it was moved, renamed or deleted. Save the scene as a new file."
                ),
            ));
        }
        Err(e) if held_elsewhere(&e) => {
            return Err(CommandError::new(
                "busy",
                format!(
                    "{shown} is open in another program that may write to it. Nothing was written: close it there \
                     and save again, or save the scene as a new file."
                ),
            ));
        }
        Err(e) => return Err(crate::file_io::io_error(&shown, &e)),
    };
    saved_through(&mut held, file, added, &shown)
}

/// [`saved_into`], through the file as it is held.
fn saved_through(
    held: &mut impl Appended,
    file: &FileAt,
    added: &[u8],
    shown: &str,
) -> CommandResult<(u64, [u8; 32])> {
    let io = |e: std::io::Error| crate::file_io::io_error(shown, &e);
    let before = held.whole().map_err(io)?;
    if before.len() as u64 != file.len || sha256(&before) != file.sha {
        return Err(CommandError::new(
            "changed_outside",
            format!(
                "{shown} was changed outside the studio since this scene was opened or last saved. It was not \
                 written to: save the scene as a new file, or open the file again to see what it holds now."
            ),
        ));
    }
    if added.is_empty() {
        return Ok((file.len, file.sha));
    }
    append_to(held, file.len, added).map_err(|(e, back)| {
        let mut refused = io(e);
        refused.message.push_str(match back {
            Ok(()) => " The file is as it was before the save.",
            Err(_) => {
                " The file's end may hold part of the save: it still opens as far as it is whole."
            }
        });
        refused
    })?;
    // Read back through the same handle: the file is what was meant, or the save did not happen.
    let now = held.whole().map_err(io);
    let meant = |now: &[u8]| {
        now.len() == before.len() + added.len()
            && now[..before.len()] == before[..]
            && now[before.len()..] == *added
    };
    match now {
        Ok(now) if meant(&now) => Ok((now.len() as u64, sha256(&now))),
        read => {
            let back = held.cut_to(file.len).and_then(|()| held.synced());
            Err(CommandError::new(
                "io",
                format!(
                    "{shown} does not read back as it was written{}: the disk or the folder does not keep what \
                     it is given. {} The scene holds every step still: save it as a new file elsewhere.",
                    read.err()
                        .map(|e| format!(" ({})", e.message))
                        .unwrap_or_default(),
                    match back {
                        Ok(()) => "The file was taken back to what it held before the save.",
                        Err(_) =>
                            "The file's end may hold part of the save: it still opens as far as it is whole.",
                    }
                ),
            ))
        }
    }
}

/// What [`append`] writes through: a file, or in a test something that fails as a full disk does.
trait Appended: std::io::Write + std::io::Seek {
    fn synced(&mut self) -> std::io::Result<()>;
    fn cut_to(&mut self, len: u64) -> std::io::Result<()>;
    /// Everything the file holds, read from its start.
    fn whole(&mut self) -> std::io::Result<Vec<u8>>;
}

impl Appended for std::fs::File {
    fn whole(&mut self) -> std::io::Result<Vec<u8>> {
        held_bytes(self)
    }
    fn synced(&mut self) -> std::io::Result<()> {
        self.sync_all()
    }
    fn cut_to(&mut self, len: u64) -> std::io::Result<()> {
        self.set_len(len)
    }
}

/// `bytes` go after the first `len` bytes of `file`. When that fails, the failure and whether the file was taken back
/// to `len` bytes are answered.
fn append_to(
    file: &mut impl Appended,
    len: u64,
    bytes: &[u8],
) -> Result<(), (std::io::Error, std::io::Result<()>)> {
    let wrote = file
        .seek(std::io::SeekFrom::Start(len))
        .and_then(|_| file.write_all(bytes))
        .and_then(|()| file.synced());
    wrote.map_err(|e| {
        let back = file.cut_to(len).and_then(|()| file.synced());
        (e, back)
    })
}

/// Saves the project to its file by adding what was made since the last save. Refused, with nothing written, when
/// the scene has no file it saves to or the file is not what the document last saw.
pub(crate) fn save(state: &AppState, id: u64) -> CommandResult<SceneView> {
    with(state, id, |d| {
        let Some(file) = d.file.clone().filter(|_| d.appendable()) else {
            return Err(CommandError::new(
                "needs_file",
                "This scene has no project file it saves to yet: save it as a new file.",
            ));
        };
        // Counted before a byte is built: a project larger than the studio opens is not written.
        let len = file.len + project::added_len(&d.history, file.entries)?;
        if len > d.most_file {
            return Err(too_large_to_save(len, d.most_file));
        }
        let added = project::added(&d.history, file.entries)?;
        let (len, sha) = saved_into(&file, &added)?;
        d.file = Some(FileAt {
            entries: d.history.log().len(),
            len,
            sha,
            ..file
        });
        d.saved = d.history.log().len();
        d.moved(vec!["Saved.".to_owned()]);
        d.view(id)
    })
}

/// Names the picture file at `path` in the scene. Its bytes stay where they are.
pub(crate) fn ref_add(
    state: &AppState,
    id: u64,
    path: &Path,
    relink: Option<RefId>,
) -> CommandResult<SceneStepped> {
    let bytes = read_whole(path, MOST_SOURCE)?;
    with(state, id, |d| {
        let reference = match d.folder() {
            Some(folder) => refs::reference(folder, path, &bytes),
            None => Reference {
                path: path.to_string_lossy().replace('\\', "/"),
                ..refs::reference(Path::new(""), path, &bytes)
            },
        };
        let op = match relink {
            Some(id) => SceneOp::RefRelink { id, reference },
            None => SceneOp::RefAdd { reference },
        };
        stepped(d, id, op)
    })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefFound {
    pub id: RefId,
    /// Where the scene looks for it.
    pub at: String,
    #[serde(flatten)]
    pub found: Found,
}

/// Looks at every picture the scene names: there and the same, changed outside, or missing.
pub(crate) fn refs_found(state: &AppState, id: u64) -> CommandResult<Vec<RefFound>> {
    let (folder, refs) = with(state, id, |d| {
        Ok((
            d.folder().map(Path::to_path_buf),
            d.history.scene().refs.clone(),
        ))
    })?;
    let folder = folder.unwrap_or_default();
    Ok((refs.iter())
        .map(|(id, r)| RefFound {
            id: *id,
            at: crate::file_io::shown(&refs::resolved(&folder, &r.path)),
            found: refs::found(&folder, r),
        })
        .collect())
}

/// The bytes of a picture the scene names, for a view to draw with.
pub(crate) fn ref_bytes(
    state: &AppState,
    id: u64,
    reference: RefId,
) -> CommandResult<(String, Vec<u8>)> {
    let at = with(state, id, |d| {
        let r = (d.history.scene().refs.get(&reference))
            .ok_or_else(|| refuse("That picture is no longer named by the scene."))?;
        Ok(refs::resolved(d.folder().unwrap_or(Path::new("")), &r.path))
    })?;
    Ok((crate::file_io::name_of(&at), read_whole(&at, MOST_SOURCE)?))
}

/// [`ref_bytes`] for something that goes into a client: the file's name and bytes, and whether it is still the file
/// the scene named (by the SHA-256 and the size the scene keeps of it). A file of the same name that is another one
/// is answered with `false`, and it is for the caller to refuse it.
pub(crate) fn ref_bytes_named(
    state: &AppState,
    id: u64,
    reference: RefId,
) -> CommandResult<(String, Vec<u8>, bool)> {
    let (at, named) = with(state, id, |d| {
        let r = (d.history.scene().refs.get(&reference))
            .ok_or_else(|| refuse("That picture is no longer named by the scene."))?;
        Ok((
            refs::resolved(d.folder().unwrap_or(Path::new("")), &r.path),
            r.clone(),
        ))
    })?;
    let bytes = read_whole(&at, MOST_SOURCE)?;
    let same = bytes.len() as u64 == named.size
        && hex::encode(sha256(&bytes)).eq_ignore_ascii_case(&named.sha256);
    Ok((crate::file_io::name_of(&at), bytes, same))
}

/// Closes the document. `discard`: what its project file lacks is given up, and its kept steps go with it; without
/// it a document that holds such steps is not closed.
///
/// `seen`: the revision of the scene the closing was asked of. A scene that changed since (a step that was still
/// being made when the question was put) is not closed over a yes given to an earlier state of it.
pub(crate) fn close(
    state: &AppState,
    id: u64,
    discard: bool,
    seen: Option<u64>,
) -> CommandResult<Vec<String>> {
    let slot = (state.scene_docs().get(&id).cloned()).ok_or_else(|| not_open(id))?;
    // Work still going on in the scene is waited for: it is closed as it is after that, not as it was before.
    let mut doc = slot.doc();
    if doc.closed {
        return Err(not_open(id));
    }
    if doc.changed() && !discard {
        return Err(CommandError::new(
            "unsaved",
            format!(
                "\"{}\" holds what its project file does not: save it, or close it and give that up.",
                doc.title
            ),
        ));
    }
    if doc.changed() && seen.is_some_and(|seen| seen != doc.revision) {
        return Err(CommandError::new(
            "stale",
            format!(
                "\"{}\" changed while this was asked: a step was still being made. Nothing was closed and \
                 nothing was given up: look at the scene as it is now and ask again.",
                doc.title
            ),
        ));
    }
    let said: Vec<String> = doc.keeper.nothing().err().into_iter().collect();
    doc.closed = true;
    drop(doc);
    state.scene_docs().remove(&id);
    Ok(said)
}

#[cfg(test)]
#[path = "scene_doc_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scene_weapon_tests.rs"]
mod weapon_tests;

#[cfg(test)]
#[path = "scene_doc_safe_tests.rs"]
mod safe_tests;
