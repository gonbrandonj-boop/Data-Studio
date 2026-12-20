//! A dungeon's floors for the map's 3D view: the triangles of an old client's `.DG` that a thing can stand on, its
//! storeys, and its small map ([`studio_formats::legacy::dungeon_write::Floors`]). Only read: the `.DG` is the file as
//! it is now ([`bytes_now`]: its change list's copy when it has one) and nothing here writes it. A map's placed things
//! are rows of its `.wld`; putting one on a floor changes that file alone.

use std::path::Path;

use serde::Serialize;
use studio_formats::legacy::dungeon_write::{Counts, Doc, FloorSource, Floors, Level};
use tauri::AppHandle;
use tauri::ipc::Response;

use super::changes::refuse;
use super::map_edit::bad;
use super::map_edit_dungeon::dungeon_at;
use crate::error::CommandResult;
use crate::state::AppState;

/// What goes with the triangles: said first in the answer, as JSON.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    title: String,
    source: FloorSource,
    triangles: usize,
    levels: Vec<Level>,
    counts: Counts,
    bounds: Option<([f32; 3], [f32; 3])>,
}

fn floors_of(
    state: &AppState,
    id: u64,
    entry: usize,
    source: Option<FloorSource>,
) -> CommandResult<(String, Floors)> {
    let (title, bytes) = dungeon_at(state, id, entry, None)?;
    Ok((title, Doc::parse(&bytes).map_err(bad)?.floors(source)))
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

/// The answer's bytes: u32 the JSON's length, the JSON ([`Head`]) padded to 4 bytes, nine f32 a triangle (three
/// corners), then a byte a triangle (its [`studio_formats::legacy::dungeon_write::Kind`]).
pub(crate) fn floors_bytes(
    state: &AppState,
    id: u64,
    entry: usize,
    source: Option<FloorSource>,
) -> CommandResult<Vec<u8>> {
    let (title, floors) = floors_of(state, id, entry, source)?;
    let head = serde_json::to_vec(&Head {
        title,
        source: floors.source,
        triangles: floors.triangles.len(),
        levels: floors.levels.clone(),
        counts: floors.counts,
        bounds: floors.bounds,
    })
    .map_err(|e| refuse(format!("The dungeon's floors could not be said: {e}")))?;
    let mut out = Vec::with_capacity(8 + head.len() + floors.triangles.len() * 37);
    out.extend_from_slice(&(head.len() as u32).to_le_bytes());
    out.extend_from_slice(&head);
    pad(&mut out);
    for v in floors.triangles.iter().flatten().flatten() {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend(floors.kinds.iter().map(|k| *k as u8));
    Ok(out)
}

/// A band of heights as asked: both numbers, the first below the second.
fn band(from: f32, to: f32) -> CommandResult<()> {
    if from.is_finite() && to.is_finite() && from < to {
        Ok(())
    } else {
        Err(refuse(format!(
            "A small map shows the floors between two heights, the first below the second: {from} to {to} is no band"
        )))
    }
}

/// The small map's bytes: u32 side, f32 x, f32 z, f32 size, then `side` by `side` RGBA.
pub(crate) fn minimap_bytes(
    state: &AppState,
    id: u64,
    entry: usize,
    source: Option<FloorSource>,
    (from, to, side): (f32, f32, u32),
) -> CommandResult<Vec<u8>> {
    band(from, to)?;
    let map = floors_of(state, id, entry, source)?
        .1
        .minimap(from, to, side);
    let mut out = Vec::with_capacity(16 + map.rgba.len());
    out.extend_from_slice(&map.side.to_le_bytes());
    for v in [map.x, map.z, map.size] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&map.rgba);
    Ok(out)
}

/// The small map of the band as a PNG at `path`, written whole or not at all; the bytes written.
pub(crate) fn minimap_save(
    state: &AppState,
    id: u64,
    entry: usize,
    source: Option<FloorSource>,
    (from, to, side): (f32, f32, u32),
    path: &Path,
) -> CommandResult<usize> {
    band(from, to)?;
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err(refuse(
            "The small map is saved as a .png file: nothing was written",
        ));
    }
    if !path.is_absolute() {
        return Err(refuse(
            "The small map is saved where the save dialog says, by its whole path: nothing was written",
        ));
    }
    crate::legacy::import::refuse_key(path)?;
    let map = floors_of(state, id, entry, source)?
        .1
        .minimap(from, to, side);
    if map.rgba.iter().skip(3).step_by(4).all(|&alpha| alpha == 0) {
        return Err(refuse(format!(
            "No floor lies between the heights {from} and {to}: nothing was written"
        )));
    }
    let png =
        studio_formats::texture::codec::encode_png(map.side, map.side, &map.rgba).map_err(bad)?;
    crate::commands::working::write_atomic(path, &png)?;
    Ok(png.len())
}

/// The floors of the dungeon at `entry` of the open client `archive_id`, read from `source` (none: its collision where
/// any of it can be stood on, else what it draws): [`floors_bytes`].
#[tauri::command]
pub async fn legacy_dungeon_floors(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    source: Option<FloorSource>,
) -> CommandResult<Response> {
    let bytes = crate::state::on_state(&app, move |state| {
        floors_bytes(state, archive_id, entry, source)
    })
    .await?;
    Ok(Response::new(bytes))
}

/// The small map of the floors between the heights `from` and `to`: [`minimap_bytes`].
#[tauri::command]
pub async fn legacy_dungeon_minimap(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    source: Option<FloorSource>,
    from: f32,
    to: f32,
    side: u32,
) -> CommandResult<Response> {
    let bytes = crate::state::on_state(&app, move |state| {
        minimap_bytes(state, archive_id, entry, source, (from, to, side))
    })
    .await?;
    Ok(Response::new(bytes))
}

/// The small map saved as a PNG at the path the save dialog chose: [`minimap_save`].
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_dungeon_minimap_save(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    source: Option<FloorSource>,
    from: f32,
    to: f32,
    side: u32,
    path: String,
) -> CommandResult<usize> {
    crate::state::on_state(&app, move |state| {
        minimap_save(
            state,
            archive_id,
            entry,
            source,
            (from, to, side),
            Path::new(&path),
        )
    })
    .await
}

#[cfg(test)]
#[path = "map_edit_dungeon_floor_tests.rs"]
mod tests;
