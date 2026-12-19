//! The files of an opened client, by number and by name.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::error::{FormatError, Result};
use crate::file_name::decode_ansi;

use super::client::OpenedClient;

/// One file of the client.
#[derive(Debug, Clone)]
pub struct Entry {
    /// What its name is looked up by ([`crate::file_name::id_of`]); 0 for a shadowed one ([`ClientArchive::is_shadowed`]).
    pub id: u64,
    pub size: u64,
    /// Its full name (ANSI, case kept).
    pub name: Vec<u8>,
    /// Its last directory name.
    pub folder: Vec<u8>,
    /// Where its bytes are in `data.saf`; in a folder of extracted files, a number that stands for its path.
    pub offset: u64,
}

/// An opened client: its `data.sah` and `data.saf`, or a folder of its extracted files.
pub struct ClientArchive {
    pub(super) path: PathBuf,
    pub(super) client: OpenedClient,
    pub(super) entries: Vec<Entry>,
    /// Of each folder, its entries ([`ClientArchive::in_folder`]); built on first use. The entries never change once
    /// opened (a change opens the client again), so it is never stale.
    pub(super) folders: OnceLock<HashMap<Vec<u8>, Vec<usize>>>,
}

impl ClientArchive {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry's full name as ANSI bytes.
    pub fn entry_name_bytes(&self, i: usize) -> Option<&[u8]> {
        Some(&self.entries.get(i)?.name)
    }

    /// The entry's full name for display; empty when there is no such entry.
    pub fn display_name(&self, i: usize) -> String {
        self.entry_name_bytes(i)
            .map(decode_ansi)
            .unwrap_or_default()
    }

    /// The entries whose full name lies directly in the folder `folder` (its path without the last `\`, empty at the
    /// top; any ASCII case), in order.
    pub fn in_folder(&self, folder: &[u8]) -> &[usize] {
        let folders = self.folders.get_or_init(|| {
            let mut folders: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
            for (i, entry) in self.entries.iter().enumerate() {
                let key = folder_path(&entry.name).to_ascii_lowercase();
                folders.entry(key).or_default().push(i);
            }
            folders
        });
        (folders.get(&folder.to_ascii_lowercase())).map_or(&[], Vec::as_slice)
    }

    /// Reads a whole entry.
    pub fn read_entry(&self, i: usize) -> Result<Vec<u8>> {
        self.read(i, u64::MAX)
    }

    /// Reads the first `max` bytes of an entry (fewer when it is shorter).
    pub fn read_entry_prefix(&self, i: usize, max: usize) -> Result<Vec<u8>> {
        self.read(i, max as u64)
    }

    fn read(&self, i: usize, max: u64) -> Result<Vec<u8>> {
        let entry =
            (self.entries.get(i)).ok_or_else(|| FormatError::invalid(format!("no entry {i}")))?;
        match self.client.is_folder() {
            true => self.read_file(entry, max),
            false => super::client::read(&self.client, entry, max),
        }
    }
}

/// The folder part of the full name `name`: up to its last `\`, empty at the top.
pub(super) fn folder_path(name: &[u8]) -> &[u8] {
    name.iter()
        .rposition(|&b| b == b'\\')
        .map_or(&[], |at| &name[..at])
}
