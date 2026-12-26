//! The steps of a scene that change source meshes: an edit of one, its origin, links let go, meshes joined and
//! split ([`super::ops`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use super::join::gathered;
use super::mesh::{Blobs, MeshNow, MeshStep};
use super::ops::{Said, chosen, free_name, quoted, unlocked};
use super::place::{SAME, back, under};
use super::stack::Shape;
use super::{MeshId, ObjectId, Scene};
use crate::edit::ops::{How, Op};
use crate::edit::{FaceId, Kind, file, held, refuse};
use crate::error::Result;

/// The mesh of `id`; refused in words for an object that has none.
fn mesh_of(scene: &Scene, id: ObjectId) -> Result<MeshId> {
    let object = scene.object(id)?;
    object.mesh.ok_or_else(|| {
        if object.curve.is_some() {
            refuse(format!(
                "{} is a curve, which has no points and faces of its own yet: turn it into a mesh first. Nothing \
                 was changed",
                quoted(scene, id)
            ))
        } else {
            refuse(format!(
                "{} has no mesh: it only holds other objects. Nothing was changed",
                quoted(scene, id)
            ))
        }
    })
}

/// A mesh changes for every object linked to it, so a locked one among them keeps its shape: the object's mesh is
/// not reshaped while one is. Asked of a step that is made new only ([`super::ops::asked`]).
pub(super) fn linked_unlocked(scene: &Scene, object: ObjectId) -> Result<()> {
    match scene.objects.get(&object).and_then(|o| o.mesh) {
        Some(mesh) => unlocked(scene, &scene.users(mesh)),
        None => Ok(()),
    }
}

/// Says which other objects show the mesh, when any does.
fn linked_note(scene: &Scene, mesh: MeshId, but: ObjectId, said: &mut Said) {
    let others: Vec<String> = (scene.users(mesh).into_iter())
        .filter(|id| *id != but)
        .map(|id| quoted(scene, id))
        .collect();
    if !others.is_empty() {
        said.notes.push(format!(
            "Linked to it and changed with it: {}.",
            others.join(", ")
        ));
    }
}

pub(super) fn stepped(
    scene: &mut Scene,
    object: ObjectId,
    step: &MeshStep,
    blobs: &Blobs,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let mesh = mesh_of(scene, object)?;
    let made = scene.mesh(mesh)?.stepped(step, blobs)?;
    scene.meshes.insert(mesh, Arc::new(made.mesh));
    said.notes.extend(made.notes);
    said.outcome = made.outcome;
    said.objects = vec![object];
    linked_note(scene, mesh, object, said);
    Ok(())
}

/// What a new origin is refused for and one read from a project is not ([`super::ops::asked`]).
pub(super) fn origin_asked(scene: &Scene, object: ObjectId, to: [f32; 3]) -> Result<()> {
    let mesh = mesh_of(scene, object)?;
    // A modifier that bends the mesh about its origin would build another shape from then on, in the view and in
    // the game's file, and no number of it can be changed to make up for that.
    for id in scene.users(mesh) {
        let bends = |m: &super::stack::Modifier| matches!(m.shape, Shape::Deform { .. });
        if scene.object(id)?.modifiers.iter().any(bends) {
            return Err(refuse(format!(
                "{} has a Deform modifier, which bends the mesh about its origin: with the origin elsewhere it \
                 would build another shape. Bake or remove the modifier first. Nothing was changed",
                quoted(scene, id)
            )));
        }
    }
    // A point is told from the origin in the numbers a file holds: from an origin far away, the numbers no longer
    // tell two points of the mesh apart, and moving the origin back does not bring them back.
    let Ok(source) = scene.mesh(mesh)?.source() else {
        return Ok(());
    };
    /// Below this no file of the game tells two places apart at the sizes its models have; a place far from the
    /// origin it has now is told that much more coarsely already.
    const KEPT: f64 = 1e-4;
    let lost = source.points.values().any(|p| {
        (0..3).any(|k| {
            let (at, o) = (f64::from(p.at[k]), f64::from(to[k]));
            let told = f64::from((at - o) as f32) + o;
            (told - at).abs() > KEPT + at.abs() * 8.0 * f64::from(f32::EPSILON)
        })
    });
    if lost && to.iter().all(|v| v.is_finite()) {
        return Err(refuse(
            "That origin is so far from the mesh that its points could not keep their places: told from there, \
             the numbers a file holds no longer tell them apart. Nothing was changed",
        ));
    }
    Ok(())
}

pub(super) fn origin(
    scene: &mut Scene,
    object: ObjectId,
    to: [f32; 3],
    stays: bool,
    said: &mut Said,
) -> Result<()> {
    let mesh = mesh_of(scene, object)?;
    let users = scene.users(mesh);
    unlocked(scene, &users)?;
    let now = Arc::clone(scene.mesh(mesh)?);
    if now.kind == Kind::Character {
        return Err(refuse(
            "A character mesh lies where its bones put it: its origin is the skeleton's and is not moved. Nothing was \
             changed",
        ));
    }
    if to.iter().any(|v| !v.is_finite()) {
        return Err(refuse(
            "An origin is made of numbers: one of these is none. Nothing was changed",
        ));
    }
    if to == [0.0; 3] {
        return Err(refuse(
            "The mesh's origin is there already. Nothing was changed",
        ));
    }
    let points = now.source()?.points.keys().copied().collect();
    let by = to.map(|v| -f64::from(v));
    let shift = MeshStep::Edit {
        op: Op::Transform {
            points,
            m: [
                [1.0, 0.0, 0.0, by[0]],
                [0.0, 1.0, 0.0, by[1]],
                [0.0, 0.0, 1.0, by[2]],
            ],
            how: How::Move,
        },
    };
    let made = now.stepped(&shift, &Blobs::new())?;
    scene.meshes.insert(mesh, Arc::new(made.mesh));
    said.notes.extend(made.notes);
    // Every object that shows the mesh stays where it is: its pivot is the same point of the scene as before.
    let mut planes = 0usize;
    for &id in &users {
        let object = scene.object_mut(id)?;
        for k in 0..3 {
            let o = f64::from(to[k]);
            object.place.pivot[k] = held(f64::from(object.place.pivot[k]) - o)?;
            object.place.moved[k] = held(f64::from(object.place.moved[k]) + o)?;
        }
        object.place.check()?;
        // A mirror's plane lies at a place of the mesh: it goes with the mesh, so the same is built. (A step an
        // earlier studio wrote has no `stays`: it is made again as it was made then, and this is left out.)
        for modifier in (object.modifiers.iter_mut()).filter(|_| stays) {
            if let Shape::Mirror { axis, at, .. } = &mut modifier.shape {
                let o = to.get(usize::from(*axis)).copied().unwrap_or(0.0);
                *at = held(f64::from(*at) - f64::from(o))?;
                planes += 1;
            }
        }
    }
    // What hangs on one of them is placed from that object's origin, which is elsewhere now: its place is told
    // anew from there, and it stands where it stood.
    let hung: Vec<ObjectId> = (scene.objects.iter())
        .filter(|(_, o)| stays && o.parent.is_some_and(|p| users.contains(&p)))
        .map(|(id, _)| *id)
        .collect();
    for &id in &hung {
        let place = &mut scene.object_mut(id)?.place;
        for k in 0..3 {
            place.moved[k] = held(f64::from(place.moved[k]) - f64::from(to[k]))?;
        }
        place.check()?;
    }
    if planes > 0 {
        let s = if planes == 1 { "" } else { "s" };
        said.notes.push(format!(
            "The plane of {planes} Mirror modifier{s} moved with the origin."
        ));
    }
    match hung.len() {
        0 => {}
        1 => (said.notes).push("1 object that hangs on them stays where it stands.".to_owned()),
        n => (said.notes).push(format!(
            "{n} objects that hang on them stay where they stand."
        )),
    }
    said.objects = vec![object];
    linked_note(scene, mesh, object, said);
    Ok(())
}

pub(super) fn independent(scene: &mut Scene, objects: &[ObjectId], said: &mut Said) -> Result<()> {
    let ids = chosen(scene, objects)?;
    let mut freed = Vec::new();
    for id in &ids {
        let Some(mesh) = scene.object(*id)?.mesh else {
            continue;
        };
        // The last object that shows a mesh keeps it: it is linked to nothing any more.
        if scene.users(mesh).len() < 2 {
            continue;
        }
        let own = scene.add_mesh(Arc::clone(scene.mesh(mesh)?))?;
        scene.object_mut(*id)?.mesh = Some(own);
        freed.push(*id);
    }
    if freed.is_empty() {
        return Err(refuse(
            "None of these is linked to another object: each has a mesh of its own already. Nothing was changed",
        ));
    }
    said.objects = freed;
    Ok(())
}

pub(super) fn merge(scene: &mut Scene, objects: &[ObjectId], said: &mut Said) -> Result<()> {
    let ids = chosen(scene, objects)?;
    unlocked(scene, &ids)?;
    let [first, others @ ..] = ids.as_slice() else {
        return Err(refuse("No object is selected"));
    };
    if others.is_empty() {
        return Err(refuse(
            "Joining takes two objects or more: the first selected is the one the others are joined into. Nothing \
             was changed",
        ));
    }
    // A join takes the meshes as they are edited, not as a stack builds them: what a stack builds would be lost.
    if let Some(id) = (ids.iter()).find(|id| {
        scene
            .objects
            .get(id)
            .is_some_and(|o| !o.modifiers.is_empty())
    }) {
        return Err(refuse(format!(
            "{} has modifiers, and a join takes the meshes without them: bake or remove them first. Nothing was \
             changed",
            quoted(scene, *id)
        )));
    }
    for id in others {
        if !scene.children(Some(*id)).is_empty() {
            return Err(refuse(format!(
                "Objects hang on {}, which would be gone after the join: hang them elsewhere first. Nothing was \
                 changed",
                quoted(scene, *id)
            )));
        }
    }
    let into =
        back(&scene.world(*first)?).ok_or_else(|| refuse("The first object is pressed flat"))?;
    let mut parts = Vec::with_capacity(ids.len());
    for id in &ids {
        let mesh = Arc::clone(scene.mesh(mesh_of(scene, *id)?)?);
        let pose = if id == first {
            SAME
        } else {
            under(&into, &scene.world(*id)?)
        };
        parts.push((quoted(scene, *id), mesh, pose));
    }
    let pictures: BTreeSet<_> = (ids.iter())
        .filter_map(|id| scene.objects.get(id).and_then(|o| o.picture))
        .collect();
    if pictures.len() > 1 {
        said.notes.push(format!(
            "These objects were drawn with {} pictures: the joined one keeps the picture of {}, and the faces of \
             the others now show parts of it.",
            pictures.len(),
            quoted(scene, *first)
        ));
    }
    let mut joined = gathered(&parts)?;
    let before = &parts[0].1.bytes;
    let baked = file::bake(&mut joined, before)?;
    // What the file could not keep of the joined mesh is said, as it is of any mesh that is written.
    said.notes.extend(baked.notes);
    let names: Vec<&str> = parts.iter().map(|p| p.0.as_str()).collect();
    let mesh = scene.add_mesh(Arc::new(MeshNow {
        kind: joined.kind,
        bytes: Arc::new(baked.bytes),
        mesh: Some(Arc::new(joined)),
        from: format!("Joined: {}", names.join(", ")),
        era: 0,
    }))?;
    scene.object_mut(*first)?.mesh = Some(mesh);
    for id in others {
        scene.objects.remove(id);
        for collection in scene.collections.values_mut() {
            collection.objects.remove(id);
        }
    }
    scene.order.retain(|id| !others.contains(id));
    scene.drop_unused_meshes();
    said.objects = vec![*first];
    Ok(())
}

pub(super) fn split(
    scene: &mut Scene,
    object: ObjectId,
    faces: &[FaceId],
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let mesh = mesh_of(scene, object)?;
    let now = Arc::clone(scene.mesh(mesh)?);
    let source = now.source()?;
    let chosen: BTreeSet<FaceId> = faces.iter().copied().collect();
    if chosen.is_empty() {
        return Err(refuse("No face is selected. Nothing was changed"));
    }
    if let Some(missing) = chosen.iter().find(|id| !source.faces.contains_key(id)) {
        return Err(refuse(format!(
            "Face {missing} is no longer in the mesh: it changed since it was selected. Select again. Nothing was \
             changed"
        )));
    }
    let rest: Vec<FaceId> = (source.faces.keys().copied())
        .filter(|id| !chosen.contains(id))
        .collect();
    if rest.is_empty() {
        return Err(refuse(
            "Those are all the faces of the mesh: nothing would be left to split them off. Nothing was changed",
        ));
    }
    // The part: the mesh without the rest. The object: the mesh without the part.
    let mut part = (*source).clone();
    Op::Delete { faces: rest }.on(&mut part)?;
    let baked = file::bake(&mut part, &now.bytes)?;
    said.notes.extend(baked.notes);
    let part = scene.add_mesh(Arc::new(MeshNow {
        kind: now.kind,
        bytes: Arc::new(baked.bytes),
        mesh: Some(Arc::new(part)),
        from: format!("Split off {}", quoted(scene, object)),
        era: 0,
    }))?;
    let left = now.stepped(
        &MeshStep::Edit {
            op: Op::Delete {
                faces: chosen.into_iter().collect(),
            },
        },
        &Blobs::new(),
    )?;
    scene.meshes.insert(mesh, Arc::new(left.mesh));
    said.notes.extend(left.notes);
    let mut made = scene.object(object)?.clone();
    made.name = free_name(scene, &format!("{} part", made.name));
    made.mesh = Some(part);
    let made = scene.add_object(made)?;
    // Listed right after the object it came from.
    scene.order.retain(|id| *id != made);
    let at =
        (scene.order.iter().position(|id| *id == object)).map_or(scene.order.len(), |at| at + 1);
    scene.order.insert(at, made);
    said.objects = vec![made];
    linked_note(scene, mesh, object, said);
    Ok(())
}
