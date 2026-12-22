//! The two tables whose records have no text. `Item\DualLayerClothes.SData`: a record count (its low word is used),
//! then 14-byte records. `Npc\GuildHouse.SData`: three numbers, 36 service levels of 15 bytes and 24 NPC ids, 648
//! bytes, as the public Parsec library reads the file (github.com/matigramirez/Parsec, src/Parsec/Shaiya/GuildHouse);
//! a shorter file, of which the game keeps its built-in values past the end, is kept whole as its bytes.

use super::fields::{
    Slot, bytes_of, exactly, fill, int, list, new_row, object_of, set, set_bytes, store, tables_of,
    word_count,
};
use crate::binary::ByteReader;
use crate::error::Result;
use crate::fb::{Schema, Table, Value, Vector};

const RECORD: usize = 14;
const SLOTS: &[(&str, Slot)] = &[("index", int(0, 2)), ("parts", list(2, 2, 6, 2))];

/// How much of a plain body the records take.
pub(crate) fn clothes_length(plain: &[u8]) -> Result<usize> {
    let mut r = ByteReader::new(plain, "DualLayerClothes.SData");
    Ok(4 + (r.u32()? & 0xFFFF) as usize * RECORD)
}

/// The `DualLayerClothesTable` of a plain body, which holds every field.
pub(crate) fn clothes_to_doc(plain: &[u8], schema: &Schema) -> Result<Table> {
    let mut r = ByteReader::new(plain, "DualLayerClothes.SData");
    let count = (r.u32()? & 0xFFFF) as usize;
    let record = object_of(schema, "DualLayerClothes")?;
    let mut rows = Vec::with_capacity(count);
    for raw in r.take(count * RECORD)?.as_chunks::<RECORD>().0 {
        let mut row = new_row(schema, record)?;
        fill(schema, &mut row, raw, SLOTS)?;
        rows.push(row);
    }
    let table = object_of(schema, "DualLayerClothesTable")?;
    let mut root = new_row(schema, table)?;
    let rows = Value::Vector(Vector::Tables(rows));
    set(schema, &mut root, "records", rows)?;
    Ok(root)
}

/// DualLayerClothes.SData for the table document `root`.
pub(crate) fn clothes_from_doc(schema: &Schema, root: &Table) -> Result<Vec<u8>> {
    let rows = tables_of(schema, root, "records")?;
    let mut out = word_count(rows.len())?.to_vec();
    for row in rows {
        let mut raw = [0; RECORD];
        store(schema, row, &mut raw, SLOTS)?;
        out.extend_from_slice(&raw);
    }
    Ok(out)
}

/// One list of a full GuildHouse.SData: its field, its rows' table, where it begins, a row's bytes, how many rows
/// and a row's fields.
type GuildList = (
    &'static str,
    &'static str,
    usize,
    usize,
    usize,
    &'static [(&'static str, Slot)],
);

const GUILD_LISTS: [GuildList; 3] = [
    (
        "prices",
        "GuildHousePrices",
        0,
        12,
        1,
        &[
            ("unknown", int(0, 4)),
            ("house_price", int(4, 4)),
            ("service_price", int(8, 4)),
        ],
    ),
    (
        "services",
        "GuildHouseService",
        12,
        15,
        36,
        &[
            ("price_rate", int(0, 1)),
            ("level", int(1, 1)),
            ("mix_percent", int(2, 1)),
            ("mix_decrease", int(3, 1)),
            ("min_rank", int(4, 1)),
            ("icon", int(5, 2)),
            ("text", int(7, 2)),
            ("upgrade_price", int(9, 2)),
            ("service_price", int(11, 2)),
            ("kind", int(13, 1)),
            ("group", int(14, 1)),
        ],
    ),
    ("npcs", "GuildHouseNpc", 552, 4, 24, &[("npc", int(0, 4))]),
];
/// The bytes of a full GuildHouse.SData.
pub(crate) const GUILD_FULL: usize = 648;

/// Whether the layout keeps the file as its bytes alone, as a game's own layout may: the built-in one has its fields.
fn guild_as_bytes(schema: &Schema, table: usize) -> Result<bool> {
    Ok(schema.object(table)?.field_index("bytes").is_some())
}

/// The `GuildHouseTable` of GuildHouse.SData's bytes: every field of a full file, with the bytes after them in `rest`.
/// A shorter file is `rest` alone, with every list empty: the game reads it field by field and keeps its built-in
/// values past the end, which are not known here, so nothing of it is shown as a number it may not be.
pub(crate) fn guild_to_doc(file: &[u8], schema: &Schema) -> Result<Table> {
    let table = object_of(schema, "GuildHouseTable")?;
    let mut root = new_row(schema, table)?;
    if guild_as_bytes(schema, table)? {
        set_bytes(schema, &mut root, "bytes", file)?;
        return Ok(root);
    }
    let (full, rest) = file.split_at_checked(GUILD_FULL).unzip();
    for (list, record, at, size, count, slots) in GUILD_LISTS {
        let record = object_of(schema, record)?;
        let mut rows = Vec::new();
        for raw in full
            .iter()
            .flat_map(|f| f[at..at + size * count].chunks_exact(size))
        {
            let mut row = new_row(schema, record)?;
            fill(schema, &mut row, raw, slots)?;
            rows.push(row);
        }
        // Empty and there, not absent: the window opens each list.
        set(schema, &mut root, list, Value::Vector(Vector::Tables(rows)))?;
    }
    set_bytes(schema, &mut root, "rest", rest.unwrap_or(file))?;
    Ok(root)
}

/// GuildHouse.SData's bytes: every list of a full file whole, then `rest`; `rest` alone when no list has a row (a
/// shorter file, as it was read). Refused: a list of another length, which would move every field after it.
pub(crate) fn guild_from_doc(schema: &Schema, root: &Table) -> Result<Vec<u8>> {
    if guild_as_bytes(schema, root.object)? {
        return bytes_of(schema, root, "bytes");
    }
    let rest = bytes_of(schema, root, "rest")?;
    let mut lists = Vec::with_capacity(GUILD_LISTS.len());
    for (list, ..) in GUILD_LISTS {
        lists.push(tables_of(schema, root, list)?);
    }
    if lists.iter().all(|rows| rows.is_empty()) {
        return Ok(rest);
    }
    let mut out = vec![0; GUILD_FULL];
    for ((list, _, at, size, count, slots), rows) in GUILD_LISTS.into_iter().zip(lists) {
        exactly(list, rows.len(), count)?;
        for (row, raw) in rows
            .iter()
            .zip(out[at..at + size * count].chunks_exact_mut(size))
        {
            store(schema, row, raw, slots)?;
        }
    }
    out.extend_from_slice(&rest);
    Ok(out)
}
