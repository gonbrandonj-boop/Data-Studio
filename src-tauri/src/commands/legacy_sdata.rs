//! The SData tool as a command: one `.SData` file encrypted or decrypted into a new file beside
//! it. No project is needed.

use std::path::PathBuf;

use tauri::AppHandle;

use crate::error::CommandResult;
use crate::legacy::sdata_tool::{self, Way, Written};

/// Encrypts or decrypts the `.SData` file `path` into `<name>.encrypted.SData` or `<name>.decrypted.SData` beside it.
#[tauri::command]
pub async fn legacy_sdata(app: AppHandle, path: PathBuf, way: Way) -> CommandResult<Written> {
    crate::state::on_state(&app, move |state| sdata_tool::run(state, &path, way)).await
}
