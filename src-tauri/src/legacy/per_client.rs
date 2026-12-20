//! One reading of an open client, made once and kept: the library's counts of every map, the client's asset index. A
//! reading is kept by its client (its id and its index's SHA-256) and the revision it was read at: how many times the
//! client's change list was written ([`crate::legacy::changes::written`]) and the app's own count of saves and closes.
//! So a file staged, a change undone or a client saved makes the next call read again. Calls at once wait for one
//! reading.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::error::CommandResult;
use crate::state::{AppState, OpenArchive};

/// A client's key, the lock held while it is read, and the folder its change list is kept in.
type Filling = (String, Arc<Mutex<()>>, Option<PathBuf>);

/// A reading of each of the last `most` clients asked about; the oldest goes first.
pub(crate) struct PerClient<T> {
    most: usize,
    /// By client: the revision read at, and the reading.
    kept: Mutex<Vec<(String, u64, Arc<T>)>>,
    /// Per client: a lock held while it is read, and the folder its change list is kept in (`None`: it keeps none),
    /// found once. One small entry per client opened in the session.
    filling: Mutex<Vec<Filling>>,
}

impl<T> PerClient<T> {
    pub(crate) const fn new(most: usize) -> Self {
        Self {
            most,
            kept: Mutex::new(Vec::new()),
            filling: Mutex::new(Vec::new()),
        }
    }

    fn kept(&self) -> MutexGuard<'_, Vec<(String, u64, Arc<T>)>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The reading kept of the client `key` at `revision`.
    fn kept_now(&self, key: &str, revision: u64) -> Option<Arc<T>> {
        (self.kept().iter())
            .find(|(k, r, _)| k == key && *r == revision)
            .map(|(_, _, value)| value.clone())
    }

    /// The lock held while the client `key` is read, and the folder its change list is kept in. The folder is asked
    /// for once (`work`: it reads the client's place from the disk), so a kept reading costs no file call, and one
    /// client's writes are always counted under one folder.
    fn filling(&self, key: &str, work: impl FnOnce() -> Option<PathBuf>) -> Filling {
        let known = |all: &[Filling]| all.iter().find(|f| f.0 == key).cloned();
        let lock = || self.filling.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known(&lock()) {
            return found;
        }
        // Asked with no lock held: it reads files.
        let work = work();
        let mut all = lock();
        known(&all).unwrap_or_else(|| {
            let made = (key.to_owned(), Arc::new(Mutex::new(())), work);
            all.push(made.clone());
            made
        })
    }

    /// What `read` gives of the open client `archive_id`: the reading kept of it when its change list has not moved
    /// since, else `read`'s, kept in its place. A reading that fails is not kept.
    pub(crate) fn get(
        &self,
        state: &AppState,
        archive_id: u64,
        read: impl FnOnce(&Arc<OpenArchive>) -> CommandResult<T>,
    ) -> CommandResult<Arc<T>> {
        let archive = state.archive(archive_id)?;
        let key = format!(
            "{archive_id}:{}",
            hex::encode(archive.pack.client().index_sha256())
        );
        let (_, filling, work) = self.filling(&key, || {
            crate::legacy::changes::work_of(state, &archive).ok()
        });
        // Taken before the reading: a change staged while the client is read makes the next call read it again. A
        // client that keeps no change list (its path does not resolve) has none written.
        let written = work.map_or(0, |work| crate::legacy::changes::written(&work));
        let revision = state.change_generation().wrapping_add(written);
        if let Some(kept) = self.kept_now(&key, revision) {
            return Ok(kept);
        }
        let _one = filling.lock().unwrap_or_else(PoisonError::into_inner);
        // Another call may have read it while this one waited.
        if let Some(kept) = self.kept_now(&key, revision) {
            return Ok(kept);
        }
        let value = Arc::new(read(&archive)?);
        let mut kept = self.kept();
        kept.retain(|(k, _, _)| *k != key);
        kept.push((key, revision, value.clone()));
        if kept.len() > self.most {
            kept.remove(0);
        }
        Ok(value)
    }
}
