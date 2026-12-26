//! What the joining edits share ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::Kind;
use super::*;

/// A flat mesh of one face through `at`, in that order, with no frames and no bones.
pub(crate) fn outline(at: &[[f32; 2]]) -> (EditMesh, FaceId) {
    let mut mesh = EditMesh::new(Kind::Item);
    let corners = (at.iter())
        .map(|p| {
            let point = (mesh.add_point(Point {
                at: [p[0], p[1], 0.0],
                skin: None,
                frames: Vec::new(),
            }))
            .unwrap();
            Corner {
                point,
                uv: *p,
                normal: [0.0, 0.0, 1.0],
                frame_normals: Vec::new(),
                vertex: point,
            }
        })
        .collect();
    let id = mesh.add_face(Face { corners, place: 0 }).unwrap();
    (mesh, id)
}

fn doubled_area(mesh: &EditMesh, ids: &[FaceId]) -> f64 {
    let mut sum = 0.0;
    for id in ids {
        let c = &mesh.faces[id].corners;
        let at = |k: usize| mesh.points[&c[k].point].at.map(f64::from);
        for i in 1..c.len() - 1 {
            let n = cross(sub(at(i), at(0)), sub(at(i + 1), at(0)));
            assert!(
                n[2] > 0.0,
                "a triangle of face {id} winds against it or is flat"
            );
            sum += n[2];
        }
    }
    sum
}

#[test]
fn a_face_whose_triangles_follow_it_is_left_as_it_is_to_the_bit() {
    let (mut mesh, id) = outline(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]]);
    let before = mesh.clone();
    assert_eq!(settled(&mut mesh, id).unwrap(), [id]);
    assert_eq!(mesh, before, "its place in the file too");
    assert!(fans(&mesh, &mesh.faces[&id]));
}

#[test]
fn a_face_that_bends_in_at_one_corner_starts_at_the_corner_its_triangles_fan_from() {
    // An arrow head: the corner at (1, 0.5) bends in. Fanned from corner 0 a triangle lies outside the outline.
    let (mut mesh, id) = outline(&[[0.0, 0.0], [1.0, 0.5], [2.0, 0.0], [1.0, 2.0]]);
    assert!(!fans(&mesh, &mesh.faces[&id]));
    let was: Vec<PointId> = mesh.faces[&id].corners.iter().map(|c| c.point).collect();
    assert_eq!(settled(&mut mesh, id).unwrap(), [id]);
    let face = &mesh.faces[&id];
    assert!(fans(&mesh, face));
    assert_eq!(face.place, NO_PLACE, "the file's triangles are others now");
    // The same corners in the same winding, begun elsewhere.
    let now: Vec<PointId> = face.corners.iter().map(|c| c.point).collect();
    let start = was.iter().position(|p| *p == now[0]).unwrap();
    let mut turned = was.clone();
    turned.rotate_left(start);
    assert_eq!(now, turned);
    assert_eq!(doubled_area(&mesh, &[id]), 3.0);
}

#[test]
fn a_face_no_corner_fans_is_cut_into_triangles_that_cover_it_and_nothing_else() {
    // A U: it bends in at two corners, and from no corner do the triangles stay inside.
    let u = [
        [0.0, 0.0],
        [3.0, 0.0],
        [3.0, 3.0],
        [2.0, 3.0],
        [2.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    let (mut mesh, id) = outline(&u);
    let made = settled(&mut mesh, id).unwrap();
    assert_eq!(made.len(), 6);
    assert_eq!(made[0], id, "the first keeps the face's number");
    assert!(made.iter().all(|f| mesh.faces[f].corners.len() == 3));
    assert_eq!(doubled_area(&mesh, &made), 2.0 * 7.0);
    // Every corner is one the face had, with what it carried.
    for f in &made {
        for corner in &mesh.faces[f].corners {
            let at = mesh.points[&corner.point].at;
            assert_eq!(corner.uv, [at[0], at[1]]);
        }
    }
    // The same again gives the same: nothing depends on the order things are found in.
    let (mut again, id) = outline(&u);
    settled(&mut again, id).unwrap();
    assert_eq!(again, mesh);
}

#[test]
fn points_in_a_row_along_one_side_do_not_stop_a_face_from_fanning() {
    // A triangle with two more points along its first side: only the corner across from them fans.
    let (mut mesh, id) = outline(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0], [0.0, 3.0]]);
    assert!(!fans(&mesh, &mesh.faces[&id]));
    assert_eq!(settled(&mut mesh, id).unwrap(), [id]);
    assert_eq!(
        mesh.points[&mesh.faces[&id].corners[0].point].at,
        [0.0, 3.0, 0.0]
    );
    assert_eq!(doubled_area(&mesh, &[id]), 9.0);
}

#[test]
fn a_face_with_no_area_or_that_crosses_itself_is_left_for_the_check_to_name() {
    let (mut flat, id) = outline(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0]]);
    let before = flat.clone();
    assert_eq!(settled(&mut flat, id).unwrap(), [id]);
    assert_eq!(flat, before);
    assert!(!fans(&flat, &flat.faces[&id]));

    // Outlines that cross themselves and still have area: no ear can be cut of the first, and of the second one
    // ear can, which leaves a last triangle that winds against the outline. Neither is cut into pieces that would
    // pass for a covered face.
    for crossed in [
        &[[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 3.0]][..],
        &[[0.0, 0.0], [3.0, 1.0], [3.0, 0.0], [0.0, 2.0]][..],
    ] {
        let (mut mesh, id) = outline(crossed);
        let before = mesh.clone();
        assert_eq!(settled(&mut mesh, id).unwrap(), [id], "{crossed:?}");
        assert_eq!(mesh, before, "{crossed:?}");
        assert!(!fans(&mesh, &mesh.faces[&id]), "{crossed:?}");
    }
}

#[test]
fn edges_and_corners_are_listed_in_the_order_of_the_ids() {
    let (mut mesh, first) = outline(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let corner =
        |mesh: &EditMesh, point: PointId| mesh.faces[&first].corners[point as usize].clone();
    let far = (mesh.add_point(Point {
        at: [2.0, 0.5, 0.0],
        skin: None,
        frames: Vec::new(),
    }))
    .unwrap();
    let mut tip = corner(&mesh, 1);
    tip.point = far;
    // A triangle on the square's second side, walking it the other way.
    let second = (mesh.add_face(Face {
        corners: vec![corner(&mesh, 2), corner(&mesh, 1), tip],
        place: NO_PLACE,
    }))
    .unwrap();
    let all = edges(&mesh);
    assert_eq!(all.len(), 6);
    assert_eq!(
        all[&(1, 2)],
        [
            Side {
                face: first,
                at: 1,
                forward: true
            },
            Side {
                face: second,
                at: 0,
                forward: false
            }
        ]
    );
    assert_eq!(all[&(0, 3)].len(), 1, "an open edge has one face");
    assert_eq!(edge(3, 0), (0, 3));
    let at = corners_at(&mesh);
    assert_eq!(at[&1], [(first, 1), (second, 1)]);
    assert_eq!(at[&far], [(second, 2)]);
}

#[test]
fn a_point_made_of_others_takes_its_place_frames_and_bones_from_each_by_its_share() {
    let mut mesh = EditMesh::new(Kind::Character);
    mesh.bones = 4;
    let skin = |bones, weights| Some(Skin { bones, weights });
    let a = (mesh.add_point(Point {
        at: [0.0, 0.0, 0.0],
        skin: skin([0, 1, 0], [0.5, 0.5, 0.0]),
        frames: Vec::new(),
    }))
    .unwrap();
    let b = (mesh.add_point(Point {
        at: [4.0, 0.0, 0.0],
        skin: skin([2, 0, 0], [1.0, 0.0, 0.0]),
        frames: Vec::new(),
    }))
    .unwrap();
    let c = (mesh.add_point(Point {
        at: [0.0, 8.0, 0.0],
        skin: skin([3, 0, 0], [1.0, 0.0, 0.0]),
        frames: Vec::new(),
    }))
    .unwrap();
    let made = mixed_point(&mesh, &[(a, 0.5), (b, 0.25), (c, 0.25)]).unwrap();
    assert_eq!(made.at, [1.0, 2.0, 0.0]);
    // Four bones had a share; the three strongest stay and weigh together what all four did.
    let skin = made.skin.unwrap();
    assert_eq!(skin.bones, [0, 1, 2]);
    let sum: f32 = skin.weights.iter().sum();
    assert!((sum - 1.0).abs() < 1e-6, "{sum}");
    assert!((skin.weights[0] - skin.weights[1]).abs() < 1e-6);
    // A share below nothing pushes the place past the others and gives no bone.
    let past = mixed_point(&mesh, &[(a, 2.0), (b, -1.0)]).unwrap();
    assert_eq!(past.at, [-4.0, 0.0, 0.0]);
    let past = past.skin.unwrap();
    assert_eq!(past.bones[..2], [0, 1]);
    // The shares left to mix the bones by are parts of their own sum: a point never follows its bones by more
    // than the points it was made of did.
    let sum: f32 = past.weights.iter().sum();
    assert!((sum - 1.0).abs() < 1e-6, "{sum}");
    let between = mixed_point(&mesh, &[(a, 0.75), (b, 0.75), (c, -0.5)]).unwrap();
    let between = between.skin.unwrap();
    assert_eq!(between.bones, [2, 0, 1]);
    let sum: f32 = between.weights.iter().sum();
    assert!((sum - 1.0).abs() < 1e-6, "{sum}");
    assert!((between.weights[0] - 0.5).abs() < 1e-6 && (between.weights[1] - 0.25).abs() < 1e-6);
    assert!(mixed_point(&mesh, &[(a, f64::NAN)]).is_err());
    assert!(mixed_point(&mesh, &[(99, 1.0)]).is_err());
    assert!(mixed_point(&mesh, &[]).is_err());
}

#[test]
fn a_corner_made_of_others_mixes_uvs_and_keeps_its_normals_of_length_one() {
    let corner = |uv, normal| Corner {
        point: 0,
        uv,
        normal,
        frame_normals: vec![normal],
        vertex: 3,
    };
    let (a, b) = (
        corner([0.0, 0.0], [1.0, 0.0, 0.0]),
        corner([1.0, 0.5], [0.0, 1.0, 0.0]),
    );
    let made = mixed_corner(7, &[(&a, 0.5), (&b, 0.5)]).unwrap();
    assert_eq!(
        (made.point, made.uv, made.vertex),
        (7, [0.5, 0.25], NO_PLACE)
    );
    let length: f32 = made.normal.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((length - 1.0).abs() < 1e-6);
    assert_eq!(made.frame_normals, [made.normal]);
    // Two that cancel: the first one's.
    let back = corner([0.0, 0.0], [-1.0, 0.0, 0.0]);
    assert_eq!(
        mixed_corner(7, &[(&a, 0.5), (&back, 0.5)]).unwrap().normal,
        [1.0, 0.0, 0.0]
    );
}

#[test]
fn a_new_face_gets_flat_normals_that_point_as_the_meshs_own_do() {
    let (mesh, id) = outline(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    assert_eq!(sign(&mesh), 1.0);
    let mut corners = mesh.faces[&id].corners.clone();
    for corner in &mut corners {
        corner.normal = [1.0, 0.0, 0.0];
    }
    flat(&mesh, 1.0, &mut corners);
    assert!(corners.iter().all(|c| c.normal == [0.0, 0.0, 1.0]));
    flat(&mesh, -1.0, &mut corners);
    assert!(corners.iter().all(|c| c.normal == [0.0, 0.0, -1.0]));
}
