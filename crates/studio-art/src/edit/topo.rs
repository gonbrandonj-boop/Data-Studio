//! What the edits that change how a mesh is joined share: which faces meet along an edge and at a point, a new
//! point or corner made of several others, and a face settled so that the file's triangles follow its outline.
//!
//! Everything here is a pure function of the mesh, walked in the order of its ids: the same mesh gives the same
//! answer, to the bit, which is what a step made again rests on.

use std::collections::BTreeMap;

use super::ops_shape::{area_normal, handed, positions, unit};
use super::{Corner, EditMesh, Face, FaceId, NO_PLACE, Point, PointId, Skin, held, refuse};
use crate::error::Result;

/// An edge: its two points, the lower id first.
pub(super) type Edge = (PointId, PointId);

pub(super) fn edge(a: PointId, b: PointId) -> Edge {
    (a.min(b), a.max(b))
}

/// One face along an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Side {
    pub face: FaceId,
    /// The place in the face of the corner the edge leaves from, in the face's own winding.
    pub at: usize,
    /// Whether the face walks the edge from its lower point to its higher.
    pub forward: bool,
}

/// Every edge of the mesh with the faces along it, the faces in the order of their ids. One face is an open edge,
/// two a joined one, more an edge the surface forks at. A face that walks the same edge twice is there twice.
pub(super) fn edges(mesh: &EditMesh) -> BTreeMap<Edge, Vec<Side>> {
    let mut out: BTreeMap<Edge, Vec<Side>> = BTreeMap::new();
    for (id, face) in &mesh.faces {
        let n = face.corners.len();
        for at in 0..n {
            let (a, b) = (face.corners[at].point, face.corners[(at + 1) % n].point);
            if a == b {
                continue;
            }
            out.entry(edge(a, b)).or_default().push(Side {
                face: *id,
                at,
                forward: a < b,
            });
        }
    }
    out
}

/// Every point with the corners at it: the face and the place in it, in the order of the face ids.
pub(super) fn corners_at(mesh: &EditMesh) -> BTreeMap<PointId, Vec<(FaceId, usize)>> {
    let mut out: BTreeMap<PointId, Vec<(FaceId, usize)>> = BTreeMap::new();
    for (id, face) in &mesh.faces {
        for (at, corner) in face.corners.iter().enumerate() {
            out.entry(corner.point).or_default().push((*id, at));
        }
    }
    out
}

/// The skin of a point made of several, each by its share: the three strongest bones of all of them, their weights
/// scaled so that together they weigh what all did. (`ops_shape::mixed_skin` is this for two.)
pub(super) fn mixed_skins(parts: &[(&Skin, f64)]) -> Skin {
    let mut by_bone: BTreeMap<u8, f64> = BTreeMap::new();
    for (skin, share) in parts {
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
        bones: [parts.first().map_or(0, |p| p.0.bones[0]), 0, 0],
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

/// A point made of others, each by its share: where it lies, where it lies in every vertex frame, and the bones it
/// follows. The shares need not add up to 1 for the place (a point may be pushed past the others); the bones are
/// mixed by the shares above 0 only, since no point follows a bone by less than nothing, and those are then taken
/// as parts of their own sum.
pub(super) fn mixed_point(mesh: &EditMesh, parts: &[(PointId, f64)]) -> Result<Point> {
    if parts.is_empty() || parts.iter().any(|p| !p.1.is_finite()) {
        return Err(refuse("Every number of the edit must be a number"));
    }
    let mut from = Vec::with_capacity(parts.len());
    for (id, share) in parts {
        from.push((mesh.point(*id)?, *share));
    }
    let mix = |of: &dyn Fn(&Point) -> [f32; 3]| -> Result<[f32; 3]> {
        let mut at = [0f64; 3];
        for (point, share) in &from {
            let p = of(point);
            for k in 0..3 {
                at[k] += f64::from(p[k]) * share;
            }
        }
        Ok([held(at[0])?, held(at[1])?, held(at[2])?])
    };
    let frames = (0..mesh.frame_keys.len())
        .map(|f| mix(&|p: &Point| p.frames[f]))
        .collect::<Result<Vec<_>>>()?;
    // With a share at or below 0 left out, the shares that stay are parts of their own sum: else a point pushed past
    // the others would follow its bones by more than any of them does. With none left out they are used as given.
    let above: f64 = (from.iter().map(|p| p.1).filter(|s| *s > 0.0)).sum();
    let whole = if from.iter().all(|p| p.1 > 0.0) || above <= 0.0 || above.is_nan() {
        1.0
    } else {
        above
    };
    let skins: Vec<(&Skin, f64)> = (from.iter())
        .filter(|(_, share)| *share > 0.0)
        .filter_map(|(p, share)| p.skin.as_ref().map(|s| (s, *share / whole)))
        .collect();
    let skinned = from.iter().all(|(p, _)| p.skin.is_some());
    Ok(Point {
        at: mix(&|p: &Point| p.at)?,
        skin: (skinned && !skins.is_empty()).then(|| mixed_skins(&skins)),
        frames,
    })
}

/// A corner at `point` made of other corners, each by its share: its UV mixed, and its normal and frame normals
/// mixed and made of length 1 (the first part's where they cancel). It has no place in the file.
pub(super) fn mixed_corner(point: PointId, parts: &[(&Corner, f64)]) -> Result<Corner> {
    let Some((first, _)) = parts.first() else {
        return Err(refuse("Nothing is selected for this edit"));
    };
    let mut uv = [0f64; 2];
    for (corner, share) in parts {
        uv[0] += f64::from(corner.uv[0]) * share;
        uv[1] += f64::from(corner.uv[1]) * share;
    }
    let normal = |of: &dyn Fn(&Corner) -> [f32; 3]| -> [f32; 3] {
        let mut n = [0f64; 3];
        for (corner, share) in parts {
            let c = of(corner);
            for k in 0..3 {
                n[k] += f64::from(c[k]) * share;
            }
        }
        unit(n).unwrap_or_else(|| of(first))
    };
    Ok(Corner {
        point,
        uv: [held(uv[0])?, held(uv[1])?],
        normal: normal(&|c: &Corner| c.normal),
        frame_normals: (0..first.frame_normals.len())
            .map(|f| normal(&|c: &Corner| c.frame_normals[f]))
            .collect(),
        vertex: NO_PLACE,
    })
}

/// Which way the mesh's normals point from the winding of its faces ([`handed`]): 1 or -1. Asked once an edit, before
/// it changes anything, so that the normals it makes point as the file's own do.
pub(super) fn sign(mesh: &EditMesh) -> f64 {
    handed(mesh)
}

/// The corners of a face given flat normals: each the face's own, from its outline, in the mesh as it is and in
/// every vertex frame, pointing as `sign` says. A face with no area keeps the normals its corners had.
pub(super) fn flat(mesh: &EditMesh, sign: f64, corners: &mut [Corner]) {
    let face = Face {
        corners: corners.to_vec(),
        place: NO_PLACE,
    };
    let of = |frame: Option<usize>| {
        let n = area_normal(&positions(mesh, &face, frame));
        unit(n.map(|x| x * sign))
    };
    let base = of(None);
    let frames: Vec<Option<[f32; 3]>> = (0..mesh.frame_keys.len()).map(|f| of(Some(f))).collect();
    for corner in corners {
        if let Some(n) = base {
            corner.normal = n;
        }
        corner.frame_normals.resize(frames.len(), corner.normal);
        for (f, n) in frames.iter().enumerate() {
            if let Some(n) = n {
                corner.frame_normals[f] = *n;
            }
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How much of the outline's own turning a triangle of it has: above 0 for one that winds as the outline does and
/// has area, 0 for one with none, below for one that winds against it. Measured against the outline's size, so the
/// answer does not depend on how large the mesh is.
fn turning(at: &[[f64; 3]], n: [f64; 3], a: usize, b: usize, c: usize) -> f64 {
    dot(cross(sub(at[b], at[a]), sub(at[c], at[a])), n)
}

/// The least share of the outline's doubled area a triangle must have to count as one with area.
const THIN: f64 = 1e-9;

/// Whether the triangles the file makes of an outline, fanned from its corner `start`, all have area and all wind
/// as the outline does: then they cover it and nothing else.
pub(super) fn fans_from(at: &[[f64; 3]], n: [f64; 3], start: usize) -> bool {
    let (len, size) = (at.len(), dot(n, n));
    (1..len - 1).all(|i| {
        let (b, c) = ((start + i) % len, (start + i + 1) % len);
        turning(at, n, start, b, c) > THIN * size
    })
}

/// Whether `p` lies inside the triangle `a`, `b`, `c` or on its border, seen along `n`.
fn inside(at: &[[f64; 3]], n: [f64; 3], p: usize, a: usize, b: usize, c: usize) -> bool {
    let side = |u: usize, v: usize| dot(cross(sub(at[v], at[u]), sub(at[p], at[u])), n);
    side(a, b) >= 0.0 && side(b, c) >= 0.0 && side(c, a) >= 0.0
}

/// An outline cut into triangles, an ear at a time: the places of each triangle's corners in it. `None` when no ear
/// is left to cut while corners remain, which an outline that crosses itself gives.
fn ears(at: &[[f64; 3]], n: [f64; 3]) -> Option<Vec<[usize; 3]>> {
    let size = dot(n, n);
    let mut left: Vec<usize> = (0..at.len()).collect();
    let mut out = Vec::with_capacity(at.len() - 2);
    while left.len() > 3 {
        let len = left.len();
        let ear = (0..len).find(|&i| {
            let (a, b, c) = (left[(i + len - 1) % len], left[i], left[(i + 1) % len]);
            turning(at, n, a, b, c) > THIN * size
                && (left.iter()).all(|&p| p == a || p == b || p == c || !inside(at, n, p, a, b, c))
        })?;
        out.push([
            left[(ear + len - 1) % len],
            left[ear],
            left[(ear + 1) % len],
        ]);
        left.remove(ear);
    }
    // The three corners left are a triangle like the others only when they wind as the outline does and have area:
    // of an outline that crosses itself the last ones can lie the other way up.
    let last = turning(at, n, left[0], left[1], left[2]);
    if last <= THIN * size || last.is_nan() {
        return None;
    }
    out.push([left[0], left[1], left[2]]);
    Some(out)
}

/// The face `id` settled so that the triangles the file makes of it, fanned from its first corner, cover its
/// outline and nothing else. A face that already does is left as it is, to the bit. Else its corners are turned to
/// start at the first corner that does; and where none does (the outline bends in at more than one side), the face
/// is cut into triangles, the first of them keeping the id. Answers the faces it is now. A face with no area, or
/// whose outline crosses itself, is left as it is: the check of the mesh names those.
pub(super) fn settled(mesh: &mut EditMesh, id: FaceId) -> Result<Vec<FaceId>> {
    let face = mesh.face(id)?.clone();
    let len = face.corners.len();
    if len <= 3 {
        return Ok(vec![id]);
    }
    let at: Vec<[f64; 3]> = (positions(mesh, &face, None).iter())
        .map(|p| p.map(f64::from))
        .collect();
    if at.len() != len {
        return Ok(vec![id]);
    }
    let n = area_normal(&positions(mesh, &face, None));
    let area = dot(n, n);
    if area <= 0.0 || area.is_nan() || fans_from(&at, n, 0) {
        return Ok(vec![id]);
    }
    if let Some(start) = (1..len).find(|&s| fans_from(&at, n, s)) {
        let mut corners = face.corners.clone();
        corners.rotate_left(start);
        mesh.faces.insert(
            id,
            Face {
                corners,
                place: NO_PLACE,
            },
        );
        return Ok(vec![id]);
    }
    let Some(triangles) = ears(&at, n) else {
        return Ok(vec![id]);
    };
    let mut out = Vec::with_capacity(triangles.len());
    for (i, t) in triangles.into_iter().enumerate() {
        let part = Face {
            corners: t.iter().map(|&k| face.corners[k].clone()).collect(),
            place: NO_PLACE,
        };
        if i == 0 {
            mesh.faces.insert(id, part);
            out.push(id);
        } else {
            out.push(mesh.add_face(part)?);
        }
    }
    Ok(out)
}

/// Whether the file's triangles of the face `id` cover its outline: a face of three corners with area, or a larger
/// one that fans from its first corner. A face with no area does not.
pub(super) fn fans(mesh: &EditMesh, face: &Face) -> bool {
    let at: Vec<[f64; 3]> = (positions(mesh, face, None).iter())
        .map(|p| p.map(f64::from))
        .collect();
    let n = area_normal(&positions(mesh, face, None));
    at.len() == face.corners.len() && at.len() >= 3 && dot(n, n) > 0.0 && fans_from(&at, n, 0)
}

#[cfg(test)]
#[path = "topo_tests.rs"]
mod tests;
