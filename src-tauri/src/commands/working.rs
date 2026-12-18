//! Working copies of loose files (configuration files, world stage folders): a save writes `<project>\working\...`
//! and records the real file's state beside it; applying to the real file is a separate, explicit step that writes a
//! timestamped backup first and refuses when the real file changed since the working copy was based on it.

use std::path::Path;

use crate::error::{CommandError, CommandResult};

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
}

/// `bytes` written to `file` through a new temporary file of its own in the same folder (created new under a unique
/// name, synced, then renamed over it; removed on any failure): a power cut leaves the old file or the new one, and no
/// other file is ever written over. A missing folder is refused, not made.
pub(crate) fn write_atomic(file: &Path, bytes: &[u8]) -> CommandResult<()> {
    if !file.parent().is_some_and(Path::is_dir) {
        return Err(CommandError::new(
            "io",
            format!("{}: its folder is missing", file.display()),
        ));
    }
    studio_formats::archive::extract::write_atomically(file, bytes)
        .map_err(|e| CommandError::new("io", e.to_string()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_file_named_like_a_temporary_one_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("p.json");
        let other = dir.path().join("p.json.partial");
        std::fs::write(&other, b"not ours").unwrap();
        write_atomic(&file, b"one").unwrap();
        write_atomic(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read(&other).unwrap(), b"not ours");
    }

    #[test]
    fn a_failed_write_leaves_no_temporary_file_and_a_missing_folder_is_not_made() {
        let dir = tempfile::tempdir().unwrap();
        // A folder in the file's place: the rename fails.
        let taken = dir.path().join("taken.json");
        std::fs::create_dir(&taken).unwrap();
        assert!(write_atomic(&taken, b"x").is_err());
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 1, "{left:?}");
        let missing = dir.path().join("missing").join("p.json");
        assert!(write_atomic(&missing, b"x").is_err());
        assert!(!dir.path().join("missing").exists());
    }
}
