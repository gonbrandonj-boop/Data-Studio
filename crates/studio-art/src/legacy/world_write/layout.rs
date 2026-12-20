//! Where everything of a `.wld` lies: its lists, their rows and values, its name lists and its
//! heights, found by walking the file as the game reads it
//! once the world reader has read it.

use serde::Serialize;

use super::refuse;
use crate::error::Result;
use crate::legacy::smod::reader;
use crate::world::scene::PLACEMENT_LISTS;

/// How a column's bytes hold its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    U8,
    U16,
    U32,
    I32,
    F32,
    /// A 256-byte text, read to its first NUL.
    Text,
    /// Bytes counted by the u32 before them (a zone's tail).
    Tail,
}

/// One value of a row.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// Its offset in the row.
    #[serde(skip)]
    pub at: usize,
    /// The client's source names what it is. When not, it is shown as a number and the view says so.
    pub known: bool,
}

const fn c(key: &'static str, label: &'static str, kind: Kind, at: usize) -> Column {
    Column {
        key,
        label,
        kind,
        at,
        known: true,
    }
}

const fn unknown(key: &'static str, label: &'static str, at: usize) -> Column {
    Column {
        key,
        label,
        kind: Kind::U32,
        at,
        known: false,
    }
}

use Kind::{F32, I32, Text, U8, U16, U32};

/// A `WldObject` at `at`: position, forward, up.
macro_rules! placed {
    ($at:expr) => {
        [
            c("x", "X", F32, $at),
            c("y", "Y", F32, $at + 4),
            c("z", "Z", F32, $at + 8),
            c("forwardX", "Forward X", F32, $at + 12),
            c("forwardY", "Forward Y", F32, $at + 16),
            c("forwardZ", "Forward Z", F32, $at + 20),
            c("upX", "Up X", F32, $at + 24),
            c("upY", "Up Y", F32, $at + 28),
            c("upZ", "Up Z", F32, $at + 32),
        ]
    };
}

/// A box: minimum, maximum.
macro_rules! boxed {
    () => {
        [
            c("minX", "Min X", F32, 0),
            c("minY", "Min Y", F32, 4),
            c("minZ", "Min Z", F32, 8),
            c("maxX", "Max X", F32, 12),
            c("maxY", "Max Y", F32, 16),
            c("maxZ", "Max Z", F32, 20),
        ]
    };
}

/// `a` then `b`; a length `N` that is not both together fails the build (every use is a `const`), never cuts.
const fn join<const A: usize, const B: usize, const N: usize>(
    a: [Column; A],
    b: [Column; B],
) -> [Column; N] {
    assert!(A + B == N, "the columns do not join to their length");
    let mut out = [c("", "", U8, 0); N];
    let mut i = 0;
    while i < A {
        out[i] = a[i];
        i += 1;
    }
    while i < N {
        out[i] = b[i - A];
        i += 1;
    }
    out
}

/// Placement rows: the file's index in the list's names, then the placement.
const PLACE: [Column; 10] = join([c("file", "File", U32, 0)], placed!(4));
/// MANI rows: a building's index in the first list's names, the MANI file's index, the placement.
const MANI: [Column; 11] = join(
    [
        c("building", "Building", I32, 0),
        c("animation", "Motion", I32, 4),
    ],
    placed!(8),
);
/// Effect rows: the placement, then the effect file's sequence.
const EFFECT: [Column; 10] = join(placed!(0), [c("sequence", "Sequence", I32, 36)]);
/// Object rows: the model's index in the object names, then the placement.
const OBJECT: [Column; 10] = join([c("file", "File", I32, 0)], placed!(4));
/// Music zones; the source keeps the last value without saying what it is.
const MUSIC: [Column; 9] = join(
    boxed!(),
    [
        c("angle", "Angle", F32, 24),
        c("file", "Music", U32, 28),
        Column {
            kind: I32,
            ..unknown("value", "Value", 32)
        },
    ],
);
/// Sound zones: the box; the sounds after it are shown, not edited.
const SOUND_ZONE: [Column; 6] = boxed!();
/// Ambient sounds.
const SOUND: [Column; 5] = [
    c("file", "Sound", U32, 0),
    c("x", "X", F32, 4),
    c("y", "Y", F32, 8),
    c("z", "Z", F32, 12),
    c("radius", "Radius", F32, 16),
];
/// Portals: the box, the turn in radians its effect stands at (`sin` and `cos` of it place the effect; the
/// box is never turned: ps0032 0x5A25C0 and 0x5A1B60, EP5 0x538DB2, EP6 0x56AB46), two texts of 256 and 248 bytes, the
/// 32-bit faction, the lowest and highest level, the map as 32 bits and the destination. One layout in every episode:
/// EP4 0x51B7F0-0x51B89D, EP5 0x538C93-0x538D2D, EP6 0x56AA63-0x56AAFD, ps0032.
const PORTAL: [Column; 14] = join(
    boxed!(),
    [
        c("radius", "Turn (radians)", F32, 24),
        c("faction", "Faction", I32, 532),
        c("minLevel", "Lowest level", U16, 536),
        c("maxLevel", "Highest level", U16, 538),
        c("map", "To map", I32, 540),
        c("toX", "To X", F32, 544),
        c("toY", "To Y", F32, 548),
        c("toZ", "To Z", F32, 552),
    ],
);
/// The 36-byte spawn records after the portals. They lie in groups of a count and that many records in every episode
/// (`spawn_records` of `world.rs`): the count is no value of a record, so it is not a column and never edited.
const SPAWN: [Column; 9] = words();
/// Named areas: the box and angle, the name to its first NUL, 256 bytes passed over, the type, 4 bytes.
const AREA: [Column; 9] = join(
    boxed!(),
    [
        c("angle", "Angle", F32, 24),
        c("name", "Name", Text, 28),
        c("type", "Type", U32, 540),
    ],
);
/// NPCs: type, id and position; 4 bytes and the patrol points after them are shown, not edited.
const NPC: [Column; 5] = [
    c("type", "Type", U32, 0),
    c("id", "Id", U32, 4),
    c("x", "X", F32, 8),
    c("y", "Y", F32, 12),
    c("z", "Z", F32, 16),
];

const WORD_KEYS: [&str; 9] = ["w0", "w1", "w2", "w3", "w4", "w5", "w6", "w7", "w8"];
const WORD_LABELS: [&str; 9] = [
    "Word 1", "Word 2", "Word 3", "Word 4", "Word 5", "Word 6", "Word 7", "Word 8", "Word 9",
];

/// `N` 4-byte words whose meaning the client's source does not give.
const fn words<const N: usize>() -> [Column; N] {
    let mut out = [c("", "", U8, 0); N];
    let mut i = 0;
    while i < N {
        out[i] = unknown(WORD_KEYS[i], WORD_LABELS[i], i * 4);
        i += 1;
    }
    out
}

const PLACE_KEYS: [&str; 7] = [
    "place0", "place1", "place2", "place3", "place4", "place5", "place6",
];
const PLACE_LABELS: [&str; 7] = [
    "Buildings",
    "Shapes",
    "Trees",
    "Grass",
    "Animated models",
    "Animated models (second list)",
    "Dungeon parts",
];

/// One list of rows of a file.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct List {
    pub key: &'static str,
    pub label: &'static str,
    pub columns: &'static [Column],
    /// Each row's offset in the file.
    #[serde(skip)]
    pub rows: Vec<usize>,
    /// Where each row ends: the next row's offset, or the byte after the list's last row. What a row holds past its
    /// columns (bytes the reader passes over, a counted tail) lies before its end, and goes where the row goes.
    #[serde(skip)]
    pub ends: Vec<usize>,
    /// Its count's offset.
    #[serde(skip)]
    pub count_at: usize,
    /// The name list its `file` column counts in, by its key.
    pub names: Option<&'static str>,
    /// A file can be added to it, or taken out with its places (the placement lists and the objects).
    pub files: bool,
}

/// The key of a field's one water layout name ([`NameList`]): the `.wtr` of the client's `World` folder its water is
/// read from, or empty for a field without water.
pub const WATER: &str = "water";

/// A list of 256-byte names.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameList {
    pub key: &'static str,
    pub label: &'static str,
    /// The client's folder its names are read from, when it reads
    /// them as files.
    pub folder: Option<&'static str>,
    #[serde(skip)]
    pub count_at: usize,
    #[serde(skip)]
    pub slots: Vec<usize>,
}

/// A field's heights: `side * side` u16 from `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Heights {
    #[serde(skip)]
    pub at: usize,
    pub side: usize,
}

/// Where everything that can be edited lies in a file.
#[derive(Debug, Clone, Default)]
pub struct Map {
    pub lists: Vec<List>,
    pub names: Vec<NameList>,
    pub heights: Option<Heights>,
    /// Where the names of Episode 8's doors lie (`SkipDynamicObjects`): `Entity\Object` files, read and not edited.
    pub(in crate::legacy) doors: Vec<usize>,
}

impl Map {
    pub fn list(&self, key: &str) -> Result<&List> {
        (self.lists.iter().find(|l| l.key == key))
            .ok_or_else(|| refuse(format!("This file has no list {key}")))
    }

    pub fn name_list(&self, key: &str) -> Result<&NameList> {
        (self.names.iter().find(|l| l.key == key))
            .ok_or_else(|| refuse(format!("This file has no names {key}")))
    }
}

struct Walk<'a> {
    r: crate::legacy::Cursor<'a>,
    map: Map,
}

impl Walk<'_> {
    fn n(&mut self) -> Result<usize> {
        Ok(self.r.u32()? as usize)
    }

    fn names(
        &mut self,
        key: &'static str,
        label: &'static str,
        folder: Option<&'static str>,
    ) -> Result<()> {
        let count_at = self.r.at;
        let n = self.n()?;
        let first = self.r.at;
        self.r.take(n * 256)?;
        let slots = (0..n).map(|i| first + i * 256).collect();
        self.map.names.push(NameList {
            key,
            label,
            folder,
            count_at,
            slots,
        });
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn rows(
        &mut self,
        key: &'static str,
        label: &'static str,
        columns: &'static [Column],
        width: usize,
        names: Option<&'static str>,
        files: bool,
    ) -> Result<()> {
        let count_at = self.r.at;
        let n = self.n()?;
        let first = self.r.at;
        self.r.take(n * width)?;
        let rows = (0..n).map(|i| first + i * width).collect();
        self.push(key, label, columns, count_at, rows, names, files);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        key: &'static str,
        label: &'static str,
        columns: &'static [Column],
        count_at: usize,
        rows: Vec<usize>,
        names: Option<&'static str>,
        files: bool,
    ) {
        let ends = (rows.iter().skip(1).copied())
            .chain(std::iter::once(self.r.at))
            .take(rows.len())
            .collect();
        self.map.lists.push(List {
            key,
            label,
            columns,
            rows,
            ends,
            count_at,
            names,
            files,
        });
    }

    /// Rows of a fixed part `fixed` then a counted tail of `each` bytes.
    fn counted(&mut self, fixed: usize, each: usize) -> Result<Vec<usize>> {
        let n = self.n()?;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            rows.push(self.r.at);
            self.r.take(fixed)?;
            let k = self.n()?;
            self.r.take(k * each)?;
        }
        Ok(rows)
    }
}

/// The water layout a `.wld` names, read from its start alone (its signature, a field's samples and layers): `None`
/// for a dungeon, which names none. The rest of the file is not looked at, so a map another reader refuses for
/// something further on still says which water it names.
pub fn water_name(bytes: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut r = reader(bytes)?;
    if r.u32()? != 0x0044_4c46 {
        return Ok(None);
    }
    let extent = r.u32()? as usize;
    let side = extent / 2 + 1;
    r.take(side.saturating_mul(side).saturating_mul(3))?;
    let layers = r.u32()? as usize;
    r.take(layers.saturating_mul(516))?;
    let slot = r.take(256)?;
    Ok(Some(
        slot[..slot.iter().position(|&b| b == 0).unwrap_or(256)].to_vec(),
    ))
}

/// The walk of a `.wld` the reader read by `episode8`'s rule, as `ReadWorldFile` and `DecodeWorldEnvironment` go.
pub(super) fn walk(bytes: &[u8], episode8: bool) -> Result<Map> {
    let mut w = Walk {
        r: reader(bytes)?,
        map: Map::default(),
    };
    let field = w.r.u32()? == 0x0044_4c46;
    if field {
        // DecodeFieldTerrain: extent, u16 heights, u8 materials, the layers, the water.
        let extent = w.n()?;
        let side = extent / 2 + 1;
        w.map.heights = Some(Heights { at: w.r.at, side });
        w.r.take(side * side * 3)?;
        let layers = w.n()?;
        w.r.take(layers * 516)?;
        // The water layout's name: one slot with no count before it, so none is ever added.
        let water = w.r.at;
        w.r.take(256)?;
        w.map.names.push(NameList {
            key: WATER,
            label: "Water layout",
            folder: None,
            count_at: water,
            slots: vec![water],
        });
    } else {
        w.r.take(256)?;
    }
    for (k, info) in PLACEMENT_LISTS.iter().enumerate() {
        w.names(PLACE_KEYS[k], PLACE_LABELS[k], Some(info.folder))?;
        w.rows(
            PLACE_KEYS[k],
            PLACE_LABELS[k],
            &PLACE,
            40,
            Some(PLACE_KEYS[k]),
            true,
        )?;
    }
    w.names("mani", "Moving buildings", Some("Entity\\MAni"))?;
    w.rows("mani", "Moving buildings", &MANI, 44, Some("mani"), false)?;
    w.r.take(256)?;
    w.rows("effects", "Effects", &EFFECT, 40, None, false)?;
    if episode8 {
        // SkipDynamicObjects: names, 76-byte records, 152-byte pairs.
        let n = w.n()?;
        let first = w.r.at;
        w.r.take(n * 256)?;
        w.map.doors = (0..n).map(|i| first + i * 256).collect();
        for width in [76, 152] {
            let n = w.n()?;
            w.r.take(n * width)?;
        }
    } else {
        w.r.take(12)?;
    }
    w.names("objects", "Objects", Some("Entity\\Object"))?;
    w.rows("objects", "Objects", &OBJECT, 40, Some("objects"), true)?;
    w.names("music", "Music", None)?;
    w.rows("music", "Music zones", &MUSIC, 36, Some("music"), false)?;
    w.names("sounds", "Sounds", None)?;
    let count_at = w.r.at;
    let rows = w.counted(24, 4)?;
    w.push(
        "soundZones",
        "Sound zones",
        &SOUND_ZONE,
        count_at,
        rows,
        None,
        false,
    );
    w.rows("sounds", "Sound spots", &SOUND, 20, Some("sounds"), false)?;
    let n = w.n()?;
    w.r.take(n * 28)?;
    w.rows("portals", "Portals", &PORTAL, 556, None, false)?;
    // A total, then groups of a count and that many records (`spawn_records` of `world.rs`).
    let count_at = w.r.at;
    let total = w.n()?;
    let mut rows = Vec::with_capacity(total);
    while rows.len() < total {
        let group = w.r.u32()?;
        if group as i32 <= 0 {
            continue;
        }
        for _ in 0..group {
            rows.push(w.r.at);
            w.r.take(36)?;
        }
    }
    w.push(
        "spawns",
        "Spawn records",
        &SPAWN,
        count_at,
        rows,
        None,
        false,
    );
    w.rows("areas", "Named areas", &AREA, 548, None, false)?;
    // NPCs: the header counts the NPCs and their patrol points together.
    let count_at = w.r.at;
    let mut remaining = w.n()?;
    let mut rows = Vec::new();
    while remaining > 0 {
        rows.push(w.r.at);
        w.r.take(24)?;
        let patrol = w.n()?;
        w.r.take(patrol * 12)?;
        remaining = remaining.saturating_sub(patrol + 1);
    }
    w.push("npcs", "NPCs", &NPC, count_at, rows, None, false);
    super::atmosphere::world_tail(&mut w.map, &mut w.r, field)?;
    Ok(w.map)
}
