//! What a batch edit would change, shown before Apply, and one batch edit over several open tables.

use serde::{Deserialize, Serialize};
use studio_formats::tables::Step;
use studio_formats::tables::session::BatchPreview;
use tauri::AppHandle;

use crate::commands::tables::{TableState, shown_at, state_of, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::undo_group::Together;

/// What `table_batch` would change in the same rows; changes nothing. Refused as it would be: a table that cannot be
/// saved, or a map of the world that moved since its rows were shown.
#[tauri::command]
pub async fn table_batch_preview(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    rows: Vec<usize>,
    column: String,
    op: String,
    seen: Option<u64>,
) -> CommandResult<BatchPreview> {
    crate::state::on_state(&app, move |state| {
        preview(state, table_id, &list, &rows, &column, &op, seen)
    })
    .await
}

fn preview(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    rows: &[usize],
    column: &str,
    op: &str,
    seen: Option<u64>,
) -> CommandResult<BatchPreview> {
    with_doc(state, table_id, |doc| {
        if let Some(why) = &doc.older {
            return Err(CommandError::new("invalid_input", why.clone()));
        }
        shown_at(doc, seen)?;
        Ok(doc.session.batch_preview(list, rows, column, op)?)
    })
}

/// The rows of one open table a batch edit over several is for, as they were at `revision`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchTable {
    pub table_id: u64,
    pub rows: Vec<usize>,
    pub revision: u64,
}

/// What [`table_batch_many`] did in one table.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchDone {
    pub table_id: u64,
    pub state: TableState,
    /// How many of its rows got another value.
    pub value: usize,
}

/// `table_batch` in several open tables of one kind at once: in all of them or in none, and one undo step.
#[tauri::command]
pub async fn table_batch_many(
    app: AppHandle,
    tables: Vec<BatchTable>,
    list: Vec<Step>,
    column: String,
    op: String,
) -> CommandResult<Vec<BatchDone>> {
    crate::state::on_state(&app, move |state| many(state, &tables, &list, &column, &op)).await
}

/// [`table_batch_many`] on the app state.
pub(crate) fn many(
    state: &AppState,
    of: &[BatchTable],
    list: &[Step],
    column: &str,
    op: &str,
) -> CommandResult<Vec<BatchDone>> {
    let mut tables = state.tables();
    let mut kind = None;
    // Every table is looked at before the first one changes.
    for (
        at,
        BatchTable {
            table_id,
            rows,
            revision,
        },
    ) in of.iter().enumerate()
    {
        let doc = (tables.get_mut(table_id))
            .ok_or_else(|| refuse("a table was closed meanwhile: look at what changes again"))?;
        let title = doc.title.clone();
        let no = |why: &str| refuse(&format!("{title}: {why}. No table was changed"));
        if let Some(why) = &doc.older {
            return Err(no(why));
        }
        if of[..at].iter().any(|b| b.table_id == *table_id) {
            return Err(no("it is there twice"));
        }
        if *kind.get_or_insert(doc.session.doc.schema_id) != doc.session.doc.schema_id {
            return Err(no("it is another kind of table"));
        }
        if doc.session.revision() != *revision {
            return Err(no("it changed meanwhile: look at what changes again"));
        }
        let plan = doc.session.batch_preview(list, rows, column, op);
        plan.map_err(|e| no(&e.to_string()))?;
    }
    // In every table or in none, also for a studio that stops part way: no journal is told of a part before all
    // are made ([`Together`]).
    let mut together = Together::begin(state, &mut tables, of.iter().map(|b| b.table_id));
    let (mut done, mut changed) = (Vec::new(), Vec::new());
    for BatchTable { table_id, rows, .. } in of {
        let made = together.step(&mut tables, *table_id, |doc| {
            Ok(doc.session.batch(list, rows, column, op)?)
        });
        match made {
            Ok(0) => done.push((*table_id, 0)),
            Ok(value) => {
                done.push((*table_id, value));
                changed.push(*table_id);
            }
            Err(why) => return Err(together.give_up(&mut tables, why)),
        }
    }
    together.done(state, &mut tables, "Batch edit", &changed);
    tracing::info!("{column} {op} in {} table(s)", changed.len());
    let state = |(table_id, value)| {
        let doc = tables.get(&table_id)?;
        Some(BatchDone {
            table_id,
            state: state_of(&doc.session),
            value,
        })
    };
    Ok(done.into_iter().filter_map(state).collect())
}

fn refuse(message: &str) -> CommandError {
    CommandError::new("invalid_input", message)
}
