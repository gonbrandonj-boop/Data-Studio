//! The world editor's library (the Place panel): how many of an old client's maps use each model, music and sound
//! name, read once for the client and kept; the sequences of a map's own effect file; and the SHA-256 of files whose
//! thumbnails the panel keeps by it. Nothing here writes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::legacy::effect::eft;
use studio_formats::legacy::world::read_wld;
use studio_formats::tables::text::{CodePage, show_codepage};
use studio_formats::world::scene::World;
use tauri::AppHandle;

use crate::commands::models::read_bytes;
use crate::error::{CommandError, CommandResult};
use crate::legacy::per_client::PerClient;
use crate::legacy::row_files::entry_now;
use crate::legacy::text::page_of;
use crate::state::{AppState, OpenArchive, on_state};

/// The most files one hash call reads.
const MOST_HASHED: usize = 256;
/// The most clients whose counts are kept; the oldest goes first.
const KEPT: usize = 8;

/// Each list's names, lower case, with the number of the client's maps that hold them.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtUse {
    /// The `.wld` files read.
    pub maps: usize,
    /// Those that could not be read, with the reason.
    pub unread: Vec<String>,
    /// By list key (`place0`..`place6`, `objects`, `music`, `sounds`): name to map count.
    pub lists: BTreeMap<String, HashMap<String, u32>>,
    /// The world files read, as the client names them; and by list key and name, the ones that hold the name, as
    /// numbers into them. Kept here for [`legacy_art_maps`], not sent with the counts.
    #[serde(skip)]
    pub files: Vec<String>,
    #[serde(skip)]
    pub held_by: BTreeMap<String, HashMap<String, Vec<u32>>>,
}

/// The counts by client (its id and index's SHA-256) and the change list's revision they were read at; calls at once
/// wait for one reading.
static USES: PerClient<ArtUse> = PerClient::new(KEPT);

/// Whether `path` is a map's world file (`world\<n>.wld`, with Episode 8's leading `data\` or without).
fn is_world(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let path = lower.strip_prefix(r"data\").unwrap_or(&lower);
    path.strip_prefix(r"world\")
        .and_then(|p| p.strip_suffix(".wld"))
        .is_some_and(|stem| !stem.is_empty() && !stem.contains('\\'))
}

/// Each list's names of one map, lower case, once each.
fn names_of(w: &World, page: CodePage) -> Vec<(String, HashSet<String>)> {
    let set = |names: &mut dyn Iterator<Item = &Vec<u8>>| {
        names
            .map(|n| show_codepage(n, page).to_lowercase())
            .filter(|n| !n.is_empty())
            .collect::<HashSet<_>>()
    };
    let mut out: Vec<(String, HashSet<String>)> = (w.placements.iter().enumerate())
        .map(|(k, l)| (format!("place{k}"), set(&mut l.names.iter())))
        .collect();
    out.push((
        "objects".into(),
        set(&mut w.objects.iter().map(|o| &o.model)),
    ));
    out.push(("music".into(), set(&mut w.music_assets.iter())));
    out.push(("sounds".into(), set(&mut w.sound_assets.iter())));
    out
}

/// Adds the names of one map, the world file `file`, to `into`.
pub(crate) fn tally(into: &mut ArtUse, w: &World, page: CodePage, file: &str) {
    into.maps += 1;
    let at = u32::try_from(into.files.len()).unwrap_or(u32::MAX);
    into.files.push(file.to_owned());
    for (key, names) in names_of(w, page) {
        let list = into.lists.entry(key.clone()).or_default();
        let held = into.held_by.entry(key).or_default();
        for n in names {
            *list.entry(n.clone()).or_default() += 1;
            held.entry(n).or_default().push(at);
        }
    }
}

/// [`legacy_art_use`] on the app state.
pub(crate) fn art_use(state: &AppState, archive_id: u64) -> CommandResult<Arc<ArtUse>> {
    USES.get(state, archive_id, |archive| {
        Ok(counted(state, archive, archive_id))
    })
}

/// Every map of the client `archive` (open as `archive_id`) read, its names counted.
fn counted(state: &AppState, archive: &OpenArchive, archive_id: u64) -> ArtUse {
    let page = page_of(state, archive);
    let episode8 = archive.pack.client().index().version == 1;
    let mut out = ArtUse::default();
    for i in 0..archive.pack.entries().len() {
        let name = archive.pack.display_name(i);
        if archive.pack.is_shadowed(i) || !is_world(&name) {
            continue;
        }
        let read = read_bytes(archive, i, state.staged_replacement(archive_id, i))
            .and_then(|b| read_wld(&b, episode8).map_err(CommandError::from));
        match read {
            Ok(w) => tally(&mut out, &w, page, &name),
            Err(e) => out.unread.push(format!("{name}: {}", e.message)),
        }
    }
    out
}

/// How many of the client `archive_id`'s maps use each model, music and sound name: read once and kept.
#[tauri::command]
pub async fn legacy_art_use(app: AppHandle, archive_id: u64) -> CommandResult<ArtUse> {
    on_state(
        &app,
        move |state| Ok((*art_use(state, archive_id)?).clone()),
    )
    .await
}

/// The world files of the client `archive_id` that name `name` in list `list` (a key of [`ArtUse::lists`]), as the
/// client names them, in the client's order; none for a list or a name no map holds.
pub(crate) fn art_maps(
    state: &AppState,
    archive_id: u64,
    list: &str,
    name: &str,
) -> CommandResult<Vec<String>> {
    let all = art_use(state, archive_id)?;
    let held = (all.held_by.get(list)).and_then(|names| names.get(&name.to_lowercase()));
    Ok((held.into_iter().flatten())
        .filter_map(|&at| all.files.get(at as usize).cloned())
        .collect())
}

/// Which of the client's maps name a model, music or sound: "find all references" over the whole client, from the
/// reading [`legacy_art_use`] keeps.
#[tauri::command]
pub async fn legacy_art_maps(
    app: AppHandle,
    archive_id: u64,
    list: String,
    name: String,
) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| art_maps(state, archive_id, &list, &name)).await
}

/// A map's effect file and its sequences, by number.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sequences {
    /// The file the map names (under `Effect\`); empty when it names none.
    pub file: String,
    pub names: Vec<String>,
    /// Why there are none, when there are none.
    pub problem: Option<String>,
}

/// [`legacy_art_sequences`] on the app state.
pub(crate) fn sequences(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Sequences> {
    let (title, opened, page, ..) =
        crate::commands::legacy_maps::read_entry(state, archive_id, entry)?;
    let studio_formats::world::scene::WorldModel::World(w) = opened.value else {
        return Err(CommandError::new(
            "unsupported",
            format!("{title} is not a map's .wld"),
        ));
    };
    let file = show_codepage(&w.effect_file, page);
    if file.is_empty() {
        let problem =
            "This map names no effect file, so it has no effect sequences to place".to_owned();
        return Ok(Sequences {
            problem: Some(problem),
            ..Sequences::default()
        });
    }
    let archive = state.archive(archive_id)?;
    let path = format!(r"Effect\{file}");
    let Some(at) = entry_now(state, &archive, &path) else {
        let problem = format!("{path} is not in this client");
        return Ok(Sequences {
            file,
            problem: Some(problem),
            ..Sequences::default()
        });
    };
    let bytes = read_bytes(&archive, at, state.staged_replacement(archive_id, at))?;
    Ok(match eft(&bytes) {
        Ok(e) => Sequences {
            file,
            names: e
                .sequences
                .iter()
                .map(|s| show_codepage(&s.name, page))
                .collect(),
            problem: None,
        },
        Err(e) => Sequences {
            file,
            problem: Some(format!("{path} does not read: {e}")),
            ..Sequences::default()
        },
    })
}

/// The sequences of the effect file map `entry` of the client `archive_id` names.
#[tauri::command]
pub async fn legacy_art_sequences(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Sequences> {
    on_state(&app, move |state| sequences(state, archive_id, entry)).await
}

/// The SHA-256 of the client `archive_id`'s `entries` as the client reads them now (null for one that does not read):
/// the Place panel keeps thumbnails by it.
#[tauri::command]
pub async fn legacy_art_hashes(
    app: AppHandle,
    archive_id: u64,
    entries: Vec<usize>,
) -> CommandResult<Vec<Option<String>>> {
    on_state(&app, move |state| {
        let archive = state.archive(archive_id)?;
        let count = archive.pack.entries().len();
        Ok(entries
            .iter()
            .take(MOST_HASHED)
            .map(|&e| {
                (e < count)
                    .then(|| read_bytes(&archive, e, state.staged_replacement(archive_id, e)).ok())
                    .flatten()
                    .map(|b| hex::encode(sha256(&b)))
            })
            .collect())
    })
    .await
}

#[cfg(test)]
#[path = "legacy_art_tests.rs"]
mod tests;
