//! The exact format of an old client's file, for the Inspector ([`crate::legacy::exact`]). It runs
//! off the window's thread: a table is read whole to be named.

use tauri::AppHandle;

use crate::error::CommandResult;
use crate::legacy::exact::{self, Exact};
use crate::legacy::text::TextAt;
use crate::state::on_state;

/// The exact format of the file `at` of the client open as `id`; `None` for a kind no reader names.
#[tauri::command]
pub async fn legacy_exact_format(
    app: AppHandle,
    id: u64,
    at: TextAt,
) -> CommandResult<Option<Exact>> {
    on_state(&app, move |state| exact::exact(state, id, &at)).await
}
