#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::tests::{body_444, point_at, square, taken};

fn item() -> EditMesh {
    taken(Kind::Item, &square())
}

fn points_of(mesh: &EditMesh, face: u32) -> Vec<u32> {
    mesh.faces[&face].corners.iter().map(|c| c.point).collect()
}

fn refused(op: Op, mesh: &mut EditMesh) -> String {
    op.on(mesh).unwrap_err().to_string()
}

const STILL: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

#[test]
fn a_move_changes_the_axes_it_names_and_a_turn_turns_the_normals_too() {
    let mut mesh = item();
    let corner = point_at(&mesh, [1.0, 1.0, 0.0]);
    let before = mesh.clone();
    let mut m = STILL;
    m[0][3] = 0.5;
    Op::Transform {
        points: vec![corner],
        m,
        how: How::Move,
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(mesh.points[&corner].at, [1.5, 1.0, 0.0]);
    assert_eq!(mesh.points[&corner].frames, [[1.5, 1.0, 1.0]]);
    assert_eq!(
        mesh.faces, before.faces,
        "a move turns no normal and moves no UV"
    );
    let others = |m: &EditMesh| {
        m.points
            .iter()
            .filter(|(id, _)| **id != corner)
            .map(|(_, p)| p.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(others(&mesh), others(&before));

    // A quarter turn about X: Y goes to Z, and the normals at the turned points with it.
    let turn = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
    ];
    let all: Vec<u32> = mesh.points.keys().copied().collect();
    Op::Transform {
        points: all,
        m: turn,
        how: How::Turn,
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(mesh.points[&corner].at, [1.5, 0.0, 1.0]);
    assert!(
        mesh.faces
            .values()
            .flat_map(|f| &f.corners)
            .all(|c| c.normal == [0.0, -1.0, 0.0])
    );
    assert!(
        mesh.faces
            .values()
            .flat_map(|f| &f.corners)
            .all(|c| c.frame_normals == [[0.0, -1.0, 0.0]])
    );
}

#[test]
fn a_mirror_a_number_that_is_none_and_an_id_that_is_gone_are_refused() {
    let mut mesh = item();
    let mut mirror = STILL;
    mirror[0][0] = -1.0;
    let said = refused(
        Op::Transform {
            points: vec![0],
            m: mirror,
            how: How::Scale,
        },
        &mut mesh,
    );
    assert!(said.contains("mirror"), "{said}");
    let mut bad = STILL;
    bad[1][3] = f64::NAN;
    assert!(
        refused(
            Op::Transform {
                points: vec![0],
                m: bad,
                how: How::Move
            },
            &mut mesh
        )
        .contains("must be a number")
    );
    assert!(
        refused(
            Op::Transform {
                points: vec![99],
                m: STILL,
                how: How::Move
            },
            &mut mesh
        )
        .contains("Select again")
    );
    assert!(refused(Op::Flip { faces: vec![7] }, &mut mesh).contains("Select again"));
    assert!(refused(Op::Delete { faces: vec![] }, &mut mesh).contains("Nothing is selected"));
    assert!(
        refused(
            Op::Uv {
                corners: vec![[0, 3]],
                m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            },
            &mut mesh
        )
        .contains("Corner 3 of face 0")
    );
    // A flattening has no inverse: the positions go flat and the normals stay.
    let mut flat = STILL;
    flat[2][2] = 0.0;
    Op::Transform {
        points: vec![0],
        m: flat,
        how: How::Scale,
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(mesh.faces[&0].corners[0].normal, [0.0, 0.0, 1.0]);
}

#[test]
fn a_cut_edge_splits_both_triangles_beside_it_and_each_keeps_its_own_uvs() {
    let mut mesh = item();
    let (a, b) = (
        point_at(&mesh, [0.0, 0.0, 0.0]),
        point_at(&mesh, [1.0, 1.0, 0.0]),
    );
    let made = Op::Cut {
        edges: vec![[a, b], [b, a]],
        at: 0.25,
    }
    .on(&mut mesh)
    .unwrap();
    let [middle] = made.points[..] else {
        panic!("one new point")
    };
    assert_eq!(mesh.points[&middle].at, [0.25, 0.25, 0.0]);
    assert_eq!(mesh.points[&middle].frames, [[0.25, 0.25, 1.0]]);
    assert_eq!(
        (mesh.points.len(), mesh.faces.len(), mesh.triangles()),
        (5, 4, 4)
    );
    // The first triangle stores (1, 1) at its far end, the second (0.5, 0.5): the new corner lies a quarter along each.
    let uvs: Vec<[f32; 2]> = (mesh.faces.values().flat_map(|f| &f.corners))
        .filter(|c| c.point == middle)
        .map(|c| c.uv)
        .collect();
    assert_eq!(uvs.len(), 4);
    assert!(
        uvs.contains(&[0.25, 0.25]) && uvs.contains(&[0.125, 0.125]),
        "{uvs:?}"
    );
    // Every piece winds as its triangle did: its normal from its corners still agrees with the stored one.
    for face in mesh.faces.values() {
        let p: Vec<[f32; 3]> = face
            .corners
            .iter()
            .map(|c| mesh.points[&c.point].at)
            .collect();
        let z =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
        assert!(z > 0.0, "{p:?}");
    }
}

#[test]
fn two_and_three_cut_edges_of_a_triangle_give_a_corner_triangle_each() {
    let mut mesh = item();
    let c = points_of(&mesh, 0);
    Op::Cut {
        edges: vec![[c[0], c[1]], [c[1], c[2]]],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    // A triangle at the corner between the cuts, and the rest with four corners; the neighbour across the diagonal
    // was not cut here (its edge is the third).
    let sizes: Vec<usize> = mesh.faces.values().map(|f| f.corners.len()).collect();
    assert_eq!(sizes, [3, 3, 4]);

    let mut mesh = item();
    let c = points_of(&mesh, 0);
    Op::Cut {
        edges: vec![[c[0], c[1]], [c[1], c[2]], [c[2], c[0]]],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    // Four triangles of the first, two of the second (its diagonal was cut).
    assert_eq!(mesh.faces.len(), 6);
    assert!(mesh.faces.values().all(|f| f.corners.len() == 3));
    let said = refused(
        Op::Cut {
            edges: vec![[c[1], points_of(&mesh, 1)[2]]],
            at: 0.5,
        },
        &mut mesh,
    );
    assert!(said.contains("share no edge"), "{said}");
    assert!(
        refused(
            Op::Cut {
                edges: vec![[c[0], c[1]]],
                at: 1.0
            },
            &mut mesh
        )
        .contains("above 0 and below 1")
    );
}

#[test]
fn a_point_cut_between_two_skins_takes_from_both_and_weighs_what_they_did() {
    let mut mesh = taken(Kind::Character, &body_444());
    let (one, two) = (
        point_at(&mesh, [1.0, 0.0, 0.0]),
        point_at(&mesh, [0.0, 1.0, 0.0]),
    );
    // (0: 0.5, 1: 0.25, 0: 0.25) and (1: 0.5, 0: 0.5): half of each is bone 0 by 0.625 and bone 1 by 0.375.
    let made = Op::Cut {
        edges: vec![[one, two]],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    let skin = mesh.points[&made.points[0]].skin.unwrap();
    assert_eq!((skin.bones, skin.weights), ([0, 1, 0], [0.625, 0.375, 0.0]));
}

#[test]
fn welded_points_are_the_first_and_a_face_left_with_two_points_goes() {
    let mut mesh = item();
    let c = points_of(&mesh, 0);
    let made = Op::Weld {
        points: vec![c[1], c[2]],
        mixed: false,
        centre: true,
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(made.points, [c[1]]);
    // (1, 0) and (1, 1) meet at (1, 0.5); the first triangle is gone, the second now ends there.
    assert_eq!(mesh.points[&c[1]].at, [1.0, 0.5, 0.0]);
    assert_eq!(mesh.points[&c[1]].frames, [[1.0, 0.5, 1.0]]);
    assert_eq!((mesh.points.len(), mesh.faces.len()), (3, 1));
    assert!(points_of(&mesh, 1).contains(&c[1]));

    let mut mesh = item();
    let c = points_of(&mesh, 0);
    Op::Weld {
        points: vec![c[0], c[1]],
        mixed: false,
        centre: false,
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(
        mesh.points[&c[0]].at,
        [0.0, 0.0, 0.0],
        "the first stays where it is"
    );
    let every = mesh.points.keys().copied().collect();
    assert!(
        refused(
            Op::Weld {
                points: every,
                mixed: false,
                centre: true
            },
            &mut mesh
        )
        .contains("without a face")
    );
    assert!(
        refused(
            Op::Weld {
                points: vec![c[0]],
                mixed: false,
                centre: true
            },
            &mut mesh
        )
        .contains("two points or more")
    );
}

#[test]
fn a_deleted_face_takes_the_points_only_it_used_and_the_last_face_stays() {
    let mut mesh = item();
    let lone = point_at(&mesh, [1.0, 0.0, 0.0]);
    Op::Delete { faces: vec![0] }.on(&mut mesh).unwrap();
    assert!(!mesh.points.contains_key(&lone));
    assert_eq!((mesh.points.len(), mesh.faces.len()), (3, 1));
    assert!(refused(Op::Delete { faces: vec![1] }, &mut mesh).contains("at least one face"));
    // An id is never given twice: what is made next is not called by the deleted face's or point's number.
    let made = Op::Extrude {
        faces: vec![1],
        by: [0.0, 0.0, 1.0],
    }
    .on(&mut mesh)
    .unwrap();
    assert!(made.points.iter().all(|p| *p >= 4));
    assert!(mesh.faces.keys().all(|f| *f != 0));
}

#[test]
fn a_flipped_face_winds_the_other_way_and_its_normals_made_anew_point_as_the_files_do() {
    let mut mesh = item();
    let before = points_of(&mesh, 0);
    Op::Flip { faces: vec![0] }.on(&mut mesh).unwrap();
    assert_eq!(points_of(&mesh, 0), [before[0], before[2], before[1]]);
    assert!(
        mesh.faces[&0]
            .corners
            .iter()
            .all(|c| c.normal == [0.0, 0.0, -1.0])
    );
    assert!(
        mesh.faces[&0]
            .corners
            .iter()
            .all(|c| c.frame_normals == [[0.0, 0.0, -1.0]])
    );
    Op::Flip { faces: vec![0] }.on(&mut mesh).unwrap();
    assert_eq!(mesh, item());

    // Lift one corner of the square: flat normals differ a face, smooth ones are shared at the points both use.
    let mut m = STILL;
    m[2][3] = 1.0;
    let lone = point_at(&mesh, [1.0, 0.0, 0.0]);
    Op::Transform {
        points: vec![lone],
        m,
        how: How::Move,
    }
    .on(&mut mesh)
    .unwrap();
    Op::Normals {
        faces: vec![0, 1],
        smooth: false,
    }
    .on(&mut mesh)
    .unwrap();
    let flat = |f: u32| mesh.faces[&f].corners[0].normal;
    assert_eq!(flat(1), [0.0, 0.0, 1.0]);
    assert!(flat(0)[2] > 0.0 && flat(0)[2] < 1.0, "{:?}", flat(0));
    Op::Normals {
        faces: vec![0, 1],
        smooth: true,
    }
    .on(&mut mesh)
    .unwrap();
    let shared = point_at(&mesh, [0.0, 0.0, 0.0]);
    let at_shared: Vec<[f32; 3]> = (mesh.faces.values().flat_map(|f| &f.corners))
        .filter(|c| c.point == shared)
        .map(|c| c.normal)
        .collect();
    assert_eq!(at_shared[0], at_shared[1]);
    assert!(at_shared[0][2] > 0.0);
}

#[test]
fn uvs_move_by_the_numbers_given_and_an_axis_left_alone_keeps_its_bits() {
    let mut mesh = item();
    Op::Uv {
        corners: vec![[1, 1], [1, 1]],
        m: [[2.0, 0.0, 0.25], [0.0, 1.0, 0.0]],
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(mesh.faces[&1].corners[1].uv, [1.25, 0.5]);
    assert_eq!(mesh.faces[&1].corners[0].uv, [0.0, 0.0]);
}

/// Every corner as (face, place in it, point, the bits of its UV), in the order of the faces.
fn corners_of(mesh: &EditMesh) -> Vec<(u32, u32, u32, [u32; 2])> {
    (mesh.faces.iter())
        .flat_map(|(id, f)| {
            (f.corners.iter().enumerate())
                .map(move |(k, c)| (*id, k as u32, c.point, c.uv.map(f32::to_bits)))
        })
        .collect()
}

#[test]
fn one_corner_at_a_seam_moves_alone_and_the_file_gets_a_vertex_at_the_same_place() {
    use crate::edit::file::{bake, counts, take};
    let original = square();
    let mut mesh = taken(Kind::Item, &original);
    let before = mesh.clone();
    // The point at the origin is a corner of both triangles, one vertex of the file: the same place, the same UV.
    let origin = point_at(&mesh, [0.0, 0.0, 0.0]);
    let at_origin: Vec<_> = (corners_of(&mesh).into_iter())
        .filter(|c| c.2 == origin)
        .collect();
    let [stays, moves] = at_origin[..] else {
        panic!("two corners at the origin: {at_origin:?}")
    };
    assert_eq!(stays.3, moves.3, "they share their UV before the edit");

    Op::Uv {
        corners: vec![[moves.0, moves.1]],
        m: [[1.0, 0.0, 0.125], [0.0, 1.0, 0.25]],
    }
    .on(&mut mesh)
    .unwrap();
    // That corner has the new UV; every other corner, the one at the same point too, has its bits; so has every
    // point and every normal.
    for (was, now) in corners_of(&before).into_iter().zip(corners_of(&mesh)) {
        if (was.0, was.1) == (moves.0, moves.1) {
            assert_eq!(now.3, [0.125f32, 0.25].map(f32::to_bits));
        } else {
            assert_eq!(now, was);
        }
    }
    assert_eq!(mesh.points, before.points, "no point moved");
    let normals = |m: &EditMesh| -> Vec<[u32; 3]> {
        (m.faces.values())
            .flat_map(|f| f.corners.iter().map(|c| c.normal.map(f32::to_bits)))
            .collect()
    };
    assert_eq!(normals(&mesh), normals(&before));

    // The file: one vertex more, since one place now has two UVs, and the same triangles. Read again, it is the
    // same points at the same places with the two UVs.
    let was = counts(Kind::Item, &original).unwrap();
    let baked = bake(&mut mesh, &original).unwrap();
    let now = counts(Kind::Item, &baked.bytes).unwrap();
    assert!(baked.rebuilt);
    assert_eq!(now.triangles, was.triangles);
    // Five of the first file's six vertices are named by a triangle; the sixth is not carried over, and one is new.
    assert_eq!((was.vertices, now.vertices), (6, 6));
    assert!(
        baked.notes.iter().any(|n| n.contains("no triangle names")),
        "{:?}",
        baked.notes
    );
    let again = take(Kind::Item, &baked.bytes).unwrap();
    let places = |m: &EditMesh| -> Vec<[u32; 3]> {
        let mut all: Vec<_> = m.points.values().map(|p| p.at.map(f32::to_bits)).collect();
        all.sort();
        all
    };
    assert_eq!(places(&again), places(&before));
    let uvs_at_origin = |m: &EditMesh| -> Vec<[u32; 2]> {
        let origin = point_at(m, [0.0, 0.0, 0.0]);
        let mut all: Vec<_> = (corners_of(m).into_iter())
            .filter(|c| c.2 == origin)
            .map(|c| c.3)
            .collect();
        all.sort();
        all
    };
    assert_eq!(
        uvs_at_origin(&again),
        [[0.0f32, 0.0], [0.125, 0.25]].map(|uv| uv.map(f32::to_bits))
    );

    // Set by numbers, a corner takes exactly the UV typed, whatever it had: here the one its neighbour has, which
    // gives the two one UV again.
    Op::Uv {
        corners: vec![[moves.0, moves.1]],
        m: [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(corners_of(&mesh), corners_of(&before));
    // The file keeps its vertices where they are: the two at the origin have one UV again, and nothing else moved.
    let joined = bake(&mut mesh, &baked.bytes).unwrap();
    assert!(!joined.rebuilt);
    let again = take(Kind::Item, &joined.bytes).unwrap();
    assert_eq!(
        uvs_at_origin(&again),
        [[0.0f32, 0.0]; 2].map(|uv| uv.map(f32::to_bits))
    );
    assert_eq!(places(&again), places(&before));
    // A corner that is not in the mesh refuses the whole edit.
    let gone = refused(
        Op::Uv {
            corners: vec![[moves.0, moves.1], [moves.0, 9]],
            m: [[1.0, 0.0, 0.5], [0.0, 1.0, 0.0]],
        },
        &mut mesh.clone(),
    );
    assert!(gone.contains("no longer in the model"), "{gone}");
}

#[test]
fn weights_must_add_up_to_one_name_bones_of_the_mesh_and_belong_to_a_character() {
    let mut body = taken(Kind::Character, &body_444());
    let set = |bones, weights| Op::Weights {
        points: vec![0],
        bones,
        weights,
    };
    assert!(refused(set([0, 1, 0], [0.5, 0.25, 0.0]), &mut body).contains("add up to 1"));
    assert!(
        refused(set([0, 2, 0], [0.5, 0.5, 0.0]), &mut body).contains("Bone 2 is not in this mesh")
    );
    assert!(refused(set([0, 1, 0], [1.5, -0.5, 0.0]), &mut body).contains("from 0 to 1"));
    // A bone whose weight is 0 is not read by the client: any number there is taken as none.
    set([1, 200, 200], [1.0, 0.0, 0.0]).on(&mut body).unwrap();
    assert_eq!(body.points[&0].skin.unwrap().bones, [1, 0, 0]);
    assert!(
        refused(set([0, 0, 0], [1.0, 0.0, 0.0]), &mut item()).contains("Only a character mesh")
    );
}

#[test]
fn each_step_says_in_words_what_it_changes() {
    let mut m = STILL;
    m[1][3] = 2.0;
    let said = [
        Op::Transform {
            points: vec![1, 2, 2],
            m,
            how: How::Move,
        }
        .words(),
        Op::Extrude {
            faces: vec![3],
            by: [0.0, 0.0, 1.5],
        }
        .words(),
        Op::Weld {
            points: vec![1, 2, 3],
            mixed: false,
            centre: true,
        }
        .words(),
        Op::Normals {
            faces: vec![1, 2],
            smooth: true,
        }
        .words(),
        Op::Weights {
            points: vec![4],
            bones: [3, 5, 0],
            weights: [0.75, 0.25, 0.0],
        }
        .words(),
    ];
    assert_eq!(
        said,
        [
            "Moved 2 points by 0, 2, 0",
            "Extruded 1 face by 0, 0, 1.5",
            "Welded 3 points into one",
            "Normals of 2 faces made smooth",
            "Weights of 1 point set: bone 3 by 0.75, bone 5 by 0.25",
        ]
    );
    // A step is written down and read again as the same step.
    let op = Op::Cut {
        edges: vec![[1, 2]],
        at: 0.5,
    };
    let written = serde_json::to_string(&op).unwrap();
    assert_eq!(written, r#"{"op":"cut","edges":[[1,2]],"at":0.5}"#);
    assert_eq!(serde_json::from_str::<Op>(&written).unwrap(), op);
}
