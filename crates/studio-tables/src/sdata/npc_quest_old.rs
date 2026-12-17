//! Episode 4's and 5's `NPC\NpcQuest.SData`: the NPCs and item links as Episode 6's file has them (`npc_quest.rs`), then
//! quests of 3 results. shStudio reads quests of 3 or 6 results (`shStudio2.exe` 0x4aeca0). A quest is its id, name and
//! description, 165 bytes and 7 texts: the 87 bytes Episode 6's quest has, then 26 bytes per result, then the three
//! results' responses and the NPC's four texts.
//!
//! Where an old result's 26 bytes are in Episode 6's 33: the real Episode
//! 4 and Episode 6 clients have 1,428 quests of the same name; their bytes agree under [`RESULT_MAP`]. Bytes 0..22 are the
//! same fields (mob, item, time, grades, experience, gold), 22 and 23 the first reward's type and id, 24..26 the next
//! quest. The first reward's count and the second and third rewards have no place in the file.
//!
//! A file is read in this form only when the 6-result reader refuses it, and only when it reads to its last byte.

use super::NPCQ;
use super::fields::{count, exactly, put_text, set, tables_of, take_text};
use super::npc_quest::{self, NpcQuestFile, QuestRecord, QuestResult};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value, Vector};
use crate::tables::text::CodePage;
use crate::tables::{LayoutStore, TableDocument};

/// As `npc_quest.rs`: the NPC groups (1 the merchants, 2 the gatekeepers with three gates), the item cells, the limits.
const GROUPS: usize = 13;
const MERCHANT: usize = 1;
const GATEKEEPER: usize = 2;
const GATES: usize = 3;
const ITEM_CELLS: usize = 256 * 256;
const MAX_TEXT: usize = 65536;
const MAX_ROWS: u32 = 65535;
/// Episode 6's quest bytes, its results and their bytes, the NPC's texts (`npc_quest.rs`).
const QUEST: usize = 87;
const RESULTS: usize = 6;
const RESULT: usize = 33;
const NPC_TEXTS: usize = 4;
const OLD_RESULTS: usize = 3;
const OLD_RESULT: usize = 26;
/// An old result's bytes in Episode 6's: (old offset, Episode 6 offset, length).
const RESULT_MAP: [(usize, usize, usize); 2] = [(0, 0, 24), (24, 31, 2)];
/// A maximum level shows and saves as stored: the old clients' reading of a 60 or 70 is not known.
const RAISES: bool = false;

/// Where the NPCs and item links end: the quest count.
fn head_end(plain: &[u8]) -> Result<usize> {
    fn text(r: &mut ByteReader<'_>) -> Result<()> {
        let n = count(r, MAX_TEXT as u32, 1)?;
        r.take(n).map(drop)
    }
    fn links(r: &mut ByteReader<'_>) -> Result<()> {
        for _ in 0..2 {
            let n = count(r, u32::MAX, 2)?;
            r.take(n * 2)?;
        }
        Ok(())
    }
    let mut r = ByteReader::new(plain, "NpcQuest.SData");
    for group in 1..=GROUPS {
        for _ in 0..count(&mut r, MAX_ROWS, 1)? {
            r.take(if group == MERCHANT { 20 } else { 19 })?;
            text(&mut r)?;
            text(&mut r)?;
            if group == MERCHANT {
                let n = count(&mut r, u32::MAX, 2)?;
                r.take(n * 2)?;
            } else if group == GATEKEEPER {
                for _ in 0..GATES {
                    r.take(14)?;
                    text(&mut r)?;
                    r.take(4)?;
                }
            }
            links(&mut r)?;
        }
    }
    for _ in 0..ITEM_CELLS {
        links(&mut r)?;
    }
    Ok(r.position())
}

fn text(r: &mut ByteReader<'_>) -> Result<Vec<u8>> {
    let stored = take_text(r)?;
    if stored.len() > MAX_TEXT {
        return Err(FormatError::invalid("a text is longer than 65536 bytes"));
    }
    Ok(stored)
}

/// Reads an old file as Episode 6's, each quest with its 3 results; refused unless it ends at the last byte.
fn parse(plain: &[u8]) -> Result<NpcQuestFile> {
    let end = head_end(plain)?;
    // The NPCs and links as Episode 6's reader reads them, and exactly these bytes.
    let head = [&plain[..end], &[0; 4]].concat();
    let mut file = NpcQuestFile::parse(&head)?;
    if file.write() != head {
        return Err(FormatError::invalid(
            "NpcQuest.SData: its NPCs do not read back the same",
        ));
    }
    let mut r = ByteReader::new(&plain[end..], "NpcQuest.SData");
    for _ in 0..count(&mut r, MAX_ROWS, 2)? {
        let id = r.u16()?;
        let texts = [text(&mut r)?, text(&mut r)?];
        let fixed = r.array::<QUEST>()?;
        let raw = [(); OLD_RESULTS].map(|()| r.array::<OLD_RESULT>());
        let mut results = Vec::with_capacity(OLD_RESULTS);
        for raw in raw {
            results.push(QuestResult {
                fixed: widen(&raw?),
                response: Vec::new(),
            });
        }
        for result in &mut results {
            result.response = text(&mut r)?;
        }
        let npc_texts = (0..NPC_TEXTS)
            .map(|_| text(&mut r))
            .collect::<Result<_>>()?;
        file.quests.push(QuestRecord {
            id,
            texts,
            fixed,
            results,
            npc_texts,
        });
    }
    if !r.is_at_end() {
        return Err(FormatError::invalid(
            "NpcQuest.SData has bytes after its last quest",
        ));
    }
    Ok(file)
}

/// The old file of `file`, whose quests have 3 results.
pub(super) fn write(mut file: NpcQuestFile) -> Vec<u8> {
    let quests = std::mem::take(&mut file.quests);
    let mut out = file.write();
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(quests.len() as u32).to_le_bytes());
    for q in &quests {
        out.extend_from_slice(&q.id.to_le_bytes());
        for text in &q.texts {
            put_text(&mut out, text);
        }
        out.extend_from_slice(&q.fixed);
        for result in &q.results {
            out.extend_from_slice(&narrow(&result.fixed));
        }
        for result in &q.results {
            put_text(&mut out, &result.response);
        }
        for text in &q.npc_texts {
            put_text(&mut out, text);
        }
    }
    out
}

fn widen(old: &[u8; OLD_RESULT]) -> [u8; RESULT] {
    let mut wide = [0; RESULT];
    for (at, to, n) in RESULT_MAP {
        wide[to..to + n].copy_from_slice(&old[at..at + n]);
    }
    wide
}

fn narrow(wide: &[u8; RESULT]) -> [u8; OLD_RESULT] {
    let mut old = [0; OLD_RESULT];
    for (at, to, n) in RESULT_MAP {
        old[at..at + n].copy_from_slice(&wide[to..to + n]);
    }
    old
}

/// `plain` as an old quest file: `None` when the 6-result reader reads it, or it does not read to its end.
pub(super) fn read(plain: &[u8]) -> Option<NpcQuestFile> {
    if NpcQuestFile::parse(plain).is_ok() {
        return None;
    }
    parse(plain).ok()
}

/// Whether `plain` is an old quest file.
pub(super) fn is_old(plain: &[u8]) -> bool {
    read(plain).is_some()
}

/// The quest table of an old file in `layout`, and its results a quest; `None` when `plain` is not one.
pub(super) fn open(
    plain: &[u8],
    layout: u32,
    layouts: &LayoutStore,
    page: CodePage,
) -> Result<Option<(Vec<u8>, usize)>> {
    let Some(file) = read(plain) else {
        return Ok(None);
    };
    let schema = layouts.get(layout)?;
    let root = npc_quest::to_doc_as(&file, &schema, page, RAISES)?;
    let doc = TableDocument::from_root(NPCQ, layout, layouts, root)?;
    Ok(Some((doc.encode_verified(layouts)?, OLD_RESULTS)))
}

/// The plain body of the old file `was` with `doc`'s values (`npc_quest::from_doc_as`, each quest's 3 results with 3
/// empty ones after them); `None` when `was` is not one.
pub(super) fn body(
    doc: &TableDocument,
    was: &[u8],
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Option<Vec<u8>>> {
    let Some(mut base) = read(was) else {
        return Ok(None);
    };
    let schema = &doc.schema;
    let empty = QuestResult {
        fixed: [0; RESULT],
        response: Vec::new(),
    };
    for quest in &mut base.quests {
        quest.results.resize(RESULTS, empty.clone());
    }
    let root = padded(schema, &doc.root, page)?;
    let mut file = npc_quest::from_doc_as(schema, &root, Some(&base), page, notes, RAISES)?;
    npc_quest::room(&file, &base)?;
    // The 3 results added are empty, and come back so: nothing is dropped.
    for quest in &mut file.quests {
        quest.results.truncate(OLD_RESULTS);
    }
    Ok(Some(write(file)))
}

/// `root` with 3 empty results after each quest's 3. Refused: a quest of another number of results.
fn padded(schema: &Schema, root: &Table, page: CodePage) -> Result<Table> {
    let empty = QuestRecord {
        id: 0,
        texts: Default::default(),
        fixed: [0; QUEST],
        results: vec![
            QuestResult {
                fixed: [0; RESULT],
                response: Vec::new(),
            };
            RESULTS
        ],
        npc_texts: vec![Vec::new(); NPC_TEXTS],
    };
    let one = NpcQuestFile {
        groups: Vec::new(),
        items: Vec::new(),
        quests: vec![empty],
    };
    let doc = npc_quest::to_doc(&one, schema, page)?;
    let pads =
        &tables_of(schema, &tables_of(schema, &doc, "quests")?[0], "results")?[OLD_RESULTS..];
    let mut root = root.clone();
    let mut quests = tables_of(schema, &root, "quests")?.to_vec();
    for (i, quest) in quests.iter_mut().enumerate() {
        let mut results = tables_of(schema, quest, "results")?.to_vec();
        exactly("results", results.len(), OLD_RESULTS)
            .map_err(|e| FormatError::invalid(format!("quest {}: {e} in this file", i + 1)))?;
        results.extend_from_slice(pads);
        set(
            schema,
            quest,
            "results",
            Value::Vector(Vector::Tables(results)),
        )?;
    }
    set(
        schema,
        &mut root,
        "quests",
        Value::Vector(Vector::Tables(quests)),
    )?;
    Ok(root)
}

#[cfg(test)]
mod tests;
