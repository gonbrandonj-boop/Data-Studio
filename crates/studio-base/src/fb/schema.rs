//! Binary FlatBuffers schemas (`.bfbs`, the `reflection.fbs` format) parsed into a plain model, verified with the
//! same bounds and alignment checks as any other buffer. The kept layouts (`.bfbs` files) are
//! this format; each describes one build's shuffled field ids.
//!
//! Field slots (`VT_*`) come from `flatbuffers/reflection_generated.h` (25.12.19).

use crate::error::{FormatError, Result};

/// `reflection::BaseType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum BaseType {
    None,
    UType,
    Bool,
    Byte,
    UByte,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    Float,
    Double,
    String,
    Vector,
    Obj,
    Union,
    Array,
    Vector64,
}

impl BaseType {
    /// Inline size in bytes (`flatbuffers::GetTypeSize`); offsets are 4.
    pub fn size(self) -> usize {
        use BaseType::*;
        match self {
            None | UType | Bool | Byte | UByte => 1,
            Short | UShort => 2,
            Int | UInt | Float => 4,
            Long | ULong | Double => 8,
            String | Vector | Obj | Union => 4,
            Array => 0,
            Vector64 => 8,
        }
    }

    pub fn is_scalar(self) -> bool {
        use BaseType::*;
        matches!(
            self,
            UType
                | Bool
                | Byte
                | UByte
                | Short
                | UShort
                | Int
                | UInt
                | Long
                | ULong
                | Float
                | Double
        )
    }

    pub fn is_integer(self) -> bool {
        self.is_scalar() && !matches!(self, BaseType::Float | BaseType::Double)
    }

    /// The type's name in `.fbs` syntax (`ubyte`, `float`, ...).
    pub fn fbs_name(self) -> &'static str {
        use BaseType::*;
        match self {
            None => "none",
            UType => "utype",
            Bool => "bool",
            Byte => "byte",
            UByte => "ubyte",
            Short => "short",
            UShort => "ushort",
            Int => "int",
            UInt => "uint",
            Long => "long",
            ULong => "ulong",
            Float => "float",
            Double => "double",
            String => "string",
            Vector => "vector",
            Obj => "obj",
            Union => "union",
            Array => "array",
            Vector64 => "vector64",
        }
    }
}

/// `reflection::Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Type {
    pub base: BaseType,
    pub element: BaseType,
    /// Object (or enum) index for `Obj` and vectors of `Obj`, else -1.
    pub index: i32,
    pub fixed_length: u16,
}

/// `reflection::Field`.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Type,
    pub id: u16,
    /// Tables: the vtable slot (`4 + 2 * id`). Structs: the byte offset inside the struct.
    pub offset: u16,
    pub default_integer: i64,
    pub default_real: f64,
    pub deprecated: bool,
    pub required: bool,
    pub optional: bool,
    /// Struct fields: padding bytes after this field.
    pub padding: u16,
    /// The `order` attribute: the field's place in the source schema. `None` in schemas
    /// written before per-build layouts, where declared order is id order.
    pub order: Option<u32>,
}

/// `reflection::Object`.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub name: String,
    /// Fields as the schema stores them (sorted by name).
    pub fields: Vec<Field>,
    pub is_struct: bool,
    pub minalign: usize,
    pub bytesize: usize,
    /// Indices into `fields` in declared (source) order: by `order` when every field has one, else by id.
    pub declared: Vec<usize>,
}

impl Object {
    /// The short name (after the last `.`).
    pub fn short_name(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }

    pub fn field_index(&self, name: &str) -> Option<usize> {
        self.fields.iter().position(|f| f.name == name)
    }
}

/// A parsed `.bfbs`.
#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    pub objects: Vec<Object>,
    pub root_table: Option<String>,
    /// The tables read through it are an old client's: the item types a newer game adds mean nothing in them
    /// ([`crate::tables::item_types`]).
    pub old_client: bool,
    /// The fields of the monsters that are columns of their own file (Episode 8's `DBMonsterData.SData`,
    /// `sdata/ep8_columns.rs`), or the columns of a table opened by those its file names (`sdata/ep8_own.rs`); none
    /// in any other layout.
    pub columns: Vec<String>,
}

impl Schema {
    /// Whether the two are the same but for the monsters' fields that are a file's own ([`Self::columns`]).
    pub fn differs_in_columns(&self, other: &Self) -> bool {
        let same =
            |(a, b): (&Object, &Object)| a == b || a.name == b.name && a.short_name() == "Monster";
        !(self.columns.is_empty() && other.columns.is_empty())
            && self.objects.len() == other.objects.len()
            && self.objects.iter().zip(&other.objects).all(same)
    }

    pub fn object_index(&self, name: &str) -> Option<usize> {
        self.objects.iter().position(|o| o.name == name)
    }

    pub fn object(&self, index: usize) -> Result<&Object> {
        self.objects
            .get(index)
            .ok_or_else(|| bad(format!("object index {index} out of range")))
    }
}

fn bad(message: String) -> FormatError {
    FormatError::Invalid(format!("binary schema: {message}"))
}
