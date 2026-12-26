//! Two closed meshes made one by what they share: joined, one cut out of the other, or only what is in both
//! ([`crate::scene::stack`]'s Boolean modifier).
//!
//! Nothing here is a step: the stack is built again whenever it is looked at or exported, so the same two meshes
//! give the same mesh, to the bit, on every run.
//!
//! **How.** Both meshes are laid on one grid of whole numbers and every question of the cut (which side of a plane,
//! which side of a line, is this the same point) is answered with whole numbers, never rounded. So the two surfaces
//! agree about every point and every edge of the cut line, also where faces lie in one plane or an edge runs through
//! an edge. In steps:
//!
//! 1. Every pair of triangles that may meet is found with a tree of boxes, and where they meet is worked out: a
//!    point, a line, or for two in one plane the part they share.
//! 2. Each triangle that is met is cut into smaller ones along those lines ([`Net`]). A point on an edge is given to
//!    the faces on both sides of it, so no crack opens.
//! 3. The pieces between cut lines are inside or outside the other mesh as a whole. Which is read from the faces of
//!    the other mesh at the cut line, and for a piece no line borders from how far the other mesh winds around it.
//! 4. The pieces `how` keeps are cleaned of slivers, put back together into the largest convex faces that are cheap
//!    to find, and given their UVs and normals from the face each came from.
//! 5. The result is checked before it takes the mesh's place: open edges, forked edges, faces wound against each
//!    other, or a volume that cannot be right refuse it.
//!
//! **Tolerances.** All follow the size of the two meshes: the larger of half their common box and of their farthest
//! coordinate, since a file's number is held to a share of itself.
//!
//! | What | Share of the size | What it does |
//! |---|---|---|
//! | the grid | 2^-25 of half the common box | points nearer than this are one point |
//! | [`SAME_PLANE`] | 2^-21 | numbers along an axis nearer than this are made one, so faces meant to be flush are |
//! | [`nudges`] | 1.5 * 2^-21 | how far faces that are almost flush are moved apart for the questions of the cut |
//! | [`SLIVER`] | 2^-18 | a cut's edges shorter than this and triangles lower than this are taken away |
//!
//! What is not cut keeps its numbers to the bit: the grid only decides, it is not where the points end up.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::check::{self, FindingKind};
use super::ops_shape::{area_normal, positions, unit};
use super::{Corner, EditMesh, Face, FaceId, Kind, MOST_BUILT, NO_PLACE, Point, PointId, topo};
use super::{held, refuse};
use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    /// Both, as one closed surface.
    Union,
    /// The mesh without what lies inside the other.
    Difference,
    /// Only what lies inside both.
    Intersect,
}

type V3 = [f64; 3];
type I3 = [i64; 3];

/// Half the common box in steps of the grid. The bounds of every whole number below follow from it: a triangle's
/// normal stays under 2^54, a point of the cut under 2^110 over 2^83.
const GRID: f64 = 33_554_432.0;
/// Numbers along one axis this near, as a share of the size, are made one.
const SAME_PLANE: f64 = 1.0 / 2_097_152.0;
/// The shortest edge and the lowest triangle a cut leaves, as a share of the size.
const SLIVER: f64 = 1.0 / 262_144.0;
/// How many times half their common box the two meshes may lie from the middle of their space.
const FARTHEST: f64 = 4096.0;
/// The most pairs of triangles looked at closely: some seconds of work.
const MOST_PAIRS: usize = 4_000_000;
/// The most triangles looked at to tell which of the parts no cut line borders are inside: some seconds of work.
const MOST_LOOKED: usize = 200_000_000;
/// The most corners a face put back together has.
const MOST_CORNERS: usize = 128;
/// How often the pieces are looked through for slivers.
const MOST_ROUNDS: usize = 64;

const NONE: usize = usize::MAX;

const NAMES: [&str; 2] = ["This mesh", "The other mesh"];

/// `mesh` becomes what `how` makes of it and `with`, which is given in the space of `mesh`.
pub fn boolean(mesh: &mut EditMesh, with: &EditMesh, how: How) -> Result<Vec<String>> {
    fits(mesh, NAMES[0])?;
    fits(with, NAMES[1])?;
    let triangles = mesh.triangles().saturating_add(with.triangles());
    if triangles > MOST_BUILT {
        return Err(refuse(format!(
            "The two meshes hold {triangles} triangles together: a Boolean takes {MOST_BUILT} at most. Nothing was made"
        )));
    }
    let volumes = [
        encloses(mesh, NAMES[0], "this mesh")?,
        encloses(with, NAMES[1], "the other mesh")?,
    ];
    let mut notes = Vec::new();
    let made = if apart(mesh, with) {
        match how {
            How::Union => Some(beside(mesh, with)?),
            How::Difference => None,
            How::Intersect => return Err(nothing_left()),
        }
    } else {
        cut(mesh, with, how, &mut notes)?
    };
    let Some(made) = made else {
        return Ok(notes);
    };
    sound(&made, volumes, how)?;
    let from_other = made.faces.len() > mesh.faces.len()
        || made.faces.keys().any(|id| !mesh.faces.contains_key(id));
    if from_other && how != How::Difference {
        notes.push(
            "The faces that came from the other mesh keep its UVs and are drawn with this object's picture."
                .to_owned(),
        );
    } else if from_other {
        notes.push(
            "The faces of the cut keep the other mesh's UVs and are drawn with this object's picture."
                .to_owned(),
        );
    }
    *mesh = made;
    Ok(notes)
}

fn nothing_left() -> crate::error::FormatError {
    refuse("The two meshes share no space, so nothing would be left. Nothing was made")
}

// What is taken.

/// The mesh is one a cut can be made in: no bones, no vertex frames, closed, every number a number.
fn fits(mesh: &EditMesh, name: &str) -> Result<()> {
    let weighted = mesh.points.values().filter(|p| p.skin.is_some()).count();
    if mesh.kind == Kind::Character || weighted > 0 {
        return Err(refuse(format!(
            "{name} is a character mesh or has bone weights ({weighted} points): they cannot be carried through a \
             Boolean. Nothing was made"
        )));
    }
    let frames = (mesh.frame_keys.len()).max(
        mesh.points
            .values()
            .map(|p| p.frames.len())
            .max()
            .unwrap_or(0),
    );
    if frames > 0 {
        return Err(refuse(format!(
            "{name} has {frames} vertex frames: they cannot be carried through a Boolean. Nothing was made"
        )));
    }
    if mesh.faces.is_empty() {
        return Err(refuse(format!("{name} has no faces. Nothing was made")));
    }
    mesh.check()?;
    let bad_points = (mesh.points.values())
        .filter(|p| !p.at.iter().all(|x| x.is_finite()))
        .count();
    let bad_faces = (mesh.faces.values())
        .filter(|f| {
            (f.corners.iter()).any(|c| !c.uv.iter().chain(&c.normal).all(|x| x.is_finite()))
        })
        .count();
    if bad_points + bad_faces > 0 {
        return Err(refuse(format!(
            "{name} has a number that is no number at {bad_points} points and {bad_faces} faces. Nothing was made"
        )));
    }
    let report = check::report(mesh);
    let count = |kind: FindingKind| {
        (report.findings.iter())
            .find(|f| f.kind == kind)
            .map_or(0, |f| f.count)
    };
    let open = count(FindingKind::OpenEdges);
    if open > 0 {
        return Err(refuse(format!(
            "{name} is not closed: it has {open} open edges. Fill its holes first. Nothing was made"
        )));
    }
    let forked = count(FindingKind::ForkedEdges);
    if forked > 0 {
        return Err(refuse(format!(
            "{name} has {forked} edges with more than two faces: it has no clear inside. Nothing was made"
        )));
    }
    let against = count(FindingKind::WoundAgainst);
    if against > 0 {
        return Err(refuse(format!(
            "{name} has {against} edges whose two faces are wound against each other: flip the faces that look the \
             wrong way first. Nothing was made"
        )));
    }
    Ok(())
}

fn encloses(mesh: &EditMesh, name: &str, whose: &str) -> Result<f64> {
    let volume = measure(mesh).0;
    let (low, high) = bounds(mesh.points.values().map(|p| p.at.map(f64::from)));
    let long = length(sub(high, low));
    if volume.abs() <= 1e-9 * long * long * long {
        return Err(refuse(format!(
            "{name} encloses no volume. Nothing was made"
        )));
    }
    if volume < 0.0 {
        return Err(refuse(format!(
            "{name} is inside out: its faces look into it. Flip its faces ({whose}) first. Nothing was made"
        )));
    }
    Ok(volume)
}

/// The volume a mesh's faces enclose, counted outward, and the area they have.
fn measure(mesh: &EditMesh) -> (f64, f64) {
    let (low, high) = bounds(mesh.points.values().map(|p| p.at.map(f64::from)));
    let middle = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
    let (mut volume, mut area) = (0.0, 0.0);
    for face in mesh.faces.values() {
        let at: Vec<V3> = (positions(mesh, face, None).iter())
            .map(|p| sub(p.map(f64::from), middle))
            .collect();
        let Some(first) = at.first() else { continue };
        for pair in at.windows(2).skip(1) {
            let n = cross(sub(pair[0], *first), sub(pair[1], *first));
            volume += dot(n, *first) / 6.0;
            area += length(n) / 2.0;
        }
    }
    (volume, area)
}

/// The result is a closed surface of a volume the two meshes can give.
fn sound(made: &EditMesh, [a, b]: [f64; 2], how: How) -> Result<()> {
    let report = check::report(made);
    let broken: usize = (report.findings.iter())
        .filter(|f| {
            matches!(
                f.kind,
                FindingKind::OpenEdges | FindingKind::ForkedEdges | FindingKind::WoundAgainst
            )
        })
        .map(|f| f.count)
        .sum();
    if broken > 0 {
        return Err(not_closed(broken));
    }
    let volume = measure(made).0;
    let (least, most) = match how {
        How::Union => (a.max(b), a + b),
        How::Difference => (a - b, a),
        How::Intersect => (0.0, a.min(b)),
    };
    let slack = 1e-3 * (a + b);
    if !(volume >= least - slack && volume <= most + slack) {
        return Err(refuse(
            "The Boolean came out with a volume these two meshes cannot give: one of them passes through itself. \
             Nothing was made",
        ));
    }
    Ok(())
}

fn not_closed(edges: usize) -> crate::error::FormatError {
    refuse(format!(
        "The Boolean would leave {edges} edges that do not close: one of the two meshes passes through itself near \
         the cut. Mend it, or move one of them a little. Nothing was made"
    ))
}

fn bounds(points: impl Iterator<Item = V3>) -> (V3, V3) {
    points.fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(low, high), p| {
            (
                [0, 1, 2].map(|k| low[k].min(p[k])),
                [0, 1, 2].map(|k| high[k].max(p[k])),
            )
        },
    )
}

/// What the tolerances are shares of.
fn size_of(low: V3, high: V3) -> f64 {
    (0..3)
        .map(|k| {
            ((high[k] - low[k]) / 2.0)
                .max(low[k].abs())
                .max(high[k].abs())
        })
        .fold(0.0, f64::max)
}

/// Whether the boxes of the two meshes lie clear of each other.
fn apart(mesh: &EditMesh, with: &EditMesh) -> bool {
    let (a, b) = (used_bounds(mesh), used_bounds(with));
    let gap = SLIVER
        * size_of(
            [0, 1, 2].map(|k| a.0[k].min(b.0[k])),
            [0, 1, 2].map(|k| a.1[k].max(b.1[k])),
        );
    (0..3).any(|k| a.0[k] > b.1[k] + gap || b.0[k] > a.1[k] + gap)
}

fn used_bounds(mesh: &EditMesh) -> (V3, V3) {
    bounds(
        (mesh.faces.values())
            .flat_map(|f| &f.corners)
            .filter_map(|c| mesh.points.get(&c.point))
            .map(|p| p.at.map(f64::from)),
    )
}

/// Two meshes that do not meet, as one.
fn beside(mesh: &EditMesh, with: &EditMesh) -> Result<EditMesh> {
    let mut out = mesh.clone();
    let mut point_of: BTreeMap<PointId, PointId> = BTreeMap::new();
    for face in with.faces.values() {
        let mut corners = face.corners.clone();
        for corner in &mut corners {
            let id = match point_of.get(&corner.point) {
                Some(id) => *id,
                None => {
                    let id = out.add_point(with.point(corner.point)?.clone())?;
                    point_of.insert(corner.point, id);
                    id
                }
            };
            corner.point = id;
            corner.vertex = NO_PLACE;
        }
        out.add_face(Face {
            corners,
            place: NO_PLACE,
        })?;
    }
    Ok(out)
}

// Vectors.

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn mix(a: V3, b: V3, t: f64) -> V3 {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

fn sub_i(a: I3, b: I3) -> I3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross_i(a: I3, b: I3) -> I3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot_i(a: I3, b: I3) -> i128 {
    (0..3).map(|k| i128::from(a[k]) * i128::from(b[k])).sum()
}

fn sign(v: i128) -> i32 {
    v.signum() as i32
}

/// Which way the tetrahedron `p`, `q`, `a`, `b` turns.
fn turn_3(p: I3, q: I3, a: I3, b: I3) -> i32 {
    sign(dot_i(cross_i(sub_i(a, p), sub_i(b, p)), sub_i(q, p)))
}

// Whole numbers wider than the machine's.

/// A whole number of up to 384 bits with its sign: what three coordinates of the cut multiply to.
#[derive(Debug, Clone, Copy)]
struct Wide {
    less: bool,
    parts: [u64; 6],
}

impl Wide {
    fn of(v: i128) -> Self {
        let m = v.unsigned_abs();
        Self {
            less: v < 0,
            parts: [m as u64, (m >> 64) as u64, 0, 0, 0, 0],
        }
    }

    fn times(self, v: i128) -> Self {
        let m = v.unsigned_abs();
        let by = [m as u64, (m >> 64) as u64];
        let mut parts = [0u64; 6];
        for (j, b) in by.into_iter().enumerate() {
            let mut carry = 0u128;
            for i in 0..6 - j {
                let sum =
                    u128::from(self.parts[i]) * u128::from(b) + u128::from(parts[i + j]) + carry;
                parts[i + j] = sum as u64;
                carry = sum >> 64;
            }
        }
        Self {
            less: self.less != (v < 0),
            parts,
        }
    }

    fn plus(self, other: Self) -> Self {
        if self.less == other.less {
            let mut carry = 0u128;
            let mut parts = [0u64; 6];
            for (i, part) in parts.iter_mut().enumerate() {
                let sum = u128::from(self.parts[i]) + u128::from(other.parts[i]) + carry;
                *part = sum as u64;
                carry = sum >> 64;
            }
            return Self {
                less: self.less,
                parts,
            };
        }
        let larger = self.parts.iter().rev().ge(other.parts.iter().rev());
        let (big, small) = if larger { (self, other) } else { (other, self) };
        let mut parts = [0u64; 6];
        let mut borrow = false;
        for (i, part) in parts.iter_mut().enumerate() {
            let (once, a) = big.parts[i].overflowing_sub(small.parts[i]);
            let (twice, b) = once.overflowing_sub(u64::from(borrow));
            *part = twice;
            borrow = a || b;
        }
        Self {
            less: big.less,
            parts,
        }
    }

    fn sign(self) -> i32 {
        if self.parts == [0; 6] {
            0
        } else if self.less {
            -1
        } else {
            1
        }
    }
}

fn wide(a: i128, b: i128) -> Wide {
    Wide::of(a).times(b)
}

fn common(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Points.

/// Where a point came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Whose {
    This,
    Other,
    Cut,
}

/// Every place of the two meshes and of their cut line, each once.
struct Places {
    /// The place on the grid as three whole numbers over a fourth, which is above 0, in lowest terms.
    exact: Vec<[i128; 4]>,
    /// The same as plain numbers: off by less than 2^-26 of a step.
    grid: Vec<V3>,
    /// Where the point lies in the mesh.
    at: Vec<V3>,
    from: Vec<Whose>,
    /// Only asked, never walked.
    known: HashMap<[i128; 4], u32>,
}

/// A bound on how far a difference of two numbers of [`Places::grid`] is off.
const OFF: f64 = 1.0 / 16_777_216.0;

impl Places {
    fn put(&mut self, exact: [i128; 4], at: impl FnOnce() -> V3, from: Whose) -> u32 {
        if let Some(&id) = self.known.get(&exact) {
            return id;
        }
        let id = self.exact.len() as u32;
        self.known.insert(exact, id);
        self.exact.push(exact);
        let under = exact[3] as f64;
        self.grid.push([0, 1, 2].map(|k| exact[k] as f64 / under));
        self.at.push(at());
        self.from.push(from);
        id
    }

    /// Where the edge `p`, `q` goes through the plane through `on` that `normal` stands on. Its ends lie on two
    /// sides of the plane.
    fn through(&mut self, p: (u32, I3), q: (u32, I3), normal: I3, on: I3) -> u32 {
        let (p, q) = if p.0 <= q.0 { (p, q) } else { (q, p) };
        let way = sub_i(q.1, p.1);
        let (mut above, mut under) = (dot_i(normal, sub_i(on, p.1)), dot_i(normal, way));
        if under < 0 {
            (above, under) = (-above, -under);
        }
        let mut exact = [0i128; 4];
        for k in 0..3 {
            exact[k] = i128::from(p.1[k]) * under + above * i128::from(way[k]);
        }
        exact[3] = under;
        let share = exact
            .iter()
            .fold(0u128, |d, v| common(v.unsigned_abs(), d))
            .max(1) as i128;
        let ends = (self.at[p.0 as usize], self.at[q.0 as usize]);
        let t = above as f64 / under as f64;
        self.put(
            exact.map(|v| v / share),
            || mix(ends.0, ends.1, t),
            Whose::Cut,
        )
    }

    /// Which way three points turn, seen along the axis that is not in `axes`: 1 against the clock.
    fn turn(&self, axes: [usize; 2], a: u32, b: u32, c: u32) -> i32 {
        let [x, y] = axes;
        let (pa, pb, pc) = (
            self.grid[a as usize],
            self.grid[b as usize],
            self.grid[c as usize],
        );
        let (bx, by) = (pb[x] - pa[x], pb[y] - pa[y]);
        let (cx, cy) = (pc[x] - pa[x], pc[y] - pa[y]);
        let (one, two) = (bx * cy, by * cx);
        let turn = one - two;
        let off = OFF * (bx.abs() + by.abs() + cx.abs() + cy.abs() + 1.0)
            + (one.abs() + two.abs()) * 1e-15;
        if turn.abs() > off {
            return if turn > 0.0 { 1 } else { -1 };
        }
        let (a, b, c) = (
            self.exact[a as usize],
            self.exact[b as usize],
            self.exact[c as usize],
        );
        if a[3] == 1 && b[3] == 1 && c[3] == 1 {
            return sign((b[x] - a[x]) * (c[y] - a[y]) - (b[y] - a[y]) * (c[x] - a[x]));
        }
        let minor = |i: usize, j: usize| wide(b[i], c[j]).plus(wide(-b[j], c[i]));
        (minor(y, 3).times(a[x]))
            .plus(minor(x, 3).times(-a[y]))
            .plus(minor(x, y).times(a[3]))
            .sign()
    }

    /// Whether `b` lies before (-1), beside (0) or after (1) `a` along an axis.
    fn along(&self, axis: usize, a: u32, b: u32) -> i32 {
        let far = self.grid[b as usize][axis] - self.grid[a as usize][axis];
        if far.abs() > OFF {
            return if far > 0.0 { 1 } else { -1 };
        }
        let (a, b) = (self.exact[a as usize], self.exact[b as usize]);
        wide(b[axis], a[3]).plus(wide(-a[axis], b[3])).sign()
    }

    /// Which side of a triangle's plane a point lies: 1 on the side it looks to.
    fn side(&self, of: &Tri, p: u32) -> i32 {
        let at = self.grid[p as usize];
        let n = of.normal.map(|v| v as f64);
        let far = dot(n, at) - of.level as f64;
        if far.abs() > (n[0].abs() + n[1].abs() + n[2].abs()) * 2.0 * OFF {
            return if far > 0.0 { 1 } else { -1 };
        }
        let p = self.exact[p as usize];
        (0..3)
            .fold(wide(-of.level, p[3]), |sum, k| {
                sum.plus(wide(p[k], i128::from(of.normal[k])))
            })
            .sign()
    }
}

// The two meshes as triangles.

/// A triangle as its mesh holds it.
struct Raw {
    side: usize,
    face: FaceId,
    corners: [Corner; 3],
    at: [V3; 3],
}

/// A triangle on the grid.
struct Tri {
    side: usize,
    face: FaceId,
    corners: [Corner; 3],
    ids: [u32; 3],
    on: [I3; 3],
    /// All 0 for one with no area.
    normal: I3,
    /// How far along the normal its plane lies.
    level: i128,
    /// The two axes it is drawn on where a plane is asked for, in the order that has it turn against the clock.
    axes: [usize; 2],
}

/// The triangles the game draws a face as; for a face whose fan folds over, triangles that cover it.
fn triangles(mesh: &EditMesh, side: usize, out: &mut Vec<Raw>) -> Result<()> {
    for (&id, face) in &mesh.faces {
        let len = face.corners.len();
        let mut parts: Vec<Vec<Corner>> = Vec::new();
        if len > 3 {
            let near = positions(mesh, face, None);
            let at: Vec<V3> = near.iter().map(|p| p.map(f64::from)).collect();
            let n = area_normal(&near);
            let start = (0..len).find(|&s| dot(n, n) > 0.0 && topo::fans_from(&at, n, s));
            if let Some(start) = start {
                let mut corners = face.corners.clone();
                corners.rotate_left(start);
                parts.push(corners);
            } else {
                let mut alone = EditMesh::new(Kind::Item);
                for corner in &face.corners {
                    let point = mesh.point(corner.point)?.clone();
                    alone.points.insert(corner.point, point);
                }
                let first = alone.add_face(face.clone())?;
                for part in topo::settled(&mut alone, first)? {
                    parts.push(alone.face(part)?.corners.clone());
                }
            }
        } else {
            parts.push(face.corners.clone());
        }
        for part in parts {
            for k in 1..part.len().saturating_sub(1) {
                let corners = [part[0].clone(), part[k].clone(), part[k + 1].clone()];
                let mut at = [[0.0; 3]; 3];
                for (to, corner) in at.iter_mut().zip(&corners) {
                    *to = mesh.point(corner.point)?.at.map(f64::from);
                }
                out.push(Raw {
                    side,
                    face: id,
                    corners,
                    at,
                });
            }
        }
    }
    Ok(())
}

// Which triangles may meet.

type Box6 = (V3, V3);

fn box_of(at: &[V3; 3], more: f64) -> Box6 {
    let (low, high) = bounds(at.iter().copied());
    (low.map(|v| v - more), high.map(|v| v + more))
}

fn touch(a: &Box6, b: &Box6) -> bool {
    (0..3).all(|k| a.0[k] <= b.1[k] && b.0[k] <= a.1[k])
}

/// Boxes in a tree of boxes, halved along the longest side.
struct Tree {
    order: Vec<u32>,
    /// A box, the part of `order` in it, and its two halves.
    nodes: Vec<(Box6, [usize; 2], [usize; 2])>,
}

impl Tree {
    fn new(boxes: &[Box6]) -> Self {
        let mut order: Vec<u32> = (0..boxes.len() as u32).collect();
        let mut nodes = Vec::new();
        let around = |part: &[u32]| {
            part.iter().fold(
                ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
                |sum: Box6, &i| {
                    let b = &boxes[i as usize];
                    (
                        [0, 1, 2].map(|k| sum.0[k].min(b.0[k])),
                        [0, 1, 2].map(|k| sum.1[k].max(b.1[k])),
                    )
                },
            )
        };
        nodes.push((around(&order), [0, order.len()], [NONE; 2]));
        let mut left = vec![0];
        while let Some(at) = left.pop() {
            let (whole, [from, to], _) = nodes[at];
            if to - from <= 4 {
                continue;
            }
            let long = sub(whole.1, whole.0);
            let axis = (0..3).fold(0, |a, k| if long[k] > long[a] { k } else { a });
            let middle = |i: u32| {
                let b = &boxes[i as usize];
                b.0[axis] + b.1[axis]
            };
            order[from..to]
                .sort_unstable_by(|&a, &b| middle(a).total_cmp(&middle(b)).then(a.cmp(&b)));
            let half = usize::midpoint(from, to);
            let first = nodes.len();
            nodes.push((around(&order[from..half]), [from, half], [NONE; 2]));
            nodes.push((around(&order[half..to]), [half, to], [NONE; 2]));
            nodes[at].2 = [first, first + 1];
            left.extend([first, first + 1]);
        }
        Self { order, nodes }
    }

    fn meeting(&self, boxes: &[Box6], one: &Box6, out: &mut Vec<u32>) {
        out.clear();
        let mut left = vec![0];
        while let Some(at) = left.pop() {
            let (around, [from, to], halves) = &self.nodes[at];
            if !touch(around, one) {
                continue;
            }
            if halves[0] == NONE {
                out.extend(
                    (self.order[*from..*to].iter()).filter(|&&i| touch(&boxes[i as usize], one)),
                );
            } else {
                left.extend(halves);
            }
        }
        out.sort_unstable();
    }
}

/// Every pair of a triangle of this mesh and one of the other whose boxes meet, in their order.
fn pairs(at: &[[V3; 3]], first: usize, more: f64) -> Result<Vec<(u32, u32)>> {
    let boxes: Vec<Box6> = at.iter().map(|t| box_of(t, more)).collect();
    let (ours, theirs) = boxes.split_at(first);
    let tree = Tree::new(theirs);
    let (mut out, mut near) = (Vec::new(), Vec::new());
    for (i, one) in ours.iter().enumerate() {
        tree.meeting(theirs, one, &mut near);
        if out.len() + near.len() > MOST_PAIRS {
            return Err(refuse(format!(
                "Too much of the two meshes lies in the same place: more than {MOST_PAIRS} pairs of triangles may \
                 meet. Use meshes of fewer faces. Nothing was made"
            )));
        }
        out.extend(near.iter().map(|&j| (i as u32, first as u32 + j)));
    }
    Ok(out)
}

// The grid.

/// The three axes the grid runs along. Faces of the two meshes that all but lie in one plane were meant to be flush;
/// with an axis standing on them that plane is one number, and [`flush`] makes it the same number for both.
fn axes(raw: &[Raw], near: &[(u32, u32)], tolerance: f64) -> [V3; 3] {
    const PLAIN: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let looks: Vec<(V3, f64)> = (raw.iter())
        .map(|t| {
            let n = cross(sub(t.at[1], t.at[0]), sub(t.at[2], t.at[0]));
            let long = length(n);
            if long > 0.0 {
                (n.map(|v| v / long), long)
            } else {
                ([0.0; 3], 0.0)
            }
        })
        .collect();
    let plain = |n: V3| {
        // A plane within rounding of standing on an axis stands on it.
        (PLAIN.iter())
            .find(|a| 1.0 - dot(**a, n).abs() < 1e-13)
            .copied()
            .unwrap_or(n)
    };
    let mut best: Option<(V3, f64)> = None;
    let mut flat: Vec<(V3, f64)> = Vec::new();
    for &(i, j) in near {
        let ((n, a), (m, b)) = (looks[i as usize], looks[j as usize]);
        if !(a > 0.0 && b > 0.0) || dot(n, m).abs() < 0.999_999 {
            continue;
        }
        let base = raw[i as usize].at[0];
        let back = raw[j as usize].at[0];
        let far = (raw[j as usize].at.iter()).any(|p| dot(sub(*p, base), n).abs() > tolerance)
            && (raw[i as usize].at.iter()).any(|p| dot(sub(*p, back), m).abs() > tolerance);
        if far {
            continue;
        }
        let weight = a.min(b);
        let n = if a >= b { n } else { m };
        flat.push((n, weight));
        if best.is_none_or(|b| weight > b.1) {
            best = Some((n, weight));
        }
    }
    let Some((z, _)) = best else { return PLAIN };
    let z = plain(z);
    let mut second: Option<(V3, f64)> = None;
    for (n, weight) in flat {
        if dot(n, z).abs() < 1e-5 && second.is_none_or(|b| weight > b.1) {
            second = Some((n, weight));
        }
    }
    let square = |v: V3| {
        let v = sub(v, z.map(|c| c * dot(v, z)));
        let long = length(v);
        v.map(|c| c / long)
    };
    let x = match second {
        Some((n, _)) => plain(square(plain(n))),
        None => {
            let least = (0..3).fold(0, |a, k| if z[k].abs() < z[a].abs() { k } else { a });
            plain(square(PLAIN[least]))
        }
    };
    if PLAIN.contains(&z) && PLAIN.contains(&x) {
        return PLAIN;
    }
    [x, cross(z, x), z]
}

/// Values along one axis that differ by no more than `tolerance` are made one: the lowest of them.
fn flush(values: &mut [f64], tolerance: f64) {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_unstable_by(|&a, &b| values[a].total_cmp(&values[b]).then(a.cmp(&b)));
    let mut low = f64::NEG_INFINITY;
    for i in order {
        if values[i] - low > tolerance {
            low = values[i];
        }
        values[i] = low;
    }
}

/// Where every corner lies on the grid.
fn laid(raw: &[Raw], axes: [V3; 3], tolerance: f64) -> Vec<[I3; 3]> {
    let mut turned: [Vec<f64>; 3] = [0, 1, 2].map(|k| {
        (raw.iter())
            .flat_map(|t| t.at.iter().map(move |p| dot(*p, axes[k])))
            .collect()
    });
    let mut half = 0f64;
    let mut middle = [0f64; 3];
    for (k, values) in turned.iter_mut().enumerate() {
        flush(values, tolerance);
        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
        let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        middle[k] = (low + high) / 2.0;
        half = half.max((high - low) / 2.0);
    }
    let step = half / GRID;
    (0..raw.len())
        .map(|t| {
            [0, 1, 2].map(|c| {
                [0, 1, 2].map(|k| ((turned[k][t * 3 + c] - middle[k]) / step).round() as i64)
            })
        })
        .collect()
}

/// The triangles as the grid has them, and their corners as places.
fn on_grid(raw: &[Raw], laid: &[[I3; 3]]) -> (Vec<Tri>, Places) {
    let mut places = Places {
        exact: Vec::new(),
        grid: Vec::new(),
        at: Vec::new(),
        from: Vec::new(),
        known: HashMap::new(),
    };
    let mut out = Vec::with_capacity(raw.len());
    for (tri, &on) in raw.iter().zip(laid) {
        let from = if tri.side == 0 {
            Whose::This
        } else {
            Whose::Other
        };
        let mut ids = [0u32; 3];
        for c in 0..3 {
            let exact = [on[c][0].into(), on[c][1].into(), on[c][2].into(), 1];
            ids[c] = places.put(exact, || tri.at[c], from);
        }
        let normal = cross_i(sub_i(on[1], on[0]), sub_i(on[2], on[0]));
        let k = (0..3).fold(0, |a, k| {
            if normal[k].abs() > normal[a].abs() {
                k
            } else {
                a
            }
        });
        let (x, y) = ((k + 1) % 3, (k + 2) % 3);
        out.push(Tri {
            side: tri.side,
            face: tri.face,
            corners: tri.corners.clone(),
            ids,
            on,
            normal,
            level: dot_i(normal, on[0]),
            axes: if normal[k] < 0 { [y, x] } else { [x, y] },
        });
    }
    (out, places)
}

/// How two triangles that share a plane, or all but do, lie: how far apart their planes are (0 for one plane) and
/// whether they look the same way. `None` for two that cross or lie farther apart than `reach`.
fn flush_pair(a: &Tri, b: &Tri, reach: f64) -> Option<(bool, bool)> {
    if a.normal == [0; 3] || b.normal == [0; 3] {
        return None;
    }
    let far = |t: &Tri, other: &Tri| {
        (other.on.iter())
            .map(|p| (dot_i(t.normal, *p) - t.level).unsigned_abs())
            .max()
            .unwrap_or(0)
    };
    let same_way = dot_i(a.normal, b.normal) > 0;
    let (one, two) = (far(a, b), far(b, a));
    if one == 0 {
        return Some((true, same_way));
    }
    let long = |t: &Tri| length(t.normal.map(|v| v as f64));
    let (la, lb) = (long(a), long(b));
    let near = one as f64 <= reach * la || two as f64 <= reach * lb;
    let level = (dot_i(a.normal, b.normal) as f64).abs() > 0.999 * la * lb;
    (near && level).then_some((false, same_way))
}

/// Faces that were meant to be flush and that no axis of the grid stands on lie a rounding apart, here above and
/// there below each other. Cut as they are they would leave a sheet with no thickness between them. So where two
/// such faces meet, those of the other mesh are moved, for the questions of the cut alone, by a hair more than the
/// rounding: through this mesh's face where the other's is to reach through it (a cutter, or the neighbour in a
/// union), and behind it where this mesh's face is the one that stays. Answers how far each corner of the other mesh
/// moves, by where it lies, and the pairs.
fn nudges(
    tris: &[Tri],
    near: &[(u32, u32)],
    how: How,
    reach: f64,
) -> (BTreeMap<I3, I3>, Vec<(u32, u32)>) {
    let mut almost = Vec::new();
    // For each corner the planes it is to move along or out of, and by how much, those to move out of first.
    let mut asked: BTreeMap<I3, [Vec<(V3, f64)>; 2]> = BTreeMap::new();
    for &(i, j) in near {
        let (a, b) = (&tris[i as usize], &tris[j as usize]);
        let Some((exact, same_way)) = flush_pair(a, b, reach) else {
            continue;
        };
        let out = match how {
            How::Union => !same_way,
            How::Difference | How::Intersect => same_way,
        };
        let by = match (exact, out) {
            (true, _) => 0.0,
            (false, true) => 1.5 * reach,
            (false, false) => -1.5 * reach,
        };
        if !exact {
            almost.push((i, j));
        }
        let n = b.normal.map(|v| v as f64);
        let long = length(n);
        let n = n.map(|v| v / long);
        for p in b.on {
            let planes = &mut asked.entry(p).or_default()[usize::from(exact)];
            if planes.iter().all(|(m, _)| dot(*m, n) < 0.999_999) {
                planes.push((n, by));
            }
        }
    }
    if almost.is_empty() {
        return (BTreeMap::new(), almost);
    }
    let mut out = BTreeMap::new();
    for (p, planes) in asked {
        let mut way = [0.0; 3];
        let mut taken: Vec<V3> = Vec::new();
        for (n, by) in planes.into_iter().flatten() {
            // What of this plane's direction the planes before it leave free.
            let free = taken
                .iter()
                .fold(n, |v, t| sub(v, t.map(|c| c * dot(v, *t))));
            let long = length(free);
            if long < 0.1 {
                continue;
            }
            let free = free.map(|v| v / long);
            let more = (by - dot(way, n)) / dot(free, n);
            (0..3).for_each(|k| way[k] += free[k] * more);
            taken.push(free);
        }
        let way = way.map(|v| v.round() as i64);
        if way != [0; 3] {
            out.insert(p, way);
        }
    }
    (out, almost)
}

// Where two triangles meet.

/// What meets a triangle.
#[derive(Default)]
struct Met {
    points: Vec<u32>,
    /// The lines it is to be cut along.
    lines: Vec<(u32, u32)>,
    /// The triangles of the other mesh in its plane that share some of it, each with its part of `lines`.
    flat: Vec<(u32, [usize; 2])>,
}

/// Which way three whole points turn on two axes.
fn turn_2(axes: [usize; 2], a: I3, b: I3, c: I3) -> i32 {
    let ([x, y], u, v) = (axes, sub_i(b, a), sub_i(c, a));
    sign(i128::from(u[x]) * i128::from(v[y]) - i128::from(u[y]) * i128::from(v[x]))
}

/// Whether a point of the triangle's plane lies in it or on its border.
fn holds(t: &Tri, p: I3) -> bool {
    (0..3).all(|k| turn_2(t.axes, t.on[k], t.on[(k + 1) % 3], p) >= 0)
}

/// Where the corners and edges of `one` touch `other`, which lies in another plane. `sides` are the sides of
/// `other`'s plane the corners of `one` lie on.
fn stabs(places: &mut Places, one: &Tri, sides: [i32; 3], other: &Tri, out: &mut Vec<u32>) {
    for k in 0..3 {
        let next = (k + 1) % 3;
        if sides[k] == 0 && holds(other, one.on[k]) {
            out.push(one.ids[k]);
        }
        if sides[k] * sides[next] < 0 {
            let (p, q) = (one.on[k], one.on[next]);
            let around = [0, 1, 2].map(|i| turn_3(p, q, other.on[i], other.on[(i + 1) % 3]));
            if around.iter().all(|s| *s >= 0) || around.iter().all(|s| *s <= 0) {
                out.push(places.through(
                    (one.ids[k], p),
                    (one.ids[next], q),
                    other.normal,
                    other.on[0],
                ));
            }
        }
    }
}

/// The part of an edge of `one` that lies in `other`, in the same plane: its two ends, one point, or nothing.
fn clipped(places: &mut Places, one: &Tri, k: usize, other: &Tri) -> Vec<u32> {
    let next = (k + 1) % 3;
    let (p, q) = (one.on[k], one.on[next]);
    let mut out = Vec::new();
    for (id, at) in [(one.ids[k], p), (one.ids[next], q)] {
        if holds(other, at) {
            out.push(id);
        }
    }
    let axes = other.axes;
    // The axis both are seen along.
    let away = 3 - axes[0] - axes[1];
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (r, s) = (other.on[i], other.on[j]);
        let (rs, ss) = (turn_2(axes, p, q, r), turn_2(axes, p, q, s));
        if rs == 0 && dot_i(sub_i(r, p), sub_i(r, q)) <= 0 {
            out.push(other.ids[i]);
        }
        if rs * ss < 0 && turn_2(axes, r, s, p) * turn_2(axes, r, s, q) < 0 {
            let mut along = [0i64; 3];
            along[away] = 1;
            let wall = cross_i(sub_i(s, r), along);
            out.push(places.through((one.ids[k], p), (one.ids[next], q), wall, r));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Where a triangle of this mesh and one of the other meet, written down for both.
fn meet(places: &mut Places, tris: &[Tri], met: &mut [Option<Met>], (i, j): (u32, u32)) {
    let (a, b) = (&tris[i as usize], &tris[j as usize]);
    if a.normal == [0; 3] || b.normal == [0; 3] {
        return;
    }
    let side = |p: I3, t: &Tri| sign(dot_i(t.normal, p) - t.level);
    let sides_b = b.on.map(|p| side(p, a));
    let clear = |s: [i32; 3]| s == [1; 3] || s == [-1; 3];
    if clear(sides_b) {
        return;
    }
    if sides_b != [0; 3] {
        let sides_a = a.on.map(|p| side(p, b));
        if clear(sides_a) {
            return;
        }
        let mut points = Vec::new();
        stabs(places, a, sides_a, b, &mut points);
        stabs(places, b, sides_b, a, &mut points);
        points.sort_unstable();
        points.dedup();
        for t in [i, j] {
            if points.is_empty() {
                break;
            }
            let met = met[t as usize].get_or_insert_default();
            met.points.extend(&points);
            if let [p, q] = points[..] {
                met.lines.push((p, q));
            }
        }
    } else {
        let mut lines: [Vec<(u32, u32)>; 2] = [Vec::new(), Vec::new()];
        let mut points = Vec::new();
        for (into, one, other) in [(0, b, a), (1, a, b)] {
            for k in 0..3 {
                let part = clipped(places, one, k, other);
                if let [p, q] = part[..] {
                    lines[into].push((p, q));
                }
                points.extend(part);
            }
        }
        if points.is_empty() {
            return;
        }
        points.sort_unstable();
        points.dedup();
        for (t, other, lines) in [(i, j, &lines[0]), (j, i, &lines[1])] {
            let met = met[t as usize].get_or_insert_default();
            met.points.extend(&points);
            let from = met.lines.len();
            met.lines.extend(lines);
            met.flat.push((other, [from, met.lines.len()]));
        }
    }
}

// One triangle cut along its lines.

/// Why a triangle could not be cut.
enum Stuck {
    /// Two of the lines cross away from their ends.
    Crossed,
    Lost,
}

/// A triangle in pieces: points put in one by one, then the lines forced to be edges.
struct Net<'a> {
    places: &'a Places,
    axes: [usize; 2],
    ids: Vec<u32>,
    /// Three points each, against the clock.
    tris: Vec<[usize; 3]>,
    /// The triangle across from each corner.
    next: Vec<[usize; 3]>,
    /// Whether the edge across from each corner is one of the lines.
    fixed: Vec<[bool; 3]>,
    /// A triangle at each point.
    at: Vec<usize>,
    last: usize,
}

impl<'a> Net<'a> {
    fn new(places: &'a Places, tri: &Tri) -> Self {
        Self {
            places,
            axes: tri.axes,
            ids: tri.ids.to_vec(),
            tris: vec![[0, 1, 2]],
            next: vec![[NONE; 3]],
            fixed: vec![[false; 3]],
            at: vec![0; 3],
            last: 0,
        }
    }

    fn turn(&self, a: usize, b: usize, c: usize) -> i32 {
        (self.places).turn(self.axes, self.ids[a], self.ids[b], self.ids[c])
    }

    fn set(&mut self, t: usize, tri: [usize; 3], next: [usize; 3], fixed: [bool; 3]) {
        if t == self.tris.len() {
            self.tris.push(tri);
            self.next.push(next);
            self.fixed.push(fixed);
        } else {
            self.tris[t] = tri;
            self.next[t] = next;
            self.fixed[t] = fixed;
        }
        for v in tri {
            self.at[v] = t;
        }
    }

    /// The triangle `t` now has `new` where it had `old` beside it.
    fn beside(&mut self, t: usize, old: usize, new: usize) {
        if t != NONE {
            for n in &mut self.next[t] {
                if *n == old {
                    *n = new;
                }
            }
        }
    }

    /// The triangle a point lies in or on the border of, and which side of each of its edges.
    fn find(&self, p: usize) -> Option<(usize, [i32; 3])> {
        let sides = |t: usize| {
            let v = self.tris[t];
            [0, 1, 2].map(|i| self.turn(v[(i + 1) % 3], v[(i + 2) % 3], p))
        };
        let mut t = self.last;
        for step in 0..self.tris.len() * 2 + 8 {
            let s = sides(t);
            // Which edge is tried first changes from step to step, so the walk does not go round in a ring.
            let out = (0..3).map(|i| (i + step) % 3).find(|&i| s[i] < 0);
            match out {
                None => return Some((t, s)),
                Some(i) if self.next[t][i] != NONE => t = self.next[t][i],
                Some(_) => break,
            }
        }
        (0..self.tris.len())
            .map(|t| (t, sides(t)))
            .find(|(_, s)| s.iter().all(|v| *v >= 0))
    }

    fn put(&mut self, id: u32) -> std::result::Result<(), Stuck> {
        let p = self.ids.len();
        self.ids.push(id);
        self.at.push(0);
        let (t, sides) = self.find(p).ok_or(Stuck::Lost)?;
        let fresh = self.tris.len();
        let v = self.tris[t];
        let n = self.next[t];
        let free = [false; 3];
        let mut look;
        if let Some(z) = (0..3).find(|&i| sides[i] == 0) {
            let [a, b, c] = [0, 1, 2].map(|i| v[(z + i) % 3]);
            let [u, nb, nc] = [0, 1, 2].map(|i| n[(z + i) % 3]);
            if sides.iter().filter(|s| **s == 0).count() > 1 {
                return Err(Stuck::Lost);
            }
            let t1 = fresh;
            let u1 = if u == NONE { NONE } else { fresh + 1 };
            self.set(t, [a, b, p], [u, t1, nc], free);
            self.set(t1, [a, p, c], [u1, nb, t], free);
            self.beside(nb, t, t1);
            look = vec![(t, 2), (t1, 1)];
            if u != NONE {
                let j = (self.next[u].iter())
                    .position(|x| *x == t)
                    .ok_or(Stuck::Lost)?;
                let d = self.tris[u][j];
                let (mc, mb) = (self.next[u][(j + 1) % 3], self.next[u][(j + 2) % 3]);
                self.set(u, [d, p, b], [t, mc, u1], free);
                self.set(u1, [d, c, p], [t1, u, mb], free);
                self.beside(mb, u, u1);
                look.extend([(u, 1), (u1, 2)]);
            }
        } else {
            let [a, b, c] = v;
            let (t1, t2) = (fresh, fresh + 1);
            self.set(t, [a, b, p], [t1, t2, n[2]], free);
            self.set(t1, [b, c, p], [t2, t, n[0]], free);
            self.set(t2, [c, a, p], [t, t1, n[1]], free);
            self.beside(n[0], t, t1);
            self.beside(n[1], t, t2);
            look = vec![(t, 2), (t1, 2), (t2, 2)];
        }
        self.last = t;
        self.settle(look);
        Ok(())
    }

    /// The corner of the triangle across from corner `i` of `t`, and its place there.
    fn across(&self, t: usize, i: usize) -> Option<(usize, usize)> {
        let u = self.next[t][i];
        if u == NONE {
            return None;
        }
        // Found by the edge, not by the neighbour's number.
        let b = self.tris[t][(i + 1) % 3];
        let j = (0..3).find(|&j| self.tris[u][(j + 2) % 3] == b && self.next[u][j] == t)?;
        Some((u, j))
    }

    /// Whether the two triangles along an edge can swap it for the other diagonal.
    fn turns(&self, t: usize, i: usize, d: usize) -> bool {
        let v = self.tris[t];
        let (a, b, c) = (v[i], v[(i + 1) % 3], v[(i + 2) % 3]);
        self.turn(a, b, d) > 0 && self.turn(a, d, c) > 0
    }

    fn swap(&mut self, t: usize, i: usize, u: usize, j: usize) {
        let pick = |v: [usize; 3], i: usize| [v[i], v[(i + 1) % 3], v[(i + 2) % 3]];
        let [a, b, c] = pick(self.tris[t], i);
        let [_, m1, m2] = pick(self.next[t], i);
        let [d, _, _] = pick(self.tris[u], j);
        let [_, n1, n2] = pick(self.next[u], j);
        let (f, g) = (self.fixed[t], self.fixed[u]);
        let (f1, f2) = (f[(i + 1) % 3], f[(i + 2) % 3]);
        let (g1, g2) = (g[(j + 1) % 3], g[(j + 2) % 3]);
        self.set(t, [a, b, d], [n1, u, m2], [g1, false, f2]);
        self.set(u, [a, d, c], [n2, m1, t], [g2, f1, false]);
        self.beside(n1, u, t);
        self.beside(m1, t, u);
    }

    /// Edges swapped until the triangles are as round as they get. How round is only a matter of looks, so it is
    /// asked in plain numbers; whether an edge may be swapped at all is asked exactly.
    fn settle(&mut self, mut look: Vec<(usize, usize)>) {
        let mut most = 64 + 32 * (self.tris.len() + look.len());
        while let Some((t, i)) = look.pop() {
            if most == 0 {
                return;
            }
            most -= 1;
            if self.fixed[t][i] {
                continue;
            }
            let Some((u, j)) = self.across(t, i) else {
                continue;
            };
            let d = self.tris[u][j];
            if self.rounder(self.tris[t], d) && self.turns(t, i, d) {
                self.swap(t, i, u, j);
                look.extend([(t, 0), (t, 2), (u, 0), (u, 1)]);
            }
        }
    }

    /// Whether `d` lies inside the circle through a triangle, by more than rounding.
    fn rounder(&self, v: [usize; 3], d: usize) -> bool {
        let [x, y] = self.axes;
        let at = |p: usize| self.places.grid[self.ids[p] as usize];
        let to = at(d);
        let rows = v.map(|p| {
            let p = at(p);
            let (dx, dy) = (p[x] - to[x], p[y] - to[y]);
            (dx, dy, dx * dx + dy * dy)
        });
        let [a, b, c] = rows;
        let terms = [
            a.2 * (b.0 * c.1 - b.1 * c.0),
            b.2 * (c.0 * a.1 - c.1 * a.0),
            c.2 * (a.0 * b.1 - a.1 * b.0),
        ];
        let sum: f64 = terms.iter().sum();
        sum > 1e-9 * terms.iter().map(|t| t.abs()).sum::<f64>()
    }

    /// The triangles around a point, each with the point's place in it.
    fn star(&self, p: usize) -> Vec<(usize, usize)> {
        let first = self.at[p];
        let place = |t: usize| self.tris[t].iter().position(|v| *v == p);
        let mut out = Vec::new();
        for way in [1, 2] {
            let mut t = first;
            while let Some(i) = place(t) {
                if !(way == 2 && t == first) {
                    out.push((t, i));
                }
                t = self.next[t][(i + way) % 3];
                if t == first {
                    return out;
                }
                if t == NONE || out.len() > self.tris.len() {
                    break;
                }
            }
        }
        out
    }

    /// The triangle that walks the edge from `a` to `b`, and the corner across from it.
    fn edge(&self, a: usize, b: usize) -> Option<(usize, usize)> {
        (self.star(a).into_iter())
            .find(|&(t, i)| self.tris[t][(i + 1) % 3] == b)
            .map(|(t, i)| (t, (i + 2) % 3))
    }

    fn fix(&mut self, a: usize, b: usize) {
        for (a, b) in [(a, b), (b, a)] {
            if let Some((t, i)) = self.edge(a, b) {
                self.fixed[t][i] = true;
            }
        }
    }

    /// Whether `b` lies on the side of `from` that `to` does, all three on one line.
    fn ahead(&self, from: usize, b: usize, to: usize) -> bool {
        let (from, b, to) = (self.ids[from], self.ids[b], self.ids[to]);
        self.axes.iter().any(|&axis| {
            let way = self.places.along(axis, from, to);
            way != 0 && way == self.places.along(axis, from, b)
        })
    }

    /// The line from `from` to `to` made of edges, cut where it runs through a point: those edges.
    fn line(&mut self, from: usize, to: usize) -> std::result::Result<Vec<(u32, u32)>, Stuck> {
        let mut out = Vec::new();
        let mut now = from;
        while now != to {
            if out.len() > self.ids.len() {
                return Err(Stuck::Lost);
            }
            let end = self.reach(now, to)?;
            self.fix(now, end);
            out.push((self.ids[now], self.ids[end]));
            now = end;
        }
        Ok(out)
    }

    /// An edge made from `from` towards `to`, as far as the first point the line runs through: that point.
    fn reach(&mut self, from: usize, to: usize) -> std::result::Result<usize, Stuck> {
        let mut start = None;
        for (t, i) in self.star(from) {
            let (b, c) = (self.tris[t][(i + 1) % 3], self.tris[t][(i + 2) % 3]);
            if b == to || c == to {
                return Ok(to);
            }
            let (sb, sc) = (self.turn(from, to, b), self.turn(from, to, c));
            if sb == 0 && self.ahead(from, b, to) {
                return Ok(b);
            }
            if sc == 0 && self.ahead(from, c, to) {
                return Ok(c);
            }
            if sb < 0 && sc > 0 {
                start = Some((t, i));
            }
        }
        let (mut t, mut i) = start.ok_or(Stuck::Lost)?;
        // The edges the line crosses, from one end to the other.
        let mut crossed = std::collections::VecDeque::new();
        let end = loop {
            if self.fixed[t][i] {
                return Err(Stuck::Crossed);
            }
            crossed.push_back((self.tris[t][(i + 1) % 3], self.tris[t][(i + 2) % 3]));
            let (u, j) = self.across(t, i).ok_or(Stuck::Lost)?;
            let d = self.tris[u][j];
            let side = self.turn(from, to, d);
            if d == to || side == 0 {
                break d;
            }
            if crossed.len() > self.tris.len() * 3 {
                return Err(Stuck::Lost);
            }
            // The next edge crossed leaves from the corner across, to the point on the other side of the line.
            t = u;
            // In `u` the corners are d, c, b: b lies right of the line (-), c left of it (+).
            i = if side < 0 { (j + 2) % 3 } else { (j + 1) % 3 };
        };
        let mut most = 64 + 16 * crossed.len() * (crossed.len() + 4);
        let mut fresh = Vec::new();
        while let Some((p, q)) = crossed.pop_front() {
            most = most.checked_sub(1).ok_or(Stuck::Lost)?;
            let (t, i) = self.edge(p, q).ok_or(Stuck::Lost)?;
            let (u, j) = self.across(t, i).ok_or(Stuck::Lost)?;
            let (a, d) = (self.tris[t][i], self.tris[u][j]);
            if !self.turns(t, i, d) {
                crossed.push_back((p, q));
                continue;
            }
            self.swap(t, i, u, j);
            let ends = [from, end];
            if !ends.contains(&a)
                && !ends.contains(&d)
                && self.turn(from, end, a) * self.turn(from, end, d) < 0
            {
                crossed.push_back((a, d));
            } else {
                fresh.push((a, d));
            }
        }
        self.fix(from, end);
        for (a, d) in fresh {
            if let Some(found) = self.edge(a, d).or_else(|| self.edge(d, a)) {
                self.settle(vec![found]);
            }
        }
        Ok(end)
    }
}

/// A piece of a triangle. How it lies on the other mesh: not on it, on a face that looks the same way, or on one
/// that looks the other way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lies {
    Off,
    Along,
    Facing,
}

struct Piece {
    ids: [u32; 3],
    /// The triangle it is of.
    of: u32,
    lies: Lies,
}

/// The triangle `t` cut into pieces, and every edge of the cut line in it.
fn pieces(
    places: &Places,
    tris: &[Tri],
    t: usize,
    met: &Met,
    on_edges: &BTreeMap<(u32, u32), Vec<u32>>,
    line_edges: &mut HashSet<(u32, u32)>,
    out: &mut Vec<Piece>,
) -> std::result::Result<(), Stuck> {
    let tri = &tris[t];
    let mut points = met.points.clone();
    for k in 0..3 {
        if let Some(more) = on_edges.get(&pair(tri.ids[k], tri.ids[(k + 1) % 3])) {
            points.extend(more);
        }
    }
    points.sort_unstable();
    points.dedup();
    points.retain(|p| !tri.ids.contains(p));
    in_rows(places, tri.axes, &mut points);
    let mut net = Net::new(places, tri);
    for p in points {
        net.put(p)?;
    }
    let place: HashMap<u32, usize> = net.ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut lines = Vec::with_capacity(met.lines.len());
    for (a, b) in &met.lines {
        let (Some(&a), Some(&b)) = (place.get(a), place.get(b)) else {
            return Err(Stuck::Lost);
        };
        lines.push(net.line(a, b)?);
    }
    line_edges.extend(lines.iter().flatten().map(|&(a, b)| pair(a, b)));

    let mut lies = vec![Lies::Off; net.tris.len()];
    if !met.flat.is_empty() {
        let ids = |s: usize| net.tris[s].map(|v| net.ids[v]);
        let mut walks: HashMap<(u32, u32), usize> = HashMap::new();
        for s in 0..net.tris.len() {
            let v = ids(s);
            for k in 0..3 {
                walks.insert((v[k], v[(k + 1) % 3]), s);
            }
        }
        for &(other, [from, to]) in &met.flat {
            let flat = &tris[other as usize];
            let along = dot_i(tri.normal, flat.normal) > 0;
            let way = if along { 1 } else { -1 };
            let within = |s: usize| {
                ids(s).iter().all(|&p| {
                    (0..3).all(|k| {
                        way * places.turn(tri.axes, flat.ids[k], flat.ids[(k + 1) % 3], p) >= 0
                    })
                })
            };
            let mut left: Vec<usize> = (lines[from..to].iter().flatten())
                .flat_map(|&(a, b)| [walks.get(&(a, b)), walks.get(&(b, a))])
                .flatten()
                .copied()
                .collect();
            // One that covers the whole triangle may leave no line in it.
            left.push(0);
            let said = if along { Lies::Along } else { Lies::Facing };
            while let Some(s) = left.pop() {
                if lies[s] == Lies::Off && within(s) {
                    lies[s] = said;
                    left.extend(net.next[s].iter().filter(|n| **n != NONE));
                }
            }
        }
    }
    for (s, lies) in lies.into_iter().enumerate() {
        out.push(Piece {
            ids: net.tris[s].map(|v| net.ids[v]),
            of: t as u32,
            lies,
        });
    }
    Ok(())
}

/// The points in rows of squares, one row to the right and the next to the left: each is near the one before.
fn in_rows(places: &Places, axes: [usize; 2], points: &mut [u32]) {
    let at = |p: &u32| axes.map(|k| places.grid[*p as usize][k]);
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in points.iter() {
        let p = at(p);
        for k in 0..2 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    let rows = (points.len() as f64).sqrt() / 2.0;
    points.sort_by_cached_key(|p| {
        let at = at(p);
        let [x, y] = [0, 1].map(|k| ((at[k] - low[k]) / (high[k] - low[k]).max(1.0) * rows) as i64);
        (y, if y % 2 == 0 { x } else { -x }, *p)
    });
}

fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

// Which pieces stay.

/// Sets that are joined two by two.
struct Groups(Vec<usize>);

impl Groups {
    fn new(len: usize) -> Self {
        Self((0..len).collect())
    }

    fn of(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    /// The lower number stays the group's.
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// How many times the triangles wind around a point: 1 inside a closed mesh, 0 outside.
fn winding(tris: &[Tri], p: V3) -> f64 {
    let mut sum = 0.0;
    for t in tris {
        let [a, b, c] = t.on.map(|q| sub(q.map(|v| v as f64), p));
        let (la, lb, lc) = (length(a), length(b), length(c));
        let under = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
        sum += dot(a, cross(b, c)).atan2(under);
    }
    sum / (2.0 * std::f64::consts::PI)
}

/// For every piece that does not lie on the other mesh, whether it is inside it.
fn insides(
    places: &Places,
    tris: &[Tri],
    first: usize,
    pieces: &[Piece],
    line_edges: &HashSet<(u32, u32)>,
) -> Result<Vec<bool>> {
    let side = |p: usize| tris[pieces[p].of as usize].side;
    let mut edges: Vec<((u32, u32), usize, usize)> = Vec::with_capacity(pieces.len() * 3);
    for (p, piece) in pieces.iter().enumerate() {
        for k in 0..3 {
            edges.push((pair(piece.ids[k], piece.ids[(k + 1) % 3]), p, k));
        }
    }
    edges.sort_unstable();
    let mut groups = Groups::new(pieces.len());
    // What the cut line says of a group: how often inside, how often outside.
    let mut said: Vec<(usize, bool)> = Vec::new();
    for along in edges.chunk_by(|a, b| a.0 == b.0) {
        if !line_edges.contains(&along[0].0) {
            for two in along.windows(2) {
                let (a, b) = (two[0].1, two[1].1);
                if side(a) == side(b) {
                    groups.join(a, b);
                }
            }
            continue;
        }
        for other in [0, 1] {
            let mut theirs = along.iter().filter(|e| side(e.1) == other);
            let (Some(x), Some(y), None) = (theirs.next(), theirs.next(), theirs.next()) else {
                continue;
            };
            let far = |e: &((u32, u32), usize, usize)| pieces[e.1].ids[(e.2 + 2) % 3];
            let (px, py) = (
                &tris[pieces[x.1].of as usize],
                &tris[pieces[y.1].of as usize],
            );
            let bend = places.side(px, far(y));
            for ours in along.iter().filter(|e| side(e.1) != other) {
                if pieces[ours.1].lies != Lies::Off {
                    continue;
                }
                let (sx, sy) = (places.side(px, far(ours)), places.side(py, far(ours)));
                let inside = match bend {
                    0 if sx == 0 => continue,
                    0 => sx < 0,
                    // The other mesh bends away here: inside is behind both faces. Else behind either.
                    -1 => sx < 0 && sy < 0,
                    _ => sx < 0 || sy < 0,
                };
                said.push((ours.1, inside));
            }
        }
    }
    let mut votes = vec![[0usize; 2]; pieces.len()];
    for (p, inside) in said {
        votes[groups.of(p)][usize::from(inside)] += 1;
    }
    let mut largest: Vec<(f64, usize)> = vec![(-1.0, 0); pieces.len()];
    for (p, piece) in pieces.iter().enumerate() {
        let [a, b, c] = piece.ids.map(|i| places.grid[i as usize]);
        let area = length(cross(sub(b, a), sub(c, a)));
        let of = groups.of(p);
        if area > largest[of].0 {
            largest[of] = (area, p);
        }
    }
    let halves = tris.split_at(first);
    let around = [halves.0, halves.1].map(|t| {
        bounds(
            t.iter()
                .flat_map(|t| t.on.iter().map(|p| p.map(|v| v as f64))),
        )
    });
    let mut known: Vec<Option<bool>> = vec![None; pieces.len()];
    let mut looked = 0;
    (0..pieces.len())
        .map(|p| {
            if pieces[p].lies != Lies::Off {
                return Ok(false);
            }
            let of = groups.of(p);
            if let Some(inside) = known[of] {
                return Ok(inside);
            }
            let inside = match votes[of] {
                [0, n] if n > 0 => true,
                [n, 0] if n > 0 => false,
                _ => {
                    let at = pieces[largest[of].1].ids.map(|i| places.grid[i as usize]);
                    let middle = [0, 1, 2].map(|k| (at[0][k] + at[1][k] + at[2][k]) / 3.0);
                    let (theirs, around) = if side(p) == 0 {
                        (halves.1, around[1])
                    } else {
                        (halves.0, around[0])
                    };
                    if touch(&(middle, middle), &around) {
                        looked += theirs.len();
                        if looked > MOST_LOOKED {
                            return Err(refuse(
                                "The two meshes have too many separate parts that lie within each other's box to \
                                 tell which are inside. Use meshes of fewer parts. Nothing was made",
                            ));
                        }
                        winding(theirs, middle) > 0.5
                    } else {
                        false
                    }
                }
            };
            known[of] = Some(inside);
            Ok(inside)
        })
        .collect()
}

/// A piece that stays.
#[derive(Clone, Copy)]
struct Kept {
    /// In the order it is wound in the result.
    ids: [u32; 3],
    of: u32,
    /// Turned to look the other way: the walls a cut leaves.
    turned: bool,
    /// It is all of its triangle.
    whole: bool,
}

fn kept(tris: &[Tri], pieces: &[Piece], inside: &[bool], how: How) -> Vec<Kept> {
    let mut out = Vec::new();
    for (piece, &inside) in pieces.iter().zip(inside) {
        let tri = &tris[piece.of as usize];
        let ours = tri.side == 0;
        let stays = match (piece.lies, how) {
            (Lies::Off, How::Union) => !inside,
            (Lies::Off, How::Intersect) => inside,
            (Lies::Off, How::Difference) => inside != ours,
            // Where the two share a face it stays once, as this mesh's.
            (Lies::Along, How::Union | How::Intersect) | (Lies::Facing, How::Difference) => ours,
            _ => false,
        };
        if !stays {
            continue;
        }
        let turned = !ours && how == How::Difference;
        let mut ids = piece.ids;
        let mut sorted = (ids, tri.ids);
        sorted.0.sort_unstable();
        sorted.1.sort_unstable();
        if turned {
            ids.swap(1, 2);
        }
        out.push(Kept {
            ids,
            of: piece.of,
            turned,
            whole: sorted.0 == sorted.1,
        });
    }
    out
}

/// How many edges are not walked as often one way as the other.
fn unmatched(kept: &[Kept]) -> usize {
    let mut edges: Vec<((u32, u32), i32)> = (kept.iter())
        .flat_map(|t| {
            [0, 1, 2].map(|k| {
                let (a, b) = (t.ids[k], t.ids[(k + 1) % 3]);
                (pair(a, b), if a < b { 1 } else { -1 })
            })
        })
        .collect();
    edges.sort_unstable();
    (edges.chunk_by(|a, b| a.0 == b.0))
        .filter(|e| e.iter().map(|x| x.1).sum::<i32>() != 0)
        .count()
}

// Slivers.

/// Takes away the slivers a cut leaves: an edge with next to no length becomes one point, and a triangle with next
/// to no height goes, its middle corner given to the triangle along its longest edge. Every edge stays walked as
/// often one way as the other, so a closed surface stays closed. Points of one mesh are never made one with each
/// other: only what the cut made is changed.
fn clean(places: &Places, tris: &[Tri], at: &[V3], kept: &mut Vec<Kept>, least: f64) {
    let rank = |p: u32| (places.from[p as usize], p);
    // The longest edge of a triangle with next to no height.
    let low = |t: &Kept| {
        let p = t.ids.map(|i| at[i as usize]);
        let long = [0, 1, 2].map(|k| length(sub(p[(k + 1) % 3], p[k])));
        let k = (0..3).fold(0, |a, k| if long[k] > long[a] { k } else { a });
        let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
        let high = length(n) / long[k];
        // One a little higher that the rounding of its corners has turned well away from its source goes too.
        let source = tris[t.of as usize].ids.map(|i| places.at[i as usize]);
        let look = cross(sub(source[1], source[0]), sub(source[2], source[0]));
        let look = if t.turned { look.map(|v| -v) } else { look };
        let leans = || dot(n, look) < 0.7 * length(n) * length(look);
        (high < least || (high < 8.0 * least && leans())).then_some(k)
    };
    for round in 0..MOST_ROUNDS {
        // Two slivers side by side can hand their edge to and fro: after some rounds of that a sliver's short edge
        // is let be a little longer and still go.
        let stubborn = round >= MOST_ROUNDS / 8;
        let mut changed = false;
        let mut now: HashMap<u32, u32> = HashMap::new();
        let find = |now: &HashMap<u32, u32>, mut p: u32| {
            while let Some(&q) = now.get(&p) {
                p = q;
            }
            p
        };
        for t in kept.iter().filter(|t| !t.whole) {
            let least = if stubborn && low(t).is_some() {
                8.0 * least
            } else {
                least
            };
            for k in 0..3 {
                let a = find(&now, t.ids[k]);
                let b = find(&now, t.ids[(k + 1) % 3]);
                let (fa, fb) = (places.from[a as usize], places.from[b as usize]);
                if a == b || (fa == fb && fa != Whose::Cut) {
                    continue;
                }
                if length(sub(at[a as usize], at[b as usize])) < least {
                    let (stays, goes) = if rank(a) < rank(b) { (a, b) } else { (b, a) };
                    now.insert(goes, stays);
                    changed = true;
                }
            }
        }
        if changed {
            for t in kept.iter_mut() {
                let ids = t.ids.map(|p| find(&now, p));
                if ids != t.ids {
                    t.ids = ids;
                    t.whole = false;
                }
            }
            kept.retain(|t| t.ids[0] != t.ids[1] && t.ids[1] != t.ids[2] && t.ids[2] != t.ids[0]);
        }
        let thin: Vec<(usize, usize)> = (kept.iter().enumerate())
            .filter(|(_, t)| !t.whole)
            .filter_map(|(i, t)| low(t).map(|k| (i, k)))
            .collect();
        if !thin.is_empty() {
            let mut walks: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
            for (i, t) in kept.iter().enumerate() {
                for k in 0..3 {
                    (walks.entry((t.ids[k], t.ids[(k + 1) % 3])).or_default()).push(i);
                }
            }
            let mut done = vec![false; kept.len()];
            let mut gone = vec![false; kept.len()];
            for (i, k) in thin {
                if done[i] {
                    continue;
                }
                // The long edge runs from c to a, and b lies beside it.
                let [c, a, b] = [0, 1, 2].map(|j| kept[i].ids[(k + j) % 3]);
                let other = (walks.get(&(a, c)).into_iter().flatten())
                    .copied()
                    .find(|&o| !done[o] && o != i);
                let Some(o) = other else { continue };
                let Some(x) = kept[o].ids.iter().copied().find(|p| *p != a && *p != c) else {
                    continue;
                };
                (done[i], done[o]) = (true, true);
                changed = true;
                if x == b {
                    (gone[i], gone[o]) = (true, true);
                    continue;
                }
                let of = Kept {
                    whole: false,
                    ..kept[o]
                };
                kept[i] = Kept {
                    ids: [a, b, x],
                    ..of
                };
                kept[o] = Kept {
                    ids: [b, c, x],
                    ..of
                };
            }
            let mut gone = gone.into_iter();
            kept.retain(|_| !gone.next().unwrap_or(false));
        }
        if !changed {
            return;
        }
        // Two triangles back to back enclose nothing.
        back_to_back(kept);
    }
}

/// Drops pairs of triangles of the same three points that look opposite ways, when the cut made one of them.
fn back_to_back(kept: &mut Vec<Kept>) {
    let mut order: Vec<([u32; 3], bool, usize)> = (kept.iter().enumerate())
        .map(|(i, t)| {
            let mut ids = t.ids;
            ids.sort_unstable();
            let first = t.ids.iter().position(|p| *p == ids[0]).unwrap_or(0);
            (ids, t.ids[(first + 1) % 3] == ids[1], i)
        })
        .collect();
    order.sort_unstable();
    let mut gone = vec![false; kept.len()];
    for same in order.chunk_by(|a, b| a.0 == b.0) {
        let split = same.partition_point(|t| !t.1);
        for (a, b) in same[..split].iter().zip(&same[split..]) {
            if !kept[a.2].whole || !kept[b.2].whole {
                (gone[a.2], gone[b.2]) = (true, true);
            }
        }
    }
    let mut gone = gone.into_iter();
    kept.retain(|_| !gone.next().unwrap_or(false));
}

/// How many pieces lie back to back with one of the other mesh, next to nothing between them: a sheet with no
/// thickness to speak of. `almost` are the pairs of triangles that all but lie in one plane.
fn sheets(places: &Places, almost: &[(u32, u32)], kept: &[Kept]) -> usize {
    if almost.is_empty() {
        return 0;
    }
    let mut of: HashMap<u32, Vec<[V3; 3]>> = HashMap::new();
    for t in kept {
        (of.entry(t.of).or_default()).push(t.ids.map(|i| places.grid[i as usize]));
    }
    let look = |t: &[V3; 3]| cross(sub(t[1], t[0]), sub(t[2], t[0]));
    let over = |t: &[V3; 3], n: V3, p: V3| {
        (0..3).all(|k| dot(cross(sub(t[(k + 1) % 3], t[k]), sub(p, t[k])), n) > 0.0)
    };
    let middle = |t: &[V3; 3]| [0, 1, 2].map(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0);
    let mut out = 0;
    for (i, j) in almost {
        let (Some(ours), Some(theirs)) = (of.get(i), of.get(j)) else {
            continue;
        };
        for a in ours {
            let n = look(a);
            out += (theirs.iter())
                .filter(|b| {
                    let m = look(b);
                    dot(n, m) < -0.99 * length(n) * length(m)
                        && (over(a, n, middle(b)) || over(b, m, middle(a)))
                })
                .count();
        }
    }
    out
}

// Pieces put back together.

/// A corner of a face of the result: a place, and the triangle its UV and normal are read from.
type Spot = (u32, u32);

struct Poly {
    ring: Vec<Spot>,
    /// The largest triangle it is of.
    of: u32,
    side: usize,
    face: FaceId,
    turned: bool,
    /// A face as its mesh has it, corner by corner.
    whole: bool,
}

struct Joiner<'a> {
    tris: &'a [Tri],
    /// Where every place is in the mesh as it was read, and as the result holds it.
    true_at: &'a [V3],
    at: &'a [V3],
    from: &'a [Whose],
    flat: f64,
}

/// The UV and normal of a corner before the normal is made of length 1.
type Paint = ([f64; 2], V3);

fn paint(corner: &Corner) -> Paint {
    (corner.uv.map(f64::from), corner.normal.map(f64::from))
}

fn blend(parts: [(&Corner, f64); 3]) -> Paint {
    let mut out = ([0.0; 2], [0.0; 3]);
    for (corner, share) in parts {
        let (uv, normal) = paint(corner);
        (0..2).for_each(|k| out.0[k] += uv[k] * share);
        (0..3).for_each(|k| out.1[k] += normal[k] * share);
    }
    out
}

impl Joiner<'_> {
    /// How much of each corner of a triangle a point of its plane has.
    fn shares(&self, t: &Tri, p: V3) -> [f64; 3] {
        let at = t.ids.map(|i| self.true_at[i as usize]);
        let n = cross(sub(at[1], at[0]), sub(at[2], at[0]));
        let size = dot(n, n);
        if size <= 0.0 {
            return [1.0, 0.0, 0.0];
        }
        [0, 1, 2].map(|k| {
            let (a, b) = (at[(k + 1) % 3], at[(k + 2) % 3]);
            dot(cross(sub(a, p), sub(b, p)), n) / size
        })
    }

    /// The UV and normal of the source triangle at a place. On an edge they are read along that edge alone, from its
    /// lower end, so that the faces on both sides of it say the same to the bit.
    fn paint_at(&self, (place, of): Spot) -> Paint {
        let t = &self.tris[of as usize];
        if let Some(k) = t.ids.iter().position(|i| *i == place) {
            return paint(&t.corners[k]);
        }
        let p = self.true_at[place as usize];
        let shares = self.shares(t, p);
        let at = t.ids.map(|i| self.true_at[i as usize]);
        let area = length(cross(sub(at[1], at[0]), sub(at[2], at[0])));
        let edge = (0..3)
            .map(|k| {
                let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                let long = length(sub(at[b], at[a]));
                (shares[k].abs() * area / long.max(f64::MIN_POSITIVE), k)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((far, k)) = edge
            && far <= self.flat
        {
            let (mut a, mut b) = ((k + 1) % 3, (k + 2) % 3);
            if t.ids[a] > t.ids[b] {
                (a, b) = (b, a);
            }
            let way = sub(at[b], at[a]);
            let share = (dot(sub(p, at[a]), way) / dot(way, way)).clamp(0.0, 1.0);
            return blend([
                (&t.corners[a], 1.0 - share),
                (&t.corners[b], share),
                (&t.corners[k], 0.0),
            ]);
        }
        let held = shares.map(|s| s.max(0.0));
        let sum: f64 = held.iter().sum();
        blend([0, 1, 2].map(|k| (&t.corners[k], held[k] / sum)))
    }

    /// Whether two triangles of one face are one flat piece with one picture and one run of normals.
    fn agree(&self, a: u32, b: u32) -> bool {
        if a == b {
            return true;
        }
        let (a, b) = (&self.tris[a as usize], &self.tris[b as usize]);
        let at = a.ids.map(|i| self.true_at[i as usize]);
        let n = cross(sub(at[1], at[0]), sub(at[2], at[0]));
        let long = length(n);
        long > 0.0
            && (0..3).all(|k| {
                let p = self.true_at[b.ids[k] as usize];
                if dot(sub(p, at[0]), n).abs() > self.flat * long {
                    return false;
                }
                let shares = self.shares(a, p);
                let told = blend([0, 1, 2].map(|k| (&a.corners[k], shares[k])));
                near(told, paint(&b.corners[k]), 1e-4)
            })
    }

    /// Whether a ring is one convex face the file's triangles cover.
    fn convex(&self, ring: &[Spot]) -> bool {
        let len = ring.len();
        if !(3..=MOST_CORNERS).contains(&len) {
            return false;
        }
        let mut ids: Vec<u32> = ring.iter().map(|s| s.0).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|w| w[0] == w[1]) {
            return false;
        }
        let first = self.at[ring[0].0 as usize];
        let at: Vec<V3> = (ring.iter())
            .map(|s| sub(self.at[s.0 as usize], first))
            .collect();
        let n = around(&at);
        let long = length(n);
        if long <= 0.0 {
            return false;
        }
        let bends = (0..len).all(|k| {
            let (a, b, c) = (at[(k + len - 1) % len], at[k], at[(k + 1) % len]);
            let turn = dot(cross(sub(b, a), sub(c, b)), n) / long;
            // Straight, but for the rounding of the point in the middle.
            turn >= -self.flat * length(sub(c, a))
        });
        bends && (0..len).any(|s| topo::fans_from(&at, n, s))
    }

    /// Two faces of one source face joined over the edge the first walks from `a` to `b`.
    fn joined(&self, one: &Poly, two: &Poly, a: u32, b: u32) -> Option<Vec<Spot>> {
        let i = place_of(&one.ring, a, b)?;
        let j = place_of(&two.ring, b, a)?;
        let (n, m) = (one.ring.len(), two.ring.len());
        // From b round to a, then on through the other from past a to before b.
        let mut ring: Vec<Spot> = (1..=n).map(|k| one.ring[(i + k) % n]).collect();
        ring.extend((2..m).map(|k| two.ring[(j + k) % m]));
        // Where the two share more than one edge the ring runs out and back.
        let mut k = 0;
        while ring.len() > 3 && k < ring.len() {
            let len = ring.len();
            if ring[k].0 == ring[(k + 2) % len].0 {
                let (x, y) = ((k + 1) % len, (k + 2) % len);
                ring.remove(x.max(y));
                ring.remove(x.min(y));
                k = 0;
            } else {
                k += 1;
            }
        }
        let whole = self.look(&ring);
        (self.convex(&ring)
            && dot(whole, self.look(&one.ring)) > 0.0
            && dot(whole, self.look(&two.ring)) > 0.0)
            .then_some(ring)
    }

    /// Faces of one source face joined two by two, over the longest edges first, while they stay convex.
    fn join(&self, polys: &mut [Option<Poly>]) {
        let mut edges: Vec<(u32, u32, bool, usize)> = Vec::new();
        for (p, poly) in polys.iter().enumerate() {
            let Some(poly) = poly.as_ref().filter(|p| !p.whole) else {
                continue;
            };
            let len = poly.ring.len();
            for k in 0..len {
                let (a, b) = (poly.ring[k].0, poly.ring[(k + 1) % len].0);
                let (low, high) = pair(a, b);
                edges.push((low, high, a < b, p));
            }
        }
        edges.sort_unstable();
        let mut shared: Vec<(f64, u32, u32, usize, usize)> = Vec::new();
        for two in edges.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let [(a, b, false, q), (_, _, true, p)] = *two else {
                continue;
            };
            let same = match (&polys[p], &polys[q]) {
                (Some(x), Some(y)) => {
                    (x.side, x.face, x.turned) == (y.side, y.face, y.turned) && p != q
                }
                _ => false,
            };
            if same {
                let long = length(sub(self.at[a as usize], self.at[b as usize]));
                shared.push((long, a, b, p, q));
            }
        }
        shared.sort_unstable_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
        let mut groups = Groups::new(polys.len());
        for (_, a, b, p, q) in shared {
            let (p, q) = (groups.of(p), groups.of(q));
            let (Some(one), Some(two)) = (&polys[p], &polys[q]) else {
                continue;
            };
            if p == q || !(self.agree(one.of, two.of) || self.agree(two.of, one.of)) {
                continue;
            }
            let Some(ring) = self.joined(one, two, a, b) else {
                continue;
            };
            let size = |t: u32| {
                let at = self.tris[t as usize].ids.map(|i| self.true_at[i as usize]);
                length(cross(sub(at[1], at[0]), sub(at[2], at[0])))
            };
            let of = if size(two.of) > size(one.of) {
                two.of
            } else {
                one.of
            };
            let joined = Poly { ring, of, ..*one };
            groups.join(p, q);
            polys[p.max(q)] = None;
            polys[p.min(q)] = Some(joined);
        }
    }

    /// Takes out points of the cut that lie in the middle of a straight edge between two faces and say nothing the
    /// ends of that edge do not.
    fn straighten(&self, polys: &mut [Option<Poly>]) {
        let mut at_place: Vec<(u32, usize)> = (polys.iter().enumerate())
            .filter_map(|(p, poly)| Some((p, poly.as_ref()?)))
            .flat_map(|(p, poly)| poly.ring.iter().map(move |s| (s.0, p)))
            .filter(|(place, _)| self.from[*place as usize] == Whose::Cut)
            .collect();
        at_place.sort_unstable();
        for here in at_place.chunk_by(|a, b| a.0 == b.0) {
            let [(place, p), (_, q)] = *here else {
                continue;
            };
            if p == q {
                continue;
            }
            let less = |i: usize| {
                let poly = polys[i].as_ref().filter(|p| !p.whole)?;
                self.without(&poly.ring, place)
            };
            let (Some((one, a, b)), Some((two, c, d))) = (less(p), less(q)) else {
                continue;
            };
            if (a, b) != (d, c) {
                continue;
            }
            if let Some(poly) = &mut polys[p] {
                poly.ring = one;
            }
            if let Some(poly) = &mut polys[q] {
                poly.ring = two;
            }
        }
    }

    /// The ring without a place on a straight edge of it, and the ends of that edge.
    fn without(&self, ring: &[Spot], place: u32) -> Option<(Vec<Spot>, u32, u32)> {
        let len = ring.len();
        let k = ring.iter().position(|s| s.0 == place)?;
        let (before, after) = (ring[(k + len - 1) % len], ring[(k + 1) % len]);
        let [a, b, p] = [before.0, after.0, place].map(|i| self.at[i as usize]);
        let way = sub(b, a);
        let share = dot(sub(p, a), way) / dot(way, way);
        if !(share > 0.0 && share < 1.0) || length(sub(p, mix(a, b, share))) > self.flat {
            return None;
        }
        let (from, to) = (self.paint_at(before), self.paint_at(after));
        let told = (
            [0, 1].map(|k| from.0[k] + (to.0[k] - from.0[k]) * share),
            mix(from.1, to.1, share),
        );
        if !near(told, self.paint_at(ring[k]), 1e-5) {
            return None;
        }
        let mut less = ring.to_vec();
        less.remove(k);
        // What is left must be the same face still, not the sliver the point held open.
        let (was, now) = (self.look(ring), self.look(&less));
        let same = dot(was, now) > 0.99 * length(was) * length(now);
        (same && length(now) > 0.5 * length(was) && self.convex(&less))
            .then_some((less, before.0, after.0))
    }

    /// The normal of a ring in the result, by its area.
    fn look(&self, ring: &[Spot]) -> V3 {
        around(&(ring.iter().map(|s| self.at[s.0 as usize])).collect::<Vec<_>>())
    }
}

fn near(a: Paint, b: Paint, by: f64) -> bool {
    (0..2).all(|k| (a.0[k] - b.0[k]).abs() <= by * (1.0 + b.0[k].abs()))
        && (0..3).all(|k| (a.1[k] - b.1[k]).abs() <= by * 10.0)
}

fn place_of(ring: &[Spot], a: u32, b: u32) -> Option<usize> {
    (0..ring.len()).find(|&k| ring[k].0 == a && ring[(k + 1) % ring.len()].0 == b)
}

/// The normal of a ring, by its area.
fn around(at: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    if let Some(first) = at.first() {
        for two in at.windows(2).skip(1) {
            let part = cross(sub(two[0], *first), sub(two[1], *first));
            (0..3).for_each(|k| n[k] += part[k]);
        }
    }
    n
}

// The whole of it.

/// The mesh `how` makes of two that may meet; `None` when it is this mesh as it was.
fn cut(
    mesh: &EditMesh,
    with: &EditMesh,
    how: How,
    notes: &mut Vec<String>,
) -> Result<Option<EditMesh>> {
    let mut raw = Vec::new();
    triangles(mesh, 0, &mut raw)?;
    let first = raw.len();
    triangles(with, 1, &mut raw)?;
    let (low, high) = bounds(raw.iter().flat_map(|t| t.at));
    let size = size_of(low, high);
    let (same, least) = (size * SAME_PLANE, size * SLIVER);
    let half = (0..3).map(|k| high[k] - low[k]).fold(0.0, f64::max) / 2.0;
    if half * FARTHEST < size {
        return Err(refuse(format!(
            "The two meshes lie more than {FARTHEST} times their own size from the middle of their space: numbers are \
             too coarse there to cut by. Move them nearer to it. Nothing was made"
        )));
    }

    let at: Vec<[V3; 3]> = raw.iter().map(|t| t.at).collect();
    let near = pairs(&at, first, same)?;
    let axes = axes(&raw, &near, same);
    let mut laid = laid(&raw, axes, same);
    let (mut tris, mut places) = on_grid(&raw, &laid);
    // Laying a corner on the grid moves it by less than the tolerance twice over, and a nudge by twenty times the
    // tolerance at most, so every pair that meets there is among those whose boxes meet with that much room.
    let near = pairs(&at, first, same * 24.0)?;
    let (nudges, almost) = nudges(&tris, &near, how, same / half * GRID);
    if !nudges.is_empty() {
        for p in laid[first..].iter_mut().flatten() {
            if let Some(way) = nudges.get(p) {
                *p = [0, 1, 2].map(|k| p[k] + way[k]);
            }
        }
        (tris, places) = on_grid(&raw, &laid);
    }
    let mut met: Vec<Option<Met>> = Vec::new();
    met.resize_with(tris.len(), || None);
    for &two in &near {
        meet(&mut places, &tris, &mut met, two);
    }

    let on_edges = on_edges(&places, &tris, &met);
    let mut line_edges: HashSet<(u32, u32)> = HashSet::new();
    let mut parts: Vec<Piece> = Vec::new();
    let none = Met::default();
    for (t, tri) in tris.iter().enumerate() {
        if tri.normal == [0; 3] {
            // A line on the grid: the triangles beside it were given its middle point, and meet without it.
            continue;
        }
        let touched =
            (0..3).any(|k| on_edges.contains_key(&pair(tri.ids[k], tri.ids[(k + 1) % 3])));
        if met[t].is_none() && !touched {
            parts.push(Piece {
                ids: tri.ids,
                of: t as u32,
                lies: Lies::Off,
            });
            continue;
        }
        let what = met[t].as_ref().unwrap_or(&none);
        pieces(
            &places,
            &tris,
            t,
            what,
            &on_edges,
            &mut line_edges,
            &mut parts,
        )
        .map_err(|stuck| match stuck {
            Stuck::Crossed => refuse(format!(
                "{} passes through itself where the two meet, so it has no clear inside there. Mend it first. \
                 Nothing was made",
                NAMES[1 - tri.side]
            )),
            Stuck::Lost => not_closed(1),
        })?;
        if parts.len() > MOST_BUILT * 4 {
            return Err(too_many(parts.len()));
        }
    }

    let inside = insides(&places, &tris, first, &parts, &line_edges)?;
    let mut stays = kept(&tris, &parts, &inside, how);
    drop(parts);
    let open = unmatched(&stays);
    if open > 0 {
        return Err(not_closed(open));
    }
    // Where every place is in the result, as the file will hold it.
    let mut at: Vec<V3> = Vec::with_capacity(places.at.len());
    for p in &places.at {
        at.push([held(p[0])?.into(), held(p[1])?.into(), held(p[2])?.into()]);
    }
    clean(&places, &tris, &at, &mut stays, least);
    if stays.is_empty() {
        return Err(nothing_left());
    }
    let sheets = sheets(&places, &almost, &stays);
    if sheets > 0 {
        notes.push(format!(
            "Faces of the two meshes lie almost, but not exactly, in one plane: at {sheets} places a sheet thinner \
             than {least:.1e} is left between them. Move the other mesh a little to be rid of it."
        ));
    }

    let joiner = Joiner {
        tris: &tris,
        true_at: &places.at,
        at: &at,
        from: &places.from,
        flat: least / 2.0,
    };
    let mut polys = faces_of([mesh, with], &tris, &stays);
    joiner.join(&mut polys);
    joiner.straighten(&mut polys);
    joiner.join(&mut polys);
    let polys: Vec<Poly> = polys.into_iter().flatten().collect();
    if polys.len() > MOST_BUILT {
        return Err(too_many(polys.len()));
    }
    let made = built([mesh, with], &joiner, polys)?;
    if let Some(made) = &made {
        let (volume, area) = measure(made);
        if volume.abs() <= 0.5 * least * area {
            return Err(nothing_left());
        }
        let flat = |mesh: &EditMesh| {
            (check::report(mesh).findings.iter())
                .find(|f| f.kind == FindingKind::NoArea)
                .map_or(0, |f| f.count)
        };
        let (before, after) = (flat(mesh) + flat(with), flat(made));
        if after > before {
            notes.push(format!(
                "{} faces of the cut have no area: the file is too coarse for how thin they are.",
                after - before
            ));
        }
    }
    Ok(made)
}

fn too_many(count: usize) -> crate::error::FormatError {
    refuse(format!(
        "The Boolean would hold {count} faces: {MOST_BUILT} at most are built. Use meshes of fewer faces. Nothing \
         was made"
    ))
}

/// The places on each edge of the two meshes, but for its ends: every face along the edge is given all of them.
fn on_edges(places: &Places, tris: &[Tri], met: &[Option<Met>]) -> BTreeMap<(u32, u32), Vec<u32>> {
    let mut out: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    for (tri, met) in tris.iter().zip(met) {
        let Some(met) = met else { continue };
        let mut points = met.points.clone();
        points.sort_unstable();
        points.dedup();
        for p in points {
            if tri.ids.contains(&p) {
                continue;
            }
            for k in 0..3 {
                let (a, b) = (tri.ids[k], tri.ids[(k + 1) % 3]);
                if places.turn(tri.axes, a, b, p) == 0 {
                    out.entry(pair(a, b)).or_default().push(p);
                }
            }
        }
    }
    // A triangle with no area is a line with a point in its middle: whatever lies on its two short edges lies on its
    // long one. One such line may lie along another, so this is asked until nothing is new.
    let mut lines: Vec<([u32; 3], usize)> = Vec::new();
    for tri in tris.iter().filter(|t| t.normal == [0; 3]) {
        let [a, b, c] = tri.ids;
        if a == b || b == c || c == a {
            continue;
        }
        let middle = (0..3).find(|&k| {
            let (p, q) = (tri.on[(k + 1) % 3], tri.on[(k + 2) % 3]);
            dot_i(sub_i(p, tri.on[k]), sub_i(q, tri.on[k])) < 0
        });
        if let Some(k) = middle {
            lines.push((tri.ids, k));
        }
    }
    for points in out.values_mut() {
        points.sort_unstable();
        points.dedup();
    }
    let mut again = !lines.is_empty();
    while again {
        again = false;
        for (ids, k) in &lines {
            let (a, m, c) = (ids[(k + 2) % 3], ids[*k], ids[(k + 1) % 3]);
            let mut more = vec![m];
            for short in [pair(a, m), pair(m, c)] {
                more.extend(out.get(&short).into_iter().flatten());
            }
            let long = out.entry(pair(a, c)).or_default();
            let before = long.len();
            long.extend(more);
            long.sort_unstable();
            long.dedup();
            again |= long.len() > before;
        }
    }
    out
}

/// The pieces as faces: a source face all of whose triangles stayed as they were is that face again.
fn faces_of(meshes: [&EditMesh; 2], tris: &[Tri], kept: &[Kept]) -> Vec<Option<Poly>> {
    let mut all: BTreeMap<(usize, FaceId), usize> = BTreeMap::new();
    for t in tris {
        *all.entry((t.side, t.face)).or_default() += 1;
    }
    let mut stayed: BTreeMap<(usize, FaceId), usize> = BTreeMap::new();
    for t in kept.iter().filter(|t| t.whole) {
        let tri = &tris[t.of as usize];
        *stayed.entry((tri.side, tri.face)).or_default() += 1;
    }
    // The places of a mesh's points.
    let mut place: [HashMap<PointId, u32>; 2] = [HashMap::new(), HashMap::new()];
    for t in tris {
        for k in 0..3 {
            place[t.side].insert(t.corners[k].point, t.ids[k]);
        }
    }
    let mut order: Vec<&Kept> = kept.iter().collect();
    order.sort_by_key(|t| {
        let tri = &tris[t.of as usize];
        (tri.side, tri.face)
    });
    let mut out = Vec::new();
    for of_face in order.chunk_by(|a, b| {
        let (a, b) = (&tris[a.of as usize], &tris[b.of as usize]);
        (a.side, a.face) == (b.side, b.face)
    }) {
        let one = of_face[0];
        let tri = &tris[one.of as usize];
        let key = (tri.side, tri.face);
        let as_it_was = all.get(&key) == stayed.get(&key);
        let face = meshes[tri.side].faces.get(&tri.face);
        if let Some(face) = face.filter(|_| as_it_was) {
            let mut ring: Vec<Spot> = (face.corners.iter())
                .map(|c| {
                    let at = place[tri.side].get(&c.point).copied();
                    (at.unwrap_or(tri.ids[0]), one.of)
                })
                .collect();
            if one.turned {
                ring.reverse();
                ring.rotate_right(1);
            }
            out.push(Some(Poly {
                ring,
                of: one.of,
                side: tri.side,
                face: tri.face,
                turned: one.turned,
                whole: true,
            }));
            continue;
        }
        for piece in of_face {
            out.push(Some(Poly {
                ring: piece.ids.map(|p| (p, piece.of)).to_vec(),
                of: piece.of,
                side: tri.side,
                face: tri.face,
                turned: piece.turned,
                whole: false,
            }));
        }
    }
    out
}

/// One face along an edge of the result.
#[derive(Clone, Copy)]
struct Along {
    /// The lower end first.
    edge: (u32, u32),
    /// The place of the corner the edge leaves from, among all corners.
    from: usize,
    to: usize,
    poly: usize,
    forward: bool,
}

/// Two faces to each edge. Where more meet, the two that have the solid between them go together.
fn couples(at: &[V3], normals: &[V3], edges: &[Along]) -> Option<Vec<(Along, Along)>> {
    if let [a, b] = edges
        && a.forward != b.forward
    {
        return Some(vec![(*a, *b)]);
    }
    let (low, high) = edges[0].edge;
    let axis = sub(at[high as usize], at[low as usize]);
    let long = length(axis);
    let axis = axis.map(|v| v / long);
    let into = |e: &Along| {
        let way = if e.forward { axis } else { axis.map(|v| -v) };
        cross(normals[e.poly], way)
    };
    let x = into(&edges[0]);
    let y = cross(axis, x);
    let mut turned: Vec<(i64, bool, usize)> = (edges.iter().enumerate())
        .map(|(i, e)| {
            let v = into(e);
            let (c, s) = (dot(v, x), dot(v, y));
            let size = c.abs() + s.abs();
            let part = if size > 0.0 { c / size } else { 1.0 };
            // From 0 to 4 once around, without a sine.
            let round = if s >= 0.0 { 1.0 - part } else { 3.0 + part };
            let step = (round * 1e6).round() as i64 % 4_000_000;
            // Against the clock the solid begins at a face that walks the edge backward and ends at the next one
            // that walks it forward; where two lie in one direction the one that ends comes first.
            (step, !e.forward, i)
        })
        .collect();
    turned.sort_unstable();
    let mut out = Vec::new();
    let mut begun: Vec<usize> = Vec::new();
    let mut ends: Vec<usize> = Vec::new();
    for &(_, begins, i) in &turned {
        if begins {
            begun.push(i);
        } else if let Some(b) = begun.pop() {
            out.push((edges[b], edges[i]));
        } else {
            ends.push(i);
        }
    }
    // The solid that lies across the direction the count began at.
    while let (Some(b), false) = (begun.pop(), ends.is_empty()) {
        out.push((edges[b], edges[ends.remove(0)]));
    }
    (out.len() * 2 == edges.len()).then_some(out)
}

/// The mesh of the faces; `None` when they are this mesh's own and nothing else.
fn built(meshes: [&EditMesh; 2], joiner: &Joiner, polys: Vec<Poly>) -> Result<Option<EditMesh>> {
    let at = joiner.at;
    let normals: Vec<V3> = (polys.iter())
        .map(|p| {
            let n = around(&p.ring.iter().map(|s| at[s.0 as usize]).collect::<Vec<_>>());
            let long = length(n);
            if long > 0.0 { n.map(|v| v / long) } else { n }
        })
        .collect();
    let mut starts = Vec::with_capacity(polys.len());
    let mut count = 0;
    let mut edges: Vec<Along> = Vec::new();
    for (p, poly) in polys.iter().enumerate() {
        starts.push(count);
        let len = poly.ring.len();
        for k in 0..len {
            let (a, b) = (poly.ring[k].0, poly.ring[(k + 1) % len].0);
            if a != b {
                edges.push(Along {
                    edge: pair(a, b),
                    from: count + k,
                    to: count + (k + 1) % len,
                    poly: p,
                    forward: a < b,
                });
            }
        }
        count += len;
    }
    edges.sort_unstable_by_key(|e| (e.edge, e.from));

    // Corners at one place are one point when faces joined edge to edge run from one to the other. So two parts of
    // the surface that only touch keep a point each, and no edge has more than two faces.
    let mut points = Groups::new(count);
    let mut forks: Vec<Vec<(Along, Along)>> = Vec::new();
    for along in edges.chunk_by(|a, b| a.edge == b.edge) {
        let two = couples(at, &normals, along).ok_or_else(|| not_closed(1))?;
        for (a, b) in &two {
            points.join(a.from, b.to);
            points.join(a.to, b.from);
        }
        if two.len() > 1 {
            forks.push(two);
        }
    }

    let spots: Vec<(usize, usize)> = (polys.iter().enumerate())
        .flat_map(|(p, poly)| (0..poly.ring.len()).map(move |k| (p, k)))
        .collect();
    let own_corner = |p: usize, k: usize| -> Option<&Corner> {
        let poly = &polys[p];
        if poly.whole {
            let corners = &meshes[poly.side].faces.get(&poly.face)?.corners;
            let len = corners.len();
            return corners.get(if poly.turned { (len - k) % len } else { k });
        }
        let (place, of) = poly.ring[k];
        let tri = &joiner.tris[of as usize];
        let i = tri.ids.iter().position(|i| *i == place)?;
        Some(&tri.corners[i])
    };
    // A point of this mesh stays that point; the first group of corners at it keeps its number.
    let mut name: Vec<Option<PointId>> = vec![None; count];
    let mut taken: HashSet<PointId> = HashSet::new();
    for (c, &(p, k)) in spots.iter().enumerate() {
        let group = points.of(c);
        if polys[p].side == 0
            && name[group].is_none()
            && let Some(corner) = own_corner(p, k)
            && taken.insert(corner.point)
        {
            name[group] = Some(corner.point);
        }
    }
    let mut out = meshes[0].clone();
    let mut changed = false;
    let mut named = Vec::with_capacity(count);
    for (c, &(p, k)) in spots.iter().enumerate() {
        let group = points.of(c);
        let id = match name[group] {
            Some(id) => id,
            None => {
                changed = true;
                let id = out.add_point(Point {
                    at: at[polys[p].ring[k].0 as usize].map(|v| v as f32),
                    skin: None,
                    frames: Vec::new(),
                })?;
                name[group] = Some(id);
                id
            }
        };
        named.push(id);
    }

    // An edge two pairs of faces still share end to end: each pair but the first gets a middle point of its own.
    let mut middles: BTreeMap<usize, Vec<(usize, PointId)>> = BTreeMap::new();
    for two in forks {
        let mut seen: Vec<(PointId, PointId)> = Vec::new();
        for (a, b) in two {
            let ends = pair(named[a.from], named[a.to]);
            if !seen.contains(&ends) {
                seen.push(ends);
                continue;
            }
            let half = mix(at[a.edge.0 as usize], at[a.edge.1 as usize], 0.5);
            let id = out.add_point(Point {
                at: half.map(|v| v as f32),
                skin: None,
                frames: Vec::new(),
            })?;
            for side in [a, b] {
                let k = side.from - starts[side.poly];
                middles.entry(side.poly).or_default().push((k, id));
            }
        }
    }

    let mut used: HashSet<FaceId> = HashSet::new();
    for (p, poly) in polys.iter().enumerate() {
        let mut corners = Vec::with_capacity(poly.ring.len());
        for (k, spot) in poly.ring.iter().enumerate() {
            let mut corner = match own_corner(p, k) {
                Some(corner) => corner.clone(),
                None => {
                    let (uv, normal) = joiner.paint_at(*spot);
                    let source = &joiner.tris[spot.1 as usize].corners[0];
                    Corner {
                        point: 0,
                        uv: [held(uv[0])?, held(uv[1])?],
                        normal: unit(normal).unwrap_or(source.normal),
                        frame_normals: Vec::new(),
                        vertex: NO_PLACE,
                    }
                }
            };
            if poly.side == 1 {
                corner.vertex = NO_PLACE;
            }
            if poly.turned {
                corner.normal = corner.normal.map(|v| 0.0 - v);
            }
            corner.point = named[starts[p] + k];
            corners.push(corner);
        }
        if let Some(mut more) = middles.remove(&p) {
            more.sort_unstable();
            for (k, id) in more.into_iter().rev() {
                let next = corners[(k + 1) % corners.len()].clone();
                let half = topo::mixed_corner(id, &[(&corners[k], 0.5), (&next, 0.5)])?;
                corners.insert(k + 1, half);
            }
        }
        if poly.side == 0 && poly.whole && out.face(poly.face)?.corners == corners {
            used.insert(poly.face);
            continue;
        }
        changed = true;
        let many = corners.len() > 3;
        let face = Face {
            corners,
            place: NO_PLACE,
        };
        let id = if poly.side == 0 && used.insert(poly.face) {
            out.faces.insert(poly.face, face);
            poly.face
        } else {
            let id = out.add_face(face)?;
            used.insert(id);
            id
        };
        if many {
            used.extend(topo::settled(&mut out, id)?);
        }
    }
    changed |= out.faces.len() != used.len();
    if !changed {
        return Ok(None);
    }
    out.faces.retain(|id, _| used.contains(id));
    out.drop_unused_points();
    Ok(Some(out))
}

#[cfg(test)]
#[path = "stack_bool_tests.rs"]
mod tests;
