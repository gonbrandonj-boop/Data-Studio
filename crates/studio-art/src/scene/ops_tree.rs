//! The steps of a scene that move objects and change its tree ([`super::ops`]).

use std::collections::BTreeMap;

use super::ops::{Axes, Change, Said, chosen, free_name, new_object, quoted, roots, unlocked};
use super::place::{Place, Pose, back, direction, placed, point, then, turned_by, under};
use super::{MeshId, ObjectId, Scene, named};
use crate::edit::{held, refuse};
use crate::error::Result;

fn numbers(v: [f32; 3]) -> Result<[f64; 3]> {
    if v.iter().any(|x| !x.is_finite()) {
        return Err(refuse(
            "A move, a turn and a scale are made of numbers: one of these is none. Nothing was changed",
        ));
    }
    Ok(v.map(f64::from))
}

fn held3(v: [f64; 3]) -> Result<[f32; 3]> {
    Ok([held(v[0])?, held(v[1])?, held(v[2])?])
}

/// The pose that does `l` (three rows of three) about the point `c`.
fn about(l: [[f64; 3]; 3], c: [f64; 3]) -> Pose {
    [0, 1, 2].map(|i| {
        let turned = l[i][0] * c[0] + l[i][1] * c[1] + l[i][2] * c[2];
        [l[i][0], l[i][1], l[i][2], c[i] - turned]
    })
}

fn linear(m: &Pose) -> [[f64; 3]; 3] {
    m.map(|row| [row[0], row[1], row[2]])
}

fn unit(q: [f64; 4]) -> Result<[f32; 4]> {
    let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err(refuse("That turn is no rotation. Nothing was changed"));
    }
    Ok([
        held(q[0] / length)?,
        held(q[1] / length)?,
        held(q[2] / length)?,
        held(q[3] / length)?,
    ])
}

fn not_flat() -> crate::error::FormatError {
    refuse(
        "An object above this one is pressed flat: nothing can be placed under it. Nothing was changed",
    )
}

/// The place of `id` after `l` was done to it in the scene, about where its pivot lies there.
fn in_the_scene(scene: &Scene, id: ObjectId, l: [[f64; 3]; 3]) -> Result<Place> {
    let object = scene.object(id)?;
    let above = scene.world_above(id)?;
    let world = under(&above, &object.place.pose());
    let centre = point(&world, object.place.pivot.map(f64::from));
    let after = under(&about(l, centre), &world);
    let local = under(&back(&above).ok_or_else(not_flat)?, &after);
    placed(&local, object.place.pivot, &object.place).map_err(|e| {
        refuse(format!(
            "{} cannot be turned or scaled that way: {e}",
            quoted(scene, id)
        ))
    })
}

fn changed(scene: &Scene, id: ObjectId, change: Change, axes: Axes) -> Result<Place> {
    let place = scene.object(id)?.place;
    let own = Place {
        turned: place.turned,
        ..Place::START
    }
    .pose();
    Ok(match (change, axes) {
        (Change::Move { by }, Axes::World) => {
            let above = back(&scene.world_above(id)?).ok_or_else(not_flat)?;
            let by = direction(&above, numbers(by)?);
            let moved = place.moved.map(f64::from);
            Place {
                moved: held3([moved[0] + by[0], moved[1] + by[1], moved[2] + by[2]])?,
                ..place
            }
        }
        (Change::Move { by }, Axes::Local) => {
            let by = direction(&own, numbers(by)?);
            let moved = place.moved.map(f64::from);
            Place {
                moved: held3([moved[0] + by[0], moved[1] + by[1], moved[2] + by[2]])?,
                ..place
            }
        }
        (Change::Turn { degrees }, Axes::Local) => {
            numbers(degrees)?;
            // About its own axes: the new turn first, then the one it had.
            let turn = then(
                turned_by(degrees).map(f64::from),
                place.turned.map(f64::from),
            );
            Place {
                turned: unit(turn)?,
                ..place
            }
        }
        (Change::Turn { degrees }, Axes::World) => {
            numbers(degrees)?;
            let turn = Place {
                turned: turned_by(degrees),
                ..Place::START
            };
            in_the_scene(scene, id, linear(&turn.pose()))?
        }
        (Change::Scale { by }, axes) => {
            let by = numbers(by)?;
            if by.contains(&0.0) {
                return Err(refuse(
                    "A scale of 0 would press the object flat, and nothing could scale it back. Nothing was changed",
                ));
            }
            match axes {
                Axes::Local => {
                    let s = place.scaled.map(f64::from);
                    Place {
                        scaled: held3([s[0] * by[0], s[1] * by[1], s[2] * by[2]])?,
                        ..place
                    }
                }
                Axes::World => {
                    let l = [[by[0], 0.0, 0.0], [0.0, by[1], 0.0], [0.0, 0.0, by[2]]];
                    in_the_scene(scene, id, l)?
                }
            }
        }
    })
}

pub(super) fn transform(
    scene: &mut Scene,
    objects: &[ObjectId],
    change: Change,
    axes: Axes,
    said: &mut Said,
) -> Result<()> {
    let ids = chosen(scene, objects)?;
    unlocked(scene, &ids)?;
    // Each from the scene as it was: an object and one it hangs on are both moved by what was asked, once.
    let was = scene.clone();
    for id in roots(&was, &ids) {
        let place = changed(&was, id, change, axes)?;
        place.check()?;
        scene.object_mut(id)?.place = place;
    }
    said.objects = ids;
    Ok(())
}

pub(super) fn order(
    scene: &mut Scene,
    object: ObjectId,
    before: Option<ObjectId>,
    said: &mut Said,
) -> Result<()> {
    scene.object(object)?;
    if before == Some(object) {
        return Err(refuse(
            "An object cannot be listed before itself. Nothing was changed",
        ));
    }
    scene.order.retain(|id| *id != object);
    let at = match before {
        Some(before) => {
            scene.object(before)?;
            (scene.order.iter().position(|id| *id == before)).unwrap_or(scene.order.len())
        }
        None => scene.order.len(),
    };
    scene.order.insert(at, object);
    said.objects = vec![object];
    Ok(())
}

/// `id` hung on `parent`, staying where it is in the scene when `keep`.
fn hang(scene: &mut Scene, id: ObjectId, parent: Option<ObjectId>, keep: bool) -> Result<()> {
    if let Some(parent) = parent
        && (parent == id || scene.is_under(parent, id))
    {
        return Err(refuse(format!(
            "{} cannot hang on {}: that one hangs on it. Nothing was changed",
            quoted(scene, id),
            quoted(scene, parent)
        )));
    }
    if keep {
        let object = scene.object(id)?;
        let above = match parent {
            Some(parent) => scene.world(parent)?,
            None => super::place::SAME,
        };
        let local = under(&back(&above).ok_or_else(not_flat)?, &scene.world(id)?);
        let place = placed(&local, object.place.pivot, &object.place).map_err(|e| {
            refuse(format!(
                "{} cannot stay where it is under that object: {e}",
                quoted(scene, id)
            ))
        })?;
        scene.object_mut(id)?.place = place;
    }
    scene.object_mut(id)?.parent = parent;
    Ok(())
}

pub(super) fn reparent(
    scene: &mut Scene,
    objects: &[ObjectId],
    parent: Option<ObjectId>,
    keep: bool,
    said: &mut Said,
) -> Result<()> {
    let ids = chosen(scene, objects)?;
    unlocked(scene, &ids)?;
    if let Some(parent) = parent {
        scene.object(parent)?;
    }
    for id in roots(scene, &ids) {
        hang(scene, id, parent, keep)?;
    }
    said.objects = ids;
    Ok(())
}

pub(super) fn group(
    scene: &mut Scene,
    objects: &[ObjectId],
    name: &str,
    said: &mut Said,
) -> Result<()> {
    let ids = chosen(scene, objects)?;
    unlocked(scene, &ids)?;
    let tops = roots(scene, &ids);
    let first = *tops
        .first()
        .ok_or_else(|| refuse("No object is selected"))?;
    let parent = scene.object(first)?.parent;
    let group = scene.add_object(new_object(named(name)?, parent, None))?;
    // Listed where the first of its objects was.
    scene.order.retain(|id| *id != group);
    let at = (scene.order.iter().position(|id| *id == first)).unwrap_or(scene.order.len());
    scene.order.insert(at, group);
    for id in tops {
        hang(scene, id, Some(group), true)?;
    }
    said.objects = vec![group];
    Ok(())
}

pub(super) fn remove(scene: &mut Scene, objects: &[ObjectId], said: &mut Said) -> Result<()> {
    let ids = chosen(scene, objects)?;
    let mut all = Vec::new();
    for id in roots(scene, &ids) {
        all.extend(scene.with_all_under(id));
    }
    unlocked(scene, &all)?;
    let under_them = all.len() - roots(scene, &ids).len();
    if under_them > 0 {
        said.notes.push(format!(
            "{under_them} {} that hung on them went with them.",
            if under_them == 1 { "object" } else { "objects" }
        ));
    }
    for id in &all {
        scene.objects.remove(id);
        for collection in scene.collections.values_mut() {
            collection.objects.remove(id);
        }
    }
    scene.order.retain(|id| !all.contains(id));
    scene.drop_unused_meshes();
    Ok(())
}

pub(super) fn duplicate(
    scene: &mut Scene,
    objects: &[ObjectId],
    linked: bool,
    said: &mut Said,
) -> Result<()> {
    let ids = chosen(scene, objects)?;
    let mut copy_of: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    let mut mesh_of: BTreeMap<MeshId, MeshId> = BTreeMap::new();
    let mut tops = Vec::new();
    for top in roots(scene, &ids) {
        for id in scene.with_all_under(top) {
            let mut object = scene.object(id)?.clone();
            object.name = free_name(scene, &format!("{} copy", object.name));
            // What hung on a copied object hangs on its copy; the top of what was copied hangs where it hung.
            object.parent = object.parent.map(|p| *copy_of.get(&p).unwrap_or(&p));
            if !linked && let Some(mesh) = object.mesh {
                // Copies that showed one mesh show one mesh again, their own.
                let own = match mesh_of.get(&mesh) {
                    Some(own) => *own,
                    None => {
                        let own = scene.add_mesh(std::sync::Arc::clone(scene.mesh(mesh)?))?;
                        mesh_of.insert(mesh, own);
                        own
                    }
                };
                object.mesh = Some(own);
            }
            let copy = scene.add_object(object)?;
            for collection in scene.collections.values_mut() {
                if collection.objects.contains(&id) {
                    collection.objects.insert(copy);
                }
            }
            copy_of.insert(id, copy);
            if id == top {
                tops.push(copy);
            }
        }
    }
    said.objects = tops;
    Ok(())
}
