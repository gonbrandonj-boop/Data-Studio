//! The other side of a monsterEx.SData: the client's monster table, or the old server's database, read only.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Deserialize;
use studio_formats::sdata::envelope;
use studio_formats::sdata::monster::MonsterFile;
use studio_formats::sdata::monster_ex::{self as ex, CLIENT, COLUMNS, MonsterExFile, PLACES};

use super::{MONSTERS, from_1, refuse, unmatched};
use crate::commands::tables::with_doc;
use crate::error::CommandResult;
use crate::legacy::db::{self, browse};
use crate::state::AppState;

/// What the open monsterEx.SData is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum With {
    /// The client's monster table, open as `table_id`.
    Table { table_id: u64 },
    /// Connection `index` of the open client `client_id`.
    Database { client_id: u64, index: usize },
}

/// A monster of the other side.
pub(super) struct Monster {
    pub name: Option<String>,
    /// Its row in the other table.
    pub row: usize,
    /// Its values by this table's column; `None`: NULL.
    pub values: HashMap<String, Option<i64>>,
}

pub(super) struct Other {
    pub label: String,
    /// The old server's database, not the client's list.
    pub database: bool,
    pub monsters: BTreeMap<u32, Monster>,
    /// This table's columns the other side has, and their names there.
    pub columns: Vec<(String, String)>,
    pub problems: Vec<String>,
}

pub(super) fn other(state: &AppState, with: With, here: &MonsterExFile) -> CommandResult<Other> {
    match with {
        With::Table { table_id } => client(state, table_id, here),
        With::Database { client_id, index } => {
            let (connection, session) = db::opened(state, client_id, index)?;
            database(&mut db::lock(&session), &connection.database)
        }
    }
}

/// The bytes the open table `id` was read from, as its save would start from them.
pub(super) fn bytes_of(state: &AppState, id: u64) -> CommandResult<Vec<u8>> {
    let (bytes, archive, entry) = with_doc(state, id, |doc| {
        let bytes = match (doc.session.base(), &doc.file) {
            (Some(base), _) => Some(base.file.to_vec()),
            (None, Some(file)) => Some(file.data.opened.to_vec()),
            (None, None) => None,
        };
        Ok((bytes, doc.archive_id, doc.entry))
    })?;
    match bytes {
        Some(bytes) => Ok(bytes),
        None => crate::legacy::route::bytes_now(state, archive, entry),
    }
}

/// Whether the client's monster table `id` is in a form with a colour: Episode 8's.
pub(super) fn coloured(state: &AppState, id: u64) -> CommandResult<bool> {
    let bytes = bytes_of(state, id)?;
    let old = envelope::open(&bytes).and_then(|b| MonsterFile::parse(&b));
    // Episode 8's other form (DBMonsterData.SData) is no such file.
    Ok(old.map_or(true, |f| !f.colours.is_empty()))
}

/// The client's monster table `id`, by the numbers its game gives them.
fn client(state: &AppState, id: u64, here: &MonsterExFile) -> CommandResult<Other> {
    let (label, rows) = with_doc(state, id, |doc| {
        if doc.session.doc.schema_id != MONSTERS {
            return Err(refuse("That table is not a client's monster list"));
        }
        Ok((doc.title.clone(), ex::client_rows(&doc.session.doc)?))
    })?;
    let known: Vec<_> = here.monsters.iter().map(|m| m.known()).collect();
    let first = ex::first_number(&known, &rows).ok_or_else(|| unmatched(&label))?;
    let mut problems = Vec::new();
    if first == 1 {
        problems.push(from_1(&label));
    }
    let colour = here.colours.is_some() && coloured(state, id)?;
    let columns = std::iter::once(CLIENT[0])
        .chain(ex::client_columns().filter(|(ours, _)| colour || !ours.starts_with("color")))
        .map(|(ours, theirs)| (ours.to_owned(), theirs.to_owned()))
        .collect();
    let monsters = (rows.into_iter().enumerate())
        .map(|(row, m)| {
            let values = (ex::client_columns().zip(m.values))
                .map(|((ours, _), v)| (ours.to_owned(), Some(v)))
                .collect();
            let monster = Monster {
                name: Some(m.name),
                row,
                values,
            };
            ((row + first) as u32, monster)
        })
        .collect();
    Ok(Other {
        label,
        database: false,
        monsters,
        columns,
        problems,
    })
}

/// `text` as a number; `None` for NULL.
fn number(text: Option<&str>, what: impl Fn() -> String) -> CommandResult<Option<i64>> {
    let Some(text) = text.map(str::trim) else {
        return Ok(None);
    };
    (text.parse().map(Some))
        .map_err(|_| refuse(format!("{}: {text} is not a whole number", what())))
}

fn at(row: &[Option<String>], place: usize) -> Option<&str> {
    row.get(place).and_then(Option::as_deref)
}

fn id_of(text: Option<&str>, table: &str) -> CommandResult<u32> {
    let id = number(text, || format!("{table}, MobID"))?;
    (id.and_then(|id| u32::try_from(id).ok()))
        .ok_or_else(|| refuse(format!("{table} has a row without a monster's number")))
}

fn place(of: &[browse::DbColumn], table: &str, name: &str) -> CommandResult<usize> {
    (of.iter().position(|c| c.name.eq_ignore_ascii_case(name)))
        .ok_or_else(|| refuse(format!("{table} has no column {name}")))
}

/// `Mobs` and `MobItems` of the database: read, never written.
pub(super) fn database(session: &mut db::Session, label: &str) -> CommandResult<Other> {
    let mobs = browse::table_of(session, "Mobs")?;
    let has = browse::columns(session, &mobs)?;
    let id_at = place(&has, &mobs, "MobID")?;
    let name_at = place(&has, &mobs, "MobName").ok();
    let mut out = Other {
        label: label.to_owned(),
        database: true,
        monsters: BTreeMap::new(),
        columns: Vec::new(),
        problems: Vec::new(),
    };
    (out.columns).extend(name_at.map(|at| ("mobname".to_owned(), has[at].name.clone())));
    let (mut found, mut lacks) = (Vec::new(), Vec::new());
    for (column, ..) in COLUMNS {
        match place(&has, &mobs, column) {
            Ok(at) => {
                found.push((column, at));
                (out.columns).push((column.to_owned(), has[at].name.clone()));
            }
            Err(_) => lacks.push(column),
        }
    }
    if !lacks.is_empty() {
        (out.problems).push(format!("{mobs} has no column {}", lacks.join(", ")));
    }
    for (row, held) in (browse::rows(session, &mobs, &has)?.iter()).enumerate() {
        let id = id_of(at(held, id_at), &mobs)?;
        // A place without a row is empty.
        let mut values: HashMap<String, Option<i64>> = (1..=PLACES)
            .flat_map(|p| {
                [
                    (format!("grade{p}"), Some(0)),
                    (format!("rate{p}"), Some(0)),
                ]
            })
            .collect();
        for &(column, i) in &found {
            let value = number(at(held, i), || format!("{mobs}, monster {id}, {column}"))?;
            values.insert(column.to_owned(), value);
        }
        let monster = Monster {
            name: name_at.map(|i| at(held, i).unwrap_or_default().trim_end().to_owned()),
            row,
            values,
        };
        if out.monsters.insert(id, monster).is_some() {
            return Err(refuse(format!(
                "{mobs} has monster {id} in two rows: which one counts is not known"
            )));
        }
    }
    drops(session, &mut out)?;
    Ok(out)
}

/// The drop places of `MobItems` into the monsters of `out`.
fn drops(session: &mut db::Session, out: &mut Other) -> CommandResult<()> {
    let table = browse::table_of(session, "MobItems")?;
    let has = browse::columns(session, &table)?;
    let (mob, order) = (
        place(&has, &table, "MobID")?,
        place(&has, &table, "ItemOrder")?,
    );
    let (grade, rate) = (
        place(&has, &table, "Grade")?,
        place(&has, &table, "DropRate")?,
    );
    for p in 1..=PLACES {
        for (ours, theirs) in [("grade", grade), ("rate", rate)] {
            let theirs = format!("{} {p}", has[theirs].name);
            out.columns.push((format!("{ours}{p}"), theirs));
        }
    }
    let (mut nobodys, mut outside, mut seen) = (0, 0, HashSet::new());
    for row in browse::rows(session, &table, &has)? {
        let id = id_of(at(&row, mob), &table)?;
        let what = || format!("{table}, monster {id}");
        let Some(monster) = out.monsters.get_mut(&id) else {
            nobodys += 1;
            continue;
        };
        let p = number(at(&row, order), what)?.unwrap_or_default();
        if !(1..=PLACES as i64).contains(&p) {
            outside += 1;
            continue;
        }
        if !seen.insert((id, p)) {
            return Err(refuse(format!(
                "{table} has place {p} of monster {id} in two rows: which one counts is not known"
            )));
        }
        let held = number(at(&row, grade), what)?;
        monster.values.insert(format!("grade{p}"), held);
        let held = number(at(&row, rate), what)?;
        monster.values.insert(format!("rate{p}"), held);
    }
    if nobodys > 0 {
        (out.problems).push(format!(
            "Rows of {table} of no monster in Mobs, left out: {nobodys}"
        ));
    }
    if outside > 0 {
        (out.problems).push(format!(
            "Rows of {table} of another place than 1 to {PLACES}, left out: {outside}"
        ));
    }
    Ok(())
}
