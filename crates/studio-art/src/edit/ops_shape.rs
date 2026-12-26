//! The edits that change how a mesh is joined: extrude, cut, delete, weld, flip, and normals made anew.
//!
//! Whatever a point or a corner carries goes with it: a new point between two others takes its bones, weights and
//! vertex frame positions from both, by how near it lies to each, so no weight and no frame is lost by a cut.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::ops::Outcome;
use super::{Corner, EditMesh, Face, FaceId, NO_PLACE, Point, PointId, Skin, held, refuse};
use crate::error::Result;

pub(super) fn chosen_faces(mesh: &EditMesh, faces: &[FaceId]) -> Result<()> {
    if faces.is_empty() {
        return Err(refuse("Nothing is selected for this edit"));
    }
    faces.iter().try_for_each(|id| mesh.face(*id).map(|_| ()))
}

/// A face's normal from its corners' positions, by its area: zero for a face with none.
pub(super) fn area_normal(at: &[[f32; 3]]) -> [f64; 3] {
    let mut n = [0f64; 3];
    for (k, a) in at.iter().enumerate() {
        let b = at[(k + 1) % at.len()];
        let (a, b) = (a.map(f64::from), b.map(f64::from));
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Which way the file's normals point from its triangles' winding: 1 when a face's own normal, taken from its
/// corners in their order, agrees with the normals stored at them, and -1 when it is the other way round. Read from
/// the mesh itself, so that a normal made here points as the file's own do.
pub(super) fn handed(mesh: &EditMesh) -> f64 {
    let mut agree = 0f64;
    for face in mesh.faces.values() {
        let n = area_normal(&positions(mesh, face, None));
        for corner in &face.corners {
            let dot: f64 = (0..3).map(|k| n[k] * f64::from(corner.normal[k])).sum();
            if dot.is_finite() {
                agree += dot;
            }
        }
    }
    if agree < 0.0 { -1.0 } else { 1.0 }
}

pub(super) fn unit(n: [f64; 3]) -> Option<[f32; 3]> {
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    (length.is_finite() && length > 0.0).then(|| n.map(|x| (x / length) as f32))
}

/// Where a face's corners lie: in the mesh as it is (`frame` `None`) or in one of its vertex frames.
pub(super) fn positions(mesh: &EditMesh, face: &Face, frame: Option<usize>) -> Vec<[f32; 3]> {
    (face.corners.iter())
        .filter_map(|c| mesh.points.get(&c.point))
        .map(|p| frame.map_or(p.at, |f| p.frames[f]))
        .collect()
}

pub(super) fn lerp(a: f32, b: f32, t: f64) -> Result<f32> {
    held(f64::from(a) + (f64::from(b) - f64::from(a)) * t)
}

pub(super) fn lerp3(a: [f32; 3], b: [f32; 3], t: f64) -> Result<[f32; 3]> {
    Ok([
        lerp(a[0], b[0], t)?,
        lerp(a[1], b[1], t)?,
        lerp(a[2], b[2], t)?,
    ])
}

/// The normal between two, of length 1; the first where they cancel.
pub(super) fn between(a: [f32; 3], b: [f32; 3], t: f64) -> [f32; 3] {
    let mixed = [0, 1, 2].map(|k| f64::from(a[k]) + (f64::from(b[k]) - f64::from(a[k])) * t);
    unit(mixed).unwrap_or(a)
}

/// The skin of a point `t` of the way from one skin to another: the three strongest bones of both, their weights
/// scaled so that together they weigh what all of them did.
pub(super) fn mixed_skin(a: &Skin, b: &Skin, t: f64) -> Skin {
    let mut by_bone: BTreeMap<u8, f64> = BTreeMap::new();
    for (skin, share) in [(a, 1.0 - t), (b, t)] {
        for slot in 0..3 {
            if skin.weights[slot] != 0.0 && skin.weights[slot].is_finite() {
                *by_bone.entry(skin.bones[slot]).or_default() +=
                    f64::from(skin.weights[slot]) * share;
            }
        }
    }
    let total: f64 = by_bone.values().sum();
    let mut strongest: Vec<(u8, f64)> = by_bone.into_iter().collect();
    strongest.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
    strongest.truncate(3);
    let kept: f64 = strongest.iter().map(|s| s.1).sum();
    let mut out = Skin {
        bones: [a.bones[0], 0, 0],
        weights: [0.0; 3],
    };
    for (slot, (bone, weight)) in strongest.into_iter().enumerate() {
        out.bones[slot] = bone;
        out.weights[slot] = if kept > 0.0 {
            (weight * total / kept) as f32
        } else {
            0.0
        };
    }
    out
}

pub(super) fn extrude(mesh: &mut EditMesh, faces: &[FaceId], by: [f32; 3]) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    if by.iter().any(|x| !x.is_finite()) {
        return Err(refuse("Every number of the edit must be a number"));
    }
    let sign = handed(mesh);
    let chosen: BTreeSet<FaceId> = faces.iter().copied().collect();
    let edges: HashSet<(PointId, PointId)> = (chosen.iter())
        .flat_map(|id| {
            let c = &mesh.faces[id].corners;
            (0..c.len())
                .map(|k| (c[k].point, c[(k + 1) % c.len()].point))
                .collect::<Vec<_>>()
        })
        .collect();
    let lift = |p: [f32; 3]| -> Result<[f32; 3]> {
        let mut now = p;
        for k in 0..3 {
            if by[k] != 0.0 && p[k].is_finite() {
                now[k] = held(f64::from(p[k]) + f64::from(by[k]))?;
            }
        }
        Ok(now)
    };
    let mut lifted: BTreeMap<PointId, PointId> = BTreeMap::new();
    let mut sides: Vec<[Corner; 4]> = Vec::new();
    for id in &chosen {
        let corners = mesh.faces[id].corners.clone();
        for corner in &corners {
            if let Entry::Vacant(place) = lifted.entry(corner.point) {
                let from = mesh.point(corner.point)?.clone();
                let frames = from
                    .frames
                    .iter()
                    .map(|f| lift(*f))
                    .collect::<Result<_>>()?;
                let made = mesh.add_point(Point {
                    at: lift(from.at)?,
                    skin: from.skin,
                    frames,
                })?;
                place.insert(made);
            }
        }
        for k in 0..corners.len() {
            let (a, b) = (&corners[k], &corners[(k + 1) % corners.len()]);
            // An edge two chosen faces share lies inside the selection: no side grows there.
            if edges.contains(&(b.point, a.point)) {
                continue;
            }
            let free = |c: &Corner, point: PointId| Corner {
                point,
                vertex: NO_PLACE,
                ..c.clone()
            };
            sides.push([
                free(a, a.point),
                free(b, b.point),
                free(b, lifted[&b.point]),
                free(a, lifted[&a.point]),
            ]);
        }
    }
    for id in &chosen {
        if let Some(face) = mesh.faces.get_mut(id) {
            face.place = NO_PLACE;
            for corner in &mut face.corners {
                corner.point = lifted[&corner.point];
                corner.vertex = NO_PLACE;
            }
        }
    }
    let frames = mesh.frame_keys.len();
    for side in sides {
        let mut face = Face {
            corners: side.to_vec(),
            place: NO_PLACE,
        };
        // A side is flat: its corners take its own normal, in the mesh and in each vertex frame.
        if let Some(n) = unit(area_normal(&positions(mesh, &face, None)).map(|x| x * sign)) {
            face.corners.iter_mut().for_each(|c| c.normal = n);
        }
        for f in 0..frames {
            if let Some(n) = unit(area_normal(&positions(mesh, &face, Some(f))).map(|x| x * sign)) {
                face.corners.iter_mut().for_each(|c| c.frame_normals[f] = n);
            }
        }
        mesh.add_face(face)?;
    }
    mesh.drop_unused_points();
    Ok(Outcome {
        points: lifted.into_values().collect(),
        faces: faces.to_vec(),
        notes: Vec::new(),
    })
}

/// A triangle whose edges gained corners, as the faces it becomes: each old corner between two new ones is cut off
/// as a triangle, and a rest of four with one new corner is split from that corner.
fn pieces(cycle: Vec<(Corner, bool)>) -> Vec<Vec<Corner>> {
    let n = cycle.len();
    let ear = |i: usize| !cycle[i].1 && cycle[(i + n - 1) % n].1 && cycle[(i + 1) % n].1;
    let mut out: Vec<Vec<Corner>> = (0..n)
        .filter(|&i| ear(i))
        .map(|i| {
            vec![
                cycle[(i + n - 1) % n].0.clone(),
                cycle[i].0.clone(),
                cycle[(i + 1) % n].0.clone(),
            ]
        })
        .collect();
    let rest: Vec<&(Corner, bool)> = (0..n).filter(|&i| !ear(i)).map(|i| &cycle[i]).collect();
    let fresh: Vec<usize> = (0..rest.len()).filter(|&i| rest[i].1).collect();
    let at = |i: usize| rest[i % rest.len()].0.clone();
    if rest.len() == 4 && fresh.len() == 1 {
        let j = fresh[0];
        out.push(vec![at(j), at(j + 1), at(j + 2)]);
        out.push(vec![at(j), at(j + 2), at(j + 3)]);
    } else if rest.len() >= 3 {
        out.push(rest.iter().map(|c| c.0.clone()).collect());
    }
    out
}

pub(super) fn cut(mesh: &mut EditMesh, edges: &[[PointId; 2]], at: f32) -> Result<Outcome> {
    if edges.is_empty() {
        return Err(refuse("Nothing is selected for this edit"));
    }
    if !(at.is_finite() && at > 0.0 && at < 1.0) {
        return Err(refuse(
            "An edge is cut between its two ends: a number above 0 and below 1",
        ));
    }
    let t = f64::from(at);
    // Each edge once, whichever way round it was named: its new point, and the end `at` is measured from.
    let mut made: BTreeMap<(PointId, PointId), (PointId, PointId)> = BTreeMap::new();
    for &[a, b] in edges {
        let key = (a.min(b), a.max(b));
        if a == b || made.contains_key(&key) {
            continue;
        }
        let (from, to) = (mesh.point(a)?.clone(), mesh.point(b)?.clone());
        let joined = mesh.faces.values().any(|f| {
            let c = &f.corners;
            (0..c.len()).any(|k| {
                let pair = (c[k].point, c[(k + 1) % c.len()].point);
                pair == (a, b) || pair == (b, a)
            })
        });
        if !joined {
            return Err(refuse(format!("Points {a} and {b} share no edge to cut")));
        }
        let frames = (from.frames.iter().zip(&to.frames))
            .map(|(x, y)| lerp3(*x, *y, t))
            .collect::<Result<_>>()?;
        let skin = match (&from.skin, &to.skin) {
            (Some(x), Some(y)) => Some(mixed_skin(x, y, t)),
            _ => None,
        };
        let id = mesh.add_point(Point {
            at: lerp3(from.at, to.at, t)?,
            skin,
            frames,
        })?;
        made.insert(key, (id, a));
    }
    let ids: Vec<FaceId> = mesh.faces.keys().copied().collect();
    for id in ids {
        let corners = mesh.faces[&id].corners.clone();
        let n = corners.len();
        let mut cycle: Vec<(Corner, bool)> = Vec::with_capacity(n + 3);
        for k in 0..n {
            let (a, b) = (&corners[k], &corners[(k + 1) % n]);
            cycle.push((a.clone(), false));
            let Some(&(point, from)) = made.get(&(a.point.min(b.point), a.point.max(b.point)))
            else {
                continue;
            };
            let along = if a.point == from { t } else { 1.0 - t };
            let frame_normals = (a.frame_normals.iter().zip(&b.frame_normals))
                .map(|(x, y)| between(*x, *y, along))
                .collect();
            cycle.push((
                Corner {
                    point,
                    uv: [
                        lerp(a.uv[0], b.uv[0], along)?,
                        lerp(a.uv[1], b.uv[1], along)?,
                    ],
                    normal: between(a.normal, b.normal, along),
                    frame_normals,
                    vertex: NO_PLACE,
                },
                true,
            ));
        }
        if cycle.len() == n {
            continue;
        }
        let parts = if n == 3 {
            pieces(cycle)
        } else {
            vec![cycle.into_iter().map(|c| c.0).collect()]
        };
        for (i, corners) in parts.into_iter().enumerate() {
            let face = Face {
                corners,
                place: NO_PLACE,
            };
            if i == 0 {
                mesh.faces.insert(id, face);
            } else {
                mesh.add_face(face)?;
            }
        }
    }
    Ok(Outcome {
        points: made.into_values().map(|m| m.0).collect(),
        faces: Vec::new(),
        notes: Vec::new(),
    })
}

pub(super) fn delete(mesh: &mut EditMesh, faces: &[FaceId]) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    if faces.len() >= mesh.faces.len() {
        return Err(refuse(
            "A mesh needs at least one face: not every face can be deleted",
        ));
    }
    for id in faces {
        mesh.faces.remove(id);
    }
    mesh.drop_unused_points();
    Ok(Outcome::default())
}

pub(super) fn weld(
    mesh: &mut EditMesh,
    points: &[PointId],
    centre: bool,
    mixed: bool,
) -> Result<Outcome> {
    if points.len() < 2 {
        return Err(refuse("Welding needs two points or more"));
    }
    for id in points {
        mesh.point(*id)?;
    }
    let keep = points[0];
    if centre {
        let frames = mesh.frame_keys.len();
        let mean = |pick: &dyn Fn(&Point) -> [f32; 3]| -> Result<[f32; 3]> {
            let mut sum = [0f64; 3];
            for id in points {
                let p = pick(&mesh.points[id]);
                (0..3).for_each(|k| sum[k] += f64::from(p[k]));
            }
            let n = points.len() as f64;
            Ok([held(sum[0] / n)?, held(sum[1] / n)?, held(sum[2] / n)?])
        };
        let at = mean(&|p| p.at)?;
        let moved: Vec<[f32; 3]> = (0..frames)
            .map(|f| mean(&|p| p.frames[f]))
            .collect::<Result<_>>()?;
        if at
            .iter()
            .chain(moved.iter().flatten())
            .any(|x| !x.is_finite())
        {
            return Err(refuse(
                "One of the points has a position that is no number: it has no middle to weld at",
            ));
        }
        // It follows the bones as its place does: by all of the points alike, not by the first alone. A weld an
        // earlier studio wrote (`mixed` not set) keeps the first point's weights, as it did when it was made.
        let skins: Vec<&Skin> = (points.iter())
            .filter_map(|id| mesh.points[id].skin.as_ref())
            .collect();
        let share = 1.0 / points.len() as f64;
        let skin = (mixed && skins.len() == points.len()).then(|| {
            let parts: Vec<(&Skin, f64)> = skins.iter().map(|skin| (*skin, share)).collect();
            super::topo::mixed_skins(&parts)
        });
        if let Some(point) = mesh.points.get_mut(&keep) {
            point.at = at;
            point.frames = moved;
            if skin.is_some() {
                point.skin = skin;
            }
        }
    }
    let gone: BTreeSet<PointId> = points[1..].iter().copied().collect();
    // Welded at the first, the point is the first as it was: whose weights and whose motion went is said.
    let mut notes = Vec::new();
    if !centre || !mixed {
        let first = &mesh.points[&keep];
        let is = |n: usize| if n == 1 { "Point" } else { "Points" };
        let other_bones: Vec<PointId> = (gone.iter().copied())
            .filter(|id| *id != keep && !follows_alike(&mesh.points[id], first))
            .collect();
        if !other_bones.is_empty() {
            notes.push(format!(
                "{} {} followed the bones otherwise than point {keep}, whose weights the welded point has.",
                is(other_bones.len()),
                super::ops_fill::list(other_bones)
            ));
        }
        // At the middle the frames are those of all the points alike, whichever way the weights went.
        let other_motion: Vec<PointId> = (gone.iter().copied())
            .filter(|id| !centre && *id != keep && !moves_alike(&mesh.points[id], first))
            .collect();
        if !other_motion.is_empty() {
            notes.push(format!(
                "{} {} moved otherwise in the vertex frames than point {keep}, whose frames the welded point has.",
                is(other_motion.len()),
                super::ops_fill::list(other_motion)
            ));
        }
    }
    let mut empty = Vec::new();
    for (id, face) in &mut mesh.faces {
        if !face.corners.iter().any(|c| gone.contains(&c.point)) {
            continue;
        }
        for corner in &mut face.corners {
            if gone.contains(&corner.point) {
                corner.point = keep;
            }
        }
        // Corners that now stand on one point, one after the other, are one corner.
        let before = face.corners.len();
        let mut k = 0;
        while face.corners.len() > 1 && k < face.corners.len() {
            let next = (k + 1) % face.corners.len();
            if face.corners[k].point == face.corners[next].point {
                face.corners.remove(next);
            } else {
                k += 1;
            }
        }
        let distinct: BTreeSet<PointId> = face.corners.iter().map(|c| c.point).collect();
        if distinct.len() < 3 {
            empty.push(*id);
        } else if face.corners.len() != before {
            face.place = NO_PLACE;
        }
    }
    if empty.len() >= mesh.faces.len() {
        return Err(refuse(
            "Welding these points would leave the mesh without a face: nothing was made",
        ));
    }
    for id in &empty {
        mesh.faces.remove(id);
    }
    mesh.drop_unused_points();
    Ok(Outcome {
        points: vec![keep],
        faces: Vec::new(),
        notes,
    })
}

/// Whether two points follow the same bones by the same weights (a bone of no weight is no bone; a bone named in
/// two places follows by both together).
fn follows_alike(a: &Point, b: &Point) -> bool {
    /// Below this two weights pull a point alike: a sum of two parts differs from the whole in its last bits.
    const SAME: f64 = 1e-6;
    let by_bone = |p: &Point| -> BTreeMap<u8, f64> {
        let mut out = BTreeMap::new();
        let skin = p.skin.as_ref();
        for (bone, weight) in skin
            .into_iter()
            .flat_map(|s| s.bones.iter().zip(&s.weights))
        {
            if *weight != 0.0 {
                *out.entry(*bone).or_insert(0.0) += f64::from(*weight);
            }
        }
        out
    };
    let (a, b) = (by_bone(a), by_bone(b));
    a.len() == b.len()
        && (a.iter().zip(&b)).all(|((x, wa), (y, wb))| x == y && (wa - wb).abs() <= SAME)
}

/// Whether two points move alike in every vertex frame: each as far from where it rests, the same way.
fn moves_alike(a: &Point, b: &Point) -> bool {
    /// Below this no file of the game tells two places apart at the sizes its models have.
    const SAME: f64 = 1e-4;
    a.frames.len() == b.frames.len()
        && (a.frames.iter().zip(&b.frames)).all(|(fa, fb)| {
            (0..3).all(|k| {
                let by_a = f64::from(fa[k]) - f64::from(a.at[k]);
                let by_b = f64::from(fb[k]) - f64::from(b.at[k]);
                (by_a - by_b).abs() <= SAME
            })
        })
}

pub(super) fn flip(mesh: &mut EditMesh, faces: &[FaceId]) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    let back = |n: [f32; 3]| n.map(|x| -x);
    for id in faces {
        if let Some(face) = mesh.faces.get_mut(id) {
            face.corners[1..].reverse();
            for corner in &mut face.corners {
                corner.normal = back(corner.normal);
                corner.frame_normals.iter_mut().for_each(|n| *n = back(*n));
            }
        }
    }
    Ok(Outcome {
        points: Vec::new(),
        faces: faces.to_vec(),
        notes: Vec::new(),
    })
}

pub(super) fn normals(mesh: &mut EditMesh, faces: &[FaceId], smooth: bool) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    let sign = handed(mesh);
    // The mesh as it is, then each of its vertex frames.
    let views = std::iter::once(None).chain((0..mesh.frame_keys.len()).map(Some));
    for view in views {
        let mut of_face: BTreeMap<FaceId, [f64; 3]> = BTreeMap::new();
        let mut of_point: BTreeMap<PointId, [f64; 3]> = BTreeMap::new();
        for id in faces {
            let face = &mesh.faces[id];
            let n = area_normal(&positions(mesh, face, view)).map(|x| x * sign);
            of_face.insert(*id, n);
            for corner in &face.corners {
                let sum = of_point.entry(corner.point).or_default();
                (0..3).for_each(|k| sum[k] += n[k]);
            }
        }
        for id in faces {
            let Some(face) = mesh.faces.get_mut(id) else {
                continue;
            };
            for corner in &mut face.corners {
                let n = if smooth {
                    of_point[&corner.point]
                } else {
                    of_face[id]
                };
                // A face with no area, or normals that cancel, has no direction to give: the corner keeps its own.
                if let Some(n) = unit(n) {
                    match view {
                        None => corner.normal = n,
                        Some(f) => corner.frame_normals[f] = n,
                    }
                }
            }
        }
    }
    Ok(Outcome {
        points: Vec::new(),
        faces: faces.to_vec(),
        notes: Vec::new(),
    })
}
