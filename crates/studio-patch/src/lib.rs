//! What the studio gives out: a release's manifest, scripts and checks, and the patches for old clients.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::release`, `studio_formats::patch`).

#[cfg(test)]
use studio_base::Result;
#[cfg(test)]
use studio_base::crypto;
use studio_base::{error, file_name, fileio};
use studio_sah::sah;

pub mod patch;
