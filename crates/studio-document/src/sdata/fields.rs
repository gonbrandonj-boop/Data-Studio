//! Moving values between a legacy record's bytes and a table row, by the field's name (the per-build layout
//! renumbers fields, never renames them).

use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Scalar, Schema, Table, Value, Vector};
use crate::tables::text::CodePage;

/// Where a table field lives in a legacy record.
#[derive(Debug, Clone, Copy)]
pub enum Slot {
    /// A little-endian integer of `width` bytes at `at`.
    Int { at: usize, width: usize },
    /// `count` little-endian integers of `width` bytes, `stride` bytes apart from `at`.
    List {
        at: usize,
        stride: usize,
        count: usize,
        width: usize,
    },
}

pub const fn int(at: usize, width: usize) -> Slot {
    Slot::Int { at, width }
}

pub const fn list(at: usize, stride: usize, count: usize, width: usize) -> Slot {
    Slot::List {
        at,
        stride,
        count,
        width,
    }
}

pub fn read_int(raw: &[u8], at: usize, width: usize) -> u64 {
    raw[at..at + width]
        .iter()
        .rev()
        .fold(0, |v, &b| (v << 8) | u64::from(b))
}

pub fn write_int(raw: &mut [u8], at: usize, width: usize, value: u64) {
    for (i, b) in raw[at..at + width].iter_mut().enumerate() {
        *b = (value >> (8 * i)) as u8;
    }
}

pub fn object_of(schema: &Schema, name: &str) -> Result<usize> {
    schema
        .object_index(name)
        .ok_or_else(|| FormatError::invalid(format!("the layout has no {name}")))
}

pub fn new_row(schema: &Schema, object: usize) -> Result<Table> {
    Ok(Table::new(object, schema.object(object)?.fields.len()))
}

pub fn field<'a>(schema: &'a Schema, row: &Table, name: &str) -> Result<(usize, &'a Field)> {
    let object = schema.object(row.object)?;
    let index = object.field_index(name).ok_or_else(|| {
        FormatError::invalid(format!(
            "the layout's {} has no field {name}",
            object.short_name()
        ))
    })?;
    Ok((index, &object.fields[index]))
}

pub fn set(schema: &Schema, row: &mut Table, name: &str, value: Value) -> Result<()> {
    let (index, _) = field(schema, row, name)?;
    row.fields[index] = Some(value);
    Ok(())
}

pub fn get<'a>(schema: &Schema, row: &'a Table, name: &str) -> Result<Option<&'a Value>> {
    let (index, _) = field(schema, row, name)?;
    Ok(row.fields.get(index).and_then(Option::as_ref))
}

/// A number field's bits (a negative or a float as its bit pattern): an absent one is its default.
pub fn int_of(schema: &Schema, row: &Table, name: &str) -> Result<u64> {
    let (index, f) = field(schema, row, name)?;
    match row.fields.get(index).and_then(Option::as_ref) {
        None => Ok(f.default_integer as u64),
        Some(Value::Scalar(s)) => Ok(s.bits),
        Some(_) => Err(FormatError::invalid(format!("{name} is not a number"))),
    }
}

/// [`int_of`] with its sign.
pub fn signed_of(schema: &Schema, row: &Table, name: &str) -> Result<i64> {
    let (_, f) = field(schema, row, name)?;
    let value = Scalar::new(f.ty.base, int_of(schema, row, name)?).as_i64();
    value.ok_or_else(|| FormatError::invalid(format!("{name} is not a whole number")))
}

/// Whether a number field the layout has holds something else than its default.
pub fn is_set(schema: &Schema, row: &Table, name: &str) -> Result<bool> {
    let object = schema.object(row.object)?;
    let Some(index) = object.field_index(name) else {
        return Ok(false);
    };
    let f = &object.fields[index];
    Ok(match row.fields.get(index).and_then(Option::as_ref) {
        Some(Value::Scalar(s)) => !s.equals_default(f.default_integer, f.default_real),
        _ => false,
    })
}

/// Those of `slots` the layout of `object` has a live field for: the built-in layout has all of a legacy record's, a
/// game's has none of the values its client takes from elsewhere (absent there, or deprecated).
pub fn live_slots(
    schema: &Schema,
    object: usize,
    slots: &[(&'static str, Slot)],
) -> Result<Vec<(&'static str, Slot)>> {
    let object = schema.object(object)?;
    let live = |name: &str| {
        let at = object.field_index(name);
        at.is_some_and(|at| !object.fields[at].deprecated)
    };
    Ok(slots.iter().copied().filter(|(n, _)| live(n)).collect())
}

/// A string or byte-list field's bytes (an absent one is empty).
pub fn bytes_of(schema: &Schema, row: &Table, name: &str) -> Result<Vec<u8>> {
    match get(schema, row, name)? {
        None => Ok(Vec::new()),
        Some(Value::String(b)) | Some(Value::Vector(Vector::Scalars { bytes: b, .. })) => {
            Ok(b.clone())
        }
        Some(_) => Err(FormatError::invalid(format!("{name} is not text"))),
    }
}

/// A list-of-tables field (an absent one is empty).
pub fn tables_of<'a>(schema: &Schema, row: &'a Table, name: &str) -> Result<&'a [Table]> {
    match get(schema, row, name)? {
        None => Ok(&[]),
        Some(Value::Vector(Vector::Tables(rows))) => Ok(rows),
        Some(_) => Err(FormatError::invalid(format!(
            "{name} is not a list of tables"
        ))),
    }
}

/// The rows of the list `name`, to be changed.
pub fn tables_mut<'a>(schema: &Schema, row: &'a mut Table, name: &str) -> Result<&'a mut [Table]> {
    let (at, _) = field(schema, row, name)?;
    Ok(match &mut row.fields[at] {
        Some(Value::Vector(Vector::Tables(rows))) => rows,
        _ => &mut [],
    })
}

/// Sets an integer field as the client's FlatBuffers builder does: a value equal to the default is left absent.
pub fn set_int(schema: &Schema, row: &mut Table, name: &str, value: u64) -> Result<()> {
    let (index, f) = field(schema, row, name)?;
    let scalar = Scalar::new(f.ty.base, value);
    row.fields[index] = (!scalar.equals_default(f.default_integer, f.default_real))
        .then_some(Value::Scalar(scalar));
    Ok(())
}

/// Sets a list of integers (written by the client's builder even when empty).
pub fn set_list(schema: &Schema, row: &mut Table, name: &str, values: &[u64]) -> Result<()> {
    let (index, f) = field(schema, row, name)?;
    let width = f.ty.element.size();
    let bytes = values
        .iter()
        .flat_map(|v| v.to_le_bytes().into_iter().take(width))
        .collect();
    row.fields[index] = Some(Value::Vector(Vector::Scalars {
        base: f.ty.element,
        bytes,
    }));
    Ok(())
}

/// A list of integers (an absent one is empty).
pub fn list_of(schema: &Schema, row: &Table, name: &str) -> Result<Vec<u64>> {
    let (_, f) = field(schema, row, name)?;
    let width = f.ty.element.size().max(1);
    match get(schema, row, name)? {
        None => Ok(Vec::new()),
        Some(Value::Vector(Vector::Scalars { bytes, .. })) => Ok(bytes
            .chunks_exact(width)
            .map(|c| read_int(c, 0, width))
            .collect()),
        Some(_) => Err(FormatError::invalid(format!(
            "{name} is not a list of integers"
        ))),
    }
}

/// Sets a byte-list field (written by the client's builder even when empty).
pub fn set_bytes(schema: &Schema, row: &mut Table, name: &str, bytes: &[u8]) -> Result<()> {
    let value = Vector::Scalars {
        base: BaseType::UByte,
        bytes: bytes.to_vec(),
    };
    set(schema, row, name, Value::Vector(value))
}

/// Where a struct's member is, and its size.
type Place = (usize, usize);

/// The struct `name` lists: its object index, its size, and where each of `members` sits in it.
fn struct_layout<const N: usize>(
    schema: &Schema,
    row: &Table,
    name: &str,
    members: [&str; N],
) -> Result<(usize, usize, [Place; N])> {
    let (_, f) = field(schema, row, name)?;
    let object = usize::try_from(f.ty.index)
        .map_err(|_| FormatError::invalid(format!("{name} is not a list of structs")))?;
    let layout = schema.object(object)?;
    let mut places = [(0, 0); N];
    for (place, member) in places.iter_mut().zip(members) {
        let index = layout.field_index(member).ok_or_else(|| {
            FormatError::invalid(format!("{} has no field {member}", layout.short_name()))
        })?;
        let m = &layout.fields[index];
        *place = (usize::from(m.offset), m.ty.base.size());
    }
    Ok((object, layout.bytesize, places))
}

/// A list of structs, each as its `members`' values (an absent list is empty).
pub fn structs_of<const N: usize>(
    schema: &Schema,
    row: &Table,
    name: &str,
    members: [&str; N],
) -> Result<Vec<[u64; N]>> {
    let (_, size, places) = struct_layout(schema, row, name, members)?;
    match get(schema, row, name)? {
        None => Ok(Vec::new()),
        Some(Value::Vector(Vector::Structs { bytes, .. })) => Ok(bytes
            .chunks_exact(size.max(1))
            .map(|c| places.map(|(at, width)| read_int(c, at, width)))
            .collect()),
        Some(_) => Err(FormatError::invalid(format!(
            "{name} is not a list of structs"
        ))),
    }
}

/// Sets a list of structs from their `members`' values (padding is 0, as the client's builder writes it).
pub fn set_structs<const N: usize>(
    schema: &Schema,
    row: &mut Table,
    name: &str,
    members: [&str; N],
    values: &[[u64; N]],
) -> Result<()> {
    let (object, size, places) = struct_layout(schema, row, name, members)?;
    let mut bytes = vec![0u8; size * values.len()];
    for (raw, value) in bytes.chunks_exact_mut(size.max(1)).zip(values) {
        for ((at, width), v) in places.into_iter().zip(value) {
            write_int(raw, at, width, *v);
        }
    }
    let value = Vector::Structs { object, bytes };
    set(schema, row, name, Value::Vector(value))
}

/// Refuses a list that is not `count` long.
pub fn exactly(name: &str, found: usize, count: usize) -> Result<()> {
    if found == count {
        return Ok(());
    }
    Err(FormatError::invalid(format!(
        "{name} holds {found} values, not {count}"
    )))
}

/// The record count of a table whose reader uses the count's low word. Refused: more records than it can say.
pub fn word_count(records: usize) -> Result<[u8; 4]> {
    u16::try_from(records)
        .map(|n| u32::from(n).to_le_bytes())
        .map_err(|_| FormatError::invalid(format!("{records} records: an SData holds 65535")))
}

/// Sets each slotted field of `row` from `raw`.
pub fn fill(schema: &Schema, row: &mut Table, raw: &[u8], slots: &[(&str, Slot)]) -> Result<()> {
    for &(name, slot) in slots {
        match slot {
            Slot::Int { at, width } => set_int(schema, row, name, read_int(raw, at, width))?,
            Slot::List {
                at,
                stride,
                count,
                width,
            } => {
                let values: Vec<u64> = (0..count)
                    .map(|i| read_int(raw, at + i * stride, width))
                    .collect();
                set_list(schema, row, name, &values)?;
            }
        }
    }
    Ok(())
}

/// Writes each slotted field of `row` into `raw` (an absent integer as its default), in slot order. Refused: a list
/// of another length than its slot.
pub fn store(schema: &Schema, row: &Table, raw: &mut [u8], slots: &[(&str, Slot)]) -> Result<()> {
    for &(name, slot) in slots {
        match slot {
            Slot::Int { at, width } => write_int(raw, at, width, int_of(schema, row, name)?),
            Slot::List {
                at,
                stride,
                count,
                width,
            } => {
                let values = list_of(schema, row, name)?;
                exactly(name, values.len(), count)?;
                for (i, v) in values.into_iter().enumerate() {
                    write_int(raw, at + i * stride, width, v);
                }
            }
        }
    }
    Ok(())
}

/// The slotted fields whose value in `raw` is not the one `row` holds.
pub(crate) fn differing(
    schema: &Schema,
    row: &Table,
    raw: &[u8],
    slots: &[(&str, Slot)],
) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for &(name, slot) in slots {
        let same = match slot {
            Slot::Int { at, width } => {
                read_int(raw, at, width) == int_of(schema, row, name)? & mask(width)
            }
            Slot::List {
                at,
                stride,
                count,
                width,
            } => {
                let values = list_of(schema, row, name)?;
                values.len() == count
                    && values
                        .iter()
                        .enumerate()
                        .all(|(i, &v)| read_int(raw, at + i * stride, width) == v & mask(width))
            }
        };
        if !same {
            out.push(name.to_owned());
        }
    }
    Ok(out)
}

fn mask(width: usize) -> u64 {
    if width >= 8 {
        u64::MAX
    } else {
        (1u64 << (8 * width)) - 1
    }
}

/// Copies the named fields from `from` (a row of `from_schema`) to `to`, by name.
pub fn copy(
    from_schema: &Schema,
    from: &Table,
    schema: &Schema,
    to: &mut Table,
    names: &[&str],
) -> Result<()> {
    for name in names {
        let value = get(from_schema, from, name)?.cloned();
        let (index, _) = field(schema, to, name)?;
        to.fields[index] = value;
    }
    Ok(())
}

/// A legacy count as the client's reader checks it: at most `limit`, and
/// `count * width` bytes must remain.
pub fn count(r: &mut ByteReader<'_>, limit: u32, width: usize) -> Result<usize> {
    let value = r.u32()?;
    if value > limit || u64::from(value) * width as u64 > r.remaining() as u64 {
        return Err(FormatError::invalid(format!(
            "count {value} at byte {} exceeds the data",
            r.position() - 4
        )));
    }
    Ok(value as usize)
}

/// The bytes of a stored text up to its first NUL (how the client reads it as a C string).
pub fn cut(stored: &[u8]) -> &[u8] {
    &stored[..stored.iter().position(|&b| b == 0).unwrap_or(stored.len())]
}

/// The stored bytes for a text whose read value is `text`: `base` (the base file's stored bytes) when it reads back the
/// same under `read`, else `text` and a NUL (nothing for an empty text).
pub fn stored_text(text: &[u8], base: Option<&[u8]>, read: fn(&[u8]) -> &[u8]) -> Vec<u8> {
    match base {
        Some(b) if read(b) == text => b.to_vec(),
        _ if text.is_empty() => Vec::new(),
        _ => [text, &[0]].concat(),
    }
}

/// `text` in `page`, a character it lacks as `?`; the flag says whether any was replaced.
pub fn encode_lossy(page: CodePage, text: &str) -> (Vec<u8>, bool) {
    let mut lossy = false;
    let mut out = Vec::with_capacity(text.len());
    let mut buf = [0u8; 4];
    for c in text.chars() {
        match page.encode_exact(c.encode_utf8(&mut buf)) {
            Ok(b) => out.extend_from_slice(&b),
            Err(_) => {
                lossy = true;
                out.push(b'?');
            }
        }
    }
    (out, lossy)
}

/// The stored bytes of a `string` field's text: `base` when it reads the same, else the text in `page` and a NUL. Adds
/// `place` to `lossy` when a character has no form in the code page.
pub fn stored_string(
    page: CodePage,
    text: &[u8],
    base: Option<&[u8]>,
    place: impl FnOnce() -> String,
    lossy: &mut Vec<String>,
) -> Vec<u8> {
    let text = String::from_utf8_lossy(text);
    match base {
        Some(b) if page.decode_lossy(cut(b)) == text => b.to_vec(),
        _ => {
            let (bytes, replaced) = encode_lossy(page, &text);
            if replaced {
                lossy.push(place());
            }
            stored_text(&bytes, None, cut)
        }
    }
}

/// Reads a length-prefixed text as stored.
pub fn take_text(r: &mut ByteReader<'_>) -> Result<Vec<u8>> {
    let length = r.u32()? as usize;
    Ok(r.take(length)?.to_vec())
}

/// Writes a length-prefixed text.
pub fn put_text(out: &mut Vec<u8>, text: &[u8]) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text);
}
