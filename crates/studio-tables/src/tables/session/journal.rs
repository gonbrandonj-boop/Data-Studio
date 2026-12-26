//! The journal of a session (ADR-03): every step it makes, handed to a [`StepSink`] as it is made, so that a studio
//! that stops before a save takes none of them with it. A step is kept **as it was applied**: the edit itself, the
//! edit an Undo applied, the edit a Redo applied. Bringing the records back onto the table as it was opened gives the
//! table as it was, whatever led there; each step is checked against the table first ([`Session::bring_back`]), so
//! records of another file, or of this file changed since, stop at the first value that is not the one they name.
//!
//! The file a journal is kept in is the sink's own business. Its layout is here ([`journal_start`],
//! [`journal_frame`], [`journal_read`]) so that it is tested without a disk: eight bytes that name the layout, then
//! frames of a length, a CRC-32 and a record. The first frame is the [`JournalHead`]. A frame that is not whole, or
//! whose sum is wrong, ends the journal: a stop in the middle of a write loses that step and nothing before it.

mod code;
mod snapshot;
pub use snapshot::{
    SNAPSHOT_START, SNAPSHOT_VERSION, SnapshotDiff, SnapshotHead, rows_by_place, snapshot_head,
    snapshot_start,
};

use serde::{Deserialize, Serialize};

use super::{Base, Edit, Element, Marks, Session, refuse};
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Schema, Table, Type, Value, Vector};
use crate::tables::path::{At, Path, Step, resolve, resolve_container};

/// The layout of a journal file. A file of another number is never read as this one.
pub const JOURNAL_VERSION: u32 = 1;
const MAGIC: &[u8; 4] = b"DSTJ";
/// The bytes before a frame's record: its length and its sum.
const FRAME_HEAD: usize = 12;

/// A step made by an edit.
pub const RECORD_STEP: u8 = 1;
/// The edit an Undo applied.
pub const RECORD_BACK: u8 = 2;
/// The edit a Redo applied.
pub const RECORD_AGAIN: u8 = 3;
/// An edit failed part way here: what it changed before it failed is in no step.
pub const RECORD_BROKE: u8 = 4;
/// The table was replaced whole by its other owner here: the steps before it are of the table it was.
pub const RECORD_REPLACED: u8 = 5;
/// The table counted as saved here: by a save, or because every change was taken back.
pub const RECORD_SAVED: u8 = 6;
/// The table counted as differing from anything saved from here on, whatever its steps say.
pub const RECORD_UNSAVED: u8 = 7;
/// A save of the table starts here ([`journal_saving`]): the bytes it writes hold every step up to the record's
/// revision. Written by the journal's owner before the bytes are; a session neither makes nor takes it.
pub const RECORD_SAVING: u8 = 8;
/// The bytes before what a record holds: its kind and the session's revision once it was made.
/// The step kept before it is this table's part of one action over several tables ([`journal_part`]). A journal
/// that holds no [`RECORD_WHOLE`] of the same action was cut off while the action was written: not every table has
/// its part.
pub const RECORD_PART: u8 = 9;
/// Every table of the action a [`RECORD_PART`] names had its part made ([`journal_whole`]).
pub const RECORD_WHOLE: u8 = 10;
const RECORD_HEAD: usize = 9;
/// The first kind a journal's owner may use for records of its own (a save that starts, say): a session neither
/// makes nor takes them.
pub const RECORD_OWN: u8 = 0x80;

/// Where a session's steps go. The step is made before the sink hears of it and stays made whatever the sink does: a
/// sink that cannot keep a record says so itself, to the one who can do something about it.
pub trait StepSink: std::fmt::Debug + Send + Sync {
    /// One record, whole.
    fn keep(&mut self, record: Vec<u8>);

    /// Asks the disk to hold every record kept so far, now and not at its next turn. An action over several tables
    /// says it is whole only once every table's part is held.
    fn hold(&mut self) {}

    /// Why the steps are not being kept, in words for whoever edits the table; `None` while they are.
    fn trouble(&self) -> Option<String> {
        None
    }

    /// Whether every record kept so far is held: with a file, that the disk said it holds them all. Other trouble
    /// than with the steps themselves does not count against it.
    fn holds(&mut self) -> bool {
        self.trouble().is_none()
    }
}

/// What a journal says of the table it is of, before its first step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JournalHead {
    /// The SHA-256 of the bytes the table was opened from, in hex: the journal is of those bytes and no others.
    pub base: String,
    /// The kind of table (`ITEM`, `SKIL`, …).
    pub schema: String,
    pub layout: u32,
    /// What the table is called, for whoever is offered its steps.
    pub name: String,
    /// The code page its texts were typed in.
    pub page: String,
    /// The studio that wrote it.
    pub studio: String,
    /// When it was started, in milliseconds since 1970.
    pub at: u64,
}

/// What [`journal_read`] found.
#[derive(Debug)]
pub struct JournalRead<'a> {
    pub head: JournalHead,
    /// The whole records after the head, in the order they were kept.
    pub records: Vec<&'a [u8]>,
    /// The bytes after the last whole record: a write the stop cut short, or bytes that went bad. They are no step.
    pub torn: usize,
}

/// What a record brought back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brought {
    /// A step: the table has it again.
    Step,
    /// The note that an edit failed part way ([`RECORD_BROKE`]): nothing to bring back, and something to say.
    Broke,
    /// A note of what counted as saved ([`RECORD_SAVED`], [`RECORD_UNSAVED`]): no value changed.
    Mark,
}

/// The tables of CRC-32 taken eight bytes at a step: `[0]` is the table of one byte, `[k]` that of a byte `k` places
/// further on.
const fn crc_tables() -> [[u32; 256]; 8] {
    let mut tables = [[0u32; 256]; 8];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        tables[0][n] = c;
        n += 1;
    }
    let mut n = 0;
    while n < 256 {
        let mut c = tables[0][n];
        let mut k = 1;
        while k < 8 {
            c = tables[0][(c & 0xFF) as usize] ^ (c >> 8);
            tables[k][n] = c;
            k += 1;
        }
        n += 1;
    }
    tables
}

static CRC: [[u32; 256]; 8] = crc_tables();

/// CRC-32 as zip and PNG count it. A paste of a whole table is one record of several megabytes, summed while the
/// table's lock is held: eight bytes at a step.
pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let at = |table: usize, value: u32, shift: u32| CRC[table][((value >> shift) & 0xFF) as usize];
    let mut crc = !0u32;
    let (eights, rest) = bytes.as_chunks::<8>();
    for c in eights {
        let low = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) ^ crc;
        let high = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
        crc = at(7, low, 0)
            ^ at(6, low, 8)
            ^ at(5, low, 16)
            ^ at(4, low, 24)
            ^ at(3, high, 0)
            ^ at(2, high, 8)
            ^ at(1, high, 16)
            ^ at(0, high, 24);
    }
    for &b in rest {
        crc = CRC[0][usize::from((crc as u8) ^ b)] ^ (crc >> 8);
    }
    !crc
}

/// [`crc32`] a byte at a step, as the sum is defined: what the fast one is checked against.
#[cfg(test)]
pub(super) fn crc32_plain(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |crc, &b| {
        CRC[0][usize::from((crc as u8) ^ b)] ^ (crc >> 8)
    })
}

/// One record as it stands in a journal file.
pub fn journal_frame(record: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_HEAD + record.len());
    out.extend_from_slice(&(record.len() as u64).to_le_bytes());
    out.extend_from_slice(&crc32(record).to_le_bytes());
    out.extend_from_slice(record);
    out
}

/// The first bytes of a journal file: its layout and its head.
pub fn journal_start(head: &JournalHead) -> Result<Vec<u8>> {
    let json = serde_json::to_vec(head)
        .map_err(|e| FormatError::invalid(format!("the journal's head: {e}")))?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&JOURNAL_VERSION.to_le_bytes());
    out.extend_from_slice(&journal_frame(&json));
    Ok(out)
}

fn frame(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (head, rest) = bytes.split_at_checked(FRAME_HEAD)?;
    let len = usize::try_from(u64::from_le_bytes(head[..8].try_into().ok()?)).ok()?;
    let sum = u32::from_le_bytes(head[8..].try_into().ok()?);
    let (record, rest) = rest.split_at_checked(len)?;
    (crc32(record) == sum).then_some((record, rest))
}

/// A journal file's head and records. Refused: bytes that are no journal, one of another layout, one whose head does
/// not read. Not refused: an end that is not whole ([`JournalRead::torn`]).
pub fn journal_read(bytes: &[u8]) -> Result<JournalRead<'_>> {
    let no = |what: &str| FormatError::invalid(format!("the kept steps do not read: {what}"));
    let rest = bytes
        .strip_prefix(MAGIC)
        .ok_or_else(|| no("the file is not a journal of the studio"))?;
    let (version, mut rest) = rest
        .split_at_checked(4)
        .ok_or_else(|| no("it ends before its layout is named"))?;
    let version = u32::from_le_bytes([version[0], version[1], version[2], version[3]]);
    if version != JOURNAL_VERSION {
        return Err(no(&format!(
            "it is in layout {version}, and this studio reads layout {JOURNAL_VERSION}"
        )));
    }
    let (head, after) = frame(rest).ok_or_else(|| no("its head is not whole"))?;
    let head: JournalHead =
        serde_json::from_slice(head).map_err(|e| no(&format!("its head: {e}")))?;
    rest = after;
    let mut records = Vec::new();
    while let Some((record, after)) = frame(rest) {
        records.push(record);
        rest = after;
    }
    Ok(JournalRead {
        head,
        records,
        torn: rest.len(),
    })
}

/// The record that says a save of the table as it was at `revision` starts, and that the bytes it writes have the
/// SHA-256 `sha`. A journal's owner writes it **before** the bytes: a studio that stops after them finds the table
/// saved, and in the journal which of its steps the saved bytes hold.
///
/// `some`: the save is of some of the table's changes. The step made at `revision` took the others back for it, and
/// its Undo follows the save ([`Session::bring_back_taken`]).
pub fn journal_saving(sha: &[u8; 32], revision: u64, some: bool) -> Vec<u8> {
    let mut record = vec![RECORD_SAVING];
    record.extend_from_slice(&revision.to_le_bytes());
    record.extend_from_slice(sha);
    record.push(u8::from(some));
    record
}

/// What of a journal is brought back onto a table ([`journal_since`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct JournalSince<'a> {
    /// The step the saved bytes hold that took changes back for a save of some of them: taken first
    /// ([`Session::bring_back_taken`]). When no step follows it, the save's own Undo was never made, and is made now.
    pub took_back: Option<&'a [u8]>,
    /// The records to bring back after it, in their order ([`Session::bring_back`]).
    pub steps: Vec<&'a [u8]>,
}

/// The SHA-256 of the bytes a [`RECORD_SAVING`] says its save writes ([`journal_saving`]); `None`: `record` is no
/// such record.
pub fn journal_saving_sha(record: &[u8]) -> Option<[u8; 32]> {
    match (journal_record(record), record.get(RECORD_HEAD..)) {
        (Some((RECORD_SAVING, _)), Some([sha @ .., _])) => sha.try_into().ok(),
        _ => None,
    }
}

/// One table's part of an action over several tables, as a [`RECORD_PART`] holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalPart {
    /// The action's number: the same in every table's journal, and in its [`RECORD_WHOLE`].
    pub group: u64,
    pub name: String,
    /// Every table the action changes, this one too.
    pub tables: Vec<String>,
}

/// What a [`RECORD_PART`] holds; `None`: `record` is no such record, or does not read.
pub fn journal_part(record: &[u8]) -> Option<JournalPart> {
    let mut reader = code::Reader::new(record);
    if reader.u8().ok()? != RECORD_PART {
        return None;
    }
    reader.revision().ok()?;
    let (group, name, tables) = reader.part().ok()?;
    reader.end().ok()?;
    Some(JournalPart {
        group,
        name,
        tables,
    })
}

/// The action a [`RECORD_WHOLE`] says is whole; `None`: `record` is no such record.
pub fn journal_whole(record: &[u8]) -> Option<u64> {
    let mut reader = code::Reader::new(record);
    if reader.u8().ok()? != RECORD_WHOLE {
        return None;
    }
    reader.revision().ok()?;
    let group = reader.group().ok()?;
    reader.end().ok()?;
    Some(group)
}

/// A [`RECORD_PART`] of the action `group`, named `name`, over `tables`, made at `revision`.
pub fn journal_part_record(revision: u64, group: u64, name: &str, tables: &[String]) -> Vec<u8> {
    let mut record = vec![RECORD_PART];
    record.extend_from_slice(&revision.to_le_bytes());
    code::put_part(&mut record, group, name, tables);
    record
}

/// A [`RECORD_WHOLE`] of the action `group`, made at `revision`.
pub fn journal_whole_record(revision: u64, group: u64) -> Vec<u8> {
    let mut record = vec![RECORD_WHOLE];
    record.extend_from_slice(&revision.to_le_bytes());
    code::put_group(&mut record, group);
    record
}

/// The kind of a record and the revision it was made at; `None`: no record.
pub fn journal_record(record: &[u8]) -> Option<(u8, u64)> {
    let (head, _) = record.split_at_checked(RECORD_HEAD)?;
    Some((head[0], u64::from_le_bytes(head[1..].try_into().ok()?)))
}

fn hex(sha: &[u8; 32]) -> String {
    sha.iter().map(|b| format!("{b:02x}")).collect()
}

/// The records of a journal to bring back onto the table whose bytes have the SHA-256 `on_disk`, in their order;
/// `None`: the journal is of other bytes, and nothing of it is brought back.
///
/// The bytes are the journal's own base, or those of a save it names ([`journal_saving`]); the last that names them
/// counts. After a save, the steps the saved bytes hold are left out: those made up to the save's revision. What was
/// made after that revision is brought back wherever it stands, also before the save's record (an edit made while the
/// bytes were written), so nothing typed during a save is lost and nothing saved comes twice.
pub fn journal_since<'a>(read: &JournalRead<'a>, on_disk: &[u8; 32]) -> Option<JournalSince<'a>> {
    let saved = |record: &&[u8]| match (journal_record(record), record.get(RECORD_HEAD..)) {
        (Some((RECORD_SAVING, revision)), Some([sha @ .., some])) if sha == on_disk => {
            Some((revision, *some != 0))
        }
        _ => None,
    };
    let after = match read.records.iter().rev().find_map(saved) {
        Some(save) => Some(save),
        None if read.head.base == hex(on_disk) => None,
        None => return None,
    };
    let kept = |record: &&&[u8]| match journal_record(record) {
        Some((RECORD_SAVING, _)) | None => false,
        Some((_, revision)) => after.is_none_or(|(saved, _)| revision > saved),
    };
    let took_back = after.filter(|(_, some)| *some).and_then(|(saved, _)| {
        let step = |record: &&&[u8]| journal_record(record) == Some((RECORD_STEP, saved));
        read.records.iter().rev().find(step).copied()
    });
    Some(JournalSince {
        took_back,
        steps: read.records.iter().filter(kept).copied().collect(),
    })
}

fn same_element(a: &Element, b: &Element) -> bool {
    match (a, b) {
        (Element::Table(a), Element::Table(b)) => a == b,
        (Element::Bytes(a), Element::Bytes(b)) | (Element::Str(a), Element::Str(b)) => a == b,
        _ => false,
    }
}

fn list_len(schema: &Schema, list: &Vector) -> Result<usize> {
    Ok(match list {
        Vector::Structs { object, .. } => list.len(schema.object(*object)?.bytesize),
        _ => list.len(1),
    })
}

fn shown(path: &[Step]) -> String {
    let parts = path.iter().map(|step| match step {
        Step::Index(i) => i.to_string(),
        Step::Field(name) => name.clone(),
    });
    parts.collect::<Vec<_>>().join(" / ")
}

fn not_as_kept(path: &[Step], what: &str) -> FormatError {
    refuse(format!(
        "a kept step does not fit the table as it is now ({what} at {}): it and the steps after it were not brought \
         back",
        shown(path)
    ))
}

/// How deep a value read from a journal may be nested (as its record may: `code::DEEPEST`).
const DEEPEST: usize = 64;

/// Whether `value` is shaped as a field of type `ty` holds one, all the way down: a number of the field's type, a
/// row of the field's object with as many values as the object has fields, a list of the field's elements whose
/// bytes are whole elements. A step read from a file is never put into a table on its own word: a row with a value
/// too few would be read past its end by everything that shows it.
fn shaped(schema: &Schema, ty: &Type, value: &Value, depth: usize) -> bool {
    let object = usize::try_from(ty.index).ok();
    match value {
        Value::Scalar(scalar) => scalar.base == ty.base,
        Value::String(_) => ty.base == BaseType::String,
        Value::Struct(bytes) => {
            let of = object.and_then(|o| schema.object(o).ok());
            ty.base == BaseType::Obj && of.is_some_and(|o| o.is_struct && o.bytesize == bytes.len())
        }
        Value::Table(row) => {
            ty.base == BaseType::Obj && object == Some(row.object) && row_shaped(schema, row, depth)
        }
        Value::Vector(list) => {
            matches!(ty.base, BaseType::Vector | BaseType::Vector64)
                && match list {
                    Vector::Scalars { base, .. } => *base == ty.element,
                    Vector::Strings { .. } => ty.element == BaseType::String,
                    Vector::Structs { object: of, .. } => object == Some(*of),
                    Vector::Tables(rows) => rows.iter().all(|row| object == Some(row.object)),
                }
                && list_shaped(schema, list, depth)
        }
    }
}

/// [`shaped`] for a row by itself: its object is one of the schema's tables, and every value in it is shaped as its
/// field.
fn row_shaped(schema: &Schema, row: &Table, depth: usize) -> bool {
    let Ok(object) = schema.object(row.object) else {
        return false;
    };
    depth < DEEPEST
        && !object.is_struct
        && object.fields.len() == row.fields.len()
        && (object.fields.iter().zip(&row.fields)).all(|(field, value)| {
            (value.as_ref()).is_none_or(|value| shaped(schema, &field.ty, value, depth + 1))
        })
}

/// [`shaped`] for a list by itself: whole elements, and rows that are rows.
fn list_shaped(schema: &Schema, list: &Vector, depth: usize) -> bool {
    let whole = |bytes: &[u8], size: usize| size > 0 && bytes.len().is_multiple_of(size);
    match list {
        Vector::Scalars { base, bytes } => whole(bytes, base.size()),
        Vector::Structs { object, bytes } => {
            (schema.object(*object)).is_ok_and(|of| of.is_struct && whole(bytes, of.bytesize))
        }
        Vector::Strings { items, at } => at.is_empty() || at.len() == items.len(),
        Vector::Tables(rows) => rows.iter().all(|row| row_shaped(schema, row, depth + 1)),
    }
}

/// Whether `element` can be one of `list`'s: a row of the object its rows are of, bytes of one whole element.
fn element_shaped(
    schema: &Schema,
    list: &Vector,
    element: &Element,
    of_field: Option<usize>,
) -> bool {
    match (list, element) {
        (Vector::Tables(rows), Element::Table(row)) => {
            let object = rows.first().map(|first| first.object).or(of_field);
            object == Some(row.object) && row_shaped(schema, row, 0)
        }
        (Vector::Scalars { base, .. }, Element::Bytes(bytes)) => bytes.len() == base.size(),
        (Vector::Structs { object, .. }, Element::Bytes(bytes)) => schema
            .object(*object)
            .is_ok_and(|of| of.bytesize == bytes.len()),
        (Vector::Strings { .. }, Element::Str(_)) => true,
        _ => false,
    }
}

/// Whether the two bases are the same file in the same format: their bytes in a record are.
fn same_base(a: &Option<Base>, b: &Option<Base>) -> bool {
    let of = |base: &Option<Base>| Edit::Base {
        old: base.clone(),
        new: None,
    };
    same(&of(a), &of(b))
}

/// The two steps are the same edit: their bytes are.
fn same(a: &Edit, b: &Edit) -> bool {
    let (mut x, mut y) = (Vec::new(), Vec::new());
    code::put_edit(&mut x, a);
    code::put_edit(&mut y, b);
    x == y
}

impl Session {
    /// From now on every step goes to `sink` as it is made.
    pub fn keep_steps(&mut self, sink: Box<dyn StepSink>) {
        self.journal = Some(sink);
    }

    /// No step is kept any more; the sink that kept them.
    pub fn stop_keeping(&mut self) -> Option<Box<dyn StepSink>> {
        self.journal.take()
    }

    pub fn keeps_steps(&self) -> bool {
        self.journal.is_some()
    }

    /// Why this table's steps are not being kept ([`StepSink::trouble`]); `None` while they are, and where none are.
    pub fn steps_trouble(&self) -> Option<String> {
        self.journal.as_ref()?.trouble()
    }

    /// The steps that lead from what is saved to the table as it is, as records to start a journal of the saved bytes
    /// with: brought back onto them, they give this table (its values; one Undo step each). `None`: no steps lead
    /// there any more ([`Session::mark_unsaved`], a save older than the Undo steps).
    pub fn unsaved_as_records(&self) -> Option<Vec<Vec<u8>>> {
        if self.lost() {
            return None;
        }
        let record = |edit: &std::borrow::Cow<'_, Edit>| {
            let mut record = vec![RECORD_STEP];
            record.extend_from_slice(&self.revision.to_le_bytes());
            code::put_edit(&mut record, edit);
            record
        };
        // A step that is this table's part of an action over several tables keeps the action's marks, as its
        // journals were told them: brought back, it is a part of the action still, not an edit of its own. Steps
        // undone past the save are the reverse of what the action made, and are steps of this table alone.
        let forward = self.saved.at <= self.undo.len();
        let mut out = Vec::new();
        for edit in &self.past_saved_depth() {
            let group = edit.group().filter(|g| forward && g.marks != Marks::None);
            let mark = group.map(|g| {
                let titles: Vec<String> = g.tables.iter().map(|t| t.title.clone()).collect();
                journal_part_record(self.revision, g.id, &g.name, &titles)
            });
            out.extend(mark.clone());
            out.push(record(edit));
            out.extend(mark);
            if let Some(g) = group.filter(|g| g.marks == Marks::Whole) {
                out.push(journal_whole_record(self.revision, g.id));
            }
        }
        Some(out)
    }

    /// Counts the table's revision up to `revision` at least: a journal taken over from an earlier run names its
    /// records by theirs, and the ones made from now on must come after them.
    pub fn revision_at_least(&mut self, revision: u64) {
        self.revision = self.revision.max(revision);
    }

    /// Hands a record of `kind` to the sink, with `edit` in it when it is of a step.
    pub(super) fn tell(&mut self, kind: u8, edit: Option<&Edit>) {
        let Some(sink) = self.journal.as_mut() else {
            return;
        };
        let mut record = vec![kind];
        record.extend_from_slice(&self.revision.to_le_bytes());
        if let Some(edit) = edit {
            code::put_edit(&mut record, edit);
        }
        sink.keep(record);
    }

    /// Tells the journal that an edit failed part way while nothing was kept: values may be in no step.
    pub fn tell_broke(&mut self) {
        self.tell(RECORD_BROKE, None);
    }

    /// Tells the journal of this table's part of the action `group`, named `name`, over `tables`. It is told twice:
    /// before the part's records, so that no record of the part is ever in a journal without the word that it is
    /// one, and after them, which says that the part is all there. `group` is a number no other action has, of this
    /// run or another.
    pub fn tell_part(&mut self, group: u64, name: &str, tables: &[String]) {
        let Some(sink) = self.journal.as_mut() else {
            return;
        };
        sink.keep(journal_part_record(self.revision, group, name, tables));
    }

    /// Asks the disk to hold what the journal was told ([`StepSink::hold`]).
    pub fn hold_steps(&mut self) {
        if let Some(sink) = self.journal.as_mut() {
            sink.hold();
        }
    }

    /// Whether the table's steps are kept and every one told so far is held ([`StepSink::holds`]), asked of the
    /// disk now. An action over several tables is said to be whole only where this is so of each of them.
    pub fn steps_on_disk(&mut self) -> bool {
        self.journal.as_mut().is_some_and(|sink| {
            sink.hold();
            sink.holds()
        })
    }

    /// Tells the journal that every table of the action `group` had its part made, and notes it on the step.
    pub fn tell_whole(&mut self, group: u64) {
        self.mark_whole(group);
        let Some(sink) = self.journal.as_mut() else {
            return;
        };
        sink.keep(journal_whole_record(self.revision, group));
    }

    /// Gives the journal records that were held back while an action over several tables was made, as they were
    /// told. Between two [`Session::tell_part`] of the action: the one before says that what follows is a part of
    /// it, the one after that this table's part is all there.
    pub fn tell_held(&mut self, records: Vec<Vec<u8>>) {
        let Some(sink) = self.journal.as_mut() else {
            return;
        };
        for record in records {
            sink.keep(record);
        }
    }

    /// The head of a journal of this table, opened from bytes whose SHA-256 is `base`.
    pub fn journal_head(
        &self,
        base: &[u8; 32],
        name: String,
        studio: String,
        at: u64,
    ) -> JournalHead {
        JournalHead {
            base: hex(base),
            schema: crate::table_kind::fourcc_text(&self.doc.schema_id),
            layout: self.doc.layout_id,
            name,
            page: self.code_page.label().to_owned(),
            studio,
            at,
        }
    }

    /// Whether a journal with this head is of a table like this one: the same kind, layout and code page. The bytes it
    /// was opened from are its owner's to compare ([`JournalHead::base`]).
    pub fn journal_fits(&self, head: &JournalHead) -> Result<()> {
        let mine = self.journal_head(&[0; 32], String::new(), String::new(), 0);
        if (&head.schema, head.layout, &head.page) == (&mine.schema, mine.layout, &mine.page) {
            return Ok(());
        }
        Err(refuse(format!(
            "the kept steps are of a {} table in layout {:08X} and code page {}, and this one is a {} table in layout \
             {:08X} and code page {}: nothing was brought back",
            head.schema, head.layout, head.page, mine.schema, mine.layout, mine.page
        )))
    }

    /// Brings back what one record of a journal holds: its step, onto the table as the steps before it left it. The
    /// step is checked first: every value it changes must be the one it names as the old one, every row it takes out
    /// the row it holds. A step that does not fit changes nothing and is the error; the caller stops there. Nothing
    /// brought back goes to the sink: it is in the journal already.
    pub fn bring_back(&mut self, record: &[u8]) -> Result<Brought> {
        let mut reader = code::Reader::new(record);
        let kind = reader.u8()?;
        reader.revision()?;
        match kind {
            RECORD_STEP | RECORD_BACK | RECORD_AGAIN => {
                let edit = reader.edit()?;
                reader.end()?;
                self.require_editable()?;
                let sink = self.journal.take();
                let done = self.bring(kind, edit);
                self.journal = sink;
                done.map(|()| Brought::Step)
            }
            RECORD_BROKE => Ok(Brought::Broke),
            // What an action over several tables says of the step before it: no value of this table's. Whether that
            // step is brought back at all is its journal's owner's to decide, who sees the whole journal. A mark that
            // does not read as one is refused: its owner would not see it, and the step before it would count as an
            // edit of its own.
            RECORD_PART | RECORD_WHOLE => {
                let reads = match kind {
                    RECORD_PART => journal_part(record).is_some(),
                    // The step of the action, tied to it again by the journal's owner, knows it is whole.
                    _ => journal_whole(record)
                        .map(|group| self.mark_whole(group))
                        .is_some(),
                };
                match reads {
                    true => Ok(Brought::Mark),
                    false => Err(refuse(
                        "a record of the kept steps says it is part of an action over several tables and does not \
                         read as one: nothing was brought back from it",
                    )),
                }
            }
            // What is saved is the file this table was opened from, whatever was saved then: nothing is unsaved only
            // where the table is that file's again. The journal's word alone never makes a change count as saved.
            RECORD_SAVED => {
                reader.end()?;
                if let Ok((was, _)) = self.as_saved() {
                    let sink = self.journal.take();
                    self.settle(&was);
                    self.journal = sink;
                }
                Ok(Brought::Mark)
            }
            RECORD_UNSAVED => {
                reader.end()?;
                self.saved.gone = true;
                Ok(Brought::Mark)
            }
            RECORD_REPLACED => Err(refuse(
                "the table was replaced whole at this point of its kept steps: the steps after it are of another table \
                 and were not brought back",
            )),
            _ => Err(refuse(format!(
                "a kept record of kind {kind} is not one this studio knows: it and the steps after it were not brought \
                 back"
            ))),
        }
    }

    /// Takes `record`, the step a save of some changes made before it wrote the table (`table_stage_only`: the changes
    /// that were not picked, taken back), as a step this table **holds already**: the saved bytes were written with it.
    /// It becomes the table's one Undo step, and what is saved is the table with it; its Undo gives the changes that
    /// were not picked back, as changes that are not saved. Only on a table as it was opened, and only where the
    /// table is as the step left it: anywhere else nothing changes.
    pub fn bring_back_taken(&mut self, record: &[u8]) -> Result<()> {
        let mut reader = code::Reader::new(record);
        if reader.u8()? != RECORD_STEP {
            return Err(refuse(
                "only a step an edit made is taken as one the saved table holds: nothing was changed",
            ));
        }
        reader.revision()?;
        let edit = reader.edit()?;
        reader.end()?;
        self.require_editable()?;
        if self.dirty() || self.can_undo() || self.can_redo() {
            return Err(refuse(
                "the table was edited since it was opened: the kept steps are brought back onto the table as it was \
                 opened only",
            ));
        }
        let sink = self.journal.take();
        // The table without the step and with it again: so the step is one this table holds, value by value.
        let held = self
            .fit_and_apply(&edit.inverse())
            .and_then(|()| self.apply(&edit).inspect_err(|_| self.count(true)));
        self.journal = sink;
        held?;
        self.count(edit.moves_rows());
        self.undo.push(edit);
        self.saved.at = self.undo.len();
        Ok(())
    }

    fn bring(&mut self, kind: u8, edit: Edit) -> Result<()> {
        // An Undo or Redo of a step this journal holds too is that Undo or Redo again, so the steps stand as they did.
        let top = |steps: &[Edit], back: bool| {
            let top = steps.last()?;
            Some(same(&if back { top.inverse() } else { top.clone() }, &edit))
        };
        if kind == RECORD_BACK && top(&self.undo, true) == Some(true) {
            return self.undo().map(|_| ());
        }
        if kind == RECORD_AGAIN && top(&self.redo, false) == Some(true) {
            return self.redo().map(|_| ());
        }
        self.fit_and_apply(&edit)?;
        self.record_as_is(edit);
        Ok(())
    }

    /// Applies `edit` once it [`fits`](Session::fits); a group one step after the other, all or none.
    fn fit_and_apply(&mut self, edit: &Edit) -> Result<()> {
        let Edit::Group(edits) = edit else {
            self.fits(edit)?;
            return self.apply(edit).inspect_err(|_| self.count(true));
        };
        for (done, step) in edits.iter().enumerate() {
            if let Err(why) = self.fit_and_apply(step) {
                let back = Edit::Group(edits[..done].to_vec()).inverse();
                self.apply(&back).inspect_err(|_| self.count(true))?;
                return Err(why);
            }
        }
        Ok(())
    }

    /// Whether the table is as `edit` says it was before it: the value it changes, the row it takes out, the list it
    /// adds to.
    fn fits(&self, edit: &Edit) -> Result<()> {
        let (schema, root) = (self.schema(), &self.doc.root);
        let at =
            |path: &Path| resolve(schema, root, path).map_err(|_| not_as_kept(path, "nothing"));
        match edit {
            Edit::Slot { path, old, new } => match at(path)? {
                At::Slot(table, i) if table.fields[i] == *old => {
                    let field = &schema.object(table.object)?.fields[i];
                    if (new.as_ref()).is_none_or(|new| shaped(schema, &field.ty, new, 0)) {
                        Ok(())
                    } else {
                        Err(not_as_kept(path, "a field of another type"))
                    }
                }
                _ => Err(not_as_kept(path, "another value")),
            },
            Edit::Bytes { path, old, .. } => {
                let held: Option<&[u8]> = match at(path)? {
                    At::Bytes(bytes, _) => Some(bytes),
                    At::Element(Vector::Scalars { base, bytes }, i) => bytes
                        .get(i * base.size()..)
                        .and_then(|b| b.get(..old.len())),
                    _ => None,
                };
                if held == Some(old.as_slice()) {
                    Ok(())
                } else {
                    Err(not_as_kept(path, "another value"))
                }
            }
            Edit::Str { path, old, .. } => match at(path)? {
                At::Element(Vector::Strings { items, .. }, i) if items[i] == *old => Ok(()),
                _ => Err(not_as_kept(path, "another text")),
            },
            Edit::Insert { path, index, .. } | Edit::Remove { path, index, .. } => {
                let list = match resolve_container(schema, root, path) {
                    Ok(At::Vector(list)) => list,
                    _ => return Err(not_as_kept(path, "no list")),
                };
                let len = list_len(schema, list)?;
                let fits = match edit {
                    Edit::Remove { element, .. } => {
                        *index < len
                            && super::element_at(schema, list, *index)
                                .is_ok_and(|held| same_element(&held, element))
                    }
                    Edit::Insert { element, .. } => {
                        // The rows of an empty list are of the object its field names: no first row says it.
                        let of_field = match resolve(schema, root, path) {
                            Ok(At::Slot(table, i)) => (schema.object(table.object).ok())
                                .and_then(|object| usize::try_from(object.fields[i].ty.index).ok()),
                            _ => None,
                        };
                        *index <= len && element_shaped(schema, list, element, of_field)
                    }
                    _ => false,
                };
                if fits {
                    Ok(())
                } else {
                    Err(not_as_kept(path, &format!("another row at place {index}")))
                }
            }
            Edit::Source { path, old, .. } => match at(path)? {
                At::Table(row) if row.copied_from == *old => Ok(()),
                _ => Err(not_as_kept(path, "another source")),
            },
            // The file a save starts from. A table opened again holds none yet: its owner keeps the file it was
            // opened from, and that is what the step names as the old one, in the words of the run that made it (its
            // own base after a save, else the opened file), which this run cannot compare. From the first such step
            // on the table holds one, and a step is taken only on the file it was made on, as a value is.
            Edit::Base { .. } if self.base.is_none() => Ok(()),
            Edit::Base { old, .. } if same_base(old, &self.base) => Ok(()),
            Edit::Base { .. } => Err(refuse(
                "the file a save of this table starts from is not the one this step was made on",
            )),
            Edit::Tag(_) => Ok(()),
            Edit::Group(_) => Err(refuse("a group is checked step by step")),
        }
    }
}

/// A test's step as the record a file would hold of it.
#[cfg(test)]
pub(super) fn step_record(edit: &Edit, revision: u64) -> Vec<u8> {
    let mut record = vec![RECORD_STEP];
    record.extend_from_slice(&revision.to_le_bytes());
    code::put_edit(&mut record, edit);
    record
}

#[cfg(test)]
pub(super) fn every_base()
-> impl Iterator<Item = (crate::fb::BaseType, Result<crate::fb::BaseType>)> {
    code::every_base()
}
