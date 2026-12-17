//! A deep search's saved place (JSON): which space and file it searches, how far it got, and what came nearest. It
//! holds no key bytes: only how many key files there were.

use std::io::Read as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::solve::NearMiss;
use super::space::Space;

const FORMAT: &str = "sah-detect-checkpoint";
/// 2: the cursor counts (derivation, pass) work items, not derivations.
const VERSION: u32 = 2;
/// The largest checkpoint read.
const MAX_FILE: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Checkpoint {
    pub format: String,
    pub version: u32,
    pub space: String,
    pub space_version: u32,
    /// The SHA-256 of the file searched (hex).
    pub target: String,
    pub keys: usize,
    /// Every derivation before this one was tried.
    pub cursor: usize,
    pub hits: usize,
    pub near: Vec<NearMiss>,
}

impl Checkpoint {
    pub fn new(space: &Space, file: &[u8], keys: usize) -> Self {
        Self {
            format: FORMAT.into(),
            version: VERSION,
            space: space.name.clone(),
            space_version: space.version,
            target: super::fingerprint(file),
            keys,
            cursor: 0,
            hits: 0,
            near: Vec::new(),
        }
    }

    /// Whether it is the place of a search of `file` with `keys` key files over `space`.
    fn fits(&self, fresh: &Self) -> bool {
        self.format == FORMAT
            && self.version == VERSION
            && self.space == fresh.space
            && self.space_version == fresh.space_version
            && self.target == fresh.target
            && self.keys == fresh.keys
    }
}

/// The saved place at `path` for `fresh`'s search: `None` when there is none; an error when it does not read or is
/// another search's (the caller then starts afresh).
pub(super) fn load(path: &Path, fresh: &Checkpoint) -> Result<Option<Checkpoint>, String> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("the search's saved place cannot be read: {e}")),
    };
    let mut text = Vec::new();
    file.take(MAX_FILE + 1)
        .read_to_end(&mut text)
        .map_err(|e| format!("the search's saved place cannot be read: {e}"))?;
    if text.len() as u64 > MAX_FILE {
        return Err("the search's saved place is too large; the search starts afresh".into());
    }
    let cp: Checkpoint = serde_json::from_slice(&text).map_err(|_| {
        "the search's saved place does not read; the search starts afresh".to_string()
    })?;
    if !cp.fits(fresh) {
        return Err("the search's saved place is of another file, key set or space; the search starts afresh".into());
    }
    Ok(Some(cp))
}

/// Writes `cp` to `path` whole (a file beside it, then renamed over it).
pub(super) fn save(path: &Path, cp: &Checkpoint) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(cp).map_err(|e| e.to_string())?;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    std::fs::write(&tmp, text)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| {
            format!(
                "the search's place cannot be saved to {}: {e}",
                path.display()
            )
        })
}
