//! The world files and the settings files: TOML, INI, the registry, Lang, TSV.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::world::nworld`, `studio_formats::config`, …).

use studio_base::{error, exact};
use studio_document::tables;

pub mod config;
pub mod world;
