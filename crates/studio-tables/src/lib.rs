//! The tables: the ones and the legacy `.SData` as grids with the client's rules, edits with undo, the server's
//! files beside them and the links between the two.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::tables::session`, …).

#[cfg(test)]
use studio_base::Result;
use studio_base::{binary, error, fb, file_name, table_kind};
#[cfg(test)]
use studio_media::legacy;
#[cfg(test)]
use studio_sah::sah;

pub mod sdata;
pub mod server_link;
pub mod server_quests;
pub mod server_tables;
pub mod tables;
pub mod world;
