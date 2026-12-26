//! What the modifiers of an object's stack build of a source mesh on its own ([`crate::scene::stack`]): copies in
//! a row, a shell, triangles, a smooth subdivision, a bevel of the sharp edges, fewer triangles.
//!
//! Each takes the mesh as the modifier before it left it and makes the mesh the next one gets. Nothing here is a
//! step: the stack is built again from the object's base mesh whenever it is looked at or exported, so every one of
//! these gives the same mesh for the same mesh and numbers, to the bit, on every run. What cannot be carried
//! through (weights, vertex frames, UVs, hard edges) is refused in words that name it, or said in the notes
//! returned, a line each. A result of more than [`super::MOST_BUILT`] faces is refused before it is built.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use super::ops::{Op, WEIGHT_SLACK};
use super::ops_shape::{area_normal, positions, unit};
use super::topo::{self, Edge, Side};
use super::{
    Corner, EditMesh, Face, FaceId, MOST_BUILT, NO_PLACE, Point, PointId, Skin, held, refuse,
};
use crate::error::Result;

type V3 = [f64; 3];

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

fn direction(v: V3) -> Option<V3> {
    let long = length(v);
    (long.is_finite() && long > 0.0).then(|| v.map(|x| x / long))
}

fn wide(v: [f32; 3]) -> V3 {
    v.map(f64::from)
}

fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A result of more faces than are built is refused, with the number it would hold.
fn room(faces: u64) -> Result<()> {
    if faces > MOST_BUILT as u64 {
        return Err(refuse(format!(
            "The result would hold {faces} faces: {MOST_BUILT} at most are built. Nothing was made"
        )));
    }
    Ok(())
}

/// Every point lies somewhere, in the mesh and in each vertex frame.
fn all_placed(mesh: &EditMesh) -> Result<()> {
    let lost = (mesh.points.iter())
        .find(|(_, p)| (p.at.iter().chain(p.frames.iter().flatten())).any(|x| !x.is_finite()));
    match lost {
        Some((id, _)) => Err(refuse(format!(
            "Point {id} has a position that is no number: move it to a place first. Nothing was made"
        ))),
        None => Ok(()),
    }
}

/// Groups that grow together. The group is named by its lowest member, so no order of joining changes the answer.
struct Groups(Vec<u32>);

impl Groups {
    fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }

    fn of(&mut self, i: usize) -> usize {
        let mut at = i;
        while self.0[at] as usize != at {
            self.0[at] = self.0[self.0[at] as usize];
            at = self.0[at] as usize;
        }
        at
    }

    /// Whether the two were apart until now.
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b) as u32;
        a != b
    }
}

/// How far two normals may lie apart, in each of their three numbers, and still be one: files hold normals that were
/// rounded apart by less, and no light shows it.
const ONE_NORMAL: f32 = 1e-3;

fn one_normal(a: &Corner, b: &Corner) -> bool {
    let near = |a: &[f32; 3], b: &[f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= ONE_NORMAL);
    near(&a.normal, &b.normal)
        && (a.frame_normals.iter().zip(&b.frame_normals)).all(|(a, b)| near(a, b))
}

/// The light breaks along the edge.
const HARD: u8 = 1;
/// The picture breaks along the edge.
const SEAM: u8 = 2;
/// The edge does not have exactly two faces.
const BORDER: u8 = 4;

/// What breaks between two faces, by the corners each has at one point.
fn breaks(a: &Corner, b: &Corner) -> u8 {
    let hard = if one_normal(a, b) { 0 } else { HARD };
    let seam = if a.uv == b.uv { 0 } else { SEAM };
    hard | seam
}

/// What breaks along an edge, at either of its ends.
fn kind_of(mesh: &EditMesh, sides: &[Side]) -> u8 {
    let [one, two] = sides else {
        return BORDER;
    };
    let ends = |s: &Side| {
        let c = &mesh.faces.get(&s.face)?.corners;
        let (a, b) = (c.get(s.at)?, c.get((s.at + 1) % c.len())?);
        Some(if s.forward { (a, b) } else { (b, a) })
    };
    match (ends(one), ends(two)) {
        (Some(a), Some(b)) => breaks(a.0, b.0) | breaks(a.1, b.1),
        _ => BORDER,
    }
}

/// Which way the normals of each face point from its winding: 1 or -1. Asked of all the faces that are joined and
/// wound alike together, so one odd normal does not turn a face round, and a part that is inside out beside others
/// keeps its own answer.
fn signs(mesh: &EditMesh, edges: &BTreeMap<Edge, Vec<Side>>) -> BTreeMap<FaceId, f64> {
    let ids: Vec<FaceId> = mesh.faces.keys().copied().collect();
    let place = |id: FaceId| ids.binary_search(&id).ok();
    let mut parts = Groups::new(ids.len());
    for sides in edges.values() {
        if let [a, b] = sides[..]
            && a.forward != b.forward
            && let (Some(a), Some(b)) = (place(a.face), place(b.face))
        {
            parts.join(a, b);
        }
    }
    let mut agree = vec![0f64; ids.len()];
    for (i, face) in mesh.faces.values().enumerate() {
        let n = area_normal(&positions(mesh, face, None));
        let sum: f64 = (face.corners.iter())
            .map(|c| dot(n, wide(c.normal)))
            .filter(|d| d.is_finite())
            .sum();
        agree[parts.of(i)] += sum;
    }
    let whole = topo::sign(mesh);
    (ids.iter().enumerate())
        .map(|(i, id)| {
            let sum = agree[parts.of(i)];
            let sign = if sum == 0.0 { whole } else { sum.signum() };
            (*id, sign)
        })
        .collect()
}

/// A face that names one point twice is replaced by those of its triangles in the file that have three points: the
/// others draw nothing, and would hide which edges are open. A note says how many faces it was.
fn without_folded(mesh: &mut EditMesh, notes: &mut Vec<String>) -> Result<()> {
    let folded: Vec<FaceId> = (mesh.faces.iter())
        .filter(|(_, face)| {
            let points: BTreeSet<PointId> = face.corners.iter().map(|c| c.point).collect();
            points.len() < face.corners.len()
        })
        .map(|(id, _)| *id)
        .collect();
    for id in &folded {
        let Some(face) = mesh.faces.remove(id) else {
            continue;
        };
        let mut kept = Some(*id);
        for k in 1..face.corners.len() - 1 {
            let corners = [0, k, k + 1].map(|i| face.corners[i].clone());
            let [a, b, c] = [&corners[0], &corners[1], &corners[2]].map(|c| c.point);
            if a == b || b == c || c == a {
                continue;
            }
            let part = Face {
                corners: corners.to_vec(),
                place: NO_PLACE,
            };
            match kept.take() {
                Some(id) => {
                    mesh.faces.insert(id, part);
                }
                None => {
                    mesh.add_face(part)?;
                }
            }
        }
    }
    if mesh.faces.is_empty() {
        return Err(refuse(
            "Every face of the mesh names one point twice and draws nothing: nothing was made",
        ));
    }
    if !folded.is_empty() {
        notes.push(format!(
            "{} one point twice: the triangles of it that draw nothing were left out",
            counted(folded.len(), "face names", "faces name")
        ));
    }
    Ok(())
}

// Array

/// The most distances measured to find the points two copies share: a weld distance that needs more joins nearly
/// every point with every other.
const MOST_LOOKS: usize = 200_000_000;

/// Which points of one copy lie nearer than `weld` to which of the next: pairs of places in `at`, no more of them
/// than are needed to join all that belong together.
fn meeting(at: &[V3], offset: V3, weld: f64) -> Result<Vec<(usize, usize)>> {
    let far = (at.iter().flatten()).fold(length(offset), |m, x| m.max(x.abs()));
    // Cells no smaller than the numbers can count.
    let cell = weld.max(far / 1e6);
    let cell_of = |p: V3| p.map(|x| (x / cell).floor() as i64);
    let mut next: Vec<([i64; 3], usize)> = (at.iter().enumerate())
        .map(|(i, p)| (cell_of([0, 1, 2].map(|k| p[k] + offset[k])), i))
        .collect();
    next.sort_unstable();
    let mut joined = Groups::new(at.len() * 2);
    let (mut out, mut looks) = (Vec::new(), 0usize);
    for (i, p) in at.iter().enumerate() {
        let here = cell_of(*p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                // The three cells along the last axis lie one after the other.
                let (x, y) = (here[0] + dx, here[1] + dy);
                let from = next.partition_point(|c| c.0 < [x, y, here[2] - 1]);
                for (_, j) in next[from..]
                    .iter()
                    .take_while(|c| c.0 <= [x, y, here[2] + 1])
                {
                    looks += 1;
                    if looks > MOST_LOOKS {
                        return Err(refuse(format!(
                            "Points nearer than {weld} are to become one, and nearly all the points of this mesh lie \
                             nearer to each other than that: use a smaller distance. Nothing was made"
                        )));
                    }
                    let gap = [0, 1, 2].map(|k| p[k] - at[*j][k] - offset[k]);
                    if dot(gap, gap) < weld * weld && joined.join(i, at.len() + j) {
                        out.push((i, *j));
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Every corner at a point of `to` moves to the point it names. Corners that then stand on one point, one after the
/// other, are one corner, and a face left with fewer than three points goes, as [`Op::Weld`] does it. Answers how
/// many went.
fn welded(mesh: &mut EditMesh, to: &BTreeMap<PointId, PointId>) -> Result<usize> {
    let mut empty = Vec::new();
    for (id, face) in &mut mesh.faces {
        if !face.corners.iter().any(|c| to.contains_key(&c.point)) {
            continue;
        }
        for corner in &mut face.corners {
            corner.point = to.get(&corner.point).copied().unwrap_or(corner.point);
        }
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
        let points: BTreeSet<PointId> = face.corners.iter().map(|c| c.point).collect();
        if points.len() < 3 {
            empty.push(*id);
        } else if face.corners.len() != before {
            face.place = NO_PLACE;
        }
    }
    if empty.len() >= mesh.faces.len() {
        return Err(refuse(
            "Joining the copies would leave the mesh without a face: use a smaller distance. Nothing was made",
        ));
    }
    for id in &empty {
        mesh.faces.remove(id);
    }
    mesh.points.retain(|id, _| !to.contains_key(id));
    Ok(empty.len())
}

/// `count` copies of the mesh in a row, the mesh itself the first, each `offset` from the one before. Points of two
/// neighbouring copies nearer than `weld` become one (0: none are joined).
pub fn array(mesh: &mut EditMesh, count: u32, offset: [f32; 3], weld: f32) -> Result<Vec<String>> {
    if count == 0 {
        return Err(refuse(
            "The number of copies is a whole number from 1 up, not 0",
        ));
    }
    if offset.iter().any(|x| !x.is_finite()) {
        return Err(refuse("The distance between copies must be three numbers"));
    }
    if !(weld.is_finite() && weld >= 0.0) {
        return Err(refuse(
            "The distance within which points are made one must be a number, 0 or more",
        ));
    }
    if count == 1 || mesh.faces.is_empty() {
        return Ok(Vec::new());
    }
    let by = wide(offset);
    if offset == [0.0; 3] {
        return Err(refuse(
            "The copies would lie in each other: give the distance between them along X, Y or Z",
        ));
    }
    if f64::from(weld) >= length(by) {
        return Err(refuse(format!(
            "The copies lie {} apart and points nearer than {weld} are to become one: every point would join its own \
             copy. Use a smaller distance",
            length(by) as f32
        )));
    }
    room(mesh.faces.len() as u64 * u64::from(count))?;
    mesh.check()?;
    all_placed(mesh)?;
    let used: BTreeSet<PointId> = (mesh.faces.values())
        .flat_map(|f| f.corners.iter().map(|c| c.point))
        .collect();
    let used: Vec<PointId> = used.into_iter().collect();
    let more = used.len() as u64 * u64::from(count - 1);
    if u64::from(mesh.next_point) + more > u64::from(super::MOST) {
        return Err(refuse(format!(
            "The copies would hold {} points: that is too many to edit. Nothing was made",
            mesh.points.len() as u64 + more
        )));
    }
    let at = (used.iter())
        .map(|id| Ok(wide(mesh.point(*id)?.at)))
        .collect::<Result<Vec<V3>>>()?;
    let pairs = if weld > 0.0 {
        meeting(&at, by, f64::from(weld))?
    } else {
        Vec::new()
    };

    let mut now = mesh.clone();
    // The points of every copy, one copy after the other.
    let mut all = used.clone();
    for k in 1..count {
        let far = by.map(|x| x * f64::from(k));
        let moved = |p: [f32; 3]| -> Result<[f32; 3]> {
            Ok([
                held(f64::from(p[0]) + far[0])?,
                held(f64::from(p[1]) + far[1])?,
                held(f64::from(p[2]) + far[2])?,
            ])
        };
        let first = all.len();
        for id in &used {
            let from = mesh.point(*id)?;
            let point = Point {
                at: moved(from.at)?,
                skin: from.skin,
                frames: (from.frames.iter().map(|p| moved(*p))).collect::<Result<_>>()?,
            };
            all.push(now.add_point(point)?);
        }
        for face in mesh.faces.values() {
            let mut corners = face.corners.clone();
            for corner in &mut corners {
                if let Ok(i) = used.binary_search(&corner.point) {
                    corner.point = all[first + i];
                }
                corner.vertex = NO_PLACE;
            }
            now.add_face(Face {
                corners,
                place: NO_PLACE,
            })?;
        }
    }

    let mut notes = Vec::new();
    if !pairs.is_empty() {
        let n = used.len();
        let mut groups = Groups::new(all.len());
        for k in 0..count as usize - 1 {
            for (i, j) in &pairs {
                groups.join(k * n + i, (k + 1) * n + j);
            }
        }
        // Points are numbered copy after copy, so the lowest of a group has the lowest id.
        let to: BTreeMap<PointId, PointId> = (0..all.len())
            .filter_map(|i| {
                let first = groups.of(i);
                (first != i).then(|| (all[i], all[first]))
            })
            .collect();
        let (mut apart, mut other_bones) = (0, 0);
        for (gone, kept) in &to {
            let (gone, kept) = (now.point(*gone)?, now.point(*kept)?);
            let away = (gone.frames.iter().zip(&kept.frames))
                .any(|(a, b)| length(sub(wide(*a), wide(*b))) > f64::from(weld));
            apart += usize::from(away);
            other_bones += usize::from(gone.skin.map(|s| s.bits()) != kept.skin.map(|s| s.bits()));
        }
        let forks = |mesh: &EditMesh| topo::edges(mesh).values().filter(|s| s.len() > 2).count();
        let before = forks(&now);
        let collapsed = welded(&mut now, &to)?;
        notes.push(format!(
            "{} one with a point of the copy before",
            counted(to.len(), "point became", "points became")
        ));
        if collapsed > 0 {
            notes.push(format!(
                "{} too small for that distance and went",
                counted(collapsed, "face was", "faces were")
            ));
        }
        if apart > 0 {
            notes.push(format!(
                "{} farther than that from the one kept in a vertex frame, and now moves with it",
                counted(apart, "joined point lay", "joined points lay")
            ));
        }
        if other_bones > 0 {
            notes.push(format!(
                "{} other bones or by other weights than the one kept, and now follows as that one does",
                counted(other_bones, "joined point followed", "joined points followed")
            ));
        }
        let forked = forks(&now).saturating_sub(before);
        if forked > 0 {
            notes.push(format!(
                "At {} more than two faces meet now: the faces where the copies touch stay, inside",
                counted(forked, "edge", "edges")
            ));
        }
    }
    now.check()?;
    *mesh = now;
    Ok(notes)
}

// Solidify

/// The way a point's surface looks: the mean of the different normals its corners have. A normal many corners share
/// counts once, so a side cut into more triangles does not pull it. `None` where they cancel or there are none.
fn looks(mut normals: Vec<[f32; 3]>) -> Option<(V3, Vec<V3>)> {
    normals.sort_unstable_by_key(|n| n.map(f32::to_bits));
    normals.dedup();
    let own: Vec<V3> = (normals.into_iter())
        .filter_map(|n| direction(wide(n)))
        .collect();
    let sum = (own.iter()).fold([0.0; 3], |s: V3, n| [0, 1, 2].map(|k| s[k] + n[k]));
    // What is left of normals that cancel is rounding, not a direction.
    (length(sum) > 1e-4)
        .then(|| direction(sum))
        .flatten()
        .map(|d| (d, own))
}

/// The surface given a thickness: a second skin `thickness` away along the normals, wound the other way, and a rim
/// along every open border. `offset` from -1 to 1 says where the surface that was lies in the shell: -1 the new
/// skin lies inside, 1 outside, 0 half each way.
pub fn solidify(mesh: &mut EditMesh, thickness: f32, offset: f32) -> Result<Vec<String>> {
    if !(thickness.is_finite() && thickness != 0.0) {
        return Err(refuse("The thickness is a number other than 0"));
    }
    if !(-1.0..=1.0).contains(&offset) {
        return Err(refuse(
            "Where the surface lies in the shell is a number from -1 (the new skin inside) to 1 (outside)",
        ));
    }
    if mesh.faces.is_empty() {
        return Ok(Vec::new());
    }
    room(mesh.faces.len() as u64 * 2)?;
    mesh.check()?;
    all_placed(mesh)?;
    let mut notes = Vec::new();
    let mut now = mesh.clone();
    without_folded(&mut now, &mut notes)?;
    now.drop_unused_points();
    let edges = topo::edges(&now);
    let open: Vec<Side> = (edges.values())
        .filter_map(|sides| match sides[..] {
            [side] => Some(side),
            _ => None,
        })
        .collect();
    room(now.faces.len() as u64 * 2 + open.len() as u64)?;
    let signs = signs(&now, &edges);

    // A thickness below 0 goes the other way. The skin farther out keeps the winding, so the shell is never inside
    // out, whichever of the two is the surface that was.
    let (thick, offset) = (
        f64::from(thickness).abs(),
        f64::from(offset) * f64::from(thickness).signum(),
    );
    let (out, back) = (thick * (offset + 1.0) / 2.0, thick * (offset - 1.0) / 2.0);

    let views = now.frame_keys.len() + 1;
    let mut normals: BTreeMap<PointId, Vec<Vec<[f32; 3]>>> = BTreeMap::new();
    for corner in now.faces.values().flat_map(|f| &f.corners) {
        let of = (normals.entry(corner.point)).or_insert_with(|| vec![Vec::new(); views]);
        for (list, n) in of
            .iter_mut()
            .zip(std::iter::once(&corner.normal).chain(&corner.frame_normals))
        {
            list.push(*n);
        }
    }
    let mut second: BTreeMap<PointId, PointId> = BTreeMap::new();
    let mut thinnest: Option<(f64, PointId)> = None;
    for (id, lists) in normals {
        let point = now.point(id)?.clone();
        let (mut outer, mut inner) = (point.clone(), point.clone());
        for (view, list) in lists.into_iter().enumerate() {
            let Some((way, own)) = looks(list) else {
                let place = match view.checked_sub(1).and_then(|f| now.frame_keys.get(f)) {
                    Some(key) => format!(" in vertex frame {key}"),
                    None => String::new(),
                };
                return Err(refuse(format!(
                    "The normals at point {id} cancel each other{place}: there is no side for the second skin to lie \
                     on. Split the faces that lie back to back there first. Nothing was made"
                )));
            };
            let p = wide(match view.checked_sub(1) {
                Some(f) => point.frames[f],
                None => point.at,
            });
            let moved = |by: f64| -> Result<[f32; 3]> {
                Ok([
                    held(p[0] + way[0] * by)?,
                    held(p[1] + way[1] * by)?,
                    held(p[2] + way[2] * by)?,
                ])
            };
            let (a, b) = (moved(out)?, moved(back)?);
            match view.checked_sub(1) {
                Some(f) => (outer.frames[f], inner.frames[f]) = (a, b),
                None => (outer.at, inner.at) = (a, b),
            }
            let across = own.iter().map(|n| dot(*n, way)).fold(1.0, f64::min);
            if across < 0.99 && thinnest.is_none_or(|t| across < t.0) {
                thinnest = Some((across, id));
            }
        }
        now.points.insert(id, outer);
        second.insert(id, now.add_point(inner)?);
    }

    let faces: Vec<Face> = now.faces.values().cloned().collect();
    let mut over = 0;
    for face in faces {
        // An edge that runs the other way in a skin lies where the skin has passed through itself.
        let was = positions(mesh, &face, None);
        let turns = |at: Vec<[f32; 3]>| {
            let n = was.len().min(at.len());
            let way = |p: &[[f32; 3]], k: usize| sub(wide(p[(k + 1) % n]), wide(p[k]));
            (0..n).any(|k| dot(way(&was, k), way(&at, k)) < 0.0)
        };
        over += usize::from(turns(positions(&now, &face, None)));
        let across = (face.corners.iter())
            .filter_map(|c| now.points.get(second.get(&c.point)?))
            .map(|p| p.at)
            .collect();
        over += usize::from(turns(across));
        let mut turned = face;
        // Wound the other way from the same first corner: the file's triangles of it are those of the first skin.
        turned.corners[1..].reverse();
        for corner in &mut turned.corners {
            if let Some(id) = second.get(&corner.point) {
                corner.point = *id;
            }
            corner.vertex = NO_PLACE;
            for n in std::iter::once(&mut corner.normal).chain(&mut corner.frame_normals) {
                *n = n.map(|x| 0.0 - x);
            }
        }
        turned.place = NO_PLACE;
        now.add_face(turned)?;
    }
    for side in &open {
        let face = now.face(side.face)?;
        let n = face.corners.len();
        let (a, b) = (
            face.corners[side.at].clone(),
            face.corners[(side.at + 1) % n].clone(),
        );
        let on_second = |c: &Corner| {
            let mut c = c.clone();
            c.point = second.get(&c.point).copied().unwrap_or(c.point);
            c
        };
        let (a2, b2) = (on_second(&a), on_second(&b));
        let mut corners = vec![b, a, a2, b2];
        corners.iter_mut().for_each(|c| c.vertex = NO_PLACE);
        let sign = signs.get(&side.face).copied().unwrap_or(1.0);
        topo::flat(&now, sign, &mut corners);
        let id = now.add_face(Face {
            corners,
            place: NO_PLACE,
        })?;
        topo::settled(&mut now, id)?;
    }

    if !open.is_empty() {
        notes.push(format!(
            "The rim is {}: it takes the picture's colours along the border, drawn straight across (its UVs are those \
             of the border on both sides)",
            counted(open.len(), "face", "faces")
        ));
        let mut ends: BTreeMap<PointId, usize> = BTreeMap::new();
        for (edge, sides) in &edges {
            if sides.len() == 1 {
                *ends.entry(edge.0).or_default() += 1;
                *ends.entry(edge.1).or_default() += 1;
            }
        }
        let touching: Vec<PointId> = (ends.into_iter().filter(|e| e.1 > 2).map(|e| e.0)).collect();
        if let Some(first) = touching.first() {
            notes.push(format!(
                "Borders touch at {} (the first is point {first}): more than two faces of the rim meet there",
                counted(touching.len(), "point", "points")
            ));
        }
    }
    if let Some((share, id)) = thinnest {
        notes.push(format!(
            "Where faces meet at an angle the shell is thinner, measured across a face: {} at point {id}, the thinnest",
            (thick * share.max(0.0)) as f32
        ));
    }
    if over > 0 {
        notes.push(format!(
            "{} of the shell turned over: the shell is thicker than the shape has room for there",
            counted(over, "face", "faces")
        ));
    }
    now.check()?;
    *mesh = now;
    Ok(notes)
}

// Triangulate

/// Every face of more than three corners cut into triangles, the way the file would cut it.
pub fn triangulate(mesh: &mut EditMesh) -> Result<Vec<String>> {
    let cut: Vec<FaceId> = (mesh.faces.iter())
        .filter(|(_, f)| f.corners.len() > 3)
        .map(|(id, _)| *id)
        .collect();
    if cut.is_empty() {
        return Ok(Vec::new());
    }
    let all = mesh.triangles();
    room(all as u64)?;
    mesh.check()?;
    if mesh.next_face as usize + all - mesh.faces.len() > super::MOST as usize {
        return Err(refuse("The mesh holds too many faces to edit"));
    }
    for id in &cut {
        let face = mesh.face(*id)?.clone();
        for k in 1..face.corners.len() - 1 {
            // The triangles of a face lie one after the other in the file it has its place in.
            let place = match face.place {
                NO_PLACE => NO_PLACE,
                first => first.saturating_add(k as u32 - 1),
            };
            let part = Face {
                corners: [0, k, k + 1].map(|i| face.corners[i].clone()).to_vec(),
                place,
            };
            if k == 1 {
                mesh.faces.insert(*id, part);
            } else {
                mesh.add_face(part)?;
            }
        }
    }
    Ok(vec![format!(
        "{} cut into triangles",
        counted(
            cut.len(),
            "face of more than three corners was",
            "faces of more than three corners were"
        )
    )])
}

// Smooth subdivision

/// A corner of a face on its way through the levels.
#[derive(Clone, Copy)]
struct Spoke {
    point: u32,
    uv: [f64; 2],
    /// What breaks along the edge from this corner to the next.
    edge: u8,
}

struct Patch {
    /// The face of the mesh this one takes the id of.
    id: Option<FaceId>,
    /// The corner of the mesh it grew from, for the normal of a face with no area.
    from: (FaceId, usize),
    sign: f64,
    corners: Vec<Spoke>,
}

/// One face along an edge: the edge's lower and higher point, the face and the place in it the edge leaves from.
type Walk = (u32, u32, u32, u32);

/// The edges of the patches: those of one edge one after the other.
fn walks(patches: &[Patch]) -> Vec<Walk> {
    let mut out = Vec::with_capacity(patches.iter().map(|p| p.corners.len()).sum());
    for (f, patch) in patches.iter().enumerate() {
        let n = patch.corners.len();
        for k in 0..n {
            let (a, b) = (patch.corners[k].point, patch.corners[(k + 1) % n].point);
            out.push((a.min(b), a.max(b), f as u32, k as u32));
        }
    }
    out.sort_unstable();
    out
}

fn same_edge(a: &Walk, b: &Walk) -> bool {
    (a.0, a.1) == (b.0, b.1)
}

/// What a new point is made of: old points and the middles of faces, each by its share.
type Shares = Vec<(u32, f64)>;

/// How the points of the next level are made of those of this one.
struct Rule {
    /// The middle of each face, of old points.
    middles: Vec<Shares>,
    /// Where each old point goes, and then the new point of each edge: of old points, and of the middles, which are
    /// numbered on after them.
    olds: Vec<Shares>,
    edges: Vec<Shares>,
}

impl Rule {
    /// The values at the points of the next level: the old points, the middles, the points of the edges.
    fn on<T>(&self, mut values: Vec<T>, mix: impl Fn(&[T], &Shares) -> T) -> Vec<T> {
        let old = values.len();
        for shares in &self.middles {
            let middle = mix(&values, shares);
            values.push(middle);
        }
        let mut out: Vec<T> = self.olds.iter().map(|s| mix(&values, s)).collect();
        let edges: Vec<T> = self.edges.iter().map(|s| mix(&values, s)).collect();
        out.extend(values.drain(old..));
        out.extend(edges);
        out
    }
}

/// One level: every face becomes one of four corners at each of its corners.
fn split_once(patches: &[Patch], points: usize) -> (Rule, Vec<Patch>) {
    let middles: Vec<Shares> = (patches.iter())
        .map(|p| {
            let share = 1.0 / p.corners.len() as f64;
            p.corners.iter().map(|c| (c.point, share)).collect()
        })
        .collect();
    let all = walks(patches);
    // The first corner of each patch among all of them.
    let mut starts = Vec::with_capacity(patches.len());
    let mut sum = 0usize;
    for patch in patches {
        starts.push(sum);
        sum += patch.corners.len();
    }
    let mut edge_of = vec![0u32; sum];
    let mut edges: Vec<Shares> = Vec::new();
    let mut near: Vec<Vec<u32>> = vec![Vec::new(); points];
    let mut creased: Vec<Vec<u32>> = vec![Vec::new(); points];
    for sides in all.chunk_by(same_edge) {
        let (a, b, f, k) = sides[0];
        for side in sides {
            edge_of[starts[side.2 as usize] + side.3 as usize] = edges.len() as u32;
        }
        near[a as usize].push(b);
        near[b as usize].push(a);
        // A UV seam is no crease: where the picture is cut says nothing of the shape, and every face keeps its
        // own picture places whichever way its points go.
        let edge = patches[f as usize].corners[k as usize].edge;
        if edge & (HARD | BORDER) != 0 || sides.len() != 2 {
            creased[a as usize].push(b);
            creased[b as usize].push(a);
            edges.push(vec![(a, 0.5), (b, 0.5)]);
        } else {
            let middle = |i: usize| (points as u32 + sides[i].2, 0.25);
            edges.push(vec![(a, 0.25), (b, 0.25), middle(0), middle(1)]);
        }
    }
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); points];
    for (f, patch) in patches.iter().enumerate() {
        for c in &patch.corners {
            around[c.point as usize].push(f as u32);
        }
    }
    let olds = (0..points)
        .map(|p| {
            let own = p as u32;
            match creased[p][..] {
                [a, b] => vec![(own, 0.75), (a, 0.125), (b, 0.125)],
                [] | [_] if !near[p].is_empty() => {
                    let n = near[p].len() as f64;
                    let mut shares = vec![(own, (n - 2.0) / n)];
                    shares.extend(near[p].iter().map(|q| (*q, 1.0 / (n * n))));
                    let each = 1.0 / (n * around[p].len() as f64);
                    shares.extend(around[p].iter().map(|f| (points as u32 + f, each)));
                    shares
                }
                _ => vec![(own, 1.0)],
            }
        })
        .collect();

    let first_edge = (points + patches.len()) as u32;
    let mut next = Vec::with_capacity(sum);
    for (f, patch) in patches.iter().enumerate() {
        let n = patch.corners.len();
        let mut middle = [0f64; 2];
        for c in &patch.corners {
            (0..2).for_each(|k| middle[k] += c.uv[k]);
        }
        let middle = middle.map(|x| x / n as f64);
        // Half of a sum is the same whichever side of the edge asks.
        let halfway = |k: usize| {
            let (a, b) = (patch.corners[k].uv, patch.corners[(k + 1) % n].uv);
            [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
        };
        for (k, corner) in patch.corners.iter().enumerate() {
            let before = (k + n - 1) % n;
            let on_edge = |k: usize| first_edge + edge_of[starts[f] + k];
            let spoke = |point: u32, uv: [f64; 2], edge: u8| Spoke { point, uv, edge };
            next.push(Patch {
                id: if k == 0 { patch.id } else { None },
                from: if patch.from.1 == usize::MAX {
                    (patch.from.0, k)
                } else {
                    patch.from
                },
                sign: patch.sign,
                corners: vec![
                    *corner,
                    spoke(on_edge(k), halfway(k), 0),
                    spoke((points + f) as u32, middle, 0),
                    spoke(on_edge(before), halfway(before), patch.corners[before].edge),
                ],
            });
        }
    }
    let rule = Rule {
        middles,
        olds,
        edges,
    };
    (rule, next)
}

fn mixed(values: &[V3], shares: &Shares) -> V3 {
    let mut out = [0f64; 3];
    for (i, share) in shares {
        let v = values[*i as usize];
        (0..3).for_each(|k| out[k] += v[k] * share);
    }
    out
}

/// Every bone a point follows and how much, by the bone's number.
type Bones = Vec<(u8, f64)>;

fn mixed_bones(values: &[Bones], shares: &Shares) -> Bones {
    let mut out: BTreeMap<u8, f64> = BTreeMap::new();
    for (i, share) in shares {
        for (bone, weight) in &values[*i as usize] {
            *out.entry(*bone).or_default() += weight * share;
        }
    }
    out.into_iter().collect()
}

/// The three strongest bones, their weights made to add up to 1, and whether any was left out.
fn strongest(bones: &Bones) -> (Skin, bool) {
    let mut by: Bones = bones.iter().copied().filter(|b| b.1 > 0.0).collect();
    by.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
    let more = by.len() > 3;
    by.truncate(3);
    let sum: f64 = by.iter().map(|b| b.1).sum();
    let share = |i: usize| by.get(i).map_or(0.0, |b| (b.1 / sum) as f32);
    // The last is what is left of 1 in single precision, as the weights step writes it (`super::weights`).
    let mut weights = match by.len() {
        0 | 1 => [1.0, 0.0, 0.0],
        2 => [share(0), 1.0 - share(0), 0.0],
        _ => [share(0), share(1), 1.0 - share(0) - share(1)],
    };
    // One so small that nothing is left for it.
    weights
        .iter_mut()
        .filter(|w| **w <= 0.0)
        .for_each(|w| *w = 0.0);
    let bone = |i: usize| match by.get(i) {
        Some(b) if weights[i] > 0.0 => b.0,
        _ => 0,
    };
    let bones = [bone(0), bone(1), bone(2)];
    (Skin { bones, weights }, more)
}

/// The bones of every point of `ids`; `None` for a mesh without. A weight that is no number from 0 up, or weights
/// that add up to 0, cannot be shared out and are refused.
fn bones_of(
    mesh: &EditMesh,
    ids: &[PointId],
    notes: &mut Vec<String>,
) -> Result<Option<Vec<Bones>>> {
    if !ids
        .iter()
        .any(|id| mesh.points.get(id).is_some_and(|p| p.skin.is_some()))
    {
        return Ok(None);
    }
    let (mut out, mut off) = (Vec::with_capacity(ids.len()), 0);
    for id in ids {
        let Some(skin) = mesh.point(*id)?.skin else {
            return Err(refuse(format!(
                "Point {id} has no bones and weights and others have: set its weights first. Nothing was made"
            )));
        };
        let sum: f64 = skin.weights.iter().map(|w| f64::from(*w)).sum();
        if skin.weights.iter().any(|w| !w.is_finite() || *w < 0.0) || sum <= 0.0 {
            return Err(refuse(format!(
                "The weights of point {id} are not numbers from 0 up that add up to more than 0: set them first. \
                 Nothing was made"
            )));
        }
        off += usize::from((sum - 1.0).abs() > f64::from(WEIGHT_SLACK));
        let mut by: BTreeMap<u8, f64> = BTreeMap::new();
        for slot in 0..3 {
            if skin.weights[slot] > 0.0 {
                *by.entry(skin.bones[slot]).or_default() += f64::from(skin.weights[slot]);
            }
        }
        out.push(by.into_iter().collect());
    }
    if off > 0 {
        notes.push(format!(
            "The weights of {} did not add up to 1, and do now",
            counted(off, "point", "points")
        ));
    }
    Ok(Some(out))
}

/// The normals of the finished patches in one view, a corner each in their order: smooth across every edge that is
/// not hard. `None` where the faces have no area or cancel.
fn fresh_normals(
    patches: &[Patch],
    corner_groups: &[u32],
    at: &[[f32; 3]],
) -> Vec<Option<[f32; 3]>> {
    let mut sums = vec![[0f64; 3]; corner_groups.len()];
    let mut i = 0;
    for patch in patches {
        let outline: Vec<[f32; 3]> = (patch.corners.iter())
            .map(|c| at[c.point as usize])
            .collect();
        let n = area_normal(&outline).map(|x| x * patch.sign);
        for _ in &patch.corners {
            let sum = &mut sums[corner_groups[i] as usize];
            (0..3).for_each(|k| sum[k] += n[k]);
            i += 1;
        }
    }
    (corner_groups.iter())
        .map(|g| unit(sums[*g as usize]))
        .collect()
}

/// For each corner of the patches, the first corner at its point that no hard edge or border parts it from.
fn smooth_groups(patches: &[Patch]) -> Vec<u32> {
    let mut starts = Vec::with_capacity(patches.len());
    let mut sum = 0usize;
    for patch in patches {
        starts.push(sum);
        sum += patch.corners.len();
    }
    let mut groups = Groups::new(sum);
    for sides in walks(patches).chunk_by(same_edge) {
        let [one, two] = sides else { continue };
        let corners = |w: &Walk| {
            let (f, k) = (w.2 as usize, w.3 as usize);
            let c = &patches[f].corners;
            let (a, b) = (starts[f] + k, starts[f] + (k + 1) % c.len());
            (c[k].edge, if c[k].point == w.0 { (a, b) } else { (b, a) })
        };
        let ((edge, a), (_, b)) = (corners(one), corners(two));
        if edge & (HARD | BORDER) == 0 {
            groups.join(a.0, b.0);
            groups.join(a.1, b.1);
        }
    }
    (0..sum).map(|i| groups.of(i) as u32).collect()
}

/// Every face cut into four and the surface rounded, `levels` times over (Catmull and Clark's rule). Open borders
/// and hard edges stay where they are, as creases. A UV seam is rounded over like any soft edge: the faces on
/// either side keep their own picture places.
pub fn subdivide_smooth(mesh: &mut EditMesh, levels: u32) -> Result<Vec<String>> {
    if !(1..=6).contains(&levels) {
        return Err(refuse(format!(
            "The number of levels is a whole number from 1 to 6, not {levels}"
        )));
    }
    if mesh.faces.is_empty() {
        return Ok(Vec::new());
    }
    let corners: u64 = mesh.faces.values().map(|f| f.corners.len() as u64).sum();
    room(corners.saturating_mul(4u64.pow(levels - 1)))?;
    mesh.check()?;
    all_placed(mesh)?;
    let bad = (mesh.faces.iter())
        .find(|(_, f)| (f.corners.iter().flat_map(|c| c.uv)).any(|x| !x.is_finite()));
    if let Some((id, _)) = bad {
        return Err(refuse(format!(
            "Face {id} has a UV that is no number: set it first. Nothing was made"
        )));
    }

    let mut notes = Vec::new();
    let mut now = mesh.clone();
    without_folded(&mut now, &mut notes)?;
    now.drop_unused_points();
    let ids: Vec<PointId> = now.points.keys().copied().collect();
    let edges = topo::edges(&now);
    let signs = signs(&now, &edges);
    let mut kinds: BTreeMap<(FaceId, usize), u8> = BTreeMap::new();
    let mut rounded = false;
    for sides in edges.values() {
        let kind = kind_of(&now, sides);
        rounded |= kind & (HARD | BORDER) == 0;
        kinds.extend(sides.iter().map(|s| ((s.face, s.at), kind)));
    }
    if !rounded {
        notes.push(
            "Every edge is hard or open: the faces were cut, but nothing between them was rounded. Make edges soft \
             to round over them"
                .to_owned(),
        );
    }
    let mut patches: Vec<Patch> = (now.faces.iter())
        .map(|(id, face)| Patch {
            id: Some(*id),
            from: (*id, usize::MAX),
            sign: signs.get(id).copied().unwrap_or(1.0),
            corners: (face.corners.iter().enumerate())
                .map(|(k, c)| Spoke {
                    point: ids.binary_search(&c.point).unwrap_or(0) as u32,
                    uv: c.uv.map(f64::from),
                    edge: kinds.get(&(*id, k)).copied().unwrap_or(BORDER),
                })
                .collect(),
        })
        .collect();
    let mut bones = bones_of(&now, &ids, &mut notes)?;
    // The mesh as it is, then each of its vertex frames.
    let mut views: Vec<Vec<V3>> = vec![now.points.values().map(|p| wide(p.at)).collect()];
    for f in 0..now.frame_keys.len() {
        views.push(now.points.values().map(|p| wide(p.frames[f])).collect());
    }
    for _ in 0..levels {
        let (rule, next) = split_once(&patches, views[0].len());
        for view in &mut views {
            *view = rule.on(std::mem::take(view), mixed);
        }
        bones = bones.map(|b| rule.on(b, mixed_bones));
        patches = next;
    }

    let views: Vec<Vec<[f32; 3]>> = (views.into_iter())
        .map(|view| {
            (view.into_iter())
                .map(|p| Ok([held(p[0])?, held(p[1])?, held(p[2])?]))
                .collect::<Result<_>>()
        })
        .collect::<Result<_>>()?;
    let mut fewer = 0;
    let mut all = Vec::with_capacity(views[0].len());
    for i in 0..views[0].len() {
        let skin = bones.as_ref().map(|b| {
            let (skin, more) = strongest(&b[i]);
            fewer += usize::from(more);
            skin
        });
        let point = Point {
            at: views[0][i],
            skin,
            frames: views[1..].iter().map(|v| v[i]).collect(),
        };
        all.push(match ids.get(i) {
            Some(id) => {
                now.points.insert(*id, point);
                *id
            }
            None => now.add_point(point)?,
        });
    }
    if fewer > 0 {
        notes.push(format!(
            "{} followed more than three bones: the three strongest were kept, their weights made to add up to 1",
            counted(fewer, "point", "points")
        ));
    }

    let groups = smooth_groups(&patches);
    let normals: Vec<Vec<Option<[f32; 3]>>> = (views.iter())
        .map(|at| fresh_normals(&patches, &groups, at))
        .collect();
    let old = std::mem::take(&mut now.faces);
    let mut i = 0;
    for patch in &patches {
        let from = (old.get(&patch.from.0)).and_then(|f| f.corners.get(patch.from.1));
        let mut corners = Vec::with_capacity(patch.corners.len());
        for c in &patch.corners {
            let own = |view: usize| {
                let kept = || match (from, view.checked_sub(1)) {
                    (Some(c), Some(f)) => c.frame_normals[f],
                    (Some(c), None) => c.normal,
                    (None, _) => [0.0, 0.0, 1.0],
                };
                normals[view][i].unwrap_or_else(kept)
            };
            corners.push(Corner {
                point: all[c.point as usize],
                uv: [held(c.uv[0])?, held(c.uv[1])?],
                normal: own(0),
                frame_normals: (1..views.len()).map(own).collect(),
                vertex: NO_PLACE,
            });
            i += 1;
        }
        let face = Face {
            corners,
            place: NO_PLACE,
        };
        match patch.id {
            Some(id) => {
                now.faces.insert(id, face);
            }
            None => {
                now.add_face(face)?;
            }
        }
    }
    now.check()?;
    *mesh = now;
    Ok(notes)
}

// Bevel

/// How far past the angle asked for an edge must bend, in degrees: the rounding of the file's numbers bends faces of
/// one plane by less.
const ANGLE_SLACK: f64 = 1e-3;

/// A bevel of `width` and `segments` along every edge whose two faces meet at more than `angle` degrees.
pub fn bevel_sharp(
    mesh: &mut EditMesh,
    angle: f32,
    width: f32,
    segments: u32,
) -> Result<Vec<String>> {
    if !(0.0..=180.0).contains(&angle) {
        return Err(refuse(
            "The angle a sharp edge is told by is a number from 0 to 180 degrees",
        ));
    }
    if !(width.is_finite() && width > 0.0) {
        return Err(refuse("The width of a bevel is a number above 0"));
    }
    if !(1..=64).contains(&segments) {
        return Err(refuse(format!(
            "The number of segments is a whole number from 1 to 64, not {segments}"
        )));
    }
    mesh.check()?;
    let looks: BTreeMap<FaceId, Option<V3>> = (mesh.faces.iter())
        .map(|(id, face)| (*id, direction(area_normal(&positions(mesh, face, None)))))
        .collect();
    let (mut edges, mut unknown) = (Vec::new(), 0);
    for (edge, sides) in topo::edges(mesh) {
        let [a, b] = sides[..] else { continue };
        match (looks.get(&a.face), looks.get(&b.face)) {
            (Some(Some(a)), Some(Some(b))) => {
                let bend = length(cross(*a, *b)).atan2(dot(*a, *b)).to_degrees();
                if bend > f64::from(angle) + ANGLE_SLACK {
                    edges.push([edge.0, edge.1]);
                }
            }
            _ => unknown += 1,
        }
    }
    let mut notes = Vec::new();
    if unknown > 0 {
        notes.push(format!(
            "{} beside a face with no area, which has no angle to its neighbour: not bevelled",
            counted(unknown, "edge lies", "edges lie")
        ));
    }
    if edges.is_empty() {
        notes.push(format!(
            "No edge bends by more than {angle} degrees: nothing was bevelled"
        ));
        return Ok(notes);
    }
    // A face a segment along each edge, at the least.
    room(mesh.faces.len() as u64 + edges.len() as u64 * u64::from(segments))?;
    notes.push(format!(
        "{} bevelled",
        counted(edges.len(), "edge was", "edges were")
    ));
    let bevel = Op::Bevel {
        edges,
        width,
        segments,
    };
    let mut now = mesh.clone();
    let made = bevel.on(&mut now)?;
    room(now.faces.len() as u64)?;
    *mesh = now;
    notes.extend(made.notes);
    Ok(notes)
}

// Decimate

/// The most edges at a point that may be taken away: looking for the best place to move a point to costs far more
/// the more edges it has.
const MOST_AROUND: usize = 48;

/// How much of its own direction a triangle keeps when a corner of it moves (a cosine): it never turns farther.
const LEAST_TURN: f64 = 0.2;

/// What an edge's length adds to its cost: among edges that change the shape alike, the shorter goes first.
const BY_LENGTH: f64 = 1e-3;

/// A triangle whose doubled area is below this share of its longest side, squared, has none.
const NO_AREA: f64 = 1e-9;

/// The faces around a point in the order they lie, `tris[i]` between `ring[i]` and the next. `closed`: the last lies
/// between the last of `ring` and the first; else the point is on a border, at both ends of the ring.
struct Fan {
    ring: Vec<u32>,
    tris: Vec<u32>,
    closed: bool,
}

/// The part of a fan on one side of a line through its point: from the point's new place round to the line's other
/// end. A whole fan with no line through it starts and ends at the new place.
struct Sector {
    ring: Vec<u32>,
    tris: Vec<u32>,
}

/// A point about to be moved onto a neighbour.
struct Move {
    onto: u32,
    cost: f64,
    /// How far the surface there may then lie from the one the mesh began with.
    off: f64,
    gone: Vec<u32>,
    /// The triangles that stay, each with the corner it takes in place of its corner at the point.
    kept: Vec<(u32, u32)>,
}

/// How far a patch of triangles around `apex` lies from the triangles that its border makes seen from the border's
/// first point, measured along the patch's own direction: no point of either lies farther from the other. `None`
/// when one of the two folds over seen from there, and nothing can be said this way. With it, where the apex lies in
/// the new triangles: the place in the ring of a triangle's second corner, and its shares of the three corners.
///
/// The two are flat between the places where their lines cross, so they are farthest apart at one of those.
fn patch_gap(apex: V3, ring: &[V3], closed: bool) -> Option<(f64, usize, V3)> {
    let last = ring.len() - 1;
    let spans = if closed { ring.len() } else { last };
    let arms: Vec<V3> = ring.iter().map(|p| sub(*p, apex)).collect();
    let mut n = [0f64; 3];
    for i in 0..spans {
        let c = cross(arms[i], arms[(i + 1) % ring.len()]);
        (0..3).for_each(|k| n[k] += c[k]);
    }
    let n = direction(n)?;
    let axis = if n[0].abs() < 0.6 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = direction(cross(axis, n))?;
    let e2 = cross(n, e1);
    let flat: Vec<[f64; 2]> = arms.iter().map(|a| [dot(*a, e1), dot(*a, e2)]).collect();
    let high: Vec<f64> = arms.iter().map(|a| dot(*a, n)).collect();
    let turn = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let less = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let size = |a: [f64; 2]| a[0] * a[0] + a[1] * a[1];
    let left = |a: [f64; 2], b: [f64; 2]| turn(a, b) > 1e-12 * (size(a) * size(b)).sqrt();
    if !(0..spans).all(|i| left(flat[i], flat[(i + 1) % ring.len()])) {
        return None;
    }
    let first = flat[0];
    if !(1..last).all(|i| left(less(flat[i], first), less(flat[i + 1], first))) {
        return None;
    }
    if closed {
        // Once round the apex, not twice.
        let below = |p: [f64; 2]| {
            let t = turn(first, p);
            t < 0.0 || (t == 0.0 && first[0] * p[0] + first[1] * p[1] < 0.0)
        };
        let rounds = (0..spans)
            .filter(|&i| below(flat[i]) && !below(flat[(i + 1) % ring.len()]))
            .count();
        if rounds != 1 {
            return None;
        }
    } else if !(1..last).all(|i| turn(first, flat[i]) > 0.0) {
        return None;
    }

    let mut gap = 0f64;
    let mut spot = (1, [1.0, 0.0, 0.0]);
    if closed {
        let mut best = f64::NEG_INFINITY;
        for i in 1..last {
            let (b, c) = (flat[i], flat[i + 1]);
            let whole = turn(less(b, first), less(c, first));
            let shares = [turn(b, c), turn(c, first), turn(first, b)].map(|x| x / whole);
            let least = shares.iter().copied().fold(f64::INFINITY, f64::min);
            if least > best {
                best = least;
                spot = (i, shares);
            }
        }
        if best < -1e-9 {
            return None;
        }
        let (i, s) = spot;
        gap = (s[0] * high[0] + s[1] * high[i] + s[2] * high[i + 1]).abs();
    }
    for j in 2..last {
        let way = less(flat[j], first);
        for i in 1..ring.len() {
            let across = turn(flat[i], way);
            if i == j || across.abs() <= 1e-12 * (size(flat[i]) * size(way)).sqrt() {
                continue;
            }
            // s * flat[i] = first + t * way
            let s = turn(first, way) / across;
            let t = turn(first, flat[i]) / across;
            if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
                let there = s * high[i] - (high[0] + t * (high[j] - high[0]));
                gap = gap.max(there.abs());
            }
        }
    }
    Some((gap, spot.0, spot.1))
}

/// A mesh of triangles that points are taken from, one at a time.
struct Thinner {
    /// Where every point lies: in the mesh as it is, then in each vertex frame.
    views: Vec<Vec<V3>>,
    skins: Vec<Option<Skin>>,
    /// Every corner the mesh began with; a triangle that changes takes another of them.
    corners: Vec<Corner>,
    /// The point each stands on.
    on: Vec<u32>,
    /// Each triangle's corners; `None` once it is gone.
    tris: Vec<Option<[u32; 3]>>,
    changed: Vec<bool>,
    /// For each triangle, how far any place on it may lie from the surface the mesh began with, and the other way.
    off: Vec<f64>,
    /// The triangles at each point.
    stars: Vec<Vec<u32>>,
}

impl Thinner {
    fn points(&self, tri: u32) -> [u32; 3] {
        self.tris[tri as usize].map_or([u32::MAX; 3], |c| c.map(|c| self.on[c as usize]))
    }

    fn corner_at(&self, tri: u32, point: u32) -> Option<u32> {
        (self.tris[tri as usize]?.into_iter()).find(|c| self.on[*c as usize] == point)
    }

    fn breaks(&self, a: Option<u32>, b: Option<u32>) -> u8 {
        match (a, b) {
            (Some(a), Some(b)) => breaks(&self.corners[a as usize], &self.corners[b as usize]),
            _ => BORDER,
        }
    }

    /// The triangles at both of two points.
    fn along(&self, a: u32, b: u32) -> impl Iterator<Item = u32> + '_ {
        let (from, other) = if self.stars[a as usize].len() <= self.stars[b as usize].len() {
            (a, b)
        } else {
            (b, a)
        };
        (self.stars[from as usize].iter().copied())
            .filter(move |t| self.points(*t).contains(&other))
    }

    fn edge_kind(&self, a: u32, b: u32) -> u8 {
        let all: Vec<u32> = self.along(a, b).take(3).collect();
        let [one, two] = all[..] else { return BORDER };
        self.breaks(self.corner_at(one, a), self.corner_at(two, a))
            | self.breaks(self.corner_at(one, b), self.corner_at(two, b))
    }

    /// The fan at a point; `None` where the faces around it are not one fan, all wound alike, or are too many.
    fn fan(&self, u: u32) -> Option<Fan> {
        let star = &self.stars[u as usize];
        if star.is_empty() || star.len() > MOST_AROUND {
            return None;
        }
        // Each triangle as it is walked from `u`: to its next point, and from there to its last.
        let spans: Vec<(u32, u32, u32)> = (star.iter())
            .filter_map(|&t| {
                let p = self.points(t);
                let k = p.iter().position(|x| *x == u)?;
                Some((p[(k + 1) % 3], p[(k + 2) % 3], t))
            })
            .collect();
        for (i, a) in spans.iter().enumerate() {
            if spans[..i].iter().any(|b| a.0 == b.0 || a.1 == b.1) {
                return None;
            }
        }
        let starts: Vec<u32> = (spans.iter().map(|s| s.0))
            .filter(|p| spans.iter().all(|s| s.1 != *p))
            .collect();
        let (closed, first) = match starts[..] {
            [] => (true, spans.first()?.0),
            [one] => (false, one),
            _ => return None,
        };
        let (mut ring, mut tris, mut at) = (vec![first], Vec::new(), first);
        while let Some(span) = spans.iter().find(|s| s.0 == at) {
            tris.push(span.2);
            at = span.1;
            if at == first {
                break;
            }
            ring.push(at);
        }
        (tris.len() == spans.len()).then_some(Fan { ring, tris, closed })
    }

    /// What breaks along the edge from `u` to each point of its ring.
    fn lines(&self, u: u32, fan: &Fan) -> Vec<u8> {
        let n = fan.ring.len();
        (0..n)
            .map(|i| {
                if !fan.closed && (i == 0 || i == n - 1) {
                    return BORDER;
                }
                let (a, b) = (
                    fan.tris[(i + fan.tris.len() - 1) % fan.tris.len()],
                    fan.tris[i],
                );
                let far = fan.ring[i];
                self.breaks(self.corner_at(a, u), self.corner_at(b, u))
                    | self.breaks(self.corner_at(a, far), self.corner_at(b, far))
            })
            .collect()
    }

    /// The fan from place `i` of its ring round to place `to`; all the way round where the two are one.
    fn sector(fan: &Fan, i: usize, to: usize, onward: bool) -> Sector {
        let n = fan.ring.len();
        let (mut ring, mut tris, mut at) = (vec![fan.ring[i]], Vec::new(), i);
        loop {
            let next = if onward {
                tris.push(fan.tris[at]);
                (at + 1) % n
            } else {
                let next = (at + n - 1) % n;
                tris.push(fan.tris[next]);
                next
            };
            if next == i {
                break;
            }
            ring.push(fan.ring[next]);
            at = next;
            if at == to {
                break;
            }
        }
        Sector { ring, tris }
    }

    /// The best neighbour for `u` to move onto, when there is one that breaks nothing and keeps the surface within
    /// `most` of where it was.
    fn best(&self, u: u32, most: f64) -> Option<Move> {
        let fan = self.fan(u)?;
        if fan.closed && fan.ring.len() < 3 {
            return None;
        }
        let lines = self.lines(u, &fan);
        let on_line: Vec<usize> = (0..lines.len()).filter(|&i| lines[i] != 0).collect();
        let tries: Vec<(usize, Option<usize>)> = match on_line[..] {
            [] => (0..lines.len()).map(|i| (i, None)).collect(),
            // On a border, a seam or a hard edge the point goes only along it.
            [a, b] if lines[a] == lines[b] => vec![(a, Some(b)), (b, Some(a))],
            _ => return None,
        };
        let mut best: Option<Move> = None;
        for (i, end) in tries {
            if let Some(found) = self.attempt(u, &fan, i, end, lines[i], most)
                && best
                    .as_ref()
                    .is_none_or(|b| (found.cost, found.onto) < (b.cost, b.onto))
            {
                best = Some(found);
            }
        }
        best
    }

    fn attempt(
        &self,
        u: u32,
        fan: &Fan,
        i: usize,
        end: Option<usize>,
        line: u8,
        most: f64,
    ) -> Option<Move> {
        let (n, v) = (fan.ring.len(), fan.ring[i]);
        // Another way from `v` to a point around `u` would become an edge of more than two faces.
        for (j, q) in fan.ring.iter().enumerate() {
            let beside = j.abs_diff(i) == 1 || (fan.closed && j.abs_diff(i) == n - 1);
            if j != i && !beside && self.along(*q, v).next().is_some() {
                return None;
            }
        }
        let sectors: Vec<Sector> = match end {
            None => vec![Self::sector(fan, i, i, true)],
            Some(w) if fan.closed => vec![
                Self::sector(fan, i, w, true),
                Self::sector(fan, i, w, false),
            ],
            Some(w) => vec![Self::sector(fan, i, w, i < w)],
        };
        let mut sides: Vec<(Option<u32>, Option<u32>)> = Vec::new();
        let (mut gone, mut kept) = (Vec::new(), Vec::new());
        for sector in &sectors {
            let (&first, &last) = (sector.tris.first()?, sector.tris.last()?);
            let corner = self.corner_at(first, v)?;
            if let Some(w) = end {
                let w = fan.ring[w];
                // The line would be laid onto another line, and the faces between would be lost.
                if sector.tris.len() == 1 && self.edge_kind(v, w) != 0 {
                    return None;
                }
                sides.push((Some(corner), self.corner_at(last, w)));
            }
            for &t in &sector.tris {
                if self.points(t).contains(&v) {
                    gone.push(t);
                } else {
                    kept.push((t, corner));
                }
            }
        }
        // What broke along the line still breaks along its new edge.
        if let [a, b] = sides[..]
            && self.breaks(a.0, b.0) | self.breaks(a.1, b.1) != line
        {
            return None;
        }
        for &(t, corner) in &kept {
            if !self.stays_up(t, u, v, corner) {
                return None;
            }
        }

        let (mut gap, mut slide) = (0f64, 0f64);
        for (k, at) in self.views.iter().enumerate() {
            let (by, picture) = self.moved_by(at, u, v, &sectors, end.is_some());
            gap = gap.max(by);
            if k == 0 {
                slide = picture;
            }
        }
        let before = (fan.tris.iter()).fold(0f64, |m, t| m.max(self.off[*t as usize]));
        let off = before + gap;
        if off.is_nan() || off > most {
            return None;
        }
        let long = length(sub(self.views[0][u as usize], self.views[0][v as usize]));
        let bones = match (&self.skins[u as usize], &self.skins[v as usize]) {
            (Some(a), Some(b)) => bones_apart(a, b),
            _ => 0.0,
        };
        let cost = off + slide + long * (bones + BY_LENGTH);
        cost.is_finite().then_some(Move {
            onto: v,
            cost,
            off,
            gone,
            kept,
        })
    }

    /// Whether the triangle still looks the way it did, has area, and is not there already, once its corner at `u` is
    /// `corner`, at `v`.
    fn stays_up(&self, tri: u32, u: u32, v: u32, corner: u32) -> bool {
        let Some(own) = self.tris[tri as usize] else {
            return false;
        };
        let was = self.points(tri);
        let is = was.map(|p| if p == u { v } else { p });
        let others: Vec<u32> = was.into_iter().filter(|p| *p != u).collect();
        let [a, b] = others[..] else { return false };
        if self.along(a, b).any(|t| self.points(t).contains(&v)) {
            return false;
        }
        let new = own.map(|c| if self.on[c as usize] == u { corner } else { c });
        self.views.iter().enumerate().all(|(view, at)| {
            let area = |p: [u32; 3]| {
                let [a, b, c] = p.map(|p| at[p as usize]);
                let (x, y, z) = (sub(b, a), sub(c, a), sub(c, b));
                let reach = dot(x, x).max(dot(y, y)).max(dot(z, z));
                (cross(x, y), reach)
            };
            let ((old, reach_old), (now, reach_now)) = (area(was), area(is));
            let (long_old, long_now) = (length(old), length(now));
            if long_old <= NO_AREA * reach_old {
                // One with no area looked no way: it may not begin to look against its normals.
                return long_now <= NO_AREA * reach_now
                    || self.agrees(new, view, now) * self.lean(tri, u, view) >= 0.0;
            }
            if long_now <= NO_AREA * reach_now || dot(old, now) < LEAST_TURN * long_old * long_now {
                return false;
            }
            let (before, after) = (self.agrees(own, view, old), self.agrees(new, view, now));
            if before == 0.0 {
                return true;
            }
            // Nor may it look against the normal of one corner more than it did.
            before * after > 0.0
                && self.against(new, view, now.map(|x| x * before.signum()))
                    <= self.against(own, view, old.map(|x| x * before.signum()))
        })
    }

    /// How many of the corners have a normal that points against `n`.
    fn against(&self, corners: [u32; 3], view: usize, n: V3) -> usize {
        (corners.iter())
            .filter(|c| dot(n, wide(self.normal(**c, view))) < 0.0)
            .count()
    }

    fn normal(&self, corner: u32, view: usize) -> [f32; 3] {
        let corner = &self.corners[corner as usize];
        match view.checked_sub(1) {
            Some(f) => corner.frame_normals[f],
            None => corner.normal,
        }
    }

    /// How far a triangle that looks along `n` agrees with the normals of its corners.
    fn agrees(&self, corners: [u32; 3], view: usize, n: V3) -> f64 {
        (corners.iter())
            .map(|c| dot(n, wide(self.normal(*c, view))))
            .filter(|d| d.is_finite())
            .sum()
    }

    /// How far the other triangles at `u` agree with their normals, together.
    fn lean(&self, but: u32, u: u32, view: usize) -> f64 {
        (self.stars[u as usize].iter())
            .filter(|t| **t != but)
            .filter_map(|t| {
                let [a, b, c] = self.points(*t).map(|p| self.views[view][p as usize]);
                Some(self.agrees(self.tris[*t as usize]?, view, cross(sub(b, a), sub(c, a))))
            })
            .sum()
    }

    /// How far the surface moves where `u` goes onto `v`: no place of the old one lies farther from the new one, nor
    /// the other way round. And how far the picture slides over it at `u`.
    ///
    /// Drawing `u` straight to `v` moves nothing by more than the distance between them, so that always holds; where
    /// [`patch_gap`] can tell, it is far less. On a line, `u` is first drawn to the nearest place of the line's new
    /// edge, and each side is looked at from there.
    fn moved_by(&self, at: &[V3], u: u32, v: u32, sectors: &[Sector], on_line: bool) -> (f64, f64) {
        let (from, to) = (at[u as usize], at[v as usize]);
        let whole = length(sub(from, to));
        let uv = |tri: Option<&u32>, point: u32| {
            (tri.and_then(|t| self.corner_at(*t, point)))
                .map_or([0.0; 2], |c| self.corners[c as usize].uv.map(f64::from))
        };
        let slide = |own: [f64; 2], onto: [f64; 2], there: [f64; 2]| {
            let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
            let all = far(own, onto);
            if all > 0.0 {
                far(own, there) / all * whole
            } else {
                0.0
            }
        };
        if !on_line {
            let Some(sector) = sectors.first() else {
                return (whole, whole);
            };
            let ring: Vec<V3> = sector.ring.iter().map(|p| at[*p as usize]).collect();
            let Some((gap, i, s)) = patch_gap(from, &ring, true) else {
                return (whole, whole);
            };
            let first = sector.tris.first();
            let onto = uv(first, v);
            let (b, c) = (
                uv(sector.tris.get(i), sector.ring[i]),
                uv(sector.tris.get(i), sector.ring[i + 1]),
            );
            let there = [0, 1].map(|k| s[0] * onto[k] + s[1] * b[k] + s[2] * c[k]);
            return (gap.min(whole), slide(uv(first, u), onto, there));
        }
        let (mut gap, mut picture) = (0f64, 0f64);
        for sector in sectors {
            let Some(&w) = sector.ring.last() else {
                return (whole, whole);
            };
            let end = at[w as usize];
            let way = sub(end, to);
            let t = if dot(way, way) > 0.0 {
                (dot(sub(from, to), way) / dot(way, way)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let foot = [0, 1, 2].map(|k| to[k] + way[k] * t);
            let aside = length(sub(from, foot));
            let (first, last) = (sector.tris.first(), sector.tris.last());
            let (onto, far) = (uv(first, v), uv(last, w));
            let there = [0, 1].map(|k| onto[k] + (far[k] - onto[k]) * t);
            picture = picture.max(slide(uv(first, u), onto, there));
            if sector.tris.len() == 1 {
                gap = gap.max(aside);
                continue;
            }
            let ring: Vec<V3> = sector.ring.iter().map(|p| at[*p as usize]).collect();
            gap = gap.max(match patch_gap(foot, &ring, false) {
                Some((more, _, _)) => aside + more,
                None => whole,
            });
        }
        (gap.min(whole), picture)
    }

    /// The point goes onto its neighbour. Answers the points whose faces changed.
    fn make(&mut self, u: u32, plan: &Move) -> Vec<u32> {
        let mut touched: BTreeSet<u32> = BTreeSet::new();
        for t in std::mem::take(&mut self.stars[u as usize]) {
            touched.extend(self.points(t));
        }
        touched.remove(&u);
        for t in &plan.gone {
            for p in self.points(*t) {
                self.stars[p as usize].retain(|x| x != t);
            }
            self.tris[*t as usize] = None;
        }
        for &(t, corner) in &plan.kept {
            if let Some(own) = &mut self.tris[t as usize] {
                for c in own {
                    if self.on[*c as usize] == u {
                        *c = corner;
                    }
                }
            }
            self.changed[t as usize] = true;
            self.off[t as usize] = plan.off;
            self.stars[plan.onto as usize].push(t);
        }
        touched.into_iter().collect()
    }
}

/// How differently two points follow their bones: 0 alike, 2 no bone in common.
fn bones_apart(a: &Skin, b: &Skin) -> f64 {
    let mut by: BTreeMap<u8, f64> = BTreeMap::new();
    for slot in 0..3 {
        for (skin, sign) in [(a, 1.0), (b, -1.0)] {
            if skin.weights[slot].is_finite() && skin.weights[slot] != 0.0 {
                *by.entry(skin.bones[slot]).or_default() += sign * f64::from(skin.weights[slot]);
            }
        }
    }
    by.values().map(|w| w.abs()).sum()
}

/// Fewer triangles: edges are taken away, the cheapest first, until `keep` (above 0, up to 1) of the triangles are
/// left or the next would move the surface farther than `tolerance` from where it was.
///
/// An edge goes by one end moving onto the other, so every point, UV, normal, weight and frame left is one the mesh
/// had. A point on an open border, a UV seam or a hard edge moves only along it, and one where more than two such
/// lines meet, or where one ends, stays. So do a point where the surface forks and one with more than 48 faces.
///
/// `tolerance` (0: no limit) bounds the distance between the surface the mesh had and the one it has then, both ways:
/// no place on either, points and faces alike, lies farther than that from the nearest place on the other. It holds
/// in the mesh as it is and in every vertex frame. Each edge taken away adds how far it moves the surface there, at
/// most, to how far the faces there were off already; the sum is what is held to the tolerance, so the real distance
/// is often smaller. It does not bound how far the picture slides over the surface, nor a character's shape once its
/// bones move: those only make an edge cost more.
pub fn decimate(mesh: &mut EditMesh, keep: f32, tolerance: f32) -> Result<Vec<String>> {
    if !(keep > 0.0 && keep <= 1.0) {
        return Err(refuse(
            "The share of the triangles to keep is a number above 0, up to 1",
        ));
    }
    if !(tolerance.is_finite() && tolerance >= 0.0) {
        return Err(refuse(
            "How far the surface may move is a number, 0 (no limit) or more",
        ));
    }
    if keep == 1.0 || mesh.faces.is_empty() {
        return Ok(Vec::new());
    }
    let before = mesh.triangles();
    let target = ((before as f64 * f64::from(keep)).round() as usize).max(1);
    room(target as u64)?;
    mesh.check()?;
    all_placed(mesh)?;
    let mut now = mesh.clone();
    let mut notes = triangulate(&mut now)?;
    without_folded(&mut now, &mut notes)?;
    now.drop_unused_points();

    let ids: Vec<PointId> = now.points.keys().copied().collect();
    let faces: Vec<FaceId> = now.faces.keys().copied().collect();
    let mut views: Vec<Vec<V3>> = vec![now.points.values().map(|p| wide(p.at)).collect()];
    for f in 0..now.frame_keys.len() {
        views.push(now.points.values().map(|p| wide(p.frames[f])).collect());
    }
    let mut work = Thinner {
        views,
        skins: now.points.values().map(|p| p.skin).collect(),
        corners: Vec::with_capacity(faces.len() * 3),
        on: Vec::with_capacity(faces.len() * 3),
        tris: Vec::with_capacity(faces.len()),
        changed: vec![false; faces.len()],
        off: vec![0.0; faces.len()],
        stars: vec![Vec::new(); ids.len()],
    };
    for (t, face) in now.faces.values().enumerate() {
        let first = work.corners.len() as u32;
        for corner in &face.corners {
            let point = ids.binary_search(&corner.point).unwrap_or(0) as u32;
            work.stars[point as usize].push(t as u32);
            work.on.push(point);
            work.corners.push(corner.clone());
        }
        work.tris.push(Some([first, first + 1, first + 2]));
    }

    let most = if tolerance > 0.0 {
        f64::from(tolerance)
    } else {
        f64::INFINITY
    };
    // The cost, the point, and which of its evaluations it is. Costs are never below 0, and the bits of such numbers
    // sort as the numbers do.
    let mut open: BinaryHeap<Reverse<(u64, u32, u32)>> = BinaryHeap::new();
    let mut turns = vec![0u32; ids.len()];
    for u in 0..ids.len() as u32 {
        if let Some(plan) = work.best(u, most) {
            open.push(Reverse((plan.cost.to_bits(), u, 0)));
        }
    }
    let mut left = faces.len();
    while left > target
        && let Some(Reverse((cost, u, turn))) = open.pop()
    {
        if turns[u as usize] != turn {
            continue;
        }
        // Its own faces are as they were, but those of the point it goes to may not be.
        let Some(plan) = work.best(u, most) else {
            continue;
        };
        if plan.cost.to_bits() > cost {
            open.push(Reverse((plan.cost.to_bits(), u, turn)));
            continue;
        }
        left -= plan.gone.len();
        for p in work.make(u, &plan) {
            turns[p as usize] += 1;
            if let Some(next) = work.best(p, most) {
                open.push(Reverse((next.cost.to_bits(), p, turns[p as usize])));
            }
        }
    }

    let why = if left <= target {
        "the share asked for was reached"
    } else if most.is_finite()
        && (0..ids.len() as u32).any(|u| work.best(u, f64::INFINITY).is_some())
    {
        "the next edge would move the surface farther than the tolerance"
    } else {
        "no other edge can go without turning a face over or breaking a border, a UV seam or a hard edge"
    };
    notes.push(format!("{before} triangles became {left}: {why}"));
    for (t, id) in faces.iter().enumerate() {
        match work.tris[t] {
            None => {
                now.faces.remove(id);
            }
            Some(own) if work.changed[t] => {
                let corners = own.map(|c| work.corners[c as usize].clone()).to_vec();
                let place = NO_PLACE;
                now.faces.insert(*id, Face { corners, place });
            }
            Some(_) => {}
        }
    }
    now.drop_unused_points();
    now.check()?;
    *mesh = now;
    Ok(notes)
}

#[cfg(test)]
#[path = "stack_shape_tests.rs"]
mod tests;
