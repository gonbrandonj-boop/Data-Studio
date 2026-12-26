//! The modifier stack of an object, and the curve of a curve object: what is built of an object's mesh without
//! changing it.
//!
//! - An object's **base** is its source mesh, or for a curve object the tube round its curve
//!   ([`crate::edit::curve`]). The base is what the editing view edits; no modifier ever changes it.
//! - A **modifier** is one thing built on what came before it in the stack ([`Shape`]): a mirror image, copies in a
//!   row, a bevel, a subdivision, a shell, triangles, fewer triangles, a Boolean with another object, a bend, a
//!   shrinkwrap onto another object. It has two switches: built for the view, built for the export.
//! - The stack lives in the source project only, as the steps that made it ([`super::ops::SceneOp`]). It never goes
//!   into a game file: the game gets what the stack builds, written by the same checked writer as any mesh.
//!
//! One function builds an object, for the view and for the export alike ([`built`]): the base, then every modifier
//! that is switched on for that purpose, in order. With the same switches the view shows exactly what the export
//! writes. The same scene builds the same mesh to the bit, on every run and after a project is opened again.
//!
//! What cannot be built does not stop the rest of the scene: the object is shown as far as it was built, the
//! modifier that failed says why in words, and the export is refused for as long as it is switched on for the
//! export, with the same words. A modifier that names another object builds that object first; a ring of such
//! names, an object that is gone and a group are failures said in words, not errors of the scene.
//!
//! A **bake** makes what the stack builds the object's own mesh and empties the stack: one step, undone as one.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_base::crypto::sha256;

use super::mesh::MeshNow;
use super::ops::{Said, free_name, new_object, quoted, unlocked};
use super::place::{SAME, back, under};
use super::{MeshId, ObjectId, Scene, named};
use crate::edit::curve::{self, Curve};
use crate::edit::ops::Op;
use crate::edit::stack_bend::{self, Bend};
use crate::edit::stack_bool::{self, How};
use crate::edit::{EditMesh, Kind, MOST_BUILT, file, ops, refuse, stack_shape};
use crate::error::Result;

pub type ModifierId = u32;

/// The most modifiers one object holds.
pub const MOST_MODIFIERS: usize = 32;
/// How many objects deep a modifier's object may itself be built from others.
const MOST_DEEP: usize = 8;
/// What an evaluation that is no longer wanted is ended with ([`built`]'s `going`).
pub const STALE: &str =
    "The scene changed while this was being built: it is built again as it is now.";

/// What a modifier builds, with its numbers. The axes are the mesh's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Shape {
    /// The mesh and its mirror image across the plane that lies `at` on `axis`; points nearer the plane than `weld`
    /// are one with their image.
    Mirror { axis: u8, at: f32, weld: f32 },
    /// `count` copies in a row, each `offset` from the one before; points of neighbours nearer than `weld` are one.
    Array {
        count: u32,
        offset: [f32; 3],
        weld: f32,
    },
    /// A bevel along every edge whose faces meet at more than `angle` degrees.
    Bevel {
        angle: f32,
        width: f32,
        segments: u32,
    },
    /// Every face cut into four, `levels` times over; `smooth`: the surface is rounded as it is cut.
    Subdivide { levels: u32, smooth: bool },
    /// The surface given a thickness.
    Solidify { thickness: f32, offset: f32 },
    /// Every face cut into triangles.
    Triangulate,
    /// Fewer triangles: `keep` of them at least, and the surface no farther than `tolerance` from where it was.
    Decimate { keep: f32, tolerance: f32 },
    /// What `how` makes of the mesh and the object `with`, where that object stands.
    Boolean { with: ObjectId, how: How },
    /// The mesh bent as a whole along `axis`.
    Deform {
        how: Bend,
        axis: u8,
        amount: f32,
        from: f32,
        to: f32,
    },
    /// Every point brought onto the surface of the object `onto`, where that object stands.
    Shrinkwrap {
        onto: ObjectId,
        offset: f32,
        reach: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modifier {
    /// Its number among the modifiers of its object.
    pub id: ModifierId,
    pub shape: Shape,
    /// Built for the view.
    pub view: bool,
    /// Built for the export.
    pub export: bool,
}

/// What an object is built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum For {
    View,
    Export,
}

/// A line said while an object was built: by a modifier, or by its base (`None`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub modifier: Option<ModifierId>,
    pub text: String,
}

/// An object as its stack builds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// The base with every modifier in `applied` on it. Where one failed: as far as it was built before that one.
    pub mesh: Arc<EditMesh>,
    pub kind: Kind,
    /// The modifiers that were built, in order.
    pub applied: Vec<ModifierId>,
    pub notes: Vec<Line>,
    /// The modifier that could not be built, and why. Those after it were not built either.
    pub failed: Option<Line>,
}

fn all_finite(values: &[f32]) -> bool {
    values.iter().all(|v| v.is_finite())
}

impl Shape {
    /// The modifier's kind in a word, as its row is named.
    pub fn name(&self) -> &'static str {
        match self {
            Shape::Mirror { .. } => "Mirror",
            Shape::Array { .. } => "Array",
            Shape::Bevel { .. } => "Bevel",
            Shape::Subdivide { .. } => "Subdivision",
            Shape::Solidify { .. } => "Solidify",
            Shape::Triangulate => "Triangulate",
            Shape::Decimate { .. } => "Decimate",
            Shape::Boolean { .. } => "Boolean",
            Shape::Deform { .. } => "Deform",
            Shape::Shrinkwrap { .. } => "Shrinkwrap",
        }
    }

    /// The object the modifier names, when it names one.
    pub fn names(&self) -> Option<ObjectId> {
        match self {
            Shape::Boolean { with, .. } => Some(*with),
            Shape::Shrinkwrap { onto, .. } => Some(*onto),
            _ => None,
        }
    }

    /// Refuses numbers no such modifier can have, in words. What depends on the mesh is said when it is built.
    pub fn check(&self) -> Result<()> {
        let no = |what: &str| Err(refuse(format!("{what}. Nothing was changed")));
        match *self {
            Shape::Mirror { axis, at, weld } => {
                if axis > 2 {
                    return no("A mirror's axis is X, Y or Z");
                }
                if !all_finite(&[at, weld]) || weld < 0.0 {
                    return no(
                        "A mirror's plane is at a number, and the distance to join points within is 0 or more",
                    );
                }
            }
            Shape::Array {
                count,
                offset,
                weld,
            } => {
                if !(1..=1000).contains(&count) {
                    return no("An array holds 1 to 1000 copies");
                }
                if !all_finite(&offset) || !weld.is_finite() || weld < 0.0 {
                    return no(
                        "An array's offset is three numbers, and the distance to join points within is 0 or more",
                    );
                }
                if count > 1 && offset == [0.0; 3] {
                    return no(
                        "An array's copies would lie in each other: give the offset a number other than 0",
                    );
                }
            }
            Shape::Bevel {
                angle,
                width,
                segments,
            } => {
                if !angle.is_finite() || !(0.0..=180.0).contains(&angle) {
                    return no("A bevel's angle is from 0 to 180 degrees");
                }
                if !width.is_finite() || width <= 0.0 {
                    return no("A bevel's width is a number above 0");
                }
                if !(1..=64).contains(&segments) {
                    return no("A bevel has 1 to 64 segments");
                }
            }
            Shape::Subdivide { levels, .. } => {
                if !(1..=6).contains(&levels) {
                    return no("A subdivision has 1 to 6 levels");
                }
            }
            Shape::Solidify { thickness, offset } => {
                if !thickness.is_finite() || thickness == 0.0 {
                    return no("A thickness is a number other than 0");
                }
                if !offset.is_finite() || !(-1.0..=1.0).contains(&offset) {
                    return no("Where the surface lies in the shell is a number from -1 to 1");
                }
            }
            Shape::Triangulate => {}
            Shape::Decimate { keep, tolerance } => {
                if !keep.is_finite() || keep <= 0.0 || keep > 1.0 {
                    return no("The share of triangles to keep is above 0 and at most 1");
                }
                if !tolerance.is_finite() || tolerance < 0.0 {
                    return no("The distance the surface may move is 0 or more (0: no limit)");
                }
            }
            Shape::Boolean { .. } => {}
            Shape::Deform {
                how,
                axis,
                amount,
                from,
                to,
            } => {
                if axis > 2 {
                    return no("A bend's axis is X, Y or Z");
                }
                if !all_finite(&[amount, from, to]) {
                    return no("Every number of a bend must be a number");
                }
                if !(0.0..=1.0).contains(&from) || !(0.0..=1.0).contains(&to) || from >= to {
                    return no(
                        "A bend works between two shares of the mesh's length, from 0 to 1, the first below the \
                         second",
                    );
                }
                match how {
                    Bend::Taper | Bend::Stretch if amount <= 0.0 => {
                        return no("A taper and a stretch are by a number above 0 (1: as it is)");
                    }
                    Bend::Bend if amount.abs() > 360.0 => {
                        return no("A bend is by 360 degrees at most");
                    }
                    _ => {}
                }
            }
            Shape::Shrinkwrap { offset, reach, .. } => {
                if !all_finite(&[offset, reach]) || reach < 0.0 {
                    return no(
                        "A shrinkwrap's offset is a number, and its reach is 0 or more (0: every point)",
                    );
                }
            }
        }
        Ok(())
    }
}

/// Whether the object is built: it has a modifier, or it is a curve.
pub fn is_built(scene: &Scene, object: ObjectId) -> bool {
    (scene.objects.get(&object)).is_some_and(|o| o.curve.is_some() || !o.modifiers.is_empty())
}

fn on(m: &Modifier, what: For) -> bool {
    match what {
        For::View => m.view,
        For::Export => m.export,
    }
}

/// The base of an object: its source mesh, or the tube round its curve. Refused in words for a group.
fn base(scene: &Scene, id: ObjectId) -> Result<(Arc<EditMesh>, Kind)> {
    let object = scene.object(id)?;
    match (&object.curve, object.mesh) {
        (Some(curve), _) => Ok((Arc::new(curve::built(curve)?), Kind::Item)),
        (None, Some(mesh)) => {
            let now = scene.mesh(mesh)?;
            Ok((now.source()?, now.kind))
        }
        (None, None) => Err(refuse(format!(
            "{} has no mesh: it only holds other objects",
            quoted(scene, id)
        ))),
    }
}

/// The object `id` as the modifier of `of` that names it takes it: built, and put into the space of `of`.
fn operand(
    scene: &Scene,
    of: ObjectId,
    id: ObjectId,
    what: For,
    trail: &mut Vec<ObjectId>,
    going: &dyn Fn() -> bool,
) -> Result<EditMesh> {
    if !scene.objects.contains_key(&id) {
        return Err(refuse(
            "The object it names is no longer in the scene: name another, or bring it back with Undo",
        ));
    }
    if id == of || trail.contains(&id) {
        let ring: Vec<String> = (trail.iter().chain([&id]))
            .map(|o| quoted(scene, *o))
            .collect();
        return Err(refuse(format!(
            "It would need itself to be built: {}",
            ring.join(" is built from ")
        )));
    }
    if trail.len() >= MOST_DEEP {
        return Err(refuse(format!(
            "Objects built from objects go {MOST_DEEP} deep at most"
        )));
    }
    let other = built_inside(scene, id, what, trail, going)?;
    if let Some(failed) = &other.failed {
        return Err(refuse(format!(
            "{} cannot be built itself: {}",
            quoted(scene, id),
            failed.text
        )));
    }
    let into = back(&scene.world(of)?)
        .ok_or_else(|| refuse("This object is pressed flat: give it a scale other than 0"))?;
    let pose = under(&into, &scene.world(id)?);
    let mut mesh = (*other.mesh).clone();
    if pose != SAME {
        ops::posed(&mut mesh, &pose)?;
    }
    Ok(mesh)
}

fn room(faces: usize, times: usize, what: &str) -> Result<()> {
    match faces.checked_mul(times) {
        Some(n) if n <= MOST_BUILT => Ok(()),
        n => Err(refuse(format!(
            "{what} would hold {} faces, and {MOST_BUILT} is the most that is built: use fewer",
            n.map_or_else(|| "too many".to_owned(), |n| n.to_string())
        ))),
    }
}

/// One modifier on the mesh the one before it left.
fn shaped(
    scene: &Scene,
    object: ObjectId,
    shape: &Shape,
    mesh: &mut EditMesh,
    what: For,
    trail: &mut Vec<ObjectId>,
    going: &dyn Fn() -> bool,
) -> Result<Vec<String>> {
    shape.check()?;
    if mesh.faces.is_empty() {
        return Err(refuse("The mesh has no faces to build on"));
    }
    let every = |mesh: &EditMesh| mesh.faces.keys().copied().collect::<Vec<_>>();
    match *shape {
        Shape::Mirror { axis, at, weld } => {
            room(mesh.faces.len(), 2, "The mirrored mesh")?;
            let op = Op::Mirror {
                faces: every(mesh),
                axis,
                at,
                copy: true,
                weld,
            };
            Ok(op.on(mesh)?.notes)
        }
        Shape::Array {
            count,
            offset,
            weld,
        } => stack_shape::array(mesh, count, offset, weld),
        Shape::Bevel {
            angle,
            width,
            segments,
        } => stack_shape::bevel_sharp(mesh, angle, width, segments),
        Shape::Subdivide {
            levels,
            smooth: true,
        } => stack_shape::subdivide_smooth(mesh, levels),
        Shape::Subdivide {
            levels,
            smooth: false,
        } => {
            let mut notes: Vec<String> = Vec::new();
            for _ in 0..levels {
                room(mesh.faces.len(), 4, "The subdivided mesh")?;
                let op = Op::Subdivide {
                    faces: every(mesh),
                    cuts: 1,
                };
                for note in op.on(mesh)?.notes {
                    if !notes.contains(&note) {
                        notes.push(note);
                    }
                }
            }
            Ok(notes)
        }
        Shape::Solidify { thickness, offset } => stack_shape::solidify(mesh, thickness, offset),
        Shape::Triangulate => stack_shape::triangulate(mesh),
        Shape::Decimate { keep, tolerance } => stack_shape::decimate(mesh, keep, tolerance),
        Shape::Boolean { with, how } => {
            let other = operand(scene, object, with, what, trail, going)?;
            stack_bool::boolean(mesh, &other, how)
        }
        Shape::Deform {
            how,
            axis,
            amount,
            from,
            to,
        } => stack_bend::deform(mesh, how, axis, amount, from, to),
        Shape::Shrinkwrap {
            onto,
            offset,
            reach,
        } => {
            let other = operand(scene, object, onto, what, trail, going)?;
            stack_bend::shrinkwrap(mesh, &other, offset, reach)
        }
    }
}

fn built_inside(
    scene: &Scene,
    id: ObjectId,
    what: For,
    trail: &mut Vec<ObjectId>,
    going: &dyn Fn() -> bool,
) -> Result<Built> {
    let (source, kind) = base(scene, id)?;
    let object = scene.object(id)?;
    let mut out = Built {
        mesh: source,
        kind,
        applied: Vec::new(),
        notes: Vec::new(),
        failed: None,
    };
    let stack: Vec<&Modifier> = object.modifiers.iter().filter(|m| on(m, what)).collect();
    if stack.is_empty() {
        return Ok(out);
    }
    let mut mesh = (*out.mesh).clone();
    trail.push(id);
    for m in stack {
        if !going() {
            trail.pop();
            return Err(refuse(STALE));
        }
        let mut next = mesh.clone();
        let made = shaped(scene, id, &m.shape, &mut next, what, trail, going).and_then(|notes| {
            next.check()?;
            room(next.faces.len(), 1, "The mesh")?;
            Ok(notes)
        });
        match made {
            Ok(notes) => {
                mesh = next;
                out.applied.push(m.id);
                out.notes.extend(notes.into_iter().map(|text| Line {
                    modifier: Some(m.id),
                    text,
                }));
            }
            Err(why) => {
                let text = why.to_string();
                if text == STALE {
                    trail.pop();
                    return Err(why);
                }
                out.failed = Some(Line {
                    modifier: Some(m.id),
                    text,
                });
                break;
            }
        }
    }
    trail.pop();
    out.mesh = Arc::new(mesh);
    Ok(out)
}

/// The object as its stack builds it for `what`: its base with every modifier that is switched on for that, in
/// order. An object without a stack is its base. `going` is asked before each modifier; once it says no, the
/// building ends with [`STALE`]. Refused: an object that is gone, a group, a curve that cannot be.
pub fn built(scene: &Scene, id: ObjectId, what: For, going: &dyn Fn() -> bool) -> Result<Built> {
    built_inside(scene, id, what, &mut Vec::new(), going)
}

/// What names a source mesh in a key: the same bytes for the same mesh, others for another.
pub type MeshName<'a> = &'a mut dyn FnMut(MeshId, &Arc<MeshNow>) -> Vec<u8>;

fn key_inside(
    scene: &Scene,
    id: ObjectId,
    what: For,
    trail: &mut Vec<ObjectId>,
    name: MeshName<'_>,
    out: &mut Vec<u8>,
) {
    let Some(object) = scene.objects.get(&id) else {
        out.extend_from_slice(b"gone");
        return;
    };
    match (&object.curve, object.mesh) {
        (Some(curve), _) => {
            out.extend_from_slice(b"curve");
            out.extend_from_slice(&serde_json::to_vec(curve).unwrap_or_default());
        }
        (None, Some(mesh)) => match scene.meshes.get(&mesh) {
            Some(now) => {
                out.push(now.kind as u8);
                out.extend_from_slice(&name(mesh, now));
            }
            None => out.extend_from_slice(b"gone"),
        },
        (None, None) => out.extend_from_slice(b"group"),
    }
    trail.push(id);
    for m in object.modifiers.iter().filter(|m| on(m, what)) {
        out.extend_from_slice(&m.id.to_le_bytes());
        out.extend_from_slice(&serde_json::to_vec(&m.shape).unwrap_or_default());
        if let Some(other) = m.shape.names() {
            if other == id || trail.contains(&other) || trail.len() >= MOST_DEEP {
                out.extend_from_slice(b"ring");
            } else {
                key_inside(scene, other, what, trail, name, out);
                // Where the other stands as seen from this one: the same numbers the building takes it by.
                let seen = (scene.world(id).ok())
                    .and_then(|own| back(&own))
                    .zip(scene.world(other).ok())
                    .map(|(into, other)| under(&into, &other));
                match seen {
                    Some(pose) => {
                        for v in pose.iter().flatten() {
                            out.extend_from_slice(&v.to_bits().to_le_bytes());
                        }
                    }
                    None => out.extend_from_slice(b"flat"),
                }
            }
        }
        out.push(0xff);
    }
    trail.pop();
}

/// What [`built`] depends on, as a short name: two scenes that give an object the same key build it the same.
/// It is found without building anything, so a view can ask whether what it shows is still what would be built.
/// `name` names each source mesh it is built from; whoever holds the meshes may name them cheaper than by what
/// they hold ([`key`]).
pub fn key_by(scene: &Scene, id: ObjectId, what: For, name: MeshName<'_>) -> String {
    let mut bytes = vec![b's', b'1', what as u8];
    key_inside(scene, id, what, &mut Vec::new(), name, &mut bytes);
    crate::edit::project::hex(&sha256(&bytes))
}

/// [`key_by`] with every source mesh named by what it holds: the same in every run of the studio.
pub fn key(scene: &Scene, id: ObjectId, what: For) -> String {
    key_by(scene, id, what, &mut |_, mesh| {
        let mut name = sha256(&mesh.bytes).to_vec();
        // Two source meshes may write the same file and still differ (an edge made hard that already showed so).
        match mesh.source() {
            Ok(source) => name.extend_from_slice(&sha256(&crate::edit::wire::pack(&source))),
            Err(_) => name.push(0),
        }
        name
    })
}

/// The built object as a source mesh with its file, as the export and a bake take it. An object without anything
/// switched on for `what` is its own mesh, the same file byte for byte. Refused with the failed modifier's words.
pub fn as_mesh(scene: &Scene, id: ObjectId, what: For) -> Result<(Arc<MeshNow>, Vec<Line>)> {
    let object = scene.object(id)?;
    let made = built(scene, id, what, &|| true)?;
    if let Some(failed) = &made.failed {
        let which = (failed.modifier)
            .and_then(|m| object.modifiers.iter().find(|x| x.id == m))
            .map_or("A modifier", |m| m.shape.name());
        return Err(refuse(format!(
            "{which} of {} cannot be built: {}",
            quoted(scene, id),
            failed.text
        )));
    }
    let base = match object.mesh {
        Some(mesh) => Some(scene.mesh(mesh)?),
        None => None,
    };
    if let (Some(base), true, None) = (base, made.applied.is_empty(), &object.curve) {
        return Ok((Arc::clone(base), made.notes));
    }
    let mut mesh = (*made.mesh).clone();
    let now = match base {
        Some(base) => {
            let baked = file::bake(&mut mesh, &base.bytes)?;
            MeshNow {
                kind: base.kind,
                bytes: Arc::new(baked.bytes),
                mesh: Some(Arc::new(mesh)),
                from: base.from.clone(),
                era: base.era,
            }
        }
        None => super::prim::written(mesh, "a curve")?,
    };
    Ok((Arc::new(now), made.notes))
}

fn stack_of(scene: &Scene, object: ObjectId) -> Result<&Vec<Modifier>> {
    let o = scene.object(object)?;
    if o.mesh.is_none() && o.curve.is_none() {
        return Err(refuse(format!(
            "{} has no mesh to build on: it only holds other objects. Nothing was changed",
            quoted(scene, object)
        )));
    }
    Ok(&o.modifiers)
}

fn place_of(stack: &[Modifier], id: ModifierId) -> Result<usize> {
    stack.iter().position(|m| m.id == id).ok_or_else(|| {
        refuse(
            "That modifier is no longer on the object: it changed since it was selected. Select again. Nothing \
             was changed",
        )
    })
}

fn named_ok(scene: &Scene, object: ObjectId, shape: &Shape) -> Result<()> {
    let Some(other) = shape.names() else {
        return Ok(());
    };
    if other == object {
        return Err(refuse(
            "A modifier names another object, not its own. Nothing was changed",
        ));
    }
    let o = scene.object(other)?;
    if o.mesh.is_none() && o.curve.is_none() {
        return Err(refuse(format!(
            "{} has no mesh: it only holds other objects. Name an object with a mesh. Nothing was changed",
            quoted(scene, other)
        )));
    }
    Ok(())
}

/// A modifier put on the object's stack at `at` (`None`: last).
pub(super) fn add(
    scene: &mut Scene,
    object: ObjectId,
    shape: &Shape,
    at: Option<usize>,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let stack = stack_of(scene, object)?;
    if stack.len() >= MOST_MODIFIERS {
        return Err(refuse(format!(
            "An object holds {MOST_MODIFIERS} modifiers at most. Nothing was changed"
        )));
    }
    shape.check()?;
    named_ok(scene, object, shape)?;
    let at = at.unwrap_or(stack.len());
    if at > stack.len() {
        return Err(refuse("The stack has no such place. Nothing was changed"));
    }
    let id = stack.iter().map(|m| m.id + 1).max().unwrap_or(0);
    scene.object_mut(object)?.modifiers.insert(
        at,
        Modifier {
            id,
            shape: shape.clone(),
            view: true,
            export: true,
        },
    );
    said.objects = vec![object];
    Ok(())
}

/// A modifier's numbers as typed. Its kind stays.
pub(super) fn set(
    scene: &mut Scene,
    object: ObjectId,
    modifier: ModifierId,
    shape: &Shape,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let stack = stack_of(scene, object)?;
    let at = place_of(stack, modifier)?;
    if std::mem::discriminant(&stack[at].shape) != std::mem::discriminant(shape) {
        return Err(refuse(format!(
            "A {} stays a {}: remove it and add the other. Nothing was changed",
            stack[at].shape.name(),
            stack[at].shape.name()
        )));
    }
    if stack[at].shape == *shape {
        return Err(refuse(
            "The modifier already has these numbers. Nothing was changed",
        ));
    }
    shape.check()?;
    named_ok(scene, object, shape)?;
    scene.object_mut(object)?.modifiers[at].shape = shape.clone();
    said.objects = vec![object];
    Ok(())
}

/// A modifier moved to the place `to` of the stack, counted from 0.
pub(super) fn moved(
    scene: &mut Scene,
    object: ObjectId,
    modifier: ModifierId,
    to: usize,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let stack = stack_of(scene, object)?;
    let at = place_of(stack, modifier)?;
    if to >= stack.len() {
        return Err(refuse("The stack has no such place. Nothing was changed"));
    }
    if to == at {
        return Err(refuse(
            "The modifier is at that place already. Nothing was changed",
        ));
    }
    let stack = &mut scene.object_mut(object)?.modifiers;
    let m = stack.remove(at);
    stack.insert(to, m);
    said.objects = vec![object];
    Ok(())
}

/// A modifier switched on or off for the view, for the export, or both.
pub(super) fn switched(
    scene: &mut Scene,
    object: ObjectId,
    modifier: ModifierId,
    view: Option<bool>,
    export: Option<bool>,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let stack = stack_of(scene, object)?;
    let at = place_of(stack, modifier)?;
    let (was_view, was_export) = (stack[at].view, stack[at].export);
    let (now_view, now_export) = (view.unwrap_or(was_view), export.unwrap_or(was_export));
    if (now_view, now_export) == (was_view, was_export) {
        return Err(refuse(
            "The modifier is switched that way already. Nothing was changed",
        ));
    }
    let m = &mut scene.object_mut(object)?.modifiers[at];
    m.view = now_view;
    m.export = now_export;
    said.objects = vec![object];
    Ok(())
}

/// A second modifier like this one, right after it.
pub(super) fn copied(
    scene: &mut Scene,
    object: ObjectId,
    modifier: ModifierId,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let stack = stack_of(scene, object)?;
    let at = place_of(stack, modifier)?;
    if stack.len() >= MOST_MODIFIERS {
        return Err(refuse(format!(
            "An object holds {MOST_MODIFIERS} modifiers at most. Nothing was changed"
        )));
    }
    let id = stack.iter().map(|m| m.id + 1).max().unwrap_or(0);
    let copy = Modifier {
        id,
        ..stack[at].clone()
    };
    scene.object_mut(object)?.modifiers.insert(at + 1, copy);
    said.objects = vec![object];
    Ok(())
}

pub(super) fn removed(
    scene: &mut Scene,
    object: ObjectId,
    modifier: ModifierId,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let at = place_of(stack_of(scene, object)?, modifier)?;
    scene.object_mut(object)?.modifiers.remove(at);
    said.objects = vec![object];
    Ok(())
}

/// What the object's stack builds for the export becomes its own mesh, and the stack is emptied; a curve becomes a
/// mesh. Refused while a modifier is switched off for the export (a bake leaves none behind, and would drop it
/// unbuilt) and when a modifier cannot be built. An object that was linked to others gets a mesh of its own: the
/// others keep theirs.
pub(super) fn baked(scene: &mut Scene, object: ObjectId, said: &mut Said) -> Result<()> {
    unlocked(scene, &[object])?;
    let o = scene.object(object)?;
    if o.curve.is_none() && o.modifiers.is_empty() {
        return Err(refuse(format!(
            "{} has no modifier to bake. Nothing was changed",
            quoted(scene, object)
        )));
    }
    if let Some(off) = o.modifiers.iter().find(|m| !m.export) {
        return Err(refuse(format!(
            "{} of {} is switched off for the export: a bake leaves no modifier behind, so it would be dropped \
             unbuilt. Switch it on for the export, or remove it. Nothing was changed",
            off.shape.name(),
            quoted(scene, object)
        )));
    }
    let (was_curve, many, before) = (o.curve.is_some(), o.modifiers.len(), o.mesh);
    let (made, lines) = as_mesh(scene, object, For::Export)
        .map_err(|why| refuse(format!("{why}. Nothing was changed")))?;
    let mut now = (*made).clone();
    // The points and faces are new ones: what named the old ones names nothing of this mesh.
    now.era += 1;
    now.from = format!("{} baked", scene.object(object)?.name);
    let triangles = file::counts(now.kind, &now.bytes)?.triangles;
    let linked = before.map_or(0, |m| scene.users(m).len().saturating_sub(1));
    let mesh = match before {
        Some(mesh) if linked == 0 => {
            scene.meshes.insert(mesh, Arc::new(now));
            mesh
        }
        _ => scene.add_mesh(Arc::new(now))?,
    };
    let o = scene.object_mut(object)?;
    o.mesh = Some(mesh);
    o.curve = None;
    o.modifiers.clear();
    said.notes.extend(lines.into_iter().map(|l| l.text));
    said.notes.push(match (was_curve, many) {
        (true, 0) => format!("The curve is a mesh of {triangles} triangles now"),
        (true, n) => format!(
            "The curve and {n} {} are a mesh of {triangles} triangles now",
            if n == 1 { "modifier" } else { "modifiers" }
        ),
        (false, n) => format!(
            "{n} {} became the mesh: {triangles} triangles",
            if n == 1 { "modifier" } else { "modifiers" }
        ),
    });
    if linked > 0 {
        said.notes.push(format!(
            "It was linked to {linked} other {}: it has a mesh of its own now, and they keep theirs",
            if linked == 1 { "object" } else { "objects" }
        ));
    }
    said.objects = vec![object];
    Ok(())
}

/// A curve that can be an object's: what is wrong with one that cannot is said as a step refused.
fn curve_ok(shape: &Curve) -> Result<()> {
    curve::check(shape).map_err(|e| refuse(format!("{e}. Nothing was changed")))
}

/// A new curve object.
pub(super) fn curve_added(
    scene: &mut Scene,
    shape: &Curve,
    name: Option<&str>,
    parent: Option<ObjectId>,
    said: &mut Said,
) -> Result<()> {
    if let Some(parent) = parent {
        scene.object(parent)?;
    }
    curve_ok(shape)?;
    let name = match name {
        Some(name) => named(name)?,
        None => free_name(scene, "Curve"),
    };
    let mut object = new_object(name, parent, None);
    object.curve = Some(shape.clone());
    said.objects = vec![scene.add_object(object)?];
    Ok(())
}

/// A curve object's curve as typed.
pub(super) fn curve_set(
    scene: &mut Scene,
    object: ObjectId,
    shape: &Curve,
    said: &mut Said,
) -> Result<()> {
    unlocked(scene, &[object])?;
    let Some(was) = &scene.object(object)?.curve else {
        return Err(refuse(format!(
            "{} is no curve. Nothing was changed",
            quoted(scene, object)
        )));
    };
    if was == shape {
        return Err(refuse(
            "The curve already is like that. Nothing was changed",
        ));
    }
    curve_ok(shape)?;
    scene.object_mut(object)?.curve = Some(shape.clone());
    said.objects = vec![object];
    Ok(())
}

#[cfg(test)]
#[path = "stack_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "stack_kinds_tests.rs"]
mod kinds_tests;
