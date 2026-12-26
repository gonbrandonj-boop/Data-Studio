//! The repair of references in an open old client: every reference to a record made to name another record, or
//! none. Three steps, each its own command, and only the last one writes:
//!
//! 1. [`legacy_repair_plan`] lists, from the client's index ([`super::graph`]), every reference to each record that
//!    is moved, by table. [`legacy_repair_missing`] lists the records that are named and are not there, to choose from.
//! 2. [`table_repoint_plan`] is the dry run in one open table: what each reference would write, or why it cannot be
//!    written. Nothing changes.
//! 3. [`table_repoint_many`] writes the chosen ones in every table or in none, as one undo step over all of them
//!    ([`crate::undo_group`]). A table that changed since its dry run refuses the whole repair, and so does a client
//!    whose tables are not as the index of the plan read them: the record a reference is pointed at is looked up
//!    again at the write, where the reference itself would look ([`Graph::would_find`]), also when its table is
//!    none of those written.
//!
//! Nothing of a repair is told to a table's crash journal before every table is written: a repair that is refused
//! part way is taken back and leaves no step there, so a studio started again cannot bring a part of it back or
//! offer it to Redo. What is told then says that the step is one part of an action over several tables
//! (`RECORD_PART`, `RECORD_WHOLE`): a studio that stops in between brings no part of it back
//! ([`crate::table_journal`]).

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::tables::session::{Repoint, Repointed};
use tauri::AppHandle;

use super::graph::{Answer, Graph, Line, Node, Seen, answer, before_stand, kept_as_planned};
use super::links::{Place, Unread};
use crate::commands::tables::{TableState, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::undo_group::Together;

/// The name of the undo step.
const NAME: &str = "Repair references";
/// The most references one plan lists: more are counted and said, and none of them is written.
const MOST_PLANNED: usize = 5_000;
/// The most missing records listed to choose from.
const MOST_MISSING: usize = 300;

/// A record whose references are to name another one (`to`), or nothing.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub from: Node,
    pub to: Option<Node>,
}

/// One move as the plan took it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Planned {
    pub from: Seen,
    pub to: Option<Seen>,
    /// Why nothing of it is planned: the other record is of another kind, is not there, or is the same one.
    pub refused: Option<String>,
    /// All the references to `from`; `lines` holds the first [`MOST_PLANNED`] of them over all moves.
    pub found: usize,
    pub lines: Vec<Line>,
    /// For each of `lines`, why that reference cannot be made to name `to`, though others can: its table looks
    /// such a reference up in its own rows, or the number is held by several rows there ([`Graph::would_find`]).
    pub blocked: Vec<Option<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub tables: Vec<Place>,
    pub moves: Vec<Planned>,
    /// References were left out of `lines`: nothing may be written from a plan that is not whole.
    pub cut: bool,
    pub unread: Vec<Unread>,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

fn plan(graph: &Graph, moves: &[Move]) -> Plan {
    let mut left = MOST_PLANNED;
    let mut cut = false;
    let mut tables = graph.tables.clone();
    let mut planned = Vec::with_capacity(moves.len());
    for (at, Move { from, to }) in moves.iter().enumerate() {
        let (from_seen, to_seen) = (graph.seen(*from), to.map(|to| graph.seen(to)));
        let refused = match (to, &to_seen) {
            _ if moves[..at].iter().any(|m| m.from == *from) => {
                Some("It is in the list twice: one answer for one record".to_owned())
            }
            (Some(to), _) if to.0 != from.0 => {
                Some("The other record is of another kind: a reference names one kind".to_owned())
            }
            (Some(to), _) if to == from => Some("It is the same record".to_owned()),
            (Some(_), Some(seen)) if !seen.there => {
                Some("No row of this client is the other record".to_owned())
            }
            _ => None,
        };
        let (found, lines) = match refused {
            Some(_) => (0, Vec::new()),
            None => graph.lines_into(*from, left),
        };
        left -= lines.len();
        cut |= found > lines.len();
        for line in &lines {
            tables[line.at.table].found += 1;
        }
        // Each reference is looked up where it would look: one whose table has rows of the kind finds only those.
        let blocked = (lines.iter())
            .map(|line| to.and_then(|to| graph.would_find(line.at.table, to).refusal()))
            .collect();
        planned.push(Planned {
            from: from_seen,
            to: to_seen,
            refused,
            found,
            lines,
            blocked,
        });
    }
    Plan {
        tables,
        moves: planned,
        cut,
        unread: graph.unread.clone(),
    }
}

/// Every reference to each record of `moves` in the open old client `id`, by table: what a repair would have to
/// write. Reads only the client's index.
#[tauri::command]
pub async fn legacy_repair_plan(
    app: AppHandle,
    id: u64,
    moves: Vec<Move>,
) -> CommandResult<Answer<Plan>> {
    crate::state::on_state(&app, move |state| {
        if moves.is_empty() {
            return Err(refuse("No record was named."));
        }
        answer(state, id, |g| plan(g, &moves))
    })
    .await
}

/// A record that is named and is not there.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingOf {
    pub to: Seen,
    pub refs: usize,
    /// The tables its references are in.
    pub tables: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub records: Vec<MissingOf>,
    pub more: bool,
    pub unread: Vec<Unread>,
}

/// The records the tables of the open old client `id` name that no row is, the most named first. Reads only the
/// client's index.
#[tauri::command]
pub async fn legacy_repair_missing(app: AppHandle, id: u64) -> CommandResult<Answer<Missing>> {
    crate::state::on_state(&app, move |state| {
        answer(state, id, |g| {
            let (records, more) = g.missing_records(MOST_MISSING);
            let title = |t: &usize| g.tables.get(*t).map(|p| p.title.clone());
            let of = |(to, refs, tables): (Seen, usize, Vec<usize>)| MissingOf {
                to,
                refs,
                tables: tables.iter().filter_map(title).collect(),
            };
            Missing {
                records: records.into_iter().map(of).collect(),
                more,
                unread: g.unread.clone(),
            }
        })
    })
    .await
}

/// What a dry run found for one reference: what it would write, or why it cannot be written.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub would: Option<Repointed>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DryRun {
    /// The table as it was looked at: the write is refused once it is another.
    pub revision: u64,
    pub lines: Vec<Checked>,
}

/// The dry run of `changes` in the open table `table_id`: changes nothing.
#[tauri::command]
pub async fn table_repoint_plan(
    app: AppHandle,
    table_id: u64,
    changes: Vec<Repoint>,
) -> CommandResult<DryRun> {
    crate::state::on_state(&app, move |state| dry_run(state, table_id, &changes)).await
}

pub(crate) fn dry_run(
    state: &AppState,
    table_id: u64,
    changes: &[Repoint],
) -> CommandResult<DryRun> {
    with_doc(state, table_id, |doc| {
        let older = doc.older.clone();
        let lines =
            doc.session
                .repoint_plan(changes)
                .into_iter()
                .map(|line| match (line, &older) {
                    (_, Some(why)) => Checked {
                        would: None,
                        problem: Some(why.clone()),
                    },
                    (Ok(would), None) => Checked {
                        would: Some(would),
                        problem: None,
                    },
                    (Err(problem), None) => Checked {
                        would: None,
                        problem: Some(problem),
                    },
                });
        Ok(DryRun {
            revision: doc.session.revision(),
            lines: lines.collect(),
        })
    })
}

/// The references of one open table a repair writes, as its dry run at `revision` showed them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairTable {
    pub table_id: u64,
    pub revision: u64,
    pub changes: Vec<Repoint>,
}

/// What [`table_repoint_many`] did in one table.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairDone {
    pub table_id: u64,
    pub state: TableState,
    pub written: usize,
}

/// Writes the references of every table of `tables`, or of none: one undo step over all of them. `id` and `serial`:
/// the client and the index of it the references were listed from ([`legacy_repair_plan`]'s `indexed.built.serial`).
#[tauri::command]
pub async fn table_repoint_many(
    app: AppHandle,
    id: u64,
    serial: u64,
    tables: Vec<RepairTable>,
) -> CommandResult<Vec<RepairDone>> {
    crate::state::on_state(&app, move |state| write(state, Some((id, serial)), &tables)).await
}

/// [`table_repoint_many`] without the look at the client's index: what the tables themselves refuse and write.
#[cfg(test)]
pub(crate) fn many(state: &AppState, of: &[RepairTable]) -> CommandResult<Vec<RepairDone>> {
    write(state, None, of)
}

const LIST_AGAIN: &str = "The client's tables are not as they were when the references were listed: a table was \
                          changed, saved or closed since. List them again. No table was changed";

// A failure made up after this many tables were written, for a test of what a repair leaves behind when it fails
// part way: nothing else can make the write of a table fail once its dry run has passed.
#[cfg(test)]
thread_local! {
    pub(crate) static FAIL_AFTER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Whether the write is to fail after `written` tables: a test's word, or in a debug build the number in
/// `DATA_STUDIO_FAIL_REPAIR_AFTER`, by which the real window is shown a repair that fails part way. A release
/// build has neither.
fn made_up_failure(written: usize) -> bool {
    #[cfg(test)]
    if FAIL_AFTER.with(std::cell::Cell::get) == Some(written) {
        return true;
    }
    #[cfg(debug_assertions)]
    if std::env::var("DATA_STUDIO_FAIL_REPAIR_AFTER").is_ok_and(|n| n.parse() == Ok(written)) {
        return true;
    }
    let _ = written;
    false
}

/// [`table_repoint_many`] on the app state. `planned`: the client and the serial of the index the references were
/// listed from; `None` looks at the tables alone.
pub(crate) fn write(
    state: &AppState,
    planned: Option<(u64, u64)>,
    of: &[RepairTable],
) -> CommandResult<Vec<RepairDone>> {
    // What the index's freshness is told by, read before the tables are locked.
    let before = match planned {
        Some((id, _)) => {
            crate::commands::legacy_stage::client(state, id)?;
            Some(before_stand(state, id)?)
        }
        None => None,
    };
    let mut tables = state.tables();
    // The index the plan was made from, only while every table of the client still stands as it read them: the
    // record a reference is pointed at may be a row of a table that is none of those written.
    let graph = match (planned, &before) {
        (Some((id, serial)), Some(before)) => Some((
            id,
            kept_as_planned(state, before, id, serial, &tables)
                .ok_or_else(|| refuse(LIST_AGAIN))?,
        )),
        _ => None,
    };
    write_in(state, &mut tables, graph, of)
}

/// [`write`] on the open tables `tables`, with the index of the client the references were listed in.
pub(crate) fn write_in(
    state: &AppState,
    tables: &mut HashMap<u64, crate::state::TableDoc>,
    graph: Option<(u64, Arc<Graph>)>,
    of: &[RepairTable],
) -> CommandResult<Vec<RepairDone>> {
    // Every table is looked at before the first one changes.
    for (at, table) in of.iter().enumerate() {
        let doc = (tables.get_mut(&table.table_id))
            .ok_or_else(|| refuse("A table was closed meanwhile: look at what changes again"))?;
        let title = doc.title.clone();
        let no = |why: &str| refuse(format!("{title}: {why}. No table was changed"));
        if let Some(why) = &doc.older {
            return Err(no(why));
        }
        if of[..at].iter().any(|t| t.table_id == table.table_id) {
            return Err(no("it is there twice"));
        }
        if doc.session.revision() != table.revision {
            return Err(no("it changed meanwhile: look at what changes again"));
        }
        if let Some(problem) =
            (doc.session.repoint_plan(&table.changes).into_iter()).find_map(Result::err)
        {
            return Err(no(&problem));
        }
        let Some((id, graph)) = &graph else {
            continue;
        };
        if doc.archive_id != *id {
            return Err(no(
                "it is a table of another client than the references were listed in",
            ));
        }
        let Some(read) = graph.table_at(doc.entry) else {
            return Err(no(
                "it is none of the tables the references were listed from",
            ));
        };
        for change in &table.changes {
            let Some(to) = change.to else {
                continue;
            };
            if let Some(why) = graph.would_find(read, (change.target, to)).refusal() {
                let place = studio_formats::tables::session::place_words(&change.path);
                return Err(no(&format!("{place}: {why}")));
            }
        }
    }
    let writes: Vec<&RepairTable> = of.iter().filter(|t| !t.changes.is_empty()).collect();
    // Nothing is told to a journal until every table is written: a repair refused part way leaves no step in one.
    let mut together = Together::begin(state, tables, writes.iter().map(|t| t.table_id));
    let mut done = Vec::new();
    for table in &writes {
        let made = match made_up_failure(together.made()) {
            true => Err(refuse("a failure made up for a test")),
            false => together.step(tables, table.table_id, |doc| {
                Ok(doc.session.repoint(&table.changes)?)
            }),
        };
        match made {
            Ok(written) => done.push((table.table_id, written)),
            Err(why) => return Err(together.give_up(tables, why)),
        }
    }
    let changed: Vec<u64> = done.iter().map(|(id, _)| *id).collect();
    together.done(state, tables, NAME, &changed);
    tracing::info!("references rewritten in {} table(s)", changed.len());
    let state = |(table_id, written)| {
        let doc = tables.get(&table_id)?;
        Some(RepairDone {
            table_id,
            state: state_of(&doc.session),
            written,
        })
    };
    Ok(done.into_iter().filter_map(state).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "repair_tests.rs"]
mod tests;
