//! What the game gets of a scene: the meshes of its exported objects as one mesh file, each where it stands.
//!
//! The game's file holds one mesh in one space, so an object's place is baked into its points: positions and the
//! positions of its vertex frames by the pose, normals by the pose's cofactors, and where the pose mirrors, the
//! faces wound the other way round so that they still look the way their normals point. UVs are carried as they
//! are, corner by corner, so a seam stays a seam.
//!
//! Before anything is written, [`look`] says what would be: every object of the scene with what becomes of it, the
//! counts of the file, and every reason the file cannot be made. Nothing is left out without being named:
//! - an object left out of the export by its mark, or without a mesh, is listed as such;
//! - meshes whose vertex frames differ are not joined (the frames of one would have to be made up for the other);
//! - a character mesh is exported alone and where its file put it: nothing here says that two follow one skeleton,
//!   and a pose would move it off its bones;
//! - objects drawn with more than one picture are not joined: the file is drawn with one;
//! - a file over what the client reads is refused with its counts.
//!
//! One exported object that stands where its mesh is made is exported as that mesh's own file, byte for byte: what
//! a model document made of the same steps.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Serialize;

use super::mesh::MeshNow;
use super::place::{Pose, SAME, volume};
use super::{ObjectId, RefId, Scene, stack};
use crate::edit::{EditMesh, Kind, NO_PLACE, file, ops, refuse};
use crate::error::Result;

/// A mesh to join: the name of its object in quotes, the mesh, and where it stands.
pub(crate) type Posed = (String, Arc<MeshNow>, Pose);

/// The meshes of `parts` as one source mesh in the space the poses lead to. The first part's
/// points and faces keep their ids. Refused: none, a character mesh, vertex frames that differ.
pub(crate) fn gathered(parts: &[Posed]) -> Result<EditMesh> {
    let [(first_name, first, first_pose), rest @ ..] = parts else {
        return Err(refuse("Nothing to join. Nothing was made"));
    };
    if let Some((name, _, _)) = parts.iter().find(|p| p.1.kind == Kind::Character) {
        return Err(refuse(format!(
            "{name} is a character mesh, which lies where its bones put it and is not joined with another: nothing \
             here says that two meshes follow one skeleton. Nothing was made"
        )));
    }
    let mut all = (*first.source()?).clone();
    ops::posed(&mut all, first_pose)?;
    for (name, part, pose) in rest {
        let mut mesh = (*part.source()?).clone();
        if mesh.frame_keys != all.frame_keys || mesh.span != all.span {
            return Err(refuse(format!(
                "{name} and {first_name} do not have the same vertex frames ({} and {}): joined, the frames of one \
                 would have to be made up for the other. Nothing was made",
                mesh.frame_keys.len(),
                all.frame_keys.len()
            )));
        }
        ops::posed(&mut mesh, pose)?;
        let mut id_of = std::collections::BTreeMap::new();
        for (id, point) in &mesh.points {
            id_of.insert(*id, all.add_point(point.clone())?);
        }
        for face in mesh.faces.values() {
            let mut face = face.clone();
            face.place = NO_PLACE;
            for corner in &mut face.corners {
                corner.vertex = NO_PLACE;
                corner.point = *id_of.get(&corner.point).ok_or_else(|| {
                    refuse(format!("{name}: a face names a point that is not there"))
                })?;
            }
            all.add_face(face)?;
        }
    }
    Ok(all)
}

/// What becomes of one object in the export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fate {
    /// Its mesh is in the file.
    Joined,
    /// Marked as left out of the export.
    LeftOut,
    /// It has no mesh: it only holds other objects.
    NoMesh,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub object: ObjectId,
    pub name: String,
    pub fate: Fate,
    /// Not drawn in the view. That changes nothing of the export.
    pub hidden: bool,
    /// Its place mirrors it: its faces are wound the other way round in the file.
    pub mirrored: bool,
    /// The triangles its mesh brings.
    pub triangles: usize,
}

/// What the export would be.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    /// Every object of the scene, in the outliner's order.
    pub parts: Vec<Part>,
    pub kind: Option<Kind>,
    pub vertices: usize,
    pub triangles: usize,
    pub frames: usize,
    pub bones: usize,
    /// The picture the joined objects are drawn with, when they name one.
    pub picture: Option<RefId>,
    /// The file is one object's own mesh file, byte for byte.
    pub own: bool,
    /// Why the file cannot be made. Empty: it can.
    pub stops: Vec<String>,
    pub notes: Vec<String>,
}

pub struct Look {
    pub seen: Seen,
    /// The file; `None` when something stops it.
    pub bytes: Option<Arc<Vec<u8>>>,
}

/// What [`listed`] gives: the parts, the meshes that are joined, the stops and the notes.
type Listed = (Vec<Part>, Vec<Posed>, Vec<String>, Vec<String>);

/// Every object with what becomes of it, the meshes that are joined, and what the stacks said: why one could not
/// be built (a stop), and what its modifiers said of what they built (notes). An exported object goes into the file
/// as its stack builds it for the export ([`stack::as_mesh`]); one without a stack as its own mesh.
fn listed(scene: &Scene) -> Result<Listed> {
    let (mut parts, mut meshes) = (Vec::new(), Vec::new());
    let (mut stops, mut notes) = (Vec::new(), Vec::new());
    for (id, _) in scene.tree() {
        let object = scene.object(id)?;
        let name = format!("\"{}\"", object.name);
        let (fate, triangles, mirrored) = match (object.mesh, &object.curve) {
            (None, None) => (Fate::NoMesh, 0, false),
            (base, _) if !object.exported => {
                let triangles = match base {
                    Some(mesh) => {
                        let mesh = scene.mesh(mesh)?;
                        file::counts(mesh.kind, &mesh.bytes)?.triangles
                    }
                    None => 0,
                };
                (Fate::LeftOut, triangles, false)
            }
            _ => match stack::as_mesh(scene, id, stack::For::Export) {
                Ok((mesh, said)) => {
                    let triangles = file::counts(mesh.kind, &mesh.bytes)?.triangles;
                    let pose = scene.world(id)?;
                    notes.extend(said.into_iter().map(|l| format!("{name}: {}", l.text)));
                    meshes.push((name, mesh, pose));
                    (Fate::Joined, triangles, volume(&pose) < 0.0)
                }
                Err(why) => {
                    stops.push(format!(
                        "{why}. Switch that modifier off for the export, change it, or leave the object out."
                    ));
                    (Fate::Joined, 0, false)
                }
            },
        };
        parts.push(Part {
            object: id,
            name: object.name.clone(),
            fate,
            hidden: object.hidden,
            mirrored,
            triangles,
        });
    }
    Ok((parts, meshes, stops, notes))
}

/// The bytes of the export, whether they are one object's own file, and what the file could not keep of the meshes
/// that were joined into it.
fn made(meshes: &[Posed]) -> Result<(Arc<Vec<u8>>, bool, Vec<String>)> {
    if let [(_, only, pose)] = meshes
        && *pose == SAME
    {
        return Ok((Arc::clone(&only.bytes), true, Vec::new()));
    }
    if let Some((name, _, _)) = meshes.iter().find(|m| m.1.kind == Kind::Character) {
        return Err(refuse(format!(
            "{name} is a character mesh: it is exported alone and where its file put it. Joined with another, \
             nothing here says that both follow one skeleton; moved, turned or scaled, it would leave its bones. \
             Leave the other objects out of the export and put it back where it was made"
        )));
    }
    let mut all = gathered(meshes)?;
    let before = &meshes[0].1.bytes;
    let baked = file::bake(&mut all, before)?;
    Ok((Arc::new(baked.bytes), false, baked.notes))
}

/// What the export of `scene` would be, and the file when nothing stops it.
pub fn look(scene: &Scene) -> Result<Look> {
    let (parts, meshes, mut stops, mut notes) = listed(scene)?;
    if meshes.is_empty() && stops.is_empty() {
        stops.push(
            "No object with a mesh is marked for export: the file would hold nothing.".to_owned(),
        );
    }
    let kinds: BTreeSet<bool> = meshes.iter().map(|m| m.1.kind == Kind::Item).collect();
    if kinds.len() > 1 {
        stops.push(
            "Item meshes and character meshes are two kinds of file: both cannot go into one. Leave one kind out \
             of the export."
                .to_owned(),
        );
    }
    let joined: Vec<&Part> = parts.iter().filter(|p| p.fate == Fate::Joined).collect();
    let pictures: BTreeSet<Option<RefId>> = (joined.iter())
        .map(|p| scene.objects.get(&p.object).and_then(|o| o.picture))
        .collect();
    let named: Vec<RefId> = pictures.iter().flatten().copied().collect();
    if named.len() > 1 {
        stops.push(format!(
            "The exported objects are drawn with {} pictures, and the game draws one mesh file with one: give \
             them one picture, or export them apart.",
            named.len()
        ));
    } else if named.len() == 1 && pictures.contains(&None) && joined.len() > 1 {
        notes.push(
            "Some exported objects name no picture: in the game they are drawn with the one the others name."
                .to_owned(),
        );
    }
    let hidden = joined.iter().filter(|p| p.hidden).count();
    if hidden > 0 {
        notes.push(format!(
            "{hidden} hidden {} exported all the same: hiding is of the view only.",
            if hidden == 1 {
                "object is"
            } else {
                "objects are"
            }
        ));
    }
    let mirrored = joined.iter().filter(|p| p.mirrored).count();
    if mirrored > 0 {
        notes.push(format!(
            "{mirrored} mirrored {}: its faces are wound the other way round in the file, so they face outward.",
            if mirrored == 1 { "object" } else { "objects" }
        ));
    }
    let mut seen = Seen {
        parts,
        kind: meshes.first().map(|m| m.1.kind),
        vertices: 0,
        triangles: 0,
        frames: 0,
        bones: 0,
        picture: named.first().copied().filter(|_| named.len() == 1),
        own: false,
        stops,
        notes,
    };
    if !seen.stops.is_empty() {
        return Ok(Look { seen, bytes: None });
    }
    match made(&meshes) {
        Ok((bytes, own, said)) => {
            seen.notes.extend(said);
            let kind = seen.kind.unwrap_or(Kind::Item);
            let counts = file::counts(kind, &bytes)?;
            seen.vertices = counts.vertices;
            seen.triangles = counts.triangles;
            seen.frames = counts.frames;
            seen.bones = counts.bones;
            seen.own = own;
            Ok(Look {
                seen,
                bytes: Some(bytes),
            })
        }
        Err(e) => {
            seen.stops.push(e.to_string());
            seen.triangles = seen
                .parts
                .iter()
                .filter(|p| p.fate == Fate::Joined)
                .map(|p| p.triangles)
                .sum();
            Ok(Look { seen, bytes: None })
        }
    }
}

#[cfg(test)]
#[path = "join_tests.rs"]
mod tests;
