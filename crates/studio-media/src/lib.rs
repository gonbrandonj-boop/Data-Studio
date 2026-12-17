//! Pictures and sounds: the client's textures and cursors, what it plays, and the making of both from everyday files.
//!
//! `studio-formats` gives every module here its old path (`studio_formats::texture`, `studio_formats::sound`, …).

use studio_base::error;
#[cfg(test)]
use studio_sah::sah;

pub mod legacy {
    pub mod cursor;
}
pub mod sound;
pub mod texture;
