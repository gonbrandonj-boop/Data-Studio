//! A small JSON file of a map's folder, read bounded and written whole: the camera spots and the walked mark.

use std::io::Read;
use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use studio_formats::archive::extract::write_atomically;

use crate::Result;

/// `path` as a `T`; `T::default()` when there is no such file. Refused past `most` bytes.
pub(crate) fn read<T: DeserializeOwned + Default>(path: &Path, most: u64) -> Result<T> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut bytes = Vec::new();
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > most {
        return Err(format!(
            "{} is larger than the studio reads",
            path.display()
        ));
    }
    serde_json::from_slice(&bytes).map_err(|e| format!("{} cannot be read: {e}", path.display()))
}

/// Writes `value` to `path` whole, or not at all.
pub(crate) fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let text = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    write_atomically(path, &text).map_err(|e| e.to_string())
}
