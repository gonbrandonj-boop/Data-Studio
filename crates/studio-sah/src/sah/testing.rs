//! Small real clients for tests: a sample's first files copied into a new pair in a temporary folder.

use std::path::Path;

use crate::error::{FormatError, Result};

use super::{Folder, Saf, Sah, SahFile};

/// A new temporary folder holding `data.sah` and `data.saf` with the first `n` files of the client in `client` (in the
/// tree's order), each in its folder with its name bytes and last `u32`, and the client's version and reserved bytes.
/// The pair is compact, so its free list is empty (`u32 0`, `u32 0`, as EP6's compact client has it): the client's
/// own names places of its big `data.saf`. The client is only read.
pub fn mini_client(client: &Path, n: usize) -> Result<tempfile::TempDir> {
    let sample = Sah::read(&client.join("data.sah"))?;
    let saf = Saf::open(&client.join("data.saf"))?;
    let mut data = Vec::new();
    let mut left = n;
    let root = keep(&sample.root, &saf, &mut data, &mut left)?.unwrap_or_else(|| Folder {
        name: sample.root.name.clone(),
        files: Vec::new(),
        folders: Vec::new(),
    });
    let mini = Sah {
        root,
        tail: vec![0; 8],
        ..sample
    };
    let dir = tempfile::tempdir().map_err(|e| FormatError::io(std::env::temp_dir(), e))?;
    for (name, bytes) in [("data.saf", data), ("data.sah", mini.to_bytes()?)] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).map_err(|e| FormatError::io(path, e))?;
    }
    Ok(dir)
}

/// `folder` with only its first `left` files (its own, then its folders' in order), their bytes appended to `data`;
/// `None` when it keeps none.
fn keep(
    folder: &Folder,
    saf: &Saf,
    data: &mut Vec<u8>,
    left: &mut usize,
) -> Result<Option<Folder>> {
    let mut files = Vec::new();
    for file in folder.files.iter().take(*left) {
        let bytes = saf.read(file.offset, file.size)?;
        files.push(SahFile {
            offset: data.len() as u64,
            ..file.clone()
        });
        data.extend(bytes);
    }
    *left -= files.len();
    let mut folders = Vec::new();
    for child in &folder.folders {
        if *left == 0 {
            break;
        }
        folders.extend(keep(child, saf, data, left)?);
    }
    Ok((!files.is_empty() || !folders.is_empty()).then(|| Folder {
        name: folder.name.clone(),
        files,
        folders,
    }))
}
