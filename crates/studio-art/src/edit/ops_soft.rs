//! Soft editing (points near the chosen ones move along by less) and edges made hard or soft.
//!
//! Both walk the mesh in the order of its ids and use no function whose last bit may differ from one PC to the next
//! (square roots, but no sines), so a step made again gives the same mesh to the bit. Both work on a copy that takes
//! the mesh's place only when all of the edit was made.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::ops::{Falloff, How, Op, Outcome};
use super::ops_shape::{area_normal, positions, unit};
use super::topo::{self, Edge, Side, edge};
use super::{Corner, EditMesh, FaceId, PointId, held, refuse};
use crate::error::Result;

type V3 = [f64; 3];
type M3 = [V3; 3];

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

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

fn squared(a: V3, b: V3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    dot(d, d)
}

/// Where a point lies; `None` for one whose position is no number, which has no distance to anything.
fn place(mesh: &EditMesh, id: PointId) -> Option<V3> {
    let at = mesh.points.get(&id)?.at;
    at.iter().all(|x| x.is_finite()).then(|| at.map(f64::from))
}

// Soft

/// How much of the move a point `d` away gets: all of it at 0, nothing at `radius` and past it, whatever the falloff.
fn share(falloff: Falloff, d: f64, radius: f64) -> f64 {
    if d.is_nan() || d >= radius {
        return 0.0;
    }
    let (u, t) = (d / radius, 1.0 - d / radius);
    match falloff {
        Falloff::Smooth => t * t * (3.0 - 2.0 * t),
        Falloff::Linear => t,
        Falloff::Sharp => t * t,
        Falloff::Round => (1.0 - u * u).sqrt(),
        Falloff::Even => 1.0,
    }
}

/// How fast [`share`] changes as `d / radius` grows, for a point in reach: never above 0, since the share falls.
fn steepness(falloff: Falloff, d: f64, radius: f64) -> f64 {
    let (u, t) = (d / radius, 1.0 - d / radius);
    match falloff {
        Falloff::Smooth => -6.0 * t * u,
        Falloff::Linear => -1.0,
        Falloff::Sharp => -2.0 * t,
        Falloff::Round => -u / (1.0 - u * u).sqrt(),
        Falloff::Even => 0.0,
    }
}

/// A point in reach of the chosen ones: how far away it is, and the place it is reached from.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reached {
    d: f64,
    from: V3,
}

impl Reached {
    /// How the share changes in space at `p`, the place of this point: it grows towards where the point is reached
    /// from. Nothing where the two are one place.
    fn slope(&self, falloff: Falloff, p: V3, radius: f64) -> V3 {
        let way = [0, 1, 2].map(|k| p[k] - self.from[k]);
        let long = dot(way, way).sqrt();
        if long > 0.0 {
            let by = steepness(falloff, self.d, radius) / radius;
            way.map(|x| by * (x / long))
        } else {
            [0.0; 3]
        }
    }
}

/// A chosen point and where it lies.
type Chosen = (V3, PointId);

/// Places sorted so that the nearest of them is found without asking each: the middle one along an axis, those below
/// it before and those above it after, each half sorted the same way along the next axis.
fn sort_places(at: &mut [Chosen], axis: usize) {
    if at.len() < 2 {
        return;
    }
    let mid = at.len() / 2;
    at.select_nth_unstable_by(mid, |a, b| a.0[axis].total_cmp(&b.0[axis]));
    let (below, rest) = at.split_at_mut(mid);
    sort_places(below, (axis + 1) % 3);
    sort_places(&mut rest[1..], (axis + 1) % 3);
}

/// The place of [`sort_places`] nearest to `p`, with its squared distance, where it is nearer than `best`; else
/// `best`. Of places equally near it is the one of the lowest id.
fn nearest(
    at: &[Chosen],
    axis: usize,
    p: V3,
    best: Option<(f64, Chosen)>,
) -> Option<(f64, Chosen)> {
    if at.is_empty() {
        return best;
    }
    let mid = at.len() / 2;
    let (below, above) = (&at[..mid], &at[mid + 1..]);
    let off = p[axis] - at[mid].0[axis];
    let (near, far) = if off < 0.0 {
        (below, above)
    } else {
        (above, below)
    };
    let here = (squared(at[mid].0, p), at[mid]);
    let best = match best {
        Some(b) if b.0 < here.0 || (b.0 == here.0 && b.1.1 < here.1.1) => b,
        _ => here,
    };
    let next = (axis + 1) % 3;
    let best = nearest(near, next, p, Some(best));
    // One exactly as near may lie on the far side with a lower id.
    if best.is_none_or(|b| off * off <= b.0) {
        nearest(far, next, p, best)
    } else {
        best
    }
}

/// How far each point nearer than `radius` lies from the nearest chosen one, in a straight line.
fn straight(mesh: &EditMesh, points: &[PointId], radius: f64) -> BTreeMap<PointId, Reached> {
    let mut chosen: Vec<Chosen> = (points.iter())
        .filter_map(|id| Some((place(mesh, *id)?, *id)))
        .collect();
    sort_places(&mut chosen, 0);
    (mesh.points.keys())
        .filter_map(|id| {
            let (square, (from, _)) = nearest(&chosen, 0, place(mesh, *id)?, None)?;
            let d = square.sqrt();
            (d < radius).then_some((*id, Reached { d, from }))
        })
        .collect()
}

/// How far each point is from the nearest chosen one along the edges of the mesh, where that is less than `radius`.
/// Each is reached from the point before it on the shortest way; of ways equally short, by that point's lowest id.
fn along_edges(mesh: &EditMesh, points: &[PointId], radius: f64) -> BTreeMap<PointId, Reached> {
    let mut beside: BTreeMap<PointId, Vec<(PointId, f64)>> = BTreeMap::new();
    for (a, b) in topo::edges(mesh).into_keys() {
        if let (Some(p), Some(q)) = (place(mesh, a), place(mesh, b)) {
            let long = squared(p, q).sqrt();
            beside.entry(a).or_default().push((b, long));
            beside.entry(b).or_default().push((a, long));
        }
    }
    let mut done: BTreeMap<PointId, Reached> = BTreeMap::new();
    // The distance, the point, and the one it is reached from. Distances are never below 0, and the bits of such
    // numbers sort as the numbers do.
    let mut open: BinaryHeap<Reverse<(u64, PointId, PointId)>> = (points.iter())
        .filter(|id| radius > 0.0 && place(mesh, **id).is_some())
        .map(|id| Reverse((0f64.to_bits(), *id, *id)))
        .collect();
    while let Some(Reverse((bits, id, before))) = open.pop() {
        if done.contains_key(&id) {
            continue;
        }
        let Some(from) = place(mesh, before) else {
            continue;
        };
        let d = f64::from_bits(bits);
        done.insert(id, Reached { d, from });
        for &(next, long) in beside.get(&id).into_iter().flatten() {
            if d + long < radius && !done.contains_key(&next) {
                // An edge of no length has no direction: the way goes on as it came.
                let last = if long > 0.0 { id } else { before };
                open.push(Reverse(((d + long).to_bits(), next, last)));
            }
        }
    }
    done
}

/// The part of a move that a point gets by its share: for a point at `p`, `p + share * (M p - p)`.
struct Partly {
    /// The turning part of the move, and what it adds, as given.
    l: M3,
    add: V3,
    share: f64,
    /// How the share changes in space at the point ([`Reached::slope`]).
    slope: V3,
}

impl Partly {
    fn new(m: &[[f64; 4]; 3], share: f64, slope: V3) -> Self {
        Self {
            l: m.map(|row| [row[0], row[1], row[2]]),
            add: m.map(|row| row[3]),
            share,
            slope,
        }
    }

    /// How far the whole move would take a point at `p`: nothing along an axis it leaves alone, and nothing for a
    /// position that is no number.
    fn whole(&self, p: [f32; 3]) -> V3 {
        if p.iter().any(|x| !x.is_finite()) {
            return [0.0; 3];
        }
        let from = p.map(f64::from);
        [0, 1, 2].map(|k| dot(self.l[k], from) + self.add[k] - from[k])
    }

    /// An axis the move leaves alone keeps its bits, and a position that is no number stays.
    fn point(&self, p: [f32; 3]) -> Result<[f32; 3]> {
        if p.iter().any(|x| !x.is_finite()) {
            return Ok(p);
        }
        let by = self.whole(p);
        let mut now = p;
        for k in 0..3 {
            if self.l[k] != IDENTITY[k] || self.add[k] != 0.0 {
                now[k] = held(f64::from(p[k]) + self.share * by[k])?;
            }
        }
        Ok(now)
    }

    /// What the normals of a point at `p` turn by: the cofactors of the map the surface there goes through, which is
    /// `1 + share * (L - 1)` for the point's own part of the move, and `whole move * slope` for its neighbours going
    /// farther or less far than it does. `None` where that map changes nothing.
    ///
    /// The cofactors turn a normal as the winding of its face turns, also where the surface is pushed through itself.
    fn turn(&self, p: [f32; 3]) -> Option<M3> {
        let by = self.whole(p);
        let map: M3 = [0, 1, 2].map(|r| {
            [0, 1, 2].map(|k| {
                let still = IDENTITY[r][k];
                still + self.share * (self.l[r][k] - still) + by[r] * self.slope[k]
            })
        });
        (map != IDENTITY).then(|| {
            [
                cross(map[1], map[2]),
                cross(map[2], map[0]),
                cross(map[0], map[1]),
            ]
        })
    }
}

/// The normal `n` turned by the cofactors `turn`, of length 1. One that has no direction then, or is no number, stays.
fn turned(n: [f32; 3], turn: Option<&M3>) -> [f32; 3] {
    turn.and_then(|turn| unit(turn.map(|row| dot(row, n.map(f64::from)))))
        .unwrap_or(n)
}

/// The chosen points moved by `m` exactly as [`Op::Transform`] moves them, and every other point nearer to one of
/// them than `radius` moved along by the share its distance gives it: from `p` to `p + share * (M p - p)`. A point
/// exactly at the radius does not move, by any falloff.
///
/// A turn is shared out the same way: each point goes its share of the straight line to where the whole turn would
/// put it, not its share of the angle. That needs no sine, so it is the same to the bit on every PC; the price is
/// that a wide turn draws the points between in towards its axis (halfway of a half turn, onto it).
///
/// Distances are taken in the mesh as it is, before the move, and each vertex frame moves the same points by the
/// same shares from where they lie in it. UVs, bones, weights and places in the file stay.
///
/// The normals at a point that moves all the way turn as `Op::Transform` turns them. At one that moves partly they
/// turn with the slope the edit makes there: by the point's own part of the move, and by how the share falls away
/// from the nearest chosen point. Normals that differ at a point, as at a hard edge, turn alike and stay apart. A
/// note says so when any turned.
///
/// With `joined`, distances run along the edges: two parts that only touch or lie close are not joined. The slope is
/// then the one along the way taken, from the point before on the shortest way.
pub(super) fn soft(
    mesh: &mut EditMesh,
    points: &[PointId],
    m: &[[f64; 4]; 3],
    radius: f32,
    falloff: Falloff,
    joined: bool,
) -> Result<Outcome> {
    if !(radius.is_finite() && radius >= 0.0) {
        return Err(refuse("The radius of a soft edit is a number, 0 or above"));
    }
    // `how` only names the step: it changes no number.
    let whole = |points: Vec<PointId>| Op::Transform {
        points,
        m: *m,
        how: How::Move,
    };
    let mut now = mesh.clone();
    // This refuses what `Op::Transform` refuses: no points, one that is gone, a number that is none, a mirroring.
    whole(points.to_vec()).on(&mut now)?;

    let reach = f64::from(radius);
    let away = if joined {
        along_edges(mesh, points, reach)
    } else {
        straight(mesh, points, reach)
    };
    let chosen: BTreeSet<PointId> = points.iter().copied().collect();
    let shares: BTreeMap<PointId, (f64, Reached)> = (away.into_iter())
        .filter(|(id, _)| !chosen.contains(id))
        .map(|(id, r)| (id, (share(falloff, r.d, reach), r)))
        .filter(|(_, (share, _))| *share > 0.0)
        .collect();

    // A point that moves all the way moves as the chosen ones do, to the bit.
    let along: Vec<PointId> = (shares.iter())
        .filter(|(_, (share, _))| *share >= 1.0)
        .map(|(id, _)| *id)
        .collect();
    if !along.is_empty() {
        whole(along).on(&mut now)?;
    }
    // What the normals of each partly moved point turn by, in the mesh as it is and in each vertex frame.
    let mut turns: BTreeMap<PointId, (Option<M3>, Vec<Option<M3>>)> = BTreeMap::new();
    for (id, (share, reached)) in shares.iter().filter(|(_, (share, _))| *share < 1.0) {
        let (Some(p), Some(point)) = (place(mesh, *id), now.points.get_mut(id)) else {
            continue;
        };
        let part = Partly::new(m, *share, reached.slope(falloff, p, reach));
        let frames = point.frames.iter().map(|f| part.turn(*f)).collect();
        turns.insert(*id, (part.turn(point.at), frames));
        point.at = part.point(point.at)?;
        for frame in &mut point.frames {
            *frame = part.point(*frame)?;
        }
    }
    let mut lit = false;
    for corner in now.faces.values_mut().flat_map(|f| &mut f.corners) {
        let Some((base, frames)) = turns.get(&corner.point) else {
            continue;
        };
        let own = std::iter::once((&mut corner.normal, base));
        for (n, turn) in own.chain(corner.frame_normals.iter_mut().zip(frames)) {
            let new = turned(*n, turn.as_ref());
            lit |= (0..3).any(|k| new[k] != n[k] && !n[k].is_nan());
            *n = new;
        }
    }

    let mut notes = Vec::new();
    if lit {
        notes.push("The normals on the slope between were turned with it".to_owned());
    }
    if shares.is_empty() {
        notes.push(if joined {
            format!(
                "No other point is reached along the edges within {radius}: only the selected points moved"
            )
        } else {
            format!("No other point lies within {radius}: only the selected points moved")
        });
    }
    *mesh = now;
    Ok(Outcome {
        points: points.iter().copied().chain(shares.into_keys()).collect(),
        faces: Vec::new(),
        notes,
    })
}

// Hard and soft edges

/// How far two normals may lie apart, in each of their three numbers, and still be one: about a twentieth of a
/// degree, which no light shows. Files hold normals that were rounded apart by less.
const ONE_NORMAL: f32 = 1e-3;

/// Whether two corners have one normal, in the mesh as it is and in every vertex frame, to within `slack`.
fn one_normal(a: &Corner, b: &Corner, slack: f32) -> bool {
    let near = |a: &[f32; 3], b: &[f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= slack);
    near(&a.normal, &b.normal)
        && (a.frame_normals.iter().zip(&b.frame_normals)).all(|(a, b)| near(a, b))
}

/// An edge two faces share, at one of its ends: the corners on either side, as their places among the point's.
#[derive(Clone, Copy)]
struct Link {
    edge: Edge,
    a: usize,
    b: usize,
}

/// The corners at one point and the edges that join them there.
struct Around<'a> {
    mesh: &'a EditMesh,
    point: PointId,
    /// The face of each corner and its place in it, in order.
    corners: &'a [(FaceId, usize)],
    /// In the order of the edges. Each corner has two edges, so each is in two links at most.
    links: Vec<Link>,
}

impl<'a> Around<'a> {
    fn new(
        mesh: &'a EditMesh,
        edges: &BTreeMap<Edge, Vec<Side>>,
        point: PointId,
        corners: &'a [(FaceId, usize)],
    ) -> Self {
        let mut here: BTreeSet<Edge> = BTreeSet::new();
        for (face, at) in corners {
            let c = &mesh.faces[face].corners;
            here.insert(edge(point, c[(at + 1) % c.len()].point));
            here.insert(edge(point, c[(at + c.len() - 1) % c.len()].point));
        }
        let corner = |side: &Side| {
            let c = &mesh.faces[&side.face].corners;
            let at = if c[side.at].point == point {
                side.at
            } else {
                (side.at + 1) % c.len()
            };
            corners.binary_search(&(side.face, at)).ok()
        };
        let links = (here.into_iter())
            .filter_map(|e| match edges.get(&e).map(Vec::as_slice) {
                // An open edge joins nothing, and one that more faces meet at is a border to each of them.
                Some([x, y]) => Some(Link {
                    edge: e,
                    a: corner(x)?,
                    b: corner(y)?,
                }),
                _ => None,
            })
            .collect();
        Self {
            mesh,
            point,
            corners,
            links,
        }
    }

    fn corner(&self, i: usize) -> &'a Corner {
        let (face, at) = self.corners[i];
        &self.mesh.faces[&face].corners[at]
    }

    fn alike(&self, link: &Link, slack: f32) -> bool {
        one_normal(self.corner(link.a), self.corner(link.b), slack)
    }

    /// For each corner the group it is in, when every edge but those in `borders` joins its two sides.
    fn groups(&self, borders: &BTreeSet<Edge>) -> Vec<usize> {
        let mut group: Vec<usize> = (0..self.corners.len()).collect();
        for link in self.links.iter().filter(|l| !borders.contains(&l.edge)) {
            let (keep, gone) = (group[link.a], group[link.b]);
            group
                .iter_mut()
                .filter(|g| **g == gone)
                .for_each(|g| *g = keep);
        }
        group
    }

    /// The edge of a group that carries on straightest from `hard`, which both begins and ends that group: the
    /// first of those that do so equally.
    fn onward(
        &self,
        hard: Edge,
        borders: &BTreeSet<Edge>,
        group: &[usize],
        of: usize,
    ) -> Option<Edge> {
        let way = |e: Edge| {
            let far = if e.0 == self.point { e.1 } else { e.0 };
            let (from, to) = (place(self.mesh, self.point)?, place(self.mesh, far)?);
            let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
            let long = dot(d, d).sqrt();
            (long > 0.0).then(|| d.map(|x| x / long))
        };
        let from = way(hard);
        let bend = |e: Edge| match (from, way(e)) {
            (Some(a), Some(b)) => dot(a, b),
            _ => 2.0,
        };
        (self.links.iter())
            .filter(|l| group[l.a] == of && !borders.contains(&l.edge))
            .map(|l| (bend(l.edge), l.edge))
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, e)| e)
    }

    /// One normal for all of a group: that of its faces by their areas, as [`Op::Normals`] makes a smooth one.
    /// `None` where they have no area or cancel, and the corners keep their own.
    fn normal(
        &self,
        group: &[usize],
        of: usize,
        sign: f64,
        frame: Option<usize>,
    ) -> Option<[f32; 3]> {
        let mut sum = [0f64; 3];
        for (i, _) in group.iter().enumerate().filter(|(_, g)| **g == of) {
            let face = &self.mesh.faces[&self.corners[i].0];
            let n = area_normal(&positions(self.mesh, face, frame));
            (0..3).for_each(|k| sum[k] += n[k] * sign);
        }
        unit(sum)
    }
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The edges made hard (the light breaks at them) or soft (it runs on across them), by the normals of the corners at
/// both ends of each. No point, UV, weight or place in the file changes, as with [`Op::Normals`]: where two corners
/// shared a vertex of the file and no longer agree, the bake writes two.
///
/// The corners around a point fall into groups, which end at open edges, at edges of three faces or more, and at
/// hard edges: those whose two sides have different normals now, and those made hard here. Each group beside a
/// changed edge gets one normal, that of its faces by their areas; other groups keep theirs. Made soft, the groups on
/// the two sides are one.
///
/// Where a single hard edge ends inside a smooth surface, its two sides are one group round the other way, and
/// nothing would show. The group is then divided there, at that point only, along the edge that carries on
/// straightest; a note says so. Making the edge soft again joins the two halves.
///
/// Refused: an edge the mesh does not have, one that more than two faces meet at, and a selection of nothing but open
/// edges, which have no other side. Open edges among others are passed over with a note.
pub(super) fn edges(mesh: &mut EditMesh, edges: &[[PointId; 2]], hard: bool) -> Result<Outcome> {
    if edges.is_empty() {
        return Err(refuse("Nothing is selected for this edit"));
    }
    let word = if hard { "hard" } else { "soft" };
    let sides = topo::edges(mesh);
    let mut asked: BTreeSet<Edge> = BTreeSet::new();
    let mut open: BTreeSet<Edge> = BTreeSet::new();
    for &[a, b] in edges {
        let key = edge(a, b);
        match sides.get(&key).map(Vec::as_slice) {
            None => {
                return Err(refuse(format!(
                    "Points {a} and {b} share no edge to make {word}"
                )));
            }
            Some([_]) => open.insert(key),
            Some([_, _]) => asked.insert(key),
            Some(more) => {
                return Err(refuse(format!(
                    "{} faces meet at the edge between points {a} and {b}: only an edge of two faces can be made {word}",
                    more.len()
                )));
            }
        };
    }
    if asked.is_empty() {
        return Err(refuse(format!(
            "Only open edges are selected, with a face on one side: there is nothing across them to make {word}"
        )));
    }

    let sign = topo::sign(mesh);
    let corners = topo::corners_at(mesh);
    let ends: BTreeSet<PointId> = asked.iter().flat_map(|e| [e.0, e.1]).collect();
    let mut now = mesh.clone();
    let mut changed: BTreeSet<Edge> = BTreeSet::new();
    let mut divided: BTreeSet<PointId> = BTreeSet::new();
    for &point in &ends {
        let around = Around::new(mesh, &sides, point, &corners[&point]);
        let new: Vec<Link> = (around.links.iter().copied())
            .filter(|l| asked.contains(&l.edge))
            .filter(|l| {
                if hard {
                    around.alike(l, ONE_NORMAL)
                } else {
                    !around.alike(l, 0.0)
                }
            })
            .collect();
        if new.is_empty() {
            continue;
        }
        changed.extend(new.iter().map(|l| l.edge));
        let mut borders: BTreeSet<Edge> = (around.links.iter())
            .filter(|l| {
                if asked.contains(&l.edge) {
                    hard
                } else {
                    !around.alike(l, ONE_NORMAL)
                }
            })
            .map(|l| l.edge)
            .collect();
        let mut group = around.groups(&borders);
        if hard {
            for link in around.links.iter().filter(|l| asked.contains(&l.edge)) {
                let of = group[link.a];
                if of != group[link.b] {
                    continue;
                }
                if let Some(cut) = around.onward(link.edge, &borders, &group, of) {
                    borders.insert(cut);
                    group = around.groups(&borders);
                    divided.insert(point);
                }
            }
        }
        let touched: BTreeSet<usize> = new.iter().flat_map(|l| [group[l.a], group[l.b]]).collect();
        for of in touched {
            let base = around.normal(&group, of, sign, None);
            let frames: Vec<Option<[f32; 3]>> = (0..mesh.frame_keys.len())
                .map(|f| around.normal(&group, of, sign, Some(f)))
                .collect();
            for (i, _) in group.iter().enumerate().filter(|(_, g)| **g == of) {
                let (face, at) = around.corners[i];
                let Some(face) = now.faces.get_mut(&face) else {
                    continue;
                };
                let corner = &mut face.corners[at];
                if let Some(n) = base {
                    corner.normal = n;
                }
                for (own, n) in corner.frame_normals.iter_mut().zip(&frames) {
                    if let Some(n) = n {
                        *own = *n;
                    }
                }
            }
        }
    }

    let mut notes = Vec::new();
    if !open.is_empty() {
        notes.push(format!(
            "{} left as before: a face lies on one side only",
            counted(open.len(), "open edge was", "open edges were")
        ));
    }
    let already = asked.len() - changed.len();
    if already > 0 {
        notes.push(format!(
            "{} already {word}",
            counted(already, "edge was", "edges were")
        ));
    }
    // Two sides that lie in one plane have one normal however they are grouped; two that face away from each other,
    // or have no area, have none to share.
    let mut unshown: BTreeSet<Edge> = BTreeSet::new();
    for &point in &ends {
        let around = Around::new(&now, &sides, point, &corners[&point]);
        unshown.extend(
            (around.links.iter())
                .filter(|l| changed.contains(&l.edge) && around.alike(l, ONE_NORMAL) == hard)
                .map(|l| l.edge),
        );
    }
    if !unshown.is_empty() {
        let which = counted(unshown.len(), "edge does", "edges do");
        notes.push(if hard {
            format!(
                "{which} not show as hard at every end: the faces on both sides look the same way there"
            )
        } else {
            format!(
                "{which} not show as soft at every end: the faces there have no direction in common"
            )
        });
    }
    if !divided.is_empty() {
        let list: Vec<String> = divided.iter().map(u32::to_string).collect();
        notes.push(format!(
            "The hard edge ends inside a smooth surface at {} {}: there the light also breaks at the edge that \
             carries on straightest",
            if list.len() == 1 { "point" } else { "points" },
            list.join(", ")
        ));
    }
    *mesh = now;
    Ok(Outcome {
        points: ends.into_iter().collect(),
        faces: Vec::new(),
        notes,
    })
}

#[cfg(test)]
#[path = "ops_soft_tests.rs"]
mod tests;
