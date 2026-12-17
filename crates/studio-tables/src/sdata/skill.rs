//! `Character\Skill.SData` and `Monster\NpcSkill.SData`:
//! a skill count (its low word is used, at most 4,096), then per skill 15 levels, each two dword-length texts (a last
//! NUL is dropped) and 138 record bytes. A skill's id is its position plus 1; an NPC skill's first level is level 100.

use super::fields::{
    Slot, bytes_of, copy, count, fill, int, int_of, list, live_slots, new_row, object_of, put_text,
    set, set_int, store, stored_text, tables_of,
};
use super::item::{SOURCE_OR_BASE, not_in_sdata, only_in_table, sample};
use crate::binary::ByteReader;
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Schema, Table, Value, Vector};
use std::collections::HashMap;

pub const TAIL: usize = 138;
pub const LEVELS: usize = 15;
pub(super) const MAX_SKILLS: u32 = 4096;
const NPC_SKILL_LEVEL: u64 = 0x64;

/// The fields `ReadSkillDefinition` reads from the 138 record bytes, but `type_detail` (read modulo 1,000). The
/// server's numbers are [`SERVER_SLOTS`].
pub(crate) const SLOTS: &[(&str, Slot)] = &[
    ("record_level", int(0, 1)),
    ("icon", int(1, 2)),
    ("animation_selector", int(3, 1)),
    ("unknown04", int(4, 2)),
    ("unknown06", int(6, 1)),
    ("unknown07", int(7, 2)),
    ("required_character_level", int(9, 2)),
    ("race_faction_selector", int(11, 1)),
    ("job_flags", list(12, 1, 6, 1)),
    ("required_grow_mode", int(18, 1)),
    ("learn_cost", int(19, 1)),
    ("type_show", int(20, 1)),
    ("type_attack", int(21, 1)),
    ("type_effect", int(22, 1)),
    ("weapon_eligibility", list(25, 1, 16, 1)),
    ("sp_cost", int(41, 2)),
    ("mp_cost", int(43, 2)),
    ("ready_time", int(45, 1)),
    ("reset_time", int(46, 2)),
    ("attack_range", int(48, 1)),
    ("status_type", int(49, 1)),
    ("attribute", int(50, 1)),
    ("disable_related", int(51, 2)),
    ("previous_skill_id", int(53, 2)),
    ("success_type", int(55, 1)),
    ("success_value", int(56, 1)),
    ("target_type", int(57, 1)),
    ("apply_range", int(58, 1)),
    ("multi_attack", int(59, 1)),
    ("keep_time", int(60, 2)),
    ("weapon1", int(62, 1)),
    ("weapon2", int(63, 1)),
    ("weapon_value", int(64, 1)),
    ("bag", int(65, 1)),
    ("aggro", int(66, 2)),
    ("ability_types", list(88, 3, 10, 1)),
    ("ability_values", list(89, 3, 10, 2)),
    ("fix_range", int(133, 1)),
    ("change_type", int(134, 2)),
    ("change_level", int(136, 2)),
];
const TYPE_DETAIL: usize = 23;

/// The server's numbers (damage, heal, defence, HP limit): deprecated in the
/// schema, so they are never written there; the built-in layout shows them (`legacy_layout.rs`).
pub(crate) const SERVER_SLOTS: &[(&str, Slot)] = &[
    ("damage_type", int(68, 1)),
    ("damage_hp", int(69, 2)),
    ("damage_sp", int(71, 2)),
    ("damage_mp", int(73, 2)),
    ("time_damage_type", int(75, 1)),
    ("time_damage_hp", int(76, 2)),
    ("time_damage_sp", int(78, 2)),
    ("time_damage_mp", int(80, 2)),
    ("added_damage_hp", int(82, 2)),
    ("added_damage_sp", int(84, 2)),
    ("added_damage_mp", int(86, 2)),
    ("heal_hp", int(118, 2)),
    ("heal_sp", int(120, 2)),
    ("heal_mp", int(122, 2)),
    ("periodic_heal_hp", int(124, 2)),
    ("periodic_heal_sp", int(126, 2)),
    ("periodic_heal_mp", int(128, 2)),
    ("defense_type", int(130, 1)),
    ("defense_value", int(131, 1)),
    ("limit_hp", int(132, 1)),
];

/// The skill field the SData does not hold (Episode 8's tactic zone bound).
pub const NOT_IN_SDATA: &[&str] = &["tactic_zone_bound"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillRecord {
    /// Name and description as stored.
    pub name: Vec<u8>,
    pub description: Vec<u8>,
    pub tail: [u8; TAIL],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillFile {
    /// Each skill's 15 levels.
    pub skills: Vec<Vec<SkillRecord>>,
}

impl SkillFile {
    pub fn parse(plain: &[u8]) -> Result<Self> {
        if plain.len() > super::envelope::MAX_FILE {
            return Err(FormatError::invalid("Skill.SData exceeds 16 MiB"));
        }
        let mut r = ByteReader::new(plain, "Skill.SData");
        let n = r.u32()? & 0xFFFF;
        if n > MAX_SKILLS {
            return Err(FormatError::invalid(
                "Skill.SData skill count exceeds its bound",
            ));
        }
        if n as usize > r.remaining() / (LEVELS * 8 + LEVELS * TAIL) {
            return Err(FormatError::invalid(
                "Skill.SData skill count cannot fit in the input",
            ));
        }
        let mut skills = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let mut levels = Vec::with_capacity(LEVELS);
            for _ in 0..LEVELS {
                let mut text = || -> Result<Vec<u8>> {
                    let len = count(&mut r, 1024 * 1024, 1)?;
                    Ok(r.take(len)?.to_vec())
                };
                let (name, description) = (text()?, text()?);
                levels.push(SkillRecord {
                    name,
                    description,
                    tail: r.array::<TAIL>()?,
                });
            }
            skills.push(levels);
        }
        Ok(Self { skills })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = (self.skills.len() as u32).to_le_bytes().to_vec();
        for level in self.skills.iter().flatten() {
            put_text(&mut out, &level.name);
            put_text(&mut out, &level.description);
            out.extend_from_slice(&level.tail);
        }
        out
    }
}

/// A text as `ReadString` reads it: one last NUL dropped.
pub(super) fn read_text(stored: &[u8]) -> &[u8] {
    stored.strip_suffix(&[0]).unwrap_or(stored)
}

fn word(tail: &[u8; TAIL], at: usize) -> u16 {
    u16::from_le_bytes([tail[at], tail[at + 1]])
}

/// The level number of the row at `place` in a skill.
fn level_number(npc: bool, place: usize) -> u64 {
    if npc && place == 0 {
        NPC_SKILL_LEVEL
    } else {
        place as u64 + 1
    }
}

/// The skill groups of `file` (`npc`: NpcSkill.SData). With `base` (the same list of a skill table), the
/// fields the SData lacks come from its level of the same id; `from_base` counts the levels that had one.
fn groups(
    file: &SkillFile,
    npc: bool,
    schema: &Schema,
    base: Option<(&Schema, &[Table])>,
    from_base: &mut usize,
) -> Result<Vec<Table>> {
    let (group_object, skill_object) = (
        object_of(schema, "SkillGroup")?,
        object_of(schema, "Skill")?,
    );
    let servers = live_slots(schema, skill_object, SERVER_SLOTS)?;
    let mut by_id = HashMap::new();
    if let Some((s, list)) = base {
        for group in list {
            by_id.insert(int_of(s, group, "id")?, tables_of(s, group, "levels")?);
        }
    }
    let mut out = Vec::with_capacity(file.skills.len());
    for (g, levels) in file.skills.iter().enumerate() {
        let id = g as u64 + 1;
        let base_levels = by_id.get(&id).copied().unwrap_or_default();
        let mut rows = Vec::with_capacity(LEVELS);
        for (l, level) in levels.iter().enumerate() {
            let mut row = new_row(schema, skill_object)?;
            set_int(schema, &mut row, "id", id)?;
            set_int(schema, &mut row, "level", level_number(npc, l))?;
            set(schema, &mut row, "name", ubytes(read_text(&level.name)))?;
            set(
                schema,
                &mut row,
                "description",
                ubytes(read_text(&level.description)),
            )?;
            fill(schema, &mut row, &level.tail, SLOTS)?;
            fill(schema, &mut row, &level.tail, &servers)?;
            set_int(
                schema,
                &mut row,
                "type_detail",
                u64::from(word(&level.tail, TYPE_DETAIL) % 1000),
            )?;
            if let (Some((base_schema, _)), Some(b)) = (base, base_levels.get(l)) {
                copy(base_schema, b, schema, &mut row, NOT_IN_SDATA)?;
                *from_base += 1;
            }
            rows.push(row);
        }
        let mut group = new_row(schema, group_object)?;
        set_int(schema, &mut group, "id", id)?;
        set(
            schema,
            &mut group,
            "levels",
            Value::Vector(Vector::Tables(rows)),
        )?;
        out.push(group);
    }
    Ok(out)
}

fn ubytes(b: &[u8]) -> Value {
    Value::Vector(Vector::Scalars {
        base: BaseType::UByte,
        bytes: b.to_vec(),
    })
}

/// The `SkillTable` of Skill.SData and NpcSkill.SData. A list whose file is not given comes from `base` (a
/// skill table) when there is one, else is empty; the fields the SData lacks come from the base's level of the
/// same id.
pub(crate) fn to_doc(
    skills: Option<&SkillFile>,
    npc: Option<&SkillFile>,
    schema: &Schema,
    base: Option<(&Schema, &Table)>,
    notes: &mut Vec<String>,
) -> Result<Table> {
    let mut root = new_row(schema, object_of(schema, "SkillTable")?)?;
    let (mut levels, mut from_base) = (0, 0);
    for (field, file, is_npc, label) in [
        ("skills", skills, false, "Skill.SData"),
        ("npc_skills", npc, true, "NpcSkill.SData"),
    ] {
        let base_list = match base {
            Some((s, b)) => Some((s, tables_of(s, b, field)?)),
            None => None,
        };
        let value = match (file, base_list) {
            (Some(f), _) => {
                levels += f.skills.len() * LEVELS;
                groups(f, is_npc, schema, base_list, &mut from_base)?
            }
            // The base is in the output's layout (`super::to_doc`), so its rows are copied as they are.
            (None, Some((_, list))) => {
                notes.push(format!(
                    "{field}: no {label} given, so the base's list was kept"
                ));
                list.to_vec()
            }
            (None, None) => {
                notes.push(format!("{field}: no {label} given, so the list is empty"));
                Vec::new()
            }
        };
        set(
            schema,
            &mut root,
            field,
            Value::Vector(Vector::Tables(value)),
        )?;
    }
    not_in_sdata(
        notes,
        "skill",
        NOT_IN_SDATA,
        base.is_some(),
        from_base,
        levels,
    );
    Ok(root)
}

/// Skill.SData (`npc` false) or NpcSkill.SData of the table document `root`: each group at its id's position (a missing
/// id as an empty skill), 15 levels each. What a game's layout has no field for ([`SERVER_SLOTS`]) comes from `base` at the
/// same skill and level, else are 0; a type detail the base reads the same keeps the base's stored value, and so do
/// texts.
pub(crate) fn from_doc(
    schema: &Schema,
    root: &Table,
    npc: bool,
    base: Option<&SkillFile>,
    notes: &mut Vec<String>,
) -> Result<SkillFile> {
    let (field, label) = if npc {
        ("npc_skills", "NPC skills")
    } else {
        ("skills", "skills")
    };
    let list = tables_of(schema, root, field)?;
    let servers = live_slots(schema, object_of(schema, "Skill")?, SERVER_SLOTS)?;
    let empty = || SkillRecord {
        name: Vec::new(),
        description: Vec::new(),
        tail: [0; TAIL],
    };
    let mut skills: Vec<Option<Vec<SkillRecord>>> = Vec::new();
    let (mut zeroed, mut levels_written) = (0, 0);
    let (mut rows_seen, mut renumbered) = (Vec::new(), Vec::new());
    for group in list {
        let id = int_of(schema, group, "id")?;
        if id == 0 || id > u64::from(MAX_SKILLS) {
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
        if rows.len() != LEVELS {
            return Err(FormatError::invalid(format!(
                "{label}: skill {id} has {} levels, not {LEVELS}",
                rows.len()
            )));
        }
        rows_seen.extend(rows);
        let mut levels = Vec::with_capacity(LEVELS);
        for (l, row) in rows.iter().enumerate() {
            let place = || format!("skill {id}, level {}", l + 1);
            if int_of(schema, row, "level")? != level_number(npc, l) {
                renumbered.push(place());
            }
            let previous = base.and_then(|b| b.skills.get(g)).and_then(|lv| lv.get(l));
            let mut tail = match previous {
                Some(p) => p.tail,
                None => {
                    zeroed += 1;
                    [0; TAIL]
                }
            };
            store(schema, row, &mut tail, SLOTS)?;
            store(schema, row, &mut tail, &servers)?;
            let detail = int_of(schema, row, "type_detail")?;
            if detail >= 1000 {
                return Err(FormatError::invalid(format!(
                    "{label}: {}: type detail {detail} is over 999, and the client reads {} from the SData",
                    place(),
                    detail % 1000
                )));
            }
            if u64::from(word(&tail, TYPE_DETAIL) % 1000) != detail {
                tail[TYPE_DETAIL..TYPE_DETAIL + 2].copy_from_slice(&(detail as u16).to_le_bytes());
            }
            levels.push(SkillRecord {
                name: stored_text(
                    &bytes_of(schema, row, "name")?,
                    previous.map(|p| p.name.as_slice()),
                    read_text,
                ),
                description: stored_text(
                    &bytes_of(schema, row, "description")?,
                    previous.map(|p| p.description.as_slice()),
                    read_text,
                ),
                tail,
            });
            levels_written += 1;
        }
        skills[g] = Some(levels);
    }
    let missing: Vec<String> = skills
        .iter()
        .enumerate()
        .filter(|(_, s)| s.is_none())
        .map(|(g, _)| (g + 1).to_string())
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
            "{label}: {zeroed} of {levels_written} levels have no base level, so the server's numbers (damage, heal, \
             defence, HP limit), which the table does not keep, are 0{}",
            if base.is_some() { "" } else { SOURCE_OR_BASE }
        ));
    }
    Ok(SkillFile {
        skills: skills
            .into_iter()
            .map(|s| s.unwrap_or_else(|| (0..LEVELS).map(|_| empty()).collect()))
            .collect(),
    })
}
