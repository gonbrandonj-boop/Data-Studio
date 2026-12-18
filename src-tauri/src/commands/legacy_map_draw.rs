//! What the studio view of an old client's map draws besides its heights: each terrain slot's texture, the entries of
//! the models its placements name, and the models of the monsters and NPCs a server map puts on it. All read from the
//! open client as the game finds them; a file that is missing or does not read is listed, never fatal. Nothing here
//! writes.

use std::collections::HashMap;

use serde::Serialize;
use studio_formats::file_name::{basename, fold};
use studio_formats::legacy::looks::{self, Part};
use studio_formats::model::texture_ref::original_dds_name;
use studio_formats::tables::labels::{Target, read_rows};
use studio_formats::tables::{Step, rules_for};
use studio_formats::texture::codec::decode_level;
use studio_formats::texture::ktx2::level_size;
use studio_formats::world::scene::WorldModel;
use tauri::AppHandle;
use tauri::ipc::Response;

use crate::commands::legacy_maps::read_entry;
use crate::commands::legacy_models::find;
use crate::commands::legacy_stage::{client_table, resolve};
use crate::commands::models::read_bytes;
use crate::commands::textures::load;
use crate::error::CommandResult;
use crate::legacy::map_names::naming;
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, OpenArchive, on_state};

/// The largest side of a ground texture sent: a smaller level of its chain is taken, so the transfer stays small.
pub(crate) const GROUND_SIDE: u32 = 256;
/// The game's repeat for a layer that names none (`TerrainLayer.tile_size` 0).
const DEFAULT_TILE: f32 = 8.0;
/// The most slots, paths or creatures one call takes.
const MOST_ASKED: usize = 1 << 16;

/// Each terrain slot of entry `entry` (a field's `.wld`) with its texture: u32 slots, then for each f32 tile (world
/// units per repeat), u32 width, u32 height (0 and 0: no texture) and the RGBA; then, as UTF-8, one line per texture
/// not drawn and why.
#[tauri::command]
pub async fn legacy_map_ground_textures(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Response> {
    on_state(&app, move |state| ground_textures(state, archive_id, entry))
        .await
        .map(Response::new)
}

/// The entries of the client `archive_id` the game reads as `paths` (any case, under a root `data` too, a file its
/// change list renames by its new name): null for one it does not have.
#[tauri::command]
pub async fn legacy_map_files(
    app: AppHandle,
    archive_id: u64,
    paths: Vec<String>,
) -> CommandResult<Vec<Option<usize>>> {
    on_state(&app, move |state| {
        let archive = state.archive(archive_id)?;
        Ok(paths
            .iter()
            .take(MOST_ASKED)
            .map(|p| entry_now(state, &archive, p))
            .collect())
    })
    .await
}

/// What one monster or NPC draws: its parts in the client, and the clip it stands in first (none: as its files store it).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatureLook {
    pub parts: Vec<Part>,
    pub clip: Option<String>,
}

/// The looks of a server map's monsters (by mob id) and NPCs (by type << 16 | id), aligned with what was asked: null
/// for one the client does not draw. `problems`: why, each once.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatureLooks {
    pub monsters: Vec<Option<CreatureLook>>,
    pub npcs: Vec<Option<CreatureLook>>,
    pub problems: Vec<String>,
}

/// The models the client `archive_id` draws its monsters `monsters` and NPCs `npcs` with, as their pages find them.
#[tauri::command]
pub async fn legacy_map_creatures(
    app: AppHandle,
    archive_id: u64,
    monsters: Vec<u32>,
    npcs: Vec<u32>,
) -> CommandResult<CreatureLooks> {
    on_state(&app, move |state| {
        creature_looks(state, archive_id, &monsters, &npcs)
    })
    .await
}

/// [`legacy_map_ground_textures`] on the app state.
pub(crate) fn ground_textures(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Vec<u8>> {
    let (_, opened, ..) = read_entry(state, archive_id, entry)?;
    let WorldModel::World(world) = opened.value else {
        return Ok(Vec::new());
    };
    let archive = state.archive(archive_id)?;
    let layers = &world.layers[..world.layers.len().min(MOST_ASKED)];
    let mut out = Vec::new();
    out.extend_from_slice(&(layers.len() as u32).to_le_bytes());
    let mut missing = Vec::new();
    let mut by_name: Option<HashMap<Vec<u8>, usize>> = None;
    for layer in layers {
        let tile = if layer.tile_size > 0.0 && layer.tile_size.is_finite() {
            layer.tile_size
        } else {
            DEFAULT_TILE
        };
        out.extend_from_slice(&tile.to_le_bytes());
        let picture = if layer.texture.is_empty() {
            None
        } else {
            let dds = original_dds_name(&layer.texture, 5);
            let shown = studio_formats::file_name::decode_ansi(&dds);
            let found = detail_entry(&archive, &dds, &layer.texture, &mut by_name);
            match found.map(|e| small_level(state, &archive, archive_id, e)) {
                Some(Ok(p)) => Some(p),
                Some(Err(e)) => {
                    missing.push(format!(r"Terrain\detail\{shown}: {}", e.message));
                    None
                }
                None => {
                    missing.push(format!(r"Terrain\detail\{shown} is not in this client"));
                    None
                }
            }
        };
        let (w, h, rgba) = picture.unwrap_or((0, 0, Vec::new()));
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
        out.extend_from_slice(&rgba);
    }
    out.extend_from_slice(missing.join("\n").as_bytes());
    Ok(out)
}

/// Where the renderer finds a layer's texture: `Terrain\detail\<name>.dds` (under `data` too), else the first file of
/// the client with its last name, or with the layer's own name's.
fn detail_entry(
    archive: &OpenArchive,
    dds: &[u8],
    own: &[u8],
    by_name: &mut Option<HashMap<Vec<u8>, usize>>,
) -> Option<usize> {
    let path = [b"Terrain\\detail\\".as_slice(), dds].concat();
    if let Some(e) = find(&archive.pack, &path) {
        return Some(e);
    }
    let names = by_name.get_or_insert_with(|| {
        let mut names = HashMap::new();
        for (i, e) in archive.pack.entries().iter().enumerate() {
            if e.id != 0 {
                names.entry(fold(basename(&e.name))).or_insert(i);
            }
        }
        names
    });
    [dds, own]
        .iter()
        .find_map(|n| names.get(&fold(basename(n))).copied())
}

/// The first level of the texture at `entry` (its staged replacement when there is one) no side of which is over
/// [`GROUND_SIDE`], as RGBA.
fn small_level(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
) -> CommandResult<(u32, u32, Vec<u8>)> {
    let bytes = read_bytes(archive, entry, state.staged_replacement(archive_id, entry))?;
    let (_, t) = load(&bytes, &archive.pack.display_name(entry))?;
    let last = t.levels.len().saturating_sub(1);
    let level = (0..=last)
        .find(|&i| {
            let (w, h) = level_size(t.width, t.height, i as u32);
            w <= GROUND_SIDE && h <= GROUND_SIDE
        })
        .unwrap_or(last);
    let (w, h) = level_size(t.width, t.height, level as u32);
    let data = t.levels.get(level).ok_or_else(|| {
        crate::error::CommandError::new("invalid_data", "the texture has no levels")
    })?;
    let mut picture = (w, h, decode_level(t.format, w, h, data)?);
    // A file without its smaller levels is halved here.
    while picture.0.min(picture.1) > 0 && picture.0.max(picture.1) > GROUND_SIDE {
        picture = halved(picture);
    }
    Ok(picture)
}

/// `rgba` (`w` x `h`) at half its size, each texel the mean of the two by two it covers; a side of 1 stays.
fn halved((w, h, rgba): (u32, u32, Vec<u8>)) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let (w, nw_, nh_) = (w as usize, nw as usize, nh as usize);
    let at = |x: usize, y: usize, c: usize| {
        u32::from(rgba.get((y * w + x) * 4 + c).copied().unwrap_or(0))
    };
    let mut out = Vec::with_capacity(nw_ * nh_ * 4);
    for y in 0..nh_ {
        let (y0, y1) = ((y * 2).min(h as usize - 1), (y * 2 + 1).min(h as usize - 1));
        for x in 0..nw_ {
            let (x0, x1) = ((x * 2).min(w - 1), (x * 2 + 1).min(w - 1));
            for c in 0..4 {
                let sum = at(x0, y0, c) + at(x1, y0, c) + at(x0, y1, c) + at(x1, y1, c);
                out.push((sum / 4) as u8);
            }
        }
    }
    (nw, nh, out)
}

/// [`legacy_map_creatures`] on the app state.
pub(crate) fn creature_looks(
    state: &AppState,
    archive_id: u64,
    monsters: &[u32],
    npcs: &[u32],
) -> CommandResult<CreatureLooks> {
    let mut problems = Vec::new();
    let monsters = looks_of(state, archive_id, Target::Monster, monsters, &mut problems)?;
    let npcs = looks_of(state, archive_id, Target::Npc, npcs, &mut problems)?;
    problems.sort();
    problems.dedup();
    Ok(CreatureLooks {
        monsters,
        npcs,
        problems,
    })
}

/// The look of each of `keys` in the client's table that names `target`.
fn looks_of(
    state: &AppState,
    archive_id: u64,
    target: Target,
    keys: &[u32],
    problems: &mut Vec<String>,
) -> CommandResult<Vec<Option<CreatureLook>>> {
    let keys = &keys[..keys.len().min(MOST_ASKED)];
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let archive = state.archive(archive_id)?;
    let Some((_, paths)) = naming(target) else {
        return Ok(vec![None; keys.len()]);
    };
    let mut found = None;
    for path in paths {
        match client_table(state, &archive, archive_id, path) {
            Ok(Some(doc)) => {
                found = Some((*path, doc));
                break;
            }
            Ok(None) => {}
            Err(e) => problems.push(e),
        }
    }
    let Some((path, doc)) = found else {
        problems.push(format!("The client has none of {}", paths.join(", ")));
        return Ok(vec![None; keys.len()]);
    };
    let rules = rules_for(&doc.schema_id);
    let rule = rules.and_then(|r| {
        r.rows.iter().find_map(|row| {
            row.names
                .filter(|(t, _)| *t == target)
                .map(|(_, k)| (row.field, k))
        })
    });
    let (Some(rules), Some((field, key))) = (rules, rule) else {
        problems.push(format!("{path} does not name its rows"));
        return Ok(vec![None; keys.len()]);
    };
    let rows = match read_rows(&doc, field, key, &[], &[]) {
        Ok(rows) => rows,
        Err(e) => {
            problems.push(format!("{path} does not read: {e}"));
            return Ok(vec![None; keys.len()]);
        }
    };
    // The first row with a key keeps it, as the client's lookups do.
    let mut row_of = HashMap::new();
    for (i, row) in rows.iter().enumerate() {
        row_of.entry(row.key).or_insert(i);
    }
    let list = [Step::Field(field.to_owned())];
    let mut tables = |p: &str| client_table(state, &archive, archive_id, p);
    let mut had: HashMap<u32, Option<CreatureLook>> = HashMap::new();
    let mut out = Vec::with_capacity(keys.len());
    for &key in keys {
        if let Some(look) = had.get(&key) {
            out.push(look.clone());
            continue;
        }
        let look = match row_of.get(&u64::from(key)) {
            None => {
                problems.push(format!("{path} has no row {}", shown_key(target, key)));
                None
            }
            Some(&row) => {
                let drawn =
                    looks::wanted(rules.schema_id, path, &doc.schema, &doc.root, &list, row)
                        .map_err(|e| crate::error::CommandError::new("not_drawn", e))
                        .and_then(|wanted| {
                            resolve(state, &archive, archive_id, &wanted, &mut tables)
                        });
                match drawn {
                    Ok(t) if !t.parts.is_empty() => Some(CreatureLook {
                        parts: t.parts,
                        clip: t.clips.into_iter().next(),
                    }),
                    Ok(_) => None,
                    Err(e) => {
                        problems.push(format!(
                            "{} {}: {}",
                            noun(target),
                            shown_key(target, key),
                            e.message
                        ));
                        None
                    }
                }
            }
        };
        had.insert(key, look.clone());
        out.push(look);
    }
    Ok(out)
}

fn noun(target: Target) -> &'static str {
    if target == Target::Npc {
        "NPC"
    } else {
        "Monster"
    }
}

/// An NPC's key as its type and id.
fn shown_key(target: Target, key: u32) -> String {
    if target == Target::Npc {
        format!("{} ({}, {})", key, key >> 16, key & 0xFFFF)
    } else {
        key.to_string()
    }
}

#[cfg(test)]
#[path = "legacy_map_draw_tests.rs"]
mod tests;
