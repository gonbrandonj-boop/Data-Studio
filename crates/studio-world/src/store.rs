//! A map's history and its saved copies, in a folder of the studio's own: `history.json` lists each record, and
//! `copies\<sha>.svmap` and `copies\<sha>.wld` hold each half as it was. A copy is kept once, whatever records name it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;

use crate::Result;
use crate::rows::{Change, List, changes, client_rows, server_rows};

const HISTORY: &str = "history.json";
const COPIES: &str = "copies";
/// The most records kept for one map; older ones go, with the copies nothing names any more.
const MOST_ENTRIES: usize = 300;
/// The largest history file read.
const MOST_HISTORY_BYTES: u64 = 32 << 20;
/// The largest copy read: a big field map is a few tens of megabytes.
const MOST_COPY_BYTES: u64 = 512 << 20;
/// The most files looked at in the copies folder.
const MOST_COPY_FILES: usize = 10_000;

/// One map's history is read and written by one call at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The two halves of a map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Half {
    /// The server's `.svmap`.
    Server,
    /// The client's `.wld`.
    Client,
}

impl Half {
    pub const BOTH: [Half; 2] = [Half::Server, Half::Client];

    fn ext(self) -> &'static str {
        match self {
            Half::Server => "svmap",
            Half::Client => "wld",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Half::Server => "the server map",
            Half::Client => "the client's map",
        }
    }

    /// The half's rows, for comparing.
    pub fn rows(self, bytes: &[u8]) -> Result<Vec<List>> {
        match self {
            Half::Server => {
                let map = studio_formats::world::svmap::read(bytes).map_err(|e| e.to_string())?;
                Ok(server_rows(&map))
            }
            Half::Client => match studio_formats::legacy::world::read("map.wld", bytes, false) {
                Ok(studio_formats::legacy::world::Opened {
                    value: studio_formats::world::scene::WorldModel::World(w),
                    ..
                }) => Ok(client_rows(&w)),
                Ok(_) => Err("it is not a .wld".to_owned()),
                Err(e) => Err(e.to_string()),
            },
        }
    }
}

/// A half as a record found it: its copy, and what changed since the copy before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HalfSave {
    pub sha: String,
    /// The first copy of this half: nothing came before it.
    pub first: bool,
    pub changes: Vec<Change>,
    /// Changes not listed.
    pub more: usize,
}

/// One record: a Save, or the first look at the map. A half it does not name did not change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: u64,
    /// Milliseconds since 1970.
    pub at: u64,
    pub server: Option<HalfSave>,
    pub client: Option<HalfSave>,
}

impl Entry {
    pub fn half(&self, half: Half) -> Option<&HalfSave> {
        match half {
            Half::Server => self.server.as_ref(),
            Half::Client => self.client.as_ref(),
        }
    }

    fn half_mut(&mut self, half: Half) -> &mut Option<HalfSave> {
        match half {
            Half::Server => &mut self.server,
            Half::Client => &mut self.client,
        }
    }
}

/// The folder of one map's history.
pub struct Store {
    dir: PathBuf,
}

fn read_bounded(path: &Path, most: u64) -> Result<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(most + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() as u64 > most {
        return Err(format!(
            "{} is larger than the studio reads",
            path.display()
        ));
    }
    Ok(bytes)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomically(path, bytes).map_err(|e| e.to_string())
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Every record, oldest first; none before the first.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        let _one = Self::lock();
        self.read_entries()
    }

    fn read_entries(&self) -> Result<Vec<Entry>> {
        let path = self.dir.join(HISTORY);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let bytes = read_bounded(&path, MOST_HISTORY_BYTES)?;
        serde_json::from_slice(&bytes)
            .map_err(|e| format!("{} cannot be read: {e}", path.display()))
    }

    fn copy_path(&self, half: Half, sha: &str) -> Result<PathBuf> {
        if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("That copy is not one the studio keeps".to_owned());
        }
        Ok(self.dir.join(COPIES).join(format!("{sha}.{}", half.ext())))
    }

    /// The copy `sha` of `half`.
    pub fn copy(&self, half: Half, sha: &str) -> Result<Vec<u8>> {
        let bytes = read_bounded(&self.copy_path(half, sha)?, MOST_COPY_BYTES)?;
        if hex::encode(sha256(&bytes)) != sha.to_ascii_lowercase() {
            return Err(format!("The kept copy of {} is damaged", half.name()));
        }
        Ok(bytes)
    }

    /// The copy of `half` as it was once record `id` was made: that record's, or the one before it that has it.
    pub fn sha_at(entries: &[Entry], id: u64, half: Half) -> Option<String> {
        let at = entries.iter().rev().filter(|e| e.id <= id);
        at.filter_map(|e| e.half(half))
            .map(|h| h.sha.clone())
            .next()
    }

    /// Records the halves `now` holds: each one that differs from its last copy is kept, with what changed. `None` when
    /// neither changed.
    pub fn record(&self, at: u64, now: [Option<&[u8]>; 2]) -> Result<Option<Entry>> {
        // The copies are read and compared outside the lock; a record made meanwhile is caught below and compared again.
        let before = self.entries()?;
        let mut halves = self.halves(&before, now);
        let _one = Self::lock();
        let mut entries = self.read_entries()?;
        if entries.last().map(|e| e.id) != before.last().map(|e| e.id) {
            halves = self.halves(&entries, now);
        }
        let id = match entries.last() {
            Some(e) => e.id.checked_add(1).ok_or("The map's history is full")?,
            None => 1,
        };
        let mut entry = Entry {
            id,
            at,
            server: None,
            client: None,
        };
        for (half, bytes, save) in halves {
            let path = self.copy_path(half, &save.sha)?;
            if !Self::kept(&path, bytes.len()) {
                write(&path, bytes)?;
            }
            *entry.half_mut(half) = Some(save);
        }
        if entry.server.is_none() && entry.client.is_none() {
            return Ok(None);
        }
        entries.push(entry.clone());
        let gone = entries.len().saturating_sub(MOST_ENTRIES);
        entries.drain(..gone);
        let text = serde_json::to_vec_pretty(&entries).map_err(|e| e.to_string())?;
        write(&self.dir.join(HISTORY), &text)?;
        if gone > 0 {
            self.sweep(&entries);
        }
        Ok(Some(entry))
    }

    /// Each half of `now` that differs from its last copy in `entries`, with what changed.
    fn halves<'a>(
        &self,
        entries: &[Entry],
        now: [Option<&'a [u8]>; 2],
    ) -> Vec<(Half, &'a [u8], HalfSave)> {
        let mut out = Vec::new();
        for (half, bytes) in Half::BOTH.into_iter().zip(now) {
            let Some(bytes) = bytes else { continue };
            let sha = hex::encode(sha256(bytes));
            let last = Self::sha_at(entries, u64::MAX, half);
            if last.as_deref() == Some(sha.as_str()) {
                continue;
            }
            let (changes, more) = match &last {
                Some(was) => self.changed(half, was, bytes),
                None => (Vec::new(), 0),
            };
            let first = last.is_none();
            out.push((
                half,
                bytes,
                HalfSave {
                    sha,
                    first,
                    changes,
                    more,
                },
            ));
        }
        out
    }

    /// Whether the copy at `path` is there at the right size; one of another size is damaged and is written again.
    /// shortcut: a damaged copy of the right size is not caught here (reading it would cost a full read under the
    /// lock); [`Store::copy`] still refuses it by its sha.
    fn kept(path: &Path, len: usize) -> bool {
        std::fs::metadata(path).is_ok_and(|m| m.len() == len as u64)
    }

    /// What changed from the copy `was` of `half` to `now`.
    pub fn changed(&self, half: Half, was: &str, now: &[u8]) -> (Vec<Change>, usize) {
        let words = |why: String| {
            let words = format!(
                "{} changed; its rows could not be compared: {why}",
                half.name()
            );
            (
                vec![Change {
                    list: String::new(),
                    row: None,
                    words,
                }],
                0,
            )
        };
        let before = match self.copy(half, was).and_then(|b| half.rows(&b)) {
            Ok(rows) => rows,
            Err(why) => return words(why),
        };
        match half.rows(now) {
            Ok(after) => changes(&before, &after),
            Err(why) => words(why),
        }
    }

    /// Removes the copies no record names. A copy that cannot be removed stays.
    fn sweep(&self, entries: &[Entry]) {
        let named: Vec<String> = entries
            .iter()
            .flat_map(|e| {
                Half::BOTH
                    .into_iter()
                    .filter_map(|h| e.half(h).map(|s| format!("{}.{}", s.sha, h.ext())))
            })
            .collect();
        let Ok(files) = std::fs::read_dir(self.dir.join(COPIES)) else {
            return;
        };
        for file in files.flatten().take(MOST_COPY_FILES) {
            let name = file.file_name().to_string_lossy().to_ascii_lowercase();
            if !named.contains(&name) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
}
