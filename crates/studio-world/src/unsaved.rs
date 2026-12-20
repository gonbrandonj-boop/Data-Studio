//! The edits of a map that a tab holds and has not saved, kept in the map's own folder as they are made, so a studio
//! that stops before a Save (a crash, a power cut, the process ended) does not take them with it. The client's half is
//! the tab's own record of its edits (`unsaved-client.json`: the file they began on, and the edits as the tab keeps
//! them); the server's half is the server map as the tab held it, edits and all (`unsaved-server.<sha>.svmap`, named
//! by `unsaved-server.json`: a newer copy is written beside the one kept and the record changed after it, so a studio
//! that stops between the two still has the copy its record names). The next time the map opens, what is kept is offered: brought back or dropped. A Save, or
//! taking every edit back, removes it. Nothing of it is in the game's files.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;

use crate::store::Half;
use crate::{Result, kept};

const CLIENT: &str = "unsaved-client.json";
const SERVER: &str = "unsaved-server.json";
/// A server copy is `unsaved-server.<its SHA-256>.svmap`.
const SERVER_COPY: &str = "unsaved-server.";
const SERVER_COPY_END: &str = ".svmap";
/// The largest record of a client half's edits kept: a painted ground is its heights and materials as text.
pub const MOST_UNSAVED_BYTES: usize = 96 << 20;
/// The largest server map kept.
const MOST_SERVER_BYTES: u64 = 64 << 20;
/// The most map folders looked at for one client.
const MOST_MAPS: usize = 4_096;

/// One writer at a time: a keep and a drop of the same map never cross.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The client half's edits as kept. `base`: the SHA-256 of the file they began on, empty when every edit kept is one
/// the tab only lists; `count`: how many there are; `draft`: the tab's own record of them, which only the tab reads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientLeft {
    /// Milliseconds since 1970; 0 when none is kept.
    pub at: u64,
    pub base: String,
    pub count: u32,
    pub draft: Value,
}

/// The server half as kept: when, and the SHA-256 of its copy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerLeft {
    pub at: u64,
    pub sha: String,
}

/// The unsaved edits of one map, in its own folder.
pub struct Unsaved {
    dir: PathBuf,
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
        _ => Ok(()),
    }
}

/// A record that is there and says nothing was kept is not one the studio wrote (another build's, or changed by
/// hand): it is refused like one that does not read, and stays, so that nothing is written over it unseen.
fn not_ours(path: &Path) -> Result<()> {
    match path.is_file() {
        true => Err(format!(
            "{} is not a record of kept edits as this studio writes it",
            path.display()
        )),
        false => Ok(()),
    }
}

impl Unsaved {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The client half's edits kept; `None` when none are. One that does not read is refused, and stays.
    pub fn client(&self) -> Result<Option<ClientLeft>> {
        let _one = lock();
        let path = self.dir.join(CLIENT);
        let left: ClientLeft = kept::read(&path, MOST_UNSAVED_BYTES as u64)?;
        if left.at == 0 {
            not_ours(&path)?;
        }
        Ok((left.at != 0).then_some(left))
    }

    /// Where the server copy `sha` is kept. A name that is no SHA-256 is refused: it comes from a file.
    fn copy_path(&self, sha: &str) -> Result<PathBuf> {
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("That copy is not one the studio keeps".to_owned());
        }
        let name = format!("{SERVER_COPY}{}{SERVER_COPY_END}", sha.to_ascii_lowercase());
        Ok(self.dir.join(name))
    }

    /// Removes every server copy but `keep`'s. One that cannot be removed stays: no record names it, so it is never
    /// read, and the next keep tries again.
    fn sweep(&self, keep: Option<&Path>) {
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for file in files.flatten().take(MOST_MAPS) {
            let name = file.file_name().to_string_lossy().to_ascii_lowercase();
            let copy = name.starts_with(SERVER_COPY) && name.ends_with(SERVER_COPY_END);
            if copy && keep != Some(file.path().as_path()) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }

    /// Keeps `left` in place of what was kept. Refused, with what was kept left as it is, when it is larger than the
    /// studio keeps or holds no edit.
    pub fn keep_client(&self, left: &ClientLeft) -> Result<()> {
        if left.at == 0 || left.count == 0 {
            return Err("There are no edits to keep".to_owned());
        }
        let text = serde_json::to_vec(left).map_err(|e| e.to_string())?;
        if text.len() > MOST_UNSAVED_BYTES {
            return Err(format!(
                "The edits are {} bytes as kept, more than the {MOST_UNSAVED_BYTES} the studio keeps for a map: \
                 they are in the tab only, until they are saved",
                text.len()
            ));
        }
        let _one = lock();
        write_atomically(&self.dir.join(CLIENT), &text).map_err(|e| e.to_string())
    }

    /// The server half kept, with its copy; `None` when none is. A copy that is not the one its record names (the
    /// studio stopped between the two writes, or the file was changed) is refused.
    pub fn server(&self) -> Result<Option<(ServerLeft, Vec<u8>)>> {
        let _one = lock();
        let record = self.dir.join(SERVER);
        let left: ServerLeft = kept::read(&record, 1 << 20)?;
        if left.at == 0 {
            not_ours(&record)?;
            return Ok(None);
        }
        let path = self.copy_path(&left.sha)?;
        let size = std::fs::metadata(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        if size > MOST_SERVER_BYTES {
            return Err(format!(
                "{} is larger than the studio reads",
                path.display()
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if hex::encode(sha256(&bytes)) != left.sha {
            return Err(format!(
                "{} is not the copy that was kept: it cannot be brought back",
                path.display()
            ));
        }
        Ok(Some((left, bytes)))
    }

    /// Keeps `bytes` as the server half with its edits. The copy is written under its own name beside the one kept,
    /// then the record that names it, then the copy before goes: a studio that stops anywhere between still has a
    /// record and the copy it names (the one before, until the record is written).
    pub fn keep_server(&self, at: u64, bytes: &[u8]) -> Result<ServerLeft> {
        if bytes.len() as u64 > MOST_SERVER_BYTES {
            return Err("The server map is larger than the studio keeps for a map".to_owned());
        }
        let left = ServerLeft {
            at: at.max(1),
            sha: hex::encode(sha256(bytes)),
        };
        let path = self.copy_path(&left.sha)?;
        let _one = lock();
        // The same map as kept, with its copy there whole: nothing to write.
        let same = kept::read::<ServerLeft>(&self.dir.join(SERVER), 1 << 20)
            .is_ok_and(|was| was.sha == left.sha && was.at != 0)
            && std::fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64);
        if !same {
            write_atomically(&path, bytes).map_err(|e| e.to_string())?;
            kept::write(&self.dir.join(SERVER), &left)?;
            self.sweep(Some(&path));
        }
        Ok(left)
    }

    /// What is kept of `half` is kept no longer. Nothing kept is no error.
    pub fn drop_half(&self, half: Half) -> Result<()> {
        let _one = lock();
        match half {
            Half::Client => remove(&self.dir.join(CLIENT)),
            Half::Server => {
                // The record first: a copy without a record is nothing, a record without its copy is refused.
                remove(&self.dir.join(SERVER))?;
                self.sweep(None);
                Ok(())
            }
        }
    }

    /// Whether anything is kept here, of either half, without reading it.
    pub fn any(&self) -> bool {
        self.dir.join(CLIENT).is_file() || self.dir.join(SERVER).is_file()
    }
}

/// The maps kept under `root` (the folders `map-<n>`) that hold unsaved edits, by number.
pub fn unsaved_under(root: &Path) -> Vec<u32> {
    let Ok(dirs) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out: Vec<u32> = dirs
        .flatten()
        .take(MOST_MAPS)
        .filter_map(|dir| {
            let number = dir
                .file_name()
                .to_str()?
                .strip_prefix("map-")?
                .parse::<u32>()
                .ok()?;
            Unsaved::new(dir.path()).any().then_some(number)
        })
        .collect();
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn left(count: u32) -> ClientLeft {
        ClientLeft {
            at: 5,
            base: "ab".repeat(32),
            count,
            draft: serde_json::json!({ "base": "ab", "ops": [{ "op": "move", "row": 3 }] }),
        }
    }

    #[test]
    fn the_client_halfs_edits_are_kept_read_back_and_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let unsaved = Unsaved::new(dir.path().join("map-3"));
        assert_eq!(unsaved.client().unwrap(), None);
        assert!(!unsaved.any());
        unsaved.keep_client(&left(1)).unwrap();
        assert_eq!(unsaved.client().unwrap(), Some(left(1)));
        unsaved.keep_client(&left(2)).unwrap();
        assert_eq!(unsaved.client().unwrap().unwrap().count, 2);
        assert_eq!(unsaved_under(dir.path()), [3]);
        // Nothing to keep is refused, and what was kept stays.
        assert!(unsaved.keep_client(&left(0)).is_err());
        assert_eq!(unsaved.client().unwrap().unwrap().count, 2);
        unsaved.drop_half(Half::Client).unwrap();
        unsaved.drop_half(Half::Client).unwrap();
        assert_eq!(unsaved.client().unwrap(), None);
        assert!(unsaved_under(dir.path()).is_empty());
    }

    #[test]
    fn a_record_that_does_not_read_is_refused_and_stays() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(CLIENT), b"{ not json").unwrap();
        let unsaved = Unsaved::new(dir.path().to_path_buf());
        assert!(unsaved.client().unwrap_err().contains("cannot be read"));
        assert!(dir.path().join(CLIENT).is_file());
        assert!(unsaved.any(), "it is still said to be there");
    }

    #[test]
    fn the_server_half_is_kept_as_a_copy_its_record_names() {
        let dir = tempfile::tempdir().unwrap();
        let unsaved = Unsaved::new(dir.path().to_path_buf());
        assert_eq!(unsaved.server().unwrap(), None);
        let kept = unsaved.keep_server(7, b"the map with edits").unwrap();
        let (left, bytes) = unsaved.server().unwrap().unwrap();
        assert_eq!(
            (&left, bytes.as_slice()),
            (&kept, &b"the map with edits"[..])
        );
        let copy = unsaved.copy_path(&kept.sha).unwrap();
        let copies = || {
            let files = std::fs::read_dir(dir.path()).unwrap().flatten();
            files
                .filter(|f| f.file_name().to_string_lossy().ends_with(SERVER_COPY_END))
                .count()
        };
        // A copy that is not the one named is refused: nothing made up is brought back.
        std::fs::write(&copy, b"something else").unwrap();
        assert!(unsaved.server().unwrap_err().contains("not the copy"));
        // The same map kept again: its copy is damaged (another size), so it is written again.
        unsaved.keep_server(7, b"the map with edits").unwrap();
        assert_eq!(unsaved.server().unwrap().unwrap().1, b"the map with edits");
        let newer = unsaved.keep_server(8, b"newer").unwrap();
        assert_eq!(unsaved.server().unwrap().unwrap().1, b"newer");
        assert!(
            !copy.exists(),
            "the copy before goes once the record names the new one"
        );
        assert_eq!(copies(), 1);
        // A studio that stopped after a newer copy was written and before its record: the record still names the
        // copy before, which is there, and that is what comes back.
        let later = ServerLeft {
            at: 9,
            sha: hex::encode(sha256(b"never named")),
        };
        std::fs::write(unsaved.copy_path(&later.sha).unwrap(), b"never named").unwrap();
        assert_eq!(
            unsaved.server().unwrap().unwrap(),
            (newer, b"newer".to_vec())
        );
        // A record whose name of a copy is no SHA-256 is refused: it is a path.
        let odd = ServerLeft {
            at: 9,
            sha: "..\\elsewhere".to_owned(),
        };
        kept::write(&dir.path().join(SERVER), &odd).unwrap();
        assert!(
            unsaved
                .server()
                .unwrap_err()
                .contains("not one the studio keeps")
        );
        unsaved.drop_half(Half::Server).unwrap();
        assert_eq!(unsaved.server().unwrap(), None);
        assert_eq!(copies(), 0);
    }

    #[test]
    fn a_record_of_another_shape_is_refused_and_never_written_over_unseen() {
        let dir = tempfile::tempdir().unwrap();
        let unsaved = Unsaved::new(dir.path().to_path_buf());
        // It reads as JSON, and says nothing this studio knows: not "none kept".
        for name in [CLIENT, SERVER] {
            std::fs::write(dir.path().join(name), br#"{ "edits": [1, 2, 3] }"#).unwrap();
        }
        assert!(unsaved.client().unwrap_err().contains("not a record"));
        assert!(unsaved.server().unwrap_err().contains("not a record"));
        assert!(unsaved.any());
    }
}
