//! Skills and NPC skills in each episode's form: Episode 4's 3 levels a skill and
//! Episode 5's 9, each of 116 record bytes (`skill_old.rs`), and Episode 6's and Episode 8's legacy 15 of 138
//! (`skill.rs`), each changed into another through the 138 ([`skill_old::MAP`] gives the 116's places in it). Episode 8's
//! BinarySData, `DBSkillData` or `DBNpcSkillData` with its six text files, is a source and a target too ([`db`]).
//!
//! A level a file lacks is the game's empty record (two texts of one NUL, every byte 0),
//! which is what Episode 6's `Skill4.SData` and `Skill5.SData` hold after Episode 4's 3 and Episode 5's 9 levels (the
//! old record's bytes 6-7 have no known place in the 138 (one of its bytes 6-8 is new, and no sample says which):
//! a table with a value there is refused by name (narrowed by the real files' evidence to those two bytes).
//! Levels are named as the files number them, an NPC skill's first as 1 too; the game and the table show that one as
//! 100 (`skill.rs`), and a list naming one says so once.

use super::episode::{Change, Episode, Fared, Form, Lost, Target, promised};
use super::episode_fields::{Forms, as_columns, fared};
use super::fields::{Slot, tables_of};
use super::skill::{LEVELS, SLOTS, SkillFile, SkillRecord, TAIL, read_text};
use super::skill_old::{self, MAP, OLD_TAIL, OldRecord, OldSkillFile, RAW};
use super::{Kind, Output, envelope, ep8_tables, file, plain};
use crate::error::{FormatError, Result};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;

mod db;

/// Episode 8's BinarySData.
const DB: &str = "ep8-db";
const OVER: Option<&str> = Some("written over Episode 8's own files, which you choose");
/// The one line saying how the lists name an NPC skill's first level.
pub(super) const NPC_FIRST: &str = "an NPC skill's first level is level 1 in these lines, as its files store it; the game and the table show it as 100";

/// The targets of `file` (`Skill.SData`), its BinarySData's data file `db`.
macro_rules! targets {
    ($file:literal, $db:literal) => {
        &[
            Target {
                id: "ep4",
                label: concat!(
                    "Episode 4 (",
                    $file,
                    ", 3 levels a skill, 116 bytes a level)"
                ),
                episode: Episode::Ep4,
                file: $file,
                note: None,
            },
            Target {
                id: "ep5",
                label: concat!(
                    "Episode 5 (",
                    $file,
                    ", 9 levels a skill, 116 bytes a level)"
                ),
                episode: Episode::Ep5,
                file: $file,
                note: None,
            },
            Target {
                id: "ep6",
                label: concat!(
                    "Episode 6 (",
                    $file,
                    ", 15 levels a skill, 138 bytes a level)"
                ),
                episode: Episode::Ep6,
                file: $file,
                note: None,
            },
            Target {
                id: "ep8",
                label: concat!(
                    "Episode 8, legacy file (",
                    $file,
                    ", 15 levels a skill, 138 bytes a level)"
                ),
                episode: Episode::Ep8,
                file: $file,
                note: None,
            },
            Target {
                id: DB,
                label: concat!("Episode 8, BinarySData (", $db, " with its six text files)"),
                episode: Episode::Ep8,
                file: concat!($db, ".SData"),
                note: OVER,
            },
        ]
    };
}

pub(super) const SKILLS: &[Target] = targets!("Skill.SData", "DBSkillData");
pub(super) const NPC_SKILLS: &[Target] = targets!("NpcSkill.SData", "DBNpcSkillData");

/// The levels a skill holds and the bytes a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Episode 4's (3) or Episode 5's (9) levels of 116 bytes.
    Old(usize),
    /// Episode 6's and Episode 8's 15 of 138.
    Wide,
}

impl Shape {
    fn of(target: &Target) -> Self {
        match target.id {
            "ep4" => Self::Old(3),
            "ep5" => Self::Old(9),
            _ => Self::Wide,
        }
    }

    fn levels(self) -> usize {
        match self {
            Self::Old(n) => n,
            Self::Wide => LEVELS,
        }
    }

    fn record(self) -> usize {
        match self {
            Self::Old(_) => OLD_TAIL,
            Self::Wide => TAIL,
        }
    }

    fn words(self) -> &'static str {
        match self {
            Self::Old(3) => "Episode 4's file",
            Self::Old(_) => "Episode 5's file",
            Self::Wide => "Episode 6's file",
        }
    }

    /// Where byte `at` of this record is in the 138; `None`: no known place.
    fn wide(self, at: usize) -> Option<usize> {
        match self {
            Self::Wide => Some(at),
            Self::Old(_) => MAP
                .iter()
                .find(|(old, _, n)| (*old..old + n).contains(&at))
                .map(|(old, wide, _)| wide + at - old),
        }
    }

    /// The record's bytes at their places in the 138; the places it has none of are 0.
    fn widened(self, tail: &[u8]) -> Vec<u8> {
        let mut wide = vec![0; TAIL];
        for (at, &byte) in tail.iter().enumerate() {
            if let Some(to) = self.wide(at) {
                wide[to] = byte;
            }
        }
        wide
    }

    /// A 138-byte record in this one: what it has no place for is left out, a byte with no known place is 0.
    fn narrowed(self, wide: &[u8]) -> Vec<u8> {
        let at = |at: usize| self.wide(at).map_or(0, |w| wide[w]);
        (0..self.record()).map(at).collect()
    }
}

/// A level as stored: its two texts and its record bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Level {
    name: Vec<u8>,
    description: Vec<u8>,
    tail: Vec<u8>,
}

impl Level {
    /// The game's empty record.
    fn empty(record: usize) -> Self {
        Self {
            name: vec![0],
            description: vec![0],
            tail: vec![0; record],
        }
    }

    fn is_empty(&self) -> bool {
        read_text(&self.name).is_empty()
            && read_text(&self.description).is_empty()
            && self.tail.iter().all(|&b| b == 0)
    }
}

/// A skill file: its shape, each skill's levels, the bytes after its last skill.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Skills {
    shape: Shape,
    skills: Vec<Vec<Level>>,
    rest: Vec<u8>,
}

/// `body` as the studio reads it (`file::open`): 15 levels of 138 when that reader takes it, else 3 or 9 of 116 to its
/// last byte (`skill_old::read`).
fn read(body: &[u8]) -> Result<Skills> {
    if let Ok(file) = SkillFile::parse(body) {
        let rest = body[file.write().len()..].to_vec();
        let level = |r: SkillRecord| Level {
            name: r.name,
            description: r.description,
            tail: r.tail.to_vec(),
        };
        let skills = file.skills.into_iter();
        return Ok(Skills {
            shape: Shape::Wide,
            skills: skills.map(|s| s.into_iter().map(level).collect()).collect(),
            rest,
        });
    }
    let file = skill_old::read(body).ok_or_else(|| {
        FormatError::invalid(
            "Skill.SData: its skills are neither 15 levels of 138 bytes nor 3 or 9 levels of 116",
        )
    })?;
    let level = |r: OldRecord| Level {
        name: r.name,
        description: r.description,
        tail: r.tail.to_vec(),
    };
    let skills = file.skills.into_iter();
    Ok(Skills {
        shape: Shape::Old(file.levels),
        skills: skills.map(|s| s.into_iter().map(level).collect()).collect(),
        rest: Vec::new(),
    })
}

fn array<const N: usize>(tail: &[u8]) -> Result<[u8; N]> {
    tail.try_into()
        .map_err(|_| FormatError::invalid("a skill level has a record of another length"))
}

/// The file by the writer of its shape: Episode 6's, or the old one with the level count the target chose.
fn write(file: &Skills) -> Result<Vec<u8>> {
    let texts = |l: &Level| (l.name.clone(), l.description.clone());
    let mut out = match file.shape {
        Shape::Wide => {
            let level = |l: &Level| {
                let (name, description) = texts(l);
                let tail = array(&l.tail)?;
                Ok(SkillRecord {
                    name,
                    description,
                    tail,
                })
            };
            let skills = file.skills.iter();
            let skills = skills.map(|s| s.iter().map(level).collect::<Result<_>>());
            let skills = skills.collect::<Result<_>>()?;
            SkillFile { skills }.write()
        }
        Shape::Old(levels) => {
            let level = |l: &Level| {
                let (name, description) = texts(l);
                let tail = array(&l.tail)?;
                Ok(OldRecord {
                    name,
                    description,
                    tail,
                })
            };
            let skills = file.skills.iter();
            let skills = skills.map(|s| s.iter().map(level).collect::<Result<_>>());
            let skills = skills.collect::<Result<_>>()?;
            OldSkillFile { levels, skills }.write()
        }
    };
    out.extend_from_slice(&file.rest);
    Ok(out)
}

/// Level `l` of skill `g` as the files number it, as Episode 8's rows are named.
fn row(g: usize, l: usize) -> String {
    format!("{}:{}", g + 1, l + 1)
}

/// `file` in `to`'s shape: each level's bytes at their places, the levels it lacks empty, those it has no room for left
/// out, and the bytes after the last skill only into Episode 6's form, whose reader leaves them alone. Refused, by name,
/// when an old record has a value the 138 has no known place for.
fn reshaped(file: &Skills, to: Shape) -> Result<Skills> {
    let from = file.shape;
    if from != Shape::Wide && to == Shape::Wide {
        let levels = file.skills.iter().enumerate();
        let levels = levels.flat_map(|(g, s)| s.iter().enumerate().map(move |(l, v)| (g, l, v)));
        let unplaced: Vec<String> = levels
            .filter(|(_, _, level)| level.tail[RAW].iter().any(|&b| b != 0))
            .map(|(g, l, _)| row(g, l))
            .collect();
        if !unplaced.is_empty() {
            return Err(FormatError::invalid(format!(
                "{} has a value in bytes 6-7 of {} level{} ({}), and Episode 6's record has no known place for them (one \
                 of its bytes 6-8 is new, and no sample says which): nothing was made",
                from.words(),
                unplaced.len(),
                if unplaced.len() == 1 { "" } else { "s" },
                super::item::sample(&unplaced)
            )));
        }
    }
    let level = |l: &Level| Level {
        tail: match from.record() == to.record() {
            true => l.tail.clone(),
            false => to.narrowed(&from.widened(&l.tail)),
        },
        ..l.clone()
    };
    let levels = |s: &Vec<Level>| {
        let at = |l: usize| s.get(l).map_or_else(|| Level::empty(to.record()), level);
        (0..to.levels()).map(at).collect()
    };
    Ok(Skills {
        shape: to,
        skills: file.skills.iter().map(levels).collect(),
        rest: match to {
            Shape::Wide => file.rest.clone(),
            Shape::Old(_) => Vec::new(),
        },
    })
}

/// The name of byte `at` of the 138: the table's field, else the game's column, else the byte.
fn named(at: usize) -> String {
    let covers = |start: usize, width: usize| (start..start + width).contains(&at);
    let field = SLOTS.iter().find(|(_, slot)| match *slot {
        Slot::Int { at, width } => covers(at, width),
        Slot::List {
            at,
            stride,
            count,
            width,
        } => (0..count).any(|k| covers(at + k * stride, width)),
    });
    if let Some((name, _)) = field {
        return (*name).to_owned();
    }
    let columns = ep8_tables::skill_fields();
    match columns
        .iter()
        .find(|(_, start, width)| covers(*start, *width))
    {
        Some((name, start, 1)) => format!("{name} (byte {start})"),
        Some((name, start, width)) => format!("{name} (bytes {start}-{})", start + width - 1),
        None => format!("byte {at}"),
    }
}

/// Per field of the 138, the levels (`row`, its record, the record that is kept) whose kept bytes are other there, in
/// the record's order.
fn by_field(levels: impl IntoIterator<Item = (String, Vec<u8>, Vec<u8>)>) -> Vec<Lost> {
    let mut fields: Vec<(usize, String, Vec<String>)> = Vec::new();
    for (row, record, kept) in levels {
        for at in (0..TAIL).filter(|&at| kept[at] != record[at]) {
            let name = named(at);
            let i = match fields.iter().position(|(_, n, _)| *n == name) {
                Some(i) => i,
                None => {
                    fields.push((at, name, Vec::new()));
                    fields.len() - 1
                }
            };
            let rows = &mut fields[i].2;
            if rows.last() != Some(&row) {
                rows.push(row.clone());
            }
        }
    }
    fields.sort_by_key(|(at, ..)| *at);
    let lost = fields.into_iter();
    lost.map(|(_, what, rows)| Lost::levels(what, rows))
        .collect()
}

/// What `to` cannot hold of `file`: per field, the levels with a value there; the levels after its last that are not
/// empty; the bytes after the last skill.
fn lost(file: &Skills, to: Shape) -> Vec<Lost> {
    let from = file.shape;
    let mut cut = Vec::new();
    let mut kept = Vec::new();
    for (g, skill) in file.skills.iter().enumerate() {
        for (l, level) in skill.iter().enumerate() {
            if l < to.levels() {
                let wide = from.widened(&level.tail);
                let back = to.widened(&to.narrowed(&wide));
                kept.push((row(g, l), wide, back));
            } else if !level.is_empty() {
                cut.push(row(g, l));
            }
        }
    }
    let mut lost = by_field(kept);
    if !cut.is_empty() {
        let what = format!(
            "levels {}-{} ({} holds {} a skill)",
            to.levels() + 1,
            from.levels(),
            to.words(),
            to.levels()
        );
        lost.push(Lost::levels(what, cut));
    }
    if !file.rest.is_empty() && to != Shape::Wide {
        let what = format!(
            "{} bytes after the last skill ({} has no place for them)",
            file.rest.len(),
            to.words()
        );
        lost.push(Lost::levels(what, Vec::new()));
    }
    lost
}

/// What becomes of each field of a level's record from `file`'s form to `to` (`columns`: into Episode 8's column
/// files), in the levels `file` has; `lost`: the change's list, whose counts these are. The levels a form has no room
/// for, or lacks, are that list's and "Filled in"'s own lines.
fn fields(file: &Skills, to: Shape, columns: bool, lost: &[Lost]) -> Vec<Fared> {
    let places = |shape: Shape| {
        (0..shape.record())
            .map(|at| shape.wide(at))
            .collect::<Vec<_>>()
    };
    let forms = Forms {
        from: &places(file.shape),
        to: &places(to),
        columns,
    };
    let rows = file.skills.iter().map(Vec::len).sum();
    fared(&forms, TAIL, named, (rows, "skill level"), lost)
}

/// `6-8, 97-117`.
fn ranges(places: &[usize]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < places.len() {
        let start = places[at];
        while at + 1 < places.len() && places[at + 1] == places[at] + 1 {
            at += 1;
        }
        out.push(match places[at] {
            end if end == start => start.to_string(),
            end => format!("{start}-{end}"),
        });
        at += 1;
    }
    out.join(", ")
}

/// What `to` holds and `file` lacks: its levels after the file's last, and the record's places the file has none of.
fn filled(file: &Skills, to: Shape) -> Vec<String> {
    let from = file.shape;
    if file.skills.is_empty() {
        return Vec::new();
    }
    let mut filled = Vec::new();
    if to.levels() > from.levels() {
        filled.push(format!(
            "levels {}-{}: empty in every skill (no name, every byte 0), as the game makes a level its file lacks; {} \
             holds {} a skill",
            from.levels() + 1,
            to.levels(),
            from.words(),
            from.levels()
        ));
    }
    let had: Vec<usize> = (0..from.record()).filter_map(|at| from.wide(at)).collect();
    let places: Vec<usize> = (0..to.record())
        .filter_map(|at| to.wide(at))
        .filter(|at| !had.contains(at))
        .collect();
    if !places.is_empty() {
        let mut names: Vec<String> = Vec::new();
        for &at in &places {
            let name = named(at);
            let name = name.split(" (").next().unwrap_or_default().to_owned();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        filled.push(format!(
            "bytes {} ({}): 0 in every level, as the game reads a level without them; {} has no place for them",
            ranges(&places),
            names.join(", "),
            from.words()
        ));
    }
    filled
}

fn kind(npc: bool) -> Kind {
    if npc { Kind::NpcSkill } else { Kind::Skill }
}

/// The files `target` is written over: Episode 8's data file and its six text files for its BinarySData.
pub(super) fn base_of(npc: bool, target: &str) -> Vec<String> {
    match target {
        DB => db::table(npc).base_names(),
        _ => Vec::new(),
    }
}

/// The form of the skill table `source`: Episode 8's BinarySData, or the targets whose levels and bytes a level
/// are its own (Episode 6's and Episode 8's legacy file are one form).
pub(super) fn form(npc: bool, source: &[(String, Vec<u8>)]) -> Option<Form> {
    if db::table(npc).is_db(source) {
        return Some(Form {
            row: None,
            levels: None,
            targets: vec![DB],
        });
    }
    let [(_, bytes)] = source else { return None };
    let shape = read(&plain(kind(npc), bytes).ok()?).ok()?.shape;
    let same = SKILLS
        .iter()
        .filter(|t| t.id != DB && Shape::of(t) == shape);
    Some(Form {
        row: Some(shape.record()),
        levels: Some(shape.levels()),
        targets: same.map(|t| t.id).collect(),
    })
}

/// The shape of `target`'s one file; `None` for Episode 8's BinarySData or another id.
fn shape_of(target: &str) -> Option<Shape> {
    let found = SKILLS.iter().find(|t| t.id == target && t.id != DB);
    found.map(Shape::of)
}

/// The bytes a level of `target`'s file has.
pub(super) fn row_of(target: &str) -> Option<usize> {
    shape_of(target).map(Shape::record)
}

/// The levels a skill of `target`'s file has.
pub(super) fn levels_of(target: &str) -> Option<usize> {
    shape_of(target).map(Shape::levels)
}

/// Whether `target`'s file is Episode 4's or 5's, which opens under its own rules (`skill_old.rs`).
pub(super) fn old_rules(target: &str) -> bool {
    matches!(shape_of(target), Some(Shape::Old(_)))
}

/// The skill table `source` (`npc`: the NPC skills), one file or Episode 8's data file with its text file, in
/// `target`'s form, in the envelope when `sealed`; Episode 8's BinarySData is written over `base` ([`db`]).
pub(super) fn change(
    npc: bool,
    source: &[(String, Vec<u8>)],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    let mut made = if db::table(npc).is_db(source) {
        if target.id == DB {
            return Err(FormatError::invalid(
                "the table is already Episode 8's BinarySData",
            ));
        }
        let (body, mut lost) = db::from_db(npc, source)?;
        let mut made = changed(npc, &body, target, sealed, base)?;
        lost.append(&mut made.lost);
        made.lost = lost;
        // Episode 8's BinarySData is never the target's own format, and its values were columns.
        made.same = false;
        as_columns(&mut made.fields);
        made
    } else {
        let [(_, bytes)] = source else {
            return Err(FormatError::invalid(format!(
                "a skill table is one file, {}",
                kind(npc).file_name()
            )));
        };
        changed(npc, bytes, target, sealed, base)?
    };
    let first = |l: &Lost| l.rows.iter().any(|r| r.ends_with(":1"));
    if npc && made.lost.iter().any(first) {
        made.lost.push(Lost::levels(NPC_FIRST, Vec::new()));
    }
    Ok(made)
}

/// One Skill.SData or NpcSkill.SData, `bytes`, in `target`'s form.
fn changed(
    npc: bool,
    bytes: &[u8],
    target: &Target,
    sealed: bool,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    let kind = kind(npc);
    let body = plain(kind, bytes)?;
    let file = read(&body)?;
    let to = Shape::of(target);
    let made = reshaped(&file, to)?;
    let mut lost = lost(&file, to);
    let mut filled = filled(&file, to);
    if target.id == DB {
        let into = db::to_db(npc, &made, base)?;
        lost.extend(into.lost);
        filled.extend(into.filled);
        return Ok(Change {
            outputs: into.outputs,
            fields: fields(&file, to, true, &lost),
            lost,
            filled,
            same: false,
        });
    }
    let out = write(&made)?;
    let same = file.shape == to;
    if same && out != body {
        return Err(FormatError::invalid(format!(
            "{} does not write back as it was read, so nothing was made",
            kind.file_name()
        )));
    }
    let written = if sealed { envelope::seal(&out)? } else { out };
    // Read again in the target's form: its shape (unless it holds no skill), its levels, the bytes after them.
    let again = read(&plain(kind, &written)?)?;
    let shaped = file.skills.is_empty() || again.shape == to;
    if !shaped || again.skills != made.skills || again.rest != made.rest {
        return Err(FormatError::invalid(format!(
            "{} does not read back as written, so nothing was made",
            kind.file_name()
        )));
    }
    promised_tables(npc, bytes, &written, &lost)?;
    Ok(Change {
        outputs: vec![Output {
            name: target.file.to_owned(),
            bytes: written,
        }],
        fields: fields(&file, to, false, &lost),
        lost,
        filled,
        same,
    })
}

/// Refuses `written` when the studio, opening it and `source` as tables, finds another value in a level both have but
/// `lost`'s fields of `lost`'s levels (as `file::nothing_lost` compares).
fn promised_tables(npc: bool, source: &[u8], written: &[u8], lost: &[Lost]) -> Result<()> {
    let name = kind(npc).file_name();
    let (layouts, page) = (legacy_layout::store()?, CodePage::default());
    let open = |bytes: &[u8]| -> Result<TableDocument> {
        let (table, _) = file::open(name, bytes, LAYOUT, &layouts, page)?;
        TableDocument::decode(&table, &layouts)
    };
    let (a, b) = (open(source)?, open(written)?);
    let list = if npc { "npc_skills" } else { "skills" };
    let s = &a.schema;
    let (was, now) = (tables_of(s, &a.root, list)?, tables_of(s, &b.root, list)?);
    let mut differences = Vec::new();
    if was.len() != now.len() {
        differences.push(format!(
            "{list}: {} skills, the file {}",
            was.len(),
            now.len()
        ));
    }
    for (g, (x, y)) in was.iter().zip(now).enumerate() {
        let (x, y) = (tables_of(s, x, "levels")?, tables_of(s, y, "levels")?);
        for (l, (p, q)) in x.iter().zip(y).enumerate() {
            let at = format!("skill {} ", row(g, l));
            file::differences(s, p, q, &at, &mut differences)?;
        }
    }
    let mut allowed = std::collections::HashSet::new();
    for l in lost {
        for row in &l.rows {
            allowed.insert(format!("skill {row} {}", l.what));
        }
    }
    promised(name, &differences, |d| allowed.contains(d))
}

#[cfg(test)]
mod db_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;
