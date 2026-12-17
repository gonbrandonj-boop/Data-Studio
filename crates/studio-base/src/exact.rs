//! A JSON form that keeps every bit, for `#[serde(with = "…")]`: a float that a JSON number cannot hold (NaN, an
//! infinity) is text naming its bits rather than `null`.

use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserializer, Serializer};

/// An `f32` as a JSON number; NaN and the infinities as `"f32 "` and their bits in 8 hex digits. Both read back.
pub mod float {
    use super::*;

    pub fn serialize<S: Serializer>(value: &f32, to: S) -> Result<S::Ok, S::Error> {
        match value.is_finite() {
            true => to.serialize_f32(*value),
            false => to.serialize_str(&format!("f32 {:08x}", value.to_bits())),
        }
    }

    /// Only text has the escape: any other form is asked for the `f32` itself.
    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<f32, D::Error> {
        match from.is_human_readable() {
            true => from.deserialize_any(Float),
            false => from.deserialize_f32(Float),
        }
    }

    struct Float;

    // A number reads as serde reads an `f32`: through `f64`.
    impl Visitor<'_> for Float {
        type Value = f32;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a number, or \"f32 \" and 8 hex digits")
        }

        fn visit_f64<E: de::Error>(self, v: f64) -> Result<f32, E> {
            Ok(v as f32)
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<f32, E> {
            Ok(v as f32)
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<f32, E> {
            Ok(v as f32)
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<f32, E> {
            v.strip_prefix("f32 ")
                .filter(|hex| hex.len() == 8)
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .map(f32::from_bits)
                .ok_or_else(|| E::invalid_value(de::Unexpected::Str(v), &self))
        }
    }
}
