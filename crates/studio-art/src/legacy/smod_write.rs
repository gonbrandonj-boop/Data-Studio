//! A static model (`.SMOD`) written: a copy of a read file with its sphere or a box, a mesh's texture name or a
//! mesh's vertices changed.
//!
//! The layout is the reader's (`parse_meshes`, `smod.rs:245`): a sphere and a box (40 bytes), a count of meshes, each
//! mesh (a counted texture name, a count of 36-byte vertices, a count of faces of three 16-bit numbers), a second
//! box, then the collision, which Episodes 4 to 6 and Episode 8 read by two rules (`counted`, `smod.rs:272`;
//! `flagged`, `smod.rs:292`). A copy differs from what it was made from in the bytes of what was changed alone, and
//! every count but a changed name's is the file's.
//!
//! What is not written, each byte kept as it was read: the mesh count, a mesh's vertex count, its face count and its
//! faces, and everything after the second box (the collision, whichever rule reads it, and any byte after what that
//! rule reads). No mesh, vertex or face is added or taken away, and a collision mesh is never changed: a mesh whose
//! vertices are moved keeps the collision it had.
//!
//! Which collision rule the game reads a file by is its client's episode, which no byte of the file tells
//! (`smod.rs:358`), so nothing here asks for it: a file the reader reads for either episode is copied, and the copy
//! must read for each episode as the file did.
//!
//! The file a copy is made from is never written, and a copy is read again by the client's reader before it is given.

use std::collections::BTreeSet;
use std::ops::Range;

use super::smod;
use super::water_write::kept;
use crate::error::{FormatError, Result};
use crate::model::PreviewModel;
use crate::model::texture_ref::scene_texture;

/// The longest texture name written, in bytes, unless the mesh holds a longer one already: the longest any mesh of
/// the four clients read holds (`smod_write_real_tests.rs`). The reader takes a name's place of up to 4,096 bytes
/// (`smod.rs:252`); how long a name the game holds is not known.
pub const TEXTURE_MOST: usize = 46;

/// Where the sphere lies: the centre's three floats and the radius (`smod.rs:246`, `smod.rs:247`).
const SPHERE: Range<usize> = 0..16;
/// Where the box lies: its least corner and its greatest (`smod.rs:248`, `smod.rs:249`).
const BOX: Range<usize> = 16..40;
/// The bytes of one vertex (`vertex`, `smod.rs:109`).
const VERTEX_BYTES: usize = 36;
/// The greatest magnitude the reader takes for a float it checks (`float`, `smod.rs:52`).
const FLOAT_MOST: f32 = 1_000_000.0;

/// One of the four things a vertex holds, in file order (`smod.rs:111` to `smod.rs:114`).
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

/// One thing of a read file, and what it is set to. A mesh is numbered from 0, in file order, whether the game draws
/// it or not; a mesh's values are one for each vertex the file holds for it, in file order, as [`vertices`] gives
/// them. (The preview of [`super::read`] holds only the vertices a face names, in the order the faces first name
/// them, `smod.rs:153`: [`Vertices::indices`] tells which.)
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change<'a> {
    /// The sphere of the header (`smod.rs:246`, `smod.rs:247`). The reader checks the four floats and keeps none; what
    /// the game does with them is not known here.
    Sphere { center: [f32; 3], radius: f32 },
    /// The box of the header (`smod.rs:248`, `smod.rs:249`), as the sphere.
    Box { min: [f32; 3], max: [f32; 3] },
    /// The box after the meshes, which the reader names the collision's (`smod.rs:265`, `smod.rs:266`), as the sphere.
    SecondBox { min: [f32; 3], max: [f32; 3] },
    /// A mesh's texture name (`smod.rs:252`, `smod.rs:253`): see [`with`] for the names written.
    Texture { mesh: usize, name: &'a [u8] },
    /// Three floats a vertex.
    Positions { mesh: usize, values: &'a [f32] },
    /// Three floats a vertex.
    Normals { mesh: usize, values: &'a [f32] },
    /// One colour a vertex.
    Colors { mesh: usize, values: &'a [u32] },
    /// Two floats a vertex.
    Uvs { mesh: usize, values: &'a [f32] },
}

/// What a byte of a read file belongs to, when it is one a change that keeps the file's length may write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Sphere,
    Box,
    SecondBox,
    Vertices { mesh: usize, part: Part },
}

/// One mesh of a read file: what [`shape`] tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshShape {
    /// The texture name the file holds: the bytes after its count, to the first NUL.
    pub texture: Vec<u8>,
    /// Whether [`with`] writes another name for it: the name's place is the name and one NUL.
    pub texture_can_change: bool,
    pub vertices: usize,
    /// A mesh without a face is not drawn (`smod.rs:161`), and the preview does not hold it.
    pub faces: usize,
}

/// One of the two rules a collision is read by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollisionRule {
    /// Episodes 4 to 6 (`counted`, `smod.rs:272`): a count of meshes, and no byte after them.
    Counted,
    /// Episode 8 (`flagged`, `smod.rs:292`): a flag, then at most one mesh. Nothing after it is read.
    Flagged,
}

/// The collision of a read file as the reader reads it for one episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionShape {
    /// The rule that read it: the episode's own, or the other when the episode's own refuses the bytes
    /// (`smod.rs:363`).
    pub rule: CollisionRule,
    pub meshes: usize,
    /// How many bytes of the file the rule reads; a copy keeps any that follow.
    pub read_length: usize,
}

/// What a read file holds, as far as a change is checked against it.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub center: [f32; 3],
    pub radius: f32,
    pub box_min: [f32; 3],
    pub box_max: [f32; 3],
    pub meshes: Vec<MeshShape>,
    pub second_box_min: [f32; 3],
    pub second_box_max: [f32; 3],
    /// The collision as the reader reads the file for Episodes 4 to 6 ([`smod::read`] with `episode8` false): `None`
    /// when it refuses the file for them.
    pub by_episodes_4_to_6: Option<CollisionShape>,
    /// The collision as the reader reads the file for Episode 8: `None` when it refuses the file for it. One of the
    /// two is held.
    pub by_episode_8: Option<CollisionShape>,
}

impl Shape {
    /// The collision as the reader reads the file for that episode.
    pub fn collision(&self, episode8: bool) -> Option<CollisionShape> {
        if episode8 {
            self.by_episode_8
        } else {
            self.by_episodes_4_to_6
        }
    }

    /// How many bytes of the file the reader reads for that episode; a copy keeps any that follow.
    pub fn read_length(&self, episode8: bool) -> Option<usize> {
        self.collision(episode8).map(|c| c.read_length)
    }
}

/// One mesh's vertices and faces as the file holds them, every bit kept: a float that is no number is given as it
/// is (the preview gives 0 for such a texture coordinate, `smod.rs:164`).
#[derive(Debug, Clone, PartialEq)]
pub struct Vertices {
    /// Three floats a vertex.
    pub positions: Vec<f32>,
    /// Three floats a vertex.
    pub normals: Vec<f32>,
    pub colors: Vec<u32>,
    /// Two floats a vertex.
    pub uvs: Vec<f32>,
    /// Three numbers a face, each a vertex of this mesh. The preview's vertex `k` is the `k`th vertex these first
    /// name.
    pub indices: Vec<u16>,
}

/// Where one mesh's parts lie in a read file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    /// Where the name's count lies; the name's bytes follow it (`smod.rs:252`, `smod.rs:253`).
    name_at: usize,
    /// How many bytes the count gives the name.
    name_bytes: usize,
    vertices: usize,
    /// Where the first vertex lies (`smod.rs:255`).
    vertices_at: usize,
    faces: usize,
    /// Where the face count lies; the faces follow it (`indices`, `smod.rs:93`).
    faces_at: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Map {
    meshes: Vec<Place>,
    /// Where the second box lies (`smod.rs:265`); the collision follows its 24 bytes.
    second_box_at: usize,
    /// The collision as each rule walks it: `None` when the rule refuses the bytes.
    counted: Option<CollisionShape>,
    flagged: Option<CollisionShape>,
}

/// A file as the reader reads it: where everything lies, and the reader's own reading for Episodes 4 to 6 and for
/// Episode 8 (`None` where it refuses the file for that episode).
struct Seen {
    map: Map,
    models: [Option<(PreviewModel, String)>; 2],
}

impl Seen {
    /// The collision as the reader reads it for Episodes 4 to 6 and for Episode 8: by the episode's rule, or by the
    /// other when that one refuses the bytes (`smod.rs:363`); `None` when the reader refuses the file for the episode.
    fn collisions(&self) -> [Option<CollisionShape>; 2] {
        let (counted, flagged) = (self.map.counted, self.map.flagged);
        let read = [counted.or(flagged), flagged.or(counted)];
        std::array::from_fn(|episode| self.models[episode].as_ref().and(read[episode]))
    }
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

fn unread() -> FormatError {
    refuse("The static model's counts are not the ones its reader read")
}

/// The collision by the rule of Episodes 4 to 6, walked as `counted` reads it (`smod.rs:272`): a count of meshes,
/// each counted positions and counted faces, and no byte after them.
fn counted(rest: &[u8], at: usize) -> Option<CollisionShape> {
    let mut r = smod::reader(rest).ok()?;
    let meshes = smod::count(&mut r, 10000, 8).ok()?;
    for _ in 0..meshes {
        let points = smod::count(&mut r, 65536, 12).ok()?;
        for i in 0..points {
            smod::position(&mut r, true, i, points).ok()?;
        }
        smod::indices(&mut r).ok()?;
    }
    (r.left() == 0).then_some(CollisionShape {
        rule: CollisionRule::Counted,
        meshes,
        read_length: at + rest.len(),
    })
}

/// The collision by Episode 8's rule, walked as `flagged` reads it (`smod.rs:292`): a flag, and when it is not 0 one
/// mesh of counted positions and counted faces. Nothing after it is read.
fn flagged(rest: &[u8], at: usize) -> Option<CollisionShape> {
    let mut r = smod::reader(rest).ok()?;
    let mut meshes = 0;
    if r.u32().ok()? != 0 {
        // smod.rs:303 to smod.rs:316: at most 65,536 positions the file has room for, each a float the reader takes.
        let points = r.u32().ok()? as usize;
        if points > 65536 || points * 12 > r.left() {
            return None;
        }
        for _ in 0..points {
            smod::vector(&mut r).ok()?;
        }
        // smod.rs:317 to smod.rs:321.
        let faces = r.u32().ok()? as usize;
        if faces > 500_000 || faces * 6 > r.left() {
            return None;
        }
        r.take(faces * 6).ok()?;
        meshes = 1;
    }
    Some(CollisionShape {
        rule: CollisionRule::Flagged,
        meshes,
        read_length: at + r.at,
    })
}

/// Where everything lies in `bytes`, walked with the reader's own checks, in the reader's order (`smod.rs:245`).
fn walk(bytes: &[u8]) -> Result<Map> {
    let mut r = smod::reader(bytes)?;
    // smod.rs:246 to smod.rs:249: the sphere and the box.
    for _ in 0..BOX.end / 4 {
        smod::float(&mut r)?;
    }
    let mut meshes = Vec::new();
    for _ in 0..smod::count(&mut r, 10000, 12)? {
        let name_at = r.at;
        let name_bytes = smod::count(&mut r, 4096, 1)?;
        smod::text(&mut r, name_bytes)?;
        let vertices = smod::count(&mut r, 65536, VERTEX_BYTES)?;
        let vertices_at = r.at;
        for i in 0..vertices {
            smod::vertex(&mut r, i, vertices, false)?;
        }
        let faces_at = r.at;
        let faces = smod::indices(&mut r)?.len() / 3;
        meshes.push(Place {
            name_at,
            name_bytes,
            vertices,
            vertices_at,
            faces,
            faces_at,
        });
    }
    let second_box_at = r.at;
    for _ in 0..6 {
        smod::float(&mut r)?;
    }
    let rest = &bytes[r.at..];
    Ok(Map {
        meshes,
        second_box_at,
        counted: counted(rest, r.at),
        flagged: flagged(rest, r.at),
    })
}

/// `bytes` as the reader reads them. The reader is the authority: a file [`smod::read`] refuses for both episodes is
/// refused in the reader's words, and the walk is given only when it found the meshes and the collision meshes the
/// reader did.
fn seen(bytes: &[u8]) -> Result<Seen> {
    let by_counted = smod::read(bytes, false);
    let by_flagged = smod::read(bytes, true);
    if by_flagged.is_err()
        && let Err(e) = by_counted
    {
        return Err(e);
    }
    let models = [by_counted.ok(), by_flagged.ok()];
    let map = walk(bytes)?;
    // The reader's collision, by each rule first (`smod::solids` reads by the other when the first refuses).
    for (first, other, episode8) in [
        (map.counted, map.flagged, false),
        (map.flagged, map.counted, true),
    ] {
        let walked = first.or(other).ok_or_else(unread)?;
        if smod::solids(bytes, episode8)?.len() != walked.meshes {
            return Err(unread());
        }
    }
    // The reader's meshes: each mesh with a face, in file order, with that many faces.
    let faces =
        |m: &PreviewModel| -> Vec<usize> { m.meshes.iter().map(|d| d.indices.len()).collect() };
    let walked: Vec<usize> = (map.meshes.iter())
        .filter(|m| m.faces > 0)
        .map(|m| m.faces * 3)
        .collect();
    if models.iter().flatten().any(|(m, _)| faces(m) != walked) {
        return Err(unread());
    }
    Ok(Seen { map, models })
}

impl Place {
    /// The bytes the name's count gives it.
    fn room(&self) -> Range<usize> {
        self.name_at + 4..self.name_at + 4 + self.name_bytes
    }

    /// Where the part `part` of the vertex `vertex` lies.
    fn part(&self, vertex: usize, part: Part) -> Range<usize> {
        let at = self.vertices_at + vertex * VERTEX_BYTES;
        at + part.bytes().start..at + part.bytes().end
    }

    /// The faces: three 16-bit numbers each, after their count.
    fn indices(&self, bytes: &[u8]) -> Vec<u16> {
        let faces = &bytes[self.faces_at + 4..self.faces_at + 4 + self.faces * 6];
        (faces.as_chunks::<2>().0.iter())
            .map(|b| u16::from_le_bytes(*b))
            .collect()
    }

    /// The four-byte words of the part `part` of every vertex, in file order.
    fn words(&self, bytes: &[u8], part: Part) -> Vec<[u8; 4]> {
        (0..self.vertices)
            .flat_map(|v| bytes[self.part(v, part)].as_chunks::<4>().0.to_vec())
            .collect()
    }

    /// The vertices a face names, in the order the faces first name them: the vertices the reader keeps, in its
    /// order (`smod.rs:179`).
    fn drawn(&self, bytes: &[u8]) -> Vec<usize> {
        let mut named = vec![false; self.vertices];
        let mut out = Vec::new();
        for i in self.indices(bytes) {
            let i = usize::from(i);
            if !std::mem::replace(&mut named[i], true) {
                out.push(i);
            }
        }
        out
    }
}

/// The name a place holds: its bytes to the first NUL (`text`, `smod.rs:72`).
fn stored(room: &[u8]) -> &[u8] {
    &room[..room.iter().position(|&b| b == 0).unwrap_or(room.len())]
}

/// Whether a name's place is the name and one NUL: the only form another name is written in (see [`with`]).
fn one_nul(room: &[u8]) -> bool {
    let first = room.iter().position(|&b| b == 0);
    first.is_some() && first == room.len().checked_sub(1)
}

fn floats<const N: usize>(bytes: &[u8]) -> [f32; N] {
    std::array::from_fn(|i| f32::from_le_bytes(bytes.as_chunks::<4>().0[i]))
}

fn corner(six: [f32; 6], at: usize) -> [f32; 3] {
    [six[at], six[at + 1], six[at + 2]]
}

/// What the file `bytes` holds, read as the client reads it: refused when [`smod::read`] refuses it for both
/// episodes.
pub fn shape(bytes: &[u8]) -> Result<Shape> {
    let seen = seen(bytes)?;
    let [by_episodes_4_to_6, by_episode_8] = seen.collisions();
    let map = seen.map;
    let meshes = (map.meshes.iter())
        .map(|m| MeshShape {
            texture: stored(&bytes[m.room()]).to_vec(),
            texture_can_change: one_nul(&bytes[m.room()]),
            vertices: m.vertices,
            faces: m.faces,
        })
        .collect();
    let sphere: [f32; 4] = floats(&bytes[SPHERE]);
    let first: [f32; 6] = floats(&bytes[BOX]);
    let second: [f32; 6] = floats(&bytes[map.second_box_at..map.second_box_at + 24]);
    Ok(Shape {
        center: [sphere[0], sphere[1], sphere[2]],
        radius: sphere[3],
        box_min: corner(first, 0),
        box_max: corner(first, 3),
        meshes,
        second_box_min: corner(second, 0),
        second_box_max: corner(second, 3),
        by_episodes_4_to_6,
        by_episode_8,
    })
}

/// The vertices and faces the file `bytes` holds for its mesh `mesh`, in file order: what [`Change::Positions`] and
/// its like take back. Refused when [`shape`] refuses the file or it has no such mesh.
pub fn vertices(bytes: &[u8], mesh: usize) -> Result<Vertices> {
    let map = seen(bytes)?.map;
    let place = mesh_of(&map, mesh)?;
    let numbers = |part| -> Vec<f32> {
        (place.words(bytes, part).iter())
            .map(|w| f32::from_le_bytes(*w))
            .collect()
    };
    Ok(Vertices {
        positions: numbers(Part::Position),
        normals: numbers(Part::Normal),
        colors: (place.words(bytes, Part::Color).iter())
            .map(|w| u32::from_le_bytes(*w))
            .collect(),
        uvs: numbers(Part::Uv),
        indices: place.indices(bytes),
    })
}

/// The file byte `at` belongs to, when a change that keeps the file's length may write it: the sphere, a box, or a
/// part of one mesh's vertices. `None` for every other byte, which no such change owns.
fn owner(map: &Map, at: usize) -> Option<Owner> {
    if SPHERE.contains(&at) {
        return Some(Owner::Sphere);
    }
    if BOX.contains(&at) {
        return Some(Owner::Box);
    }
    if (map.second_box_at..map.second_box_at + 24).contains(&at) {
        return Some(Owner::SecondBox);
    }
    let mesh = (map.meshes.partition_point(|m| m.vertices_at <= at)).checked_sub(1)?;
    let place = &map.meshes[mesh];
    let within = at - place.vertices_at;
    if within >= place.vertices * VERTEX_BYTES {
        return None;
    }
    Some(Owner::Vertices {
        mesh,
        part: Part::of(within % VERTEX_BYTES),
    })
}

/// The values of one part of one mesh, as the file holds them.
struct Values {
    mesh: usize,
    part: Part,
    /// Each value's four bytes: three a vertex for a position or a normal, two for a texture coordinate, one for a
    /// colour.
    words: Vec<[u8; 4]>,
}

impl Change<'_> {
    /// The change's values, when it is one of a mesh's vertices.
    fn values(self) -> Option<Values> {
        let numbers = |mesh, part, values: &[f32]| Values {
            mesh,
            part,
            words: values.iter().map(|v| v.to_le_bytes()).collect(),
        };
        Some(match self {
            Self::Positions { mesh, values } => numbers(mesh, Part::Position, values),
            Self::Normals { mesh, values } => numbers(mesh, Part::Normal, values),
            Self::Uvs { mesh, values } => numbers(mesh, Part::Uv, values),
            Self::Colors { mesh, values } => Values {
                mesh,
                part: Part::Color,
                words: values.iter().map(|v| v.to_le_bytes()).collect(),
            },
            _ => return None,
        })
    }

    /// The change's place and floats, when it is the sphere or a box.
    fn fixed(self, map: &Map) -> Option<(Owner, Range<usize>, Vec<f32>)> {
        let second = map.second_box_at..map.second_box_at + 24;
        Some(match self {
            Self::Sphere { center, radius } => {
                (Owner::Sphere, SPHERE, [&center[..], &[radius]].concat())
            }
            Self::Box { min, max } => (Owner::Box, BOX, [min, max].concat()),
            Self::SecondBox { min, max } => (Owner::SecondBox, second, [min, max].concat()),
            _ => return None,
        })
    }
}

/// The mesh `mesh` of the map, or the refusal that names how many it has.
fn mesh_of(map: &Map, mesh: usize) -> Result<&Place> {
    map.meshes.get(mesh).ok_or_else(|| {
        refuse(format!(
            "The static model has {} meshes: it has no mesh {}",
            map.meshes.len(),
            mesh + 1
        ))
    })
}

/// Whether the reader takes `value` where it checks a float: a finite one of at most 1,000,000 either way (`float`,
/// `smod.rs:52`).
fn taken(value: f32) -> bool {
    value.is_finite() && value.abs() <= FLOAT_MOST
}

/// A copy of the static model `bytes` with each of `changes` made.
///
/// - [`Change::Sphere`], [`Change::Box`] and [`Change::SecondBox`]: bytes 0 to 16, bytes 16 to 40, and the 24 bytes
///   after the last mesh. Each float is one the reader takes there: finite, and at most 1,000,000 either way
///   (`smod.rs:52`). No change of a mesh's positions changes them.
/// - [`Change::Positions`], [`Change::Normals`], [`Change::Colors`] and [`Change::Uvs`]: that part of each vertex of
///   one mesh, one value for each vertex the file holds, in file order ([`vertices`]). A position is a float the
///   reader takes, as above (`smod.rs:86`). A normal or a texture coordinate that is no number or is an infinity is
///   written only where the file holds those very bits already, so what [`vertices`] gives is written back as it was.
/// - [`Change::Texture`]: the name and one NUL, with the count before them (`smod.rs:252`) set to their length. The
///   file is then longer or shorter by the difference. A mesh given the name it holds is not written. Another name is
///   written only where the mesh holds its name and one NUL; it has no NUL and no control character in it
///   (`smod.rs:73`), is one the reader names a texture file for (`scene_texture` finds no problem with it), and is at
///   most [`TEXTURE_MOST`] bytes, or as long as the name it replaces. An empty name is written as the NUL alone: the
///   mesh is then drawn untextured (`smod.rs:209`).
///
/// Refused, with nothing made, when `bytes` are refused by [`smod::read`] for both episodes, a change names a mesh
/// the file does not have, holds more or fewer values than the mesh has vertices, or names what another change of
/// the list names. The copy is read again by [`smod::read`], for both episodes: it must be read for each episode
/// `bytes` are read for, by the same collision rule, give each changed thing as its new value and every other as it
/// was, hold the counts `bytes` hold, and differ from `bytes` in the changed things' bytes alone.
pub fn with(bytes: &[u8], changes: &[Change<'_>]) -> Result<Vec<u8>> {
    let before = seen(bytes)?;
    let map = &before.map;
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
        if let Change::Texture { mesh, name } = *change {
            mesh_of(map, mesh)?;
            if names.iter().any(|&(m, _)| m == mesh) {
                return Err(twice());
            }
            names.push((mesh, name));
        } else if let Some((key, place, values)) = change.fixed(map) {
            if !owned.insert(key) {
                return Err(twice());
            }
            if !values.iter().copied().all(taken) {
                return Err(refuse(format!(
                    "{} holds a value the client refuses (it is not a finite number of at most 1,000,000 either \
                     way): nothing was made",
                    told(change)
                )));
            }
            let written: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            out[place].copy_from_slice(&written);
        } else if let Some(values) = change.values() {
            let place = mesh_of(map, values.mesh)?;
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
                part: values.part,
            };
            if !owned.insert(key) {
                return Err(twice());
            }
            for (vertex, words) in values.words.chunks_exact(width).enumerate() {
                let at = place.part(vertex, values.part).start;
                for (i, word) in words.iter().enumerate() {
                    let field = at + i * 4..at + i * 4 + 4;
                    let value = f32::from_le_bytes(*word);
                    let written = match values.part {
                        Part::Color => true,
                        Part::Position => taken(value),
                        Part::Normal | Part::Uv => {
                            value.is_finite() || bytes[field.clone()] == word[..]
                        }
                    };
                    if !written {
                        let rule = if values.part == Part::Position {
                            "the client refuses (it is not a finite number of at most 1,000,000 either way)"
                        } else {
                            "that is not a finite number"
                        };
                        return Err(refuse(format!(
                            "{} holds a value for vertex {} {rule}: nothing was made",
                            told(change),
                            vertex + 1
                        )));
                    }
                    out[field].copy_from_slice(word);
                }
            }
        }
    }
    // Every byte that differs so far belongs to a thing a change named.
    let strays = (0..bytes.len())
        .filter(|&at| out[at] != bytes[at])
        .any(|at| owner(map, at).is_none_or(|o| !owned.contains(&o)));
    if strays || out.len() != bytes.len() {
        return Err(refuse(
            "The static model's copy differs outside its changes: nothing was made",
        ));
    }
    let out = renamed(bytes, map, out, &mut names)?;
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
                "Mesh {}'s texture name is not held as a name and one NUL: how the game reads another form is not \
                 known, and no other name is written in it",
                mesh + 1
            )));
        }
        let most = TEXTURE_MOST.max(held.len());
        if name.len() > most || name.iter().any(|&c| c < 32 || c == 127) {
            return Err(refuse(format!(
                "A texture name holds no NUL, no control character and at most {most} bytes here"
            )));
        }
        // An empty name names no texture (`smod.rs:209`); any other is one the reader finds a file for.
        if let Some(problem) = (!name.is_empty())
            .then(|| scene_texture(name).problem)
            .flatten()
        {
            return Err(refuse(format!(
                "The game reads no texture by the name given to mesh {} ({problem}): nothing was made",
                mesh + 1
            )));
        }
        let count = u32::try_from(name.len() + 1).map_err(|_| unread())?;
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
            "The static model's copy differs outside its texture names: nothing was made",
        ));
    }
    Ok(made)
}

/// What a refusal calls a change.
fn told(change: &Change<'_>) -> String {
    match *change {
        Change::Sphere { .. } => "The sphere".to_owned(),
        Change::Box { .. } => "The box".to_owned(),
        Change::SecondBox { .. } => "The second box".to_owned(),
        Change::Texture { mesh, .. } => format!("Mesh {}'s texture name", mesh + 1),
        Change::Positions { mesh, .. } => format!("Mesh {}'s positions", mesh + 1),
        Change::Normals { mesh, .. } => format!("Mesh {}'s normals", mesh + 1),
        Change::Colors { mesh, .. } => format!("Mesh {}'s colours", mesh + 1),
        Change::Uvs { mesh, .. } => format!("Mesh {}'s texture coordinates", mesh + 1),
    }
}

fn bits(values: &[f32]) -> impl Iterator<Item = u32> + '_ {
    values.iter().map(|v| v.to_bits())
}

/// Whether the reader's reading `now` of the copy `out` is its reading `was` of the file with `changes` alone: each
/// drawn mesh's faces as they were, and its name and each part of its drawn vertices the change's when one names
/// them and the file's when none does.
fn reads_as(
    was: &PreviewModel,
    now: &PreviewModel,
    after: &Map,
    out: &[u8],
    changes: &[Change<'_>],
) -> bool {
    let drawn = after.meshes.iter().enumerate().filter(|(_, m)| m.faces > 0);
    if was.meshes.len() != now.meshes.len() {
        return false;
    }
    for ((mesh, place), (a, b)) in drawn.zip(was.meshes.iter().zip(&now.meshes)) {
        let name = |m: &PreviewModel, t: Option<usize>| -> Vec<u8> {
            t.map_or(Vec::new(), |t| m.textures[t].name_bytes.clone())
        };
        let mut wanted = (
            name(was, a.texture),
            bits(&a.positions).collect::<Vec<u32>>(),
            bits(&a.normals).collect::<Vec<u32>>(),
            a.colors.clone(),
            bits(&a.uvs).collect::<Vec<u32>>(),
        );
        let order = place.drawn(out);
        for change in changes {
            if let Change::Texture { mesh: m, name } = *change
                && m == mesh
            {
                wanted.0 = name.to_vec();
            }
            let Some(values) = change.values().filter(|v| v.mesh == mesh) else {
                continue;
            };
            let width = values.part.bytes().len() / 4;
            let kept: Vec<u32> = (order.iter())
                .flat_map(|&v| &values.words[v * width..(v + 1) * width])
                .map(|w| u32::from_le_bytes(*w))
                .collect();
            match values.part {
                Part::Position => wanted.1 = kept,
                Part::Normal => wanted.2 = kept,
                Part::Color => wanted.3 = kept,
                // The reader gives 0 for a coordinate that is no number (`smod.rs:164`).
                Part::Uv => {
                    let zeroed = kept.iter().map(|&w| {
                        if f32::from_bits(w).is_nan() {
                            0.0f32.to_bits()
                        } else {
                            w
                        }
                    });
                    wanted.4 = zeroed.collect();
                }
            }
        }
        let read = (
            name(now, b.texture),
            bits(&b.positions).collect::<Vec<u32>>(),
            bits(&b.normals).collect::<Vec<u32>>(),
            b.colors.clone(),
            bits(&b.uvs).collect::<Vec<u32>>(),
        );
        if read != wanted || a.indices != b.indices {
            return false;
        }
    }
    true
}

/// `out`, when the client's reader reads it by each rule that read `bytes`, gives each of `changes` as its new value
/// and every other thing as it was, and the copy holds the counts `bytes` hold.
fn checked(bytes: &[u8], before: &Seen, out: Vec<u8>, changes: &[Change<'_>]) -> Result<Vec<u8>> {
    let wrong = || {
        refuse(
            "The static model's copy does not read as the model with its changes alone: nothing was made",
        )
    };
    let after = seen(&out).map_err(|e| {
        refuse(format!(
            "The static model's copy would not be read by the client ({e}): nothing was made"
        ))
    })?;
    // The counts, and for each episode the rule, the collision meshes and the bytes after what the rule reads.
    let counts = |m: &Map| -> Vec<(usize, usize)> {
        m.meshes.iter().map(|p| (p.vertices, p.faces)).collect()
    };
    let rest = |seen: &Seen, length: usize| {
        (seen.collisions()).map(|c| c.map(|c| (c.rule, c.meshes, length - c.read_length)))
    };
    let (was, now) = (&before.map, &after.map);
    if counts(was) != counts(now) || rest(before, bytes.len()) != rest(&after, out.len()) {
        return Err(wrong());
    }
    // The reader, for each episode: refused as the file was, or read as the file was but for the changes.
    for (a, b) in before.models.iter().zip(&after.models) {
        let held = match (a, b) {
            (None, None) => true,
            (Some((a, how)), Some((b, now_how))) => {
                how == now_how && reads_as(a, b, now, &out, changes)
            }
            _ => false,
        };
        if !held {
            return Err(wrong());
        }
    }
    // What the reader keeps nothing of: the sphere and the boxes, a mesh without a face, a vertex no face names.
    for change in changes {
        let held = if let Some((key, place, values)) = change.fixed(was) {
            let at = if key == Owner::SecondBox {
                now.second_box_at
            } else {
                place.start
            };
            let written: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            out[at..at + place.len()] == written[..]
        } else if let Some(values) = change.values() {
            now.meshes[values.mesh].words(&out, values.part) == values.words
        } else if let Change::Texture { mesh, name } = *change {
            stored(&out[now.meshes[mesh].room()]) == name
        } else {
            true
        };
        if !held {
            return Err(wrong());
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "smod_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "smod_write_tests.rs"]
mod tests;
