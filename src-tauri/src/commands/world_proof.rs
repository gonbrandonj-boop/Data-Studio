//! The map tab's proof tools ([`studio_world`]): what moved, appeared or went away between two versions, camera spots,
//! and the "walked since edit" mark, which the Maps page shows too. Kept in the map's own folder (world_store.rs),
//! never in the client's or the server's files.

use serde::Serialize;
use studio_world::{Half, Mark, Moved, Spot, Spots, Store, Walked};
use tauri::AppHandle;

use crate::commands::world_store::{MapRef, folder, now_ms, now_of, refuse, store_of};
use crate::error::CommandResult;
use crate::legacy::places;
use crate::state::{AppState, on_state};

/// One half compared: what is not as it was, or why it could not be compared.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diffed {
    half: Half,
    items: Vec<Moved>,
    more: usize,
    problem: Option<String>,
}

/// The half's rows at version `id`, or now; `None` when that version has no copy of it or the map has no such half.
fn rows_at(
    state: &AppState,
    map: MapRef,
    store: &Store,
    entries: &[studio_world::Entry],
    half: Half,
    id: Option<u64>,
) -> CommandResult<Option<Result<Vec<studio_world::List>, String>>> {
    let bytes = match id {
        Some(id) => match Store::sha_at(entries, id, half) {
            Some(sha) => Some(store.copy(half, &sha).map_err(refuse)?),
            None => None,
        },
        None => now_of(state, map, half, false)?,
    };
    Ok(bytes.map(|b| half.rows(&b)))
}

/// What moved, appeared, went away or changed in each half from version `from` to version `to` (none: the map now,
/// with the server map's edits not saved).
#[tauri::command]
pub async fn world_diff(
    app: AppHandle,
    map: MapRef,
    from: u64,
    to: Option<u64>,
) -> CommandResult<Vec<Diffed>> {
    on_state(&app, move |state| diff(state, map, from, to)).await
}

/// [`world_diff`] on the app state.
pub(crate) fn diff(
    state: &AppState,
    map: MapRef,
    from: u64,
    to: Option<u64>,
) -> CommandResult<Vec<Diffed>> {
    let (store, entries) = store_of(state, map)?;
    let mut out = Vec::new();
    for half in Half::BOTH {
        let before = rows_at(state, map, &store, &entries, half, Some(from))?;
        let after = rows_at(state, map, &store, &entries, half, to)?;
        let (Some(before), Some(after)) = (before, after) else {
            continue;
        };
        let mut diffed = Diffed {
            half,
            items: Vec::new(),
            more: 0,
            problem: None,
        };
        match (before, after) {
            (Ok(b), Ok(a)) => (diffed.items, diffed.more) = studio_world::moved(&b, &a),
            (Err(why), _) | (_, Err(why)) => {
                diffed.problem = Some(format!("{} cannot be compared: {why}", half.name()))
            }
        }
        out.push(diffed);
    }
    Ok(out)
}

fn spots_of(state: &AppState, map: MapRef) -> CommandResult<Spots> {
    Ok(Spots::new(folder(state, map)?))
}

/// The map's camera spots, in the order they were added.
#[tauri::command]
pub async fn world_spots(app: AppHandle, map: MapRef) -> CommandResult<Vec<Spot>> {
    on_state(&app, move |state| {
        spots_of(state, map)?.list().map_err(refuse)
    })
    .await
}

/// Keeps the camera's view as spot `name`.
#[tauri::command]
pub async fn world_spot_add(
    app: AppHandle,
    map: MapRef,
    name: String,
    at: [f32; 3],
    turn: [f32; 4],
) -> CommandResult<Vec<Spot>> {
    on_state(&app, move |state| {
        spots_of(state, map)?.add(&name, at, turn).map_err(refuse)
    })
    .await
}

/// Takes spot `id` out.
#[tauri::command]
pub async fn world_spot_remove(app: AppHandle, map: MapRef, id: u64) -> CommandResult<Vec<Spot>> {
    on_state(&app, move |state| {
        spots_of(state, map)?.remove(id).map_err(refuse)
    })
    .await
}

/// The map's walked mark.
#[tauri::command]
pub async fn world_walked(app: AppHandle, map: MapRef) -> CommandResult<Mark> {
    on_state(&app, move |state| {
        Walked::new(folder(state, map)?).mark().map_err(refuse)
    })
    .await
}

/// "I walked it": the map is walked now.
#[tauri::command]
pub async fn world_walked_now(app: AppHandle, map: MapRef) -> CommandResult<Mark> {
    on_state(&app, move |state| {
        Walked::new(folder(state, map)?)
            .walked(now_ms())
            .map_err(refuse)
    })
    .await
}

/// One map's mark on the Maps page; `problem` when it cannot be read.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalkedRow {
    number: u32,
    mark: Option<Mark>,
    problem: Option<String>,
}

/// The walked mark of each map of the client open as `archive_id` that has one.
#[tauri::command]
pub async fn world_walked_list(app: AppHandle, archive_id: u64) -> CommandResult<Vec<WalkedRow>> {
    on_state(&app, move |state| {
        let key = places::id_of(&state.archive(archive_id)?.canonical);
        let root = places::profile(state)?
            .join(crate::edition::NAME)
            .join("world")
            .join(key);
        Ok(studio_world::marks_under(&root)
            .into_iter()
            .map(|(number, mark)| match mark {
                Ok(m) => WalkedRow {
                    number,
                    mark: Some(m),
                    problem: None,
                },
                Err(why) => WalkedRow {
                    number,
                    mark: None,
                    problem: Some(why),
                },
            })
            .collect())
    })
    .await
}

#[cfg(test)]
#[path = "world_proof_tests.rs"]
mod tests;
