//! The edits of a source mesh. Each is a value that can be written down and made again: the same edit on the same
//! mesh gives the same mesh, to the bit, which is what undo, recovery after a stop and a saved source project rest on.
//!
//! An edit names points and faces by their ids, and a corner by its face and its place in it. One that names
//! something no longer there is refused whole, and a refused edit changes nothing (the caller edits a copy).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{
    EditMesh, FaceId, Kind, PointId, Skin, held, ops_cut, ops_fill, ops_shape, ops_soft, refuse,
};
use crate::error::Result;

/// What a transform is called in the list of steps; it changes no number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    Move,
    Turn,
    Scale,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Op {
    /// Points moved by `m`: three rows of a 3 by 3 part and, last in each row, what is added. Their vertex frames
    /// move with them, and the normals at them turn as the surface does.
    Transform {
        points: Vec<PointId>,
        m: [[f64; 4]; 3],
        how: How,
    },
    /// Faces lifted by `by`, with new faces closing the gap along the edge of the selection.
    Extrude {
        faces: Vec<FaceId>,
        by: [f32; 3],
    },
    /// Each edge gets a point `at` of the way from its first point to its second; a triangle it bounds is split there.
    Cut {
        edges: Vec<[PointId; 2]>,
        at: f32,
    },
    Delete {
        faces: Vec<FaceId>,
    },
    /// The points become the first of them, at their middle (`centre`) or where the first is.
    /// `mixed`: welded at the middle, the point follows the bones by all of the points alike, as every weld asked
    /// since M7.3 has it ([`Op::as_asked_now`]). A step that an earlier studio wrote lacks it and is made again as
    /// it was made then, with the weights of the first point.
    Weld {
        points: Vec<PointId>,
        centre: bool,
        #[serde(default)]
        mixed: bool,
    },
    Flip {
        faces: Vec<FaceId>,
    },
    /// The normals of the faces made anew from their shape: one a face (flat) or shared at each point (smooth).
    Normals {
        faces: Vec<FaceId>,
        smooth: bool,
    },
    /// UVs moved by `m`: two rows of a 2 by 2 part and what is added. A corner is `[face, place in the face]`.
    Uv {
        corners: Vec<[u32; 2]>,
        m: [[f64; 3]; 2],
    },
    /// A character mesh's points follow these bones by these weights.
    Weights {
        points: Vec<PointId>,
        bones: [u8; 3],
        weights: [f32; 3],
    },
    /// The weights the points have are made to add up to 1, each point keeping its own bones and the ratio between
    /// its weights ([`super::weights`]).
    Normalize {
        points: Vec<PointId>,
    },
    /// Points moved by `m` as [`Op::Transform`] moves them, and the points within `radius` of them moved along by
    /// less the farther they lie: each by the share `falloff` gives its distance. `joined`: only points that an
    /// unbroken run of edges leads to count, measured along those edges.
    Soft {
        points: Vec<PointId>,
        m: [[f64; 4]; 3],
        how: How,
        radius: f32,
        falloff: Falloff,
        joined: bool,
    },
    /// Faces drawn in from their border by `by` and lifted by `depth` along their normal, a ring of new faces
    /// between. `each`: every face by itself; else every group of joined faces as one.
    Inset {
        faces: Vec<FaceId>,
        by: f32,
        depth: f32,
        each: bool,
    },
    /// Every closed ring of open edges among `edges` is closed by one face.
    Fill {
        edges: Vec<[PointId; 2]>,
    },
    /// One face through the points, in the order given.
    Face {
        points: Vec<PointId>,
    },
    /// Two runs of open edges joined by a band of faces, the points of one run to those of the other. `twist` moves
    /// which point meets which along the second run.
    Bridge {
        edges: Vec<[PointId; 2]>,
        twist: i32,
    },
    /// The points go and the faces around each become one.
    DissolvePoints {
        points: Vec<PointId>,
    },
    /// The edges go and the two faces along each become one.
    DissolveEdges {
        edges: Vec<[PointId; 2]>,
    },
    /// Every group of joined faces becomes one face.
    DissolveFaces {
        faces: Vec<FaceId>,
    },
    /// The faces no longer share a point with the others: where they met, each side has its own point now.
    Split {
        faces: Vec<FaceId>,
    },
    /// Every edge of the faces gets `cuts` new points, evenly, and the faces are cut into smaller ones through them.
    Subdivide {
        faces: Vec<FaceId>,
        cuts: u32,
    },
    /// The faces mirrored across the plane that lies `at` on `axis` (0, 1 or 2: the file's own axes). `copy`: the
    /// faces stay and their mirror image is added; points nearer the plane than `weld` are then one with their
    /// image.
    Mirror {
        faces: Vec<FaceId>,
        axis: u8,
        at: f32,
        copy: bool,
        weld: f32,
    },
    /// The ring of four-cornered faces across `edge` is cut `cuts` times, all the way round or as far as it goes.
    /// With one cut, it lies `at` of the way across each face, measured from the side `edge`'s first point is on.
    LoopCut {
        edge: [PointId; 2],
        cuts: u32,
        at: f32,
    },
    /// A cut drawn across faces: from each place of `path` to the next, through the face the two share.
    Knife {
        path: Vec<KnifeAt>,
    },
    /// Each rail's first point moved `at` of the way along its edge towards the rail's second point; what it
    /// carries is taken from both ends by that share.
    Slide {
        rails: Vec<[PointId; 2]>,
        at: f32,
    },
    /// Each edge becomes a band `width` wide on either side, of `segments` faces across, rounded when more than one.
    Bevel {
        edges: Vec<[PointId; 2]>,
        width: f32,
        segments: u32,
    },
    /// The edges made hard (the normals of the faces on either side stay apart) or soft (one normal across).
    Edges {
        edges: Vec<[PointId; 2]>,
        hard: bool,
    },
}

/// How much a point at a share of the radius moves in a soft edit: all of it at 0, nothing at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Falloff {
    /// A smooth hill: flat at the middle and at the rim.
    Smooth,
    /// A straight slope.
    Linear,
    /// A point: steep at the middle.
    Sharp,
    /// A dome: round at the middle, steep at the rim.
    Round,
    /// Everything within the radius moves all the way.
    Even,
}

/// A place a knife cut passes: a point of the mesh, or a spot `t` of the way along an edge from its first point to
/// its second.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "on", rename_all = "camelCase")]
pub enum KnifeAt {
    Point { point: PointId },
    Edge { edge: [PointId; 2], t: f32 },
}

/// What an edit made, for the view to select: the points and faces that are new or that carry the selection on.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Outcome {
    pub points: Vec<PointId>,
    pub faces: Vec<FaceId>,
    /// What the edit says of its own result, a line each: what it could not carry over exactly, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

fn some(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn three(v: [f64; 3]) -> String {
    format!("{}, {}, {}", v[0] as f32, v[1] as f32, v[2] as f32)
}

/// The ids without repeats, in the order given.
pub(super) fn once(ids: &[u32]) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

const IDENTITY: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// How far a character point's three weights may lie from adding up to 1.
pub const WEIGHT_SLACK: f32 = 1e-3;

impl Op {
    /// The edit as it is made when it is asked now, and not made again from a file of steps. A rule that changes
    /// what an edit makes is switched on by a field the step carries, so that a step written before the rule is
    /// made again as it was made then, to the byte; here every such field is set. The two places that take a new
    /// edit call this: a scene's history and a model's document.
    #[must_use]
    pub fn as_asked_now(mut self) -> Self {
        if let Op::Weld { centre, mixed, .. } = &mut self {
            *mixed = *centre;
        }
        self
    }

    /// The step in words: only what it changes.
    pub fn words(&self) -> String {
        match self {
            Op::Transform { points, m, how } => {
                let n = some(once(points).len(), "point", "points");
                match how {
                    How::Move => format!("Moved {n} by {}", three([m[0][3], m[1][3], m[2][3]])),
                    How::Turn => format!("Turned {n}"),
                    How::Scale => format!("Scaled {n}"),
                }
            }
            Op::Extrude { faces, by } => format!(
                "Extruded {} by {}, {}, {}",
                some(once(faces).len(), "face", "faces"),
                by[0],
                by[1],
                by[2]
            ),
            Op::Cut { edges, .. } => format!("Cut {}", some(edges.len(), "edge", "edges")),
            Op::Delete { faces } => format!("Deleted {}", some(once(faces).len(), "face", "faces")),
            Op::Weld { points, .. } => {
                format!(
                    "Welded {} into one",
                    some(once(points).len(), "point", "points")
                )
            }
            Op::Flip { faces } => format!("Flipped {}", some(once(faces).len(), "face", "faces")),
            Op::Normals { faces, smooth } => format!(
                "Normals of {} made {}",
                some(once(faces).len(), "face", "faces"),
                if *smooth { "smooth" } else { "flat" }
            ),
            Op::Uv { corners, .. } => format!(
                "UVs of {} changed",
                some(corners.len(), "corner", "corners")
            ),
            Op::Weights {
                points,
                bones,
                weights,
            } => {
                let named: Vec<String> = (0..3)
                    .filter(|&i| weights[i] != 0.0)
                    .map(|i| format!("bone {} by {}", bones[i], weights[i]))
                    .collect();
                format!(
                    "Weights of {} set: {}",
                    some(once(points).len(), "point", "points"),
                    named.join(", ")
                )
            }
            Op::Normalize { points } => format!(
                "Weights of {} made to add up to 1",
                some(once(points).len(), "point", "points")
            ),
            Op::Soft {
                points,
                m,
                how,
                radius,
                ..
            } => {
                let n = some(once(points).len(), "point", "points");
                let what = match how {
                    How::Move => format!("Moved {n} by {}", three([m[0][3], m[1][3], m[2][3]])),
                    How::Turn => format!("Turned {n}"),
                    How::Scale => format!("Scaled {n}"),
                };
                format!("{what}, softly within {radius}")
            }
            Op::Inset { faces, by, .. } => {
                format!("Inset {} by {by}", some(once(faces).len(), "face", "faces"))
            }
            Op::Fill { edges } => format!("Filled {}", some(edges.len(), "edge", "edges")),
            Op::Face { points } => format!(
                "Made a face of {}",
                some(once(points).len(), "point", "points")
            ),
            Op::Bridge { edges, .. } => format!("Bridged {}", some(edges.len(), "edge", "edges")),
            Op::DissolvePoints { points } => {
                format!("Dissolved {}", some(once(points).len(), "point", "points"))
            }
            Op::DissolveEdges { edges } => {
                format!("Dissolved {}", some(edges.len(), "edge", "edges"))
            }
            Op::DissolveFaces { faces } => format!(
                "Dissolved {} into one",
                some(once(faces).len(), "face", "faces")
            ),
            Op::Split { faces } => {
                format!("Split {} off", some(once(faces).len(), "face", "faces"))
            }
            Op::Subdivide { faces, cuts } => format!(
                "Subdivided {}, {}",
                some(once(faces).len(), "face", "faces"),
                some(*cuts as usize, "cut", "cuts")
            ),
            Op::Mirror {
                faces, axis, copy, ..
            } => format!(
                "Mirrored {} across {}{}",
                some(once(faces).len(), "face", "faces"),
                ["X", "Y", "Z"].get(usize::from(*axis)).unwrap_or(&"?"),
                if *copy { ", as a copy" } else { "" }
            ),
            Op::LoopCut { cuts, .. } => {
                format!("Loop cut, {}", some(*cuts as usize, "cut", "cuts"))
            }
            Op::Knife { path } => {
                format!("Knife cut through {}", some(path.len(), "place", "places"))
            }
            Op::Slide { rails, at } => {
                format!("Slid {} by {at}", some(rails.len(), "point", "points"))
            }
            Op::Bevel {
                edges,
                width,
                segments,
            } => format!(
                "Bevelled {} by {width}, {}",
                some(edges.len(), "edge", "edges"),
                some(*segments as usize, "segment", "segments")
            ),
            Op::Edges { edges, hard } => format!(
                "{} made {}",
                some(edges.len(), "edge", "edges"),
                if *hard { "hard" } else { "soft" }
            ),
        }
    }

    /// The edit made on `mesh`. On a refusal the mesh may be half changed: the caller edits a copy and drops it.
    pub fn on(&self, mesh: &mut EditMesh) -> Result<Outcome> {
        let made = match self {
            Op::Transform { points, m, .. } => transform(mesh, &once(points), m),
            Op::Extrude { faces, by } => ops_shape::extrude(mesh, &once(faces), *by),
            Op::Cut { edges, at } => ops_shape::cut(mesh, edges, *at),
            Op::Delete { faces } => ops_shape::delete(mesh, &once(faces)),
            Op::Weld {
                points,
                centre,
                mixed,
            } => ops_shape::weld(mesh, &once(points), *centre, *mixed),
            Op::Flip { faces } => ops_shape::flip(mesh, &once(faces)),
            Op::Normals { faces, smooth } => ops_shape::normals(mesh, &once(faces), *smooth),
            Op::Uv { corners, m } => uv(mesh, corners, m),
            Op::Weights {
                points,
                bones,
                weights,
            } => weigh(mesh, &once(points), *bones, *weights),
            Op::Normalize { points } => super::weights::normalize(mesh, &once(points)),
            Op::Soft {
                points,
                m,
                radius,
                falloff,
                joined,
                ..
            } => ops_soft::soft(mesh, &once(points), m, *radius, *falloff, *joined),
            Op::Inset {
                faces,
                by,
                depth,
                each,
            } => ops_fill::inset(mesh, &once(faces), *by, *depth, *each),
            Op::Fill { edges } => ops_fill::fill(mesh, edges),
            Op::Face { points } => ops_fill::face(mesh, points),
            Op::Bridge { edges, twist } => ops_fill::bridge(mesh, edges, *twist),
            Op::DissolvePoints { points } => ops_fill::dissolve_points(mesh, &once(points)),
            Op::DissolveEdges { edges } => ops_fill::dissolve_edges(mesh, edges),
            Op::DissolveFaces { faces } => ops_fill::dissolve_faces(mesh, &once(faces)),
            Op::Split { faces } => ops_fill::split(mesh, &once(faces)),
            Op::Mirror {
                faces,
                axis,
                at,
                copy,
                weld,
            } => ops_fill::mirror(mesh, &once(faces), *axis, *at, *copy, *weld),
            Op::Subdivide { faces, cuts } => ops_cut::subdivide(mesh, &once(faces), *cuts),
            Op::LoopCut { edge, cuts, at } => ops_cut::loop_cut(mesh, *edge, *cuts, *at),
            Op::Knife { path } => ops_cut::knife(mesh, path),
            Op::Slide { rails, at } => ops_cut::slide(mesh, rails, *at),
            Op::Bevel {
                edges,
                width,
                segments,
            } => ops_cut::bevel(mesh, edges, *width, *segments),
            Op::Edges { edges, hard } => ops_soft::edges(mesh, edges, *hard),
        }?;
        mesh.check()?;
        Ok(made)
    }
}

fn nothing_chosen() -> crate::error::FormatError {
    refuse("Nothing is selected for this edit")
}

fn det(l: &[[f64; 3]; 3]) -> f64 {
    l[0][0] * (l[1][1] * l[2][2] - l[1][2] * l[2][1])
        - l[0][1] * (l[1][0] * l[2][2] - l[1][2] * l[2][0])
        + l[0][2] * (l[1][0] * l[2][1] - l[1][1] * l[2][0])
}

/// The matrix normals turn by when positions turn by `l`: its cofactors, which for a pure turn is `l` itself.
fn cofactors(l: &[[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let c = |r: usize, k: usize| {
        let (r1, r2, k1, k2) = ((r + 1) % 3, (r + 2) % 3, (k + 1) % 3, (k + 2) % 3);
        l[r1][k1] * l[r2][k2] - l[r1][k2] * l[r2][k1]
    };
    [
        [c(0, 0), c(0, 1), c(0, 2)],
        [c(1, 0), c(1, 1), c(1, 2)],
        [c(2, 0), c(2, 1), c(2, 2)],
    ]
}

fn times(m: &[[f64; 3]; 3], v: [f32; 3]) -> [f64; 3] {
    let v = v.map(f64::from);
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// `p` moved by `l` and `add`. An axis the map leaves alone keeps its bits; a position that is no number stays.
fn moved(p: [f32; 3], l: &[[f64; 3]; 3], add: [f64; 3]) -> Result<[f32; 3]> {
    if p.iter().any(|x| !x.is_finite()) {
        return Ok(p);
    }
    let turned = times(l, p);
    let mut now = p;
    for k in 0..3 {
        if l[k] != IDENTITY[k] || add[k] != 0.0 {
            now[k] = held(turned[k] + add[k])?;
        }
    }
    Ok(now)
}

/// The normal `n` of a surface turned by the map whose cofactors are `c`, of length 1; one with no direction stays.
fn turned_normal(n: [f32; 3], c: &[[f64; 3]; 3]) -> [f32; 3] {
    if n.iter().any(|x| !x.is_finite()) {
        return n;
    }
    let t = times(c, n);
    let length = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
    if !length.is_finite() || length == 0.0 {
        return n;
    }
    t.map(|x| (x / length) as f32)
}

/// Every point of the mesh put where the pose `m` puts it, as a scene does with an object's place. Unlike an edit
/// of points, a pose that mirrors is taken: the normals then still point out of the surface, and every face is wound
/// the other way round so that it looks the way its normals point. A pose that leaves an axis alone keeps that
/// axis's bits. Refused: a pose that is no number, or one that presses the mesh flat.
pub(crate) fn posed(mesh: &mut EditMesh, m: &[[f64; 4]; 3]) -> Result<()> {
    if m.iter().flatten().any(|x| !x.is_finite()) {
        return Err(refuse("Every number of a place must be a number"));
    }
    let l = [
        [m[0][0], m[0][1], m[0][2]],
        [m[1][0], m[1][1], m[1][2]],
        [m[2][0], m[2][1], m[2][2]],
    ];
    let add = [m[0][3], m[1][3], m[2][3]];
    let d = det(&l);
    if d == 0.0 {
        return Err(refuse(
            "A place that presses the mesh flat leaves it no surface: nothing was made",
        ));
    }
    for point in mesh.points.values_mut() {
        point.at = moved(point.at, &l, add)?;
        for frame in &mut point.frames {
            *frame = moved(*frame, &l, add)?;
        }
    }
    if l == IDENTITY {
        return Ok(());
    }
    // The cofactors of a mirroring map point into the surface: turned back, they point out of it again.
    let c = cofactors(&l).map(|row| row.map(|x| if d < 0.0 { -x } else { x }));
    for face in mesh.faces.values_mut() {
        for corner in &mut face.corners {
            corner.normal = turned_normal(corner.normal, &c);
            for n in &mut corner.frame_normals {
                *n = turned_normal(*n, &c);
            }
        }
        if d < 0.0 {
            face.corners[1..].reverse();
            face.place = super::NO_PLACE;
        }
    }
    Ok(())
}

fn transform(mesh: &mut EditMesh, points: &[PointId], m: &[[f64; 4]; 3]) -> Result<Outcome> {
    if points.is_empty() {
        return Err(nothing_chosen());
    }
    if m.iter().flatten().any(|x| !x.is_finite()) {
        return Err(refuse("Every number of the edit must be a number"));
    }
    let l = [
        [m[0][0], m[0][1], m[0][2]],
        [m[1][0], m[1][1], m[1][2]],
        [m[2][0], m[2][1], m[2][2]],
    ];
    let add = [m[0][3], m[1][3], m[2][3]];
    let d = det(&l);
    if d < 0.0 {
        return Err(refuse(
            "A scale below 0 would mirror the selection and turn its faces inside out: use Flip, or a number above 0",
        ));
    }
    for id in points {
        mesh.point(*id)?;
    }
    let chosen: BTreeSet<PointId> = points.iter().copied().collect();
    for id in points {
        let point = mesh.points.get_mut(id).ok_or_else(nothing_chosen)?;
        point.at = moved(point.at, &l, add)?;
        for frame in &mut point.frames {
            *frame = moved(*frame, &l, add)?;
        }
    }
    // A flattening (the map has no inverse) leaves the normals: they are made anew with "Normals".
    if l != IDENTITY && d > 0.0 {
        let c = cofactors(&l);
        for corner in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
            if chosen.contains(&corner.point) {
                corner.normal = turned_normal(corner.normal, &c);
                for n in &mut corner.frame_normals {
                    *n = turned_normal(*n, &c);
                }
            }
        }
    }
    Ok(Outcome {
        points: points.to_vec(),
        faces: Vec::new(),
        notes: Vec::new(),
    })
}

fn uv(mesh: &mut EditMesh, corners: &[[u32; 2]], m: &[[f64; 3]; 2]) -> Result<Outcome> {
    if corners.is_empty() {
        return Err(nothing_chosen());
    }
    if m.iter().flatten().any(|x| !x.is_finite()) {
        return Err(refuse("Every number of the edit must be a number"));
    }
    let unit = [[1.0, 0.0], [0.0, 1.0]];
    let mut seen = BTreeSet::new();
    for &[face, place] in corners {
        if !seen.insert((face, place)) {
            continue;
        }
        let corner = (mesh.faces.get_mut(&face))
            .and_then(|f| f.corners.get_mut(place as usize))
            .ok_or_else(|| {
                refuse(format!(
                    "Corner {place} of face {face} is no longer in the model: it changed since it was selected. \
                     Select again"
                ))
            })?;
        let was = corner.uv;
        if was.iter().any(|x| !x.is_finite()) {
            continue;
        }
        for k in 0..2 {
            if [m[k][0], m[k][1]] != unit[k] || m[k][2] != 0.0 {
                corner.uv[k] =
                    held(m[k][0] * f64::from(was[0]) + m[k][1] * f64::from(was[1]) + m[k][2])?;
            }
        }
    }
    Ok(Outcome::default())
}

fn weigh(
    mesh: &mut EditMesh,
    points: &[PointId],
    bones: [u8; 3],
    weights: [f32; 3],
) -> Result<Outcome> {
    if mesh.kind != Kind::Character {
        return Err(refuse(
            "Only a character mesh has bones and weights: an item mesh follows one bone whole",
        ));
    }
    if points.is_empty() {
        return Err(nothing_chosen());
    }
    if weights.iter().any(|w| !w.is_finite() || *w < 0.0) {
        return Err(refuse("A weight is a number from 0 to 1"));
    }
    let sum: f32 = weights.iter().sum();
    if (sum - 1.0).abs() > WEIGHT_SLACK {
        return Err(refuse(format!(
            "The three weights must add up to 1 (these add up to {sum}): the client does not make them 1 itself"
        )));
    }
    let mut skin = Skin { bones, weights };
    for slot in 0..3 {
        if slot > 0 && weights[slot] == 0.0 {
            skin.bones[slot] = 0;
        } else if usize::from(bones[slot]) >= mesh.bones {
            return Err(refuse(format!(
                "Bone {} is not in this mesh: it has {} bones, numbered from 0",
                bones[slot], mesh.bones
            )));
        }
    }
    for id in points {
        mesh.point(*id)?;
    }
    for id in points {
        if let Some(point) = mesh.points.get_mut(id) {
            point.skin = Some(skin);
        }
    }
    Ok(Outcome {
        points: points.to_vec(),
        faces: Vec::new(),
        notes: Vec::new(),
    })
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
