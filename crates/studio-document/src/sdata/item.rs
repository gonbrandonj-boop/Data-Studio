//! `Item\item.SData`: a group count (its low
//! byte is used), then per group a record count and the records: two dword-length texts (name, description) and a
//! fixed record of 134 bytes (Episode 6.4) or 81 (Episode 5.4, tried when 134 does not walk the whole table, as the
//! client's `EP54_ITEM_TABLE` modification does). An item is found by position: key = group << 8 | (index + 1), for
//! the first 255 records of a group whose type and id bytes are not both 0.

use super::fields::{
    Slot, bytes_of, copy, count, cut, differing, encode_lossy, fill, get, int, int_of, is_set,
    list, new_row, object_of, put_text, set, set_int, set_list, store, stored_text, tables_of,
};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::text::CodePage;
use std::collections::HashSet;

pub const EP64_RECORD: usize = 134;
pub const EP54_RECORD: usize = 81;

/// The fields `ApplyEp64ItemRecord` reads from the 134-byte record. `record18` comes before `stroke`, which shares its
/// first byte, so a written `stroke` wins that byte.
pub const EP64_SLOTS: &[(&str, Slot)] = &[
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
    ("record20", int(26, 4)),
    ("word24", int(30, 2)),
    ("record26", int(32, 1)),
    ("record27", int(33, 1)),
    ("attack_range", int(34, 2)),
    ("record2a", int(36, 1)),
    ("special", int(38, 1)),
    ("slots", int(39, 1)),
    ("quality", int(40, 2)),
    ("restore", list(50, 2, 3, 2)),
    ("record4c", int(70, 4)),
    ("record50", int(74, 4)),
    ("record54", int(78, 2)),
    ("stack_maximum", int(83, 1)),
    ("record5c", int(84, 4)),
    ("record69", int(97, 1)),
];

/// The item fields item.SData does not hold (ItemAddOptionData.xml's value, Episode 8's cast time).
pub const NOT_IN_SDATA: &[&str] = &["record_a8", "cast_time"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRecord {
    /// Name and description as stored (with any NUL and bytes after it).
    pub texts: [Vec<u8>; 2],
    pub fixed: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemFile {
    /// The fixed record length: [`EP64_RECORD`] or [`EP54_RECORD`].
    pub record: usize,
    pub groups: Vec<Vec<ItemRecord>>,
}

impl ItemFile {
    /// Reads a plain body: as Episode 6.4, else as Episode 5.4; refused (with the 6.4 reason) when neither walks it.
    pub fn parse(plain: &[u8]) -> Result<Self> {
        Self::parse_as(plain, EP64_RECORD)
            .or_else(|e| Self::parse_as(plain, EP54_RECORD).map_err(|_| e))
    }

    fn parse_as(plain: &[u8], record: usize) -> Result<Self> {
        let mut r = ByteReader::new(plain, "item.SData");
        let groups = r.u32()? & 0xFF;
        let mut out = Vec::with_capacity(groups as usize);
        for _ in 0..groups {
            let n = count(&mut r, u32::MAX, record + 10)?;
            let mut list = Vec::with_capacity(n);
            for _ in 0..n {
                let mut text = || -> Result<Vec<u8>> {
                    let len = count(&mut r, 65_536, 1)?;
                    Ok(r.take(len)?.to_vec())
                };
                let texts = [text()?, text()?];
                list.push(ItemRecord {
                    texts,
                    fixed: r.take(record)?.to_vec(),
                });
            }
            out.push(list);
        }
        Ok(Self {
            record,
            groups: out,
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = (self.groups.len() as u32).to_le_bytes().to_vec();
        for group in &self.groups {
            out.extend_from_slice(&(group.len() as u32).to_le_bytes());
            for item in group {
                put_text(&mut out, &item.texts[0]);
                put_text(&mut out, &item.texts[1]);
                out.extend_from_slice(&item.fixed);
            }
        }
        out
    }

    /// Every record the client reads, with its key.
    pub fn keyed(&self) -> impl Iterator<Item = (u16, &ItemRecord)> {
        self.groups.iter().enumerate().flat_map(|(g, group)| {
            group
                .iter()
                .enumerate()
                .take(255)
                .filter(|(_, item)| item.fixed[0] != 0 || item.fixed[1] != 0)
                .map(move |(i, item)| ((((g + 1) << 8) | (i + 1)) as u16, item))
        })
    }

    pub fn at(&self, key: u16) -> Option<&ItemRecord> {
        let (g, i) = position(key)?;
        self.groups.get(g)?.get(i)
    }
}

/// (group index, record index) of a key; `None` for an id of 0 (no record has it).
pub fn position(key: u16) -> Option<(usize, usize)> {
    let (group, id) = (usize::from(key >> 8), usize::from(key & 0xFF));
    (group > 0 && id > 0).then(|| (group - 1, id - 1))
}

/// The table document's `ItemTable` of `file` (rows by key; texts cut at their first NUL; the
/// name also as text read in `page`, the client's code page). With `base` (an item table document), the fields item.SData
/// lacks come from its row of the same key.
pub fn to_doc(
    file: &ItemFile,
    schema: &Schema,
    base: Option<(&Schema, &Table)>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Table> {
    let item = object_of(schema, "Item")?;
    let base_rows: Vec<(u64, &Table)> = match base {
        Some((s, root)) => tables_of(s, root, "items")?
            .iter()
            .map(|row| Ok((int_of(s, row, "key")?, row)))
            .collect::<Result<_>>()?,
        None => Vec::new(),
    };
    let mut rows = Vec::new();
    let mut from_base = 0;
    for (key, record) in file.keyed() {
        let mut row = new_row(schema, item)?;
        set_int(schema, &mut row, "key", u64::from(key))?;
        let name = cut(&record.texts[0]);
        set(
            schema,
            &mut row,
            "name",
            Value::String(page.decode_lossy(name).into_bytes()),
        )?;
        set(schema, &mut row, "name_text", bytes(name))?;
        set(
            schema,
            &mut row,
            "description",
            bytes(cut(&record.texts[1])),
        )?;
        if file.record == EP64_RECORD {
            fill(schema, &mut row, &record.fixed, EP64_SLOTS)?;
            set(schema, &mut row, "fixed_record", bytes(&record.fixed))?;
        } else {
            // DecodeItemDefinitions' Episode 5.4 branch keeps four values and no fixed record.
            set_int(schema, &mut row, "model", u64::from(record.fixed[2]))?;
            set_int(schema, &mut row, "icon", u64::from(record.fixed[3]))?;
            set_int(
                schema,
                &mut row,
                "attack_range",
                u64::from(record.fixed[32]),
            )?;
            set_int(schema, &mut row, "record09", u64::from(record.fixed[1]))?;
            set_list(schema, &mut row, "jobs", &[0; 6])?;
            set_list(schema, &mut row, "restore", &[0; 3])?;
            set(schema, &mut row, "fixed_record", bytes(&[]))?;
        }
        if let Some((base_schema, _)) = base
            && let Some((_, b)) = base_rows.iter().find(|(k, _)| *k == u64::from(key))
        {
            copy(base_schema, b, schema, &mut row, NOT_IN_SDATA)?;
            from_base += 1;
        }
        rows.push(row);
    }
    if file.record == EP54_RECORD {
        notes.push(
            "item.SData is Episode 5.4 (81-byte records): its items keep only model, icon, attack range and id, as the \
             client reads them"
                .into(),
        );
    }
    not_in_sdata(
        notes,
        "item",
        NOT_IN_SDATA,
        base.is_some(),
        from_base,
        rows.len(),
    );
    let mut root = new_row(schema, object_of(schema, "ItemTable")?)?;
    set(
        schema,
        &mut root,
        "items",
        Value::Vector(Vector::Tables(rows)),
    )?;
    Ok(root)
}

pub fn bytes(b: &[u8]) -> Value {
    Value::Vector(Vector::Scalars {
        base: crate::fb::BaseType::UByte,
        bytes: b.to_vec(),
    })
}

/// The note on the fields of `table` the SData file lacks: taken from the base for `from_base` of `rows` rows, else 0.
pub fn not_in_sdata(
    notes: &mut Vec<String>,
    table: &str,
    fields: &[&str],
    base: bool,
    from_base: usize,
    rows: usize,
) {
    let list = fields.join(", ");
    if !base {
        notes.push(format!(
            "{list}: not held by the {table} SData, so 0 in every row (give a base item table to keep them)"
        ));
    } else if from_base < rows {
        notes.push(format!(
            "{list}: taken from the base for {from_base} of {rows} rows; the other {} have no row there and keep 0",
            rows - from_base
        ));
    }
}

/// Where the values a table does not keep can come from (`studio-tables`, `sdata::source`).
pub const SOURCE_OR_BASE: &str = " (they are in the client's sources folder: keep it beside the tables folder, or give the original SData as the base)";

/// In the note on values the SData has no place for.
pub const NO_PLACE: &str = "an SData has no place for";

/// The note on the rows that hold a value in `fields`, which the SData has no place for.
pub fn only_in_table<'a>(
    notes: &mut Vec<String>,
    schema: &Schema,
    what: &str,
    fields: &[&str],
    rows: impl IntoIterator<Item = &'a Table>,
) -> Result<()> {
    let mut lost = 0;
    for row in rows {
        for name in fields {
            if is_set(schema, row, name)? {
                lost += 1;
                break;
            }
        }
    }
    if lost > 0 {
        notes.push(format!(
            "{lost} {what} have a value {NO_PLACE} ({}), so it is left out (give this table as the base \
             when you convert back)",
            fields.join(", ")
        ));
    }
    Ok(())
}

/// item.SData for the table document `root`: Episode 6.4 records, every key at its position. A row's fixed record is its
/// stored `fixed_record`, else the base file's record of that key, else zeros; the named fields are then written over
/// it, so an edited field wins. With `base` (a parsed item.SData, Episode 6.4) its records, texts and empty places are
/// kept, and a record the table document no longer has is emptied.
pub fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&ItemFile>,
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<ItemFile> {
    if let Some(b) = base
        && b.record != EP64_RECORD
    {
        return Err(FormatError::invalid(
            "the base item.SData is Episode 5.4; only an Episode 6.4 base can be used",
        ));
    }
    // A slot no item is in. Its texts are each the NUL alone, as every empty text of the clients' own files is
    // (Episodes 4, 5 and 6: no text of no bytes in any, `studio-tables` `sdata/tests/item_texts_real.rs`); the
    // reader, as the client's, counts on at least that much for every record ([`ItemFile::parse`]).
    let empty = || ItemRecord {
        texts: [vec![0], vec![0]],
        fixed: vec![0; EP64_RECORD],
    };
    let mut groups: Vec<Vec<ItemRecord>> = base.map(|b| b.groups.clone()).unwrap_or_default();
    let rows = tables_of(schema, root, "items")?;
    let keys = keys_of(schema, rows)?;
    let held: HashSet<u64> = keys.iter().copied().collect();
    only_in_table(notes, schema, "items", NOT_IN_SDATA, rows)?;
    let mut emptied = 0;
    if let Some(b) = base {
        for (key, _) in b.keyed() {
            if !held.contains(&u64::from(key))
                && let Some((g, i)) = position(key)
            {
                groups[g][i] = empty();
                emptied += 1;
            }
        }
    }
    let (mut changed, mut conflicts, mut no_record) = (Vec::new(), Vec::new(), 0);
    let mut names = Names::default();
    for (row, &key) in rows.iter().zip(&keys) {
        let key16 = u16::try_from(key)
            .map_err(|_| FormatError::invalid(format!("item key {key} is not 16-bit")))?;
        let (g, i) = position(key16)
            .ok_or_else(|| FormatError::invalid(format!("item key {key} has id 0")))?;
        let label = format!("{}:{}", key >> 8, key & 0xFF);
        let previous = base.and_then(|b| b.at(key16));
        let stored = bytes_of(schema, row, "fixed_record")?;
        let (mut fixed, had_record) = if stored.len() == EP64_RECORD {
            (stored, true)
        } else if let Some(p) = previous {
            (p.fixed.clone(), true)
        } else {
            no_record += 1;
            (vec![0; EP64_RECORD], false)
        };
        if had_record && !differing(schema, row, &fixed, EP64_SLOTS)?.is_empty() {
            changed.push(label.clone());
        }
        store(schema, row, &mut fixed, EP64_SLOTS)?;
        for name in differing(schema, row, &fixed, EP64_SLOTS)? {
            conflicts.push(format!("item {label} {name}"));
        }
        if fixed[0] == 0 && fixed[1] == 0 {
            // A record whose type and id bytes are both 0 is skipped by the client: its type byte is its group.
            fixed[0] = (g + 1) as u8;
        }
        let texts = names.texts(schema, row, page, previous, &label)?;
        if groups.len() <= g {
            groups.resize_with(g + 1, Vec::new);
        }
        if groups[g].len() <= i {
            groups[g].resize_with(i + 1, empty);
        }
        groups[g][i] = ItemRecord { texts, fixed };
    }
    if groups.len() > 255 {
        return Err(FormatError::invalid("item.SData holds at most 255 groups"));
    }
    if !changed.is_empty() {
        notes.push(format!(
            "{} items: a named field differs from the stored record; the named field was written ({})",
            changed.len(),
            sample(&changed)
        ));
    }
    if !conflicts.is_empty() {
        notes.push(format!(
            "stroke and record18 share byte 18 and disagree, so stroke was written: {}",
            sample(&conflicts)
        ));
    }
    if no_record > 0 {
        notes.push(format!(
            "{no_record} items have no stored record: bytes no named field covers are 0"
        ));
    }
    names.note(notes);
    if emptied > 0 {
        notes.push(format!(
            "{emptied} items of the base are not in the table document, so they were left out"
        ));
    }
    if get(schema, root, "items")?.is_none() {
        notes.push("the table document has no items".into());
    }
    Ok(ItemFile {
        record: EP64_RECORD,
        groups,
    })
}

/// The rows' keys, each there once.
pub fn keys_of(schema: &Schema, rows: &[Table]) -> Result<Vec<u64>> {
    let keys: Vec<u64> = rows
        .iter()
        .map(|r| int_of(schema, r, "key"))
        .collect::<Result<_>>()?;
    let mut held = HashSet::new();
    if let Some(key) = keys.iter().find(|&&k| !held.insert(k)) {
        return Err(FormatError::invalid(format!(
            "item {}:{} is there twice",
            key >> 8,
            key & 0xFF
        )));
    }
    Ok(keys)
}

/// What became of the items' names.
#[derive(Default)]
pub struct Names {
    renamed: usize,
    lossy: usize,
    foreign: Vec<String>,
}

impl Names {
    /// The stored name and description of `row`. The name is written from `name` only when it was edited: it differs from
    /// name_text read in the code page and has a form in it. A name without one keeps name_text's bytes (written in another
    /// code page), unless there are none.
    pub fn texts(
        &mut self,
        schema: &Schema,
        row: &Table,
        page: CodePage,
        previous: Option<&ItemRecord>,
        label: &str,
    ) -> Result<[Vec<u8>; 2]> {
        let name_text = bytes_of(schema, row, "name_text")?;
        let name = String::from_utf8_lossy(&bytes_of(schema, row, "name")?).into_owned();
        let text0 = if page.decode_lossy(&name_text) == name {
            name_text
        } else {
            match page.encode_exact(&name) {
                Ok(encoded) => {
                    self.renamed += 1;
                    encoded
                }
                Err(_) if name_text.is_empty() => {
                    self.lossy += 1;
                    encode_lossy(page, &name).0
                }
                Err(_) => {
                    self.foreign.push(label.to_owned());
                    name_text
                }
            }
        };
        let was = |i: usize| previous.map(|p| p.texts[i].as_slice());
        // An empty text is its NUL alone, as the clients' files have it, never no bytes at all; but a text the
        // file itself holds with no bytes, and that was not edited, stays as the file has it. A slot that held no
        // record has no text of its own to keep: an item made there is written as any new one.
        let record = previous.filter(|p| p.fixed[0] != 0 || p.fixed[1] != 0);
        let nul_alone = |i: usize, text: Vec<u8>| match text.is_empty() {
            true if record.map(|p| p.texts[i].as_slice()) != Some(&[]) => vec![0],
            _ => text,
        };
        Ok([
            nul_alone(0, stored_text(&text0, was(0), cut)),
            nul_alone(
                1,
                stored_text(&bytes_of(schema, row, "description")?, was(1), cut),
            ),
        ])
    }

    pub fn note(&self, notes: &mut Vec<String>) {
        if self.renamed > 0 {
            notes.push(format!(
                "{} items: the name was edited, so it was written from name",
                self.renamed
            ));
        }
        if !self.foreign.is_empty() {
            notes.push(format!(
                "{} items: name has a character the code page lacks, so name_text was written ({})",
                self.foreign.len(),
                sample(&self.foreign)
            ));
        }
        if self.lossy > 0 {
            notes.push(format!(
                "{} items: a name character has no form in the code page and was written as ?",
                self.lossy
            ));
        }
    }
}

/// The first few entries of a list, and how many more.
pub fn sample(list: &[String]) -> String {
    let shown: Vec<&str> = list.iter().take(5).map(String::as_str).collect();
    match list.len() {
        n if n > 5 => format!("{} and {} more", shown.join(", "), n - 5),
        _ => shown.join(", "),
    }
}
