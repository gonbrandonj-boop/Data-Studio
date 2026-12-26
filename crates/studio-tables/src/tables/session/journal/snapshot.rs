//! A snapshot of a table (the History of a table): every value it holds at one moment, as bytes its owner keeps in
//! a file, so that it is there after the studio was closed. Taking it back is **one change** of the table as it is
//! then: one Undo gives back what the table held before, and nothing is saved by it.
//!
//! The bytes: four that name the layout and its number, then two frames as a journal's ([`journal_frame`]: a length,
//! a CRC-32, the bytes): the [`SnapshotHead`] as JSON, and the table's values as a step's bytes (`code`). A file that
//! is not whole, whose sum is wrong, of another layout, or of another kind of table is refused whole: never a part of
//! it is put into a table. Every value read is checked against the table's own types first ([`shaped`]), as a
//! step brought back is.

use serde::{Deserialize, Serialize};

use super::super::{Edit, Session, refuse};
use super::{FRAME_HEAD, code, frame, hex, journal_frame, list_len, shaped};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Value};
use crate::tables::path::Step;

/// The layout of a snapshot's bytes. Bytes of another number are never read as this one.
pub const SNAPSHOT_VERSION: u32 = 1;
const MAGIC: &[u8; 4] = b"DSTS";

/// What a snapshot says of itself, before its values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotHead {
    /// What the user called it.
    pub name: String,
    /// The kind of table (`ITEM`, `SKIL`, …) and its layout: a snapshot is of those and no others.
    pub schema: String,
    pub layout: u32,
    /// What the table is called.
    pub table: String,
    /// The code page its texts were read in when it was taken.
    pub page: String,
    /// The SHA-256 of the file the table's save started from, in hex, when it has such a file (a table in another
    /// format than its file's): a snapshot is put back only onto a table whose save starts from the same one.
    pub base: Option<String>,
    /// The SHA-256 of the bytes the table's rows were read from, in hex, when its owner knows them. A table that keeps
    /// part of each row only in its file, by the row's place ([`rows_by_place`]), takes a snapshot back only while it
    /// is of the same bytes.
    pub of: Option<String>,
    /// How many unsaved changes the table held then.
    pub unsaved: usize,
    /// Taken by the studio itself, before it put another snapshot back.
    pub auto: bool,
    /// The studio that wrote it, and when, in milliseconds since 1970.
    pub studio: String,
    pub at: u64,
}

/// One list (or value) of the table's root that a snapshot holds otherwise than the table does now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotDiff {
    pub field: String,
    /// How many rows it has now and has in the snapshot; `None` for what is not a list.
    pub now: Option<usize>,
    pub then: Option<usize>,
}

fn no(what: impl std::fmt::Display) -> FormatError {
    FormatError::invalid(format!("the snapshot does not read: {what}"))
}

fn rows(schema: &Schema, value: Option<&Value>) -> Option<usize> {
    match value {
        Some(Value::Vector(list)) => list_len(schema, list).ok(),
        _ => None,
    }
}

/// The head of a snapshot's bytes, and the bytes of its values. Refused: bytes that are no snapshot, of another
/// layout, not whole, or with a wrong sum.
fn parts(bytes: &[u8]) -> Result<(SnapshotHead, &[u8])> {
    let rest = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| no("it is not a snapshot"))?;
    let (version, rest) = rest
        .split_at_checked(4)
        .ok_or_else(|| no("it ends early"))?;
    let version = u32::from_le_bytes(version.try_into().map_err(|_| no("it ends early"))?);
    if version != SNAPSHOT_VERSION {
        return Err(no(format!(
            "it is of layout {version}, and this studio reads {SNAPSHOT_VERSION}"
        )));
    }
    let (head, rest) = frame(rest).ok_or_else(|| no("its head is not whole"))?;
    let head: SnapshotHead =
        serde_json::from_slice(head).map_err(|e| no(format!("its head: {e}")))?;
    let (body, rest) = frame(rest).ok_or_else(|| no("its values are not whole"))?;
    if !rest.is_empty() {
        return Err(no("bytes follow its values"));
    }
    Ok((head, body))
}

/// What a snapshot's bytes say of themselves; its values are checked for being whole and are not read.
pub fn snapshot_head(bytes: &[u8]) -> Result<SnapshotHead> {
    parts(bytes).map(|(head, _)| head)
}

/// As many of a snapshot file's first bytes as [`snapshot_start`] needs at most.
pub const SNAPSHOT_START: usize = 64 * 1024;

/// What the first bytes of a snapshot's file say of it, and how long the whole file is by them: for a list, which
/// does not read the values. They are read and checked when the snapshot is looked at or put back.
pub fn snapshot_start(start: &[u8]) -> Result<(SnapshotHead, u64)> {
    let rest = start
        .strip_prefix(MAGIC)
        .ok_or_else(|| no("it is not a snapshot"))?;
    let (version, rest) = rest
        .split_at_checked(4)
        .ok_or_else(|| no("it ends early"))?;
    let version = u32::from_le_bytes(version.try_into().map_err(|_| no("it ends early"))?);
    if version != SNAPSHOT_VERSION {
        return Err(no(format!(
            "it is of layout {version}, and this studio reads {SNAPSHOT_VERSION}"
        )));
    }
    let (head, rest) = frame(rest).ok_or_else(|| no("its head is not whole"))?;
    let values = rest
        .first_chunk::<8>()
        .ok_or_else(|| no("its values are not whole"))?;
    let before = (start.len() - rest.len()) as u64;
    let whole = (before + FRAME_HEAD as u64).checked_add(u64::from_le_bytes(*values));
    let head: SnapshotHead =
        serde_json::from_slice(head).map_err(|e| no(format!("its head: {e}")))?;
    Ok((head, whole.ok_or_else(|| no("its values are not whole"))?))
}

/// Whether a table of this kind keeps part of each row only in its file, by the row's place: a `.MON`, `.ITM`,
/// `.MLT` or `.ALT` file and the cloak lists, whose save pairs each row that came from the file with the record at
/// its place ([`crate::tables::raw_file`]). Rows of one file put onto another would be paired with another row's.
pub fn rows_by_place(schema_id: &[u8; 4]) -> bool {
    matches!(
        schema_id,
        b"MON_" | b"ITM_" | b"MLT_" | b"ALT_" | b"CPRO" | b"CTEX" | b"EMBL"
    )
}

impl Session {
    fn base_sum(&self) -> Option<String> {
        let base = self.base.as_ref()?;
        Some(hex(&studio_base::crypto::sha256(&base.file)))
    }

    /// The table as it is now, as a snapshot's bytes. `name`: what the user calls it; `table`: what the table is
    /// called; `auto`: the studio takes it by itself; `of`: the SHA-256 of the bytes its rows were read from.
    pub fn snapshot(
        &self,
        name: String,
        table: String,
        auto: bool,
        studio: String,
        at: u64,
        of: Option<&[u8; 32]>,
    ) -> Result<Vec<u8>> {
        let head = SnapshotHead {
            name,
            schema: crate::table_kind::fourcc_text(&self.doc.schema_id),
            layout: self.doc.layout_id,
            table,
            page: self.code_page.label().to_owned(),
            base: self.base_sum(),
            of: of.map(hex),
            unsaved: self.unsaved(),
            auto,
            studio,
            at,
        };
        let object = self.schema().object(self.doc.root_object)?;
        let fields = object.fields.iter().zip(&self.doc.root.fields);
        let slots = fields.map(|(field, value)| Edit::Slot {
            path: vec![Step::Field(field.name.clone())],
            old: None,
            new: value.clone(),
        });
        let mut body = Vec::new();
        code::put_edits(&mut body, &slots.collect::<Vec<_>>());
        let head = serde_json::to_vec(&head).map_err(no)?;
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&SNAPSHOT_VERSION.to_le_bytes());
        out.extend(journal_frame(&head));
        out.extend(journal_frame(&body));
        Ok(out)
    }

    /// The values a snapshot holds for this table's root, in the order of its fields. `of`: the SHA-256 of the bytes
    /// this table's rows were read from. Refused, with why: a snapshot of another kind of table or layout, of a table
    /// whose save started from another file, of a table whose texts are read under another code page, of other
    /// bytes where rows are held by their place ([`rows_by_place`]),
    /// or whose values are not shaped as this table's are.
    fn snapshot_values(
        &self,
        bytes: &[u8],
        of: Option<&[u8; 32]>,
    ) -> Result<(SnapshotHead, Vec<Option<Value>>)> {
        let (head, body) = parts(bytes)?;
        let schema = crate::table_kind::fourcc_text(&self.doc.schema_id);
        if (&head.schema, head.layout) != (&schema, self.doc.layout_id) {
            return Err(refuse(format!(
                "the snapshot is of a {} table in layout {:08X}, and this one is a {} table in layout {:08X}",
                head.schema, head.layout, schema, self.doc.layout_id
            )));
        }
        if head.base != self.base_sum() {
            return Err(refuse(
                "the file this table is saved from is another one than when the snapshot was taken (its format was \
                 changed since)",
            ));
        }
        // Its texts were read under the code page it names: put back onto a table read under another, they would
        // be shown and saved as other characters than they were.
        let page = self.code_page.label();
        if head.page != page {
            return Err(refuse(format!(
                "the snapshot was taken with the table's texts read as {}, and they are read as {page} now: read \
                 the table as {} again, then put it back",
                head.page, head.page
            )));
        }
        if rows_by_place(&self.doc.schema_id) && head.of != of.map(hex) {
            return Err(refuse(
                "the table's file is another one than when the snapshot was taken (it was saved since), and a table \
                 of this kind keeps a part of each row only in its file, by the row's place: put back onto this \
                 file, a row would get another row's part",
            ));
        }
        let mut reader = code::Reader::new(body);
        let slots = reader.edits()?;
        reader.end()?;
        let object = self.schema().object(self.doc.root_object)?;
        if slots.len() != object.fields.len() {
            return Err(no("it has another number of lists than this table"));
        }
        let mut values = Vec::with_capacity(slots.len());
        for (field, slot) in object.fields.iter().zip(slots) {
            let Edit::Slot {
                path,
                old: None,
                new,
            } = slot
            else {
                return Err(no("its values are not a table's"));
            };
            if path != [Step::Field(field.name.clone())] {
                return Err(no(format!("{} is not where this table has it", field.name)));
            }
            if new
                .as_ref()
                .is_some_and(|v| !shaped(self.schema(), &field.ty, v, 0))
            {
                return Err(no(format!("{} is not shaped as this table's", field.name)));
            }
            values.push(new);
        }
        Ok((head, values))
    }

    /// What of this table a snapshot holds otherwise than the table does now: nothing is changed. Empty: the table is
    /// as the snapshot. Refused as [`Session::restore`] refuses.
    pub fn snapshot_differs(
        &self,
        bytes: &[u8],
        of: Option<&[u8; 32]>,
    ) -> Result<(SnapshotHead, Vec<SnapshotDiff>)> {
        let (head, values) = self.snapshot_values(bytes, of)?;
        let object = self.schema().object(self.doc.root_object)?;
        let fields = object.fields.iter().zip(&self.doc.root.fields).zip(&values);
        let differs = fields.filter(|((_, now), then)| now != then);
        let out = differs.map(|((field, now), then)| SnapshotDiff {
            field: field.name.to_string(),
            now: rows(self.schema(), now.as_ref()),
            then: rows(self.schema(), then.as_ref()),
        });
        Ok((head, out.collect()))
    }

    /// Puts the values of a snapshot back as **one change** of the table: one Undo gives back what it held before.
    /// How many of its root's lists changed; 0: the table held all of it already, and nothing was done. Refused, with
    /// nothing changed: a table that is not edited, and bytes [`Session::snapshot_differs`] refuses.
    pub fn restore(&mut self, bytes: &[u8], of: Option<&[u8; 32]>) -> Result<usize> {
        self.require_editable()?;
        let (_, values) = self.snapshot_values(bytes, of)?;
        let object = self.schema().object(self.doc.root_object)?;
        let fields = object.fields.iter().zip(&self.doc.root.fields).zip(values);
        let changed = fields.filter(|((_, now), then)| *now != then);
        let slots: Vec<Edit> = (changed.map(|((field, now), then)| Edit::Slot {
            path: vec![Step::Field(field.name.clone())],
            old: now.clone(),
            new: then,
        }))
        .collect();
        let count = slots.len();
        if count > 0 {
            // Values the table had, whatever they were: given back as a revert gives them back.
            self.commit_as_is(Edit::Group(slots), Self::record)?;
        }
        Ok(count)
    }
}
