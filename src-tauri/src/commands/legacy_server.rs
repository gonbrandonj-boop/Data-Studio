//! The old server's `Data` folder linked to a client ([`crate::legacy::server`]): its files, and one
//! of its tables or maps made ready to open as a table file. Its texts open through the text editor's commands. Every
//! command runs off the window's thread.

use tauri::AppHandle;

use crate::error::CommandResult;
use crate::legacy::server::{self, ServerFiles};
use crate::state::on_state;

/// The files and folders of the server's folder linked to the client open as `id`.
#[tauri::command]
pub async fn legacy_server_files(app: AppHandle, id: u64) -> CommandResult<ServerFiles> {
    on_state(&app, move |state| server::files(state, id)).await
}

/// The server's table or map `path` (a full path) of the client open as `id`, to open as a table file: its path.
#[tauri::command]
pub async fn legacy_server_table(app: AppHandle, id: u64, path: String) -> CommandResult<String> {
    on_state(&app, move |state| server::table(state, id, &path)).await
}
