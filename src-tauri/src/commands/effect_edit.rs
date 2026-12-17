//! The values of an effect, edited: an old client's `.EFT`.
//! Nothing is held open: the window edits its own copy and sends what it changed, which is put into the file as it
//! is now. Saved, it is one Replace of the client's change list, or the pack entry's one staged replacement.

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::effect::edit::Edits;
use studio_formats::effect::eft::{EftFile, EftRecord, EftSequence};
use studio_formats::effect::lookup::effect_texture_lookup;
use studio_formats::file_name::{decode_ansi, encode_ansi};
use studio_formats::legacy::effect::{Kind, eft, kind_of};
use studio_formats::legacy::effect_write;
use tauri::ipc::Response;
use tauri::{AppHandle, State};

use super::legacy_models::locate;
use super::models::located_level;
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{self, ClientChanges};
use crate::legacy::own_format::replace_in_list;
use crate::legacy::route::bytes_now;
use crate::state::AppState;
use crate::state::on_state;

const CHANGED: &str =
    "the effect changed since its editing began: nothing was saved. Open it again";

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// Every value of an effect, for the window to edit.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectValues {
    /// The SHA-256 of the file they are from, which the save must find again.
    pub base: String,
    /// `EFT`, `EF2` or `EF3`.
    pub signature: String,
    pub meshes: Vec<String>,
    pub textures: Vec<String>,
    pub records: Vec<EftRecord>,
    pub sequences: Vec<EftSequence>,
}

/// The values of the effect at `entry` of archive `archive_id`, with its staged change.
#[tauri::command]
pub async fn effect_values(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<EffectValues> {
    on_state(&app, move |state| values(state, archive_id, entry)).await
}

/// [`effect_values`] on the app state.
pub(crate) fn values(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<EffectValues> {
    let bytes = bytes_now(state, archive_id, entry)?;
    let file = decoded(state, archive_id, entry, &bytes)?;
    let names = |list: &[Vec<u8>]| list.iter().map(|name| decode_ansi(name)).collect();
    Ok(EffectValues {
        base: hex::encode(sha256(&bytes)),
        signature: decode_ansi(&file.signature),
        meshes: names(&file.meshes),
        textures: names(&file.textures),
        records: file.records,
        sequences: file.sequences,
    })
}

fn decoded(state: &AppState, id: u64, entry: usize, bytes: &[u8]) -> CommandResult<EftFile> {
    let archive = state.archive(id)?;
    is_eft(&archive.pack.display_name(entry))?;
    Ok(eft(bytes)?)
}

fn is_eft(title: &str) -> CommandResult<()> {
    match kind_of(title) {
        Some(Kind::Eft) => Ok(()),
        _ => Err(refuse(format!(
            "{title} is no .EFT effect: it is only shown"
        ))),
    }
}

/// The archive's changes after a save: of a pack, or of an old client.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectSaved {
    pub client: Option<ClientChanges>,
}

/// Where an edited effect is put: `seen` is the client index the view shows.
pub(crate) struct Place<'a> {
    pub archive_id: u64,
    pub entry: usize,
    pub seen: &'a str,
}

/// The effect at `entry` with `edits`, as one change. `base`: the file the edits were made on ([`EffectValues::base`]).
#[tauri::command]
pub async fn effect_save(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    seen: String,
    base: String,
    edits: Edits,
) -> CommandResult<EffectSaved> {
    on_state(&app, move |state| {
        let place = Place {
            archive_id,
            entry,
            seen: &seen,
        };
        save(state, &place, &base, &edits)
    })
    .await
}

/// [`effect_save`] on the app state. Refused, nothing is staged.
pub(crate) fn save(
    state: &AppState,
    place: &Place<'_>,
    base: &str,
    edits: &Edits,
) -> CommandResult<EffectSaved> {
    let &Place {
        archive_id, entry, ..
    } = place;
    let read = || {
        let was = bytes_now(state, archive_id, entry)?;
        match hex::encode(sha256(&was)) == base {
            true => Ok(was),
            false => Err(refuse(CHANGED)),
        }
    };
    let archive = state.archive(archive_id)?;
    is_eft(&archive.pack.display_name(entry))?;
    let archive = changes::client_seen(state, archive_id, place.seen)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, archive_id, place.seen)?;
    let was = read()?;
    let made = effect_write::edited(&was, edits)?;
    unlike(&was, &made)?;
    Ok(EffectSaved {
        client: Some(replace_in_list(&work, &archive, archive_id, entry, &made)?),
    })
}

fn unlike(was: &[u8], made: &[u8]) -> CommandResult<()> {
    match was == made {
        true => Err(refuse(
            "The effect holds these values already: nothing was saved",
        )),
        false => Ok(()),
    }
}

/// The picture the game loads for a texture `name` of an effect, as `model_texture` gives one: for a name the file does
/// not have yet. Refused when there is none.
#[tauri::command]
pub async fn effect_texture(
    state: State<'_, AppState>,
    archive_id: u64,
    name: String,
) -> CommandResult<Response> {
    texture(&state, archive_id, &name).await.map(Response::new)
}

/// [`effect_texture`] on the app state.
pub(crate) async fn texture(
    state: &AppState,
    archive_id: u64,
    name: &str,
) -> CommandResult<Vec<u8>> {
    // File names are Windows-1252 everywhere in the studio, as the archive's list shows them.
    let bytes = encode_ansi(name)
        .ok_or_else(|| refuse(format!("{name}: has characters Windows-1252 cannot hold")))?;
    let lookup = effect_texture_lookup(&bytes);
    if name.is_empty() || lookup.refused.is_some() {
        return Err(refuse(format!("\"{name}\" is no file name of the game")));
    }
    let archive = state.archive(archive_id)?;
    let at = locate(state, &archive, archive_id, Some(&lookup.path))
        .ok_or_else(|| CommandError::not_found(format!("{} is not in this client", lookup.path)))?;
    located_level(state, at).await
}
