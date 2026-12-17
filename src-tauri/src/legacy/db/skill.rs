//! The damage and heal of one skill level in the old server's `Skills`, edited from Browse through the monster
//! editor's save ([`super::edit`]). A row is found by its SkillID and SkillLevel together; level 100 is a monster's or
//! NPC's skill (`studio_formats::server_tables`). What is damage or heal, the catalog's own column names say.

use serde::{Deserialize, Serialize};

use super::browse::{self, DbColumn, DbPage};
use super::edit::{column_at, nothing, plan_of, save_of, values};
use super::save::Saved;
use super::script::Target;
use super::sync::{Plan, Planned, refuse};
use super::{Session, lock};
use crate::error::CommandResult;
use crate::legacy::setup::Engine;
use crate::state::AppState;

const SKILLS: &str = "Skills";
const SKILL_ID: &str = "SkillID";
const LEVEL: &str = "SkillLevel";
/// More rows than one skill has levels (a level is one byte in the game's own file).
const LEVELS: u64 = 1000;

/// A new value of one column.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Change {
    pub column: String,
    pub value: String,
}

/// A skill level as its editor shows it: its damage and heal columns and their values.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Skill {
    pub skill: i64,
    pub level: i64,
    pub name: Option<String>,
    pub columns: Vec<DbColumn>,
    pub values: Vec<Option<String>>,
}

/// `DamageType` and `TimeDamageType` choose a kind: no amount to edit.
fn is_power(column: &DbColumn) -> bool {
    let name = column.name.to_ascii_lowercase();
    let amount = name.contains("damage") || name.contains("heal");
    !column.identity && amount && !name.ends_with("type")
}

/// The row of `skill` at `level`: refused unless `Skills` has it exactly once.
fn found(s: &mut Session, (skill, level): (i64, i64)) -> CommandResult<DbPage> {
    let mut page = browse::page(s, SKILLS, Some((SKILL_ID, &skill.to_string())), 0, LEVELS)?;
    let Some(at) = column_at(&page, LEVEL) else {
        return Err(refuse(format!("{} has no column {LEVEL}", page.table)));
    };
    if page.total > LEVELS {
        return Err(refuse(format!(
            "{} rows of {} have {SKILL_ID} {skill}: too many for one skill. Nothing was sent",
            page.total, page.table
        )));
    }
    let wanted = level.to_string();
    page.rows
        .retain(|r| r[at].as_deref() == Some(wanted.as_str()));
    if page.rows.len() != 1 {
        return Err(refuse(format!(
            "{} rows of {} have {SKILL_ID} {skill} and {LEVEL} {level}: a skill level is edited only when one row has \
             it. Nothing was sent",
            page.rows.len(),
            page.table
        )));
    }
    Ok(page)
}

/// Skill `skill` at `level` in connection `index` of the client open as `id`, read only.
pub(crate) fn skill(
    state: &AppState,
    id: u64,
    index: usize,
    skill: i64,
    level: i64,
) -> CommandResult<Skill> {
    let (_, session) = super::opened(state, id, index)?;
    let page = found(&mut lock(&session), (skill, level))?;
    let row = &page.rows[0];
    let shown = (page.columns.iter().zip(row)).filter(|(c, _)| is_power(c));
    let (columns, values): (Vec<_>, Vec<_>) = shown.map(|(c, v)| (c.clone(), v.clone())).unzip();
    if columns.is_empty() {
        return Err(refuse(format!(
            "{} has no damage or heal columns",
            page.table
        )));
    }
    Ok(Skill {
        skill,
        level,
        name: column_at(&page, "SkillName").and_then(|at| row[at].clone()),
        columns,
        values,
    })
}

/// The one `UPDATE` of `changes`, refused before anything is sent for a column that is neither damage nor heal.
fn planned(
    page: &DbPage,
    (skill, level): (i64, i64),
    changes: &[Change],
    target: &Target,
) -> CommandResult<Planned> {
    if changes.is_empty() {
        return Err(refuse("Change a value first: nothing was sent"));
    }
    let other = |c: &&Change| {
        let at = column_at(page, &c.column);
        at.is_some_and(|at| !is_power(&page.columns[at]))
    };
    if let Some(c) = changes.iter().find(other) {
        return Err(refuse(format!(
            "{} is neither damage nor heal of {}. Nothing was sent",
            c.column, page.table
        )));
    }
    let sets: Vec<(&str, &str)> = (changes.iter())
        .map(|c| (c.column.as_str(), c.value.as_str()))
        .collect();
    let mut planned = nothing();
    let by = [(SKILL_ID, skill), (LEVEL, level)];
    values(page, &by, &sets, target, &mut planned)?;
    Ok(planned)
}

/// What a save of `changes` to a skill level (its SkillID and SkillLevel) would send; nothing is sent.
pub(crate) fn plan(
    state: &AppState,
    id: u64,
    index: usize,
    key: (i64, i64),
    changes: &[Change],
    dialect: Option<Engine>,
) -> CommandResult<Plan> {
    plan_of(
        state,
        (id, index),
        &format!("skill {} level {}", key.0, key.1),
        changes.len(),
        dialect,
        |s| found(s, key),
        |page, target| planned(page, key, changes, target),
    )
}

/// Saves `changes` to a skill level as the plan `token` names, by the monster save's rules ([`super::edit::save`]).
pub(crate) fn save(
    state: &AppState,
    id: u64,
    index: usize,
    key: (i64, i64),
    changes: &[Change],
    token: &str,
) -> CommandResult<Saved> {
    let what = format!("skill {} level {}", key.0, key.1);
    save_of(state, (id, index), what, token, |s| {
        let page = found(s, key)?;
        planned(
            &page,
            key,
            changes,
            &Target::of(s.engine, s.engine, &s.schema),
        )
    })
}
