//! The text files of a client and its server: how their bytes are read and written.

pub mod legacy_text;
mod text;

pub use text::{DecodedText, TextEncoding, decode_text};
