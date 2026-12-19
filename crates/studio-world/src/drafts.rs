//! The dungeon builder's unsaved edits of one `.DG` of a client, kept in `dungeon\<sha of its name>.json` of the
//! client's world folder until Save or Discard. Each keep carries the revision it was made on: one made on an older
//! revision (another tab or window kept its edits since) is refused and the kept draft is given back, so nothing is
//! overwritten. A discard keeps the revision with no draft, so a tab that read an older draft cannot write over a newer
//! one made after it. The check of the revision and the write after it hold an OS lock on `dungeon\drafts.lock`, so
//! two windows of the app, in one process or two, never both pass the check.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use studio_formats::crypto::sha256;

use crate::{Result, kept};

const FOLDER: &str = "dungeon";
/// The largest draft kept: thousands of edits fit in far less.
pub const MOST_DRAFT_BYTES: usize = 4 << 20;
/// The longest `.DG` name.
const LONGEST_NAME: usize = 260;
/// The file whose OS lock makes a keep one step across processes; released when closed, also when a process ends.
const LOCK: &str = "drafts.lock";
/// How long a keep waits for another process's, and how often it looks.
const WAIT: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(20);

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A draft as kept: the `.DG` it is of, its revision (0: never kept), and the edits (`None`: none).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub draft: Option<Value>,
}

/// How a keep went: kept as `draft`, or refused as the kept draft is newer (`draft` is that one).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftPut {
    pub kept: bool,
    pub draft: Draft,
}

/// The builder drafts of one client, in its world folder.
pub struct Drafts {
    dir: PathBuf,
}

impl Drafts {
    pub fn new(world: PathBuf) -> Self {
        Self {
            dir: world.join(FOLDER),
        }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The OS lock of this client's drafts, until the file is dropped; waits [`WAIT`] at most for another process's.
    fn lock_across_processes(&self) -> Result<File> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let path = self.dir.join(LOCK);
        let at = |e: std::io::Error| format!("{}: {e}", path.display());
        let file = (OpenOptions::new().create(true).truncate(false).write(true))
            .open(&path)
            .map_err(at)?;
        let until = Instant::now() + WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(STEP),
                Err(TryLockError::WouldBlock) => {
                    return Err(
                        "Another window of the studio is keeping this client's dungeon edits: try again".to_owned(),
                    );
                }
                Err(TryLockError::Error(e)) => return Err(at(e)),
            }
        }
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > LONGEST_NAME {
            return Err("That is not a dungeon's name".to_owned());
        }
        let sha = hex::encode(&sha256(name.to_lowercase().as_bytes())[..12]);
        Ok(self.dir.join(format!("{sha}.json")))
    }

    fn read_now(&self, name: &str) -> Result<Draft> {
        let mut d: Draft = kept::read(&self.path(name)?, MOST_DRAFT_BYTES as u64)?;
        // Another name with the same short sha is no draft of this one.
        if !d.name.is_empty() && !d.name.eq_ignore_ascii_case(name.trim()) {
            d = Draft::default();
        }
        d.name = name.trim().to_owned();
        Ok(d)
    }

    /// The draft of `.DG` `name`; revision 0 and none when nothing was kept.
    pub fn get(&self, name: &str) -> Result<Draft> {
        let _one = Self::lock();
        self.read_now(name)
    }

    /// `draft` kept for `name` when the kept one is still revision `revision`; else refused, the kept one given.
    /// Refused past [`MOST_DRAFT_BYTES`].
    pub fn put(&self, name: &str, revision: u64, draft: Option<Value>) -> Result<DraftPut> {
        if let Some(d) = &draft {
            let size = serde_json::to_vec(d).map_err(|e| e.to_string())?.len();
            if size > MOST_DRAFT_BYTES {
                return Err(format!(
                    "The dungeon's edits are {} MB: at most {} MB is kept. Save them first.",
                    size >> 20,
                    MOST_DRAFT_BYTES >> 20
                ));
            }
        }
        let _one = Self::lock();
        let _across = self.lock_across_processes()?;
        let now = self.read_now(name)?;
        if now.revision != revision {
            return Ok(DraftPut {
                kept: false,
                draft: now,
            });
        }
        let next = Draft {
            name: now.name,
            revision: revision
                .checked_add(1)
                .ok_or("The dungeon's edits were kept too often")?,
            draft,
        };
        kept::write(&self.path(name)?, &next)?;
        Ok(DraftPut {
            kept: true,
            draft: next,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_is_kept_by_revision_and_an_older_one_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let drafts = Drafts::new(dir.path().to_path_buf());
        let name = "World\\Dungeon\\A.dg";
        assert_eq!(drafts.get(name).unwrap().revision, 0);
        let one = drafts
            .put(name, 0, Some(serde_json::json!({"ops": [1]})))
            .unwrap();
        assert!(one.kept);
        assert_eq!(one.draft.revision, 1);
        // Another tab, still on revision 0, is refused and given the kept one.
        let other = drafts
            .put(name, 0, Some(serde_json::json!({"ops": [2]})))
            .unwrap();
        assert!(!other.kept);
        assert_eq!(other.draft, one.draft);
        // Read under any case of the name.
        assert_eq!(
            drafts.get("world\\dungeon\\a.DG").unwrap().draft,
            one.draft.draft
        );
        // A discard keeps the revision.
        let gone = drafts.put(name, 1, None).unwrap();
        assert!(gone.kept);
        assert_eq!((gone.draft.revision, gone.draft.draft), (2, None));
        assert!(
            !drafts
                .put(name, 1, Some(serde_json::json!({})))
                .unwrap()
                .kept
        );
    }

    #[test]
    fn a_keep_waits_while_another_process_holds_the_drafts_lock() {
        let dir = tempfile::tempdir().unwrap();
        let drafts = Drafts::new(dir.path().to_path_buf());
        // Another handle of the lock file stands for another process: the OS lock is per open file.
        let held = drafts.lock_across_processes().unwrap();
        let free = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        let began = Instant::now();
        assert!(
            drafts
                .put("a.dg", 0, Some(serde_json::json!({})))
                .unwrap()
                .kept
        );
        assert!(began.elapsed() >= Duration::from_millis(250));
        free.join().unwrap();
        // Let go after the keep: the next one does not wait.
        let began = Instant::now();
        assert!(drafts.put("a.dg", 1, None).unwrap().kept);
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_draft_is_bounded_and_a_bad_name_or_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let drafts = Drafts::new(dir.path().to_path_buf());
        let big = Value::String("x".repeat(MOST_DRAFT_BYTES + 1));
        assert!(drafts.put("a.dg", 0, Some(big)).is_err());
        assert!(drafts.get("  ").is_err());
        assert_eq!(drafts.get("a.dg").unwrap().revision, 0, "nothing was kept");
        let path = drafts.path("a.dg").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"not json").unwrap();
        assert!(drafts.get("a.dg").is_err());
    }
}
