//! An open client's asset index: its files by what a map or a creature names them as, each kind in its own folder
//! (`studio_formats::archive::assets`). It is made once for the client: in the background as the client opens
//! ([`index_in_background`]), else on the thread of the command that first asks for it (never the window's), and kept
//! until the client's change list moves: a file staged, or a client saved and opened again, makes the next asking
//! index it again. Nothing here writes.
//!
//! The index holds the files the client has now. A file its change list only adds has no entry yet, and is in the
//! index once the client is saved; one the list renames is found by the lookups that ask the list first
//! ([`crate::legacy::row_files::renamed_now`]).

use std::sync::Arc;

use serde::Serialize;
use studio_formats::archive::assets::{AssetIndex, CategorySummary, DuplicateSummary};
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::legacy::per_client::PerClient;
use crate::state::{AppState, on_state};

/// The most clients whose index is kept; the oldest goes first.
const KEPT: usize = 8;
/// The most file names in more than one folder one answer lists; [`AssetsSummary::duplicate_names`] counts them all.
const MOST_DUPLICATES: usize = 1000;

static INDEXES: PerClient<AssetIndex> = PerClient::new(KEPT);

/// The asset index of the open client `archive_id`: made at the first asking, kept until its change list moves.
pub(crate) fn assets_of(state: &AppState, archive_id: u64) -> CommandResult<Arc<AssetIndex>> {
    INDEXES.get(state, archive_id, |archive| {
        Ok(AssetIndex::of_archive(&archive.pack))
    })
}

/// Makes the asset index of the client `archive_id` on a thread of its own as the client opens, so the first map,
/// report or check that asks for it finds it made. Nothing waits for it. A reading that fails here is not kept: the
/// first asking reads again, and says why in its own answer.
pub(crate) fn index_in_background(app: &AppHandle, archive_id: u64) {
    use tauri::Manager;
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        drop(assets_of(&app.state::<AppState>(), archive_id));
    });
}

/// A client's asset index for display.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetsSummary {
    /// The files indexed, of a category or of none.
    pub files: usize,
    /// Every category with its folder as the studio's readers name it, the spellings of it the client has (with a root
    /// `data` when its files stand under one) and its files.
    pub categories: Vec<CategorySummary>,
    /// How many file names stand in more than one folder.
    pub duplicate_names: usize,
    /// The first of them, in the client's order, each with its files' entries and paths.
    pub duplicates: Vec<DuplicateSummary>,
}

/// [`legacy_assets`] on the app state.
pub(crate) fn summary(state: &AppState, archive_id: u64) -> CommandResult<AssetsSummary> {
    let mut all = assets_of(state, archive_id)?.summary();
    let duplicate_names = all.duplicates.len();
    all.duplicates.truncate(MOST_DUPLICATES);
    Ok(AssetsSummary {
        files: all.files,
        categories: all.categories,
        duplicate_names,
        duplicates: all.duplicates,
    })
}

/// The asset index of the client `archive_id` in counts and words: its categories, how the client spells each one's
/// folder, each one's files, and the file names that stand in more than one folder.
#[tauri::command]
pub async fn legacy_assets(app: AppHandle, archive_id: u64) -> CommandResult<AssetsSummary> {
    on_state(&app, move |state| summary(state, archive_id)).await
}

#[cfg(test)]
#[path = "legacy_assets_tests.rs"]
mod tests;
