//! What a server's NPC table holds for its hide rule. The server places no NPC whose record's byte 0 is 1
//! and whose byte +0x124 is 7 or 8; a record no longer than 0x124 bytes reads there the next record's byte 0 in its
//! type's list, and none after the last. The server keeps the records as it reads
//! them from `NpcQuest.SData`: type 1's are
//! 0x130 bytes, the byte read after its word +2 at +0x124 (the studio's `merchant_subtype`); type 2's are 0x460 bytes,
//! its first gate's word at +0x124 (the gate's `map`); types 3 to 13 are 0x124 bytes. An old server's table is its
//! `Data\NpcQuest.SData`. The page applies the rule (`src/features/gameview/actors.ts`).

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use studio_formats::sdata::envelope;
use studio_formats::sdata::npc_quest::NpcQuestFile;

/// The server's table file in its Data folder.
pub const FILE: &str = "NpcQuest.SData";
/// The words beside a map whose NPCs are drawn without the rule, after why.
pub const SHOWN: &str = "so the NPCs a server hides are shown";
/// Type 1's byte at +0x124 is its fourth stored byte (the studio's `merchant_subtype`).
const MERCHANT_BYTE: usize = 3;

/// What the rule reads of one record: its byte 0; its byte +0x124, none for a record no longer than that; and the next
/// record's byte 0 in its type's list, none for the last.
pub type Record = (u8, Option<u8>, Option<u8>);

/// The records by NPC type and id (both from 1), as the server lists them.
#[derive(Debug, Default)]
pub struct NpcRecords(HashMap<(u32, u32), Record>);

impl NpcRecords {
    pub fn of(file: &NpcQuestFile) -> Self {
        let mut out = HashMap::new();
        for (list, kind) in file.groups.iter().zip(1u32..) {
            for (at, (npc, id)) in list.iter().zip(1u32..).enumerate() {
                let long = match kind {
                    1 => Some(npc.fixed[MERCHANT_BYTE]),
                    2 => npc.gates.first().map(|g| g.fixed[0]),
                    _ => None,
                };
                let next = list.get(at + 1).map(|n| n.fixed[0]);
                out.insert((kind, id), (npc.fixed[0], long, next));
            }
        }
        Self(out)
    }

    pub fn get(&self, kind: u32, id: u32) -> Option<Record> {
        self.0.get(&(kind, id)).copied()
    }
}

/// Tests: how often the file `path` was read.
#[cfg(test)]
pub(crate) fn reads(path: &Path) -> usize {
    READS
        .lock()
        .map_or(0, |r| r.get(path).copied().unwrap_or(0))
}

#[cfg(test)]
static READS: LazyLock<Mutex<HashMap<PathBuf, usize>>> = LazyLock::new(Default::default);

/// A table read, by its path: the length and time it had then.
type Kept = (u64, Option<SystemTime>, Arc<NpcRecords>);

/// The Server maps page reads its view again on every edit and drag, so each table is parsed once and
/// kept while its file keeps its length and time; one entry per table file (a few in a session).
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Default::default);

/// The table in the file `path`, plain or enveloped, read again only when its length or time changed; refused in words
/// (with [`SHOWN`]) when it is no plain file there (a link could lead out of the folder), is larger than the game reads,
/// or does not read.
pub fn read(path: &Path) -> Result<Arc<NpcRecords>, String> {
    let name = path.display();
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("{name} cannot be read ({e}), {SHOWN}."))?;
    if !meta.is_file() {
        return Err(format!("{name} is not a plain file, {SHOWN}."));
    }
    let stamp = (meta.len(), meta.modified().ok());
    let kept = KEPT.lock().ok().and_then(|k| k.get(path).cloned());
    if let Some((len, time, records)) = kept
        && (len, time) == stamp
    {
        return Ok(records);
    }
    let too_large = || format!("{name} is larger than the game reads (16 MiB), {SHOWN}.");
    if meta.len() > envelope::MAX_FILE as u64 {
        return Err(too_large());
    }
    #[cfg(test)]
    if let Ok(mut r) = READS.lock() {
        *r.entry(path.to_path_buf()).or_default() += 1;
    }
    // Never more than the cap, even when the file grows after its length was read.
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| {
            f.take(envelope::MAX_FILE as u64 + 1)
                .read_to_end(&mut bytes)
        })
        .map_err(|e| format!("{name} cannot be read ({e}), {SHOWN}."))?;
    if bytes.len() > envelope::MAX_FILE {
        return Err(too_large());
    }
    let file = envelope::open(&bytes).and_then(|plain| NpcQuestFile::parse(&plain));
    let records = Arc::new(
        file.map(|f| NpcRecords::of(&f))
            .map_err(|e| format!("{name} does not read as an NPC table ({e}), {SHOWN}."))?,
    );
    if let Ok(mut k) = KEPT.lock() {
        k.insert(path.to_path_buf(), (stamp.0, stamp.1, records.clone()));
    }
    Ok(records)
}
