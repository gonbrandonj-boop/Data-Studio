//! A mesh bent as a whole, and a mesh laid onto another ([`crate::scene::stack`]'s Deform and Shrinkwrap
//! modifiers). Points move; no point or face is added or taken away.
//!
//! Nothing here is a step: the stack is built again whenever it is looked at or exported, so the same mesh and
//! numbers give the same mesh, to the bit, on every run.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::curve::sin_cos;
use super::ops_shape::{area_normal, positions, unit};
use super::{EditMesh, Face, FaceId, PointId, held, refuse, topo};
use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bend {
    /// Turned about the axis, more the farther along it: `amount` degrees from one end to the other.
    Twist,
    /// Bent round, the axis becoming an arc of `amount` degrees.
    Bend,
    /// Narrower or wider along the axis: at the far end `amount` times as wide (1: as it is).
    Taper,
    /// Longer along the axis by `amount` times (1: as it is), and thinner across it so that it holds as much.
    Stretch,
}

type V3 = [f64; 3];
type M3 = [V3; 3];

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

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

fn numbers(at: &[f32; 3]) -> bool {
    at.iter().all(|x| x.is_finite())
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// Deform

/// A deform with its numbers, worked in the axes (along, next, third) of the axis it is made along.
struct Deform {
    how: Bend,
    axis: usize,
    amount: f64,
    start: f64,
    end: f64,
    /// Nothing lies before the start, and nothing after the end.
    first: bool,
    last: bool,
}

/// Where a place goes, and how the space around it is turned and stretched there: a row for each axis it goes along,
/// a column for each it came from.
struct Gone {
    at: V3,
    by: M3,
    /// The surface is pushed through itself here.
    through: bool,
}

impl Deform {
    fn of(&self, p: V3) -> Gone {
        let [a, b, c] = p;
        let long = self.end - self.start;
        let before = a < self.start || (a == self.start && !self.first);
        let after = a > self.end || (a == self.end && !self.last);
        if before {
            return Gone {
                at: p,
                by: IDENTITY,
                through: false,
            };
        }
        // How much of the way from the start to the end, how fast that grows here, and how far past the end.
        let share = ((a - self.start) / long).clamp(0.0, 1.0);
        let (grows, past) = if after {
            (0.0, a - self.end)
        } else {
            (1.0 / long, 0.0)
        };
        let radians = self.amount * (std::f64::consts::PI / 180.0);
        let (at, by, through) = match self.how {
            Bend::Twist => {
                let (sin, cos) = sin_cos(self.amount * share);
                let (y, z) = (b * cos - c * sin, b * sin + c * cos);
                let turn = radians * grows;
                (
                    [a, y, z],
                    [
                        [1.0, 0.0, 0.0],
                        [-z * turn, cos, -sin],
                        [y * turn, sin, cos],
                    ],
                    false,
                )
            }
            Bend::Bend => {
                let (sin, cos) = sin_cos(self.amount * share);
                let half = sin_cos(self.amount * share / 2.0).0;
                let radius = long / radians;
                // Along the arc the space is pressed together on the side it bends to, and turned over past its
                // middle.
                let pressed = if after { 1.0 } else { 1.0 - b / radius };
                (
                    [
                        self.start + (radius - b) * sin + past * cos,
                        b * cos + 2.0 * radius * half * half + past * sin,
                        c,
                    ],
                    [
                        [pressed * cos, -sin, 0.0],
                        [pressed * sin, cos, 0.0],
                        [0.0, 0.0, 1.0],
                    ],
                    pressed < 0.0,
                )
            }
            Bend::Taper => {
                let wide = 1.0 + (self.amount - 1.0) * share;
                let more = (self.amount - 1.0) * grows;
                (
                    [a, b * wide, c * wide],
                    [
                        [1.0, 0.0, 0.0],
                        [b * more, wide, 0.0],
                        [c * more, 0.0, wide],
                    ],
                    false,
                )
            }
            Bend::Stretch => {
                let thin = 1.0 / self.amount.sqrt();
                let along = if after { 1.0 } else { self.amount };
                (
                    [
                        self.start + long * share * self.amount + past,
                        b * thin,
                        c * thin,
                    ],
                    [[along, 0.0, 0.0], [0.0, thin, 0.0], [0.0, 0.0, thin]],
                    false,
                )
            }
        };
        Gone { at, by, through }
    }

    /// A place of the mesh in the deform's own axes. They follow each other as the mesh's do, so nothing is mirrored.
    fn own(&self, p: [f32; 3]) -> V3 {
        [0, 1, 2].map(|k| f64::from(p[(self.axis + k) % 3]))
    }

    fn back(&self, v: V3) -> V3 {
        [0, 1, 2].map(|k| v[(k + 3 - self.axis) % 3])
    }

    /// Where a point goes. A position that is no number stays.
    fn point(&self, p: [f32; 3]) -> Result<[f32; 3]> {
        if !numbers(&p) {
            return Ok(p);
        }
        let at = self.back(self.of(self.own(p)).at);
        Ok([held(at[0])?, held(at[1])?, held(at[2])?])
    }

    /// The normal `n` of a surface at `p`, turned as the surface is, of length 1: by the cofactors of the map there,
    /// which are its inverse transpose but for a factor, and turn a normal over exactly where the winding of its face
    /// is turned over. One that has no direction then, or is no number, stays.
    fn normal(&self, p: [f32; 3], n: [f32; 3]) -> [f32; 3] {
        if !numbers(&p) || !numbers(&n) {
            return n;
        }
        let by = self.of(self.own(p)).by;
        if by == IDENTITY {
            return n;
        }
        let turn = [
            cross(by[1], by[2]),
            cross(by[2], by[0]),
            cross(by[0], by[1]),
        ];
        let own = self.own(n);
        unit(self.back(turn.map(|row| dot(row, own)))).unwrap_or(n)
    }
}

/// The mesh bent along `axis` (0 x, 1 y, 2 z). `from` and `to`, each from 0 to 1 and `from` below `to`, say between
/// which shares of the mesh's extent along the axis it works: what lies before is left, what lies after goes along
/// with the far end.
///
/// The axis is that of the mesh's own space, through its origin, not through the middle of the mesh. A twist turns
/// from the axis after it towards the third (for y: from z to x); a bend bends towards the axis after it, about the
/// third. A point exactly at the start of a range that begins inside the mesh is left; one exactly at the end of a
/// range that ends inside it goes along with the far end.
///
/// A stretch is as thin at its start as at its end, so where `from` is above 0 the mesh gets a step there; what lies
/// after is as thin as the far end. A note says so. A note also says how many points a bend takes past the middle of
/// its arc, where the surface is pushed through itself.
///
/// The extent is that of the mesh as it is, and each vertex frame goes through the same map, so the frames stay in
/// step with it. Bones, weights, UVs and winding stay. An amount that changes nothing leaves the mesh as it is.
pub fn deform(
    mesh: &mut EditMesh,
    how: Bend,
    axis: u8,
    amount: f32,
    from: f32,
    to: f32,
) -> Result<Vec<String>> {
    if axis > 2 {
        return Err(refuse(format!(
            "The axis of a deform is 0 for x, 1 for y or 2 for z, not {axis}"
        )));
    }
    if !(0.0..=1.0).contains(&from) || !(0.0..=1.0).contains(&to) || from >= to {
        return Err(refuse(format!(
            "A deform works between two shares of the mesh from 0 to 1, the first below the second, not from {from} \
             to {to}"
        )));
    }
    if !amount.is_finite() {
        return Err(refuse("The amount of a deform must be a number"));
    }
    let still = match how {
        Bend::Twist => 0.0,
        Bend::Bend if amount.abs() > 360.0 => {
            return Err(refuse(format!(
                "A mesh is bent by 360 degrees at most, either way, not by {amount}"
            )));
        }
        Bend::Bend => 0.0,
        Bend::Taper | Bend::Stretch if amount <= 0.0 => {
            return Err(refuse(format!(
                "The amount of a {} is a number above 0, not {amount}",
                if how == Bend::Taper {
                    "taper"
                } else {
                    "stretch"
                }
            )));
        }
        Bend::Taper | Bend::Stretch => 1.0,
    };
    if amount == still {
        return Ok(Vec::new());
    }

    let axis = usize::from(axis);
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for point in mesh.points.values().filter(|p| numbers(&p.at)) {
        let at = f64::from(point.at[axis]);
        (low, high) = (low.min(at), high.max(at));
    }
    let name = ["x", "y", "z"][axis];
    // A mesh without points leaves the two the wrong way round.
    if high <= low {
        return Err(refuse(format!(
            "The mesh has no extent along {name}: there is nothing to deform along that axis"
        )));
    }
    let share = |s: f32| low + f64::from(s) * (high - low);
    let (first, last) = (from == 0.0, to == 1.0);
    let deform = Deform {
        how,
        axis,
        amount: f64::from(amount),
        start: share(from),
        end: if last { high } else { share(to) },
        first,
        last,
    };

    let mut now = mesh.clone();
    let mut through = 0;
    for point in now.points.values_mut() {
        through += usize::from(numbers(&point.at) && deform.of(deform.own(point.at)).through);
        point.at = deform.point(point.at)?;
        for frame in &mut point.frames {
            *frame = deform.point(*frame)?;
        }
    }
    for corner in now.faces.values_mut().flat_map(|f| &mut f.corners) {
        let Some(was) = mesh.points.get(&corner.point) else {
            continue;
        };
        corner.normal = deform.normal(was.at, corner.normal);
        for (n, at) in corner.frame_normals.iter_mut().zip(&was.frames) {
            *n = deform.normal(*at, *n);
        }
    }
    let mut notes = Vec::new();
    if how == Bend::Stretch && !first {
        notes.push(format!(
            "The mesh has a step where the stretch begins, at {from} of its extent along {name}: what lies before keeps \
             its width"
        ));
    }
    if through > 0 {
        notes.push(format!(
            "{} past the middle of the bend: the surface is pushed through itself there. Bend it by less, or over a \
             longer part",
            counted(through, "point lies", "points lie")
        ));
    }
    *mesh = now;
    Ok(notes)
}

// Shrinkwrap

/// A triangle of the surface a mesh is laid onto, and its normal by its winding.
struct Triangle {
    at: [V3; 3],
    normal: V3,
}

/// The place on the line from `a` to `b` nearest to `p`. The two ends are taken in one order whichever way round they
/// are given, so two triangles that share an edge name the same place on it, to the bit.
fn on_edge(p: V3, a: V3, b: V3) -> V3 {
    let (a, b) = if a.partial_cmp(&b).is_some_and(|o| o.is_gt()) {
        (b, a)
    } else {
        (a, b)
    };
    let way = sub(b, a);
    let t = dot(sub(p, a), way) / dot(way, way);
    if t >= 1.0 {
        b
    } else if t > 0.0 {
        [0, 1, 2].map(|k| a[k] + way[k] * t)
    } else {
        a
    }
}

impl Triangle {
    /// `None` for one with no area, which has no normal to stand off along.
    fn new(at: [V3; 3]) -> Option<Self> {
        let n = cross(sub(at[1], at[0]), sub(at[2], at[0]));
        let long = dot(n, n).sqrt();
        (long.is_finite() && long > 0.0).then(|| Self {
            at,
            normal: n.map(|x| x / long),
        })
    }

    /// The place on the triangle nearest to `p`, and its squared distance.
    fn nearest(&self, p: V3) -> (f64, V3) {
        let [a, b, c] = self.at;
        let inside = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(u, v)| dot(cross(sub(v, u), sub(p, u)), self.normal) >= 0.0);
        let far = |q: V3| {
            let d = sub(p, q);
            dot(d, d)
        };
        if inside {
            let off = dot(sub(p, a), self.normal);
            let q = [0, 1, 2].map(|k| p[k] - self.normal[k] * off);
            return (off * off, q);
        }
        let mut best = (f64::INFINITY, a);
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let q = on_edge(p, u, v);
            let d = far(q);
            if d < best.0 {
                best = (d, q);
            }
        }
        best
    }
}

/// A box round some of the triangles: either two smaller boxes, or the triangles themselves.
struct Node {
    low: V3,
    high: V3,
    /// Of a box of boxes the first is the next node, and this is the second.
    second: Option<usize>,
    /// The triangles in it, as a range of [`Tree::order`].
    of: std::ops::Range<usize>,
}

/// The triangles of a surface, sorted into boxes so that the nearest is found without asking each.
struct Tree {
    /// In the order of their faces, and of the fan in each.
    triangles: Vec<Triangle>,
    order: Vec<usize>,
    nodes: Vec<Node>,
    /// Two distances that differ by less than this share of the distance and the surface's size are equal: far below
    /// what the file's numbers can tell apart, and above what the working rounds off.
    size: f64,
}

const EQUAL: f64 = 1e-9;
/// The most triangles a box holds that is not divided further.
const FEW: usize = 4;

impl Tree {
    fn new(onto: &EditMesh) -> Self {
        let mut triangles = Vec::with_capacity(onto.triangles());
        for face in onto.faces.values() {
            let at: Option<Vec<V3>> = (face.corners.iter())
                .map(|c| onto.points.get(&c.point).filter(|p| numbers(&p.at)))
                .map(|p| p.map(|p| p.at.map(f64::from)))
                .collect();
            let Some((first, rest)) = at.as_deref().and_then(<[V3]>::split_first) else {
                continue;
            };
            triangles.extend(
                (rest.windows(2)).filter_map(|pair| Triangle::new([*first, pair[0], pair[1]])),
            );
        }
        let size = (triangles.iter().flat_map(|t| t.at).flatten())
            .fold(0.0, |most: f64, x| most.max(x.abs()));
        let order = (0..triangles.len()).collect();
        let mut tree = Self {
            triangles,
            order,
            nodes: Vec::new(),
            size,
        };
        if !tree.order.is_empty() {
            tree.divide(0..tree.order.len());
        }
        tree
    }

    /// Makes the box of these triangles and the boxes in it; answers its place. Each is half of the one it lies in,
    /// so they lie in each other no deeper than the count of triangles has binary digits.
    fn divide(&mut self, of: std::ops::Range<usize>) -> usize {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &t in &self.order[of.clone()] {
            for at in self.triangles[t].at {
                for k in 0..3 {
                    (low[k], high[k]) = (low[k].min(at[k]), high[k].max(at[k]));
                }
            }
        }
        let place = self.nodes.len();
        self.nodes.push(Node {
            low,
            high,
            second: None,
            of: of.clone(),
        });
        if of.len() > FEW {
            let wide = sub(high, low);
            let axis = (1..3).fold(0, |best, k| if wide[k] > wide[best] { k } else { best });
            let triangles = &self.triangles;
            let middle = |t: usize| triangles[t].at.iter().map(|at| at[axis]).sum::<f64>();
            let half = of.len() / 2;
            self.order[of.clone()].select_nth_unstable_by(half, |&s, &t| {
                middle(s).total_cmp(&middle(t)).then(s.cmp(&t))
            });
            self.divide(of.start..of.start + half);
            let second = self.divide(of.start + half..of.end);
            self.nodes[place].second = Some(second);
        }
        place
    }

    /// The squared distance from `p` to a box, 0 inside it.
    fn away(&self, node: usize, p: V3) -> f64 {
        let Node { low, high, .. } = &self.nodes[node];
        let d = [0, 1, 2].map(|k| (low[k] - p[k]).max(p[k] - high[k]).max(0.0));
        dot(d, d)
    }

    /// The least squared distance from `p` to a triangle in the box, or `best` where none is nearer.
    fn least(&self, node: usize, p: V3, best: f64) -> f64 {
        let Node { second, of, .. } = &self.nodes[node];
        let Some(second) = *second else {
            return (self.order[of.clone()].iter())
                .fold(best, |best, &t| best.min(self.triangles[t].nearest(p).0));
        };
        let (mut near, mut far) = (
            (self.away(node + 1, p), node + 1),
            (self.away(second, p), second),
        );
        if far.0 < near.0 {
            (near, far) = (far, near);
        }
        [near, far].into_iter().fold(best, |best, (away, node)| {
            if away < best {
                self.least(node, p, best)
            } else {
                best
            }
        })
    }

    /// The first triangle in the box, in the order of the faces, no farther from `p` than `limit` (squared), where it
    /// comes before `found`; else `found`.
    fn first(&self, node: usize, p: V3, limit: f64, found: Option<usize>) -> Option<usize> {
        if self.away(node, p) > limit {
            return found;
        }
        let Node { second, of, .. } = &self.nodes[node];
        let Some(second) = *second else {
            return (self.order[of.clone()].iter().copied())
                .filter(|&t| self.triangles[t].nearest(p).0 <= limit)
                .chain(found)
                .min();
        };
        let found = self.first(node + 1, p, limit, found);
        self.first(second, p, limit, found)
    }

    /// The place on the surface nearest to `p`, how far away it is, and the normal of the triangle it lies on: the
    /// first in the order of the faces where several are equally near.
    fn nearest(&self, p: V3) -> Option<(V3, f64, V3)> {
        if self.nodes.is_empty() {
            return None;
        }
        let least = self.least(0, p, f64::INFINITY).sqrt();
        let limit = least + EQUAL * (least + self.size);
        let triangle = &self.triangles[self.first(0, p, limit * limit, None)?];
        let (square, at) = triangle.nearest(p);
        Some((at, square.sqrt(), triangle.normal))
    }
}

/// Every point of the mesh brought to the nearest place on the surface of `onto` (given in the space of `mesh`),
/// `offset` off it along that surface's normal. A point farther from it than `reach` stays where it is (0: every
/// point is brought).
///
/// The surface is the triangles its faces are cut into as fans from their first corner; those with no area are passed
/// over. Its normal is by the winding, also where the nearest place lies on an edge or a corner: of the triangles
/// equally near, the one of the lowest face, and of its fan the first.
///
/// The normals of every corner whose face moved are made anew from the faces, by their areas. Corners of a point that
/// had one normal have one still, and those that differed, as at a hard edge, stay apart. They point to the side of
/// the faces they pointed to before. Where the faces at a corner have no area any more, it keeps its normal, and a
/// note says so. Bones, weights and UVs stay.
///
/// Refused: a surface without faces or with none that has an area, and a mesh with vertex frames.
pub fn shrinkwrap(
    mesh: &mut EditMesh,
    onto: &EditMesh,
    offset: f32,
    reach: f32,
) -> Result<Vec<String>> {
    if !offset.is_finite() {
        return Err(refuse("The offset of a shrinkwrap must be a number"));
    }
    if !(reach.is_finite() && reach >= 0.0) {
        return Err(refuse(format!(
            "The reach of a shrinkwrap is a number, 0 or above, not {reach}"
        )));
    }
    if !mesh.frame_keys.is_empty() {
        return Err(refuse(format!(
            "The mesh has {}: a shrinkwrap would have to be made for every frame, and it is made for one shape only",
            counted(mesh.frame_keys.len(), "vertex frame", "vertex frames")
        )));
    }
    if onto.faces.is_empty() {
        return Err(refuse(
            "The mesh to wrap onto has no faces: there is no surface to bring the points to",
        ));
    }
    let tree = Tree::new(onto);
    if tree.triangles.is_empty() {
        return Err(refuse(
            "No face of the mesh to wrap onto has an area: there is no surface to bring the points to",
        ));
    }

    let mut now = mesh.clone();
    let (mut brought, mut stayed, mut none) = (0, 0, 0);
    let mut moved: BTreeSet<PointId> = BTreeSet::new();
    for (id, point) in &mut now.points {
        let found = (numbers(&point.at)).then(|| tree.nearest(point.at.map(f64::from)));
        let Some((at, away, normal)) = found.flatten() else {
            none += 1;
            continue;
        };
        if reach > 0.0 && away > f64::from(reach) {
            stayed += 1;
            continue;
        }
        brought += 1;
        let mut new = point.at;
        for k in 0..3 {
            new[k] = held(at[k] + normal[k] * f64::from(offset))?;
        }
        if new != point.at {
            point.at = new;
            moved.insert(*id);
        }
    }
    let flat = lit_anew(mesh, &mut now, &moved);

    let mut notes = vec![format!(
        "{} brought to the surface, and {}",
        counted(brought, "point was", "points were"),
        if stayed == 0 {
            "none stayed out of reach".to_owned()
        } else {
            format!("{stayed} stayed out of reach, farther from it than {reach}")
        }
    )];
    if none > 0 {
        notes.push(format!(
            "{} a position that is not a number and stayed as before",
            counted(none, "point has", "points have")
        ));
    }
    if flat > 0 {
        notes.push(format!(
            "{} the normals from before at some of its corners: the faces there have no area any more",
            counted(flat, "point keeps", "points keep")
        ));
    }
    *mesh = now;
    Ok(notes)
}

/// How far two normals may lie apart, in each of their three numbers, and still be one, as `ops_soft` has it: files
/// hold normals that were rounded apart by less.
const ONE_NORMAL: f32 = 1e-3;

/// The corners at one point in groups of one normal: the place of each corner's group in the list.
fn alike(normals: &[[f32; 3]]) -> Vec<usize> {
    // Those that are the same to the bit first, so that only different ones are compared with each other.
    let mut each: Vec<([u32; 3], [f32; 3])> =
        normals.iter().map(|n| (n.map(f32::to_bits), *n)).collect();
    each.sort_unstable_by_key(|n| n.0);
    each.dedup_by_key(|n| n.0);
    let mut group: Vec<usize> = (0..each.len()).collect();
    for i in 0..each.len() {
        for j in 0..i {
            let near = (0..3).all(|k| (each[i].1[k] - each[j].1[k]).abs() <= ONE_NORMAL);
            let (keep, gone) = (group[j], group[i]);
            if near && keep != gone {
                (group.iter_mut().filter(|g| **g == gone)).for_each(|g| *g = keep);
            }
        }
    }
    (normals.iter())
        .map(|n| {
            let place = each.binary_search_by_key(&n.map(f32::to_bits), |e| e.0);
            place.map_or(0, |i| group[i])
        })
        .collect()
}

/// The normals made anew in `now` wherever a face at the corner has one of the `moved` points; `was` is the mesh
/// before. Answers how many points keep a normal because the faces there have no area.
fn lit_anew(was: &EditMesh, now: &mut EditMesh, moved: &BTreeSet<PointId>) -> usize {
    let areas = |mesh: &EditMesh| -> BTreeMap<FaceId, V3> {
        let of = |f: &Face| area_normal(&positions(mesh, f, None));
        mesh.faces.iter().map(|(id, f)| (*id, of(f))).collect()
    };
    let touched: BTreeSet<FaceId> = (was.faces.iter())
        .filter(|(_, f)| f.corners.iter().any(|c| moved.contains(&c.point)))
        .map(|(id, _)| *id)
        .collect();
    if touched.is_empty() {
        return 0;
    }
    let (before, after) = (areas(was), areas(now));
    let sign = topo::sign(was);
    let mut flat = 0;
    for corners in topo::corners_at(was).into_values() {
        if !corners.iter().any(|(face, _)| touched.contains(face)) {
            continue;
        }
        let normals: Vec<[f32; 3]> = (corners.iter())
            .filter_map(|(face, at)| Some(was.faces.get(face)?.corners.get(*at)?.normal))
            .collect();
        let group = alike(&normals);
        let each: BTreeSet<usize> = group.iter().copied().collect();
        let mut kept = false;
        for of in each {
            let own = || (corners.iter().zip(&normals).zip(&group)).filter(|(_, g)| **g == of);
            if !own().any(|((c, _), _)| touched.contains(&c.0)) {
                continue;
            }
            let sum = |areas: &BTreeMap<FaceId, V3>| {
                own().fold([0.0; 3], |sum: V3, ((c, _), _)| {
                    let n = areas.get(&c.0).copied().unwrap_or_default();
                    [0, 1, 2].map(|k| sum[k] + n[k])
                })
            };
            // Which side of their faces these corners looked to: asked of each group, since a part of a mesh may be
            // inside out while another is not.
            let agrees: f64 = own()
                .map(|((_, n), _)| dot(sum(&before), n.map(f64::from)))
                .sum();
            let side = if agrees > 0.0 {
                1.0
            } else if agrees < 0.0 {
                -1.0
            } else {
                sign
            };
            let Some(new) = unit(sum(&after).map(|x| x * side)) else {
                kept = true;
                continue;
            };
            for (((face, at), _), _) in own() {
                let corner = (now.faces.get_mut(face)).and_then(|f| f.corners.get_mut(*at));
                if let Some(corner) = corner {
                    corner.normal = new;
                }
            }
        }
        flat += usize::from(kept);
    }
    flat
}

#[cfg(test)]
#[path = "stack_bend_tests.rs"]
mod tests;
