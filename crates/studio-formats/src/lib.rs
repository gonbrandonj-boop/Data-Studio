//! Game client data formats: the format engine behind Data Studio.
//!
//! Nothing here depends on Tauri or the UI.

pub mod evidence;
pub mod registry;

pub mod tables {
    pub use studio_tables::tables::*;
}

pub use studio_art::{edit, effect, legacy, model, scene};
pub use studio_base::{
    FormatError, Result, binary, crypto, disk, error, exact, fb, file_name, fileio, ini, share,
    table_kind,
};
pub use studio_media::{sound, texture};
pub use studio_patch::patch;
pub use studio_sah::{archive, sah};
pub use studio_tables::{sdata, server_link, server_quests, server_tables, world};
pub use studio_worldfiles::config;
