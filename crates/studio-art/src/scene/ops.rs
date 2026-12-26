//! The steps that change a scene. Each is a value that is written down and made again: the same step on the same
//! scene gives the same scene and the same numbers, which is what undo, a project file and recovery after a stop
//! rest on.
//!
//! A step names objects by their numbers. One that names an object no longer there, or would leave the scene in a
//! state it cannot be in, is refused whole and in words, and a refused step changes nothing: [`apply`] works on a
//! copy and gives it back only when all of the step was made.
//!
//! Locked objects: a step that moves, reshapes, joins or removes an object is refused while it is locked. Naming,
//! hiding, locking, marking for export, collecting and copying are not: they change nothing of the object's shape or
//! place.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::mesh::{Blobs, MeshNow, MeshStep, blob};
use super::place::Place;
use super::prim::Prim;
use super::refs::Reference;
use super::stack::{self, ModifierId, Shape};
use super::{
    Collection, CollectionId, Object, ObjectId, RefId, Scene, gone, named, ops_mesh, ops_tree,
};
use crate::edit::curve::Curve;
use crate::edit::ops::Outcome;
use crate::edit::{FaceId, Kind, refuse};
use crate::error::Result;

/// The axes a move, a turn or a scale is along: the scene's, or the object's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Axes {
    World,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "how", rename_all = "camelCase")]
pub enum Change {
    Move {
        by: [f32; 3],
    },
    /// Degrees about X, then Y, then Z, about the object's pivot.
    Turn {
        degrees: [f32; 3],
    },
    /// Along X, Y and Z, about the object's pivot.
    Scale {
        by: [f32; 3],
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum SceneOp {
    /// A new object of a starting shape.
    AddPrimitive {
        prim: Prim,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        parent: Option<ObjectId>,
    },
    /// A new object of the mesh file `blob`, which came from the file named `from`.
    AddFile {
        kind: Kind,
        name: String,
        from: String,
        blob: String,
    },
    /// A new object without a mesh, for others to hang on.
    AddGroup {
        name: String,
        #[serde(default)]
        parent: Option<ObjectId>,
    },
    /// The mesh of `object` changed; every object linked to it changes with it.
    Mesh {
        object: ObjectId,
        step: MeshStep,
    },
    /// Each object moved, turned or scaled about its own pivot.
    Transform {
        objects: Vec<ObjectId>,
        change: Change,
        axes: Axes,
    },
    /// The place of an object as typed.
    Place {
        object: ObjectId,
        place: Place,
    },
    /// The point of the object's own space it turns and scales about. The object does not move.
    Pivot {
        object: ObjectId,
        pivot: [f32; 3],
    },
    /// The point `to` of the mesh becomes its origin. No object that shows the mesh moves. `stays`: what hangs on
    /// those objects, and the planes of their Mirror modifiers, stay where they stand too, as every origin asked
    /// since M7.3 has it ([`SceneOp::as_asked_now`]). A step that an earlier studio wrote lacks it and is made again
    /// as it was made then: only the mesh and the objects that show it are told anew.
    Origin {
        object: ObjectId,
        to: [f32; 3],
        #[serde(default)]
        stays: bool,
    },
    Rename {
        object: ObjectId,
        name: String,
    },
    /// Listed before `before` in the outliner; `None`: last.
    Order {
        object: ObjectId,
        before: Option<ObjectId>,
    },
    /// Hung on `parent` (`None`: the scene). `keep`: each stays where it is in the scene.
    Reparent {
        objects: Vec<ObjectId>,
        parent: Option<ObjectId>,
        keep: bool,
    },
    Hide {
        objects: Vec<ObjectId>,
        hidden: bool,
    },
    Lock {
        objects: Vec<ObjectId>,
        locked: bool,
    },
    Export {
        objects: Vec<ObjectId>,
        exported: bool,
    },
    /// Copies of the objects and of all that hangs on them. `linked`: a copy shows the mesh its original shows.
    Duplicate {
        objects: Vec<ObjectId>,
        linked: bool,
    },
    /// Each object gets a mesh of its own: it no longer changes with the objects it was linked to.
    Independent {
        objects: Vec<ObjectId>,
    },
    /// A new object without a mesh that the objects hang on, each staying where it is.
    Group {
        objects: Vec<ObjectId>,
        name: String,
    },
    /// The objects and all that hangs on them.
    Remove {
        objects: Vec<ObjectId>,
    },
    /// The meshes of the objects become one, in the first object's place; the others are gone.
    Merge {
        objects: Vec<ObjectId>,
    },
    /// The faces leave the object's mesh for a new object in the same place.
    Split {
        object: ObjectId,
        faces: Vec<FaceId>,
    },
    CollectionAdd {
        name: String,
    },
    CollectionRename {
        collection: CollectionId,
        name: String,
    },
    CollectionRemove {
        collection: CollectionId,
    },
    CollectionPut {
        collection: CollectionId,
        objects: Vec<ObjectId>,
        inside: bool,
    },
    /// A picture named by where it is kept.
    RefAdd {
        reference: Reference,
    },
    /// A picture's file is now this one.
    RefRelink {
        id: RefId,
        reference: Reference,
    },
    RefRemove {
        id: RefId,
    },
    /// The picture the objects are drawn with; `None`: none.
    Picture {
        objects: Vec<ObjectId>,
        picture: Option<RefId>,
    },
    /// A modifier put on the object's stack at the place `at`, counted from 0 (`None`: last) ([`super::stack`]).
    ModAdd {
        object: ObjectId,
        shape: Shape,
        #[serde(default)]
        at: Option<usize>,
    },
    /// A modifier's numbers as typed. Its kind stays.
    ModSet {
        object: ObjectId,
        modifier: ModifierId,
        shape: Shape,
    },
    /// A modifier moved to the place `to` of its stack, counted from 0.
    ModMove {
        object: ObjectId,
        modifier: ModifierId,
        to: usize,
    },
    /// A modifier switched on or off for the view, for the export, or both (`None`: as it is).
    ModSwitch {
        object: ObjectId,
        modifier: ModifierId,
        #[serde(default)]
        view: Option<bool>,
        #[serde(default)]
        export: Option<bool>,
    },
    /// A second modifier like this one, right after it.
    ModCopy {
        object: ObjectId,
        modifier: ModifierId,
    },
    ModRemove {
        object: ObjectId,
        modifier: ModifierId,
    },
    /// What the object's stack builds becomes its mesh, and the stack is emptied; a curve becomes a mesh.
    ModBake {
        object: ObjectId,
    },
    /// A new curve object.
    CurveAdd {
        curve: Curve,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        parent: Option<ObjectId>,
    },
    /// A curve object's curve as typed.
    CurveSet {
        object: ObjectId,
        curve: Curve,
    },
}

/// A step made.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    pub scene: Scene,
    /// What the step has to say beyond what it did.
    pub notes: Vec<String>,
    /// The objects it made, or that carry the selection on.
    pub objects: Vec<ObjectId>,
    /// What an edit of a mesh made or left selected.
    pub outcome: Option<Outcome>,
}

/// What a step gathers while it is made.
#[derive(Default)]
pub(super) struct Said {
    pub notes: Vec<String>,
    pub objects: Vec<ObjectId>,
    pub outcome: Option<Outcome>,
}

/// The ids without repeats, in the order given, each of an object that is there. Refused when none is given.
pub(super) fn chosen(scene: &Scene, ids: &[ObjectId]) -> Result<Vec<ObjectId>> {
    let mut seen = BTreeSet::new();
    let ids: Vec<ObjectId> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    if ids.is_empty() {
        return Err(refuse("No object is selected. Nothing was changed"));
    }
    for id in &ids {
        scene.object(*id)?;
    }
    Ok(ids)
}

/// Those of `ids` that hang on no other of them.
pub(super) fn roots(scene: &Scene, ids: &[ObjectId]) -> Vec<ObjectId> {
    (ids.iter().copied())
        .filter(|id| !ids.iter().any(|above| scene.is_under(*id, *above)))
        .collect()
}

pub(super) fn quoted(scene: &Scene, id: ObjectId) -> String {
    match scene.objects.get(&id) {
        Some(object) => format!("\"{}\"", object.name),
        None => format!("object {id}"),
    }
}

/// Refused when one of the objects is locked.
pub(super) fn unlocked(scene: &Scene, ids: &[ObjectId]) -> Result<()> {
    match ids
        .iter()
        .find(|id| scene.objects.get(id).is_some_and(|o| o.locked))
    {
        Some(id) => Err(refuse(format!(
            "{} is locked: unlock it first. Nothing was changed",
            quoted(scene, *id)
        ))),
        None => Ok(()),
    }
}

/// `base` when no object has that name, else `base` with the first number from 2 that makes it free.
pub(super) fn free_name(scene: &Scene, base: &str) -> String {
    let taken: BTreeSet<&str> = scene.objects.values().map(|o| o.name.as_str()).collect();
    if !taken.contains(base) {
        return base.to_owned();
    }
    (2u32..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !taken.contains(name.as_str()))
        .unwrap_or_else(|| base.to_owned())
}

pub(super) fn new_object(name: String, parent: Option<ObjectId>, mesh: Option<u32>) -> Object {
    Object {
        name,
        parent,
        mesh,
        place: Place::START,
        hidden: false,
        locked: false,
        exported: true,
        picture: None,
        modifiers: Vec::new(),
        curve: None,
    }
}

fn some(scene: &Scene, ids: &[ObjectId]) -> String {
    let mut seen = BTreeSet::new();
    let ids: Vec<ObjectId> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    match ids.as_slice() {
        [one] => quoted(scene, *one),
        many => format!("{} objects", many.len()),
    }
}

fn three(v: [f32; 3]) -> String {
    format!("{}, {}, {}", v[0], v[1], v[2])
}

impl SceneOp {
    /// The step as it is made when it is asked now, and not made again from a project ([`Op::as_asked_now`] says
    /// why): every field that switches a later rule on is set. A history calls this for each new step.
    ///
    /// [`Op::as_asked_now`]: crate::edit::ops::Op::as_asked_now
    #[must_use]
    pub fn as_asked_now(self) -> Self {
        match self {
            SceneOp::Origin { object, to, .. } => SceneOp::Origin {
                object,
                to,
                stays: true,
            },
            SceneOp::Mesh {
                object,
                step: MeshStep::Edit { op },
            } => SceneOp::Mesh {
                object,
                step: MeshStep::Edit {
                    op: op.as_asked_now(),
                },
            },
            other => other,
        }
    }

    /// The step in words, on the scene it is made on: only what it changes.
    pub fn words(&self, before: &Scene) -> String {
        let s = |ids: &[ObjectId]| some(before, ids);
        let q = |id: &ObjectId| quoted(before, *id);
        match self {
            SceneOp::AddPrimitive { prim, .. } => format!("Added: {}", prim.words()),
            SceneOp::AddFile { name, from, .. } => format!("Added \"{name}\" from {from}"),
            SceneOp::AddGroup { name, .. } => format!("Added the empty object \"{name}\""),
            SceneOp::Mesh { object, step } => format!("{}: {}", q(object), step.words()),
            SceneOp::Transform {
                objects,
                change,
                axes,
            } => {
                let along = match axes {
                    Axes::World => "the scene's axes",
                    Axes::Local => "its own axes",
                };
                match change {
                    Change::Move { by } => {
                        format!("Moved {} by {} along {along}", s(objects), three(*by))
                    }
                    Change::Turn { degrees } => format!(
                        "Turned {} by {} degrees about {along}",
                        s(objects),
                        three(*degrees)
                    ),
                    Change::Scale { by } => {
                        format!("Scaled {} by {} along {along}", s(objects), three(*by))
                    }
                }
            }
            SceneOp::Place { object, .. } => format!("Place of {} typed", q(object)),
            SceneOp::Pivot { object, pivot } => {
                format!("Pivot of {} put at {}", q(object), three(*pivot))
            }
            SceneOp::Origin { object, to, .. } => {
                format!("Origin of the mesh of {} put at {}", q(object), three(*to))
            }
            SceneOp::Rename { object, name } => format!("{} named \"{name}\"", q(object)),
            SceneOp::Order { object, before: at } => match at {
                Some(at) => format!("{} listed before {}", q(object), q(at)),
                None => format!("{} listed last", q(object)),
            },
            SceneOp::Reparent {
                objects, parent, ..
            } => match parent {
                Some(parent) => format!("{} hung on {}", s(objects), q(parent)),
                None => format!("{} hung on the scene", s(objects)),
            },
            SceneOp::Hide { objects, hidden } => {
                format!(
                    "{} {}",
                    s(objects),
                    if *hidden { "hidden" } else { "shown" }
                )
            }
            SceneOp::Lock { objects, locked } => format!(
                "{} {}",
                s(objects),
                if *locked { "locked" } else { "unlocked" }
            ),
            SceneOp::Export { objects, exported } => format!(
                "{} {}",
                s(objects),
                if *exported {
                    "marked for export"
                } else {
                    "left out of the export"
                }
            ),
            SceneOp::Duplicate { objects, linked } => format!(
                "{} copied{}",
                s(objects),
                if *linked { ", linked" } else { "" }
            ),
            SceneOp::Independent { objects } => format!("{} made independent", s(objects)),
            SceneOp::Group { objects, name } => format!("{} grouped as \"{name}\"", s(objects)),
            SceneOp::Remove { objects } => format!("{} removed", s(objects)),
            SceneOp::Merge { objects } => match objects.first() {
                Some(first) => format!("{} joined into {}", s(objects), q(first)),
                None => "Joined".to_owned(),
            },
            SceneOp::Split { object, faces } => {
                let what = if faces.len() == 1 { "face" } else { "faces" };
                format!("{} {what} split off {}", faces.len(), q(object))
            }
            SceneOp::CollectionAdd { name } => format!("Collection \"{name}\" added"),
            SceneOp::CollectionRename { name, .. } => format!("Collection named \"{name}\""),
            SceneOp::CollectionRemove { collection } => match before.collections.get(collection) {
                Some(c) => format!("Collection \"{}\" removed", c.name),
                None => "Collection removed".to_owned(),
            },
            SceneOp::CollectionPut {
                objects, inside, ..
            } => format!(
                "{} {} a collection",
                s(objects),
                if *inside { "put into" } else { "taken out of" }
            ),
            SceneOp::RefAdd { reference } => format!("Picture {} named", reference.path),
            SceneOp::RefRelink { reference, .. } => {
                format!("Picture found again at {}", reference.path)
            }
            SceneOp::RefRemove { .. } => "Picture no longer named".to_owned(),
            SceneOp::Picture { objects, picture } => match picture {
                Some(_) => format!("{} given a picture", s(objects)),
                None => format!("{} left without a picture", s(objects)),
            },
            SceneOp::ModAdd { object, shape, .. } => {
                format!("{} added to {}", shape.name(), q(object))
            }
            SceneOp::ModSet { object, shape, .. } => {
                format!("{} of {} changed", shape.name(), q(object))
            }
            SceneOp::ModMove {
                object,
                modifier,
                to,
            } => format!(
                "{} of {} moved to place {}",
                modifier_name(before, *object, *modifier),
                q(object),
                to + 1
            ),
            SceneOp::ModSwitch {
                object,
                modifier,
                view,
                export,
            } => {
                let onoff = |on: bool| if on { "on" } else { "off" };
                let what = match (view, export) {
                    (Some(v), Some(e)) if v == e => {
                        format!("switched {} in the view and for the export", onoff(*v))
                    }
                    (Some(v), Some(e)) => format!(
                        "switched {} in the view and {} for the export",
                        onoff(*v),
                        onoff(*e)
                    ),
                    (Some(v), None) => format!("switched {} in the view", onoff(*v)),
                    (None, Some(e)) => format!("switched {} for the export", onoff(*e)),
                    (None, None) => "switched".to_owned(),
                };
                format!(
                    "{} of {} {what}",
                    modifier_name(before, *object, *modifier),
                    q(object)
                )
            }
            SceneOp::ModCopy { object, modifier } => format!(
                "{} of {} copied",
                modifier_name(before, *object, *modifier),
                q(object)
            ),
            SceneOp::ModRemove { object, modifier } => format!(
                "{} of {} removed",
                modifier_name(before, *object, *modifier),
                q(object)
            ),
            SceneOp::ModBake { object } => match before.objects.get(object) {
                Some(o) if o.curve.is_some() => format!("{} turned into a mesh", q(object)),
                _ => format!("{} baked: its modifiers became its mesh", q(object)),
            },
            SceneOp::CurveAdd { curve, .. } => {
                format!("Added: Curve of {} points", curve.points.len())
            }
            SceneOp::CurveSet { object, .. } => format!("Curve {} changed", q(object)),
        }
    }
}

/// The kind of a modifier of the object, as its row is named.
fn modifier_name(scene: &Scene, object: ObjectId, modifier: ModifierId) -> &'static str {
    (scene.objects.get(&object))
        .and_then(|o| o.modifiers.iter().find(|m| m.id == modifier))
        .map_or("Modifier", |m| m.shape.name())
}

fn under_ok(scene: &Scene, parent: Option<ObjectId>) -> Result<()> {
    match parent {
        Some(parent) => scene.object(parent).map(|_| ()),
        None => Ok(()),
    }
}

fn flag(
    scene: &mut Scene,
    ids: &[ObjectId],
    said: &mut Said,
    set: impl Fn(&mut Object),
) -> Result<()> {
    let ids = chosen(scene, ids)?;
    for id in &ids {
        set(scene.object_mut(*id)?);
    }
    said.objects = ids;
    Ok(())
}

fn collection_mut(scene: &mut Scene, id: CollectionId) -> Result<&mut Collection> {
    (scene.collections.get_mut(&id)).ok_or_else(|| gone("collection", id))
}

fn reference_ok(reference: &Reference) -> Result<()> {
    let hex =
        reference.sha256.len() == 64 && reference.sha256.bytes().all(|b| b.is_ascii_hexdigit());
    if reference.path.trim().is_empty() || reference.path.contains('\0') || !hex {
        return Err(refuse(
            "A picture is named by where its file is and by the file's SHA-256. Nothing was changed",
        ));
    }
    Ok(())
}

fn made(scene: &mut Scene, op: &SceneOp, blobs: &Blobs, said: &mut Said) -> Result<()> {
    match op {
        SceneOp::AddPrimitive { prim, name, parent } => {
            under_ok(scene, *parent)?;
            let name = match name {
                Some(name) => named(name)?,
                None => free_name(scene, prim.name()),
            };
            let mesh = scene.add_mesh(std::sync::Arc::new(super::prim::make(prim)?))?;
            said.objects = vec![scene.add_object(new_object(name, *parent, Some(mesh)))?];
        }
        SceneOp::AddFile {
            kind,
            name,
            from,
            blob: file,
        } => {
            let bytes = std::sync::Arc::clone(blob(blobs, file)?);
            let mesh =
                scene.add_mesh(std::sync::Arc::new(MeshNow::of_file(*kind, bytes, from)?))?;
            said.objects = vec![scene.add_object(new_object(named(name)?, None, Some(mesh)))?];
        }
        SceneOp::AddGroup { name, parent } => {
            under_ok(scene, *parent)?;
            said.objects = vec![scene.add_object(new_object(named(name)?, *parent, None))?];
        }
        SceneOp::Mesh { object, step } => ops_mesh::stepped(scene, *object, step, blobs, said)?,
        SceneOp::Transform {
            objects,
            change,
            axes,
        } => ops_tree::transform(scene, objects, *change, *axes, said)?,
        SceneOp::Place { object, place } => {
            unlocked(scene, &[*object])?;
            place.check()?;
            scene.object_mut(*object)?.place = *place;
            said.objects = vec![*object];
        }
        SceneOp::Pivot { object, pivot } => {
            unlocked(scene, &[*object])?;
            let object_now = scene.object_mut(*object)?;
            object_now.place = object_now.place.about(*pivot)?;
            said.objects = vec![*object];
        }
        SceneOp::Origin { object, to, stays } => {
            ops_mesh::origin(scene, *object, *to, *stays, said)?;
        }
        SceneOp::Rename { object, name } => {
            scene.object_mut(*object)?.name = named(name)?;
            said.objects = vec![*object];
        }
        SceneOp::Order { object, before } => ops_tree::order(scene, *object, *before, said)?,
        SceneOp::Reparent {
            objects,
            parent,
            keep,
        } => ops_tree::reparent(scene, objects, *parent, *keep, said)?,
        SceneOp::Hide { objects, hidden } => flag(scene, objects, said, |o| o.hidden = *hidden)?,
        SceneOp::Lock { objects, locked } => flag(scene, objects, said, |o| o.locked = *locked)?,
        SceneOp::Export { objects, exported } => {
            flag(scene, objects, said, |o| o.exported = *exported)?;
        }
        SceneOp::Duplicate { objects, linked } => {
            ops_tree::duplicate(scene, objects, *linked, said)?;
        }
        SceneOp::Independent { objects } => ops_mesh::independent(scene, objects, said)?,
        SceneOp::Group { objects, name } => ops_tree::group(scene, objects, name, said)?,
        SceneOp::Remove { objects } => ops_tree::remove(scene, objects, said)?,
        SceneOp::Merge { objects } => ops_mesh::merge(scene, objects, said)?,
        SceneOp::Split { object, faces } => ops_mesh::split(scene, *object, faces, said)?,
        SceneOp::CollectionAdd { name } => {
            scene.add_collection(Collection {
                name: named(name)?,
                objects: BTreeSet::new(),
            })?;
        }
        SceneOp::CollectionRename { collection, name } => {
            collection_mut(scene, *collection)?.name = named(name)?;
        }
        SceneOp::CollectionRemove { collection } => {
            (scene.collections.remove(collection))
                .ok_or_else(|| gone("collection", *collection))?;
        }
        SceneOp::CollectionPut {
            collection,
            objects,
            inside,
        } => {
            let ids = chosen(scene, objects)?;
            let into = collection_mut(scene, *collection)?;
            for id in &ids {
                if *inside {
                    into.objects.insert(*id);
                } else {
                    into.objects.remove(id);
                }
            }
            said.objects = ids;
        }
        SceneOp::RefAdd { reference } => {
            reference_ok(reference)?;
            scene.add_ref(reference.clone())?;
        }
        SceneOp::RefRelink { id, reference } => {
            reference_ok(reference)?;
            let at = scene.refs.get_mut(id).ok_or_else(|| gone("picture", *id))?;
            *at = reference.clone();
        }
        SceneOp::RefRemove { id } => {
            if let Some(user) = scene.objects.values().find(|o| o.picture == Some(*id)) {
                return Err(refuse(format!(
                    "\"{}\" is drawn with that picture: give it another, or none, first. Nothing was changed",
                    user.name
                )));
            }
            scene.refs.remove(id).ok_or_else(|| gone("picture", *id))?;
        }
        SceneOp::Picture { objects, picture } => {
            if let Some(id) = picture
                && !scene.refs.contains_key(id)
            {
                return Err(gone("picture", *id));
            }
            flag(scene, objects, said, |o| o.picture = *picture)?;
        }
        SceneOp::ModAdd { object, shape, at } => stack::add(scene, *object, shape, *at, said)?,
        SceneOp::ModSet {
            object,
            modifier,
            shape,
        } => stack::set(scene, *object, *modifier, shape, said)?,
        SceneOp::ModMove {
            object,
            modifier,
            to,
        } => stack::moved(scene, *object, *modifier, *to, said)?,
        SceneOp::ModSwitch {
            object,
            modifier,
            view,
            export,
        } => stack::switched(scene, *object, *modifier, *view, *export, said)?,
        SceneOp::ModCopy { object, modifier } => stack::copied(scene, *object, *modifier, said)?,
        SceneOp::ModRemove { object, modifier } => {
            stack::removed(scene, *object, *modifier, said)?;
        }
        SceneOp::ModBake { object } => stack::baked(scene, *object, said)?,
        SceneOp::CurveAdd {
            curve,
            name,
            parent,
        } => stack::curve_added(scene, curve, name.as_deref(), *parent, said)?,
        SceneOp::CurveSet { object, curve } => {
            stack::curve_set(scene, *object, curve, said)?;
        }
    }
    Ok(())
}

/// What a step is refused for when it is made new, and not when a project's step is made again: a rule added
/// later must not shut out a project an earlier studio wrote with such a step in it. The rules: a mesh is not
/// reshaped through an object linked to a locked one; a picture's size is a number the studio's page holds exactly;
/// an origin is not moved under a modifier that bends the mesh about it, nor so far that the points lose their
/// places.
pub fn asked(scene: &Scene, op: &SceneOp) -> Result<()> {
    match op {
        SceneOp::Origin { object, to, .. } => ops_mesh::origin_asked(scene, *object, *to),
        SceneOp::Mesh { object, .. } | SceneOp::Split { object, .. } => {
            ops_mesh::linked_unlocked(scene, *object)
        }
        SceneOp::RefAdd { reference } | SceneOp::RefRelink { reference, .. }
            if reference.size > super::MOST_WHOLE =>
        {
            Err(refuse(format!(
                "No file is {} bytes large: the picture's size does not read. Nothing was changed",
                reference.size
            )))
        }
        _ => Ok(()),
    }
}

/// The step made on a copy of `before`. Refused, nothing of it is made and `before` stands. A step that is made new
/// is asked first ([`asked`]).
pub fn apply(before: &Scene, op: &SceneOp, blobs: &Blobs) -> Result<Made> {
    let mut scene = before.clone();
    let mut said = Said::default();
    made(&mut scene, op, blobs, &mut said)?;
    scene.check()?;
    Ok(Made {
        scene,
        notes: said.notes,
        objects: said.objects,
        outcome: said.outcome,
    })
}

/// What an edit of points and faces is refused for when it leaves its mesh as it was ([`edit_left_as_it_was`]).
pub const NOTHING_EDITED: &str = "This edit changes nothing of the mesh: no step was added.";

/// Whether `op` is an edit of the points and faces of a mesh that left that mesh in `after` as it was in `before`:
/// the same bytes for the game's file and, where the scene carried the source mesh, the same source mesh (two points
/// made one where both lay change no byte and do change the mesh). Such an edit is no step when it is asked new; one
/// a project holds is made again as it was made then.
pub fn edit_left_as_it_was(before: &Scene, after: &Scene, op: &SceneOp) -> bool {
    let SceneOp::Mesh {
        object,
        step: MeshStep::Edit { .. },
    } = op
    else {
        return false;
    };
    let of = |scene: &Scene| {
        let mesh = scene.objects.get(object)?.mesh?;
        scene.meshes.get(&mesh).cloned()
    };
    match (of(before), of(after)) {
        (Some(was), Some(now)) => {
            was.bytes == now.bytes && (was.mesh.is_none() || was.mesh == now.mesh)
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
