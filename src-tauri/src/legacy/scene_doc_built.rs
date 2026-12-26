//! What a scene's objects are built into for the view: an object with modifiers, and a curve
//! (`studio_formats::scene::stack`).
//!
//! The view draws such an object as its stack builds it, and asks for that here ([`built`]). What is built is
//! named by a key of all it is built from ([`SceneDoc::shape_of`]); a stamp, one more whenever the key of an object
//! changes, tells the page when to ask again, as a mesh's stamp does.
//!
//! It is built with no lock held, so a large stack holds up no step. A scene that changes meanwhile ends the
//! building when what it builds is no longer what the view wants, and lets it finish when the change was to
//! something else. The last few are kept ([`Shapes`]): an Undo and its Redo, or a switch flipped back, are answered
//! from there.

use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::edit::wire;
use studio_formats::scene::ops::{self, SceneOp};
use studio_formats::scene::stack::{self, Built, For, Line, Modifier, ModifierId, Shape};
use studio_formats::scene::{ObjectId, Scene};

use super::{SceneDoc, not_open, refuse, seen_now};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// How many built objects a scene keeps for a view that asks again.
const KEPT: usize = 6;
/// How many faces they hold together at most.
const KEPT_FACES: usize = 600_000;

/// What a scene remembers of what its objects are built into.
#[derive(Default)]
pub(crate) struct Shapes {
    /// The key each built object was last shown by, and the stamp that key was given.
    stamps: BTreeMap<ObjectId, (String, u64)>,
    /// The last built, the newest last.
    kept: VecDeque<(String, Arc<Built>)>,
}

impl Shapes {
    fn found(&self, key: &str) -> Option<Arc<Built>> {
        (self.kept.iter().find(|(k, _)| k == key)).map(|(_, built)| Arc::clone(built))
    }

    fn keep(&mut self, key: String, built: Arc<Built>) {
        self.kept.retain(|(k, _)| *k != key);
        self.kept.push_back((key, built));
        let faces = |kept: &VecDeque<(String, Arc<Built>)>| -> usize {
            kept.iter().map(|(_, b)| b.mesh.faces.len()).sum()
        };
        while self.kept.len() > KEPT || (self.kept.len() > 1 && faces(&self.kept) > KEPT_FACES) {
            self.kept.pop_front();
        }
    }
}

/// A modifier as its row shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModifierView {
    pub id: ModifierId,
    /// Its kind in a word.
    pub name: &'static str,
    pub shape: Shape,
    pub view: bool,
    pub export: bool,
}

impl ModifierView {
    pub(crate) fn of(m: &Modifier) -> Self {
        Self {
            id: m.id,
            name: m.shape.name(),
            shape: m.shape.clone(),
            view: m.view,
            export: m.export,
        }
    }
}

impl SceneDoc {
    /// The key of what the view draws of `object` in `scene`, when that is built and not the object's own mesh: a
    /// curve, or an object with a modifier that is switched on for the view.
    fn shape_key(&mut self, scene: &Scene, object: ObjectId) -> Option<String> {
        let o = scene.objects.get(&object)?;
        if o.curve.is_none() && !o.modifiers.iter().any(|m| m.view) {
            return None;
        }
        // A mesh is named by its stamp: one more whenever the mesh changes, and found without reading the mesh.
        Some(stack::key_by(scene, object, For::View, &mut |id, mesh| {
            self.stamp(id, mesh).to_le_bytes().to_vec()
        }))
    }

    /// [`Self::shape_key`] with its stamp: one more whenever the key of the object changes.
    pub(crate) fn shape_of(&mut self, scene: &Scene, object: ObjectId) -> Option<(String, u64)> {
        let key = self.shape_key(scene, object)?;
        match self.shapes.stamps.get(&object) {
            Some((seen, stamp)) if *seen == key => Some((key, *stamp)),
            _ => {
                self.next_stamp += 1;
                (self.shapes.stamps).insert(object, (key.clone(), self.next_stamp));
                Some((key, self.next_stamp))
            }
        }
    }

    /// The objects that are gone are forgotten.
    pub(crate) fn shapes_of(&mut self, scene: &Scene) {
        (self.shapes.stamps).retain(|id, _| scene.objects.contains_key(id));
    }
}

/// What is said of a built object, before its mesh.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Said<'a> {
    /// The stamp of what was built; 0 for one that was only looked at.
    stamp: u64,
    /// The modifiers that were built, in order.
    applied: &'a [ModifierId],
    notes: &'a [Line],
    /// The modifier that could not be built, and why: the mesh is as far as it was built before it.
    failed: &'a Option<Line>,
    points: usize,
    faces: usize,
    triangles: usize,
}

/// A built object as the view takes it: how many bytes what is said of it has (one word), what is said, as JSON
/// ([`Said`]), then the mesh as [`super::mesh`] sends one (its stamp, a zero, the mesh).
fn packed(stamp: u64, built: &Built) -> CommandResult<Vec<u8>> {
    let said = Said {
        stamp,
        applied: &built.applied,
        notes: &built.notes,
        failed: &built.failed,
        points: built.mesh.points.len(),
        faces: built.mesh.faces.len(),
        triangles: (built.mesh.faces.values())
            .map(|f| f.corners.len().saturating_sub(2))
            .sum(),
    };
    let text =
        serde_json::to_vec(&said).map_err(|e| CommandError::new("internal", e.to_string()))?;
    let mesh = wire::pack(&built.mesh);
    let mut out = Vec::with_capacity(4 + text.len() + 16 + mesh.len());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(&text);
    out.extend_from_slice(&stamp.to_le_bytes());
    out.extend_from_slice(&0u64.to_le_bytes());
    out.extend_from_slice(&mesh);
    Ok(out)
}

/// What the view draws of `object`, as its stack builds it for the view ([`packed`]). Refused for an object the
/// view draws as its own mesh, and, in the words of [`stack::STALE`], when the scene changed what is built while
/// it was being built: the view asks again for what it wants then.
pub(crate) fn built(state: &AppState, id: u64, object: ObjectId) -> CommandResult<Vec<u8>> {
    // The list of scenes is let go before the scene is waited for.
    let slot = (state.scene_docs().get(&id).cloned()).ok_or_else(|| not_open(id))?;
    let (scene, key, stamp, revision, kept) = {
        let mut doc = slot.doc();
        if doc.closed {
            return Err(not_open(id));
        }
        let scene = doc.history.scene().clone();
        let Some((key, stamp)) = doc.shape_of(&scene, object) else {
            return Err(refuse(
                "That object is drawn as its own mesh: nothing is built of it for the view.",
            ));
        };
        let kept = doc.shapes.found(&key);
        (scene, key, stamp, doc.revision, kept)
    };
    let made = match kept {
        Some(made) => made,
        None => {
            // Asked before each modifier. A scene that is busy is not waited for: the building goes on.
            let seen = Cell::new(revision);
            let going = || match slot.doc.try_lock() {
                Ok(mut doc) => {
                    if doc.closed {
                        return false;
                    }
                    if doc.revision == seen.get() {
                        return true;
                    }
                    seen.set(doc.revision);
                    let now = doc.history.scene().clone();
                    doc.shape_key(&now, object).as_deref() == Some(key.as_str())
                }
                Err(_) => true,
            };
            let made = Arc::new(stack::built(&scene, object, For::View, &going)?);
            slot.doc().shapes.keep(key, Arc::clone(&made));
            made
        }
    };
    packed(stamp, &made)
}

/// What the view would draw of an object after the step `op` on its stack or its curve, with nothing made: no
/// step, the scene as it was ([`packed`], with no stamp). It goes the way the step goes, so what the step would be
/// refused for is said here in the same words.
pub(crate) fn would_build(
    state: &AppState,
    id: u64,
    op: &SceneOp,
    seen: Option<u64>,
) -> CommandResult<Vec<u8>> {
    let object = match op {
        SceneOp::ModAdd { object, .. }
        | SceneOp::ModSet { object, .. }
        | SceneOp::ModMove { object, .. }
        | SceneOp::ModSwitch { object, .. }
        | SceneOp::ModCopy { object, .. }
        | SceneOp::ModRemove { object, .. }
        | SceneOp::ModBake { object }
        | SceneOp::CurveSet { object, .. } => Some(*object),
        SceneOp::CurveAdd { .. } => None,
        _ => {
            return Err(refuse(
                "Only a change of an object's modifiers or of a curve is looked at this way.",
            ));
        }
    };
    let (now, blobs) = super::with(state, id, |d| {
        seen_now(d, seen)?;
        Ok((d.history.scene().clone(), d.history.blobs().clone()))
    })?;
    // Made with no lock held, and nothing of the scene is changed.
    ops::asked(&now, op)?;
    let made = ops::apply(&now, op, &blobs)?;
    let object = (object.or_else(|| made.objects.first().copied()))
        .ok_or_else(|| refuse("That step makes no object to look at."))?;
    let mut built = stack::built(&made.scene, object, For::View, &|| true)?;
    // What the step itself would say (a bake: what became of the stack) comes first.
    let said = made.notes.into_iter().map(|text| Line {
        modifier: None,
        text,
    });
    built.notes.splice(0..0, said);
    packed(0, &built)
}

#[cfg(test)]
#[path = "scene_doc_built_tests.rs"]
mod tests;
