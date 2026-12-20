//! Static models (`.SMOD`) read as the client's `ParseStaticModel` reads them, and the scene loader's reader and
//! geometry rules (`GeometryParts`), which dungeons share.

use std::collections::HashMap;

use super::Cursor;
use crate::error::{FormatError, Result};
use crate::file_name::decode_ansi;
use crate::model::texture_ref::scene_texture;
use crate::model::{ModelKind, PreviewMesh, PreviewModel, Space, TextureRef};

fn invalid(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// The login reader: at most 64 MiB; a short read is "Truncated
/// login asset at <offset>" (`Require`, 74-78).
pub(super) fn reader(bytes: &[u8]) -> Result<Cursor<'_>> {
    if bytes.len() > 64 * 1024 * 1024 {
        return Err(invalid("Login asset exceeds 64 MiB"));
    }
    Ok(Cursor::new(bytes, |at| {
        format!("Truncated login asset at {at}")
    }))
}

/// `Reader::Count`.
pub(super) fn count(r: &mut Cursor<'_>, maximum: u32, width: usize) -> Result<usize> {
    let value = r.u32()?;
    if value > maximum || u64::from(value) * width as u64 > r.left() as u64 {
        return Err(invalid(format!("Invalid asset count at {}", r.at - 4)));
    }
    Ok(value as usize)
}

/// `std::to_string(float)` as the client's messages print it: six decimals, MSVC's spellings of the non-finite values.
fn to_string_f32(value: f32) -> String {
    if value.is_nan() {
        if !value.is_sign_negative() {
            "nan".to_owned()
        } else if value.to_bits() & 0x003F_FFFF == 0 {
            "-nan(ind)".to_owned()
        } else {
            "-nan".to_owned()
        }
    } else {
        format!("{value:.6}")
    }
}

/// `Reader::Float`: finite and at most 1,000,000 in magnitude.
pub(super) fn float(r: &mut Cursor<'_>) -> Result<f32> {
    let value = r.f32()?;
    if !value.is_finite() || value.abs() > 1_000_000.0 {
        return Err(invalid(format!(
            "Invalid asset scalar at {}: {}",
            r.at - 4,
            to_string_f32(value)
        )));
    }
    Ok(value)
}

/// `Reader::Vector`.
pub(super) fn vector(r: &mut Cursor<'_>) -> Result<[f32; 3]> {
    Ok([float(r)?, float(r)?, float(r)?])
}

/// `Reader::Text`: `length` bytes, read to the first NUL, no control characters.
pub(super) fn text(r: &mut Cursor<'_>, length: usize) -> Result<Vec<u8>> {
    let raw = r.take(length)?;
    let value = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(length)];
    if value.iter().any(|&c| c < 32 || c == 127) {
        return Err(invalid("Control character in login reference"));
    }
    Ok(value.to_vec())
}

/// The parsers' `vertexRead`: a position, its refusal named by vertex.
pub(super) fn position(
    r: &mut Cursor<'_>,
    collision: bool,
    i: usize,
    count: usize,
) -> Result<[f32; 3]> {
    vector(r).map_err(|e| {
        let what = if collision { "Collision" } else { "Render" };
        invalid(format!("{what} vertex {i} of {count}: {e}"))
    })
}

/// The parsers' `indices`: a face count of at most 500,000, three 16-bit indices each.
pub(super) fn indices(r: &mut Cursor<'_>) -> Result<Vec<u16>> {
    let n = count(r, 500_000, 6)? * 3;
    (0..n).map(|_| r.u16()).collect()
}

/// A scene vertex as stored: position, normal, colour, UV and, in a dungeon, the lightmap's UV.
#[derive(Clone, Copy)]
pub(super) struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: u32,
    pub uv: [f32; 2],
    pub lightmap_uv: [f32; 2],
}

/// A position checked as above, then the rest of a 36-byte SMOD vertex or a 44-byte DG vertex, read unchecked.
pub(super) fn vertex(r: &mut Cursor<'_>, i: usize, count: usize, dungeon: bool) -> Result<Vertex> {
    Ok(Vertex {
        position: position(r, false, i, count)?,
        normal: r.vec3()?,
        color: r.u32()?,
        uv: [r.f32()?, r.f32()?],
        lightmap_uv: if dungeon {
            [r.f32()?, r.f32()?]
        } else {
            [0.0; 2]
        },
    })
}

/// `GeometryParts`: the load's budgets over render and collision meshes, and the render
/// fix-ups.
#[derive(Default)]
pub(super) struct Parts {
    pub dungeon: bool,
    rendered: usize,
    vertices: usize,
    triangles: usize,
}

impl Parts {
    /// `Begin`, `Vertices`, `Triangles` and every `Index` of one mesh, in that order.
    pub fn add(&mut self, vertices: usize, indices: &[u16]) -> Result<()> {
        if self.rendered >= 10000 {
            return Err(invalid("Login geometry part budget exceeded"));
        }
        self.vertices += vertices;
        if self.vertices > 500_000 {
            return Err(invalid("Login geometry vertex budget exceeded"));
        }
        self.triangles += indices.len() / 3;
        if self.triangles > 500_000 {
            return Err(invalid("Login geometry triangle budget exceeded"));
        }
        if indices.iter().any(|&i| usize::from(i) >= vertices) {
            return Err(invalid("Login triangle index outside vertex array"));
        }
        Ok(())
    }

    /// `Finish(part, false)`: only indexed vertices, in first-use order; a NaN UV (and lightmap UV) reads 0; a part
    /// without indices is not drawn (`None`).
    pub fn finish(
        &mut self,
        name: String,
        source: &[Vertex],
        indices: &[u16],
    ) -> Option<PreviewMesh> {
        if indices.is_empty() {
            return None;
        }
        let zero_nan = |x: f32| if x.is_nan() { 0.0 } else { x };
        let mut remap = vec![u32::MAX; source.len()];
        let mut mesh = PreviewMesh {
            name,
            positions: Vec::new(),
            normals: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            lightmap_uvs: Vec::new(),
            lightmap: None,
            unlit: false,
            indices: Vec::with_capacity(indices.len()),
            texture: None,
            skin: None,
        };
        for &i in indices {
            let i = usize::from(i);
            if remap[i] == u32::MAX {
                let v = &source[i];
                remap[i] = mesh.colors.len() as u32;
                mesh.positions.extend_from_slice(&v.position);
                mesh.normals.extend_from_slice(&v.normal);
                mesh.colors.push(v.color);
                mesh.uvs.extend_from_slice(&v.uv.map(zero_nan));
                if self.dungeon {
                    mesh.lightmap_uvs
                        .extend_from_slice(&v.lightmap_uv.map(zero_nan));
                }
            }
            mesh.indices.push(remap[i]);
        }
        self.rendered += 1;
        Some(mesh)
    }
}

/// Scene texture names, each once, in first-use order; an empty name draws untextured.
#[derive(Default)]
pub(super) struct Names {
    pub list: Vec<TextureRef>,
    by_name: HashMap<Vec<u8>, usize>,
}

impl Names {
    pub fn index(&mut self, name: &[u8]) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let next = self.list.len();
        let at = *self.by_name.entry(name.to_vec()).or_insert(next);
        if at == next {
            self.list.push(scene_texture(name));
        }
        Some(at)
    }
}

/// A mesh's name in the parts list: its number and its texture.
pub(super) fn part_name(i: usize, texture: &[u8]) -> String {
    if texture.is_empty() {
        format!("mesh {i}")
    } else {
        format!("mesh {i} ({})", decode_ansi(texture))
    }
}

pub(super) fn texture_notes(textures: &[TextureRef], notes: &mut Vec<String>) {
    for t in textures {
        if let Some(problem) = &t.problem {
            notes.push(format!("texture '{}': {problem}", t.name));
        }
    }
}

struct Mesh {
    texture: Vec<u8>,
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

/// `ParseStaticModel` up to the collision: the sphere and box, the meshes, the second box.
fn parse_meshes(r: &mut Cursor<'_>) -> Result<Vec<Mesh>> {
    let _center = vector(r)?;
    let _radius = float(r)?;
    let _box_min = vector(r)?;
    let _box_max = vector(r)?;
    let mut meshes = Vec::new();
    for _ in 0..count(r, 10000, 12)? {
        let length = count(r, 4096, 1)?;
        let texture = text(r, length)?;
        let n = count(r, 65536, 36)?;
        let vertices = (0..n)
            .map(|i| vertex(r, i, n, false))
            .collect::<Result<Vec<_>>>()?;
        let indices = indices(r)?;
        meshes.push(Mesh {
            texture,
            vertices,
            indices,
        });
    }
    let _collision_min = vector(r)?;
    let _collision_max = vector(r)?;
    Ok(meshes)
}

/// The collision of Episodes 4 to 6: a count of meshes, each counted positions and
/// triangles, and nothing after them.
fn counted(r: &mut Cursor<'_>) -> Result<Vec<Solid>> {
    let mut out = Vec::new();
    for _ in 0..count(r, 10000, 8)? {
        let n = count(r, 65536, 12)?;
        let mut positions = Vec::with_capacity(n * 3);
        for i in 0..n {
            positions.extend(position(r, true, i, n)?);
        }
        out.push(Solid {
            positions,
            indices: indices(r)?,
        });
    }
    if r.left() != 0 {
        return Err(invalid("Unknown trailing login geometry bytes"));
    }
    Ok(out)
}

/// Episode 8's collision: a flag; when it is not 0, one mesh. Nothing after it is read.
fn flagged(r: &mut Cursor<'_>) -> Result<Vec<Solid>> {
    let fail = |m: String| invalid(format!("Episode 8 world data: {m}"));
    let dword = |r: &mut Cursor<'_>, what: &str| {
        if r.left() < 4 {
            return Err(fail(format!("truncated {what}")));
        }
        r.u32()
    };
    if dword(r, "SMOD collision flag")? == 0 {
        return Ok(Vec::new());
    }
    let vertices = dword(r, "SMOD collision vertex count")? as usize;
    if vertices > 65536 || vertices * 12 > r.left() {
        return Err(fail("invalid SMOD collision vertex count".to_owned()));
    }
    let mut positions = Vec::with_capacity(vertices * 3);
    for i in 0..vertices {
        let p = r.vec3()?;
        if p.iter().any(|v| !v.is_finite() || v.abs() > 1_000_000.0) {
            return Err(fail(format!(
                "collision vertex {i} of {vertices} is not a position"
            )));
        }
        positions.extend(p);
    }
    let faces = dword(r, "SMOD collision face count")? as usize;
    if faces > 500_000 || faces * 6 > r.left() {
        return Err(fail("invalid SMOD collision face count".to_owned()));
    }
    let indices = (0..faces * 3).map(|_| r.u16()).collect::<Result<_>>()?;
    Ok(vec![Solid { positions, indices }])
}

const EP8: &str = "Episode 8";
const EP4_6: &str = "Episodes 4 to 6";

/// A collision mesh as stored: three floats a position (the client's space), three 16-bit indices a triangle.
pub struct Solid {
    pub positions: Vec<f32>,
    pub indices: Vec<u16>,
}

type Parsed = (Vec<Mesh>, Vec<Solid>);

/// The collision meshes of an SMOD, read by the rule of `episode8` first and by the other when that refuses the file
/// (as [`read`] does). An index past its mesh's positions is the file's own: the caller drops such a triangle.
pub(super) fn solids(bytes: &[u8], episode8: bool) -> Result<Vec<Solid>> {
    match parse(bytes, episode8) {
        Ok((_, collision)) => Ok(collision),
        Err(first) => parse(bytes, !episode8)
            .map(|(_, collision)| collision)
            .map_err(|_| first),
    }
}

fn parse(bytes: &[u8], episode8: bool) -> Result<Parsed> {
    let mut r = reader(bytes)?;
    let meshes = parse_meshes(&mut r)?;
    let collision = if episode8 {
        flagged(&mut r)?
    } else {
        counted(&mut r)?
    };
    Ok((meshes, collision))
}

/// An SMOD read by the collision rule of `episode8` first; when that refuses it and the other reads it, the other's
/// reading is shown and a note says so (the episode is used only where no byte tells).
pub(super) fn read(bytes: &[u8], episode8: bool) -> Result<(PreviewModel, String)> {
    let ((meshes, collision), rule, mut notes) = match parse(bytes, episode8) {
        Ok(parsed) => (parsed, episode8, Vec::new()),
        Err(first) => match parse(bytes, !episode8) {
            Ok(parsed) => {
                let note = if episode8 {
                    format!("{EP8} refuses this file ({first}); {EP4_6} read it, as shown")
                } else {
                    format!("{EP4_6} refuse this file ({first}); {EP8} reads it, as shown")
                };
                (parsed, !episode8, vec![note])
            }
            Err(_) => return Err(first),
        },
    };
    let layout = if rule {
        format!("collision as {EP8} reads it: a flag, then at most one mesh")
    } else {
        format!("collision as {EP4_6} read it: a count of meshes")
    };

    // StaticModelGeometry.
    let mut parts = Parts::default();
    let mut names = Names::default();
    let (mut drawn, mut dropped) = (Vec::new(), 0usize);
    for (i, mesh) in meshes.iter().enumerate() {
        parts.add(mesh.vertices.len(), &mesh.indices)?;
        match parts.finish(part_name(i, &mesh.texture), &mesh.vertices, &mesh.indices) {
            Some(mut part) => {
                part.texture = names.index(&mesh.texture);
                drawn.push(part);
            }
            None => dropped += 1,
        }
    }
    let mut collision_triangles = 0;
    for solid in &collision {
        parts.add(solid.positions.len() / 3, &solid.indices)?;
        collision_triangles += solid.indices.len() / 3;
    }
    notes.insert(
        0,
        "static model: whether the client culls back faces depends on the map's placement list (Building, Shape and \
         Entity\\Object rows are culled; Tree and Grass draw both sides), not on the file"
            .to_owned(),
    );
    if dropped > 0 {
        notes.push(format!(
            "{dropped} render meshes have no triangles and are not drawn"
        ));
    }
    if !collision.is_empty() {
        notes.push(format!(
            "{} collision meshes ({collision_triangles} triangles) are never drawn",
            collision.len()
        ));
    }
    texture_notes(&names.list, &mut notes);
    Ok((
        PreviewModel {
            kind: ModelKind::StaticModel,
            space: Space::Client,
            meshes: drawn,
            skeleton: None,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            textures: names.list,
            cull_back_faces: None,
            morph: None,
            vertex_animation: None,
            notes,
        },
        layout,
    ))
}
