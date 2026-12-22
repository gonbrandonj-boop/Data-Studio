//! Changing an old table's format between the episodes' clients: Episode 4, 5, 6 and
//! 8, any to any, by one rule. The table, as its form writes it with the session's edits, is shaped to the
//! target, written with the target's writer, read again in the target's form and compared with the promise: the source
//! minus what the target cannot hold ([`Change::lost`]) plus what it fills in ([`Change::filled`]). Any other difference
//! refuses the whole change. Nothing here writes a file: the caller writes [`Change::outputs`] as new files, or stages
//! them as one Replace in a client, and the table's own file never changes.
//!
//! The same format in another episode is the same body; only the envelope changes. A Replace keeps the
//! replaced entry's envelope; a new file takes the one that table has in the target episode's client
//! ([`sealed`]).

pub use super::episode_fields::{Fared, Fate};
use super::{
    Kind, Output, episode_item, episode_monster, episode_monster_ex, episode_quest, episode_skill,
    episode_small,
};
use crate::error::{FormatError, Result};

/// The episodes of the sample clients.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Episode {
    Ep4,
    Ep5,
    Ep6,
    Ep8,
}

/// A format a table can be changed into, as the dialog lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// What the dialog sends back.
    pub id: &'static str,
    pub label: &'static str,
    pub episode: Episode,
    /// The file it is written as.
    pub file: &'static str,
    /// Said beside a layout no sample proves.
    pub note: Option<&'static str>,
}

/// Said beside a format read from shStudio's own reader alone.
pub const SHSTUDIO: &str = "a layout not yet proven on a real file";

/// The SData each client keeps in the legacy envelope, read from the real samples' archives
/// (`episode/real_tests.rs`: Episode 4 none, 5 six, 6 ten, 8 eight of its legacy files); every other one is plain.
/// Episode 8's BinarySData tables take their own rule ([`super::file::own_envelope`]).
const SEALED: [(Episode, &[&str]); 4] = [
    (Episode::Ep4, &[]),
    (
        Episode::Ep5,
        &[
            "Cash.SData",
            "Item.SData",
            "Monster.SData",
            "NpcSkill.SData",
            "NpcQuest.SData",
            "Skill.SData",
        ],
    ),
    (
        Episode::Ep6,
        &[
            "Cash.SData",
            "DualLayerClothes.SData",
            "Item.SData",
            "Monster.SData",
            "NpcQuest.SData",
            "NpcSkill.SData",
            "SetItem.SData",
            "Skill.SData",
            "Skill4.SData",
            "Skill5.SData",
        ],
    ),
    (
        Episode::Ep8,
        &[
            "Cash.SData",
            "DualLayerClothes.SData",
            "Item.SData",
            "Monster.SData",
            "NpcQuest.SData",
            "NpcSkill.SData",
            "SetItem.SData",
            "Skill.SData",
        ],
    ),
];

/// Whether the client of `episode` keeps the SData `file` in the legacy envelope.
pub fn sealed(episode: Episode, file: &str) -> bool {
    let files = SEALED.iter().filter(|(e, _)| *e == episode);
    files
        .flat_map(|(_, f)| f.iter())
        .any(|f| f.eq_ignore_ascii_case(file))
}

/// Values a target cannot hold: one field, and the rows that have one there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    /// The field as the table names it, or a byte and the game's column (`byte 92 (maxlevel)`).
    pub what: String,
    /// How many rows have one.
    pub count: usize,
    /// The rows, as the table finds them; none when only their number is known.
    pub rows: Vec<String>,
    /// What a row is: `item`, `skill level`.
    pub unit: &'static str,
}

/// How many rows a list line shows.
const SHOWN: usize = 10;

impl Lost {
    /// Values of `what` in `rows`.
    pub(super) fn of(what: impl Into<String>, rows: Vec<String>) -> Self {
        Self {
            what: what.into(),
            count: rows.len(),
            rows,
            unit: "item",
        }
    }

    /// The same, of skill levels.
    pub(super) fn levels(what: impl Into<String>, rows: Vec<String>) -> Self {
        Self {
            unit: "skill level",
            ..Self::of(what, rows)
        }
    }

    /// The same, of monsters.
    pub(super) fn monsters(what: impl Into<String>, rows: Vec<String>) -> Self {
        Self {
            unit: "monster",
            ..Self::of(what, rows)
        }
    }

    /// One line of the list: `record5c: 1204 items (30:1, 30:2, ... and 1194 more)`.
    pub fn line(&self) -> String {
        let (n, rows) = (self.count, self.rows.len());
        if n == 0 {
            return self.what.clone();
        }
        let items = format!("{}{}", self.unit, if n == 1 { "" } else { "s" });
        if rows == 0 {
            return format!("{}: {n} {items}", self.what);
        }
        let shown = self.rows[..rows.min(SHOWN)].join(", ");
        let more = match n > SHOWN {
            true => format!(" and {} more", n - rows.min(SHOWN)),
            false => String::new(),
        };
        format!("{}: {n} {items} ({shown}{more})", self.what)
    }
}

/// What a change of format gives: the files, and what the dialog shows before any is written.
#[derive(Debug, Clone, Default)]
pub struct Change {
    pub outputs: Vec<Output>,
    /// What the target cannot hold, shown first ("Not kept").
    pub lost: Vec<Lost>,
    /// What the target needs and the table lacks, with its value and why ("Filled in").
    pub filled: Vec<String>,
    /// The target is the source's own format: only the envelope may change.
    pub same: bool,
    /// What becomes of each field of a record ([`Fared`]), where the change is between record forms whose places are
    /// known (items, skills); none for the other tables, whose lists above are all that is said.
    pub fields: Vec<Fared>,
}

/// The formats a table of `kind` can be changed into; none yet for a table kind that has no form here.
pub fn targets(kind: Kind) -> &'static [Target] {
    match kind {
        Kind::Item => episode_item::TARGETS,
        Kind::Skill => episode_skill::SKILLS,
        Kind::NpcSkill => episode_skill::NPC_SKILLS,
        Kind::Monster => episode_monster::TARGETS,
        Kind::MonsterEx => episode_monster_ex::TARGETS,
        Kind::NpcQuest => episode_quest::TARGETS,
        k if episode_small::is_small(k) => episode_small::targets(k),
        _ => &[],
    }
}

/// The Format menu's formats of `kind` (one item.sdata cannot hold 2 formats): its
/// [`targets`] in their order, those whose files are the same bytes as one: one file of the same name and form (what
/// [`form`] ticks together) in the same envelope ([`sealed`]), as Episode 6's and Episode 8's legacy Item.SData are (134
/// bytes a record, sealed in both clients: `episode/real_tests.rs`). Each target keeps its id.
pub fn formats(kind: Kind) -> Vec<Vec<&'static Target>> {
    let mut out: Vec<Vec<&'static Target>> = Vec::new();
    for target in targets(kind) {
        match out.iter_mut().find(|f| same_bytes(kind, f[0], target)) {
            Some(format) => format.push(target),
            None => out.push(vec![target]),
        }
    }
    out
}

/// Whether the targets `a` and `b` of `kind` write the same bytes ([`formats`]).
fn same_bytes(kind: Kind, a: &Target, b: &Target) -> bool {
    let one_file = |t: &Target| base_of(kind, t.id).is_empty();
    let shape = |t: &Target| (row_of(kind, t.id), levels_of(kind, t.id));
    let form = match kind {
        Kind::NpcQuest => episode_quest::one_form(a.id, b.id),
        k if episode_small::is_small(k) => {
            episode_small::legacy(k, a) && episode_small::legacy(k, b)
        }
        _ => row_of(kind, a.id).is_some() && shape(a) == shape(b),
    };
    form && one_file(a)
        && one_file(b)
        && a.file.eq_ignore_ascii_case(b.file)
        && sealed(a.episode, a.file) == sealed(b.episode, b.file)
}

/// The words of a format of [`formats`]: its one target's label; for several, their episodes, then the first one's words
/// about its file: "Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record)".
pub fn label_of(format: &[&Target]) -> String {
    let Some((last, rest)) = format.split_last() else {
        return String::new();
    };
    let Some(first) = rest.first() else {
        return last.label.to_owned();
    };
    let head = |t: &Target| {
        let head = t.label.split(" (").next().unwrap_or(t.label);
        head.replace(", ", "'s ")
    };
    let heads: Vec<String> = rest.iter().map(|t| head(t)).collect();
    let heads = format!("{} and {}", heads.join(", "), head(last));
    match first.label.split_once(" (") {
        Some((_, file)) => format!("{heads} ({file}"),
        None => heads,
    }
}

/// The files a change of `kind` into `target` is written over, which the user chooses: Episode 8's data file (DBItemData, DBSkillData, DBMonsterData) and its
/// six text files for its BinarySData; none when the table alone makes the target.
pub fn base_of(kind: Kind, target: &str) -> Vec<String> {
    match kind {
        Kind::Item => episode_item::base_of(target),
        Kind::Skill | Kind::NpcSkill => episode_skill::base_of(kind == Kind::NpcSkill, target),
        Kind::Monster => episode_monster::base_of(target),
        Kind::NpcQuest => episode_quest::base_of(target),
        k if episode_small::is_small(k) => episode_small::base_of(k, target),
        _ => Vec::new(),
    }
}

/// The table `kind` held in `source` (its files, named, as its form writes them with the session's edits) in the format
/// `target`. `sealed`: the envelope a Replace keeps; `None` takes the target episode's ([`sealed`]). `base`:
/// the files a target of several files is written over (Episode 8's BinarySData). Refused, with nothing made:
/// an unknown target, a source that is not one, a missing base, a write that does not read back as promised.
pub fn change(
    kind: Kind,
    source: &[(String, Vec<u8>)],
    target: &str,
    sealed: Option<bool>,
    base: &[(String, Vec<u8>)],
) -> Result<Change> {
    let found = targets(kind).iter().find(|t| t.id == target);
    let target = found.ok_or_else(|| {
        FormatError::invalid(format!(
            "{} cannot be changed into the format \"{target}\" here",
            kind.file_name()
        ))
    })?;
    let sealed = sealed.unwrap_or_else(|| self::sealed(target.episode, target.file));
    match kind {
        Kind::Item => episode_item::change(source, target, sealed, base),
        Kind::Skill | Kind::NpcSkill => {
            episode_skill::change(kind == Kind::NpcSkill, source, target, sealed, base)
        }
        Kind::Monster => episode_monster::change(source, target, sealed, base),
        // Never in an envelope.
        Kind::MonsterEx => episode_monster_ex::change(source, target),
        Kind::NpcQuest => episode_quest::change(source, target, sealed, base),
        k if episode_small::is_small(k) => episode_small::change(k, source, target, sealed, base),
        _ => Err(FormatError::invalid("no other table yet")),
    }
}

/// Refuses a change whose files, read again in the target's form, differ from the source anywhere but `allowed`:
/// `differences` are the places as `file::nothing_lost` names them.
pub(super) fn promised(
    file: &str,
    differences: &[String],
    allowed: impl Fn(&str) -> bool,
) -> Result<()> {
    let other: Vec<String> = differences
        .iter()
        .filter(|d| !allowed(d))
        .cloned()
        .collect();
    if other.is_empty() {
        return Ok(());
    }
    Err(FormatError::invalid(format!(
        "{file} would not read back as promised, so nothing was written: {}",
        super::item::sample(&other)
    )))
}

/// The form a table's files are in: the bytes a row when its rows have one length, a skill's levels
/// (Episode 4's and 5's skills have rows of one length), and the targets that are that form already (they differ in
/// their envelope at most).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Form {
    pub row: Option<usize>,
    pub levels: Option<usize>,
    pub targets: Vec<&'static str>,
}

/// The [`Form`] of the table `kind` held in `source` (as [`change`] takes it); `None` for a kind no target changes
/// yet, or files that are no table of `kind`.
pub fn form(kind: Kind, source: &[(String, Vec<u8>)]) -> Option<Form> {
    match kind {
        Kind::Item => episode_item::form(source),
        Kind::Skill | Kind::NpcSkill => episode_skill::form(kind == Kind::NpcSkill, source),
        Kind::Monster => episode_monster::form(source),
        Kind::MonsterEx => episode_monster_ex::form(source),
        Kind::NpcQuest => episode_quest::form(source),
        k if episode_small::is_small(k) => episode_small::form(k, source),
        _ => None,
    }
}

/// The bytes a row of the target `target`'s one file has, for a kind [`form`] knows; `None` for a target of several
/// files.
pub fn row_of(kind: Kind, target: &str) -> Option<usize> {
    match kind {
        Kind::Item => episode_item::row_of(target),
        Kind::Skill | Kind::NpcSkill => episode_skill::row_of(target),
        Kind::Monster => episode_monster::row_of(target),
        Kind::MonsterEx => episode_monster_ex::row_of(target),
        k if episode_small::is_small(k) => episode_small::row_of(k, target),
        _ => None,
    }
}

/// Whether the target `target`'s file opens under its form's own rules (Episode 4's and 5's skills and quests),
/// which a change of format in place cannot take.
pub fn old_rules(kind: Kind, target: &str) -> bool {
    match kind {
        Kind::Skill | Kind::NpcSkill => episode_skill::old_rules(target),
        Kind::NpcQuest => episode_quest::old_rules(target),
        _ => false,
    }
}

/// The levels a skill of the target `target`'s one file has; `None` for another kind, or a target of several files.
pub fn levels_of(kind: Kind, target: &str) -> Option<usize> {
    match kind {
        Kind::Skill | Kind::NpcSkill => episode_skill::levels_of(target),
        _ => None,
    }
}

#[cfg(test)]
mod db_real_tests;
#[cfg(test)]
mod db_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod switch_tests;
#[cfg(test)]
mod tests;
