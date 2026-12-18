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
/// other checks say so).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TexturesMissing {
    pub models: Vec<Option<Vec<String>>>,
    pub effects: Vec<Option<Vec<String>>>,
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
    Ok(TexturesMissing {
        models: models.iter().map(model).collect(),
        effects: sequences.iter().map(effect).collect(),
    })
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
