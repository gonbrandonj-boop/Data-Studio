//! Episode 8's BinarySData skills, `DBSkillData` or `DBNpcSkillData` with its six text files, through the steps of
//! [`Table`].
//!
//! As a source, the data file and its one text file are the 15-level file the game's own transcoder makes of them:
//! skill `id`'s level `skilllevel` at its place, a level the rows lack the empty record, as
//! many skills as the largest id. Listed as not kept: rows outside ids 1-4096 and levels 1-15, the earlier rows of a
//! level listed twice, the tactic zone bound, cells too large for their bytes, columns no field reads, texts without a
//! row, the other five languages.
//!
//! As a target, a 15-level table is written over Episode 8's own seven files (the base, which the user chooses): a level
//! that is not empty is a row, keyed by its skill and its place (`skilllevel` the place: an NPC skill's first level is 1
//! there). A row the base has keeps its tactic zone bound and its own texts in each language it has one; a new row gets
//! the table's texts and 0. A level of the base that is empty in the table, or a skill the table does not have, is
//! removed, and listed. These lines name a level `id:skilllevel`, as Episode 8's files key it and every other list
//! names it: an NPC skill's first level is 1 (the samples' DBNpcSkillData has level 1 only).

use std::ops::Range;

use super::{Level, Shape, Skills, by_field, write};
use crate::error::{FormatError, Result};
use crate::sdata::ep8::{Record, Spec, with_nul, without_nul};
use crate::sdata::ep8_tables::skills;
use crate::sdata::episode::Lost;
use crate::sdata::episode_db::{Item, Made, Over, Table, held, row};
use crate::sdata::skill::TAIL;

/// Where a row's tactic zone bound is: after the 138 bytes, which have no place for it.
const BOUND: Range<usize> = TAIL..TAIL + 1;

fn player_skills() -> Spec {
    skills(false)
}

fn npc_skills() -> Spec {
    skills(true)
}

const SKILL_TABLE: Table = Table {
    spec: player_skills,
    data: "DBSkillData.SData",
    text: "DBSkillText",
    legacy: "Skill.SData",
    unit: "skill level",
    keys: "skill ids 1-4096 and levels 1-15",
};

const NPC_TABLE: Table = Table {
    spec: npc_skills,
    data: "DBNpcSkillData.SData",
    text: "DBNpcSkillText",
    legacy: "NpcSkill.SData",
    unit: "skill level",
    keys: "skill ids 1-4096 and levels 1-15",
};

pub(super) fn table(npc: bool) -> &'static Table {
    if npc { &NPC_TABLE } else { &SKILL_TABLE }
}

/// `source`, the data file with its text file, as the plain 15-level file, with what that file has no place for.
pub(super) fn from_db(npc: bool, source: &[(String, Vec<u8>)]) -> Result<(Vec<u8>, Vec<Lost>)> {
    let files = held(source);
    let (records, lost) = table(npc).source(&files, Some(("tactic_zone_bound", BOUND)))?;
    let count = records.iter().map(|r| r.key[0] as usize).max().unwrap_or(0);
    let level = |r: &Record| Level {
        name: with_nul(&r.texts[0]),
        description: with_nul(&r.texts[1]),
        tail: r.fixed[..TAIL].to_vec(),
    };
    let place = |r: &Record| (r.key[0] as usize - 1, r.key[1] as usize - 1);
    let mut skills = vec![vec![Level::empty(TAIL); super::LEVELS]; count];
    for r in &records {
        let (g, l) = place(r);
        skills[g][l] = level(r);
    }
    let file = Skills {
        shape: Shape::Wide,
        skills,
        rest: Vec::new(),
    };
    let body = write(&file)?;
    // Read again: every row is its level, and the file holds no other.
    let again = super::read(&body)?;
    let same = |r: &Record| {
        let (g, l) = place(r);
        again.skills.get(g).and_then(|s| s.get(l)) == Some(&level(r))
    };
    let levels = again
        .skills
        .iter()
        .flatten()
        .filter(|l| !l.is_empty())
        .count();
    let rows = records.iter().filter(|r| !level(r).is_empty()).count();
    let shaped = count == 0 || again.shape == Shape::Wide;
    if !shaped || !records.iter().all(same) || levels != rows {
        return Err(FormatError::invalid(format!(
            "{} does not read again as the levels made of it, so nothing was made",
            table(npc).data
        )));
    }
    Ok((body, lost))
}

/// `file` (15 levels of 138 bytes) written over `base`, Episode 8's data file and its six text files.
pub(super) fn to_db(npc: bool, file: &Skills, base: &[(String, Vec<u8>)]) -> Result<Made> {
    let table = table(npc);
    let base = held(base);
    let over = Over::open(table, &base)?;
    let mut made = Vec::new();
    for (g, skill) in file.skills.iter().enumerate() {
        for (l, level) in skill.iter().enumerate().filter(|(_, v)| !v.is_empty()) {
            let key = vec![g as i64 + 1, l as i64 + 1];
            let mut fixed = level.tail.clone();
            // `skilllevel` is the key's level, as the game files it.
            fixed[0] = l as u8 + 1;
            let bound = over.was.get(&key).map_or(&[0u8][..], |r| &r.fixed[BOUND]);
            fixed.extend_from_slice(bound);
            made.push(Item {
                key,
                source: level.tail.clone(),
                fixed,
                texts: [without_nul(&level.name), without_nul(&level.description)],
            });
        }
    }
    let differ = made.iter().map(|m| {
        let kept = over.expected(&m.fixed)[..TAIL].to_vec();
        (row(&m.key), m.source.clone(), kept)
    });
    let mut lost = by_field(differ);
    lost.extend(over.texts_not_kept(&made));
    if !file.rest.is_empty() {
        let what = format!(
            "{} bytes after the last skill (Episode 8's files have no place for them)",
            file.rest.len()
        );
        lost.push(Lost::levels(what, Vec::new()));
    }
    lost.extend(over.removed(&made));
    // Only the player skills have the column (Episode 8's DBNpcSkillData lacks it).
    let mut filled = over.filled(&made, (!npc).then_some("tactic_zone_bound"));
    let outputs = over.write(&made, &mut filled)?;
    Ok(Made {
        outputs,
        lost,
        filled,
    })
}
