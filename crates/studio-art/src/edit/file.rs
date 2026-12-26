//! A client's mesh file taken into an [`EditMesh`], and the mesh baked back into a file.
//!
//! Taking in: vertices the file stores apart only because their UV or normal differs become one point (their
//! position, bones, weights and frame positions are the same to the bit), and each triangle becomes a face whose
//! corners remember the vertex they came from.
//!
//! Baking has two ways. While every face still has its place in the file (a face of more than three corners lies
//! there as a fan of triangles), and the corners that share a vertex still agree, only the numbers that changed are written into the bytes the edit began on: every byte the
//! client never reads and every number not touched stays as it was, so a mesh nobody changed bakes to the same file.
//! Otherwise the file is written whole by the writer that reads its own output back with the client's reader
//! ([`mesh_write`]), and the notes say what that does not carry.

use std::collections::HashMap;

use super::{Corner, EditMesh, Face, Kind, NO_PLACE, Point, Skin, refuse};
use crate::error::Result;
use crate::legacy::{Cursor, Reader, convert, mesh_write, read};
use crate::model::{PreviewModel, Skin as ModelSkin, VertexAnimation, VertexFrame};

/// The most vertices a file numbers with its 16-bit indices, and the most triangles the client's reader takes.
pub const MOST_VERTICES: usize = 65_536;
pub const MOST_TRIANGLES: usize = 200_000;

pub fn reader_of(kind: Kind) -> Reader {
    match kind {
        Kind::Item => Reader::Item,
        Kind::Character => Reader::Character,
    }
}

/// Where the parts of a mesh file lie.
struct Places {
    /// An item mesh's own name, as stored.
    name: Vec<u8>,
    /// The bytes of a header a character mesh's reader skips.
    prefix: usize,
    vertex0: usize,
    /// The weights a character vertex stores: 1 (layout 333) or 3 (444); 0 in an item mesh.
    weights: usize,
    /// The bones of a character mesh's palette.
    bones: usize,
    skinned: bool,
    vertices: usize,
    triangle0: usize,
    triangles: usize,
    /// The first vertex of each vertex frame.
    frames: Vec<usize>,
    frame_words: bool,
    /// The end of what the client reads.
    end: usize,
}

impl Places {
    fn width(&self) -> usize {
        if self.skinned {
            36 + 4 * self.weights
        } else {
            32
        }
    }

    fn normal_at(&self) -> usize {
        if self.skinned {
            16 + 4 * self.weights
        } else {
            12
        }
    }

    fn vertex(&self, v: usize) -> usize {
        self.vertex0 + v * self.width()
    }
}

/// The places of `bytes`, which the client's reader has taken whole.
fn places(kind: Kind, bytes: &[u8]) -> Result<Places> {
    let mut r = Cursor::new(bytes, |_| "Truncated mesh file".to_owned());
    let (mut name, mut prefix, mut weights, mut bones) = (Vec::new(), 0, 0, 0);
    match kind {
        Kind::Item => {
            let size = r.u32()? as usize;
            name = r.take(size)?.to_vec();
        }
        Kind::Character => {
            let lead = r.i32()?;
            if lead < 333 {
                prefix = lead as usize;
                r.take(prefix)?;
            }
            weights = if lead == 444 { 3 } else { 1 };
            bones = r.u32()? as usize;
            r.take(
                bones
                    .checked_mul(64)
                    .ok_or_else(|| refuse("Truncated mesh file"))?,
            )?;
        }
    }
    let skinned = kind == Kind::Character;
    let width = if skinned { 36 + 4 * weights } else { 32 };
    let vertices = r.u32()? as usize;
    let vertex0 = r.at;
    let span = |count: usize, each: usize| {
        count
            .checked_mul(each)
            .ok_or_else(|| refuse("Truncated mesh file"))
    };
    r.take(span(vertices, width)?)?;
    let triangles = r.u32()? as usize;
    let triangle0 = r.at;
    r.take(span(triangles, 6)?)?;
    let (mut frames, mut frame_words) = (Vec::new(), false);
    if kind == Kind::Item && r.left() >= 8 {
        frame_words = true;
        r.i32()?;
        let count = r.u32()? as usize;
        for _ in 0..count {
            r.i32()?;
            frames.push(r.at);
            r.take(span(vertices, 24)?)?;
        }
    }
    Ok(Places {
        name,
        prefix,
        vertex0,
        weights,
        bones,
        skinned,
        vertices,
        triangle0,
        triangles,
        frames,
        frame_words,
        end: r.at,
    })
}

fn three(list: &[f32], at: usize) -> [f32; 3] {
    [list[at * 3], list[at * 3 + 1], list[at * 3 + 2]]
}

fn bits3(v: [f32; 3]) -> [u32; 3] {
    v.map(f32::to_bits)
}

/// The one mesh of a model its reader gave, with its vertex frames.
fn parts(model: &PreviewModel) -> Result<(&crate::model::PreviewMesh, &[VertexFrame], i32)> {
    let [mesh] = &model.meshes[..] else {
        return Err(refuse("The file holds one mesh"));
    };
    let (frames, span) = (model.vertex_animation.as_ref())
        .map_or((&[][..], 0), |motion| (&motion.frames[..], motion.span));
    Ok((mesh, frames, span))
}

fn skin_of(skin: &ModelSkin, vertex: usize) -> Skin {
    let (j, w) = (&skin.joints[vertex * 4..], &skin.weights[vertex * 4..]);
    Skin {
        // The reader refuses a bone past the palette, which holds 256 at most.
        bones: [j[0] as u8, j[1] as u8, j[2] as u8],
        weights: [w[0], w[1], w[2]],
    }
}

/// The vertices, triangles, vertex frames and bones of the file `bytes`, read as the client's reader takes it.
pub fn counts(kind: Kind, bytes: &[u8]) -> Result<Counts> {
    read(reader_of(kind), bytes, false, 0)?;
    let at = places(kind, bytes)?;
    Ok(Counts {
        vertices: at.vertices,
        triangles: at.triangles,
        frames: at.frames.len(),
        bones: at.bones,
    })
}

/// What a mesh file holds, counted in the file's own order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub vertices: usize,
    pub triangles: usize,
    /// The vertex frames of an item mesh; 0 for a character mesh.
    pub frames: usize,
    /// The bones of a character mesh's palette; 0 for an item mesh.
    pub bones: usize,
}

/// The file `bytes` as a source mesh. A vertex no triangle names is not taken: the client never draws it.
pub fn take(kind: Kind, bytes: &[u8]) -> Result<EditMesh> {
    let opened = read(reader_of(kind), bytes, false, 0)?;
    let (mesh, frames, span) = parts(&opened.model)?;
    let mut out = EditMesh::new(kind);
    out.frame_keys = frames.iter().map(|f| f.key).collect();
    out.span = span;
    out.bones = opened.model.skeleton.as_ref().map_or(0, |s| s.joints.len());
    let count = mesh.positions.len() / 3;
    let mut welded: HashMap<Vec<u32>, u32> = HashMap::new();
    let mut point_of = vec![NO_PLACE; count];
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let mut corners = Vec::with_capacity(3);
        for &v in triangle {
            let v = v as usize;
            if point_of[v] == NO_PLACE {
                let skin = mesh.skin.as_ref().map(|s| skin_of(s, v));
                let at = three(&mesh.positions, v);
                let moved: Vec<[f32; 3]> = frames.iter().map(|f| three(&f.positions, v)).collect();
                let mut key: Vec<u32> = bits3(at).to_vec();
                key.extend(skin.iter().flat_map(Skin::bits));
                key.extend(moved.iter().flat_map(|p| bits3(*p)));
                point_of[v] = match welded.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = out.add_point(Point {
                            at,
                            skin,
                            frames: moved,
                        })?;
                        welded.insert(key, id);
                        id
                    }
                };
            }
            corners.push(Corner {
                point: point_of[v],
                uv: [mesh.uvs[v * 2], mesh.uvs[v * 2 + 1]],
                normal: three(&mesh.normals, v),
                frame_normals: frames.iter().map(|f| three(&f.normals, v)).collect(),
                vertex: v as u32,
            });
        }
        let place = out.faces.len() as u32;
        out.add_face(Face { corners, place })?;
    }
    Ok(out)
}

/// The mesh follows `bytes`, a file of the same vertices and triangles whose numbers changed (a whole-mesh reshape):
/// every corner reads its vertex again. `false`, and nothing read, when a corner has no place in the file.
pub fn follow(mesh: &mut EditMesh, bytes: &[u8]) -> Result<bool> {
    let opened = read(reader_of(mesh.kind), bytes, false, 0)?;
    let (from, frames, _) = parts(&opened.model)?;
    let count = from.positions.len() / 3;
    let fits = (mesh.faces.values().flat_map(|f| &f.corners)).all(|c| (c.vertex as usize) < count)
        && frames.len() == mesh.frame_keys.len();
    if !fits {
        return Ok(false);
    }
    for face in mesh.faces.values_mut() {
        for corner in &mut face.corners {
            let v = corner.vertex as usize;
            corner.uv = [from.uvs[v * 2], from.uvs[v * 2 + 1]];
            corner.normal = three(&from.normals, v);
            corner.frame_normals = frames.iter().map(|f| three(&f.normals, v)).collect();
            if let Some(point) = mesh.points.get_mut(&corner.point) {
                point.at = three(&from.positions, v);
                point.frames = frames.iter().map(|f| three(&f.positions, v)).collect();
            }
        }
    }
    Ok(true)
}

/// A mesh baked to a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Baked {
    pub bytes: Vec<u8>,
    /// The file was written whole: its vertices and triangles are no longer those of the file before.
    pub rebuilt: bool,
    pub notes: Vec<String>,
}

fn put(bytes: &mut [u8], at: usize, values: &[f32]) {
    for (i, v) in values.iter().enumerate() {
        let now = v.to_le_bytes();
        if bytes[at + 4 * i..at + 4 * i + 4] != now {
            bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&now);
        }
    }
}

fn float(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// A character vertex's weights and bone bytes written where they differ from what the client reads there now.
/// `false` when the vertex's layout cannot hold them (333 stores one weight).
fn put_skin(bytes: &mut [u8], at: usize, stored: usize, skin: &Skin) -> bool {
    let first = float(bytes, at);
    let read = if stored == 3 {
        [first, float(bytes, at + 4), float(bytes, at + 8)]
    } else {
        [first, 1.0 - first, 0.0]
    };
    let bones_at = at + 4 * stored;
    let byte = |slot: usize| bytes[bones_at + slot];
    let now = Skin {
        bones: [byte(0), byte(1), byte(2)],
        weights: read,
    };
    if now.bits() == skin.bits() {
        return true;
    }
    if stored == 1 {
        let second = 1.0 - skin.weights[0];
        if skin.weights[1].to_bits() != second.to_bits() || skin.weights[2] != 0.0 {
            return false;
        }
    }
    put(bytes, at, &skin.weights[..stored]);
    for slot in 0..3 {
        if slot == 0 || skin.weights[slot] != 0.0 {
            bytes[bones_at + slot] = skin.bones[slot];
        }
    }
    true
}

/// `before` with the mesh's numbers written into it, when the mesh still has the file's vertices and triangles.
fn patched(mesh: &EditMesh, before: &[u8], at: &Places) -> Option<Vec<u8>> {
    if mesh.triangles() != at.triangles || mesh.frame_keys.len() != at.frames.len() {
        return None;
    }
    let mut owner: Vec<Option<&Corner>> = vec![None; at.vertices];
    let mut placed = vec![false; at.triangles];
    let mut out = before.to_vec();
    for face in mesh.faces.values() {
        // A face of more than three corners lies in the file as a fan of triangles, one after the other.
        let (place, fan) = (face.place as usize, face.corners.len() - 2);
        if face.place == NO_PLACE || place + fan > at.triangles {
            return None;
        }
        for (k, taken) in placed[place..place + fan].iter_mut().enumerate() {
            if std::mem::replace(taken, true) {
                return None;
            }
            let triangle = place + k;
            for (slot, corner) in [0, k + 1, k + 2].into_iter().enumerate() {
                let v = face.corners[corner].vertex;
                if v as usize >= at.vertices {
                    return None;
                }
                let index = at.triangle0 + triangle * 6 + slot * 2;
                let now = (v as u16).to_le_bytes();
                if out[index..index + 2] != now {
                    out[index..index + 2].copy_from_slice(&now);
                }
            }
        }
        for corner in &face.corners {
            let v = corner.vertex as usize;
            match owner[v] {
                None => owner[v] = Some(corner),
                Some(first) => {
                    let same = first.point == corner.point
                        && first.uv.map(f32::to_bits) == corner.uv.map(f32::to_bits)
                        && bits3(first.normal) == bits3(corner.normal)
                        && (first.frame_normals.iter().map(|n| bits3(*n)))
                            .eq(corner.frame_normals.iter().map(|n| bits3(*n)));
                    if !same {
                        return None;
                    }
                }
            }
        }
    }
    for (v, corner) in owner.iter().enumerate() {
        let Some(corner) = corner else { continue };
        let point = mesh.points.get(&corner.point)?;
        let start = at.vertex(v);
        put(&mut out, start, &point.at);
        if let Some(skin) = &point.skin
            && !put_skin(&mut out, start + 12, at.weights, skin)
        {
            return None;
        }
        put(&mut out, start + at.normal_at(), &corner.normal);
        put(&mut out, start + at.normal_at() + 12, &corner.uv);
        for (f, &frame) in at.frames.iter().enumerate() {
            put(&mut out, frame + v * 24, &point.frames[f]);
            put(&mut out, frame + v * 24 + 12, &corner.frame_normals[f]);
        }
    }
    Some(out)
}

/// The file written whole from the mesh; its corners and faces then know their new places.
fn rebuilt(mesh: &mut EditMesh, before: &[u8], at: &Places) -> Result<(Vec<u8>, Vec<String>)> {
    let opened = read(reader_of(mesh.kind), before, false, 0)?;
    let frames = mesh.frame_keys.len();
    let mut vertex_of: HashMap<Vec<u32>, u32> = HashMap::new();
    let mut vertices: Vec<(u32, usize, usize)> = Vec::new();
    let mut given: Vec<(u32, Vec<u32>, u32)> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // For each vertex written, the vertex of the file its first corner came from; and the file's vertices that
    // repeat one of those.
    let mut first_of: Vec<u32> = Vec::new();
    let mut repeated: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    for (&id, face) in &mesh.faces {
        let mut own = Vec::with_capacity(face.corners.len());
        for (k, corner) in face.corners.iter().enumerate() {
            let mut key = vec![corner.point];
            key.extend(corner.uv.map(f32::to_bits));
            key.extend(bits3(corner.normal));
            key.extend(corner.frame_normals.iter().flat_map(|n| bits3(*n)));
            let next = vertices.len() as u32;
            let vertex = *vertex_of.entry(key).or_insert_with(|| {
                vertices.push((corner.point, id as usize, k));
                first_of.push(corner.vertex);
                next
            });
            // A vertex of the file that says what another says is written once.
            let first = first_of[vertex as usize];
            if corner.vertex != NO_PLACE && first != NO_PLACE && corner.vertex != first {
                repeated.insert(corner.vertex);
            }
            own.push(vertex);
        }
        let first = (indices.len() / 3) as u32;
        for k in 1..own.len() - 1 {
            indices.extend([own[0], own[k], own[k + 1]]);
        }
        given.push((id, own, first));
    }
    if indices.is_empty() {
        return Err(refuse(
            "A mesh needs at least one triangle: nothing was made",
        ));
    }
    if vertices.len() > MOST_VERTICES {
        return Err(refuse(format!(
            "The mesh would have {} vertices: the file numbers them with 16 bits, {MOST_VERTICES} at most. Nothing was \
             made",
            vertices.len()
        )));
    }
    if indices.len() / 3 > MOST_TRIANGLES {
        return Err(refuse(format!(
            "The mesh would have {} triangles: the client reads {MOST_TRIANGLES} at most. Nothing was made",
            indices.len() / 3
        )));
    }
    let mut model = opened.model.clone();
    let (was, _, _) = parts(&opened.model)?;
    let used: std::collections::BTreeSet<u32> = was.indices.iter().copied().collect();
    let loose = at.vertices - used.len();
    let target = &mut model.meshes[0];
    target.positions.clear();
    target.normals.clear();
    target.uvs.clear();
    let mut skin = ModelSkin {
        joints: Vec::new(),
        weights: Vec::new(),
    };
    let mut moving: Vec<VertexFrame> = (mesh.frame_keys.iter())
        .map(|&key| VertexFrame {
            key,
            positions: Vec::new(),
            normals: Vec::new(),
        })
        .collect();
    for &(point_id, face, k) in &vertices {
        let point = mesh.point(point_id)?;
        let corner = &mesh.faces[&(face as u32)].corners[k];
        target.positions.extend(point.at);
        target.normals.extend(corner.normal);
        target.uvs.extend(corner.uv);
        if let Some(s) = &point.skin {
            skin.joints.extend([
                u16::from(s.bones[0]),
                u16::from(s.bones[1]),
                u16::from(s.bones[2]),
                0,
            ]);
            skin.weights
                .extend([s.weights[0], s.weights[1], s.weights[2], 0.0]);
        }
        for f in 0..frames {
            moving[f].positions.extend(point.frames[f]);
            moving[f].normals.extend(corner.frame_normals[f]);
        }
    }
    target.indices = indices;
    let mut notes = Vec::new();
    let bytes = match mesh.kind {
        Kind::Item => {
            model.vertex_animation = (!moving.is_empty()).then_some(VertexAnimation {
                span: mesh.span,
                frames: moving,
            });
            if !at.frame_words {
                notes.push(
                    "The file now ends with its two frame words, both 0: the client reads them as it read their absence."
                        .to_owned(),
                );
            }
            mesh_write::item(&model, &at.name)?
        }
        Kind::Character => {
            target.skin = Some(skin);
            let wide = mesh_write::character(&model)?;
            if at.prefix > 0 {
                notes.push(format!(
                    "The {}-byte header the client skips was not carried into the rebuilt file.",
                    at.prefix
                ));
            }
            if at.weights == 3 {
                wide
            } else {
                match convert::layout(Reader::Character, &wide, 333) {
                    Ok(narrow) if narrow.changed.is_empty() => narrow.bytes,
                    _ => {
                        notes.push(
                            "The file is now in layout 444 (three weights a vertex): layout 333 holds one weight and \
                             cannot keep these."
                                .to_owned(),
                        );
                        wide
                    }
                }
            }
        }
    };
    if before.len() > at.end {
        notes.push(format!(
            "{} bytes after the mesh, which the client never reads, were not carried into the rebuilt file.",
            before.len() - at.end
        ));
    }
    if !repeated.is_empty() {
        notes.push(format!(
            "{} vertices that repeated another exactly (the same point, normal and UV) are written once in the rebuilt \
             file: it draws the same.",
            repeated.len()
        ));
    }
    if loose > 0 {
        notes.push(format!(
            "{loose} vertices no triangle names, which the client never draws, were not carried into the rebuilt file."
        ));
    }
    for (id, own, place) in given {
        if let Some(face) = mesh.faces.get_mut(&id) {
            face.place = place;
            for (corner, vertex) in face.corners.iter_mut().zip(own) {
                corner.vertex = vertex;
            }
        }
    }
    Ok((bytes, notes))
}

/// The mesh as a file. `before` is the file its corners and faces have their places in: the one it was taken from,
/// or the one it was last baked to.
pub fn bake(mesh: &mut EditMesh, before: &[u8]) -> Result<Baked> {
    mesh.check()?;
    let at = places(mesh.kind, before)?;
    if let Some(bytes) = patched(mesh, before, &at) {
        read(reader_of(mesh.kind), &bytes, false, 0).map_err(|e| {
            refuse(format!(
                "The edited file would not be read by the client ({e}): nothing was made"
            ))
        })?;
        return Ok(Baked {
            bytes,
            rebuilt: false,
            notes: Vec::new(),
        });
    }
    let (bytes, notes) = rebuilt(mesh, before, &at)?;
    Ok(Baked {
        bytes,
        rebuilt: true,
        notes,
    })
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
