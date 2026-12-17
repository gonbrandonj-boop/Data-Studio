//! A small, safe FlatBuffers implementation: a verifying reader driven by binary schemas
//! (`.bfbs`), a value tree that keeps presence and raw bits, and a builder that lays bytes out exactly as the C++
//! `FlatBufferBuilder` does.

pub mod builder;
pub mod decode;
pub mod encode;
pub mod schema;
pub mod value;
pub mod wire;

pub use decode::{Limits, decode_root};
pub use encode::{Make, Recipes, encode_root};
pub use schema::{BaseType, Field, Object, Schema, Type};
pub use value::{Scalar, Table, Value, Vector};
