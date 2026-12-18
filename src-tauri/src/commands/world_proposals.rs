//! A map tab's proposals: JSON files of named map commands that a session outside the studio writes into the map's own
//! folder (world_store.rs), `proposals` in it. The studio reads them, bounded, and checks and draws them in the map tab
//! (`src/features/servermap/commands`); one whose commands are all decided is renamed `.done`. Nothing here applies one.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::commands::world_store::{MapRef, folder, now_ms, refuse};
use crate::error::CommandResult;
use crate::state::on_state;

/// The folder of a map's proposals, in the map's own folder.
pub const FOLDER: &str = "proposals";
/// The most proposals read from the folder, by their names' order.
pub const MOST_FILES: usize = 32;
/// The largest proposal read (the catalogue's `limits.bytes`).
pub const MOST_BYTES: u64 = 256 * 1024;

/// A proposal file: its text, or why it was not read.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProposalFile {
    name: String,
    text: Option<String>,
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposals {
    folder: String,
    files: Vec<ProposalFile>,
}

fn is_json(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
}

/// Whether `path` is a file itself: a link, even to a file, is not.
fn plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// One file read whole when it is at most [`MOST_BYTES`] of UTF-8; a link is not followed.
fn read_one(path: &Path) -> Result<String, String> {
    if !plain_file(path) {
        return Err("It is a link or not a file, so it is not read".to_owned());
    }
    let file = std::fs::File::open(path).map_err(|e| format!("It cannot be read: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("It cannot be read: {e}"))?;
    if bytes.len() as u64 > MOST_BYTES {
        return Err(format!("It is larger than {MOST_BYTES} bytes"));
    }
    String::from_utf8(bytes).map_err(|_| "It is not UTF-8 text".to_owned())
}

/// The `.json` files of `dir`, by name, at most [`MOST_FILES`]; none when there is no such folder.
pub(crate) fn list(dir: &Path) -> Vec<ProposalFile> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| is_json(p) && plain_file(p))
        .collect();
    paths.sort();
    paths
        .iter()
        .take(MOST_FILES)
        .map(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match read_one(p) {
                Ok(text) => ProposalFile {
                    name,
                    text: Some(text),
                    problem: None,
                },
                Err(why) => ProposalFile {
                    name,
                    text: None,
                    problem: Some(why),
                },
            }
        })
        .collect()
}

/// Proposal `name` of `dir` renamed `<name>.done` (with the time when that is taken). Refused for a name that is not a
/// plain `.json` file name of the folder.
pub(crate) fn put_by(dir: &Path, name: &str) -> Result<(), String> {
    let plain = Path::new(name).file_name().is_some_and(|n| n == name)
        && !name.contains(['/', '\\', ':'])
        && is_json(Path::new(name));
    if !plain {
        return Err("That is not a proposal of this map's folder".to_owned());
    }
    let from = dir.join(name);
    if !plain_file(&from) {
        return Err(format!(
            "{name} is a link or not a file, so it is not put by"
        ));
    }
    let mut to = dir.join(format!("{name}.done"));
    if std::fs::symlink_metadata(&to).is_ok() {
        to = dir.join(format!("{name}.{}.done", now_ms()));
    }
    std::fs::rename(&from, &to).map_err(|e| format!("{name} was not put by: {e}"))
}

/// The proposals of the map's folder.
#[tauri::command]
pub async fn world_proposals(app: AppHandle, map: MapRef) -> CommandResult<Proposals> {
    on_state(&app, move |state| {
        let dir = folder(state, map)?.join(FOLDER);
        Ok(Proposals {
            folder: dir.to_string_lossy().into_owned(),
            files: list(&dir),
        })
    })
    .await
}

/// Proposal `name` decided: renamed so that it is not shown again.
#[tauri::command]
pub async fn world_proposal_done(app: AppHandle, map: MapRef, name: String) -> CommandResult<()> {
    on_state(&app, move |state| {
        put_by(&folder(state, map)?.join(FOLDER), &name).map_err(refuse)
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lists_json_files_by_name_bounded_and_says_why_one_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.json"), "{}").unwrap();
        std::fs::write(dir.path().join("a.JSON"), "[1]").unwrap();
        std::fs::write(dir.path().join("note.txt"), "no").unwrap();
        std::fs::write(
            dir.path().join("c.json"),
            vec![b'x'; MOST_BYTES as usize + 1],
        )
        .unwrap();
        std::fs::write(dir.path().join("d.json"), [0xff, 0xfe]).unwrap();
        let files = list(dir.path());
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a.JSON", "b.json", "c.json", "d.json"]);
        assert_eq!(files[1].text.as_deref(), Some("{}"));
        assert!(files[2].problem.as_deref().unwrap().contains("larger"));
        assert!(files[3].problem.as_deref().unwrap().contains("UTF-8"));
        assert!(list(&dir.path().join("none")).is_empty());
    }

    #[test]
    fn at_most_so_many_files_are_read() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..MOST_FILES + 3 {
            std::fs::write(dir.path().join(format!("{i:03}.json")), "{}").unwrap();
        }
        assert_eq!(list(dir.path()).len(), MOST_FILES);
    }

    #[test]
    fn a_decided_proposal_is_put_by_and_no_other_path_is_touched() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("p.json"), "{}").unwrap();
        put_by(dir.path(), "p.json").unwrap();
        assert!(dir.path().join("p.json.done").is_file());
        std::fs::write(dir.path().join("p.json"), "{}").unwrap();
        put_by(dir.path(), "p.json").unwrap();
        assert!(!dir.path().join("p.json").exists());
        for bad in ["../p.json", "a\\p.json", "p.txt", "C:p.json", ""] {
            assert!(put_by(dir.path(), bad).is_err(), "{bad}");
        }
    }

    #[cfg(unix)]
    fn link(to: &Path, at: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(to, at)
    }
    #[cfg(windows)]
    fn link(to: &Path, at: &Path) -> std::io::Result<()> {
        std::os::windows::fs::symlink_file(to, at)
    }

    #[test]
    fn a_link_in_the_proposals_folder_is_neither_read_nor_put_by() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside.txt");
        std::fs::write(&outside, "{}").unwrap();
        let folder = dir.path().join(FOLDER);
        std::fs::create_dir(&folder).unwrap();
        if let Err(e) = link(&outside, &folder.join("p.json")) {
            eprintln!("skipped: links cannot be made here ({e})");
            return;
        }
        assert!(list(&folder).is_empty());
        assert!(read_one(&folder.join("p.json")).is_err());
        assert!(put_by(&folder, "p.json").is_err());
        assert!(folder.join("p.json").symlink_metadata().is_ok());
        assert!(!folder.join("p.json.done").exists());
        assert!(outside.is_file());
    }
}
