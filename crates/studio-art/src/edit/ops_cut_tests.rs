//! The edits that cut through faces and reshape along edges ([`super`]).
//!
//! Every edit made here goes through [`made`], which makes it twice, once more from its written form, and checks
//! what any edit must keep: frames, bones, normals of length one, and places in the file only for what was there.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::file::{bake, take};
use crate::edit::ops::Op;
use crate::edit::tests::{body_444, point_at, square, taken};
use crate::edit::{Kind, Skin};
use crate::scene::prim::{Prim, make};

const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// `w` by `h` squares of size 1 in X and Y, looking along Z. Point `j * (w + 1) + i` lies at (i, j), face
/// `j * w + i` starts there, and every corner's UV is where it lies.
fn grid(w: u32, h: u32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for j in 0..=h {
        for i in 0..=w {
            mesh.add_point(Point {
                at: [i as f32, j as f32, 0.0],
                skin: None,
                frames: Vec::new(),
            })
            .unwrap();
        }
    }
    for j in 0..h {
        for i in 0..w {
            let at = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            add(&mut mesh, &at.map(|(i, j)| j * (w + 1) + i));
        }
    }
    mesh
}

/// A flat face through these points.
fn add(mesh: &mut EditMesh, points: &[PointId]) -> FaceId {
    let corners = (points.iter())
        .map(|&point| {
            let at = mesh.points[&point].at;
            Corner {
                point,
                uv: [at[0], at[1]],
                normal: UP,
                frame_normals: vec![UP; mesh.frame_keys.len()],
                vertex: 0,
            }
        })
        .collect();
    mesh.add_face(Face { corners, place: 0 }).unwrap()
}

fn add_point(mesh: &mut EditMesh, at: [f32; 3]) -> PointId {
    let (skin, frames) = (None, Vec::new());
    mesh.add_point(Point { at, skin, frames }).unwrap()
}

/// One flat face through `at`, in that order.
fn outline(at: &[[f32; 2]]) -> (EditMesh, FaceId) {
    let mut mesh = EditMesh::new(Kind::Item);
    let points: Vec<PointId> = (at.iter())
        .map(|p| add_point(&mut mesh, [p[0], p[1], 0.0]))
        .collect();
    let id = add(&mut mesh, &points);
    (mesh, id)
}

/// The mesh with one vertex frame, a step of 1 up from where it lies.
fn framed(mut mesh: EditMesh) -> EditMesh {
    mesh.frame_keys = vec![7];
    mesh.span = 3;
    for p in mesh.points.values_mut() {
        p.frames = vec![[p.at[0], p.at[1], p.at[2] + 1.0]];
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.frame_normals = vec![c.normal];
    }
    mesh
}

/// The mesh as a character's, of two bones: each point follows both, by its id.
fn boned(mut mesh: EditMesh) -> EditMesh {
    mesh.kind = Kind::Character;
    mesh.bones = 2;
    for (id, p) in &mut mesh.points {
        let w = [0.25, 0.5, 0.75][*id as usize % 3];
        p.skin = Some(Skin {
            bones: [0, 1, 0],
            weights: [w, 1.0 - w, 0.0],
        });
    }
    mesh
}

/// A box from -1 to 1. Point `k` lies on the plus side of X, Y and Z where bits 0, 1 and 2 of `k` are set; its faces
/// look along +X, -X, +Y, -Y, +Z and -Z.
fn cube() -> EditMesh {
    shape(&Prim::Box { size: [2.0; 3] }).0
}

fn shape(prim: &Prim) -> (EditMesh, Vec<u8>) {
    let now = make(prim).unwrap();
    ((*now.mesh.unwrap()).clone(), now.bytes.to_vec())
}

fn made(mesh: &EditMesh, op: Op) -> (EditMesh, Outcome) {
    let (mut one, mut two, mut three) = (mesh.clone(), mesh.clone(), mesh.clone());
    let out = op.on(&mut one).unwrap();
    assert_eq!(op.on(&mut two).unwrap(), out);
    assert_eq!(two, one, "the same edit gives the same mesh");
    let text = serde_json::to_string(&op).unwrap();
    let read: Op = serde_json::from_str(&text).unwrap();
    assert_eq!(read, op);
    read.on(&mut three).unwrap();
    assert_eq!(three, one, "and so does the edit read back: {text}");
    sound(mesh, &one);
    assert!(out.points.iter().all(|p| one.points.contains_key(p)));
    assert!(out.faces.iter().all(|f| one.faces.contains_key(f)));
    (one, out)
}

fn unit_long(n: [f32; 3]) -> bool {
    (n.iter().map(|x| x * x).sum::<f32>().sqrt() - 1.0).abs() < 1e-5
}

fn sound(before: &EditMesh, after: &EditMesh) {
    after.check().unwrap();
    let frames = after.frame_keys.len();
    for (id, p) in &after.points {
        assert_eq!(p.frames.len(), frames);
        for f in &p.frames {
            // Every mesh with a frame here is lifted by 1 in it, whole.
            let lift: [f32; 3] = [0, 1, 2].map(|k| f[k] - p.at[k]);
            assert!(near3(lift, UP), "point {id}: {lift:?}");
        }
        assert_eq!(p.skin.is_some(), after.kind == Kind::Character);
        if let Some(skin) = &p.skin {
            let sum: f32 = skin.weights.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "point {id} weighs {sum}");
            assert!(skin.weights.iter().all(|w| *w >= 0.0));
        }
    }
    for (id, face) in &after.faces {
        if before.faces.get(id).map(|f| f.corners.len()) != Some(face.corners.len()) {
            assert_eq!(face.place, NO_PLACE, "face {id}");
        }
        for c in &face.corners {
            assert_eq!(c.frame_normals.len(), frames);
            assert!(unit_long(c.normal) && c.frame_normals.iter().all(|n| unit_long(*n)));
            if !before.points.contains_key(&c.point) {
                assert_eq!(c.vertex, NO_PLACE, "face {id}");
            }
        }
        assert!(topo::fans(after, face), "face {id} does not fan");
        // Everything here has flat faces, so a face looks the way its corners' normals point.
        let n = area_normal(&positions(after, face, None));
        for c in &face.corners {
            let agree = dot(n, c.normal.map(f64::from));
            assert!(agree > 0.0, "face {id} looks against its normals");
        }
    }
}

fn near3(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5)
}

/// The edit is refused with every one of `words`, and the mesh it was tried on is as it was.
fn refused(mesh: &EditMesh, op: Op, words: &[&str]) {
    let mut copy = mesh.clone();
    let said = op.on(&mut copy).unwrap_err().to_string();
    assert_eq!(&copy, mesh, "a refusal changes nothing");
    for word in words {
        assert!(said.contains(word), "{word:?} is not in: {said}");
    }
}

/// Every edge has two faces, which walk it against each other, and the surface is one ball.
fn closed(mesh: &EditMesh) {
    let edges = topo::edges(mesh);
    for (e, sides) in &edges {
        assert_eq!(sides.len(), 2, "edge {e:?}");
        assert_ne!(sides[0].forward, sides[1].forward, "edge {e:?}");
    }
    assert_eq!(mesh.points.len() + mesh.faces.len(), edges.len() + 2);
}

/// Every face looks away from the middle.
fn outward(mesh: &EditMesh) {
    for (id, face) in &mesh.faces {
        let n = area_normal(&positions(mesh, face, None));
        for at in positions(mesh, face, None) {
            assert!(dot(n, at.map(f64::from)) > 0.0, "face {id} looks inwards");
        }
    }
}

/// What the file's triangles enclose.
fn volume(mesh: &EditMesh) -> f64 {
    let mut sum = 0.0;
    for face in mesh.faces.values() {
        let at: Vec<V3> = (positions(mesh, face, None).iter())
            .map(|p| p.map(f64::from))
            .collect();
        for i in 1..at.len() - 1 {
            sum += dot(at[0], cross(at[i], at[i + 1])) / 6.0;
        }
    }
    sum
}

/// A flat mesh in X and Y still covers `area` once, every UV still where its corner lies.
fn covers(mesh: &EditMesh, area: f64) {
    let mut sum = 0.0;
    for face in mesh.faces.values() {
        sum += area_normal(&positions(mesh, face, None))[2] / 2.0;
        for c in &face.corners {
            let at = mesh.points[&c.point].at;
            assert!(near3([c.uv[0], c.uv[1], 0.0], at), "{:?} at {at:?}", c.uv);
        }
    }
    assert!((sum - area).abs() < 1e-5, "{sum}");
}

/// How many edges have one face: a hole or a crack adds some.
fn border(mesh: &EditMesh) -> usize {
    let edges = topo::edges(mesh);
    assert!(edges.values().all(|s| s.len() <= 2));
    edges.values().filter(|s| s.len() == 1).count()
}

/// The mesh written over `before` and read back holds the same triangles.
fn bakes(mesh: &EditMesh, before: &[u8]) {
    let mut mesh = mesh.clone();
    let count = mesh.triangles();
    let baked = bake(&mut mesh, before).unwrap();
    let read = take(mesh.kind, &baked.bytes).unwrap();
    assert_eq!((read.triangles(), read.faces.len()), (count, count));
    assert_eq!(read.frame_keys, mesh.frame_keys);
    assert_eq!(read.points.len(), mesh.points.len());
}

fn walk(mesh: &EditMesh, face: FaceId) -> Vec<[f32; 3]> {
    positions(mesh, &mesh.faces[&face], None)
}

fn walk2(mesh: &EditMesh, face: FaceId) -> Vec<[f32; 2]> {
    (walk(mesh, face).iter()).map(|p| [p[0], p[1]]).collect()
}

fn places(mesh: &EditMesh, points: &[PointId]) -> Vec<[f32; 3]> {
    points.iter().map(|p| mesh.points[p].at).collect()
}

/// Two squares whose shared side is a UV seam: the second square's picture lies 10 to the right.
fn seamed() -> EditMesh {
    let mut mesh = grid(2, 1);
    for c in &mut mesh.faces.get_mut(&1).unwrap().corners {
        c.uv[0] += 10.0;
    }
    mesh
}

/// On the seam of [`seamed`] every point has both UVs, and nowhere a UV of neither side.
fn still_seamed(mesh: &EditMesh, on_seam: usize) {
    let mut seen: BTreeMap<PointId, BTreeSet<bool>> = BTreeMap::new();
    for c in mesh.faces.values().flat_map(|f| &f.corners) {
        let at = mesh.points[&c.point].at;
        let shift = c.uv[0] - at[0];
        assert!(shift.abs() < 1e-5 || (shift - 10.0).abs() < 1e-5, "{shift}");
        assert!((c.uv[1] - at[1]).abs() < 1e-5);
        if at[0] == 1.0 {
            seen.entry(c.point).or_default().insert(shift > 5.0);
        }
    }
    assert_eq!(seen.len(), on_seam);
    assert!(seen.values().all(|s| s.len() == 2));
}

fn subdivide_op(faces: &[FaceId], cuts: u32) -> Op {
    let faces = faces.to_vec();
    Op::Subdivide { faces, cuts }
}

fn loop_op(edge: [PointId; 2], cuts: u32, at: f32) -> Op {
    Op::LoopCut { edge, cuts, at }
}

fn on(point: PointId) -> KnifeAt {
    KnifeAt::Point { point }
}

fn spot(a: PointId, b: PointId, t: f32) -> KnifeAt {
    KnifeAt::Edge { edge: [a, b], t }
}

fn knife_op(path: &[KnifeAt]) -> Op {
    let path = path.to_vec();
    Op::Knife { path }
}

fn slide_op(rails: &[[PointId; 2]], at: f32) -> Op {
    let rails = rails.to_vec();
    Op::Slide { rails, at }
}

fn bevel_op(edges: &[[PointId; 2]], width: f32, segments: u32) -> Op {
    Op::Bevel {
        edges: edges.to_vec(),
        width,
        segments,
    }
}

// Subdivide

#[test]
fn a_square_cut_twice_becomes_nine_and_the_square_beside_it_takes_the_points_of_their_side() {
    let mesh = grid(2, 1);
    let (now, out) = made(&mesh, subdivide_op(&[0], 2));
    // Four sides of two points and four inside; the neighbour's six corners do not fan from its first.
    assert_eq!((now.points.len(), out.points.len()), (6 + 12, 12));
    assert_eq!(out.faces.len(), 9);
    assert!(out.faces.contains(&0), "the first small face keeps the id");
    assert!(out.faces.iter().all(|f| now.faces[f].corners.len() == 4));
    assert_eq!(now.triangles(), 18 + 4);
    let third = 1.0f32 / 3.0;
    assert_eq!(
        walk2(&now, 0),
        [[0.0, 0.0], [third, 0.0], [third, third], [0.0, third]]
    );
    covers(&now, 2.0);
    // Six points on the left and right sides, and six more along the top and the bottom.
    assert_eq!(border(&now), 3 * 3 + 3);
}

#[test]
fn a_triangle_cut_twice_becomes_nine_triangles_wound_as_it_was() {
    let mut mesh = grid(1, 1);
    mesh.faces.clear();
    let id = add(&mut mesh, &[0, 1, 2]);
    let (now, out) = made(&mesh, subdivide_op(&[id], 2));
    assert_eq!((now.faces.len(), out.faces.len()), (9, 9));
    assert!(now.faces.values().all(|f| f.corners.len() == 3));
    assert_eq!(out.points.len(), 6 + 1);
    let areas: Vec<f64> = (now.faces.values())
        .map(|f| area_normal(&positions(&now, f, None))[2])
        .collect();
    assert!(
        areas.iter().all(|a| (a - 1.0 / 9.0).abs() < 1e-6),
        "{areas:?}"
    );
    covers(&now, 0.5);
}

#[test]
fn subdividing_two_faces_shares_their_side_and_a_seam_along_it_stays_a_seam() {
    let (now, out) = made(&seamed(), subdivide_op(&[1, 0, 1], 1));
    assert_eq!((now.faces.len(), now.points.len()), (8, 15));
    assert_eq!(out.points.len(), 9);
    still_seamed(&now, 3);
    // Only one of them: the other takes the point in, with its own UV.
    let (now, _) = made(&seamed(), subdivide_op(&[0], 1));
    still_seamed(&now, 3);
    // Without a seam the two sides agree to the bit, so the file needs no second vertex.
    let (now, _) = made(&grid(2, 1), subdivide_op(&[0, 1], 2));
    let mut uvs: BTreeMap<PointId, BTreeSet<[u32; 2]>> = BTreeMap::new();
    for c in now.faces.values().flat_map(|f| &f.corners) {
        uvs.entry(c.point)
            .or_default()
            .insert(c.uv.map(f32::to_bits));
    }
    assert!(uvs.values().all(|u| u.len() == 1));
}

#[test]
fn a_subdivided_box_stays_closed_and_the_same_size() {
    for (faces, cuts) in [(vec![0, 1, 2, 3, 4, 5], 1), (vec![2], 1), (vec![0, 4], 3)] {
        let (now, _) = made(&cube(), subdivide_op(&faces, cuts));
        closed(&now);
        outward(&now);
        assert!((volume(&now) - 8.0).abs() < 1e-5);
    }
}

#[test]
fn subdivide_refuses_what_it_cannot_cut_and_names_it() {
    let mut mesh = grid(2, 1);
    let far = add_point(&mut mesh, [1.0, 3.0, 0.0]);
    let five = add(&mut mesh, &[3, 4, 5, far, 0]);
    refused(
        &mesh,
        subdivide_op(&[0, five], 1),
        &[
            "Face 2 has 5 corners",
            "cut it into three- or four-cornered",
        ],
    );
    refused(&mesh, subdivide_op(&[], 1), &["Nothing is selected"]);
    refused(&mesh, subdivide_op(&[77], 1), &["face 77", "Select again"]);
    refused(&mesh, subdivide_op(&[0], 0), &["from 1 to 64", "not 0"]);
    refused(&mesh, subdivide_op(&[0], 65), &["from 1 to 64", "not 65"]);
    // 25 squares of 64 cuts: 25 times 2 times 65 times 65.
    let many: Vec<u32> = (0..25).collect();
    refused(
        &grid(5, 5),
        subdivide_op(&many, 64),
        &["211250 triangles", "200000"],
    );
}

#[test]
fn a_face_that_names_a_point_twice_is_left_out_of_a_subdivide_and_said() {
    let mut mesh = grid(1, 1);
    let flat = add(&mut mesh, &[0, 1, 1]);
    let mut copy = mesh.clone();
    let out = subdivide_op(&[0, flat], 1).on(&mut copy).unwrap();
    assert_eq!(out.faces.len(), 4);
    assert!(out.notes[0].contains("Face 1 names one point twice"));
    refused(&mesh, subdivide_op(&[flat], 1), &["Face 1 names one point"]);
}

// Loop cut

#[test]
fn a_loop_cut_runs_to_both_borders_and_lies_as_far_across_as_asked() {
    let mesh = grid(3, 1);
    // The edge from (1, 0) to (1, 1), cut a quarter of the way from its first point.
    let (now, out) = made(&mesh, loop_op([1, 5], 1, 0.25));
    assert_eq!((now.faces.len(), now.points.len()), (6, 12));
    let mut at = places(&now, &out.points);
    at.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(
        at,
        [
            [0.0, 0.25, 0.0],
            [1.0, 0.25, 0.0],
            [2.0, 0.25, 0.0],
            [3.0, 0.25, 0.0]
        ]
    );
    assert!(now.faces.values().all(|f| f.corners.len() == 4));
    covers(&now, 3.0);
    assert_eq!(border(&now), 3 + 3 + 4);
    assert_eq!(out.notes.len(), 2);
    assert!(out.notes.iter().all(|n| n.contains("open edge between")));
    assert!(out.notes.iter().any(|n| n.contains("points 0 and 4")));
    assert!(out.notes.iter().any(|n| n.contains("points 3 and 7")));
    // Named the other way round it is measured from the other side.
    let (now, out) = made(&mesh, loop_op([5, 1], 1, 0.25));
    assert!(places(&now, &out.points).iter().all(|p| p[1] == 0.75));
    // From an open edge it runs one way; several cuts are even whatever `at` says.
    let (now, out) = made(&mesh, loop_op([0, 4], 3, 0.9));
    assert_eq!((now.faces.len(), out.points.len()), (12, 12));
    assert!(places(&now, &out.points).contains(&[2.0, 0.5, 0.0]));
    assert_eq!(out.notes.len(), 2);
    covers(&now, 3.0);
}

#[test]
fn a_loop_ends_at_a_triangle_which_takes_the_point_into_its_outline() {
    let mut mesh = grid(1, 1);
    let tip = add_point(&mut mesh, [2.0, 0.5, 0.0]);
    let id = add(&mut mesh, &[1, tip, 3]);
    let (now, out) = made(&mesh, loop_op([0, 2], 1, 0.5));
    assert_eq!(now.faces.len(), 3);
    assert_eq!(now.faces[&id].corners.len(), 4);
    assert_eq!(border(&now), 6);
    covers(&now, 1.5);
    let said = format!("The loop ended at face {id}, which has three corners");
    assert!(out.notes.contains(&said), "{:?}", out.notes);
}

#[test]
fn a_loop_round_a_cylinder_closes_and_the_seam_of_its_picture_stays() {
    let (mesh, bytes) = shape(&Prim::Cylinder {
        radius: 1.0,
        height: 2.0,
        sides: 8,
        ends: true,
    });
    let top = point_at(&mesh, mesh.points[&0].at);
    let (now, out) = made(&mesh, loop_op([top, 1], 1, 0.25));
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert_eq!((now.faces.len(), out.points.len()), (18, 8));
    assert!(places(&now, &out.points).iter().all(|p| p[1] == 0.5));
    closed(&now);
    bakes(&now, &bytes);
    // Each new point's corners share one UV, but at the seam, where the picture begins and ends.
    let mut seams = 0;
    for p in &out.points {
        let u: BTreeSet<u32> = (now.faces.values().flat_map(|f| &f.corners))
            .filter(|c| c.point == *p)
            .map(|c| c.uv[0].to_bits())
            .collect();
        seams += usize::from(u.len() == 2);
        assert!(u.len() <= 2);
    }
    assert_eq!(seams, 1);
}

#[test]
fn a_loop_round_a_box_stays_closed_with_every_count_of_cuts() {
    for cuts in [1, 2, 5] {
        let (now, out) = made(&cube(), loop_op([0, 4], cuts, 0.3));
        closed(&now);
        outward(&now);
        assert_eq!(now.faces.len(), 6 + 4 * cuts as usize);
        assert_eq!(out.points.len(), 4 * cuts as usize);
        assert!((volume(&now) - 8.0).abs() < 1e-5);
    }
    let (now, _) = made(&seamed(), loop_op([1, 4], 2, 0.5));
    still_seamed(&now, 4);
}

#[test]
fn a_loop_ends_where_the_surface_forks_and_where_it_meets_itself() {
    let mut mesh = grid(2, 1);
    let (a, b) = (
        add_point(&mut mesh, [1.0, 0.0, 1.0]),
        add_point(&mut mesh, [1.0, 1.0, 1.0]),
    );
    // A third square standing on the side the first two share.
    let id = add(&mut mesh, &[1, 4, b, a]);
    for c in &mut mesh.faces.get_mut(&id).unwrap().corners {
        c.normal = [1.0, 0.0, 0.0];
    }
    let (now, out) = made(&mesh, loop_op([0, 3], 1, 0.5));
    assert!(out.notes.iter().any(|n| n.contains("points 1 and 4")));
    assert!(out.notes.iter().any(|n| n.contains("forks")));
    // The first square is cut; the other two take the point in.
    assert_eq!(now.faces.len(), 4);
    assert_eq!(now.faces[&1].corners.len(), 5);
    assert_eq!(now.faces[&id].corners.len(), 5);
    refused(
        &mesh,
        loop_op([1, 4], 1, 0.5),
        &["3 faces meet", "points 1 and 4"],
    );

    // Three squares, the third of which turns back onto the right side of the first: the loop comes in there across
    // its own way. (Such a strip cannot lie flat, so its shape is not looked at here.)
    let mut mesh = grid(1, 1);
    let far = add_point(&mut mesh, [1.0, 2.0, 0.0]);
    let side = add_point(&mut mesh, [0.0, 2.0, 1.0]);
    add(&mut mesh, &[2, 3, far, side]);
    add(&mut mesh, &[side, far, 3, 1]);
    let mut now = mesh.clone();
    let out = loop_op([0, 1], 1, 0.5).on(&mut now).unwrap();
    assert!((out.notes.iter()).any(|n| n.contains("met itself at face 0")));
    assert_eq!(out.points.len(), 4);
    assert_eq!(border(&now), border(&mesh) + 1, "no crack where it ended");
}

#[test]
fn a_loop_cut_refuses_what_is_no_edge_what_has_no_square_and_numbers_out_of_range() {
    let mesh = grid(2, 1);
    refused(
        &mesh,
        loop_op([0, 4], 1, 0.5),
        &["Points 0 and 4 share no edge"],
    );
    refused(&mesh, loop_op([1, 1], 1, 0.5), &["share no edge"]);
    refused(&mesh, loop_op([0, 99], 1, 0.5), &["point 99"]);
    refused(&mesh, loop_op([0, 3], 0, 0.5), &["from 1 to 64"]);
    refused(&mesh, loop_op([0, 3], 65, 0.5), &["from 1 to 64"]);
    for at in [0.0, 1.0, -0.5, f32::NAN, f32::INFINITY] {
        refused(&mesh, loop_op([0, 3], 1, at), &["above 0 and below 1"]);
    }
    let body = taken(Kind::Character, &body_444());
    refused(
        &body,
        loop_op([0, 1], 1, 0.5),
        &["No four-cornered face", "points 0 and 1"],
    );
    let wide = shape(&Prim::Plane {
        size: [1.0, 1.0],
        squares: [128, 128],
    });
    // 32768 triangles, and two a cut more for each of 128 squares.
    let (now, _) = made(&wide.0, loop_op([0, 1], 64, 0.5));
    assert_eq!(now.triangles(), 32768 + 128 * 128);
    // Each loop after that crosses the same 128 squares: the eleventh would go past what the client reads.
    let mut now = now;
    // Of the two edges at the corner, the one the loops so far have cut runs to the newer point.
    let newest = |mesh: &EditMesh| {
        let edges = topo::edges(mesh);
        [0, edges.keys().rfind(|e| e.0 == 0).unwrap().1]
    };
    for _ in 0..9 {
        loop_op(newest(&now), 64, 0.5).on(&mut now).unwrap();
    }
    assert_eq!(now.triangles(), 32768 + 10 * 128 * 128);
    refused(
        &now,
        loop_op(newest(&now), 64, 0.5),
        &["212992 triangles", "200000"],
    );
    // And a bevel of every edge inside the plane.
    let inner: Vec<[PointId; 2]> = (topo::edges(&wide.0).iter())
        .filter(|(_, sides)| sides.len() == 2)
        .map(|(e, _)| [e.0, e.1])
        .collect();
    refused(
        &wide.0,
        bevel_op(&inner, 0.001, 64),
        &["triangles", "200000"],
    );
}

// Knife

#[test]
fn a_knife_through_two_squares_cuts_each_along_the_straight_line() {
    let mesh = grid(2, 1);
    // From the bottom of the first, over the shared side, to the top of the second.
    let path = [spot(0, 1, 0.5), spot(4, 1, 0.75), spot(4, 5, 0.5)];
    let (now, out) = made(&mesh, knife_op(&path));
    assert_eq!(
        places(&now, &out.points),
        [[0.5, 0.0, 0.0], [1.0, 0.25, 0.0], [1.5, 1.0, 0.0]]
    );
    assert_eq!((now.faces.len(), now.points.len()), (4, 9));
    // A corner cut off each square: three corners, and five for the rest.
    let mut counts: Vec<usize> = now.faces.values().map(|f| f.corners.len()).collect();
    counts.sort_unstable();
    assert_eq!(counts, [3, 3, 5, 5]);
    covers(&now, 2.0);
    assert_eq!(border(&now), 6 + 2);
    assert!(out.notes.is_empty());
    let (now, _) = made(&seamed(), knife_op(&path));
    still_seamed(&now, 3);
}

#[test]
fn a_later_part_of_a_knife_path_cuts_the_face_an_earlier_part_left() {
    // Across the square from corner to corner, then from the last corner to the middle of the far side.
    let mesh = grid(1, 1);
    let (now, out) = made(&mesh, knife_op(&[on(0), on(3), spot(0, 1, 0.5)]));
    assert_eq!(now.faces.len(), 3);
    assert!(now.faces.values().all(|f| f.corners.len() == 3));
    assert_eq!(out.points.len(), 3);
    covers(&now, 1.0);
    // A V inside one face: the second line lies in one half of the first.
    let path = [spot(0, 1, 0.25), spot(2, 3, 0.5), spot(0, 1, 0.75)];
    refused(&mesh, knife_op(&path), &["points 0 and 1 twice"]);
    let path = [spot(0, 2, 0.5), spot(2, 3, 0.5), spot(1, 3, 0.5)];
    let (now, _) = made(&mesh, knife_op(&path));
    assert_eq!(now.faces.len(), 3);
    covers(&now, 1.0);
}

#[test]
fn a_knife_lifted_over_a_gap_says_where_and_cuts_the_rest() {
    let mesh = grid(3, 1);
    // From the first square straight into the third.
    let path = [spot(0, 4, 0.5), spot(4, 5, 0.5), spot(6, 7, 0.5), on(3)];
    let (now, out) = made(&mesh, knife_op(&path));
    assert_eq!(now.faces.len(), 3 + 2);
    covers(&now, 3.0);
    assert_eq!(out.notes.len(), 1);
    let said = &out.notes[0];
    assert!(said.contains("the edge between points 4 and 5"), "{said}");
    assert!(said.contains("the edge between points 6 and 7"), "{said}");
}

#[test]
fn a_knife_along_an_edge_that_is_there_cuts_nothing_and_a_whole_path_of_those_is_refused() {
    let mesh = grid(2, 1);
    refused(&mesh, knife_op(&[on(0), on(1)]), &["cuts nothing"]);
    refused(
        &mesh,
        knife_op(&[on(0), on(5)]),
        &["cuts nothing", "point 0 and point 5"],
    );
    // The point alone is something: both faces beside it take it in.
    let (now, _) = made(&mesh, knife_op(&[on(1), spot(1, 4, 0.5), on(4), on(1)]));
    assert_eq!((now.faces.len(), now.points.len()), (2, 7));
    assert!(now.faces.values().all(|f| f.corners.len() == 5));
    covers(&now, 2.0);
}

#[test]
fn a_knife_refuses_places_that_are_not_there_a_bend_and_a_fold() {
    let mesh = grid(2, 1);
    refused(&mesh, knife_op(&[]), &["Nothing is selected"]);
    refused(&mesh, knife_op(&[on(0)]), &["two places"]);
    refused(&mesh, knife_op(&[on(0), on(42)]), &["point 42"]);
    refused(
        &mesh,
        knife_op(&[on(0), spot(0, 5, 0.5)]),
        &["Points 0 and 5 share no edge"],
    );
    for t in [0.0, 1.0, f32::NAN] {
        refused(
            &mesh,
            knife_op(&[on(0), spot(1, 4, t)]),
            &["above 0 and below 1"],
        );
    }
    // An arrow head that bends in at (1, 0.5): the line between its two feet lies outside.
    let (arrow, id) = outline(&[[0.0, 0.0], [1.0, 0.5], [2.0, 0.0], [1.0, 2.0]]);
    refused(
        &arrow,
        knife_op(&[on(0), on(2)]),
        &["points 0 and 2", &format!("face {id}")],
    );
    // Two faces on the same four points, back to back.
    let mut fold = grid(1, 1);
    add(&mut fold, &[0, 1, 3, 2]);
    refused(
        &fold,
        knife_op(&[on(0), on(3)]),
        &["Faces 0, 1", "point 0 and point 3"],
    );
}

#[test]
fn a_knife_round_a_box_leaves_it_closed() {
    let path = [
        spot(4, 6, 0.5),
        spot(5, 7, 0.25),
        spot(1, 3, 0.75),
        spot(0, 2, 0.5),
    ];
    let (now, out) = made(&cube(), knife_op(&path));
    closed(&now);
    outward(&now);
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert_eq!((now.faces.len(), now.points.len()), (9, 12));
    assert!((volume(&now) - 8.0).abs() < 1e-5);
}

// Slide

#[test]
fn points_slide_by_the_mesh_as_it_was_and_carry_what_lies_along_the_rail() {
    let mesh = framed(grid(2, 1));
    // 1 towards 2 and 0 towards 1: 0 goes half way to where 1 was, not to where it went.
    let (now, out) = made(&mesh, slide_op(&[[1, 2], [0, 1]], 0.5));
    assert_eq!(out.points, [1, 0]);
    assert_eq!(now.points[&1].at, [1.5, 0.0, 0.0]);
    assert_eq!(now.points[&0].at, [0.5, 0.0, 0.0]);
    assert_eq!(now.points[&1].frames, [[1.5, 0.0, 1.0]]);
    assert_eq!((now.faces.len(), now.points.len()), (2, 6));
    // The second square holds the rail 1-2, the first does not: its corner there shared the second's UV and stays
    // joined to it, so the slide opens no seam.
    let uv = |face: FaceId, point: PointId| {
        (now.faces[&face].corners.iter().find(|c| c.point == point))
            .unwrap()
            .uv
    };
    assert_eq!(uv(1, 1), [1.5, 0.0]);
    assert_eq!(uv(0, 1), [1.5, 0.0]);
    assert_eq!(uv(0, 0), [0.5, 0.0]);
}

/// Four triangles round point 0, in two halves whose pictures part along 1-0-3 and meet at point 0 only. The point
/// slides along the seam: each half's corners follow the face of their own half that holds the rail, whichever face
/// comes first, so the edges 0-2 and 0-4 inside the halves stay joined.
#[test]
fn a_slide_keeps_each_corner_with_the_face_it_was_joined_to_across_an_edge() {
    let mut mesh = EditMesh::new(Kind::Item);
    for at in [
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
    ] {
        add_point(&mut mesh, at);
    }
    for points in [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1]] {
        add(&mut mesh, &points);
    }
    // The lower half (faces 2 and 3) has pictures of its own at the two ends of the seam.
    for (face, point) in [(2, 3), (3, 1)] {
        let corners = &mut mesh.faces.get_mut(&face).unwrap().corners;
        corners.iter_mut().find(|c| c.point == point).unwrap().uv[1] = -0.3;
    }
    let uv = |mesh: &EditMesh, face: FaceId, point: PointId| {
        (mesh.faces[&face].corners.iter().find(|c| c.point == point))
            .unwrap()
            .uv
    };
    let (now, _) = made(&mesh, slide_op(&[[0, 1]], 0.5));
    assert_eq!(now.points[&0].at, [0.5, 0.0, 0.0]);
    assert_eq!(uv(&now, 0, 0), [0.5, 0.0]);
    assert_eq!(uv(&now, 3, 0), [0.5, -0.15]);
    assert_eq!(uv(&now, 1, 0), uv(&now, 0, 0), "the upper half stays one");
    assert_eq!(uv(&now, 2, 0), uv(&now, 3, 0), "the lower half stays one");
    // A corner that shares no edge's picture with a face of the rail keeps its own.
    let mut apart = mesh.clone();
    for face in [1, 2] {
        for c in &mut apart.faces.get_mut(&face).unwrap().corners {
            c.uv[0] += 10.0;
        }
    }
    let (now, out) = made(&apart, slide_op(&[[0, 1]], 0.5));
    assert_eq!(uv(&now, 1, 0), [10.0, 0.0]);
    assert_eq!(uv(&now, 2, 0), [10.0, 0.0]);
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    // The seam runs along the rail only and ends at the slid point: each side takes the point along its own
    // picture, so the seam has to run on round the point. It does so along one edge, and that is said.
    let mut ends = mesh.clone();
    let corners = &mut ends.faces.get_mut(&2).unwrap().corners;
    corners.iter_mut().find(|c| c.point == 3).unwrap().uv[1] = 0.0;
    let (now, out) = made(&ends, slide_op(&[[0, 1]], 0.5));
    assert_eq!(uv(&now, 1, 0), uv(&now, 0, 0));
    assert_eq!(uv(&now, 2, 0), uv(&now, 3, 0));
    assert_ne!(uv(&now, 1, 0), uv(&now, 2, 0));
    assert_eq!(out.notes.len(), 1, "{:?}", out.notes);
    assert!(out.notes[0].contains("ended at point 0"), "{:?}", out.notes);
    assert!(out.notes[0].contains("to point 3"), "{:?}", out.notes);
}

#[test]
fn a_slide_along_a_seam_moves_each_sides_own_uv_along_its_own_picture() {
    let (now, _) = made(&seamed(), slide_op(&[[1, 4]], 0.25));
    assert_eq!(now.points[&1].at, [1.0, 0.25, 0.0]);
    still_seamed(&now, 2);
}

#[test]
fn a_slide_refuses_rails_that_are_no_edge_and_a_point_given_two() {
    let mesh = grid(2, 1);
    refused(&mesh, slide_op(&[], 0.5), &["Nothing is selected"]);
    refused(
        &mesh,
        slide_op(&[[0, 1], [0, 4]], 0.5),
        &["Points 0 and 4 share no edge"],
    );
    refused(&mesh, slide_op(&[[2, 2]], 0.5), &["share no edge"]);
    refused(&mesh, slide_op(&[[0, 50]], 0.5), &["point 50"]);
    refused(
        &mesh,
        slide_op(&[[0, 1], [0, 3]], 0.5),
        &["Point 0", "two edges"],
    );
    for at in [0.0, 1.0, f32::NAN, f32::NEG_INFINITY] {
        refused(&mesh, slide_op(&[[0, 1]], at), &["above 0 and below 1"]);
    }
}

#[test]
fn a_box_with_a_slid_edge_stays_closed_and_a_face_that_bends_in_still_fans() {
    let (now, _) = made(&cube(), slide_op(&[[7, 5], [6, 4]], 0.5));
    closed(&now);
    outward(&now);
    // The top's far edge came down by 1: a wedge of 1 by 2 by 2, halved, is gone.
    assert!((volume(&now) - 6.0).abs() < 1e-5);
    // The middle of a five-cornered face's side pulled far in: `sound` checks the fan.
    let (mesh, _) = outline(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    let (cut, out) = made(&mesh, knife_op(&[spot(0, 1, 0.5), on(1)]));
    let (cut, _) = made(&cut, knife_op(&[on(out.points[0]), on(2)]));
    let (now, _) = made(&cut, slide_op(&[[out.points[0], 2]], 0.75));
    assert_eq!(now.triangles(), 3);
}

// Bevel

#[test]
fn one_edge_of_a_box_becomes_a_band_that_opens_to_its_width_at_both_ends() {
    let mesh = cube();
    // The edge the top (+Y) and the front (+Z) share.
    let (now, out) = made(&mesh, bevel_op(&[[7, 6]], 0.5, 1));
    closed(&now);
    outward(&now);
    assert_eq!((now.points.len(), now.faces.len()), (10, 7));
    assert!(!now.points.contains_key(&6) && !now.points.contains_key(&7));
    let [band] = out.faces[..] else {
        panic!("one band: {:?}", out.faces)
    };
    let at = walk(&now, band);
    assert_eq!(at.len(), 4);
    for x in [-1.0, 1.0] {
        assert!(at.contains(&[x, 1.0, 0.5]) && at.contains(&[x, 0.5, 1.0]));
    }
    let slope = 0.5f32.sqrt();
    assert!(
        (now.faces[&band].corners.iter()).all(|c| near3(c.normal, [0.0, slope, slope])),
        "flat, and out of the box"
    );
    // The two ends gained a corner, the top and the front kept four.
    let counts: Vec<usize> = (0..6).map(|f| now.faces[&f].corners.len()).collect();
    assert_eq!(counts, [5, 5, 4, 4, 4, 4]);
    // A prism of half by half over 2, halved, is gone.
    assert!((volume(&now) - 7.75).abs() < 1e-5);
    // The top's UVs run from 0 to 1 over a side of 2: its two new corners lie a quarter in, on its own picture.
    let top = |mesh: &EditMesh, at: [f32; 3]| {
        let point = point_at(mesh, at);
        (mesh.faces[&2].corners.iter().find(|c| c.point == point))
            .unwrap()
            .uv
    };
    let (edge, back) = (top(&mesh, [1.0, 1.0, 1.0]), top(&mesh, [1.0, 1.0, -1.0]));
    let new = top(&now, [1.0, 1.0, 0.5]);
    for k in 0..2 {
        assert!((new[k] - (edge[k] * 0.75 + back[k] * 0.25)).abs() < 1e-6);
    }
}

#[test]
fn three_segments_round_the_edge_towards_where_it_was() {
    let (now, out) = made(&cube(), bevel_op(&[[6, 7]], 0.5, 3));
    closed(&now);
    outward(&now);
    assert_eq!((now.points.len(), now.faces.len()), (14, 9));
    assert_eq!(out.faces.len(), 3);
    let v = volume(&now);
    assert!(v > 7.75 && v < 8.0, "rounder than the flat band: {v}");
    // The arc is even about its middle and lies outside the flat band.
    for p in &out.points {
        let at = now.points[p].at;
        assert!(at[1] + at[2] >= 1.5 - 1e-6, "{at:?}");
        assert!((now.points.values()).any(|q| near3(q.at, [at[0], at[2], at[1]])));
    }
}

#[test]
fn a_chain_of_two_edges_turns_the_corner_on_one_shared_side_and_narrows_at_its_ends() {
    for segments in [1u32, 3] {
        let (now, out) = made(&cube(), bevel_op(&[[7, 6], [5, 7]], 0.5, segments));
        closed(&now);
        outward(&now);
        // The corner became two points, one inside the front, one down the edge the other two faces share.
        let inner = segments as usize - 1;
        assert_eq!(now.points.len(), 7 + 2 + inner);
        point_at(&now, [0.5, 0.5, 1.0]);
        point_at(&now, [1.0, 1.0, 0.5]);
        assert!(now.points.contains_key(&6) && now.points.contains_key(&5));
        assert!(!now.points.contains_key(&7));
        assert_eq!(out.faces.len(), 2 * segments as usize);
        assert!(out.faces.iter().all(|f| now.faces[f].corners.len() == 3));
        assert!(out.notes.is_empty());
    }
}

#[test]
fn three_edges_meeting_at_a_corner_are_closed_by_a_cap() {
    for segments in [1u32, 3] {
        let (now, out) = made(&cube(), bevel_op(&[[7, 6], [7, 5], [3, 7]], 0.5, segments));
        closed(&now);
        outward(&now);
        let inner = segments as usize - 1;
        assert_eq!(now.points.len(), 7 + 3 + 3 * inner);
        for at in [[0.5, 0.5, 1.0], [0.5, 1.0, 0.5], [1.0, 0.5, 0.5]] {
            point_at(&now, at);
        }
        if segments == 1 {
            assert_eq!(out.faces.len(), 3 + 1);
            let cap = &now.faces[out.faces.last().unwrap()];
            assert_eq!(cap.corners.len(), 3);
            let third = (1.0f32 / 3.0).sqrt();
            assert!(cap.corners.iter().all(|c| near3(c.normal, [third; 3])));
        }
    }
}

#[test]
fn every_edge_of_a_box_bevelled_gives_the_solid_reckoned_by_hand() {
    let all: Vec<[PointId; 2]> = topo::edges(&cube()).keys().map(|e| [e.0, e.1]).collect();
    assert_eq!(all.len(), 12);
    let (now, _) = made(&cube(), bevel_op(&all, 0.5, 1));
    closed(&now);
    outward(&now);
    assert_eq!((now.points.len(), now.faces.len()), (24, 6 + 12 + 8));
    // Twelve prisms of 1/8 and eight corners of 5/48 are gone.
    let left = 8.0 - 12.0 / 8.0 - 8.0 * 5.0 / 48.0;
    assert!((volume(&now) - left).abs() < 1e-5, "{}", volume(&now));
    for segments in [2, 3, 4] {
        let (now, _) = made(&cube(), bevel_op(&all, 0.5, segments));
        closed(&now);
        outward(&now);
        assert!(volume(&now) > left);
    }
    // A ring round the top: at each corner one point goes in, the other down.
    let ring = [[2, 3], [3, 7], [7, 6], [6, 2]];
    let (now, _) = made(&cube(), bevel_op(&ring, 0.25, 2));
    closed(&now);
    outward(&now);
    point_at(&now, [0.75, 1.0, 0.75]);
    point_at(&now, [1.0, 0.75, 1.0]);
}

#[test]
fn edges_inside_a_flat_sheet_bevel_without_a_crack_a_fold_or_a_moved_uv() {
    let mesh = grid(4, 4);
    let p = |i: u32, j: u32| j * 5 + i;
    let cases: [(&str, Vec<[u32; 2]>); 6] = [
        ("one edge", vec![[p(1, 2), p(2, 2)]]),
        ("two in a row", vec![[p(1, 2), p(2, 2)], [p(2, 2), p(3, 2)]]),
        ("a turn", vec![[p(1, 2), p(2, 2)], [p(2, 2), p(2, 3)]]),
        (
            "three",
            vec![[p(1, 2), p(2, 2)], [p(2, 2), p(2, 3)], [p(2, 2), p(3, 2)]],
        ),
        (
            "four",
            vec![
                [p(1, 2), p(2, 2)],
                [p(2, 2), p(2, 3)],
                [p(2, 2), p(3, 2)],
                [p(2, 1), p(2, 2)],
            ],
        ),
        ("two apart", vec![[p(1, 1), p(1, 2)], [p(2, 2), p(3, 2)]]),
    ];
    for (name, edges) in &cases {
        for segments in 1..=4 {
            let (now, _) = made(&mesh, bevel_op(edges, 0.25, segments));
            covers(&now, 16.0);
            assert_eq!(border(&now), 16, "{name}, {segments} segments");
        }
    }
    // From border to border the band opens along the border itself.
    let (now, _) = made(&grid(2, 1), bevel_op(&[[1, 4]], 0.25, 1));
    covers(&now, 2.0);
    assert_eq!((now.faces.len(), now.points.len()), (3, 8));
    // Two inner edges that meet on the border: the bite between the bands is closed too.
    let mut mesh = grid(2, 1);
    mesh.faces.clear();
    add(&mut mesh, &[0, 1, 3]);
    add(&mut mesh, &[1, 4, 3]);
    add(&mut mesh, &[1, 2, 5]);
    add(&mut mesh, &[1, 5, 4]);
    let (now, _) = made(&mesh, bevel_op(&[[1, 3], [1, 5]], 0.125, 1));
    covers(&now, 2.0);
}

#[test]
fn a_bevel_beside_more_than_three_faces_keeps_the_point_for_them() {
    // The pole of a ball: eight triangles meet there.
    let (mesh, bytes) = shape(&Prim::Sphere {
        radius: 1.0,
        around: 8,
        rings: 4,
    });
    let far = topo::edges(&mesh).keys().find(|e| e.0 == 0).unwrap().1;
    for segments in [1, 2, 3] {
        for edges in [vec![[0, far]], vec![[0, far], [0, far + 1], [0, far + 4]]] {
            let mut now = mesh.clone();
            let out = bevel_op(&edges, 0.1, segments).on(&mut now).unwrap();
            closed(&now);
            outward(&now);
            assert_eq!(now.points.contains_key(&0), edges.len() == 1);
            for f in &out.faces {
                let face = &now.faces[f];
                let n = area_normal(&positions(&now, face, None));
                assert!((face.corners.iter()).all(|c| dot(n, c.normal.map(f64::from)) > 0.0));
            }
            bakes(&now, &bytes);
        }
    }
}

#[test]
fn a_bevel_wider_than_an_edge_beside_it_stops_at_nine_tenths_and_says_so() {
    let (now, out) = made(&cube(), bevel_op(&[[6, 7]], 5.0, 1));
    closed(&now);
    point_at(&now, [1.0, 1.0, -0.8]);
    assert_eq!(out.notes.len(), 4, "{:?}", out.notes);
    assert!(out.notes.iter().all(|n| n.contains("90%")));
    assert!(out.notes.iter().any(|n| n.contains("points 5 and 7")));
}

#[test]
fn a_bevel_refuses_a_width_that_turns_an_edge_over_and_names_the_edge() {
    let all: Vec<[PointId; 2]> = topo::edges(&cube()).keys().map(|e| [e.0, e.1]).collect();
    refused(
        &cube(),
        bevel_op(&all, 1.0, 1),
        &["too wide", "points 1 and 3"],
    );
    // Two edges across one face, each opening along the sides between them.
    refused(
        &cube(),
        bevel_op(&[[2, 3], [6, 7]], 1.25, 1),
        &["too wide", "edge between points"],
    );
    // The width is said as it was typed: a number that is not whole in halves comes back as the same number.
    refused(&cube(), bevel_op(&all, 1.6, 1), &["A bevel 1.6 wide is"]);
}

#[test]
fn a_bevel_refuses_open_forked_and_missing_edges_and_numbers_out_of_range() {
    let mut mesh = grid(2, 1);
    refused(&mesh, bevel_op(&[], 0.1, 1), &["Nothing is selected"]);
    refused(
        &mesh,
        bevel_op(&[[1, 4], [0, 1]], 0.1, 1),
        &["points 0 and 1 is open"],
    );
    refused(
        &mesh,
        bevel_op(&[[0, 4]], 0.1, 1),
        &["Points 0 and 4 share no edge"],
    );
    refused(&mesh, bevel_op(&[[0, 60]], 0.1, 1), &["point 60"]);
    for width in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        refused(&mesh, bevel_op(&[[1, 4]], width, 1), &["above 0"]);
    }
    refused(&mesh, bevel_op(&[[1, 4]], 1e-30, 1), &["point 1", "narrow"]);
    refused(&mesh, bevel_op(&[[1, 4]], 0.1, 0), &["from 1 to 64"]);
    refused(&mesh, bevel_op(&[[1, 4]], 0.1, 65), &["from 1 to 64"]);
    let mut wound = mesh.clone();
    wound.faces.get_mut(&1).unwrap().corners.reverse();
    refused(
        &wound,
        bevel_op(&[[1, 4]], 0.1, 1),
        &["Faces 0 and 1", "wound against"],
    );
    let top = add_point(&mut mesh, [1.0, 0.5, 1.0]);
    add(&mut mesh, &[1, 4, top]);
    refused(
        &mesh,
        bevel_op(&[[1, 4]], 0.1, 1),
        &["3 faces meet", "points 1 and 4"],
    );
    // Two triangles back to back: nothing beside the edge to open along.
    let mut pillow = grid(1, 1);
    pillow.faces.clear();
    add(&mut pillow, &[0, 1, 3]);
    add(&mut pillow, &[1, 0, 3]);
    refused(
        &pillow,
        bevel_op(&[[0, 1]], 0.1, 1),
        &["points 0 and 1", "cannot be bevelled"],
    );
}

#[test]
fn a_bevel_across_a_seam_leaves_each_face_its_own_picture() {
    let (now, out) = made(&seamed(), bevel_op(&[[1, 4]], 0.25, 1));
    let band = &now.faces[&out.faces[0]];
    for c in &band.corners {
        let x = now.points[&c.point].at[0];
        let shift = if x > 1.0 { 10.0 } else { 0.0 };
        assert_eq!(c.uv[0], x + shift);
    }
    for (id, shift) in [(0, 0.0), (1, 10.0)] {
        for c in &now.faces[&id].corners {
            assert_eq!(c.uv[0], now.points[&c.point].at[0] + shift);
        }
    }
}

#[test]
fn a_bevel_past_a_point_in_the_middle_of_a_side_goes_straight_on() {
    // The shared side has a point half way: at it the two chosen edges are one line in both faces.
    let mut cut = boned(grid(2, 1));
    let made_at = knife_op(&[spot(1, 4, 0.5), on(4)]).on(&mut cut).unwrap();
    let middle = made_at.points[0];
    for segments in [1, 2] {
        let (now, _) = made(&cut, bevel_op(&[[1, middle], [middle, 4]], 0.25, segments));
        covers(&now, 2.0);
        point_at(&now, [0.75, 0.5, 0.0]);
        point_at(&now, [1.25, 0.5, 0.0]);
        assert_eq!(border(&now), 6);
    }
}

#[test]
fn a_bevel_in_a_face_that_bends_in_draws_back_into_the_face() {
    // An L of one face, its bend at (1, 1), the square that fills the bend, and the two edges between them.
    let mut mesh = grid(2, 2);
    mesh.faces.clear();
    let bent = add(&mut mesh, &[0, 1, 2, 5, 4, 7, 8, 6, 3]);
    // Corners 7 and 8 lie outside the L: the outline runs 0, 2, 5, 4, 7, 6.
    let keep = |c: &Corner| [0, 2, 5, 4, 7, 6].contains(&c.point);
    mesh.faces.get_mut(&bent).unwrap().corners.retain(keep);
    let bent = settle(&mut mesh, [bent]).unwrap();
    assert_eq!(bent.len(), 1);
    add(&mut mesh, &[4, 5, 8, 7]);
    let (now, _) = made(&mesh, bevel_op(&[[4, 5], [4, 7]], 0.25, 1));
    covers(&now, 4.0);
    point_at(&now, [0.75, 0.75, 0.0]);
    point_at(&now, [1.25, 1.25, 0.0]);
}

/// Numbers that look drawn by lot and are the same every time.
struct Lot(u64);

impl Lot {
    fn below(&mut self, n: usize) -> usize {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % n
    }
}

#[test]
fn any_choice_of_edges_on_a_closed_shape_bevels_closed_or_is_refused_whole() {
    let round = Prim::Cylinder {
        radius: 1.0,
        height: 2.0,
        sides: 6,
        ends: true,
    };
    let ball = Prim::Sphere {
        radius: 1.0,
        around: 6,
        rings: 4,
    };
    let mut lot = Lot(7);
    let mut done = 0;
    for prim in [Prim::Box { size: [2.0; 3] }, round, ball] {
        let mesh = shape(&prim).0;
        let edges: Vec<Edge> = topo::edges(&mesh).into_keys().collect();
        for _ in 0..400 {
            let count = 1 + lot.below(edges.len());
            let some: Vec<[PointId; 2]> = (0..count)
                .map(|_| edges[lot.below(edges.len())])
                .map(|e| [e.0, e.1])
                .collect();
            let width = [0.02, 0.1, 0.3][lot.below(3)];
            let op = bevel_op(&some, width, 1 + lot.below(4) as u32);
            let mut now = mesh.clone();
            match op.on(&mut now) {
                Err(_) => assert_eq!(now, mesh),
                Ok(_) => {
                    done += 1;
                    closed(&now);
                }
            }
        }
    }
    assert!(done > 800, "{done}");
}

#[test]
fn edits_made_one_after_another_on_a_box_keep_it_closed() {
    let mut lot = Lot(11);
    let mut kinds = [0usize; 5];
    for _ in 0..150 {
        let mut mesh = cube();
        for _ in 0..6 {
            let edges: Vec<Edge> = topo::edges(&mesh).into_keys().collect();
            let faces: Vec<FaceId> = mesh.faces.keys().copied().collect();
            let mut some = || edges[lot.below(edges.len())];
            let (a, b, c) = (some(), some(), some());
            let kind = lot.below(5);
            let op = match kind {
                0 => subdivide_op(&[faces[lot.below(faces.len())]], 1),
                1 => loop_op([a.0, a.1], 1 + lot.below(2) as u32, 0.4),
                2 => knife_op(&[spot(a.0, a.1, 0.3), spot(b.0, b.1, 0.6), on(c.0)]),
                3 => slide_op(&[[a.0, a.1]], 0.2),
                _ => bevel_op(&[[a.0, a.1], [b.0, b.1]], 0.05, 1 + lot.below(3) as u32),
            };
            let before = mesh.clone();
            match op.on(&mut mesh) {
                Err(_) => assert_eq!(mesh, before),
                Ok(_) => {
                    kinds[kind] += 1;
                    closed(&mesh);
                }
            }
        }
    }
    assert!(kinds.iter().all(|k| *k > 50), "{kinds:?}");
}

// All of them

/// One of each edit that fits a sheet of 3 by 3 squares.
fn each() -> Vec<Op> {
    vec![
        subdivide_op(&[4, 0], 2),
        loop_op([5, 9], 2, 0.5),
        knife_op(&[spot(0, 1, 0.3), spot(5, 4, 0.6), on(9), spot(13, 14, 0.5)]),
        slide_op(&[[5, 6], [10, 9]], 0.3),
        bevel_op(&[[5, 6]], 0.2, 1),
        bevel_op(&[[5, 6], [6, 10], [6, 7]], 0.2, 3),
        bevel_op(&[[5, 6], [6, 10]], 0.2, 2),
    ]
}

#[test]
fn every_edit_carries_vertex_frames_and_bones_and_the_file_it_gives_reads_back() {
    for op in each() {
        let (now, _) = made(&framed(grid(3, 3)), op.clone());
        bakes(&now, &square());
        let (now, _) = made(&boned(grid(3, 3)), op.clone());
        bakes(&now, &body_444());
        let bones: BTreeSet<u8> = (now.points.values())
            .filter_map(|p| p.skin)
            .flat_map(|s| s.bones)
            .collect();
        assert!(bones.iter().all(|b| *b < 2));
    }
}

#[test]
fn every_edit_works_on_meshes_read_from_a_file() {
    let item = taken(Kind::Item, &square());
    let at = |x: f32, y: f32| point_at(&item, [x, y, 0.0]);
    let (a, b, c, d) = (at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0));
    for op in [
        subdivide_op(&[0, 1], 2),
        subdivide_op(&[1], 1),
        knife_op(&[on(b), spot(a, c, 0.5), on(d)]),
        slide_op(&[[c, a]], 0.25),
        bevel_op(&[[a, c]], 0.1, 1),
        bevel_op(&[[a, c]], 0.1, 3),
    ] {
        let (now, _) = made(&item, op);
        bakes(&now, &square());
    }
    // The two triangles have different UVs at (1, 1): half way along the diagonal they still do.
    let (now, out) = made(&item, knife_op(&[on(b), spot(a, c, 0.5), on(d)]));
    let uvs: BTreeSet<[u32; 2]> = (now.faces.values().flat_map(|f| &f.corners))
        .filter(|k| k.point == out.points[1])
        .map(|k| k.uv.map(f32::to_bits))
        .collect();
    let want = [[0.25f32, 0.25], [0.5, 0.5]].map(|uv| uv.map(f32::to_bits));
    assert_eq!(uvs, BTreeSet::from(want));

    let body = taken(Kind::Character, &body_444());
    for op in [
        subdivide_op(&[0], 3),
        knife_op(&[on(0), spot(1, 2, 0.5)]),
        slide_op(&[[0, 1]], 0.5),
    ] {
        let (now, _) = made(&body, op);
        bakes(&now, &body_444());
    }
    // A new point half way between two follows the bones of both.
    let (now, out) = made(&body, knife_op(&[on(0), spot(1, 2, 0.5)]));
    let skin = now.points[&out.points[1]].skin.unwrap();
    let mut by_bone = [0f32; 2];
    for k in 0..3 {
        by_bone[usize::from(skin.bones[k])] += skin.weights[k];
    }
    // The first follows bone 0 by 0.75 and bone 1 by 0.25, the second each by a half.
    assert!((by_bone[0] - 0.625).abs() < 1e-6, "{by_bone:?}");
}

#[test]
fn every_edit_of_a_box_bakes_over_its_own_file() {
    let (mesh, bytes) = shape(&Prim::Box { size: [2.0; 3] });
    for op in [
        subdivide_op(&[0, 2], 2),
        loop_op([0, 1], 2, 0.5),
        knife_op(&[on(4), on(7)]),
        slide_op(&[[7, 5], [6, 4]], 0.5),
        bevel_op(&[[7, 6]], 0.5, 1),
        bevel_op(&[[7, 6], [7, 5], [3, 7]], 0.5, 3),
    ] {
        let (now, _) = made(&mesh, op);
        closed(&now);
        bakes(&now, &bytes);
    }
}
