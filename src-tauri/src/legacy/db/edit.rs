//! A monster's own values in the old server's `Mobs` and its drops in `MobItems`,
//! edited from Browse through Browse's save: every statement shown, one ask, Writing on, one transaction, each row read
//! back, any difference rolled back, the script kept. Values only as parameters; names and types from the catalog.
//!
//! A drop place: a row (MobID, ItemOrder, Grade, DropRate) fills place ItemOrder of the monster; a place without a
//! row stays zero, and grade 0 drops nothing. Drops come from places 1 to 9. A real server's copy keeps all nine rows
//! of every monster, an empty place as grade 0 and rate 0: so Clear sets 0 and 0 and keeps the row, Set updates the
//! place's row, and only a place with no row is inserted. No row is ever deleted.

use serde::{Deserialize, Serialize};

use super::browse::{self, DbColumn, DbPage};
use super::save::{Place, Saved, one_save, transact};
use super::script::{self, Statement, Target, text_of, text_param};
use super::sync::{Check, Plan, Planned, refuse, token_of};
use super::{Session, Value, lock};
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;
use crate::state::AppState;

pub(super) const MOBS: &str = "Mobs";
pub(super) const MOB_ID: &str = "MobID";
pub(super) const DROPS: &str = "MobItems";
pub(super) const ORDER: &str = "ItemOrder";
const GRADE: &str = "Grade";
pub(super) const RATE: &str = "DropRate";
/// The drop places the game reads.
pub(super) const PLACES: std::ops::RangeInclusive<u8> = 1..=9;
/// More rows than any monster's places: a read of its drops never stops short.
const DROP_ROWS: u64 = 1000;

/// A change the monster editor asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Edit {
    /// A value of the monster's row of `Mobs`.
    Value { column: String, value: String },
    /// A drop place's grade and rate.
    Drop {
        place: u8,
        grade: String,
        rate: String,
    },
    /// A drop place emptied: grade 0 and rate 0, its row kept.
    Clear { place: u8 },
}

/// A monster's changes sent with a review's save of a client table: the values the client's file has no place for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MobEdits {
    pub mob: i64,
    pub edits: Vec<Edit>,
}

/// The statements of `extra`, each monster read now, added to `into`: one transaction with what it holds already.
/// Refused, before anything is sent, for a monster named twice and as [`planned`] refuses.
pub(super) fn append(
    s: &mut Session,
    extra: &[MobEdits],
    target: &Target,
    into: &mut Planned,
) -> CommandResult<()> {
    for (i, one) in extra.iter().enumerate() {
        if extra[..i].iter().any(|e| e.mob == one.mob) {
            return Err(refuse(format!(
                "Monster {} is named twice. Nothing was sent",
                one.mob
            )));
        }
        let read = found(s, one.mob)?;
        let more = planned(&read, &one.edits, target)?;
        into.writes.extend(more.writes);
        into.checks.extend(more.checks);
        into.undo.extend(more.undo);
        into.from.push_str(&more.from);
    }
    Ok(())
}

/// A monster as the editor shows it: its row of `Mobs`, and its drop places 1 to 9.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Monster {
    pub mob: i64,
    pub columns: Vec<DbColumn>,
    /// The row's values, in `columns`' order.
    pub values: Vec<Option<String>>,
    pub drops: Vec<DropPlace>,
}

/// A drop place: its grade and rate, both `None` when it has no row.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct DropPlace {
    pub place: u8,
    pub grade: Option<String>,
    pub rate: Option<String>,
}

/// What the database holds of monster `mob`: its one row of `Mobs`, and its rows of `MobItems`.
struct Found {
    mob: i64,
    mobs: DbPage,
    drops: DbPage,
}

impl Found {
    /// The rows of drop place `place`.
    fn rows_at(&self, place: u8) -> Vec<&[Option<String>]> {
        let at = column_at(&self.drops, ORDER).unwrap_or_default();
        let place = place.to_string();
        (self.drops.rows.iter())
            .filter(|r| r[at].as_deref() == Some(place.as_str()))
            .map(Vec::as_slice)
            .collect()
    }
}

pub(super) fn column_at(page: &DbPage, name: &str) -> Option<usize> {
    (page.columns.iter()).position(|c| c.name.eq_ignore_ascii_case(name))
}

fn column<'a>(page: &'a DbPage, name: &str) -> CommandResult<&'a DbColumn> {
    let at = column_at(page, name);
    at.map(|at| &page.columns[at]).ok_or_else(|| {
        refuse(format!(
            "{} has no column {name}. Nothing was sent",
            page.table
        ))
    })
}

/// Reads monster `mob`: refused unless `Mobs` has it exactly once, and unless no drop place has two rows.
fn found(s: &mut Session, mob: i64) -> CommandResult<Found> {
    let text = mob.to_string();
    let mobs = browse::page(s, MOBS, Some((MOB_ID, &text)), 0, 2)?;
    if mobs.total != 1 {
        return Err(refuse(format!(
            "{} rows of {} have {MOB_ID} {mob}: a monster is edited only when one row has it. Nothing was sent",
            mobs.total, mobs.table
        )));
    }
    let drops = browse::page(s, DROPS, Some((MOB_ID, &text)), 0, DROP_ROWS)?;
    for name in [MOB_ID, ORDER, GRADE, RATE] {
        column(&drops, name)?;
    }
    let found = Found { mob, mobs, drops };
    if let Some(place) = PLACES.clone().find(|&p| found.rows_at(p).len() > 1) {
        return Err(refuse(format!(
            "Drop place {place} of monster {mob} has {} rows: none is written. Nothing was sent",
            found.rows_at(place).len()
        )));
    }
    Ok(found)
}

/// Monster `mob` of connection `index` of the client open as `id`, read only.
pub(crate) fn monster(state: &AppState, id: u64, index: usize, mob: i64) -> CommandResult<Monster> {
    let (_, session) = super::opened(state, id, index)?;
    let found = found(&mut lock(&session), mob)?;
    let [grade, rate] = [GRADE, RATE].map(|c| column_at(&found.drops, c).unwrap_or_default());
    let drops = PLACES
        .map(|place| {
            let row = found.rows_at(place).first().copied();
            DropPlace {
                place,
                grade: row.and_then(|r| r[grade].clone()),
                rate: row.and_then(|r| r[rate].clone()),
            }
        })
        .collect();
    Ok(Monster {
        mob,
        columns: found.mobs.columns.clone(),
        values: found.mobs.rows[0].clone(),
        drops,
    })
}

/// `name = mark` for each column, in `target`'s names, its value pushed to `params`.
fn assigned(
    target: &Target,
    columns: &[(&DbColumn, Value)],
    params: &mut Vec<Value>,
) -> Vec<String> {
    (columns.iter())
        .map(|(c, v)| {
            params.push(v.clone());
            let mark = browse::param(target.engine, params.len());
            format!("{} = {mark}", target.name(&c.name))
        })
        .collect()
}

/// Each column matching the value read too, NULL-safe.
fn matching(
    target: &Target,
    olds: &[(&DbColumn, Option<String>)],
    params: &mut Vec<Value>,
) -> Vec<String> {
    (olds.iter())
        .map(|(c, old)| match old {
            Some(old) => {
                params.push(Value::Text(old.clone()));
                let mark = text_param(target.engine, params.len());
                format!("{} = {mark}", text_of(target, c))
            }
            None => format!("{} IS NULL", target.name(&c.name)),
        })
        .collect()
}

/// The read that checks a row after the writes: the row `key` finds, holding `wanted` as written.
pub(super) fn check(
    target: &Target,
    table: &str,
    key: &[(&DbColumn, Value)],
    wanted: Vec<(DbColumn, String)>,
) -> Check {
    let mut params = Vec::new();
    let by = assigned(target, key, &mut params);
    let read: Vec<String> = wanted.iter().map(|(c, _)| text_of(target, c)).collect();
    Check {
        read: Statement {
            text: format!(
                "SELECT {} FROM {} WHERE {}",
                read.join(", "),
                target.table(table),
                by.join(" AND ")
            ),
            params,
        },
        wanted,
    }
}

/// The `UPDATE` of the values `sets` (column, value) of `page`'s one row, found by the columns `by`, and its check.
pub(super) fn values(
    page: &DbPage,
    by: &[(&str, i64)],
    sets: &[(&str, &str)],
    target: &Target,
    planned: &mut Planned,
) -> CommandResult<()> {
    let mut columns: Vec<(&DbColumn, Value)> = Vec::new();
    let (mut olds, mut wanted) = (Vec::new(), Vec::new());
    for &(name, text) in sets {
        let c = column(page, name)?;
        if by.iter().any(|(key, _)| c.name.eq_ignore_ascii_case(key)) {
            return Err(refuse(format!(
                "{} finds the row: it is not changed here. Nothing was sent",
                c.name
            )));
        }
        if c.identity {
            return Err(refuse(format!(
                "{}: the database numbers itself. Nothing was sent",
                c.name
            )));
        }
        if columns.iter().any(|(d, _)| d.name == c.name) {
            return Err(refuse(format!(
                "{} is changed twice. Nothing was sent",
                c.name
            )));
        }
        columns.push((c, script::value_of(c, Some(text))?));
        let at = column_at(page, &c.name).unwrap_or_default();
        olds.push((c, page.rows[0][at].clone()));
        wanted.push((c.clone(), text.to_owned()));
    }
    if columns.is_empty() {
        return Ok(());
    }
    let key = (by.iter())
        .map(|&(name, value)| {
            let c = column(page, name)?;
            Ok((c, script::value_of(c, Some(&value.to_string()))?))
        })
        .collect::<CommandResult<Vec<_>>>()?;
    let name = target.table(&page.table);
    (planned.undo).push(super::undo::update(target, &name, &key, &columns, &olds));
    let mut params = Vec::new();
    let set = assigned(target, &columns, &mut params);
    let mut by = assigned(target, &key, &mut params);
    by.extend(matching(target, &olds, &mut params));
    planned.writes.push(Statement {
        text: format!(
            "UPDATE {name} SET {} WHERE {}",
            set.join(", "),
            by.join(" AND ")
        ),
        params,
    });
    planned
        .checks
        .push(check(target, &page.table, &key, wanted));
    Ok(())
}

/// The statement of drop place `place` set to (grade, rate), or cleared when `set` is `None`, and its check.
fn drop_place(
    found: &Found,
    place: u8,
    set: Option<(&str, &str)>,
    target: &Target,
    planned: &mut Planned,
) -> CommandResult<()> {
    let page = &found.drops;
    if !PLACES.contains(&place) {
        return Err(refuse(format!(
            "Drop place {place}: the game reads places 1 to 9 only. Nothing was sent"
        )));
    }
    let [mob, order, grade, rate] = [MOB_ID, ORDER, GRADE, RATE].map(|c| column(page, c));
    let (mob, order, grade, rate) = (mob?, order?, grade?, rate?);
    let (g, r) = set.unwrap_or(("0", "0"));
    let key = [
        (mob, script::value_of(mob, Some(&found.mob.to_string()))?),
        (order, script::value_of(order, Some(&place.to_string()))?),
    ];
    let values = [
        (grade, script::value_of(grade, Some(g))?),
        (rate, script::value_of(rate, Some(r))?),
    ];
    let wanted = vec![(grade.clone(), g.to_owned()), (rate.clone(), r.to_owned())];
    let name = target.table(&page.table);
    let mut params = Vec::new();
    let text = match found.rows_at(place).first() {
        Some(row) => {
            let assign = assigned(target, &values, &mut params);
            let mut by = assigned(target, &key, &mut params);
            let olds = [grade, rate]
                .map(|c| (c, row[column_at(page, &c.name).unwrap_or_default()].clone()));
            (planned.undo).push(super::undo::update(target, &name, &key, &values, &olds));
            by.extend(matching(target, &olds, &mut params));
            format!(
                "UPDATE {name} SET {} WHERE {}",
                assign.join(", "),
                by.join(" AND ")
            )
        }
        None if set.is_none() => {
            return Err(refuse(format!(
                "Drop place {place} has no row: it is empty already. Nothing was sent"
            )));
        }
        None => {
            (planned.undo).push(super::undo::insert(target, &name, &key, &values));
            let all = [key.as_slice(), values.as_slice()].concat();
            let names: Vec<String> = all.iter().map(|(c, _)| target.name(&c.name)).collect();
            let marks: Vec<String> = (1..=all.len())
                .map(|n| browse::param(target.engine, n))
                .collect();
            params = all.into_iter().map(|(_, v)| v).collect();
            format!(
                "INSERT INTO {name} ({}) VALUES ({})",
                names.join(", "),
                marks.join(", ")
            )
        }
    };
    planned.writes.push(Statement { text, params });
    planned
        .checks
        .push(check(target, &page.table, &key, wanted));
    Ok(())
}

/// A plan with no statement yet.
pub(super) fn nothing() -> Planned {
    Planned {
        writes: Vec::new(),
        checks: Vec::new(),
        from: String::new(),
        undo: Vec::new(),
    }
}

/// The statements of `edits` to monster `found.mob`, in `target`'s dialect and names: one `UPDATE` of its own values,
/// then one statement per drop place. Refused, before anything is sent, for a value or place changed twice or a value
/// the database's column cannot hold.
fn planned(found: &Found, edits: &[Edit], target: &Target) -> CommandResult<Planned> {
    if edits.is_empty() {
        return Err(refuse("Change a value first: nothing was sent"));
    }
    let mut planned = nothing();
    let sets: Vec<(&str, &str)> = (edits.iter())
        .filter_map(|e| match e {
            Edit::Value { column, value } => Some((column.as_str(), value.as_str())),
            _ => None,
        })
        .collect();
    values(
        &found.mobs,
        &[(MOB_ID, found.mob)],
        &sets,
        target,
        &mut planned,
    )?;
    let mut places = Vec::new();
    for edit in edits {
        let (place, set) = match edit {
            Edit::Value { .. } => continue,
            Edit::Drop { place, grade, rate } => (*place, Some((grade.as_str(), rate.as_str()))),
            Edit::Clear { place } => (*place, None),
        };
        if places.contains(&place) {
            return Err(refuse(format!(
                "Drop place {place} is changed twice. Nothing was sent"
            )));
        }
        places.push(place);
        drop_place(found, place, set, target, &mut planned)?;
    }
    Ok(planned)
}

/// The plan of `edits` to monster `mob` on connection `index` of the client open as `id`, its script in `dialect` (the
/// connection's own when `None`). Reading only: nothing is sent that changes anything.
pub(crate) fn plan(
    state: &AppState,
    id: u64,
    index: usize,
    mob: i64,
    edits: &[Edit],
    dialect: Option<Engine>,
) -> CommandResult<Plan> {
    plan_of(
        state,
        (id, index),
        &format!("monster {mob}"),
        edits.len(),
        dialect,
        |s| found(s, mob),
        |found, target| planned(found, edits, target),
    )
}

/// The plan of `changes` changes to `what`, as [`plan`]: `read` finds the rows, `planned` makes the statements for a
/// dialect from them.
pub(super) fn plan_of<F>(
    state: &AppState,
    (id, index): (u64, usize),
    what: &str,
    changes: usize,
    dialect: Option<Engine>,
    read: impl FnOnce(&mut Session) -> CommandResult<F>,
    planned: impl Fn(&F, &Target) -> CommandResult<Planned>,
) -> CommandResult<Plan> {
    let (connection, session) = super::opened(state, id, index)?;
    let mut s = lock(&session);
    let found = read(&mut s)?;
    let ran = planned(&found, &Target::of(s.engine, s.engine, &s.schema))?;
    let target = Target::of(s.engine, dialect.unwrap_or(s.engine), &s.schema);
    let shown = planned(&found, &target)?;
    let mut title = format!("{what} saved into {}", connection.database);
    title[..1].make_ascii_uppercase();
    let header = script::header(&title, &connection.database, &target);
    Ok(Plan {
        statements: (shown.writes.iter())
            .map(|w| w.shown(target.engine))
            .collect(),
        script: script::render(target.engine, &header, &shown.writes)?,
        token: token_of(0, &ran),
        rows: ran.writes.len(),
        values: changes,
        added: 0,
        database: connection.database,
        writing: s.writing(),
    })
}

/// Saves `edits` to monster `mob` as the plan `token` names: refused, sending nothing, unless Writing is on and the
/// database still holds what the plan was made from. One transaction; no client file is staged.
pub(crate) fn save(
    state: &AppState,
    id: u64,
    index: usize,
    mob: i64,
    edits: &[Edit],
    token: &str,
) -> CommandResult<Saved> {
    save_of(state, (id, index), format!("monster {mob}"), token, |s| {
        let found = found(s, mob)?;
        planned(&found, edits, &Target::of(s.engine, s.engine, &s.schema))
    })
}

/// Saves a change to `what`, as [`save`]: `planned` reads the rows again and makes the statements.
pub(super) fn save_of(
    state: &AppState,
    (id, index): (u64, usize),
    what: String,
    token: &str,
    planned: impl FnOnce(&mut Session) -> CommandResult<Planned>,
) -> CommandResult<Saved> {
    let _one = one_save()?;
    let work = super::setup::work_of(state, id)?;
    let (connection, session) = super::opened(state, id, index)?;
    let mut s = lock(&session);
    if !s.writing() {
        return Err(CommandError::new("read_only", super::READ_ONLY));
    }
    let planned = planned(&mut s)?;
    if token != token_of(0, &planned) {
        return Err(refuse(format!(
            "The database's {what} changed since this save was shown: look at it again. Nothing was sent"
        )));
    }
    let place = Place {
        state,
        work,
        connection,
        table: what,
        keeper: "the editor",
    };
    let kept = transact(&place, s, &planned, None::<fn() -> String>)?;
    Ok(Saved {
        rows: planned.writes.len(),
        script: kept.script,
        script_problem: kept.problem,
        undo: kept.undo,
        staged: false,
    })
}
