//! The read and write core of the studio's small versioned JSON files (`table-views.json`, `preferences.json`): a
//! missing file is the default, a file over the size limit or that does not parse is refused naming the file, a file
//! from a newer studio is read but never written, writes are atomic and one at a time.

use std::path::Path;
use std::sync::Mutex;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{CommandError, CommandResult};

fn invalid(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_data", message)
}

/// A missing file is `T::default()`; a file over `max_bytes` or that does not parse is an error naming `name`.
pub fn load<T: DeserializeOwned + Default>(
    dir: &Path,
    name: &str,
    max_bytes: u64,
) -> CommandResult<T> {
    let path = dir.join(name);
    let len = match std::fs::metadata(&path) {
        Ok(m) => m.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e.into()),
    };
    if len > max_bytes {
        return Err(invalid(format!(
            "{name} is larger than {} MiB",
            max_bytes / 1024 / 1024
        )));
    }
    let bytes = std::fs::read(&path)?;
    serde_json::from_slice(&bytes).map_err(|e| invalid(format!("{name} cannot be read: {e}")))
}

/// Takes `lock`, loads (refusing a file whose `version` is above `current` and an unreadable one, both left as they
/// are), applies `f`, creates the folder and writes atomically.
pub fn update<T: Serialize + DeserializeOwned + Default>(
    dir: &Path,
    name: &str,
    max_bytes: u64,
    lock: &Mutex<()>,
    version: impl Fn(&T) -> u32,
    current: u32,
    f: impl FnOnce(&mut T) -> CommandResult<()>,
) -> CommandResult<T> {
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut file: T = load(dir, name, max_bytes)?;
    let found = version(&file);
    if found > current {
        return Err(CommandError::new(
            "unsupported",
            format!(
                "{name} is from a newer studio (format {found}); it is left as it is until the studio is updated"
            ),
        ));
    }
    f(&mut file)?;
    let bytes = serde_json::to_vec_pretty(&file)?;
    std::fs::create_dir_all(dir)?;
    studio_formats::archive::extract::write_atomically(&dir.join(name), &bytes)?;
    Ok(file)
}
