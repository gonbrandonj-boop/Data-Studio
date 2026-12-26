//! A source mesh as the editing view is sent it: every point, face and corner with its id, in the file's own axes
//! and with every number as stored (the view decides what it can draw).
//!
//! Little-endian. A head of seven words: this layout's version, the kind (0 item mesh, 1 character mesh), how many
//! points, faces and corners follow, the palette's bones and the vertex frames. Then:
//! - each point: its id, x, y, z (16 bytes);
//! - for a character mesh, each point again: three bone bytes and a 0, then three weights (16 bytes);
//! - each face: its id, its first corner and how many it has (12 bytes);
//! - each corner: its point's id, u, v and its normal (24 bytes).

use super::{EditMesh, Kind};

pub const VERSION: u32 = 1;

pub fn pack(mesh: &EditMesh) -> Vec<u8> {
    let corners: usize = mesh.faces.values().map(|f| f.corners.len()).sum();
    let skinned = mesh.kind == Kind::Character;
    let mut out = Vec::with_capacity(
        28 + mesh.points.len() * if skinned { 32 } else { 16 }
            + mesh.faces.len() * 12
            + corners * 24,
    );
    let word = |out: &mut Vec<u8>, w: u32| out.extend_from_slice(&w.to_le_bytes());
    let floats = |out: &mut Vec<u8>, v: &[f32]| {
        v.iter()
            .for_each(|x| out.extend_from_slice(&x.to_le_bytes()))
    };
    for w in [
        VERSION,
        u32::from(skinned),
        mesh.points.len() as u32,
        mesh.faces.len() as u32,
        corners as u32,
        mesh.bones as u32,
        mesh.frame_keys.len() as u32,
    ] {
        word(&mut out, w);
    }
    for (id, point) in &mesh.points {
        word(&mut out, *id);
        floats(&mut out, &point.at);
    }
    if skinned {
        for point in mesh.points.values() {
            let skin = point.skin.unwrap_or(super::Skin {
                bones: [0; 3],
                weights: [0.0; 3],
            });
            out.extend_from_slice(&[skin.bones[0], skin.bones[1], skin.bones[2], 0]);
            floats(&mut out, &skin.weights);
        }
    }
    let mut first = 0u32;
    for (id, face) in &mesh.faces {
        for w in [*id, first, face.corners.len() as u32] {
            word(&mut out, w);
        }
        first += face.corners.len() as u32;
    }
    for corner in mesh.faces.values().flat_map(|f| &f.corners) {
        word(&mut out, corner.point);
        floats(&mut out, &corner.uv);
        floats(&mut out, &corner.normal);
    }
    out
}
