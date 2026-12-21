//! "Clone" of an item whose type has no free id: the copy written over a row of the type that the user chose
//! (`session/copy_over.rs`).

use studio_formats::tables::Step;
use tauri::AppHandle;

use crate::commands::tables::{EditResult, Named, Seen, rows_still, state_of, with_edit};
use crate::error::CommandResult;
use crate::state::AppState;

/// Writes item `from` over item `to` (whose key is `key`) of the list at `list`, named `name`: one undo step, or
/// nothing. The rows are those the page read (`seen`). `value`: the copy's place.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_copy_over(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    from: usize,
    to: usize,
    key: u64,
    name: String,
    seen: Seen,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        copy_over(state, table_id, &list, (from, to, key), &name, &seen)
    })
    .await
}

/// [`table_copy_over`] on the app state. `rows`: from, to, and the key row `to` must have.
pub(crate) fn copy_over(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    (from, to, key): (usize, usize, u64),
    name: &str,
    seen: &Seen,
) -> CommandResult<EditResult> {
    with_edit(state, table_id, |doc| {
        rows_still(doc, Some(seen), Named::Rows)?;
        doc.session.copy_over(list, from, to, key, name)?;
        tracing::info!("table {}: row {from} copied over row {to}", doc.title);
        Ok(EditResult {
            state: state_of(&doc.session),
            value: to,
            note: None,
        })
    })
}
