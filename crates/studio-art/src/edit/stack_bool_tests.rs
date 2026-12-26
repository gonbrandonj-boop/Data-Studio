//! Two closed meshes made one ([`super`]): every result is a closed surface of the volume it must have, or a refusal
//! in words that changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Instant;

use super::super::Skin;
use super::super::file::{bake, take};
use super::*;
use crate::scene::prim::{Prim, make, seed};

const ALL: [How; 3] = [How::Union, How::Difference, How::Intersect];

type Turn = [[f64; 3]; 3];
const STRAIGHT: Turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn shape(prim: Prim) -> EditMesh {
    EditMesh::clone(make(&prim).unwrap().mesh.as_ref().unwrap())
}

fn cube(size: [f32; 3]) -> EditMesh {
    shape(Prim::Box { size })
}

fn ball(radius: f32, around: u32, rings: u32) -> EditMesh {
    shape(Prim::Sphere {
        radius,
        around,
        rings,
    })
}

fn rod(radius: f32, height: f32, sides: u32) -> EditMesh {
    shape(Prim::Cylinder {
        radius,
        height,
        sides,
        ends: true,
    })
}

/// The mesh through a matrix and moved, its normals through the turn alone.
fn placed(mut mesh: EditMesh, turn: Turn, scale: [f64; 3], by: [f64; 3]) -> EditMesh {
    let through = |v: [f64; 3]| turn.map(|row| dot(row, v));
    for point in mesh.points.values_mut() {
        let p = [0, 1, 2].map(|k| f64::from(point.at[k]) * scale[k]);
        let p = through(p);
        point.at = [0, 1, 2].map(|k| (p[k] + by[k]) as f32);
    }
    for corner in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        let n = [0, 1, 2].map(|k| f64::from(corner.normal[k]) / scale[k]);
        corner.normal = unit(through(n)).unwrap();
    }
    mesh
}

fn moved(mesh: EditMesh, by: [f64; 3]) -> EditMesh {
    placed(mesh, STRAIGHT, [1.0; 3], by)
}

/// A turn about each axis after the other.
fn turned_by(x: f64, y: f64, z: f64) -> Turn {
    let times = |a: Turn, b: Turn| -> Turn {
        a.map(|row| [0, 1, 2].map(|k| (0..3).map(|i| row[i] * b[i][k]).sum()))
    };
    let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    let rx = [[1.0, 0.0, 0.0], [0.0, cx, -sx], [0.0, sx, cx]];
    let ry = [[cy, 0.0, sy], [0.0, 1.0, 0.0], [-sy, 0.0, cy]];
    let rz = [[cz, -sz, 0.0], [sz, cz, 0.0], [0.0, 0.0, 1.0]];
    times(rz, times(ry, rx))
}

fn flipped(mut mesh: EditMesh) -> EditMesh {
    for face in mesh.faces.values_mut() {
        face.corners.reverse();
        for corner in &mut face.corners {
            corner.normal = corner.normal.map(|v| -v);
        }
    }
    mesh
}

fn volume(mesh: &EditMesh) -> f64 {
    measure(mesh).0
}

fn found(mesh: &EditMesh, kind: FindingKind) -> usize {
    (check::report(mesh).findings.iter())
        .find(|f| f.kind == kind)
        .map_or(0, |f| f.count)
}

/// How many handles and hollows: points less edges plus faces, which is 2 for a ball and 0 for a ring.
fn euler(mesh: &EditMesh) -> i64 {
    mesh.points.len() as i64 - topo::edges(mesh).len() as i64 + mesh.faces.len() as i64
}

fn told(mesh: &EditMesh) {
    for (id, face) in &mesh.faces {
        let ring: Vec<_> = (face.corners.iter())
            .map(|c| (c.point, mesh.points[&c.point].at))
            .collect();
        println!("  face {id}: n {:?} {ring:?}", face.corners[0].normal);
    }
}

/// The result, after what every result must be: closed, wound outward, no face without area, none folded, the same
/// when made again, and the same triangles when baked and read back.
fn made(name: &str, a: &EditMesh, b: &EditMesh, how: How) -> (EditMesh, Vec<String>) {
    let (mut mesh, mut again) = (a.clone(), a.clone());
    let notes = boolean(&mut mesh, b, how).unwrap_or_else(|e| panic!("{name} {how:?}: {e}"));
    assert_eq!(boolean(&mut again, b, how).unwrap(), notes);
    assert_eq!(again, mesh, "{name} {how:?}");
    mesh.check().unwrap();
    for kind in [
        FindingKind::OpenEdges,
        FindingKind::ForkedEdges,
        FindingKind::WoundAgainst,
        FindingKind::NoArea,
        FindingKind::RepeatedPoints,
        FindingKind::FoldedFaces,
        FindingKind::UnusedPoints,
        FindingKind::NormalsAgainst,
        FindingKind::PointNumbers,
        FindingKind::CornerNumbers,
    ] {
        if found(&mesh, kind) > 0 {
            told(&mesh);
        }
        assert_eq!(found(&mesh, kind), 0, "{name} {how:?}: {kind:?}");
    }
    for corner in mesh.faces.values().flat_map(|f| &f.corners) {
        let long = corner.normal.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((long - 1.0).abs() < 1e-4, "{name} {how:?}: {long}");
    }
    let (one, two) = (
        bake(&mut mesh.clone(), &seed()).unwrap(),
        bake(&mut again, &seed()).unwrap(),
    );
    assert_eq!(one.bytes, two.bytes, "{name} {how:?}");
    let back = take(Kind::Item, &one.bytes).unwrap();
    assert_eq!(back.triangles(), mesh.triangles(), "{name} {how:?}");
    assert!((volume(&back) - volume(&mesh)).abs() <= 1e-9 * volume(&mesh).abs());
    (mesh, notes)
}

/// [`made`], of a volume.
fn gives(name: &str, a: &EditMesh, b: &EditMesh, how: How, wants: f64) -> EditMesh {
    let mesh = made(name, a, b, how).0;
    let has = volume(&mesh);
    let off = (has - wants).abs() / wants.abs();
    println!(
        "{name} | {how:?} | {} faces, {} triangles | {has:.6} of {wants:.6}, off {off:.1e}",
        mesh.faces.len(),
        mesh.triangles()
    );
    assert!(off < 1e-4, "{name} {how:?}: {has} for {wants}");
    mesh
}

/// All three of two meshes whose shared volume is known.
fn all(name: &str, a: &EditMesh, b: &EditMesh, shared: f64) -> [EditMesh; 3] {
    let (va, vb) = (volume(a), volume(b));
    [
        gives(name, a, b, How::Union, va + vb - shared),
        gives(name, a, b, How::Difference, va - shared),
        gives(name, a, b, How::Intersect, shared),
    ]
}

/// All three, held against each other where the shared volume is not known beforehand.
fn agree(name: &str, a: &EditMesh, b: &EditMesh) -> f64 {
    let shared = volume(&made(name, a, b, How::Intersect).0);
    all(name, a, b, shared);
    gives(name, b, a, How::Difference, volume(b) - shared);
    shared
}

fn refused(a: &EditMesh, b: &EditMesh, how: How, says: &[&str]) {
    let mut copy = a.clone();
    let said = boolean(&mut copy, b, how).unwrap_err().to_string();
    for part in says {
        assert!(said.contains(part), "{said:?} does not say {part:?}");
    }
    // As words: a number that is no number equals nothing, itself neither.
    assert_eq!(
        format!("{copy:?}"),
        format!("{a:?}"),
        "a refusal changes nothing: {said}"
    );
}

#[test]
fn wide_numbers_are_exact() {
    let big = (1i128 << 120) + 12345;
    let square = wide(big, big);
    assert_eq!(square.plus(wide(-big, big)).sign(), 0);
    assert_eq!(square.plus(wide(-big, big + 1)).sign(), -1);
    assert_eq!(wide(big + 1, big).plus(wide(-big, big)).sign(), 1);
    let cube = square.times(-big);
    assert_eq!(cube.sign(), -1);
    assert_eq!(cube.plus(square.times(big)).sign(), 0);
    assert_eq!(cube.plus(square.times(big)).plus(Wide::of(1)).sign(), 1);
}

#[test]
fn two_boxes_that_overlap() {
    let (a, b) = (cube([1.0; 3]), moved(cube([1.0; 3]), [0.3, 0.4, 0.45]));
    let [union, difference, intersect] = all("boxes", &a, &b, 0.7 * 0.6 * 0.55);
    // Three sides of each box are whole and three have a corner cut out; what they share is a box.
    assert_eq!(intersect.faces.len(), 6);
    assert_eq!(
        (euler(&union), euler(&difference), euler(&intersect)),
        (2, 2, 2)
    );
    assert!(union.faces.len() <= 24, "{} faces", union.faces.len());
    // The sides no cut reached are the faces they were.
    let same = (a.faces.iter())
        .filter(|(id, f)| union.faces.get(id) == Some(f))
        .count();
    assert_eq!(same, 3);
}

#[test]
fn a_cut_face_keeps_its_picture_and_its_edge_is_hard() {
    let (a, b) = (cube([2.0; 3]), moved(cube([1.0; 3]), [1.0, 0.2, 0.1]));
    let (mesh, notes) = made("picture", &a, &b, How::Difference);
    assert!(notes.iter().any(|n| n.contains("picture")), "{notes:?}");
    let mut walls = 0;
    for corner in mesh.faces.values().flat_map(|f| &f.corners) {
        let at = mesh.points[&corner.point].at;
        let n = corner.normal;
        // The side x = 1 of the large box: its U runs along Y and its V down along Z.
        if n == [1.0, 0.0, 0.0] && at[0] == 1.0 {
            let wants = [(at[1] + 1.0) / 2.0, (1.0 - at[2]) / 2.0];
            for k in 0..2 {
                assert!((corner.uv[k] - wants[k]).abs() < 1e-6, "{corner:?} {at:?}");
            }
        }
        // The walls of the cut look into the hole, away from the middle of the box taken out.
        if at[0] < 1.0 && at[0] > -1.0 {
            let from = [at[0] - 1.0, at[1] - 0.2, at[2] - 0.1];
            let away: f32 = (0..3).map(|k| from[k] * n[k]).sum();
            assert!(away < 0.0, "{corner:?} {at:?}");
            walls += 1;
        }
    }
    assert!(walls > 0);
}

#[test]
fn a_box_and_a_ball() {
    let a = cube([2.0; 3]);
    // Through one side.
    let b = moved(ball(0.7, 24, 12), [1.0, 0.13, -0.21]);
    let shared = agree("box and ball in a side", &a, &b);
    assert!(shared > 0.4 * volume(&b) && shared < 0.6 * volume(&b));
    // Around a corner: eight equal parts, each a corner's share, cut along the ball's own edges.
    let b = moved(ball(0.7, 24, 12), [1.0, 1.0, 1.0]);
    all("box and ball at a corner", &a, &b, volume(&b) / 8.0);
    // Wider than the box: out of every side.
    let b = ball(1.3, 32, 16);
    agree("ball out of every side", &a, &b);
}

#[test]
fn a_hole_drilled_through() {
    let a = cube([2.0; 3]);
    for (name, b) in [
        ("rod upright", moved(rod(0.5, 3.0, 24), [0.1, 0.0, 0.2])),
        (
            "rod aslant",
            placed(
                rod(0.4, 5.0, 24),
                turned_by(0.4, 0.2, 0.5),
                [1.0; 3],
                [0.0; 3],
            ),
        ),
    ] {
        agree(name, &a, &b);
        let holed = made(name, &a, &b, How::Difference).0;
        // A face with a hole in it is several faces, so a ring's count comes out as it should.
        assert_eq!(euler(&holed), 0, "{name}: one hole through");
    }
    let b = moved(rod(0.5, 3.0, 24), [0.1, 0.0, 0.2]);
    all("rod upright", &a, &b, volume(&b) * 2.0 / 3.0);
}

#[test]
fn faces_in_one_plane() {
    let a = cube([1.0; 3]);
    let half = [0.5, 1.0, 0.25];
    // Side by side: they touch over a part of a face, over a whole face, along an edge, at a corner.
    for (name, by, size) in [
        ("part of a face", [1.0, 0.3, 0.2], [1.0; 3]),
        ("a whole face", [1.0, 0.0, 0.0], [1.0; 3]),
        ("a face within a face", [0.75, 0.0, 0.1], [0.5, 0.5, 0.5]),
        ("along an edge", [1.0, 1.0, 0.0], [1.0; 3]),
        ("along part of an edge", [1.0, 1.0, 0.4], [1.0; 3]),
        ("at a corner", [1.0, 1.0, 1.0], [1.0; 3]),
    ] {
        let b = moved(cube(size), by);
        let whole = volume(&a) + volume(&b);
        gives(name, &a, &b, How::Union, whole);
        gives(name, &a, &b, How::Difference, volume(&a));
        refused(&a, &b, How::Intersect, &["nothing would be left"]);
    }
    // Overlapping, with sides in one plane.
    for (name, by, size, shared) in [
        ("one side flush", [0.5, 0.3, 0.0], [1.0; 3], 0.5 * 0.7),
        ("two sides flush", [0.5, 0.0, 0.0], [1.0; 3], 0.5),
        (
            "flush from within",
            [0.25, 0.0, 0.1],
            half.map(|v| v / 2.0),
            0.015_625,
        ),
        ("a slot", [0.0, 0.25, 0.0], [0.5, 0.5, 1.0], 0.25),
        ("a post through", [0.0; 3], [0.5, 1.0, 0.5], 0.25),
        ("an edge on a diagonal", [0.5, 0.5, 0.0], [1.0; 3], 0.25),
    ] {
        let b = moved(cube(size), by);
        all(name, &a, &b, shared);
    }
    let union = made(
        "whole",
        &a,
        &moved(cube([1.0; 3]), [1.0, 0.0, 0.0]),
        How::Union,
    )
    .0;
    assert_eq!(euler(&union), 2);
    // The same mesh twice.
    let b = cube([1.0; 3]);
    gives("twice the same", &a, &b, How::Union, 1.0);
    gives("twice the same", &a, &b, How::Intersect, 1.0);
    refused(&a, &b, How::Difference, &["nothing would be left"]);
    let (a, b) = (ball(1.0, 16, 8), ball(1.0, 16, 8));
    gives("twice the same ball", &a, &b, How::Union, volume(&a));
    refused(&a, &b, How::Difference, &["nothing would be left"]);
}

#[test]
fn flush_faces_that_were_turned() {
    // The numbers of a turned face are rounded, so what was one plane is one no more: it is taken as one all the same.
    for (x, y, z) in [(0.3, 0.5, 0.7), (1.1, -0.4, 2.0), (0.0, 0.6, 0.0)] {
        let turn = turned_by(x, y, z);
        let far = [3.0, -2.0, 5.0];
        let put = |size: [f32; 3], by: [f64; 3]| placed(moved(cube(size), by), turn, [1.0; 3], far);
        let a = put([1.0; 3], [0.0; 3]);
        let b = put([1.0; 3], [1.0, 0.3, 0.2]);
        let union = gives("turned, side by side", &a, &b, How::Union, 2.0);
        assert_eq!(euler(&union), 2);
        refused(&a, &b, How::Intersect, &["nothing would be left"]);
        let b = put([0.5, 0.5, 1.0], [0.0, 0.25, 0.0]);
        let [_, slot, _] = all("turned, a slot", &a, &b, 0.25);
        assert_eq!(euler(&slot), 2, "no sheet is left over the slot");
        let b = put([0.5, 1.0, 0.5], [0.0; 3]);
        let [_, holed, _] = all("turned, a post through", &a, &b, 0.25);
        assert_eq!(euler(&holed), 0);
    }
}

#[test]
fn a_rod_flush_with_a_rod() {
    let (a, b) = (rod(0.5, 2.0, 16), moved(rod(0.5, 1.0, 16), [0.0, 1.0, 0.0]));
    all("rods on one axis", &a, &b, volume(&a) / 4.0);
    let b = rod(0.5, 1.0, 16);
    all("a rod's middle", &a, &b, volume(&a) / 2.0);
    let turn = turned_by(0.4, 0.9, -0.3);
    let (a, b) = (
        placed(a, turn, [1.0; 3], [0.0; 3]),
        placed(
            moved(rod(0.5, 1.0, 16), [0.0, 1.0, 0.0]),
            turn,
            [1.0; 3],
            [0.0; 3],
        ),
    );
    let [_, less, _] = all("turned rods", &a, &b, volume(&b) / 2.0);
    assert_eq!(euler(&less), 2, "no sheet is left around the end cut off");
}

#[test]
fn flush_with_two_slanted_sides() {
    // A prism of three sides, and a smaller one in its corner: two planes that no grid has both along its axes.
    let small = |sides: u32, by: f64, height: f64| {
        let corner = rod(1.0, 1.0, sides);
        let at = corner.points[&0].at.map(f64::from);
        placed(
            corner,
            STRAIGHT,
            [by, height, by],
            [at[0] * (1.0 - by), 0.0, at[2] * (1.0 - by)],
        )
    };
    let (mut sheets, mut odd, mut made_all) = (0, 0, 0);
    for i in 0..40 {
        let i = f64::from(i);
        let turn = turned_by(i * 0.37, i * 0.59, i * 0.83);
        let put = |mesh: EditMesh| placed(mesh, turn, [1.0; 3], [0.7, 0.1, -0.4]);
        for sides in [3, 5, 6] {
            let a = put(small(sides, 1.0, 1.0));
            let whole = volume(&a);
            for height in [0.5, 1.0, 2.0] {
                let by = 0.37;
                let b = put(small(sides, by, height));
                let shared = whole * by * by * f64::min(height, 1.0);
                for (how, wants) in [
                    (How::Union, whole + volume(&b) - shared),
                    (How::Difference, whole - shared),
                    (How::Intersect, shared),
                ] {
                    let name = format!("corner, turn {i}, {sides} sides, height {height}");
                    let (mesh, notes) = made(&name, &a, &b, how);
                    assert!(
                        (volume(&mesh) - wants).abs() < 1e-4 * wants,
                        "{name} {how:?}"
                    );
                    made_all += 1;
                    let said = notes.iter().any(|n| n.contains("a sheet thinner"));
                    sheets += usize::from(said);
                    odd += usize::from(euler(&mesh) != 2);
                    if said || euler(&mesh) != 2 {
                        println!("{name} {how:?}: euler {} {notes:?}", euler(&mesh));
                        told(&mesh);
                    }
                }
            }
        }
    }
    println!("{made_all} flush with two sides: {sheets} with a sheet, {odd} of another shape");
    assert_eq!((sheets, odd), (0, 0));
}

#[test]
fn a_block_set_against_a_slanted_side() {
    // Two neighbours round a prism of six sides, each touching a side the grid's axes do not stand on, then the
    // same blocks cut out of the whole again.
    for i in 0..40 {
        let i = f64::from(i);
        let turn = turned_by(i * 0.41, i * 0.67, i * 0.29);
        let put = |mesh: EditMesh| placed(mesh, turn, [1.0; 3], [-0.3, 0.8, 0.2]);
        let deep = 3f64.sqrt() / 2.0;
        let block = |side: f64| {
            let about = turned_by(0.0, (side + 0.5) * std::f64::consts::PI / 3.0, 0.0);
            let out = moved(cube([0.5, 0.6, 0.4]), [0.0, 0.1, deep + 0.2]);
            put(placed(out, about, [1.0; 3], [0.0; 3]))
        };
        let core = put(rod(1.0, 1.0, 6));
        let mut whole = core.clone();
        let mut wants = volume(&core);
        for side in [0.0, 1.0, 2.0] {
            let b = block(side);
            wants += volume(&b);
            let name = format!("block, turn {i}, side {side}");
            refused(&core, &b, How::Intersect, &["nothing would be left"]);
            whole = made(&name, &whole, &b, How::Union).0;
            assert!((volume(&whole) - wants).abs() < 1e-4 * wants, "{name}");
            assert_eq!(euler(&whole), 2, "{name}");
        }
        for side in [0.0, 1.0, 2.0] {
            let b = block(side);
            wants -= volume(&b);
            let name = format!("block off, turn {i}, side {side}");
            whole = made(&name, &whole, &b, How::Difference).0;
            assert!((volume(&whole) - wants).abs() < 1e-4 * wants, "{name}");
            assert_eq!(euler(&whole), 2, "{name}");
        }
    }
}

/// A closed slab one high whose top and bottom are `n` by `n` squares.
fn slab(n: u32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for y in [0.0, 1.0] {
        for j in 0..=n {
            for i in 0..=n {
                let at = [i as f32 / n as f32 * 3.0, y, j as f32 / n as f32 * 3.0];
                mesh.add_point(Point {
                    at,
                    skin: None,
                    frames: Vec::new(),
                })
                .unwrap();
            }
        }
    }
    let w = n + 1;
    let id = |i: u32, j: u32, top: u32| top * w * w + j * w + i;
    let mut faces = Vec::new();
    for j in 0..n {
        for i in 0..n {
            faces.push([
                id(i, j, 1),
                id(i, j + 1, 1),
                id(i + 1, j + 1, 1),
                id(i + 1, j, 1),
            ]);
            faces.push([
                id(i, j, 0),
                id(i + 1, j, 0),
                id(i + 1, j + 1, 0),
                id(i, j + 1, 0),
            ]);
        }
        faces.push([id(j, 0, 0), id(j, 0, 1), id(j + 1, 0, 1), id(j + 1, 0, 0)]);
        faces.push([id(j + 1, n, 0), id(j + 1, n, 1), id(j, n, 1), id(j, n, 0)]);
        faces.push([id(0, j + 1, 0), id(0, j + 1, 1), id(0, j, 1), id(0, j, 0)]);
        faces.push([id(n, j, 0), id(n, j, 1), id(n, j + 1, 1), id(n, j + 1, 0)]);
    }
    for face in faces {
        let mut corners = face
            .map(|point| Corner {
                point,
                uv: [0.0; 2],
                normal: [0.0, 1.0, 0.0],
                frame_normals: Vec::new(),
                vertex: NO_PLACE,
            })
            .to_vec();
        topo::flat(&mesh, 1.0, &mut corners);
        mesh.add_face(Face {
            corners,
            place: NO_PLACE,
        })
        .unwrap();
    }
    mesh
}

#[test]
fn thousands_of_faces_on_one() {
    // The slab's squares all lie on one side of the box, so one triangle of the box is cut into thousands.
    let a = slab(60);
    let b = moved(cube([2.0, 1.0, 2.0]), [1.51, 1.5, 1.52]);
    let start = Instant::now();
    let mesh = gives("slab under a box", &a, &b, How::Union, 9.0 + 4.0);
    println!(
        "{} triangles: {:?} for two and their checks",
        a.triangles(),
        start.elapsed()
    );
    assert_eq!(euler(&mesh), 2);
    let b = moved(cube([2.0, 1.0, 2.0]), [1.51, 0.5, 1.52]);
    let mesh = gives(
        "slab with a box out of it",
        &a,
        &b,
        How::Difference,
        9.0 - 4.0,
    );
    assert_eq!(euler(&mesh), 0);
}

#[test]
fn apart_from_each_other() {
    let a = cube([1.0; 3]);
    let b = moved(ball(0.5, 12, 6), [5.0, 0.0, 0.0]);
    let union = gives("apart", &a, &b, How::Union, volume(&a) + volume(&b));
    assert_eq!(union.faces.len(), a.faces.len() + b.faces.len());
    let (difference, notes) = made("apart", &a, &b, How::Difference);
    assert!(difference == a && notes.is_empty());
    refused(&a, &b, How::Intersect, &["nothing would be left"]);
    // Boxes around them that meet, although they do not.
    let (a, b) = (ball(1.0, 16, 8), moved(ball(1.0, 16, 8), [1.3, 1.3, 1.3]));
    gives("nearly apart", &a, &b, How::Union, volume(&a) + volume(&b));
    let (difference, notes) = made("nearly apart", &a, &b, How::Difference);
    assert!(difference == a && notes.is_empty());
    refused(&a, &b, How::Intersect, &["nothing would be left"]);
}

#[test]
fn one_inside_the_other() {
    let (a, b) = (cube([2.0; 3]), ball(0.5, 16, 8));
    let (va, vb) = (volume(&a), volume(&b));
    assert!(gives("inside", &a, &b, How::Union, va) == a);
    let hollow = gives("inside", &a, &b, How::Difference, va - vb);
    assert_eq!(hollow.faces.len(), a.faces.len() + b.faces.len());
    assert_eq!(euler(&hollow), 4, "two surfaces");
    let inner = gives("inside", &a, &b, How::Intersect, vb);
    assert_eq!(inner.faces.len(), b.faces.len());
    // The other way round.
    gives("around", &b, &a, How::Union, va);
    assert!(gives("around", &b, &a, How::Intersect, vb) == b);
    refused(&b, &a, How::Difference, &["nothing would be left"]);
    // A hollow mesh takes a cut like any other, through both of its surfaces.
    let c = moved(cube([1.0; 3]), [0.75, 0.75, 0.75]);
    agree("hollow", &hollow, &c);
    // What is in the hollow is outside.
    let d = cube([0.2; 3]);
    gives("in the hollow", &hollow, &d, How::Union, va - vb + 0.008);
    refused(&hollow, &d, How::Intersect, &["nothing would be left"]);
}

#[test]
fn turned_scaled_and_mirrored() {
    let a = placed(
        cube([1.0; 3]),
        turned_by(0.3, 0.2, 0.9),
        [2.0, 1.0, 1.5],
        [0.4, 0.1, 0.0],
    );
    let b = placed(
        ball(0.6, 20, 10),
        turned_by(1.0, 0.0, 0.3),
        [1.0, 1.7, 0.8],
        [0.9, 0.3, 0.4],
    );
    agree("turned and scaled", &a, &b);
    // A mirrored mesh looks inward until its faces are flipped.
    let mut mirrored = b.clone();
    for point in mirrored.points.values_mut() {
        point.at[0] = -point.at[0];
    }
    for corner in mirrored.faces.values_mut().flat_map(|f| &mut f.corners) {
        // The normals as the flip will leave them.
        corner.normal = [corner.normal[0], -corner.normal[1], -corner.normal[2]];
    }
    refused(
        &a,
        &mirrored,
        How::Union,
        &["The other mesh is inside out", "Flip its faces"],
    );
    let mirrored = flipped(mirrored);
    let there = moved(mirrored, [1.2, 0.0, 0.0]);
    agree("mirrored", &a, &there);
}

#[test]
fn many_places() {
    // Boxes and balls thrown together: turned, scaled, small and large, far from the middle.
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut worst = 0f64;
    for i in 0..150 {
        let size = 10f64.powf(next() * 4.0 - 2.0);
        let middle = [next(), next(), next()].map(|v| (v - 0.5) * size * 6.0);
        let mut one = |kind: usize| {
            let mesh = match kind {
                0 => cube([1.0; 3]),
                1 => ball(0.6, 9 + kind as u32, 7),
                _ => rod(0.5, 1.2, 11),
            };
            let turn = turned_by(next() * 6.0, next() * 6.0, next() * 6.0);
            let scale = [next(), next(), next()].map(|v| (v + 0.3) * size);
            let by = [0, 1, 2].map(|k| middle[k] + (next() - 0.5) * size * 0.8);
            placed(mesh, turn, scale, by)
        };
        let (a, b) = (one(i % 3), one(i / 3 % 3));
        let (va, vb) = (volume(&a), volume(&b));
        let name = format!("place {i}");
        let mut copy = a.clone();
        let shared = match boolean(&mut copy, &b, How::Intersect) {
            Ok(_) => volume(&made(&name, &a, &b, How::Intersect).0),
            Err(e) => {
                assert!(
                    e.to_string().contains("nothing would be left"),
                    "{name}: {e}"
                );
                0.0
            }
        };
        let union = volume(&made(&name, &a, &b, How::Union).0);
        worst = worst.max((union - (va + vb - shared)).abs() / union);
        if va - shared > 1e-3 * va {
            let less = volume(&made(&name, &a, &b, How::Difference).0);
            worst = worst.max((less - (va - shared)).abs() / va);
        }
    }
    println!("150 places: volumes agree within {worst:.1e}");
    assert!(worst < 1e-5);
}

#[test]
fn a_result_is_cut_again() {
    // As a stack of modifiers does: each result is the next one's mesh.
    let mut mesh = cube([4.0, 1.0, 4.0]);
    let mut wants = 16.0;
    for i in 0..4 {
        for j in 0..4 {
            let by = [f64::from(i) - 1.5, 0.0, f64::from(j) - 1.5];
            let hole = moved(rod(0.3, 2.0, 12), by);
            wants -= volume(&hole) / 2.0;
            mesh = gives("plate", &mesh, &hole, How::Difference, wants);
        }
    }
    assert_eq!(euler(&mesh), 2 - 2 * 16, "sixteen holes");
    let a = moved(ball(1.0, 24, 12), [0.21, 0.4, 0.13]);
    agree("ball in the plate", &mesh, &a);
}

#[test]
fn what_is_not_taken() {
    let good = cube([1.0; 3]);
    let both = |bad: &EditMesh, says: &[&str]| {
        for how in ALL {
            let mut this = vec!["This mesh"];
            this.extend(says);
            refused(bad, &good, how, &this);
            let mut other = vec!["The other mesh"];
            other.extend(says);
            refused(&good, bad, how, &other);
        }
    };
    let mut bad = good.clone();
    bad.kind = Kind::Character;
    both(&bad, &["character mesh"]);

    let mut bad = good.clone();
    bad.points.get_mut(&0).unwrap().skin = Some(Skin {
        bones: [0; 3],
        weights: [1.0, 0.0, 0.0],
    });
    both(&bad, &["bone weights (1 points)"]);

    let mut bad = good.clone();
    bad.frame_keys = vec![0, 1];
    for point in bad.points.values_mut() {
        point.frames = vec![point.at; 2];
    }
    for corner in bad.faces.values_mut().flat_map(|f| &mut f.corners) {
        corner.frame_normals = vec![corner.normal; 2];
    }
    both(&bad, &["2 vertex frames"]);

    both(&EditMesh::new(Kind::Item), &["no faces"]);

    let mut bad = good.clone();
    bad.points.get_mut(&3).unwrap().at[1] = f32::NAN;
    both(&bad, &["no number at 1 points and 0 faces"]);
    let mut bad = good.clone();
    bad.faces.get_mut(&3).unwrap().corners[0].uv[1] = f32::INFINITY;
    both(&bad, &["no number at 0 points and 1 faces"]);

    let mut bad = good.clone();
    bad.faces.remove(&2);
    both(&bad, &["not closed", "4 open edges"]);

    // A face there twice: its four edges have three faces each.
    let mut bad = good.clone();
    let twice = bad.faces[&0].clone();
    bad.add_face(twice).unwrap();
    both(&bad, &["4 edges with more than two faces"]);

    let mut bad = good.clone();
    bad.faces.get_mut(&1).unwrap().corners.reverse();
    both(
        &bad,
        &["4 edges whose two faces are wound against each other"],
    );

    let mut bad = good.clone();
    for point in bad.points.values_mut() {
        point.at[2] = 0.0;
    }
    both(&bad, &["encloses no volume"]);

    both(&flipped(good.clone()), &["inside out", "Flip its faces"]);

    // Too much of it, refused before any work.
    let mut many = ball(1.0, 128, 64);
    let more = many.clone();
    while many.triangles() <= MOST_BUILT {
        many = beside(&many, &more).unwrap();
    }
    let start = Instant::now();
    refused(&good, &many, How::Union, &["400000 at most"]);
    println!("too many faces, refused in {:?}", start.elapsed());
}

#[test]
fn a_mesh_that_passes_through_itself() {
    // Two boxes in one mesh that overlap, cut where they do.
    let own = beside(&cube([1.0; 3]), &moved(cube([1.0; 3]), [0.5, 0.3, 0.2])).unwrap();
    let b = moved(ball(0.4, 12, 6), [0.5, 0.31, 0.22]);
    for how in ALL {
        let mut mesh = b.clone();
        match boolean(&mut mesh, &own, how) {
            Ok(_) => assert_eq!(found(&mesh, FindingKind::OpenEdges), 0),
            Err(e) => {
                let said = e.to_string();
                println!("through itself, {how:?}: {said}");
                assert!(said.contains("passes through itself"), "{said}");
                assert!(mesh == b);
            }
        }
    }
}

#[test]
fn two_large_meshes() {
    // 5,040 triangles each.
    let a = ball(1.0, 60, 43);
    let b = placed(
        ball(1.0, 60, 43),
        turned_by(0.7, 0.3, 0.1),
        [1.0; 3],
        [0.6, 0.2, 0.1],
    );
    println!("{} and {} triangles", a.triangles(), b.triangles());
    for how in ALL {
        let mut mesh = a.clone();
        let start = Instant::now();
        boolean(&mut mesh, &b, how).unwrap();
        println!(
            "{how:?}: {:?}, {} triangles",
            start.elapsed(),
            mesh.triangles()
        );
    }
    agree("large", &a, &b);
    // All of one on the other: every face in the plane of one of the other's.
    let mut mesh = a.clone();
    let start = Instant::now();
    boolean(&mut mesh, &a, How::Union).unwrap();
    println!("on itself: {:?}", start.elapsed());
}

#[test]
#[ignore = "half a minute: the largest meshes, timed"]
fn the_largest_meshes() {
    let time = |name: &str, a: &EditMesh, b: &EditMesh| {
        let mut mesh = a.clone();
        let start = Instant::now();
        let said = boolean(&mut mesh, b, How::Union).map_err(|e| e.to_string());
        println!(
            "{name}: {} and {} triangles, {:?}, {said:?}",
            a.triangles(),
            b.triangles(),
            start.elapsed()
        );
        said
    };
    let big = slab(200);
    time(
        "slab under a box",
        &big,
        &moved(cube([2.0, 1.0, 2.0]), [1.51, 1.5, 1.52]),
    )
    .unwrap();
    time(
        "slab on slab",
        &big,
        &moved(big.clone(), [0.013, 1.0, 0.017]),
    )
    .unwrap();
    let round = slab(150);
    let other = placed(
        round.clone(),
        turned_by(0.3, 0.5, 0.2),
        [1.0; 3],
        [0.1, 0.2, 0.3],
    );
    time("slab through slab", &round, &other).unwrap();
    // Many parts, all inside.
    let mut many = moved(cube([0.01; 3]), [0.1, 0.5, 0.1]);
    for i in 1..3000 {
        let by = [
            0.1 + f64::from(i % 60) * 0.04,
            0.5,
            0.1 + f64::from(i / 60) * 0.04,
        ];
        many = beside(&many, &moved(cube([0.01; 3]), by)).unwrap();
    }
    let said = time("many parts", &many, &round).unwrap_err();
    assert!(said.contains("too many separate parts"), "{said}");
    time("many parts in fewer faces", &many, &slab(80)).unwrap();
}
