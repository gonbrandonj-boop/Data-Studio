//! Edits of an old client's `.wld` and `TacticsZone.zon` as bytes. Each edit writes
//! only the bytes of what it changes; every other byte stays as it was. A file is first read by the world reader
//! ([`super::world::read_wld`], [`super::zone`]), the client's own rules; the walk here only finds where each list, row
//! and name lies, by the same rules. Every edited file is read
//! again by that reader, and one the client would refuse is refused in the client's words, with nothing changed.
//!
//! Name lists keep their order: a name is changed in its slot, and a new one only goes after the last, which moves no
//! index (rows name their file by its index in their own list, and MANI rows a building
//! by its index in the first). Portals and named areas keep their count and order (the server uses the
//! index), as every other list but the placements, the objects and the NPCs does; a portal only goes after the last,
//! and only the last is taken out (`rows.rs`), so no index moves. NPCs change count ([`rows_npc`]): one goes only
//! after the last, and only the last is taken out, so every other index stays; the middle remove
//! ([`rows_npc::remove_npc_at`]) waits on a decision. An effect goes after the last and is taken out from anywhere
//! ([`added::remove_effect`]): the game makes a row's particle systems as it reads the row and keeps no row.

use super::world::read_wld;
use super::zone;
use crate::error::{FormatError, Result};
use crate::world::codec::{Object, Vec3};
use crate::world::scene::{PlacementOutcome, placement_basis, validate_asset_name};

/// Effects, music zones and sounds added after the last, and an effect taken out.
mod added;
/// Sound zones and named boxes added after the last, and taken out.
mod added_boxes;
/// A `.wld`'s sky and fog, and a `.env` timeline's records.
mod atmosphere;
/// Label files re-pointed when a named box is taken out.
pub mod box_labels;
/// A field's ground: boxes of heights and slots, places lifted with it, places added many at once.
pub mod ground;
mod heights;
pub mod layers;
mod layout;
pub mod proof;
mod replaced;
mod rows;
/// NPC append, whole-row append and remove-last. Its middle remove is not offered yet.
pub mod rows_npc;

pub use super::zone_write::MAXIMUM_TEXT as ZONE_TEXT;
pub use added::{ADDED_LISTS, add_row, remove_effect};
pub use added_boxes::{BOX_LISTS, ZONE_SOUNDS, add_named_box, add_sound_zone, remove_box};
pub use heights::{bmp_of, from_bmp, from_raw, heights, raw_of, set_heights};
use layout::walk;
pub use layout::{Column, Heights, Kind, List, Map, NameList, WATER, water_name};
pub use replaced::replace_file;
pub use rows::{PortalOwn, append_portal, remove_last_portal};

/// Which file, and for a `.wld` the environment rule it is read by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    World {
        episode8: bool,
    },
    Zones,
    /// An Episode 8 `.env` timeline.
    Env,
}

pub(super) fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

/// The client's reading of `bytes` as `form`: a refusal in its words.
pub fn check(form: Form, bytes: &[u8]) -> Result<()> {
    match form {
        Form::World { episode8 } => read_wld(bytes, episode8).map(|_| ()),
        Form::Zones => zone::read(bytes).map(|_| ()),
        Form::Env => super::world_extras::env(bytes).map(|_| ()),
    }
}

/// The rule a `.wld` is edited by: its client's, `episode8` (`None`: the client's episode is not known). The file
/// is never written by a rule its client does not use: when the client's own rule does not read it, it is refused in
/// the client's words, even when the other rule reads it. With the episode not known, the one rule that reads it;
/// both reading it, it is refused rather than one picked.
pub fn rule_for(bytes: &[u8], episode8: Option<bool>) -> Result<bool> {
    let rule = |e8: bool| match e8 {
        true => "Episode 8's",
        false => "Episodes 4 to 6's",
    };
    match episode8 {
        Some(e8) => read_wld(bytes, e8).map(|_| e8).map_err(|e| {
            refuse(format!(
                "The client reads this file by {} rule, which refuses it: {e}. The studio writes a .wld only by its \
                 client's own rule.",
                rule(e8)
            ))
        }),
        None => match (read_wld(bytes, false), read_wld(bytes, true)) {
            (Ok(_), Ok(_)) => Err(refuse(
                "This client's episode is not known, and the file reads by both Episodes 4 to 6's rule and Episode 8's: \
                 the studio does not pick one. Nothing was changed.",
            )),
            (Ok(_), Err(_)) => Ok(false),
            (Err(_), Ok(_)) => Ok(true),
            (Err(e), Err(_)) => Err(e),
        },
    }
}

/// Where everything of `bytes` lies, read as `form` (which must read it).
pub fn map(form: Form, bytes: &[u8]) -> Result<Map> {
    check(form, bytes)?;
    match form {
        Form::World { episode8 } => walk(bytes, episode8),
        Form::Zones => super::zone_write::walk(bytes),
        Form::Env => atmosphere::env(bytes),
    }
}

/// A value as it is shown: a number in its shortest form, or a text's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Number(String),
    Text(Vec<u8>),
}

fn word(bytes: &[u8], at: usize) -> [u8; 4] {
    [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
}

/// The bytes of a 256-byte text to its first NUL.
pub fn slot_text(bytes: &[u8], at: usize) -> &[u8] {
    let slot = &bytes[at..at + 256];
    &slot[..slot.iter().position(|&b| b == 0).unwrap_or(256)]
}

/// A row's value of `column`.
pub fn cell(bytes: &[u8], row: usize, column: &Column) -> Cell {
    let at = row + column.at;
    Cell::Number(match column.kind {
        Kind::U8 => bytes[at].to_string(),
        Kind::U16 => u16::from_le_bytes([bytes[at], bytes[at + 1]]).to_string(),
        Kind::U32 => u32::from_le_bytes(word(bytes, at)).to_string(),
        Kind::I32 => i32::from_le_bytes(word(bytes, at)).to_string(),
        Kind::F32 => f32::from_le_bytes(word(bytes, at)).to_string(),
        Kind::Text => return Cell::Text(slot_text(bytes, at).to_vec()),
        Kind::Tail => {
            let n = u32::from_le_bytes(word(bytes, at)) as usize;
            return Cell::Text(bytes[at + 4..at + 4 + n].to_vec());
        }
    })
}

/// The number `text` as `kind` stores it, or the studio's words for why not.
pub fn number(kind: Kind, text: &str) -> Result<Vec<u8>> {
    let text = text.trim();
    let whole = |low: i64, high: i64, what: &str| {
        let v: i64 = (text.parse().ok())
            .filter(|v| (low..=high).contains(v))
            .ok_or_else(|| {
                refuse(format!(
                    "{text:?} is not {what}: a whole number from {low} to {high}"
                ))
            })?;
        Ok::<_, FormatError>(v)
    };
    Ok(match kind {
        Kind::U8 => vec![whole(0, 255, "a byte")? as u8],
        Kind::U16 => (whole(0, 65_535, "a 16-bit number")? as u16)
            .to_le_bytes()
            .to_vec(),
        Kind::U32 => (whole(0, u32::MAX.into(), "a 32-bit number")? as u32)
            .to_le_bytes()
            .to_vec(),
        Kind::I32 => (whole(i32::MIN.into(), i32::MAX.into(), "a 32-bit number")? as i32)
            .to_le_bytes()
            .to_vec(),
        Kind::F32 => {
            let v: f32 = (text.parse().ok())
                .filter(|v: &f32| v.is_finite())
                .ok_or_else(|| refuse(format!("{text:?} is not a number")))?;
            v.to_le_bytes().to_vec()
        }
        Kind::Text | Kind::Tail => return Err(refuse("this value is a text")),
    })
}

/// A name the client takes into a 256-byte field: at most 255 bytes, no control character; and, for a name it reads
/// as a file (`file`), a relative path. Music and sound names are only checked as references.
pub fn check_name(name: &[u8], file: bool) -> Result<()> {
    if name.len() > 255 {
        return Err(refuse(format!(
            "A name holds at most 255 bytes; this one holds {}",
            name.len()
        )));
    }
    if name.iter().any(|&b| b < 32 || b == 127) {
        return Err(refuse("Control character in login reference"));
    }
    if !file {
        return Ok(());
    }
    if name.is_empty() {
        return Err(refuse(NO_MODEL));
    }
    validate_asset_name(name).map_err(|why| {
        refuse(format!(
            "Invalid source scene reference '{}': {why}",
            String::from_utf8_lossy(name)
        ))
    })
}

/// A 256-byte text field holding `text`: its bytes, then zeros.
fn slot(text: &[u8]) -> [u8; 256] {
    let mut out = [0u8; 256];
    out[..text.len()].copy_from_slice(text);
    out
}

/// What an edit sets a value to.
#[derive(Debug, Clone, Copy)]
pub enum Value<'a> {
    Number(&'a str),
    Text(&'a [u8]),
}

/// `edit` on a copy of `bytes`, kept only when the client still reads the result as `form`. `false`: nothing changed.
fn edited(
    form: Form,
    bytes: &mut Vec<u8>,
    edit: impl FnOnce(&mut Vec<u8>) -> Result<()>,
) -> Result<bool> {
    let mut copy = bytes.clone();
    edit(&mut copy)?;
    if copy == *bytes {
        return Ok(false);
    }
    check(form, &copy).map_err(|e| {
        refuse(format!(
            "The client would not read the file after this edit: {e}"
        ))
    })?;
    *bytes = copy;
    Ok(true)
}

fn row_of(list: &List, row: usize) -> Result<usize> {
    (list.rows.get(row).copied())
        .ok_or_else(|| refuse(format!("{} has no row {}", list.label, row + 1)))
}

/// Sets several values of row `row` of list `list` as one edit (a move or a turn in 3D): on one copy,
/// checked once as the edit leaves the row, so all of them or none. Only their bytes change; a value named twice is
/// refused.
pub fn set_cells(
    form: Form,
    bytes: &mut Vec<u8>,
    list: &str,
    row: usize,
    cells: &[(&str, Value<'_>)],
) -> Result<bool> {
    let map = map(form, bytes)?;
    let list = map.list(list)?;
    let at = row_of(list, row)?;
    let mut cols = Vec::with_capacity(cells.len());
    for (k, &(column, value)) in cells.iter().enumerate() {
        if cells[..k].iter().any(|&(c, _)| c == column) {
            return Err(refuse(format!("{column} is set twice in one edit")));
        }
        let col = (list.columns.iter().find(|c| c.key == column))
            .ok_or_else(|| refuse(format!("{} has no value {column}", list.label)))?;
        cols.push((col, value));
    }
    let names = list.names.map(|k| map.name_list(k)).transpose()?;
    // A value set to what it is changes nothing, and needs no copy of the file to say so.
    let same = |&(col, value): &(&Column, Value<'_>)| match (col.kind, value) {
        (Kind::Text, Value::Text(t)) => slot_text(bytes, at + col.at) == t,
        (Kind::Text | Kind::Tail, _) | (_, Value::Text(_)) => false,
        (kind, Value::Number(text)) => {
            number(kind, text).is_ok_and(|n| bytes[at + col.at..].starts_with(&n))
        }
    };
    if cols.iter().all(same) {
        return Ok(false);
    }
    edited(form, bytes, |b| {
        for &(col, value) in &cols {
            set_one(b, at, col, value)?;
        }
        let file = cols.iter().any(|(c, _)| c.key == "file");
        if let (Some(names), true) = (names, file && list.key.starts_with("place")) {
            // The scene loader's index check.
            if u32::from_le_bytes(word(b, at)) as usize >= names.slots.len() {
                return Err(refuse(format!(
                    "{LOAD}Login object reference outside name array"
                )));
            }
        }
        placed_check(list, b, at)
    })
}

/// Writes `value` into column `col` of the row at `at` of the copy `b`.
fn set_one(b: &mut Vec<u8>, at: usize, col: &Column, value: Value<'_>) -> Result<()> {
    match (col.kind, value) {
        (Kind::Text, Value::Text(t)) => {
            // A named area's name: the bytes to the first NUL, unchecked.
            if t.len() > 255 || t.contains(&0) {
                return Err(refuse("A name holds at most 255 bytes and no NUL"));
            }
            // The same name keeps its slot as it is, with whatever lies after its NUL.
            if slot_text(b, at + col.at) != t {
                b[at + col.at..at + col.at + 256].copy_from_slice(&slot(t));
            }
        }
        (Kind::Tail, Value::Text(t)) => super::zone_write::set_tail(b, at + col.at, t)?,
        (Kind::Text | Kind::Tail, Value::Number(_)) => {
            return Err(refuse(format!("{} is a text", col.label)));
        }
        (_, Value::Text(_)) => return Err(refuse(format!("{} is a number", col.label))),
        (kind, Value::Number(text)) => {
            let new = number(kind, text)?;
            b[at + col.at..at + col.at + new.len()].copy_from_slice(&new);
        }
    }
    Ok(())
}

/// The words before the scene loader's own, for what it throws on: the map fails to load.
const LOAD: &str = "The map would not load after this edit: ";

/// A placement row or object row whose basis the scene loader cannot make: it throws and the map does not load.
fn placed_check(list: &List, bytes: &[u8], at: usize) -> Result<()> {
    if !list.files {
        return Ok(());
    }
    let f = |k: usize| f32::from_le_bytes(word(bytes, at + 4 + k * 4));
    let v = |k: usize| Vec3 {
        x: f(k),
        y: f(k + 1),
        z: f(k + 2),
    };
    let placed = Object {
        position: v(0),
        forward: v(3),
        up: v(6),
    };
    match placement_basis(&placed) {
        PlacementOutcome::Throws => Err(refuse(format!("{LOAD}Degenerate login object placement"))),
        _ => Ok(()),
    }
}

/// A map's model that cannot be opened makes its loader give up the map, also when no place uses it, and an empty name
/// opens none: ps0032 0x68733A and its callers, EP4 0x592D4D (0x44383C), EP5 0x451E7B, EP6 0x450FC7.
const NO_MODEL: &str = "A model needs a file name: with an empty one the game does not load the map. Nothing was \
                        changed. To take a model out, use Take out.";

/// The model files a `.wld` names, each its folder in the client and its name, as the game opens them when it loads the
/// map: the seven lists, the moving buildings, the objects, Episode 8's doors and a dungeon's own `.dg`. The folders are
/// the game's (ps0032 0x659AC0, 0x86A46C-0x86A4F8; the same texts in EP4 to EP6).
pub fn model_files(bytes: &[u8], episode8: bool) -> Result<Vec<(&'static str, Vec<u8>)>> {
    let map = map(Form::World { episode8 }, bytes)?;
    let text = |&at: &usize| slot_text(bytes, at).to_vec();
    let mut out: Vec<_> = (map.names.iter())
        .filter_map(|l| l.folder.map(|folder| (folder, l)))
        .flat_map(|(folder, l)| l.slots.iter().map(move |at| (folder, text(at))))
        .collect();
    out.extend(map.doors.iter().map(|at| ("Entity\\Object", text(at))));
    if map.heights.is_none() {
        out.push(("World\\Dungeon", text(&4)));
    }
    Ok(out)
}

/// Each portal's faction, levels and 32-bit map, which every episode's game reads, by the rule the map was read
/// by (a file can read by both, with other portals); `None` for a file that rule does not read.
pub fn portals_own(bytes: &[u8], episode8: bool) -> Option<Vec<(PortalOwn, i32)>> {
    let map = map(Form::World { episode8 }, bytes).ok()?;
    let half = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
    let whole = |at: usize| i32::from_le_bytes(word(bytes, at));
    let of = |&at: &usize| {
        let own = PortalOwn {
            faction: whole(at + 532).into(),
            min_level: half(at + 536),
            max_level: half(at + 538),
        };
        (own, whole(at + 540))
    };
    Some(map.list("portals").ok()?.rows.iter().map(of).collect())
}

/// Changes name `at` of name list `names` to `name`, in its slot: the list keeps its length and order.
pub fn rename(
    episode8: bool,
    bytes: &mut Vec<u8>,
    names: &str,
    at: usize,
    name: &[u8],
) -> Result<bool> {
    let form = Form::World { episode8 };
    let map = map(form, bytes)?;
    let list = map.name_list(names)?;
    let slot_at = (list.slots.get(at).copied())
        .ok_or_else(|| refuse(format!("{} has no name {}", list.label, at + 1)))?;
    if slot_text(bytes, slot_at) == name {
        return Ok(false);
    }
    check_name(name, list.folder.is_some())?;
    edited(form, bytes, |b| {
        b[slot_at..slot_at + 256].copy_from_slice(&slot(name));
        Ok(())
    })
}

/// The client's limits on a placement list's names and on all placements.
const MAX_NAMES: usize = 10_000;
const MAX_PLACES: usize = 100_000;

/// Why a map that would hold `places` placements is refused: said with the number and the limit.
fn too_many_places(places: usize) -> FormatError {
    refuse(format!(
        "The map would hold {places} placements in its lists together: the most a map takes is {MAX_PLACES}"
    ))
}

fn put_u32(bytes: &mut [u8], at: usize, value: usize) -> Result<()> {
    let v = u32::try_from(value).map_err(|_| refuse("too many"))?;
    bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
    Ok(())
}

fn read_u32(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(word(bytes, at)) as usize
}

/// Adds a place of file `name` to list `list` (a placement list or the objects) at `place` (position, forward, up). A
/// name the list does not hold yet goes after its last name, so no other index moves. The file's index, and whether
/// its name was added.
pub fn add_place(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    name: &[u8],
    place: [f32; 9],
) -> Result<(usize, bool)> {
    let form = Form::World { episode8 };
    check_name(name, true)?;
    let before = map(form, bytes)?;
    let names = before.name_list(list)?;
    let rows = before.list(list)?;
    if !rows.files {
        return Err(refuse(format!("{} take no new file", rows.label)));
    }
    let found = (names.slots.iter()).position(|&s| slot_text(bytes, s).eq_ignore_ascii_case(name));
    if found.is_none() && names.slots.len() >= MAX_NAMES {
        return Err(refuse(format!(
            "{} holds the most names the client reads ({MAX_NAMES})",
            names.label
        )));
    }
    let places: usize = before
        .lists
        .iter()
        .filter(|l| l.key.starts_with("place"))
        .map(|l| l.rows.len())
        .sum();
    if rows.key.starts_with("place") && places >= MAX_PLACES {
        return Err(too_many_places(places + 1));
    }
    let index = found.unwrap_or(names.slots.len());
    // A new name's index must not be one a row the client passes over names: that row would then be shown.
    let names_index =
        |at: usize| (bytes.get(at..at + 4)).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let wakes = |at: usize| names_index(at).is_some_and(|m| usize::try_from(m) == Ok(index));
    if rows.key == "objects" && found.is_none() && rows.rows.iter().any(|&at| wakes(at)) {
        return Err(refuse(format!(
            "A row of {} that the client passes over names file {index}: a new file would get that number and the \
             client would show the row. Change that row's file in the Edit view first, or place a file the list has",
            rows.label
        )));
    }
    let (names_at, names_n) = (names.count_at, names.slots.len());
    let (rows_at, rows_n) = (rows.count_at, rows.rows.len());
    let mut row = Vec::with_capacity(40);
    row.extend_from_slice(
        &u32::try_from(index)
            .map_err(|_| refuse("too many"))?
            .to_le_bytes(),
    );
    for v in place {
        row.extend_from_slice(&v.to_le_bytes());
    }
    edited(form, bytes, |b| {
        // The row goes after the list's last row first: the names come before the rows, so their offsets stay.
        b.splice(rows_at + 4 + rows_n * 40..rows_at + 4 + rows_n * 40, row);
        put_u32(b, rows_at, rows_n + 1)?;
        if found.is_none() {
            b.splice(
                names_at + 4 + names_n * 256..names_at + 4 + names_n * 256,
                slot(name),
            );
            put_u32(b, names_at, names_n + 1)?;
        }
        let list = map(form, b)?;
        placed_check(
            list.list(rows.key)?,
            b,
            *list.list(rows.key)?.rows.last().unwrap_or(&0),
        )
    })?;
    Ok((index, found.is_none()))
}

/// Takes file `at` of list `list` out of the world with all its places (for a building, its moving buildings too). Its
/// name goes only when it is the list's last, so no other index moves; else it stays in its slot, unused. What was
/// taken, in words.
pub fn delete_file(episode8: bool, bytes: &mut Vec<u8>, list: &str, at: usize) -> Result<String> {
    let form = Form::World { episode8 };
    let before = map(form, bytes)?;
    let names = before.name_list(list)?;
    let rows = before.list(list)?;
    if !rows.files || at >= names.slots.len() {
        return Err(refuse(format!(
            "{} has no file {} to take out",
            names.label,
            at + 1
        )));
    }
    let shown = String::from_utf8_lossy(slot_text(bytes, names.slots[at])).into_owned();
    let last = at + 1 == names.slots.len();
    // Each list's rows that name the file, by its first word (a u32 index, or the object's or building's i32).
    let mut lists = vec![(rows, 40)];
    if list == "place0" {
        lists.push((before.list("mani")?, 44));
    }
    // The new counts, and the byte ranges cut: the name's slot when it is the last, and every row that names it.
    let mut counts = Vec::new();
    let mut cuts = Vec::new();
    let mut taken = Vec::new();
    for (l, width) in lists {
        let hits: Vec<usize> = (l.rows.iter().copied())
            .filter(|&r| read_u32(bytes, r) == at)
            .collect();
        counts.push((l.count_at, l.rows.len() - hits.len()));
        taken.push(hits.len());
        cuts.extend(hits.into_iter().map(|r| r..r + width));
    }
    if last {
        counts.push((names.count_at, names.slots.len() - 1));
        cuts.push(names.slots[at]..names.slots[at] + 256);
    }
    cuts.sort_by_key(|r| r.start);
    edited(form, bytes, |b| {
        // The counts first, where they are now; then what lies between the cuts is gathered in one pass. (Cutting row
        // by row moves the rest of the file each time: seconds for a file of tens of thousands of places.)
        for &(count_at, n) in &counts {
            put_u32(b, count_at, n)?;
        }
        let mut kept = Vec::with_capacity(b.len());
        let mut from = 0;
        for range in &cuts {
            if range.start < from || range.end > b.len() {
                return Err(refuse(
                    "The rows to take out do not lie apart in the file: nothing was taken out",
                ));
            }
            kept.extend_from_slice(&b[from..range.start]);
            from = range.end;
        }
        kept.extend_from_slice(&b[from..]);
        *b = kept;
        Ok(())
    })?;
    let (places, moving) = (taken[0], taken.get(1).copied().unwrap_or(0));
    let mut words = format!(
        "{shown}: {places} place{} taken out",
        if places == 1 { "" } else { "s" }
    );
    if moving > 0 {
        words.push_str(&format!(
            " and {moving} moving building{}",
            if moving == 1 { "" } else { "s" }
        ));
    }
    words.push_str(if last {
        ", and its name"
    } else {
        "; its name stays in its slot, unused, so no other file's number moves"
    });
    Ok(words)
}

/// Takes place `row` of list `list` (a placement list or the objects) out of the world. Its file's name stays, so no
/// index moves; the rows after it move up by one. Nothing names a placement or an object by its row.
pub fn remove_place(episode8: bool, bytes: &mut Vec<u8>, list: &str, row: usize) -> Result<()> {
    let form = Form::World { episode8 };
    let before = map(form, bytes)?;
    let rows = before.list(list)?;
    if !rows.files {
        return Err(refuse(format!("{} take no place out here", rows.label)));
    }
    let at = row_of(rows, row)?;
    let (count_at, n) = (rows.count_at, rows.rows.len());
    edited(form, bytes, |b| {
        put_u32(b, count_at, n - 1)?;
        b.drain(at..at + 40);
        Ok(())
    })?;
    Ok(())
}

#[cfg(test)]
mod added_boxes_real_tests;
#[cfg(test)]
mod added_boxes_tests;
#[cfg(test)]
mod added_tests;
#[cfg(test)]
mod box_labels_real_tests;
#[cfg(test)]
mod box_labels_tests;
#[cfg(test)]
mod effects_real_tests;
#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod proof_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod replaced_tests;
#[cfg(test)]
mod tests;

/// Sets the value `column` of row `row` of list `list` to `value`: only its bytes change.
#[cfg(test)]
pub fn set(
    form: Form,
    bytes: &mut Vec<u8>,
    list: &str,
    row: usize,
    column: &str,
    value: Value<'_>,
) -> Result<bool> {
    set_cells(form, bytes, list, row, &[(column, value)])
}
