//! A character mesh (`.3DC`) and an item mesh (`.3DO`) written from the model their readers give ([`super::mesh`]), and
//! read again by that reader before they are given: what the client refuses is never made.

use super::{Reader, read};
use crate::error::{FormatError, Result};
use crate::model::{PreviewMesh, PreviewModel, Skin, VertexFrame};

fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

fn put_floats(out: &mut Vec<u8>, values: &[f32]) {
    values
        .iter()
        .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

/// A count and what it counts come from one list, so one that does not fit its word is refused, never cut.
fn put_count(out: &mut Vec<u8>, count: usize) -> Result<()> {
    let count = u32::try_from(count).map_err(|_| refuse("The mesh is too large for the file"))?;
    out.extend_from_slice(&count.to_le_bytes());
    Ok(())
}

/// The model's one mesh and its vertex count, every list as long as the count says.
fn only_mesh(model: &PreviewModel) -> Result<(&PreviewMesh, usize)> {
    let [mesh] = &model.meshes[..] else {
        return Err(refuse(format!(
            "The file holds one mesh, not {}",
            model.meshes.len()
        )));
    };
    let count = mesh.positions.len() / 3;
    let whole = mesh.positions.len() == count * 3
        && mesh.normals.len() == count * 3
        && mesh.uvs.len() == count * 2
        && mesh.indices.len().is_multiple_of(3);
    if !whole {
        return Err(refuse(
            "Every vertex of the mesh needs a position, a normal and a UV, and every triangle three vertices",
        ));
    }
    Ok((mesh, count))
}

fn put_triangles(out: &mut Vec<u8>, mesh: &PreviewMesh) -> Result<()> {
    put_count(out, mesh.indices.len() / 3)?;
    for &index in &mesh.indices {
        let index = u16::try_from(index).map_err(|_| {
            refuse("The file numbers its vertices with 16 bits: a triangle names one past 65,535")
        })?;
        out.extend_from_slice(&index.to_le_bytes());
    }
    Ok(())
}

/// The same numbers, to the bit: the reader changes none, and a client's own meshes hold some that are none.
fn bits(a: &[f32], b: &[f32]) -> bool {
    a.iter()
        .map(|v| v.to_bits())
        .eq(b.iter().map(|v| v.to_bits()))
}

/// A model's vertex frames and their span; without frames, none.
fn moving(model: &PreviewModel) -> (i32, &[VertexFrame]) {
    match &model.vertex_animation {
        Some(motion) if !motion.frames.is_empty() => (motion.span, &motion.frames),
        _ => (0, &[]),
    }
}

/// The same weights, and the same bone for each that is not 0: the client does not read the others' bones.
fn same_skin(a: Option<&Skin>, b: Option<&Skin>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return a.is_none() && b.is_none();
    };
    let joints = a.joints.iter().zip(&b.joints).zip(&b.weights);
    bits(&a.weights, &b.weights)
        && a.joints.len() == b.joints.len()
        && joints.into_iter().all(|((a, b), w)| a == b || *w == 0.0)
}

/// `out`, when the client reads it as `model`: the same bones, vertices, triangles and frames.
fn checked(reader: Reader, out: Vec<u8>, model: &PreviewModel) -> Result<Vec<u8>> {
    let made = read(reader, &out, false, 0).map_err(|e| {
        refuse(format!(
            "The mesh would not be read by the client ({e}): nothing was made"
        ))
    })?;
    let bones = |m: &PreviewModel| -> Vec<f32> {
        let joints = m.skeleton.iter().flat_map(|s| &s.joints);
        joints.flat_map(|j| j.inverse_bind).collect()
    };
    let (made_frames, frames) = (moving(&made.model), moving(model));
    let same_frames = made_frames.0 == frames.0
        && made_frames.1.len() == frames.1.len()
        && (made_frames.1.iter().zip(frames.1)).all(|(a, b)| {
            a.key == b.key && bits(&a.positions, &b.positions) && bits(&a.normals, &b.normals)
        });
    let (is, was) = (only_mesh(&made.model)?, only_mesh(model)?);
    let same = is.1 == was.1
        && is.0.indices == was.0.indices
        && bits(&is.0.positions, &was.0.positions)
        && bits(&is.0.normals, &was.0.normals)
        && bits(&is.0.uvs, &was.0.uvs)
        && (reader != Reader::Character
            || (bits(&bones(&made.model), &bones(model))
                && same_skin(is.0.skin.as_ref(), was.0.skin.as_ref())))
        && same_frames;
    if !same {
        return Err(refuse(
            "The mesh would not be read by the client as it is: nothing was made",
        ));
    }
    Ok(out)
}

/// `model` as a `.3DC` character mesh in layout 444: its palette, and each vertex with its first three weights and
/// bones, the fourth bone byte 0. [`super::convert::layout`] makes 333 of it and names the vertices that cannot keep
/// their weights.
pub fn character(model: &PreviewModel) -> Result<Vec<u8>> {
    let (mesh, count) = only_mesh(model)?;
    let (Some(skeleton), Some(skin)) = (&model.skeleton, &mesh.skin) else {
        return Err(refuse("A character mesh needs bones and weights"));
    };
    if skin.joints.len() != count * 4 || skin.weights.len() != count * 4 {
        return Err(refuse(
            "Every vertex of the mesh needs its bones and weights",
        ));
    }
    let mut out = 444i32.to_le_bytes().to_vec();
    put_count(&mut out, skeleton.joints.len())?;
    for joint in &skeleton.joints {
        put_floats(&mut out, &joint.inverse_bind);
    }
    put_count(&mut out, count)?;
    for v in 0..count {
        let (joints, weights) = (&skin.joints[v * 4..][..4], &skin.weights[v * 4..][..4]);
        if weights[3] != 0.0 {
            return Err(refuse(format!(
                "Vertex {v} has a fourth weight: the client reads three"
            )));
        }
        put_floats(&mut out, &mesh.positions[v * 3..][..3]);
        put_floats(&mut out, &weights[..3]);
        for &joint in &joints[..3] {
            out.push(u8::try_from(joint).map_err(|_| {
                refuse(format!(
                    "Vertex {v} names bone {joint}: the file holds 256 at most"
                ))
            })?);
        }
        out.push(0);
        put_floats(&mut out, &mesh.normals[v * 3..][..3]);
        put_floats(&mut out, &mesh.uvs[v * 2..][..2]);
    }
    put_triangles(&mut out, mesh)?;
    checked(Reader::Character, out, model)
}

/// `model` as a `.3DO` item mesh, with its vertex frames. `name`: the name the file gives itself, which the client reads
/// and does not use.
pub fn item(model: &PreviewModel, name: &[u8]) -> Result<Vec<u8>> {
    let (mesh, count) = only_mesh(model)?;
    let mut out = Vec::new();
    put_count(&mut out, name.len())?;
    out.extend_from_slice(name);
    put_count(&mut out, count)?;
    for v in 0..count {
        put_floats(&mut out, &mesh.positions[v * 3..][..3]);
        put_floats(&mut out, &mesh.normals[v * 3..][..3]);
        put_floats(&mut out, &mesh.uvs[v * 2..][..2]);
    }
    put_triangles(&mut out, mesh)?;
    let (span, frames) = (model.vertex_animation.as_ref())
        .map_or((0, &[][..]), |motion| (motion.span, &motion.frames[..]));
    out.extend_from_slice(&span.to_le_bytes());
    put_count(&mut out, frames.len())?;
    for frame in frames {
        if frame.positions.len() != count * 3 || frame.normals.len() != count * 3 {
            return Err(refuse(
                "Every frame needs a position and a normal for each vertex",
            ));
        }
        out.extend_from_slice(&frame.key.to_le_bytes());
        for v in 0..count {
            put_floats(&mut out, &frame.positions[v * 3..][..3]);
            put_floats(&mut out, &frame.normals[v * 3..][..3]);
        }
    }
    checked(Reader::Item, out, model)
}

#[cfg(test)]
#[path = "mesh_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "mesh_write_tests.rs"]
mod tests;
