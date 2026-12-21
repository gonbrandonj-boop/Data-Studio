//! The model file a replacement is made from: a `.glb` as it is; an `.fbx` as the `.glb` the studio makes of it
//! ([`studio_formats::model::fbx`]), with the pictures it does not keep read beside it. Whatever the file, what comes of
//! it is read by the `.glb` reader, with the client's own limits.

use std::io::{Error, ErrorKind};
use std::path::Path;

use studio_formats::model::fbx::{self, MAX_FBX_BYTES, MAX_SIDE_FILE_BYTES};
use studio_formats::model::obj::beside;

use super::import::read_own;
use crate::error::CommandResult;
use crate::state::AppState;

/// A model file as a `.glb`.
pub(super) struct Source {
    pub glb: Vec<u8>,
    /// What the file is and what of it was passed over; empty for a `.glb`.
    pub notes: Vec<String>,
}

/// The file at `path`: an `.fbx` by its name's ending, any other read as a `.glb` of at most `most` bytes.
pub(super) fn read(state: &AppState, path: &Path, most: u64) -> CommandResult<Source> {
    let fbx = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fbx"));
    if !fbx {
        return Ok(Source {
            glb: read_own(state, path, most)?,
            notes: Vec::new(),
        });
    }
    let bytes = read_own(state, path, MAX_FBX_BYTES)?;
    let folder = path.parent().unwrap_or(Path::new(""));
    // The .fbx names its pictures by paths of the computer it was made on: only a file of that name in its own folder
    // is read, opened as any file of the user's is.
    let mut open = |name: &str| {
        let name = beside(name).map_err(Error::other)?;
        let at = folder.join(name);
        if !at.is_file() {
            return Err(Error::from(ErrorKind::NotFound));
        }
        read_own(state, &at, MAX_SIDE_FILE_BYTES).map_err(|e| Error::other(e.message))
    };
    let made = fbx::to_glb(&bytes, &mut open)?;
    Ok(Source {
        glb: made.glb,
        notes: made.notes,
    })
}
