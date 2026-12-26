//! What every format crate stands on: errors, bytes, keys, ids and the small readers that need nothing else.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::error`, …).

pub mod binary;
pub mod crypto;
pub mod disk;
pub mod error;
pub mod exact;
pub mod fb;
pub mod file_name;
pub mod fileio;
pub mod ini;
pub mod share;
pub mod table_kind;
pub mod sdata {
    pub mod envelope;
    pub mod seed;
}

pub use error::{FormatError, Result};
