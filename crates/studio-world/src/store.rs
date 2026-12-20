//! A map's history and its saved copies, in a folder of the studio's own: `history.json` lists each record, and
//! `copies\<sha>.svmap` and `copies\<sha>.wld` hold each half as it was. A copy is kept once, whatever records name it.
//! A snapshot is a record the user asked for and named: it holds both halves as they were then, and is kept when the
//! oldest records go.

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
/// The most records kept for one map; older ones that are no snapshot go, with the copies nothing names any more.
const MOST_ENTRIES: usize = 300;
#[cfg(test)]
pub(crate) const MOST_ENTRIES_FOR_TESTS: usize = MOST_ENTRIES;
/// The most snapshots kept for one map: they are never taken out but by the user.
pub const MOST_SNAPSHOTS: usize = 100;
/// The fewest saves a trim leaves.
pub const LEAST_KEPT: usize = 5;

/// What a map's history holds on the disk: its records of saves, its snapshots, and the copies they name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub records: usize,
    pub snapshots: usize,
    pub copies: usize,
    pub bytes: u64,
    /// Past this many records the oldest that are no snapshot go by themselves.
    pub most_records: usize,
    pub most_snapshots: usize,
}

/// The longest name of a snapshot, in characters.
pub const LONGEST_SNAPSHOT: usize = 80;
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

/// The copy of each half as it was just before a record. Written into a record when the older records that held those
/// copies go, so that what is left is still read against the copies it was made from, never against an older one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Before {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
}

impl Before {
    pub fn of(&self, half: Half) -> Option<&String> {
        match half {
            Half::Server => self.server.as_ref(),
            Half::Client => self.client.as_ref(),
        }
    }

    fn of_mut(&mut self, half: Half) -> &mut Option<String> {
        match half {
            Half::Server => &mut self.server,
            Half::Client => &mut self.client,
        }
    }

    fn is_none(&self) -> bool {
        self.server.is_none() && self.client.is_none()
    }
}

/// One record: a Save, the first look at the map, or a snapshot. A half a save does not name did not change; a
/// snapshot names every half the map had.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: u64,
    /// Milliseconds since 1970.
    pub at: u64,
    pub server: Option<HalfSave>,
    pub client: Option<HalfSave>,
    /// A snapshot's name, as the user gave it; empty for every other record.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Each half as it was just before this record, when the records that held it are gone.
    #[serde(default, skip_serializing_if = "Before::is_none")]
    pub before: Before,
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

/// A snapshot's name as it is kept: trimmed, one line, with something in it.
fn snapshot_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type the snapshot's name first".to_owned());
    }
    if name.chars().count() > LONGEST_SNAPSHOT {
        return Err(format!(
            "A snapshot's name is at most {LONGEST_SNAPSHOT} characters"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("A snapshot's name is one line of text".to_owned());
    }
    Ok(name.to_owned())
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomically(path, bytes).map_err(|e| e.to_string())
}

/// Takes the oldest `gone` records that are no snapshot out of `entries`. The first record left after one that went
/// is given the name of each half's copy as it was just before it ([`Entry::before`]): a record that did not change
/// a half is read from the record before it that did, and with that record gone it would be read from an older
/// copy, which is another map.
fn thin(entries: &mut Vec<Entry>, mut gone: usize) {
    // Each half as it was before the record looked at, and whether the records kept so far still say so.
    let mut was: [Option<String>; 2] = [None, None];
    let mut held = [true, true];
    entries.retain_mut(|e| {
        let goes = gone > 0 && e.name.is_empty();
        gone -= usize::from(goes);
        for (i, half) in Half::BOTH.into_iter().enumerate() {
            if let Some(before) = e.before.of(half) {
                was[i] = Some(before.clone());
                held[i] = false;
            }
            if !goes && !held[i] {
                *e.before.of_mut(half) = was[i].clone();
                held[i] = true;
            }
            if let Some(save) = e.half(half) {
                was[i] = Some(save.sha.clone());
                held[i] = !goes;
            }
        }
        !goes
    });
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
        let mut at = entries.iter().rev().filter(|e| e.id <= id);
        // A record that names no copy of the half did not change it: it was as before that record.
        at.find_map(|e| e.half(half).map(|h| &h.sha).or(e.before.of(half)))
            .cloned()
    }

    /// The copy of `half` as it was just before record `id` was made; `None` when nothing came before it.
    pub fn sha_before(entries: &[Entry], id: u64, half: Half) -> Option<String> {
        let own = entries.iter().find(|e| e.id == id);
        match own.and_then(|e| e.before.of(half)) {
            Some(sha) => Some(sha.clone()),
            None => id
                .checked_sub(1)
                .and_then(|was| Self::sha_at(entries, was, half)),
        }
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
            name: String::new(),
            before: Before::default(),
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
        self.write_entries(entries)?;
        Ok(Some(entry))
    }

    /// Keeps `entries` as the map's history: past [`MOST_ENTRIES`] the oldest that are no snapshot go, with the copies
    /// nothing names any more. What is left is read as before ([`thin`]).
    fn write_entries(&self, mut entries: Vec<Entry>) -> Result<()> {
        let gone = entries.len().saturating_sub(MOST_ENTRIES);
        let swept = gone > 0;
        thin(&mut entries, gone);
        let text = serde_json::to_vec_pretty(&entries).map_err(|e| e.to_string())?;
        write(&self.dir.join(HISTORY), &text)?;
        if swept {
            self.sweep(&entries);
        }
        Ok(())
    }

    /// A snapshot named `name` of the halves `now` holds: a record of its own that names every half there is, whether
    /// it changed since its last copy or not, so it stands alone when the records around it go. Refused, with nothing
    /// written, when the name is none or taken, when the map has no half, or at [`MOST_SNAPSHOTS`].
    pub fn snapshot(&self, at: u64, now: [Option<&[u8]>; 2], name: &str) -> Result<Entry> {
        let name = snapshot_name(name)?;
        // What changed is read outside the lock, as `record` does; a record made meanwhile is compared again.
        let before = self.entries()?;
        let mut halves = self.every_half(&before, now);
        let _one = Self::lock();
        let entries = self.read_entries()?;
        if entries.last().map(|e| e.id) != before.last().map(|e| e.id) {
            halves = self.every_half(&entries, now);
        }
        if halves.is_empty() {
            return Err("There is nothing of this map to keep".to_owned());
        }
        self.free_name(&entries, &name, None)?;
        Self::room(&entries)?;
        let id = match entries.last() {
            Some(e) => e.id.checked_add(1).ok_or("The map's history is full")?,
            None => 1,
        };
        let mut entry = Entry {
            id,
            at,
            server: None,
            client: None,
            name,
            before: Before::default(),
        };
        for (half, bytes, save) in halves {
            let path = self.copy_path(half, &save.sha)?;
            if !Self::kept(&path, bytes.len()) {
                write(&path, bytes)?;
            }
            *entry.half_mut(half) = Some(save);
        }
        let mut entries = entries;
        entries.push(entry.clone());
        self.write_entries(entries)?;
        Ok(entry)
    }

    /// Gives the snapshot `id` the name `name`, or with an empty name makes it a record like any other, which goes
    /// with the oldest when the history is full. Its copies are not touched. The history after it, oldest first.
    pub fn name_snapshot(&self, id: u64, name: &str) -> Result<Vec<Entry>> {
        let name = match name.trim() {
            "" => String::new(),
            _ => snapshot_name(name)?,
        };
        let _one = Self::lock();
        let mut entries = self.read_entries()?;
        self.free_name(&entries, &name, Some(id))?;
        let entry = entries
            .iter_mut()
            .find(|e| e.id == id && !e.name.is_empty())
            .ok_or("That snapshot is not in the history any more")?;
        entry.name = name;
        self.write_entries(entries.clone())?;
        self.read_entries()
    }

    /// Refuses a snapshot more than a map keeps.
    fn room(entries: &[Entry]) -> Result<()> {
        if entries.iter().filter(|e| !e.name.is_empty()).count() >= MOST_SNAPSHOTS {
            return Err(format!(
                "A map keeps at most {MOST_SNAPSHOTS} snapshots: take one out first. Nothing was kept"
            ));
        }
        Ok(())
    }

    /// Whether a snapshot named `name` would be taken as the history is now: the refusals of [`Store::snapshot`]
    /// that need no copy, for a caller that writes something else first and must not when the snapshot is refused.
    pub fn snapshot_allowed(&self, name: &str) -> Result<()> {
        let name = snapshot_name(name)?;
        let _one = Self::lock();
        let entries = self.read_entries()?;
        self.free_name(&entries, &name, None)?;
        Self::room(&entries)
    }

    /// Refuses `name` when another record than `but` has it, in any case.
    fn free_name(&self, entries: &[Entry], name: &str, but: Option<u64>) -> Result<()> {
        let taken = |e: &&Entry| Some(e.id) != but && e.name.to_lowercase() == name.to_lowercase();
        match entries.iter().find(taken) {
            Some(_) if !name.is_empty() => Err(format!(
                "There is already a snapshot named \"{name}\". Nothing was kept"
            )),
            _ => Ok(()),
        }
    }

    /// Every half of `now`, with what changed since its last copy in `entries` (nothing, when it is that copy).
    fn every_half<'a>(
        &self,
        entries: &[Entry],
        now: [Option<&'a [u8]>; 2],
    ) -> Vec<(Half, &'a [u8], HalfSave)> {
        let changed = self.halves(entries, now);
        let mut out = Vec::new();
        for (half, bytes) in Half::BOTH.into_iter().zip(now) {
            let Some(bytes) = bytes else { continue };
            let save = match changed.iter().find(|(h, ..)| *h == half) {
                Some((_, _, save)) => save.clone(),
                None => HalfSave {
                    sha: hex::encode(sha256(bytes)),
                    first: false,
                    changes: Vec::new(),
                    more: 0,
                },
            };
            out.push((half, bytes, save));
        }
        out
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

    /// What the map's history holds on the disk now.
    pub fn usage(&self) -> Result<Usage> {
        let _one = Self::lock();
        Ok(self.usage_of(&self.read_entries()?))
    }

    fn usage_of(&self, entries: &[Entry]) -> Usage {
        let (mut copies, mut bytes) = (0, 0);
        if let Ok(files) = std::fs::read_dir(self.dir.join(COPIES)) {
            for size in files
                .flatten()
                .take(MOST_COPY_FILES)
                .filter_map(|f| f.metadata().ok())
                .filter(|m| m.is_file())
                .map(|m| m.len())
            {
                copies += 1;
                bytes += size;
            }
        }
        let snapshots = entries.iter().filter(|e| !e.name.is_empty()).count();
        Usage {
            records: entries.len() - snapshots,
            snapshots,
            copies,
            bytes,
            most_records: MOST_ENTRIES,
            most_snapshots: MOST_SNAPSHOTS,
        }
    }

    /// Keeps the newest `keep` records that are no snapshot; the older ones go, with the copies nothing names any
    /// more. Every snapshot stays, and so does each half's copy as it was just before the oldest record left, which
    /// that record and the next Save are compared with ([`thin`]). Refused, with nothing removed, under
    /// [`LEAST_KEPT`]. What the history holds after.
    pub fn trim(&self, keep: usize) -> Result<Usage> {
        if keep < LEAST_KEPT {
            return Err(format!(
                "A map keeps at least its last {LEAST_KEPT} saves. Nothing was removed"
            ));
        }
        let _one = Self::lock();
        let mut entries = self.read_entries()?;
        let plain = entries.iter().filter(|e| e.name.is_empty()).count();
        let gone = plain.saturating_sub(keep);
        if gone == 0 {
            return Ok(self.usage_of(&entries));
        }
        thin(&mut entries, gone);
        let text = serde_json::to_vec_pretty(&entries).map_err(|e| e.to_string())?;
        write(&self.dir.join(HISTORY), &text)?;
        self.sweep(&entries);
        Ok(self.usage_of(&entries))
    }

    /// Removes the copies no record names. A copy that cannot be removed stays.
    fn sweep(&self, entries: &[Entry]) {
        let named: Vec<String> = entries
            .iter()
            .flat_map(|e| {
                Half::BOTH.into_iter().flat_map(move |h| {
                    let shas = e.half(h).map(|s| &s.sha).into_iter().chain(e.before.of(h));
                    shas.map(move |sha| format!("{}.{}", sha.to_ascii_lowercase(), h.ext()))
                })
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
