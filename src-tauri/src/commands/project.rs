//! Project commands: a client's work kept as a project, opened, set and listed as recent.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::error::{CommandError, CommandResult};
use crate::project::{Project, manifest_file, now_ms};
use crate::state::AppState;

const RECENT_FILE: &str = "recent-projects.json";
const RECENT_MAX: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub name: String,
    pub dir: PathBuf,
    pub opened_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    #[serde(flatten)]
    pub project: Project,
    /// The episode set for it (4, 5, 6 or 8), or `None` when none is.
    pub episode: Option<u8>,
}

pub(crate) fn view(project: Project) -> ProjectView {
    ProjectView {
        episode: crate::legacy::places::episode(&project.dir),
        project,
    }
}

fn recent_path(app: &AppHandle) -> CommandResult<PathBuf> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| CommandError::new("io", format!("no config folder: {e}")))?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(RECENT_FILE))
}

fn read_recent(app: &AppHandle) -> Vec<RecentProject> {
    recent_path(app)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn remember(app: &AppHandle, project: &Project) {
    let mut list = read_recent(app);
    list.retain(|r| r.dir != project.dir);
    list.insert(
        0,
        RecentProject {
            name: project.manifest.name.clone(),
            dir: project.dir.clone(),
            opened_ms: now_ms(),
        },
    );
    list.truncate(RECENT_MAX);
    if let (Ok(path), Ok(text)) = (recent_path(app), serde_json::to_string_pretty(&list))
        && let Err(e) = studio_formats::archive::extract::write_atomically(&path, text.as_bytes())
    {
        tracing::warn!("could not save the recent projects list: {e}");
    }
}

/// Runs `work` on a blocking thread: a command without `async` runs on the main thread and would freeze the window.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| CommandError::new("internal", format!("project task failed: {e}")))?
}

/// Makes `project` the open one and remembers it.
pub(crate) fn activate(
    app: &AppHandle,
    state: &AppState,
    project: Project,
) -> CommandResult<ProjectView> {
    crate::legacy::refuse_project_into_clients(state, &project)?;
    remember(app, &project);
    tracing::info!(
        "project \"{}\" opened from {}",
        project.manifest.name,
        project.dir.display()
    );
    set_open(state, &project)?;
    Ok(view(project))
}

/// Makes `project` the open one. The clients already open stay open.
pub(crate) fn set_open(state: &AppState, project: &Project) -> CommandResult<()> {
    state.clear_documents();
    *state
        .project
        .write()
        .map_err(|_| CommandError::new("internal", "project lock poisoned"))? =
        Some(project.clone());
    // Once more now that the project is the new one: a table that began to open in between is opened again, in the
    // code page that is this project's.
    state.bump_change_generation();
    Ok(())
}

#[tauri::command]
pub async fn project_open(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<ProjectView> {
    let clients = crate::legacy::client_folders(&state)?;
    let profile = state.profile.clone();
    let project = blocking(move || opened(&path, &clients, profile.as_deref())).await?;
    activate(&app, &state, project)
}

/// What [`project_open`] opens of the project at `path`, its checks made first: none of the open clients' folders
/// `clients` is in it. The client's place follows it, wherever it was moved.
pub(crate) fn opened(
    path: &Path,
    clients: &[PathBuf],
    profile: Option<&Path>,
) -> CommandResult<Project> {
    let project = Project::open(path)?;
    crate::legacy::refuse_project_in(clients, &project)?;
    crate::legacy::original::adopt(crate::legacy::places::profile_of(profile)?, &project)?;
    Ok(project)
}

/// "Keep as a project…": moves the work of the client whose data.sah (or data.saf) is `path` into the empty or new folder
/// `dir` ([`crate::legacy::original::keep`]) and opens it as the open project.
#[tauri::command]
pub async fn project_keep_client(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    dir: PathBuf,
) -> CommandResult<ProjectView> {
    let project = crate::state::on_state(&app, move |state| {
        crate::legacy::original::keep(state, &path, &dir)
    })
    .await?;
    activate(&app, &state, project)
}

/// The open project's episode: 4, 5, 6 or 8, or `None` for none.
#[tauri::command]
pub fn project_set_episode(
    state: State<'_, AppState>,
    episode: Option<u8>,
) -> CommandResult<ProjectView> {
    let project = state.project()?;
    crate::legacy::places::set_episode(&project.dir, episode)?;
    Ok(view(project))
}

/// The code pages text may be read in, label and name ([`studio_formats::tables::text::CODE_PAGES`]).
#[tauri::command]
pub fn project_code_pages() -> Vec<(&'static str, &'static str)> {
    studio_formats::tables::text::CODE_PAGES.to_vec()
}

#[tauri::command]
pub fn project_current(state: State<'_, AppState>) -> CommandResult<Option<ProjectView>> {
    Ok(state.project.read().ok().and_then(|p| p.clone()).map(view))
}

#[tauri::command]
pub fn project_close(state: State<'_, AppState>) -> CommandResult<()> {
    state.clear_documents();
    if let Ok(mut project) = state.project.write() {
        *project = None;
    }
    state.bump_change_generation();
    Ok(())
}

#[tauri::command]
pub fn project_recent(app: AppHandle) -> Vec<RecentProject> {
    read_recent(&app)
        .into_iter()
        .filter(|r| manifest_file(&r.dir).is_file() && Project::open(&r.dir).is_ok())
        .collect()
}
