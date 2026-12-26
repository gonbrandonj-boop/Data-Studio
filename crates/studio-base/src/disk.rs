//! A client's names as paths on disk, and back.
//!
//! A client, its files and the old server name a file by parts split by `\`, in any letter case, as Windows does. On
//! Linux `\` is a letter of a name and case tells two files apart, so a name is never joined to a folder as it is.

use std::path::{Path, PathBuf};

/// The file or folder `name` (parts split by `\` or `/`) below `folder`. On Linux a part that is not there as it is spelled
/// is the one there that differs only in letter case (the first by name of several), as Windows would find it; one that is
/// not there at all keeps its spelling. Links are not looked at.
pub fn below(folder: &Path, name: impl AsRef<Path>) -> PathBuf {
    system::below(folder, name.as_ref())
}

/// The path the name (parts split by `\`) gives on its own, below no folder: nothing on disk is looked at.
pub fn relative(name: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(name)
    } else {
        name.split('\\').filter(|part| !part.is_empty()).collect()
    }
}

/// `path` with the ending `extension`: the file beside it, as [`below`] finds it (`DATA.SAH` and its `DATA.SAF`).
pub fn with_extension(path: &Path, extension: &str) -> PathBuf {
    let other = path.with_extension(extension);
    match (other.parent(), other.file_name()) {
        (Some(folder), Some(name)) => below(folder, name),
        _ => other,
    }
}

/// `path`, a path below some folder, as a client names it: its parts split by `\`.
pub fn client_name(path: &Path) -> String {
    let name = path.to_string_lossy();
    if cfg!(windows) {
        name.into_owned()
    } else {
        name.replace('/', "\\")
    }
}

#[cfg(windows)]
mod system {
    use super::{Path, PathBuf};

    pub fn below(folder: &Path, name: &Path) -> PathBuf {
        folder.join(name)
    }
}

#[cfg(not(windows))]
mod system {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt as _;

    use super::{Path, PathBuf};

    pub fn below(folder: &Path, name: &Path) -> PathBuf {
        let mut at = folder.to_path_buf();
        // Once a part is not there, nothing below it is.
        let mut there = true;
        let parts = name.as_os_str().as_bytes().split(|b| b"\\/".contains(b));
        for part in parts.filter(|part| !part.is_empty()).map(OsStr::from_bytes) {
            let exact = at.join(part);
            if there && exact.symlink_metadata().is_err() {
                match other_case(&at, part) {
                    Some(found) => {
                        at.push(found);
                        continue;
                    }
                    None => there = false,
                }
            }
            at = exact;
        }
        at
    }

    fn other_case(folder: &Path, name: &OsStr) -> Option<std::ffi::OsString> {
        let wanted = name.to_string_lossy().to_lowercase();
        let entries = std::fs::read_dir(folder).ok()?.flatten();
        entries
            .map(|entry| entry.file_name())
            .filter(|there| there.to_string_lossy().to_lowercase() == wanted)
            .min()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_clients_name_finds_its_file_whatever_its_letter_case() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Item")).unwrap();
        std::fs::write(dir.path().join("Item").join("A.txt"), b"a").unwrap();
        for name in [r"Item\A.txt", r"ITEM\a.TXT", "item/a.txt"] {
            assert_eq!(std::fs::read(below(dir.path(), name)).unwrap(), b"a");
        }
        // One not there yet goes into the folder that is.
        let new = below(dir.path(), r"item\New\b.txt");
        std::fs::create_dir(new.parent().unwrap()).unwrap();
        std::fs::write(&new, b"b").unwrap();
        assert!(dir.path().join("Item").join("New").join("b.txt").is_file());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(below(dir.path(), ""), dir.path().join(""));
    }

    #[test]
    fn a_path_below_a_folder_is_named_as_a_client_names_it() {
        let path = Path::new("Item").join("a.txt");
        assert_eq!(client_name(&path), r"Item\a.txt");
        assert_eq!(relative(r"Item\a.txt"), path);
    }
}
