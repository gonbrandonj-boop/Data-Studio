//! A gesture on a server map's 3D page that changes several rows (a move of many, a paste, a delete): one undo step of
//! its table, or nothing.

use studio_formats::tables::session::RowsEdit;
use tauri::State;

use crate::commands::tables::{EditResult, shown_at, state_of, with_edit};
use crate::error::CommandResult;
use crate::state::AppState;

/// Makes `parts` in table `table_id` as one undo step. `value`: the row the last `Add` part got (0 without one).
#[tauri::command]
pub fn table_edit_rows(
    state: State<'_, AppState>,
    table_id: u64,
    parts: Vec<RowsEdit>,
    seen: Option<u64>,
) -> CommandResult<EditResult> {
    with_edit(&state, table_id, |doc| {
        shown_at(doc, seen)?;
        let added = doc.session.edit_rows(&parts)?;
        Ok(EditResult {
            state: state_of(&doc.session),
            value: added.last().copied().unwrap_or(0),
            note: None,
        })
    })
}
