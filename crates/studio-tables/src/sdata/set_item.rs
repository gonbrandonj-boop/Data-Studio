//! `Item\SetItem.SData`: a record count (its low word is used), then per set an id
//! word, a dword-length name, 13 members of two words and 13 bonus texts. A bonus of no bytes, `0` or `0.0` is none.

use super::fields::{
    bytes_of, cut, exactly, int_of, new_row, object_of, put_text, set, set_bytes, set_int,
    set_structs, stored_text, structs_of, tables_of, take_text, word_count,
};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};

/// Members and bonuses per set.
pub const PARTS: usize = 13;
const MEMBER: [&str; 2] = ["first", "second"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetRecord {
    pub id: u16,
    /// The name as stored.
    pub name: Vec<u8>,
    pub members: [[u16; 2]; PARTS],
    /// The bonus texts as stored.
    pub bonuses: [Vec<u8>; PARTS],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetItemFile {
    pub sets: Vec<SetRecord>,
}

impl SetItemFile {
    /// Reads a plain body; refused when a record runs past the data (trailing bytes are ignored).
    pub fn parse(plain: &[u8]) -> Result<Self> {
        let mut r = ByteReader::new(plain, "SetItem.SData");
        let count = r.u32()? & 0xFFFF;
        let mut sets = Vec::new();
        for _ in 0..count {
            let (id, name) = (r.u16()?, take_text(&mut r)?);
            let mut members = [[0; 2]; PARTS];
            for member in &mut members {
                *member = [r.u16()?, r.u16()?];
            }
            let mut bonuses = [const { Vec::new() }; PARTS];
            for bonus in &mut bonuses {
                *bonus = take_text(&mut r)?;
            }
            sets.push(SetRecord {
                id,
                name,
                members,
                bonuses,
            });
        }
        Ok(Self { sets })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = word_count(self.sets.len())?.to_vec();
        for s in &self.sets {
            out.extend_from_slice(&s.id.to_le_bytes());
            put_text(&mut out, &s.name);
            for word in s.members.iter().flatten() {
                out.extend_from_slice(&word.to_le_bytes());
            }
            for bonus in &s.bonuses {
                put_text(&mut out, bonus);
            }
        }
        Ok(out)
    }
}

/// The bonus text as the client reads it.
pub(super) fn bonus_text(stored: &[u8]) -> Option<&[u8]> {
    let text = cut(stored);
    (!stored.is_empty() && text != b"0" && text != b"0.0").then_some(text)
}

/// The `SetItemTable` of `file`, which holds every field.
pub(crate) fn to_doc(file: &SetItemFile, schema: &Schema) -> Result<Table> {
    let set_item = object_of(schema, "SetItem")?;
    let set_bonus = object_of(schema, "SetBonus")?;
    let mut rows = Vec::with_capacity(file.sets.len());
    for s in &file.sets {
        let mut row = new_row(schema, set_item)?;
        set_int(schema, &mut row, "id", u64::from(s.id))?;
        set_bytes(schema, &mut row, "name", cut(&s.name))?;
        let members = s.members.map(|m| m.map(u64::from));
        set_structs(schema, &mut row, "members", MEMBER, &members)?;
        let mut bonuses = Vec::with_capacity(PARTS);
        for stored in &s.bonuses {
            let text = bonus_text(stored);
            let mut bonus = new_row(schema, set_bonus)?;
            set_int(schema, &mut bonus, "present", u64::from(text.is_some()))?;
            set_bytes(schema, &mut bonus, "text", text.unwrap_or_default())?;
            bonuses.push(bonus);
        }
        let bonuses = Value::Vector(Vector::Tables(bonuses));
        set(schema, &mut row, "bonuses", bonuses)?;
        rows.push(row);
    }
    let mut root = new_row(schema, object_of(schema, "SetItemTable")?)?;
    set(
        schema,
        &mut root,
        "sets",
        Value::Vector(Vector::Tables(rows)),
    )?;
    Ok(root)
}

/// SetItem.SData for the table document `root`. A text the base reads the same at its row keeps its stored bytes.
/// Refused: a bonus whose text is `0` or `0.0`, which the client reads as no bonus, and a text at a place that is
/// switched off, which no file keeps.
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    base: Option<&SetItemFile>,
) -> Result<SetItemFile> {
    let mut sets = Vec::new();
    for (i, row) in tables_of(schema, root, "sets")?.iter().enumerate() {
        let previous = base.and_then(|b| b.sets.get(i));
        let held = structs_of(schema, row, "members", MEMBER)?;
        exactly("members", held.len(), PARTS)?;
        let mut members = [[0; 2]; PARTS];
        for (member, value) in members.iter_mut().zip(held) {
            *member = value.map(|v| v as u16);
        }
        let held = tables_of(schema, row, "bonuses")?;
        exactly("bonuses", held.len(), PARTS)?;
        let mut bonuses = [const { Vec::new() }; PARTS];
        for (b, bonus) in held.iter().enumerate() {
            let text = bytes_of(schema, bonus, "text")?;
            let on = int_of(schema, bonus, "present")? != 0;
            // The file keeps no text of a place that is off: said here, in the words of the switch, before the
            // check of what a file can hold names the text alone.
            if !on && !text.is_empty() {
                return Err(FormatError::invalid(format!(
                    "set row {i}, bonus {}: it is switched off (present), but it has the text \"{}\", which the file \
                     would not keep: switch the bonus on, or empty its text. Nothing was saved",
                    b + 1,
                    String::from_utf8_lossy(&text)
                )));
            }
            let text = on.then_some(text.as_slice());
            bonuses[b] = match (previous.map(|p| &p.bonuses[b]), text) {
                (Some(stored), _) if bonus_text(stored) == text => stored.clone(),
                (_, Some(t)) => [t, &[0]].concat(),
                (_, None) => Vec::new(),
            };
            if bonus_text(&bonuses[b]) != text {
                // Only a bonus switched on can come here: its text is one the client takes for an empty place.
                return Err(FormatError::invalid(format!(
                    "set row {i}, bonus {}: it is switched on (present), but its text is \"{}\", which the client \
                     reads as no bonus: type the bonus's text, or switch it off. Nothing was saved",
                    b + 1,
                    String::from_utf8_lossy(text.unwrap_or_default())
                )));
            }
        }
        let name = bytes_of(schema, row, "name")?;
        sets.push(SetRecord {
            id: int_of(schema, row, "id")? as u16,
            name: stored_text(&name, previous.map(|p| p.name.as_slice()), cut),
            members,
            bonuses,
        });
    }
    Ok(SetItemFile { sets })
}
