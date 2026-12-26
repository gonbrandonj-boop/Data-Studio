//! "Put a template here…": a kept row ([`Template`]) written over an item of its type, which the user chose in the
//! grid ([`Session::template_over`]). The official clients fill nearly every item type, so there a template has no
//! free id to become a new row of. What would change is read first ([`table_template_over_preview`]); the write is
//! one undo step. Both go by the door of an edit, and name the row as the page saw it (`seen`).

use studio_formats::tables::Step;
use studio_formats::tables::session::{ClonePreview, Session, Template};
use tauri::AppHandle;

use super::tables::{EditResult, Named, Seen, older_items, rows_still, state_of, with_edit};
use crate::error::CommandResult;
use crate::state::AppState;

/// The row written over: its place in the list, and the key it had when the page showed it.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct Over {
    pub row: usize,
    pub key: u64,
}

/// Every value of the row that the template would change, before and after. Nothing is changed.
#[tauri::command]
pub async fn table_template_over_preview(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    template: Template,
    over: Over,
    name: String,
    seen: Seen,
) -> CommandResult<ClonePreview> {
    crate::state::on_state(&app, move |state| {
        preview(state, table_id, &list, &template, over, &name, &seen)
    })
    .await
}

/// [`table_template_over_preview`] on the app state.
pub(crate) fn preview(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    template: &Template,
    over: Over,
    name: &str,
    seen: &Seen,
) -> CommandResult<ClonePreview> {
    with_edit(state, table_id, |doc| {
        rows_still(doc, Some(seen), Named::Rows)?;
        let kept = (template, older_items(doc));
        let s: &mut Session = &mut doc.session;
        Ok(s.template_over_preview(list, kept, (over.row, over.key), name)?)
    })
}

/// Writes the template over the row as one undo step; the row's place in `value`.
#[tauri::command]
pub async fn table_template_over(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    template: Template,
    over: Over,
    name: String,
    seen: Seen,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        write(state, table_id, &list, &template, over, &name, &seen)
    })
    .await
}

/// [`table_template_over`] on the app state.
pub(crate) fn write(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    template: &Template,
    over: Over,
    name: &str,
    seen: &Seen,
) -> CommandResult<EditResult> {
    with_edit(state, table_id, |doc| {
        rows_still(doc, Some(seen), Named::Rows)?;
        let kept = (template, older_items(doc));
        (doc.session).template_over(list, kept, over.row, over.key, name)?;
        Ok(EditResult {
            state: state_of(&doc.session),
            value: over.row,
            note: None,
        })
    })
}
