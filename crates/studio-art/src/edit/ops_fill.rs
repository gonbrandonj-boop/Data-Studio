//! The edits that close, join and take apart: inset, fill, a face through points, bridge, dissolve, split, mirror.
//!
//! Each walks the mesh in the order of its ids and uses no function whose last bit may differ from one PC to the
//! next (square roots, but no sines), so a step made again gives the same mesh to the bit.

use std::collections::{BTreeMap, BTreeSet};

use super::ops::Outcome;
use super::ops_shape::{area_normal, chosen_faces, positions};
use super::topo::{self, Edge, Side, edge};
use super::{Corner, EditMesh, Face, FaceId, Kind, NO_PLACE, Point, PointId, held, refuse};
use crate::error::{FormatError, Result};

type V3 = [f64; 3];
type Edges = BTreeMap<Edge, Vec<Side>>;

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

/// A vector's direction and its length; `None` for one with no length.
fn direction(v: V3) -> Option<(V3, f64)> {
    let length = dot(v, v).sqrt();
    (length.is_finite() && length > 0.0).then(|| (v.map(|x| x / length), length))
}

fn wide(at: &[[f32; 3]]) -> Vec<V3> {
    at.iter().map(|p| p.map(f64::from)).collect()
}

/// Ids as a sentence lists them: "1, 2 and 3".
pub(super) fn list(ids: impl IntoIterator<Item = u32>) -> String {
    let words: Vec<String> = ids.into_iter().map(|id| id.to_string()).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

fn nothing_chosen() -> FormatError {
    refuse("Nothing is selected for this edit")
}

/// An edit made on a copy that takes the mesh's place only when all of it was made: some refusals are known only
/// once the new faces are there, and a refused edit changes nothing.
fn all_or_nothing(
    mesh: &mut EditMesh,
    edit: impl FnOnce(&mut EditMesh) -> Result<Outcome>,
) -> Result<Outcome> {
    let mut copy = mesh.clone();
    let out = edit(&mut copy)?;
    *mesh = copy;
    Ok(out)
}

pub(super) fn inset(
    mesh: &mut EditMesh,
    faces: &[FaceId],
    by: f32,
    depth: f32,
    each: bool,
) -> Result<Outcome> {
    all_or_nothing(mesh, |m| inset_on(m, faces, by, depth, each))
}

pub(super) fn fill(mesh: &mut EditMesh, edges: &[[PointId; 2]]) -> Result<Outcome> {
    all_or_nothing(mesh, |m| fill_on(m, edges))
}

pub(super) fn face(mesh: &mut EditMesh, points: &[PointId]) -> Result<Outcome> {
    all_or_nothing(mesh, |m| face_on(m, points))
}

pub(super) fn bridge(mesh: &mut EditMesh, edges: &[[PointId; 2]], twist: i32) -> Result<Outcome> {
    all_or_nothing(mesh, |m| bridge_on(m, edges, twist))
}

pub(super) fn dissolve_points(mesh: &mut EditMesh, points: &[PointId]) -> Result<Outcome> {
    all_or_nothing(mesh, |m| dissolve_points_on(m, points))
}

pub(super) fn dissolve_edges(mesh: &mut EditMesh, edges: &[[PointId; 2]]) -> Result<Outcome> {
    all_or_nothing(mesh, |m| dissolve_edges_on(m, edges))
}

pub(super) fn dissolve_faces(mesh: &mut EditMesh, faces: &[FaceId]) -> Result<Outcome> {
    all_or_nothing(mesh, |m| dissolve_faces_on(m, faces))
}

pub(super) fn split(mesh: &mut EditMesh, faces: &[FaceId]) -> Result<Outcome> {
    all_or_nothing(mesh, |m| split_on(m, faces))
}

pub(super) fn mirror(
    mesh: &mut EditMesh,
    faces: &[FaceId],
    axis: u8,
    at: f32,
    copy: bool,
    weld: f32,
) -> Result<Outcome> {
    all_or_nothing(mesh, |m| mirror_on(m, faces, axis, at, copy, weld))
}

fn numbers(values: &[f32]) -> Result<()> {
    if values.iter().all(|x| x.is_finite()) {
        Ok(())
    } else {
        Err(refuse("Every number of the edit must be a number"))
    }
}

/// The face settled for the file's triangles ([`topo::settled`]), with a note where it had to be cut. One that no
/// triangles can cover is refused: it has no area or its outline crosses itself.
fn settle(mesh: &mut EditMesh, id: FaceId, notes: &mut Vec<String>) -> Result<Vec<FaceId>> {
    let points = list(mesh.face(id)?.corners.iter().map(|c| c.point));
    let whole = area_normal(&positions(mesh, mesh.face(id)?, None));
    let made = topo::settled(mesh, id)?;
    for part in &made {
        // Each piece must wind as the outline does too: of an outline that crosses itself, the last triangle left
        // may have area and lie the other way up.
        let face = mesh.face(*part)?;
        let same = dot(area_normal(&positions(mesh, face, None)), whole) > 0.0;
        if !same || !topo::fans(mesh, face) {
            return Err(refuse(format!(
                "The face through points {points} would have no area, or its outline would cross itself: nothing \
                 was made"
            )));
        }
    }
    if made.len() > 1 {
        notes.push(format!(
            "Face {id} was cut into {} triangles so that the file can hold it",
            made.len()
        ));
    }
    Ok(made)
}

/// The chosen edges, each once, every one of them an edge of the mesh.
fn chosen_edges(mesh: &EditMesh, map: &Edges, edges: &[[PointId; 2]]) -> Result<BTreeSet<Edge>> {
    if edges.is_empty() {
        return Err(nothing_chosen());
    }
    for &[a, b] in edges {
        mesh.point(a)?;
        mesh.point(b)?;
        if !map.contains_key(&edge(a, b)) {
            return Err(refuse(format!("Points {a} and {b} share no edge")));
        }
    }
    Ok(edges.iter().map(|&[a, b]| edge(a, b)).collect())
}

/// The faces in groups, two in one group when a run of `links` joins them; the groups in the order of their lowest
/// face.
fn groups(
    faces: &BTreeSet<FaceId>,
    links: impl IntoIterator<Item = (FaceId, FaceId)>,
) -> Vec<BTreeSet<FaceId>> {
    let mut next: BTreeMap<FaceId, Vec<FaceId>> = BTreeMap::new();
    for (a, b) in links {
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    let mut seen: BTreeSet<FaceId> = BTreeSet::new();
    let mut out = Vec::new();
    for id in faces {
        if !seen.insert(*id) {
            continue;
        }
        let mut group = BTreeSet::from([*id]);
        let mut open = vec![*id];
        while let Some(at) = open.pop() {
            for other in next.get(&at).into_iter().flatten() {
                if seen.insert(*other) {
                    group.insert(*other);
                    open.push(*other);
                }
            }
        }
        out.push(group);
    }
    out
}

/// The pairs of `faces` that share an edge.
fn joined(map: &Edges, faces: &BTreeSet<FaceId>) -> Vec<(FaceId, FaceId)> {
    let mut out = Vec::new();
    for sides in map.values() {
        let mut ours = sides.iter().filter(|s| faces.contains(&s.face));
        if let Some(first) = ours.next() {
            out.extend(ours.map(|s| (first.face, s.face)));
        }
    }
    out
}

/// The two sides of an edge that is to go: exactly two faces, walking it each its own way.
fn two_sides(at: Edge, sides: &[Side]) -> Result<(Side, Side)> {
    let (a, b) = at;
    match sides {
        [one, two] if one.face == two.face => Err(refuse(format!(
            "The edge between points {a} and {b} has face {} on both sides: it cannot go",
            one.face
        ))),
        [one, two] if one.forward == two.forward => Err(refuse(format!(
            "Faces {} and {} are wound against each other at the edge between points {a} and {b}: flip one first",
            one.face, two.face
        ))),
        [one, two] => Ok((*one, *two)),
        [] | [_] => Err(refuse(format!(
            "The edge between points {a} and {b} is open: it has one face, and needs two to go"
        ))),
        _ => Err(refuse(format!(
            "The surface forks at the edge between points {a} and {b}: faces {} meet there",
            list(sides.iter().map(|s| s.face))
        ))),
    }
}

// Inset.

/// A place as shares of a face's corners, each by its place in the face, the shares adding up to 1.
type Shares = Vec<(usize, f64)>;

/// A turn as the cosine and sine of its angle.
type Turn = (f64, f64);

fn turned(a: Turn, b: Turn) -> Turn {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

/// Below this sine two edges count as one line.
const STRAIGHT: f64 = 1e-4;

/// A face's corner as the inset sees it: which way its two edges leave it, and the angle between them inside the
/// face, from the edge that leaves it to the edge that comes to it.
struct Wedge {
    at: Vec<V3>,
    k: usize,
    normal: V3,
    next: (V3, f64),
    prev: (V3, f64),
    angle: Turn,
}

impl Wedge {
    /// `None` where an edge has no length.
    fn new(at: Vec<V3>, k: usize, normal: V3) -> Option<Self> {
        let n = at.len();
        let next = direction(sub(at[(k + 1) % n], at[k]))?;
        let prev = direction(sub(at[(k + n - 1) % n], at[k]))?;
        let side = cross(next.0, prev.0);
        let sine = dot(side, side).sqrt();
        let sine = if dot(side, normal) < 0.0 { -sine } else { sine };
        Some(Self {
            angle: (dot(next.0, prev.0), sine),
            at,
            k,
            normal,
            next,
            prev,
        })
    }

    /// Half the angle, which lies between 0 and a half turn.
    fn half(&self) -> Turn {
        let (cos, sin) = self.angle;
        if cos < 0.0 {
            let half = ((1.0 - cos) / 2.0).max(0.0).sqrt();
            (sin / (2.0 * half), half)
        } else {
            let half = ((1.0 + cos) / 2.0).max(0.0).sqrt();
            let sine = sin.abs() / (2.0 * half);
            (if sin < 0.0 { -half } else { half }, sine)
        }
    }

    /// Whether a direction `to` past the edge that leaves the corner still points into this face.
    fn holds(&self, to: Turn) -> bool {
        let (cos, sin) = self.angle;
        sin <= 0.0 || sin * to.0 - cos * to.1 >= -1e-12
    }

    /// The place `far` from the corner in the direction `to`, as shares of the face's corners.
    fn shares(&self, to: Turn, far: f64) -> Shares {
        let n = self.at.len();
        let (after, before) = ((self.k + 1) % n, (self.k + n - 1) % n);
        let (cos, sin) = self.angle;
        let mut out: BTreeMap<usize, f64> = BTreeMap::new();
        if sin.abs() > STRAIGHT {
            let along = far * (sin * to.0 - cos * to.1) / sin;
            *out.entry(after).or_default() += along / self.next.1;
            *out.entry(before).or_default() += far * to.1 / sin / self.prev.1;
        } else {
            // The two edges lie on one line and span no plane: the way in is taken from the corners that lie
            // deeper in the face, each by how deep it lies.
            let inward = direction(cross(self.normal, self.next.0)).map(|d| d.0);
            let deep: Vec<(usize, f64, V3)> = (0..n)
                .filter_map(|j| {
                    let way = sub(self.at[j], self.at[self.k]);
                    let depth = dot(way, inward?);
                    (cos < 0.0 && depth > 0.0).then_some((j, depth, way))
                })
                .collect();
            let total: f64 = deep.iter().map(|d| d.1).sum();
            let mut along = far * to.0;
            if total > 0.0 {
                let depth: f64 = deep.iter().map(|d| d.1 * d.1).sum::<f64>() / total;
                let share = far * to.1 / depth;
                for (j, d, way) in &deep {
                    *out.entry(*j).or_default() += share * d / total;
                    along -= share * d / total * dot(*way, self.next.0);
                }
            }
            *out.entry(after).or_default() += along / self.next.1;
        }
        self.whole(out)
    }

    /// The corner's own share first, so that all add up to 1.
    fn whole(&self, mut others: BTreeMap<usize, f64>) -> Shares {
        others.remove(&self.k);
        // What rounding left of a share of nothing would put the point a hair off its line.
        others.retain(|_, share| share.abs() > 1e-12);
        let own = 1.0 - others.values().sum::<f64>();
        std::iter::once((self.k, own)).chain(others).collect()
    }
}

/// `far` from corner `k` towards the middle of the face, as shares of its corners.
fn to_middle(at: &[V3], k: usize, far: f64) -> Option<Shares> {
    let n = at.len() as f64;
    let mut middle = [0f64; 3];
    for p in at {
        (0..3).for_each(|x| middle[x] += p[x] / n);
    }
    let share = far / direction(sub(middle, at[k]))?.1 / n;
    let others = (0..at.len()).filter(|j| *j != k).map(|j| (j, share));
    Some(
        std::iter::once((k, 1.0 - share * (n - 1.0)))
            .chain(others)
            .collect(),
    )
}

/// A point made of a face's corners by shares that may be below 0 or above 1: its bones weigh what theirs did.
fn pushed_point(mesh: &EditMesh, parts: &[(PointId, f64)]) -> Result<Point> {
    let mut point = topo::mixed_point(mesh, parts)?;
    let above: f64 = parts.iter().map(|p| p.1.max(0.0)).sum();
    if point.skin.is_some() && above > 0.0 {
        let skins: Vec<_> = (parts.iter())
            .filter(|p| p.1 > 0.0)
            .filter_map(|(id, share)| Some((mesh.points.get(id)?.skin.as_ref()?, share / above)))
            .collect();
        point.skin = Some(topo::mixed_skins(&skins));
    }
    Ok(point)
}

/// Whether an outline drawn in from `old` to `new` crosses or touches itself, seen along `n`: an edge that has no
/// length left or runs back, an outline turned over, or two edges that meet away from their ends.
fn crosses(old: &[V3], new: &[V3], n: V3) -> bool {
    let len = old.len();
    let mut at: Vec<V3> = Vec::with_capacity(len);
    for k in 0..len {
        let after = (k + 1) % len;
        let was = sub(old[after], old[k]);
        // Two corners on one place stay on one place: they are one corner here.
        if dot(was, was) == 0.0 {
            continue;
        }
        if dot(sub(new[after], new[k]), was) <= 1e-6 * dot(was, was) {
            return true;
        }
        at.push(new[k]);
    }
    let len = at.len();
    if len < 3 {
        return true;
    }
    let around = (0..len).fold(0.0, |sum, k| {
        sum + dot(cross(sub(at[k], at[0]), sub(at[(k + 1) % len], at[0])), n)
    });
    if around <= 0.0 {
        return true;
    }
    let side = |a: V3, b: V3, p: V3| dot(cross(sub(b, a), sub(p, a)), n);
    (0..len).any(|i| {
        let (a, b) = (at[i], at[(i + 1) % len]);
        let long = dot(sub(b, a), sub(b, a));
        (0..len).any(|j| {
            if j == i || j == (i + 1) % len {
                return false;
            }
            let (c, d) = (at[j], at[(j + 1) % len]);
            let along = dot(sub(c, a), sub(b, a));
            let on = side(a, b, c).abs() <= 1e-7 * long && along >= 0.0 && along <= long;
            on || ((j + 1) % len != i
                && side(a, b, c) * side(a, b, d) < 0.0
                && side(c, d, a) * side(c, d, b) < 0.0)
        })
    })
}

/// The corners of a group's faces at one point of its border, from the border edge that leaves the point round to
/// the one that comes to it.
type Fan = Vec<(FaceId, usize)>;

/// The border of a group of faces: its edges, each by the face and the place it leaves from, and the fan at the
/// start of each.
fn border(mesh: &EditMesh, map: &Edges, group: &BTreeSet<FaceId>) -> Result<Vec<Fan>> {
    let others = |face: FaceId, at: usize| -> (Edge, Vec<Side>, bool) {
        let c = &mesh.faces[&face].corners;
        let (a, b) = (c[at].point, c[(at + 1) % c.len()].point);
        let sides = map.get(&edge(a, b)).map_or(&[][..], Vec::as_slice);
        let ours = (sides.iter().copied())
            .filter(|s| group.contains(&s.face) && (s.face, s.at) != (face, at))
            .collect();
        (edge(a, b), ours, a < b)
    };
    let mut out = Vec::new();
    for face in group {
        for at in 0..mesh.faces[face].corners.len() {
            if !others(*face, at).1.is_empty() {
                continue;
            }
            let mut fan = vec![(*face, at)];
            let (mut f, mut k) = (*face, at);
            loop {
                let n = mesh.faces[&f].corners.len();
                let (key, sides, forward) = others(f, (k + n - 1) % n);
                match sides.as_slice() {
                    [] => break,
                    [one] if one.forward != forward => (f, k) = (one.face, one.at),
                    [one] => {
                        return Err(refuse(format!(
                            "Faces {f} and {} are wound against each other at the edge between points {} and {}: \
                             flip one first",
                            one.face, key.0, key.1
                        )));
                    }
                    _ => {
                        return Err(refuse(format!(
                            "The surface forks at the edge between points {} and {}: the faces there cannot be \
                             inset as one",
                            key.0, key.1
                        )));
                    }
                }
                fan.push((f, k));
            }
            out.push(fan);
        }
    }
    Ok(out)
}

/// Where the new point of a fan lies, as shares of the corners of one of its faces, and for every face of the fan
/// the same place as shares of its own corners. The faces are laid out flat around the point: the new one lies
/// half way round, as far out as leaves it `by` from both border edges.
fn drawn_in(mesh: &EditMesh, fan: &Fan, by: f64) -> Result<(usize, Vec<Shares>)> {
    let mut wedges = Vec::with_capacity(fan.len());
    let mut half = (1.0, 0.0);
    let mut sound = true;
    for (id, k) in fan {
        let at = positions(mesh, mesh.face(*id)?, None);
        let normal = area_normal(&at);
        let wedge = Wedge::new(wide(&at), *k, normal);
        if let Some(wedge) = &wedge {
            half = turned(half, wedge.half());
        }
        sound &= wedge.is_some() && half.1 > 0.0;
        wedges.extend(wedge);
    }
    if !sound || half.1 < STRAIGHT {
        let parts = (fan.iter())
            .map(|(id, k)| {
                let at = wide(&positions(mesh, mesh.face(*id)?, None));
                to_middle(&at, *k, by).ok_or_else(|| {
                    refuse(format!(
                        "Face {id} has a corner at its middle: it cannot be inset"
                    ))
                })
            })
            .collect::<Result<_>>()?;
        return Ok((0, parts));
    }
    let far = by / half.1;
    let mut to = half;
    let mut holder = None;
    let mut parts = Vec::with_capacity(wedges.len());
    for (i, wedge) in wedges.iter().enumerate() {
        if holder.is_none() && wedge.holds(to) {
            holder = Some(i);
        }
        parts.push(wedge.shares(to, far));
        to = turned(to, (wedge.angle.0, -wedge.angle.1));
    }
    Ok((holder.unwrap_or(wedges.len() - 1), parts))
}

/// Which way faces are lifted at a point they share: the direction of their normals together, in the mesh as it is
/// and in each vertex frame.
fn lift_of(mesh: &EditMesh, faces: &[FaceId], sign: f64) -> Result<Vec<V3>> {
    let views = std::iter::once(None).chain((0..mesh.frame_keys.len()).map(Some));
    let mut out: Vec<V3> = Vec::new();
    for view in views {
        let mut sum = [0f64; 3];
        for id in faces {
            let n = area_normal(&positions(mesh, mesh.face(*id)?, view));
            (0..3).for_each(|k| sum[k] += n[k] * sign);
        }
        let way = direction(sum).map(|d| d.0).or(out.first().copied());
        out.push(way.ok_or_else(|| {
            refuse(format!(
                "The normals of faces {} cancel: there is no direction to lift them in",
                list(faces.iter().copied())
            ))
        })?);
    }
    Ok(out)
}

fn lifted(point: &mut Point, ways: &[V3], depth: f64) -> Result<()> {
    let places = std::iter::once(&mut point.at).chain(&mut point.frames);
    for (at, way) in places.zip(ways) {
        for k in 0..3 {
            at[k] = held(f64::from(at[k]) + way[k] * depth)?;
        }
    }
    Ok(())
}

fn inset_on(
    mesh: &mut EditMesh,
    faces: &[FaceId],
    by: f32,
    depth: f32,
    each: bool,
) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    numbers(&[by, depth])?;
    if by <= 0.0 {
        return Err(refuse("An inset needs a width above 0"));
    }
    let chosen: BTreeSet<FaceId> = faces.iter().copied().collect();
    for id in &chosen {
        if direction(area_normal(&positions(mesh, &mesh.faces[id], None))).is_none() {
            return Err(refuse(format!("Face {id} has no area: it cannot be inset")));
        }
    }
    let sign = topo::sign(mesh);
    let map = topo::edges(mesh);
    let parts = if each {
        chosen.iter().map(|id| BTreeSet::from([*id])).collect()
    } else {
        groups(&chosen, joined(&map, &chosen))
    };
    let users = topo::corners_at(mesh);
    let mut out = Outcome::default();
    for group in &parts {
        let fans = if each {
            (group.iter())
                .flat_map(|id| (0..mesh.faces[id].corners.len()).map(|k| vec![(*id, k)]))
                .collect()
        } else {
            border(mesh, &map, group)?
        };
        if fans.is_empty() {
            return Err(refuse(format!(
                "Faces {} close on themselves: they have no border to be drawn in from",
                list(group.iter().copied())
            )));
        }
        inset_group(
            mesh,
            group,
            &fans,
            &users,
            [f64::from(by), f64::from(depth)],
            sign,
            &mut out,
        )?;
    }
    Ok(out)
}

fn inset_group(
    mesh: &mut EditMesh,
    group: &BTreeSet<FaceId>,
    fans: &[Fan],
    users: &BTreeMap<PointId, Vec<(FaceId, usize)>>,
    [by, depth]: [f64; 2],
    sign: f64,
    out: &mut Outcome,
) -> Result<()> {
    // Everything is measured before anything changes.
    let mut points: Vec<Point> = Vec::with_capacity(fans.len());
    let mut shares: BTreeMap<(FaceId, usize), (usize, Shares)> = BTreeMap::new();
    for (i, fan) in fans.iter().enumerate() {
        let (holder, parts) = drawn_in(mesh, fan, by)?;
        let corners = &mesh.face(fan[holder].0)?.corners;
        let from: Vec<_> = (parts[holder].iter())
            .map(|(k, share)| (corners[*k].point, *share))
            .collect();
        points.push(pushed_point(mesh, &from)?);
        shares.extend(fan.iter().copied().zip(parts.into_iter().map(|p| (i, p))));
    }
    for id in group {
        let old = positions(mesh, mesh.face(*id)?, None);
        let new: Vec<[f32; 3]> = (old.iter().enumerate())
            .map(|(k, at)| shares.get(&(*id, k)).map_or(*at, |(i, _)| points[*i].at))
            .collect();
        let normal = direction(area_normal(&old)).map(|d| d.0);
        if normal.is_none_or(|n| crosses(&wide(&old), &wide(&new), n)) {
            // The number as it was typed: the step holds a single, and the wider one prints its tail.
            return Err(refuse(format!(
                "Face {id} is too small to be inset by {}: its new outline would cross itself",
                by as f32
            )));
        }
    }
    let mut inner: BTreeMap<PointId, Vec<V3>> = BTreeMap::new();
    if depth != 0.0 {
        for (point, fan) in points.iter_mut().zip(fans) {
            let around: Vec<FaceId> = fan.iter().map(|f| f.0).collect();
            lifted(point, &lift_of(mesh, &around, sign)?, depth)?;
        }
        // A point inside the group is lifted with its faces.
        for id in group {
            for (k, corner) in mesh.faces[id].corners.iter().enumerate() {
                if shares.contains_key(&(*id, k)) || inner.contains_key(&corner.point) {
                    continue;
                }
                let at = users.get(&corner.point).map_or(&[][..], Vec::as_slice);
                if at
                    .iter()
                    .any(|u| !group.contains(&u.0) || shares.contains_key(u))
                {
                    return Err(refuse(format!(
                        "Point {} inside the chosen faces is used by others too: split the faces off first",
                        corner.point
                    )));
                }
                let around: Vec<FaceId> = at.iter().map(|u| u.0).collect();
                inner.insert(corner.point, lift_of(mesh, &around, sign)?);
            }
        }
    }
    let ids: Vec<PointId> = (points.into_iter())
        .map(|point| mesh.add_point(point))
        .collect::<Result<_>>()?;
    let mut fresh: BTreeMap<(FaceId, usize), Corner> = BTreeMap::new();
    for (at, (i, parts)) in &shares {
        let corners = &mesh.face(at.0)?.corners;
        let from: Vec<(&Corner, f64)> = parts.iter().map(|(k, s)| (&corners[*k], *s)).collect();
        fresh.insert(*at, topo::mixed_corner(ids[*i], &from)?);
    }
    for (id, ways) in &inner {
        if let Some(point) = mesh.points.get_mut(id) {
            lifted(point, ways, depth)?;
        }
    }
    let mut rings = Vec::with_capacity(fans.len());
    for fan in fans {
        let (id, k) = fan[0];
        let corners = &mesh.faces[&id].corners;
        let after = (k + 1) % corners.len();
        let free = |c: &Corner| Corner {
            vertex: NO_PLACE,
            ..c.clone()
        };
        let mut ring = vec![
            free(&corners[k]),
            free(&corners[after]),
            fresh[&(id, after)].clone(),
            fresh[&(id, k)].clone(),
        ];
        // Drawn in without a lift, the ring lies in the face and is lit as it was.
        if depth != 0.0 {
            topo::flat(mesh, sign, &mut ring);
        }
        rings.push(ring);
    }
    for ((id, k), corner) in fresh {
        if let Some(face) = mesh.faces.get_mut(&id) {
            face.corners[k] = corner;
            face.place = NO_PLACE;
        }
    }
    for id in group {
        if (0..mesh.faces[id].corners.len()).any(|k| shares.contains_key(&(*id, k))) {
            out.faces.extend(settle(mesh, *id, &mut out.notes)?);
        } else {
            out.faces.push(*id);
        }
    }
    for corners in rings {
        let id = mesh.add_face(Face {
            corners,
            place: NO_PLACE,
        })?;
        settle(mesh, id, &mut out.notes)?;
    }
    out.points.extend(ids);
    Ok(())
}

// Fill, a face through points, bridge.

/// A run of open edges, walked the way the faces along it walk it.
struct Run {
    /// One more than the edges in a run with two ends; as many in a closed one.
    points: Vec<PointId>,
    sides: Vec<Side>,
    closed: bool,
}

/// The chosen edges as runs, in the order of the lowest point of each. A closed run starts at its lowest point.
fn runs(mesh: &EditMesh, edges: &[[PointId; 2]]) -> Result<Vec<Run>> {
    let map = topo::edges(mesh);
    let mut next: BTreeMap<PointId, (PointId, Side)> = BTreeMap::new();
    let mut prev: BTreeMap<PointId, (PointId, Side)> = BTreeMap::new();
    let mut met: BTreeMap<PointId, usize> = BTreeMap::new();
    let chosen = chosen_edges(mesh, &map, edges)?;
    for at in &chosen {
        if let [_, _, ..] = map[at].as_slice() {
            return Err(refuse(format!(
                "The edge between points {} and {} is not open: faces {} meet there",
                at.0,
                at.1,
                list(map[at].iter().map(|s| s.face))
            )));
        }
        for point in [at.0, at.1] {
            *met.entry(point).or_default() += 1;
        }
    }
    if let Some((point, n)) = met.iter().find(|(_, n)| **n > 2) {
        return Err(refuse(format!(
            "{n} of the chosen edges meet at point {point}: a run passes a point once"
        )));
    }
    for at in &chosen {
        let side = map[at][0];
        let (a, b) = if side.forward { *at } else { (at.1, at.0) };
        for (point, was) in [
            (a, next.insert(a, (b, side))),
            (b, prev.insert(b, (a, side))),
        ] {
            if let Some((_, other)) = was {
                return Err(refuse(format!(
                    "Faces {} are wound against each other at point {point}: flip one first",
                    list([other.face.min(side.face), other.face.max(side.face)])
                )));
            }
        }
    }
    let ends = next.keys().copied().filter(|p| !prev.contains_key(p));
    let starts: Vec<PointId> = ends.chain(next.keys().copied()).collect();
    let mut out = Vec::new();
    for start in starts {
        let mut run = Run {
            points: vec![start],
            sides: Vec::new(),
            closed: false,
        };
        let mut at = start;
        while let Some((to, side)) = next.remove(&at) {
            run.sides.push(side);
            if to == start {
                run.closed = true;
                break;
            }
            run.points.push(to);
            at = to;
        }
        if !run.sides.is_empty() {
            out.push(run);
        }
    }
    out.sort_by_key(|run| run.points.iter().copied().min());
    Ok(out)
}

/// A new corner at one end of an open edge, with what the face along the edge has there: at the point it leaves
/// (`0`) or the one it comes to (`1`).
fn beside(mesh: &EditMesh, side: Side, end: usize) -> Result<Corner> {
    let corners = &mesh.face(side.face)?.corners;
    Ok(Corner {
        vertex: NO_PLACE,
        ..corners[(side.at + end) % corners.len()].clone()
    })
}

/// A new face with flat normals, settled.
fn flat_face(
    mesh: &mut EditMesh,
    sign: f64,
    mut corners: Vec<Corner>,
    notes: &mut Vec<String>,
) -> Result<Vec<FaceId>> {
    topo::flat(mesh, sign, &mut corners);
    let id = mesh.add_face(Face {
        corners,
        place: NO_PLACE,
    })?;
    settle(mesh, id, notes)
}

fn fill_on(mesh: &mut EditMesh, edges: &[[PointId; 2]]) -> Result<Outcome> {
    let rings = runs(mesh, edges)?;
    if let Some(run) = rings.iter().find(|run| !run.closed) {
        let (first, last) = (run.points[0], run.points[run.points.len() - 1]);
        return Err(refuse(format!(
            "The chosen edges do not close: the run through points {} ends at points {first} and {last}",
            list(run.points.iter().copied())
        )));
    }
    let sign = topo::sign(mesh);
    let mut out = Outcome::default();
    for ring in &rings {
        // Against the faces along it, so each corner is the end of the edge before it.
        let corners = (ring.sides.iter().rev())
            .map(|side| beside(mesh, *side, 1))
            .collect::<Result<Vec<_>>>()?;
        let made = flat_face(mesh, sign, corners, &mut out.notes)?;
        out.faces.extend(made);
        out.points.extend(&ring.points);
    }
    Ok(out)
}

fn face_on(mesh: &mut EditMesh, points: &[PointId]) -> Result<Outcome> {
    if points.is_empty() {
        return Err(nothing_chosen());
    }
    let mut seen = BTreeSet::new();
    for id in points {
        mesh.point(*id)?;
        if !seen.insert(*id) {
            return Err(refuse(format!(
                "Point {id} is named twice: a face passes a point once"
            )));
        }
    }
    if points.len() < 3 {
        return Err(refuse(format!(
            "A face needs three points or more, not only {}",
            list(points.iter().copied())
        )));
    }
    let map = topo::edges(mesh);
    let (mut along, mut against) = (BTreeSet::new(), BTreeSet::new());
    for (k, a) in points.iter().enumerate() {
        let b = points[(k + 1) % points.len()];
        for side in map.get(&edge(*a, b)).into_iter().flatten() {
            if side.forward == (*a < b) {
                along.insert(side.face);
            } else {
                against.insert(side.face);
            }
        }
    }
    if !along.is_empty() && !against.is_empty() {
        return Err(refuse(format!(
            "The faces around points {} disagree on which way a new one would face: {} against {}",
            list(points.iter().copied()),
            list(along),
            list(against)
        )));
    }
    let mut order = points.to_vec();
    if !along.is_empty() {
        order[1..].reverse();
    }
    let sign = topo::sign(mesh);
    let at = topo::corners_at(mesh);
    let corners = (order.iter())
        .map(|point| {
            let uv = (at.get(point).and_then(|c| c.first()))
                .and_then(|(face, k)| mesh.faces.get(face)?.corners.get(*k))
                .map_or([0.0; 2], |c| c.uv);
            Corner {
                point: *point,
                uv,
                normal: [0.0; 3],
                frame_normals: Vec::new(),
                vertex: NO_PLACE,
            }
        })
        .collect();
    let mut out = Outcome::default();
    out.faces = flat_face(mesh, sign, corners, &mut out.notes)?;
    out.points = order;
    Ok(out)
}

fn bridge_on(mesh: &mut EditMesh, edges: &[[PointId; 2]], twist: i32) -> Result<Outcome> {
    let found = runs(mesh, edges)?;
    let [first, second] = found.as_slice() else {
        let named: Vec<String> = (found.iter())
            .map(|run| format!("points {}", list(run.points.iter().copied())))
            .collect();
        return Err(refuse(format!(
            "A bridge joins two runs of edges that share no point, not {}: {}",
            found.len(),
            named.join("; ")
        )));
    };
    let named = |run: &Run| format!("points {}", list(run.points.iter().copied()));
    if first.closed != second.closed {
        return Err(refuse(format!(
            "One run closes and the other does not: {}; {}",
            named(first),
            named(second)
        )));
    }
    let count = first.sides.len();
    if count != second.sides.len() {
        return Err(refuse(format!(
            "The two runs need the same number of edges: {count} through {}, {} through {}",
            named(first),
            second.sides.len(),
            named(second)
        )));
    }
    if !first.closed && twist != 0 {
        return Err(refuse(format!(
            "Only closed runs can be twisted, and those through {} and {} have ends",
            named(first),
            named(second)
        )));
    }
    // The band walks both runs against the faces along them, so the second is met backwards: the point `i` of the
    // first run meets the point `meet - i` of the second.
    let meet = if first.closed {
        let mut nearest: Option<(f64, PointId, PointId, usize)> = None;
        for (i, a) in first.points.iter().enumerate() {
            for (j, b) in second.points.iter().enumerate() {
                let way = sub(
                    mesh.point(*a)?.at.map(f64::from),
                    mesh.point(*b)?.at.map(f64::from),
                );
                let far = dot(way, way);
                let closer = nearest.is_none_or(|(d, x, y, _)| {
                    far.total_cmp(&d).then((*a, *b).cmp(&(x, y))).is_lt()
                });
                if closer {
                    nearest = Some((far, *a, *b, i + j));
                }
            }
        }
        let shift = i64::from(twist).rem_euclid(count as i64) as usize;
        nearest.map_or(0, |n| n.3) + shift
    } else {
        count
    };
    let sign = topo::sign(mesh);
    let mut out = Outcome::default();
    for i in 0..count {
        // The edge of the second run from point `meet - i - 1` to point `meet - i`.
        let other = second.sides[(meet + 2 * count - i - 1) % count];
        let side = first.sides[i];
        let corners = vec![
            beside(mesh, side, 1)?,
            beside(mesh, side, 0)?,
            beside(mesh, other, 1)?,
            beside(mesh, other, 0)?,
        ];
        let made = flat_face(mesh, sign, corners, &mut out.notes)?;
        out.faces.extend(made);
    }
    out.points = [&first.points[..], &second.points[..]].concat();
    Ok(out)
}

// Dissolve.

/// The faces of a group made one, along the edges in `gone`: the outline is walked in one face until an edge that
/// goes, and on in the face across it. The lowest id stays, and each corner keeps what it had in the face the walk
/// came to it in. Not settled.
fn merged(
    mesh: &mut EditMesh,
    map: &Edges,
    group: &BTreeSet<FaceId>,
    gone: &BTreeSet<Edge>,
    seams: &mut BTreeSet<PointId>,
) -> Result<FaceId> {
    let key = |id: FaceId, k: usize| {
        let c = &mesh.faces[&id].corners;
        edge(c[k].point, c[(k + 1) % c.len()].point)
    };
    let mut left: BTreeSet<(FaceId, usize)> = (group.iter())
        .flat_map(|id| (0..mesh.faces[id].corners.len()).map(|k| (*id, k)))
        .filter(|(id, k)| !gone.contains(&key(*id, *k)))
        .collect();
    let named = || list(group.iter().copied());
    let (Some(start), Some(keep)) = (left.first().copied(), group.first().copied()) else {
        return Err(refuse(format!(
            "Faces {} close on themselves: one face made of them would have no outline",
            named()
        )));
    };
    let mut corners: Vec<Corner> = Vec::with_capacity(left.len());
    let mut at = start;
    loop {
        left.remove(&at);
        let (mut id, mut k) = at;
        k = (k + 1) % mesh.faces[&id].corners.len();
        let corner = &mesh.faces[&id].corners[k];
        corners.push(corner.clone());
        while gone.contains(&key(id, k)) {
            let (one, two) = two_sides(key(id, k), &map[&key(id, k)])?;
            let other = if (one.face, one.at) == (id, k) {
                two
            } else {
                one
            };
            id = other.face;
            k = (other.at + 1) % mesh.faces[&id].corners.len();
        }
        if mesh.faces[&id].corners[k].uv != corner.uv {
            seams.insert(corner.point);
        }
        at = (id, k);
        if at == start {
            break;
        }
    }
    corners.rotate_right(1);
    // Touching itself comes first: a hole can only be named once the outline is sound.
    let mut seen = BTreeSet::new();
    if let Some(twice) = corners.iter().find(|c| !seen.insert(c.point)) {
        return Err(refuse(format!(
            "Faces {} made one would touch themselves at point {}: choose every edge they share there",
            named(),
            twice.point
        )));
    }
    if !left.is_empty() {
        return Err(refuse(format!(
            "Faces {} go round a hole: one face cannot have a hole in it",
            named()
        )));
    }
    if corners.len() < 3 {
        return Err(refuse(format!(
            "Faces {} made one would have fewer than three corners",
            named()
        )));
    }
    for id in group {
        mesh.faces.remove(id);
    }
    mesh.faces.insert(
        keep,
        Face {
            corners,
            place: NO_PLACE,
        },
    );
    Ok(keep)
}

/// What a dissolve ends with: its faces settled, the points nothing uses dropped, and what it says of UV seams.
fn dissolved(
    mesh: &mut EditMesh,
    made: impl IntoIterator<Item = FaceId>,
    seams: BTreeSet<PointId>,
) -> Result<Outcome> {
    let mut out = Outcome::default();
    for id in made {
        let parts = settle(mesh, id, &mut out.notes)?;
        out.faces.extend(parts);
    }
    mesh.drop_unused_points();
    let seams: Vec<PointId> = (seams.into_iter())
        .filter(|p| mesh.points.contains_key(p))
        .collect();
    if !seams.is_empty() {
        out.notes.push(format!(
            "The faces had different UVs at point{} {}: the face they became keeps one of them",
            if seams.len() == 1 { "" } else { "s" },
            list(seams)
        ));
    }
    Ok(out)
}

/// The edges at one point, with the faces along them.
fn edges_at(mesh: &EditMesh, faces: &BTreeSet<FaceId>, point: PointId) -> Result<Edges> {
    let mut out = Edges::new();
    for id in faces {
        let c = &mesh.face(*id)?.corners;
        for at in 0..c.len() {
            let (a, b) = (c[at].point, c[(at + 1) % c.len()].point);
            if a != b && (a == point || b == point) {
                out.entry(edge(a, b)).or_default().push(Side {
                    face: *id,
                    at,
                    forward: a < b,
                });
            }
        }
    }
    Ok(out)
}

fn dissolve_points_on(mesh: &mut EditMesh, points: &[PointId]) -> Result<Outcome> {
    if points.is_empty() {
        return Err(nothing_chosen());
    }
    // Which faces are at each point, kept as the faces merge.
    let mut at: BTreeMap<PointId, BTreeSet<FaceId>> = (topo::corners_at(mesh).into_iter())
        .map(|(point, corners)| (point, corners.into_iter().map(|c| c.0).collect()))
        .collect();
    for id in points {
        mesh.point(*id)?;
        if !at.contains_key(id) {
            return Err(refuse(format!("Point {id} is on no face")));
        }
    }
    let mut touched: BTreeSet<FaceId> = BTreeSet::new();
    let mut seams = BTreeSet::new();
    for point in points.iter().copied().collect::<BTreeSet<_>>() {
        let around = at.get(&point).cloned().unwrap_or_default();
        // The faces at it went with a point before it.
        if around.is_empty() {
            continue;
        }
        let map = edges_at(mesh, &around, point)?;
        let mut gone = BTreeSet::new();
        let mut links = Vec::new();
        for (key, sides) in &map {
            if sides.len() > 1 {
                let (one, two) = two_sides(*key, sides)?;
                links.push((one.face, two.face));
                gone.insert(*key);
            }
        }
        if groups(&around, links).len() > 1 {
            return Err(refuse(format!(
                "Faces {} meet at point {point} without a run of shared edges around it: it cannot be dissolved",
                list(around)
            )));
        }
        for id in &around {
            for corner in &mesh.face(*id)?.corners {
                if let Some(faces) = at.get_mut(&corner.point) {
                    faces.remove(id);
                }
            }
        }
        // On a run of two edges the point is only taken out; else the faces around it become one.
        let now = if map.len() == 2 {
            around
        } else {
            for id in &around {
                touched.remove(id);
            }
            BTreeSet::from([merged(mesh, &map, &around, &gone, &mut seams)?])
        };
        for id in now {
            let Some(face) = mesh.faces.get_mut(&id) else {
                continue;
            };
            face.corners.retain(|c| c.point != point);
            face.place = NO_PLACE;
            if face.corners.len() < 3 {
                mesh.faces.remove(&id);
                touched.remove(&id);
                continue;
            }
            for corner in &face.corners {
                at.entry(corner.point).or_default().insert(id);
            }
            touched.insert(id);
        }
    }
    if mesh.faces.is_empty() {
        return Err(refuse(format!(
            "A mesh needs at least one face: without points {} none is left",
            list(points.iter().copied())
        )));
    }
    dissolved(mesh, touched, seams)
}

fn dissolve_edges_on(mesh: &mut EditMesh, edges: &[[PointId; 2]]) -> Result<Outcome> {
    let map = topo::edges(mesh);
    let gone = chosen_edges(mesh, &map, edges)?;
    let mut links = Vec::with_capacity(gone.len());
    for key in &gone {
        let (one, two) = two_sides(*key, &map[key])?;
        links.push((one.face, two.face));
    }
    let faces: BTreeSet<FaceId> = links.iter().flat_map(|l| [l.0, l.1]).collect();
    let mut seams = BTreeSet::new();
    let made = (groups(&faces, links).iter())
        .map(|group| merged(mesh, &map, group, &gone, &mut seams))
        .collect::<Result<Vec<_>>>()?;
    dissolved(mesh, made, seams)
}

fn dissolve_faces_on(mesh: &mut EditMesh, faces: &[FaceId]) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    let chosen: BTreeSet<FaceId> = faces.iter().copied().collect();
    let map = topo::edges(mesh);
    let mut gone = BTreeSet::new();
    for (key, sides) in &map {
        if sides.iter().filter(|s| chosen.contains(&s.face)).count() > 1 {
            two_sides(*key, sides)?;
            gone.insert(*key);
        }
    }
    if gone.is_empty() {
        return Err(refuse(format!(
            "No two of the chosen faces share an edge ({}): there is nothing to make one",
            list(chosen)
        )));
    }
    let mut seams = BTreeSet::new();
    let mut made = Vec::new();
    let mut alone = Vec::new();
    for group in groups(&chosen, joined(&map, &chosen)) {
        if group.len() > 1 {
            made.push(merged(mesh, &map, &group, &gone, &mut seams)?);
        } else {
            alone.extend(group);
        }
    }
    let mut out = dissolved(mesh, made, seams)?;
    out.faces.extend(alone);
    Ok(out)
}

// Split and mirror.

fn split_on(mesh: &mut EditMesh, faces: &[FaceId]) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    let chosen: BTreeSet<FaceId> = faces.iter().copied().collect();
    let mut copies: BTreeMap<PointId, PointId> = BTreeMap::new();
    for (point, at) in topo::corners_at(mesh) {
        let ours = at.iter().filter(|c| chosen.contains(&c.0)).count();
        if ours > 0 && ours < at.len() {
            let copy = topo::mixed_point(mesh, &[(point, 1.0)])?;
            copies.insert(point, mesh.add_point(copy)?);
        }
    }
    if copies.is_empty() {
        return Err(refuse(format!(
            "Faces {} already share no point with others: there is nothing to split",
            list(chosen)
        )));
    }
    for id in &chosen {
        let Some(face) = mesh.faces.get_mut(id) else {
            continue;
        };
        for corner in &mut face.corners {
            if let Some(copy) = copies.get(&corner.point) {
                corner.point = *copy;
                corner.vertex = NO_PLACE;
                face.place = NO_PLACE;
            }
        }
    }
    Ok(Outcome {
        points: copies.into_values().collect(),
        faces: faces.to_vec(),
        notes: Vec::new(),
    })
}

/// A face seen in the mirror: wound the other way from the same first corner, so the file's triangles of it are the
/// mirror image of what they were, and its normals mirrored.
fn mirrored(face: &Face, axis: usize) -> Face {
    let mut corners = face.corners.clone();
    corners[1..].reverse();
    for corner in &mut corners {
        corner.vertex = NO_PLACE;
        // Taken from 0 rather than negated, which would make a 0 a -0.
        for n in std::iter::once(&mut corner.normal).chain(&mut corner.frame_normals) {
            n[axis] = 0.0 - n[axis];
        }
    }
    Face {
        corners,
        place: NO_PLACE,
    }
}

fn mirror_on(
    mesh: &mut EditMesh,
    faces: &[FaceId],
    axis: u8,
    at: f32,
    copy: bool,
    weld: f32,
) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    let axis = usize::from(axis);
    if axis > 2 {
        return Err(refuse(format!(
            "A mesh has the axes 0, 1 and 2: there is no axis {axis} to mirror across"
        )));
    }
    numbers(&[at, weld])?;
    if weld < 0.0 {
        return Err(refuse(
            "The distance within which points are made one must be 0 or more",
        ));
    }
    let chosen: BTreeSet<FaceId> = faces.iter().copied().collect();
    let used: BTreeSet<PointId> = (chosen.iter())
        .flat_map(|id| mesh.faces[id].corners.iter().map(|c| c.point))
        .collect();
    let across = |point: &mut Point| -> Result<()> {
        for p in std::iter::once(&mut point.at).chain(&mut point.frames) {
            p[axis] = held(2.0 * f64::from(at) - f64::from(p[axis]))?;
        }
        Ok(())
    };
    let mut out = Outcome::default();
    if mesh.kind == Kind::Character {
        out.notes
            .push("The mirrored points follow the same bones as the ones they came from".into());
    }
    if !copy {
        let shared = (mesh.faces.iter())
            .filter(|(id, _)| !chosen.contains(id))
            .flat_map(|(id, face)| face.corners.iter().map(|c| (c.point, *id)))
            .filter(|(point, _)| used.contains(point))
            .min();
        if let Some((point, other)) = shared {
            return Err(refuse(format!(
                "Point {point} is used by face {other} too, which is not mirrored: split the faces off first"
            )));
        }
        for id in &used {
            if let Some(point) = mesh.points.get_mut(id) {
                across(point)?;
            }
        }
        for id in &chosen {
            if let Some(face) = mesh.faces.get_mut(id) {
                *face = mirrored(face, axis);
            }
        }
        out.points = used.into_iter().collect();
        out.faces = faces.to_vec();
        return Ok(out);
    }
    let gap = |p: [f32; 3]| (f64::from(p[axis]) - f64::from(at)).abs();
    let (welded, apart): (Vec<PointId>, Vec<PointId>) =
        (used.iter()).partition(|id| gap(mesh.points[id].at) <= f64::from(weld));
    let welded: BTreeSet<PointId> = welded.into_iter().collect();
    let whole = |face: &Face| face.corners.iter().all(|c| welded.contains(&c.point));
    if chosen.iter().all(|id| whole(&mesh.faces[id])) {
        return Err(refuse(format!(
            "Every point of faces {} lies on the mirror's plane: there is nothing to copy",
            list(chosen)
        )));
    }
    // Which faces a point drawn onto the plane reshapes, and lie as the file can hold them until then.
    let moved: BTreeSet<PointId> = (welded.iter().copied())
        .filter(|id| gap(mesh.points[id].at) > 0.0)
        .collect();
    let reshaped: Vec<FaceId> = (mesh.faces.iter())
        .filter(|(_, face)| face.corners.iter().any(|c| moved.contains(&c.point)))
        .filter(|(_, face)| topo::fans(mesh, face))
        .map(|(id, _)| *id)
        .collect();
    let mut far = Vec::new();
    for id in &welded {
        if let Some(point) = mesh.points.get_mut(id) {
            if point.frames.iter().any(|p| gap(*p) > f64::from(weld)) {
                far.push(*id);
            }
            for p in std::iter::once(&mut point.at).chain(&mut point.frames) {
                p[axis] = at;
            }
        }
    }
    if !far.is_empty() {
        out.notes.push(format!(
            "Point{} {} lay farther from the plane in a vertex frame, and now lies on it there too",
            if far.len() == 1 { "" } else { "s" },
            list(far)
        ));
    }
    let mut sources = chosen.clone();
    for id in reshaped {
        let made = settle(mesh, id, &mut out.notes)?;
        if chosen.contains(&id) {
            sources.extend(made);
        }
    }
    let mut image: BTreeMap<PointId, PointId> = welded.iter().map(|id| (*id, *id)).collect();
    for id in apart {
        let mut point = mesh.point(id)?.clone();
        across(&mut point)?;
        let made = mesh.add_point(point)?;
        image.insert(id, made);
        out.points.push(made);
    }
    for id in &sources {
        let face = mesh.face(*id)?;
        if whole(face) {
            continue;
        }
        let mut face = mirrored(face, axis);
        for corner in &mut face.corners {
            corner.point = image[&corner.point];
        }
        out.faces.push(mesh.add_face(face)?);
    }
    Ok(out)
}

#[cfg(test)]
#[path = "ops_fill_tests.rs"]
mod tests;
