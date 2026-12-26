//! The model file a replacement is made from: a `.glb` as it is; an `.fbx`, a `.gltf` or an `.obj` as the `.glb` the
//! studio makes of it ([`studio_formats::model::fbx`], [`from_gltf`], [`obj::to_glb`]), with what it keeps outside
//! itself (pictures, a `.bin`, a `.mtl`) read beside it. Whatever the file, what comes of it is read by the `.glb`
//! reader, with the client's own limits.

use std::io::{Error, ErrorKind};
use std::path::Path;

use studio_formats::model::glb::from_gltf;
use studio_formats::model::obj::beside;
use studio_formats::model::{fbx, fbx_host, obj};

use super::import::read_own;
use crate::error::CommandResult;
use crate::state::AppState;

/// A model file as a `.glb`.
pub(super) struct Source {
    pub glb: Vec<u8>,
    /// What the file is and what of it was passed over; empty for a `.glb`.
    pub notes: Vec<String>,
}

/// An `.fbx` as a `.glb` of at most `most` bytes. Its reader is C code (ufbx) given a stranger's file, so it runs in
/// a jailed child of this exe ([`fbx_host`]), in an AppContainer profile of its own, and never in the studio's own
/// process: when the child cannot start, the file is refused with the reason. A unit test's exe is no reader, and
/// reads in place.
fn read_fbx(bytes: &[u8], open: &mut obj::Open, most: u64) -> CommandResult<fbx::FromFbx> {
    if cfg!(test) {
        return Ok(fbx::to_glb(bytes, open)?);
    }
    // No exe known: the start fails, and says so.
    let exe = std::env::current_exe().unwrap_or_default();
    let mut host = fbx_host::FbxHost::new(exe, fbx_host::PROFILE);
    host.most = usize::try_from(most).map_or(host.most, |m| m.min(host.most));
    Ok(fbx_host::to_glb(&host, bytes, open)?)
}

/// The file at `path`, by its name's ending (`fbx`, `gltf`, `obj`); any other is read as a `.glb` of at most `most`
/// bytes.
pub(super) fn read(state: &AppState, path: &Path, most: u64) -> CommandResult<Source> {
    let ending = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let folder = path.parent().unwrap_or(Path::new(""));
    // The file names what it keeps outside itself by paths of the computer it was made on: only a file in its own
    // folder, or below it, is read, opened as any file of the user's is.
    let mut open = |name: &str| {
        let name = beside(name).map_err(Error::other)?;
        let at = studio_formats::disk::below(folder, name);
        if !at.is_file() {
            return Err(Error::from(ErrorKind::NotFound));
        }
        let most = fbx::MAX_SIDE_FILE_BYTES.max(from_gltf::MAX_SIDE_FILE_BYTES);
        read_own(state, &at, most).map_err(|e| Error::other(e.message))
    };
    let (glb, notes) = match ending.as_deref() {
        Some("fbx") => {
            let made = read_fbx(&read_own(state, path, fbx::MAX_FBX_BYTES)?, &mut open, most)?;
            (made.glb, made.notes)
        }
        Some("gltf") => {
            let bytes = read_own(state, path, from_gltf::MAX_GLTF_BYTES)?;
            let note = "A .gltf: its buffers and pictures were read beside it".to_owned();
            (from_gltf::to_glb(&bytes, &mut open)?, vec![note])
        }
        Some("obj") => {
            let bytes = read_own(state, path, obj::MAX_OBJ_BYTES)?;
            let (glb, mut notes) = obj::to_glb(&bytes, &mut open)?;
            notes.insert(
                0,
                "An .obj: taken as Y up with a unit a metre; it holds no bones and no movement"
                    .to_owned(),
            );
            (glb, notes)
        }
        _ => (read_own(state, path, most)?, Vec::new()),
    };
    Ok(Source { glb, notes })
}
