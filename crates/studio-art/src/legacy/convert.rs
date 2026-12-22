//! A character mesh or a cloak cloth (`.3DC`) in the other vertex layout, 333 or 444, and a mesh
//! scaled by three factors, each as new bytes. A 333 vertex stores one weight and the client takes the second as
//! one minus it and the third as 0; a 444 vertex stores all three. What is made is read again by the
//! client's reader before it is given, so a file the client would refuse is never made.

use super::{Cursor, Reader};
use crate::error::{FormatError, Result};

/// New bytes, the vertices whose stored values a layout change could not keep (by index), and notes in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    pub bytes: Vec<u8>,
    pub changed: Vec<usize>,
    pub notes: Vec<String>,
}

fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// Where the parts of a character mesh or a cloak cloth lie: the end of its leading word and header, its vertex count
/// and the first vertex; `weights`, how many each vertex stores (333 one, 444 three, a cloth of another version none).
struct Layout {
    lead: i32,
    head: usize,
    weights: usize,
    vertices: usize,
    first: usize,
}

impl Layout {
    /// A vertex: its position, its weights, 4 bone bytes, a normal and a UV.
    fn width(&self) -> usize {
        36 + 4 * self.weights
    }
}

/// The layout of a character mesh or a cloak cloth (the same, without bones) the client
/// reads (checked whole by its reader first).
fn layout_of(reader: Reader, bytes: &[u8]) -> Result<Layout> {
    super::read(reader, bytes, false, 0)?;
    let mut r = Cursor::new(bytes, |_| "Truncated character asset".to_owned());
    let lead = r.i32()?;
    if lead < 333 {
        r.take(lead as usize)?;
    }
    let head = r.at;
    if reader == Reader::Character {
        let bones = r.u32()? as usize;
        r.take(bones * 64)?;
    }
    let vertices = r.u32()? as usize;
    Ok(Layout {
        lead,
        head,
        weights: match lead {
            ..=333 => 1,
            444 => 3,
            _ => 0,
        },
        vertices,
        first: r.at,
    })
}

/// The vertex numbers in words, the first twenty and how many more.
fn listed(vertices: &[usize]) -> String {
    let shown: Vec<String> = vertices.iter().take(20).map(usize::to_string).collect();
    match vertices.len() {
        n if n > 20 => format!("{} and {} more", shown.join(", "), n - 20),
        _ => shown.join(", "),
    }
}

/// How far two weights may lie apart and still be the same one: a few steps of a float near 1.
const WEIGHT_STEP: f32 = 4.0 * f32::EPSILON;

/// `bytes`, read by `reader` (a character mesh or a cloak cloth), in layout `to` (333 or 444; a 333 file leads with 0).
/// 333 to 444 stores the second weight as the client reads it (one minus the first) and the third as 0, so no vertex
/// draws otherwise. 444 to 333 keeps the first weight: a vertex whose stored second and third weights are not those is
/// named in `changed`. The bones, the triangles and any bytes after them are kept as they are.
pub fn layout(reader: Reader, bytes: &[u8], to: u32) -> Result<Converted> {
    if !matches!(reader, Reader::Character | Reader::Cloth) {
        return Err(refuse(
            "Only a character mesh or a cloak has a 333 or 444 layout to change",
        ));
    }
    if !matches!(to, 333 | 444) {
        return Err(refuse("A mesh's layout is 333 or 444"));
    }
    let at = layout_of(reader, bytes)?;
    if at.weights == 0 {
        return Err(refuse(format!(
            "This cloak is layout {}: only 333 and 444 change into each other",
            at.lead
        )));
    }
    let three = at.weights == 3;
    if three == (to == 444) {
        return Err(refuse(format!(
            "It is layout {to} already: nothing to change"
        )));
    }
    let (from_width, to_width) = (at.width(), if three { 40 } else { 48 });
    let mut out = Vec::with_capacity(bytes.len() + at.vertices * 8);
    // A 333 file's leading word is 0, no header, as every 333 file of the four clients stores it (the client reads 0 and
    // 333 alike).
    let lead: i32 = if to == 444 { 444 } else { 0 };
    out.extend_from_slice(&lead.to_le_bytes());
    out.extend_from_slice(&bytes[at.head..at.first]);
    let mut changed = Vec::new();
    for v in 0..at.vertices {
        let vertex = &bytes[at.first + v * from_width..][..from_width];
        let first = f32::from_le_bytes([vertex[12], vertex[13], vertex[14], vertex[15]]);
        let second = 1.0 - first;
        out.extend_from_slice(&vertex[..16]);
        if three {
            // As numbers, not bits: one minus a weight rounds, and a mesh back from a .glb has some a step beside.
            let is = |at: usize, weight: f32| {
                let stored = f32::from_le_bytes([
                    vertex[at],
                    vertex[at + 1],
                    vertex[at + 2],
                    vertex[at + 3],
                ]);
                (stored - weight).abs() <= WEIGHT_STEP
            };
            if !is(16, second) || !is(20, 0.0) {
                changed.push(v);
            }
            out.extend_from_slice(&vertex[24..]);
        } else {
            out.extend_from_slice(&second.to_le_bytes());
            out.extend_from_slice(&0f32.to_le_bytes());
            out.extend_from_slice(&vertex[16..]);
        }
    }
    out.extend_from_slice(&bytes[at.first + at.vertices * from_width..]);
    debug_assert_eq!(
        out.len(),
        4 + (at.first - at.head)
            + at.vertices * to_width
            + (bytes.len() - at.first - at.vertices * from_width)
    );
    let mut notes = Vec::new();
    if (1..333).contains(&at.lead) {
        notes.push(format!(
            "The {}-byte header after the leading word is not kept: a 444 file has none.",
            at.lead
        ));
    }
    if !changed.is_empty() {
        notes.push(format!(
            "{} of {} vertices change: they keep only their first weight, as the client reads the second of a 333 \
             vertex as one minus the first and the third as 0. Vertices {}.",
            changed.len(),
            at.vertices,
            listed(&changed)
        ));
        // The client keeps a cloth's weights and bones and reads neither again.
        if reader == Reader::Cloth {
            notes.push(
                "The game client does not use a cloak's weights: it moves and draws the same."
                    .to_owned(),
            );
        }
    }
    super::read(reader, &out, false, 0).map_err(|e| {
        refuse(format!(
            "The {to} file would not be read by the client ({e}): nothing was made"
        ))
    })?;
    Ok(Converted {
        bytes: out,
        changed,
        notes,
    })
}

/// Where a mesh's positions and normals lie: each vertex's offset, and the offsets of a frame's vertices.
struct Spots {
    /// Byte offsets of each position (and the normal's, 12 bytes on or `normal` bytes on).
    positions: Vec<usize>,
    normal: usize,
    /// Positions of the vertex frames, each followed by its normal.
    frames: Vec<usize>,
}

/// The positions of a character mesh or a cloak cloth.
fn skinned_spots(reader: Reader, bytes: &[u8]) -> Result<Spots> {
    let at = layout_of(reader, bytes)?;
    Ok(Spots {
        positions: (0..at.vertices)
            .map(|v| at.first + v * at.width())
            .collect(),
        normal: at.width() - 20,
        frames: Vec::new(),
    })
}

/// The positions of an item mesh and of its vertex frames.
fn item_spots(bytes: &[u8]) -> Result<Spots> {
    let mut r = Cursor::new(bytes, |_| "Truncated character asset".to_owned());
    let name = r.u32()? as usize;
    r.take(name)?;
    let vertices = r.u32()? as usize;
    let positions = (0..vertices).map(|v| r.at + v * 32).collect();
    r.take(vertices * 32)?;
    let faces = r.u32()? as usize;
    r.take(faces * 6)?;
    let mut frames = Vec::new();
    if r.left() >= 8 {
        r.i32()?;
        let count = r.u32()? as usize;
        for _ in 0..count {
            r.i32()?;
            frames.extend((0..vertices).map(|v| r.at + v * 24));
            r.take(vertices * 24)?;
        }
    }
    Ok(Spots {
        positions,
        normal: 12,
        frames,
    })
}

fn get(bytes: &[u8], at: usize) -> [f32; 3] {
    let f = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    [f(at), f(at + 4), f(at + 8)]
}

fn put(bytes: &mut [u8], at: usize, value: [f32; 3]) {
    for (i, v) in value.iter().enumerate() {
        bytes[at + 4 * i..at + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// Refuses factors a mesh is not scaled by.
pub(crate) fn check_factors(factors: [f32; 3]) -> Result<()> {
    // shortcut: a factor below 0 would mirror the mesh and turn its triangles inside out; refused until it is asked for.
    if factors.iter().any(|f| !f.is_finite() || *f <= 0.0) {
        return Err(refuse(
            "Each factor is a number above 0: a mesh is not scaled to nothing or mirrored here",
        ));
    }
    Ok(())
}

/// The normal `n` of a surface scaled by `factors`, of length 1; one that has no direction stays.
pub(crate) fn turned(n: [f32; 3], factors: [f32; 3]) -> [f32; 3] {
    let turned = [n[0] / factors[0], n[1] / factors[1], n[2] / factors[2]];
    let length = turned.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length.is_finite() && length > 0.0 {
        turned.map(|x| x / length)
    } else {
        n
    }
}

/// `bytes`, read by `reader` (a character mesh, a cloak cloth or an item mesh), with every position, its frames' too,
/// scaled by `factors` (x, y, z). An axis of factor 1 keeps its bytes, so 1, 1, 1 gives the same bytes. Uneven factors
/// turn the normals as the surface turns (each divided by its axis's factor, then made of length 1 again); even ones
/// keep them.
pub fn scale(reader: Reader, bytes: &[u8], factors: [f32; 3]) -> Result<Converted> {
    check_factors(factors)?;
    super::read(reader, bytes, false, 0)?;
    let spots = match reader {
        Reader::Character | Reader::Cloth => skinned_spots(reader, bytes)?,
        Reader::Item => item_spots(bytes)?,
        _ => {
            return Err(refuse(
                "Scale is offered for a .3DC or .3DO mesh: this file is read by another of the client's readers",
            ));
        }
    };
    let mut out = bytes.to_vec();
    let even = factors[0] == factors[1] && factors[1] == factors[2];
    let frames = spots.frames.iter().map(|&at| (at, 12));
    for (at, normal) in spots
        .positions
        .iter()
        .map(|&at| (at, spots.normal))
        .chain(frames)
    {
        let mut p = get(&out, at);
        for (k, f) in factors.iter().enumerate() {
            if *f != 1.0 {
                p[k] *= f;
            }
        }
        put(&mut out, at, p);
        if !even {
            let n = turned(get(&out, at + normal), factors);
            put(&mut out, at + normal, n);
        }
    }
    let mut notes = Vec::new();
    if reader == Reader::Character {
        notes.push(
            "The bones are not scaled: the client moves the mesh by its clips' bones, which keep their size."
                .to_owned(),
        );
    }
    super::read(reader, &out, false, 0).map_err(|e| {
        refuse(format!(
            "The scaled file would not be read by the client ({e}): nothing was made"
        ))
    })?;
    Ok(Converted {
        bytes: out,
        changed: Vec::new(),
        notes,
    })
}

#[path = "reshape.rs"]
mod reshape;
pub use reshape::{ItemCounts, Reshape, item_counts, reshape};

#[cfg(test)]
#[path = "convert_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "convert_tests.rs"]
mod tests;
