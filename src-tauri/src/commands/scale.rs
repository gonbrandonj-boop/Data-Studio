//! "Scale several columns" of a table: what it would change, shown before Apply, and the change as one undo step
//! (`session/scale.rs`).

use studio_formats::tables::Step;
use studio_formats::tables::session::{Scale, ScalePreview, Within};
use tauri::AppHandle;

use crate::commands::tables::{
    EditResult, Named, Seen, rows_still, shown_at, state_of, with_doc, with_edit,
};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// What [`table_scale`] would change in the same rows; changes nothing. Refused as it would be.
#[tauri::command]
pub async fn table_scale_preview(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    rows: Vec<usize>,
    scale: Scale,
    seen: Option<u64>,
) -> CommandResult<ScalePreview> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            if let Some(why) = &doc.older {
                return Err(CommandError::new("invalid_input", why.clone()));
            }
            shown_at(doc, seen)?;
            Ok(doc.session.scale_preview(&list, &rows, &scale)?)
        })
    })
    .await
}

/// Those of `rows` that a scale with the range `within` takes: every one without a range. Changes nothing. For what a
/// scale does outside the table with the same rows (a monster's values in the server's database).
#[tauri::command]
pub async fn table_scale_rows(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    rows: Vec<usize>,
    within: Option<Within>,
    seen: Option<u64>,
) -> CommandResult<Vec<usize>> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            shown_at(doc, seen)?;
            Ok(doc.session.scale_rows(&list, &rows, within.as_ref())?)
        })
    })
    .await
}

/// Multiplies the columns of `scale` by its percent in `rows` of the list at `list`: one undo step, or nothing.
#[tauri::command]
pub async fn table_scale(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    rows: Vec<usize>,
    scale: Scale,
    seen: Seen,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        apply(state, table_id, &list, &rows, &scale, &seen)
    })
    .await
}

/// [`table_scale`] on the app state: the rows are those the page read, or nothing changes.
pub(crate) fn apply(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    rows: &[usize],
    scale: &Scale,
    seen: &Seen,
) -> CommandResult<EditResult> {
    with_edit(state, table_id, |doc| {
        rows_still(doc, Some(seen), Named::Rows)?;
        let value = doc.session.scale(list, rows, scale)?;
        tracing::info!(
            "table {}: {} columns scaled to {} %, {value} values changed",
            doc.title,
            scale.columns.len(),
            scale.percent
        );
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: None,
        })
    })
}
