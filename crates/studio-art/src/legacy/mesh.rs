//! Character meshes, cloak cloth and item meshes (`.3DC`, `.3DO`) read as the client reads the raw files.

use super::Cursor;
use crate::error::{FormatError, Result};
use crate::model::{
    Joint, ModelKind, PreviewMesh, PreviewModel, Skeleton, Skin, Space, VertexAnimation,
    VertexFrame,
};

/// The character reader's limit.
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// The most bytes a character mesh's header takes: the leading word, a prefix of at most 332 bytes, the bone count.
pub const HEAD: usize = 4 + 332 + 4;

fn invalid(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// The character reader: a short read is "Truncated character asset" (`Need`, 70-74).
fn reader(bytes: &[u8]) -> Result<Cursor<'_>> {
    if bytes.len() > MAX_BYTES {
        return Err(invalid("Character asset exceeds 32 MiB"));
    }
    Ok(Cursor::new(bytes, |_| {
        "Truncated character asset".to_owned()
    }))
}

/// `Reader::Count`: at most `limit`, and `width` bytes each must be left.
fn count(r: &mut Cursor<'_>, limit: u32, width: usize) -> Result<usize> {
    let size = r.at + r.left();
    count_in(r, limit, width, size)
}

/// [`count`] in a file of `size` bytes, of which `r` holds the first.
fn count_in(r: &mut Cursor<'_>, limit: u32, width: usize, size: usize) -> Result<usize> {
    let value = r.u32()?;
    let remaining = size.saturating_sub(r.at);
    if value > limit || u64::from(value) * width as u64 > remaining as u64 {
        return Err(invalid(format!(
            "Invalid character asset count/extent at byte {}: count={value}, limit={limit}, width={width}, \
             remaining={remaining}",
            r.at - 4
        )));
    }
    Ok(value as usize)
}

/// `Reader::Name`: a counted name of at most 256 bytes, read to its NUL.
fn name(r: &mut Cursor<'_>) -> Result<Vec<u8>> {
    let size = count(r, 256, 1)?;
    let raw = r.take(size)?;
    let text = &raw[..raw.iter().position(|&b| b == 0).unwrap_or(size)];
    if text.iter().any(|&c| c < 32 || c == 127) {
        return Err(invalid(
            "Invalid character asset reference encoding/termination",
        ));
    }
    if !text.is_empty()
        && (text.iter().any(|c| b"\\/:".contains(c)) || text == b"." || text == b"..")
    {
        return Err(invalid("Character reference must be a safe basename"));
    }
    Ok(text.to_vec())
}

fn mesh(name: &str, count: usize) -> PreviewMesh {
    PreviewMesh {
        name: name.to_owned(),
        positions: Vec::with_capacity(count * 3),
        normals: Vec::with_capacity(count * 3),
        uvs: Vec::with_capacity(count * 2),
        colors: Vec::new(),
        lightmap_uvs: Vec::new(),
        lightmap: None,
        unlit: false,
        indices: Vec::new(),
        texture: None,
        skin: None,
    }
}

fn model(kind: ModelKind, mesh: PreviewMesh, notes: Vec<String>) -> PreviewModel {
    PreviewModel {
        kind,
        space: Space::Client,
        meshes: vec![mesh],
        skeleton: None,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        textures: Vec::new(),
        // Both sides, as the other decoders (model/mesh.rs) give these kinds.
        cull_back_faces: Some(false),
        morph: None,
        vertex_animation: None,
        notes,
    }
}

/// A vertex's position, normal and UV, read in the file's order around what lies between.
fn push_vertex(m: &mut PreviewMesh, position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) {
    m.positions.extend_from_slice(&position);
    m.normals.extend_from_slice(&normal);
    m.uvs.extend_from_slice(&uv);
}

/// `count` 16-bit indices, each below `vertices` or refused with `missing`.
fn triangles(r: &mut Cursor<'_>, count: usize, vertices: usize, missing: &str) -> Result<Vec<u32>> {
    let mut out = Vec::with_capacity(count * 3);
    for _ in 0..count * 3 {
        let index = r.u16()?;
        if usize::from(index) >= vertices {
            return Err(invalid(missing));
        }
        out.push(u32::from(index));
    }
    Ok(out)
}

fn normal_note(normals: &[f32], notes: &mut Vec<String>) {
    let bad = normals.iter().filter(|x| !x.is_finite()).count();
    if bad > 0 {
        notes.push(format!(
            "{bad} normal components are not finite; the client draws them as stored"
        ));
    }
}

/// `DecodeCharacterMesh`. The leading word: below 333 it is the length of a prefix the
/// client skips, and the mesh is 333; otherwise it is the layout itself, 333 (one weight, 40-byte vertices) or 444
/// (three weights, 48); any other is refused. Then the bones' matrices (1 to 256), the vertices (1 to 65,536) and the
/// triangles (1 to 200,000); bytes after the triangles are not read (884).
pub(super) fn character(bytes: &[u8]) -> Result<(PreviewModel, String)> {
    let mut r = reader(bytes)?;
    let (layout, three, bones) = skeleton(&mut r, bytes.len())?;
    let mut joints = Vec::with_capacity(bones);
    for i in 0..bones {
        // RawMatrix (152-158): read unchecked, as stored.
        let mut inverse_bind = [0f32; 16];
        for x in &mut inverse_bind {
            *x = r.f32()?;
        }
        joints.push(Joint {
            name: format!("bone {i}"),
            parent: None,
            inverse_bind,
        });
    }
    let vertices = count(&mut r, 65536, if three { 48 } else { 40 })?;
    if vertices == 0 {
        return Err(invalid("Character mesh has no vertices"));
    }
    let mut m = mesh("mesh", vertices);
    let (mut slots, mut weights) = (
        Vec::with_capacity(vertices * 4),
        Vec::with_capacity(vertices * 4),
    );
    for _ in 0..vertices {
        let position = r.vec3()?;
        // 00582120 (444): three stored weights; 00582139 (333): one, the second 1 - first, the third 0 (848-851).
        let w = r.f32()?;
        let (w2, w3) = if three {
            (r.f32()?, r.f32()?)
        } else {
            (1.0 - w, 0.0)
        };
        let stored = r.u32()?;
        let normal = r.vec3()?;
        let uv = [r.f32()?, r.f32()?];
        // A slot whose weight is zero is never read (the first always is); the fourth byte is ignored (855-869).
        let w3s = [w, w2, w3];
        let mut joint = [0u16; 4];
        for slot in 0..3 {
            let index = (stored >> (slot * 8)) & 255;
            if slot > 0 && w3s[slot] == 0.0 {
                continue;
            }
            if index as usize >= bones {
                return Err(invalid("Invalid character vertex bone index"));
            }
            joint[slot] = index as u16;
        }
        push_vertex(&mut m, position, normal, uv);
        slots.extend_from_slice(&joint);
        weights.extend_from_slice(&[w, w2, w3, 0.0]);
    }
    let faces = count(&mut r, 200_000, 6)?;
    if faces == 0 {
        return Err(invalid("Character mesh has no triangles"));
    }
    m.indices = triangles(
        &mut r,
        faces,
        vertices,
        "Character triangle references a missing vertex",
    )?;

    let mut notes = vec![
        "character mesh: the client always draws it skinned by a clip; un-animated, the preview shows the stored \
         vertices. The mesh holds no bone names or hierarchy; parents come from a clip"
            .to_owned(),
    ];
    let quads = weights.as_chunks::<4>().0;
    let bad = quads
        .iter()
        .filter(|w| !w.iter().all(|x| x.is_finite()))
        .count();
    let off = quads
        .iter()
        .filter(|w| w.iter().all(|x| x.is_finite()) && (w[0] + w[1] + w[2] - 1.0).abs() > 1e-3)
        .count();
    if bad > 0 {
        notes.push(format!(
            "{bad} vertices have a non-finite weight; skinned, the client draws none of their triangles \
"
        ));
    }
    if off > 0 {
        notes.push(format!(
            "{off} vertices have weights that do not sum to 1; the client keeps them as stored"
        ));
    }
    normal_note(&m.normals, &mut notes);
    m.skin = Some(Skin {
        joints: slots,
        weights,
    });
    let mut out = model(ModelKind::CharacterMesh, m, notes);
    out.skeleton = Some(Skeleton { joints });
    Ok((out, layout))
}

/// The header of a character mesh of `size` bytes whose first bytes `r` holds: its layout in words, whether
/// it has three weights, and its bone count, `r` left at the first bone. Refused as the client refuses them.
fn skeleton(r: &mut Cursor<'_>, size: usize) -> Result<(String, bool, usize)> {
    let version = r.i32()?;
    let layout = match version {
        v if v < 0 => return Err(invalid("Invalid 3DC prefix length")),
        v if v < 333 => {
            r.take(v as usize)?;
            format!("layout 333 (one weight, 40-byte vertices){}", header(v))
        }
        333 => "layout 333 (one weight, 40-byte vertices)".to_owned(),
        444 => "layout 444 (three weights, 48-byte vertices)".to_owned(),
        // The client reads no weights for any other layout and would skin with uninitialised memory (828-830).
        _ => return Err(invalid("Unsupported 3DC vertex layout")),
    };
    let bones = count_in(r, 256, 64, size)?;
    if bones == 0 {
        return Err(invalid("Character mesh has no skeleton"));
    }
    Ok((layout, version == 444, bones))
}

/// The bone count of a character mesh of `size` bytes, from its first [`HEAD`] bytes (all of it when shorter): its
/// palette, which every clip of an entity must cover. Refused as the whole file's
/// header is.
pub fn bones(head: &[u8], size: usize) -> Result<usize> {
    if size > MAX_BYTES {
        return Err(invalid("Character asset exceeds 32 MiB"));
    }
    skeleton(&mut reader(head)?, size).map(|(.., bones)| bones)
}

/// The words for a leading word below 333, the length of a header the client skips: none for 0, which is no header.
fn header(length: i32) -> String {
    match length {
        0 => String::new(),
        n => format!(" after a {n}-byte header"),
    }
}

/// The client's cloth read failing: `CloakCloth::LoadMesh` returns false and the cloak draws no cloth.
fn not_loaded(what: &str) -> FormatError {
    invalid(format!("The client does not load this cloak cloth: {what}"))
}

/// `CloakCloth::LoadMesh`: the 3DC's leading word as for a character mesh
/// (a prefix below 333), then no bones: the vertices (each its position, then one weight for 333, three for 444, none
/// for any other version, then 4 bone bytes, a normal and a UV), then the triangles. Bytes after them are not read.
pub(super) fn cloth(bytes: &[u8]) -> Result<(PreviewModel, String)> {
    let mut r = Cursor::new(bytes, |_| {
        "The client does not load this cloak cloth: the file ends early".to_owned()
    });
    let version = r.i32()?;
    let (mesh_version, prefix) = if version < 333 {
        if version < 0 {
            return Err(not_loaded("its prefix length is negative"));
        }
        r.take(version as usize)?;
        (333, header(version))
    } else {
        (version, String::new())
    };
    let weights = match mesh_version {
        333 => 1,
        444 => 3,
        // shortcut: the client keeps the previous vertex's weights for another version;
        // the preview draws no weights, upgrade if a cloth's weights are ever shown.
        _ => 0,
    };
    let layout = format!(
        "layout {mesh_version} ({}, {}-byte vertices, no skeleton){prefix}",
        ["no weights", "one weight", "", "three weights"][weights],
        36 + 4 * weights
    );
    // 0x24 bytes a vertex at least.
    let vertices = r.i32()?;
    if vertices < 0 || vertices as usize > r.left() / 36 {
        return Err(not_loaded("its vertex count does not fit the file"));
    }
    let vertices = vertices as usize;
    let mut m = mesh("cloth", vertices);
    for _ in 0..vertices {
        let position = r.vec3()?;
        r.take(4 * weights + 4)?;
        let normal = r.vec3()?;
        let uv = [r.f32()?, r.f32()?];
        push_vertex(&mut m, position, normal, uv);
    }
    let faces = r.i32()?;
    if faces < 0 || faces as usize > r.left() / 6 {
        return Err(not_loaded("its triangle count does not fit the file"));
    }
    // The client hands the indices to the GPU unchecked: one past the vertices has no
    // defined drawing, so the studio refuses it, as it refuses any other cloth's.
    for _ in 0..faces as usize * 3 {
        let index = r.u16()?;
        if usize::from(index) >= vertices {
            return Err(invalid(format!(
                "cloth triangle names vertex {index} of {vertices} (the client does not check; the studio cannot \
                 draw it)"
            )));
        }
        m.indices.push(u32::from(index));
    }
    m.unlit = true;
    let notes = vec![format!(
        "cloak cloth (mesh version {mesh_version}): the client simulates these vertices (CloakCloth); the preview \
         shows them as stored. Its texture comes from the cloak profile"
    )];
    Ok((model(ModelKind::ClothMesh, m, notes), layout))
}

/// `DecodeCharacterAttachmentMesh`: a counted name, 32-byte vertices (position, normal,
/// UV), the triangles, then, when at least 8 bytes are left, the vertex frames' span and count and each frame's key,
/// positions and normals. Bytes after them are not read.
pub(super) fn item(bytes: &[u8]) -> Result<(PreviewModel, String)> {
    let mut r = reader(bytes)?;
    let own = name(&mut r)?;
    let vertices = count(&mut r, 65536, 32)?;
    if vertices == 0 {
        return Err(invalid("Item attachment has no vertices"));
    }
    let mut m = mesh("mesh", vertices);
    for _ in 0..vertices {
        let position = r.vec3()?;
        let normal = r.vec3()?;
        let uv = [r.f32()?, r.f32()?];
        push_vertex(&mut m, position, normal, uv);
    }
    let faces = count(&mut r, 200_000, 6)?;
    if faces == 0 {
        return Err(invalid("Item attachment has no triangles"));
    }
    m.indices = triangles(
        &mut r,
        faces,
        vertices,
        "Item triangle references a missing vertex",
    )?;
    let mut frames = Vec::new();
    let mut span = 0;
    // A file that ends before the two words leaves them 0 (934-935).
    if r.left() >= 8 {
        span = r.i32()?;
        let count = count(&mut r, 65536, 4 + vertices * 24)?;
        for _ in 0..count {
            let key = r.i32()?;
            let mut frame = VertexFrame {
                key,
                positions: Vec::with_capacity(vertices * 3),
                normals: Vec::with_capacity(vertices * 3),
            };
            for _ in 0..vertices {
                frame.positions.extend_from_slice(&r.vec3()?);
                frame.normals.extend_from_slice(&r.vec3()?);
            }
            frames.push(frame);
        }
    }
    let mut notes = vec![
        // A weapon's or a shield's bone is fixed per body in the game (`hold`), not named by a table.
        "attachment mesh: the client draws it rigidly at a bone of the character that carries it (a weapon or a \
         shield: the hand or arm the game fixes for each body, which the record view's Equip on character \
         shows); the preview shows the stored vertices"
            .to_owned(),
    ];
    if !own.is_empty() {
        notes.push(format!(
            "the file names itself '{}'",
            crate::file_name::decode_ansi(&own)
        ));
    }
    normal_note(&m.normals, &mut notes);
    let mut out = model(ModelKind::AttachmentMesh, m, notes);
    if !frames.is_empty() {
        out.notes.push(format!(
            "{} vertex frames (span {span}); the client plays them with the bow's motion frame",
            frames.len()
        ));
        out.vertex_animation = Some(VertexAnimation { span, frames });
    }
    Ok((out, "32-byte vertices: position, normal, UV".to_owned()))
}
