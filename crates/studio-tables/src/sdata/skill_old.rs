//! Episode 4's and 5's `Character\Skill.SData` and `Monster\NpcSkill.SData`: as Episode 6's file (`skill.rs`), but 3
//! levels per skill (Episode 4) or 9 (Episode 5), each of 116 record bytes. shStudio names the three forms
//! (`shStudio2.exe` 0x4c3460, strings at 0x5437a8, 0x5437e4, 0x543820): "3 levels per skill, 3 abilities per level", "9
//! levels per skill, 3 abilities per level", "15 levels per skill, 10 abilities per level".
//!
//! Where the 116 bytes are in Episode 6's 138: the real Episode 6 client
//! has each old file again in its own form, `Skill4.SData` and `Skill5.SData`. Under [`MAP`], 969 of Episode 4's 978
//! levels have the same bytes as `Skill4`'s (the other 9 differ in `type_show` only) and all 3,366 of Episode 5's the
//! same as `Skill5`'s. Episode 6's record has one byte more among bytes 4..9 and abilities 4 to 10 (bytes 97..118). The
//! old bytes 4-5 are Episode 6's (`unknown04`, the game's `effect` word): on every NPC skill level of Episode 4 and 5 that
//! has the same other bytes as Episode 6's or 8's, both bytes are equal (113 of 114, 199 of 200, 49 of
//! 49, 172 of 172 levels with a value there). The old bytes 6-7 are 0 in every level of both clients, so which of Episode
//! 6's bytes 6-8 is new is not known: they are kept as they are and shown nowhere.
//!
//! A file is read in this form only when the 15-level reader refuses it, and only when 3 or 9 levels read it to its last
//! byte.

use super::fields::{
    bytes_of, count, int_of, live_slots, object_of, put_text, store, stored_text, tables_of,
};
use super::item::{only_in_table, sample};
use super::skill::{
    self, NOT_IN_SDATA, SERVER_SLOTS, SLOTS, SkillFile, SkillRecord, TAIL, read_text,
};
use super::{SKIL, envelope};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::tables::{LayoutStore, TableDocument};

pub(super) const OLD_TAIL: usize = 116;
/// Episode 4's levels per skill, then Episode 5's.
const LEVELS: [usize; 2] = [3, 9];
/// Episode 6's copies of the two old files, in its own form (`Character\Skill4.SData`, `Skill5.SData`).
pub(super) const EP6_NAMES: [&str; 2] = ["Skill4", "Skill5"];
/// The old bytes' places in Episode 6's record: (old offset, Episode 6 offset, length).
pub(super) const MAP: [(usize, usize, usize); 3] = [(0, 0, 6), (8, 9, 88), (96, 118, 20)];
/// The old bytes Episode 6's record has no known place for.
pub(super) const RAW: std::ops::Range<usize> = 6..8;
/// `type_detail` in Episode 6's record, which the client reads modulo 1,000 (`skill.rs`).
const TYPE_DETAIL: usize = 23;
const NPC_SKILL_LEVEL: u64 = 0x64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OldRecord {
    pub(super) name: Vec<u8>,
    pub(super) description: Vec<u8>,
    pub(super) tail: [u8; OLD_TAIL],
}

/// An old skill file: every skill has `levels` levels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OldSkillFile {
    pub(super) levels: usize,
    pub(super) skills: Vec<Vec<OldRecord>>,
}

impl OldSkillFile {
    /// Reads `plain` with `levels` levels per skill, as the 15-level reader does; refused unless it ends at the last byte.
    fn parse(plain: &[u8], levels: usize) -> Result<Self> {
        if plain.len() > envelope::MAX_FILE {
            return Err(FormatError::invalid("Skill.SData exceeds 16 MiB"));
        }
        let mut r = ByteReader::new(plain, "Skill.SData");
        let n = r.u32()? & 0xFFFF;
        if n > skill::MAX_SKILLS || n as usize > r.remaining() / (levels * (8 + OLD_TAIL)) {
            return Err(FormatError::invalid(
                "Skill.SData skill count cannot fit in the input",
            ));
        }
        let mut skills = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let mut rows = Vec::with_capacity(levels);
            for _ in 0..levels {
                let mut text = || -> Result<Vec<u8>> {
                    let len = count(&mut r, 1024 * 1024, 1)?;
                    Ok(r.take(len)?.to_vec())
                };
                let (name, description) = (text()?, text()?);
                rows.push(OldRecord {
                    name,
                    description,
                    tail: r.array()?,
                });
            }
            skills.push(rows);
        }
        if !r.is_at_end() {
            return Err(FormatError::invalid(
                "Skill.SData has bytes after its last skill",
            ));
        }
        Ok(Self { levels, skills })
    }

    pub(super) fn write(&self) -> Vec<u8> {
        let mut out = (self.skills.len() as u32).to_le_bytes().to_vec();
        for level in self.skills.iter().flatten() {
            put_text(&mut out, &level.name);
            put_text(&mut out, &level.description);
            out.extend_from_slice(&level.tail);
        }
        out
    }

    /// The same skills in Episode 6's records, each with this file's levels.
    fn wide(&self) -> SkillFile {
        let level = |o: &OldRecord| SkillRecord {
            name: o.name.clone(),
            description: o.description.clone(),
            tail: widen(&o.tail),
        };
        SkillFile {
            skills: self
                .skills
                .iter()
                .map(|s| s.iter().map(level).collect())
                .collect(),
        }
    }
}

fn widen(old: &[u8; OLD_TAIL]) -> [u8; TAIL] {
    let mut wide = [0; TAIL];
    for (at, to, n) in MAP {
        wide[to..to + n].copy_from_slice(&old[at..at + n]);
    }
    wide
}

/// The old record of `wide`, its bytes without a known place from `base` (0 without one).
fn narrow(wide: &[u8; TAIL], base: Option<&[u8; OLD_TAIL]>) -> [u8; OLD_TAIL] {
    let mut old = [0; OLD_TAIL];
    for (at, to, n) in MAP {
        old[at..at + n].copy_from_slice(&wide[to..to + n]);
    }
    if let Some(base) = base {
        old[RAW].copy_from_slice(&base[RAW]);
    }
    old
}

/// `plain` as an old skill file: `None` when the 15-level reader reads it, or neither level count reads it to its end.
pub(super) fn read(plain: &[u8]) -> Option<OldSkillFile> {
    if SkillFile::parse(plain).is_ok() {
        return None;
    }
    LEVELS
        .into_iter()
        .find_map(|levels| OldSkillFile::parse(plain, levels).ok())
}

/// Whether `plain` is an old skill file.
pub(super) fn is_old(plain: &[u8]) -> bool {
    read(plain).is_some()
}

/// The skill table of an old file (`npc`: NpcSkill.SData) in `layout`, and its levels a skill; `None` when
/// `plain` is not one.
pub(super) fn open(
    npc: bool,
    plain: &[u8],
    layout: u32,
    layouts: &LayoutStore,
) -> Result<Option<(Vec<u8>, usize)>> {
    let Some(file) = read(plain) else {
        return Ok(None);
    };
    let schema = layouts.get(layout)?;
    let wide = file.wide();
    let (skills, npcs) = if npc {
        (None, Some(&wide))
    } else {
        (Some(&wide), None)
    };
    let root = skill::to_doc(skills, npcs, &schema, None, &mut Vec::new())?;
    let doc = TableDocument::from_root(SKIL, layout, layouts, root)?;
    Ok(Some((doc.encode_verified(layouts)?, file.levels)))
}

/// The plain body of the old file `was` with `doc`'s values; `None` when `was` is not one.
pub(super) fn body(
    npc: bool,
    doc: &TableDocument,
    was: &[u8],
    notes: &mut Vec<String>,
) -> Result<Option<Vec<u8>>> {
    let Some(base) = read(was) else {
        return Ok(None);
    };
    let file = from_doc(&doc.schema, &doc.root, npc, &base, notes)?;
    Ok(Some(file.write()))
}

/// The old file of `root`'s list, as `skill::from_doc`: each group at its id's place with the base's level count;
/// the bytes the layout has no field for from `base` at the same skill and level (0 for a level the base lacks).
fn from_doc(
    schema: &Schema,
    root: &Table,
    npc: bool,
    base: &OldSkillFile,
    notes: &mut Vec<String>,
) -> Result<OldSkillFile> {
    let (field, label) = if npc {
        ("npc_skills", "NPC skills")
    } else {
        ("skills", "skills")
    };
    let levels = base.levels;
    let servers = live_slots(schema, object_of(schema, "Skill")?, SERVER_SLOTS)?;
    let mut skills: Vec<Option<Vec<OldRecord>>> = Vec::new();
    let (mut zeroed, mut rows_seen, mut renumbered) = (0, Vec::new(), Vec::new());
    for group in tables_of(schema, root, field)? {
        let id = int_of(schema, group, "id")?;
        if id == 0 || id > u64::from(skill::MAX_SKILLS) {
            return Err(FormatError::invalid(format!(
                "{label}: skill id {id} is outside 1..4096"
            )));
        }
        let g = id as usize - 1;
        if skills.len() <= g {
            skills.resize(g + 1, None);
        }
        if skills[g].is_some() {
            return Err(FormatError::invalid(format!(
                "{label}: skill {id} is listed twice"
            )));
        }
        let rows = tables_of(schema, group, "levels")?;
        if rows.len() != levels {
            return Err(FormatError::invalid(format!(
                "{label}: skill {id} has {} levels, not {levels}: this file holds {levels} per skill",
                rows.len()
            )));
        }
        rows_seen.extend(rows);
        let mut out = Vec::with_capacity(levels);
        for (l, row) in rows.iter().enumerate() {
            let place = || format!("skill {id}, level {}", l + 1);
            let number = if npc && l == 0 {
                NPC_SKILL_LEVEL
            } else {
                l as u64 + 1
            };
            if int_of(schema, row, "level")? != number {
                renumbered.push(place());
            }
            let previous = base.skills.get(g).and_then(|s| s.get(l));
            zeroed += usize::from(previous.is_none());
            let mut wide = previous.map_or([0; TAIL], |p| widen(&p.tail));
            store(schema, row, &mut wide, SLOTS)?;
            store(schema, row, &mut wide, &servers)?;
            let detail = int_of(schema, row, "type_detail")?;
            if detail >= 1000 {
                return Err(FormatError::invalid(format!(
                    "{label}: {}: type detail {detail} is over 999, and the client reads {} from the SData",
                    place(),
                    detail % 1000
                )));
            }
            let stored = u16::from_le_bytes([wide[TYPE_DETAIL], wide[TYPE_DETAIL + 1]]);
            if u64::from(stored % 1000) != detail {
                wide[TYPE_DETAIL..TYPE_DETAIL + 2].copy_from_slice(&(detail as u16).to_le_bytes());
            }
            let text = |name: &str, was: Option<&Vec<u8>>| -> Result<Vec<u8>> {
                let text = bytes_of(schema, row, name)?;
                Ok(stored_text(&text, was.map(Vec::as_slice), read_text))
            };
            out.push(OldRecord {
                name: text("name", previous.map(|p| &p.name))?,
                description: text("description", previous.map(|p| &p.description))?,
                tail: narrow(&wide, previous.map(|p| &p.tail)),
            });
        }
        skills[g] = Some(out);
    }
    let missing: Vec<String> = (1..=skills.len())
        .filter(|&id| skills[id - 1].is_none())
        .map(|id| id.to_string())
        .collect();
    if !missing.is_empty() {
        notes.push(format!(
            "{label}: ids {} are not in the table and were written as empty skills",
            sample(&missing)
        ));
    }
    only_in_table(notes, schema, "skill levels", NOT_IN_SDATA, rows_seen)?;
    if !renumbered.is_empty() {
        notes.push(format!(
            "{label}: {} have another level number than their place: the SData has none, so the place counts",
            sample(&renumbered)
        ));
    }
    if zeroed > 0 && servers.is_empty() {
        notes.push(format!(
            "{label}: {zeroed} levels are new, so the server's numbers (damage, heal, defence, HP limit), which the \
             table does not keep, are 0"
        ));
    }
    let empty = || OldRecord {
        name: Vec::new(),
        description: Vec::new(),
        tail: [0; OLD_TAIL],
    };
    Ok(OldSkillFile {
        levels,
        skills: skills
            .into_iter()
            .map(|s| s.unwrap_or_else(|| (0..levels).map(|_| empty()).collect()))
            .collect(),
    })
}

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
