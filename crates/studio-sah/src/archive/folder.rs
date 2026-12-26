//! A folder of extracted files: what it holds, and reading its files. A file's name is its path below the folder.

use std::fs::File;
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::error::{FormatError, Result};
use crate::file_name::{decode_ansi, encode_ansi, fold, name_problem};

use super::folder_repair::target_of;
use super::folder_write::{Own, own_file};
use super::pack::{ClientArchive, Entry};

/// How many left-out names a listing keeps to show.
const NAMES_SHOWN: usize = 5;

/// One file of the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderFile {
    /// Its path below the folder, ANSI, parts split by `\`.
    pub name: Vec<u8>,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// What a folder holds.
#[derive(Debug, Clone, Default)]
pub struct FolderListing {
    /// Sorted by name.
    pub files: Vec<FolderFile>,
    /// Files and links that are not shown: a name the game cannot ask for, a link out of the folder, a key, or a
    /// temporary file a killed studio left.
    pub left_out: usize,
    /// The first few of them.
    pub left_out_names: Vec<String>,
    /// Every one of them, by its path below the folder (a client's or a server's files among them keep
    /// the folder from opening, from this one listing).
    pub left_out_paths: Vec<String>,
    /// The first key (`.key`, `.dpapi`) among them.
    pub key_file: Option<String>,
    /// The studio's temporary files among them: of a write that runs, or of a studio that was ended
    /// ([`super::folder_repair`]).
    pub temporary: Vec<String>,
    /// Every folder below the root whose name a client can hold, ANSI, parts split by `\`, sorted
    /// as the files are: an empty folder is shown too.
    pub folders: Vec<Vec<u8>>,
}

impl FolderListing {
    fn leave_out(&mut self, name: String) {
        self.left_out += 1;
        if self.left_out_names.len() < NAMES_SHOWN {
            self.left_out_names.push(name.clone());
        }
        self.left_out_paths.push(name);
    }

    /// Sorts the files; of names that differ only in case the game can reach one.
    fn settle(mut self) -> Self {
        self.files
            .sort_by_cached_key(|f| (fold(&f.name), f.name.clone()));
        self.folders.sort_by_cached_key(|f| (fold(f), f.clone()));
        let mut last: Option<Vec<u8>> = None;
        for file in std::mem::take(&mut self.files) {
            let folded = fold(&file.name);
            if last.as_ref() == Some(&folded) {
                self.leave_out(decode_ansi(&file.name));
            } else {
                last = Some(folded);
                self.files.push(file);
            }
        }
        self
    }
}

/// Every file below `root`, never through a link. A folder that cannot be read is an error: its files must not look
/// deleted.
pub fn list_folder(root: &Path) -> Result<FolderListing> {
    // Never cancelled, so never `None`.
    Ok(list_folder_or_cancel(root, &AtomicBool::new(false))?.unwrap_or_default())
}

/// [`list_folder`], stopped by `cancel` before the next folder is read: `None` then.
pub fn list_folder_or_cancel(root: &Path, cancel: &AtomicBool) -> Result<Option<FolderListing>> {
    let mut out = FolderListing::default();
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let path = studio_base::disk::below(root, &folder);
        let entries = match std::fs::read_dir(&path) {
            Ok(entries) => entries,
            // Deleted while the rest was listed.
            Err(e) if e.kind() == ErrorKind::NotFound && !folder.is_empty() => continue,
            Err(e) => return Err(FormatError::io(path, e)),
        };
        for entry in entries {
            let entry = entry.map_err(|e| FormatError::io(&path, e))?;
            let own = entry.file_name();
            let name = match folder.as_str() {
                "" => own.to_string_lossy().into_owned(),
                folder => format!("{folder}\\{}", own.to_string_lossy()),
            };
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(FormatError::io(entry.path(), e)),
            };
            if meta.is_dir() && own.to_str().is_some() {
                let stored = encode_ansi(&name).filter(|n| name_problem(n).is_none());
                out.folders.extend(stored);
                folders.push(name);
                continue;
            }
            let studio = own_file(name.as_bytes());
            match studio {
                Some(Own::Lock) => continue,
                Some(Own::Temporary) if target_of(&name).is_some() => {
                    out.temporary.push(name.clone());
                }
                Some(Own::Key) if out.key_file.is_none() => out.key_file = Some(name.clone()),
                _ => {}
            }
            // Off Windows a name can hold `\`, which no client's name can.
            let stored = own
                .to_str()
                .filter(|n| studio.is_none() && !n.contains('\\'));
            let stored = stored.and_then(|_| encode_ansi(&name));
            let stored = stored.filter(|n| name_problem(n).is_none());
            match stored {
                Some(stored) if meta.is_file() && meta.len() <= u64::from(u32::MAX) => {
                    out.files.push(FolderFile {
                        name: stored,
                        size: meta.len(),
                        modified: meta.modified().ok(),
                    });
                }
                _ => out.leave_out(name),
            }
        }
    }
    Ok(Some(out.settle()))
}

impl ClientArchive {
    /// A folder's file, opened without following a link.
    fn open_file(&self, entry: &Entry) -> Result<(File, PathBuf)> {
        let name = decode_ansi(&entry.name);
        let gone = || FormatError::invalid(format!("{name} is not in the folder any more"));
        let mut path = self.path.clone();
        for part in name.split('\\') {
            path = studio_base::disk::below(&path, part);
            match path.symlink_metadata() {
                Ok(meta) if meta.is_symlink() => {
                    return Err(FormatError::invalid(format!(
                        "{} is a link to another place now: a link is never followed",
                        path.display()
                    )));
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => return Err(gone()),
                Err(e) => return Err(FormatError::io(path, e)),
            }
        }
        match File::open(&path) {
            Ok(file) => Ok((file, path)),
            Err(e) => Err(FormatError::io(path, e)),
        }
    }

    /// The first `max` bytes of a folder's file, which still has to be the size that was listed.
    pub(super) fn read_file(&self, entry: &Entry, max: u64) -> Result<Vec<u8>> {
        let (file, path) = self.open_file(entry)?;
        let io = |e| FormatError::io(&path, e);
        let mut out = Vec::new();
        let size = file.metadata().map_err(io)?.len();
        if size == entry.size {
            file.take(max).read_to_end(&mut out).map_err(io)?;
        }
        if size != entry.size || out.len() as u64 != size.min(max) {
            return Err(FormatError::invalid(format!(
                "{} was changed by another program: press Refresh, then open it again",
                decode_ansi(&entry.name)
            )));
        }
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Windows keeps two such names apart only in a folder set to be case-sensitive.
    #[test]
    fn of_names_that_differ_only_in_case_one_is_kept_and_the_rest_counted() {
        let file = |name: &str| FolderFile {
            name: name.into(),
            size: 0,
            modified: None,
        };
        let listing = FolderListing {
            files: vec![file("b.json"), file("a.json"), file("A.json")],
            ..FolderListing::default()
        };
        let listing = listing.settle();
        assert_eq!(listing.files, [file("A.json"), file("b.json")]);
        assert_eq!(
            (listing.left_out, listing.left_out_names),
            (1, vec!["a.json".to_owned()])
        );
    }

    /// A Cancel stops the listing at once, before its next folder is read (here the first, which does not
    /// exist); with none it lists what [`list_folder`] lists.
    #[test]
    fn a_cancel_stops_the_listing_at_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Item")).unwrap();
        std::fs::write(dir.path().join("Item").join("a.txt"), b"A").unwrap();
        std::fs::write(dir.path().join("b.txt"), b"B").unwrap();
        let gone = dir.path().join("gone");
        assert!(list_folder(&gone).is_err());
        assert!(
            list_folder_or_cancel(&gone, &std::sync::atomic::AtomicBool::new(true))
                .unwrap()
                .is_none()
        );
        let listed = list_folder_or_cancel(dir.path(), &std::sync::atomic::AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(listed.files, list_folder(dir.path()).unwrap().files);
        assert_eq!(listed.files.len(), 2);
    }
}
