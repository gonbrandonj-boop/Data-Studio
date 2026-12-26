//! What the stack's own modifiers build ([`super`]).
//!
//! Everything made here goes through [`made`], which builds it twice, checks the mesh, and bakes both to files of the
//! same bytes that read back with the same triangles, points, bones, frames, UVs and normals.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use super::*;
use crate::edit::check::{FindingKind, report};
use crate::edit::file::{bake, take};
use crate::edit::tests::{body_444, point_at, square, taken};
use crate::edit::{Kind, NO_PLACE};
use crate::scene::prim::{Prim, make};

const UP: [f32; 3] = [0.0, 0.0, 1.0];
/// A refusal by size comes before anything is built.
const AT_ONCE: Duration = Duration::from_secs(3);

type Notes = Vec<String>;

fn made(
    mesh: &EditMesh,
    build: impl Fn(&mut EditMesh) -> Result<Vec<String>>,
) -> (EditMesh, Notes) {
    let (mut one, mut two) = (mesh.clone(), mesh.clone());
    let notes = build(&mut one).unwrap();
    assert_eq!(build(&mut two).unwrap(), notes);
    assert_eq!(one, two, "the same mesh and numbers give the same mesh");
    one.check().unwrap();
    assert_eq!(bakes(&one), bakes(&two), "and the same bytes");
    (one, notes)
}

fn bakes(mesh: &EditMesh) -> Vec<u8> {
    let before = match mesh.kind {
        Kind::Item => square(),
        Kind::Character => body_444(),
    };
    let mut mesh = mesh.clone();
    let baked = bake(&mut mesh, &before).unwrap();
    let read = take(mesh.kind, &baked.bytes).unwrap();
    assert_eq!(read.triangles(), mesh.triangles());
    assert_eq!(read.frame_keys, mesh.frame_keys);
    let corners: BTreeMap<u32, &Corner> = (read.faces.values().flat_map(|f| &f.corners))
        .map(|c| (c.vertex, c))
        .collect();
    for c in mesh.faces.values().flat_map(|f| &f.corners) {
        let file = corners[&c.vertex];
        assert_eq!(
            (file.uv, file.normal, &file.frame_normals),
            (c.uv, c.normal, &c.frame_normals)
        );
        let (a, b) = (&read.points[&file.point], &mesh.points[&c.point]);
        assert_eq!((a.at, &a.frames, a.skin), (b.at, &b.frames, b.skin));
    }
    baked.bytes
}

/// Refused with every one of `words`, the mesh left as it was.
fn refused(mesh: &EditMesh, build: impl Fn(&mut EditMesh) -> Result<Vec<String>>, words: &[&str]) {
    let mut copy = mesh.clone();
    let start = Instant::now();
    let said = build(&mut copy).unwrap_err().to_string();
    assert!(start.elapsed() < AT_ONCE, "{:?}", start.elapsed());
    // A position that is no number is not equal to itself: such a mesh is compared by how it is written.
    assert!(
        copy == *mesh || format!("{copy:?}") == format!("{mesh:?}"),
        "a refusal changes nothing"
    );
    for word in words {
        assert!(said.contains(word), "{word:?} is not in: {said}");
    }
}

fn says(notes: &[String], words: &str) {
    assert!(
        notes.iter().any(|n| n.contains(words)),
        "{words:?} is not in: {notes:?}"
    );
}

fn count_of(mesh: &EditMesh, kind: FindingKind) -> usize {
    (report(mesh).findings.iter())
        .find(|f| f.kind == kind)
        .map_or(0, |f| f.count)
}

/// No open edge, none the surface forks at, and no face wound or lit against its neighbours.
fn whole(mesh: &EditMesh) {
    for kind in [
        FindingKind::OpenEdges,
        FindingKind::ForkedEdges,
        FindingKind::WoundAgainst,
        FindingKind::NormalsAgainst,
    ] {
        assert_eq!(count_of(mesh, kind), 0, "{kind:?}");
    }
}

fn shape(prim: &Prim) -> EditMesh {
    (*make(prim).unwrap().mesh.unwrap()).clone()
}

fn cube(size: f32) -> EditMesh {
    shape(&Prim::Box { size: [size; 3] })
}

fn ball(around: u32, rings: u32) -> EditMesh {
    shape(&Prim::Sphere {
        radius: 2.0,
        around,
        rings,
    })
}

fn add_point(mesh: &mut EditMesh, at: [f32; 3]) -> PointId {
    let (skin, frames) = (None, vec![at; mesh.frame_keys.len()]);
    mesh.add_point(Point { at, skin, frames }).unwrap()
}

/// A face through these points, its UVs where they lie in X and Y, its normals its own.
fn add(mesh: &mut EditMesh, points: &[PointId]) -> FaceId {
    let mut corners: Vec<Corner> = (points.iter())
        .map(|&point| {
            let at = mesh.points[&point].at;
            Corner {
                point,
                uv: [at[0], at[1]],
                normal: UP,
                frame_normals: vec![UP; mesh.frame_keys.len()],
                vertex: NO_PLACE,
            }
        })
        .collect();
    topo::flat(mesh, 1.0, &mut corners);
    let place = NO_PLACE;
    mesh.add_face(Face { corners, place }).unwrap()
}

/// `w` by `h` squares of size 1, as high as `z` says, without those in `holes`. Point `j * (w + 1) + i` is at (i, j).
fn sheet(w: u32, h: u32, holes: &[[u32; 2]], z: impl Fn(u32, u32) -> f32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for j in 0..=h {
        for i in 0..=w {
            add_point(&mut mesh, [i as f32, j as f32, z(i, j)]);
        }
    }
    for j in 0..h {
        for i in 0..w {
            if !holes.contains(&[i, j]) {
                let a = j * (w + 1) + i;
                add(&mut mesh, &[a, a + 1, a + w + 2, a + w + 1]);
            }
        }
    }
    mesh.drop_unused_points();
    mesh
}

fn flat(w: u32, h: u32) -> EditMesh {
    sheet(w, h, &[], |_, _| 0.0)
}

/// All its edges made soft.
fn soft(mut mesh: EditMesh) -> EditMesh {
    let faces = mesh.faces.keys().copied().collect();
    let smooth = true;
    Op::Normals { faces, smooth }.on(&mut mesh).unwrap();
    mesh
}

fn hills(w: u32, h: u32) -> EditMesh {
    let z = |i: u32, j: u32| ((i as f32) * 0.35).sin() + ((j as f32) * 0.27).cos();
    soft(sheet(w, h, &[], z))
}

/// Two squares whose shared side is a UV seam: the picture of the second lies 10 to the right.
fn seamed(mut mesh: EditMesh, from_x: f32) -> EditMesh {
    let middle = |mesh: &EditMesh, f: &Face| {
        let sum: f32 = f.corners.iter().map(|c| mesh.points[&c.point].at[0]).sum();
        sum / f.corners.len() as f32
    };
    let right: Vec<FaceId> = (mesh.faces.iter())
        .filter(|(_, f)| middle(&mesh, f) > from_x)
        .map(|(id, _)| *id)
        .collect();
    for id in right {
        for c in &mut mesh.faces.get_mut(&id).unwrap().corners {
            c.uv[0] += 10.0;
        }
    }
    mesh
}

/// The mesh as a character's: each point follows two bones, by where it lies along X.
fn boned(mut mesh: EditMesh) -> EditMesh {
    mesh.kind = Kind::Character;
    mesh.bones = 2;
    for p in mesh.points.values_mut() {
        let w = (0.5 + p.at[0] / 64.0).clamp(0.25, 0.75);
        p.skin = Some(Skin {
            bones: [0, 1, 0],
            weights: [w, 1.0 - w, 0.0],
        });
    }
    mesh
}

/// The mesh with two vertex frames: lifted by 5, and stretched to twice its length along Z.
fn framed(mut mesh: EditMesh) -> EditMesh {
    mesh.frame_keys = vec![3, 9];
    mesh.span = 3;
    for p in mesh.points.values_mut() {
        let [x, y, z] = p.at;
        p.frames = vec![[x, y, z + 5.0], [x, y, z * 2.0]];
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        let n = c.normal;
        let long = unit([
            f64::from(n[0]) * 2.0,
            f64::from(n[1]) * 2.0,
            f64::from(n[2]),
        ]);
        c.frame_normals = vec![n, long.unwrap()];
    }
    mesh
}

/// Both meshes as one, the second moved by `by`.
fn beside(a: &EditMesh, b: &EditMesh, by: [f32; 3]) -> EditMesh {
    let mut out = a.clone();
    let mut to = BTreeMap::new();
    for (id, p) in &b.points {
        let mut p = p.clone();
        p.at = [0, 1, 2].map(|k| p.at[k] + by[k]);
        to.insert(*id, out.add_point(p).unwrap());
    }
    for f in b.faces.values() {
        let mut f = f.clone();
        f.corners.iter_mut().for_each(|c| c.point = to[&c.point]);
        out.add_face(f).unwrap();
    }
    out
}

/// The mesh turned inside out: wound the other way, its normals pointing in.
fn inside_out(mesh: &EditMesh) -> EditMesh {
    let mut mesh = mesh.clone();
    let faces = mesh.faces.keys().copied().collect();
    Op::Flip { faces }.on(&mut mesh).unwrap();
    mesh
}

/// A flat square, and joined to it a triangle whose three points lie on one line.
fn with_a_line() -> EditMesh {
    let mut mesh = flat(2, 2);
    let far = add_point(&mut mesh, [2.0, 3.0, 0.0]);
    add(&mut mesh, &[5, 8, far]);
    let mut normals = mesh.faces[&4].corners.clone();
    normals.iter_mut().for_each(|c| c.normal = UP);
    mesh.faces.get_mut(&4).unwrap().corners = normals;
    assert_eq!(count_of(&mesh, FindingKind::NoArea), 1);
    mesh
}

/// One face of `n` corners: its triangles are `n - 2`.
fn wheel(n: u32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    let points: Vec<PointId> = (0..n)
        .map(|i| {
            let a = f64::from(i) / f64::from(n) * std::f64::consts::TAU;
            add_point(
                &mut mesh,
                [(a.cos() * 100.0) as f32, (a.sin() * 100.0) as f32, 0.0],
            )
        })
        .collect();
    add(&mut mesh, &points);
    mesh
}

fn at(mesh: &EditMesh, point: PointId) -> [f32; 3] {
    mesh.points[&point].at
}

fn near(a: [f32; 3], b: [f32; 3]) {
    assert!(
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5),
        "{a:?} is not {b:?}"
    );
}

fn weights_add_up(mesh: &EditMesh) {
    for (id, p) in &mesh.points {
        let sum: f32 = p.skin.unwrap().weights.iter().sum();
        assert!((sum - 1.0).abs() < 1e-6, "point {id}: {sum}");
    }
}

/// How many points have more than one UV, and more than one normal.
fn seams(mesh: &EditMesh) -> (usize, usize) {
    (
        count_of(mesh, FindingKind::UvSeams),
        count_of(mesh, FindingKind::NormalSeams),
    )
}

// Triangulate

#[test]
fn faces_are_cut_from_their_first_corner_as_the_file_cuts_them() {
    let mesh = cube(2.0);
    let (now, notes) = made(&mesh, triangulate);
    assert_eq!((now.points.len(), now.faces.len()), (8, 12));
    assert_eq!(
        notes,
        ["6 faces of more than three corners were cut into triangles"]
    );
    whole(&now);
    // The faces of the file, one by one, are the same as before.
    let of_file = |mesh: &EditMesh| {
        let mut out: Vec<Vec<Corner>> = (mesh.faces.values())
            .flat_map(|f| {
                (1..f.corners.len() - 1)
                    .map(|k| [0, k, k + 1].map(|i| f.corners[i].clone()).to_vec())
            })
            .collect();
        out.sort_by_key(|t| t.iter().map(|c| c.point).collect::<Vec<_>>());
        out
    };
    assert_eq!(of_file(&now), of_file(&mesh));
}

#[test]
fn a_mesh_with_places_in_a_file_bakes_to_the_same_bytes_once_cut() {
    let mut mesh = flat(3, 2);
    let first = bake(&mut mesh, &square()).unwrap().bytes;
    let mut cut = mesh.clone();
    triangulate(&mut cut).unwrap();
    assert_eq!(cut.faces.len(), 12);
    let again = bake(&mut cut, &first).unwrap();
    assert!(!again.rebuilt);
    assert_eq!(again.bytes, first);
}

#[test]
fn triangles_are_left_as_they_are_and_every_kind_of_mesh_is_cut() {
    let body = taken(Kind::Character, &body_444());
    let (now, notes) = made(&body, triangulate);
    assert_eq!((now, notes.len()), (body, 0));

    let (now, _) = made(&boned(seamed(flat(2, 1), 1.0)), triangulate);
    assert_eq!((now.faces.len(), seams(&now)), (4, (2, 0)));
    let (now, _) = made(&framed(cube(2.0)), triangulate);
    assert_eq!(now.faces.len(), 12);
    let (now, _) = made(&with_a_line(), triangulate);
    assert_eq!(now.faces.len(), 9);
    let parts = beside(&cube(2.0), &inside_out(&cube(2.0)), [5.0, 0.0, 0.0]);
    let (now, _) = made(&parts, triangulate);
    assert_eq!(now.faces.len(), 24);
    whole(&now);
    let (now, _) = made(&sheet(3, 3, &[[1, 1]], |_, _| 0.0), triangulate);
    assert_eq!(
        (now.faces.len(), count_of(&now, FindingKind::OpenEdges)),
        (16, 16)
    );
}

#[test]
fn too_many_triangles_are_refused() {
    refused(&wheel(400_003), triangulate, &["400001 faces", "400000"]);
}

// Array

#[test]
fn copies_lie_in_a_row_each_as_far_from_the_one_before() {
    let mesh = cube(2.0);
    let (now, notes) = made(&mesh, |m| array(m, 3, [5.0, 0.5, 0.0], 0.0));
    assert_eq!((now.points.len(), now.faces.len()), (24, 18));
    assert!(notes.is_empty(), "{notes:?}");
    for (id, p) in &mesh.points {
        assert_eq!(at(&now, *id), p.at);
        near(at(&now, id + 16), [p.at[0] + 10.0, p.at[1] + 1.0, p.at[2]]);
    }
    for (id, f) in &mesh.faces {
        assert_eq!(&now.faces[id], f, "the mesh itself is the first copy");
        for (a, b) in f.corners.iter().zip(&now.faces[&(id + 6)].corners) {
            assert_eq!(
                (a.point + 8, a.uv, a.normal, NO_PLACE),
                (b.point, b.uv, b.normal, b.vertex)
            );
        }
    }
    whole(&now);
    assert_eq!(
        made(&mesh, |m| array(m, 1, [0.0; 3], 0.0)),
        (mesh, Vec::new())
    );
}

#[test]
fn copies_that_meet_are_joined_at_the_lowest_points() {
    let mesh = flat(2, 1);
    let (now, notes) = made(&mesh, |m| array(m, 3, [2.0, 0.0, 0.0], 0.01));
    // Two sides of two points each are joined.
    assert_eq!((now.points.len(), now.faces.len()), (18 - 4, 6));
    says(&notes, "4 points became one");
    assert_eq!(count_of(&now, FindingKind::OpenEdges), 14);
    assert!(now.points.contains_key(&2) && !now.points.contains_key(&6));
    // The right side of the first copy is the left side of the second, and each keeps its own picture.
    assert_eq!(now.faces[&2].corners[0].point, 2);
    assert_eq!(now.faces[&2].corners[0].uv, [0.0, 0.0]);
    // Not joined: apart, or exactly as far as the distance.
    let (now, _) = made(&mesh, |m| array(m, 2, [2.5, 0.0, 0.0], 0.5));
    assert_eq!(now.points.len(), 12);
    let (now, _) = made(&mesh, |m| array(m, 2, [2.0, 0.0, 0.0], 0.0));
    assert_eq!(now.points.len(), 12);
}

#[test]
fn faces_too_small_for_the_distance_go_and_inner_walls_are_named() {
    // The last square is as narrow as the distance: joined, it is nothing.
    let mut mesh = flat(2, 1);
    for id in [2, 5] {
        mesh.points.get_mut(&id).unwrap().at[0] = 1.05;
    }
    let (now, notes) = made(&mesh, |m| array(m, 2, [1.0, 0.0, 0.0], 0.1));
    says(&notes, "1 face was too small");
    assert_eq!(now.faces.len(), 3);

    let (now, notes) = made(&cube(2.0), |m| array(m, 2, [2.0, 0.0, 0.0], 0.1));
    assert_eq!((now.points.len(), now.faces.len()), (12, 12));
    says(&notes, "At 4 edges more than two faces meet now");
}

#[test]
fn copies_carry_bones_and_frames_and_say_where_joining_cannot() {
    let mesh = boned(flat(2, 1));
    let (now, notes) = made(&mesh, |m| array(m, 2, [2.0, 0.0, 0.0], 0.01));
    says(&notes, "2 joined points followed other bones");
    assert_eq!(now.points[&7].skin, mesh.points[&1].skin);
    assert_eq!(now.points[&2].skin, mesh.points[&2].skin);
    weights_add_up(&now);

    let mut mesh = framed(flat(2, 1));
    let (now, notes) = made(&mesh, |m| array(m, 2, [2.0, 0.0, 1.0], 0.0));
    assert!(notes.is_empty());
    assert_eq!(now.points[&7].frames, [[3.0, 0.0, 6.0], [3.0, 0.0, 1.0]]);
    mesh.points.get_mut(&2).unwrap().frames[0][2] = 8.0;
    let (_, notes) = made(&mesh, |m| array(m, 2, [2.0, 0.0, 0.0], 0.01));
    says(&notes, "1 joined point lay farther");
}

#[test]
fn copies_of_parts_holes_seams_and_faces_of_no_area() {
    let parts = beside(&cube(1.0), &inside_out(&cube(1.0)), [0.0, 3.0, 0.0]);
    let (now, _) = made(&parts, |m| array(m, 4, [2.0, 0.0, 0.0], 0.1));
    assert_eq!((now.points.len(), now.faces.len()), (64, 48));
    whole(&now);
    let holed = seamed(sheet(3, 3, &[[1, 1]], |_, _| 0.0), 1.0);
    let (now, _) = made(&holed, |m| array(m, 2, [3.0, 0.0, 0.0], 0.1));
    assert_eq!(now.faces.len(), 16);
    // Twelve sides and four of the hole a copy, less the three on either side of the join.
    assert_eq!(count_of(&now, FindingKind::OpenEdges), 32 - 6);
    let (now, _) = made(&with_a_line(), |m| array(m, 2, [5.0, 0.0, 0.0], 0.1));
    assert_eq!(count_of(&now, FindingKind::NoArea), 2);
}

#[test]
fn an_array_refuses_what_it_cannot_make() {
    let mesh = cube(2.0);
    let of = |count, offset, weld| move |m: &mut EditMesh| array(m, count, offset, weld);
    let x = [5.0, 0.0, 0.0];
    refused(&mesh, of(0, x, 0.0), &["from 1 up"]);
    refused(&mesh, of(2, [f32::NAN, 0.0, 0.0], 0.0), &["three numbers"]);
    refused(&mesh, of(2, x, -1.0), &["0 or more"]);
    refused(&mesh, of(2, x, f32::INFINITY), &["0 or more"]);
    refused(&mesh, of(2, [0.0; 3], 0.0), &["lie in each other"]);
    refused(&mesh, of(2, x, 5.0), &["5 apart", "its own copy"]);
    refused(&mesh, of(3, [3e38, 0.0, 0.0], 0.0), &["too large"]);
    refused(
        &mesh,
        of(u32::MAX, x, 0.0),
        &["25769803770 faces", "400000"],
    );
    refused(&wheel(3000), of(2000, x, 0.0), &["points", "too many"]);
    let far = [1000.0, 0.0, 0.0];
    refused(&flat(200, 200), of(2, far, 950.0), &["smaller distance"]);
    let mut lost = mesh;
    lost.points.get_mut(&3).unwrap().at[1] = f32::NAN;
    refused(&lost, of(2, x, 0.0), &["Point 3", "no number"]);
}

// Solidify

#[test]
fn a_square_becomes_a_box_with_a_rim() {
    let mesh = flat(1, 1);
    for (offset, high, low) in [(-1.0, 0.0, -0.5), (0.0, 0.25, -0.25), (1.0, 0.5, 0.0)] {
        let (now, notes) = made(&mesh, |m| solidify(m, 0.5, offset));
        assert_eq!((now.points.len(), now.faces.len()), (8, 6));
        whole(&now);
        says(&notes, "The rim is 4 faces");
        for id in 0..4 {
            let p = at(&mesh, id);
            assert_eq!(at(&now, id), [p[0], p[1], high]);
            assert_eq!(at(&now, id + 4), [p[0], p[1], low]);
        }
        assert_eq!(now.faces[&0], mesh.faces[&0], "its own face is as it was");
        assert!(
            now.faces[&1]
                .corners
                .iter()
                .all(|c| c.normal == [0.0, 0.0, -1.0])
        );
        // The rim looks out, and is hard against both skins.
        let rim = &now.faces[&2].corners;
        assert!(rim.iter().all(|c| c.normal == [0.0, -1.0, 0.0]), "{rim:?}");
        assert_eq!((rim[0].uv, rim[1].uv), (rim[3].uv, rim[2].uv));
    }
    // A thickness below 0 goes the other way, and the shell is no more inside out for it.
    let (now, _) = made(&mesh, |m| solidify(m, -0.5, -1.0));
    let (out, _) = made(&mesh, |m| solidify(m, 0.5, 1.0));
    assert_eq!(now, out);
}

#[test]
fn a_closed_mesh_gets_an_inner_shell_and_no_rim() {
    let (now, notes) = made(&cube(2.0), |m| solidify(m, 0.3, -1.0));
    assert_eq!((now.points.len(), now.faces.len()), (16, 12));
    whole(&now);
    let inner = 1.0 - 0.3 / 3f32.sqrt();
    near(at(&now, 8), [-inner; 3]);
    assert!(!notes.iter().any(|n| n.contains("rim")));
    says(&notes, "thinner, measured across a face: 0.17320");
    // Cut into triangles, whose sides have one or two of them at a corner, the shell lies where it did.
    let mut cut = cube(2.0);
    triangulate(&mut cut).unwrap();
    let (cut, _) = made(&cut, |m| solidify(m, 0.3, -1.0));
    for (a, b) in now.points.values().zip(cut.points.values()) {
        assert_eq!(a, b);
    }
    let (_, notes) = made(&cube(2.0), |m| solidify(m, 5.0, -1.0));
    says(&notes, "6 faces of the shell turned over");
    let (now, _) = made(&ball(12, 8), |m| solidify(m, 0.1, 0.0));
    whole(&now);
}

#[test]
fn shells_of_holes_seams_parts_and_faces_of_no_area() {
    let holed = seamed(sheet(3, 3, &[[1, 1]], |_, _| 0.0), 1.0);
    let (now, _) = made(&holed, |m| solidify(m, 0.5, 0.0));
    assert_eq!(now.faces.len(), 8 * 2 + 16);
    whole(&now);
    assert!(count_of(&now, FindingKind::UvSeams) == 8);
    let parts = beside(&flat(1, 1), &inside_out(&flat(1, 1)), [5.0, 0.0, 0.0]);
    let (now, _) = made(&parts, |m| solidify(m, 0.5, -1.0));
    assert_eq!(now.faces.len(), 12);
    whole(&now);
    // The part that looks down has its second skin above it.
    assert_eq!(at(&now, 8)[2], -0.5);
    assert_eq!(at(&now, 12)[2], 0.5);
    let (now, _) = made(&with_a_line(), |m| solidify(m, 0.5, -1.0));
    assert_eq!(count_of(&now, FindingKind::OpenEdges), 0);
    // Wound one way and lit the other, as some files are: the rim is lit as the rest.
    let mut lit = flat(1, 1);
    for c in &mut lit.faces.get_mut(&0).unwrap().corners {
        c.normal = [0.0, 0.0, -1.0];
    }
    let (now, _) = made(&lit, |m| solidify(m, 0.5, -1.0));
    whole(&now);
}

#[test]
fn a_shell_carries_bones_and_each_frame_by_its_own_normals() {
    let mesh = taken(Kind::Character, &body_444());
    let (now, _) = made(&mesh, |m| solidify(m, 0.5, -1.0));
    assert_eq!((now.points.len(), now.faces.len()), (6, 5));
    let one = point_at(&now, [1.0, 0.0, 0.0]);
    let two = point_at(&now, [1.0, 0.0, -0.5]);
    assert_eq!(now.points[&one].skin, now.points[&two].skin);

    let mut mesh = framed(flat(1, 1));
    // In the second frame the square stands on its side.
    for (id, p) in &mut mesh.points {
        p.frames[1] = [
            [0.0, 1.0][*id as usize % 2],
            0.0,
            [0.0, 1.0][*id as usize / 2],
        ];
    }
    for c in &mut mesh.faces.get_mut(&0).unwrap().corners {
        c.frame_normals[1] = [0.0, -1.0, 0.0];
    }
    let (now, _) = made(&mesh, |m| solidify(m, 0.5, -1.0));
    assert_eq!(now.points[&4].at, [0.0, 0.0, -0.5]);
    assert_eq!(now.points[&4].frames, [[0.0, 0.0, 4.5], [0.0, 0.5, 0.0]]);
    whole(&now);
}

#[test]
fn a_face_that_names_a_point_twice_hides_no_border() {
    let mut mesh = flat(1, 1);
    add(&mut mesh, &[0, 1, 1]);
    let (now, notes) = made(&mesh, |m| solidify(m, 0.5, -1.0));
    says(&notes, "1 face names one point twice");
    assert_eq!(now.faces.len(), 6);
    whole(&now);
}

#[test]
fn a_shell_refuses_what_it_cannot_make() {
    let mesh = flat(1, 1);
    let of = |thick, offset| move |m: &mut EditMesh| solidify(m, thick, offset);
    refused(&mesh, of(0.0, 0.0), &["other than 0"]);
    refused(&mesh, of(f32::NAN, 0.0), &["other than 0"]);
    refused(&mesh, of(1.0, 1.5), &["from -1"]);
    refused(&mesh, of(1.0, f32::NAN), &["from -1"]);
    let mut high = flat(1, 1);
    high.points.values_mut().for_each(|p| p.at[2] = 3e38);
    refused(&high, of(3e38, 1.0), &["too large"]);
    let mut back = flat(1, 1);
    let ids: Vec<u32> = back.faces[&0]
        .corners
        .iter()
        .rev()
        .map(|c| c.point)
        .collect();
    add(&mut back, &ids);
    refused(&back, of(1.0, 0.0), &["point 0 cancel", "back to back"]);
    let mut lost = framed(flat(1, 1));
    lost.points.get_mut(&2).unwrap().frames[0][1] = f32::INFINITY;
    refused(&lost, of(1.0, 0.0), &["Point 2", "no number"]);
    let mut dark = framed(flat(1, 1));
    for c in &mut dark.faces.get_mut(&0).unwrap().corners {
        c.frame_normals[1] = [0.0; 3];
    }
    refused(&dark, of(1.0, 0.0), &["vertex frame 9"]);
    // Neither skin is too much, the rim is.
    refused(&loose(130_000), of(1.0, 0.0), &["650000 faces", "400000"]);
}

/// `n` triangles that share no point: an open edge on every side.
fn loose(n: u32) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for i in 0..n {
        let (x, y) = ((i % 500) as f32 * 2.0, (i / 500) as f32 * 2.0);
        let ids =
            [[x, y, 0.0], [x + 1.0, y, 0.0], [x, y + 1.0, 0.0]].map(|at| add_point(&mut mesh, at));
        add(&mut mesh, &ids);
    }
    mesh
}

// Smooth subdivision

#[test]
fn a_soft_cube_is_rounded_by_the_rule() {
    // Without its UV seams: every corner has one picture place.
    let mut mesh = soft(cube(2.0));
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.uv = [0.5, 0.5];
    }
    let (now, notes) = made(&mesh, |m| subdivide_smooth(m, 1));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!((now.points.len(), now.faces.len()), (8 + 6 + 12, 24));
    whole(&now);
    // A corner of three sides: (F + 2R + 0P) / 3 = (1/3 + 2 * 2/3) / 3.
    near(at(&now, 7), [5.0 / 9.0; 3]);
    let mut lengths: Vec<f64> = now.points.values().map(|p| length(wide(p.at))).collect();
    lengths.sort_by(f64::total_cmp);
    // The middle of a side stays at 1, the middle of an edge goes to (3/4, 3/4).
    let edge = (2f64 * 0.75 * 0.75).sqrt();
    assert_eq!(
        lengths.iter().filter(|l| (**l - 1.0).abs() < 1e-6).count(),
        6
    );
    assert_eq!(
        lengths.iter().filter(|l| (**l - edge).abs() < 1e-6).count(),
        12
    );
    // One normal at every point.
    assert_eq!(seams(&now), (0, 0));
    let (now, _) = made(&mesh, |m| subdivide_smooth(m, 3));
    assert_eq!(now.faces.len(), 6 * 64);
    whole(&now);
}

#[test]
fn a_hard_box_stays_a_box_and_says_so() {
    let mesh = cube(2.0);
    let (now, notes) = made(&mesh, |m| subdivide_smooth(m, 2));
    says(&notes, "nothing between them was rounded");
    assert_eq!(now.faces.len(), 96);
    whole(&now);
    for p in now.points.values() {
        assert_eq!(p.at.iter().fold(0f32, |m, x| m.max(x.abs())), 1.0);
    }
    for c in now.faces.values().flat_map(|f| &f.corners) {
        assert_eq!(c.normal.iter().map(|x| x.abs()).sum::<f32>(), 1.0);
    }
    for id in 0..8 {
        assert_eq!(at(&now, id), at(&mesh, id));
    }
}

#[test]
fn borders_are_creases_and_a_seam_is_rounded_over_with_its_picture_kept() {
    let mesh = seamed(hills(4, 4), 2.0);
    let (now, notes) = made(&mesh, |m| subdivide_smooth(m, 1));
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!((now.points.len(), now.faces.len()), (81, 64));
    assert_eq!(count_of(&now, FindingKind::OpenEdges), 32);
    // Where the picture is cut says nothing of the shape: every point lies where it would without the seam.
    let (plain, _) = made(&hills(4, 4), |m| subdivide_smooth(m, 1));
    assert_eq!(plain.points.len(), 81);
    for id in plain.points.keys() {
        near(at(&now, *id), at(&plain, *id));
    }
    // A point on the seam inside the sheet has moved off the line between its neighbours on the seam.
    let p = [7, 12, 17].map(|id| wide(at(&mesh, id)));
    let on_the_seam = [0, 1, 2].map(|k| p[0][k] * 0.125 + p[1][k] * 0.75 + p[2][k] * 0.125);
    let moved = wide(at(&now, 12));
    assert!((0..3).any(|k| (moved[k] - on_the_seam[k]).abs() > 1e-4));
    // The seam is one of nine points now, with the picture 10 apart on all of them, and the light runs over it.
    assert_eq!(seams(&now), (9, 0));
    let mut by: BTreeMap<PointId, Vec<f32>> = BTreeMap::new();
    for c in now.faces.values().flat_map(|f| &f.corners) {
        by.entry(c.point).or_default().push(c.uv[0]);
    }
    for list in by.values_mut() {
        list.sort_by(f32::total_cmp);
        list.dedup();
        assert!(list.len() == 1 || (list.len() == 2 && (list[1] - list[0] - 10.0).abs() < 1e-5));
    }
    // A border point between two others, and the corner of the sheet, which has two border edges as well.
    let p = [1, 0, 5].map(|id| wide(at(&mesh, id)));
    let there = [0, 1, 2].map(|k| (p[0][k] * 0.125 + p[1][k] * 0.75 + p[2][k] * 0.125) as f32);
    near(at(&now, 0), there);
}

#[test]
fn a_hard_edge_stays_hard_at_every_level() {
    // A smooth sheet with one hard line across it.
    let mut mesh = hills(4, 4);
    let edges: Vec<[u32; 2]> = (0..4).map(|j| [2 + j * 5, 7 + j * 5]).collect();
    Op::Edges { edges, hard: true }.on(&mut mesh).unwrap();
    let was = seams(&mesh).1;
    assert_eq!(was, 5);
    let (now, _) = made(&mesh, |m| subdivide_smooth(m, 2));
    assert_eq!(seams(&now), (0, 17));
}

#[test]
fn bones_and_frames_follow_the_same_shares() {
    let (now, _) = made(&boned(hills(4, 4)), |m| subdivide_smooth(m, 2));
    weights_add_up(&now);
    // The weights run along X, and so do the points.
    for p in now.points.values() {
        let skin = p.skin.unwrap();
        let of_first = if skin.bones[0] == 0 {
            skin.weights[0]
        } else {
            skin.weights[1]
        };
        assert!((of_first - (0.5 + p.at[0] / 64.0)).abs() < 1e-5);
    }
    let (now, _) = made(&framed(hills(4, 4)), |m| subdivide_smooth(m, 2));
    for p in now.points.values() {
        let [x, y, z] = p.at;
        near(p.frames[0], [x, y, z + 5.0]);
        near(p.frames[1], [x, y, z * 2.0]);
    }
    let (skin, more) = strongest(&vec![(0, 0.1), (1, 0.2), (2, 0.3), (3, 0.4)]);
    assert!(more);
    assert_eq!(skin.bones, [3, 2, 1]);
    assert_eq!(skin.weights.iter().sum::<f32>(), 1.0);
    assert!((skin.weights[0] - 0.4 / 0.9).abs() < 1e-6);
    let body = taken(Kind::Character, &body_444());
    let (now, _) = made(&body, |m| subdivide_smooth(m, 1));
    assert_eq!((now.points.len(), now.faces.len()), (7, 3));
    weights_add_up(&now);
}

#[test]
fn parts_holes_and_faces_of_no_area_are_subdivided() {
    let parts = beside(&ball(8, 6), &inside_out(&ball(8, 6)), [9.0, 0.0, 0.0]);
    let (now, _) = made(&parts, |m| subdivide_smooth(m, 1));
    whole(&now);
    let (now, _) = made(&sheet(3, 3, &[[1, 1]], |_, _| 0.0), |m| {
        subdivide_smooth(m, 1)
    });
    assert_eq!(
        (now.faces.len(), count_of(&now, FindingKind::OpenEdges)),
        (32, 32)
    );
    let (now, _) = made(&with_a_line(), |m| subdivide_smooth(m, 1));
    assert_eq!(now.faces.len(), 16 + 3);
    let mut twice = flat(1, 1);
    add(&mut twice, &[0, 1, 1]);
    let (now, notes) = made(&twice, |m| subdivide_smooth(m, 1));
    says(&notes, "1 face names one point twice");
    assert_eq!(now.faces.len(), 4);
}

#[test]
fn a_subdivision_refuses_what_it_cannot_make() {
    let mesh = flat(1, 1);
    refused(&mesh, |m| subdivide_smooth(m, 0), &["from 1 to 6", "not 0"]);
    refused(&mesh, |m| subdivide_smooth(m, 7), &["not 7"]);
    refused(
        &flat(20, 20),
        |m| subdivide_smooth(m, 6),
        &["1638400 faces", "400000"],
    );
    refused(
        &wheel(400_001),
        |m| subdivide_smooth(m, 1),
        &["400001 faces"],
    );
    let mut lost = mesh.clone();
    lost.faces.get_mut(&0).unwrap().corners[1].uv[0] = f32::NAN;
    refused(&lost, |m| subdivide_smooth(m, 1), &["Face 0", "UV"]);
    let mut lost = mesh.clone();
    lost.points.get_mut(&1).unwrap().at[0] = f32::NAN;
    refused(&lost, |m| subdivide_smooth(m, 1), &["Point 1"]);
    let mut weak = boned(mesh);
    weak.points
        .get_mut(&1)
        .unwrap()
        .skin
        .as_mut()
        .unwrap()
        .weights = [0.0; 3];
    refused(&weak, |m| subdivide_smooth(m, 1), &["weights of point 1"]);
    weak.points.get_mut(&1).unwrap().skin = None;
    refused(&weak, |m| subdivide_smooth(m, 1), &["Point 1", "no bones"]);
}

// Bevel

#[test]
fn only_edges_sharper_than_the_angle_are_bevelled() {
    let mut cut = cube(2.0);
    triangulate(&mut cut).unwrap();
    for mesh in [cube(2.0), cut] {
        let (now, notes) = made(&mesh, |m| bevel_sharp(m, 30.0, 0.25, 1));
        says(&notes, "12 edges were bevelled");
        // Each corner is three points now.
        assert_eq!(now.points.len(), 24);
        whole(&now);
        for p in now.points.values() {
            let mut far = p.at.map(f32::abs);
            far.sort_by(f32::total_cmp);
            near(far, [0.75, 0.75, 1.0]);
        }
    }
    // Exactly the angle is not more than it.
    let mesh = cube(2.0);
    let (now, notes) = made(&mesh, |m| bevel_sharp(m, 90.0, 0.25, 1));
    assert_eq!(now, mesh);
    says(&notes, "No edge bends by more than 90 degrees");
    let (now, _) = made(&flat(3, 3), |m| bevel_sharp(m, 0.0, 0.25, 1));
    assert_eq!(now, flat(3, 3));
}

#[test]
fn a_bevel_is_the_edit_of_the_same_edges() {
    let mesh = cube(2.0);
    let (now, notes) = made(&mesh, |m| bevel_sharp(m, 45.0, 0.2, 3));
    let edges = topo::edges(&mesh).into_keys().map(|e| [e.0, e.1]).collect();
    let mut by_hand = mesh;
    let bevel = Op::Bevel {
        edges,
        width: 0.2,
        segments: 3,
    };
    let out = bevel.on(&mut by_hand).unwrap();
    assert_eq!(now, by_hand);
    assert_eq!(notes[1..], out.notes[..]);
}

/// Two squares that meet at a right angle.
fn roof() -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for p in [
        [-2.0, 0.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, 2.0, 0.0],
        [-2.0, 2.0, 0.0],
        [0.0, 0.0, -2.0],
        [0.0, 2.0, -2.0],
    ] {
        add_point(&mut mesh, p);
    }
    add(&mut mesh, &[0, 1, 2, 3]);
    add(&mut mesh, &[1, 4, 5, 2]);
    mesh
}

#[test]
fn bevels_of_open_seamed_skinned_moving_and_mirrored_meshes() {
    let (now, _) = made(&seamed(roof(), -0.5), |m| bevel_sharp(m, 45.0, 0.5, 2));
    assert_eq!((now.points.len(), now.faces.len()), (4 + 6, 4));
    let (now, _) = made(&boned(roof()), |m| bevel_sharp(m, 45.0, 0.5, 2));
    weights_add_up(&now);
    let (now, _) = made(&framed(roof()), |m| bevel_sharp(m, 45.0, 0.5, 1));
    for p in now.points.values() {
        let [x, y, z] = p.at;
        near(p.frames[0], [x, y, z + 5.0]);
        near(p.frames[1], [x, y, z * 2.0]);
    }
    let parts = beside(&cube(2.0), &inside_out(&cube(2.0)), [5.0, 0.0, 0.0]);
    let (now, _) = made(&parts, |m| bevel_sharp(m, 45.0, 0.25, 2));
    assert_eq!(now.points.len() % 2, 0);
    for kind in [
        FindingKind::OpenEdges,
        FindingKind::ForkedEdges,
        FindingKind::WoundAgainst,
    ] {
        assert_eq!(count_of(&now, kind), 0);
    }
    let (now, notes) = made(&with_a_line(), |m| bevel_sharp(m, 45.0, 0.25, 2));
    assert_eq!(now, with_a_line());
    says(&notes, "1 edge lies beside a face with no area");
    let body = taken(Kind::Character, &body_444());
    assert_eq!(made(&body, |m| bevel_sharp(m, 45.0, 0.25, 2)).0, body);
}

#[test]
fn a_bevel_refuses_what_it_cannot_make() {
    let mesh = cube(2.0);
    let of = |angle, width, n| move |m: &mut EditMesh| bevel_sharp(m, angle, width, n);
    refused(&mesh, of(-1.0, 0.1, 1), &["from 0 to 180"]);
    refused(&mesh, of(f32::NAN, 0.1, 1), &["from 0 to 180"]);
    refused(&mesh, of(30.0, 0.0, 1), &["above 0"]);
    refused(&mesh, of(30.0, f32::INFINITY, 1), &["above 0"]);
    refused(&mesh, of(30.0, 0.1, 0), &["from 1 to 64"]);
    refused(&mesh, of(30.0, 0.1, 65), &["not 65"]);
    refused(&mesh, of(30.0, 1.5, 1), &["too wide"]);
    // 600 boxes of 12 edges.
    let mut many = mesh;
    array(&mut many, 600, [5.0, 0.0, 0.0], 0.0).unwrap();
    refused(&many, of(30.0, 0.1, 64), &["464400 faces", "400000"]);
}

// Decimate

/// How far `p` lies from a triangle.
fn far_from(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let to_line = |a: V3, b: V3| {
        let way = sub(b, a);
        let t = (dot(sub(p, a), way) / dot(way, way).max(1e-300)).clamp(0.0, 1.0);
        length(sub(p, [0, 1, 2].map(|k| a[k] + way[k] * t)))
    };
    let edges = to_line(a, b).min(to_line(b, c)).min(to_line(c, a));
    let n = cross(sub(b, a), sub(c, a));
    let inside = |u: V3, v: V3| dot(cross(sub(v, u), sub(p, u)), n) >= 0.0;
    match direction(n) {
        Some(d) if inside(a, b) && inside(b, c) && inside(c, a) => {
            edges.min(dot(sub(p, a), d).abs())
        }
        _ => edges,
    }
}

fn triangles_in(mesh: &EditMesh, frame: Option<usize>) -> Vec<[V3; 3]> {
    (mesh.faces.values())
        .flat_map(|f| {
            let at: Vec<V3> = (f.corners.iter())
                .map(|c| {
                    let p = &mesh.points[&c.point];
                    wide(frame.map_or(p.at, |k| p.frames[k]))
                })
                .collect();
            (1..at.len() - 1).map(move |k| [at[0], at[k], at[k + 1]])
        })
        .collect()
}

/// The farthest any of many places on `a` lies from `b`.
fn farthest(a: &[[V3; 3]], b: &[[V3; 3]]) -> f64 {
    let mut most = 0f64;
    for t in a {
        for i in 0..=4 {
            for j in 0..=4 - i {
                let s = [f64::from(i) / 4.0, f64::from(j) / 4.0];
                let s = [s[0], s[1], 1.0 - s[0] - s[1]];
                let p = [0, 1, 2].map(|k| t[0][k] * s[0] + t[1][k] * s[1] + t[2][k] * s[2]);
                let d = (b.iter()).fold(f64::INFINITY, |m, t| m.min(far_from(p, *t)));
                most = most.max(d);
            }
        }
    }
    most
}

/// Every corner left is one the mesh had, and so is every point.
fn only_old(now: &EditMesh, mesh: &EditMesh) {
    let key = |c: &Corner| (c.point, c.uv.map(f32::to_bits), c.normal.map(f32::to_bits));
    let had: BTreeSet<_> = mesh
        .faces
        .values()
        .flat_map(|f| &f.corners)
        .map(key)
        .collect();
    assert!((now.faces.values().flat_map(|f| &f.corners)).all(|c| had.contains(&key(c))));
    assert!(now.points.iter().all(|(id, p)| mesh.points[id] == *p));
}

#[test]
fn a_flat_sheet_becomes_two_triangles_within_no_distance_at_all() {
    let mesh = flat(8, 8);
    let (now, notes) = made(&mesh, |m| decimate(m, 0.001, 1e-6));
    assert_eq!((now.points.len(), now.faces.len()), (4, 2));
    says(&notes, "128 triangles became 2: ");
    for id in [0, 8, 72, 80] {
        assert_eq!(at(&now, id), at(&mesh, id));
    }
    only_old(&now, &mesh);
}

#[test]
fn it_stops_at_the_share_the_tolerance_or_when_nothing_can_go() {
    let mesh = hills(20, 20);
    let (now, notes) = made(&mesh, |m| decimate(m, 0.5, 0.0));
    assert!(
        (399..=400).contains(&now.faces.len()),
        "{}",
        now.faces.len()
    );
    says(&notes, "800 triangles became");
    says(&notes, "the share asked for was reached");
    let (_, notes) = made(&mesh, |m| decimate(m, 0.01, 0.01));
    says(&notes, "farther than the tolerance");
    let (now, notes) = made(&cube(2.0), |m| decimate(m, 0.1, 0.0));
    assert_eq!(now.faces.len(), 12);
    says(&notes, "no other edge can go");
    assert_eq!(made(&mesh, |m| decimate(m, 1.0, 0.0)), (mesh, Vec::new()));
}

#[test]
fn the_surface_stays_within_the_tolerance_of_the_one_it_was() {
    for mesh in [
        hills(16, 16),
        ball(24, 16),
        seamed(hills(16, 16), 8.0),
        // Rough, and with a hole.
        soft(sheet(12, 12, &[[4, 4], [5, 4]], |i, j| {
            ((i * 7 + j * 13) % 5) as f32 * 0.05
        })),
        framed(hills(12, 12)),
    ] {
        let mut last = usize::MAX;
        for tolerance in [0.02f32, 0.1, 0.4] {
            let (now, _) = made(&mesh, |m| decimate(m, 0.001, tolerance));
            for frame in std::iter::once(None).chain((0..mesh.frame_keys.len()).map(Some)) {
                let (a, b) = (triangles_in(&mesh, frame), triangles_in(&now, frame));
                let off = farthest(&a, &b).max(farthest(&b, &a));
                assert!(
                    off <= f64::from(tolerance) + 1e-6,
                    "{off} is over {tolerance}"
                );
                println!(
                    "tolerance {tolerance}: {} of {} triangles, off by {off:.4}",
                    b.len(),
                    a.len()
                );
            }
            assert!(now.faces.len() <= last);
            last = now.faces.len();
            only_old(&now, &mesh);
        }
        assert!(last < mesh.triangles() / 2);
    }
}

#[test]
fn a_closed_mesh_stays_closed_and_right_side_out() {
    for keep in [0.5, 0.1, 0.001] {
        let (now, _) = made(&ball(24, 16), |m| decimate(m, keep, 0.0));
        whole(&now);
    }
    let parts = beside(&ball(12, 8), &inside_out(&ball(12, 8)), [9.0, 0.0, 0.0]);
    let (now, _) = made(&parts, |m| decimate(m, 0.3, 0.0));
    whole(&now);
    assert!(now.points.values().any(|p| p.at[0] < 3.0));
    assert!(now.points.values().any(|p| p.at[0] > 6.0));
}

#[test]
fn rings_shells_and_rough_balls_stay_whole_however_few_triangles_are_left() {
    // A shell with a hole through it, a closed cylinder, and a ball no two of whose points are equally far out.
    let holed = sheet(6, 6, &[[2, 2], [3, 2]], |i, j| {
        ((i * i + 3 * j) % 7) as f32 * 0.1
    });
    let mut ring = soft(holed);
    solidify(&mut ring, 0.5, 0.0).unwrap();
    let tube = shape(&Prim::Cylinder {
        radius: 1.0,
        height: 3.0,
        sides: 24,
        ends: true,
    });
    let mut rough = ball(16, 12);
    for (id, p) in &mut rough.points {
        let by = 1.0 + (id * 7919 % 13) as f32 * 0.02;
        p.at = p.at.map(|x| x * by);
    }
    for mesh in [ring, tube, soft(rough)] {
        whole(&mesh);
        for (keep, tolerance) in [(0.7, 0.0), (0.4, 0.0), (0.001, 0.0), (0.001, 0.15)] {
            let (now, _) = made(&mesh, |m| decimate(m, keep, tolerance));
            whole(&now);
            assert_eq!(count_of(&now, FindingKind::NoArea), 0);
            only_old(&now, &mesh);
            if tolerance > 0.0 {
                let (a, b) = (triangles_in(&mesh, None), triangles_in(&now, None));
                let off = farthest(&a, &b).max(farthest(&b, &a));
                assert!(off <= f64::from(tolerance) + 1e-6, "{off}");
                assert!(b.len() < a.len());
            }
        }
    }
}

#[test]
fn borders_seams_and_hard_edges_keep_their_lines() {
    // The seam at x = 4 is straight: it is still there from side to side, and nothing of it lies elsewhere.
    let mesh = seamed(flat(8, 8), 4.0);
    let (now, _) = made(&mesh, |m| decimate(m, 0.001, 0.0001));
    assert_eq!((now.points.len(), now.faces.len()), (6, 4));
    assert_eq!(seams(&now), (2, 0));
    only_old(&now, &mesh);
    // A hole in a flat sheet keeps its shape.
    let holed = sheet(9, 9, &[[4, 4]], |_, _| 0.0);
    let (now, _) = made(&holed, |m| decimate(m, 0.001, 0.0001));
    assert_eq!(count_of(&now, FindingKind::OpenEdges), 8);
    assert_eq!(now.points.len(), 8);
    // A hard line across a smooth sheet.
    let mut mesh = hills(8, 8);
    let edges = (0..8).map(|j| [4 + j * 9, 13 + j * 9]).collect();
    Op::Edges { edges, hard: true }.on(&mut mesh).unwrap();
    let (now, _) = made(&mesh, |m| decimate(m, 0.2, 0.0));
    let hard: Vec<Edge> = (topo::edges(&now).iter())
        .filter(|(_, s)| kind_of(&now, s) & HARD != 0)
        .map(|(e, _)| *e)
        .collect();
    assert!(!hard.is_empty());
    assert!((hard.iter()).all(|e| at(&now, e.0)[0] == 4.0 && at(&now, e.1)[0] == 4.0));
    let long: f32 = (hard.iter())
        .map(|e| (at(&now, e.0)[1] - at(&now, e.1)[1]).abs())
        .sum();
    assert_eq!(long, 8.0);
    // A box of many squares becomes a box of two triangles a side.
    let mut squares = cube(2.0);
    let faces = squares.faces.keys().copied().collect();
    Op::Subdivide { faces, cuts: 4 }.on(&mut squares).unwrap();
    let (now, _) = made(&squares, |m| decimate(m, 0.001, 0.0001));
    assert_eq!((now.points.len(), now.faces.len()), (8, 12));
    whole(&now);
}

#[test]
fn bones_frames_and_faces_of_no_area_go_through() {
    let mesh = boned(hills(10, 10));
    let (now, _) = made(&mesh, |m| decimate(m, 0.3, 0.0));
    weights_add_up(&now);
    only_old(&now, &mesh);
    let mesh = framed(hills(10, 10));
    let (now, _) = made(&mesh, |m| decimate(m, 0.3, 0.0));
    only_old(&now, &mesh);
    let (now, _) = made(&with_a_line(), |m| decimate(m, 0.5, 0.0));
    assert!(now.faces.len() <= 5);
    let mut twice = flat(4, 4);
    add(&mut twice, &[0, 1, 1]);
    let (_, notes) = made(&twice, |m| decimate(m, 0.5, 0.0));
    says(&notes, "1 face names one point twice");
    let body = taken(Kind::Character, &body_444());
    assert_eq!(made(&body, |m| decimate(m, 0.5, 0.0)).0, body);
}

#[test]
fn a_decimation_refuses_what_it_cannot_make() {
    let mesh = flat(2, 2);
    let of = |keep, tolerance| move |m: &mut EditMesh| decimate(m, keep, tolerance);
    refused(&mesh, of(0.0, 0.0), &["above 0, up to 1"]);
    refused(&mesh, of(1.5, 0.0), &["up to 1"]);
    refused(&mesh, of(f32::NAN, 0.0), &["up to 1"]);
    refused(&mesh, of(0.5, -0.1), &["0 (no limit) or more"]);
    refused(&mesh, of(0.5, f32::NAN), &["0 (no limit) or more"]);
    refused(&wheel(400_003), of(0.5, 0.0), &["400001 faces"]);
    let mut lost = mesh;
    lost.points.get_mut(&4).unwrap().at[2] = f32::NAN;
    refused(&lost, of(0.5, 0.0), &["Point 4"]);
}

// How long each takes

#[test]
fn fifty_thousand_triangles_are_done_in_good_time() {
    let timed = |what: &str, mesh: &EditMesh, build: &dyn Fn(&mut EditMesh) -> Result<Notes>| {
        let mut now = mesh.clone();
        let start = Instant::now();
        let notes = build(&mut now).unwrap();
        println!(
            "{what}: {} triangles to {} in {:?}. {notes:?}",
            mesh.triangles(),
            now.triangles(),
            start.elapsed()
        );
    };
    let sheet = hills(160, 160);
    timed("triangulate", &sheet, &|m| triangulate(m));
    timed("array", &sheet, &|m| array(m, 4, [160.0, 0.0, 0.0], 0.01));
    timed("solidify", &sheet, &|m| solidify(m, 0.2, 0.0));
    timed("subdivide", &sheet, &|m| subdivide_smooth(m, 1));
    timed("decimate to half", &sheet, &|m| decimate(m, 0.5, 0.0));
    timed("decimate to a tenth", &sheet, &|m| decimate(m, 0.1, 0.0));
    timed("decimate by tolerance", &sheet, &|m| {
        decimate(m, 0.01, 0.05)
    });
    let mut boxes = cube(2.0);
    array(&mut boxes, 4_200, [3.0, 0.0, 0.0], 0.0).unwrap();
    timed("bevel", &boxes, &|m| bevel_sharp(m, 30.0, 0.2, 1));
    // One point that every triangle has.
    let wheel = wheel(50_002);
    timed("decimate a wheel", &wheel, &|m| decimate(m, 0.1, 0.0));
    timed("subdivide a wheel", &wheel, &|m| subdivide_smooth(m, 1));
}
