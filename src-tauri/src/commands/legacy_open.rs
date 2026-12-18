//! Opening an old client directly, without a project: its `data.sah` and `data.saf` read as
//! one of the studio's archives, read only, and remembered as a place in the local profile.

use std::path::{Path, PathBuf};

use studio_formats::archive::ClientArchive;
use tauri::{AppHandle, State};

use crate::commands::archive::{self, ArchiveView};
use crate::error::{CommandError, CommandResult};
use crate::legacy::places::{self, Place, PlaceKind, RecentPlace};
use crate::legacy::tree::{self, ClientRow, FolderNode};
use crate::project::now_ms;
use crate::state::{AppState, OpenArchive};

/// The words for a chosen file that is key material. They name no path.
pub(crate) const KEY_FILE_REFUSED: &str = "A file holding key material was chosen: the studio never opens a key as a \
     client archive or a patch. Nothing was read.";

/// Whether `path` is key material by its name alone ([`crate::guard::key_material`]: a key file) or lies in a folder
/// named `Keys`, in the spelling Windows opens. Read from the name, never by opening it.
pub(crate) fn is_key_file(path: &Path) -> bool {
    crate::guard::key_material(path).is_some()
        || crate::guard::normal_spelling(&path.to_string_lossy(), None)
            .split('\\')
            .any(|part| part == "keys")
}

/// Opens the client whose `data.sah`, `data.saf` or `data.spk` is `path`; a `data.spk` with the user's key notes
/// `keys`, read for this open only and never kept.
#[tauri::command]
pub async fn legacy_open(
    app: AppHandle,
    path: PathBuf,
    keys: Option<PathBuf>,
) -> CommandResult<ArchiveView> {
    crate::state::on_state(&app, move |state| open_with(state, &path, keys.as_deref())).await
}

/// The words when a data.spk is opened with no key notes: the window asks for them.
pub(crate) const SPK_KEYS_NEEDED: &str =
    "A data.spk opens with your key notes for it: choose them.";

/// The names (and index versions) of the clients opened before, from their own data.sah, for naming a data.spk's
/// files. One that no longer reads is passed over.
fn known_names(profile: &Path) -> Vec<(Vec<u8>, u32)> {
    let keys = crate::commands::prefs::sah_keys();
    places::recent(profile)
        .into_iter()
        .filter(|r| {
            r.gone.is_none() && r.place.kind == PlaceKind::Client && !places::is_spk(&r.place.path)
        })
        .filter_map(|r| {
            let bytes = std::fs::read(&r.place.path).ok()?;
            studio_formats::sah::Sah::parse_with_keys(&bytes, &keys).ok()
        })
        .flat_map(|index| {
            let version = index.version;
            index
                .files()
                .into_iter()
                .map(|(name, _)| (name, version))
                .collect::<Vec<_>>()
        })
        // Episode 8 tables of newer clients than any data.sah names.
        .chain(NEWER_TABLES.iter().map(|n| (n.as_bytes().to_vec(), 1)))
        .collect()
}

/// The paths of tables only newer Episode 8 clients have, so a data.spk names them without an older client's index.
const NEWER_TABLES: [&str; 3] = [
    r"data\BinarySData\DBSigilData.SData",
    r"data\BinarySData\DBSigilEffectData.SData",
    r"data\BinarySData\DBWeaponSkinData.SData",
];

/// The clients opened before, the latest first: Home's Recent.
#[tauri::command]
pub fn legacy_places(state: State<'_, AppState>) -> Vec<RecentPlace> {
    state
        .profile
        .as_deref()
        .map(places::recent)
        .unwrap_or_default()
}

/// The folders of the open client `id`, the root first.
#[tauri::command]
pub fn legacy_tree(state: State<'_, AppState>, id: u64) -> CommandResult<Vec<FolderNode>> {
    tree_of(&state, id)
}

/// The files of folder `folder` of the open client `id`.
#[tauri::command]
pub fn legacy_folder(
    state: State<'_, AppState>,
    id: u64,
    folder: usize,
) -> CommandResult<Vec<ClientRow>> {
    folder_rows(&state, id, folder)
}

/// [`legacy_open`] on the app state: the client whose `data.sah` (or `data.saf`) is `picked`, opened read only (or
/// the one open at that file, answered before anything is read), and kept as a place in the local profile with the
/// index its tab shows. A client whose folder holds the profile, and key material ([`is_key_file`]), are refused before
/// anything is read or written.
#[cfg(test)]
pub(crate) fn open(state: &AppState, picked: &Path) -> CommandResult<ArchiveView> {
    open_with(state, picked, None)
}

/// [`open`], a `data.spk` with the user's key notes `notes`.
pub(crate) fn open_with(
    state: &AppState,
    picked: &Path,
    notes: Option<&Path>,
) -> CommandResult<ArchiveView> {
    if is_key_file(picked) {
        return Err(CommandError::new("invalid_input", KEY_FILE_REFUSED));
    }
    let profile = places::profile(state)?;
    let sah = places::sah_of(picked)?;
    let canonical = archive::canonical(&sah);
    let place = places::id_of(&canonical);
    places::refuse_under_client(&places::folder(profile, &place), &sah)?;
    if let Some(folder) = sah.parent() {
        crate::legacy::refuse_client_amid_work(state, folder)?;
    }
    let open = state
        .archives
        .read()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
        .iter()
        .find(|(_, a)| a.canonical == canonical)
        .map(|(id, a)| (*id, a.clone()));
    let (id, opened, kept) = match open {
        Some((id, opened)) => (id, opened, false),
        None => {
            let pack = if places::is_spk(&sah) {
                let notes = notes.ok_or_else(|| CommandError::new("spk_keys", SPK_KEYS_NEEDED))?;
                let keys = studio_formats::archive::spk::SpkKeys::from_notes(notes)?;
                ClientArchive::from_spk(&sah, &keys, &known_names(profile))?
            } else {
                let keys = crate::commands::prefs::sah_keys();
                ClientArchive::from_sah_with_keys(&sah, crate::legacy::build_pin::is_at, &keys)?
            };
            let rows = archive::build_rows(&pack);
            let opened = OpenArchive {
                pack,
                rows,
                canonical,
            };
            archive::keep_open(state, opened)?
        }
    };
    // The place records the index the open tab shows, never a later reading of data.sah.
    let client = opened.pack.client();
    let recorded = places::record(
        profile,
        &Place {
            id: place,
            kind: PlaceKind::Client,
            name: places::client_name(&sah),
            path: sah.clone(),
            opened_ms: now_ms(),
            index_sha256: hex::encode(client.index_sha256()),
            saf_bytes: client.saf_len(),
        },
    );
    if let Err(e) = recorded {
        if kept {
            archive::forget_open(state, id, &opened);
        }
        return Err(e);
    }
    if kept {
        tracing::info!(
            "opened the old client {} ({} files) without a project",
            sah.display(),
            opened.pack.entries().len()
        );
    }
    // What a studio killed in a save beside data.sah left there.
    crate::legacy::text::remove_leftovers(&sah);
    Ok(archive::archive_view(id, &sah, &opened))
}

/// [`legacy_tree`] on the app state.
pub(crate) fn tree_of(state: &AppState, id: u64) -> CommandResult<Vec<FolderNode>> {
    let archive = state.archive(id)?;
    let client = archive.pack.client();
    Ok(tree::nodes(client.index()))
}

/// [`legacy_folder`] on the app state.
pub(crate) fn folder_rows(
    state: &AppState,
    id: u64,
    folder: usize,
) -> CommandResult<Vec<ClientRow>> {
    tree::rows(&*state.archive(id)?, folder)
}
