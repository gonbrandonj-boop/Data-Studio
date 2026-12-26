//! An item mesh (`.3DO`) moved, turned and its UVs moved, scaled or flipped, as new bytes.
//!
//! Only the numbers the edit names are written: a part of the edit that changes nothing leaves its bytes as they
//! are, so an edit of nothing gives the same file. The name, the triangles and the frames' keys are never written.
//! The vertex frames move and turn with the mesh, each with its normals, so a frame still fits its vertices. What is
//! made is read again by the client's reader before it is given.
//!
//! The axes are the file's own, as stored: nothing here says which of them is up in the game.

use super::{Converted, get, item_spots, put, refuse};
use crate::error::Result;
use crate::legacy::{Reader, read};

/// The bytes of a vertex before its UV: a position and a normal.
const UV_AT: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reshape {
    /// Degrees about the file's X axis, then its Y, then its Z, around the file's origin.
    pub turned: [f32; 3],
    /// Added to every position after the turn.
    pub moved: [f32; 3],
    /// A UV is flipped first (`1 - u`), then scaled, then moved.
    pub flip_u: bool,
    pub flip_v: bool,
    pub uv_scaled: [f32; 2],
    pub uv_moved: [f32; 2],
}

impl Default for Reshape {
    fn default() -> Self {
        Self {
            turned: [0.0; 3],
            moved: [0.0; 3],
            flip_u: false,
            flip_v: false,
            uv_scaled: [1.0; 2],
            uv_moved: [0.0; 2],
        }
    }
}

impl Reshape {
    /// The edit in words: only what it changes.
    pub fn words(&self) -> String {
        let three = |v: [f32; 3]| format!("{}, {}, {}", v[0], v[1], v[2]);
        let mut parts = Vec::new();
        if self.turned != [0.0; 3] {
            parts.push(format!(
                "turned {} degrees about X, Y, Z",
                three(self.turned)
            ));
        }
        if self.moved != [0.0; 3] {
            parts.push(format!("moved {}", three(self.moved)));
        }
        let mut uv = Vec::new();
        if self.flip_u {
            uv.push("U flipped".to_owned());
        }
        if self.flip_v {
            uv.push("V flipped".to_owned());
        }
        if self.uv_scaled != [1.0; 2] {
            uv.push(format!(
                "scaled {} by {}",
                self.uv_scaled[0], self.uv_scaled[1]
            ));
        }
        if self.uv_moved != [0.0; 2] {
            uv.push(format!("moved {}, {}", self.uv_moved[0], self.uv_moved[1]));
        }
        if !uv.is_empty() {
            parts.push(format!("UVs: {}", uv.join(", ")));
        }
        let all = parts.join("; ");
        let mut letters = all.chars();
        match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect(),
            None => "Nothing".to_owned(),
        }
    }

    fn turns(&self) -> bool {
        self.turned.iter().any(|d| *d != 0.0)
    }

    fn check(&self) -> Result<()> {
        let numbers = (self.turned.iter())
            .chain(&self.moved)
            .chain(&self.uv_scaled)
            .chain(&self.uv_moved);
        if numbers.clone().any(|n| !n.is_finite()) {
            return Err(refuse("Every number of the edit must be a number"));
        }
        if self.uv_scaled.contains(&0.0) {
            return Err(refuse(
                "A UV scale of 0 would put the whole picture on one line: use another number",
            ));
        }
        Ok(())
    }

    /// The turn as a matrix, rows first: about X, then Y, then Z.
    fn matrix(&self) -> [[f64; 3]; 3] {
        let [x, y, z] = self.turned.map(|d| f64::from(d).to_radians());
        let ((sx, cx), (sy, cy), (sz, cz)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
        [
            [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
            [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
            [-sy, cy * sx, cy * cx],
        ]
    }
}

/// `v` turned by `m`; a quarter turn gives whole numbers, not ones a hair off.
fn turn(m: &[[f64; 3]; 3], v: [f32; 3]) -> [f64; 3] {
    let v = v.map(f64::from);
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

/// A number the edit made, as the file holds it; one too large for the file is refused, never written as infinity.
fn held(value: f64) -> Result<f32> {
    let held = value as f32;
    if !held.is_finite() {
        return Err(refuse(
            "The edit would give a number too large for the file: nothing was made",
        ));
    }
    Ok(held)
}

fn floats2(bytes: &[u8], at: usize) -> [f32; 2] {
    let f = |i: usize| f32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    [f(at), f(at + 4)]
}

/// What an item mesh holds, counted in the file's own order: an edit here never adds, removes or reorders one of
/// them, so a vertex's or a triangle's place in the file names it for as long as the file is this mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemCounts {
    pub vertices: usize,
    pub triangles: usize,
    /// The vertex frames after the triangles; 0 for a mesh that has none.
    pub frames: usize,
}

/// The counts of the item mesh `bytes`, read as the client's reader takes it.
pub fn item_counts(bytes: &[u8]) -> Result<ItemCounts> {
    let opened = read(Reader::Item, bytes, false, 0)?;
    let spots = item_spots(bytes)?;
    let vertices = spots.positions.len();
    Ok(ItemCounts {
        vertices,
        triangles: (opened.model.meshes.iter())
            .map(|m| m.indices.len() / 3)
            .sum(),
        frames: spots.frames.len().checked_div(vertices).unwrap_or(0),
    })
}

/// The item mesh `bytes` with `edit` made. A stored number that is no number (some of a client's own meshes hold
/// such) is left as it is, with the rest of its vertex: it has no place to move from.
pub fn reshape(bytes: &[u8], edit: &Reshape) -> Result<Converted> {
    edit.check()?;
    read(Reader::Item, bytes, false, 0)?;
    let spots = item_spots(bytes)?;
    let mut out = bytes.to_vec();
    let mut notes = Vec::new();
    let mut left = 0usize;

    let (turns, moves) = (edit.turns(), edit.moved.iter().any(|m| *m != 0.0));
    if turns || moves {
        let m = edit.matrix();
        for &at in spots.positions.iter().chain(&spots.frames) {
            let (p, n) = (get(&out, at), get(&out, at + spots.normal));
            if p.iter().chain(&n).any(|v| !v.is_finite()) {
                left += 1;
                continue;
            }
            let turned = if turns { turn(&m, p) } else { p.map(f64::from) };
            let mut now = p;
            for k in 0..3 {
                // An axis the edit does not touch keeps its bytes: -0 plus 0 would be another number's bits.
                if turns || edit.moved[k] != 0.0 {
                    now[k] = held(turned[k] + f64::from(edit.moved[k]))?;
                }
            }
            put(&mut out, at, now);
            if turns {
                let n = turn(&m, n);
                put(
                    &mut out,
                    at + spots.normal,
                    [held(n[0])?, held(n[1])?, held(n[2])?],
                );
            }
        }
        let frames = spots.frames.len() / spots.positions.len().max(1);
        notes.push(format!(
            "{} vertices {}{}.",
            spots.positions.len(),
            match (turns, moves) {
                (true, true) => "turned and moved",
                (true, false) => "turned",
                _ => "moved",
            },
            match frames {
                0 => String::new(),
                1 => ", and its one vertex frame with them".to_owned(),
                n => format!(", and its {n} vertex frames with them"),
            }
        ));
    }

    let uv = edit.flip_u || edit.flip_v || edit.uv_scaled != [1.0; 2] || edit.uv_moved != [0.0; 2];
    if uv {
        let flips = [edit.flip_u, edit.flip_v];
        for &vertex in &spots.positions {
            let at = vertex + UV_AT;
            let was = floats2(&out, at);
            for k in 0..2 {
                if !was[k].is_finite() {
                    left += 1;
                    continue;
                }
                if !flips[k] && edit.uv_scaled[k] == 1.0 && edit.uv_moved[k] == 0.0 {
                    continue;
                }
                let flipped = if flips[k] {
                    1.0 - f64::from(was[k])
                } else {
                    f64::from(was[k])
                };
                let now =
                    held(flipped * f64::from(edit.uv_scaled[k]) + f64::from(edit.uv_moved[k]))?;
                out[at + 4 * k..at + 4 * k + 4].copy_from_slice(&now.to_le_bytes());
            }
        }
        notes.push(format!(
            "The UVs of {} vertices changed.",
            spots.positions.len()
        ));
    }
    if left > 0 {
        notes.push(format!(
            "{left} stored values are no numbers and were left as they are."
        ));
    }
    read(Reader::Item, &out, false, 0).map_err(|e| {
        refuse(format!(
            "The edited file would not be read by the client ({e}): nothing was made"
        ))
    })?;
    Ok(Converted {
        bytes: out,
        changed: Vec::new(),
        notes,
    })
}

#[cfg(test)]
#[path = "reshape_tests.rs"]
mod tests;
