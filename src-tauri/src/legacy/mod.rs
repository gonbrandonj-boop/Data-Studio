//! Old Shaiya clients. Everything here works without a project: each client opened
//! is a place with its own work folder in the local profile ([`places`]), and its archive is shown as a tree
//! ([`tree`]). Its files are extracted, and a folder of them opens, with [`extract`].
//! The old server's Data folder and the database connections shown beside a client are its [`setup`].

use std::path::{Path, PathBuf};

use studio_formats::tables::Session;
use studio_formats::tables::legacy_layout::LAYOUT;

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

pub(crate) mod ani6;
// .sah and .patch opened by a double click, opt-in.
pub(crate) mod associate;
pub(crate) mod build;
pub(crate) mod build_pin;
pub(crate) mod build_record;
pub(crate) mod changes;
pub(crate) mod changes_table;
// A mesh into a new file in the other layout or scaled, .MLX sets, and a row's files renamed with it.
pub(crate) mod convert;
// Check client, read only.
pub(crate) mod check;
mod check_world;
pub(crate) mod client_map;
pub(crate) mod map_names;
// Connections to the old server's databases.
pub(crate) mod clone_icon;
pub(crate) mod clone_own;
pub(crate) mod clone_skin;
pub(crate) mod compare;
pub(crate) mod db;
pub(crate) mod evidence;
pub(crate) mod exact;
pub(crate) mod extract;
pub(crate) mod extracted;
pub(crate) mod file_format;
pub(crate) mod glb;
pub(crate) mod glb_forms;
pub(crate) mod glb_replace;
// An extracted folder's episode and the listing its patches count from.
pub(crate) mod faces;
pub(crate) mod find_records;
pub(crate) mod folder_facts;
mod groups;
mod hold;
pub(crate) mod import;
pub(crate) mod map_edit;
pub(crate) mod map_edit_dungeon;
pub(crate) mod map_edit_dungeon_draft;
pub(crate) mod map_edit_dungeon_floor;
#[cfg(test)]
mod map_edit_more_tests;
#[cfg(test)]
mod map_edit_replace_tests;
#[cfg(test)]
pub(crate) mod map_edit_tests;
mod map_held;
pub(crate) mod map_monsters;
pub(crate) mod map_sources;
#[cfg(test)]
mod map_sources_tests;
pub(crate) mod profiles;
// an old server's monsters in shStudio's file: its script, the client's list and the database beside it.
pub(crate) mod clip_doc;
pub(crate) mod docs_close;
pub(crate) mod kept_names;
pub(crate) mod list_look;
pub(crate) mod mesh_doc;
mod model_source;
pub(crate) mod monster_ex;
pub(crate) mod original;
pub(crate) mod paint_doc;
pub(crate) mod painted;
pub(crate) mod scene_doc;
pub(crate) mod scene_link;
pub(crate) mod step_keep;
pub(crate) mod step_write;
// A client's file opened outside the studio through a temporary copy.
pub(crate) mod icon_sheet;
pub(crate) mod outside;
pub(crate) mod own_format;
pub(crate) mod view_png;
// A client's table and the linked server's copy, paired.
pub(crate) mod pairs;
mod pairs_edits;
pub(crate) mod pairs_review;
mod pairs_save;
pub(crate) mod pairs_undo;
mod pairs_values;
pub(crate) mod patch;
pub(crate) mod patch_apply;
// One reading of an open client, kept until its change list moves.
pub(crate) mod per_client;
pub(crate) mod places;
mod rebase;
pub(crate) mod route;
pub(crate) mod row_files;
pub(crate) mod save;
pub(crate) mod sdata_tool;
// The old server's Data folder under a client's Server root.
pub(crate) mod server;
pub(crate) mod setup;
pub(crate) mod spk_copy;
pub(crate) mod tables;
pub(crate) mod translate;
mod translate_messages;
pub(crate) mod translations;
// The text editor and hex view of a client's files.
pub(crate) mod text;
pub(crate) mod tree;

#[cfg(test)]
mod beside_tests;
#[cfg(test)]
pub(crate) mod build_guard_tests;
#[cfg(test)]
mod build_pin_tests;
#[cfg(test)]
mod build_real_tests;
#[cfg(test)]
mod build_record_tests;
#[cfg(test)]
mod build_tests;
#[cfg(test)]
mod changes_more1_import_tests;
#[cfg(test)]
mod changes_more1_tests;
#[cfg(test)]
mod changes_more2_import_tests;
#[cfg(test)]
mod changes_more2_minor_tests;
#[cfg(test)]
mod changes_more2_tests;
#[cfg(test)]
mod changes_more3_minor_tests;
#[cfg(test)]
mod changes_more3_tests;
#[cfg(test)]
mod changes_more4_tests;
#[cfg(test)]
mod changes_real_tests;
#[cfg(test)]
mod changes_table_tests;
#[cfg(test)]
mod changes_tests;
#[cfg(test)]
mod check_assets_tests;
#[cfg(test)]
mod check_real_tests;
#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod check_world_tests;
#[cfg(test)]
mod client_map_real_tests;
#[cfg(test)]
mod client_map_tests;
#[cfg(test)]
mod db_menu_tests;
#[cfg(test)]
mod effect_edit_tests;
#[cfg(test)]
mod exact_real_tests;
#[cfg(test)]
mod exact_tests;
#[cfg(test)]
mod extract_real_tests;
#[cfg(test)]
mod extract_tests;
#[cfg(test)]
mod folder_facts_tests;
#[cfg(test)]
mod folder_view_tests;
#[cfg(test)]
mod format_menu_tests;
#[cfg(test)]
mod format_set_real_tests;
#[cfg(test)]
pub(crate) mod format_set_tests;
#[cfg(test)]
mod format_switch_tests;
#[cfg(test)]
mod format_tests;
#[cfg(test)]
mod icon_sheet_tests;
#[cfg(test)]
mod link_guard_tests;
#[cfg(test)]
mod lists_tests;
#[cfg(test)]
mod original_tests;
#[cfg(test)]
mod outside_more_tests;
#[cfg(test)]
mod outside_tests;
#[cfg(test)]
mod own_format_tests;
#[cfg(test)]
mod pairs_edits_tests;
#[cfg(test)]
mod pairs_review_tests;
#[cfg(test)]
mod pairs_tests;
#[cfg(test)]
mod patch_real_tests;
#[cfg(test)]
mod patch_tests;
#[cfg(test)]
mod place_tests;
#[cfg(test)]
mod quest_format_tests;
#[cfg(test)]
mod raw_format_tests;
#[cfg(test)]
mod raw_switch_tests;
#[cfg(test)]
pub(crate) mod real_tests;
#[cfg(test)]
mod refresh_follow_tests;
#[cfg(test)]
mod row_real_tests;
#[cfg(test)]
mod save_rebuild_tests;
#[cfg(test)]
mod server_more_tests;
#[cfg(test)]
mod server_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod spk_copy_tests;
#[cfg(test)]
mod spk_tests;
#[cfg(test)]
mod stage_real_tests;
#[cfg(test)]
mod tables_groups_tests;
#[cfg(test)]
mod tables_languages_tests;
#[cfg(test)]
pub(crate) mod tables_own_columns_tests;
#[cfg(test)]
mod tables_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod translate_tests;
#[cfg(test)]
mod translations_tests;

/// Why a table read through the built-in layout is read only (plain words).
/// It is edited in its old client, whose change list keeps its saves, and as a file on the disk; it is read
/// only in any other archive ([`route::read_only`]).
pub(crate) const BUILT_IN: &str = "An old client's table is edited in its client or as a file from your disk; here it opens read only";

/// [`BUILT_IN`] when `session` is in the built-in layout, whose id is reserved: no table in it is saved through its
/// table document ([`route::refuse`]).
pub(crate) fn built_in(session: &Session) -> Option<&'static str> {
    (session.doc.layout_id == LAYOUT).then_some(BUILT_IN)
}

/// The folders of the old clients open now (each one's `data.sah` folder; an extracted folder's own):
/// only their own Save writes there.
pub(crate) fn client_folders(state: &AppState) -> CommandResult<Vec<PathBuf>> {
    Ok(state
        .archives
        .read()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
        .values()
        .filter_map(|a| match a.pack.client().is_folder() {
            true => Some(a.pack.path().to_path_buf()),
            false => a.pack.path().parent().map(Path::to_path_buf),
        })
        .collect())
}

/// The folder of the client open as `id`: its `data.sah`'s folder; an extracted folder's own.
pub(crate) fn client_folder(state: &AppState, id: u64) -> CommandResult<PathBuf> {
    let archives = state
        .archives
        .read()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?;
    let archive = archives
        .get(&id)
        .ok_or_else(|| CommandError::not_found(format!("client {id} is not open")))?;
    let path = archive.pack.path();
    Ok(match archive.pack.client().is_folder() {
        true => path.to_path_buf(),
        false => path
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf),
    })
}

/// The nearest folder at or above `path` (made absolute) that holds an old client's `data.sah` or `data.saf`, as spelled,
/// else at or above its nearest folder that is there as Windows resolves it (a junction, a subst drive or an 8.3 name
/// leads into a client too). The one check the extraction, the SData tool, a build and a patch
/// share.
pub(crate) fn client_at_or_above(path: &Path) -> Option<PathBuf> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let real = path
        .ancestors()
        .find_map(|dir| std::fs::canonicalize(dir).ok());
    let holds_pair = |dir: &&Path| {
        ["data.sah", "data.saf"].iter().any(|n| {
            studio_formats::disk::below(dir, n)
                .symlink_metadata()
                .is_ok()
        })
    };
    let spelled = path.ancestors().find(holds_pair);
    spelled
        .or_else(|| {
            real.as_deref()
                .and_then(|real| real.ancestors().find(holds_pair))
        })
        .map(Path::to_path_buf)
}

/// Refuses `target` (a file or folder the studio would write) in or under the folder of an old client open now: only
/// the client's own saves write there (its Save, and the text editor's files beside data.sah). `what` starts the
/// words. Also, on a PC that runs the live game, any write into an old server's Data folder linked to a client (by
/// where it lies, for every export, copy and build).
pub(crate) fn refuse_into_clients(
    state: &AppState,
    target: &Path,
    what: &str,
) -> CommandResult<()> {
    refuse_into(&client_folders(state)?, target, what)?;
    server::may_save(state, target).map(|_| ())
}

/// [`refuse_into_clients`] against the client folders `clients`.
fn refuse_into(clients: &[PathBuf], target: &Path, what: &str) -> CommandResult<()> {
    match clients
        .iter()
        .find(|folder| crate::project::depth_below(target, folder).is_some())
    {
        Some(folder) => Err(CommandError::new(
            "invalid_input",
            format!(
                "{what} {} is inside the old client's folder {}: the studio never writes there. Close the \
                 client's tab here, or choose a folder outside it.",
                target.display(),
                folder.display()
            ),
        )),
        None => Ok(()),
    }
}

/// Refuses `project` when its folder, or the folder of extracted files it edits, lies in or under an open client's
/// folder, or when that folder of extracted files holds an open client (the project would delete or
/// replace the client's own files): the studio writes into both. A place's folder of extracted files may lie in a
/// client's: its writes never reach data.sah, data.saf or a program.
pub(crate) fn refuse_project_into_clients(
    state: &AppState,
    project: &crate::project::Project,
) -> CommandResult<()> {
    refuse_project_in(&client_folders(state)?, project)
}

/// [`refuse_project_into_clients`] against the client folders `clients` (taken before a blocking open), for
/// a `place`'s project or another.
pub(crate) fn refuse_project_in(
    clients: &[PathBuf],
    project: &crate::project::Project,
) -> CommandResult<()> {
    refuse_into(clients, &project.dir, "The project folder")
}

/// Refuses the folder of extracted files `root` when it holds one of the open clients' folders `clients`.
pub(crate) fn refuse_holding_client(clients: &[PathBuf], root: &Path) -> CommandResult<()> {
    match clients
        .iter()
        .find(|client| crate::project::depth_below(client, root).is_some())
    {
        Some(client) => Err(CommandError::new(
            "invalid_input",
            format!(
                "The folder of extracted files {} holds the old client {} open here: the studio writes into that \
                 folder, so it does not open while that client is open. Close the client's tab first.",
                root.display(),
                client.display()
            ),
        )),
        None => Ok(()),
    }
}

/// Refuses to open the old client in `client` (its folder) when the studio writes into a folder there: the open
/// project's folder, or the folder of extracted files it edits, in or under the client's folder, or holding it; the
/// world folder, the world's backup folder or WORK in or under it. A place's folder of extracted files may lie in the
/// client's.
pub(crate) fn refuse_client_amid_work(state: &AppState, client: &Path) -> CommandResult<()> {
    let mut written: Vec<(PathBuf, &str)> = Vec::new();
    if let Ok(project) = state.project() {
        written.push((project.dir, "the open project's folder"));
    }
    match written
        .iter()
        .find(|(path, _)| crate::project::depth_below(path, client).is_some())
    {
        Some((path, what)) => Err(CommandError::new(
            "invalid_input",
            format!(
                "This client's folder {} holds {what}, {}: the studio writes there, so it does not open this \
                 client while that is so.",
                client.display(),
                path.display()
            ),
        )),
        None => Ok(()),
    }
}
