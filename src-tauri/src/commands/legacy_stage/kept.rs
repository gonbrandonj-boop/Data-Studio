//! What a row's model is drawn from, kept once read from an old client: its tables, meshes and textures. A pick looks
//! at a model many times a second, and each look read, parsed and decoded the same files again (Episode 8's
//! `DBMonsterData` alone takes a quarter of a second). A file is kept while its client is the one open (the same
//! [`OpenArchive`]) and its change list the same reading (any staged file changes it); what a file is read as besides
//! (a code page, a reader) is part of its key. An open table is never kept here ([`super::client_table`]).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::legacy::changes::ChangeList;
use crate::legacy::row_files::change_list;
use crate::state::{AppState, OpenArchive};

/// What a file was read from, and as what.
pub(crate) struct Key {
    archive: Weak<OpenArchive>,
    archive_id: u64,
    entry: usize,
    list: Arc<ChangeList>,
    /// How it was read: its code page, its reader.
    how: String,
}

impl Key {
    /// The entry `entry` of `archive` as the client is now, read as `how`; `None` when its change list does not read,
    /// so nothing of it is kept.
    pub(crate) fn of(
        state: &AppState,
        archive: &Arc<OpenArchive>,
        archive_id: u64,
        entry: usize,
        how: String,
    ) -> Option<Self> {
        Some(Self {
            archive: Arc::downgrade(archive),
            archive_id,
            entry,
            list: change_list(state, archive)?,
            how,
        })
    }

    /// The same client (not one opened again at that id), entry, change list reading and way of reading.
    fn is(&self, other: &Key) -> bool {
        self.archive.ptr_eq(&other.archive)
            && self.archive_id == other.archive_id
            && self.entry == other.entry
            && Arc::ptr_eq(&self.list, &other.list)
            && self.how == other.how
    }
}

/// Files of one kind kept, at most `most`: the oldest let go first.
pub(crate) struct Kept<T> {
    most: usize,
    files: Mutex<VecDeque<(Key, Arc<T>)>>,
}

impl<T> Kept<T> {
    pub(crate) const fn new(most: usize) -> Self {
        Self {
            most,
            files: Mutex::new(VecDeque::new()),
        }
    }

    fn files(&self) -> MutexGuard<'_, VecDeque<(Key, Arc<T>)>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What was read from `key`, when it is kept.
    pub(crate) fn get(&self, key: &Key) -> Option<Arc<T>> {
        self.files()
            .iter()
            .find(|(k, _)| k.is(key))
            .map(|(_, v)| v.clone())
    }

    /// Keeps `value` as read from `key`: in place of what was kept of that entry read so, and of closed clients.
    pub(crate) fn keep(&self, key: Key, value: Arc<T>) {
        let mut kept = self.files();
        kept.retain(|(k, _)| {
            k.archive.strong_count() > 0
                && !(k.archive_id == key.archive_id && k.entry == key.entry && k.how == key.how)
        });
        while kept.len() >= self.most {
            kept.pop_front();
        }
        kept.push_back((key, value));
    }

    /// What `key` holds: the kept value, else `read`'s, kept when it reads. No key: read, and nothing kept.
    pub(crate) fn or_read<E>(
        &self,
        key: Option<Key>,
        read: impl FnOnce() -> Result<T, E>,
    ) -> Result<Arc<T>, E> {
        if let Some(value) = key.as_ref().and_then(|k| self.get(k)) {
            return Ok(value);
        }
        let value = Arc::new(read()?);
        if let Some(key) = key {
            self.keep(key, value.clone());
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests;
