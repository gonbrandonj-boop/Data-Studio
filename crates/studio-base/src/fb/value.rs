//! A decoded FlatBuffers value tree that keeps everything needed to write the same bytes back: which fields were
//! present (a present field equal to its default is not the same as an absent one), scalars as raw little-endian
//! bits (NaN payloads and negative zero survive), strings as raw bytes, structs as their raw bytes, and where each
//! object sat in the source buffer.
//!
//! Positions matter because the C++ builder writes downward: an object created earlier sits at a higher address,
//! and a field added earlier sits higher inside its table. Replaying objects and fields in descending source
//! position reproduces whatever order the client's encoder used. Positions are bookkeeping only: equality of
//! values ignores them.

use super::schema::BaseType;

/// A scalar as its raw little-endian bits and its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scalar {
    pub base: BaseType,
    /// The value's bytes zero-extended into a `u64` (floats as their bit pattern).
    pub bits: u64,
}

impl Scalar {
    pub fn new(base: BaseType, bits: u64) -> Self {
        Self { base, bits }
    }

    /// The scalar's bytes as stored (`base.size()` bytes, little-endian).
    pub fn to_le_bytes(self) -> Vec<u8> {
        self.bits.to_le_bytes()[..self.base.size()].to_vec()
    }

    /// Reads a scalar of `base` from the start of `bytes` (callers check the length).
    pub fn from_le(base: BaseType, bytes: &[u8]) -> Self {
        let mut raw = [0u8; 8];
        raw[..base.size()].copy_from_slice(&bytes[..base.size()]);
        Self {
            base,
            bits: u64::from_le_bytes(raw),
        }
    }

    /// The value as a signed integer, for integer types.
    pub fn as_i64(self) -> Option<i64> {
        Some(match self.base {
            BaseType::Bool | BaseType::UByte | BaseType::UType => self.bits as u8 as i64,
            BaseType::Byte => self.bits as u8 as i8 as i64,
            BaseType::Short => self.bits as u16 as i16 as i64,
            BaseType::UShort => self.bits as u16 as i64,
            BaseType::Int => self.bits as u32 as i32 as i64,
            BaseType::UInt => self.bits as u32 as i64,
            BaseType::Long => self.bits as i64,
            BaseType::ULong => return i64::try_from(self.bits).ok(),
            _ => return None,
        })
    }

    pub fn as_u64(self) -> Option<u64> {
        match self.base {
            BaseType::ULong => Some(self.bits),
            _ => self.as_i64().and_then(|v| u64::try_from(v).ok()),
        }
    }

    pub fn as_f64(self) -> Option<f64> {
        match self.base {
            BaseType::Float => Some(f64::from(f32::from_bits(self.bits as u32))),
            BaseType::Double => Some(f64::from_bits(self.bits)),
            _ => None,
        }
    }

    /// True when the scalar equals the field default the C++ builder elides (`AddElement` with
    /// `force_defaults` off writes nothing when `e == def`; for floats that is IEEE equality, so NaN never equals
    /// a numeric default and -0.0 equals 0.0).
    pub fn equals_default(self, default_integer: i64, default_real: f64) -> bool {
        match self.base {
            BaseType::Float => f32::from_bits(self.bits as u32) == default_real as f32,
            BaseType::Double => f64::from_bits(self.bits) == default_real,
            BaseType::ULong => self.bits == default_integer as u64,
            _ => self.as_i64() == Some(default_integer),
        }
    }
}

/// Where a table and its fields sat in the source buffer (absolute positions; 0 = unknown or not applicable).
#[derive(Debug, Clone, Default)]
pub struct Origin {
    /// The table's own position.
    pub at: usize,
    /// Per field: the position of its inline value (scalar, struct or offset slot).
    pub inline: Vec<usize>,
    /// Per field: the position of the object an offset field points at (string, vector or table).
    pub child: Vec<usize>,
}

/// A decoded table: one slot per field of its schema object (in the schema's field order), `None` when absent.
#[derive(Debug, Clone)]
pub struct Table {
    pub object: usize,
    pub fields: Vec<Option<Value>>,
    pub origin: Option<Box<Origin>>,
    /// Of a new row in a list numbered by position: the place in the opened file of the row it was copied from or added
    /// after. Other lists' rows move, so there it says nothing.
    pub made_from: Option<usize>,
    /// Of a copied row in a table the server has too: the server's key of the first row it was copied from
    /// ([`crate::server_link::source_key`]), dropped when that row gets another key. It is never saved.
    pub copied_from: Option<Box<str>>,
}

impl Table {
    pub fn new(object: usize, field_count: usize) -> Self {
        Self {
            object,
            fields: vec![None; field_count],
            origin: None,
            made_from: None,
            copied_from: None,
        }
    }
}

impl PartialEq for Table {
    fn eq(&self, other: &Self) -> bool {
        self.object == other.object && self.fields == other.fields
    }
}

/// The elements of a vector.
#[derive(Debug, Clone)]
pub enum Vector {
    /// Scalars of one type, as their raw bytes (`count * base.size()`).
    Scalars {
        base: BaseType,
        bytes: Vec<u8>,
    },
    /// Structs of one object, as raw bytes (`count * bytesize`).
    Structs {
        object: usize,
        bytes: Vec<u8>,
    },
    /// Strings, with each string's source position when known (empty when not).
    Strings {
        items: Vec<Vec<u8>>,
        at: Vec<usize>,
    },
    Tables(Vec<Table>),
}

impl PartialEq for Vector {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Scalars { base: a, bytes: x }, Self::Scalars { base: b, bytes: y }) => {
                a == b && x == y
            }
            (
                Self::Structs {
                    object: a,
                    bytes: x,
                },
                Self::Structs {
                    object: b,
                    bytes: y,
                },
            ) => a == b && x == y,
            (Self::Strings { items: x, .. }, Self::Strings { items: y, .. }) => x == y,
            (Self::Tables(x), Self::Tables(y)) => x == y,
            _ => false,
        }
    }
}

impl Vector {
    /// Element count; `struct_size` is the struct size for struct vectors (ignored otherwise).
    pub fn len(&self, struct_size: usize) -> usize {
        match self {
            Self::Scalars { base, bytes } => bytes.len() / base.size().max(1),
            Self::Structs { bytes, .. } => bytes.len() / struct_size.max(1),
            Self::Strings { items, .. } => items.len(),
            Self::Tables(v) => v.len(),
        }
    }
}

/// A field value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Scalar(Scalar),
    /// A string's bytes, exactly as stored (not checked for UTF-8 here).
    String(Vec<u8>),
    /// An inline struct's raw bytes (`bytesize` of its object).
    Struct(Vec<u8>),
    Table(Table),
    Vector(Vector),
}
