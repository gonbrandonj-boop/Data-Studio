//! Decodes a FlatBuffers buffer into a [`Value`] tree through a [`Schema`], checking every access as the C++
//! `flatbuffers::Verifier` does (bounds, alignment, offsets, string terminators, nesting depth and table count)
//! before any value is used. A field the schema does not describe makes the decode fail instead of being dropped.
//! Each table remembers where it and its fields sat (see [`Origin`]), so it can be written back the same way.

use super::schema::{BaseType, Object, Schema};
use super::value::{Origin, Scalar, Table, Value, Vector};
use super::wire::Wire;
use crate::error::{FormatError, Result};

/// The C++ `Verifier` defaults (`verifier.h`): nesting depth and total tables.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_depth: usize,
    pub max_tables: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_depth: 64,
            max_tables: 1_000_000,
        }
    }
}

struct Decoder<'a> {
    w: Wire<'a>,
    schema: &'a Schema,
    limits: Limits,
    depth: usize,
    tables: usize,
    /// Every string, vector and table position reached so far, a bit each.
    seen: Vec<u64>,
    /// Of each object, by index, which vtable slots its fields have (slot / 2), made when it is first decoded.
    slots: Vec<Option<Vec<bool>>>,
}

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(format!("FlatBuffers: {}", message.into()))
}

/// Decodes the buffer's root table as an instance of `root_object`.
pub fn decode_root(
    schema: &Schema,
    root_object: usize,
    buffer: &[u8],
    limits: Limits,
) -> Result<Table> {
    if buffer.len() >= i32::MAX as usize {
        return Err(bad("buffer too large"));
    }
    let mut d = Decoder {
        w: Wire::new(buffer),
        schema,
        limits,
        depth: 0,
        tables: 0,
        seen: vec![0; buffer.len() / 64 + 1],
        slots: vec![None; schema.objects.len()],
    };
    let root = d.w.follow(0, "root offset")?;
    d.table(root_object, root)
}

impl Decoder<'_> {
    /// Follows an offset to a string, vector or table that no other offset has reached. The client's encoders never
    /// share objects (every file they wrote re-encodes byte for byte), and decoding a shared object once per
    /// reference would let a small file expand without bound, so a second reference refuses the file.
    fn follow_once(&mut self, at: usize, what: &str) -> Result<usize> {
        let target = self.w.follow(at, what)?;
        self.first_reference(target, what)
    }

    /// [`Self::follow_once`] for a vector element (followed as `Vector::Get` does, see [`Wire::follow_element`]).
    fn follow_element_once(&mut self, at: usize, what: &str) -> Result<usize> {
        let target = self.w.follow_element(at, what)?;
        self.first_reference(target, what)
    }

    fn first_reference(&mut self, target: usize, what: &str) -> Result<usize> {
        // `follow` keeps every target inside the buffer.
        let (word, bit) = (target / 64, 1u64 << (target % 64));
        let seen = self
            .seen
            .get_mut(word)
            .ok_or_else(|| bad(format!("{what} out of bounds")))?;
        let first = *seen & bit == 0;
        *seen |= bit;
        if !first {
            return Err(FormatError::Unsupported(format!(
                "FlatBuffers: {what} at {target} is referenced more than once; shared objects are not supported"
            )));
        }
        Ok(target)
    }

    fn table(&mut self, object_index: usize, at: usize) -> Result<Table> {
        let object: &Object = self.schema.object(object_index)?;
        if object.is_struct {
            return Err(bad(format!("{} is a struct, not a table", object.name)));
        }
        self.depth += 1;
        self.tables += 1;
        if self.depth > self.limits.max_depth || self.tables > self.limits.max_tables {
            return Err(bad(
                "nesting depth or table count over the verifier's limits",
            ));
        }
        let pos = self.w.table(at)?;

        // Every slot the vtable records must belong to a schema field.
        let slots = self.slots[object_index].get_or_insert_with(|| {
            let mut slots = Vec::new();
            for f in &object.fields {
                let at = usize::from(f.offset) / 2;
                if usize::from(f.offset) % 2 == 0 {
                    slots.resize(slots.len().max(at + 1), false);
                    slots[at] = true;
                }
            }
            slots
        });
        let mut slot = 4;
        while slot + 2 <= pos.vtable_len {
            if self.w.field(pos, slot)? != 0 && !slots.get(slot / 2).copied().unwrap_or(false) {
                return Err(FormatError::Unsupported(format!(
                    "{} has a field (slot {slot}) its schema does not describe",
                    object.short_name()
                )));
            }
            slot += 2;
        }

        let count = object.fields.len();
        let mut fields = Vec::with_capacity(count);
        let mut origin = Origin {
            at,
            inline: vec![0; count],
            child: vec![0; count],
        };
        for (fi, field) in object.fields.iter().enumerate() {
            let rel = self.w.field(pos, usize::from(field.offset))?;
            if rel == 0 {
                if field.required {
                    return Err(bad(format!(
                        "{}.{} is required",
                        object.short_name(),
                        field.name
                    )));
                }
                fields.push(None);
                continue;
            }
            let at = pos.table + rel;
            origin.inline[fi] = at;
            let what = field.name.as_str();
            let value = match field.ty.base {
                b if b.is_scalar() => {
                    self.w.aligned(at, b.size(), what)?;
                    Value::Scalar(Scalar::from_le(b, self.w.bytes(at, b.size())?))
                }
                BaseType::String => {
                    let target = self.follow_once(at, what)?;
                    origin.child[fi] = target;
                    Value::String(self.w.string(target, what)?.to_vec())
                }
                BaseType::Obj => {
                    let sub_index = obj_index(field.ty.index)?;
                    let sub = self.schema.object(sub_index)?;
                    if sub.is_struct {
                        self.w.aligned(at, sub.minalign, what)?;
                        Value::Struct(self.w.bytes(at, sub.bytesize)?.to_vec())
                    } else {
                        let target = self.follow_once(at, what)?;
                        origin.child[fi] = target;
                        Value::Table(self.table(sub_index, target)?)
                    }
                }
                BaseType::Vector => {
                    let target = self.follow_once(at, what)?;
                    origin.child[fi] = target;
                    Value::Vector(self.vector(field.ty.element, field.ty.index, target, what)?)
                }
                other => {
                    return Err(FormatError::Unsupported(format!(
                        "{}.{} has type {}",
                        object.short_name(),
                        field.name,
                        other.fbs_name()
                    )));
                }
            };
            fields.push(Some(value));
        }
        self.depth -= 1;
        Ok(Table {
            object: object_index,
            fields,
            origin: Some(Box::new(origin)),
            made_from: None,
            copied_from: None,
        })
    }

    fn vector(&mut self, element: BaseType, index: i32, at: usize, what: &str) -> Result<Vector> {
        match element {
            b if b.is_scalar() => {
                let (start, count) = self.w.vector(at, b.size(), what)?;
                Ok(Vector::Scalars {
                    base: b,
                    bytes: self.w.bytes(start, count * b.size())?.to_vec(),
                })
            }
            BaseType::String => {
                let (start, count) = self.w.vector(at, 4, what)?;
                let mut items = Vec::with_capacity(count);
                let mut positions = Vec::with_capacity(count);
                for i in 0..count {
                    let target = self.follow_element_once(start + 4 * i, what)?;
                    positions.push(target);
                    items.push(self.w.string(target, what)?.to_vec());
                }
                Ok(Vector::Strings {
                    items,
                    at: positions,
                })
            }
            BaseType::Obj => {
                let sub_index = obj_index(index)?;
                let sub = self.schema.object(sub_index)?;
                if sub.is_struct {
                    let size = sub.bytesize;
                    let (start, count) = self.w.vector(at, size, what)?;
                    Ok(Vector::Structs {
                        object: sub_index,
                        bytes: self.w.bytes(start, count * size)?.to_vec(),
                    })
                } else {
                    let (start, count) = self.w.vector(at, 4, what)?;
                    let mut out = Vec::with_capacity(count);
                    for i in 0..count {
                        let target = self.follow_element_once(start + 4 * i, what)?;
                        out.push(self.table(sub_index, target)?);
                    }
                    Ok(Vector::Tables(out))
                }
            }
            other => Err(FormatError::Unsupported(format!(
                "vector of {} in {what}",
                other.fbs_name()
            ))),
        }
    }
}

fn obj_index(index: i32) -> Result<usize> {
    usize::try_from(index).map_err(|_| bad("object field without an object index"))
}
