//! The edits that close, join and take apart ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::file::{bake, take};
use super::super::ops::Op;
use super::super::tests::{body_444, square, taken};
use super::*;

const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// A flat mesh of one face through `at`, in that order.
fn outline(at: &[[f32; 2]]) -> (EditMesh, FaceId) {
    let points: Vec<[f32; 3]> = at.iter().map(|p| [p[0], p[1], 0.0]).collect();
    let order: Vec<u32> = (0..at.len() as u32).collect();
    (sheet(&points, &[&order]), 0)
}

/// A mesh through these points, each corner's UV its point's X and Y, every normal the face's own.
fn sheet(points: &[[f32; 3]], faces: &[&[u32]]) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for at in points {
        mesh.add_point(Point {
            at: *at,
            skin: None,
            frames: Vec::new(),
        })
        .unwrap();
    }
    for (place, ids) in faces.iter().enumerate() {
        let mut corners: Vec<Corner> = (ids.iter())
            .map(|&point| Corner {
                point,
                uv: [points[point as usize][0], points[point as usize][1]],
                normal: UP,
                frame_normals: Vec::new(),
                vertex: point,
            })
            .collect();
        topo::flat(&mesh, 1.0, &mut corners);
        let place = place as u32;
        mesh.add_face(Face { corners, place }).unwrap();
    }
    mesh
}

/// `w` by `h` squares of side 1, without those in `holes`: the point at (x, y) is `y * (w + 1) + x`.
fn grid(w: u32, h: u32, holes: &[[u32; 2]]) -> EditMesh {
    let points: Vec<[f32; 3]> = (0..=h)
        .flat_map(|y| (0..=w).map(move |x| [x as f32, y as f32, 0.0]))
        .collect();
    let faces: Vec<[u32; 4]> = (0..h)
        .flat_map(|y| (0..w).map(move |x| [x, y]))
        .filter(|at| !holes.contains(at))
        .map(|[x, y]| {
            let a = y * (w + 1) + x;
            [a, a + 1, a + w + 2, a + w + 1]
        })
        .collect();
    sheet(&points, &faces.iter().map(|f| &f[..]).collect::<Vec<_>>())
}

fn points_of(mesh: &EditMesh, face: u32) -> Vec<u32> {
    mesh.faces[&face].corners.iter().map(|c| c.point).collect()
}

fn uvs_of(mesh: &EditMesh, face: u32) -> Vec<[f32; 2]> {
    mesh.faces[&face].corners.iter().map(|c| c.uv).collect()
}

fn at(mesh: &EditMesh, point: u32) -> [f32; 3] {
    mesh.points[&point].at
}

/// The edit made on a copy, after the checks every edit must pass: the same twice over and read back from JSON,
/// and all it made whole.
fn made(op: &Op, before: &EditMesh) -> (EditMesh, Outcome) {
    let (mut mesh, mut again, mut read) = (before.clone(), before.clone(), before.clone());
    let out = op.on(&mut mesh).unwrap();
    assert_eq!(op.on(&mut again).unwrap(), out);
    assert_eq!(again, mesh);
    let text = serde_json::to_string(op).unwrap();
    let back: Op = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, op);
    assert_eq!(back.on(&mut read).unwrap(), out);
    assert_eq!(read, mesh);

    mesh.check().unwrap();
    for id in &out.points {
        assert!(mesh.points.contains_key(id));
    }
    for id in &out.faces {
        assert!(mesh.faces.contains_key(id));
    }
    for (id, point) in &mesh.points {
        assert_eq!(point.frames.len(), mesh.frame_keys.len());
        assert_eq!(point.skin.is_some(), mesh.kind == Kind::Character);
        if let Some(skin) = &point.skin {
            // Every point of the made-up body weighs 1.
            let sum: f32 = skin.weights.iter().sum();
            assert!((sum - 1.0).abs() < 1e-5, "point {id} weighs {sum}");
        }
    }
    for (id, face) in &mesh.faces {
        assert!(topo::fans(&mesh, face), "face {id} folds over");
        let old = before.faces.get(id);
        if old != Some(face) {
            assert_eq!(face.place, NO_PLACE, "face {id}");
        }
        for corner in &face.corners {
            assert_eq!(corner.frame_normals.len(), mesh.frame_keys.len());
            for n in std::iter::once(&corner.normal).chain(&corner.frame_normals) {
                let long = n.iter().map(|x| x * x).sum::<f32>().sqrt();
                assert!((long - 1.0).abs() < 1e-5, "face {id}: {n:?}");
            }
            // A corner that has a place in the file is one the mesh had before, as it was.
            assert!(
                corner.vertex == NO_PLACE
                    || (before.faces.values().flat_map(|f| &f.corners)).any(|c| c == corner),
                "face {id}"
            );
        }
    }
    (mesh, out)
}

fn refused(op: &Op, before: &EditMesh, says: &[&str]) {
    let mut copy = before.clone();
    let said = op.on(&mut copy).unwrap_err().to_string();
    for part in says {
        assert!(said.contains(part), "{said:?} does not say {part:?}");
    }
    assert!(copy == *before, "a refused edit changes nothing: {said}");
}

/// The edit made on a mesh read from a file, after `prep`: baked and read back it has as many triangles.
fn carried(kind: Kind, prep: &[Op], op: &Op) -> (EditMesh, Outcome) {
    let bytes = match kind {
        Kind::Item => square(),
        Kind::Character => body_444(),
    };
    let mut mesh = taken(kind, &bytes);
    for step in prep {
        step.on(&mut mesh).unwrap();
    }
    let (mesh, out) = made(op, &mesh);
    let baked = bake(&mut mesh.clone(), &bytes).unwrap();
    assert_eq!(
        take(kind, &baked.bytes).unwrap().triangles(),
        mesh.triangles()
    );
    (mesh, out)
}

/// The body's triangle lifted into a prism that is open below: points 0, 1, 2 under 3, 4, 5, the top face 0.
fn prism() -> Op {
    Op::Extrude {
        faces: vec![0],
        by: UP,
    }
}

/// Every edge of the mesh has two faces, walking it each its own way.
fn closed(mesh: &EditMesh) -> bool {
    topo::edges(mesh)
        .values()
        .all(|s| s.len() == 2 && s[0].forward != s[1].forward)
}

fn inset_by(faces: &[u32], by: f32, depth: f32, each: bool) -> Op {
    Op::Inset {
        faces: faces.to_vec(),
        by,
        depth,
        each,
    }
}

// Inset.

#[test]
fn an_inset_face_keeps_its_id_inside_a_ring_and_its_uvs_follow_the_places() {
    let (mesh, _) = outline(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    let (now, out) = made(&inset_by(&[0], 1.0, 0.0, true), &mesh);
    assert_eq!(
        (&out.points[..], &out.faces[..]),
        (&[4, 5, 6, 7][..], &[0][..])
    );
    let places = [4, 5, 6, 7].map(|p| at(&now, p));
    assert_eq!(
        places,
        [
            [1.0, 1.0, 0.0],
            [3.0, 1.0, 0.0],
            [3.0, 3.0, 0.0],
            [1.0, 3.0, 0.0]
        ]
    );
    assert_eq!(points_of(&now, 0), [4, 5, 6, 7]);
    assert_eq!(
        uvs_of(&now, 0),
        [[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]]
    );
    assert_eq!(points_of(&now, 1), [0, 1, 5, 4]);
    assert_eq!(
        uvs_of(&now, 1),
        [[0.0, 0.0], [4.0, 0.0], [3.0, 1.0], [1.0, 1.0]]
    );
    assert_eq!(points_of(&now, 2), [1, 2, 6, 5]);
    assert_eq!(points_of(&now, 3), [2, 3, 7, 6]);
    assert_eq!(points_of(&now, 4), [3, 0, 4, 7]);
    assert_eq!(now.faces.len(), 5);
    assert!(
        now.faces
            .values()
            .flat_map(|f| &f.corners)
            .all(|c| c.normal == UP)
    );
}

#[test]
fn an_inset_with_a_depth_lifts_the_face_the_way_its_normals_point() {
    let (mut mesh, _) = outline(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]]);
    let (now, _) = made(&inset_by(&[0], 1.0, 2.0, true), &mesh);
    assert_eq!(at(&now, 4), [1.0, 1.0, 2.0]);
    // The ring slopes: its first face rises towards +Y, so it looks up and back.
    let n = now.faces[&1].corners[0].normal;
    assert!(n[1] < -0.8 && n[2] > 0.4, "{n:?}");
    // A file whose normals point against the winding: up is the other way.
    for corner in &mut mesh.faces.get_mut(&0).unwrap().corners {
        corner.normal = [0.0, 0.0, -1.0];
    }
    let (now, _) = made(&inset_by(&[0], 1.0, 2.0, true), &mesh);
    assert_eq!(at(&now, 4), [1.0, 1.0, -2.0]);
    assert!(now.faces[&1].corners[0].normal[2] < -0.4);
}

#[test]
fn an_inset_keeps_its_width_at_corners_that_bend_in_and_on_a_straight_run() {
    // An L with a point half way along its bottom.
    let l = [
        [0.0, 0.0],
        [1.0, 0.0],
        [4.0, 0.0],
        [4.0, 2.0],
        [2.0, 2.0],
        [2.0, 4.0],
        [0.0, 4.0],
    ];
    let (mesh, _) = outline(&l);
    let (now, out) = made(&inset_by(&[0], 0.5, 0.0, true), &mesh);
    let places: Vec<[f32; 3]> = out.points.iter().map(|p| at(&now, *p)).collect();
    let flat = |x: f32, y: f32| [x, y, 0.0];
    assert_eq!(
        places,
        [
            flat(0.5, 0.5),
            flat(1.0, 0.5),
            flat(3.5, 0.5),
            flat(3.5, 1.5),
            flat(1.5, 1.5),
            flat(1.5, 3.5),
            flat(0.5, 3.5)
        ]
    );
    for face in &out.faces {
        for corner in &now.faces[face].corners {
            let p = at(&now, corner.point);
            assert!((corner.uv[0] - p[0]).abs() < 1e-6 && (corner.uv[1] - p[1]).abs() < 1e-6);
        }
    }
}

#[test]
fn a_group_of_faces_is_inset_as_one_and_the_points_inside_it_stay() {
    let mesh = grid(2, 2, &[]);
    let (now, out) = made(&inset_by(&[0, 1, 2, 3], 0.25, 0.0, false), &mesh);
    // Eight border points, eight ring faces; the middle is still the one point 4.
    assert_eq!((out.points.len(), now.faces.len()), (8, 12));
    assert_eq!(at(&now, 4), [1.0, 1.0, 0.0]);
    let places: Vec<[f32; 3]> = points_of(&now, 0).iter().map(|p| at(&now, *p)).collect();
    assert_eq!(
        places,
        [
            [0.25, 0.25, 0.0],
            [1.0, 0.25, 0.0],
            [1.0, 1.0, 0.0],
            [0.25, 1.0, 0.0]
        ]
    );
    assert_eq!(
        uvs_of(&now, 0),
        [[0.25, 0.25], [1.0, 0.25], [1.0, 1.0], [0.25, 1.0]]
    );
    assert_eq!(
        points_of(&now, 0)[1],
        points_of(&now, 1)[0],
        "shared by both"
    );
    // With a depth the whole group is lifted, its middle too.
    let (now, _) = made(&inset_by(&[0, 1, 2, 3], 0.25, 0.5, false), &mesh);
    assert_eq!(at(&now, 4), [1.0, 1.0, 0.5]);
    assert_eq!(at(&now, points_of(&now, 0)[0]), [0.25, 0.25, 0.5]);
}

#[test]
fn a_group_over_a_fold_is_drawn_in_along_the_fold() {
    let mesh = sheet(
        &[
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, -1.0],
        ],
        &[&[0, 1, 2, 3], &[4, 5, 1, 0]],
    );
    let (now, _) = made(&inset_by(&[0, 1], 0.25, 0.0, false), &mesh);
    assert_eq!(at(&now, points_of(&now, 0)[0]), [0.25, 0.0, 0.0]);
    assert_eq!(at(&now, points_of(&now, 0)[1]), [0.75, 0.0, 0.0]);
    assert_eq!(at(&now, points_of(&now, 1)[0]), [0.25, 0.0, -0.75]);
}

#[test]
fn groups_apart_and_a_group_round_a_hole_each_get_their_rings() {
    let mesh = grid(3, 1, &[]);
    let (now, _) = made(&inset_by(&[0, 2], 0.25, 0.0, false), &mesh);
    assert_eq!(now.faces.len(), 3 + 8);
    assert_eq!(now.faces[&1], mesh.faces[&1], "not chosen, not touched");
    let ring = grid(3, 3, &[[1, 1]]);
    let all: Vec<u32> = ring.faces.keys().copied().collect();
    let (now, out) = made(&inset_by(&all, 0.25, 0.0, false), &ring);
    assert_eq!((out.points.len(), now.faces.len()), (16, 8 + 16));
    // The hole's corner (1, 1) goes into the surface, away from the hole.
    assert!(out.points.iter().any(|p| at(&now, *p) == [0.75, 0.75, 0.0]));
}

#[test]
fn an_inset_that_cannot_be_made_is_refused() {
    let mesh = grid(2, 1, &[]);
    refused(
        &inset_by(&[], 0.1, 0.0, true),
        &mesh,
        &["Nothing is selected"],
    );
    refused(&inset_by(&[9], 0.1, 0.0, true), &mesh, &["face 9"]);
    refused(&inset_by(&[0], 0.0, 0.0, true), &mesh, &["above 0"]);
    refused(&inset_by(&[0], -1.0, 0.0, true), &mesh, &["above 0"]);
    refused(
        &inset_by(&[0], f32::NAN, 0.0, true),
        &mesh,
        &["must be a number"],
    );
    refused(
        &inset_by(&[0], 0.1, f32::INFINITY, true),
        &mesh,
        &["must be a number"],
    );
    for by in [0.5, 0.75, 9.0] {
        refused(
            &inset_by(&[1], by, 0.0, true),
            &mesh,
            &["Face 1", "cross itself"],
        );
        refused(
            &inset_by(&[0, 1], by, 0.0, false),
            &mesh,
            &["Face 0", "cross itself"],
        );
    }
    // A notch whose tip would pass the far side, with no edge turned round.
    let (notch, _) = outline(&[
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [5.0, 1.0],
        [0.0, 10.0],
    ]);
    refused(
        &inset_by(&[0], 0.6, 0.0, true),
        &notch,
        &["Face 0", "cross itself"],
    );
    let (thin, _) = outline(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]);
    refused(
        &inset_by(&[0], 0.1, 0.0, true),
        &thin,
        &["Face 0", "no area"],
    );
    let closed = sheet(
        &[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        &[&[0, 2, 1], &[0, 1, 3], &[1, 2, 3], &[2, 0, 3]],
    );
    refused(
        &inset_by(&[0, 1, 2, 3], 0.1, 0.0, false),
        &closed,
        &["0, 1, 2 and 3", "no border"],
    );
    let fork = sheet(
        &[
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        &[&[0, 1, 2], &[1, 0, 3], &[1, 0, 4]],
    );
    refused(
        &inset_by(&[0, 1, 2], 0.1, 0.0, false),
        &fork,
        &["forks", "0 and 1"],
    );
    let against = sheet(
        &[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        &[&[0, 1, 2], &[0, 3, 2]],
    );
    refused(
        &inset_by(&[0, 1], 0.1, 0.0, false),
        &against,
        &["against each other", "0 and 2"],
    );
}

#[test]
fn an_inset_carries_frames_seams_and_weights() {
    let (now, _) = carried(Kind::Item, &[], &inset_by(&[0, 1], 0.25, 0.0, false));
    // The point both faces share at (1, 1), where they have different UVs.
    let (one, two) = (&now.faces[&0].corners[2], &now.faces[&1].corners[1]);
    assert_eq!(one.point, two.point);
    assert_eq!(at(&now, one.point), [0.75, 0.75, 0.0]);
    assert_eq!(now.points[&one.point].frames, [[0.75, 0.75, 1.0]]);
    assert_eq!((one.uv, two.uv), ([0.75, 0.75], [0.375, 0.375]));
    let (now, _) = carried(Kind::Item, &[], &inset_by(&[0, 1], 0.1, 0.5, true));
    assert_eq!(now.faces.len(), 8);
    for each in [true, false] {
        carried(Kind::Character, &[], &inset_by(&[0], 0.1, 0.2, each));
        carried(
            Kind::Character,
            &[prism()],
            &inset_by(&[0, 1, 2], 0.1, 0.0, each),
        );
    }
}

// Fill.

fn fill_of(edges: &[[u32; 2]]) -> Op {
    Op::Fill {
        edges: edges.to_vec(),
    }
}

#[test]
fn a_filled_hole_is_one_face_that_winds_with_its_neighbours() {
    let mesh = grid(3, 3, &[[1, 1]]);
    let (now, out) = made(&fill_of(&[[5, 6], [10, 6], [9, 10], [5, 9]]), &mesh);
    assert_eq!(out.faces, [8]);
    assert_eq!(points_of(&now, 8), [5, 6, 10, 9]);
    assert_eq!(
        uvs_of(&now, 8),
        [[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]]
    );
    assert!(
        now.faces[&8]
            .corners
            .iter()
            .all(|c| c.normal == UP && c.vertex == NO_PLACE)
    );
    assert_eq!(now.points, mesh.points);
    assert!((0..8).all(|id| now.faces[&id] == mesh.faces[&id]));
}

#[test]
fn two_holes_are_filled_at_once_and_one_that_bends_in_is_cut() {
    let mesh = grid(5, 3, &[[1, 1], [3, 1]]);
    let ring = |a: u32| [[a, a + 1], [a + 1, a + 7], [a + 7, a + 6], [a + 6, a]];
    let (now, out) = made(&fill_of(&[ring(7), ring(9)].concat()), &mesh);
    assert_eq!(out.faces, [13, 14]);
    assert_eq!(points_of(&now, 14), [9, 10, 16, 15]);
    // A hole of the shape of a U: no corner of it fans.
    let mesh = grid(5, 4, &[[1, 1], [2, 1], [3, 1], [1, 2], [3, 2]]);
    let holes: Vec<[u32; 2]> = (topo::edges(&mesh).into_iter())
        .filter(|(e, s)| {
            let inside = |p: u32| (1..5).contains(&(p % 6)) && (1..4).contains(&(p / 6));
            s.len() == 1 && inside(e.0) && inside(e.1)
        })
        .map(|(e, _)| [e.0, e.1])
        .collect();
    let (now, out) = made(&fill_of(&holes), &mesh);
    assert!(out.faces.len() > 1);
    assert!(
        out.notes[0].contains("triangles so that the file can hold it"),
        "{:?}",
        out.notes
    );
    let area: f64 = (out.faces.iter())
        .map(|id| area_normal(&positions(&now, &now.faces[id], None))[2] / 2.0)
        .sum();
    assert_eq!(area, 5.0);
}

#[test]
fn a_fill_that_cannot_be_made_is_refused() {
    let mesh = grid(3, 3, &[[1, 1]]);
    refused(&fill_of(&[]), &mesh, &["Nothing is selected"]);
    refused(&fill_of(&[[0, 99]]), &mesh, &["point 99"]);
    refused(
        &fill_of(&[[0, 10]]),
        &mesh,
        &["Points 0 and 10 share no edge"],
    );
    refused(
        &fill_of(&[[1, 5]]),
        &mesh,
        &["1 and 5", "not open", "0 and 1"],
    );
    refused(
        &fill_of(&[[5, 6], [6, 10], [10, 9]]),
        &mesh,
        &["do not close", "5", "9"],
    );
    // Two holes that touch at a point.
    let touching = grid(4, 4, &[[1, 1], [2, 2]]);
    let ring = |a: u32| [[a, a + 1], [a + 1, a + 6], [a + 6, a + 5], [a + 5, a]];
    refused(
        &fill_of(&[ring(6), ring(12)].concat()),
        &touching,
        &["meet at point 12"],
    );
    let mut against = mesh.clone();
    Op::Flip { faces: vec![1] }.on(&mut against).unwrap();
    refused(
        &fill_of(&[[5, 6], [6, 10], [10, 9], [9, 5]]),
        &against,
        &["against each other", "at point 5"],
    );
    // A ring with no area.
    let slit = sheet(
        &[
            [0.0; 3],
            [2.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
        ],
        &[&[1, 0, 3], &[0, 2, 4], &[2, 1, 4]],
    );
    refused(
        &fill_of(&[[0, 1], [0, 2], [1, 2]]),
        &slit,
        &["no area", "0", "1", "2"],
    );
}

#[test]
fn a_fill_carries_frames_seams_and_weights() {
    let (now, _) = carried(Kind::Item, &[], &fill_of(&[[0, 1], [1, 2], [2, 3], [3, 0]]));
    // The back of the square. At (1, 1) it takes the UV of the face along the edge that leaves the point: to (1, 0).
    assert_eq!(points_of(&now, 2), [0, 3, 2, 1]);
    assert_eq!(now.faces[&2].corners[2].uv, [1.0, 1.0]);
    assert_eq!(now.faces[&2].corners[0].frame_normals, [[0.0, 0.0, -1.0]]);
    assert!(closed(&now));
    let (now, _) = carried(
        Kind::Character,
        &[prism()],
        &fill_of(&[[0, 1], [1, 2], [2, 0]]),
    );
    assert!(closed(&now));
}

// A face through points.

fn face_of(points: &[u32]) -> Op {
    Op::Face {
        points: points.to_vec(),
    }
}

#[test]
fn a_face_through_points_turns_to_fit_the_faces_beside_it() {
    let mesh = grid(3, 3, &[[1, 1]]);
    for order in [[5, 6, 10, 9], [5, 9, 10, 6]] {
        let (now, out) = made(&face_of(&order), &mesh);
        assert_eq!(out.faces, [8]);
        assert_eq!(points_of(&now, 8), [5, 6, 10, 9]);
        assert_eq!(
            uvs_of(&now, 8),
            [[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]]
        );
        assert!(now.faces[&8].corners.iter().all(|c| c.normal == UP));
    }
    // Between parts that share no edge with it, the order given is kept.
    let mut apart = grid(1, 1, &[]);
    for x in [5.0, 6.0] {
        apart
            .add_point(Point {
                at: [x, 0.5, 0.0],
                skin: None,
                frames: Vec::new(),
            })
            .unwrap();
    }
    let (now, _) = made(&face_of(&[3, 5, 4]), &apart);
    assert_eq!(points_of(&now, 1), [3, 5, 4]);
    assert_eq!(uvs_of(&now, 1), [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]]);
}

#[test]
fn a_face_that_cannot_be_made_is_refused() {
    let mesh = grid(3, 3, &[[1, 1]]);
    refused(&face_of(&[]), &mesh, &["Nothing is selected"]);
    refused(
        &face_of(&[5, 6]),
        &mesh,
        &["three points or more", "5 and 6"],
    );
    refused(&face_of(&[5, 6, 5]), &mesh, &["Point 5 is named twice"]);
    refused(&face_of(&[5, 6, 77]), &mesh, &["point 77"]);
    refused(&face_of(&[0, 2, 1]), &mesh, &["no area", "0"]);
    // Along the hole's edge it would wind one way, along the outer border the other.
    refused(&face_of(&[0, 1, 5]), &mesh, &["disagree", "0, 1 and 5"]);
    let far = [[9.0, 0.0, 0.0], [9.0, 1.0, 0.0], [8.0, 1.0, 0.0]];
    let four = [[0.0; 3], [3.0, 0.0, 0.0], [3.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
    let loose = sheet(&[&far[..], &four[..]].concat(), &[&[0, 1, 2]]);
    refused(
        &face_of(&[3, 5, 4, 6]),
        &loose,
        &["3, 5, 4 and 6", "cross itself"],
    );
}

#[test]
fn a_face_through_points_carries_frames_and_weights() {
    let (now, _) = carried(Kind::Item, &[], &face_of(&[0, 1, 3]));
    assert_eq!(points_of(&now, 2), [0, 3, 1]);
    assert_eq!(now.faces[&2].corners[0].frame_normals, [[0.0, 0.0, -1.0]]);
    let (now, _) = carried(Kind::Character, &[prism()], &face_of(&[0, 1, 2]));
    assert!(closed(&now));
}

// Bridge.

fn bridge_of(edges: &[[u32; 2]], twist: i32) -> Op {
    Op::Bridge {
        edges: edges.to_vec(),
        twist,
    }
}

/// Two squares apart in one plane: 0 to 3 at X 0 to 1 and 4 to 7 at X 2 to 3.
fn two_squares() -> EditMesh {
    let square = |x: f32| {
        [
            [x, 0.0, 0.0],
            [x + 1.0, 0.0, 0.0],
            [x + 1.0, 1.0, 0.0],
            [x, 1.0, 0.0],
        ]
    };
    sheet(
        &[square(0.0), square(2.0)].concat(),
        &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
    )
}

/// The bottom of a box, facing down, and its top, facing up.
fn lids() -> EditMesh {
    let square = |z: f32| [[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]];
    sheet(
        &[square(0.0), square(1.0)].concat(),
        &[&[0, 3, 2, 1], &[4, 5, 6, 7]],
    )
}

const RIMS: [[u32; 2]; 8] = [
    [0, 1],
    [1, 2],
    [2, 3],
    [3, 0],
    [4, 5],
    [5, 6],
    [6, 7],
    [7, 4],
];

#[test]
fn two_open_edges_are_bridged_by_a_face_that_winds_with_both_sides() {
    let mesh = two_squares();
    let (now, out) = made(&bridge_of(&[[1, 2], [4, 7]], 0), &mesh);
    assert_eq!(out.faces, [2]);
    assert_eq!(points_of(&now, 2), [2, 1, 4, 7]);
    assert_eq!(
        uvs_of(&now, 2),
        [[1.0, 1.0], [1.0, 0.0], [2.0, 0.0], [2.0, 1.0]]
    );
    assert!(now.faces[&2].corners.iter().all(|c| c.normal == UP));
    assert_eq!(now.points, mesh.points);
}

#[test]
fn two_rings_are_bridged_from_the_points_nearest_each_other() {
    let mesh = lids();
    let (now, out) = made(&bridge_of(&RIMS, 0), &mesh);
    assert_eq!(out.faces, [2, 3, 4, 5]);
    assert_eq!(points_of(&now, 2), [3, 0, 4, 7]);
    assert_eq!(points_of(&now, 3), [2, 3, 7, 6]);
    assert_eq!(points_of(&now, 4), [1, 2, 6, 5]);
    assert_eq!(points_of(&now, 5), [0, 1, 5, 4]);
    assert!(closed(&now));
    assert_eq!(now.faces[&2].corners[0].normal, [-1.0, 0.0, 0.0]);
    // Turned by one place along the second ring, and by a whole turn: as without.
    let (turned, _) = made(&bridge_of(&RIMS, 1), &mesh);
    assert!(closed(&turned));
    let sides = topo::edges(&turned);
    assert!(
        [(0, 5), (1, 6), (2, 7), (3, 4)]
            .iter()
            .all(|e| sides.contains_key(e))
    );
    assert_eq!(made(&bridge_of(&RIMS, 4), &mesh).0, now);
    assert_eq!(made(&bridge_of(&RIMS, -4), &mesh).0, now);
    assert_eq!(made(&bridge_of(&RIMS, -3), &mesh).0, turned);
}

#[test]
fn a_bridge_that_cannot_be_made_is_refused() {
    let mesh = two_squares();
    refused(&bridge_of(&[], 0), &mesh, &["Nothing is selected"]);
    refused(
        &bridge_of(&[[1, 4]], 0),
        &mesh,
        &["Points 1 and 4 share no edge"],
    );
    refused(
        &bridge_of(&[[1, 2]], 0),
        &mesh,
        &["two runs", "not 1", "1 and 2"],
    );
    refused(
        &bridge_of(&[[0, 1], [2, 3], [4, 5]], 0),
        &mesh,
        &["not 3", "4 and 5"],
    );
    refused(
        &bridge_of(&[[1, 2], [4, 7]], 1),
        &mesh,
        &["twisted", "1 and 2"],
    );
    refused(
        &bridge_of(&[[1, 2], [4, 7], [7, 6]], 0),
        &mesh,
        &["same number of edges", "1 through", "2 through"],
    );
    refused(
        &bridge_of(&[[0, 1], [1, 2], [2, 3], [3, 0], [4, 5]], 0),
        &mesh,
        &["One run closes", "4 and 5"],
    );
    refused(
        &bridge_of(&[[1, 4], [0, 3]], 0),
        &grid(2, 1, &[]),
        &["1 and 4", "not open", "0 and 1"],
    );
}

#[test]
fn a_bridge_carries_frames_seams_and_weights() {
    let (now, _) = carried(Kind::Item, &[], &bridge_of(&[[0, 1], [2, 3]], 0));
    assert_eq!(points_of(&now, 2), [1, 0, 3, 2]);
    assert_eq!(
        now.faces[&2].corners[3].uv,
        [0.5, 0.5],
        "of the face along 2 to 3"
    );
    // The prism without its top: the tube gets a wall on the inside.
    let rims = [[0, 1], [1, 2], [2, 0], [3, 4], [4, 5], [5, 3]];
    let prep = [prism(), Op::Delete { faces: vec![0] }];
    let (now, _) = carried(Kind::Character, &prep, &bridge_of(&rims, 0));
    assert_eq!(now.faces.len(), 6);
}

// Dissolve.

fn without_points(points: &[u32]) -> Op {
    Op::DissolvePoints {
        points: points.to_vec(),
    }
}

fn without_edges(edges: &[[u32; 2]]) -> Op {
    Op::DissolveEdges {
        edges: edges.to_vec(),
    }
}

fn as_one(faces: &[u32]) -> Op {
    Op::DissolveFaces {
        faces: faces.to_vec(),
    }
}

#[test]
fn a_dissolved_point_leaves_one_face_with_the_outline_of_those_around_it() {
    let mesh = grid(2, 2, &[]);
    let (now, out) = made(&without_points(&[4]), &mesh);
    assert_eq!(out.faces, [0]);
    // Begun at 1: from the corner 0 the first triangle would have no area.
    assert_eq!(points_of(&now, 0), [1, 2, 5, 8, 7, 6, 3, 0]);
    assert_eq!(uvs_of(&now, 0)[2], [2.0, 1.0]);
    assert_eq!((now.points.len(), now.faces.len()), (8, 1));
    // On the border: the two faces at it become one, without it.
    let (now, out) = made(&without_points(&[1]), &mesh);
    assert_eq!(out.faces, [0]);
    assert_eq!(points_of(&now, 0), [0, 2, 5, 4, 3]);
    assert_eq!(now.faces.len(), 3);
    assert_eq!(now.faces[&2], mesh.faces[&2]);
    // The corner of one face.
    let (now, _) = made(&without_points(&[0]), &mesh);
    assert_eq!(points_of(&now, 0), [1, 4, 3]);
}

#[test]
fn a_point_on_a_run_of_two_edges_is_taken_out_of_both_faces() {
    let mesh = sheet(
        &[
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
        ],
        &[&[0, 1, 2, 3, 4], &[4, 3, 2, 5, 6]],
    );
    let (now, out) = made(&without_points(&[3]), &mesh);
    assert_eq!(out.faces, [0, 1]);
    assert_eq!(points_of(&now, 0), [0, 1, 2, 4]);
    assert_eq!(points_of(&now, 1), [4, 2, 5, 6]);
    // A triangle whose corner goes is no face any more.
    let mesh = sheet(
        &[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        &[&[0, 1, 2], &[0, 2, 3]],
    );
    let (now, out) = made(&without_points(&[1]), &mesh);
    assert_eq!((now.faces.len(), now.points.len()), (1, 3));
    assert!(out.faces.is_empty());
}

#[test]
fn points_beside_each_other_dissolve_in_one_call() {
    let mesh = grid(3, 2, &[]);
    let (now, _) = made(&without_points(&[6, 5]), &mesh);
    assert_eq!(now.faces.len(), 1);
    assert_eq!(points_of(&now, 0).len(), 10);
    assert_eq!(
        made(&without_points(&[5, 6]), &mesh).0,
        now,
        "in whatever order"
    );
}

#[test]
fn a_point_that_cannot_be_dissolved_is_refused() {
    let mesh = grid(2, 2, &[]);
    refused(&without_points(&[]), &mesh, &["Nothing is selected"]);
    refused(&without_points(&[40]), &mesh, &["point 40"]);
    let every: Vec<u32> = mesh.points.keys().copied().collect();
    refused(&without_points(&every), &mesh, &["at least one face"]);
    let fork = sheet(
        &[
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        &[&[0, 1, 2], &[1, 0, 3], &[1, 0, 4]],
    );
    refused(
        &without_points(&[1]),
        &fork,
        &["forks", "0 and 1", "0, 1 and 2"],
    );
    // Two faces that meet at a point and at no edge.
    refused(
        &without_points(&[4]),
        &grid(2, 2, &[[1, 0], [0, 1]]),
        &["0 and 1", "point 4"],
    );
    let mut against = mesh.clone();
    Op::Flip { faces: vec![1] }.on(&mut against).unwrap();
    refused(
        &without_points(&[4]),
        &against,
        &["against each other", "1 and 4"],
    );
    let mut loose = mesh.clone();
    let point = loose.points[&0].clone();
    loose.add_point(point).unwrap();
    refused(&without_points(&[9]), &loose, &["Point 9 is on no face"]);
}

#[test]
fn a_dissolved_edge_joins_the_faces_beside_it_and_a_chain_joins_in_one_call() {
    let mesh = grid(3, 1, &[]);
    let (now, out) = made(&without_edges(&[[1, 5]]), &mesh);
    assert_eq!(out.faces, [0]);
    // The points the edge ended at stay in the outline, 5 between 6 and 4.
    let mut points = points_of(&now, 0);
    let start = points.iter().position(|p| *p == 0).unwrap();
    points.rotate_left(start);
    assert_eq!(points, [0, 1, 2, 6, 5, 4]);
    assert_eq!(now.faces[&2], mesh.faces[&2]);
    let (now, out) = made(&without_edges(&[[6, 2], [5, 1], [1, 5]]), &mesh);
    assert_eq!((out.faces[0], now.points.len()), (0, 8));
    let area: f64 = (now.faces.values())
        .map(|f| area_normal(&positions(&now, f, None))[2] / 2.0)
        .sum();
    assert_eq!(area, 3.0);
    // Two edges between the same two faces go together, and the point between them with them.
    let mesh = sheet(
        &[
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
        ],
        &[&[0, 1, 2, 3, 4], &[4, 3, 2, 5, 6]],
    );
    let (now, _) = made(&without_edges(&[[2, 3], [3, 4]]), &mesh);
    assert!(!now.points.contains_key(&3));
    refused(
        &without_edges(&[[2, 3]]),
        &mesh,
        &["0 and 1", "touch themselves at point"],
    );
}

#[test]
fn an_edge_that_cannot_be_dissolved_is_refused() {
    let mesh = grid(2, 1, &[]);
    refused(&without_edges(&[]), &mesh, &["Nothing is selected"]);
    refused(&without_edges(&[[0, 1]]), &mesh, &["0 and 1", "open"]);
    refused(&without_edges(&[[0, 2]]), &mesh, &["0 and 2 share no edge"]);
    refused(&without_edges(&[[0, 50]]), &mesh, &["point 50"]);
    let fork = sheet(
        &[
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        &[&[0, 1, 2], &[1, 0, 3], &[1, 0, 4]],
    );
    refused(
        &without_edges(&[[0, 1]]),
        &fork,
        &["forks", "0 and 1", "0, 1 and 2"],
    );
    // All the way round a hole.
    let ring = grid(3, 3, &[[1, 1]]);
    let across: Vec<[u32; 2]> = (topo::edges(&ring).into_iter())
        .filter(|(_, s)| s.len() == 2)
        .map(|(e, _)| [e.0, e.1])
        .collect();
    refused(&without_edges(&across), &ring, &["round a hole", "6 and 7"]);
}

#[test]
fn dissolved_faces_become_one_and_the_points_inside_them_go() {
    let mesh = grid(2, 2, &[]);
    let (now, out) = made(&as_one(&[3, 1, 0, 2]), &mesh);
    assert_eq!(out.faces, [0]);
    assert_eq!(points_of(&now, 0), [1, 2, 5, 8, 7, 6, 3, 0]);
    assert!(!now.points.contains_key(&4));
    // Two groups at once, and one face alone, which stays as it was.
    let mesh = grid(6, 1, &[[2, 0]]);
    let (now, out) = made(&as_one(&[0, 1, 2, 3]), &mesh);
    assert_eq!(out.faces, [0, 2]);
    assert_eq!(now.faces.len(), 3);
    assert_eq!(now.faces[&4], mesh.faces[&4]);
    // Sides of several edges each: no corner fans the outline, so it is cut, and covers what it did.
    let mesh = grid(4, 4, &[]);
    let every: Vec<u32> = mesh.faces.keys().copied().collect();
    let (now, out) = made(&as_one(&every), &mesh);
    assert_eq!((out.faces.len(), now.points.len()), (14, 16));
    assert_eq!(
        out.notes,
        ["Face 0 was cut into 14 triangles so that the file can hold it"]
    );
    let area: f64 = (now.faces.values())
        .map(|f| area_normal(&positions(&now, f, None))[2] / 2.0)
        .sum();
    assert_eq!(area, 16.0);
}

#[test]
fn faces_that_cannot_be_made_one_are_refused() {
    let ring = grid(3, 3, &[[1, 1]]);
    let every: Vec<u32> = ring.faces.keys().copied().collect();
    refused(&as_one(&[]), &ring, &["Nothing is selected"]);
    refused(&as_one(&[88]), &ring, &["face 88"]);
    refused(&as_one(&[0, 7]), &ring, &["0 and 7", "share an edge"]);
    refused(
        &as_one(&every),
        &ring,
        &["0, 1, 2, 3, 4, 5, 6 and 7", "round a hole"],
    );
    let closed = sheet(
        &[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        &[&[0, 2, 1], &[0, 1, 3], &[1, 2, 3], &[2, 0, 3]],
    );
    refused(
        &as_one(&[0, 1, 2, 3]),
        &closed,
        &["0, 1, 2 and 3", "no outline"],
    );
    let fork = sheet(
        &[
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        &[&[0, 1, 2], &[1, 0, 3], &[1, 0, 4]],
    );
    refused(&as_one(&[0, 1]), &fork, &["forks", "0 and 1"]);
}

#[test]
fn a_dissolve_carries_frames_and_weights_and_says_where_a_seam_was() {
    for op in [without_edges(&[[0, 2]]), as_one(&[0, 1])] {
        let (now, out) = carried(Kind::Item, &[], &op);
        assert_eq!(points_of(&now, 0), [0, 1, 2, 3]);
        assert_eq!(now.faces[&0].corners[2].uv, [1.0, 1.0], "met first");
        assert_eq!(out.notes.len(), 1);
        assert!(
            out.notes[0].contains("different UVs at point 2"),
            "{:?}",
            out.notes
        );
    }
    let (now, _) = carried(Kind::Item, &[], &without_points(&[0]));
    assert_eq!(points_of(&now, 0), [1, 2, 3]);
    // The prism's top with a ring in it: the inner face and one of the ring made one, then a corner of the inner.
    let inset = inset_by(&[0], 0.1, 0.0, true);
    let prep = [prism(), inset];
    let (now, _) = carried(Kind::Character, &prep, &as_one(&[0, 4]));
    assert_eq!(now.faces.len(), 6);
    carried(Kind::Character, &prep, &without_edges(&[[3, 4]]));
    let corner = {
        let mut mesh = taken(Kind::Character, &body_444());
        prep.iter().for_each(|op| drop(op.on(&mut mesh).unwrap()));
        points_of(&mesh, 0)[0]
    };
    carried(Kind::Character, &prep, &without_points(&[corner]));
}

#[test]
fn whatever_is_chosen_an_edit_gives_a_whole_mesh_or_changes_nothing() {
    let mut body = taken(Kind::Character, &body_444());
    prism().on(&mut body).unwrap();
    inset_by(&[0], 0.1, 0.1, true).on(&mut body).unwrap();
    let mut item = taken(Kind::Item, &square());
    prism_of_square().on(&mut item).unwrap();
    let (mut whole, mut refusals) = (0, 0);
    let mut tried = |op: &Op, mesh: &EditMesh| {
        let mut copy = mesh.clone();
        if op.on(&mut copy).is_ok() {
            made(op, mesh);
            whole += 1;
        } else {
            assert!(copy == *mesh, "{op:?}");
            refusals += 1;
        }
    };
    let meshes = [body, item, lids(), two_squares(), grid(3, 3, &[[1, 1]])];
    for mesh in &meshes {
        let points: Vec<u32> = mesh.points.keys().copied().collect();
        let faces: Vec<u32> = mesh.faces.keys().copied().collect();
        let edges: Vec<[u32; 2]> = topo::edges(mesh).keys().map(|e| [e.0, e.1]).collect();
        for (i, a) in points.iter().enumerate() {
            for b in &points[i..] {
                tried(&without_points(&[*a, *b]), mesh);
                tried(
                    &face_of(&[*b, *a, points[0], points[points.len() - 1]]),
                    mesh,
                );
            }
        }
        for (i, a) in edges.iter().enumerate() {
            for b in &edges[i..] {
                tried(&without_edges(&[*a, *b]), mesh);
                tried(&bridge_of(&[*a, *b], 0), mesh);
            }
        }
        for (i, a) in faces.iter().enumerate() {
            for b in &faces[i..] {
                let two = [*a, *b];
                tried(&as_one(&two), mesh);
                tried(&split_of(&two), mesh);
                for (by, depth, each) in [(0.05, 0.0, false), (0.2, -0.3, false), (0.05, 0.3, true)]
                {
                    tried(&inset_by(&two, by, depth, each), mesh);
                }
                for axis in 0..3 {
                    tried(&mirror_of(&two, axis, 0.0, true, 0.01), mesh);
                    tried(&mirror_of(&two, axis, 0.5, false, 0.0), mesh);
                }
            }
        }
    }
    assert!(
        whole > 500 && refusals > 500,
        "{whole} made, {refusals} refused"
    );
}

// Split.

fn split_of(faces: &[u32]) -> Op {
    Op::Split {
        faces: faces.to_vec(),
    }
}

#[test]
fn split_faces_have_their_own_points_where_they_met_the_others() {
    let mesh = grid(3, 1, &[]);
    let (now, out) = made(&split_of(&[0, 1]), &mesh);
    // Only the points at X 2 were shared with the third; the two still share theirs.
    assert_eq!(
        (&out.points[..], &out.faces[..]),
        (&[8, 9][..], &[0, 1][..])
    );
    assert_eq!(points_of(&now, 1), [1, 8, 9, 5]);
    assert_eq!((at(&now, 8), at(&now, 9)), (at(&mesh, 2), at(&mesh, 6)));
    assert_eq!(uvs_of(&now, 1), uvs_of(&mesh, 1));
    assert_eq!(now.faces[&0], mesh.faces[&0], "it shared none");
    assert_eq!(now.faces[&2], mesh.faces[&2]);
    assert_eq!(now.faces[&1].corners[0].vertex, 1);
    assert_eq!(now.faces[&1].corners[1].vertex, NO_PLACE);
    // A face that meets the others only at a point.
    let (now, out) = made(&split_of(&[0]), &grid(2, 2, &[[1, 0], [0, 1]]));
    assert_eq!(out.points, [9]);
    assert_eq!(points_of(&now, 0), [0, 1, 9, 3]);
    // Both sides of a hole's ring.
    let (now, out) = made(&split_of(&[0]), &grid(3, 3, &[[1, 1]]));
    assert_eq!(out.points.len(), 3);
    assert_eq!(now.points.len(), 19);
}

#[test]
fn a_split_of_faces_that_share_nothing_is_refused() {
    let mesh = two_squares();
    refused(&split_of(&[]), &mesh, &["Nothing is selected"]);
    refused(&split_of(&[5]), &mesh, &["face 5"]);
    refused(&split_of(&[1]), &mesh, &["Faces 1 ", "share no point"]);
    refused(
        &split_of(&[0, 1]),
        &grid(2, 1, &[]),
        &["0 and 1", "share no point"],
    );
}

#[test]
fn a_split_carries_frames_seams_and_weights() {
    let (now, out) = carried(Kind::Item, &[], &split_of(&[1]));
    assert_eq!(out.points, [4, 5]);
    assert_eq!(now.points[&5], now.points[&2]);
    assert_eq!(now.faces[&1].corners[1].uv, [0.5, 0.5]);
    let (now, _) = carried(Kind::Character, &[prism()], &split_of(&[0]));
    assert_eq!(now.points.len(), 9);
}

// Mirror.

fn mirror_of(faces: &[u32], axis: u8, at: f32, copy: bool, weld: f32) -> Op {
    Op::Mirror {
        faces: faces.to_vec(),
        axis,
        at,
        copy,
        weld,
    }
}

#[test]
fn mirrored_faces_lie_across_the_plane_and_still_face_outward() {
    let mesh = two_squares();
    let (now, out) = made(&mirror_of(&[0], 0, 1.5, false, 0.0), &mesh);
    assert_eq!(
        (&out.points[..], &out.faces[..]),
        (&[0, 1, 2, 3][..], &[0][..])
    );
    let places = [0, 1, 2, 3].map(|p| at(&now, p));
    assert_eq!(
        places,
        [
            [3.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 1.0, 0.0],
            [3.0, 1.0, 0.0]
        ]
    );
    assert_eq!(points_of(&now, 0), [0, 3, 2, 1]);
    assert_eq!(
        uvs_of(&now, 0),
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
    );
    let n = area_normal(&positions(&now, &now.faces[&0], None));
    assert!(n[2] > 0.0);
    assert!(now.faces[&0].corners.iter().all(|c| c.normal == UP));
    assert_eq!(now.faces[&1], mesh.faces[&1]);
    // Across Z the normals turn over with the face.
    let (now, _) = made(&mirror_of(&[0], 2, 1.0, false, 0.0), &mesh);
    assert_eq!(at(&now, 0), [0.0, 0.0, 2.0]);
    assert!(
        now.faces[&0]
            .corners
            .iter()
            .all(|c| c.normal == [0.0, 0.0, -1.0])
    );
}

#[test]
fn a_mirrored_copy_shares_the_points_on_the_plane() {
    let mut mesh = grid(1, 1, &[]);
    mesh.points.get_mut(&1).unwrap().at[0] = 0.875;
    let (now, out) = made(&mirror_of(&[0], 0, 1.0, true, 0.125), &mesh);
    // 1 is drawn onto the plane, 3 is on it; 0 and 2 get an image.
    assert_eq!(at(&now, 1), [1.0, 0.0, 0.0]);
    assert_eq!((&out.points[..], &out.faces[..]), (&[4, 5][..], &[1][..]));
    assert_eq!(
        (at(&now, 4), at(&now, 5)),
        ([2.0, 0.0, 0.0], [2.0, 1.0, 0.0])
    );
    assert_eq!(points_of(&mesh, 0), [0, 1, 3, 2]);
    assert_eq!(points_of(&now, 1), [4, 5, 3, 1]);
    assert_eq!(
        uvs_of(&now, 1),
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]
    );
    assert_eq!(now.faces[&0], mesh.faces[&0]);
    let sides = &topo::edges(&now)[&(1, 3)];
    assert!(sides.len() == 2 && sides[0].forward != sides[1].forward);
    // Nearer than nothing is only on it: here the two halves share point 3 alone.
    let (now, out) = made(&mirror_of(&[0], 0, 1.0, true, 0.0), &mesh);
    assert_eq!((out.points.len(), at(&now, 1)), (3, [0.875, 0.0, 0.0]));
    // A face that lies on the plane is not copied.
    let wall = sheet(
        &[
            [0.0; 3],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        &[&[0, 1, 2, 3], &[0, 3, 5, 4]],
    );
    let (now, _) = made(&mirror_of(&[0, 1], 0, 0.0, true, 0.0), &wall);
    assert_eq!(now.faces.len(), 3);
}

#[test]
fn a_mirror_that_cannot_be_made_is_refused() {
    let mesh = grid(2, 1, &[]);
    refused(
        &mirror_of(&[], 0, 0.0, false, 0.0),
        &mesh,
        &["Nothing is selected"],
    );
    refused(&mirror_of(&[7], 0, 0.0, false, 0.0), &mesh, &["face 7"]);
    refused(&mirror_of(&[0], 3, 0.0, false, 0.0), &mesh, &["no axis 3"]);
    refused(
        &mirror_of(&[0], 0, f32::NAN, false, 0.0),
        &mesh,
        &["must be a number"],
    );
    refused(
        &mirror_of(&[0], 0, 0.0, true, f32::INFINITY),
        &mesh,
        &["must be a number"],
    );
    refused(&mirror_of(&[0], 0, 0.0, true, -0.5), &mesh, &["0 or more"]);
    refused(
        &mirror_of(&[0, 1], 0, f32::MAX, false, 0.0),
        &mesh,
        &["too large"],
    );
    refused(
        &mirror_of(&[0], 0, 0.0, false, 0.0),
        &mesh,
        &["Point 1", "face 1", "split the faces off"],
    );
    refused(
        &mirror_of(&[0, 1], 2, 0.0, true, 0.0),
        &mesh,
        &["0 and 1", "nothing to copy"],
    );
    // Points drawn so far that a face is left without area.
    refused(
        &mirror_of(&[0, 1], 0, 0.0, true, 1.0),
        &mesh,
        &["no area", "0, 1, 4 and 3"],
    );
}

#[test]
fn a_mirror_carries_frames_seams_and_weights() {
    let (now, out) = carried(Kind::Item, &[], &mirror_of(&[0, 1], 0, 1.0, true, 0.0));
    assert_eq!((now.points.len(), now.faces.len()), (6, 4));
    assert_eq!(now.points[&out.points[0]].frames, [[2.0, 0.0, 1.0]]);
    let seam: Vec<[f32; 2]> = (out.faces.iter())
        .flat_map(|id| &now.faces[id].corners)
        .filter(|c| c.point == 2)
        .map(|c| c.uv)
        .collect();
    assert_eq!(seam, [[1.0, 1.0], [0.5, 0.5]]);
    // On the plane in the mesh, 1 off it in the frame: one point cannot be both, and the edit says so.
    let whole = [prism_of_square()];
    let (now, out) = carried(
        Kind::Item,
        &whole,
        &mirror_of(&[0, 1, 2, 3, 4, 5], 2, 0.0, true, 0.0),
    );
    assert!(out.notes[0].contains("vertex frame"), "{:?}", out.notes);
    assert!(closed(&now));
    for copy in [true, false] {
        let (_, out) = carried(
            Kind::Character,
            &[prism()],
            &mirror_of(&[0, 1, 2, 3], 2, 0.0, copy, 0.0),
        );
        assert_eq!(
            out.notes,
            ["The mirrored points follow the same bones as the ones they came from"]
        );
    }
    let (now, _) = carried(Kind::Character, &[], &mirror_of(&[0], 0, -1.0, false, 0.0));
    assert_eq!(at(&now, 0), [-2.0, 0.0, 0.0]);
}

/// Both triangles of the square lifted: four sides under them.
fn prism_of_square() -> Op {
    Op::Extrude {
        faces: vec![0, 1],
        by: UP,
    }
}
