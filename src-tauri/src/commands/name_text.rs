//! Enchant material names in item descriptions: what it would do, and the change.

use studio_formats::tables::Step;
use studio_formats::tables::session::NamePlan;
use tauri::AppHandle;

use crate::commands::tables::{EditResult, Named, Seen, rows_still, state_of, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};

#[tauri::command]
pub async fn table_name_in_text_plan(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    rows: Vec<usize>,
    pattern: String,
) -> CommandResult<NamePlan> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| match &doc.older {
            Some(why) => Err(CommandError::new("invalid_input", why.clone())),
            None => Ok(doc.session.name_in_text_plan(&list, &rows, &pattern)?),
        })
    })
    .await
}

/// A description typed in the record editor's draft, with the name at its end; writes nothing.
#[tauri::command]
pub async fn table_name_in_draft(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    material: u64,
    text: String,
    pattern: String,
) -> CommandResult<String> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            let session = &doc.session;
            Ok(session.name_in_draft(&list, material, &text, &pattern)?)
        })
    })
    .await
}

#[tauri::command]
pub async fn table_name_in_text(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    rows: Vec<usize>,
    pattern: String,
    seen: Seen,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        with_edit(state, table_id, |doc| {
            // `rows` are places in the list, as the page read them (`tables::rows_still`).
            rows_still(doc, Some(&seen), Named::Rows)?;
            let value = doc.session.name_in_text(&list, &rows, &pattern)?;
            Ok(EditResult {
                state: state_of(&doc.session),
                value,
                note: None,
            })
        })
    })
    .await
}
