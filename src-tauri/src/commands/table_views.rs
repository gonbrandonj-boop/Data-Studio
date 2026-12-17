//! Saved table view commands. The views live in the open project's folder; with no project there are none (and
//! reading says so rather than failing).

use tauri::State;

use crate::error::CommandResult;
use crate::state::AppState;
use crate::table_views::{self as views, SavedView, ViewsOf};

#[tauri::command]
pub fn table_views(state: State<'_, AppState>, key: String) -> CommandResult<ViewsOf> {
    let dir = state.project().ok().map(|p| p.dir);
    Ok(views::views_of(dir.as_deref(), &key))
}

/// Applies `f` to the project's views file, then answers with `key`'s views.
fn change(
    state: &AppState,
    key: &str,
    f: impl FnOnce(&mut views::ViewsFile) -> CommandResult<()>,
) -> CommandResult<ViewsOf> {
    let dir = state.project()?.dir;
    views::update(&dir, f)?;
    Ok(views::views_of(Some(&dir), key))
}

#[tauri::command]
pub fn table_views_put(
    state: State<'_, AppState>,
    key: String,
    view: SavedView,
) -> CommandResult<ViewsOf> {
    change(&state, &key, |f| views::put(f, &key, view))
}

#[tauri::command]
pub fn table_views_delete(
    state: State<'_, AppState>,
    key: String,
    id: String,
) -> CommandResult<ViewsOf> {
    change(&state, &key, |f| views::remove(f, &key, &id))
}

#[tauri::command]
pub fn table_views_activate(
    state: State<'_, AppState>,
    key: String,
    id: Option<String>,
) -> CommandResult<ViewsOf> {
    change(&state, &key, |f| views::set_active(f, &key, id))
}
