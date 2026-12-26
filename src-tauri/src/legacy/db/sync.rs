//! Pairs: an old client's items, monsters, skills and item mall beside
//! their tables in the old server's database (`Items`, `Mobs`, `Skills`, `ProductList`). Which database column each
//! client value is comes from the studio's own pairing of the same tables ([`studio_formats::server_link`]), whose server
//! columns are the old server's, named alike in any letter case; a column the database lacks is not compared.
//!
//! "Use this value" brings the database's values into the client's table as ordinary edits, one Undo step, and saves
//! nothing. A save goes the other way: its plan shows every statement first, nothing sent ([`plan`]); the save itself
//! is [`super::save`]. A row the database lacks is added only when a review asks for it ([`super::rows`]); none is ever
//! removed.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};

use serde::{Deserialize, Serialize};
use studio_formats::server_link::{Difference, Link as Paired, Rows, What, Written, compare};
use studio_formats::server_tables::{ITEMS, PRODUCTS, SKILLS};
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Session as Table, Step};

use super::browse::{self, DbColumn};
use super::rows::{Addable, More};
use super::script::{self, Statement, Target, text_of, text_param};
use super::{Session, Value, lock};
use crate::commands::tables::{TableState, state_of, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::legacy::monster_ex::{from_1, unmatched};
use crate::legacy::setup::Engine;
use crate::state::AppState;

/// Differences sent to the window; the totals count all.
const SHOWN: usize = 3000;
/// The rows only one side has, named.
const NAMED: usize = 20;
pub(super) fn refuse(words: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", words)
}

/// A client table's table in the database: the pairing, the table and its columns as the catalog spells them, and
/// the columns that find a row.
pub(super) struct Pair {
    pub(super) paired: Paired,
    pub(super) table: String,
    pub(super) columns: Vec<DbColumn>,
    keys: Vec<usize>,
}

impl Pair {
    /// `whole`: the columns the open list holds whole ([`Paired::whole`]).
    pub(super) fn of(
        session: &mut Session,
        schema_id: &[u8; 4],
        whole: Vec<String>,
    ) -> CommandResult<Self> {
        let mut paired = Paired::of_old_client(schema_id).ok_or_else(|| {
            refuse(
                "This table has no table in the old server's database: items, monsters, skills and the item mall do",
            )
        })?;
        paired.whole = whole;
        let table = browse::table_of(session, paired.table.table)?;
        let columns = browse::columns(session, &table)?;
        let keys = (paired.table.keys.iter())
            .map(|k| {
                (columns.iter().position(|c| c.name.eq_ignore_ascii_case(k))).ok_or_else(|| {
                    refuse(format!("{table} has no column {k}, which finds its rows"))
                })
            })
            .collect::<CommandResult<Vec<_>>>()?;
        Ok(Self {
            paired,
            table,
            columns,
            keys,
        })
    }

    /// The database's column of the client value `server` (the pairing's name of it).
    pub(super) fn column(&self, server: &str) -> Option<&DbColumn> {
        browse::column(&self.columns, server)
    }

    /// The database's rows as the CSV the pairing reads ([`Paired::server`]): every column of the table, then each
    /// paired column it lacks, empty (those are not compared).
    pub(super) fn csv(&self, rows: &[Vec<Option<String>>]) -> String {
        let quoted = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        let missing: Vec<&str> = (self.paired.columns.iter())
            .map(|c| c.server.as_str())
            .filter(|s| self.column(s).is_none())
            .collect();
        let header = (self.columns.iter().map(|c| c.name.as_str()))
            .chain(missing.iter().copied())
            .map(quoted)
            .collect::<Vec<_>>()
            .join(",");
        let mut out = header;
        for row in rows {
            let values = (row.iter().map(|v| quoted(v.as_deref().unwrap_or_default())))
                .chain(missing.iter().map(|_| quoted("")));
            out.push('\n');
            out.push_str(&values.collect::<Vec<_>>().join(","));
        }
        out
    }

    /// A row's key as the pairing writes it: its key columns' values joined by `/`.
    fn key(&self, row: &[Option<String>]) -> String {
        (self.keys.iter())
            .map(|&k| row.get(k).cloned().flatten().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("/")
    }
}

/// Both sides of a pair as they are now, and their differences in the columns the database has.
pub(super) struct Sides {
    pub(super) pair: Pair,
    pub(super) client: Rows,
    /// The client table's revision `client` was read at.
    revision: u64,
    /// Rows of the database by key; more than one: no row is written by that key.
    pub(super) counts: HashMap<String, usize>,
    /// The database's row of each key, as read: the values a save replaces are matched against them.
    pub(super) rows: HashMap<String, Vec<Option<String>>>,
    database_rows: usize,
    pub(super) differences: Vec<Difference>,
    problems: Vec<String>,
}

/// The client table `table_id`'s client and its schema id; refused for a table that is not an old client's own.
pub(super) fn client_of(state: &AppState, table_id: u64) -> CommandResult<(u64, [u8; 4])> {
    with_doc(state, table_id, |doc| {
        let (id, _) = crate::legacy::changes_table::client_table(state, doc).ok_or_else(|| {
            refuse("Only an old client's own tables pair with the databases beside it")
        })?;
        Ok((id, doc.session.doc.schema_id))
    })
}

/// The columns of the open table that are a file's own ([`studio_formats::fb::Schema::columns`]).
pub(super) fn whole_in(state: &AppState, table_id: u64) -> CommandResult<Vec<String>> {
    with_doc(state, table_id, |doc| {
        Ok(doc.session.doc.schema.columns.clone())
    })
}

pub(super) fn sides(
    state: &AppState,
    table_id: u64,
    session: &mut Session,
) -> CommandResult<Sides> {
    let (_, schema_id) = client_of(state, table_id)?;
    let pair = Pair::of(session, &schema_id, whole_in(state, table_id)?)?;
    let rows = browse::rows(session, &pair.table, &pair.columns)?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    for row in &rows {
        *counts.entry(pair.key(row)).or_default() += 1;
    }
    let database = (pair.paired.server(&pair.csv(&rows)))
        .map_err(|e| refuse(format!("{}: {e}", pair.table)))?;
    let database_rows = rows.len();
    let rows: HashMap<String, Vec<Option<String>>> =
        rows.into_iter().map(|r| (pair.key(&r), r)).collect();
    let (client, first, revision) = with_doc(state, table_id, |doc| {
        let s = &doc.session;
        let first =
            (pair.paired.first_row(&s.doc, &database)?).ok_or_else(|| unmatched("the database"))?;
        let client = (pair.paired).client_from(&s.doc, s.code_page, first)?;
        Ok((client, first, s.revision()))
    })?;
    let comparison = compare(
        &pair.paired,
        &client,
        &client,
        &client,
        &database,
        &Written::default(),
    );
    let differences: Vec<Difference> = (comparison.write.into_iter())
        .chain(comparison.differ)
        .filter(|d| match &d.what {
            What::Value {
                column,
                client,
                server,
                ..
            } => {
                let own = pair.paired.columns.iter().find(|c| &c.server == column);
                pair.column(column).is_some()
                    && own.is_none_or(|c| !pair.paired.agrees(c, client, server))
            }
            What::Add => true,
            What::Remove => false,
        })
        .collect();
    let matched = (first == 1).then(|| from_1("The client's list"));
    Ok(Sides {
        pair,
        client,
        revision,
        counts,
        rows,
        database_rows,
        differences,
        problems: matched.into_iter().chain(comparison.problems).collect(),
    })
}

impl Sides {
    /// The database's value of `column` in the row `key`, as read; `None`: a NULL.
    fn was(&self, key: &str, column: &DbColumn) -> Option<&str> {
        let at = (self.pair.columns.iter()).position(|c| c.name == column.name)?;
        self.rows.get(key)?.get(at)?.as_deref()
    }

    /// [`edits_of`] the difference `d`; refused where the database has a NULL.
    fn edits(&self, table: &Table, d: &Difference) -> Result<Vec<FieldEdit>, String> {
        let column = self.pair.column(name_of(d));
        if column.is_some_and(|c| self.was(&d.key, c).is_none()) {
            return Err("the database has no value there".to_owned());
        }
        edits_of(table, &self.pair.paired, d)
    }

    /// The value `d` as the window shows it; `None` for a row only one side has.
    fn shown(&self, table: &Table, d: &Difference) -> Option<Shown> {
        let What::Value {
            column,
            grid,
            client,
            server,
        } = &d.what
        else {
            return None;
        };
        Some(Shown {
            key: d.key.clone(),
            name: d.name.clone(),
            row: d.row,
            column: (self.pair.column(column)).map_or(column.clone(), |c| c.name.clone()),
            grid,
            client: client.clone(),
            database: server.clone(),
            database_null: (self.pair.column(name_of(d)))
                .is_some_and(|c| self.was(&d.key, c).is_none()),
            no_import: self.edits(table, d).err(),
            no_write: no_write(self, d),
        })
    }
}

impl Sides {
    /// Whether the database holds, in the one row of `key`, the value `value` in `column`: by the comparison's own
    /// rule ([`studio_formats::server_link::old::Link::agrees`]). Else why not, in words.
    fn holds(&self, key: &str, column: &str, value: &str) -> Result<(), String> {
        let table = &self.pair.table;
        let Some(found) = self.pair.column(column) else {
            return Err(format!("{table} has no column {column}"));
        };
        match self.counts.get(key).copied().unwrap_or(0) {
            1 => {}
            0 => return Err(format!("{table} has no row {key}")),
            n => return Err(format!("{table} has {n} rows {key}")),
        }
        let Some(held) = self.was(key, found) else {
            return Err(format!("{} of {key} holds NULL, not {value}", found.name));
        };
        let mut paired = self.pair.paired.columns.iter();
        let own = paired.find(|c| c.server.eq_ignore_ascii_case(&found.name));
        // What was sent is what must be held: two whole numbers are the same number, never the same low byte only (the
        // comparison's rule for a one-byte column takes 261 for 5).
        let number = |t: &str| t.trim().parse::<i64>().ok();
        let same = match (number(value), number(held)) {
            (Some(sent), Some(there)) => sent == there,
            _ => own.map_or(held == value, |c| self.pair.paired.agrees(c, value, held)),
        };
        match same {
            true => Ok(()),
            false => Err(format!("{} of {key} holds {held}, not {value}", found.name)),
        }
    }
}

/// The database read now, against what a save wrote: for each of `picks`, whether its row holds the value the client
/// had ([`Pick::client`]) in its column; for each key of `added`, whether the table has its one row. `None`: it does;
/// else why not. One reading of the whole table, on the open connection.
pub(crate) fn held(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    added: &[&str],
) -> CommandResult<Vec<Option<String>>> {
    let (id, _) = client_of(state, table_id)?;
    let (_, session) = super::opened(state, id, index)?;
    let sides = sides(state, table_id, &mut lock(&session))?;
    let table = &sides.pair.table;
    let of_pick = |p: &Pick| sides.holds(&p.key, &p.column, &p.client).err();
    let of_row = |key: &&str| match sides.counts.get(*key).copied().unwrap_or(0) {
        1 => None,
        0 => Some(format!("{table} has no row {key}")),
        n => Some(format!("{table} has {n} rows {key}")),
    };
    Ok(picks
        .iter()
        .map(of_pick)
        .chain(added.iter().map(of_row))
        .collect())
}

/// Some rows of a client table beside the database's: what a review of their changes says of it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Beside {
    pub table: String,
    /// Every value of those rows that differs from the database.
    pub differences: Vec<Shown>,
    /// The client table's columns the database has one for.
    pub paired: Vec<&'static str>,
    /// The database's columns the client's table has a column for: a value of theirs is changed in the client's table.
    pub columns: Vec<String>,
    /// Those of the rows the database lacks: a save adds one only when asked to ([`super::rows`]).
    pub missing: Vec<usize>,
    /// Each of them as a review offers to add it.
    pub adds: Vec<Addable>,
    /// The database's columns the client's file has no value for: what a new row takes from its model.
    pub unpaired: Vec<String>,
}

/// A value that differs, as the window shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shown {
    pub key: String,
    pub name: String,
    /// The client table's row.
    pub row: Option<usize>,
    /// The database's column.
    pub column: String,
    /// The client table's column.
    pub grid: &'static str,
    pub client: String,
    pub database: String,
    /// The database holds no value there at all (a NULL), which `database` shows as an empty text.
    pub database_null: bool,
    /// Why "Use this value" does not take it, when it does not.
    pub no_import: Option<String>,
    /// Why a save does not write it, when it does not.
    pub no_write: Option<String>,
}

/// A client table beside its table in the database.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Compared {
    pub table: String,
    pub client_rows: usize,
    pub database_rows: usize,
    /// The first [`SHOWN`] values that differ, in the client's order, and those of the rows asked for past them.
    pub differences: Vec<Shown>,
    pub total: usize,
    /// Rows only the client has, by key (the first [`NAMED`]), and how many: never added to the database.
    pub only_client: Vec<String>,
    pub only_client_count: usize,
    /// The client's values the database has no column for.
    pub not_compared: Vec<String>,
    pub problems: Vec<String>,
}

/// A value picked in the window: its row's key, the database's column, and the two values shown, which must still be so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pick {
    pub key: String,
    pub column: String,
    pub client: String,
    pub database: String,
}

/// The words for a number of the database the client's file keeps one byte of, when it needs more.
fn too_long(paired: &Paired, d: &Difference) -> Option<String> {
    let What::Value { column, server, .. } = &d.what else {
        return None;
    };
    let own = paired.columns.iter().find(|c| &c.server == column)?;
    let long = paired.low(own) && server.parse::<u32>().is_ok_and(|n| n > 0xFF);
    long.then(|| "the client's file keeps only the low byte of this number".to_owned())
}

/// Why the value `d` cannot be written: its key finds no single row, or the file does not hold all of it.
fn no_write(sides: &Sides, d: &Difference) -> Option<String> {
    if let Some(why) = too_long(&sides.pair.paired, d) {
        return Some(why);
    }
    match sides.counts.get(&d.key).copied().unwrap_or_default() {
        1 => None,
        0 => Some("the database has no row with this key".to_owned()),
        n => Some(format!(
            "{n} rows of the database have this key: none is written"
        )),
    }
}

/// The client column holding `column` (the pairing's name) and its place among the columns of a list column (jobs, an item
/// of the mall's product): the pairing lists a list's values in its order (`server_link.rs` `holds`).
fn place_in(paired: &Paired, grid: &str, column: &str) -> (usize, usize) {
    let same: Vec<&str> = (paired.columns.iter())
        .filter(|c| c.grid == grid)
        .map(|c| c.server.as_str())
        .collect();
    let at = same.iter().position(|s| s.eq_ignore_ascii_case(column));
    (same.len(), at.unwrap_or_default())
}

/// The edits of the client's table that "Use this value" makes of `d`: its database value in the client's column,
/// and in the column that says the same (an item's two names; its name colour, `stroke`, the low byte of `record18`, as
/// `Session::edit_alone` keeps them).
pub(super) fn edits_of(
    table: &Table,
    paired: &Paired,
    d: &Difference,
) -> Result<Vec<FieldEdit>, String> {
    let What::Value {
        column,
        grid,
        server,
        ..
    } = &d.what
    else {
        return Err("the database has no such row".to_owned());
    };
    if let Some(why) = too_long(paired, d) {
        return Err(why);
    }
    let place = d
        .row
        .ok_or("an NPC skill's level is read from its own list: it is not imported")?;
    let field = |name: &str| Step::Field(name.to_owned());
    let mut row = vec![field(paired.list), Step::Index(place)];
    if paired.table == &SKILLS {
        let level = d.key.split('/').nth(1).unwrap_or_default();
        let levels = [row.clone(), vec![field("levels")]].concat();
        let view = (table.view_sorted(&levels, 0, usize::MAX, "", &[], None))
            .map_err(|e| e.to_string())?;
        let at = view.columns.iter().position(|c| c.key == "level");
        let found = at.and_then(|at| view.rows.iter().find(|r| r.cells[at].text == level));
        let found = found.ok_or_else(|| format!("the skill has no level {level}"))?;
        row = [levels, vec![found.step.clone()]].concat();
    }
    let (count, k) = place_in(paired, grid, column);
    let mut path = row.clone();
    match *grid {
        "fixed_record" => return Err("kept in the item's record only: not imported".to_owned()),
        "items" if paired.table == &PRODUCTS => {
            let part = if k % 2 == 0 { "item_id" } else { "count" };
            path.extend([field("items"), Step::Index(k / 2), field(part)]);
        }
        g if count > 1 => path.extend([field(g), Step::Index(k)]),
        g => path.push(field(g)),
    }
    let mut out = vec![FieldEdit {
        path,
        text: server.clone(),
    }];
    let twin = |name: &str, text: String| FieldEdit {
        path: [row.clone(), vec![field(name)]].concat(),
        text,
    };
    if paired.table == &ITEMS {
        match *grid {
            "name" => out.push(twin("name_text", server.clone())),
            "record18" => {
                let low = server.trim().parse::<u64>().map_err(|e| e.to_string())? & 0xFF;
                out.push(twin("stroke", low.to_string()));
            }
            _ => {}
        }
    }
    Ok(out)
}

/// [`compared_keeping`] with no rows kept.
#[cfg(test)]
pub(crate) fn compared(state: &AppState, table_id: u64, index: usize) -> CommandResult<Compared> {
    compared_keeping(state, table_id, index, &[])
}

/// The pair of the client table `table_id` with connection `index` of its client, compared now. Every difference of
/// the rows `keep` (the items a Set Grade just changed) is shown too, past the first [`SHOWN`].
pub(crate) fn compared_keeping(
    state: &AppState,
    table_id: u64,
    index: usize,
    keep: &[String],
) -> CommandResult<Compared> {
    let (id, _) = client_of(state, table_id)?;
    let (_, session) = super::opened(state, id, index)?;
    let sides = sides(state, table_id, &mut lock(&session))?;
    let only: Vec<String> = (sides.differences.iter())
        .filter(|d| matches!(d.what, What::Add))
        .map(|d| d.key.clone())
        .collect();
    let values: Vec<&Difference> = (sides.differences.iter())
        .filter(|d| matches!(d.what, What::Value { .. }))
        .collect();
    let shown = with_doc(state, table_id, |doc| {
        let keep: HashSet<&str> = keep.iter().map(String::as_str).collect();
        Ok((values.iter().enumerate())
            .filter(|(i, d)| *i < SHOWN || keep.contains(d.key.as_str()))
            .filter_map(|(_, d)| sides.shown(&doc.session, d))
            .collect())
    })?;
    let mut not_compared: Vec<String> = (sides.pair.paired.columns.iter())
        .filter(|c| sides.pair.column(&c.server).is_none())
        .map(|c| c.server.clone())
        .collect();
    not_compared.dedup();
    Ok(Compared {
        table: sides.pair.table.clone(),
        client_rows: sides.client.len(),
        database_rows: sides.database_rows,
        differences: shown,
        total: values.len(),
        only_client: only.iter().take(NAMED).cloned().collect(),
        only_client_count: only.len(),
        not_compared,
        problems: sides.problems,
    })
}

/// Rows `rows` of the client table `table_id` beside connection `index`'s database, compared now; nothing is changed.
pub(crate) fn beside(
    state: &AppState,
    table_id: u64,
    index: usize,
    rows: &[usize],
) -> CommandResult<Beside> {
    let (id, _) = client_of(state, table_id)?;
    let (_, session) = super::opened(state, id, index)?;
    let sides = sides(state, table_id, &mut lock(&session))?;
    let rows: HashSet<usize> = rows.iter().copied().collect();
    let here: Vec<&Difference> = (sides.differences.iter())
        .filter(|d| d.row.is_some_and(|r| rows.contains(&r)))
        .collect();
    let differences = with_doc(state, table_id, |doc| {
        Ok((here.iter())
            .filter_map(|d| sides.shown(&doc.session, d))
            .collect())
    })?;
    let mut missing: Vec<usize> = (here.iter())
        .filter(|d| matches!(d.what, What::Add))
        .filter_map(|d| d.row)
        .collect();
    missing.dedup();
    let mut paired: Vec<&'static str> = (sides.pair.paired.columns.iter())
        .filter(|c| sides.pair.column(&c.server).is_some())
        .map(|c| c.grid)
        .collect();
    paired.dedup();
    let columns = (sides.pair.paired.columns.iter())
        .filter(|c| sides.pair.column(&c.server).is_some())
        .map(|c| c.server.to_string())
        .collect();
    Ok(Beside {
        table: sides.pair.table.clone(),
        differences,
        paired,
        columns,
        missing,
        adds: super::rows::addable(&sides, &rows),
        unpaired: super::rows::unpaired(&sides),
    })
}

/// The differences `picks` name, each found again now; refused when one is not a difference any more.
/// Refused when `bag`, a grade the Grades view gave as a new bag, is held by a database item outside it: one the
/// client does not hold at that grade. Read from the rows the plan or the save has just read.
pub(super) fn bag_is_new(sides: &Sides, bag: Option<i64>) -> CommandResult<()> {
    let Some(bag) = bag else { return Ok(()) };
    let pair = &sides.pair;
    let db = (pair.columns.iter()).position(|c| c.name.eq_ignore_ascii_case("Grade"));
    let client = (pair.paired.columns.iter()).position(|c| c.server.eq_ignore_ascii_case("grade"));
    let (Some(db), Some(client)) = (db, client) else {
        return Err(refuse(
            "Only an item table's grades are bags: nothing was sent",
        ));
    };
    let holds = |g: Option<&str>| g.and_then(|g| g.trim().parse::<i64>().ok()) == Some(bag);
    let mut others: Vec<&str> = (sides.rows.iter())
        .filter(|(key, row)| {
            holds(row.get(db).and_then(Option::as_deref))
                && !holds(
                    sides
                        .client
                        .get(key)
                        .and_then(|(_, v)| v.get(client).copied()),
                )
        })
        .map(|(key, _)| key.as_str())
        .collect();
    if others.is_empty() {
        return Ok(());
    }
    others.sort_unstable();
    let n = others.len();
    let more = if n > NAMED { ", …" } else { "" };
    others.truncate(NAMED);
    Err(refuse(format!(
        "Grade {bag} is not a new bag any more: {n} item{} of the database hold{} it ({}{more}). Choose New bag again: \
         nothing was sent",
        if n == 1 { "" } else { "s" },
        if n == 1 { "s" } else { "" },
        others.join(", ")
    )))
}

pub(super) fn picked<'a>(sides: &'a Sides, picks: &[Pick]) -> CommandResult<Vec<&'a Difference>> {
    if picks.is_empty() {
        return Err(refuse("Pick the values first: nothing was changed"));
    }
    picks
        .iter()
        .map(|p| {
            let found = sides.differences.iter().find(|d| {
                d.key == p.key
                    && matches!(&d.what, What::Value { column, .. } if column.eq_ignore_ascii_case(&p.column))
            });
            let why = match found.map(|d| (d, &d.what)) {
                Some((d, What::Value { client, server, .. }))
                    if (client, server) == (&p.client, &p.database) =>
                {
                    return Ok(d);
                }
                Some(_) => "the client or the database changed meanwhile",
                None => "the client and the database no longer differ there, or the row is gone",
            };
            Err(refuse(format!(
                "{} {}: {why}. Compare again. Nothing was sent, nothing was changed",
                p.key, p.column
            )))
        })
        .collect()
}

/// "Use this value": the database's values of `picks` into the client table `table_id`, as one Undo step; checked whole
/// first, so a value the table refuses changes nothing. Nothing is saved.
pub(crate) fn import(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
) -> CommandResult<TableState> {
    let (id, _) = client_of(state, table_id)?;
    let (_, session) = super::opened(state, id, index)?;
    let sides = sides(state, table_id, &mut lock(&session))?;
    let picked = picked(&sides, picks)?;
    with_edit(state, table_id, |doc| {
        if doc.session.revision() != sides.revision {
            let words = "The table changed meanwhile. Compare again: nothing was changed";
            return Err(refuse(words));
        }
        let (mut edits, mut owners) = (Vec::new(), Vec::new());
        for d in &picked {
            let made = sides.edits(&doc.session, d).map_err(|why| {
                refuse(format!(
                    "{} {}: {why}. Nothing was changed",
                    d.key,
                    name_of(d)
                ))
            })?;
            owners.extend(made.iter().map(|_| *d));
            edits.extend(made);
        }
        let ((), problems) = doc.session.with_draft(&[], &edits, |_| ());
        if let Some((at, why)) = problems.first() {
            let at = (owners.get(*at))
                .map_or_else(String::new, |d| format!("{} {}: ", d.key, name_of(d)));
            return Err(refuse(format!("{at}{why}. Nothing was changed")));
        }
        doc.session.set_fields(&[], &edits)?;
        tracing::info!("{} database values used in a client table", picked.len());
        Ok(state_of(&doc.session))
    })
}

fn name_of(d: &Difference) -> &str {
    match &d.what {
        What::Value { column, .. } => column,
        _ => "",
    }
}

/// A save's statements: one `UPDATE` per row (or, for a drop place of 20b, an `INSERT`), and the reads that check them.
pub(super) struct Planned {
    pub(super) writes: Vec<Statement>,
    pub(super) checks: Vec<Check>,
    /// What the plan was made from, besides the statements: the database's values it replaces.
    pub(super) from: String,
    /// What takes each of `writes` back, in their order ([`super::undo`]); never sent.
    pub(super) undo: Vec<super::undo::Back>,
}

/// A read after the writes: one row holding `wanted` (each column's value as written).
pub(super) struct Check {
    pub(super) read: Statement,
    pub(super) wanted: Vec<(DbColumn, String)>,
}

/// The statements that write the client's values of `picked` into the database, in `target`'s dialect and names.
pub(super) fn statements(
    sides: &Sides,
    picked: &[&Difference],
    target: &Target,
) -> CommandResult<Planned> {
    let pair = &sides.pair;
    let mut rows: Vec<(String, Vec<(DbColumn, String)>)> = Vec::new();
    let mut from = String::new();
    for d in picked {
        let What::Value {
            column,
            client,
            server,
            ..
        } = &d.what
        else {
            continue;
        };
        if let Some(why) = no_write(sides, d) {
            return Err(refuse(format!(
                "{} {column}: {why}. Nothing was sent",
                d.key
            )));
        }
        let db = pair
            .column(column)
            .cloned()
            .ok_or_else(|| refuse(format!("{column}: no such column")))?;
        from.push_str(&format!("{}|{column}|{server}\n", d.key));
        match rows.iter_mut().find(|r| r.0 == d.key) {
            Some(row) => row.1.push((db, client.clone())),
            None => rows.push((d.key.clone(), vec![(db, client.clone())])),
        }
    }
    let engine = target.engine;
    let name = target.table(&pair.table);
    let mut planned = Planned {
        writes: Vec::new(),
        checks: Vec::new(),
        from,
        undo: Vec::new(),
    };
    for (key, sets) in rows {
        let keys = key_of(pair, &key)?;
        let mut params = Vec::new();
        let mut set = Vec::new();
        for (column, text) in &sets {
            params.push(script::value_of(column, Some(text))?);
            set.push(format!(
                "{} = {}",
                target.name(&column.name),
                browse::param(engine, params.len())
            ));
        }
        let news: Vec<(&DbColumn, Value)> = (sets.iter().zip(&params))
            .map(|((c, _), v)| (c, v.clone()))
            .collect();
        let mut found = Vec::new();
        let mut key_params = Vec::new();
        for (column, text) in &keys {
            let value = script::value_of(column, Some(text))?;
            params.push(value.clone());
            key_params.push(value);
            found.push(format!(
                "{} = {}",
                target.name(&column.name),
                browse::param(engine, params.len())
            ));
        }
        // The values shown are matched too, so a value changed since it was read is never overwritten.
        for (column, _) in &sets {
            match sides.was(&key, column) {
                Some(old) => {
                    params.push(Value::Text(old.to_owned()));
                    found.push(format!(
                        "{} = {}",
                        text_of(target, column),
                        text_param(engine, params.len())
                    ));
                }
                None => found.push(format!("{} IS NULL", target.name(&column.name))),
            }
        }
        let by: Vec<(&DbColumn, Value)> = (keys.iter().zip(&key_params))
            .map(|((c, _), v)| (*c, v.clone()))
            .collect();
        let olds: Vec<(&DbColumn, Option<String>)> = (sets.iter())
            .map(|(c, _)| (c, sides.was(&key, c).map(str::to_owned)))
            .collect();
        (planned.undo).push(super::undo::update(target, &name, &by, &news, &olds));
        planned.writes.push(Statement {
            text: format!(
                "UPDATE {name} SET {} WHERE {}",
                set.join(", "),
                found.join(" AND ")
            ),
            params,
        });
        let read: Vec<String> = sets.iter().map(|(c, _)| text_of(target, c)).collect();
        let found: Vec<String> = (keys.iter().enumerate())
            .map(|(i, (c, _))| {
                format!(
                    "{} = {}",
                    target.name(&c.name),
                    browse::param(engine, i + 1)
                )
            })
            .collect();
        planned.checks.push(Check {
            read: Statement {
                text: format!(
                    "SELECT {} FROM {name} WHERE {}",
                    read.join(", "),
                    found.join(" AND ")
                ),
                params: key_params,
            },
            wanted: sets,
        });
    }
    Ok(planned)
}

/// The key columns of `pair` and their values in `key`: a one-column key is taken whole ("A/B" is one product's code);
/// a key of more columns is split on `/` and refused unless it splits into one value each.
pub(super) fn key_of<'a>(
    pair: &'a Pair,
    key: &'a str,
) -> CommandResult<Vec<(&'a DbColumn, &'a str)>> {
    let parts: Vec<&str> = match pair.keys.len() {
        1 => vec![key],
        _ => key.split('/').collect(),
    };
    if parts.len() != pair.keys.len() {
        return Err(refuse(format!(
            "{key}: this key does not name one row of {}. Nothing was sent",
            pair.table
        )));
    }
    Ok(pair
        .keys
        .iter()
        .map(|&k| &pair.columns[k])
        .zip(parts)
        .collect())
}

/// A save as the window shows it before it asks: every statement, the script, and the token that confirms this plan.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    pub statements: Vec<String>,
    pub script: String,
    pub token: String,
    pub rows: usize,
    /// The values and new rows it sends.
    pub values: usize,
    /// How many of its statements add a row.
    pub added: usize,
    pub database: String,
    pub writing: bool,
}

pub(super) fn token_of(revision: u64, planned: &Planned) -> String {
    let mut h = DefaultHasher::new();
    h.write(planned.from.as_bytes());
    for s in &planned.writes {
        h.write(format!("{s:?}").as_bytes());
    }
    format!("{revision}-{:016x}", h.finish())
}

/// The plan of a save of `picks` from the client table `table_id` into connection `index`, its script in `dialect`
/// (the connection's own when `None`). Reading only: nothing is sent that changes anything.
#[cfg(test)]
pub(crate) fn plan(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    dialect: Option<Engine>,
) -> CommandResult<Plan> {
    plan_bag(state, table_id, index, picks, dialect, None)
}

/// The statements of `picked` and of `extra` (monsters' values the client has no place for, and rows the database
/// lacks) for `target`: one save. The new rows go first, as a value of another table may name one.
pub(super) fn with_extra(
    s: &mut Session,
    sides: &Sides,
    picked: &[&Difference],
    extra: More<'_>,
    target: &Target,
) -> CommandResult<Planned> {
    let mut planned = super::edit::nothing();
    super::rows::append(sides, extra.adds, target, &mut planned)?;
    if !picked.is_empty() {
        let values = statements(sides, picked, target)?;
        planned.writes.extend(values.writes);
        planned.checks.extend(values.checks);
        planned.undo.extend(values.undo);
        planned.from.push_str(&values.from);
    }
    super::edit::append(s, extra.mobs, target, &mut planned)?;
    Ok(planned)
}

/// `picks` as [`picked`] finds them; none at all is allowed when `extra` has something to send.
pub(super) fn picked_or_extra<'a>(
    sides: &'a Sides,
    picks: &[Pick],
    extra: More<'_>,
) -> CommandResult<Vec<&'a Difference>> {
    match picks.is_empty() && !extra.is_empty() {
        true => Ok(Vec::new()),
        false => picked(sides, picks),
    }
}

/// [`plan`], refused when `bag`, a new bag the Grades view gave, is no longer new ([`bag_is_new`]): the plan page checks
/// it again, as the save does.
#[cfg(test)]
pub(crate) fn plan_bag(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    dialect: Option<Engine>,
    bag: Option<i64>,
) -> CommandResult<Plan> {
    plan_review(state, table_id, index, picks, dialect, bag, More::default())
}

/// [`plan_bag`] with `extra`: monsters' values the client's file has no place for (a review's server-only edits) and
/// rows the database lacks, in the same plan, so in the same transaction.
pub(crate) fn plan_review(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    dialect: Option<Engine>,
    bag: Option<i64>,
    extra: More<'_>,
) -> CommandResult<Plan> {
    let (id, _) = client_of(state, table_id)?;
    let (connection, session) = super::opened(state, id, index)?;
    let mut s = lock(&session);
    let sides = sides(state, table_id, &mut s)?;
    bag_is_new(&sides, bag)?;
    let picked = picked_or_extra(&sides, picks, extra)?;
    let own = Target::of(s.engine, s.engine, &s.schema);
    let planned = with_extra(&mut s, &sides, &picked, extra, &own)?;
    let target = Target::of(s.engine, dialect.unwrap_or(s.engine), &s.schema);
    let shown = with_extra(&mut s, &sides, &picked, extra, &target)?;
    let revision = with_doc(state, table_id, |doc| Ok(doc.session.revision()))?;
    let header = script::header(
        &format!(
            "Values of {} saved into {}",
            sides.pair.table, connection.database
        ),
        &connection.database,
        &target,
    );
    Ok(Plan {
        statements: shown
            .writes
            .iter()
            .map(|w| w.shown(target.engine))
            .collect(),
        script: script::render(target.engine, &header, &shown.writes)?,
        token: token_of(revision, &planned),
        rows: planned.writes.len(),
        values: picked.len() + extra.len(),
        added: extra.adds.len(),
        database: connection.database,
        writing: s.writing(),
    })
}

/// The script of the plan of `picks` in `dialect`, written to `path` as a new file: nothing is sent. A file that is
/// there already is never written over, whatever the Save dialog asked: a script kept from an earlier plan may be the
/// only record of what was run.
pub(crate) fn write_plan(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    dialect: Engine,
    path: &std::path::Path,
    extra: More<'_>,
) -> CommandResult<()> {
    crate::project::refuse_export_into(state, path, "The script")?;
    let there = || {
        refuse(format!(
            "{} is there already: the SQL is exported as a new file only. Nothing was written: pick another name.",
            crate::file_io::shown(path)
        ))
    };
    if path.exists() {
        return Err(there());
    }
    let plan = plan_review(state, table_id, index, picks, Some(dialect), None, extra)?;
    // `write_new` refuses one made while the plan was (said in the same words) and removes its own on a failed write.
    crate::file_io::write_new(path, plan.script.as_bytes())
        .map_err(|e| if path.exists() { there() } else { e })
}
