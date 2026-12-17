//! The server's map file (`.svmap`): a reader and writer for the layout `ParseSvMap` reads.
//!
//! Every stored value is a field and every float is kept by its bits, so `write(read(bytes))` returns the same bytes.
//! Nothing is converted on the way in: the angle stays in radians and a portal's max level stays as stored; use
//! [`degrees`] and [`read_max_level`] for what the server makes of them. The server tolerates short reads and
//! trailing bytes; this reader refuses both, and a negative count.

use crate::binary::ByteReader;
use crate::error::{FormatError, Result};

/// `MaxCount`: the largest list the server accepts.
const MAX_COUNT: i32 = 0x100_0000;
/// The largest walk bitmap in bytes (`MaxCount * 4`).
const MAX_WALL_BYTES: u64 = 0x400_0000;

/// A whole server map. The lists are in the order of the design, not of the file (see [`write`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ServerMap {
    pub size: u32,
    /// `ceil(size * size / 8)` bytes; cell (x, z) is bit `x + z * size`, lowest bit first, set = blocked.
    pub walls: Vec<u8>,
    pub objects: Vec<CellObject>,
    /// The server's "unread list A" (`entries3`): three floats a row.
    pub ladders: Vec<[f32; 3]>,
    pub areas: Vec<MonsterArea>,
    pub npcs: Vec<Npc>,
    pub portals: Vec<Portal>,
    pub respawns: Vec<RespawnArea>,
    pub named: Vec<NamedArea>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CellObject {
    pub at: [f32; 3],
    pub c: u32,
    pub d: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonsterArea {
    /// x0 y0 z0 x1 y1 z1.
    pub corners: [f32; 6],
    /// Mob id and count.
    pub monsters: Vec<(i32, u32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Npc {
    pub kind: u32,
    pub id: u32,
    /// x y z and the angle in radians, as stored.
    pub points: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Portal {
    pub at: [f32; 3],
    pub faction: u32,
    pub min_level: u16,
    /// As stored; see [`read_max_level`].
    pub max_level: u16,
    pub map: u32,
    pub to: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct RespawnArea {
    pub faction: u32,
    /// Stored and never read by the server.
    pub unread: u32,
    pub boxes: Vec<[f32; 6]>,
}

/// The server's "unread list B" (`records8`): 32 bytes a row.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedArea {
    pub corners: [f32; 6],
    pub name: u32,
    pub b1: u8,
    pub b2: u8,
    pub w: u16,
}

fn float(r: &mut ByteReader<'_>) -> Result<f32> {
    Ok(f32::from_bits(r.u32()?))
}

fn floats<const N: usize>(r: &mut ByteReader<'_>) -> Result<[f32; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = float(r)?;
    }
    Ok(out)
}

/// A count: not negative, at most `MAX_COUNT`, and `count * row` bytes must still be there (checked before any
/// allocation). `row` is the smallest size one entry can take.
fn count(r: &mut ByteReader<'_>, what: &str, row: usize) -> Result<usize> {
    let n = r.u32()? as i32;
    if n < 0 {
        return Err(FormatError::invalid(format!(
            "svmap: {what}: the count is {n}"
        )));
    }
    if n > MAX_COUNT {
        return Err(FormatError::invalid(format!(
            "svmap: {what}: the count {n} is above {MAX_COUNT}"
        )));
    }
    let n = n as usize;
    if n.saturating_mul(row) > r.remaining() {
        return Err(FormatError::invalid(format!(
            "svmap: {what}: truncated, {n} rows of {row} bytes need {} bytes and {} are left",
            n.saturating_mul(row),
            r.remaining()
        )));
    }
    Ok(n)
}

/// Reads a server map. A short file, bytes left over and a negative count are refused.
pub fn read(bytes: &[u8]) -> Result<ServerMap> {
    let mut r = ByteReader::new(bytes, "svmap");
    let size = r.u32()?;
    if size == 0 {
        return Err(FormatError::invalid("svmap: the size is 0"));
    }
    let wall_bytes = (u64::from(size) * u64::from(size)).div_ceil(8);
    if wall_bytes > MAX_WALL_BYTES {
        return Err(FormatError::invalid(format!(
            "svmap: the size {size} needs {wall_bytes} bytes of walls, above {MAX_WALL_BYTES}"
        )));
    }
    if wall_bytes > r.remaining() as u64 {
        return Err(FormatError::invalid(format!(
            "svmap: walls: truncated, size {size} needs {wall_bytes} bytes and {} are left",
            r.remaining()
        )));
    }
    let walls = r.take(wall_bytes as usize)?.to_vec();

    let n = count(&mut r, "cell objects", 20)?;
    let mut objects = Vec::with_capacity(n);
    for _ in 0..n {
        objects.push(CellObject {
            at: floats(&mut r)?,
            c: r.u32()?,
            d: r.u32()?,
        });
    }

    let n = count(&mut r, "ladders", 12)?;
    let mut ladders = Vec::with_capacity(n);
    for _ in 0..n {
        ladders.push(floats(&mut r)?);
    }

    let n = count(&mut r, "monster areas", 28)?;
    let mut areas = Vec::with_capacity(n);
    for _ in 0..n {
        let corners = floats(&mut r)?;
        let m = count(&mut r, "monsters of an area", 8)?;
        let mut monsters = Vec::with_capacity(m);
        for _ in 0..m {
            monsters.push((r.u32()? as i32, r.u32()?));
        }
        areas.push(MonsterArea { corners, monsters });
    }

    let n = count(&mut r, "NPCs", 12)?;
    let mut npcs = Vec::with_capacity(n);
    for _ in 0..n {
        let kind = r.u32()?;
        let id = r.u32()?;
        // A count of 0 or less reads no points; a negative one is still refused here.
        let p = count(&mut r, "points of an NPC", 16)?;
        let mut points = Vec::with_capacity(p);
        for _ in 0..p {
            points.push(floats(&mut r)?);
        }
        npcs.push(Npc { kind, id, points });
    }

    let n = count(&mut r, "portals", 36)?;
    let mut portals = Vec::with_capacity(n);
    for _ in 0..n {
        portals.push(Portal {
            at: floats(&mut r)?,
            faction: r.u32()?,
            min_level: r.u16()?,
            max_level: r.u16()?,
            map: r.u32()?,
            to: floats(&mut r)?,
        });
    }

    let n = count(&mut r, "respawn areas", 12)?;
    let mut respawns = Vec::with_capacity(n);
    for _ in 0..n {
        let b = count(&mut r, "boxes of a respawn area", 24)?;
        let faction = r.u32()?;
        let unread = r.u32()?;
        // `count` ran before the two words; recheck that the boxes still fit after them.
        if b * 24 > r.remaining() {
            return Err(FormatError::invalid(format!(
                "svmap: boxes of a respawn area: truncated, {b} boxes need {} bytes and {} are left",
                b * 24,
                r.remaining()
            )));
        }
        let mut boxes = Vec::with_capacity(b);
        for _ in 0..b {
            boxes.push(floats(&mut r)?);
        }
        respawns.push(RespawnArea {
            faction,
            unread,
            boxes,
        });
    }

    let n = count(&mut r, "named areas", 32)?;
    let mut named = Vec::with_capacity(n);
    for _ in 0..n {
        named.push(NamedArea {
            corners: floats(&mut r)?,
            name: r.u32()?,
            b1: r.u8()?,
            b2: r.u8()?,
            w: r.u16()?,
        });
    }

    if !r.is_at_end() {
        return Err(FormatError::invalid(format!(
            "svmap: {} bytes left over after the last list",
            r.remaining()
        )));
    }
    Ok(ServerMap {
        size,
        walls,
        objects,
        ladders,
        areas,
        npcs,
        portals,
        respawns,
        named,
    })
}

fn put_f32s(out: &mut Vec<u8>, values: &[f32]) {
    for v in values {
        out.extend_from_slice(&v.to_bits().to_le_bytes());
    }
}

fn put_len(out: &mut Vec<u8>, len: usize) {
    out.extend_from_slice(&(len as u32).to_le_bytes());
}

/// Writes the file in the server's order: walls, cell objects, ladders, monster areas, NPCs, portals, respawn
/// areas, named areas. Counts are always written, also when 0.
pub fn write(map: &ServerMap) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + map.walls.len() + 64);
    out.extend_from_slice(&map.size.to_le_bytes());
    out.extend_from_slice(&map.walls);

    put_len(&mut out, map.objects.len());
    for o in &map.objects {
        put_f32s(&mut out, &o.at);
        out.extend_from_slice(&o.c.to_le_bytes());
        out.extend_from_slice(&o.d.to_le_bytes());
    }

    put_len(&mut out, map.ladders.len());
    for l in &map.ladders {
        put_f32s(&mut out, l);
    }

    put_len(&mut out, map.areas.len());
    for a in &map.areas {
        put_f32s(&mut out, &a.corners);
        put_len(&mut out, a.monsters.len());
        for (id, n) in &a.monsters {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&n.to_le_bytes());
        }
    }

    put_len(&mut out, map.npcs.len());
    for n in &map.npcs {
        out.extend_from_slice(&n.kind.to_le_bytes());
        out.extend_from_slice(&n.id.to_le_bytes());
        put_len(&mut out, n.points.len());
        for p in &n.points {
            put_f32s(&mut out, p);
        }
    }

    put_len(&mut out, map.portals.len());
    for p in &map.portals {
        put_f32s(&mut out, &p.at);
        out.extend_from_slice(&p.faction.to_le_bytes());
        out.extend_from_slice(&p.min_level.to_le_bytes());
        out.extend_from_slice(&p.max_level.to_le_bytes());
        out.extend_from_slice(&p.map.to_le_bytes());
        put_f32s(&mut out, &p.to);
    }

    put_len(&mut out, map.respawns.len());
    for z in &map.respawns {
        put_len(&mut out, z.boxes.len());
        out.extend_from_slice(&z.faction.to_le_bytes());
        out.extend_from_slice(&z.unread.to_le_bytes());
        for b in &z.boxes {
            put_f32s(&mut out, b);
        }
    }

    put_len(&mut out, map.named.len());
    for n in &map.named {
        put_f32s(&mut out, &n.corners);
        out.extend_from_slice(&n.name.to_le_bytes());
        out.push(n.b1);
        out.push(n.b2);
        out.extend_from_slice(&n.w.to_le_bytes());
    }
    out
}

impl ServerMap {
    /// `PlacementMap::Walkable`: coordinates truncate toward zero; outside the map is
    /// not walkable; a set bit is a wall. A NaN is not walkable (the server's cast of it is undefined).
    pub fn walkable(&self, x: f32, z: f32) -> bool {
        if !x.is_finite() || !z.is_finite() {
            return false;
        }
        let (cx, cz) = (x as i32, z as i32);
        let size = i64::from(self.size);
        if cx < 0 || cz < 0 || i64::from(cx) >= size || i64::from(cz) >= size {
            return false;
        }
        let bit = (cx as usize) + (cz as usize) * (self.size as usize);
        // A short bitmap (only a hand-made map has one) reads as open, as the server does.
        self.walls
            .get(bit / 8)
            .is_none_or(|byte| (byte >> (bit % 8)) & 1 == 0)
    }
}

/// A stored max level of 60 is read as 70.
pub fn read_max_level(stored: u16) -> u16 {
    if stored == 0x3c { 0x46 } else { stored }
}

/// A stored angle in radians as the server turns it into degrees: `-a * 57.29578`, plus 360 when negative.
pub fn degrees(angle: f32) -> f32 {
    const DEGREES_PER_RADIAN: f64 = 57.295_780_181_884_766;
    let degrees = (-f64::from(angle) * DEGREES_PER_RADIAN) as f32;
    if degrees < 0.0 {
        (f64::from(degrees) + 360.0) as f32
    } else {
        degrees
    }
}

/// Width and height of a monster area's spawn rectangle: the difference of the corners cut to a whole number,
/// at least 1 (the subtraction is done in double precision). One too large for the server's number is
/// 1: its cast (x64 `cvttsd2si`) gives the smallest number then.
pub fn spawn_size(corners: &[f32; 6]) -> (i32, i32) {
    let size = |from: f32, to: f32| match f64::from(to) - f64::from(from) {
        d if d < 2_147_483_648.0 => (d as i32).max(1),
        _ => 1,
    };
    (size(corners[0], corners[3]), size(corners[2], corners[5]))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;

    /// 8 x 8, one row in every list, a `-0.0` and a NaN among the floats.
    pub(crate) fn sample() -> ServerMap {
        let mut walls = vec![0u8; 8];
        walls[0] = 0b0000_0100; // cell (2, 0)
        walls[1] = 0b0000_0001; // cell (0, 1)
        ServerMap {
            size: 8,
            walls,
            objects: vec![CellObject {
                at: [1.0, -0.0, 3.0],
                c: 7,
                d: 9,
            }],
            ladders: vec![[4.0, 5.0, f32::from_bits(0x7fc0_1234)]],
            areas: vec![MonsterArea {
                corners: [1.0, 0.0, 1.0, 5.5, 0.0, 4.0],
                monsters: vec![(12, 3), (-1, 0)],
            }],
            npcs: vec![
                Npc {
                    kind: 8,
                    id: 21,
                    points: vec![[1.0, 0.0, 2.0, 1.5], [3.0, 0.0, 2.0, -0.0]],
                },
                Npc {
                    kind: 1,
                    id: 2,
                    points: vec![],
                },
            ],
            portals: vec![Portal {
                at: [2.0, 0.0, 2.0],
                faction: 1001,
                min_level: 1,
                max_level: 60,
                map: 5,
                to: [10.0, 0.0, 11.0],
            }],
            respawns: vec![RespawnArea {
                faction: 2,
                unread: 0xdead_beef,
                boxes: vec![[0.0, 0.0, 0.0, 2.0, 0.0, 2.0]],
            }],
            named: vec![NamedArea {
                corners: [0.0, 0.0, 0.0, 4.0, 1.0, 4.0],
                name: 77,
                b1: 3,
                b2: 4,
                w: 513,
            }],
        }
    }

    #[test]
    fn a_map_comes_back_byte_for_byte() {
        let bytes = write(&sample());
        let back = read(&bytes).expect("reads");
        assert_eq!(write(&back), bytes);
        assert_eq!(
            back.portals[0].max_level, 60,
            "stored values are not converted"
        );
        assert_eq!(
            back.ladders[0][2].to_bits(),
            0x7fc0_1234,
            "the NaN keeps its bits"
        );
        assert_eq!(back.objects[0].at[1].to_bits(), (-0.0f32).to_bits());
        assert_eq!(back.npcs[0].points[1][3].to_bits(), (-0.0f32).to_bits());
    }

    #[test]
    fn a_cut_or_longer_file_is_refused() {
        let bytes = write(&sample());
        for len in 0..bytes.len() {
            let err = read(&bytes[..len])
                .expect_err("a prefix is refused")
                .to_string();
            assert!(err.contains("svmap"), "{len}: {err}");
            assert!(err.contains("truncated"), "{len}: {err}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        let err = read(&longer)
            .expect_err("a longer file is refused")
            .to_string();
        assert!(err.contains("left over"), "{err}");

        // A count of -1 (the cell object list) and a size of 0.
        let mut negative = bytes.clone();
        negative[4 + 8..4 + 8 + 4].copy_from_slice(&(-1i32).to_le_bytes());
        let err = read(&negative).expect_err("negative count").to_string();
        assert!(err.contains("cell objects") && err.contains("-1"), "{err}");
        let mut zero = bytes;
        zero[..4].copy_from_slice(&0u32.to_le_bytes());
        assert!(
            read(&zero)
                .expect_err("size 0")
                .to_string()
                .contains("size")
        );
    }

    #[test]
    fn a_huge_count_or_size_is_refused_before_anything_is_allocated() {
        let mut bytes = write(&sample());
        bytes[4 + 8..4 + 8 + 4].copy_from_slice(&0x7fff_ffffi32.to_le_bytes());
        assert!(read(&bytes).is_err());
        let mut tiny = vec![0u8; 8];
        tiny[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read(&tiny).is_err());
    }

    #[test]
    fn walls_are_read_as_the_server_reads_them() {
        let map = read(&write(&sample())).expect("reads");
        assert!(!map.walkable(2.0, 0.0), "bit 2");
        assert!(!map.walkable(2.9, 0.9), "same cell");
        assert!(!map.walkable(0.0, 1.0), "bit 8, the next byte");
        assert!(map.walkable(1.0, 0.0));
        assert!(map.walkable(3.9, 0.0), "3.9 is cell 3");
        assert!(map.walkable(-0.5, 0.0), "-0.5 is cell 0");
        assert!(!map.walkable(-1.0, 0.0));
        assert!(!map.walkable(0.0, -1.0));
        assert!(!map.walkable(8.0, 0.0));
        assert!(!map.walkable(0.0, 8.0));
        assert!(!map.walkable(f32::NAN, 0.0));
    }

    #[test]
    fn the_server_s_derived_values() {
        assert_eq!(read_max_level(60), 70);
        assert_eq!(read_max_level(61), 61);
        assert_eq!(spawn_size(&[1.0, 0.0, 1.0, 5.5, 0.0, 4.0]), (4, 3));
        assert_eq!(spawn_size(&[5.0, 0.0, 5.0, 1.0, 0.0, 5.5]), (1, 1));
        // 2^31 no longer fits the server's number, 2^31 - 128 (the float before it) does.
        let wide = |x1: f32, z1: f32| spawn_size(&[0.0, 0.0, 0.0, x1, 0.0, z1]);
        assert_eq!(wide(4e9, 2_147_483_648.0), (1, 1));
        assert_eq!(wide(2_147_483_520.0, f32::NAN), (2_147_483_520, 1));
        assert!((degrees(1.5) - 274.06).abs() < 0.01, "{}", degrees(1.5));
        assert_eq!(degrees(0.0), 0.0);
        assert!((degrees(-1.0) - 57.2958).abs() < 0.001);
    }
}
