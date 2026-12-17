//! Make patch, Open a patch, Apply patches and Show in Explorer as commands. Making one is checked
//! before it starts, then runs as a job whose progress and end arrive as its events; a patch of a folder reads that
//! folder inside its job, so a Cancel stops it there too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use studio_formats::sah::build::Step;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{CommandError, CommandResult};
use crate::jobs::{JobFinished, JobProgress};
use crate::legacy::changes::ClientChanges;
use crate::legacy::patch::{self, PatchFrom, PatchPlan};
use crate::legacy::patch_apply::{self, PatchView, Shown};
use crate::state::AppState;
use crate::state::on_state;

/// A patch being made: its job, and the patch, there once the job ends well.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MakingPatch {
    pub job_id: u64,
    pub patch: PathBuf,
}

/// What a patch of the open client `id`'s saved changes since its last patch would hold.
#[tauri::command]
pub async fn legacy_patch_plan(app: AppHandle, id: u64) -> CommandResult<PatchPlan> {
    on_state(&app, move |state| patch::plan(state, id)).await
}

/// Makes patch `number` of `from` in the folder `out`, dated `at` (the local time, `2026-12-11 14.05.33`).
#[tauri::command]
pub async fn legacy_patch_make(
    app: AppHandle,
    from: PatchFrom,
    out: PathBuf,
    number: u32,
    at: String,
) -> CommandResult<MakingPatch> {
    let checked = from.clone();
    let checked_out = out.clone();
    let target = on_state(&app, move |state| {
        patch::checked(state, &checked, &checked_out, number)
    })
    .await?;
    let (job_id, cancel): (u64, Arc<AtomicBool>) = app.state::<AppState>().register_job();
    let label = patch::LABEL.to_owned();
    tracing::info!("{label}: started");
    let making = MakingPatch {
        job_id,
        patch: target.clone(),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let worker = app.clone();
        let ended = patch::making(&worker.state::<AppState>(), &from, &out, number, &cancel)
            .and_then(|made| {
                let Some(made) = made else {
                    let folder = target.parent().unwrap_or(&target).display();
                    return Ok((
                        format!("Cancelled: nothing was written into {folder}"),
                        true,
                    ));
                };
                let mut last = 0;
                let tell = |step, done, total: usize| {
                    let done = if step == Step::ReadingBack {
                        total + done
                    } else {
                        done
                    };
                    if done == 2 * total || done - last >= (total / 100).max(1) {
                        last = done;
                        let progress = JobProgress {
                            job_id,
                            label: label.clone(),
                            done,
                            total: 2 * total,
                        };
                        let _ = app.emit("job-progress", progress);
                    }
                };
                let written = patch::run(&made, &at, &cancel, tell)?;
                Ok((patch::message(&made, &written), written.cancelled))
            });
        let (ok, cancelled, message) = match ended {
            Ok((message, cancelled)) => (true, cancelled, message),
            Err(e) => (false, false, e.message),
        };
        tracing::info!("{label}: {message}");
        let finished = JobFinished {
            job_id,
            label,
            ok,
            cancelled,
            message,
            extracted: None,
            exit_code: None,
            log_path: None,
        };
        let _ = app.emit("job-finished", finished);
        app.state::<AppState>().finish_job(job_id);
    });
    Ok(making)
}

/// The patch `path`, read only; with the open client `id`, which of its files it replaces.
#[tauri::command]
pub async fn legacy_patch_open(
    app: AppHandle,
    path: PathBuf,
    id: Option<u64>,
) -> CommandResult<PatchView> {
    on_state(&app, move |state| patch_apply::open(state, &path, id)).await
}

/// Applies `patches` (each as it was shown) to the open client `id`'s change list, in their number order.
#[tauri::command]
pub async fn legacy_patch_apply(
    app: AppHandle,
    id: u64,
    seen: String,
    patches: Vec<Shown>,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| {
        patch_apply::apply(state, id, &seen, &patches)
    })
    .await
}

/// The folder of the patch `path` in Explorer.
#[tauri::command]
pub async fn legacy_patch_show(path: PathBuf) -> CommandResult<()> {
    shown_folder(&path).and_then(crate::process::show_folder)
}

/// The folder of `path`, an absolute `.patch` file that is there.
fn shown_folder(path: &Path) -> CommandResult<&Path> {
    let is_patch = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("patch"));
    match path.parent() {
        Some(folder) if path.is_absolute() && is_patch && path.is_file() => Ok(folder),
        _ => Err(CommandError::new(
            "invalid_input",
            format!("{} is not a patch that is there", path.display()),
        )),
    }
}
