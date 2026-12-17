//! Rebuild, Build from a folder and New client as commands: each is checked before it starts, then
//! runs as a job whose progress and end arrive as its events. The page asks "Open it?" once one ends well. A build
//! from a folder reads that folder inside its job, so a Cancel stops it there too.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use studio_formats::sah::build::Step;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::CommandResult;
use crate::jobs::{JobFinished, JobProgress};
use crate::legacy::build::{self, Plan};
use crate::state::AppState;
use crate::state::on_state;

/// A build that started: its job, and the new client's `data.sah`, there once the job ends well. What it wrote and
/// left out is in the job's last words.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Building {
    pub job_id: u64,
    pub sah: PathBuf,
}

/// Rebuilds the open client `id` into the folder `out`.
#[tauri::command]
pub async fn legacy_rebuild(app: AppHandle, id: u64, out: PathBuf) -> CommandResult<Building> {
    let plan = on_state(&app, move |state| build::rebuild(state, id, &out)).await?;
    let (sah, label) = (plan.out.chosen.join("data.sah"), plan.label.clone());
    Ok(start(app, sah, label, move |_| Ok(Some(plan))))
}

/// Builds a client of the files below `input` into the folder `out`, for the target `episode` (4, 5, 6 or 8): the
/// checks that need no listing first, then the folder is read in the job.
#[tauri::command]
pub async fn legacy_build(
    app: AppHandle,
    input: PathBuf,
    episode: u8,
    out: PathBuf,
) -> CommandResult<Building> {
    let (input, out) = on_state(&app, move |state| {
        build::folder_checked(state, &input, episode, &out)
            .map(|(input, out, _)| (input.chosen, out.chosen))
    })
    .await?;
    let (sah, label) = (out.join("data.sah"), build::FOLDER_LABEL.to_owned());
    let worker = app.clone();
    Ok(start(app, sah, label, move |cancel| {
        build::from_folder(&worker.state::<AppState>(), &input, episode, &out, cancel)
    }))
}

/// Makes a new empty client in the folder `out`, for the target `episode` (4, 5, 6 or 8).
#[tauri::command]
pub async fn legacy_new_client(
    app: AppHandle,
    episode: u8,
    out: PathBuf,
) -> CommandResult<Building> {
    let plan = on_state(&app, move |state| build::new_client(state, episode, &out)).await?;
    let (sah, label) = (plan.out.chosen.join("data.sah"), plan.label.clone());
    Ok(start(app, sah, label, move |_| Ok(Some(plan))))
}

/// Runs the plan `plan` makes (`None`: a Cancel came first) as a job called `label`. Progress counts each file
/// written, then each read back: `done` runs to twice the files.
fn start(
    app: AppHandle,
    sah: PathBuf,
    label: String,
    plan: impl FnOnce(&AtomicBool) -> CommandResult<Option<Plan>> + Send + 'static,
) -> Building {
    let (job_id, cancel): (u64, Arc<AtomicBool>) = app.state::<AppState>().register_job();
    tracing::info!("{label}: started");
    let building = Building {
        job_id,
        sah: sah.clone(),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let ended = plan(&cancel).and_then(|plan| {
            let Some(plan) = plan else {
                let out = sah.parent().unwrap_or(&sah).display();
                return Ok((format!("Cancelled: nothing was written into {out}"), true));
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
            let ran = build::run(&plan, &cancel, tell)?;
            Ok((build::message(&plan, &ran), ran.written.cancelled))
        });
        let (ok, cancelled, message) = match ended {
            // A cancel is no failure (as World import's): the dialog tells it apart by `cancelled`.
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
    building
}
