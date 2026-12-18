//! Where an old client's server map finds its ground in the 3D view.

use tauri::AppHandle;

use crate::error::CommandResult;

/// The entry of the old client `archive_id`'s `world\<number>.wld`, the ground of its map `number`
/// ([`crate::legacy::client_map::world_file`]); `None` without one.
#[tauri::command]
pub async fn legacy_map_world(
    app: AppHandle,
    archive_id: u64,
    number: u32,
) -> CommandResult<Option<usize>> {
    crate::state::on_state(&app, move |state| {
        let archive = state.archive(archive_id)?;
        Ok(crate::legacy::client_map::world_file(&archive.pack, number))
    })
    .await
}

/// The files of map `number` of the old client `archive_id`: the linked server's map first, then the client's own
/// `.svmap`, and its `world\<number>.wld` ([`crate::legacy::map_sources::sources`]).
#[tauri::command]
pub async fn legacy_map_sources(
    app: AppHandle,
    archive_id: u64,
    number: u32,
) -> CommandResult<crate::legacy::map_sources::MapSources> {
    crate::state::on_state(&app, move |state| {
        crate::legacy::map_sources::sources(state, archive_id, number)
    })
    .await
}

/// Every map of the old client `archive_id` and of its linked server, each with its name and files
/// ([`crate::legacy::map_sources::list`]).
#[tauri::command]
pub async fn legacy_map_list(
    app: AppHandle,
    archive_id: u64,
) -> CommandResult<Vec<crate::legacy::map_sources::MapRow>> {
    crate::state::on_state(&app, move |state| {
        crate::legacy::map_sources::list(state, archive_id)
    })
    .await
}
