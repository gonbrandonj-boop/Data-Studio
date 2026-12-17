//! "Kept files": the versions the studio replaced or deleted in an extracted folder. They are the files in its place's
//! `backup` and `deleted` folders, which the studio only adds to.

use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::archive::folder::FolderFile;
use studio_formats::file_name::{decode_ansi, encode_ansi};

use super::list;
use crate::error::{CommandError, CommandResult};

/// The newest versions the window lists; the total counts all.
const SHOWN: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeptKind {
    Replaced,
    Deleted,
}

impl KeptKind {
    fn folder(self) -> &'static str {
        match self {
            Self::Replaced => "backup",
            Self::Deleted => "deleted",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptFile {
    pub kind: KeptKind,
    /// The folder it is in: the time it was kept, in UTC, and a number when there are several of one second.
    pub time: String,
    /// Its path below the opened folder.
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptList {
    /// Newest first.
    pub files: Vec<KeptFile>,
    pub total: usize,
    /// The folder they are in.
    pub project: PathBuf,
}

/// The time of a kept folder, and its number in that second.
fn order(time: &str) -> (&str, u32) {
    match time.split_once(" UTC ") {
        Some((time, number)) => (time, number.parse().unwrap_or(1)),
        None => (time.trim_end_matches(" UTC"), 1),
    }
}

/// The files kept in `project` (an extracted folder's place) with `find` in
/// their name.
pub(crate) fn kept_in(project: &Path, find: &str) -> CommandResult<KeptList> {
    let find = find.trim().to_lowercase();
    let project = project.to_path_buf();
    let mut files = Vec::new();
    for kind in [KeptKind::Replaced, KeptKind::Deleted] {
        let base = project.join(kind.folder());
        if !base.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&base)? {
            let entry = entry?;
            let Ok(time) = entry.file_name().into_string() else {
                continue;
            };
            if !entry.file_type()?.is_dir() {
                continue;
            }
            files.extend(list(&entry.path())?.files.into_iter().map(|f| KeptFile {
                kind,
                time: time.clone(),
                name: decode_ansi(&f.name),
                size: f.size,
            }));
        }
    }
    files.retain(|f| f.name.to_lowercase().contains(&find));
    files.sort_by(|a, b| {
        order(&b.time)
            .cmp(&order(&a.time))
            .then_with(|| a.name.cmp(&b.name))
    });
    let total = files.len();
    files.truncate(SHOWN);
    Ok(KeptList {
        files,
        total,
        project,
    })
}

/// The kept version `file` in `project`: the folder of its time, and the file as listed there (its name below the folder
/// it was kept from, ANSI), never outside that folder.
pub(crate) fn version(project: &Path, file: &KeptFile) -> CommandResult<(PathBuf, FolderFile)> {
    let gone = || CommandError::not_found(format!("{} is not kept any more", file.name));
    let mut parts = Path::new(&file.time).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    ) {
        return Err(gone());
    }
    let from = project.join(file.kind.folder()).join(&file.time);
    let name = encode_ansi(&file.name).ok_or_else(gone)?;
    let version = list(&from)?.files.into_iter().find(|f| f.name == name);
    Ok((from, version.ok_or_else(gone)?))
}
