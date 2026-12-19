//! The dungeon builder's unsaved edits, kept on disk by the client and the `.DG` ([`studio_world::Drafts`]) in
//! `%LOCALAPPDATA%\Data Studio\world\<client>\dungeon`, beside the client's map history and notes; never in the
//! client's files.

use serde_json::Value;
use studio_world::{Draft, DraftPut, Drafts};
use tauri::AppHandle;

use super::places;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

fn drafts_of(state: &AppState, archive_id: u64) -> CommandResult<Drafts> {
    let key = places::id_of(&state.archive(archive_id)?.canonical);
    let profile = places::profile(state)?;
    Ok(Drafts::new(
        profile.join(crate::edition::NAME).join("world").join(key),
    ))
}

fn io(words: String) -> CommandError {
    CommandError::new("io", words)
}

/// The kept edits of dungeon `name` of the open client `archive_id`.
#[tauri::command]
pub async fn legacy_dungeon_draft(
    app: AppHandle,
    archive_id: u64,
    name: String,
) -> CommandResult<Draft> {
    crate::state::on_state(&app, move |state| {
        drafts_of(state, archive_id)?.get(&name).map_err(io)
    })
    .await
}

/// Keeps `draft` (`None`: no edits) for dungeon `name` when the kept one is still `revision`; else the kept one is
/// given back, not overwritten.
#[tauri::command]
pub async fn legacy_dungeon_draft_put(
    app: AppHandle,
    archive_id: u64,
    name: String,
    revision: u64,
    draft: Option<Value>,
) -> CommandResult<DraftPut> {
    crate::state::on_state(&app, move |state| {
        drafts_of(state, archive_id)?
            .put(&name, revision, draft)
            .map_err(io)
    })
    .await
}
