//! Paths into a decoded value tree, and navigation along them. A path is a list of steps from the root table:
//! a field name (into a table or struct) or an index (into a vector or a struct's fixed array).
//!
//! Struct values are raw bytes; stepping into a struct field narrows to that field's byte range, so edits inside
//! structs write the bytes in place and leave the rest of the struct untouched.

use serde::{Deserialize, Serialize};

use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Schema, Table, Value, Vector};
use crate::tables::item_record::{self, Stat};

/// One step of a path.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Step {
    Index(usize),
    Field(String),
}

pub type Path = Vec<Step>;

/// The type of an inline byte range inside a struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inline {
    Scalar(BaseType),
    Struct(usize),
    /// A fixed-size array inside a struct: element type (scalar base or struct object) and length.
    Array {
        element: BaseType,
        object: Option<usize>,
        len: usize,
    },
}

impl Inline {
    pub fn size(&self, schema: &Schema) -> Result<usize> {
        Ok(match *self {
            Self::Scalar(b) => b.size(),
            Self::Struct(o) => schema.object(o)?.bytesize,
            Self::Array {
                element,
                object,
                len,
            } => {
                len * match object {
                    Some(o) => schema.object(o)?.bytesize,
                    None => element.size(),
                }
            }
        })
    }
}

/// Where a path ends, read-only.
#[derive(Debug, Clone, Copy)]
pub enum At<'a> {
    Table(&'a Table),
    /// A table field slot: the table and the field's index (the value may be absent).
    Slot(&'a Table, usize),
    Vector(&'a Vector),
    /// An element of a vector of scalars or strings.
    Element(&'a Vector, usize),
    Bytes(&'a [u8], Inline),
}

/// Where a path ends, mutable.
#[derive(Debug)]
pub enum AtMut<'a> {
    Table(&'a mut Table),
    Slot(&'a mut Table, usize),
    Vector(&'a mut Vector),
    Element(&'a mut Vector, usize),
    Bytes(&'a mut [u8], Inline),
}

fn bad_path(message: impl Into<String>) -> FormatError {
    FormatError::invalid(format!("path: {}", message.into()))
}

fn field_index(schema: &Schema, table: &Table, name: &str) -> Result<usize> {
    let object = schema.object(table.object)?;
    object
        .field_index(name)
        .ok_or_else(|| bad_path(format!("{} has no field {name}", object.short_name())))
}

/// The value of an item's record that `name` is a column of, and the record's field; `None` for a field of the table.
fn record_stat(schema: &Schema, table: &Table, name: &str) -> Option<(usize, &'static Stat)> {
    let object = schema.object(table.object).ok()?;
    let stat = item_record::stats(object).find(|s| s.name == name)?;
    Some((object.field_index(item_record::RECORD)?, stat))
}

fn no_record(stat: &Stat) -> FormatError {
    bad_path(format!("this item has no record to hold {}", stat.name))
}

/// The byte range and inline type of struct field `name` of struct object `object`.
pub fn struct_field(schema: &Schema, object: usize, name: &str) -> Result<(usize, usize, Inline)> {
    let obj = schema.object(object)?;
    let field = obj
        .fields
        .iter()
        .find(|f| f.name == name)
        .ok_or_else(|| bad_path(format!("{} has no field {name}", obj.short_name())))?;
    let inline = inline_of(schema, field)?;
    let start = usize::from(field.offset);
    Ok((start, start + inline.size(schema)?, inline))
}

/// The inline type of a struct field.
pub fn inline_of(_schema: &Schema, field: &crate::fb::Field) -> Result<Inline> {
    Ok(match field.ty.base {
        b if b.is_scalar() => Inline::Scalar(b),
        BaseType::Obj => Inline::Struct(
            usize::try_from(field.ty.index).map_err(|_| bad_path("bad struct index"))?,
        ),
        BaseType::Array => Inline::Array {
            element: field.ty.element,
            object: (field.ty.element == BaseType::Obj)
                .then(|| usize::try_from(field.ty.index).ok())
                .flatten(),
            len: usize::from(field.ty.fixed_length),
        },
        other => {
            return Err(bad_path(format!(
                "struct field of type {}",
                other.fbs_name()
            )));
        }
    })
}

fn array_element(
    schema: &Schema,
    element: BaseType,
    object: Option<usize>,
    len: usize,
    index: usize,
) -> Result<(usize, usize, Inline)> {
    if index >= len {
        return Err(bad_path(format!(
            "index {index} past the array's {len} elements"
        )));
    }
    let (size, inline) = match object {
        Some(o) => (schema.object(o)?.bytesize, Inline::Struct(o)),
        None => (element.size(), Inline::Scalar(element)),
    };
    Ok((index * size, (index + 1) * size, inline))
}

/// A slot holding a container is transparent to the next step: the slot's table, vector or struct.
fn enter_slot<'a>(schema: &Schema, t: &'a Table, i: usize) -> Result<At<'a>> {
    match &t.fields[i] {
        Some(Value::Table(sub)) => Ok(At::Table(sub)),
        Some(Value::Vector(v)) => Ok(At::Vector(v)),
        Some(Value::Struct(bytes)) => {
            let obj = schema.object(t.object)?;
            let index =
                usize::try_from(obj.fields[i].ty.index).map_err(|_| bad_path("bad struct"))?;
            Ok(At::Bytes(bytes, Inline::Struct(index)))
        }
        None => Err(bad_path("step into an absent field")),
        Some(_) => Err(bad_path("step into a scalar or string")),
    }
}

/// Follows `path` from `root`.
pub fn resolve<'a>(schema: &Schema, root: &'a Table, path: &[Step]) -> Result<At<'a>> {
    let mut at = At::Table(root);
    for step in path {
        if let At::Slot(t, i) = at {
            at = enter_slot(schema, t, i)?;
        }
        at = match (at, step) {
            (At::Table(t), Step::Field(name)) => match record_stat(schema, t, name) {
                Some((i, stat)) => match &t.fields[i] {
                    Some(Value::Vector(Vector::Scalars { bytes, .. })) => At::Bytes(
                        bytes.get(stat.range()).ok_or_else(|| no_record(stat))?,
                        Inline::Scalar(stat.base),
                    ),
                    _ => return Err(no_record(stat)),
                },
                None => At::Slot(t, field_index(schema, t, name)?),
            },
            (At::Vector(v), Step::Index(i)) => vector_element(schema, v, *i)?,
            (At::Bytes(bytes, Inline::Struct(o)), Step::Field(name)) => {
                let (s, e, inline) = struct_field(schema, o, name)?;
                At::Bytes(
                    bytes
                        .get(s..e)
                        .ok_or_else(|| bad_path("struct too short"))?,
                    inline,
                )
            }
            (
                At::Bytes(
                    bytes,
                    Inline::Array {
                        element,
                        object,
                        len,
                    },
                ),
                Step::Index(i),
            ) => {
                let (s, e, inline) = array_element(schema, element, object, len, *i)?;
                At::Bytes(
                    bytes.get(s..e).ok_or_else(|| bad_path("array too short"))?,
                    inline,
                )
            }
            (_, step) => return Err(bad_path(format!("cannot take step {step:?} here"))),
        };
    }
    Ok(at)
}

/// Like [`resolve`], but a final slot holding a container is entered (a path naming a vector field gives the
/// vector).
pub fn resolve_container<'a>(schema: &Schema, root: &'a Table, path: &[Step]) -> Result<At<'a>> {
    match resolve(schema, root, path)? {
        At::Slot(t, i)
            if !matches!(
                t.fields[i],
                None | Some(Value::Scalar(_)) | Some(Value::String(_))
            ) =>
        {
            enter_slot(schema, t, i)
        }
        other => Ok(other),
    }
}

fn vector_element<'a>(schema: &Schema, v: &'a Vector, i: usize) -> Result<At<'a>> {
    match v {
        Vector::Tables(items) => items
            .get(i)
            .map(At::Table)
            .ok_or_else(|| bad_path(format!("row {i} does not exist"))),
        Vector::Structs { object, bytes } => {
            let size = schema.object(*object)?.bytesize;
            let s = i
                .checked_mul(size)
                .ok_or_else(|| bad_path("index overflow"))?;
            bytes
                .get(s..s + size)
                .map(|b| At::Bytes(b, Inline::Struct(*object)))
                .ok_or_else(|| bad_path(format!("element {i} does not exist")))
        }
        Vector::Scalars { .. } | Vector::Strings { .. } => {
            if i < v.len(1) {
                Ok(At::Element(v, i))
            } else {
                Err(bad_path(format!("element {i} does not exist")))
            }
        }
    }
}

/// Follows `path` from `root` for writing. Mirrors [`resolve`].
pub fn resolve_mut<'a>(schema: &Schema, root: &'a mut Table, path: &[Step]) -> Result<AtMut<'a>> {
    let mut at = AtMut::Table(root);
    for step in path {
        // A slot holding a container is transparent to the next step.
        at = match at {
            AtMut::Slot(t, i) => {
                let struct_index = {
                    let obj = schema.object(t.object)?;
                    usize::try_from(obj.fields[i].ty.index).ok()
                };
                match t.fields[i].as_mut() {
                    Some(Value::Table(sub)) => AtMut::Table(sub),
                    Some(Value::Vector(v)) => AtMut::Vector(v),
                    Some(Value::Struct(bytes)) => AtMut::Bytes(
                        bytes,
                        Inline::Struct(struct_index.ok_or_else(|| bad_path("bad struct"))?),
                    ),
                    None => return Err(bad_path("step into an absent field")),
                    Some(_) => return Err(bad_path("step into a scalar or string")),
                }
            }
            other => other,
        };
        at =
            match (at, step) {
                (AtMut::Table(t), Step::Field(name)) => match record_stat(schema, t, name) {
                    Some((i, stat)) => match &mut t.fields[i] {
                        Some(Value::Vector(Vector::Scalars { bytes, .. })) => AtMut::Bytes(
                            bytes.get_mut(stat.range()).ok_or_else(|| no_record(stat))?,
                            Inline::Scalar(stat.base),
                        ),
                        _ => return Err(no_record(stat)),
                    },
                    None => {
                        let i = field_index(schema, t, name)?;
                        AtMut::Slot(t, i)
                    }
                },
                (AtMut::Vector(v), Step::Index(i)) => {
                    let i = *i;
                    match v {
                        Vector::Tables(items) => {
                            let len = items.len();
                            AtMut::Table(items.get_mut(i).ok_or_else(|| {
                                bad_path(format!("row {i} of {len} does not exist"))
                            })?)
                        }
                        Vector::Structs { object, bytes } => {
                            let object = *object;
                            let size = schema.object(object)?.bytesize;
                            let s = i
                                .checked_mul(size)
                                .ok_or_else(|| bad_path("index overflow"))?;
                            let slice = bytes
                                .get_mut(s..s + size)
                                .ok_or_else(|| bad_path(format!("element {i} does not exist")))?;
                            AtMut::Bytes(slice, Inline::Struct(object))
                        }
                        other => {
                            if i < other.len(1) {
                                AtMut::Element(other, i)
                            } else {
                                return Err(bad_path(format!("element {i} does not exist")));
                            }
                        }
                    }
                }
                (AtMut::Bytes(bytes, Inline::Struct(o)), Step::Field(name)) => {
                    let (s, e, inline) = struct_field(schema, o, name)?;
                    AtMut::Bytes(
                        bytes
                            .get_mut(s..e)
                            .ok_or_else(|| bad_path("struct too short"))?,
                        inline,
                    )
                }
                (
                    AtMut::Bytes(
                        bytes,
                        Inline::Array {
                            element,
                            object,
                            len,
                        },
                    ),
                    Step::Index(i),
                ) => {
                    let (s, e, inline) = array_element(schema, element, object, len, *i)?;
                    AtMut::Bytes(
                        bytes
                            .get_mut(s..e)
                            .ok_or_else(|| bad_path("array too short"))?,
                        inline,
                    )
                }
                (_, step) => return Err(bad_path(format!("cannot take step {step:?} here"))),
            };
    }
    Ok(at)
}
