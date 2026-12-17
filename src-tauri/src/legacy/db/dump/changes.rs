//! What makes one database's rows another's: the rows of two sides beside each other by a key, and the statements that
//! change, add and remove only those that differ ([`super::apply`]). A table neither side can tell the rows of apart by is
//! emptied and filled again. A table or column only one side has is named, never made or dropped.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::super::Session;
use super::catalog::{Side, Table};
use super::known_key;
use super::moment::cut;
use super::order::in_order;
use super::read::{self, Row};
use super::value::compared;
use super::write::{Notes, coarse};
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// A row both sides have with other values: as it is there, as it is to be, and the columns that differ.
pub(super) struct Changed {
    pub old: Row,
    pub new: Row,
    pub columns: Vec<usize>,
}

/// The difference of one table: every row in the order of the columns of `table`, the one the changes are for.
pub(super) struct Difference {
    pub table: Table,
    /// The columns that find a row; none when the table is emptied and filled again.
    pub key: Vec<usize>,
    /// The columns both sides have and a statement may write.
    pub shared: Vec<usize>,
    pub removed: Vec<Row>,
    /// In the order they can be made in: one that frees a value another takes comes first.
    pub changed: Vec<Changed>,
    pub added: Vec<Row>,
}

impl Difference {
    pub(super) fn whole(&self) -> bool {
        self.key.is_empty()
    }

    /// Whether the rows added bring the number the database would give them: only where it is what finds a row.
    pub(super) fn numbered(&self, column: usize) -> bool {
        self.whole() || self.key.contains(&column)
    }

    pub(super) fn rows(&self) -> u64 {
        (self.removed.len() + self.changed.len() + self.added.len()) as u64
    }
}

/// How many rows of a table differ, as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Count {
    pub table: String,
    pub changed: u64,
    pub added: u64,
    pub removed: u64,
    /// The table is emptied and filled again.
    pub whole: bool,
}

impl Count {
    pub(super) fn of(difference: &Difference) -> Self {
        Self {
            table: difference.table.name.clone(),
            changed: difference.changed.len() as u64,
            added: difference.added.len() as u64,
            removed: difference.removed.len() as u64,
            whole: difference.whole(),
        }
    }
}

/// What to call the two sides in words.
pub(super) struct Called<'a> {
    pub now: &'a str,
    pub there: &'a str,
}

/// The tables of `now` that differ from `there`, by its names and types. `other`: the session `there` is read from;
/// `None`: the same as `now`'s. shortcut: the rows of one table of both sides are in memory at once; sort both by the
/// key and walk them together if a table ever outgrows that.
pub(super) fn find(
    session: &mut Session,
    now: &Side,
    mut other: Option<&mut Session>,
    there: &Side,
    called: &Called<'_>,
    notes: &mut Notes,
) -> CommandResult<Vec<Difference>> {
    let mut out = Vec::new();
    let mut met = HashSet::new();
    let engine = other.as_deref().map_or(session.engine, |o| o.engine);
    for table in &now.tables {
        let Some(at) = same_name(&there.tables, &table.name, |t| &t.name) else {
            notes.add(format!(
                "The table {} is only in {}: it is not made",
                table.name, called.now
            ));
            continue;
        };
        if !met.insert(at) {
            return Err(CommandError::new(
                "invalid_input",
                format!(
                    "{} has two tables whose names differ in letter case only ({}), {} one: they cannot be compared",
                    called.now, table.name, called.there
                ),
            ));
        }
        let target = &there.tables[at];
        let rows = read::all(session, table)?;
        let held = match other.as_deref_mut() {
            Some(other) => read::all(other, target)?,
            None => read::all(session, target)?,
        };
        out.extend(of_table(
            table,
            rows,
            (target, engine),
            held,
            called,
            notes,
        )?);
    }
    for (at, table) in there.tables.iter().enumerate() {
        if !met.contains(&at) {
            notes.add(format!(
                "The table {} is only in {}: it stays as it is",
                table.name, called.there
            ));
        }
    }
    Ok(out)
}

/// Where the one of `all` named `name` is: the same letters first, then in any letter case when only one is.
fn same_name<T>(all: &[T], name: &str, of: impl Fn(&T) -> &str) -> Option<usize> {
    let exact = all.iter().position(|t| of(t) == name);
    exact.or_else(|| {
        let lower = name.to_lowercase();
        let mut like = (all.iter().enumerate()).filter(|(_, t)| of(t).to_lowercase() == lower);
        let (at, _) = like.next()?;
        like.next().is_none().then_some(at)
    })
}

fn of_table(
    table: &Table,
    rows: Vec<Row>,
    (target, engine): (&Table, Engine),
    held: Vec<Row>,
    called: &Called<'_>,
    notes: &mut Notes,
) -> CommandResult<Option<Difference>> {
    // Where each column of the target is in the rows of `table`.
    let from: Vec<Option<usize>> = (target.columns.iter())
        .map(|c| same_name(&table.columns, &c.name, |c| &c.name))
        .collect();
    let alone = |name: &str, side: &str, what: &str| {
        format!(
            "The column {name} of {} is only in {side}: {what}",
            target.name
        )
    };
    for (at, column) in table.columns.iter().enumerate() {
        if !from.contains(&Some(at)) {
            notes.add(alone(&column.name, called.now, "it is not made"));
        }
    }
    let mut kept = Vec::new();
    for (column, _) in target
        .columns
        .iter()
        .zip(&from)
        .filter(|(_, f)| f.is_none())
    {
        let what = "it stays as it is, and a new row gets its default there";
        notes.add(alone(&column.name, called.there, what));
        if column.identity.is_none() {
            kept.push(column.name.as_str());
        }
    }
    let rows: Vec<Row> = (rows.into_iter())
        .map(|mut row| {
            (from.iter())
                .map(|at| at.and_then(|at| row.get_mut(at).and_then(Option::take)))
                .collect()
        })
        .collect();
    let shared: Vec<usize> = (0..from.len())
        .filter(|&c| from[c].is_some() && !target.columns[c].computed)
        .collect();
    // A file holds whatever digits of a second it was given, so there every one counts.
    let mut like = target.clone();
    for column in like.columns.iter_mut().filter(|_| engine == Engine::Sqlite) {
        column.kind = column.kind.exact();
    }
    let found = (keys(table, target, &shared).into_iter()).find_map(|key| {
        let now = by_key(&like, &key, &rows)?;
        let there = by_key(&like, &key, &held)?;
        Some((key, now, there))
    });
    let Some((key, now, there)) = found else {
        return Ok(whole((target, &like), shared, rows, held, &kept, notes));
    };
    // A number the database gives is its own: another number there is no change.
    let compare: Vec<usize> = (shared.iter().copied())
        .filter(|c| target.columns[*c].identity.is_none() && !key.contains(c))
        .collect();
    let mut changed = Vec::new();
    let mut added = Vec::new();
    for (row, name) in rows.iter().zip(names(&like, &key, &rows)) {
        let Some(&at) = there.get(&name) else {
            added.push(row.clone());
            continue;
        };
        let columns: Vec<usize> = (compare.iter().copied())
            .filter(|&c| value(&like, c, row) != value(&like, c, &held[at]))
            .collect();
        for &c in compare.iter().filter(|c| !columns.contains(c)) {
            let column = &target.columns[c];
            if (row[c].as_ref()).is_some_and(|text| cut(column.kind, engine, text)) {
                notes.add(coarse(target, column));
            }
        }
        if !columns.is_empty() {
            changed.push(Changed {
                old: held[at].clone(),
                new: row.clone(),
                columns,
            });
        }
    }
    let removed: Vec<Row> = (held.iter().zip(names(&like, &key, &held)))
        .filter(|(_, name)| !now.contains_key(name))
        .map(|(row, _)| row.clone())
        .collect();
    let changed = in_order(&like, &key, changed, &removed, &held)?;
    let difference = Difference {
        table: target.clone(),
        key,
        shared,
        removed,
        changed,
        added,
    };
    Ok((difference.rows() > 0).then_some(difference))
}

/// The table emptied and filled again, when its rows are not the same ones. Not where that would lose a column only it
/// has.
fn whole(
    (target, like): (&Table, &Table),
    shared: Vec<usize>,
    rows: Vec<Row>,
    held: Vec<Row>,
    kept: &[&str],
    notes: &mut Notes,
) -> Option<Difference> {
    let sorted = |rows: &[Row]| {
        let mut all: Vec<Vec<Option<String>>> = (rows.iter())
            .map(|r| shared.iter().map(|&c| value(like, c, r)).collect())
            .collect();
        all.sort_unstable();
        all
    };
    if sorted(&rows) == sorted(&held) {
        return None;
    }
    if !kept.is_empty() {
        notes.add(format!(
            "The table {} differs but is left as it is: nothing tells its rows apart, and filling it again would lose {}",
            target.name,
            kept.join(", ")
        ));
        return None;
    }
    notes.add(format!(
        "Nothing tells the rows of {} apart: it is emptied and filled again",
        target.name
    ));
    Some(Difference {
        table: target.clone(),
        key: Vec::new(),
        shared,
        removed: held,
        changed: Vec::new(),
        added: rows,
    })
}

/// The keys the rows of `target` may be found by, the best first: the primary key, the old server's own key, a unique
/// index, and last the number the database gives a row, which is another in every copy.
fn keys(table: &Table, target: &Table, shared: &[usize]) -> Vec<Vec<usize>> {
    let place = |name: &str| {
        let at = same_name(&target.columns, name, |c| &c.name)?;
        shared.contains(&at).then_some(at)
    };
    let numbered = |key: &Vec<usize>| key.iter().any(|&c| target.columns[c].identity.is_some());
    let known: Vec<String> = known_key(&target.name)
        .iter()
        .map(|k| (*k).to_owned())
        .collect();
    let unique = |t: &Table| {
        let unique = t.indexes.iter().filter(|i| i.unique);
        unique.map(|i| i.columns.clone()).collect::<Vec<_>>()
    };
    let mut all = vec![target.key.clone(), table.key.clone(), known];
    all.extend(unique(target));
    all.extend(unique(table));
    let mut out: Vec<Vec<usize>> = (all.iter())
        .filter(|names| !names.is_empty())
        .filter_map(|names| names.iter().map(|n| place(n)).collect())
        .collect();
    out.retain(|key| !numbered(key));
    let number = (shared.iter()).find(|&&c| target.columns[c].identity.is_some());
    out.extend(number.map(|&c| vec![c]));
    out
}

/// The value of column `c` of `row` as it is compared.
pub(super) fn value(table: &Table, c: usize, row: &Row) -> Option<String> {
    row[c]
        .as_ref()
        .map(|text| compared(table.columns[c].kind, text))
}

type Name = Vec<Option<String>>;

fn names<'a>(
    table: &'a Table,
    key: &'a [usize],
    rows: &'a [Row],
) -> impl Iterator<Item = Name> + 'a {
    rows.iter()
        .map(|row| key.iter().map(|&c| value(table, c, row)).collect())
}

/// Where each key is in `rows`; `None` when two rows share one or a part of one is NULL.
fn by_key(table: &Table, key: &[usize], rows: &[Row]) -> Option<HashMap<Name, usize>> {
    let mut out = HashMap::with_capacity(rows.len());
    for (at, name) in names(table, key, rows).enumerate() {
        if name.iter().any(Option::is_none) || out.insert(name, at).is_some() {
            return None;
        }
    }
    Some(out)
}
