#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::ops::{How, Op};
use crate::edit::tests::{
    Vertex, body_333, body_444, item, point_at, square, square_vertices, taken,
};
use crate::legacy::convert::{Reshape, reshape};

fn slide(points: Vec<u32>, by: [f64; 3]) -> Op {
    Op::Transform {
        points,
        m: [
            [1.0, 0.0, 0.0, by[0]],
            [0.0, 1.0, 0.0, by[1]],
            [0.0, 0.0, 1.0, by[2]],
        ],
        how: How::Move,
    }
}

/// The places where two files of one length differ.
fn differ(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

#[test]
fn a_mesh_nobody_changed_bakes_to_the_same_bytes() {
    for (kind, bytes) in [
        (Kind::Item, square()),
        (Kind::Character, body_333()),
        (Kind::Character, body_444()),
    ] {
        let mut mesh = taken(kind, &bytes);
        let baked = bake(&mut mesh, &bytes).unwrap();
        assert!(!baked.rebuilt);
        assert_eq!(baked.bytes, bytes, "{kind:?}");
        assert!(baked.notes.is_empty());
    }
}

#[test]
fn vertices_that_differ_only_in_their_uv_are_one_point_and_a_vertex_no_triangle_names_is_not_taken()
{
    let mesh = taken(Kind::Item, &square());
    assert_eq!((mesh.points.len(), mesh.faces.len()), (4, 2));
    let corner = point_at(&mesh, [1.0, 1.0, 0.0]);
    let uses: Vec<u32> = (mesh.faces.values().flat_map(|f| &f.corners))
        .filter(|c| c.point == corner)
        .map(|c| c.vertex)
        .collect();
    assert_eq!(uses, [2, 4]);
    assert_eq!(mesh.points[&corner].frames, [[1.0, 1.0, 1.0]]);
    assert_eq!((mesh.frame_keys.clone(), mesh.span), (vec![7], 3));
}

#[test]
fn a_moved_point_writes_its_own_numbers_in_every_vertex_and_frame_that_stores_it_and_nothing_else()
{
    let bytes = square();
    let mut mesh = taken(Kind::Item, &bytes);
    let corner = point_at(&mesh, [1.0, 1.0, 0.0]);
    slide(vec![corner], [0.0, 0.0, 2.0]).on(&mut mesh).unwrap();
    let baked = bake(&mut mesh, &bytes).unwrap();
    assert!(!baked.rebuilt);
    // The name is 3 bytes: vertices start at 11, 32 bytes each, Z at +8. Frames: after 6 vertices and 2 triangles
    // (4 + 12 bytes), the span, the count and the key, 24 bytes a vertex.
    let frame = 11 + 6 * 32 + 16 + 12;
    let z = |start: usize| (start + 8..start + 12).collect::<Vec<usize>>();
    let mut expected = [
        z(11 + 2 * 32),
        z(11 + 4 * 32),
        z(frame + 2 * 24),
        z(frame + 4 * 24),
    ]
    .concat();
    expected.retain(|&i| bytes[i] != baked.bytes[i]);
    assert_eq!(differ(&bytes, &baked.bytes), expected);
    let read = crate::legacy::read(Reader::Item, &baked.bytes, false, 0)
        .unwrap()
        .model;
    assert_eq!(read.meshes[0].positions[2 * 3 + 2], 2.0);
    assert_eq!(read.meshes[0].positions[4 * 3 + 2], 2.0);
    assert_eq!(
        read.vertex_animation.unwrap().frames[0].positions[4 * 3 + 2],
        3.0
    );
    assert!(baked.bytes.ends_with(b"tail"));
}

#[test]
fn an_extrude_writes_the_file_whole_carries_the_frames_and_says_what_it_left_behind() {
    let bytes = square();
    let mut mesh = taken(Kind::Item, &bytes);
    let made = Op::Extrude {
        faces: vec![0],
        by: [0.0, 0.0, 1.0],
    }
    .on(&mut mesh)
    .unwrap();
    assert_eq!(made.faces, [0]);
    // The first triangle lifted, three sides of four corners under it, the second triangle as it was.
    assert_eq!(
        (mesh.points.len(), mesh.faces.len(), mesh.triangles()),
        (7, 5, 8)
    );
    let baked = bake(&mut mesh, &bytes).unwrap();
    assert!(baked.rebuilt);
    assert!(
        baked
            .notes
            .iter()
            .any(|n| n.starts_with("4 bytes after the mesh")),
        "{:?}",
        baked.notes
    );
    assert!(
        baked
            .notes
            .iter()
            .any(|n| n.starts_with("1 vertices no triangle names")),
        "{:?}",
        baked.notes
    );
    let read = crate::legacy::read(Reader::Item, &baked.bytes, false, 0)
        .unwrap()
        .model;
    let m = &read.meshes[0];
    assert_eq!(m.indices.len() / 3, 8);
    // The lifted corner at (1, 1) stands at 1 in the mesh and at 2 in the frame that lifts everything by 1.
    let frames = read.vertex_animation.unwrap();
    let lifted: Vec<usize> = (0..m.positions.len() / 3)
        .filter(|&v| m.positions[v * 3..v * 3 + 3] == [1.0, 1.0, 1.0])
        .collect();
    assert!(!lifted.is_empty());
    assert!(
        lifted
            .iter()
            .all(|&v| frames.frames[0].positions[v * 3 + 2] == 2.0)
    );
    assert_eq!(frames.frames[0].key, 7);
    // A side's normal points away from the lifted face's middle, as the file's own normals point from its winding.
    let side = (mesh.faces.values())
        .find(|f| f.corners.len() == 4)
        .unwrap();
    assert_eq!(side.corners[0].normal[2], 0.0);

    // Its corners know their new places: the next small edit is written in place.
    let top = point_at(&mesh, [0.0, 0.0, 1.0]);
    slide(vec![top], [0.5, 0.0, 0.0]).on(&mut mesh).unwrap();
    let again = bake(&mut mesh, &baked.bytes).unwrap();
    assert!(!again.rebuilt);
    assert_eq!(again.bytes.len(), baked.bytes.len());
    assert!(!differ(&baked.bytes, &again.bytes).is_empty());
}

#[test]
fn the_same_edits_on_the_same_file_give_the_same_bytes() {
    let run = || {
        let bytes = square();
        let mut mesh = taken(Kind::Item, &bytes);
        Op::Extrude {
            faces: vec![1],
            by: [0.0, 0.5, 1.0],
        }
        .on(&mut mesh)
        .unwrap();
        let first = bake(&mut mesh, &bytes).unwrap().bytes;
        Op::Cut {
            edges: vec![[0, 1]],
            at: 0.25,
        }
        .on(&mut mesh)
        .unwrap();
        bake(&mut mesh, &first).unwrap().bytes
    };
    assert_eq!(run(), run());
}

#[test]
fn a_mesh_past_the_files_sixteen_bit_numbers_is_refused_and_says_how_many() {
    // 21,845 triangles of their own three vertices: 65,535 vertices, one below the most.
    let count = 21_845;
    let vertices: Vec<Vertex> = (0..count * 3)
        .map(|v| {
            (
                [v as f32, (v % 3) as f32, ((v + 1) % 3) as f32],
                [0.0, 0.0, 1.0],
                [0.0, 0.0],
            )
        })
        .collect();
    let triangles: Vec<[u16; 3]> = (0..count as u32)
        .map(|t| [(t * 3) as u16, (t * 3 + 1) as u16, (t * 3 + 2) as u16])
        .collect();
    let bytes = item(b"", &vertices, &triangles, &[], b"");
    let mut mesh = taken(Kind::Item, &bytes);
    let edge = |t: usize| {
        let c = &mesh.faces[&(t as u32)].corners;
        [c[0].point, c[1].point]
    };
    let (one, two) = (edge(0), edge(1));
    Op::Cut {
        edges: vec![one],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    let full = bake(&mut mesh, &bytes).unwrap();
    assert!(full.rebuilt);
    Op::Cut {
        edges: vec![two],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    let refused = bake(&mut mesh, &full.bytes).unwrap_err().to_string();
    assert!(refused.contains("65537 vertices"), "{refused}");
}

#[test]
fn a_mesh_follows_a_reshape_of_its_file_and_keeps_its_ids() {
    let bytes = square();
    let mut mesh = taken(Kind::Item, &bytes);
    let corner = point_at(&mesh, [1.0, 1.0, 0.0]);
    let moved = Reshape {
        moved: [0.0, 5.0, 0.0],
        flip_u: true,
        ..Reshape::default()
    };
    let reshaped = reshape(&bytes, &moved).unwrap().bytes;
    assert!(follow(&mut mesh, &reshaped).unwrap());
    assert_eq!(mesh.points[&corner].at, [1.0, 6.0, 0.0]);
    assert_eq!(mesh.points[&corner].frames, [[1.0, 6.0, 1.0]]);
    assert_eq!(mesh.faces[&1].corners[1].uv, [0.5, 0.5]);
    assert_eq!(bake(&mut mesh, &reshaped).unwrap().bytes, reshaped);
}

#[test]
fn weights_a_layout_holds_are_written_in_place_and_others_make_the_file_444() {
    let bytes = body_333();
    let mut mesh = taken(Kind::Character, &bytes);
    assert_eq!(mesh.bones, 2);
    let first = point_at(&mesh, [0.0, 0.0, 0.0]);
    // One weight and one minus it: 333 holds that. Only this vertex's weight and its second bone byte change; the
    // bytes the client does not read (the fourth bone byte, 99) stay.
    Op::Weights {
        points: vec![first],
        bones: [0, 1, 0],
        weights: [0.75, 0.25, 0.0],
    }
    .on(&mut mesh)
    .unwrap();
    let baked = bake(&mut mesh, &bytes).unwrap();
    assert!(!baked.rebuilt);
    // Lead, header, bone count, two matrices, vertex count: the first vertex starts at 4 + 4 + 4 + 128 + 4.
    let vertex = 144;
    let changed = differ(&bytes, &baked.bytes);
    assert!(
        changed
            .iter()
            .all(|i| (vertex + 12..vertex + 20).contains(i)),
        "{changed:?}"
    );
    assert_eq!(&baked.bytes[vertex + 16..vertex + 20], &[0, 1, 0, 99]);
    assert!(baked.bytes[4..8] == *b"head");

    // Three weights: 333 cannot hold them. The file is written whole in 444 and says so.
    Op::Weights {
        points: vec![first],
        bones: [0, 1, 1],
        weights: [0.5, 0.25, 0.25],
    }
    .on(&mut mesh)
    .unwrap();
    let wide = bake(&mut mesh, &baked.bytes).unwrap();
    assert!(wide.rebuilt);
    assert!(
        wide.notes.iter().any(|n| n.contains("layout 444")),
        "{:?}",
        wide.notes
    );
    assert!(
        wide.notes
            .iter()
            .any(|n| n.starts_with("The 4-byte header")),
        "{:?}",
        wide.notes
    );
    assert_eq!(i32::from_le_bytes(wide.bytes[..4].try_into().unwrap()), 444);
    let read = crate::legacy::read(Reader::Character, &wide.bytes, false, 0)
        .unwrap()
        .model;
    assert_eq!(
        read.meshes[0].skin.as_ref().unwrap().weights[..3],
        [0.5, 0.25, 0.25]
    );
}

#[test]
fn a_rebuilt_333_mesh_stays_333_while_its_weights_fit() {
    let bytes = body_333();
    let mut mesh = taken(Kind::Character, &bytes);
    Op::Cut {
        edges: vec![[0, 1]],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    let baked = bake(&mut mesh, &bytes).unwrap();
    assert!(baked.rebuilt);
    assert!(
        baked.notes.iter().all(|n| !n.contains("444")),
        "{:?}",
        baked.notes
    );
    let read = crate::legacy::read(Reader::Character, &baked.bytes, false, 0).unwrap();
    assert!(read.layout.starts_with("layout 333"), "{}", read.layout);
    assert_eq!(read.model.meshes[0].indices.len() / 3, 2);
}

#[test]
fn a_rebuilt_file_writes_a_repeated_vertex_once_and_says_so() {
    // Two triangles that share an edge, the shared corners stored twice: the same place, normal and UV.
    let mut vertices = square_vertices();
    vertices.truncate(4);
    vertices.push(vertices[0]);
    vertices.push(vertices[2]);
    let bytes = item(b"sq\0", &vertices, &[[0, 1, 2], [4, 5, 3]], &[], b"");
    let mut mesh = taken(Kind::Item, &bytes);
    assert_eq!(mesh.points.len(), 4);
    Op::Cut {
        edges: vec![[0, 1]],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    let baked = bake(&mut mesh, &bytes).unwrap();
    assert!(baked.rebuilt);
    assert!(
        baked
            .notes
            .iter()
            .any(|n| n.starts_with("2 vertices that repeated another exactly")),
        "{:?}",
        baked.notes
    );
    let read = crate::legacy::read(Reader::Item, &baked.bytes, false, 0)
        .unwrap()
        .model;
    // Four corners and the cut's new one; three triangles.
    assert_eq!(read.meshes[0].positions.len() / 3, 5);
    assert_eq!(read.meshes[0].indices.len() / 3, 3);
    // Written whole once more, nothing repeats and nothing is said of it.
    Op::Flip { faces: vec![1] }.on(&mut mesh).unwrap();
    Op::Cut {
        edges: vec![[1, 2]],
        at: 0.5,
    }
    .on(&mut mesh)
    .unwrap();
    let again = bake(&mut mesh, &baked.bytes).unwrap();
    assert!(
        again.notes.iter().all(|n| !n.contains("repeated")),
        "{:?}",
        again.notes
    );
}
