//! The made-up files the tests of this folder edit, and the tests of what the view is sent.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::file::take;
use super::{EditMesh, Kind, wire};

pub(crate) type Vertex = ([f32; 3], [f32; 3], [f32; 2]);

fn floats(out: &mut Vec<u8>, values: &[f32]) {
    values
        .iter()
        .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn indices(out: &mut Vec<u8>, triangles: &[[u16; 3]]) {
    out.extend_from_slice(&(triangles.len() as u32).to_le_bytes());
    for i in triangles.iter().flatten() {
        out.extend_from_slice(&i.to_le_bytes());
    }
}

/// An item mesh: `frames` are (key, how far every vertex is lifted along Z in that frame).
pub(crate) fn item(
    name: &[u8],
    vertices: &[Vertex],
    triangles: &[[u16; 3]],
    frames: &[(i32, f32)],
    tail: &[u8],
) -> Vec<u8> {
    let mut out = (name.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(name);
    out.extend_from_slice(&(vertices.len() as u32).to_le_bytes());
    for (p, n, uv) in vertices {
        floats(&mut out, p);
        floats(&mut out, n);
        floats(&mut out, uv);
    }
    indices(&mut out, triangles);
    if !frames.is_empty() {
        out.extend_from_slice(&3i32.to_le_bytes());
        out.extend_from_slice(&(frames.len() as u32).to_le_bytes());
        for (key, lift) in frames {
            out.extend_from_slice(&key.to_le_bytes());
            for (p, n, _) in vertices {
                floats(&mut out, &[p[0], p[1], p[2] + lift]);
                floats(&mut out, n);
            }
        }
    }
    out.extend_from_slice(tail);
    out
}

const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// A square of two triangles. Vertices 2 and 4 are one place with two UVs; vertex 5 is named by no triangle.
pub(crate) fn square_vertices() -> Vec<Vertex> {
    vec![
        ([0.0, 0.0, 0.0], UP, [0.0, 0.0]),
        ([1.0, 0.0, 0.0], UP, [1.0, 0.0]),
        ([1.0, 1.0, 0.0], UP, [1.0, 1.0]),
        ([0.0, 1.0, 0.0], UP, [0.0, 1.0]),
        ([1.0, 1.0, 0.0], UP, [0.5, 0.5]),
        ([9.0, 9.0, 9.0], UP, [0.25, 0.75]),
    ]
}

pub(crate) const SQUARE: [[u16; 3]; 2] = [[0, 1, 2], [0, 4, 3]];

/// The square with one vertex frame (key 7, lifted by 1) and four bytes the client never reads after it.
pub(crate) fn square() -> Vec<u8> {
    item(b"sq\0", &square_vertices(), &SQUARE, &[(7, 1.0)], b"tail")
}

/// One vertex of a made-up character mesh: position, weights as stored, the four bone bytes, uv.
pub(crate) type Skinned = ([f32; 3], Vec<f32>, [u8; 4], [f32; 2]);

/// A character mesh of two bones.
pub(crate) fn character(
    lead: i32,
    prefix: &[u8],
    vertices: &[Skinned],
    triangles: &[[u16; 3]],
) -> Vec<u8> {
    let mut out = lead.to_le_bytes().to_vec();
    out.extend_from_slice(prefix);
    out.extend_from_slice(&2u32.to_le_bytes());
    for _ in 0..2 {
        floats(
            &mut out,
            &[
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        );
    }
    out.extend_from_slice(&(vertices.len() as u32).to_le_bytes());
    for (p, weights, bones, uv) in vertices {
        floats(&mut out, p);
        floats(&mut out, weights);
        out.extend_from_slice(bones);
        floats(&mut out, &UP);
        floats(&mut out, uv);
    }
    indices(&mut out, triangles);
    out
}

/// A triangle in layout 333 behind a four-byte header the client skips. Its bone bytes hold numbers the client does
/// not read: the fourth, and the second where the second weight is 0.
pub(crate) fn body_333() -> Vec<u8> {
    character(
        4,
        b"head",
        &[
            ([0.0, 0.0, 0.0], vec![1.0], [0, 77, 0, 99], [0.0, 0.0]),
            ([1.0, 0.0, 0.0], vec![0.25], [0, 1, 0, 0], [1.0, 0.0]),
            ([0.0, 1.0, 0.0], vec![0.5], [1, 0, 0, 0], [0.0, 1.0]),
        ],
        &[[0, 1, 2]],
    )
}

pub(crate) fn body_444() -> Vec<u8> {
    character(
        444,
        b"",
        &[
            (
                [0.0, 0.0, 0.0],
                vec![1.0, 0.0, 0.0],
                [0, 0, 0, 0],
                [0.0, 0.0],
            ),
            (
                [1.0, 0.0, 0.0],
                vec![0.5, 0.25, 0.25],
                [0, 1, 0, 0],
                [1.0, 0.0],
            ),
            (
                [0.0, 1.0, 0.0],
                vec![0.5, 0.5, 0.0],
                [1, 0, 0, 0],
                [0.0, 1.0],
            ),
        ],
        &[[0, 1, 2]],
    )
}

pub(crate) fn taken(kind: Kind, bytes: &[u8]) -> EditMesh {
    take(kind, bytes).unwrap()
}

/// The point of the mesh that lies at `at`.
pub(crate) fn point_at(mesh: &EditMesh, at: [f32; 3]) -> u32 {
    *(mesh.points.iter().find(|(_, p)| p.at == at).unwrap()).0
}

#[test]
fn the_view_is_sent_every_point_face_and_corner_with_its_id() {
    let mesh = taken(Kind::Item, &square());
    let sent = wire::pack(&mesh);
    let word = |at: usize| u32::from_le_bytes(sent[at..at + 4].try_into().unwrap());
    assert_eq!(
        [
            word(0),
            word(4),
            word(8),
            word(12),
            word(16),
            word(20),
            word(24)
        ],
        [1, 0, 4, 2, 6, 0, 1]
    );
    assert_eq!(sent.len(), 28 + 4 * 16 + 2 * 12 + 6 * 24);
    // The second face: id 1, its corners start at 3, three of them.
    let faces = 28 + 4 * 16;
    assert_eq!(
        [word(faces + 12), word(faces + 16), word(faces + 20)],
        [1, 3, 3]
    );

    let body = taken(Kind::Character, &body_444());
    let sent = wire::pack(&body);
    assert_eq!(sent.len(), 28 + 3 * 32 + 12 + 3 * 24);
    // The second point's bones and weights follow the positions.
    let skin = 28 + 3 * 16 + 16;
    assert_eq!(&sent[skin..skin + 4], &[0, 1, 0, 0]);
    assert_eq!(
        f32::from_le_bytes(sent[skin + 8..skin + 12].try_into().unwrap()),
        0.25
    );
}
