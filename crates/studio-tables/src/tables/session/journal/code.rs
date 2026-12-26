//! A step as bytes, and the same step out of them: every value with all it holds (a row's place in the file it was read
//! from too, so a row taken out and put back is written where it was). Numbers are little-endian; a count never asks
//! for more than the bytes left can hold, and nothing nests deeper than [`DEEPEST`], so bytes that are not a step are
//! refused instead of filling the memory or the stack.

use std::sync::Arc;

use super::super::{Base, Edit, Element};
use crate::error::{FormatError, Result};
use crate::fb::value::Origin;
use crate::fb::{BaseType, Scalar, Table, Value, Vector};
use crate::sdata::Kind;
use crate::sdata::file::SDataFormat;
use crate::tables::path::Step;
use crate::tables::text::CodePage;

/// How deep values and groups may nest in a record. The tables the studio opens nest four deep.
const DEEPEST: u32 = 64;

const SLOT: u8 = 0;
const BYTES: u8 = 1;
const STR: u8 = 2;
const INSERT: u8 = 3;
const REMOVE: u8 = 4;
const GROUP: u8 = 5;
const SOURCE: u8 = 6;
const BASE: u8 = 7;

fn bad(what: &str) -> FormatError {
    FormatError::invalid(format!("the kept steps do not read: {what}"))
}

// ---- writing ----------------------------------------------------------------------------------------------------

fn put_u64(out: &mut Vec<u8>, n: u64) {
    out.extend_from_slice(&n.to_le_bytes());
}

fn put_len(out: &mut Vec<u8>, n: usize) {
    put_u64(out, n as u64);
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_len(out, bytes.len());
    out.extend_from_slice(bytes);
}

fn put_some<T: ?Sized>(out: &mut Vec<u8>, value: Option<&T>, put: impl FnOnce(&mut Vec<u8>, &T)) {
    match value {
        None => out.push(0),
        Some(value) => {
            out.push(1);
            put(out, value);
        }
    }
}

fn put_places(out: &mut Vec<u8>, places: &[usize]) {
    put_len(out, places.len());
    for &at in places {
        put_len(out, at);
    }
}

fn put_path(out: &mut Vec<u8>, path: &[Step]) {
    put_len(out, path.len());
    for step in path {
        match step {
            Step::Index(i) => {
                out.push(0);
                put_len(out, *i);
            }
            Step::Field(name) => {
                out.push(1);
                put_bytes(out, name.as_bytes());
            }
        }
    }
}

/// The number a base type is kept as. Its own list, so that a change of the order of [`BaseType`] changes no journal.
fn base_code(base: BaseType) -> u8 {
    use BaseType::*;
    match base {
        None => 0,
        UType => 1,
        Bool => 2,
        Byte => 3,
        UByte => 4,
        Short => 5,
        UShort => 6,
        Int => 7,
        UInt => 8,
        Long => 9,
        ULong => 10,
        Float => 11,
        Double => 12,
        String => 13,
        Vector => 14,
        Obj => 15,
        Union => 16,
        Array => 17,
        Vector64 => 18,
    }
}

fn base_of(code: u8) -> Result<BaseType> {
    use BaseType::*;
    Ok(match code {
        0 => None,
        1 => UType,
        2 => Bool,
        3 => Byte,
        4 => UByte,
        5 => Short,
        6 => UShort,
        7 => Int,
        8 => UInt,
        9 => Long,
        10 => ULong,
        11 => Float,
        12 => Double,
        13 => String,
        14 => Vector,
        15 => Obj,
        16 => Union,
        17 => Array,
        18 => Vector64,
        _ => return Err(bad("a type of value no table has")),
    })
}

fn put_table(out: &mut Vec<u8>, table: &Table) {
    put_len(out, table.object);
    put_len(out, table.fields.len());
    for field in &table.fields {
        put_some(out, field.as_ref(), put_value);
    }
    put_some(out, table.origin.as_deref(), |out, origin| {
        put_len(out, origin.at);
        put_places(out, &origin.inline);
        put_places(out, &origin.child);
    });
    put_some(out, table.made_from.as_ref(), |out, at| put_len(out, *at));
    put_some(out, table.copied_from.as_deref(), |out, key| {
        put_bytes(out, key.as_bytes());
    });
}

fn put_vector(out: &mut Vec<u8>, vector: &Vector) {
    match vector {
        Vector::Scalars { base, bytes } => {
            out.extend_from_slice(&[0, base_code(*base)]);
            put_bytes(out, bytes);
        }
        Vector::Structs { object, bytes } => {
            out.push(1);
            put_len(out, *object);
            put_bytes(out, bytes);
        }
        Vector::Strings { items, at } => {
            out.push(2);
            put_len(out, items.len());
            for item in items {
                put_bytes(out, item);
            }
            put_places(out, at);
        }
        Vector::Tables(tables) => {
            out.push(3);
            put_len(out, tables.len());
            for table in tables {
                put_table(out, table);
            }
        }
    }
}

fn put_value(out: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Scalar(scalar) => {
            out.extend_from_slice(&[0, base_code(scalar.base)]);
            put_u64(out, scalar.bits);
        }
        Value::String(bytes) => {
            out.push(1);
            put_bytes(out, bytes);
        }
        Value::Struct(bytes) => {
            out.push(2);
            put_bytes(out, bytes);
        }
        Value::Table(table) => {
            out.push(3);
            put_table(out, table);
        }
        Value::Vector(vector) => {
            out.push(4);
            put_vector(out, vector);
        }
    }
}

fn put_element(out: &mut Vec<u8>, element: &Element) {
    match element {
        Element::Table(table) => {
            out.push(0);
            put_table(out, table);
        }
        Element::Bytes(bytes) => {
            out.push(1);
            put_bytes(out, bytes);
        }
        Element::Str(bytes) => {
            out.push(2);
            put_bytes(out, bytes);
        }
    }
}

fn put_base(out: &mut Vec<u8>, base: &Base) {
    put_bytes(out, &base.file);
    put_some(out, base.format.as_ref(), |out, format| {
        put_bytes(out, format.kind.file_name().as_bytes());
        out.extend_from_slice(&[u8::from(format.sealed), u8::from(format.ep54)]);
        put_bytes(out, format.page.label().as_bytes());
        put_some(out, format.old.as_ref(), |out, old| put_len(out, *old));
    });
}

fn put_text(out: &mut Vec<u8>, text: Option<&str>) {
    put_some(out, text, |out, text: &str| put_bytes(out, text.as_bytes()));
}

/// `edit` as bytes. The mark of an action over several tables ([`Edit::Tag`]) is not kept: it names tables that are
/// open now, which a studio started again does not have. A group left with one step is that step, so a step and the
/// group an action made of it are the same bytes.
/// Several edits, each whole and by itself: how many, then each ([`Reader::edits`]). Unlike a group, one alone is
/// still a list of one.
pub(super) fn put_edits(out: &mut Vec<u8>, edits: &[Edit]) {
    put_len(out, edits.len());
    for edit in edits {
        put_edit(out, edit);
    }
}

pub(super) fn put_edit(out: &mut Vec<u8>, edit: &Edit) {
    match edit {
        Edit::Slot { path, old, new } => {
            out.push(SLOT);
            put_path(out, path);
            put_some(out, old.as_ref(), put_value);
            put_some(out, new.as_ref(), put_value);
        }
        Edit::Bytes { path, old, new } | Edit::Str { path, old, new } => {
            out.push(if matches!(edit, Edit::Bytes { .. }) {
                BYTES
            } else {
                STR
            });
            put_path(out, path);
            put_bytes(out, old);
            put_bytes(out, new);
        }
        Edit::Insert {
            path,
            index,
            element,
        }
        | Edit::Remove {
            path,
            index,
            element,
        } => {
            out.push(if matches!(edit, Edit::Insert { .. }) {
                INSERT
            } else {
                REMOVE
            });
            put_path(out, path);
            put_len(out, *index);
            put_element(out, element);
        }
        Edit::Group(edits) => {
            let kept: Vec<&Edit> = edits
                .iter()
                .filter(|e| !matches!(e, Edit::Tag(_)))
                .collect();
            if let [one] = kept[..] {
                return put_edit(out, one);
            }
            out.push(GROUP);
            put_len(out, kept.len());
            for edit in kept {
                put_edit(out, edit);
            }
        }
        Edit::Source { path, old, new } => {
            out.push(SOURCE);
            put_path(out, path);
            put_text(out, old.as_deref());
            put_text(out, new.as_deref());
        }
        Edit::Base { old, new } => {
            out.push(BASE);
            put_some(out, old.as_ref(), put_base);
            put_some(out, new.as_ref(), put_base);
        }
        Edit::Tag(_) => {
            out.push(GROUP);
            put_len(out, 0);
        }
    }
}

/// What a [`RECORD_PART`](super::RECORD_PART) holds after its kind and revision: the action's number, its name, and
/// the tables it changes.
pub(super) fn put_part(out: &mut Vec<u8>, group: u64, name: &str, tables: &[String]) {
    put_u64(out, group);
    put_bytes(out, name.as_bytes());
    put_len(out, tables.len());
    for table in tables {
        put_bytes(out, table.as_bytes());
    }
}

pub(super) fn put_group(out: &mut Vec<u8>, group: u64) {
    put_u64(out, group);
}

// ---- reading ----------------------------------------------------------------------------------------------------

/// The bytes of a record, read from their start.
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    depth: u32,
}

impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, depth: 0 }
    }

    /// Nothing is left: a record holds one thing, whole.
    pub(super) fn end(&self) -> Result<()> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(bad("more bytes than its step"))
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.bytes.len() {
            return Err(bad("it ends in the middle of a step"));
        }
        let (taken, rest) = self.bytes.split_at(n);
        self.bytes = rest;
        Ok(taken)
    }

    /// The revision a record was made at: the eight bytes after its kind.
    pub(super) fn revision(&mut self) -> Result<u64> {
        self.u64()
    }

    /// What [`put_part`] wrote.
    pub(super) fn part(&mut self) -> Result<(u64, String, Vec<String>)> {
        let group = self.u64()?;
        let name = self.text()?;
        let count = self.count(8)?;
        let tables = (0..count).map(|_| self.text()).collect::<Result<_>>()?;
        Ok((group, name, tables))
    }

    /// What [`put_group`] wrote.
    pub(super) fn group(&mut self) -> Result<u64> {
        self.u64()
    }

    pub(super) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u64(&mut self) -> Result<u64> {
        let mut raw = [0u8; 8];
        raw.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(raw))
    }

    fn len(&mut self) -> Result<usize> {
        usize::try_from(self.u64()?).map_err(|_| bad("a number too large for this PC"))
    }

    /// A count of things that each take `each` bytes or more: never more of them than the bytes left hold.
    fn count(&mut self, each: usize) -> Result<usize> {
        let n = self.len()?;
        if n > self.bytes.len() / each.max(1) {
            return Err(bad("a count larger than what is left of it"));
        }
        Ok(n)
    }

    fn bytes(&mut self) -> Result<Vec<u8>> {
        let n = self.len()?;
        Ok(self.take(n)?.to_vec())
    }

    fn text(&mut self) -> Result<String> {
        String::from_utf8(self.bytes()?).map_err(|_| bad("a name that is not text"))
    }

    fn some<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<Option<T>> {
        match self.u8()? {
            0 => Ok(None),
            1 => read(self).map(Some),
            _ => Err(bad("a mark that is neither there nor not there")),
        }
    }

    fn places(&mut self) -> Result<Vec<usize>> {
        let n = self.count(8)?;
        (0..n).map(|_| self.len()).collect()
    }

    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= DEEPEST {
            return Err(bad("values nested deeper than any table's"));
        }
        self.depth += 1;
        let read = read(self);
        self.depth -= 1;
        read
    }

    fn path(&mut self) -> Result<Vec<Step>> {
        let n = self.count(9)?;
        (0..n)
            .map(|_| match self.u8()? {
                0 => self.len().map(Step::Index),
                1 => self.text().map(Step::Field),
                _ => Err(bad("a step of a path that is neither a place nor a name")),
            })
            .collect()
    }

    fn table(&mut self) -> Result<Table> {
        self.deeper(|r| {
            let object = r.len()?;
            let n = r.count(1)?;
            let fields = (0..n).map(|_| r.some(Self::value)).collect::<Result<_>>()?;
            let origin = r.some(|r| {
                Ok(Box::new(Origin {
                    at: r.len()?,
                    inline: r.places()?,
                    child: r.places()?,
                }))
            })?;
            Ok(Table {
                object,
                fields,
                origin,
                made_from: r.some(Self::len)?,
                copied_from: r.some(Self::text)?.map(String::into_boxed_str),
            })
        })
    }

    fn vector(&mut self) -> Result<Vector> {
        Ok(match self.u8()? {
            0 => Vector::Scalars {
                base: base_of(self.u8()?)?,
                bytes: self.bytes()?,
            },
            1 => Vector::Structs {
                object: self.len()?,
                bytes: self.bytes()?,
            },
            2 => {
                let n = self.count(8)?;
                Vector::Strings {
                    items: (0..n).map(|_| self.bytes()).collect::<Result<_>>()?,
                    at: self.places()?,
                }
            }
            3 => {
                let n = self.count(1)?;
                Vector::Tables((0..n).map(|_| self.table()).collect::<Result<_>>()?)
            }
            _ => return Err(bad("a list of a kind no table has")),
        })
    }

    fn value(&mut self) -> Result<Value> {
        Ok(match self.u8()? {
            0 => Value::Scalar(Scalar::new(base_of(self.u8()?)?, self.u64()?)),
            1 => Value::String(self.bytes()?),
            2 => Value::Struct(self.bytes()?),
            3 => Value::Table(self.table()?),
            4 => Value::Vector(self.deeper(Self::vector)?),
            _ => return Err(bad("a value of a kind no table has")),
        })
    }

    fn element(&mut self) -> Result<Element> {
        Ok(match self.u8()? {
            0 => Element::Table(self.table()?),
            1 => Element::Bytes(self.bytes()?),
            2 => Element::Str(self.bytes()?),
            _ => return Err(bad("an element of a kind no list has")),
        })
    }

    fn base(&mut self) -> Result<Base> {
        let file: Arc<[u8]> = self.bytes()?.into();
        let format = self.some(|r| {
            let name = r.text()?;
            let kind = Kind::ALL.into_iter().find(|k| k.file_name() == name);
            let [sealed, ep54] = [r.u8()? != 0, r.u8()? != 0];
            Ok(SDataFormat {
                kind: kind.ok_or_else(|| bad("a file of a table the studio does not know"))?,
                sealed,
                ep54,
                page: CodePage::from_label(&r.text()?).map_err(|_| bad("an unknown code page"))?,
                old: r.some(Self::len)?,
            })
        })?;
        Ok(Base { file, format })
    }

    /// The step the bytes hold next.
    /// What [`put_edits`] wrote.
    pub(super) fn edits(&mut self) -> Result<Vec<Edit>> {
        let n = self.count(1)?;
        (0..n).map(|_| self.edit()).collect()
    }

    pub(super) fn edit(&mut self) -> Result<Edit> {
        let kind = self.u8()?;
        Ok(match kind {
            SLOT => Edit::Slot {
                path: self.path()?,
                old: self.some(Self::value)?,
                new: self.some(Self::value)?,
            },
            BYTES => Edit::Bytes {
                path: self.path()?,
                old: self.bytes()?,
                new: self.bytes()?,
            },
            STR => Edit::Str {
                path: self.path()?,
                old: self.bytes()?,
                new: self.bytes()?,
            },
            INSERT => Edit::Insert {
                path: self.path()?,
                index: self.len()?,
                element: self.element()?,
            },
            REMOVE => Edit::Remove {
                path: self.path()?,
                index: self.len()?,
                element: self.element()?,
            },
            GROUP => self.deeper(|r| {
                let n = r.count(1)?;
                Ok(Edit::Group(
                    (0..n).map(|_| r.edit()).collect::<Result<_>>()?,
                ))
            })?,
            SOURCE => Edit::Source {
                path: self.path()?,
                old: self.some(Self::text)?.map(String::into_boxed_str),
                new: self.some(Self::text)?.map(String::into_boxed_str),
            },
            BASE => Edit::Base {
                old: self.some(Self::base)?,
                new: self.some(Self::base)?,
            },
            _ => return Err(bad("a step of a kind this studio does not know")),
        })
    }
}

#[cfg(test)]
pub(super) fn every_base() -> impl Iterator<Item = (BaseType, Result<BaseType>)> {
    use BaseType::*;
    [
        None, UType, Bool, Byte, UByte, Short, UShort, Int, UInt, Long, ULong, Float, Double,
        String, Vector, Obj, Union, Array, Vector64,
    ]
    .into_iter()
    .map(|base| (base, base_of(base_code(base))))
}
