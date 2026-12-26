//! Checks of the whole game's data, run as jobs that Cancel stops. They only read.

pub mod effect_users;
pub mod files;
pub mod graph;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod graph_fixture;
pub mod guard;
pub mod links;
pub(crate) mod maps;
pub mod repair;
pub mod rules;
pub mod used;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{CommandError, CommandResult};
use crate::jobs::{JobFinished, JobProgress};
use crate::state::AppState;

/// A finished check, sent just before its job's end.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Checked<T> {
    job_id: u64,
    check: T,
}

/// Runs `work` as the job `label`, off the main thread; its id. `work` gives the check and its words, sent as `event`;
/// `None` once its flag says that it was cancelled.
pub(crate) fn start<T: Clone + Serialize>(
    app: AppHandle,
    label: &'static str,
    event: &'static str,
    work: impl FnOnce(
        &AppState,
        &AtomicBool,
        &mut dyn FnMut(usize, usize),
    ) -> CommandResult<Option<(T, String)>>
    + Send
    + 'static,
) -> u64 {
    let (job_id, cancel) = app.state::<AppState>().register_job();
    tauri::async_runtime::spawn_blocking(move || {
        let mut tell = |done, total| {
            let progress = JobProgress {
                job_id,
                label: label.to_owned(),
                done,
                total,
            };
            let _ = app.emit("job-progress", progress);
        };
        // A panic ends the job with words, not "running" for ever (as `legacy::check`).
        let run = AssertUnwindSafe(|| work(&app.state::<AppState>(), &cancel, &mut tell));
        let ended = catch_unwind(run).unwrap_or_else(|_| {
            Err(CommandError::new(
                "internal",
                "The check stopped on an error of the studio's. Nothing was written.",
            ))
        });
        let (ok, cancelled, message) = match ended {
            Ok(Some((check, message))) => {
                let _ = app.emit(event, Checked { job_id, check });
                (true, false, message)
            }
            Ok(None) => (true, true, "Cancelled".to_owned()),
            Err(e) => (false, false, e.message),
        };
        tracing::info!("{label}: {message}");
        let finished = JobFinished {
            job_id,
            label: label.to_owned(),
            ok,
            cancelled,
            message,
            extracted: None,
            exit_code: None,
            log_path: None,
        };
        let _ = app.emit("job-finished", &finished);
        app.state::<AppState>().finish_job(job_id);
    });
    job_id
}
