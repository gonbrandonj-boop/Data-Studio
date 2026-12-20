//! A map's edits that are not saved, kept on the disk as they are made ([`studio_world::Unsaved`]), so a studio that
//! stops before a Save does not take them with it: the tab keeps its client half's edits and asks for the server
//! half to be kept after each change, and the next time the map opens what is kept is offered: brought back, or
//! dropped. Kept in the map's own folder, never in the game's files.

use serde::Serialize;
use serde_json::Value;
use studio_world::{Change, ClientLeft, Half, Unsaved, unsaved_under};
use tauri::AppHandle;

use crate::commands::world_store::{
    BroughtBack, MapRef, folder, now_ms, put_server_bytes, refuse, server_now,
};
use crate::error::CommandResult;
use crate::legacy::places;
use crate::state::{AppState, on_state};

/// The server half that was kept: when, and what bringing it back changes in the server map as it is now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    at: u64,
    changes: Vec<Change>,
    more: usize,
}

/// What is kept of a map's unsaved edits. A half that is kept and does not read is its `problem`: it stays on the
/// disk until it is dropped.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Left {
    client: Option<ClientLeft>,
    client_problem: Option<String>,
    server: Option<ServerView>,
    server_problem: Option<String>,
}

fn unsaved_of(state: &AppState, map: MapRef) -> CommandResult<Unsaved> {
    Ok(Unsaved::new(folder(state, map)?))
}

/// What is kept of the map's unsaved edits. A server half that is the server map as it is now holds nothing to bring
/// back: it is not said. It stays kept: it is the open tab's own while that tab has edits, and goes with its Save.
#[tauri::command]
pub async fn world_unsaved(app: AppHandle, map: MapRef) -> CommandResult<Left> {
    on_state(&app, move |state| left(state, map)).await
}

/// [`world_unsaved`] on the app state.
pub(crate) fn left(state: &AppState, map: MapRef) -> CommandResult<Left> {
    let unsaved = unsaved_of(state, map)?;
    let mut out = Left::default();
    match unsaved.client() {
        Ok(left) => out.client = left,
        Err(why) => out.client_problem = Some(why),
    }
    match unsaved.server() {
        Ok(None) => {}
        Ok(Some((left, kept))) => match server_now(state, map.table_id, false) {
            // The client half's answer above still stands when the server map cannot be asked.
            Err(why) => out.server_problem = Some(why.message),
            Ok(now) if now.as_deref() == Some(kept.as_slice()) => {}
            Ok(now) => {
                let rows = |bytes: &[u8]| Half::Server.rows(bytes);
                let (changes, more) = match (now.as_deref().map(rows), rows(&kept)) {
                    (Some(Ok(now)), Ok(kept)) => studio_world::changes(&now, &kept),
                    _ => (Vec::new(), 0),
                };
                out.server = Some(ServerView {
                    at: left.at,
                    changes,
                    more,
                });
            }
        },
        Err(why) => out.server_problem = Some(why),
    }
    Ok(out)
}

/// Keeps the client half's edits as the tab holds them: `count` edits on the file `base`, `draft` the tab's own record
/// of them.
#[tauri::command]
pub async fn world_unsaved_keep_client(
    app: AppHandle,
    map: MapRef,
    base: String,
    count: u32,
    draft: Value,
) -> CommandResult<()> {
    on_state(&app, move |state| {
        let left = ClientLeft {
            at: now_ms().max(1),
            base,
            count,
            draft,
        };
        unsaved_of(state, map)?.keep_client(&left).map_err(refuse)
    })
    .await
}

/// Keeps the server half as its table holds it now, while it has edits that are not saved; with none, what was kept is
/// kept no longer. True when it is kept.
#[tauri::command]
pub async fn world_unsaved_keep_server(app: AppHandle, map: MapRef) -> CommandResult<bool> {
    on_state(&app, move |state| keep_server(state, map)).await
}

/// [`world_unsaved_keep_server`] on the app state.
pub(crate) fn keep_server(state: &AppState, map: MapRef) -> CommandResult<bool> {
    let unsaved = unsaved_of(state, map)?;
    // With `saved`, a table with edits gives nothing: that is how the two are told apart, in one look at the table.
    if server_now(state, map.table_id, true)?.is_some() {
        unsaved.drop_half(Half::Server).map_err(refuse)?;
        return Ok(false);
    }
    let Some(bytes) = server_now(state, map.table_id, false)? else {
        return Ok(false);
    };
    unsaved.keep_server(now_ms(), &bytes).map_err(refuse)?;
    Ok(true)
}

/// What is kept of `half` is kept no longer: the user dropped it, or the tab's edits were saved or all taken back.
#[tauri::command]
pub async fn world_unsaved_drop(app: AppHandle, map: MapRef, half: Half) -> CommandResult<()> {
    on_state(&app, move |state| {
        unsaved_of(state, map)?.drop_half(half).map_err(refuse)
    })
    .await
}

/// Brings the kept server half back: the server map as the tab held it, as an edit to save. Refused while the table
/// has edits that are not saved. What was kept stays kept: it is the tab's unsaved edits again.
#[tauri::command]
pub async fn world_unsaved_back_server(app: AppHandle, map: MapRef) -> CommandResult<BroughtBack> {
    on_state(&app, move |state| back_server(state, map)).await
}

/// [`world_unsaved_back_server`] on the app state.
pub(crate) fn back_server(state: &AppState, map: MapRef) -> CommandResult<BroughtBack> {
    let (_, bytes) = unsaved_of(state, map)?
        .server()
        .map_err(refuse)?
        .ok_or_else(|| refuse("No unsaved edits of the server map are kept any more"))?;
    put_server_bytes(state, map, &bytes)
}

/// The maps of the client open as `archive_id` that hold unsaved edits kept from an earlier run, by number.
#[tauri::command]
pub async fn world_unsaved_list(app: AppHandle, archive_id: u64) -> CommandResult<Vec<u32>> {
    on_state(&app, move |state| {
        let key = places::id_of(&state.archive(archive_id)?.canonical);
        let root = places::profile(state)?
            .join(crate::edition::NAME)
            .join("world")
            .join(key);
        Ok(unsaved_under(&root))
    })
    .await
}

#[cfg(test)]
#[path = "world_unsaved_tests.rs"]
mod tests;
