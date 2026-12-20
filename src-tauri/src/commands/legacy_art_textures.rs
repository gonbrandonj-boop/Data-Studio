//! The textures a model or effect pasted on a map would draw with that its client does not have: a paste from another
//! map (the page's `crossRead.ts`) refuses a model or effect whose textures are missing, as it refuses a missing model.
//! A model's textures are those its file in this client names (`Entity\Texture\..`); an effect row's those of the
//! records its sequence plays in the map's own effect file (`Effect\DDS\..`). Nothing here writes.

use serde::{Deserialize, Serialize};
use studio_formats::effect::lookup::effect_texture_lookup;
use studio_formats::legacy;
use studio_formats::legacy::effect::eft;
use studio_formats::legacy::world_write::{self as ww, Form};
use studio_formats::tables::text::show_codepage;
use studio_formats::world::scene::WorldModel;
use tauri::AppHandle;

use crate::commands::legacy_assets::assets_of;
use crate::commands::legacy_map_draw::{DetailMissing, detail_entry, details_missing};
use crate::commands::legacy_maps::read_entry;
use crate::commands::legacy_models::read;
use crate::commands::models::read_bytes;
use crate::error::{CommandError, CommandResult};
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, on_state};

/// The most models and effects one call asks about.
const MOST: usize = 256;

/// A model a pasted row names: its list (`place0`..`place6`, `objects`) and its name in that list.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelName {
    pub list: String,
    pub name: String,
}

/// For each model and each effect sequence asked about, in order, the texture files this client lacks; `None` when it
/// could not be told (the model is not here or does not read, the map has no effect file or no such sequence: the
/// other checks say so). And, whatever was asked about, the detail textures the map's terrain names that the client's
/// terrain detail folder does not have.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TexturesMissing {
    pub models: Vec<Option<Vec<String>>>,
    pub effects: Vec<Option<Vec<String>>>,
    pub terrain: Vec<DetailMissing>,
}

/// [`legacy_art_missing_textures`] on the app state.
pub(crate) fn missing_textures(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    models: &[ModelName],
    sequences: &[usize],
) -> CommandResult<TexturesMissing> {
    if models.len() > MOST || sequences.len() > MOST {
        return Err(CommandError::new(
            "invalid_input",
            format!("At most {MOST} models and {MOST} effects are checked at once"),
        ));
    }
    let (title, opened, page, _, bytes) = read_entry(state, archive_id, entry)?;
    let WorldModel::World(w) = opened.value else {
        return Err(CommandError::new(
            "unsupported",
            format!("{title} is not a map's .wld"),
        ));
    };
    let archive = state.archive(archive_id)?;
    let episode8 = archive.pack.client().index().version == 1;
    let map = ww::rule_for(&bytes, Some(episode8))
        .and_then(|e8| ww::map(Form::World { episode8: e8 }, &bytes))
        .map_err(|e| CommandError::new("unsupported", e.to_string()))?;
    let lacks = |path: &str| entry_now(state, &archive, path).is_none();
    let model = |m: &ModelName| -> Option<Vec<String>> {
        let folder = map.name_list(&m.list).ok()?.folder?;
        let path = format!("{folder}\\{}", m.name.replace('/', "\\"));
        let at = entry_now(state, &archive, &path)?;
        let read = read(
            state,
            &archive,
            archive_id,
            at,
            legacy::reader_of(&path)?,
            0,
        )
        .ok()?;
        let mut out: Vec<String> = (read.model.textures.iter())
            .filter_map(|t| match &t.path {
                Some(p) => lacks(p).then(|| p.clone()),
                None => Some(t.name.clone()),
            })
            .collect();
        out.dedup();
        Some(out)
    };
    let file = show_codepage(&w.effect_file, page);
    let effects = (!file.is_empty())
        .then(|| entry_now(state, &archive, &format!(r"Effect\{file}")))
        .flatten()
        .and_then(|at| read_bytes(&archive, at, state.staged_replacement(archive_id, at)).ok())
        .and_then(|b| eft(&b).ok());
    let effect = |n: &usize| -> Option<Vec<String>> {
        let e = effects.as_ref()?;
        let mut out = Vec::new();
        for part in &e.sequences.get(*n)?.entries {
            let Some(record) = usize::try_from(part.effect_id)
                .ok()
                .and_then(|r| e.records.get(r))
            else {
                continue;
            };
            for id in &record.texture_ids {
                let Some(name) = usize::try_from(*id).ok().and_then(|i| e.textures.get(i)) else {
                    continue;
                };
                let l = effect_texture_lookup(name);
                if (l.refused.is_some() || lacks(&l.path)) && !out.contains(&l.path) {
                    out.push(l.path);
                }
            }
        }
        Some(out)
    };
    let assets = assets_of(state, archive_id)?;
    let has = |dds: &[u8]| detail_entry(state, &archive, &assets, dds).is_some();
    Ok(TexturesMissing {
        models: models.iter().map(model).collect(),
        effects: sequences.iter().map(effect).collect(),
        terrain: details_missing(&archive, &assets, &w.layers, has),
    })
}

/// A texture a model names: as the model spells it, where the client would read it (`None` when the name gives no
/// file), and whether the client has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureUse {
    pub name: String,
    pub path: Option<String>,
    pub there: bool,
}

/// What one model a map names needs: its own file, and the textures that file names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Depends {
    /// The model's file as the client would read it; `None` when its list has no folder of files.
    pub file: Option<String>,
    /// The client has the file.
    pub there: bool,
    /// Why its textures are not told, for a file that is there and does not read.
    pub problem: Option<String>,
    /// Each texture once, in the model's order.
    pub textures: Vec<TextureUse>,
}

/// [`legacy_art_depends`] on the app state.
pub(crate) fn depends(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    models: &[ModelName],
) -> CommandResult<Vec<Depends>> {
    if models.len() > MOST {
        return Err(CommandError::new(
            "invalid_input",
            format!("At most {MOST} models are asked about at once"),
        ));
    }
    let (title, opened, _, _, bytes) = read_entry(state, archive_id, entry)?;
    if !matches!(opened.value, WorldModel::World(_)) {
        return Err(CommandError::new(
            "unsupported",
            format!("{title} is not a map's .wld"),
        ));
    }
    let archive = state.archive(archive_id)?;
    let episode8 = archive.pack.client().index().version == 1;
    let map = ww::rule_for(&bytes, Some(episode8))
        .and_then(|e8| ww::map(Form::World { episode8: e8 }, &bytes))
        .map_err(|e| CommandError::new("unsupported", e.to_string()))?;
    let one = |m: &ModelName| -> Depends {
        let Some(folder) = map.name_list(&m.list).ok().and_then(|l| l.folder) else {
            // Not "the client has no such file": the client was never asked.
            return Depends {
                problem: Some(
                    "its list has no folder of files in this client, so the file was not looked for"
                        .to_owned(),
                ),
                ..Depends::default()
            };
        };
        let path = format!("{folder}\\{}", m.name.replace('/', "\\"));
        let mut out = Depends {
            file: Some(path.clone()),
            ..Depends::default()
        };
        let Some(at) = entry_now(state, &archive, &path) else {
            return out;
        };
        out.there = true;
        let Some(reader) = legacy::reader_of(&path) else {
            out.problem = Some("The studio reads no model of this kind".to_owned());
            return out;
        };
        match read(state, &archive, archive_id, at, reader, 0) {
            Ok(read) => {
                for t in &read.model.textures {
                    let same = |u: &TextureUse| match (&u.path, &t.path) {
                        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                        (None, None) => u.name.eq_ignore_ascii_case(&t.name),
                        _ => false,
                    };
                    if !out.textures.iter().any(same) {
                        out.textures.push(TextureUse {
                            name: t.name.clone(),
                            path: t.path.clone(),
                            there: t
                                .path
                                .as_deref()
                                .is_some_and(|p| entry_now(state, &archive, p).is_some()),
                        });
                    }
                }
            }
            Err(e) => out.problem = Some(e.message),
        }
        out
    };
    Ok(models.iter().map(one).collect())
}

/// What each of `models`, named by map `entry` of client `archive_id`, needs to be drawn: its file and the textures
/// that file names, each with whether the client has it. Nothing is written.
#[tauri::command]
pub async fn legacy_art_depends(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    models: Vec<ModelName>,
) -> CommandResult<Vec<Depends>> {
    on_state(&app, move |state| {
        depends(state, archive_id, entry, &models)
    })
    .await
}

/// The textures `models` and the effect `sequences` would draw with on map `entry` of client `archive_id` that the
/// client does not have.
#[tauri::command]
pub async fn legacy_art_missing_textures(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    models: Vec<ModelName>,
    sequences: Vec<usize>,
) -> CommandResult<TexturesMissing> {
    on_state(&app, move |state| {
        missing_textures(state, archive_id, entry, &models, &sequences)
    })
    .await
}

#[cfg(test)]
#[path = "legacy_art_textures_tests.rs"]
mod tests;
