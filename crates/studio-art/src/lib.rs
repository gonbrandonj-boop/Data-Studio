//! What the client draws: models, skeletons, movements and effects, the old clients' own files of them and their worlds.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::model`, `studio_formats::legacy`, …).

use studio_base::{Result, error, fb, file_name};
use studio_media::texture;
#[cfg(test)]
use studio_sah::sah;
use studio_tables::{sdata, world};

pub mod edit;
pub mod effect;
pub mod legacy;
pub mod model;
pub mod scene;

use studio_tables::tables;
