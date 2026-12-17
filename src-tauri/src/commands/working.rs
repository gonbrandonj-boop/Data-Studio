//! Working copies of loose files (configuration files, world stage folders): a save writes `<project>\working\...`
//! and records the real file's state beside it; applying to the real file is a separate, explicit step that writes a
//! timestamped backup first and refuses when the real file changed since the working copy was based on it.

use std::path::{Path, PathBuf};

use crate::error::{CommandError, CommandResult};

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

pub(crate) fn write_atomic(file: &Path, bytes: &[u8]) -> CommandResult<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", parent.display())))?;
    }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".partial");
    let tmp = PathBuf::from(tmp);
    // On the disk before it takes the file's place: a power cut leaves the old file or the new one, never half of one.
    let written = std::fs::File::create(&tmp).and_then(|mut f| {
        std::io::Write::write_all(&mut f, bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(CommandError::new("io", format!("{}: {e}", tmp.display())));
    }
    if let Err(e) = std::fs::rename(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(CommandError::new("io", format!("{}: {e}", file.display())));
    }
    Ok(())
}
