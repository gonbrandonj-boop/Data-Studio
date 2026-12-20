//! A vertex-frame model (`.VANI`) written: a copy of a read file with its frame time, a mesh's texture name or a
//! frame's vertices changed.
//!
//! The layout is the reader's ([`vani::read`], `vani.rs:24`): a 52-byte header, then each mesh (a counted texture
//! name, its faces, and one 36-byte vertex for each vertex of each frame, frame after frame), then a second box and
//! an optional collision mesh. A copy differs from what it was made from in the bytes of what was changed alone, and
//! every count but a changed name's is the file's.
//!
//! What is not written, each byte kept as it was read: the sphere and the box of the header (`vani.rs:30`: the reader
//! passes over them, so a copy could not be read again for them; a frame's new positions do not change them), the mesh
//! count and the frame count, a mesh's faces and vertex count, the second box and the collision mesh (`vani.rs:113`:
//! nothing reads them), and any byte after those. No mesh, frame, vertex or face is added or taken away.
//!
//! The file a copy is made from is never written, and a copy is read again by the client's reader before it is
//! given: once for each frame a change names.

use std::collections::BTreeSet;
use std::ops::Range;

use super::water_write::kept;
use super::{Cursor, vani};
use crate::error::{FormatError, Result};

/// The longest texture name written, in bytes, unless the mesh holds a longer one already: the longest any mesh of
/// the four clients read holds (`vani_write_real_tests.rs`). The reader takes any length the file has room for
/// (`vani.rs:55`); how long a name the game holds is not known.
pub const TEXTURE_MOST: usize = 31;

/// Where the frame time lies: after the sphere (16 bytes), the box (24), the mesh count and the frame count
/// (`vani.rs:30` to `vani.rs:33`).
const MILLISECONDS_AT: usize = 48;
/// The header's bytes: those and the frame time (`vani.rs:33`).
const HEADER_BYTES: usize = 52;
/// The bytes of one vertex of one frame (`vani.rs:100`, `vani.rs:102`).
const VERTEX_BYTES: usize = 36;

/// One of the four things a vertex holds, in file order (`vani.rs:100`: position, normal and colour; `vani.rs:102`:
/// the texture coordinate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Position,
    Normal,
    Color,
    Uv,
}

impl Part {
    /// Where the part lies in its vertex: the position's three floats first, the normal's three at 12, the colour at
    /// 24 and the coordinate's two floats at 28.
    fn bytes(self) -> Range<usize> {
        match self {
            Self::Position => 0..12,
            Self::Normal => 12..24,
            Self::Color => 24..28,
            Self::Uv => 28..36,
        }
    }

    /// The part the byte `at` of a vertex belongs to.
    fn of(at: usize) -> Self {
        match at {
            0..12 => Self::Position,
            12..24 => Self::Normal,
            24..28 => Self::Color,
            _ => Self::Uv,
        }
    }
}

/// One thing of a read file, and what it is set to. A mesh and a frame are numbered from 0, in file order; a frame's
/// values are one for each vertex of the mesh, in the order [`vani::read`] gives them for that frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change<'a> {
    /// The milliseconds a frame lasts (`vani.rs:33`). The reader checks them for nothing, so every value is written;
    /// what the game does with 0 or less is not known.
    FrameMilliseconds(i32),
    /// A mesh's texture name (`vani.rs:52`): see [`with`] for the names written.
    Texture { mesh: usize, name: &'a [u8] },
    /// Three floats a vertex.
    Positions {
        mesh: usize,
        frame: usize,
        values: &'a [f32],
    },
    /// Three floats a vertex.
    Normals {
        mesh: usize,
        frame: usize,
        values: &'a [f32],
    },
    /// One colour a vertex, as the reader gives it.
    Colors {
        mesh: usize,
        frame: usize,
        values: &'a [u32],
    },
    /// Two floats a vertex.
    Uvs {
        mesh: usize,
        frame: usize,
        values: &'a [f32],
    },
}

/// What a byte of a read file belongs to, when it is one a change may write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Milliseconds,
    Vertices {
        mesh: usize,
        frame: usize,
        part: Part,
    },
}

/// One mesh of a read file: what [`shape`] tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshShape {
    /// The texture name the file holds: the bytes after its count, to the first NUL.
    pub texture: Vec<u8>,
    /// Whether [`with`] writes another name for it: the name's place is the name and one NUL.
    pub texture_can_change: bool,
    pub vertices: usize,
    pub faces: usize,
}

/// What a read file holds, as far as a change is checked against it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shape {
    pub frames: usize,
    pub frame_milliseconds: i32,
    pub meshes: Vec<MeshShape>,
    /// How many bytes of the file the client reads; a copy keeps any that follow.
    pub read_length: usize,
}

/// Where one mesh's parts lie in a read file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// Where the name's count lies; the name's bytes follow it (`vani.rs:52`, `vani.rs:56`).
    name_at: usize,
    /// How many bytes the count gives the name: none when it is not positive (`vani.rs:54`).
    name_bytes: usize,
    faces: usize,
    vertices: usize,
    /// Where the first frame's first vertex lies (`vani.rs:98`).
    vertices_at: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Map {
    frames: usize,
    milliseconds: i32,
    meshes: Vec<Place>,
    /// Where what the client reads ends: after the second box and the collision mesh (`vani.rs:114` to
    /// `vani.rs:119`).
    read: usize,
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

fn unread() -> FormatError {
    refuse("The vertex-frame model's counts are not the ones its reader read")
}

fn held(value: i32) -> Result<usize> {
    usize::try_from(value).map_err(|_| unread())
}

/// `count` things of `width` bytes passed over.
fn pass(r: &mut Cursor<'_>, count: usize, width: usize) -> Result<()> {
    r.take(count.checked_mul(width).ok_or_else(unread)?)?;
    Ok(())
}

/// Where everything lies in `bytes`. The reader is the authority: what [`vani::read`] refuses has no map, and the
/// walk after it takes each count as the reader has just checked it.
fn map(bytes: &[u8]) -> Result<Map> {
    vani::read(bytes, 0)?;
    let mut r = Cursor::new(bytes, |at| format!("Truncated animated model at {at}"));
    // vani.rs:30: the sphere and the box. vani.rs:31 to vani.rs:33: the three numbers after them.
    r.take(MILLISECONDS_AT - 8)?;
    let (mesh_count, frame_count, milliseconds) = (r.i32()?, r.i32()?, r.i32()?);
    // vani.rs:41: a frame count below 0 is none.
    let frames = held(frame_count.max(0))?;
    let mut meshes = Vec::new();
    for _ in 0..held(mesh_count)? {
        let name_at = r.at;
        // vani.rs:52 to vani.rs:56: the name's count, and that many bytes when it is over 0.
        let name_bytes = held(r.i32()?.max(0))?;
        pass(&mut r, name_bytes, 1)?;
        // vani.rs:60 to vani.rs:67: the face count, then three 16-bit numbers a face.
        let faces = held(r.i32()?)?;
        pass(&mut r, faces, 6)?;
        // vani.rs:70, vani.rs:98: the vertex count, then every frame's vertices.
        let vertices = held(r.i32()?)?;
        let vertices_at = r.at;
        pass(
            &mut r,
            vertices.checked_mul(frames).ok_or_else(unread)?,
            VERTEX_BYTES,
        )?;
        meshes.push(Place {
            name_at,
            name_bytes,
            faces,
            vertices,
            vertices_at,
        });
    }
    // vani.rs:114: the second box. vani.rs:115 to vani.rs:119: a flag, then a collision mesh when it is not 0.
    r.take(24)?;
    if r.i32()? != 0 {
        let points = held(r.i32()?)?;
        pass(&mut r, points, 12)?;
        let faces = held(r.i32()?)?;
        pass(&mut r, faces, 6)?;
    }
    Ok(Map {
        frames,
        milliseconds,
        meshes,
        read: r.at,
    })
}

impl Place {
    /// The bytes the name's count gives it.
    fn room(&self) -> Range<usize> {
        self.name_at + 4..self.name_at + 4 + self.name_bytes
    }

    /// Where the frame `frame`'s part `part` of the vertex `vertex` lies (`vani.rs:98`, `vani.rs:99`: frames, then
    /// vertices).
    fn part(&self, frame: usize, vertex: usize, part: Part) -> Range<usize> {
        let at = self.vertices_at + (frame * self.vertices + vertex) * VERTEX_BYTES;
        at + part.bytes().start..at + part.bytes().end
    }
}

/// The name a place holds: its bytes to the first NUL (`vani.rs:57`).
fn stored(room: &[u8]) -> &[u8] {
    &room[..room.iter().position(|&b| b == 0).unwrap_or(room.len())]
}

/// Whether a name's place is the name and one NUL: the form of every mesh of the four clients read
/// (`vani_write_real_tests.rs`), and the only one another name is written in.
fn one_nul(room: &[u8]) -> bool {
    let first = room.iter().position(|&b| b == 0);
    first.is_some() && first == room.len().checked_sub(1)
}

/// What the file `bytes` holds, read as the client reads it: refused when [`vani::read`] refuses it.
pub fn shape(bytes: &[u8]) -> Result<Shape> {
    let map = map(bytes)?;
    let meshes = (map.meshes.iter())
        .map(|m| MeshShape {
            texture: stored(&bytes[m.room()]).to_vec(),
            texture_can_change: one_nul(&bytes[m.room()]),
            vertices: m.vertices,
            faces: m.faces,
        })
        .collect();
    Ok(Shape {
        frames: map.frames,
        frame_milliseconds: map.milliseconds,
        meshes,
        read_length: map.read,
    })
}

/// The file byte `at` belongs to, when a change that keeps the file's length may write it: the frame time or a part
/// of one frame's vertices of one mesh. `None` for every other byte, which no such change owns.
fn owner(map: &Map, at: usize) -> Option<Owner> {
    if (MILLISECONDS_AT..HEADER_BYTES).contains(&at) {
        return Some(Owner::Milliseconds);
    }
    let mesh = (map.meshes.partition_point(|m| m.vertices_at <= at)).checked_sub(1)?;
    let place = &map.meshes[mesh];
    let within = at - place.vertices_at;
    let frame_bytes = place.vertices * VERTEX_BYTES;
    if frame_bytes == 0 || within >= frame_bytes * map.frames {
        return None;
    }
    Some(Owner::Vertices {
        mesh,
        frame: within / frame_bytes,
        part: Part::of(within % VERTEX_BYTES),
    })
}

/// One frame's values of one part of one mesh, as the file holds them.
struct Values {
    mesh: usize,
    frame: usize,
    part: Part,
    /// Each value's four bytes: three a vertex for a position or a normal, two for a texture coordinate, one for a
    /// colour.
    words: Vec<[u8; 4]>,
    /// Whether the values are floats, which are finite or the file's own (see [`with`]).
    floats: bool,
}

impl Change<'_> {
    /// The change's values, when it is one of a frame's vertices.
    fn values(self) -> Option<Values> {
        let floats = |mesh, frame, part, values: &[f32]| Values {
            mesh,
            frame,
            part,
            words: values.iter().map(|v| v.to_le_bytes()).collect(),
            floats: true,
        };
        Some(match self {
            Self::FrameMilliseconds(_) | Self::Texture { .. } => return None,
            Self::Positions {
                mesh,
                frame,
                values,
            } => floats(mesh, frame, Part::Position, values),
            Self::Normals {
                mesh,
                frame,
                values,
            } => floats(mesh, frame, Part::Normal, values),
            Self::Uvs {
                mesh,
                frame,
                values,
            } => floats(mesh, frame, Part::Uv, values),
            Self::Colors {
                mesh,
                frame,
                values,
            } => Values {
                mesh,
                frame,
                part: Part::Color,
                words: values.iter().map(|v| v.to_le_bytes()).collect(),
                floats: false,
            },
        })
    }
}

/// The mesh `mesh` of the map, or the refusal that names how many it has.
fn mesh_of(map: &Map, mesh: usize) -> Result<&Place> {
    map.meshes.get(mesh).ok_or_else(|| {
        refuse(format!(
            "The vertex-frame model has {} meshes: it has no mesh {}",
            map.meshes.len(),
            mesh + 1
        ))
    })
}

/// A copy of the vertex-frame model `bytes` with each of `changes` made.
///
/// - [`Change::FrameMilliseconds`]: bytes 48 to 52.
/// - [`Change::Positions`], [`Change::Normals`], [`Change::Colors`] and [`Change::Uvs`]: that part of each vertex of
///   one frame of one mesh, one value for each the mesh holds. A float that is no number or is an infinity is written
///   only where the file holds those very bits already, so a frame read is written back as it was. (The reader gives 0
///   for a texture coordinate that is no number, `vani.rs:102`: written back, it is 0.)
/// - [`Change::Texture`]: the name and one NUL, with the count before them (`vani.rs:52`) set to their length. The
///   file is then longer or shorter by the difference. A mesh given the name it holds is not written. Another name is
///   written only where the mesh holds its name and one NUL, as every mesh of the four clients read does; it has no
///   NUL in it and is at most [`TEXTURE_MOST`] bytes, or as long as the name it replaces. An empty name is written
///   as the NUL alone: the mesh is then drawn untextured.
///
/// Refused, with nothing made, when `bytes` are refused by [`vani::read`], a change names a mesh or a frame the file
/// does not have, holds more or fewer values than the mesh has vertices, or names what another change of the list
/// names. The copy is read again by [`vani::read`]: it must give each changed thing as its new value, hold the counts
/// `bytes` hold, and differ from `bytes` in the changed things' bytes alone.
pub fn with(bytes: &[u8], changes: &[Change<'_>]) -> Result<Vec<u8>> {
    let before = map(bytes)?;
    let mut out = bytes.to_vec();
    let mut owned = BTreeSet::new();
    let mut names: Vec<(usize, &[u8])> = Vec::new();
    for change in changes {
        let twice = || {
            refuse(format!(
                "{} is changed twice: nothing was made",
                told(change)
            ))
        };
        match *change {
            Change::FrameMilliseconds(value) => {
                if !owned.insert(Owner::Milliseconds) {
                    return Err(twice());
                }
                out[MILLISECONDS_AT..HEADER_BYTES].copy_from_slice(&value.to_le_bytes());
            }
            Change::Texture { mesh, name } => {
                mesh_of(&before, mesh)?;
                if names.iter().any(|&(m, _)| m == mesh) {
                    return Err(twice());
                }
                names.push((mesh, name));
            }
            _ => {
                let Some(values) = change.values() else {
                    continue;
                };
                let place = mesh_of(&before, values.mesh)?;
                if values.frame >= before.frames {
                    return Err(refuse(format!(
                        "The vertex-frame model has {} frames: it has no frame {}",
                        before.frames,
                        values.frame + 1
                    )));
                }
                let width = values.part.bytes().len() / 4;
                if values.words.len() != place.vertices * width {
                    return Err(refuse(format!(
                        "{} holds {} values: mesh {} has {} vertices of {width} each",
                        told(change),
                        values.words.len(),
                        values.mesh + 1,
                        place.vertices
                    )));
                }
                let key = Owner::Vertices {
                    mesh: values.mesh,
                    frame: values.frame,
                    part: values.part,
                };
                if !owned.insert(key) {
                    return Err(twice());
                }
                for (vertex, words) in values.words.chunks_exact(width).enumerate() {
                    let at = place.part(values.frame, vertex, values.part).start;
                    for (i, word) in words.iter().enumerate() {
                        let field = at + i * 4..at + i * 4 + 4;
                        let number = !values.floats || f32::from_le_bytes(*word).is_finite();
                        if !number && bytes[field.clone()] != word[..] {
                            return Err(refuse(format!(
                                "{} holds a value for vertex {} that is not a finite number: nothing was made",
                                told(change),
                                vertex + 1
                            )));
                        }
                        out[field].copy_from_slice(word);
                    }
                }
            }
        }
    }
    // Every byte that differs so far belongs to a thing a change named.
    let strays = (0..bytes.len())
        .filter(|&at| out[at] != bytes[at])
        .any(|at| owner(&before, at).is_none_or(|o| !owned.contains(&o)));
    if strays || out.len() != bytes.len() {
        return Err(refuse(
            "The vertex-frame model's copy differs outside its changes: nothing was made",
        ));
    }
    let out = renamed(bytes, &before, out, &mut names)?;
    checked(bytes, &before, out, changes)
}

/// `out` with each mesh of `names` given its name: from the last mesh to the first, so that each place is still where
/// `before` has it. `out` is `bytes` in every name's place so far.
fn renamed(
    bytes: &[u8],
    before: &Map,
    out: Vec<u8>,
    names: &mut [(usize, &[u8])],
) -> Result<Vec<u8>> {
    if names.is_empty() {
        return Ok(out);
    }
    names.sort_by_key(|&(mesh, _)| mesh);
    let mut made = out.clone();
    let mut changed = Vec::new();
    for &(mesh, name) in names.iter().rev() {
        let place = &before.meshes[mesh];
        let room = &bytes[place.room()];
        let held = stored(room);
        if held == name {
            continue;
        }
        if !one_nul(room) {
            return Err(refuse(format!(
                "Mesh {}'s texture name is not held as a name and one NUL, as the clients' own are: how the game \
                 reads another form is not known, and no other name is written in it",
                mesh + 1
            )));
        }
        if name.contains(&0) || name.len() > TEXTURE_MOST.max(held.len()) {
            return Err(refuse(format!(
                "A texture name holds no NUL and at most {} bytes here",
                TEXTURE_MOST.max(held.len())
            )));
        }
        let count = i32::try_from(name.len() + 1).map_err(|_| unread())?;
        let mut field = count.to_le_bytes().to_vec();
        field.extend_from_slice(name);
        field.push(0);
        let whole = place.name_at..place.room().end;
        changed.push((whole.clone(), field.len()));
        made.splice(whole, field);
    }
    changed.reverse();
    if !kept(&out, &made, &changed) {
        return Err(refuse(
            "The vertex-frame model's copy differs outside its texture names: nothing was made",
        ));
    }
    Ok(made)
}

/// What a refusal calls a change.
fn told(change: &Change<'_>) -> String {
    match *change {
        Change::FrameMilliseconds(_) => "The frame time".to_owned(),
        Change::Texture { mesh, .. } => format!("Mesh {}'s texture name", mesh + 1),
        Change::Positions { mesh, frame, .. } => {
            format!("Mesh {}'s positions of frame {}", mesh + 1, frame + 1)
        }
        Change::Normals { mesh, frame, .. } => {
            format!("Mesh {}'s normals of frame {}", mesh + 1, frame + 1)
        }
        Change::Colors { mesh, frame, .. } => {
            format!("Mesh {}'s colours of frame {}", mesh + 1, frame + 1)
        }
        Change::Uvs { mesh, frame, .. } => {
            format!(
                "Mesh {}'s texture coordinates of frame {}",
                mesh + 1,
                frame + 1
            )
        }
    }
}

fn bits(values: &[f32]) -> impl Iterator<Item = u32> + '_ {
    values.iter().map(|v| v.to_bits())
}

/// `out`, when the client's reader gives each of `changes` as its new value and the copy holds the counts `bytes`
/// hold: the reader reads it once for each frame a change names (the first frame when none does).
fn checked(bytes: &[u8], before: &Map, out: Vec<u8>, changes: &[Change<'_>]) -> Result<Vec<u8>> {
    let wrong = || {
        refuse(
            "The vertex-frame model's copy does not read as the model with its changes alone: nothing was made",
        )
    };
    let after = map(&out).map_err(|e| {
        refuse(format!(
            "The vertex-frame model's copy would not be read by the client ({e}): nothing was made"
        ))
    })?;
    let counts = |m: &Map| -> Vec<(usize, usize)> {
        m.meshes.iter().map(|p| (p.faces, p.vertices)).collect()
    };
    let same = after.frames == before.frames
        && counts(&after) == counts(before)
        && out.len() - after.read == bytes.len() - before.read;
    if !same {
        return Err(wrong());
    }
    let mut frames: BTreeSet<usize> = (changes.iter())
        .filter_map(|c| c.values().map(|v| v.frame))
        .collect();
    if frames.is_empty() {
        frames.insert(0);
    }
    for frame in frames {
        let frame_number = u32::try_from(frame).map_err(|_| wrong())?;
        let (model, _) = vani::read(&out, frame_number)?;
        for change in changes {
            let held = match *change {
                Change::FrameMilliseconds(value) => {
                    model.morph.is_some_and(|m| m.frame_milliseconds == value)
                }
                Change::Texture { mesh, name } => {
                    // The reader gives a mesh without a name no texture (`smod.rs:208`).
                    let read = (model.meshes[mesh].texture)
                        .map_or(&[][..], |t| &model.textures[t].name_bytes[..]);
                    read == name
                }
                Change::Positions {
                    mesh,
                    frame: f,
                    values,
                } => f != frame || bits(&model.meshes[mesh].positions).eq(bits(values)),
                Change::Normals {
                    mesh,
                    frame: f,
                    values,
                } => f != frame || bits(&model.meshes[mesh].normals).eq(bits(values)),
                Change::Colors {
                    mesh,
                    frame: f,
                    values,
                } => f != frame || model.meshes[mesh].colors == values,
                // The reader gives 0 for a coordinate that is no number (`vani.rs:102`).
                Change::Uvs {
                    mesh,
                    frame: f,
                    values,
                } => {
                    let zeroed = values.iter().map(|v| if v.is_nan() { 0.0 } else { *v });
                    f != frame || bits(&model.meshes[mesh].uvs).eq(zeroed.map(f32::to_bits))
                }
            };
            if !held {
                return Err(wrong());
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "vani_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "vani_write_tests.rs"]
mod tests;
