//! Vertex-frame models (`.VANI`) read as the client's `DecodeVaniModel` reads them,
//! showing one frame.

use super::Cursor;
use super::smod::{Names, part_name, texture_notes};
use crate::error::{FormatError, Result};
use crate::model::{ModelKind, MorphInfo, PreviewMesh, PreviewModel, Space};

fn invalid(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// `AnimationReader::Count`: a signed count the client multiplies into an
/// allocation.
fn count(r: &Cursor<'_>, value: i32, width: usize, what: &str) -> Result<usize> {
    if value < 0 || value as u64 * width as u64 > r.left() as u64 {
        return Err(invalid(format!("Invalid animated model {what} count")));
    }
    Ok(value as usize)
}

/// The meshes at `frame` (0-based, below the frame count; frames are stored frame-major),
/// in the client's space.
pub(super) fn read(bytes: &[u8], frame: u32) -> Result<(PreviewModel, String)> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(invalid("VANI model exceeds 64 MiB"));
    }
    let mut r = Cursor::new(bytes, |at| format!("Truncated animated model at {at}"));
    // 005D4C3D..005D4C97: sphere, box, mesh count, frame count and frame milliseconds; nothing here is checked.
    let (_center, _radius, _box_min, _box_max) = (r.vec3()?, r.f32()?, r.vec3()?, r.vec3()?);
    let mesh_count = r.i32()?;
    let frame_count = r.i32()?;
    let frame_milliseconds = r.i32()?;
    let meshes = count(&r, mesh_count, 12, "mesh")?;
    if meshes > 4096 {
        return Err(invalid("VANI mesh budget exceeded"));
    }
    if meshes > 0 && frame_count <= 0 {
        return Err(invalid("VANI model has meshes but no frames"));
    }
    let frames = frame_count.max(0) as usize;
    if meshes > 0 && frame as usize >= frames {
        return Err(invalid(format!(
            "VANI frame {frame} is past its {frames} frames"
        )));
    }
    let mut names = Names::default();
    let mut drawn = Vec::with_capacity(meshes);
    let mut frame_vertices = 0usize;
    for i in 0..meshes {
        // 005D4930: a counted texture name (none when the count is not positive), read to its NUL.
        let length = r.i32()?;
        let mut texture = Vec::new();
        if length > 0 {
            let n = count(&r, length, 1, "texture name")?;
            texture = r.take(n)?.to_vec();
            texture.truncate(texture.iter().position(|&b| b == 0).unwrap_or(n));
        }
        // 005D4A09..005D4A73: the faces, which D3D needs at least one of.
        let faces = r.i32()?;
        let faces = count(&r, faces, 6, "face")?;
        if faces == 0 {
            return Err(invalid("VANI mesh has no faces"));
        }
        let indices = (0..faces * 3)
            .map(|_| r.u16())
            .collect::<Result<Vec<_>>>()?;
        // 005D4A84..005D4B67: the vertex count, then one 36-byte vertex buffer per frame (the whole file's size bounds
        // them, as the client checks).
        let vertex_count = r.i32()?;
        if vertex_count <= 0
            // the client's uint64_t product wraps: wrap alike in every build, the frame budget below then refuses
            || (vertex_count as u64).wrapping_mul(36).wrapping_mul(frame_count.max(0) as u64) > bytes.len() as u64
        {
            return Err(invalid("Invalid VANI vertex count"));
        }
        let vertices = vertex_count as usize;
        frame_vertices = frame_vertices.saturating_add(vertices.saturating_mul(frames));
        if frame_vertices > 8_000_000 {
            return Err(invalid("VANI frame vertex budget exceeded"));
        }
        if indices.iter().any(|&v| usize::from(v) >= vertices) {
            return Err(invalid("VANI index outside its vertex buffer"));
        }
        let mut mesh = PreviewMesh {
            name: part_name(i, &texture),
            positions: Vec::with_capacity(vertices * 3),
            normals: Vec::with_capacity(vertices * 3),
            uvs: Vec::with_capacity(vertices * 2),
            colors: Vec::with_capacity(vertices),
            lightmap_uvs: Vec::new(),
            lightmap: None,
            unlit: false,
            indices: indices.iter().map(|&v| u32::from(v)).collect(),
            texture: names.index(&texture),
            skin: None,
        };
        for f in 0..frames {
            for _ in 0..vertices {
                let (position, normal, color) = (r.vec3()?, r.vec3()?, r.u32()?);
                // A NaN UV addresses 0, as for an SMOD's.
                let uv = [r.f32()?, r.f32()?].map(|x| if x.is_nan() { 0.0 } else { x });
                if f == frame as usize {
                    mesh.positions.extend_from_slice(&position);
                    mesh.normals.extend_from_slice(&normal);
                    mesh.colors.push(color);
                    mesh.uvs.extend_from_slice(&uv);
                }
            }
        }
        drawn.push(mesh);
    }
    // 005D4D6B..005D4E47: the second box and an optional collision mesh nothing reads; bytes after it are not read.
    let (_second_min, _second_max) = (r.vec3()?, r.vec3()?);
    if r.i32()? != 0 {
        let points = r.i32()?;
        r.take(count(&r, points, 12, "collision vertex")? * 12)?;
        let faces = r.i32()?;
        r.take(count(&r, faces, 6, "collision face")? * 6)?;
    }
    let mut notes = vec![
        "vertex-frame model: the map's placement list decides its pass (list 4 alpha-tested, list 5 blended like \
         grass); both draw both sides"
            .to_owned(),
    ];
    texture_notes(&names.list, &mut notes);
    let layout = format!("{frames} frames of {frame_milliseconds} ms, 36-byte vertices");
    Ok((
        PreviewModel {
            kind: ModelKind::MorphModel,
            space: Space::Client,
            meshes: drawn,
            skeleton: None,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            textures: names.list,
            cull_back_faces: Some(false),
            morph: Some(MorphInfo {
                frame_count: frames as u32,
                frame_milliseconds,
                frame,
            }),
            vertex_animation: None,
            notes,
        },
        layout,
    ))
}
