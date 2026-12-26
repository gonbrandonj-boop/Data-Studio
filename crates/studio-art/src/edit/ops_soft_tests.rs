//! Soft editing and hard and soft edges ([`super`]).
//!
//! Every edit made here goes through [`made`], which makes it twice, once more from its written form, checks the
//! mesh, and bakes it to a file that reads back with the same triangles, points and frames.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::file::{bake, take};
use crate::edit::tests::{body_444, point_at, square, taken};
use crate::edit::{Face, Kind, Point, Skin};
use crate::scene::prim::{Prim, make};

const UP: [f32; 3] = [0.0, 0.0, 1.0];
const STILL: [[f64; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];
/// A quarter turn about Z.
const QUARTER: [[f64; 4]; 3] = [
    [0.0, -1.0, 0.0, 0.0],
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];
const EVERY: [Falloff; 5] = [
    Falloff::Smooth,
    Falloff::Linear,
    Falloff::Sharp,
    Falloff::Round,
    Falloff::Even,
];

fn add_point(mesh: &mut EditMesh, at: [f32; 3]) -> PointId {
    let (skin, frames) = (None, vec![at; mesh.frame_keys.len()]);
    mesh.add_point(Point { at, skin, frames }).unwrap()
}

/// A face through these points, its UVs where they lie in X and Y, every corner with the normal `n`. Its corners and
/// its place are numbered as if a file held them, so that a test sees when an edit takes them away.
fn add(mesh: &mut EditMesh, points: &[PointId], n: [f32; 3]) -> FaceId {
    let place = mesh.triangles() as u32;
    let first = mesh.faces.values().map(|f| f.corners.len()).sum::<usize>() as u32;
    let corners = (points.iter().enumerate())
        .map(|(k, &point)| {
            let at = mesh.points[&point].at;
            Corner {
                point,
                uv: [at[0], at[1]],
                normal: n,
                frame_normals: vec![n; mesh.frame_keys.len()],
                vertex: first + k as u32,
            }
        })
        .collect();
    mesh.add_face(Face { corners, place }).unwrap()
}

/// `w` by `h` squares of size 1 in X and Y at the height `z`. Point `j * (w + 1) + i` of it lies at (i, j).
fn grid_at(mesh: &mut EditMesh, w: u32, h: u32, z: f32) -> PointId {
    let ids: Vec<PointId> = (0..=h)
        .flat_map(|j| (0..=w).map(move |i| [i as f32, j as f32, z]))
        .map(|at| add_point(mesh, at))
        .collect();
    for j in 0..h {
        for i in 0..w {
            let p = |i: u32, j: u32| ids[(j * (w + 1) + i) as usize];
            add(
                mesh,
                &[p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)],
                UP,
            );
        }
    }
    ids[0]
}

fn grid(w: u32, h: u32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    grid_at(&mut mesh, w, h, 0.0);
    mesh
}

/// Two faces that meet at a right angle along the edge 1-2: face 0 is 1 wide and looks up, face 1 is 3 long, hangs
/// down and looks along X. Every corner has the normal `n`.
fn roof(n: [f32; 3]) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for at in [
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
        [0.0, 0.0, -3.0],
        [0.0, 1.0, -3.0],
    ] {
        add_point(&mut mesh, at);
    }
    add(&mut mesh, &[0, 1, 2, 3], n);
    add(&mut mesh, &[1, 4, 5, 2], n);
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

fn shape(prim: &Prim) -> EditMesh {
    (*make(prim).unwrap().mesh.unwrap()).clone()
}

fn ball() -> EditMesh {
    shape(&Prim::Sphere {
        radius: 2.0,
        around: 8,
        rings: 6,
    })
}

fn made(mesh: &EditMesh, op: Op) -> (EditMesh, Outcome) {
    let (mut one, mut two, mut three) = (mesh.clone(), mesh.clone(), mesh.clone());
    let out = op.on(&mut one).unwrap();
    assert_eq!(op.on(&mut two).unwrap(), out);
    assert_eq!(two, one, "the same edit gives the same mesh");
    let read: Op = serde_json::from_str(&serde_json::to_string(&op).unwrap()).unwrap();
    assert_eq!(read, op);
    read.on(&mut three).unwrap();
    assert_eq!(three, one, "and so does the edit read back");
    one.check().unwrap();
    // Nothing here changes how the mesh is joined, its UVs, its bones or its places in the file.
    assert_eq!(bare(&one), bare(mesh));
    for c in one.faces.values().flat_map(|f| &f.corners) {
        for n in std::iter::once(&c.normal).chain(&c.frame_normals) {
            let long = n.iter().map(|x| x * x).sum::<f32>().sqrt();
            assert!((long - 1.0).abs() < 1e-5, "{n:?}");
        }
    }
    bakes(&one);
    (one, out)
}

/// The mesh without what the two edits may change: positions and normals.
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

/// The mesh written to a file and read back holds the same triangles and frames, and every corner its normal.
fn bakes(mesh: &EditMesh) {
    let before = match mesh.kind {
        Kind::Item => square(),
        Kind::Character => body_444(),
    };
    let mut mesh = mesh.clone();
    let baked = bake(&mut mesh, &before).unwrap();
    let read = take(mesh.kind, &baked.bytes).unwrap();
    assert_eq!(read.triangles(), mesh.triangles());
    assert_eq!(read.frame_keys, mesh.frame_keys);
    let normals: BTreeMap<u32, &Corner> = (read.faces.values().flat_map(|f| &f.corners))
        .map(|c| (c.vertex, c))
        .collect();
    for c in mesh.faces.values().flat_map(|f| &f.corners) {
        let file = normals[&c.vertex];
        assert_eq!(
            (file.normal, &file.frame_normals),
            (c.normal, &c.frame_normals)
        );
        let (a, b) = (&read.points[&file.point], &mesh.points[&c.point]);
        assert_eq!((a.at, &a.frames, a.skin), (b.at, &b.frames, b.skin));
    }
}

/// The edit is refused with every one of `words`, and the mesh it was tried on is as it was, to the bit.
fn refused(mesh: &EditMesh, op: Op, words: &[&str]) {
    let mut copy = mesh.clone();
    let said = op.on(&mut copy).unwrap_err().to_string();
    assert_eq!(&copy, mesh, "a refusal changes nothing");
    for word in words {
        assert!(said.contains(word), "{word:?} is not in: {said}");
    }
}

fn soft_op(
    points: &[PointId],
    m: [[f64; 4]; 3],
    radius: f32,
    falloff: Falloff,
    joined: bool,
) -> Op {
    Op::Soft {
        points: points.to_vec(),
        m,
        how: How::Move,
        radius,
        falloff,
        joined,
    }
}

fn whole_op(points: &[PointId], m: [[f64; 4]; 3]) -> Op {
    Op::Transform {
        points: points.to_vec(),
        m,
        how: How::Move,
    }
}

fn lift(by: f64) -> [[f64; 4]; 3] {
    let mut m = STILL;
    m[2][3] = by;
    m
}

fn edges_op(edges: &[[PointId; 2]], hard: bool) -> Op {
    let edges = edges.to_vec();
    Op::Edges { edges, hard }
}

fn heights(mesh: &EditMesh, points: std::ops::Range<u32>) -> Vec<f32> {
    points.map(|p| mesh.points[&p].at[2]).collect()
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-6)
}

/// The normal of `face`'s corner at `point`.
fn at(mesh: &EditMesh, face: FaceId, point: PointId) -> &Corner {
    let corners = &mesh.faces[&face].corners;
    corners.iter().find(|c| c.point == point).unwrap()
}

/// How many different normals the corners at a point have.
fn normals_at(mesh: &EditMesh, point: PointId) -> usize {
    let all: BTreeSet<[u32; 3]> = (mesh.faces.values().flat_map(|f| &f.corners))
        .filter(|c| c.point == point)
        .map(|c| c.normal.map(f32::to_bits))
        .collect();
    all.len()
}

/// Edges one after the other, from the north to the south, each end of which four faces meet at.
fn meridian(mesh: &EditMesh, count: usize) -> Vec<PointId> {
    let around = topo::corners_at(mesh);
    let inner = |p: &PointId| around[p].len() == 4;
    let step = |from: PointId| {
        (topo::edges(mesh).into_keys())
            .filter_map(|(a, b)| match from {
                x if x == a => Some(b),
                x if x == b => Some(a),
                _ => None,
            })
            .find(|to| inner(to) && mesh.points[to].at[1] < mesh.points[&from].at[1] - 0.1)
    };
    let top = (mesh.points.keys().copied())
        .filter(inner)
        .max_by(|a, b| mesh.points[a].at[1].total_cmp(&mesh.points[b].at[1]))
        .unwrap();
    let mut out = vec![top];
    while out.len() <= count {
        out.push(step(*out.last().unwrap()).unwrap());
    }
    out
}

// Soft

#[test]
fn each_falloff_gives_the_points_between_their_share_and_one_at_the_radius_nothing() {
    // A strip of four squares: its columns lie 0, 1, 2, 3 and 4 from the first, which is moved up by 8.
    let mesh = grid(4, 1);
    let up = |falloff| {
        let (now, out) = made(&mesh, soft_op(&[5, 0], lift(8.0), 4.0, falloff, false));
        let row = heights(&now, 0..5);
        assert_eq!(heights(&now, 5..10), row);
        assert_eq!(out.points, [5, 0, 1, 2, 3, 6, 7, 8], "chosen first");
        // Moved all the way or not at all, no point lies on a slope.
        assert_eq!(turned_note(&out), falloff != Falloff::Even);
        for (id, p) in &now.points {
            assert_eq!(p.at[..2], mesh.points[id].at[..2], "only the height");
        }
        row
    };
    assert_eq!(up(Falloff::Smooth), [8.0, 6.75, 4.0, 1.25, 0.0]);
    assert_eq!(up(Falloff::Linear), [8.0, 6.0, 4.0, 2.0, 0.0]);
    assert_eq!(up(Falloff::Sharp), [8.0, 4.5, 2.0, 0.5, 0.0]);
    assert_eq!(up(Falloff::Even), [8.0, 8.0, 8.0, 8.0, 0.0]);
    let round = up(Falloff::Round);
    let dome = [8.0, 60f32.sqrt(), 48f32.sqrt(), 28f32.sqrt(), 0.0];
    assert!(round.iter().zip(dome).all(|(a, b)| (a - b).abs() < 1e-6));
}

#[test]
fn the_shares_fall_from_all_to_nothing_and_lie_in_the_order_the_falloffs_are_described_in() {
    for falloff in EVERY {
        assert_eq!(share(falloff, 0.0, 2.0), 1.0);
        assert_eq!(share(falloff, 2.0, 2.0), 0.0);
        assert_eq!(share(falloff, 0.0, 0.0), 0.0);
        assert_eq!(share(falloff, f64::NAN, 2.0), 0.0);
        let along: Vec<f64> = (0..=64)
            .map(|i| share(falloff, f64::from(i) / 32.0, 2.0))
            .collect();
        assert!(along.windows(2).all(|w| w[0] >= w[1]), "{falloff:?}");
    }
    for i in 1..32 {
        let d = f64::from(i) / 32.0;
        let [smooth, linear, sharp, round, even] = EVERY.map(|f| share(f, d, 1.0));
        assert!(sharp < linear && linear < round && round < even, "{d}");
        // The hill lies above the slope near the middle and below it near the rim.
        assert_eq!(
            smooth.total_cmp(&linear),
            0.5f64.total_cmp(&d),
            "{d}: {smooth} and {linear}"
        );
    }
}

#[test]
fn with_no_point_in_reach_the_mesh_is_what_a_transform_makes_to_the_bit() {
    let turn = [
        [0.36, 0.48, -0.8, 0.1],
        [-0.8, 0.6, 0.0, 0.2],
        [0.48, 0.64, 0.6, 0.3],
    ];
    let mut twins = ball();
    // A point in the very place of a chosen one is not in reach of a radius of 0 either.
    let (a, b) = (twins.points[&3].at, twins.points[&9].at);
    let c = add_point(&mut twins, a);
    let d = add_point(&mut twins, b);
    let e = add_point(&mut twins, [9.0; 3]);
    add(&mut twins, &[c, d, e], UP);
    for (mesh, points, radius) in [(&twins, vec![9, 3], 0.0), (&grid(3, 3), vec![5, 0], 0.99)] {
        for m in [turn, lift(0.7)] {
            for joined in [false, true] {
                for falloff in EVERY {
                    let (now, out) = made(mesh, soft_op(&points, m, radius, falloff, joined));
                    let (same, _) = made(mesh, whole_op(&points, m));
                    assert_eq!(now, same);
                    assert_eq!(out.points, points);
                    let [note] = &out.notes[..] else {
                        panic!("one note")
                    };
                    assert!(note.contains("No other point"), "{note}");
                }
            }
        }
    }
}

#[test]
fn an_even_falloff_moves_everything_inside_as_a_transform_moves_it_to_the_bit() {
    let mesh = ball();
    let m = [
        [0.36, 0.48, -0.8, 0.1],
        [-0.8, 0.6, 0.0, 0.2],
        [0.48, 0.64, 0.6, 0.3],
    ];
    let (now, out) = made(&mesh, soft_op(&[4], m, 1.7, Falloff::Even, false));
    assert!(out.points.len() > 1 && out.points.len() < mesh.points.len());
    assert_eq!(now, made(&mesh, whole_op(&out.points, m)).0);
}

#[test]
fn a_joined_edit_measures_along_the_edges_and_leaves_the_part_that_only_lies_near() {
    let mut mesh = grid(2, 2);
    let other = grid_at(&mut mesh, 2, 2, 0.5);
    let (now, out) = made(&mesh, soft_op(&[0], lift(10.0), 2.5, Falloff::Linear, true));
    // Points 1 and 3 are one edge away, 2, 4 and 6 two edges, and the others three or four.
    assert_eq!(out.points, [0, 1, 2, 3, 4, 6]);
    let rise = |d: f64| (10.0 * (1.0 - d / 2.5)) as f32;
    let row = [
        10.0,
        rise(1.0),
        rise(2.0),
        rise(1.0),
        rise(2.0),
        0.0,
        rise(2.0),
        0.0,
        0.0,
    ];
    for (a, b) in heights(&now, 0..9).into_iter().zip(row) {
        assert!((a - b).abs() < 1e-6, "{a} and {b}");
    }
    assert_eq!(heights(&now, other..other + 9), [0.5; 9]);

    let (now, out) = made(
        &mesh,
        soft_op(&[0], lift(10.0), 2.5, Falloff::Linear, false),
    );
    assert!((now.points[&4].at[2] - rise(2f64.sqrt())).abs() < 1e-6);
    assert!((now.points[&other].at[2] - 0.5 - rise(0.5)).abs() < 1e-6);
    assert!(out.points.contains(&other));

    let (_, out) = made(&mesh, soft_op(&[0], lift(1.0), 0.5, Falloff::Even, true));
    assert!(out.notes[0].contains("along the edges"), "{:?}", out.notes);
}

#[test]
fn a_partly_turned_point_goes_its_share_of_the_straight_way_and_its_normal_turns_with_it() {
    let mut mesh = grid(2, 1);
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.normal = [1.0, 0.0, 0.0];
    }
    let (now, _) = made(&mesh, soft_op(&[2], QUARTER, 2.0, Falloff::Linear, false));
    assert_eq!(now.points[&2].at, [0.0, 2.0, 0.0]);
    assert_eq!(at(&now, 1, 2).normal, [0.0, 1.0, 0.0]);
    // Half of the way from (1, 0) to (0, 1), its normal an eighth turn round.
    assert_eq!(now.points[&1].at, [0.5, 0.5, 0.0]);
    let half = 0.5f32.sqrt();
    assert!(near(at(&now, 0, 1).normal, [half, half, 0.0]));
    // Exactly at the radius: not moved, its normal not turned.
    assert_eq!(now.points[&0].at, [0.0; 3]);
    assert_eq!(at(&now, 0, 0).normal, [1.0, 0.0, 0.0]);
}

#[test]
fn a_partly_scaled_point_is_scaled_by_its_share_and_a_slope_there_looks_the_right_way() {
    let mut mesh = grid(2, 1);
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.normal = [0.6, 0.0, 0.8];
    }
    let mut m = STILL;
    m[0][0] = 3.0;
    let (now, _) = made(&mesh, soft_op(&[2], m, 2.0, Falloff::Linear, false));
    assert_eq!(now.points[&2].at, [6.0, 0.0, 0.0]);
    // Half of a scale by 3 puts the point twice as far out. The share is x / 2 here, so x goes to x + x * x: at 1
    // the surface is drawn out by 3, not by 2, and a normal across it leans by a third as much.
    assert_eq!(now.points[&1].at, [2.0, 0.0, 0.0]);
    let long = (0.2f32 * 0.2 + 0.8 * 0.8).sqrt();
    assert!(near(at(&now, 0, 1).normal, [0.2 / long, 0.0, 0.8 / long]));
}

/// Whether the edit says that it turned normals; it says nothing else then.
fn turned_note(out: &Outcome) -> bool {
    match &out.notes[..] {
        [] => false,
        [note] => {
            assert!(note.contains("normals on the slope"), "{note}");
            true
        }
        more => panic!("{more:?}"),
    }
}

const SKY: [f32; 3] = [0.0, 1.0, 0.0];

/// A flat square floor in X and Z that looks up along Y, `half` squares of the size `step` each way from its middle.
fn floor_in(mesh: &mut EditMesh, half: i32, step: f32, height: f32) {
    let side = 2 * half + 1;
    let ids: Vec<PointId> = (0..side * side)
        .map(|i| {
            let (x, z) = (i % side - half, i / side - half);
            add_point(mesh, [x as f32 * step, height, z as f32 * step])
        })
        .collect();
    for z in 0..side - 1 {
        for x in 0..side - 1 {
            let p = |x: i32, z: i32| ids[(z * side + x) as usize];
            add(
                mesh,
                &[p(x, z), p(x, z + 1), p(x + 1, z + 1), p(x + 1, z)],
                SKY,
            );
        }
    }
}

fn floor(half: i32, step: f32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    floor_in(&mut mesh, half, step, 0.0);
    mesh
}

fn raise(by: f64) -> [[f64; 4]; 3] {
    let mut m = STILL;
    m[1][3] = by;
    m
}

/// Every corner at the point has the normal along `n`.
fn looks(mesh: &EditMesh, point: PointId, n: [f32; 3]) {
    let long = n.iter().map(|x| x * x).sum::<f32>().sqrt();
    let n = n.map(|x| x / long);
    for c in mesh.faces.values().flat_map(|f| &f.corners) {
        assert!(
            c.point != point || near(c.normal, n),
            "{:?}, not {n:?}",
            c.normal
        );
    }
}

fn all_normals(mesh: &EditMesh) -> Vec<[u32; 3]> {
    (mesh.faces.values().flat_map(|f| &f.corners))
        .map(|c| c.normal.map(f32::to_bits))
        .collect()
}

#[test]
fn how_fast_each_falloff_falls_is_what_its_shares_say() {
    for falloff in EVERY {
        for i in 1..32 {
            let (d, h) = (f64::from(i) / 16.0, 1e-6);
            // By `d / radius`, and the radius is 2.
            let rise = share(falloff, d + h, 2.0) - share(falloff, d - h, 2.0);
            let by = steepness(falloff, d, 2.0);
            assert!((rise / h - by).abs() < 1e-4, "{falloff:?} at {d}: {by}");
            assert!(by <= 0.0);
        }
    }
}

#[test]
fn a_hill_raised_from_a_flat_floor_is_lit_as_it_slopes() {
    let mesh = floor(5, 1.0);
    let p = |x: f32, z: f32| point_at(&mesh, [x, 0.0, z]);
    let up = |by, radius, falloff| {
        made(
            &mesh,
            soft_op(&[p(0.0, 0.0)], raise(by), radius, falloff, false),
        )
    };
    // The slope falls by (height / radius) times how fast the falloff falls, and the normal leans out by as much.
    let (now, out) = up(2.0, 4.0, Falloff::Linear);
    assert!(turned_note(&out));
    looks(&now, p(2.0, 0.0), [0.5, 1.0, 0.0]);
    looks(&now, p(-2.0, 0.0), [-0.5, 1.0, 0.0]);
    looks(&now, p(0.0, -3.0), [0.0, 1.0, -0.5]);
    // The chosen point, one exactly at the radius and one past it look as they did, to the bit.
    for still in [p(0.0, 0.0), p(4.0, 0.0), p(5.0, 5.0)] {
        for c in now.faces.values().flat_map(|f| &f.corners) {
            assert!(c.point != still || c.normal == SKY);
        }
    }
    // Half way, a smooth hill falls 1.5 times as fast as a straight one; a sharp one does a quarter of the way.
    looks(
        &up(2.0, 4.0, Falloff::Smooth).0,
        p(2.0, 0.0),
        [0.6, 0.8, 0.0],
    );
    looks(
        &up(2.0, 4.0, Falloff::Sharp).0,
        p(1.0, 0.0),
        [0.6, 0.8, 0.0],
    );
    // Three fifths of the way a dome falls by 3/4: 4 / 5 of that height a step.
    looks(
        &up(4.0, 5.0, Falloff::Round).0,
        p(3.0, 0.0),
        [0.6, 1.0, 0.0],
    );
    // Off the axes: (3, 4) lies 5 away.
    looks(
        &up(8.0, 8.0, Falloff::Linear).0,
        p(3.0, 4.0),
        [0.6, 1.0, 0.8],
    );
    // Pushed down instead, it leans in.
    looks(
        &up(-2.0, 4.0, Falloff::Linear).0,
        p(2.0, 0.0),
        [-0.5, 1.0, 0.0],
    );
    for (falloff, radius) in [(Falloff::Even, 4.0), (Falloff::Linear, 0.0)] {
        assert_eq!(all_normals(&up(2.0, radius, falloff).0), all_normals(&mesh));
    }
}

#[test]
fn on_a_fine_floor_the_normals_agree_with_the_faces_of_the_hill() {
    let mesh = floor(9, 0.25);
    let middle = point_at(&mesh, [0.0; 3]);
    for falloff in [Falloff::Smooth, Falloff::Linear, Falloff::Sharp] {
        let (now, _) = made(&mesh, soft_op(&[middle], raise(1.0), 2.0, falloff, false));
        let mut seen = 0;
        for face in now.faces.values() {
            // Not the faces at the peak and across the rim, where the slope breaks.
            let on_slope = face.corners.iter().all(|c| {
                let [x, _, z] = now.points[&c.point].at;
                (0.5..2.0).contains(&(x * x + z * z).sqrt())
            });
            if !on_slope {
                continue;
            }
            seen += 1;
            let n = unit(area_normal(&positions(&now, face, None))).unwrap();
            for c in &face.corners {
                let same: f32 = (0..3).map(|k| n[k] * c.normal[k]).sum();
                assert!(same > 0.9, "{falloff:?}: {same}");
                let [x, _, z] = now.points[&c.point].at;
                assert!(c.normal[0] * x + c.normal[2] * z > 0.0, "leans out");
            }
        }
        assert!(seen > 100, "{seen}");
    }
}

#[test]
fn a_floor_moved_or_scaled_within_its_own_plane_still_looks_up() {
    let mesh = floor(5, 1.0);
    let middle = point_at(&mesh, [0.0; 3]);
    let (mut aside, mut wide) = (STILL, STILL);
    aside[0][3] = 0.5;
    // A point r from the middle goes to r * (1.5 - r / 8): farther out the farther it was, so nothing folds.
    (wide[0][0], wide[2][2]) = (1.5, 1.5);
    for m in [aside, wide] {
        let (now, out) = made(&mesh, soft_op(&[middle], m, 4.0, Falloff::Linear, false));
        assert_ne!(now.points, mesh.points);
        assert!(
            now.faces
                .values()
                .flat_map(|f| &f.corners)
                .all(|c| c.normal == SKY)
        );
        assert!(!turned_note(&out));
    }
}

#[test]
fn where_a_wide_scale_folds_the_floor_over_the_normals_look_as_the_faces_there_do() {
    let mesh = floor(20, 0.25);
    let mut m = STILL;
    (m[0][0], m[2][2]) = (5.0, 5.0);
    let middle = point_at(&mesh, [0.0; 3]);
    let (now, _) = made(&mesh, soft_op(&[middle], m, 4.0, Falloff::Linear, false));
    // A point r from the middle goes to r * (5 - r), which turns back at 2.5: the faces beyond lie upside down.
    let mut seen = 0;
    for (id, face) in &now.faces {
        let away = (positions(&mesh, &mesh.faces[id], None).iter())
            .map(|p| (p[0] * p[0] + p[2] * p[2]).sqrt())
            .fold((f32::MAX, 0f32), |(a, b), r| (a.min(r), b.max(r)));
        let down = away.0 > 2.75 && away.1 < 4.0;
        if down || (away.0 > 0.0 && away.1 < 2.25) {
            seen += usize::from(down);
            let n = area_normal(&positions(&now, face, None))[1];
            assert_eq!(n < 0.0, down);
            let looks = if down { -1.0 } else { 1.0 };
            assert!(face.corners.iter().all(|c| c.normal == [0.0, looks, 0.0]));
        }
    }
    assert!(seen > 100, "{seen}");
}

#[test]
fn each_vertex_frame_is_lit_by_how_far_its_own_points_go() {
    let mut mesh = floor(4, 1.0);
    mesh.frame_keys = vec![7, 9];
    mesh.span = 3;
    for p in mesh.points.values_mut() {
        let [x, _, z] = p.at;
        p.frames = vec![[x, 1.0, z], [x, 2.0, z]];
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.frame_normals = vec![SKY; 2];
    }
    // Three times as high: the floor at 0 stays, the frame at 1 rises by 2 and the one at 2 by 4.
    let mut m = STILL;
    m[1][1] = 3.0;
    let middle = point_at(&mesh, [0.0; 3]);
    let beside = point_at(&mesh, [2.0, 0.0, 0.0]);
    let (now, _) = made(&mesh, soft_op(&[middle], m, 4.0, Falloff::Linear, false));
    let half = 0.5f32.sqrt();
    let mut seen = 0;
    for c in now.faces.values().flat_map(|f| &f.corners) {
        if c.point == beside {
            seen += 1;
            assert_eq!(c.normal, SKY);
            let long = 1.25f32.sqrt();
            assert!(near(c.frame_normals[0], [0.5 / long, 1.0 / long, 0.0]));
            assert!(near(c.frame_normals[1], [half, half, 0.0]));
        }
    }
    assert_eq!(seen, 4);
}

#[test]
fn a_joined_hill_is_lit_along_the_way_taken_and_the_other_part_keeps_its_normals() {
    let mut mesh = floor(4, 1.0);
    let own = mesh.faces.len();
    floor_in(&mut mesh, 4, 1.0, 0.5);
    let mesh = boned(mesh);
    let p = |x: f32, z: f32| point_at(&mesh, [x, 0.0, z]);
    let (now, out) = made(
        &mesh,
        soft_op(&[p(0.0, 0.0)], raise(2.0), 4.0, Falloff::Linear, true),
    );
    assert!(turned_note(&out));
    looks(&now, p(2.0, 0.0), [0.5, 1.0, 0.0]);
    // Two ways lead to (1, 1): the one by (1, 0), of the lower id, comes to it along Z.
    looks(&now, p(1.0, 1.0), [0.0, 1.0, 0.5]);
    let other = own * 4;
    assert_eq!(all_normals(&now)[other..], all_normals(&mesh)[other..]);
    for (id, point) in &now.points {
        assert_eq!(point.skin, mesh.points[id].skin);
    }
}

#[test]
fn a_hard_edge_on_the_slope_stays_hard() {
    let mut mesh = floor(4, 1.0);
    let middle = point_at(&mesh, [0.0; 3]);
    let there = point_at(&mesh, [2.0, 0.0, 0.0]);
    let corners = topo::corners_at(&mesh)[&there].clone();
    let (leaning, flat) = (corners[0], corners[1]);
    mesh.faces.get_mut(&leaning.0).unwrap().corners[leaning.1].normal = [0.6, 0.8, 0.0];
    let (now, _) = made(
        &mesh,
        soft_op(&[middle], raise(2.0), 4.0, Falloff::Linear, false),
    );
    let normal = |(face, at): (FaceId, usize)| now.faces[&face].corners[at].normal;
    // Both turned by one map: (x, y) goes to (x + y / 2, y).
    let (a, b) = (1.64f32.sqrt(), 1.25f32.sqrt());
    assert!(near(normal(leaning), [1.0 / a, 0.8 / a, 0.0]));
    assert!(near(normal(flat), [0.5 / b, 1.0 / b, 0.0]));
}

#[test]
fn every_vertex_frame_moves_the_same_points_by_the_same_shares_from_its_own_places() {
    let mut mesh = grid(4, 1);
    mesh.frame_keys = vec![7, 9];
    mesh.span = 3;
    for p in mesh.points.values_mut() {
        // The second frame lies far apart: distances taken in it would leave every other point out.
        let [x, y, z] = p.at;
        p.frames = vec![[x, y, z + 1.0], [x * 100.0, y * 100.0, z + 2.0]];
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.frame_normals = vec![UP, [1.0, 0.0, 0.0]];
    }
    let (now, _) = made(
        &mesh,
        soft_op(&[0, 5], lift(8.0), 4.0, Falloff::Linear, false),
    );
    for (i, rise) in [8.0, 6.0, 4.0, 2.0, 0.0].into_iter().enumerate() {
        let p = &now.points[&(i as u32)];
        let x = i as f32;
        assert_eq!(p.at, [x, 0.0, rise]);
        assert_eq!(
            p.frames,
            [[x, 0.0, 1.0 + rise], [x * 100.0, 0.0, 2.0 + rise]]
        );
    }
    let (now, _) = made(&mesh, soft_op(&[2], QUARTER, 4.0, Falloff::Linear, false));
    // Point 1 lies 1 away: three quarters of the way, in the second frame from (100, 0) to (0, 100).
    assert_eq!(now.points[&1].frames[1], [25.0, 75.0, 2.0]);
    let long = 10f32.sqrt();
    let turned = [1.0 / long, 3.0 / long, 0.0];
    assert_eq!(at(&now, 0, 1).frame_normals[0], UP);
    assert!(near(at(&now, 0, 1).frame_normals[1], turned));
}

#[test]
fn a_soft_move_of_a_character_leaves_its_weights_and_an_untouched_axis_its_bits() {
    let mut mesh = boned(grid(4, 1));
    mesh.points.get_mut(&1).unwrap().at[1] = -0.0;
    let (now, _) = made(&mesh, soft_op(&[0], lift(8.0), 4.0, Falloff::Smooth, true));
    assert_eq!(now.points[&1].at.map(f32::to_bits)[1], (-0.0f32).to_bits());
    for (id, p) in &now.points {
        assert_eq!(p.skin, mesh.points[id].skin);
    }
    // The client's own layout, taken from a file.
    let body = taken(Kind::Character, &body_444());
    let (now, out) = made(&body, soft_op(&[0], lift(2.0), 2.0, Falloff::Linear, false));
    assert_eq!(out.points, [0, 1, 2]);
    assert_eq!(heights(&now, 0..3), [2.0, 1.0, 1.0]);
}

#[test]
fn a_position_that_is_no_number_is_neither_moved_nor_measured_to() {
    let mut mesh = grid(4, 1);
    mesh.points.get_mut(&1).unwrap().at[0] = f32::NAN;
    for joined in [false, true] {
        // Along the edges point 2 is then 4 away, round by the other side of the strip.
        let mut now = mesh.clone();
        let out = soft_op(&[0], lift(8.0), 4.5, Falloff::Even, joined)
            .on(&mut now)
            .unwrap();
        assert!(!out.points.contains(&1));
        assert_eq!(now.points[&1].at[2], 0.0);
        assert_eq!(now.points[&2].at[2], 8.0);
    }
}

#[test]
fn a_soft_edit_that_cannot_be_made_is_refused_and_changes_nothing() {
    let mut mesh = grid(2, 1);
    let go = |points: &[PointId], m, radius| soft_op(points, m, radius, Falloff::Linear, false);
    refused(&mesh, go(&[], STILL, 1.0), &["Nothing is selected"]);
    refused(&mesh, go(&[0, 77], lift(1.0), 1.0), &["point 77"]);
    for radius in [-1.0, f32::NAN, f32::INFINITY] {
        refused(
            &mesh,
            go(&[0], lift(1.0), radius),
            &["radius", "0 or above"],
        );
    }
    for bad in [f64::NAN, f64::INFINITY] {
        refused(&mesh, go(&[0], lift(bad), 1.0), &["must be a number"]);
    }
    let mut mirror = STILL;
    mirror[0][0] = -1.0;
    refused(&mesh, go(&[0], mirror, 1.0), &["mirror"]);
    refused(&mesh, go(&[0], lift(1e39), 1.0), &["too large"]);
    // The chosen point stays in the middle; only the one that is moved along leaves what a file holds.
    mesh.points.get_mut(&1).unwrap().at[0] = 1e10;
    let mut wide = STILL;
    wide[0][0] = 1e30;
    refused(&mesh, go(&[0], wide, 2e10), &["too large"]);
}

#[test]
fn the_nearest_of_many_places_is_the_one_found_by_asking_each() {
    let mut seed = 7u64;
    let mut next = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        // Few different numbers, so that many lie level with each other.
        ((seed >> 40) % 12) as f64
    };
    for count in [1, 2, 3, 40, 200] {
        let mut places: Vec<Chosen> = (0..count)
            .map(|id| ([next(), next(), next()], id))
            .collect();
        let all = places.clone();
        sort_places(&mut places, 0);
        for _ in 0..200 {
            let p = [next() + 0.5, next(), next() - 0.25];
            // The first of those equally near is the one of the lowest id.
            let least = (all.iter())
                .map(|q| (squared(q.0, p), *q))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(nearest(&places, 0, p, None), least);
        }
    }
    assert_eq!(nearest(&[], 0, [0.0; 3], None), None);
}

// Hard and soft edges

/// What the light on both faces of [`roof`] together looks along: face 1 has three times the area of face 0.
fn shared() -> [f32; 3] {
    let long = 10f32.sqrt();
    [3.0 / long, 0.0, 1.0 / long]
}

#[test]
fn a_hard_edge_gives_each_side_its_own_normal_and_a_soft_one_the_mean_by_area() {
    let mesh = roof(shared());
    let (hard, out) = made(&mesh, edges_op(&[[2, 1]], true));
    assert_eq!(out.points, [1, 2]);
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    for p in [1, 2] {
        assert_eq!(at(&hard, 0, p).normal, UP);
        assert_eq!(at(&hard, 1, p).normal, [1.0, 0.0, 0.0]);
    }
    // The far corners are at no end of the edge.
    for (face, p) in [(0, 0), (0, 3), (1, 4), (1, 5)] {
        assert_eq!(at(&hard, face, p), at(&mesh, face, p));
    }
    assert_eq!(hard.points, mesh.points);

    let (soft, out) = made(&hard, edges_op(&[[1, 2]], false));
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    for (face, p) in [(0, 1), (0, 2), (1, 1), (1, 2)] {
        assert!(near(at(&soft, face, p).normal, shared()));
    }
    assert_eq!((normals_at(&soft, 1), normals_at(&soft, 2)), (1, 1));
}

#[test]
fn an_edge_that_is_as_asked_is_left_to_the_bit_and_said_so() {
    let smooth = roof(shared());
    let (now, out) = made(&smooth, edges_op(&[[1, 2]], false));
    assert_eq!(now, smooth);
    assert_eq!(out.notes, ["1 edge was already soft"]);
    let (hard, _) = made(&smooth, edges_op(&[[1, 2]], true));
    let (now, out) = made(&hard, edges_op(&[[1, 2], [2, 1]], true));
    assert_eq!(now, hard);
    assert_eq!(out.notes, ["1 edge was already hard"]);
}

#[test]
fn a_mesh_whose_normals_point_against_its_winding_keeps_them_so() {
    let mesh = roof(shared().map(|x| -x));
    let (hard, _) = made(&mesh, edges_op(&[[1, 2]], true));
    assert!(near(at(&hard, 0, 1).normal, [0.0, 0.0, -1.0]));
    assert!(near(at(&hard, 1, 1).normal, [-1.0, 0.0, 0.0]));
}

#[test]
fn each_vertex_frame_gets_normals_from_its_own_shape() {
    let mut mesh = roof(shared());
    mesh.frame_keys = vec![7, 9];
    mesh.span = 3;
    for (id, p) in &mut mesh.points {
        // Face 1 lies flat beside face 0 in the first frame and stands up in the second.
        p.frames = if *id > 3 {
            let y = p.at[1];
            vec![[3.0, y, 0.0], [0.0, y, 3.0]]
        } else {
            vec![p.at; 2]
        };
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.frame_normals = vec![UP; 2];
    }
    let (hard, _) = made(&mesh, edges_op(&[[1, 2]], true));
    for p in [1, 2] {
        let (a, b) = (at(&hard, 0, p), at(&hard, 1, p));
        assert_eq!((a.normal, b.normal), (UP, [1.0, 0.0, 0.0]));
        assert_eq!(a.frame_normals, [UP, UP]);
        assert!(near(b.frame_normals[0], UP));
        assert!(near(b.frame_normals[1], [-1.0, 0.0, 0.0]));
    }
    let (soft, _) = made(&hard, edges_op(&[[1, 2]], false));
    let long = 10f32.sqrt();
    for face in [0, 1] {
        let c = at(&soft, face, 1);
        assert!(near(c.normal, shared()));
        assert!(near(c.frame_normals[0], UP));
        assert!(near(c.frame_normals[1], [-3.0 / long, 0.0, 1.0 / long]));
    }
    assert_eq!(soft.points, mesh.points);
}

#[test]
fn a_uv_seam_does_not_stop_an_edge_from_being_soft_and_a_character_keeps_its_weights() {
    let mut mesh = boned(roof(shared()));
    for c in &mut mesh.faces.get_mut(&1).unwrap().corners {
        c.uv[0] += 10.0;
    }
    // `made` holds the UVs and the bones against the mesh before.
    let (hard, _) = made(&mesh, edges_op(&[[1, 2]], true));
    assert_eq!(normals_at(&hard, 1), 2);
    let (soft, _) = made(&hard, edges_op(&[[1, 2]], false));
    assert_eq!(normals_at(&soft, 1), 1);
    assert_eq!(soft.points, mesh.points);
    assert_ne!(at(&soft, 0, 1).uv, at(&soft, 1, 1).uv);
}

#[test]
fn one_hard_edge_inside_a_ball_breaks_the_light_there_and_soft_again_gives_one_normal_back() {
    let mesh = ball();
    let line = meridian(&mesh, 1);
    assert!(line.iter().all(|p| normals_at(&mesh, *p) == 1));
    let edge = [line[0], line[1]];
    let (hard, out) = made(&mesh, edges_op(&[edge], true));
    let sides = topo::edges(&mesh)[&super::edge(edge[0], edge[1])].clone();
    for p in edge {
        let (a, b) = (at(&hard, sides[0].face, p), at(&hard, sides[1].face, p));
        assert!(!one_normal(a, b, 0.05), "{:?} {:?}", a.normal, b.normal);
        assert_eq!(normals_at(&hard, p), 2, "two halves and no more");
    }
    assert!(out.notes.iter().any(|n| n.contains("ends inside")));
    for p in mesh.points.keys().filter(|p| !edge.contains(p)) {
        assert_eq!(normals_at(&hard, *p), normals_at(&mesh, *p));
    }
    let (soft, out) = made(&hard, edges_op(&[edge], false));
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    for p in edge {
        assert_eq!(normals_at(&soft, p), 1);
        // On a ball that is the way out from its middle, or near it.
        let c = at(&soft, sides[0].face, p);
        let out: f32 = (0..3)
            .map(|k| c.normal[k] * mesh.points[&p].at[k] / 2.0)
            .sum();
        assert!(out > 0.98, "{out}");
    }
}

#[test]
fn a_run_of_hard_edges_divides_the_surface_only_where_it_ends() {
    let mesh = ball();
    let line = meridian(&mesh, 2);
    let run = [[line[0], line[1]], [line[1], line[2]]];
    let (hard, out) = made(&mesh, edges_op(&run, true));
    for p in &line {
        assert_eq!(normals_at(&hard, *p), 2);
    }
    let mut ends = [line[0], line[2]];
    ends.sort_unstable();
    let named = format!("at points {}, {}:", ends[0], ends[1]);
    assert!(out.notes[0].contains(&named), "{:?}", out.notes);
    // One after the other gives the same line: the first edge carried on along the second.
    let (one, _) = made(&mesh, edges_op(&run[..1], true));
    let (both, _) = made(&one, edges_op(&run[1..], true));
    assert_eq!(both, hard);
}

#[test]
fn an_edge_up_an_open_cylinder_ends_at_its_rims_and_needs_no_division() {
    let mesh = shape(&Prim::Cylinder {
        radius: 1.0,
        height: 2.0,
        sides: 8,
        ends: false,
    });
    let sides = topo::edges(&mesh);
    let (edge, _) = (sides.iter())
        .find(|(e, s)| {
            s.len() == 2 && {
                let (p, q) = (mesh.points[&e.0].at, mesh.points[&e.1].at);
                p[0] == q[0] && p[2] == q[2]
            }
        })
        .unwrap();
    let edge = [edge.0, edge.1];
    let (hard, out) = made(&mesh, edges_op(&[edge], true));
    assert!(out.notes.is_empty(), "{:?}", out.notes);
    assert!(edge.iter().all(|p| normals_at(&hard, *p) == 2));
    let (soft, _) = made(&hard, edges_op(&[edge], false));
    assert!(edge.iter().all(|p| normals_at(&soft, *p) == 1));
}

#[test]
fn every_edge_of_a_box_made_soft_and_hard_again_gives_the_box_back() {
    let mesh = shape(&Prim::Box { size: [2.0; 3] });
    let every: Vec<[PointId; 2]> = topo::edges(&mesh).into_keys().map(|e| [e.0, e.1]).collect();
    let (soft, _) = made(&mesh, edges_op(&every, false));
    let third = 1.0 / 3f32.sqrt();
    for (id, p) in &soft.points {
        assert_eq!(normals_at(&soft, *id), 1);
        let c = (soft.faces.values().flat_map(|f| &f.corners)).find(|c| c.point == *id);
        assert!(near(c.unwrap().normal, p.at.map(|x| x * third)));
    }
    let (hard, _) = made(&soft, edges_op(&every, true));
    for (a, b) in (hard.faces.values().flat_map(|f| &f.corners))
        .zip(mesh.faces.values().flat_map(|f| &f.corners))
    {
        assert!(near(a.normal, b.normal));
    }
}

#[test]
fn a_hard_edge_between_faces_of_one_plane_cannot_show_and_says_so() {
    let mesh = grid(2, 1);
    let (now, out) = made(&mesh, edges_op(&[[1, 4]], true));
    assert_eq!(now, mesh);
    let [note] = &out.notes[..] else {
        panic!("one note")
    };
    assert!(note.contains("1 edge does not show as hard"), "{note}");
}

#[test]
fn an_open_edge_among_others_is_passed_over_and_one_alone_is_refused() {
    let mesh = roof(shared());
    let (now, out) = made(&mesh, edges_op(&[[0, 1], [1, 2]], true));
    assert_eq!(now, made(&mesh, edges_op(&[[1, 2]], true)).0);
    assert!(out.notes[0].starts_with("1 open edge was left"));
    refused(&mesh, edges_op(&[[0, 1]], true), &["Only open edges"]);
}

#[test]
fn an_edge_that_cannot_be_hard_or_soft_is_refused_and_changes_nothing() {
    let mut mesh = roof(shared());
    for hard in [true, false] {
        refused(&mesh, edges_op(&[], hard), &["Nothing is selected"]);
        // Across a face, no point of the mesh, and one point twice.
        for pair in [[0, 2], [1, 77], [1, 1]] {
            let name = format!("Points {} and {} share no edge", pair[0], pair[1]);
            refused(&mesh, edges_op(&[[1, 2], pair], hard), &[&name]);
        }
    }
    let far = add_point(&mut mesh, [2.0, 0.0, 2.0]);
    add(&mut mesh, &[1, 2, far], UP);
    for hard in [true, false] {
        refused(
            &mesh,
            edges_op(&[[1, 2]], hard),
            &["3 faces meet", "points 1 and 2"],
        );
    }
}

#[test]
fn an_edge_of_three_faces_is_a_border_to_the_edges_beside_it() {
    // Face 2 stands on the edge 1-2, which faces 0 and 1 share; face 3 leans on the edge 0-1 of face 0.
    let mut mesh = roof(shared());
    let far = add_point(&mut mesh, [2.0, 0.0, 2.0]);
    add(&mut mesh, &[1, 2, far], [0.0, 1.0, 0.0]);
    let low = add_point(&mut mesh, [-1.0, -1.0, -1.0]);
    add(&mut mesh, &[1, 0, low], UP);
    let (now, _) = made(&mesh, edges_op(&[[0, 1]], false));
    // Face 0 has twice the area of face 3's share along Z: (0, 0, 2) and (0, -1, 1). Face 1 has the normal of face
    // 0 and is no part of it all the same.
    let long = 10f32.sqrt();
    for face in [0, 3] {
        assert!(near(
            at(&now, face, 1).normal,
            [0.0, -1.0 / long, 3.0 / long]
        ));
    }
    assert_eq!(at(&now, 1, 1), at(&mesh, 1, 1));
    assert_eq!(at(&now, 2, 1), at(&mesh, 2, 1));
}
