//! The edits that cut through faces and reshape along edges: subdivide, loop cut, knife, slide, bevel.
//!
//! A new point on an edge is one point for every face along it, and each face gives it a corner from its own two
//! corners there. That corner is always worked out from the edge's lower point to its higher, whichever way the face
//! walks it, so two faces whose UVs agree along the edge agree at the new point to the bit and no seam opens.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::file::MOST_TRIANGLES;
use super::ops::{KnifeAt, Outcome};
use super::ops_shape::{area_normal, chosen_faces, positions};
use super::topo::{self, Edge, Side};
use super::{Corner, EditMesh, Face, FaceId, NO_PLACE, Point, PointId, refuse};
use crate::error::{FormatError, Result};

/// The most cuts or segments one edit makes.
const MOST_PARTS: u32 = 64;

/// The most of an edge a bevel moves a point along it.
const MOST_OF_EDGE: f64 = 0.9;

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

fn place_of(mesh: &EditMesh, id: PointId) -> Result<V3> {
    Ok(mesh.point(id)?.at.map(f64::from))
}

fn nothing_chosen() -> FormatError {
    refuse("Nothing is selected for this edit")
}

fn parts_ok(what: &str, n: u32) -> Result<()> {
    if !(1..=MOST_PARTS).contains(&n) {
        return Err(refuse(format!(
            "The number of {what} is a whole number from 1 to {MOST_PARTS}, not {n}"
        )));
    }
    Ok(())
}

fn share_ok(what: &str, t: f32) -> Result<f64> {
    if !(t.is_finite() && t > 0.0 && t < 1.0) {
        return Err(refuse(format!(
            "{what} lies between the two ends of an edge: a number above 0 and below 1"
        )));
    }
    Ok(f64::from(t))
}

fn room_ok(triangles: usize) -> Result<()> {
    if triangles > MOST_TRIANGLES {
        return Err(refuse(format!(
            "The mesh would have {triangles} triangles: the client reads {MOST_TRIANGLES} at most. Nothing was made"
        )));
    }
    Ok(())
}

/// A new point on an edge, and how far along it lies from the edge's lower point.
#[derive(Debug, Clone, Copy)]
struct Spot {
    point: PointId,
    low: f64,
}

/// The new points of each cut edge, from its lower point to its higher.
type Spots = BTreeMap<Edge, Vec<Spot>>;

fn add_spot(mesh: &mut EditMesh, edge: Edge, low: f64) -> Result<Spot> {
    let made = topo::mixed_point(mesh, &[(edge.0, 1.0 - low), (edge.1, low)])?;
    Ok(Spot {
        point: mesh.add_point(made)?,
        low,
    })
}

/// The corner a face has at a new point of its edge between the corners `a` and `b`.
fn along(spot: Spot, a: &Corner, b: &Corner) -> Result<Corner> {
    let (low, high) = if a.point <= b.point { (a, b) } else { (b, a) };
    topo::mixed_corner(spot.point, &[(low, 1.0 - spot.low), (high, spot.low)])
}

/// The new points between two corners of a face, in the order from `a` to `b`.
fn between(spots: &Spots, a: PointId, b: PointId) -> Vec<Spot> {
    let mut found = spots.get(&topo::edge(a, b)).cloned().unwrap_or_default();
    if a > b {
        found.reverse();
    }
    found
}

/// The corners from `a` to `b`, both of them and what lies on the edge between.
fn walked(spots: &Spots, a: &Corner, b: &Corner) -> Result<Vec<Corner>> {
    let mut out = vec![a.clone()];
    for spot in between(spots, a.point, b.point) {
        out.push(along(spot, a, b)?);
    }
    out.push(b.clone());
    Ok(out)
}

/// Every face that still walks a cut edge whole takes the edge's new points into its outline. Answers those faces.
fn take_spots(mesh: &mut EditMesh, spots: &Spots) -> Result<Vec<FaceId>> {
    let mut reshaped: Vec<(FaceId, Vec<Corner>)> = Vec::new();
    for (id, face) in &mesh.faces {
        let n = face.corners.len();
        let cut = (0..n).any(|k| {
            spots.contains_key(&topo::edge(
                face.corners[k].point,
                face.corners[(k + 1) % n].point,
            ))
        });
        if !cut {
            continue;
        }
        let mut corners = Vec::with_capacity(n + 1);
        for k in 0..n {
            let mut run = walked(spots, &face.corners[k], &face.corners[(k + 1) % n])?;
            run.pop();
            corners.append(&mut run);
        }
        reshaped.push((*id, corners));
    }
    let ids = reshaped.iter().map(|r| r.0).collect();
    for (id, corners) in reshaped {
        put(mesh, id, corners);
    }
    Ok(ids)
}

fn put(mesh: &mut EditMesh, id: FaceId, corners: Vec<Corner>) {
    let place = NO_PLACE;
    mesh.faces.insert(id, Face { corners, place });
}

/// The face `id` becomes `parts`: the first keeps the id.
fn put_parts(mesh: &mut EditMesh, id: FaceId, parts: Vec<Vec<Corner>>) -> Result<Vec<FaceId>> {
    let mut out = Vec::with_capacity(parts.len());
    for (i, corners) in parts.into_iter().enumerate() {
        if i == 0 {
            put(mesh, id, corners);
            out.push(id);
        } else {
            let place = NO_PLACE;
            out.push(mesh.add_face(Face { corners, place })?);
        }
    }
    Ok(out)
}

fn settle(mesh: &mut EditMesh, ids: impl IntoIterator<Item = FaceId>) -> Result<Vec<FaceId>> {
    let mut out = Vec::new();
    for id in ids {
        out.extend(topo::settled(mesh, id)?);
    }
    Ok(out)
}

/// Whether every corner of the face stands on a point of its own.
fn simple(face: &Face) -> bool {
    let points: BTreeSet<PointId> = face.corners.iter().map(|c| c.point).collect();
    points.len() == face.corners.len()
}

/// A corner inside a face, made of the face's own corners; one with no share is left out.
fn inner(mesh: &mut EditMesh, parts: &[(&Corner, f64)]) -> Result<Corner> {
    let of: Vec<(PointId, f64)> = parts.iter().map(|(c, s)| (c.point, *s)).collect();
    let made = topo::mixed_point(mesh, &of)?;
    let point = mesh.add_point(made)?;
    topo::mixed_corner(point, parts)
}

/// A four-cornered face as `n` by `n` faces of four corners.
fn quads(mesh: &mut EditMesh, c: &[Corner], n: u32, spots: &Spots) -> Result<Vec<Vec<Corner>>> {
    let (top, bottom) = (walked(spots, &c[0], &c[1])?, walked(spots, &c[3], &c[2])?);
    let (left, right) = (walked(spots, &c[0], &c[3])?, walked(spots, &c[1], &c[2])?);
    let last = n as usize;
    let mut grid = vec![top];
    for j in 1..n {
        let v = f64::from(j) / f64::from(n);
        let mut row = vec![left[j as usize].clone()];
        for i in 1..n {
            let u = f64::from(i) / f64::from(n);
            let shares = [
                (&c[0], (1.0 - u) * (1.0 - v)),
                (&c[1], u * (1.0 - v)),
                (&c[2], u * v),
                (&c[3], (1.0 - u) * v),
            ];
            row.push(inner(mesh, &shares)?);
        }
        row.push(right[j as usize].clone());
        grid.push(row);
    }
    grid.push(bottom);
    let mut out = Vec::with_capacity(last * last);
    for j in 0..last {
        for i in 0..last {
            out.push(vec![
                grid[j][i].clone(),
                grid[j][i + 1].clone(),
                grid[j + 1][i + 1].clone(),
                grid[j + 1][i].clone(),
            ]);
        }
    }
    Ok(out)
}

/// A three-cornered face as `n` times `n` faces of three corners.
fn triangles(mesh: &mut EditMesh, c: &[Corner], n: u32, spots: &Spots) -> Result<Vec<Vec<Corner>>> {
    let (top, slope) = (walked(spots, &c[0], &c[1])?, walked(spots, &c[1], &c[2])?);
    let left = walked(spots, &c[0], &c[2])?;
    let last = n as usize;
    let mut grid = vec![top];
    for j in 1..n {
        let mut row = vec![left[j as usize].clone()];
        for i in 1..n - j {
            let of = |k: u32| f64::from(k) / f64::from(n);
            row.push(inner(
                mesh,
                &[(&c[0], of(n - i - j)), (&c[1], of(i)), (&c[2], of(j))],
            )?);
        }
        row.push(slope[j as usize].clone());
        grid.push(row);
    }
    grid.push(vec![c[2].clone()]);
    let mut out = Vec::with_capacity(last * last);
    for j in 0..last {
        for i in 0..last - j {
            out.push(vec![
                grid[j][i].clone(),
                grid[j][i + 1].clone(),
                grid[j + 1][i].clone(),
            ]);
            if i + 1 < last - j {
                out.push(vec![
                    grid[j][i + 1].clone(),
                    grid[j + 1][i + 1].clone(),
                    grid[j + 1][i].clone(),
                ]);
            }
        }
    }
    Ok(out)
}

/// An edit that can still be refused once it has begun, made on a copy: a refusal leaves the mesh as it was.
fn whole(
    mesh: &mut EditMesh,
    edit: impl FnOnce(&mut EditMesh) -> Result<Outcome>,
) -> Result<Outcome> {
    let mut copy = mesh.clone();
    let made = edit(&mut copy)?;
    *mesh = copy;
    Ok(made)
}

pub(super) fn subdivide(mesh: &mut EditMesh, faces: &[FaceId], cuts: u32) -> Result<Outcome> {
    whole(mesh, |mesh| subdivided(mesh, faces, cuts))
}

pub(super) fn loop_cut(
    mesh: &mut EditMesh,
    edge: [PointId; 2],
    cuts: u32,
    at: f32,
) -> Result<Outcome> {
    whole(mesh, |mesh| loop_made(mesh, edge, cuts, at))
}

pub(super) fn knife(mesh: &mut EditMesh, path: &[KnifeAt]) -> Result<Outcome> {
    whole(mesh, |mesh| knifed(mesh, path))
}

pub(super) fn slide(mesh: &mut EditMesh, rails: &[[PointId; 2]], at: f32) -> Result<Outcome> {
    whole(mesh, |mesh| slid(mesh, rails, at))
}

pub(super) fn bevel(
    mesh: &mut EditMesh,
    edges: &[[PointId; 2]],
    width: f32,
    segments: u32,
) -> Result<Outcome> {
    whole(mesh, |mesh| bevelled(mesh, edges, width, segments))
}

fn subdivided(mesh: &mut EditMesh, faces: &[FaceId], cuts: u32) -> Result<Outcome> {
    chosen_faces(mesh, faces)?;
    parts_ok("cuts", cuts)?;
    let n = cuts as usize + 1;
    let mut notes = Vec::new();
    let mut whole: BTreeSet<FaceId> = BTreeSet::new();
    let mut added = 0usize;
    for &id in &faces.iter().copied().collect::<BTreeSet<FaceId>>() {
        let face = mesh.face(id)?;
        let count = face.corners.len();
        if count > 4 {
            return Err(refuse(format!(
                "Face {id} has {count} corners: cut it into three- or four-cornered faces first"
            )));
        }
        if !simple(face) {
            notes.push(format!(
                "Face {id} names one point twice and has no inside: it was not cut into smaller faces"
            ));
            continue;
        }
        added += if count == 4 { 2 * n * n - 2 } else { n * n - 1 };
        whole.insert(id);
    }
    if whole.is_empty() {
        return Err(refuse(format!(
            "Nothing can be subdivided. {}",
            notes.join(". ")
        )));
    }
    let cut: Vec<Edge> = (topo::edges(mesh).into_iter())
        .filter(|(_, sides)| sides.iter().any(|s| whole.contains(&s.face)))
        .map(|(edge, sides)| {
            let outside = sides.iter().filter(|s| !whole.contains(&s.face)).count();
            added += outside * cuts as usize;
            edge
        })
        .collect();
    room_ok(mesh.triangles() + added)?;
    let before: BTreeSet<PointId> = mesh.points.keys().copied().collect();
    let mut spots = Spots::new();
    for edge in cut {
        let row = (1..=cuts)
            .map(|k| add_spot(mesh, edge, f64::from(k) / f64::from(cuts + 1)))
            .collect::<Result<Vec<_>>>()?;
        spots.insert(edge, row);
    }
    let mut made = Vec::new();
    for &id in &whole {
        let corners = mesh.face(id)?.corners.clone();
        let parts = if corners.len() == 4 {
            quads(mesh, &corners, cuts + 1, &spots)?
        } else {
            triangles(mesh, &corners, cuts + 1, &spots)?
        };
        made.extend(put_parts(mesh, id, parts)?);
    }
    // What is left walking a cut edge whole are the faces that were not chosen.
    let beside = take_spots(mesh, &spots)?;
    let faces = settle(mesh, made)?;
    settle(mesh, beside)?;
    Ok(Outcome {
        points: (mesh.points.keys().copied())
            .filter(|id| !before.contains(id))
            .collect(),
        faces,
        notes,
    })
}

/// The ring of faces a loop cut runs across.
#[derive(Default)]
struct Ring {
    /// Each face with the place in it of the edge the loop comes in by.
    faces: BTreeMap<FaceId, usize>,
    /// Each edge the loop crosses, its first point on the side the first edge's first point is on.
    rungs: BTreeMap<Edge, (PointId, PointId)>,
    notes: Vec<String>,
}

fn ring_from(mesh: &EditMesh, edge: [PointId; 2]) -> Result<Ring> {
    let [a, b] = edge;
    let (key, all) = (topo::edge(a, b), topo::edges(mesh));
    let Some(sides) = all.get(&key) else {
        return Err(refuse(format!("Points {a} and {b} share no edge to cut")));
    };
    if sides.len() > 2 {
        return Err(refuse(format!(
            "{} faces meet at the edge between points {a} and {b}: a loop cut cannot tell which way to run",
            sides.len()
        )));
    }
    let four = |id: FaceId| {
        (mesh.faces.get(&id)).is_some_and(|face| face.corners.len() == 4 && simple(face))
    };
    if !sides.iter().any(|s| four(s.face)) {
        return Err(refuse(format!(
            "No four-cornered face lies beside the edge between points {a} and {b}: a loop cut runs across faces of \
             four corners"
        )));
    }
    let mut ring = Ring::default();
    ring.rungs.insert(key, (a, b));
    let open = |e: Edge| {
        format!(
            "The loop ended at the open edge between points {} and {}",
            e.0, e.1
        )
    };
    for side in sides {
        let (mut now, mut into) = ((a, b), *side);
        loop {
            let face = mesh.face(into.face)?;
            if !four(into.face) {
                ring.notes.push(match (face.corners.len(), simple(face)) {
                    (_, false) => format!(
                        "The loop ended at face {}, which names one point twice",
                        into.face
                    ),
                    (3, _) => format!(
                        "The loop ended at face {}, which has three corners",
                        into.face
                    ),
                    (n, _) => {
                        format!(
                            "The loop ended at face {}, which has {n} corners",
                            into.face
                        )
                    }
                });
                break;
            }
            if ring.faces.contains_key(&into.face) {
                ring.notes.push(format!(
                    "The loop met itself at face {} and ended there",
                    into.face
                ));
                break;
            }
            ring.faces.insert(into.face, into.at);
            let point = |k: usize| face.corners[(into.at + k) % 4].point;
            let next = if point(0) == now.0 {
                (point(3), point(2))
            } else {
                (point(2), point(3))
            };
            let far = topo::edge(next.0, next.1);
            if far == key {
                // The loop closed: there is nothing left to walk the other way.
                return Ok(ring);
            }
            ring.rungs.insert(far, next);
            let across = all.get(&far).map_or(&[][..], Vec::as_slice);
            let other = across.iter().find(|s| s.face != into.face);
            match (across.len(), other) {
                (2, Some(other)) => into = *other,
                (0 | 1, _) => {
                    ring.notes.push(open(far));
                    break;
                }
                _ => {
                    ring.notes.push(format!(
                        "The loop ended at the edge between points {} and {}, where the surface forks",
                        far.0, far.1
                    ));
                    break;
                }
            }
            now = next;
        }
    }
    if sides.len() == 1 {
        ring.notes.push(open(key));
    }
    Ok(ring)
}

fn loop_made(mesh: &mut EditMesh, edge: [PointId; 2], cuts: u32, at: f32) -> Result<Outcome> {
    parts_ok("cuts", cuts)?;
    let at = share_ok("A loop cut", at)?;
    mesh.point(edge[0])?;
    mesh.point(edge[1])?;
    let ring = ring_from(mesh, edge)?;
    // Each face across a rung gains a triangle a cut from it: a face of the ring lies between two rungs.
    let sides = topo::edges(mesh);
    let walks: usize = (ring.rungs.keys())
        .filter_map(|e| sides.get(e))
        .map(Vec::len)
        .sum();
    room_ok(mesh.triangles() + walks * cuts as usize)?;
    let mut spots = Spots::new();
    let mut points = Vec::new();
    for (&key, &(from, _)) in &ring.rungs {
        let mut row = Vec::with_capacity(cuts as usize);
        for k in 1..=cuts {
            let share = if cuts == 1 {
                at
            } else {
                f64::from(k) / f64::from(cuts + 1)
            };
            let low = if from == key.0 { share } else { 1.0 - share };
            row.push(add_spot(mesh, key, low)?);
        }
        points.extend(row.iter().map(|s| s.point));
        if from != key.0 {
            row.reverse();
        }
        spots.insert(key, row);
    }
    let mut made = BTreeSet::new();
    for (&id, &k) in &ring.faces {
        let c = &mesh.face(id)?.corners;
        let corner = |step: usize| &c[(k + step) % 4];
        let near = walked(&spots, corner(0), corner(1))?;
        let far = walked(&spots, corner(3), corner(2))?;
        let strips = (0..=cuts as usize)
            .map(|i| {
                vec![
                    near[i].clone(),
                    near[i + 1].clone(),
                    far[i + 1].clone(),
                    far[i].clone(),
                ]
            })
            .collect();
        made.extend(put_parts(mesh, id, strips)?);
    }
    made.extend(take_spots(mesh, &spots)?);
    settle(mesh, made)?;
    Ok(Outcome {
        points,
        faces: Vec::new(),
        notes: ring.notes,
    })
}

/// One face cut in two between its corners `i` and `j`, `i` before `j`. `None` when the line runs along the
/// outline and cuts nothing off; refused when it leaves the face.
fn halves(mesh: &EditMesh, id: FaceId, i: usize, j: usize) -> Result<Option<[Vec<Corner>; 2]>> {
    let face = mesh.face(id)?;
    let c = &face.corners;
    let at: Vec<V3> = (positions(mesh, face, None).iter())
        .map(|p| p.map(f64::from))
        .collect();
    let n = area_normal(&positions(mesh, face, None));
    let size = dot(n, n);
    if !(size > 0.0 && size.is_finite()) {
        return Err(refuse(format!(
            "Face {id} has no area: a knife cannot cut it"
        )));
    }
    let first: Vec<Corner> = c[..=i].iter().chain(&c[j..]).cloned().collect();
    let second: Vec<Corner> = c[i..=j].to_vec();
    let mut least = f64::INFINITY;
    for half in [&first, &second] {
        let half = Face {
            corners: half.clone(),
            place: NO_PLACE,
        };
        least = least.min(dot(area_normal(&positions(mesh, &half, None)), n) / size);
    }
    if least.abs() <= 1e-6 {
        return Ok(None);
    }
    let side = |u: usize, v: usize, p: usize| dot(cross(sub(at[v], at[u]), sub(at[p], at[u])), n);
    let len = c.len();
    let crossed = (0..len).any(|u| {
        let v = (u + 1) % len;
        let apart = [u, v].iter().all(|x| *x != i && *x != j);
        apart && side(i, j, u) * side(i, j, v) <= 0.0 && side(u, v, i) * side(u, v, j) <= 0.0
    });
    if least < 0.0 || crossed {
        return Err(refuse(format!(
            "The straight line between points {} and {} leaves face {id}, which bends in there: cut around the bend",
            c[i].point, c[j].point
        )));
    }
    Ok(Some([first, second]))
}

fn knifed(mesh: &mut EditMesh, path: &[KnifeAt]) -> Result<Outcome> {
    if path.is_empty() {
        return Err(nothing_chosen());
    }
    if path.len() < 2 {
        return Err(refuse("A knife cut needs two places or more"));
    }
    let sides = topo::edges(mesh);
    // Where each edge is cut, from its lower point; and the path as words and as edges.
    let mut lows: BTreeMap<Edge, f64> = BTreeMap::new();
    let mut added = 0usize;
    for place in path {
        match place {
            KnifeAt::Point { point } => {
                mesh.point(*point)?;
            }
            KnifeAt::Edge { edge: [a, b], t } => {
                mesh.point(*a)?;
                mesh.point(*b)?;
                let key = topo::edge(*a, *b);
                let Some(along) = sides.get(&key) else {
                    return Err(refuse(format!("Points {a} and {b} share no edge to cut")));
                };
                let t = share_ok("A place of the knife", *t)?;
                let low = if *a == key.0 { t } else { 1.0 - t };
                if lows.insert(key, low).is_some() {
                    return Err(refuse(format!(
                        "The knife crosses the edge between points {} and {} twice: cut it once at a time",
                        key.0, key.1
                    )));
                }
                added += along.len();
            }
        }
    }
    room_ok(mesh.triangles() + added)?;
    let mut spots = Spots::new();
    let mut stops: Vec<(PointId, String)> = Vec::with_capacity(path.len());
    for place in path {
        stops.push(match place {
            KnifeAt::Point { point } => (*point, format!("point {point}")),
            KnifeAt::Edge { edge: [a, b], .. } => {
                let key = topo::edge(*a, *b);
                let low = lows.get(&key).copied().ok_or_else(nothing_chosen)?;
                let spot = add_spot(mesh, key, low)?;
                spots.insert(key, vec![spot]);
                (spot.point, format!("the edge between points {a} and {b}"))
            }
        });
    }
    let mut touched: BTreeSet<FaceId> = take_spots(mesh, &spots)?.into_iter().collect();
    let mut notes = Vec::new();
    let mut cut = 0usize;
    for pair in stops.windows(2) {
        let [(p, from), (q, to)] = pair else { continue };
        // Two ends of an edge the knife cut elsewhere: the edge runs between them already.
        if p == q || spots.contains_key(&topo::edge(*p, *q)) {
            continue;
        }
        let mut holds: Vec<(FaceId, usize, usize)> = Vec::new();
        let mut neighbours = false;
        for (id, face) in &mesh.faces {
            let find = |x: PointId| face.corners.iter().position(|c| c.point == x);
            if let (Some(i), Some(j)) = (find(*p), find(*q)) {
                let (i, j) = (i.min(j), i.max(j));
                neighbours |= j - i == 1 || (i == 0 && j + 1 == face.corners.len());
                holds.push((*id, i, j));
            }
        }
        if neighbours {
            continue;
        }
        match holds[..] {
            [] => notes.push(format!(
                "Nothing was cut between {from} and {to}: no face holds both"
            )),
            [(id, i, j)] => match halves(mesh, id, i, j)? {
                Some(parts) => {
                    touched.extend(put_parts(mesh, id, parts.into())?);
                    cut += 1;
                }
                None => notes.push(format!(
                    "Nothing was cut between {from} and {to}: the line runs along the side of face {id}"
                )),
            },
            _ => {
                let ids: Vec<String> = holds.iter().map(|h| h.0.to_string()).collect();
                return Err(refuse(format!(
                    "Faces {} all hold both {from} and {to}: the knife cannot tell which to cut",
                    ids.join(", ")
                )));
            }
        }
    }
    if cut == 0 && spots.is_empty() {
        let why = if notes.is_empty() {
            "an edge runs between its places already".to_owned()
        } else {
            notes.join(". ")
        };
        return Err(refuse(format!("The knife cuts nothing: {why}")));
    }
    // Only now: a face turned or cut into triangles any earlier would not be the one the next pair crosses.
    settle(mesh, touched)?;
    let points: Vec<PointId> = stops.iter().map(|s| s.0).collect();
    Ok(Outcome {
        points: super::ops::once(&points),
        faces: Vec::new(),
        notes,
    })
}

fn slid(mesh: &mut EditMesh, rails: &[[PointId; 2]], at: f32) -> Result<Outcome> {
    if rails.is_empty() {
        return Err(nothing_chosen());
    }
    let t = share_ok("A slid point", at)?;
    let sides = topo::edges(mesh);
    let mut toward: BTreeMap<PointId, PointId> = BTreeMap::new();
    for &[from, to] in rails {
        mesh.point(from)?;
        mesh.point(to)?;
        if !sides.contains_key(&topo::edge(from, to)) {
            return Err(refuse(format!(
                "Points {from} and {to} share no edge to slide along"
            )));
        }
        if toward.insert(from, to).is_some() {
            return Err(refuse(format!(
                "Point {from} is to slide along two edges at once: it can take one"
            )));
        }
    }
    // Every new place and corner is worked out from the mesh as it was, then all are put in.
    let mut moved: Vec<(PointId, Point)> = Vec::with_capacity(toward.len());
    for (&from, &to) in &toward {
        moved.push((from, topo::mixed_point(mesh, &[(from, 1.0 - t), (to, t)])?));
    }
    let mut corners: Vec<(FaceId, usize, Corner)> = Vec::new();
    let mut touched = BTreeSet::new();
    for (id, face) in &mesh.faces {
        let n = face.corners.len();
        for (k, corner) in face.corners.iter().enumerate() {
            let Some(to) = toward.get(&corner.point) else {
                continue;
            };
            touched.insert(*id);
            let beside = [&face.corners[(k + 1) % n], &face.corners[(k + n - 1) % n]];
            if let Some(other) = beside.into_iter().find(|c| c.point == *to) {
                let mut now = topo::mixed_corner(corner.point, &[(corner, 1.0 - t), (other, t)])?;
                // The same corner of the same vertex, with other numbers: as a moved point keeps its place.
                now.vertex = corner.vertex;
                corners.push((*id, k, now));
            }
        }
    }
    // A corner at a slid point in a face that does not hold its rail: where its picture is joined, across an edge at
    // that point, to that of a face that does, or of one that follows such a face, it stays joined to it, so the
    // slide opens no seam where there was none. The faces are walked round the point, across the edges whose
    // picture is one on both sides: the same UV in a face beyond a seam is another part of the picture and is not
    // followed. A corner no such walk reaches keeps its own, as a moved point's corner does.
    let mut joined: Vec<(FaceId, usize, [f32; 2])> = Vec::new();
    let mut notes = Vec::new();
    for &point in toward.keys() {
        let round: Vec<(FaceId, usize)> = (mesh.faces.iter())
            .filter_map(|(id, face)| {
                Some((*id, face.corners.iter().position(|c| c.point == point)?))
            })
            .collect();
        let mut now: BTreeMap<FaceId, [f32; 2]> = (corners.iter())
            .filter(|(_, _, corner)| corner.point == point)
            .map(|(face, _, corner)| (*face, corner.uv))
            .collect();
        let mut next: VecDeque<FaceId> = now.keys().copied().collect();
        let mut parted: BTreeSet<PointId> = BTreeSet::new();
        while let Some(from) = next.pop_front() {
            let uv = now[&from];
            for &(id, k) in &round {
                let Some(over) = one_picture(mesh, point, from, id) else {
                    continue;
                };
                match now.get(&id) {
                    None => {
                        now.insert(id, uv);
                        next.push_back(id);
                        joined.push((id, k, uv));
                    }
                    Some(other) if other.map(f32::to_bits) != uv.map(f32::to_bits) => {
                        parted.insert(over);
                    }
                    Some(_) => {}
                }
            }
        }
        // The rail was a seam that ended at this point: each side takes the point along its own picture, and the
        // two no longer meet there. Somewhere round the point the seam has to run on; it is said where.
        for over in parted {
            notes.push(format!(
                "A seam in the picture ended at point {point}: slid along it, the seam now runs on through that \
                 point along the edge to point {over}."
            ));
        }
    }
    for (id, k, uv) in joined {
        if let Some(place) = mesh.faces.get_mut(&id).and_then(|f| f.corners.get_mut(k)) {
            place.uv = uv;
        }
    }
    for (id, point) in moved {
        mesh.points.insert(id, point);
    }
    for (id, k, corner) in corners {
        if let Some(place) = mesh.faces.get_mut(&id).and_then(|f| f.corners.get_mut(k)) {
            *place = corner;
        }
    }
    settle(mesh, touched)?;
    Ok(Outcome {
        points: rails.iter().map(|r| r[0]).collect(),
        faces: Vec::new(),
        notes,
    })
}

/// The point at the other end of an edge from `point` that faces `a` and `b` both walk and across which their
/// picture is one: both have the same UV at `point` and the same at that end. `None` when they share no such edge.
fn one_picture(mesh: &EditMesh, point: PointId, a: FaceId, b: FaceId) -> Option<PointId> {
    if a == b {
        return None;
    }
    /// A point of a face with the UV the face has there.
    type There = (PointId, [f32; 2]);
    let beside = |id: FaceId| -> Option<([f32; 2], [There; 2])> {
        let corners = &mesh.faces.get(&id)?.corners;
        let n = corners.len();
        let k = corners.iter().position(|c| c.point == point)?;
        let end = |c: &Corner| (c.point, c.uv);
        Some((
            corners[k].uv,
            [end(&corners[(k + 1) % n]), end(&corners[(k + n - 1) % n])],
        ))
    };
    let same = |x: [f32; 2], y: [f32; 2]| x.map(f32::to_bits) == y.map(f32::to_bits);
    let (at_a, ends_a) = beside(a)?;
    let (at_b, ends_b) = beside(b)?;
    if !same(at_a, at_b) {
        return None;
    }
    (ends_a.iter())
        .find(|(end, uv)| {
            ends_b
                .iter()
                .any(|(other, there)| other == end && same(*uv, *there))
        })
        .map(|(end, _)| *end)
}

/// A corner by its place: the face, and where in it.
type Place = (FaceId, usize);

/// One end of a band, from the face on the left of the edge (seen from this end) to the face on its right.
#[derive(Debug, Clone)]
struct Row {
    /// `segments` + 1 points; all the same where the band narrows to one.
    points: Vec<PointId>,
    /// What each point's corner is made of: the left face's new corner, the old point's corners, the right's.
    mix: Vec<[f64; 3]>,
    /// The old point stays and lies on the row, after the point of this place.
    through: Option<usize>,
}

impl Row {
    fn turned(mut self) -> Self {
        self.points.reverse();
        self.mix.reverse();
        for m in &mut self.mix {
            m.reverse();
        }
        let last = self.points.len() - 1;
        self.through = self.through.map(|i| last - 1 - i);
        self
    }
}

/// The faces around one point that hang together by its edges, and the chosen edges among them (their far points).
struct Fan {
    corners: Vec<Place>,
    chosen: Vec<PointId>,
}

struct Bevel<'a> {
    mesh: &'a mut EditMesh,
    width: f64,
    segments: u32,
    sign: f64,
    chosen: BTreeSet<Edge>,
    /// What a corner of a face becomes.
    replaced: BTreeMap<Place, Vec<Corner>>,
    /// New points on an edge that stays: seen from the end named first, how far along, nearest first. A face whose
    /// corner at that end was replaced does not take them.
    spots: BTreeMap<(PointId, PointId), Vec<Spot>>,
    /// The band's end at the first point of a chosen edge that runs to the second.
    rows: BTreeMap<(PointId, PointId), Row>,
    /// The points between two new ones, from the lower id to the higher.
    arcs: BTreeMap<Edge, Vec<PointId>>,
    /// The new faces that close the hole where a point was.
    caps: Vec<Vec<Corner>>,
    points: Vec<PointId>,
    notes: Vec<String>,
}

fn lost() -> FormatError {
    refuse("The faces around the edge do not hang together: nothing was made")
}

/// The groups `places` fall into when those that share a far point `links` allows belong together.
fn groups(
    mesh: &EditMesh,
    places: &[Place],
    links: &dyn Fn(PointId) -> bool,
) -> Result<Vec<Vec<Place>>> {
    let mut by_far: BTreeMap<PointId, Vec<usize>> = BTreeMap::new();
    for (i, &place) in places.iter().enumerate() {
        for step in [Step::Next, Step::Before] {
            let far = near(mesh, place, step)?.point;
            if links(far) {
                by_far.entry(far).or_default().push(i);
            }
        }
    }
    let mut label: Vec<usize> = (0..places.len()).collect();
    for group in by_far.values() {
        let least = group.iter().map(|&i| label[i]).min().unwrap_or(0);
        let joined: BTreeSet<usize> = group.iter().map(|&i| label[i]).collect();
        for l in &mut label {
            if joined.contains(l) {
                *l = least;
            }
        }
    }
    let mut out: BTreeMap<usize, Vec<Place>> = BTreeMap::new();
    for (i, l) in label.into_iter().enumerate() {
        out.entry(l).or_default().push(places[i]);
    }
    Ok(out.into_values().collect())
}

#[derive(Clone, Copy)]
enum Step {
    Next,
    Before,
}

/// The corner beside another in its face.
fn near(mesh: &EditMesh, (id, k): Place, step: Step) -> Result<&Corner> {
    let c = &mesh.face(id)?.corners;
    let n = c.len();
    let at = match step {
        Step::Next => (k + 1) % n,
        Step::Before => (k + n - 1) % n,
    };
    c.get(at).ok_or_else(lost)
}

impl Bevel<'_> {
    fn far(&self, place: Place, step: Step) -> Result<PointId> {
        Ok(near(self.mesh, place, step)?.point)
    }

    /// The corner of a face as it was.
    fn own(&self, (id, k): Place) -> Result<&Corner> {
        self.mesh.face(id)?.corners.get(k).ok_or_else(lost)
    }

    /// The one corner a corner became, or the corner itself.
    fn now(&self, place: Place) -> Result<&Corner> {
        match self.replaced.get(&place).and_then(|r| r.first()) {
            Some(corner) => Ok(corner),
            None => self.own(place),
        }
    }

    /// The corner of `fan` whose face walks the edge from the fan's point to `far` (`Next`) or from it (`Before`).
    fn beside(&self, fan: &[Place], far: PointId, step: Step) -> Result<Place> {
        for &place in fan {
            if self.far(place, step)? == far {
                return Ok(place);
            }
        }
        Err(lost())
    }

    fn make(&mut self, parts: &[(PointId, f64)]) -> Result<PointId> {
        let mut made = topo::mixed_point(self.mesh, parts)?;
        if made.skin.is_some() && parts.iter().any(|p| p.1 < 0.0) {
            // Bones take the shares above 0 only: made to add up to 1 again, so that the weights do too.
            let all: f64 = parts.iter().map(|p| p.1.max(0.0)).sum();
            let mut skins = Vec::new();
            for (id, share) in parts.iter().filter(|p| p.1 > 0.0) {
                if let Some(skin) = &self.mesh.point(*id)?.skin {
                    skins.push((skin, share / all));
                }
            }
            made.skin = Some(topo::mixed_skins(&skins));
        }
        let id = self.mesh.add_point(made)?;
        self.points.push(id);
        Ok(id)
    }

    /// How far along the edge from `p` to `x` a point lies `width` away from the nearest of the chosen edges from
    /// `p` to `lines`, as a share of the edge.
    fn reach(&mut self, p: PointId, x: PointId, lines: &[PointId]) -> Result<f64> {
        let here = place_of(self.mesh, p)?;
        let way = sub(place_of(self.mesh, x)?, here);
        let long = length(way);
        let mut least = f64::INFINITY;
        for &q in lines {
            let line = sub(place_of(self.mesh, q)?, here);
            let sine = length(cross(way, line)) / (long * length(line));
            if sine > 1e-6 {
                least = least.min(self.width / sine);
            }
        }
        if !least.is_finite() {
            // The edge runs on along the chosen one: no place on it lies beside the line.
            least = self.width;
        }
        let share = least / long;
        if share <= MOST_OF_EDGE {
            return Ok(share);
        }
        self.notes.push(format!(
            "The bevel at point {p} stopped at 90% of the edge between points {} and {}, which is too short for its \
             width",
            p.min(x),
            p.max(x)
        ));
        Ok(MOST_OF_EDGE)
    }

    /// A point `share` along the edge from `p` to `x`.
    fn on_edge(&mut self, p: PointId, x: PointId, share: f64) -> Result<Spot> {
        let point = self.make(&[(p, 1.0 - share), (x, share)])?;
        if self.mesh.point(point)?.at == self.mesh.point(p)?.at {
            return Err(self.no_room(p));
        }
        let low = if p < x { share } else { 1.0 - share };
        Ok(Spot { point, low })
    }

    /// The width as it was typed: the number the step holds, and not that number made wider to be worked with.
    fn typed(&self) -> f32 {
        self.width as f32
    }

    fn no_room(&self, p: PointId) -> FormatError {
        refuse(format!(
            "A bevel {} wide does not move point {p}: it is too narrow, or the faces there have no room for it",
            self.typed()
        ))
    }

    /// A face's corner at a new point lying `target`, made of the corner that was there and the two beside it.
    fn seen_from(&self, place: Place, point: PointId, target: V3) -> Result<Corner> {
        let (own, next) = (self.own(place)?, near(self.mesh, place, Step::Next)?);
        let before = near(self.mesh, place, Step::Before)?;
        let here = place_of(self.mesh, own.point)?;
        let u = sub(place_of(self.mesh, next.point)?, here);
        let v = sub(place_of(self.mesh, before.point)?, here);
        let d = sub(target, here);
        let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
        let det = uu * vv - uv * uv;
        // A corner whose two edges run in one line spans nothing to measure by: it keeps what it carried.
        if det.is_nan() || det <= 1e-9 * uu * vv {
            return topo::mixed_corner(point, &[(own, 1.0)]);
        }
        let (du, dv) = (dot(d, u), dot(d, v));
        let (a, b) = ((du * vv - dv * uv) / det, (dv * uu - du * uv) / det);
        topo::mixed_corner(point, &[(own, 1.0 - a - b), (next, a), (before, b)])
    }

    /// The new point inside a face between two chosen edges, `width` from both, and the face's corner there.
    fn inside(&mut self, place: Place) -> Result<(PointId, Corner)> {
        let face = self.mesh.face(place.0)?;
        let (n, k) = (face.corners.len(), place.1);
        let at: Vec<V3> = (positions(self.mesh, face, None).iter())
            .map(|p| p.map(f64::from))
            .collect();
        let normal = area_normal(&positions(self.mesh, face, None));
        let (next, before) = ((k + 1) % n, (k + n - 1) % n);
        let (u, v) = (sub(at[next], at[k]), sub(at[before], at[k]));
        let (lu, lv) = (length(u), length(v));
        // The sine of the corner's angle: below 0 where the face bends in, and the middle line then runs the other
        // way, into the face.
        let sine = dot(cross(u, v), normal) / (lu * lv * length(normal));
        let shares: Vec<(usize, f64)> = if sine.abs() >= 1e-2 {
            let out = self.width / sine;
            let (a, b) = (out / lu, out / lv);
            vec![(k, 1.0 - a - b), (next, a), (before, b)]
        } else {
            // The two edges run on in one line: into the face along the edges at their far ends.
            let (after, ahead) = ((k + 2) % n, (k + n - 2) % n);
            let a = self.width / 2.0 / length(sub(at[after], at[next]));
            let b = self.width / 2.0 / length(sub(at[ahead], at[before]));
            vec![(k, 1.0), (after, a), (next, -a), (ahead, b), (before, -b)]
        };
        if shares.iter().any(|s| !s.1.is_finite()) {
            return Err(refuse(format!(
                "Face {} has no room for a bevel: two of its corners lie in one place",
                place.0
            )));
        }
        let corners = face.corners.clone();
        let of: Vec<(PointId, f64)> = shares.iter().map(|s| (corners[s.0].point, s.1)).collect();
        let point = self.make(&of)?;
        if self.mesh.point(point)?.at == self.mesh.point(corners[k].point)?.at {
            return Err(self.no_room(corners[k].point));
        }
        let parts: Vec<(&Corner, f64)> = shares.iter().map(|s| (&corners[s.0], s.1)).collect();
        Ok((point, topo::mixed_corner(point, &parts)?))
    }

    fn share_of(&self, i: u32) -> f64 {
        f64::from(i) / f64::from(self.segments)
    }

    /// The band stays at the point `p` there.
    fn narrow(&self, p: PointId) -> Row {
        let count = self.segments as usize + 1;
        Row {
            points: vec![p; count],
            mix: vec![[0.0, 1.0, 0.0]; count],
            through: None,
        }
    }

    /// The band's end from `a` to `b`, bent towards `p` between them. Two bands that end between the same two points
    /// share what lies between.
    fn curve(&mut self, p: PointId, a: PointId, b: PointId) -> Result<Row> {
        let mix: Vec<[f64; 3]> = (0..=self.segments)
            .map(|i| {
                let t = self.share_of(i);
                [(1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t]
            })
            .collect();
        let key = topo::edge(a, b);
        let mut inner = match self.arcs.get(&key) {
            Some(arc) => arc.clone(),
            None => {
                let mut arc = Vec::new();
                for m in &mix[1..mix.len() - 1] {
                    arc.push(self.make(&[(key.0, m[0]), (p, m[1]), (key.1, m[2])])?);
                }
                self.arcs.insert(key, arc.clone());
                arc
            }
        };
        if a > b {
            inner.reverse();
        }
        let mut points = vec![a];
        points.append(&mut inner);
        points.push(b);
        Ok(Row {
            points,
            mix,
            through: None,
        })
    }

    /// The corner of the band at place `i` of a row whose left and right faces stand at `left` and `right`, `t` of
    /// the way from one to the other.
    fn band_corner(
        &self,
        row: &Row,
        i: usize,
        t: f64,
        left: Place,
        right: Place,
    ) -> Result<Corner> {
        let [a, p, b] = row.mix[i];
        self.mixed(row.points[i], [a, p * (1.0 - t), p * t, b], left, right)
    }

    fn mixed(&self, point: PointId, m: [f64; 4], left: Place, right: Place) -> Result<Corner> {
        let of = [
            (self.now(left)?, m[0]),
            (self.own(left)?, m[1]),
            (self.own(right)?, m[2]),
            (self.now(right)?, m[3]),
        ];
        let parts: Vec<(&Corner, f64)> = of.into_iter().filter(|p| p.1 != 0.0).collect();
        topo::mixed_corner(point, &parts)
    }

    /// The corners between the two ends of a row, from the right face to the left.
    fn back_along(&self, row: &Row, left: Place, right: Place) -> Result<Vec<Corner>> {
        (1..self.segments)
            .rev()
            .map(|i| self.band_corner(row, i as usize, self.share_of(i), left, right))
            .collect()
    }

    fn cap(&mut self, mut corners: Vec<Corner>) {
        topo::flat(self.mesh, self.sign, &mut corners);
        self.caps.push(corners);
    }

    /// Two or more chosen edges meet at `p`: each group of faces between two of them draws back to a point of its
    /// own.
    fn meet(&mut self, p: PointId, fan: &Fan) -> Result<()> {
        // Read where it is: a copy of every chosen edge for each point they meet at made a large bevel slow.
        let chosen = &self.chosen;
        let sectors = groups(self.mesh, &fan.corners, &|far| {
            !chosen.contains(&topo::edge(p, far))
        })?;
        let mut sector_of: BTreeMap<Place, usize> = BTreeMap::new();
        let mut drawn: Vec<PointId> = Vec::with_capacity(sectors.len());
        for (s, sector) in sectors.iter().enumerate() {
            let (mut lines, mut kept) = (BTreeSet::new(), BTreeSet::new());
            for &place in sector {
                sector_of.insert(place, s);
                for step in [Step::Next, Step::Before] {
                    let far = self.far(place, step)?;
                    if self.chosen.contains(&topo::edge(p, far)) {
                        lines.insert(far);
                    } else if far != p {
                        kept.insert(far);
                    }
                }
            }
            let Some(&x) = kept.first() else {
                let &[place] = &sector[..] else {
                    return Err(lost());
                };
                let (point, corner) = self.inside(place)?;
                self.replaced.insert(place, vec![corner]);
                drawn.push(point);
                continue;
            };
            let lines: Vec<PointId> = lines.into_iter().collect();
            let share = self.reach(p, x, &lines)?;
            let spot = self.on_edge(p, x, share)?;
            let (here, there) = (place_of(self.mesh, p)?, place_of(self.mesh, x)?);
            let target = [0, 1, 2].map(|k| here[k] * (1.0 - share) + there[k] * share);
            for &place in sector {
                let beside = [Step::Next, Step::Before]
                    .into_iter()
                    .filter_map(|step| near(self.mesh, place, step).ok())
                    .find(|c| c.point == x);
                let corner = match beside {
                    Some(other) => along(spot, self.own(place)?, other)?,
                    None => self.seen_from(place, spot.point, target)?,
                };
                self.replaced.insert(place, vec![corner]);
            }
            drawn.push(spot.point);
        }
        // From the group on an edge's right to the one on its left: round the point, against the bands.
        let mut after: BTreeMap<usize, (PointId, usize, Place, Place)> = BTreeMap::new();
        for &q in &fan.chosen {
            let left = self.beside(&fan.corners, q, Step::Next)?;
            let right = self.beside(&fan.corners, q, Step::Before)?;
            let of = |place: &Place| sector_of.get(place).copied().ok_or_else(lost);
            let (l, r) = (of(&left)?, of(&right)?);
            let row = if l == r {
                self.narrow(drawn[l])
            } else {
                self.curve(p, drawn[l], drawn[r])?
            };
            self.rows.insert((p, q), row);
            after.insert(r, (q, l, left, right));
        }
        if sectors.len() < 3 {
            return Ok(());
        }
        let lefts: BTreeSet<usize> = after.values().map(|a| a.1).collect();
        let border = after.keys().copied().find(|s| !lefts.contains(s));
        let mut cap = Vec::new();
        if let Some((_, _, _, right)) = border.and_then(|s| after.get(&s)) {
            cap.push(self.now(*right)?.clone());
        }
        let start = border.unwrap_or(0);
        let mut now = start;
        for _ in 0..after.len() {
            let Some(&(q, l, left, right)) = after.get(&now) else {
                break;
            };
            let row = self.rows.get(&(p, q)).ok_or_else(lost)?;
            cap.extend(self.back_along(row, left, right)?);
            cap.push(self.now(left)?.clone());
            now = l;
            if now == start {
                break;
            }
        }
        if cap.iter().map(|c| c.point).collect::<BTreeSet<_>>().len() >= 3 {
            self.cap(cap);
        }
        Ok(())
    }

    /// The only chosen edge at either of its ends: the band opens to its width there, along the edges beside it.
    fn open(&mut self, p: PointId, q: PointId, fan: &Fan) -> Result<()> {
        let left = self.beside(&fan.corners, q, Step::Next)?;
        let right = self.beside(&fan.corners, q, Step::Before)?;
        let (x, y) = (self.far(left, Step::Before)?, self.far(right, Step::Next)?);
        if x == y || x == p || y == p {
            let row = self.narrow(p);
            self.rows.insert((p, q), row);
            return Ok(());
        }
        let (fx, fy) = (self.reach(p, x, &[q])?, self.reach(p, y, &[q])?);
        let (a, b) = (self.on_edge(p, x, fx)?, self.on_edge(p, y, fy)?);
        let corner = along(a, self.own(left)?, near(self.mesh, left, Step::Before)?)?;
        self.replaced.insert(left, vec![corner]);
        let corner = along(b, self.own(right)?, near(self.mesh, right, Step::Next)?)?;
        self.replaced.insert(right, vec![corner]);
        let others: Vec<Place> = (fan.corners.iter().copied())
            .filter(|c| *c != left && *c != right)
            .collect();
        if others.is_empty() {
            let row = self.curve(p, a.point, b.point)?;
            self.rows.insert((p, q), row);
            return Ok(());
        }
        if let [only] = others[..]
            && self.far(only, Step::Before)? == y
            && self.far(only, Step::Next)? == x
        {
            // One face lies across the end of the edge: its corner becomes the band's end.
            let row = self.curve(p, a.point, b.point)?;
            let own = self.own(only)?.clone();
            let at_b = along(b, &own, near(self.mesh, only, Step::Before)?)?;
            let at_a = along(a, &own, near(self.mesh, only, Step::Next)?)?;
            let mut run = vec![at_b.clone()];
            for i in (1..self.segments as usize).rev() {
                let m = row.mix[i];
                run.push(topo::mixed_corner(
                    row.points[i],
                    &[(&at_a, m[0]), (&own, m[1]), (&at_b, m[2])],
                )?);
            }
            run.push(at_a);
            self.replaced.insert(only, run);
            self.rows.insert((p, q), row);
            return Ok(());
        }
        // More than one face lies there: the point stays for them.
        let here = place_of(self.mesh, p)?;
        let to_a = sub(place_of(self.mesh, a.point)?, here);
        let to_b = sub(place_of(self.mesh, b.point)?, here);
        let sine = length(cross(to_a, to_b)) / (length(to_a) * length(to_b));
        if sine > 1e-4 || dot(to_a, to_b) > 0.0 {
            self.spots.insert((p, x), vec![a]);
            self.spots.insert((p, y), vec![b]);
            let row = self.curve(p, a.point, b.point)?;
            let mut cap = vec![
                self.mixed(p, [0.0, 0.5, 0.5, 0.0], left, right)?,
                self.now(right)?.clone(),
            ];
            cap.extend(self.back_along(&row, left, right)?);
            cap.push(self.now(left)?.clone());
            self.cap(cap);
            self.rows.insert((p, q), row);
            return Ok(());
        }
        // The two edges beside it are one line through the point: there is nothing to close, and the band's end
        // lies along them, the point itself on it.
        let half = self.segments / 2;
        let odd = self.segments % 2 == 1;
        let mut row = self.narrow(p);
        let (mut by_x, mut by_y) = (Vec::new(), Vec::new());
        for i in 0..=self.segments {
            let (place, t) = (i as usize, self.share_of(i));
            if i == 0 {
                (row.points[place], row.mix[place]) = (a.point, [1.0, 0.0, 0.0]);
                by_x.push(a);
            } else if i == self.segments {
                (row.points[place], row.mix[place]) = (b.point, [0.0, 0.0, 1.0]);
                by_y.push(b);
            } else if i < half || (odd && i == half) {
                let spot = self.on_edge(p, x, fx * (1.0 - 2.0 * t))?;
                (row.points[place], row.mix[place]) = (spot.point, [1.0 - 2.0 * t, 2.0 * t, 0.0]);
                by_x.push(spot);
            } else if i > half {
                let spot = self.on_edge(p, y, fy * (2.0 * t - 1.0))?;
                (row.points[place], row.mix[place]) =
                    (spot.point, [0.0, 2.0 - 2.0 * t, 2.0 * t - 1.0]);
                by_y.push(spot);
            }
        }
        row.through = odd.then_some(half as usize);
        by_x.reverse();
        self.spots.insert((p, x), by_x);
        self.spots.insert((p, y), by_y);
        self.rows.insert((p, q), row);
        Ok(())
    }

    /// The faces across one chosen edge, from the face that walks it from its lower point to the other.
    fn band(&self, edge: Edge, left: Side, right: Side) -> Result<Vec<Vec<Corner>>> {
        let size = |id: FaceId| self.mesh.face(id).map(|f| f.corners.len());
        let (nl, nr) = (size(left.face)?, size(right.face)?);
        let (low_l, high_l) = ((left.face, left.at), (left.face, (left.at + 1) % nl));
        let (high_r, low_r) = ((right.face, right.at), (right.face, (right.at + 1) % nr));
        let row = |p, q| self.rows.get(&(p, q)).cloned().ok_or_else(lost);
        let (low, high) = (row(edge.0, edge.1)?, row(edge.1, edge.0)?.turned());
        let mut out = Vec::with_capacity(self.segments as usize);
        for s in 0..self.segments {
            let i = s as usize;
            let (t0, t1) = (self.share_of(s), self.share_of(s + 1));
            let end = |row: &Row, left: Place, right: Place| -> Result<Vec<Corner>> {
                if row.points[i] == row.points[i + 1] {
                    let t = (t0 + t1) / 2.0;
                    return Ok(vec![self.band_corner(row, i, t, left, right)?]);
                }
                let mut run = vec![self.band_corner(row, i, t0, left, right)?];
                if row.through == Some(i) {
                    let p = self.own(left)?.point;
                    run.push(self.mixed(p, [0.0, 0.5, 0.5, 0.0], left, right)?);
                }
                run.push(self.band_corner(row, i + 1, t1, left, right)?);
                Ok(run)
            };
            let mut corners = end(&low, low_l, low_r)?;
            corners.extend(end(&high, high_l, high_r)?.into_iter().rev());
            if corners.len() < 3 {
                return Err(refuse(format!(
                    "The edge between points {} and {} cannot be bevelled: the faces beside it have no other edge \
                     for the band to open along",
                    edge.0, edge.1
                )));
            }
            topo::flat(self.mesh, self.sign, &mut corners);
            out.push(corners);
        }
        Ok(out)
    }

    /// A face's outline after the edit, or `None` where it stays as it is. Refused when one of its edges would turn
    /// over, or the face itself.
    fn reshaped(&self, id: FaceId, face: &Face) -> Result<Option<Vec<Corner>>> {
        let n = face.corners.len();
        let mut runs: Vec<Vec<Corner>> = Vec::with_capacity(n);
        let mut changed = false;
        for (k, corner) in face.corners.iter().enumerate() {
            let next = &face.corners[(k + 1) % n];
            let (here, there) = (
                self.replaced.get(&(id, k)),
                self.replaced.contains_key(&(id, (k + 1) % n)),
            );
            let mut run = here.cloned().unwrap_or_else(|| vec![corner.clone()]);
            changed |= here.is_some();
            if here.is_none()
                && let Some(spots) = self.spots.get(&(corner.point, next.point))
            {
                changed = true;
                for spot in spots {
                    run.push(along(*spot, corner, next)?);
                }
            }
            if !there && let Some(spots) = self.spots.get(&(next.point, corner.point)) {
                changed = true;
                for spot in spots.iter().rev() {
                    run.push(along(*spot, corner, next)?);
                }
            }
            runs.push(run);
        }
        if !changed {
            return Ok(None);
        }
        for (k, corner) in face.corners.iter().enumerate() {
            let next = &face.corners[(k + 1) % n];
            let from = place_of(self.mesh, corner.point)?;
            let way = sub(place_of(self.mesh, next.point)?, from);
            if dot(way, way) == 0.0 {
                continue;
            }
            // From where the corner's own run ends to where the next one's begins.
            let own = self.replaced.get(&(id, k)).map_or(1, Vec::len);
            let along = (runs[k].iter().skip(own - 1)).chain(runs[(k + 1) % n].first());
            let mut last = f64::NEG_INFINITY;
            for c in along {
                let far = dot(sub(place_of(self.mesh, c.point)?, from), way);
                if far <= last {
                    let e = topo::edge(corner.point, next.point);
                    return Err(refuse(format!(
                        "A bevel {} wide is too wide for the edge between points {} and {}: its two ends would pass \
                         each other",
                        self.typed(),
                        e.0,
                        e.1
                    )));
                }
                last = far;
            }
        }
        let corners = runs.concat();
        let now = Face {
            corners,
            place: NO_PLACE,
        };
        let was = area_normal(&positions(self.mesh, face, None));
        let is = area_normal(&positions(self.mesh, &now, None));
        if dot(was, was) > 0.0 && dot(was, is) <= 0.0 {
            return Err(refuse(format!(
                "A bevel {} wide is too wide for face {id}: nothing of it would be left",
                self.typed()
            )));
        }
        Ok(Some(now.corners))
    }
}

/// The chosen edges, each with the face that walks it from its lower point and the one that walks it back.
fn joined_edges(mesh: &EditMesh, edges: &[[PointId; 2]]) -> Result<BTreeMap<Edge, [Side; 2]>> {
    let all = topo::edges(mesh);
    let mut out = BTreeMap::new();
    for &[a, b] in edges {
        mesh.point(a)?;
        mesh.point(b)?;
        let key = topo::edge(a, b);
        let sides = match all.get(&key).map(Vec::as_slice) {
            None => {
                return Err(refuse(format!("Points {a} and {b} share no edge to bevel")));
            }
            Some([_]) => {
                return Err(refuse(format!(
                    "The edge between points {a} and {b} is open: a bevel needs a face on either side"
                )));
            }
            Some(&[one, two]) if one.forward && !two.forward => [one, two],
            Some(&[one, two]) if two.forward && !one.forward => [two, one],
            Some(&[one, two]) => {
                return Err(refuse(format!(
                    "Faces {} and {} beside the edge between points {a} and {b} are wound against each other: flip \
                     one of them first",
                    one.face, two.face
                )));
            }
            Some(more) => {
                return Err(refuse(format!(
                    "{} faces meet at the edge between points {a} and {b}: a bevel needs two",
                    more.len()
                )));
            }
        };
        out.insert(key, sides);
    }
    Ok(out)
}

fn bevelled(
    mesh: &mut EditMesh,
    edges: &[[PointId; 2]],
    width: f32,
    segments: u32,
) -> Result<Outcome> {
    if edges.is_empty() {
        return Err(nothing_chosen());
    }
    if !(width.is_finite() && width > 0.0) {
        return Err(refuse("The width of a bevel is a number above 0"));
    }
    parts_ok("segments", segments)?;
    let chosen = joined_edges(mesh, edges)?;
    // Every edge gives a triangle a segment at least: a count far too large is refused before anything is made.
    room_ok(mesh.triangles() + chosen.len() * segments as usize)?;
    let mut far: BTreeMap<PointId, BTreeSet<PointId>> = BTreeMap::new();
    for &(a, b) in chosen.keys() {
        far.entry(a).or_default().insert(b);
        far.entry(b).or_default().insert(a);
    }
    let at = topo::corners_at(mesh);
    let mut fans: Vec<(PointId, Fan)> = Vec::new();
    let mut alone: BTreeSet<(PointId, PointId)> = BTreeSet::new();
    for (&p, others) in &far {
        for corners in groups(mesh, at.get(&p).ok_or_else(lost)?, &|_| true)? {
            let mut here = BTreeSet::new();
            for &place in &corners {
                here.insert(near(mesh, place, Step::Next)?.point);
            }
            let chosen: Vec<PointId> = others.intersection(&here).copied().collect();
            if let [only] = chosen[..] {
                alone.insert((p, only));
            }
            if !chosen.is_empty() {
                fans.push((p, Fan { corners, chosen }));
            }
        }
    }
    let sign = topo::sign(mesh);
    let mut work = Bevel {
        mesh,
        width: f64::from(width),
        segments,
        sign,
        chosen: chosen.keys().copied().collect(),
        replaced: BTreeMap::new(),
        spots: BTreeMap::new(),
        rows: BTreeMap::new(),
        arcs: BTreeMap::new(),
        caps: Vec::new(),
        points: Vec::new(),
        notes: Vec::new(),
    };
    for (p, fan) in &fans {
        match fan.chosen[..] {
            [q] if alone.contains(&(q, *p)) => work.open(*p, q, fan)?,
            [q] => {
                let row = work.narrow(*p);
                work.rows.insert((*p, q), row);
            }
            _ => work.meet(*p, fan)?,
        }
    }
    let mut reshaped = Vec::new();
    let (mut before, mut after) = (0usize, 0usize);
    for (id, face) in &work.mesh.faces {
        if let Some(corners) = work.reshaped(*id, face)? {
            before += face.corners.len();
            after += corners.len();
            reshaped.push((*id, corners));
        }
    }
    let mut fresh = Vec::new();
    for (&edge, &[left, right]) in &chosen {
        fresh.extend(work.band(edge, left, right)?);
    }
    let Bevel {
        mesh,
        caps,
        points,
        notes,
        ..
    } = work;
    fresh.extend(caps);
    let added: usize = fresh.iter().map(|c| c.len() - 2).sum();
    room_ok(mesh.triangles() + added + after - before)?;
    let mut touched = Vec::with_capacity(reshaped.len());
    for (id, corners) in reshaped {
        put(mesh, id, corners);
        touched.push(id);
    }
    let mut made = Vec::with_capacity(fresh.len());
    for corners in fresh {
        let place = NO_PLACE;
        made.push(mesh.add_face(Face { corners, place })?);
    }
    settle(mesh, touched)?;
    let faces = settle(mesh, made)?;
    mesh.drop_unused_points();
    Ok(Outcome {
        points,
        faces,
        notes,
    })
}

#[cfg(test)]
#[path = "ops_cut_tests.rs"]
mod tests;
