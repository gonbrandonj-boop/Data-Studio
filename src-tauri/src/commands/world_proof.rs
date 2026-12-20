//! The map tab's proof tools ([`studio_world`]): what moved, appeared or went away between two versions, camera spots,
//! and the "walked since edit" mark, which the Maps page shows too. Kept in the map's own folder (world_store.rs),
//! never in the client's or the server's files.

use serde::{Deserialize, Serialize};
use studio_formats::world::scene::{PLACEMENT_LISTS, World, WorldModel};
use studio_world::{Half, How, Mark, Moved, Spot, Spots, Store, Walked};
use tauri::AppHandle;

use crate::commands::world_store::{MapRef, capital, folder, now_ms, now_of, refuse, store_of};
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
    /// The placed models among the items, so the map can draw each in the colour of how it changed: one that went
    /// away as it stood before, the others as they stand after.
    ghosts: Vec<Ghost>,
}

/// A placed model among the items: which of them it is, its file in the client, and its placement as stored
/// (position, forward, up).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ghost {
    item: usize,
    file: String,
    placement: [f32; 9],
}

/// The most models given to be drawn; the others are still listed and marked where they stand or stood.
const MOST_GHOSTS: usize = 400;
/// The most bytes of a world file read from outside the map's history.
const MOST_WLD_BYTES: u64 = 256 << 20;

/// A world file from outside the map's history to compare with: one on disk, or map `number` of another open client.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Other {
    File { path: String },
    Client { archive_id: u64, number: u32 },
}

fn world_of(bytes: &[u8]) -> Option<World> {
    match studio_formats::legacy::world::read("map.wld", bytes, false) {
        Ok(o) => match o.value {
            WorldModel::World(w) => Some(w),
            _ => None,
        },
        Err(_) => None,
    }
}

/// The rows of `items` that place a model: one that went away as it stood in `before`, the others as they stand in
/// `after`.
fn ghosts(before: &World, after: &World, items: &[Moved]) -> Vec<Ghost> {
    let text = |name: &[u8]| studio_formats::file_name::decode_ansi(name);
    let mut out = Vec::new();
    for (item, m) in items.iter().enumerate() {
        let Some(row) = m.row else {
            continue;
        };
        let world = match m.how {
            How::Gone => before,
            _ => after,
        };
        let placed = match m.list.strip_prefix("placements ") {
            Some(k) => k.parse::<usize>().ok().and_then(|k| {
                let (list, info) = (world.placements.get(k)?, PLACEMENT_LISTS.get(k)?);
                let r = list.rows.get(row)?;
                let name = list.names.get(r.index as usize)?;
                Some((format!("{}\\{}", info.folder, text(name)), r.placement))
            }),
            None if m.list == "objects" => world
                .objects
                .get(row)
                .map(|o| (format!("Entity\\Object\\{}", text(&o.model)), o.placement)),
            None => None,
        };
        let Some((file, p)) = placed else {
            continue;
        };
        let v = [p.position, p.forward, p.up];
        let placement: Vec<f32> = v.iter().flat_map(|a| [a.x, a.y, a.z]).collect();
        if placement.iter().all(|n| n.is_finite()) {
            out.push(Ghost {
                item,
                file,
                placement: placement.try_into().unwrap_or([0.0; 9]),
            });
        }
        if out.len() >= MOST_GHOSTS {
            break;
        }
    }
    out
}

/// One half from `before` to `after`: what is not as it was, or why the two cannot be compared.
fn compared(half: Half, before: &[u8], after: &[u8]) -> Diffed {
    let mut diffed = Diffed {
        half,
        items: Vec::new(),
        more: 0,
        problem: None,
        ghosts: Vec::new(),
    };
    match (half.rows(before), half.rows(after)) {
        (Ok(b), Ok(a)) => {
            (diffed.items, diffed.more) = studio_world::moved(&b, &a);
            if half == Half::Client
                && let (Some(was), Some(is)) = (world_of(before), world_of(after))
            {
                diffed.ghosts = ghosts(&was, &is, &diffed.items);
            }
        }
        (Err(why), _) | (_, Err(why)) => {
            diffed.problem = Some(format!("{} cannot be compared: {why}", half.name()))
        }
    }
    diffed
}

/// The half's bytes at version `id`, or now; `None` when that version has no copy of it or the map has no such half.
fn bytes_at(
    state: &AppState,
    map: MapRef,
    store: &Store,
    entries: &[studio_world::Entry],
    half: Half,
    id: Option<u64>,
) -> CommandResult<Option<Vec<u8>>> {
    Ok(match id {
        Some(id) => match Store::sha_at(entries, id, half) {
            Some(sha) => Some(store.copy(half, &sha).map_err(refuse)?),
            None => None,
        },
        None => now_of(state, map, half, false)?,
    })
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
        let before = bytes_at(state, map, &store, &entries, half, Some(from))?;
        let after = bytes_at(state, map, &store, &entries, half, to)?;
        match (before, after) {
            (Some(before), Some(after)) => out.push(compared(half, &before, &after)),
            // The map has no such half.
            (None, None) => {}
            // One end has no copy of it: said, not passed over as "nothing is different".
            (before, _) => out.push(Diffed {
                half,
                items: Vec::new(),
                more: 0,
                problem: Some(format!(
                    "{} was not compared: {} holds no copy of it",
                    capital(half.name()),
                    match (before.is_none(), to) {
                        (true, _) => "the version compared from",
                        (false, Some(_)) => "the version compared to",
                        (false, None) => "the map as it is now",
                    }
                )),
                ghosts: Vec::new(),
            }),
        }
    }
    Ok(out)
}

/// What moved, appeared, went away or changed in the client's map from the world file `other`, which is not of this
/// map's history, to version `to` (none: the map now). Only the client's half: a world file is the client's.
#[tauri::command]
pub async fn world_diff_with(
    app: AppHandle,
    map: MapRef,
    other: Other,
    to: Option<u64>,
) -> CommandResult<Vec<Diffed>> {
    on_state(&app, move |state| diff_with(state, map, &other, to)).await
}

/// The bytes of the world file `other`: read whole, and refused when it is no file or too large to be one.
fn other_bytes(state: &AppState, other: &Other) -> CommandResult<Vec<u8>> {
    match other {
        Other::File { path } => {
            let meta = std::fs::metadata(path)
                .map_err(|e| refuse(format!("{path} cannot be read: {e}")))?;
            if !meta.is_file() {
                return Err(refuse(format!("{path} is not a file")));
            }
            if meta.len() > MOST_WLD_BYTES {
                return Err(refuse(format!(
                    "{path} is {} bytes: too large to be a world file",
                    meta.len()
                )));
            }
            std::fs::read(path).map_err(|e| refuse(format!("{path} cannot be read: {e}")))
        }
        Other::Client { archive_id, number } => {
            let archive = state.archive(*archive_id)?;
            let entry = crate::legacy::client_map::world_file(&archive.pack, *number)
                .ok_or_else(|| refuse(format!("That client has no world\\{number}.wld")))?;
            crate::legacy::route::bytes_now(state, *archive_id, entry)
        }
    }
}

/// [`world_diff_with`] on the app state.
pub(crate) fn diff_with(
    state: &AppState,
    map: MapRef,
    other: &Other,
    to: Option<u64>,
) -> CommandResult<Vec<Diffed>> {
    let before = other_bytes(state, other)?;
    let after = match to {
        Some(_) => {
            let (store, entries) = store_of(state, map)?;
            bytes_at(state, map, &store, &entries, Half::Client, to)?
        }
        None => now_of(state, map, Half::Client, false)?,
    };
    let after = after.ok_or_else(|| {
        refuse(match to {
            Some(_) => "That copy holds no client's map to compare with",
            None => "This map has no client's map open to compare with",
        })
    })?;
    Ok(vec![compared(Half::Client, &before, &after)])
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
