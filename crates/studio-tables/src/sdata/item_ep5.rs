//! Episode 4's and 5's `Item\Item.SData`: records of 81 bytes, opened with every field the
//! 134-byte record of Episode 6.4 names ([`item::EP64_SLOTS`]), at its place in the shorter record, and saved back
//! into the same bytes.
//!
//! The places were found on the real clients: bytes 0 to 27 are in place, 28 to 32 two bytes earlier and 33 to 79
//! three bytes earlier, and byte 80 is Episode 6's byte 83. Of the 16,949 keys Episode 5 and Episode 6 share, 15,407
//! have the same name and 14,069 agree on all 81 bytes at those places; for every byte that varies, its place is the
//! Episode 6 byte that agrees most. So `record20` keeps 2 bytes here (Episode 6's bytes 28-29 have no place) and
//! `attack_range` 1 (byte 35 has none), and `record5c` and `record69` (bytes 84 to 133) have no place at all.
//! shStudio's Episode 5 item object agrees where it was read: model, icon and the six job flags at record bytes 2, 3
//! and 7 to 12.
//!
//! The row's `fixed_record` holds the 81 bytes at those places in Episode 6's 134 ([`widened`]), so every byte travels
//! with its item when its key changes or it is copied, as Episode 6's do; the session keeps the bytes that repeat
//! the key (0, 1, 14 and 15, as in every item of the clients) in step with it. The bytes no field names (34, 39 to 46,
//! 53 to 66, 77 to 79) are where Episode 6's record columns read them: element, attack, defense, STR to LUC, speed,
//! absorption and the set.

use std::collections::{HashMap, HashSet};

use super::ITEM;
use super::fields::{
    Slot, bytes_of, fill, int, int_of, list, list_of, set, store, tables_mut, tables_of,
};
use super::item::{self, EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord, Names, keys_of, position};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::tables::item_record::{RECORD, STATS};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, TableDocument};

/// Where an 81-byte record keeps each field of [`item::EP64_SLOTS`]. As there, `record18` comes before `stroke`,
/// which shares its first byte.
pub(crate) const SLOTS: &[(&str, Slot)] = &[
    ("record09", int(1, 1)),
    ("model", int(2, 1)),
    ("icon", int(3, 1)),
    ("required_level", int(4, 2)),
    ("family", int(6, 1)),
    ("jobs", list(7, 1, 6, 1)),
    ("mode", int(13, 1)),
    ("record08", int(15, 1)),
    ("record16", int(16, 2)),
    ("record18", int(18, 2)),
    ("stroke", int(18, 1)),
    ("weapon_effect", int(20, 2)),
    ("record1c", int(22, 2)),
    ("record1e", int(24, 2)),
    ("record20", int(26, 2)),
    ("word24", int(28, 2)),
    ("record26", int(30, 1)),
    ("record27", int(31, 1)),
    ("attack_range", int(32, 1)),
    ("record2a", int(33, 1)),
    ("special", int(35, 1)),
    ("slots", int(36, 1)),
    ("quality", int(37, 2)),
    ("restore", list(47, 2, 3, 2)),
    ("record4c", int(67, 4)),
    ("record50", int(71, 4)),
    ("record54", int(75, 2)),
    ("stack_maximum", int(80, 1)),
];

/// The item table of `file`, an Episode 5.4 one, in `layout`: [`item::to_doc`]'s rows (keys, names and
/// descriptions) with every field of [`SLOTS`] read from its place, and the record [`widened`]. A conversion
/// (`sdata::to_doc`) still gives the four values the table keeps, and no record.
pub(super) fn open(
    file: &ItemFile,
    layout: u32,
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<Vec<u8>> {
    let schema = layouts.get(layout)?;
    let mut root = item::to_doc(file, &schema, None, page, &mut Vec::new())?;
    let rows = tables_mut(&schema, &mut root, "items")?;
    for (row, (_, record)) in rows.iter_mut().zip(file.keyed()) {
        fill(&schema, row, &record.fixed, SLOTS)?;
        set(&schema, row, RECORD, item::bytes(&widened(&record.fixed)))?;
    }
    TableDocument::from_root(ITEM, layout, layouts, root)?.encode_verified(layouts)
}

/// The Episode 5.4 file `base` with the items of `doc`, a table opened from it: each item's record is its row's
/// [`narrowed`] with [`SLOTS`] written over it, at the place of its key; a place no row holds any more is emptied.
/// Refused: a value wider than its place, and a record byte with no place ([`narrowed`]).
pub(super) fn write(
    doc: &TableDocument,
    base: &ItemFile,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<ItemFile> {
    let schema = &*doc.schema;
    let rows = tables_of(schema, &doc.root, "items")?;
    let keys = keys_of(schema, rows)?;
    let held: HashSet<u64> = keys.iter().copied().collect();
    // An empty text is a lone NUL, as in every client's file (`sdata/tests/item_texts_real.rs`), whatever this file's
    // own texts are: the reader counts on the NUL of every text, and a slot written without it can make the last
    // type's records too few bytes to be read again.
    let blank = vec![0u8];
    let empty = || ItemRecord {
        texts: [blank.clone(), blank.clone()],
        fixed: vec![0; EP54_RECORD],
    };
    let mut file = base.clone();
    for (key, _) in base.keyed().filter(|(k, _)| !held.contains(&u64::from(*k))) {
        if let Some((g, i)) = position(key) {
            file.groups[g][i] = empty();
        }
    }
    let was: HashMap<u16, &ItemRecord> = base.keyed().collect();
    let mut names = Names::default();
    for (row, &key) in rows.iter().zip(&keys) {
        let label = format!("{}:{}", key >> 8, key & 0xFF);
        let key = u16::try_from(key).ok();
        let (g, i) = key.and_then(position).ok_or_else(|| {
            FormatError::invalid(format!(
                "item {label}: an item's key is its group and its id, each 1 to 255"
            ))
        })?;
        fits(schema, row, &label)?;
        let fixed = record_of(schema, row, g, &label)?;
        // The stored texts at the key are kept when they read the same (every text of the clients ends in one NUL);
        // an empty one written anew is its NUL alone (`Names::texts`).
        let previous = key.and_then(|k| was.get(&k).copied());
        let texts = names.texts(schema, row, page, previous, &label)?;
        if file.groups.len() <= g {
            file.groups.resize_with(g + 1, Vec::new);
        }
        if file.groups[g].len() <= i {
            file.groups[g].resize_with(i + 1, empty);
        }
        file.groups[g][i] = ItemRecord { texts, fixed };
    }
    names.note(notes);
    Ok(file)
}

/// The 81 bytes of `row`, an item of group `g` (0-based): its record [`narrowed`] with [`SLOTS`] written over it.
fn record_of(schema: &Schema, row: &Table, g: usize, label: &str) -> Result<Vec<u8>> {
    let record = bytes_of(schema, row, RECORD)?;
    let mut fixed = narrowed(&record, label)?;
    store(schema, row, &mut fixed, SLOTS)?;
    // Every item of the real Episode 4 and 5 clients has its group as its type byte, repeated at byte 14 (the
    // session keeps both for a row with a record); one whose type and id bytes are both 0 is skipped by the client.
    if record.is_empty() {
        (fixed[0], fixed[14]) = ((g + 1) as u8, (g + 1) as u8);
    } else if fixed[0] == 0 && fixed[1] == 0 {
        fixed[0] = (g + 1) as u8;
    }
    Ok(fixed)
}

/// `doc` with the record each row that has none is written with ([`record_of`], [`widened`]), so the save's reading
/// again compares like with like; `None` when every row has one.
pub(super) fn with_records(doc: &TableDocument) -> Result<Option<TableDocument>> {
    let schema = &*doc.schema;
    let rows = tables_of(schema, &doc.root, "items")?;
    let keys = keys_of(schema, rows)?;
    let mut bare = Vec::new();
    for (at, (row, &key)) in rows.iter().zip(&keys).enumerate() {
        let group = u16::try_from(key).ok().and_then(position).map(|(g, _)| g);
        if let (Some(g), true) = (group, bytes_of(schema, row, RECORD)?.is_empty()) {
            bare.push((at, widened(&record_of(schema, row, g, "")?)));
        }
    }
    if bare.is_empty() {
        return Ok(None);
    }
    let mut filled = doc.clone();
    let rows = tables_mut(schema, &mut filled.root, "items")?;
    for (at, record) in bare {
        set(schema, &mut rows[at], RECORD, item::bytes(&record))?;
    }
    Ok(Some(filled))
}

/// Where byte `at` of an 81-byte record sits in Episode 6.4's 134 (the places in the module's words).
pub(super) const fn wide(at: usize) -> usize {
    match at {
        0..=27 => at,
        28..=32 => at + 2,
        33..=79 => at + 3,
        _ => 83,
    }
}

/// The 81 bytes at their places in Episode 6.4's 134: the row's `fixed_record`. Its 53 other bytes are 0.
fn widened(fixed: &[u8]) -> Vec<u8> {
    let mut record = vec![0; EP64_RECORD];
    for (at, &byte) in fixed.iter().enumerate() {
        record[wide(at)] = byte;
    }
    record
}

/// The row's record `record` back in 81 bytes; zeros for a row with none (one added to a file with no item, or
/// imported). Refused when it is another length, or a byte with no place in 81 is not 0 (a mount's or a wing's, past
/// byte 83): it would be lost.
fn narrowed(record: &[u8], label: &str) -> Result<Vec<u8>> {
    if record.is_empty() {
        return Ok(vec![0; EP54_RECORD]);
    }
    if record.len() != EP64_RECORD {
        return Err(FormatError::invalid(format!(
            "item {label}: its record ({RECORD}) has {} bytes, not the 134 its 81 are kept in, so nothing was saved",
            record.len()
        )));
    }
    let fixed: Vec<u8> = (0..EP54_RECORD).map(|at| record[wide(at)]).collect();
    let back = widened(&fixed);
    if let Some(at) = (0..EP64_RECORD).find(|&at| back[at] != record[at]) {
        // A value the grid has a column for is told by that column's name: that is where it is set back to 0.
        let held = match STATS.iter().find(|s| s.range().contains(&at)) {
            Some(column) => format!(
                "{} is not 0 (byte {at} of its record is {})",
                column.name, record[at]
            ),
            None => format!("byte {at} of its record ({RECORD}) is {}", record[at]),
        };
        return Err(FormatError::invalid(format!(
            "item {label}: {held}, and an Episode 5.4 record has no place for it, so nothing was saved"
        )));
    }
    Ok(fixed)
}

/// Refuses a value of `row` wider than its place in an 81-byte record (`attack_range` has 1 byte, `record20` 2), and
/// one of a field with no place in it (`record5c`, `record69`).
fn fits(schema: &Schema, row: &Table, label: &str) -> Result<()> {
    let placed = |name: &str| SLOTS.iter().any(|(n, _)| *n == name);
    for &(name, slot) in item::EP64_SLOTS.iter().filter(|(n, _)| !placed(n)) {
        let values = match slot {
            Slot::Int { .. } => vec![int_of(schema, row, name)?],
            Slot::List { .. } => list_of(schema, row, name)?,
        };
        if let Some(value) = values.into_iter().find(|&v| v != 0) {
            return Err(FormatError::invalid(format!(
                "item {label}: {name} is {value}, and an Episode 5.4 record has no place for it, so nothing was saved"
            )));
        }
    }
    for &(name, slot) in SLOTS {
        let (values, width) = match slot {
            Slot::Int { width, .. } => (vec![int_of(schema, row, name)?], width),
            Slot::List { width, .. } => (list_of(schema, row, name)?, width),
        };
        let most = u64::MAX >> (64 - 8 * width);
        if let Some(value) = values.into_iter().find(|&v| v > most) {
            return Err(FormatError::invalid(format!(
                "item {label}: {name} is {value}, and an Episode 5.4 record holds at most {most} there, so nothing \
                 was saved"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
