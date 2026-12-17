//! Drop grades as bags of items and one grade set on many items at once. A grade is an
//! item's: the client's `grade` and `Items.Grade`, paired by `server_link.rs`; a monster's drop place names
//! one (`MobItems.Grade`), and grade 0 is none. The bags are the
//! client table's own items. A grade change is an ordinary edit of that table, one Undo step; the paired save then
//! writes it into the database (the client's file staged first and put back if the database refuses), every item of it
//! in one plan and one transaction. Which monsters drop a grade is read from `MobItems` and `Mobs`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use studio_formats::server_link::{Difference, Link as Paired, What};
use studio_formats::server_tables::ITEMS;
use studio_formats::tables::Session as Table;
use studio_formats::tables::icons::{IconCell, item_icons};

use super::browse::DbColumn;
use super::edit::{DROPS, MOB_ID, MOBS, ORDER, PLACES, RATE};
use super::script::{Target, text_of, text_param};
use super::sync::{client_of, edits_of, refuse};
use super::{Session, Value, browse, lock};
use crate::commands::tables::{TableState, state_of, with_doc, with_edit};
use crate::error::CommandResult;
use crate::legacy::setup::Engine;
use crate::state::AppState;

/// The server link's name of an item's grade.
const GRADE: &str = "grade";
const ITEMS_TABLE: &str = "Items";
/// The most drop places of a grade the window shows.
const SHOWN: usize = 5000;
/// The most monsters one question names: SQL Server takes 2,100 parameters.
const ASKED: usize = 1000;

/// The client's items by grade, and the grades monsters drop.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Grades {
    /// Each grade some item has, in order; grade 0 is none.
    pub bags: Vec<Bag>,
    /// The grades monsters' drop places name.
    pub dropped: Vec<i64>,
    /// The smallest grade no client item, no database item and no drop holds: a new bag.
    pub free: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Bag {
    pub grade: i64,
    pub items: Vec<BagItem>,
}

/// An item of a bag: its key (ItemID), name and row in the client's table.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct BagItem {
    pub key: String,
    pub name: String,
    pub row: Option<usize>,
    pub icon: Option<IconCell>,
}

/// A drop place that names a grade: its monster, the name `Mobs` has for it, and the rate as the database keeps it.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Dropper {
    pub mob: i64,
    pub name: Option<String>,
    pub place: u8,
    pub rate: String,
}

/// The drop places that name a grade: whether there are `more` than the first [`SHOWN`], and whether `Mobs` keeps names.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Droppers {
    pub places: Vec<Dropper>,
    pub more: bool,
    pub named: bool,
}

/// The server link's pairing of an item table and the place of the grade among its columns; refused for any other table.
fn items_of(schema: &[u8; 4]) -> CommandResult<(Paired, usize)> {
    let paired = Paired::of(schema).filter(|p| p.table == &ITEMS);
    let paired =
        paired.ok_or_else(|| refuse("Grades are an item table's: open the client's Item.SData"))?;
    let at = (paired.columns.iter()).position(|c| c.server.eq_ignore_ascii_case(GRADE));
    let at = at.ok_or_else(|| refuse("This item table keeps no grade"))?;
    Ok((paired, at))
}

/// The bags of the client table `table_id`, and the grades the drops of connection `index` name.
pub(crate) fn grades(state: &AppState, table_id: u64, index: usize) -> CommandResult<Grades> {
    let (id, schema) = client_of(state, table_id)?;
    items_of(&schema)?;
    let bags = with_doc(state, table_id, |doc| bags_of(&doc.session))?;
    let dropped = held(state, id, index, DROPS)?;
    let stored = held(state, id, index, ITEMS_TABLE)?;
    Ok(Grades {
        free: free_of(&bags, dropped.iter().chain(&stored)),
        bags,
        dropped,
    })
}

/// The smallest grade that no bag and none of `used` has.
pub(crate) fn free_of<'a>(bags: &[Bag], used: impl Iterator<Item = &'a i64>) -> i64 {
    let used: BTreeSet<i64> = bags.iter().map(|b| b.grade).chain(used.copied()).collect();
    (1..).find(|g| !used.contains(g)).unwrap_or(1)
}

/// The items of an item table by their grade, in order; those without one are left out.
pub(crate) fn bags_of(session: &Table) -> CommandResult<Vec<Bag>> {
    let (paired, at) = items_of(&session.doc.schema_id)?;
    let client = paired.client(&session.doc, session.code_page)?;
    let icons = item_icons(&session.doc)?;
    let mut bags: BTreeMap<i64, Vec<BagItem>> = BTreeMap::new();
    for key in client.keys() {
        let Some((row, values)) = client.get(key) else {
            continue;
        };
        let grade = values.get(at).and_then(|g| g.trim().parse::<i64>().ok());
        if let Some(grade) = grade.filter(|&g| g != 0) {
            bags.entry(grade).or_default().push(BagItem {
                key: key.to_owned(),
                name: values.first().copied().unwrap_or_default().to_owned(),
                row,
                icon: row.and_then(|row| icons.get(row)?.clone()),
            });
        }
    }
    Ok((bags.into_iter())
        .map(|(grade, items)| Bag { grade, items })
        .collect())
}

/// The grades but 0 that the rows of `table` (the drops' or the items') of connection `index` hold, in order, read only.
fn held(state: &AppState, id: u64, index: usize, table: &str) -> CommandResult<Vec<i64>> {
    let (_, session) = super::opened(state, id, index)?;
    let mut s = lock(&session);
    let table = browse::table_of(&s, table)?;
    let columns = browse::columns(&mut s, &table)?;
    let grade = columns
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case("Grade"));
    let grade = grade.ok_or_else(|| refuse(format!("{table} has no column Grade")))?;
    let target = Target::of(s.engine, s.engine, &s.schema);
    let read = format!(
        "SELECT DISTINCT {} FROM {}",
        text_of(&target, grade),
        target.table(&table)
    );
    let rows = s.read(&read, &[])?;
    let grades: BTreeSet<i64> = (rows.iter())
        .filter_map(|r| r.first()?.as_deref()?.trim().parse().ok())
        .filter(|&g| g != 0)
        .collect();
    Ok(grades.into_iter().collect())
}

/// The statement that reads the MobID, ItemOrder and DropRate (`shown`) of the rows of `table` whose grade is its one
/// parameter: the first by MobID and ItemOrder, one more than [`SHOWN`] to tell that there are more.
pub(super) fn drops_read(
    target: &Target,
    table: &str,
    shown: &[&DbColumn; 3],
    grade: &DbColumn,
) -> String {
    let most = SHOWN + 1;
    let first = match target.engine {
        Engine::SqlServer => format!("OFFSET 0 ROWS FETCH NEXT {most} ROWS ONLY"),
        Engine::Postgres | Engine::Sqlite => format!("LIMIT {most}"),
    };
    format!(
        "SELECT {} FROM {} WHERE {} = {} ORDER BY {}, {} {first}",
        shown.map(|c| text_of(target, c)).join(", "),
        target.table(table),
        text_of(target, grade),
        text_param(target.engine, 1),
        browse::sort_key(target.engine, table, shown[0]),
        browse::sort_key(target.engine, table, shown[1]),
    )
}

/// The names `table` has for the monsters `mobs`, [`ASKED`] of them a question.
fn names_of(
    s: &mut Session,
    target: &Target,
    table: &str,
    (id, name): (&DbColumn, &DbColumn),
    mobs: &BTreeSet<&str>,
) -> CommandResult<BTreeMap<String, String>> {
    let mobs: Vec<&str> = mobs.iter().copied().collect();
    let mut names = BTreeMap::new();
    for asked in mobs.chunks(ASKED) {
        let marks: Vec<String> = (1..=asked.len())
            .map(|n| text_param(target.engine, n))
            .collect();
        let read = format!(
            "SELECT {}, {} FROM {} WHERE {} IN ({})",
            text_of(target, id),
            text_of(target, name),
            target.table(table),
            text_of(target, id),
            marks.join(", ")
        );
        let params: Vec<Value> = (asked.iter())
            .map(|m| Value::Text((*m).to_owned()))
            .collect();
        let rows = s.read(&read, &params)?;
        names.extend(
            (rows.into_iter()).filter_map(|r| Some((r.first()?.clone()?, r.get(1)?.clone()?))),
        );
    }
    Ok(names)
}

/// The drop places that name `grade` in the database of connection `index`, by monster then place, read only. Only the
/// places the game reads: a row of any other place drops nothing.
pub(crate) fn droppers(
    state: &AppState,
    table_id: u64,
    index: usize,
    grade: i64,
) -> CommandResult<Droppers> {
    if grade == 0 {
        return Err(refuse(
            "Grade 0 marks an empty drop place: type another grade",
        ));
    }
    let (id, _) = client_of(state, table_id)?;
    let (_, session) = super::opened(state, id, index)?;
    droppers_in(&mut lock(&session), grade)
}

pub(super) fn droppers_in(s: &mut Session, grade: i64) -> CommandResult<Droppers> {
    let (drops, at) = columns_of(s, DROPS, &[MOB_ID, ORDER, RATE, "Grade"])?;
    let (mobs, id) = columns_of(s, MOBS, &[MOB_ID])?;
    let name = browse::column(&browse::columns(s, &mobs)?, "MobName").cloned();
    let target = Target::of(s.engine, s.engine, &s.schema);
    let read = drops_read(&target, &drops, &[&at[0], &at[1], &at[2]], &at[3]);
    let mut rows = s.read(&read, &[Value::Text(grade.to_string())])?;
    let more = rows.len() > SHOWN;
    rows.truncate(SHOWN);
    let found: BTreeSet<&str> = rows.iter().filter_map(|r| r.first()?.as_deref()).collect();
    let names = match &name {
        Some(name) => names_of(s, &target, &mobs, (&id[0], name), &found)?,
        None => BTreeMap::new(),
    };
    let mut places: Vec<Dropper> = (rows.iter())
        .filter_map(|r| {
            let [Some(mob), Some(place), rate] = r.as_slice() else {
                return None;
            };
            Some(Dropper {
                mob: mob.parse().ok()?,
                name: names.get(mob).cloned(),
                place: place.parse().ok().filter(|p| PLACES.contains(p))?,
                rate: rate.clone().unwrap_or_default(),
            })
        })
        .collect();
    places.sort_by_key(|d| (d.mob, d.place));
    Ok(Droppers {
        places,
        more,
        named: name.is_some(),
    })
}

/// `table` as the catalog spells it and its columns `names`, refused when one is missing.
fn columns_of(
    s: &mut Session,
    table: &str,
    names: &[&str],
) -> CommandResult<(String, Vec<DbColumn>)> {
    let table = browse::table_of(s, table)?;
    let all = browse::columns(s, &table)?;
    let found = (names.iter())
        .map(|name| {
            let found = browse::column(&all, name).cloned();
            found.ok_or_else(|| refuse(format!("{table} has no column {name}")))
        })
        .collect::<CommandResult<_>>()?;
    Ok((table, found))
}

/// Grade `grade` for the `items` of the client table `table_id` ([`put_in`]).
pub(crate) fn set_grade(
    state: &AppState,
    table_id: u64,
    items: &[(String, i64)],
    grade: &str,
) -> CommandResult<TableState> {
    client_of(state, table_id)?;
    with_edit(state, table_id, |doc| {
        put_in(&mut doc.session, items, grade)
    })
}

/// Grade `grade` for `items` of an item table, as one Undo step; checked whole first, so a value the table refuses
/// changes nothing. Each item comes with the grade the window shows for it, and one that has another by now is refused.
/// Grade 0 takes the items out of every bag. Nothing is saved or sent.
pub(crate) fn put_in(
    session: &mut Table,
    items: &[(String, i64)],
    grade: &str,
) -> CommandResult<TableState> {
    if items.is_empty() {
        return Err(refuse("Pick the items first: nothing was changed"));
    }
    let grade: u64 = grade.trim().parse().map_err(|_| {
        refuse(format!(
            "{grade} is not a grade: a grade is a whole number from 0. Nothing was changed"
        ))
    })?;
    let (paired, at) = items_of(&session.doc.schema_id)?;
    let column = &paired.columns[at];
    let client = paired.client(&session.doc, session.code_page)?;
    let mut edits = Vec::new();
    for (key, shown) in items {
        let (row, values) = client.get(key).ok_or_else(|| {
            refuse(format!(
                "{key}: the table has no such item. Nothing was changed"
            ))
        })?;
        let now = values.get(at).copied().unwrap_or_default();
        // A blank cell is in no bag, which the window shows as 0.
        if now.trim().parse().unwrap_or(0) != *shown {
            return Err(refuse(format!(
                "{key} has grade {now} now, not {shown}. Nothing was changed"
            )));
        }
        let d = Difference {
            key: key.clone(),
            name: values.first().copied().unwrap_or_default().to_owned(),
            row,
            field: None,
            what: What::Value {
                column: column.server.clone(),
                grid: column.grid,
                client: now.to_owned(),
                server: grade.to_string(),
            },
        };
        let made = edits_of(session, &paired, &d)
            .map_err(|why| refuse(format!("{key}: {why}. Nothing was changed")))?;
        edits.extend(made);
    }
    let ((), problems) = session.with_draft(&[], &edits, |_| ());
    if let Some((_, why)) = problems.first() {
        return Err(refuse(format!("{why}. Nothing was changed")));
    }
    session.set_fields(&[], &edits)?;
    tracing::info!("grade {grade} set on {} items", items.len());
    Ok(state_of(session))
}
