//! The bounded little-endian reader and writer every world pipeline format shares.
//!
//! Every integer has an explicit width; strings are byte strings (legacy names are original code-page bytes, not
//! UTF-8), a `u32` length then the bytes, with no terminator and no NUL. Errors carry a plain message.

/// A point or direction: three `f32`, y up (`Point3`).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Vec3 {
    #[serde(with = "crate::exact::float")]
    pub x: f32,
    #[serde(with = "crate::exact::float")]
    pub y: f32,
    #[serde(with = "crate::exact::float")]
    pub z: f32,
}

/// A legacy placement: position, forward and up (`WldObject`, 36 bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Object {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {}
