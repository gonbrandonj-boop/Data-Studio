//! A raw `.MON` model list (monsters, NPCs, mounts, wings, dealers) as a document of the grid, and back into the file it
//! came from. Read as the client reads it.

use super::characters::bad_name;
use super::raw_file::{Unplaced, first_few};
use super::{LayoutStore, TableDocument};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::sdata::fields::{
    bytes_of, count, exactly, int_of, new_row, object_of, put_text, set, set_bytes, set_int,
    set_structs, structs_of, tables_of, take_text,
};

const CLIPS: usize = 9;
const SOUNDS: usize = 8;
const MAX_PARTS: usize = 10;
/// The longest name the client reads.
const MAX_NAME: usize = 256;
const EVENT: [&str; 2] = ["bone", "effect"];

/// Names as stored: none of them has a terminator in the files known.
#[derive(Default)]
struct Record {
    /// The editor's name for the model, which the client skips.
    label: Vec<u8>,
    render: u8,
    clips: Vec<Vec<u8>>,
    sounds: Vec<Vec<u8>>,
    /// The fifth effect file, which every record of an MO3 or MO4 file has.
    fifth: Option<Vec<u8>>,
    parts: Vec<[Vec<u8>; 2]>,
    parameter: u32,
    events: Vec<[u64; 2]>,
}

struct MonFile {
    signature: [u8; 3],
    records: Vec<Record>,
    /// What follows the last record: the client never reads it.
    rest: Vec<u8>,
}

/// `bytes` as a `MON_` table in `layout`.
pub fn open(bytes: &[u8], layout: u32, layouts: &LayoutStore) -> Result<Vec<u8>> {
    let schema = layouts.get(layout)?;
    let record = object_of(&schema, "ModelRecord")?;
    let part = object_of(&schema, "ModelPart")?;
    let mut rows = Vec::new();
    for r in &MonFile::parse(bytes)?.records {
        let mut row = new_row(&schema, record)?;
        set_int(&schema, &mut row, "raw_render_byte", r.render.into())?;
        set_names(&schema, &mut row, "animations", &r.clips)?;
        set_names(&schema, &mut row, "sounds", &r.sounds)?;
        let has = u64::from(r.fifth.is_some());
        set_int(&schema, &mut row, "has_extended_reference", has)?;
        let fifth = r.fifth.as_deref().unwrap_or_default();
        set_bytes(&schema, &mut row, "extended_reference", read(fifth))?;
        let mut parts = Vec::with_capacity(r.parts.len());
        for [mesh, texture] in &r.parts {
            let mut row = new_row(&schema, part)?;
            set_bytes(&schema, &mut row, "mesh", read(mesh))?;
            set_bytes(&schema, &mut row, "texture", read(texture))?;
            parts.push(row);
        }
        set(&schema, &mut row, "parts", tables(parts))?;
        set_int(&schema, &mut row, "raw_parameter", r.parameter.into())?;
        set_structs(&schema, &mut row, "events", EVENT, &r.events)?;
        rows.push(row);
    }
    let mut root = new_row(&schema, object_of(&schema, "ModelCatalog")?)?;
    set(&schema, &mut root, "records", tables(rows))?;
    TableDocument::from_root(*b"MON_", layout, layouts, root)?.encode_verified(layouts)
}

/// The file again with `doc`'s values. `original` (the file as it was opened) gives its signature, each
/// record's label, every name that still reads the same, and the bytes after the last record. Refused: a name the client
/// would not read as it is, and a fifth effect the file or its record has no place for.
pub fn write(doc: &TableDocument, original: &[u8]) -> Result<Vec<u8>> {
    write_as(doc, original, None, &mut Vec::new())
}

/// [`write`] with the signature `to`. MO2 leaves the fifth effect out, and `notes` says where it had a name or other
/// bytes. In an MO4 file made from an MO2 one it is empty but for a name typed since.
pub(super) fn write_as(
    doc: &TableDocument,
    original: &[u8],
    to: Option<[u8; 3]>,
    notes: &mut Vec<String>,
) -> Result<Vec<u8>> {
    let mut file = MonFile::parse(original)?;
    let (schema, had) = (&*doc.schema, file.extended());
    file.signature = to.unwrap_or(file.signature);
    let extended = file.extended();
    let mut unplaced = Unplaced::default();
    let (mut named, mut none, mut unread) = (Vec::new(), 0, 0);
    let mut was = std::mem::take(&mut file.records).into_iter();
    for (i, row) in tables_of(schema, &doc.root, "records")?.iter().enumerate() {
        // A new record in a removed one's place is another record (see `raw_file::write`).
        let held = was.next().filter(|_| row.origin.is_some());
        let known = held.is_some();
        let base = held.unwrap_or_default();
        let at = |what: &str| format!("record {i} {what}");
        let fifth = bytes_of(schema, row, "extended_reference")?;
        let on = int_of(schema, row, "has_extended_reference")? != 0;
        let held = base.fifth.as_deref().unwrap_or_default();
        // What the grid does not show of them: a name the client refuses, and what follows a NUL.
        if !extended && read(held) == fifth && held != fifth {
            unread += 1;
        }
        match (had, extended) {
            (true, false) if fifth == b"LOAD" => none += 1,
            (true, false) if !fifth.is_empty() => {
                named.push(format!("{i} ({})", String::from_utf8_lossy(&fifth)));
            }
            (false, false) => {
                if !fifth.is_empty() {
                    unplaced.add(i, "extended_reference");
                }
                if on {
                    unplaced.add(i, "has_extended_reference");
                }
            }
            // Every record of an MO3 or MO4 file has the fifth effect; a new one gets it.
            (true, true) if !on && (known || !fifth.is_empty()) => {
                return Err(FormatError::invalid(format!(
                    "record {i}: effect file 5 cannot be switched off in this file: leave it on, with an empty name for none"
                )));
            }
            _ => {}
        }
        let mut parts = Vec::new();
        let now = tables_of(schema, row, "parts")?;
        // With a part more or less, or a new one, a place can be another part's.
        let same = now.len() == base.parts.len() && now.iter().all(|p| p.origin.is_some());
        for (p, part) in now.iter().enumerate() {
            let none = Default::default();
            let [mesh, texture] = base.parts.get(p).filter(|_| same).unwrap_or(&none);
            parts.push([
                stored(bytes_of(schema, part, "mesh")?, mesh, || at("mesh"))?,
                stored(bytes_of(schema, part, "texture")?, texture, || {
                    at("texture")
                })?,
            ]);
        }
        if parts.len() > MAX_PARTS {
            let n = parts.len();
            return Err(FormatError::invalid(format!(
                "record {i} has {n} parts: the game reads at most {MAX_PARTS}"
            )));
        }
        file.records.push(Record {
            render: int_of(schema, row, "raw_render_byte")? as u8,
            clips: names(schema, row, "animations", CLIPS, &base.clips, &at)?,
            sounds: names(schema, row, "sounds", SOUNDS, &base.sounds, &at)?,
            fifth: match extended {
                true => Some(stored(fifth, held, || at("effect file 5"))?),
                false => None,
            },
            parts,
            parameter: int_of(schema, row, "raw_parameter")? as u32,
            events: structs_of(schema, row, "events", EVENT)?,
            label: base.label,
        });
    }
    let or = ", clear the names, or save a copy as MO4";
    unplaced.refuse("records", "an MO2 file", or)?;
    if named.len() + none + unread > 0 {
        let mut note = "Effect file 5 is left out: an MO2 file has no place for it.".to_owned();
        if !named.is_empty() {
            let (all, first) = (named.len(), first_few(&named));
            note += &format!(" Records with a name there ({all}): {first}.");
        }
        if none > 0 {
            note += &format!(" Records with LOAD there, the old files' word for none: {none}.");
        }
        if unread > 0 {
            note += &format!(" Records with bytes there that the game does not read: {unread}.");
        }
        notes.push(note);
    }
    let out = file.write();
    MonFile::parse(&out).map(|_| out)
}

/// The form `bytes` are in, in words, as [`open`] reads them: MO2, or MO3 and MO4 with a fifth
/// effect file a model. Refused as [`open`] refuses the file.
pub(super) fn form_of(bytes: &[u8]) -> Result<String> {
    let file = MonFile::parse(bytes)?;
    let signature = String::from_utf8_lossy(&file.signature).into_owned();
    let version = &signature[2..];
    let form = match file.extended() {
        true => format!(
            "{signature} model list (version {version}, with a fifth effect file per model)"
        ),
        false => format!("{signature} model list (version {version})"),
    };
    Ok(format!("{form} · {} models", file.records.len()))
}

impl MonFile {
    fn extended(&self) -> bool {
        self.signature != *b"MO2"
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut r = ByteReader::new(bytes, "a .MON file");
        let signature: [u8; 3] = r.array()?;
        if !matches!(&signature, b"MO2" | b"MO3" | b"MO4") {
            return Err(FormatError::invalid(
                "is not a model list (a .MON file starts with MO2, MO3 or MO4)",
            ));
        }
        let mut file = Self {
            signature,
            records: Vec::new(),
            rest: Vec::new(),
        };
        let extended = file.extended();
        for _ in 0..count(&mut r, u32::MAX, 85)? {
            let some = |r: &mut ByteReader<'_>, n| (0..n).map(|_| take_text(r)).collect();
            let label = take_text(&mut r)?;
            let render = r.u8()?;
            let clips: Result<_> = some(&mut r, CLIPS);
            let sounds: Result<_> = some(&mut r, SOUNDS);
            let (clips, sounds) = (clips?, sounds?);
            let fifth = extended.then(|| take_text(&mut r)).transpose()?;
            let mut parts = Vec::new();
            for _ in 0..count(&mut r, MAX_PARTS as u32, 8)? {
                parts.push([take_text(&mut r)?, take_text(&mut r)?]);
            }
            let parameter = r.u32()?;
            let mut events = Vec::new();
            for _ in 0..count(&mut r, u32::MAX, 8)? {
                events.push([r.u32()?.into(), r.u32()?.into()]);
            }
            file.records.push(Record {
                label,
                render,
                clips,
                sounds,
                fifth,
                parts,
                parameter,
                events,
            });
        }
        file.rest = r.take(r.remaining())?.to_vec();
        Ok(file)
    }

    fn write(&self) -> Vec<u8> {
        let mut out = self.signature.to_vec();
        out.extend((self.records.len() as u32).to_le_bytes());
        for r in &self.records {
            put_text(&mut out, &r.label);
            out.push(r.render);
            for name in r.clips.iter().chain(&r.sounds).chain(&r.fifth) {
                put_text(&mut out, name);
            }
            out.extend((r.parts.len() as u32).to_le_bytes());
            for name in r.parts.iter().flatten() {
                put_text(&mut out, name);
            }
            out.extend(r.parameter.to_le_bytes());
            out.extend((r.events.len() as u32).to_le_bytes());
            for value in r.events.iter().flatten() {
                out.extend((*value as u32).to_le_bytes());
            }
        }
        out.extend(&self.rest);
        out
    }
}

/// A stored name as the client's `Reader::Name` reads it, up to its first NUL; `None` when it refuses it.
pub(super) fn readable(stored: &[u8]) -> Option<&[u8]> {
    let name = crate::sdata::fields::cut(stored);
    (stored.len() <= MAX_NAME && bad_name(name).is_none()).then_some(name)
}

/// The same with a refused name as none, which is what the client makes of one in a `.MON` file.
pub(super) fn read(stored: &[u8]) -> &[u8] {
    readable(stored).unwrap_or_default()
}

/// The bytes to store for `name`: `base` when it reads the same; else the name, closed as `base` was
/// ([`closing_zeros`]). Refused when the client would read something else.
pub(super) fn stored(name: Vec<u8>, base: &[u8], at: impl FnOnce() -> String) -> Result<Vec<u8>> {
    if read(base) == name {
        return Ok(base.to_vec());
    }
    if read(&name) != name {
        return Err(no_file_name(&at(), &name));
    }
    let closed = [name.as_slice(), closing_zeros(base)].concat();
    Ok(if closed.len() <= MAX_NAME {
        closed
    } else {
        name
    })
}

/// The zero bytes a stored name ends with, when nothing else follows its text: the names of a `.MLT` and a `.ITM`
/// file carry one, a `.MON` file's none. A name typed over one is closed the same way, so the file keeps its own
/// form and the old name typed again gives the old bytes.
fn closing_zeros(base: &[u8]) -> &[u8] {
    let tail = &base[crate::sdata::fields::cut(base).len()..];
    if tail.iter().all(|&b| b == 0) {
        tail
    } else {
        &[]
    }
}

pub(super) fn no_file_name(at: &str, name: &[u8]) -> FormatError {
    FormatError::invalid(format!(
        "{at}: \"{}\" is no file name the game reads (at most {MAX_NAME} characters, without \\ / : or control characters)",
        String::from_utf8_lossy(name)
    ))
}

fn names(
    schema: &Schema,
    row: &Table,
    field: &str,
    length: usize,
    base: &[Vec<u8>],
    at: &impl Fn(&str) -> String,
) -> Result<Vec<Vec<u8>>> {
    let list = tables_of(schema, row, field)?;
    exactly(&at(field), list.len(), length)?;
    let one = |(i, name): (usize, &Table)| {
        let held = base.get(i).map_or(&[][..], Vec::as_slice);
        stored(bytes_of(schema, name, "bytes")?, held, || at(field))
    };
    list.iter().enumerate().map(one).collect()
}

pub(super) fn set_names(
    schema: &Schema,
    row: &mut Table,
    field: &str,
    names: &[Vec<u8>],
) -> Result<()> {
    let object = object_of(schema, "Name")?;
    let one = |name: &Vec<u8>| {
        let mut row = new_row(schema, object)?;
        set_bytes(schema, &mut row, "bytes", read(name))?;
        Ok(row)
    };
    let names = names.iter().map(one).collect::<Result<_>>()?;
    set(schema, row, field, tables(names))
}

pub(super) fn tables(rows: Vec<Table>) -> Value {
    Value::Vector(Vector::Tables(rows))
}
