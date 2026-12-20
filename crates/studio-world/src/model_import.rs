//! A `.glb` or an `.obj` (with its `.mtl` and pictures) made into a static model (`.SMOD`) a map's placement list names, and its picture as a `.dds` of the scene
//! textures. The `.glb` is read by the studio's own importer ([`glb::decode`] as static primitives), its parts made one
//! mesh and their pictures one atlas ([`atlas`]), then checked against the limits the game's readers keep ([`studio_formats::legacy`]'s SMOD reader and the
//! picture writer); every limit it passes over is said, and nothing is made. What is made is read back by the SMOD
//! reader of both rules of collision before it is handed out.
//!
//! The SMOD's collision is one mesh, the drawn one: Episodes 4 to 6 read a count of meshes (1) and Episode 8 a flag
//! (1) followed by one mesh, the same bytes, so one file serves both.

use studio_formats::legacy::{Reader, read};
use studio_formats::model::PreviewMesh;
use studio_formats::model::glb::{GlbKind, decode};
use studio_formats::model::obj;
use studio_formats::model::texture_ref::EmbeddedImage;
use studio_formats::texture::import::{Image, Stored};
use studio_formats::texture::ktx2::{TexFormat, check_size};
use studio_formats::texture::legacy_write::{Form, Own, write_form, write_new};

pub use studio_formats::model::atlas;

/// The most vertices one mesh of a static model has (the SMOD reader's count, and 16-bit triangles).
pub const MOST_VERTICES: usize = 65_536;
/// The most triangles one mesh has, and the most of one load (`GeometryParts`), drawn and collision meshes together.
pub const MOST_TRIANGLES: usize = 500_000;
/// The most vertices of one load, drawn and collision meshes together.
pub const MOST_LOAD_VERTICES: usize = 500_000;
/// The largest number a static model's reader takes as a position.
pub const MOST_COORDINATE: f32 = 1_000_000.0;
/// The longest file name made, without its extension.
const LONGEST_NAME: usize = 40;
/// A vertex's colour: white, lit by the map.
const WHITE: u32 = 0xFFFF_FFFF;

/// A static model made from a `.glb`.
#[derive(Debug, Clone)]
pub struct StaticModel {
    /// `<name>.smod`.
    pub smod: Vec<u8>,
    /// `<name>.dds`, the scene texture it names.
    pub texture: Vec<u8>,
    pub vertices: usize,
    pub triangles: usize,
    /// What the picture's writer has to say.
    pub notes: Vec<String>,
}

/// Why `name` cannot name the files, or `None`.
fn name_problem(name: &str) -> Option<String> {
    let fits = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if name.is_empty() || name.chars().count() > LONGEST_NAME || !name.chars().all(fits) {
        return Some(format!(
            "The model's name \"{name}\" is not 1 to {LONGEST_NAME} letters, digits, _ or -: rename the file"
        ));
    }
    None
}

/// Every limit of the game's readers that `mesh` and its picture pass over, in words. Empty: it fits.
pub fn over_limits(mesh: &PreviewMesh, image: &EmbeddedImage) -> Vec<String> {
    let (vertices, triangles) = (mesh.positions.len() / 3, mesh.indices.len() / 3);
    let mut out = Vec::new();
    if vertices > MOST_VERTICES {
        out.push(format!(
            "{vertices} vertices: a static model's mesh has at most {MOST_VERTICES}"
        ));
    }
    if triangles > MOST_TRIANGLES {
        out.push(format!(
            "{triangles} triangles: a mesh has at most {MOST_TRIANGLES}"
        ));
    }
    // The collision is the drawn mesh again: the load counts both.
    if vertices * 2 > MOST_LOAD_VERTICES {
        out.push(format!(
            "{vertices} vertices, twice with the collision: one model's load has at most {MOST_LOAD_VERTICES}"
        ));
    }
    if triangles * 2 > MOST_TRIANGLES {
        out.push(format!(
            "{triangles} triangles, twice with the collision: one model's load has at most {MOST_TRIANGLES}"
        ));
    }
    if mesh
        .positions
        .iter()
        .any(|v| !v.is_finite() || v.abs() > MOST_COORDINATE)
    {
        out.push(format!(
            "A position past {MOST_COORDINATE} steps, which the game's reader refuses"
        ));
    }
    if let Err(e) = check_size(TexFormat::Rgba8, image.width, image.height) {
        out.push(format!(
            "The picture, {} x {}: {e}",
            image.width, image.height
        ));
    }
    out
}

fn put_f32s(out: &mut Vec<u8>, values: &[f32]) {
    values
        .iter()
        .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn put_count(out: &mut Vec<u8>, n: usize) -> Result<(), String> {
    let n = u32::try_from(n).map_err(|_| "A count does not fit the file".to_owned())?;
    out.extend_from_slice(&n.to_le_bytes());
    Ok(())
}

fn put_indices(out: &mut Vec<u8>, indices: &[u32]) -> Result<(), String> {
    put_count(out, indices.len() / 3)?;
    for &i in indices {
        let i = u16::try_from(i).map_err(|_| "A triangle names a vertex past 65,535".to_owned())?;
        out.extend_from_slice(&i.to_le_bytes());
    }
    Ok(())
}

/// The smallest and largest of each axis of `positions`.
fn bounds(positions: &[f32]) -> ([f32; 3], [f32; 3]) {
    let mut low = [f32::MAX; 3];
    let mut high = [f32::MIN; 3];
    for p in positions.as_chunks::<3>().0 {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    (low, high)
}

/// `mesh` as a SMOD as `ParseStaticModel` reads it: a sphere and a box around it, one mesh naming `texture`, the box
/// again, and the mesh again as its collision.
pub fn smod(mesh: &PreviewMesh, texture: &[u8]) -> Result<Vec<u8>, String> {
    let n = mesh.positions.len() / 3;
    let (low, high) = bounds(&mesh.positions);
    let middle: [f32; 3] = std::array::from_fn(|k| (low[k] + high[k]) / 2.0);
    let radius = (mesh.positions.as_chunks::<3>().0.iter())
        .map(|p| {
            (0..3)
                .map(|k| (p[k] - middle[k]).powi(2))
                .sum::<f32>()
                .sqrt()
        })
        .fold(0.0, f32::max);
    let mut out = Vec::new();
    put_f32s(&mut out, &middle);
    put_f32s(&mut out, &[radius]);
    put_f32s(&mut out, &low);
    put_f32s(&mut out, &high);
    put_count(&mut out, 1)?;
    // The name and one NUL, the NUL counted: every mesh of the four real clients holds its name so (45,767 of
    // them, `smod_write_real_tests.rs`), and none without the NUL.
    put_count(&mut out, texture.len() + 1)?;
    out.extend_from_slice(texture);
    out.push(0);
    put_count(&mut out, n)?;
    for v in 0..n {
        put_f32s(&mut out, &mesh.positions[v * 3..][..3]);
        put_f32s(
            &mut out,
            mesh.normals
                .get(v * 3..v * 3 + 3)
                .unwrap_or(&[0.0, 1.0, 0.0]),
        );
        let colour = mesh.colors.get(v).copied().unwrap_or(WHITE);
        out.extend_from_slice(&colour.to_le_bytes());
        put_f32s(
            &mut out,
            mesh.uvs.get(v * 2..v * 2 + 2).unwrap_or(&[0.0, 0.0]),
        );
    }
    put_indices(&mut out, &mesh.indices)?;
    put_f32s(&mut out, &low);
    put_f32s(&mut out, &high);
    // The collision: one mesh (a count for Episodes 4 to 6, a flag for Episode 8).
    put_count(&mut out, 1)?;
    put_count(&mut out, n)?;
    put_f32s(&mut out, &mesh.positions[..n * 3]);
    put_indices(&mut out, &mesh.indices)?;
    Ok(out)
}

/// `image` as a new `.dds`: DXT1 or DXT5 when its sides are whole blocks, else 32-bit.
fn dds(image: &EmbeddedImage) -> Result<(Vec<u8>, Vec<String>), String> {
    let picture = Image {
        width: image.width,
        height: image.height,
        stored: Stored::Rgba(vec![image.rgba.clone()]),
        kind: String::new(),
    };
    let whole = image.width.is_multiple_of(4) && image.height.is_multiple_of(4);
    let written = if whole {
        write_new(Own::Dds, &picture)
    } else {
        write_form(&[], &picture, Form::Dds32)
    };
    written
        .map(|w| (w.bytes, w.notes))
        .map_err(|e| e.to_string())
}

/// The `.glb` `bytes` as a static model named `name` and its picture. Its primitives become one mesh and their
/// pictures one ([`atlas::pack`]). Refused with every reason it does not fit.
pub fn static_model(bytes: &[u8], name: &str) -> Result<StaticModel, Vec<String>> {
    if let Some(problem) = name_problem(name) {
        return Err(vec![problem]);
    }
    let made = decode(bytes, GlbKind::Static).map_err(|e| vec![e.to_string()])?;
    let parts: Vec<(&PreviewMesh, &EmbeddedImage)> =
        made.parts.iter().map(|p| (&p.mesh, &*p.image)).collect();
    let (mesh, image, notes) = merged(&parts, "The .glb")?;
    made_of(&mesh, &image, name, notes)
}

/// The `.obj` `bytes`, with the `.mtl` files and pictures `open` reads beside it, as a static model named `name`. Its
/// parts become one mesh and their pictures one ([`atlas::pack`]). Refused with every reason it does not fit.
pub fn static_model_obj(
    bytes: &[u8],
    name: &str,
    open: &mut obj::Open,
) -> Result<StaticModel, Vec<String>> {
    if let Some(problem) = name_problem(name) {
        return Err(vec![problem]);
    }
    let made = obj::decode(bytes, open).map_err(|e| vec![e.to_string()])?;
    let parts: Vec<(&PreviewMesh, &EmbeddedImage)> =
        made.parts.iter().map(|p| (&p.mesh, &*p.image)).collect();
    let (mesh, image, mut notes) = merged(&parts, "The .obj")?;
    notes.splice(0..0, made.notes);
    made_of(&mesh, &image, name, notes)
}

/// `parts` as one mesh drawn with one picture, and what packing the pictures had to say.
fn merged(
    parts: &[(&PreviewMesh, &EmbeddedImage)],
    file: &str,
) -> Result<(PreviewMesh, EmbeddedImage, Vec<String>), Vec<String>> {
    let Some((first, _)) = parts.first() else {
        return Err(vec![format!("{file} has no mesh")]);
    };
    let pieces: Vec<atlas::Piece> = parts
        .iter()
        .map(|(mesh, image)| atlas::Piece {
            name: &mesh.name,
            uvs: &mesh.uvs,
            image,
        })
        .collect();
    let packed = atlas::pack(&pieces)?;
    let coloured = parts.iter().any(|(m, _)| !m.colors.is_empty());
    let mut mesh = PreviewMesh {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        colors: Vec::new(),
        indices: Vec::new(),
        ..(*first).clone()
    };
    for ((part, _), uvs) in parts.iter().zip(packed.uvs) {
        let count = part.positions.len() / 3;
        let base = u32::try_from(mesh.positions.len() / 3)
            .map_err(|_| vec!["Too many vertices".to_owned()])?;
        mesh.positions.extend(&part.positions);
        mesh.normals.extend(&part.normals);
        mesh.uvs.extend(uvs);
        if coloured {
            let mut colors = part.colors.clone();
            colors.resize(count, WHITE);
            mesh.colors.extend(colors);
        }
        mesh.indices.extend(part.indices.iter().map(|i| i + base));
    }
    Ok((mesh, packed.image, packed.notes))
}

/// What `smod` writes that the file did not give, in words: a value made up here never goes into a client's file
/// unsaid. The values are `smod`'s own (up for a normal, white for a colour, the picture's corner for a place on it).
fn plain_values(mesh: &PreviewMesh) -> Vec<String> {
    let n = mesh.positions.len() / 3;
    let without = |given: usize| n.saturating_sub(given);
    let mut said = Vec::new();
    let normals = without(mesh.normals.len() / 3);
    if normals > 0 {
        said.push(format!(
            "The file gives no normal for {normals} of its {n} vertices: each is written pointing up (0, 1, 0), so the light falls on them as on flat ground"
        ));
    }
    let places = without(mesh.uvs.len() / 2);
    if places > 0 {
        said.push(format!(
            "The file gives no place on the picture for {places} of its {n} vertices: each is written at the picture's corner (0, 0)"
        ));
    }
    if mesh.colors.len() < n {
        said.push(
            "The file gives no vertex colours: every vertex is written white, which leaves the picture's own colours as they are"
                .to_owned(),
        );
    }
    said.push(
        "The model's collision is the drawn mesh, triangle for triangle: the file gives none of its own".to_owned(),
    );
    said
}

/// `mesh` and `image` as a static model named `name`, checked against the game's limits and read back.
fn made_of(
    mesh: &PreviewMesh,
    image: &EmbeddedImage,
    name: &str,
    mut notes: Vec<String>,
) -> Result<StaticModel, Vec<String>> {
    let over = over_limits(mesh, image);
    if !over.is_empty() {
        return Err(over);
    }
    let texture_name = format!("{name}.dds");
    let smod = smod(mesh, texture_name.as_bytes()).map_err(|e| vec![e])?;
    // What is made is read as the game reads it, by each rule of collision.
    for episode8 in [false, true] {
        let opened = read(Reader::Static, &smod, episode8, 0)
            .map_err(|e| vec![format!("The model made is refused by the reader: {e}")])?;
        if opened.model.notes.iter().any(|n| n.contains("refuse")) {
            return Err(vec![
                "The model made reads by one rule of collision only".to_owned(),
            ]);
        }
    }
    let (texture, written) = dds(image).map_err(|e| vec![e])?;
    notes.extend(written);
    notes.extend(plain_values(mesh));
    Ok(StaticModel {
        smod,
        texture,
        vertices: mesh.positions.len() / 3,
        triangles: mesh.indices.len() / 3,
        notes,
    })
}

#[cfg(test)]
#[path = "model_import_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "model_import_tests.rs"]
mod tests;
