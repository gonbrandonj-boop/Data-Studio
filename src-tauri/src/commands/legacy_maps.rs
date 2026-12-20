//! An old client's world files in the map inspector's layers: a `.wld`, `.zon`, `.wtr`, `.mani` or
//! `.env` of an open client, read as the client reads it ([`legacy::world`]) and shown as the map inspector shows a
//! map ([`crate::commands::maps::view_of`]), but read only and without a table session: no findings, no edits,
//! no NPC or portal names from a project's tables. Nothing here writes.

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::legacy::world::{self, Opened};
use studio_formats::legacy::world_write::portals_own;
use studio_formats::tables::text::CodePage;
use studio_formats::world::scene::{
    PLACEMENT_LISTS, TERRAIN_CELL, World, WorldModel, height_to_y, scene_of_entry,
};
use tauri::AppHandle;
use tauri::ipc::Response;

use crate::commands::map_view::{
    ENV_TEXT, MapTerrainInfo, MapView, WATER_TEXT, WORLD_TEXT, bounds_of, text_fields,
};
use crate::commands::models::read_bytes;
use crate::error::{CommandError, CommandResult};
use crate::legacy::text::page_of;
use crate::state::AppState;

/// An old client's world file as read: the map inspector's view of it, in words how it was read, and what the reading
/// noted (the other episode's rule read it, when its own did not).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyMap {
    pub title: String,
    pub view: MapView,
    pub layout: String,
    pub notes: Vec<String>,
    /// Why the file is shown and not edited (`world::Opened::read_only`): the Edit view is not offered for it.
    pub read_only: Option<String>,
    /// The SHA-256 of the bytes read, as `map_edit` names the file its edits begin on (`base`).
    pub sha256: String,
}

/// Opens entry `entry` of the open client `archive_id`, a world file, in the map inspector's layers.
#[tauri::command]
pub async fn legacy_map_open(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<LegacyMap> {
    crate::state::on_state(&app, move |state| open_map(state, archive_id, entry)).await
}

/// The height grid of entry `entry`, a field, as `map_terrain` gives one: u32 side, u32 extent, f32 heights,
/// u8 materials, padded to 4 bytes. Empty for anything else.
#[tauri::command]
pub async fn legacy_map_terrain(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Response> {
    let bytes = crate::state::on_state(&app, move |state| {
        let (_, opened, ..) = read_entry(state, archive_id, entry)?;
        Ok(match &opened.value {
            WorldModel::World(w) => terrain_bytes(w),
            _ => Vec::new(),
        })
    })
    .await?;
    Ok(Response::new(bytes))
}

/// Reads entry `entry` of `archive_id` (its staged replacement when it has one) by the reader its name gives, a `.wld`
/// by its client's environment rule first: Episode 8's for a version-1 index; with the code page of the
/// client's texts, the SHA-256 of the bytes read, and the bytes.
pub(crate) fn read_entry(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<(String, Opened, CodePage, String, Vec<u8>)> {
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    let bytes = read_bytes(&archive, entry, state.staged_replacement(archive_id, entry))?;
    // A map is known by its signature whatever it is named; any other world file by its name.
    if world::kind_by(&title, &bytes).is_none() {
        return Err(CommandError::new(
            "unsupported",
            format!(
                "{title} is not a world file the client reads: .wld, .zon, .wtr, .mani or .env"
            ),
        ));
    }
    let episode8 = archive.pack.client().index().version == 1;
    let opened = world::read(&title, &bytes, episode8)?;
    let sha = hex::encode(sha256(&bytes));
    Ok((title, opened, page_of(state, &archive), sha, bytes))
}

/// [`legacy_map_open`] on the app state.
pub(crate) fn open_map(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<LegacyMap> {
    let (title, mut opened, page, sha256, bytes) = read_entry(state, archive_id, entry)?;
    let kind = opened.value.kind();
    let mut view = MapView {
        table_id: 0,
        kind,
        scene: scene_of_entry(&title),
        value: None,
        issues: Vec::new(),
        terrain: None,
        placement_lists: Vec::new(),
        bounds: None,
        code_page: page.label().to_owned(),
        npc_names: Vec::new(),
        portal_map_names: Vec::new(),
    };
    // As `maps::view_of` builds a map's value: byte texts in the client's code page, the grid sent apart.
    let value = match opened.value {
        WorldModel::World(mut w) => {
            view.terrain = terrain_info(&w);
            view.bounds = bounds_of(&w);
            view.placement_lists = PLACEMENT_LISTS.to_vec();
            view.npc_names = vec![None; w.npcs.len()];
            view.portal_map_names = vec![None; w.portals.len()];
            w.heights = Vec::new();
            w.materials = Vec::new();
            let mut v = serde_json::to_value(&w)?;
            if let Some(map) = v.as_object_mut() {
                map.remove("heights");
                map.remove("materials");
            }
            text_fields(&mut v, WORLD_TEXT, page)?;
            if !portals_as_the_game_reads(&mut v, &bytes, opened.episode8) {
                opened.notes.push(PORTALS_UNREAD.to_owned());
            }
            v
        }
        WorldModel::WaterLayout(x) => {
            let mut v = serde_json::to_value(&x)?;
            text_fields(&mut v, WATER_TEXT, page)?;
            v
        }
        WorldModel::EnvironmentPhases(x) => {
            let mut v = serde_json::to_value(&x)?;
            text_fields(&mut v, ENV_TEXT, page)?;
            v
        }
        WorldModel::TacticsZones(x) => serde_json::to_value(&x)?,
        WorldModel::ManiMotion(x) => serde_json::to_value(&x)?,
    };
    view.value = Some(value);
    Ok(LegacyMap {
        title,
        view,
        layout: opened.layout,
        notes: opened.notes,
        read_only: opened.read_only,
        sha256,
    })
}

/// Puts each portal's own faction, levels and 32-bit map, which the game reads (`world_write/layout.rs` `PORTAL`), in the
/// place of the world's split of the map (`destination_map` its low byte, `faction` the two above it), by the rule
/// `episode8` the map was read by. `false`, and nothing changed, when they are not one for each portal.
fn portals_as_the_game_reads(value: &mut serde_json::Value, bytes: &[u8], episode8: bool) -> bool {
    let Some(rows) = (value.get_mut("portals")).and_then(serde_json::Value::as_array_mut) else {
        return false;
    };
    let own = portals_own(bytes, episode8).unwrap_or_default();
    if own.len() != rows.len() {
        return false;
    }
    for (row, (own, map)) in rows.iter_mut().zip(own) {
        if let Some(row) = row.as_object_mut() {
            row.insert("destinationMap".into(), map.into());
            row.insert("faction".into(), own.faction.into());
            row.insert("minLevel".into(), own.min_level.into());
            row.insert("maxLevel".into(), own.max_level.into());
        }
    }
    true
}

/// Said when a map's portals are shown without [`portals_as_the_game_reads`].
const PORTALS_UNREAD: &str = "The studio cannot read the faction, levels and map of this map's portals: what is shown \
                              of them can be wrong.";

/// A field's grid in the terms `map_view` gives (`maps::view_of`).
fn terrain_info(w: &World) -> Option<MapTerrainInfo> {
    let t = w.terrain()?;
    let min = t.heights.iter().copied().min().unwrap_or(0);
    let max = t.heights.iter().copied().max().unwrap_or(0);
    Some(MapTerrainInfo {
        extent: t.extent,
        side: t.side,
        cell: TERRAIN_CELL,
        min_y: height_to_y(min),
        max_y: height_to_y(max),
        patches: t.patches(),
    })
}

/// The grid as `maps::terrain_bytes` lays it out, from a world already read.
fn terrain_bytes(w: &World) -> Vec<u8> {
    let Some(t) = w.terrain() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(8 + t.heights.len() * 5 + 3);
    out.extend_from_slice(&t.side.to_le_bytes());
    out.extend_from_slice(&t.extent.to_le_bytes());
    for y in t.heights_y() {
        out.extend_from_slice(&y.to_le_bytes());
    }
    out.extend_from_slice(t.materials);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    out
}

#[cfg(test)]
mod tests;
