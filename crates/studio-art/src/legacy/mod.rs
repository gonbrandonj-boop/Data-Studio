//! Old clients' raw files (EP4, EP5, EP6, EP8), read as the game client reads them.
//!
//! Meshes: `.3DC`, `.3DO`, `.SMOD`, `.VANI` and `.DG` each go to the reader the client gives that
//! file, and come out as the [`PreviewModel`]
//! the other decoders give, so the model viewer draws them as it draws any model. A file the client refuses is refused
//! with the client's words. Nothing here writes a file.
//!
//! Effects: `.EFT`, `.3DE` and `.Seff`, in [`effect`]. World files: `.wld`, `.zon`, `.wtr`,
//! `.mani` and `.env`, in [`world`]; a `.wld`'s and a `.zon`'s edits, in [`world_write`].

pub mod ani;
pub mod ani_write;
pub mod convert;
pub mod coverage;
pub mod dungeon;
pub mod dungeon_write;
pub mod effect;
pub mod effect_write;
pub mod hold;
pub mod looks;
pub mod mani_write;
pub mod mesh;
pub mod mesh_write;
pub mod mlx;
pub mod profile;
pub mod respell;
pub mod smod;
pub mod smod_write;
pub mod uses;
pub mod vani;
pub mod vani_write;
pub mod water_write;
pub mod world;
mod world_extras;
#[cfg(test)]
mod world_facts;
pub mod world_write;
mod zone;
mod zone_write;

pub use studio_media::legacy::cursor;

use crate::error::{FormatError, Result};
use crate::model::{PreviewModel, update_bounds};

/// Which of the client's readers a raw model file goes to (shStudio's manual choice, X7, picks among the first three).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reader {
    /// A `.3DC` body, monster, NPC, mount, wing or static cloak part: `DecodeCharacterMesh`.
    Character,
    /// A `.3DC` cloak cloth: `CloakCloth::LoadMesh`.
    Cloth,
    /// A `.3DO` weapon, shield or drop: `DecodeCharacterAttachmentMesh`.
    Item,
    /// A `.SMOD` building, shape, tree, grass or object: `ParseStaticModel`.
    Static,
    /// A `.VANI` vertex-frame model: `DecodeVaniModel`.
    Morph,
    /// A `.DG` dungeon: `ParseDungeon`.
    Dungeon,
}

/// The reader the client gives a file by its path, or `None` when the extension is none of the five. A `.3DC` directly
/// in `cloak\Character\<race>\3DC\` is a cloak's cloth (the profile names it `<dir>/3DC/<name>`, read by 005B9720);
/// every other `.3DC`, the cloak's own static
/// meshes in `3DC\Static\` included, is a character mesh.
pub fn reader_of(path: &str) -> Option<Reader> {
    let parts: Vec<String> = path
        .split(['\\', '/'])
        .map(str::to_ascii_lowercase)
        .collect();
    let name = parts.last()?;
    let ext = name.rsplit_once('.')?.1;
    Some(match ext {
        "3dc" => {
            let n = parts.len();
            let cloth = n >= 5
                && parts[n - 2] == "3dc"
                && parts[n - 4] == "character"
                && parts[n - 5] == "cloak";
            if cloth {
                Reader::Cloth
            } else {
                Reader::Character
            }
        }
        "3do" => Reader::Item,
        "smod" => Reader::Static,
        "vani" => Reader::Morph,
        "dg" => Reader::Dungeon,
        _ => return None,
    })
}

/// A raw model as read: the preview, and in words how the file was read (its layout).
#[derive(Debug, Clone)]
pub struct Opened {
    pub model: PreviewModel,
    pub layout: String,
}

/// One collision mesh of a static model, in the client's space: three floats a position, three indices a triangle.
/// Never drawn by the game; the world view collides with it for the lists that collide.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollisionMesh {
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
}

/// The collision meshes of the SMOD `bytes` (`ParseStaticModel`'s second half), by the rule of `episode8` first. A
/// triangle that names a position its mesh does not hold is left out, and a mesh left with none is too.
pub fn collision(bytes: &[u8], episode8: bool) -> Result<Vec<CollisionMesh>> {
    let meshes = smod::solids(bytes, episode8)?.into_iter().filter_map(|s| {
        let held = s.positions.len() / 3;
        let indices: Vec<u32> = (s.indices.as_chunks::<3>().0.iter())
            .filter(|t| t.iter().all(|&i| usize::from(i) < held))
            .flat_map(|t| t.iter().map(|&i| u32::from(i)))
            .collect();
        (!indices.is_empty()).then_some(CollisionMesh {
            positions: s.positions,
            indices,
        })
    });
    Ok(meshes.collect())
}

/// Reads `bytes` with `reader`, in the client's space. `episode8` picks the SMOD collision rule tried first (the place's
/// episode); `frame` is the VANI frame the meshes show (0 for the other kinds).
pub fn read(reader: Reader, bytes: &[u8], episode8: bool, frame: u32) -> Result<Opened> {
    let (mut model, layout) = match reader {
        Reader::Character => mesh::character(bytes)?,
        Reader::Cloth => mesh::cloth(bytes)?,
        Reader::Item => mesh::item(bytes)?,
        Reader::Static => smod::read(bytes, episode8)?,
        Reader::Morph => vani::read(bytes, frame)?,
        Reader::Dungeon => dungeon::read(bytes)?,
    };
    update_bounds(&mut model);
    Ok(Opened { model, layout })
}

/// The model as text, for Copy as text (shStudio's "Dump as text…", X8): its kind and layout, its box, then every mesh's
/// vertices and triangles as the preview holds them (positions, normals, UVs, colours `AARRGGBB`, three joints and
/// weights).
pub fn dump(model: &PreviewModel, layout: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let (lo, hi) = (model.bounds_min, model.bounds_max);
    let _ = writeln!(out, "{:?}: {layout}", model.kind);
    let _ = writeln!(
        out,
        "box {} {} {} to {} {} {}",
        lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
    );
    for (i, m) in model.meshes.iter().enumerate() {
        let texture = m
            .texture
            .and_then(|t| model.textures.get(t))
            .map_or(String::new(), |t| format!(", texture {}", t.name));
        let (v, t) = (m.positions.len() / 3, m.indices.len() / 3);
        let _ = writeln!(
            out,
            "mesh {i} {}{texture}: {v} vertices, {t} triangles",
            m.name
        );
        for k in 0..v {
            let p = &m.positions[k * 3..k * 3 + 3];
            let _ = write!(out, "v {k} {} {} {}", p[0], p[1], p[2]);
            if let Some(n) = m.normals.get(k * 3..k * 3 + 3) {
                let _ = write!(out, " n {} {} {}", n[0], n[1], n[2]);
            }
            if let Some(uv) = m.uvs.get(k * 2..k * 2 + 2) {
                let _ = write!(out, " uv {} {}", uv[0], uv[1]);
            }
            if let Some(c) = m.colors.get(k) {
                let _ = write!(out, " c {c:08X}");
            }
            if let Some(s) = &m.skin {
                let (j, w) = (&s.joints[k * 4..k * 4 + 3], &s.weights[k * 4..k * 4 + 3]);
                let _ = write!(
                    out,
                    " j {} {} {} w {} {} {}",
                    j[0], j[1], j[2], w[0], w[1], w[2]
                );
            }
            out.push('\n');
        }
        for (k, tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let _ = writeln!(out, "t {k} {} {} {}", tri[0], tri[1], tri[2]);
        }
    }
    out
}

/// A little-endian cursor over a whole file; a short read is refused with the reader's own words for it.
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    pub at: usize,
    truncated: fn(usize) -> String,
}

impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8], truncated: fn(usize) -> String) -> Self {
        Self {
            bytes,
            at: 0,
            truncated,
        }
    }

    pub fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.left() {
            return Err(FormatError::invalid((self.truncated)(self.at)));
        }
        let out = &self.bytes[self.at..self.at + n];
        self.at += n;
        Ok(out)
    }

    fn word(&mut self) -> Result<[u8; 4]> {
        let b = self.take(4)?;
        Ok([b[0], b[1], b[2], b[3]])
    }

    pub fn u32(&mut self) -> Result<u32> {
        self.word().map(u32::from_le_bytes)
    }

    pub fn i32(&mut self) -> Result<i32> {
        self.word().map(i32::from_le_bytes)
    }

    pub fn f32(&mut self) -> Result<f32> {
        self.word().map(f32::from_le_bytes)
    }

    pub fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn vec3(&mut self) -> Result<[f32; 3]> {
        Ok([self.f32()?, self.f32()?, self.f32()?])
    }
}

#[cfg(test)]
pub(crate) mod real_tests;
#[cfg(test)]
mod tests;
