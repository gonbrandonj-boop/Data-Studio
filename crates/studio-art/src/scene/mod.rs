//! A scene: several objects, each a mesh with a place, in a tree; what a model's source project holds.
//!
//! - An **object** has a name, a place under the object it hangs on ([`place::Place`]), and a source mesh or none (an
//!   object without one is a group: it holds others). Two objects that name one mesh are linked: an edit of the
//!   mesh shows in both until one is made independent, which gives it a mesh of its own.
//! - A **source mesh** is what a model document holds ([`mesh::MeshNow`]): a file the game's reader takes, and from
//!   the first edit of its points and faces on, the mesh with ids those edits name. A primitive made here is written
//!   as such a file at once ([`prim`]).
//! - An object may hold a **stack of modifiers**, built on its mesh for the view and the export without changing
//!   it, and an object may be a **curve** in place of a mesh ([`stack`]).
//! - A **collection** is a named set of objects beside the tree; an object may be in several.
//! - Hidden is of the view, locked is of the editing, and left out of the export is of what the game gets: three
//!   separate things an object can be.
//!
//! Every object, mesh and collection has a number that is never given twice in a scene, also not after the thing it
//! named is gone. A scene is changed by steps only ([`ops::SceneOp`]): the same steps on the same scene give the
//! same scene and the same numbers, which is what a project file relies on ([`project`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::edit::refuse;
use crate::error::Result;

pub mod history;
pub mod join;
pub mod mesh;
pub mod ops;
mod ops_mesh;
mod ops_tree;
pub mod place;
pub mod prim;
pub mod project;
pub mod refs;
pub mod stack;

use mesh::MeshNow;
use place::{Place, Pose, SAME, under};

pub type ObjectId = u32;
pub type MeshId = u32;
pub type CollectionId = u32;
pub type RefId = u32;

/// The largest whole number the studio's page holds exactly (2^53 - 1). A number a step carries to the page and
/// back, such as a file's size or a time, is no larger.
pub const MOST_WHOLE: u64 = (1 << 53) - 1;

/// The numbers a scene gives next to an object, a mesh, a collection and a picture. A history keeps the highest
/// it ever reached ([`history`]), so that a number taken back by an undo is not given to another thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Numbering {
    pub objects: u32,
    pub meshes: u32,
    pub collections: u32,
    pub refs: u32,
}

impl Numbering {
    /// The higher of each number.
    pub fn most(self, other: Self) -> Self {
        Self {
            objects: self.objects.max(other.objects),
            meshes: self.meshes.max(other.meshes),
            collections: self.collections.max(other.collections),
            refs: self.refs.max(other.refs),
        }
    }
}

/// The most objects a scene holds, and the longest a name is.
pub const MOST_OBJECTS: usize = 10_000;
pub const MOST_NAME: usize = 120;
/// How deep the tree goes: an object under an object, and so on.
pub const MOST_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub name: String,
    /// The object it hangs on; `None`: the scene itself.
    pub parent: Option<ObjectId>,
    /// Its source mesh; `None`: a group.
    pub mesh: Option<MeshId>,
    pub place: Place,
    /// Not drawn in the view. It is still exported.
    pub hidden: bool,
    /// Not selected or changed in the view.
    pub locked: bool,
    /// Its mesh goes into the game's file.
    pub exported: bool,
    /// The picture it is drawn with ([`refs`]).
    pub picture: Option<RefId>,
    /// What is built on its mesh, in order, without changing it ([`stack`]).
    pub modifiers: Vec<stack::Modifier>,
    /// A curve object's curve; such an object has no source mesh ([`stack`]).
    pub curve: Option<crate::edit::curve::Curve>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub name: String,
    pub objects: BTreeSet<ObjectId>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub objects: BTreeMap<ObjectId, Object>,
    /// Every object once, in the order the outliner lists them: those that hang on one object in the order they
    /// stand here.
    pub order: Vec<ObjectId>,
    pub meshes: BTreeMap<MeshId, Arc<MeshNow>>,
    pub collections: BTreeMap<CollectionId, Collection>,
    pub refs: BTreeMap<RefId, refs::Reference>,
    next_object: ObjectId,
    next_mesh: MeshId,
    next_collection: CollectionId,
    next_ref: RefId,
}

pub(crate) fn gone(what: &str, id: u32) -> crate::error::FormatError {
    refuse(format!(
        "The {what} {id} is no longer in the scene: it changed since it was selected. Select again. Nothing was \
         changed"
    ))
}

/// A name as it is kept: without the space around it. Refused when nothing is left or it is too long.
pub(crate) fn named(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(refuse(
            "A name is one line of at least one letter or number. Nothing was changed",
        ));
    }
    if name.chars().count() > MOST_NAME {
        return Err(refuse(format!(
            "A name is {MOST_NAME} characters at most. Nothing was changed"
        )));
    }
    Ok(name.to_owned())
}

impl Scene {
    pub fn object(&self, id: ObjectId) -> Result<&Object> {
        self.objects.get(&id).ok_or_else(|| gone("object", id))
    }

    pub(crate) fn object_mut(&mut self, id: ObjectId) -> Result<&mut Object> {
        self.objects.get_mut(&id).ok_or_else(|| gone("object", id))
    }

    pub fn mesh(&self, id: MeshId) -> Result<&Arc<MeshNow>> {
        self.meshes.get(&id).ok_or_else(|| gone("mesh", id))
    }

    /// A new object at the end of the outliner's order.
    pub(crate) fn add_object(&mut self, object: Object) -> Result<ObjectId> {
        if self.objects.len() >= MOST_OBJECTS {
            return Err(refuse(format!(
                "A scene holds {MOST_OBJECTS} objects at most. Nothing was changed"
            )));
        }
        let id = self.next_object;
        self.next_object = id
            .checked_add(1)
            .ok_or_else(|| refuse("The scene has no number left for another object"))?;
        self.objects.insert(id, object);
        self.order.push(id);
        Ok(id)
    }

    pub(crate) fn add_mesh(&mut self, mesh: Arc<MeshNow>) -> Result<MeshId> {
        let id = self.next_mesh;
        self.next_mesh = id
            .checked_add(1)
            .ok_or_else(|| refuse("The scene has no number left for another mesh"))?;
        self.meshes.insert(id, mesh);
        Ok(id)
    }

    pub(crate) fn add_collection(&mut self, collection: Collection) -> Result<CollectionId> {
        let id = self.next_collection;
        self.next_collection = id
            .checked_add(1)
            .ok_or_else(|| refuse("The scene has no number left for another collection"))?;
        self.collections.insert(id, collection);
        Ok(id)
    }

    pub(crate) fn add_ref(&mut self, reference: refs::Reference) -> Result<RefId> {
        let id = self.next_ref;
        self.next_ref = id
            .checked_add(1)
            .ok_or_else(|| refuse("The scene has no number left for another picture"))?;
        self.refs.insert(id, reference);
        Ok(id)
    }

    /// The objects that hang on `parent`, in the outliner's order.
    pub fn children(&self, parent: Option<ObjectId>) -> Vec<ObjectId> {
        (self.order.iter().copied())
            .filter(|id| self.objects.get(id).is_some_and(|o| o.parent == parent))
            .collect()
    }

    /// `id` and every object under it, each after the one it hangs on.
    pub fn with_all_under(&self, id: ObjectId) -> Vec<ObjectId> {
        let mut out = vec![id];
        let mut at = 0;
        while at < out.len() {
            out.extend(self.children(Some(out[at])));
            at += 1;
        }
        out
    }

    /// Every object with how deep it hangs, as the outliner lists them: each right before what hangs on it.
    pub fn tree(&self) -> Vec<(ObjectId, usize)> {
        let mut out = Vec::with_capacity(self.objects.len());
        let mut open: Vec<(ObjectId, usize)> = (self.children(None).into_iter().rev())
            .map(|id| (id, 0))
            .collect();
        while let Some((id, depth)) = open.pop() {
            out.push((id, depth));
            if depth < MOST_DEPTH {
                open.extend(
                    self.children(Some(id))
                        .into_iter()
                        .rev()
                        .map(|c| (c, depth + 1)),
                );
            }
        }
        out
    }

    /// Whether `id` hangs on `above`, directly or through others.
    pub fn is_under(&self, id: ObjectId, above: ObjectId) -> bool {
        let mut at = self.objects.get(&id).and_then(|o| o.parent);
        // The tree has no ring; the count guards a scene that was not checked yet.
        for _ in 0..=self.objects.len() {
            match at {
                Some(p) if p == above => return true,
                Some(p) => at = self.objects.get(&p).and_then(|o| o.parent),
                None => return false,
            }
        }
        false
    }

    /// The pose of `id` in the scene: its place, under the place of each object it hangs on.
    pub fn world(&self, id: ObjectId) -> Result<Pose> {
        let mut pose = self.object(id)?.place.pose();
        let mut at = self.object(id)?.parent;
        for _ in 0..=self.objects.len() {
            let Some(parent) = at else {
                return Ok(pose);
            };
            let above = self.object(parent)?;
            pose = under(&above.place.pose(), &pose);
            at = above.parent;
        }
        Err(refuse("The scene's tree runs in a ring"))
    }

    /// The pose of what `id` hangs on; the scene's own when it hangs on nothing.
    pub fn world_above(&self, id: ObjectId) -> Result<Pose> {
        match self.object(id)?.parent {
            Some(parent) => self.world(parent),
            None => Ok(SAME),
        }
    }

    /// This scene put back over `now`: itself, but the numbers it gives go on from the highest either has given,
    /// so that a number that named one thing in `now` never names another.
    pub(crate) fn restored_over(&self, now: &Scene) -> Scene {
        Scene {
            next_object: self.next_object.max(now.next_object),
            next_mesh: self.next_mesh.max(now.next_mesh),
            next_collection: self.next_collection.max(now.next_collection),
            next_ref: self.next_ref.max(now.next_ref),
            ..self.clone()
        }
    }

    /// The numbers this scene gives next.
    pub fn numbering(&self) -> Numbering {
        Numbering {
            objects: self.next_object,
            meshes: self.next_mesh,
            collections: self.next_collection,
            refs: self.next_ref,
        }
    }

    /// This scene giving no number below `floor`.
    pub(crate) fn raised(&self, floor: Numbering) -> Scene {
        let at = self.numbering().most(floor);
        Scene {
            next_object: at.objects,
            next_mesh: at.meshes,
            next_collection: at.collections,
            next_ref: at.refs,
            ..self.clone()
        }
    }

    /// The objects that name the mesh `mesh`, in the outliner's order.
    pub fn users(&self, mesh: MeshId) -> Vec<ObjectId> {
        (self.order.iter().copied())
            .filter(|id| self.objects.get(id).is_some_and(|o| o.mesh == Some(mesh)))
            .collect()
    }

    /// Meshes no object names any more are let go.
    pub(crate) fn drop_unused_meshes(&mut self) {
        let used: BTreeSet<MeshId> = self.objects.values().filter_map(|o| o.mesh).collect();
        self.meshes.retain(|id, _| used.contains(id));
    }

    /// What every step leaves true: the order names every object once, a parent is there and the tree has no ring
    /// and is not too deep, an object's mesh and picture are there, a collection names objects that are there.
    pub fn check(&self) -> Result<()> {
        let listed: BTreeSet<ObjectId> = self.order.iter().copied().collect();
        if listed.len() != self.order.len() || listed.len() != self.objects.len() {
            return Err(refuse("The scene's order does not name every object once"));
        }
        for (&id, object) in &self.objects {
            if !listed.contains(&id) {
                return Err(refuse("The scene's order does not name every object once"));
            }
            object.place.check()?;
            if let Some(mesh) = object.mesh {
                self.mesh(mesh)?;
            }
            if let Some(picture) = object.picture
                && !self.refs.contains_key(&picture)
            {
                return Err(gone("picture", picture));
            }
            if object.curve.is_some() && object.mesh.is_some() {
                return Err(refuse("An object is a curve or has a mesh, not both"));
            }
            let ids: BTreeSet<stack::ModifierId> = object.modifiers.iter().map(|m| m.id).collect();
            if ids.len() != object.modifiers.len() || ids.len() > stack::MOST_MODIFIERS {
                return Err(refuse(
                    "An object's modifiers each have a number of their own",
                ));
            }
            let mut depth = 0;
            let mut at = object.parent;
            while let Some(parent) = at {
                depth += 1;
                if depth > MOST_DEPTH {
                    return Err(refuse(format!(
                        "Objects hang on one another {MOST_DEPTH} deep at most, and never in a ring. Nothing was \
                         changed"
                    )));
                }
                at = self.object(parent)?.parent;
            }
        }
        for collection in self.collections.values() {
            if collection.objects.iter().any(|id| !listed.contains(id)) {
                return Err(refuse(
                    "A collection names an object that is not in the scene",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
