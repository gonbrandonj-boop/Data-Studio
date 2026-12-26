//! Deform and shrinkwrap ([`super`]).
//!
//! Every mesh made here goes through [`same`], which checks that ids, faces, UVs, bones and winding are as they were,
//! and that it bakes to a file which reads back with the same triangles.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::check::{FindingKind, report};
use crate::edit::curve::{Curve, CurvePoint, built};
use crate::edit::file::{bake, take};
use crate::edit::tests::{body_444, square, taken};
use crate::edit::{Corner, Kind, NO_PLACE, Point, Skin};
use crate::scene::prim::{Prim, make};

fn shape(prim: &Prim) -> EditMesh {
    (*make(prim).unwrap().mesh.unwrap()).clone()
}

fn ball(radius: f32) -> EditMesh {
    shape(&Prim::Sphere {
        radius,
        around: 48,
        rings: 24,
    })
}

fn sheet(size: f32, squares: u32) -> EditMesh {
    shape(&Prim::Plane {
        size: [size; 2],
        squares: [squares; 2],
    })
}

fn add_point(mesh: &mut EditMesh, at: [f32; 3]) -> PointId {
    let frames = vec![at; mesh.frame_keys.len()];
    mesh.add_point(Point {
        at,
        skin: None,
        frames,
    })
    .unwrap()
}

/// A face through these points, flat, looking the way it winds.
fn add_face(mesh: &mut EditMesh, points: &[PointId]) -> FaceId {
    let mut corners: Vec<Corner> = (points.iter())
        .map(|&point| {
            let at = mesh.points[&point].at;
            Corner {
                point,
                uv: [at[0], at[1]],
                normal: [0.0, 1.0, 0.0],
                frame_normals: Vec::new(),
                vertex: NO_PLACE,
            }
        })
        .collect();
    topo::flat(mesh, 1.0, &mut corners);
    let place = NO_PLACE;
    mesh.add_face(Face { corners, place }).unwrap()
}

/// A square column 2 wide standing on y from 0 to `high`, cut into `cuts` along it. Point `4 k + j` lies at
/// the corner `j` of the ring `k`.
fn column(high: f32, cuts: u32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for k in 0..=cuts {
        let y = high * k as f32 / cuts as f32;
        for [x, z] in [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]] {
            add_point(&mut mesh, [x, y, z]);
        }
    }
    add_face(&mut mesh, &[3, 2, 1, 0]);
    for k in 0..cuts {
        for j in 0..4 {
            let (a, b) = (4 * k + j, 4 * k + (j + 1) % 4);
            add_face(&mut mesh, &[a, b, b + 4, a + 4]);
        }
    }
    let top = 4 * cuts;
    add_face(&mut mesh, &[top, top + 1, top + 2, top + 3]);
    mesh
}

/// A round smooth rod along y from 0 to 4, finely cut.
fn rod() -> EditMesh {
    let point = |y| CurvePoint {
        at: [0.0, y, 0.0],
        smooth: true,
        width: 1.0,
    };
    built(&Curve {
        points: vec![point(0.0), point(4.0)],
        closed: false,
        steps: 64,
        radius: 0.5,
        sides: 48,
        caps: true,
    })
    .unwrap()
}

/// The faces seen from the other side, their normals left: a mesh as the client's mirrored ones are.
fn mirrored(mut mesh: EditMesh) -> EditMesh {
    for face in mesh.faces.values_mut() {
        face.corners[1..].reverse();
    }
    mesh
}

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

/// The mesh without its positions and normals.
fn bare(mesh: &EditMesh) -> EditMesh {
    let mut mesh = mesh.clone();
    for p in mesh.points.values_mut() {
        p.at = [0.0; 3];
        p.frames.iter_mut().for_each(|f| *f = [0.0; 3]);
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.normal = [0.0; 3];
        c.frame_normals.iter_mut().for_each(|n| *n = [0.0; 3]);
    }
    mesh
}

fn baked(mesh: &EditMesh) -> Vec<u8> {
    let before = match mesh.kind {
        Kind::Item => square(),
        Kind::Character => body_444(),
    };
    let mut mesh = mesh.clone();
    // Their places are in no file here.
    for face in mesh.faces.values_mut() {
        face.place = NO_PLACE;
    }
    let bytes = bake(&mut mesh, &before).unwrap().bytes;
    let read = take(mesh.kind, &bytes).unwrap();
    assert_eq!(read.triangles(), mesh.triangles());
    assert_eq!(read.frame_keys, mesh.frame_keys);
    bytes
}

/// Makes it twice, and checks what may not change.
fn same(
    mesh: &EditMesh,
    make: impl Fn(&mut EditMesh) -> Result<Vec<String>>,
) -> (EditMesh, Vec<String>) {
    let (mut one, mut two) = (mesh.clone(), mesh.clone());
    let notes = make(&mut one).unwrap();
    assert_eq!(make(&mut two).unwrap(), notes);
    assert_eq!(one, two, "the same mesh and numbers give the same mesh");
    assert_eq!(baked(&one), baked(&two));
    assert_eq!(bare(&one), bare(mesh), "only positions and normals change");
    for c in one.faces.values().flat_map(|f| &f.corners) {
        for n in std::iter::once(&c.normal).chain(&c.frame_normals) {
            let n = n.map(f64::from);
            assert!((dot(n, n).sqrt() - 1.0).abs() < 1e-5, "{n:?}");
        }
    }
    (one, notes)
}

fn bent(mesh: &EditMesh, how: Bend, axis: u8, amount: f32, from: f32, to: f32) -> EditMesh {
    let (mesh, notes) = same(mesh, |m| deform(m, how, axis, amount, from, to));
    assert_eq!(notes, Vec::<String>::new());
    mesh
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5)
}

fn volume(mesh: &EditMesh) -> f64 {
    let fan = |f: &Face| -> f64 {
        let at: Vec<V3> = (positions(mesh, f, None).iter())
            .map(|p| p.map(f64::from))
            .collect();
        (at[1..].windows(2))
            .map(|w| dot(at[0], cross(w[0], w[1])) / 6.0)
            .sum()
    };
    mesh.faces.values().map(fan).sum()
}

/// The least cosine between a corner's normal and that of the moved faces it was smooth with in `was`.
fn follows(was: &EditMesh, now: &EditMesh) -> f64 {
    let sign = topo::sign(was);
    let mut least = 1f64;
    for corners in topo::corners_at(was).values() {
        for (face, at) in corners {
            let own = was.faces[face].corners[*at].normal;
            let mut sum = [0.0; 3];
            for (other, k) in corners {
                let n = was.faces[other].corners[*k].normal;
                if (0..3).all(|k| (n[k] - own[k]).abs() < 1e-3) {
                    let n = area_normal(&positions(now, &now.faces[other], None));
                    (0..3).for_each(|k| sum[k] += n[k] * sign);
                }
            }
            let n = now.faces[face].corners[*at].normal.map(f64::from);
            least = least.min(dot(sum, n) / dot(sum, sum).sqrt());
        }
    }
    least
}

#[test]
fn a_twist_of_a_quarter_turns_the_far_end_by_it_and_halfway_by_half() {
    let mesh = bent(&column(4.0, 2), Bend::Twist, 1, 90.0, 0.0, 1.0);
    let at = |id: u32| mesh.points[&id].at;
    assert_eq!(at(1), [-1.0, 0.0, 1.0], "the near end stays");
    // From z to x: (-1, 1) goes to (1, 1).
    assert_eq!([at(8), at(9)], [[-1.0, 4.0, 1.0], [1.0, 4.0, 1.0]]);
    assert!(near(at(5), [0.0, 2.0, 2f32.sqrt()]));
    // The far end still looks up, and its sides look a quarter further round.
    let top = mesh.faces.last_key_value().unwrap().1;
    assert!(top.corners.iter().all(|c| near(c.normal, [0.0, 1.0, 0.0])));
}

#[test]
fn a_taper_to_half_leaves_the_far_end_half_as_wide() {
    let mesh = bent(&column(4.0, 2), Bend::Taper, 1, 0.5, 0.0, 1.0);
    let at = |id: u32| mesh.points[&id].at;
    assert_eq!(at(2), [1.0, 0.0, 1.0]);
    assert_eq!(at(6), [0.75, 2.0, 0.75]);
    assert_eq!(at(10), [0.5, 4.0, 0.5]);
    // Each side is still flat, and its normal leans up by the slope: a half over 4.
    let long = (1.0f32 + 0.125 * 0.125).sqrt();
    for corner in &mesh.faces[&3].corners {
        assert!(near(corner.normal, [1.0 / long, 0.125 / long, 0.0]));
    }
    assert!(follows(&column(4.0, 2), &mesh) > 0.999_999);
}

#[test]
fn a_bend_of_a_quarter_puts_the_far_end_where_the_arc_ends() {
    let high = std::f32::consts::PI * 2.0;
    let was = column(high, 16);
    let mesh = bent(&was, Bend::Bend, 1, 90.0, 0.0, 1.0);
    // The arc is as long as the axis was, so its radius is 4: from y it bends towards z. The far end lies at y = 4
    // and z = 4, and looks along z.
    for j in 0..4 {
        let from = was.points[&(64 + j)].at;
        let at = mesh.points[&(64 + j)].at;
        assert!(near(at, [from[0], 4.0 - from[2], 4.0]), "{at:?}");
        assert_eq!(mesh.points[&j].at, was.points[&j].at);
    }
    let top = mesh.faces.last_key_value().unwrap().1;
    assert!(top.corners.iter().all(|c| near(c.normal, [0.0, 0.0, 1.0])));

    let other = bent(&was, Bend::Bend, 1, -90.0, 0.0, 1.0);
    let at = other.points[&64].at;
    assert!(near(at, [-1.0, 3.0, -4.0]), "{at:?}");
}

#[test]
fn a_stretch_holds_as_much_as_before() {
    let was = column(4.0, 3);
    for amount in [0.25, 2.0, 9.0] {
        let mesh = bent(&was, Bend::Stretch, 1, amount, 0.0, 1.0);
        assert!((volume(&mesh) - volume(&was)).abs() < 1e-4);
        let top = mesh.points[&14].at;
        let thin = 1.0 / amount.sqrt();
        assert!(near(top, [thin, 4.0 * amount, thin]), "{top:?}");
    }
    assert!((volume(&was) - 16.0).abs() < 1e-9);
}

#[test]
fn the_normals_follow_the_bent_surface_along_every_axis_and_in_a_mirrored_mesh() {
    // The rod turned so that it lies along each axis in turn.
    let along = |axis: usize| {
        let mut mesh = rod();
        let turn = |p: [f32; 3]| [0, 1, 2].map(|k| p[(k + 4 - axis) % 3]);
        for p in mesh.points.values_mut() {
            p.at = turn(p.at);
        }
        for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
            c.normal = turn(c.normal);
        }
        mesh
    };
    for axis in 0..3u8 {
        let mesh = along(usize::from(axis));
        for mesh in [mirrored(mesh.clone()), mesh] {
            for (how, amount) in [
                (Bend::Twist, 200.0),
                (Bend::Bend, 120.0),
                (Bend::Bend, -300.0),
                (Bend::Taper, 3.0),
                (Bend::Stretch, 0.5),
            ] {
                let now = bent(&mesh, how, axis, amount, 0.0, 1.0);
                let least = follows(&mesh, &now);
                assert!(least > 0.998, "{how:?} {axis}: {least}");
                let folded = [FindingKind::FoldedFaces, FindingKind::WoundAgainst];
                let found = report(&now).findings;
                assert!(found.iter().all(|f| !folded.contains(&f.kind)));
            }
        }
    }
}

#[test]
fn what_lies_before_the_range_is_left_and_what_lies_after_goes_along() {
    let was = column(4.0, 8);
    for (how, amount) in [
        (Bend::Twist, 90.0),
        (Bend::Bend, 45.0),
        (Bend::Taper, 0.5),
        (Bend::Stretch, 4.0),
    ] {
        let (mesh, notes) = same(&was, |m| deform(m, how, 1, amount, 0.25, 0.5));
        assert_eq!(notes.len(), usize::from(how == Bend::Stretch), "{notes:?}");
        // The rings at 0, 0.5 and 1, the last of them where the range begins.
        for id in 0..12 {
            assert_eq!(mesh.points[&id], was.points[&id], "{how:?}");
        }
        for id in 0..9 {
            assert_eq!(mesh.faces[&id], was.faces[&id], "{how:?}");
        }
        // Past the end at 2 the rings keep their distance from each other and their shape.
        let ring = |k: u32| (0..4).map(move |j| 4 * k + j);
        let way = |a: u32, b: u32| {
            sub(
                mesh.points[&b].at.map(f64::from),
                mesh.points[&a].at.map(f64::from),
            )
        };
        let first = way(16, 20);
        assert!((dot(first, first).sqrt() - 0.5).abs() < 1e-5);
        for k in 4..8 {
            for id in ring(k) {
                let d = sub(way(id, id + 4), first);
                assert!(dot(d, d).sqrt() < 1e-5, "{how:?} {id}");
            }
        }
    }
    let twisted = bent(&was, Bend::Twist, 1, 90.0, 0.25, 0.5);
    assert_eq!(twisted.points[&33].at, [1.0, 4.0, 1.0]);
}

#[test]
fn an_amount_that_changes_nothing_leaves_the_mesh_to_the_bit() {
    let was = column(4.0, 2);
    for (how, amount) in [
        (Bend::Twist, 0.0),
        (Bend::Bend, 0.0),
        (Bend::Taper, 1.0),
        (Bend::Stretch, 1.0),
    ] {
        assert_eq!(bent(&was, how, 1, amount, 0.0, 1.0), was);
    }
}

#[test]
fn a_bend_past_its_own_middle_says_so_and_turns_the_normals_with_the_faces() {
    // An arc of radius 0.64 for a column 1 wide on either side.
    let was = column(2.0, 8);
    let (mesh, notes) = same(&was, |m| deform(m, Bend::Bend, 1, 180.0, 0.0, 1.0));
    assert!(
        notes.len() == 1 && notes[0].contains("18 points lie"),
        "{notes:?}"
    );
    // A side that lies past the middle as a whole is turned over, and its normals with it. (One that lies across the
    // middle is folded over itself, and has no side to look to.)
    let mut past = 0;
    for face in mesh.faces.values() {
        if !face
            .corners
            .iter()
            .all(|c| was.points[&c.point].at[2] > 0.0)
        {
            continue;
        }
        past += 1;
        let n = area_normal(&positions(&mesh, face, None));
        for c in &face.corners {
            assert!(dot(n, c.normal.map(f64::from)) > 0.0);
        }
    }
    assert_eq!(past, 8);
}

#[test]
fn bones_and_vertex_frames_go_along() {
    let was = boned(column(4.0, 4));
    let mesh = bent(&was, Bend::Bend, 1, 90.0, 0.0, 1.0);
    for (id, p) in &mesh.points {
        assert_eq!(p.skin, was.points[id].skin);
    }

    // A frame that is the mesh itself stays the mesh; one that is moved along goes through the same map.
    let mut was = column(4.0, 4);
    was.frame_keys = vec![3, 9];
    for p in was.points.values_mut() {
        p.frames = vec![p.at, [p.at[0], p.at[1] + 1.0, p.at[2]]];
    }
    for c in was.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.frame_normals = vec![c.normal; 2];
    }
    let mesh = bent(&was, Bend::Twist, 1, 90.0, 0.0, 1.0);
    for p in mesh.points.values() {
        assert_eq!(p.frames[0], p.at);
    }
    for c in mesh.faces.values().flat_map(|f| &f.corners) {
        assert_eq!(c.frame_normals[0], c.normal);
    }
    // Lifted by 1 of 4, the frame's lowest ring lies where the mesh's second does, and its highest rides past the end.
    assert_eq!(mesh.points[&0].frames[1], mesh.points[&4].at);
    assert_eq!(mesh.points[&17].frames[1], [1.0, 5.0, 1.0]);
}

#[test]
fn parts_that_hang_together_nowhere_are_bent_as_one() {
    let mut mesh = column(4.0, 2);
    let first = add_point(&mut mesh, [5.0, 4.0, 0.0]);
    add_point(&mut mesh, [6.0, 4.0, 0.0]);
    add_point(&mut mesh, [5.0, 4.0, 1.0]);
    add_face(&mut mesh, &[first, first + 2, first + 1]);
    let mesh = bent(&mesh, Bend::Twist, 1, 90.0, 0.0, 1.0);
    // About the axis through the origin, so what lies off it swings round.
    assert_eq!(mesh.points[&first].at, [0.0, 4.0, -5.0]);
}

/// Refused with each of these words, the mesh as it was.
fn refused(mesh: &EditMesh, words: &[&str], make: impl Fn(&mut EditMesh) -> Result<Vec<String>>) {
    let mut copy = mesh.clone();
    let said = make(&mut copy).unwrap_err().to_string();
    for word in words {
        assert!(said.contains(word), "{word:?} is not in: {said}");
    }
    // A position that is no number is not equal to itself.
    assert_eq!(format!("{copy:?}"), format!("{mesh:?}"));
}

#[test]
fn a_deform_that_cannot_be_is_refused() {
    let mesh = column(4.0, 2);
    let no = |words: &[&str], how, axis, amount, from, to| {
        refused(&mesh, words, |m| deform(m, how, axis, amount, from, to));
    };
    no(&["axis", "not 3"], Bend::Twist, 3, 1.0, 0.0, 1.0);
    for (from, to) in [
        (-0.1, 1.0),
        (0.0, 1.1),
        (0.5, 0.5),
        (0.7, 0.2),
        (f32::NAN, 1.0),
        (0.0, f32::NAN),
    ] {
        no(&["from 0 to 1"], Bend::Twist, 1, 1.0, from, to);
    }
    for amount in [f32::NAN, f32::INFINITY] {
        no(&["must be a number"], Bend::Twist, 1, amount, 0.0, 1.0);
    }
    for amount in [0.0, -2.0] {
        no(&["taper", "above 0"], Bend::Taper, 1, amount, 0.0, 1.0);
        no(&["stretch", "above 0"], Bend::Stretch, 1, amount, 0.0, 1.0);
    }
    for amount in [360.5, -361.0] {
        no(
            &["360", &amount.to_string()],
            Bend::Bend,
            1,
            amount,
            0.0,
            1.0,
        );
    }
    // As far as it may go: once round.
    bent(&column(16.0, 32), Bend::Bend, 1, 360.0, 0.0, 1.0);
    no(&["too large"], Bend::Stretch, 1, f32::MAX, 0.0, 1.0);
    refused(&sheet(2.0, 2), &["no extent along y"], |m| {
        deform(m, Bend::Twist, 1, 10.0, 0.0, 1.0)
    });
    refused(&EditMesh::new(Kind::Item), &["no extent"], |m| {
        deform(m, Bend::Twist, 1, 10.0, 0.0, 1.0)
    });
}

/// The least distance from `p` to a triangle of `onto`, each asked in turn.
fn away(onto: &Tree, p: [f32; 3]) -> f64 {
    (onto.triangles.iter())
        .map(|t| t.nearest(p.map(f64::from)).0)
        .fold(f64::INFINITY, f64::min)
        .sqrt()
}

#[test]
fn a_sheet_wrapped_onto_a_ball_lies_on_it_at_the_offset() {
    let mut was = sheet(3.0, 12);
    was.points.values_mut().for_each(|p| p.at[1] = 3.0);
    let onto = ball(2.0);
    let tree = Tree::new(&onto);
    for offset in [0.0, 0.25] {
        let (mesh, notes) = same(&was, |m| shrinkwrap(m, &onto, offset, 0.0));
        assert_eq!(
            notes,
            ["169 points were brought to the surface, and none stayed out of reach"]
        );
        for p in mesh.points.values() {
            assert!((away(&tree, p.at) - f64::from(offset)).abs() < 1e-5);
            // The ball is made of flat faces, which lie within 0.013 of the round one.
            let r = p.at.map(f64::from);
            assert!((dot(r, r).sqrt() - 2.0 - f64::from(offset)).abs() < 0.014);
        }
        assert!(follows(&was, &mesh) > 0.999_999);
        assert!(
            mesh.faces
                .values()
                .flat_map(|f| &f.corners)
                .all(|c| c.normal[1] > 0.0)
        );
    }
}

#[test]
fn a_point_out_of_reach_stays_and_what_did_not_move_keeps_its_normals() {
    let was = column(4.0, 4);
    // A floor under it at -1: the ring at 0 is 1 away and the one at 1 is 2 away.
    let mut floor = sheet(10.0, 1);
    floor.points.values_mut().for_each(|p| p.at[1] = -1.0);
    let (mesh, notes) = same(&was, |m| shrinkwrap(m, &floor, 0.5, 1.0));
    assert_eq!(
        notes,
        [
            "4 points were brought to the surface, and 16 stayed out of reach, farther from it than 1"
        ]
    );
    for (id, p) in &mesh.points {
        let mut at = was.points[id].at;
        if *id < 4 {
            at[1] = -0.5;
        }
        assert_eq!(p.at, at);
    }
    for id in 5..18 {
        assert_eq!(mesh.faces[&id], was.faces[&id]);
    }
}

#[test]
fn hard_edges_stay_hard_and_smooth_ones_smooth() {
    let onto = ball(1.0);
    let normals = |mesh: &EditMesh, id: PointId| {
        let all: BTreeSet<[u32; 3]> = (mesh.faces.values().flat_map(|f| &f.corners))
            .filter(|c| c.point == id)
            .map(|c| c.normal.map(f32::to_bits))
            .collect();
        all.len()
    };
    let mut box_ = column(4.0, 4);
    box_.points.values_mut().for_each(|p| p.at[1] -= 2.0);
    for mesh in [box_, rod()] {
        let (now, _) = same(&mesh, |m| shrinkwrap(m, &onto, 0.1, 0.0));
        for id in mesh.points.keys() {
            assert_eq!(normals(&now, *id), normals(&mesh, *id), "point {id}");
        }
    }
}

#[test]
fn of_triangles_equally_near_the_lowest_face_wins_and_then_the_earlier_of_its_fan() {
    // A roof: face 0 looks to -x, face 1 to +x, and the ridge lies along z at y = 1.
    let mut roof = EditMesh::new(Kind::Item);
    for at in [
        [0.0, 1.0, -9.0],
        [0.0, 1.0, 9.0],
        [-9.0, -8.0, 9.0],
        [-9.0, -8.0, -9.0],
        [9.0, -8.0, 9.0],
        [9.0, -8.0, -9.0],
    ] {
        add_point(&mut roof, at);
    }
    add_face(&mut roof, &[0, 3, 2, 1]);
    add_face(&mut roof, &[0, 1, 4, 5]);
    let mut swapped = EditMesh::new(Kind::Item);
    swapped.points = roof.points.clone();
    for id in [1, 0] {
        swapped.add_face(roof.faces[&id].clone()).unwrap();
    }
    let mut over = sheet(1.0, 1);
    for (p, z) in over.points.values_mut().zip([0.1, 0.37, 2.3, 5.9]) {
        p.at = [0.0, 3.0 + z, z];
    }
    let lean = 0.5f32.sqrt();
    for (onto, side) in [(&roof, -1.0), (&swapped, 1.0)] {
        let mut mesh = over.clone();
        shrinkwrap(&mut mesh, onto, 1.0, 0.0).unwrap();
        for (p, was) in mesh.points.values().zip(over.points.values()) {
            assert!(
                near(p.at, [side * lean, 1.0 + lean, was.at[2]]),
                "{:?}",
                p.at
            );
        }
    }

    // One face folded along its first diagonal, which both of its triangles lie at.
    let mut folded = EditMesh::new(Kind::Item);
    for at in [
        [0.0, 1.0, -9.0],
        [-9.0, -8.0, 0.0],
        [0.0, 1.0, 9.0],
        [9.0, -8.0, 0.0],
    ] {
        add_point(&mut folded, at);
    }
    add_face(&mut folded, &[0, 1, 2, 3]);
    let mut mesh = over.clone();
    shrinkwrap(&mut mesh, &folded, 1.0, 0.0).unwrap();
    assert!(
        mesh.points
            .values()
            .all(|p| near([p.at[0], p.at[1], 0.0], [-lean, 1.0 + lean, 0.0]))
    );
}

#[test]
fn a_wrapped_mesh_keeps_its_bones_and_its_side_part_by_part() {
    let onto = ball(1.0);
    let was = boned(column(2.0, 2));
    let (mesh, _) = same(&was, |m| shrinkwrap(m, &onto, 0.0, 0.0));
    for (id, p) in &mesh.points {
        assert_eq!(p.skin, was.points[id].skin);
    }

    // Two sheets over the ball that hang together nowhere, one of them inside out: both still look up.
    let mut two = sheet(1.0, 4);
    two.points.values_mut().for_each(|p| p.at[1] = 2.0);
    let count = two.points.len() as u32;
    for p in two.points.clone().into_values() {
        two.add_point(p).unwrap();
    }
    for mut face in two.faces.clone().into_values() {
        face.corners.iter_mut().for_each(|c| c.point += count);
        face.corners[1..].reverse();
        two.add_face(face).unwrap();
    }
    let (now, _) = same(&two, |m| shrinkwrap(m, &onto, 0.1, 0.0));
    for c in now.faces.values().flat_map(|f| &f.corners) {
        assert!(c.normal[1] > 0.7, "{:?}", c.normal);
    }
    let whole = mirrored(two);
    let (now, _) = same(&whole, |m| shrinkwrap(m, &onto, 0.1, 0.0));
    assert!(
        now.faces
            .values()
            .flat_map(|f| &f.corners)
            .all(|c| c.normal[1] > 0.7)
    );
}

#[test]
fn faces_pressed_to_a_line_keep_their_normals_with_a_note() {
    // A column's side straight above a floor is pressed flat onto it.
    let was = column(4.0, 1);
    let mut floor = sheet(10.0, 1);
    floor.points.values_mut().for_each(|p| p.at[1] = -1.0);
    let (mesh, notes) = same(&was, |m| shrinkwrap(m, &floor, 0.0, 0.0));
    assert!(
        notes.len() == 2 && notes[1].contains("8 points keep"),
        "{notes:?}"
    );
    for id in 1..5 {
        assert_eq!(
            mesh.faces[&id].corners[0].normal,
            was.faces[&id].corners[0].normal
        );
    }
}

#[test]
fn a_shrinkwrap_that_cannot_be_is_refused() {
    let (mesh, onto) = (sheet(2.0, 2), ball(1.0));
    for offset in [f32::NAN, f32::INFINITY] {
        refused(&mesh, &["offset", "number"], |m| {
            shrinkwrap(m, &onto, offset, 0.0)
        });
    }
    for reach in [-0.5, f32::NAN, f32::INFINITY] {
        refused(&mesh, &["reach", "0 or above"], |m| {
            shrinkwrap(m, &onto, 0.0, reach)
        });
    }
    let empty = EditMesh::new(Kind::Item);
    refused(&mesh, &["no faces"], |m| shrinkwrap(m, &empty, 0.0, 0.0));
    let mut line = sheet(2.0, 1);
    line.points.values_mut().for_each(|p| p.at[2] = 0.0);
    refused(&mesh, &["area"], |m| shrinkwrap(m, &line, 0.0, 0.0));
    let framed = taken(Kind::Item, &square());
    refused(&framed, &["1 vertex frame", "every frame"], |m| {
        shrinkwrap(m, &onto, 0.0, 0.0)
    });
    refused(&mesh, &["too large"], |m| {
        let mut far = sheet(1.0, 1);
        far.points.values_mut().for_each(|p| p.at[1] = f32::MAX);
        shrinkwrap(m, &far, f32::MAX, 0.0)
    });

    // A position that is no number has no nearest place: the point stays, and a note says so.
    let mut broken = sheet(2.0, 2);
    broken.points.get_mut(&4).unwrap().at[0] = f32::NAN;
    let notes = shrinkwrap(&mut broken, &onto, 0.0, 0.0).unwrap();
    assert!(
        notes[0].starts_with("8 points") && notes[1].starts_with("1 point has"),
        "{notes:?}"
    );
    assert!(broken.points[&4].at[0].is_nan());
    deform(&mut broken, Bend::Twist, 0, 45.0, 0.0, 1.0).unwrap();
}

#[test]
fn twenty_thousand_points_are_wrapped_onto_twenty_thousand_triangles_in_good_time() {
    let mut onto = sheet(20.0, 100);
    for p in onto.points.values_mut() {
        p.at[1] = (p.at[0] * 1.3).sin() * (p.at[2] * 0.9).cos();
    }
    let mut mesh = sheet(18.0, 128);
    mesh.points.values_mut().for_each(|p| p.at[1] = 2.0);
    // The largest sheet holds 16,641 points: a second one makes up the rest.
    for p in sheet(15.0, 60).points.into_values() {
        mesh.add_point(p).unwrap();
    }
    assert_eq!((mesh.points.len(), onto.triangles()), (20_362, 20_000));
    let start = std::time::Instant::now();
    shrinkwrap(&mut mesh, &onto, 0.05, 0.0).unwrap();
    let took = start.elapsed();
    println!("20,362 points onto 20,000 triangles in {took:?}");
    assert!(took.as_secs() < 10, "{took:?}");
    // The same places as asking every triangle gives, for some of them.
    let mut plain = sheet(18.0, 12);
    plain.points.values_mut().for_each(|p| p.at[1] = 2.0);
    let tree = Tree::new(&onto);
    for p in plain.points.values() {
        let at = p.at.map(f64::from);
        assert!((tree.nearest(at).unwrap().1 - away(&tree, p.at)).abs() < 1e-7);
    }
}
