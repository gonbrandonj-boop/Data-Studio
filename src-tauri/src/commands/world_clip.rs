//! What was copied last on a map's page ([`studio_world::Clips`]), kept in the studio's own world folder so a paste
//! works on another map and after the studio starts again. Nothing here writes the client's or the server's files.

use serde_json::Value;
use studio_world::{Clip, Clips};
use tauri::AppHandle;

use crate::commands::world_store::{now_ms, refuse};
use crate::error::CommandResult;
use crate::legacy::places;
use crate::state::{AppState, on_state};

/// The studio's world folder, where every client's and map's own folders are.
pub(crate) fn clips_of(state: &AppState) -> CommandResult<Clips> {
    let world = places::profile(state)?
        .join(crate::edition::NAME)
        .join("world");
    Ok(Clips::new(world))
}

/// The copy kept; `None` when nothing was copied yet.
#[tauri::command]
pub async fn world_clip(app: AppHandle) -> CommandResult<Option<Clip>> {
    on_state(&app, move |state| clips_of(state)?.get().map_err(refuse)).await
}

/// Keeps `rows`, copied on the map `from` names, as what was copied last.
#[tauri::command]
pub async fn world_clip_set(
    app: AppHandle,
    from: String,
    rows: Value,
    left: Vec<String>,
) -> CommandResult<Clip> {
    on_state(&app, move |state| {
        (clips_of(state)?)
            .set(&from, rows, left, now_ms())
            .map_err(refuse)
    })
    .await
}
