//! What a mesh is found to be, and what an edit is found to have done ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::file::bake;
use crate::edit::ops::{How, Op};
use crate::edit::tests::{body_444, square, taken};
use crate::scene::prim::{Prim, make};

const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// A mesh through these points, each corner's UV its point's X and Y and every normal up; its places in the file are
/// those of a file that holds a vertex a point and each face's triangles in turn.
fn sheet(points: &[[f32; 3]], faces: &[&[PointId]]) -> EditMesh {
    let mut mesh = EditMesh::new(Kind::Item);
    for &at in points {
        let (skin, frames) = (None, Vec::new());
        mesh.add_point(Point { at, skin, frames }).unwrap();
    }
    let mut place = 0;
    for ids in faces {
        let corners = (ids.iter())
            .map(|&point| Corner {
                point,
                uv: [points[point as usize][0], points[point as usize][1]],
                normal: UP,
                frame_normals: Vec::new(),
                vertex: point,
            })
            .collect();
        mesh.add_face(Face { corners, place }).unwrap();
        place += ids.len() as u32 - 2;
    }
    mesh
}

/// `w` by `h` squares of side 1; the point at (x, y) is `y * (w + 1) + x`.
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

/// A box from -1 to 1 as a scene makes it: every edge hard, each side its own picture.
fn cube() -> EditMesh {
    let made = make(&Prim::Box { size: [2.0; 3] }).unwrap();
    (*made.mesh.unwrap()).clone()
}

/// The box with one normal and one UV at each point.
fn smooth_cube() -> EditMesh {
    let mut mesh = cube();
    let points = mesh.points.clone();
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.normal = points[&c.point].at.map(|x| x / 3f32.sqrt());
        c.uv = [0.5, 0.5];
        c.vertex = c.point;
    }
    mesh
}

/// The mesh as a character's of two bones, each point following both by its id.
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

/// The mesh with two vertex frames, 1 and 2 up from where it lies.
fn framed(mut mesh: EditMesh) -> EditMesh {
    mesh.frame_keys = vec![7, 9];
    for p in mesh.points.values_mut() {
        p.frames = [1.0, 2.0]
            .map(|up| [p.at[0], p.at[1], p.at[2] + up])
            .to_vec();
    }
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.frame_normals = vec![c.normal; 2];
    }
    mesh
}

fn kinds(findings: &[Finding]) -> Vec<FindingKind> {
    findings.iter().map(|f| f.kind).collect()
}

fn find(findings: &[Finding], kind: FindingKind) -> Finding {
    (findings.iter().find(|f| f.kind == kind))
        .unwrap_or_else(|| panic!("no {kind:?} in {findings:?}"))
        .clone()
}

/// The one finding of the mesh beside its open edges, and whether it stops an export.
fn only(mesh: &EditMesh) -> Finding {
    let mut report = report(mesh);
    report.findings.retain(|f| f.kind != FindingKind::OpenEdges);
    assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
    let found = report.findings.remove(0);
    assert_eq!(found.level, found.kind.level());
    found
}

fn edited(mesh: &EditMesh, op: &Op) -> (EditMesh, Review) {
    let mut now = mesh.clone();
    op.on(&mut now).unwrap();
    let said = review(mesh, &now);
    (now, said)
}

/// The mesh with no place in any file, so that the bake writes the file whole.
fn loose(mut mesh: EditMesh) -> EditMesh {
    for face in mesh.faces.values_mut() {
        face.place = NO_PLACE;
    }
    mesh
}

#[test]
fn a_closed_box_has_nothing_to_report() {
    let said = report(&smooth_cube());
    assert_eq!(said.findings, []);
    assert!(!said.stops());
    assert_eq!((said.points, said.faces), (8, 6));
    let (count, most) = (12, 200_000);
    assert_eq!(said.triangles, Held { count, most });
    let (count, most) = (8, 65_536);
    assert_eq!(said.vertices, Held { count, most });
}

#[test]
fn an_open_plane_has_one_border_and_nothing_stops() {
    let said = report(&grid(2, 1, &[]));
    assert!(!said.stops());
    assert_eq!(kinds(&said.findings), [FindingKind::OpenEdges]);
    let open = &said.findings[0];
    assert_eq!((open.count, open.borders), (6, Some(1)));
    assert_eq!(open.edges, [[0, 1], [0, 3], [1, 2], [2, 5], [3, 4], [4, 5]]);
    assert_eq!(
        open.words,
        "6 edges have a face on one side only, along 1 border. That is often meant, as around a blade or a cloak"
    );
}

#[test]
fn borders_are_told_apart_and_listed_one_after_the_other() {
    let open = |mesh: &EditMesh| find(&report(mesh).findings, FindingKind::OpenEdges);
    // Two holes apart, in a sheet with a rim of 16.
    let apart = open(&grid(5, 3, &[[1, 1], [3, 1]]));
    assert_eq!((apart.count, apart.borders), (16 + 8, Some(3)));
    assert_eq!(apart.edges[16..20], [[7, 8], [7, 13], [8, 14], [13, 14]]);
    assert_eq!(apart.edges[20..], [[9, 10], [9, 15], [10, 16], [15, 16]]);
    // Two squares that share a point only have a border each; two holes that do have one, round both.
    let sheets = open(&grid(2, 2, &[[1, 0], [0, 1]]));
    assert_eq!((sheets.count, sheets.borders), (8, Some(2)));
    assert_eq!(sheets.edges[..4], [[0, 1], [0, 3], [1, 4], [3, 4]]);
    let holes = open(&grid(4, 4, &[[1, 1], [2, 2]]));
    assert_eq!((holes.count, holes.borders), (16 + 8, Some(2)));
}

#[test]
fn a_face_turned_over_is_named_by_its_edge_and_by_its_normals() {
    let mut mesh = grid(3, 1, &[]);
    mesh.faces.get_mut(&2).unwrap().corners[1..].reverse();
    let said = report(&mesh);
    let wound = find(&said.findings, FindingKind::WoundAgainst);
    assert_eq!((wound.count, wound.level), (1, Level::Note));
    assert_eq!(
        (&wound.edges[..], &wound.faces[..]),
        (&[[2, 6]][..], &[1, 2][..])
    );
    assert!(wound.words.starts_with("1 edge joins two faces"));
    let normals = find(&said.findings, FindingKind::NormalsAgainst);
    assert_eq!((normals.count, &normals.faces[..]), (1, &[2][..]));
    // Flipped as the edit does it, normals too, it is still wound against its neighbour but lit from its own side.
    let (_, said) = edited(&grid(3, 1, &[]), &Op::Flip { faces: vec![2] });
    assert_eq!(kinds(&said.findings)[0], FindingKind::WoundAgainst);
    assert!(!kinds(&said.findings).contains(&FindingKind::NormalsAgainst));
}

#[test]
fn a_file_whose_normals_all_point_the_other_way_is_consistent_in_itself() {
    let mut mesh = grid(3, 1, &[]);
    for c in mesh.faces.values_mut().flat_map(|f| &mut f.corners) {
        c.normal = [0.0, 0.0, -1.0];
    }
    assert_eq!(kinds(&report(&mesh).findings), [FindingKind::OpenEdges]);
    // A normal that lies in its face points to neither side.
    mesh.faces.get_mut(&0).unwrap().corners[0].normal = [1.0, 0.0, 0.0];
    let said = kinds(&report(&mesh).findings);
    assert!(!said.contains(&FindingKind::NormalsAgainst));
}

#[test]
fn an_edge_three_faces_share_is_named() {
    let at = [
        [0.0; 3],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.5, -1.0, 0.0],
    ];
    let found = only(&sheet(&at, &[&[0, 1, 2], &[1, 0, 3], &[1, 0, 4]]));
    assert_eq!(found.kind, FindingKind::ForkedEdges);
    assert_eq!((found.count, &found.edges[..]), (1, &[[0, 1]][..]));
    assert_eq!(found.words, "1 edge has more than two faces along it");
}

#[test]
fn a_point_of_no_face_is_named_and_not_counted_as_a_vertex() {
    let mut mesh = grid(1, 1, &[]);
    let (at, skin, frames) = ([9.0; 3], None, Vec::new());
    let id = mesh.add_point(Point { at, skin, frames }).unwrap();
    let found = only(&mesh);
    assert_eq!(found.kind, FindingKind::UnusedPoints);
    assert_eq!((found.count, &found.points[..]), (1, &[id][..]));
    assert_eq!(report(&mesh).vertices.count, 4);
}

#[test]
fn faces_with_no_area_are_told_from_thin_ones_and_from_those_that_repeat_a_point() {
    // Far out and in a row; then as thin as the file's numbers go there.
    let line = [
        [1000.0, 0.0, 0.0],
        [1001.0, 0.0, 0.0],
        [1002.0, 0.0, 0.0],
        [1001.0, 1e-4, 0.0],
    ];
    let found = only(&sheet(&line[..3], &[&[0, 1, 2]]));
    assert_eq!((found.kind, found.count), (FindingKind::NoArea, 1));
    assert_eq!((&found.faces[..], found.level), (&[0][..], Level::Note));
    let thin = sheet(&[line[0], line[2], line[3]], &[&[0, 1, 2]]);
    assert_eq!(kinds(&report(&thin).findings), [FindingKind::OpenEdges]);

    let mut twice = grid(1, 1, &[]);
    let mut corners = twice.faces[&0].corners[..3].to_vec();
    corners[2] = corners[1].clone();
    let id = (twice.add_face(Face { corners, place: 2 })).unwrap();
    // Its own edge is walked there and back, on top of the square's.
    let found = find(&report(&twice).findings, FindingKind::RepeatedPoints);
    assert_eq!((found.count, &found.faces[..]), (1, &[id][..]));
    assert!(!kinds(&report(&twice).findings).contains(&FindingKind::NoArea));
}

#[test]
fn a_face_whose_triangles_fold_is_named_and_is_written_all_the_same() {
    // An arrow head, begun beside the corner that bends in.
    let arrow = [
        [0.0, 0.0, 0.0],
        [1.0, 0.5, 0.0],
        [2.0, 0.0, 0.0],
        [1.0, 2.0, 0.0],
    ];
    let mesh = sheet(&arrow, &[&[0, 1, 2, 3]]);
    let found = only(&mesh);
    assert_eq!(found.kind, FindingKind::FoldedFaces);
    assert_eq!((found.count, &found.faces[..]), (1, &[0][..]));
    assert_eq!(found.level, Level::Note);
    bake(&mut mesh.clone(), &square()).unwrap();
    // Begun at that corner its triangles fill it; so do those of a square with a point along its first side.
    let whole = sheet(&arrow, &[&[1, 2, 3, 0]]);
    assert_eq!(kinds(&report(&whole).findings), [FindingKind::OpenEdges]);
    let row = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];
    let row = sheet(&row, &[&[0, 1, 2, 3, 4]]);
    assert_eq!(kinds(&report(&row).findings), [FindingKind::OpenEdges]);
}

#[test]
fn seams_are_counted_apart_for_uvs_and_normals_with_what_each_costs() {
    let mut mesh = grid(2, 1, &[]);
    for c in &mut mesh.faces.get_mut(&1).unwrap().corners {
        c.uv[0] += 10.0;
    }
    let found = only(&mesh);
    assert_eq!(found.kind, FindingKind::UvSeams);
    assert_eq!((&found.points[..], found.extra), (&[1, 4][..], Some(2)));
    assert_eq!(
        found.words,
        "2 points lie on a UV seam: the file holds 2 more vertices for that"
    );
    assert_eq!(report(&mesh).vertices.count, 8);
    // Split by its normal as well, point 1 still becomes two vertices, not three.
    mesh.faces.get_mut(&1).unwrap().corners[0].normal = [0.0, 0.6, 0.8];
    let said = report(&mesh);
    let hard = find(&said.findings, FindingKind::NormalSeams);
    assert_eq!((&hard.points[..], hard.extra), (&[1][..], Some(1)));
    assert_eq!(said.vertices.count, 8);

    // A box: three normals at each of eight points, 24 vertices.
    let said = report(&cube());
    assert_eq!(
        kinds(&said.findings),
        [FindingKind::UvSeams, FindingKind::NormalSeams]
    );
    let hard = find(&said.findings, FindingKind::NormalSeams);
    assert_eq!((hard.count, hard.extra), (8, Some(16)));
    assert_eq!(said.vertices.count, 24);
}

#[test]
fn the_vertices_counted_are_those_the_bake_writes() {
    let mut split = framed(grid(2, 2, &[]));
    // A corner that differs in one vertex frame's normal alone is a vertex of its own.
    split.faces.get_mut(&3).unwrap().corners[0].frame_normals[1] = [1.0, 0.0, 0.0];
    assert_eq!(report(&split).vertices.count, 10);
    for mesh in [cube(), smooth_cube(), split] {
        let said = report(&mesh);
        let baked = bake(&mut loose(mesh), &square()).unwrap();
        let held = crate::edit::file::counts(Kind::Item, &baked.bytes).unwrap();
        assert_eq!(
            (held.vertices, held.triangles),
            (said.vertices.count, said.triangles.count)
        );
    }
}

#[test]
fn numbers_that_are_none_are_noted_since_the_file_is_written_with_them() {
    let mut mesh = grid(2, 1, &[]);
    mesh.points.get_mut(&0).unwrap().at[1] = f32::NAN;
    let found = only(&mesh);
    assert_eq!(found.kind, FindingKind::PointNumbers);
    assert_eq!((found.count, &found.points[..]), (1, &[0][..]));
    assert_eq!(found.level, Level::Note);
    bake(&mut loose(mesh), &square()).unwrap();

    let mut mesh = grid(2, 1, &[]);
    mesh.faces.get_mut(&1).unwrap().corners[2].uv[0] = f32::INFINITY;
    let found = only(&mesh);
    assert_eq!(found.kind, FindingKind::CornerNumbers);
    assert_eq!((found.count, &found.faces[..]), (1, &[1][..]));
    bake(&mut loose(mesh), &square()).unwrap();

    let mut mesh = boned(grid(1, 1, &[]));
    mesh.points.get_mut(&3).unwrap().skin = Some(Skin {
        bones: [0, 1, 0],
        weights: [f32::NAN, 0.5, 0.0],
    });
    let found = only(&mesh);
    assert_eq!(found.kind, FindingKind::PointNumbers);
    assert_eq!(found.points, [3]);
    bake(&mut loose(mesh), &body_444()).unwrap();
}

/// The report stops, for this alone, and the bake refuses the mesh.
fn stops(mesh: &EditMesh, kind: FindingKind) -> Finding {
    let said = report(mesh);
    assert!(said.stops());
    let found = find(&said.findings, kind);
    let stopping: Vec<_> = (said.findings.iter())
        .filter(|f| f.level == Level::Stop)
        .collect();
    assert_eq!(stopping, [&said.findings[0]]);
    assert_eq!(found, said.findings[0]);
    let before = match mesh.kind {
        Kind::Item => square(),
        Kind::Character => body_444(),
    };
    bake(&mut loose(mesh.clone()), &before).unwrap_err();
    found
}

#[test]
fn what_the_bake_refuses_stops() {
    let mut mesh = grid(2, 1, &[]);
    mesh.points.remove(&0);
    let found = stops(&mesh, FindingKind::BrokenFaces);
    assert_eq!((found.count, &found.faces[..]), (1, &[0][..]));
    let mut mesh = grid(2, 1, &[]);
    mesh.faces.get_mut(&1).unwrap().corners.truncate(2);
    assert_eq!(stops(&mesh, FindingKind::BrokenFaces).faces, [1]);

    let mut mesh = grid(1, 1, &[]);
    mesh.faces.clear();
    assert_eq!(stops(&mesh, FindingKind::NoTriangles).count, 1);

    // One strip of squares, two vertices a step: one step more than the file can number.
    let found = stops(&grid(32_768, 1, &[]), FindingKind::TooManyVertices);
    assert_eq!(found.count, 65_538);
    assert_eq!(
        found.words,
        "The file would hold 65538 vertices: it can number 65536 at most"
    );
    // The same square over and over: few vertices, a triangle too many.
    let square: &[PointId] = &[0, 1, 2, 3];
    let at = [[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let most = sheet(&at, &[square; 2]);
    let mut mesh = most.clone();
    let face = mesh.faces[&0].clone();
    while mesh.triangles() < MOST_TRIANGLES {
        mesh.add_face(face.clone()).unwrap();
    }
    assert!(!report(&mesh).stops(), "as many as the game reads");
    mesh.add_face(face).unwrap();
    assert_eq!(stops(&mesh, FindingKind::TooManyTriangles).count, 200_002);
}

#[test]
fn bones_and_weights_are_checked_as_the_file_is_read() {
    let mesh = boned(grid(1, 1, &[]));
    assert_eq!(kinds(&report(&mesh).findings), [FindingKind::OpenEdges]);
    let with = |bones, weights| {
        let mut mesh = mesh.clone();
        mesh.points.get_mut(&2).unwrap().skin = Some(Skin { bones, weights });
        mesh
    };
    // Within a thousandth is 1.
    let near = with([0, 1, 0], [0.5, 0.4995, 0.0]);
    assert_eq!(kinds(&report(&near).findings), [FindingKind::OpenEdges]);
    let off = with([0, 1, 0], [0.5, 0.25, 0.0]);
    let found = only(&off);
    assert_eq!(found.kind, FindingKind::WeightSums);
    assert_eq!((found.level, &found.points[..]), (Level::Note, &[2][..]));
    bake(&mut loose(off), &body_444()).unwrap();

    let found = stops(&with([0, 2, 0], [0.5, 0.5, 0.0]), FindingKind::MissingBones);
    assert_eq!((found.count, &found.points[..]), (1, &[2][..]));
    // The bone of a weight of 0 is not read, but the first bone always is.
    let unread = with([0, 9, 0], [1.0, 0.0, 0.0]);
    assert_eq!(kinds(&report(&unread).findings), [FindingKind::OpenEdges]);
    bake(&mut loose(unread), &body_444()).unwrap();
    stops(&with([9, 1, 0], [0.0, 1.0, 0.0]), FindingKind::MissingBones);

    let mut bare = mesh.clone();
    bare.points.get_mut(&1).unwrap().skin = None;
    assert_eq!(stops(&bare, FindingKind::NoSkin).points, [1]);
}

#[test]
fn a_mesh_with_vertex_frames_needs_every_point_and_corner_in_each() {
    let mesh = framed(grid(2, 1, &[]));
    assert_eq!(kinds(&report(&mesh).findings), [FindingKind::OpenEdges]);
    let mut short = mesh.clone();
    short.points.get_mut(&0).unwrap().frames.pop();
    assert_eq!(stops(&short, FindingKind::FrameMismatch).faces, [0]);
    let mut short = mesh.clone();
    let corner = &mut short.faces.get_mut(&1).unwrap().corners[0];
    corner.frame_normals.pop();
    assert_eq!(stops(&short, FindingKind::FrameMismatch).faces, [1]);
}

#[test]
fn a_finding_names_a_thousand_and_counts_them_all() {
    let mut mesh = grid(1, 1, &[]);
    for _ in 0..MOST_IDS + 500 {
        let (at, skin, frames) = ([0.0; 3], None, Vec::new());
        mesh.add_point(Point { at, skin, frames }).unwrap();
    }
    let found = only(&mesh);
    assert_eq!((found.count, found.points.len()), (1500, MOST_IDS));
    assert!(found.words.starts_with("1500 points"));
    let open = find(&report(&grid(600, 1, &[])).findings, FindingKind::OpenEdges);
    assert_eq!((open.count, open.edges.len()), (1202, MOST_IDS));
}

#[test]
fn a_report_is_sent_with_the_names_the_page_reads() {
    let sent = serde_json::to_value(report(&grid(1, 1, &[]))).unwrap();
    assert_eq!(sent["triangles"]["most"], 200_000);
    let open = &sent["findings"][0];
    assert_eq!(
        (&open["kind"], &open["level"]),
        (&"openEdges".into(), &"note".into())
    );
    assert_eq!(open["edges"][0], serde_json::json!([0, 1]));
    let mesh = grid(1, 1, &[]);
    let sent = serde_json::to_value(review(&mesh, &mesh)).unwrap();
    assert_eq!(sent["before"]["uvSeams"], 0);
    assert_eq!(sent["places"]["keptInPlace"], true);
}

// Reviews.

#[test]
fn a_mesh_beside_itself_has_not_changed() {
    let mut odd = grid(2, 1, &[]);
    odd.points.get_mut(&0).unwrap().at[0] = f32::NAN;
    for mesh in [
        cube(),
        boned(grid(2, 1, &[])),
        framed(grid(2, 1, &[])),
        taken(Kind::Item, &square()),
        odd,
    ] {
        let said = review(&mesh, &mesh);
        assert_eq!(said.lines, ["Nothing changed"]);
        assert_eq!(said.before, said.after);
        assert_eq!(said.findings, []);
        assert_eq!(said.places.kept_faces, mesh.faces.len());
        assert!(said.places.kept_in_place && !said.places.rebuilt);
    }
}

#[test]
fn an_inset_on_a_box_adds_a_ring_and_opens_nothing() {
    let op = Op::Inset {
        faces: vec![0],
        by: 0.5,
        depth: 0.0,
        each: true,
    };
    let (_, said) = edited(&cube(), &op);
    let tally = |points, faces, triangles, vertices| Tally {
        points,
        faces,
        triangles,
        vertices,
        uv_seams: said.before.uv_seams,
        normal_seams: 8,
        open_edges: 0,
    };
    assert_eq!(said.before, tally(8, 6, 12, 24));
    assert_eq!(said.after, tally(12, 10, 20, 28));
    assert_eq!((said.new_points, said.new_faces), (4, 4));
    assert_eq!(
        (said.gone_points, said.moved_points, said.gone_faces),
        (0, 0, 0)
    );
    assert_eq!(said.changed_faces, 1);
    assert_eq!((said.places.kept_faces, said.places.lost_faces), (5, 1));
    assert!(said.places.kept_in_place && said.places.rebuilt);
    assert_eq!(said.findings, []);
    assert_eq!((said.bones, said.frames), (None, None));
    assert_eq!(said.lines[0], "Points: 8 before, 12 now");
}

#[test]
fn a_deleted_face_opens_its_edges() {
    let (_, said) = edited(&cube(), &Op::Delete { faces: vec![0] });
    assert_eq!((said.gone_faces, said.gone_points), (1, 0));
    assert_eq!((said.after.open_edges, said.after.vertices), (4, 20));
    assert_eq!(kinds(&said.findings), [FindingKind::OpenEdges]);
    let open = &said.findings[0];
    assert_eq!((open.count, open.borders), (4, Some(1)));
    // The five faces left are where they were; the vertices of the sixth are named by none now.
    assert_eq!((said.places.kept_faces, said.places.lost_faces), (5, 0));
    assert_eq!(said.places.lost_vertices, 4);
    assert!(said.places.kept_in_place && said.places.rebuilt);
    let last = said.lines.last().unwrap();
    assert!(
        last.starts_with("New with this edit: 4 edges have a face on one side only"),
        "{last}"
    );
    // In a sheet that was open already, only the hole is new.
    let (_, said) = edited(&grid(3, 3, &[]), &Op::Delete { faces: vec![4] });
    assert_eq!((said.before.open_edges, said.after.open_edges), (12, 16));
    let open = &said.findings[0];
    assert_eq!((open.count, open.borders), (4, Some(1)));
    assert_eq!(open.edges, [[5, 6], [5, 9], [6, 10], [9, 10]]);
}

#[test]
fn a_cut_through_a_border_and_a_dissolve_that_joins_it_again_open_nothing() {
    let mesh = grid(2, 1, &[]);
    let op = Op::LoopCut {
        edge: [0, 3],
        cuts: 3,
        at: 0.5,
    };
    let (_, said) = edited(&mesh, &op);
    assert_eq!((said.before.open_edges, said.after.open_edges), (6, 12));
    assert_eq!(said.findings, []);

    let op = Op::DissolveEdges {
        edges: vec![[1, 4]],
    };
    let (now, said) = edited(&mesh, &op);
    assert_eq!((said.before.faces, said.after.faces), (2, 1));
    assert_eq!(
        (said.new_faces, said.gone_faces, said.changed_faces),
        (0, 1, 1)
    );
    assert_eq!(said.after.open_edges, now.points.len());
    assert_eq!(said.findings, []);
    assert_eq!(said.places.lost_faces, 1);
    assert!(said.places.rebuilt);
}

#[test]
fn a_bevel_along_a_uv_seam_is_said_to_close_it_and_a_cut_across_one_to_lengthen_it() {
    let mut mesh = grid(2, 1, &[]);
    for c in &mut mesh.faces.get_mut(&1).unwrap().corners {
        c.uv[0] += 10.0;
    }
    let op = Op::Bevel {
        edges: vec![[1, 4]],
        width: 0.25,
        segments: 1,
    };
    // The band takes the UVs of both sides, so where the seam was no point is split any more.
    let (_, said) = edited(&mesh, &op);
    assert_eq!((said.before.uv_seams, said.after.uv_seams), (2, 0));
    assert_eq!((said.before.vertices, said.after.vertices), (8, 8));
    assert_eq!((said.new_points, said.gone_points), (4, 2));
    assert_eq!((said.before.faces, said.after.faces), (2, 3));
    assert!((said.lines).contains(&"Points on a UV seam: 2 before, 0 now".to_owned()));
    // The border runs on through the new points: nothing was opened.
    assert_eq!((said.before.open_edges, said.after.open_edges), (6, 8));
    assert_eq!(said.findings, []);

    let op = Op::Cut {
        edges: vec![[1, 4]],
        at: 0.5,
    };
    let (_, said) = edited(&mesh, &op);
    assert_eq!((said.before.uv_seams, said.after.uv_seams), (2, 3));
    assert_eq!((said.before.vertices, said.after.vertices), (8, 10));
    assert_eq!(kinds(&said.findings), [FindingKind::UvSeams]);
    let seam = &said.findings[0];
    assert_eq!((&seam.points[..], seam.extra), (&[6][..], Some(1)));
}

#[test]
fn a_mirrored_copy_welded_to_its_half_moves_the_border_and_opens_none() {
    let op = |weld, at| Op::Mirror {
        faces: vec![0],
        axis: 0,
        at,
        copy: true,
        weld,
    };
    let mesh = grid(1, 1, &[]);
    let (_, said) = edited(&mesh, &op(0.125, 1.0));
    assert_eq!((said.before.points, said.after.points), (4, 6));
    assert_eq!((said.before.open_edges, said.after.open_edges), (4, 6));
    assert_eq!((said.after.vertices, said.after.uv_seams), (6, 0));
    assert_eq!(said.findings, []);
    assert_eq!((said.places.kept_faces, said.places.lost_faces), (1, 0));
    assert!(said.places.kept_in_place && said.places.rebuilt);
    // Apart from it, the copy has a border of its own.
    let (_, said) = edited(&mesh, &op(0.0, 3.0));
    let open = find(&said.findings, FindingKind::OpenEdges);
    assert_eq!((open.count, open.borders), (4, Some(1)));
}

#[test]
fn new_points_of_a_character_mesh_are_counted_by_where_their_weights_come_from() {
    let mesh = boned(grid(2, 1, &[]));
    // Points 0 and 1 follow their bones by other weights, 0 and 3 by the same.
    let cut = |edge| Op::Cut {
        edges: vec![edge],
        at: 0.5,
    };
    let (_, said) = edited(&mesh, &cut([0, 1]));
    let whole = BoneReview {
        new_points: 1,
        mixed: 1,
        changed: 0,
        off: 0,
        add_up: true,
    };
    assert_eq!(said.bones, Some(whole));
    assert!((said.lines).contains(&"The weights of every point add up to 1".to_owned()));
    assert!(
        (said.lines).contains(
            &"1 new point, 1 of them with weights mixed from the points around".to_owned()
        )
    );
    let (_, said) = edited(&mesh, &cut([0, 3]));
    assert_eq!(said.bones, Some(BoneReview { mixed: 0, ..whole }));

    let op = Op::Weights {
        points: vec![0, 1],
        bones: [1, 0, 0],
        weights: [1.0, 0.0, 0.0],
    };
    let (mut now, said) = edited(&mesh, &op);
    let bones = said.bones.unwrap();
    assert_eq!((bones.new_points, bones.changed), (0, 2));
    assert!(!said.places.rebuilt);
    now.points.get_mut(&5).unwrap().skin = Some(Skin {
        bones: [0, 1, 0],
        weights: [0.5, 0.0, 0.0],
    });
    let said = review(&mesh, &now);
    let bones = said.bones.unwrap();
    assert_eq!((bones.changed, bones.off, bones.add_up), (3, 1, false));
    assert_eq!(kinds(&said.findings), [FindingKind::WeightSums]);
}

#[test]
fn new_points_have_a_place_in_every_vertex_frame_and_old_ones_are_said_to_move() {
    let mesh = framed(grid(2, 1, &[]));
    let op = Op::LoopCut {
        edge: [0, 3],
        cuts: 1,
        at: 0.5,
    };
    let (mut now, said) = edited(&mesh, &op);
    let whole = FrameReview {
        frames: 2,
        new_points: 3,
        complete: true,
        moved: 0,
    };
    assert_eq!(said.frames, Some(whole));
    assert!((said.lines).contains(
        &"3 new points all have a position in each of the 2 vertex frames of the mesh".to_owned()
    ));
    let last = *now.points.keys().last().unwrap();
    now.points.get_mut(&last).unwrap().frames.pop();
    let said = review(&mesh, &now);
    assert!(!said.frames.unwrap().complete);
    assert_eq!(kinds(&said.findings), [FindingKind::FrameMismatch]);

    let op = Op::Transform {
        points: vec![0, 1],
        m: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.5],
        ],
        how: How::Move,
    };
    let (_, said) = edited(&mesh, &op);
    assert_eq!((said.moved_points, said.frames.unwrap().moved), (2, 2));
    assert_eq!(said.before, said.after);
    assert_eq!(said.changed_faces, 0);
    assert!(said.places.kept_in_place && !said.places.rebuilt);
    assert_eq!(said.places.lost_vertices, 0);
    assert_eq!(said.lines[0], "2 points moved");
}

#[test]
fn a_corner_that_parts_from_its_vertex_makes_the_file_anew() {
    let mesh = grid(2, 1, &[]);
    let shift = |corners: Vec<[u32; 2]>| Op::Uv {
        corners,
        m: [[1.0, 0.0, 0.5], [0.0, 1.0, 0.0]],
    };
    // Point 1 is corner 1 of face 0 and corner 0 of face 1, and one vertex of the file.
    let (_, said) = edited(&mesh, &shift(vec![[0, 1], [1, 0]]));
    assert!(!said.places.rebuilt);
    assert_eq!((said.changed_faces, said.after.vertices), (2, 6));
    let (_, said) = edited(&mesh, &shift(vec![[0, 1]]));
    assert!(said.places.rebuilt);
    assert_eq!((said.changed_faces, said.after.vertices), (1, 7));
    assert_eq!(said.places.lost_faces, 0);
}

#[test]
fn a_vertex_that_lost_its_place_is_never_said_to_have_kept_it() {
    // A mesh as it is after a file was written anew: every corner has a place again, but not the one it had. (A
    // client's mesh with vertices that repeat another comes back so from any edit that rebuilds it.)
    let mesh = grid(2, 1, &[]);
    let most = (mesh.faces.values().flat_map(|f| &f.corners))
        .map(|c| c.vertex)
        .max()
        .unwrap();
    let mut now = mesh.clone();
    let corner = &mut now.faces.get_mut(&0).unwrap().corners[0];
    let old = corner.vertex;
    // Its vertex is another one of the file now, and no corner names the old one: every other corner of that
    // point goes with it, so that no vertex has two kinds of corner.
    let point = corner.point;
    for c in now.faces.values_mut().flat_map(|f| &mut f.corners) {
        if c.point == point && c.vertex == old {
            c.vertex = most + 1;
        }
    }
    let said = review(&mesh, &now);
    assert_eq!((said.places.lost_vertices, said.places.lost_faces), (1, 0));
    assert!(said.places.rebuilt);
    let words = said.lines.join("\n");
    assert!(words.contains("0 faces and 1 vertex lost their place in the file"));
    assert!(words.contains("The file is written anew as a whole"));
    assert!(!words.contains("still has its place"));
}

#[test]
fn a_large_mesh_is_looked_at_in_one_go() {
    // 316 by 316 squares, each two triangles: 199,712 of them.
    let (w, h) = (316u32, 316u32);
    let points: Vec<[f32; 3]> = (0..=h)
        .flat_map(|y| (0..=w).map(move |x| [x as f32, y as f32, 0.0]))
        .collect();
    let faces: Vec<[u32; 3]> = (0..h)
        .flat_map(|y| (0..w).map(move |x| y * (w + 1) + x))
        .flat_map(|a| [[a, a + 1, a + w + 2], [a, a + w + 2, a + w + 1]])
        .collect();
    let mesh = sheet(&points, &faces.iter().map(|f| &f[..]).collect::<Vec<_>>());
    let start = std::time::Instant::now();
    let said = report(&mesh);
    let one = start.elapsed();
    assert_eq!((said.triangles.count, said.findings.len()), (199_712, 2));
    let mut now = mesh.clone();
    Op::Delete { faces: vec![1000] }.on(&mut now).unwrap();
    let start = std::time::Instant::now();
    let changed = review(&mesh, &now);
    let two = start.elapsed();
    assert_eq!(changed.findings[0].count, 3);
    println!(
        "199,712 triangles: report {} ms, review {} ms",
        one.as_millis(),
        two.as_millis()
    );
}
