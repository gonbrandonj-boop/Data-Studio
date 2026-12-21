//! Textures: decoding for previews and exports, and writing DDS, TGA, BMP, JPG and PNG.

pub mod codec;
pub mod gif;
pub mod import;
pub mod ktx2;
pub mod ktx2_file;
#[cfg(test)]
mod ktx2_file_tests;
pub mod legacy_read;
pub mod legacy_write;
#[cfg(test)]
pub(crate) mod legacy_write_tests;
pub mod region;
#[cfg(test)]
mod region_tests;

pub use ktx2::{TexFormat, Texture};
