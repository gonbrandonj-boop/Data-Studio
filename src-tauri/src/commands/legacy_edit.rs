//! The edit commands of an old client opened directly: import files or a folder, replace,
//! rename, delete and create a folder, each kept at once in the client's change list ([`crate::legacy::changes`]);
//! Undo; and the save ([`crate::legacy::save`]). Every change names its files and folders as the view the user saw
//! numbered them, and `seen` is that view's index: a change from a view of another index is refused. Every command runs
//! off the window's thread.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::error::CommandResult;
use crate::game_view::service::Service;
use crate::legacy::changes::{self, ClientChanges, Target};
use crate::legacy::import::{self, ImportPlan};
use crate::legacy::save::SaveOutcome;
use crate::state::on_state;

/// The change list of the client open as `id`, with what an ended save left beside it.
#[tauri::command]
pub async fn legacy_changes(app: AppHandle, id: u64) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| changes::view(state, id)).await
}

/// The files of the client open as `id` that its change list names; `None`: the list could not be read, so how a
/// file stands is not known. Reads only.
#[tauri::command]
pub async fn legacy_listed_entries(
    app: AppHandle,
    id: u64,
) -> CommandResult<Option<changes::ListedEntries>> {
    on_state(&app, move |state| Ok(changes::listed_entries(state, id))).await
}

/// What importing `paths` (files and folders) into folder `folder` would do: nothing is copied or kept.
#[tauri::command]
pub async fn legacy_import_plan(
    app: AppHandle,
    id: u64,
    seen: String,
    folder: usize,
    paths: Vec<PathBuf>,
) -> CommandResult<ImportPlan> {
    on_state(&app, move |state| {
        import::import_plan(state, id, &seen, folder, &paths)
    })
    .await
}

/// Imports `paths` into folder `folder`, but the files in `skip`: each copied into the client's place and kept. `token`
/// is the plan the user saw: an import of anything else is refused.
#[tauri::command]
pub async fn legacy_import(
    app: AppHandle,
    id: u64,
    seen: String,
    folder: usize,
    paths: Vec<PathBuf>,
    skip: Vec<PathBuf>,
    token: Option<String>,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        import::import(state, id, &seen, folder, &paths, &skip, token.as_deref())
    })
    .await
}

/// Replaces file `entry` with the file `file`, copied into the client's place.
#[tauri::command]
pub async fn legacy_replace(
    app: AppHandle,
    id: u64,
    seen: String,
    entry: usize,
    file: PathBuf,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        import::replace(state, id, &seen, entry, &file)
    })
    .await
}

/// Renames a file or a folder.
#[tauri::command]
pub async fn legacy_rename(
    app: AppHandle,
    id: u64,
    seen: String,
    target: Target,
    name: String,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        changes::rename(state, id, &seen, target, &name)
    })
    .await
}

/// Deletes files and folders.
#[tauri::command]
pub async fn legacy_delete(
    app: AppHandle,
    id: u64,
    seen: String,
    files: Vec<usize>,
    folders: Vec<usize>,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        changes::delete(state, id, &seen, &files, &folders)
    })
    .await
}

/// Creates the empty folder `name` in folder `folder`.
#[tauri::command]
pub async fn legacy_create_folder(
    app: AppHandle,
    id: u64,
    seen: String,
    folder: usize,
    name: String,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        changes::create_folder(state, id, &seen, folder, &name)
    })
    .await
}

/// Takes change `change` out of the list.
#[tauri::command]
pub async fn legacy_undo(
    app: AppHandle,
    id: u64,
    change: u64,
    // What the Undo of a paired change takes back, asked first.
    paired: Option<crate::legacy::pairs_undo::PairedUndo>,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        changes::undo_as(state, id, change, paired)
    })
    .await
}

/// Saves the list into the client; `at` is the local date and time that names the index kept beside data.sah. A game
/// view tool that holds the client is stopped first.
#[tauri::command]
pub async fn legacy_save(
    app: AppHandle,
    id: u64,
    seen: String,
    at: String,
) -> CommandResult<SaveOutcome> {
    let view = app.clone();
    on_state(&app, move |state| {
        crate::game_view::save_client(state, &view.state::<Service>(), id, &seen, &at)
    })
    .await
}
