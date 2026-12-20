//! A dungeon (`.DG`) kept whole and written back, and the dungeon builder's edits of its pieces.
//!
//! [`Doc::parse`] keeps every byte [`super::dungeon::read`] reads (each texture name's whole 256-byte field, each node's
//! five points, each child flag as written), so [`Doc::write`] gives the file back byte for byte. A piece is one object
//! of one octree node: a texture and its meshes. Each edit is written and read again by the client's reader
//! ([`super::dungeon::read`]) before it is given: what the client refuses is never made.

use super::Cursor;
use super::dungeon;
use crate::error::{FormatError, Result};

fn refuse(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

/// One 44-byte vertex as stored, word by word: position (0..3), normal (3..6), colour (6), UV (7..9), lightmap UV
/// (9..11). Kept as words so every bit comes back.
type Vertex = [u32; 11];

#[derive(Debug, Clone, PartialEq)]
struct Mesh {
    lightmap: i32,
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
struct Object {
    texture: u32,
    meshes: Vec<Mesh>,
    /// Whether its collision is rebuilt from its triangles ([`collision`]); judged when the builder first touches its
    /// node, never written.
    solid: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
struct Collision {
    positions: Vec<[f32; 3]>,
    indices: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    /// The centre and the two boxes' corners, as written.
    points: [[f32; 3]; 5],
    objects: Vec<Object>,
    collision: Option<Collision>,
    /// Each of the eight child flags as written (any non-zero names a child) and the child it names.
    children: Vec<(i32, Option<Node>)>,
}

/// A whole `.DG`.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    bounds: [[f32; 3]; 2],
    /// Each texture name's whole field: the client reads it to its first NUL.
    names: Vec<Vec<u8>>,
    lightmaps: i32,
    /// The root flag as written, and the root it names.
    root: (i32, Option<Node>),
}

const NAME: usize = 256;

fn vector(r: &mut Cursor<'_>) -> Result<[f32; 3]> {
    r.vec3()
}

fn indices(r: &mut Cursor<'_>) -> Result<Vec<u16>> {
    let faces = r.u32()? as usize;
    (0..faces * 3).map(|_| r.u16()).collect()
}

/// One node and its children, depth first, as `ParseDungeon` reads them. The file was read by the client's reader
/// first, so every count here is one it allowed.
fn node(r: &mut Cursor<'_>) -> Result<Node> {
    let mut points = [[0.0; 3]; 5];
    for p in &mut points {
        *p = vector(r)?;
    }
    let mut objects = Vec::new();
    for _ in 0..r.u32()? {
        let texture = r.u32()?;
        let mut meshes = Vec::new();
        for _ in 0..r.u32()? {
            let lightmap = r.i32()?;
            let n = r.u32()? as usize;
            let mut vertices = Vec::with_capacity(n);
            for _ in 0..n {
                let mut v = [0u32; 11];
                for w in &mut v {
                    *w = r.u32()?;
                }
                vertices.push(v);
            }
            meshes.push(Mesh {
                lightmap,
                vertices,
                indices: indices(r)?,
            });
        }
        objects.push(Object {
            texture,
            meshes,
            solid: None,
        });
    }
    let collision = if r.u32()? == 1 {
        let n = r.u32()? as usize;
        let positions = (0..n).map(|_| vector(r)).collect::<Result<_>>()?;
        Some(Collision {
            positions,
            indices: indices(r)?,
        })
    } else {
        None
    };
    let mut children = Vec::with_capacity(8);
    for _ in 0..8 {
        let flag = r.i32()?;
        let child = if flag != 0 { Some(node(r)?) } else { None };
        children.push((flag, child));
    }
    Ok(Node {
        points,
        objects,
        collision,
        children,
    })
}

fn put(out: &mut Vec<u8>, word: u32) {
    out.extend_from_slice(&word.to_le_bytes());
}

fn put_floats(out: &mut Vec<u8>, values: &[f32]) {
    values.iter().for_each(|v| put(out, v.to_bits()));
}

/// A count and what it counts come from one list, so one that does not fit its word is refused, never cut.
fn put_count(out: &mut Vec<u8>, n: usize) -> Result<()> {
    put(
        out,
        u32::try_from(n).map_err(|_| refuse("The dungeon is too large for its file"))?,
    );
    Ok(())
}

fn put_indices(out: &mut Vec<u8>, indices: &[u16]) -> Result<()> {
    if !indices.len().is_multiple_of(3) {
        return Err(refuse("Every triangle names three vertices"));
    }
    put_count(out, indices.len() / 3)?;
    indices
        .iter()
        .for_each(|i| out.extend_from_slice(&i.to_le_bytes()));
    Ok(())
}

fn put_node(out: &mut Vec<u8>, n: &Node) -> Result<()> {
    n.points.iter().for_each(|p| put_floats(out, p));
    put_count(out, n.objects.len())?;
    for o in &n.objects {
        put(out, o.texture);
        put_count(out, o.meshes.len())?;
        for m in &o.meshes {
            put(out, m.lightmap as u32);
            put_count(out, m.vertices.len())?;
            m.vertices
                .iter()
                .for_each(|v| v.iter().for_each(|&w| put(out, w)));
            put_indices(out, &m.indices)?;
        }
    }
    match &n.collision {
        Some(c) => {
            put(out, 1);
            put_count(out, c.positions.len())?;
            c.positions.iter().for_each(|p| put_floats(out, p));
            put_indices(out, &c.indices)?;
        }
        None => put(out, 0),
    }
    for (flag, child) in &n.children {
        match (flag, child) {
            (0, None) => put(out, 0),
            (&flag, Some(child)) if flag != 0 => {
                put(out, flag as u32);
                put_node(out, child)?;
            }
            _ => return Err(refuse("A child flag and its child disagree")),
        }
    }
    Ok(())
}

impl Doc {
    /// The file as the client's reader reads it (refused in its words), kept whole.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        dungeon::read(bytes)?;
        let mut r = Cursor::new(bytes, |at| format!("Truncated login asset at {at}"));
        let bounds = [vector(&mut r)?, vector(&mut r)?];
        let names = (0..r.u32()?)
            .map(|_| r.take(NAME).map(<[u8]>::to_vec))
            .collect::<Result<_>>()?;
        let lightmaps = r.i32()?;
        let flag = r.i32()?;
        let root = (flag, if flag != 0 { Some(node(&mut r)?) } else { None });
        if r.left() != 0 {
            return Err(refuse("Unknown trailing login geometry bytes"));
        }
        Ok(Self {
            bounds,
            names,
            lightmaps,
            root,
        })
    }

    /// The file, read again by the client's reader before it is given.
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.bounds.iter().for_each(|p| put_floats(&mut out, p));
        put_count(&mut out, self.names.len())?;
        for name in &self.names {
            if name.len() != NAME {
                return Err(refuse("A texture name is 256 bytes"));
            }
            out.extend_from_slice(name);
        }
        put(&mut out, self.lightmaps as u32);
        match &self.root {
            (0, None) => put(&mut out, 0),
            (flag, Some(root)) if *flag != 0 => {
                put(&mut out, *flag as u32);
                put_node(&mut out, root)?;
            }
            _ => return Err(refuse("The root flag and the root disagree")),
        }
        dungeon::read(&out)?;
        Ok(out)
    }
}

#[path = "dungeon_collision.rs"]
mod collision;
#[path = "dungeon_floor.rs"]
mod floor;
pub use floor::{Counts, FloorSource, Floors, Kind, Level, Minimap};
#[path = "dungeon_pieces.rs"]
mod pieces;
pub use pieces::*;

#[cfg(test)]
#[path = "dungeon_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "dungeon_write_tests.rs"]
mod tests;
