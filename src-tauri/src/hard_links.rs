//! A file taken into a client or read for a build has no other names on disk: a hard link under an ordinary name may be
//! a file the check by name ([`crate::guard::key_material`]) would refuse. It is asked about with the right to read its
//! attributes alone, before a byte of it is read.

use std::path::Path;

use crate::legacy::build_record::file_id;

/// What a refusal says of a file with other names on disk, after the file's name.
pub(crate) const OTHER_NAMES: &str =
    "it has other names on disk (hard links); copy it to a file of its own first";

/// How many names `file`, as opened, has on disk.
#[cfg(windows)]
fn names_on_disk(file: &std::fs::File) -> std::io::Result<u64> {
    Ok(winapi_util::file::information(file)?.number_of_links())
}

#[cfg(not(windows))]
fn names_on_disk(file: &std::fs::File) -> std::io::Result<u64> {
    use std::os::unix::fs::MetadataExt as _;
    Ok(file.metadata()?.nlink())
}

/// `path` opened for its attributes alone: no byte of it can be read.
#[cfg(windows)]
fn open_attributes(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt as _;
    const ATTRIBUTES: u32 = 0x80;
    std::fs::OpenOptions::new()
        .access_mode(ATTRIBUTES)
        .open(path)
}

/// Linux has no such right here: the file is opened to be read, and nothing of it is.
#[cfg(not(windows))]
fn open_attributes(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// Whether the file at `path` has other names on disk, opened for its attributes alone and closed again.
pub(crate) fn has_other_names(path: &Path) -> std::io::Result<bool> {
    let file = open_attributes(path)?;
    Ok(names_on_disk(&file)? > 1)
}

/// The file at `path` opened to be read, or `None` when it has other names on disk: asked first with no right to read
/// it, then again on the handle returned, so a name made in between is seen before a byte is read.
pub(crate) fn open_own(path: &Path) -> std::io::Result<Option<std::fs::File>> {
    if has_other_names(path)? {
        return Ok(None);
    }
    let file = std::fs::File::open(path)?;
    Ok((names_on_disk(&file)? <= 1).then_some(file))
}

/// The id of the file at `path`, opened for it alone and closed again.
pub(crate) fn id_of(path: &Path) -> std::io::Result<String> {
    let file = open_attributes(path)?;
    file_id(file)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_file_with_another_name_on_disk_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let (one, other) = (dir.path().join("a.dds"), dir.path().join("b.dds"));
        std::fs::write(&one, b"x").unwrap();
        assert!(open_own(&one).unwrap().is_some());
        std::fs::hard_link(&one, &other).unwrap();
        assert!(has_other_names(&one).unwrap());
        assert!(open_own(&one).unwrap().is_none() && open_own(&other).unwrap().is_none());
        assert_eq!(id_of(&one).unwrap(), id_of(&other).unwrap());
    }
}
