//! "Clone" in Quick edit: a copy of a row shown before it is made, and made together with what follows it into other
//! tables (a merchant's goods, a quest's rewards, a cash shop product that hold the original and are to hold the copy
//! too). The copy and every followed place are one action: one Undo takes all of it back, and a table that refuses its
//! part leaves every table as it was.
//!
//! The copy is a new row with the next free number, or, where its item type has no number left, it is written over a
//! row the user chose ([`Over`], `session/copy_over.rs`). The other tables are changed first and the copy last: the
//! table the user looks at changes only when everything else has. A table taken back counts as it did, so what the
//! page read of it is still good and the form can be sent again; the one exception is a new row whose typed value is
//! refused, which counts as a change of its table as any refused new row does (`session/draft.rs` `insert_then`).
//! The form shows such a refusal first, from the preview.

use serde::{Deserialize, Serialize};
use studio_formats::tables::Step;
use studio_formats::tables::session::{ClonePreview, FieldEdit, RowsEdit, StepsNow};
use tauri::AppHandle;

use crate::commands::tables::{Named, Seen, TableState, rows_still, state_of, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::undo_group::tie_tables;

/// The parts of the copy made in another open table: `revision` is the table's as the page read the places it
/// writes ([`studio_formats::tables::GridView::table_revision`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Linked {
    pub table_id: u64,
    pub revision: u64,
    pub parts: Vec<RowsEdit>,
}

/// A table the copy changed, as it is now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedDone {
    pub table_id: u64,
    pub state: TableState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cloned {
    pub state: TableState,
    /// The copy's place in its list.
    pub value: usize,
    pub linked: Vec<LinkedDone>,
}

/// The row a copy is written over: its place, and the key it must still have.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Over {
    pub row: usize,
    pub key: u64,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// What `table_clone` would make of a copy of row `copy`, with `edits` typed for it: every value that differs from
/// the copied row's. Changes nothing; refused as the copy would be.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_clone_preview(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    like: Option<u64>,
    key: Option<u64>,
    copy: usize,
    name: String,
    edits: Vec<FieldEdit>,
    over: Option<Over>,
    seen: Seen,
) -> CommandResult<ClonePreview> {
    crate::state::on_state(&app, move |state| {
        with_edit(state, table_id, |doc| {
            rows_still(doc, Some(&seen), Named::Rows)?;
            let s = &mut doc.session;
            Ok(match over {
                Some(to) => s.clone_over_preview(&list, copy, (to.row, to.key), &name, &edits)?,
                None => s.clone_preview(&list, like, key, copy, &name, &edits)?,
            })
        })
    })
    .await
}

/// A copy of row `copy` of `list`, named `name`, with `edits` typed for it, and the parts of `linked` in their
/// tables: one action, or nothing.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_clone(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    like: Option<u64>,
    key: Option<u64>,
    copy: usize,
    name: String,
    edits: Vec<FieldEdit>,
    over: Option<Over>,
    seen: Seen,
    linked: Vec<Linked>,
) -> CommandResult<Cloned> {
    crate::state::on_state(&app, move |state| {
        let of = Copy {
            table_id,
            list: &list,
            like,
            key,
            copy,
            name: &name,
            edits: &edits,
            over,
        };
        clone(state, &of, &seen, &linked)
    })
    .await
}

/// The copy asked for.
pub(crate) struct Copy<'a> {
    pub table_id: u64,
    pub list: &'a [Step],
    pub like: Option<u64>,
    pub key: Option<u64>,
    pub copy: usize,
    pub name: &'a str,
    pub edits: &'a [FieldEdit],
    /// Written over this row instead of made as a new one.
    pub over: Option<Over>,
}

/// [`table_clone`] on the app state.
pub(crate) fn clone(
    state: &AppState,
    of: &Copy,
    seen: &Seen,
    linked: &[Linked],
) -> CommandResult<Cloned> {
    let mut tables = state.tables();
    // Every table is looked at before the first one changes.
    for (at, l) in linked.iter().enumerate() {
        let doc = (tables.get(&l.table_id))
            .ok_or_else(|| refuse("a table was closed meanwhile: look at the copy again"))?;
        let no = |why: &str| refuse(format!("{}: {why}. Nothing was changed", doc.title));
        if l.table_id == of.table_id {
            return Err(no("the copy is made in this table, so its rows move"));
        }
        if linked[..at].iter().any(|b| b.table_id == l.table_id) {
            return Err(no("it is there twice"));
        }
        if let Some(why) = &doc.older {
            return Err(no(why));
        }
        if doc.session.revision() != l.revision {
            return Err(no("it changed meanwhile: look at the copy again"));
        }
        if l.parts.is_empty() || (l.parts.iter()).any(|p| matches!(p, RowsEdit::Remove { .. })) {
            return Err(no("a copy only adds to a table"));
        }
    }
    let main = (tables.get(&of.table_id))
        .ok_or_else(|| CommandError::not_found(format!("table {} is not open", of.table_id)))?;
    if let Some(why) = &main.older {
        return Err(refuse(why.clone()));
    }
    rows_still(main, Some(seen), Named::Rows)?;
    // The other tables first, the copy last: each is taken back if one after it refuses. Only a table that got a
    // step is a part of the action: tying one that recorded nothing would tie an older step of its own.
    let mut changed = Vec::with_capacity(linked.len());
    let mut stepped = Vec::with_capacity(linked.len() + 1);
    let mut make = |changed: &mut Vec<(u64, StepsNow)>,
                    stepped: &mut Vec<u64>|
     -> CommandResult<usize> {
        let gone = || refuse("a table was closed meanwhile");
        for l in linked {
            let doc = tables.get_mut(&l.table_id).ok_or_else(gone)?;
            let title = doc.title.clone();
            let before = doc.session.revision();
            changed.push((l.table_id, doc.session.steps_now(l.parts.len())));
            (doc.session.edit_rows(&l.parts))
                .map_err(|e| refuse(format!("{title}: {e}. Nothing was changed")))?;
            if doc.session.revision() != before {
                stepped.push(l.table_id);
            }
        }
        let main = &mut tables.get_mut(&of.table_id).ok_or_else(gone)?.session;
        let before = main.revision();
        let at = match of.over {
            Some(to) => {
                main.copy_over_with(of.list, of.copy, to.row, to.key, of.name, of.edits)?;
                to.row
            }
            None => {
                main.create_row_with(of.list, of.like, of.key, Some(of.copy), of.name, of.edits)?
            }
        };
        if main.revision() != before {
            stepped.push(of.table_id);
        }
        Ok(at)
    };
    let value = match make(&mut changed, &mut stepped) {
        Ok(value) => value,
        Err(why) => {
            for (id, then) in changed.into_iter().rev() {
                if let Some(doc) = tables.get_mut(&id) {
                    doc.session.back_to(then);
                }
            }
            return Err(why);
        }
    };
    if stepped.len() > 1 {
        let name = format!("Clone as {}", of.name.trim());
        tie_tables(state, &mut tables, &name, &stepped);
    }
    tracing::info!(
        "a row was cloned, with parts in {} other table(s)",
        linked.len()
    );
    let state_now = |id: &u64| tables.get(id).map(|doc| state_of(&doc.session));
    Ok(Cloned {
        state: state_now(&of.table_id)
            .ok_or_else(|| CommandError::not_found("the table was closed meanwhile"))?,
        value,
        linked: (linked.iter())
            .filter_map(|l| {
                Some(LinkedDone {
                    table_id: l.table_id,
                    state: state_now(&l.table_id)?,
                })
            })
            .collect(),
    })
}

#[cfg(test)]
#[path = "clone_tests.rs"]
mod tests;
