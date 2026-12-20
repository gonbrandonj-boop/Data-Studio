//! What a map itself needs beside its models ([`super::legacy_art_textures::depends`] tells of those): the detail
//! texture of each terrain layer, its effect file with the textures and meshes the map's effect rows play, and its
//! music and sounds; each with where the client would read it and whether the client has it. Only what the studio's
//! readers already decode is told of. Nothing here writes.

use std::collections::HashSet;

use serde::Serialize;
use studio_formats::archive::assets::{AssetIndex, Category};
use studio_formats::effect::eft::summarize;
use studio_formats::effect::lookup::effect_mesh_folder;
use studio_formats::file_name::{decode_ansi, encode_ansi};
use studio_formats::legacy::effect::eft;
use studio_formats::model::texture_ref::original_dds_name;
use studio_formats::tables::text::{CodePage, show_codepage};
use studio_formats::world::scene::{TerrainLayer, World, WorldModel};
use tauri::AppHandle;

use crate::commands::legacy_assets::assets_of;
use crate::commands::legacy_map_draw::detail_entry;
use crate::commands::legacy_maps::read_entry;
use crate::commands::models::read_bytes;
use crate::error::{CommandError, CommandResult};
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, OpenArchive, on_state};

/// A file a map names: as the map spells it, where the client would read it, and whether the client has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileUse {
    pub name: String,
    pub path: String,
    pub there: bool,
}

/// The detail texture of one or more terrain layers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainUse {
    /// The terrain slots that name it, rising.
    pub slots: Vec<usize>,
    /// The name as the map spells it.
    pub name: String,
    /// The file the game reads for it: the name, its last three characters read as `dds`, in the terrain detail
    /// folder.
    pub path: String,
    /// The terrain detail folder has it. A file of that name in another folder does not count.
    pub there: bool,
}

/// The map's effect file and what the sequences its effect rows name draw with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectUse {
    pub file: FileUse,
    /// Why its textures and meshes are not told, for a file that is there and does not read.
    pub problem: Option<String>,
    /// The sequences the map's effect rows name that the file does not have, rising.
    pub no_sequence: Vec<i32>,
    /// The textures (`Effect\DDS\..`) and the meshes (`3DE\..` beside the file) of the records those sequences play,
    /// each once, in the file's order.
    pub textures: Vec<FileUse>,
    pub meshes: Vec<FileUse>,
}

/// What a map needs beside its models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDepends {
    /// Each terrain layer's detail texture, once, in slot order.
    pub terrain: Vec<TerrainUse>,
    /// `None` for a map that names no effect file.
    pub effect: Option<EffectUse>,
    /// The music and the sounds the map names, each once, in the map's order.
    pub music: Vec<FileUse>,
    pub sounds: Vec<FileUse>,
}

/// The client's paths a map's music (`music`) or sound name may be at, in the order looked in: the three folders the
/// clients keep sounds in, then the name alone. The game's own sound loader is not known; the order is where the maps
/// of the Episode 4, 5, 6 and 8 clients at hand have theirs: every music name that is found is in `Sound\Music`
/// (but three in `Sound`), every sound name that is found is in `Sound\Back`.
fn audio_paths(name: &str, music: bool) -> [String; 4] {
    let clean = name.replace('/', "\\");
    let at = |category: Category| format!("{}\\{clean}", category.folder());
    let (own, songs, back) = (
        at(Category::Sound),
        at(Category::Music),
        at(Category::SoundBack),
    );
    match music {
        true => [songs, own, back, clean],
        false => [back, own, songs, clean],
    }
}

/// Each of `names` once (any case), an empty one left out, with the first of its paths the client has; with its first
/// path when the client has none.
fn audio_uses(
    names: &[Vec<u8>],
    music: bool,
    page: CodePage,
    has: &dyn Fn(&str) -> bool,
) -> Vec<FileUse> {
    let mut seen = HashSet::new();
    (names.iter())
        .map(|n| show_codepage(n, page))
        .filter(|n| !n.is_empty() && seen.insert(n.to_lowercase()))
        .map(|name| {
            let paths = audio_paths(&name, music);
            let found = paths.iter().find(|p| has(p));
            FileUse {
                there: found.is_some(),
                path: found.unwrap_or(&paths[0]).clone(),
                name,
            }
        })
        .collect()
}

/// Each detail texture `layers` name, once, in slot order: found in the terrain detail folder alone
/// ([`detail_entry`]).
fn terrain_uses(
    state: &AppState,
    archive: &OpenArchive,
    assets: &AssetIndex,
    layers: &[TerrainLayer],
) -> Vec<TerrainUse> {
    let mut uses: Vec<(Vec<u8>, TerrainUse)> = Vec::new();
    for (slot, layer) in layers.iter().enumerate() {
        if layer.texture.is_empty() {
            continue;
        }
        let dds = original_dds_name(&layer.texture, 5);
        let key = dds.to_ascii_uppercase();
        if let Some((_, known)) = uses.iter_mut().find(|(k, _)| *k == key) {
            known.slots.push(slot);
            continue;
        }
        let folder = Category::TerrainDetail.folder();
        let one = TerrainUse {
            slots: vec![slot],
            name: decode_ansi(&layer.texture),
            path: format!("{folder}\\{}", decode_ansi(&dds)),
            there: detail_entry(state, archive, assets, &dds).is_some(),
        };
        uses.push((key, one));
    }
    uses.into_iter().map(|(_, one)| one).collect()
}

/// The effect file `w` names and what the sequences of its effect rows draw with; `None` when it names none.
fn effect_use(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    w: &World,
    page: CodePage,
) -> Option<EffectUse> {
    let name = show_codepage(&w.effect_file, page);
    if name.is_empty() {
        return None;
    }
    let path = format!(r"Effect\{name}");
    let has = |path: &str| entry_now(state, archive, path).is_some();
    let at = entry_now(state, archive, &path);
    let mut out = EffectUse {
        file: FileUse {
            name,
            path: path.clone(),
            there: at.is_some(),
        },
        problem: None,
        no_sequence: Vec::new(),
        textures: Vec::new(),
        meshes: Vec::new(),
    };
    let read = at.map(|at| {
        read_bytes(archive, at, state.staged_replacement(archive_id, at))
            .and_then(|bytes| eft(&bytes).map_err(CommandError::from))
    });
    // A file the client lacks is said as not there: the map still names it.
    let Some(read) = read else {
        return Some(out);
    };
    let file = match read {
        Ok(file) => file,
        Err(e) => {
            out.problem = Some(e.message);
            return Some(out);
        }
    };
    // The records the map's rows play: those of each row's sequence, as far as the file has them.
    let mut records = HashSet::new();
    for row in &w.effects {
        let sequence = usize::try_from(row.sequence).ok();
        match sequence.and_then(|s| file.sequences.get(s)) {
            Some(sequence) => records.extend(
                (sequence.entries.iter()).filter_map(|e| usize::try_from(e.effect_id).ok()),
            ),
            None => out.no_sequence.push(row.sequence),
        }
    }
    out.no_sequence.sort_unstable();
    out.no_sequence.dedup();
    let folder = effect_mesh_folder(&encode_ansi(&path).unwrap_or_default());
    let summary = summarize(&file, &folder);
    let played = |by: &[usize]| by.iter().any(|r| records.contains(r));
    let mut seen = HashSet::new();
    let mut used = |name: &str, path: &str, refused: bool| {
        seen.insert(path.to_ascii_lowercase()).then(|| FileUse {
            name: name.to_owned(),
            path: path.to_owned(),
            there: !refused && has(path),
        })
    };
    out.textures = (summary.textures.iter())
        .filter(|t| played(&t.records))
        .filter_map(|t| used(&t.name.text, &t.lookup.path, t.lookup.refused.is_some()))
        .collect();
    out.meshes = (summary.meshes.iter())
        .filter(|m| played(&m.records))
        .filter_map(|m| used(&m.name.text, &m.lookup.path, m.lookup.refused.is_some()))
        .collect();
    Some(out)
}

/// [`legacy_art_map_depends`] on the app state.
pub(crate) fn map_depends(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<MapDepends> {
    let (title, opened, page, ..) = read_entry(state, archive_id, entry)?;
    let WorldModel::World(w) = opened.value else {
        return Err(CommandError::new(
            "unsupported",
            format!("{title} is not a map's .wld"),
        ));
    };
    let archive = state.archive(archive_id)?;
    let assets = assets_of(state, archive_id)?;
    let has = |path: &str| entry_now(state, &archive, path).is_some();
    Ok(MapDepends {
        terrain: terrain_uses(state, &archive, &assets, &w.layers),
        effect: effect_use(state, &archive, archive_id, &w, page),
        music: audio_uses(&w.music_assets, true, page, &has),
        sounds: audio_uses(&w.sound_assets, false, page, &has),
    })
}

/// What map `entry` of client `archive_id` needs beside its models: its terrain layers' detail textures, its effect
/// file with what the map's effect rows draw with, its music and its sounds, each with whether the client has it.
/// Nothing is written.
#[tauri::command]
pub async fn legacy_art_map_depends(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<MapDepends> {
    on_state(&app, move |state| map_depends(state, archive_id, entry)).await
}

#[cfg(test)]
#[path = "legacy_art_map_tests.rs"]
mod tests;
