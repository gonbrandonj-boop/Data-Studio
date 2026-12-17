//! The two tables whose records have no text. `Item\DualLayerClothes.SData`: a record count (its low word is used),
//! then 14-byte records. `Npc\GuildHouse.SData`: the table document keeps the file's own bytes.

use super::fields::{
    Slot, bytes_of, fill, int, list, new_row, object_of, set, set_bytes, store, tables_of,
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

/// The `GuildHouseTable` of GuildHouse.SData's bytes.
pub(crate) fn guild_to_doc(file: &[u8], schema: &Schema) -> Result<Table> {
    let mut root = new_row(schema, object_of(schema, "GuildHouseTable")?)?;
    set_bytes(schema, &mut root, "bytes", file)?;
    Ok(root)
}

/// GuildHouse.SData's bytes.
pub(crate) fn guild_from_doc(schema: &Schema, root: &Table) -> Result<Vec<u8>> {
    bytes_of(schema, root, "bytes")
}
