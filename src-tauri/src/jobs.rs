//! Job events, sent to the UI while a job runs: `job-progress` (counts), `job-output` (a line a process wrote) and
//! `job-finished` (its end).

use std::path::PathBuf;

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub job_id: u64,
    pub label: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobFinished {
    pub job_id: u64,
    pub label: String,
    pub ok: bool,
    pub cancelled: bool,
    pub message: String,
    /// What an extraction did (`None` for other jobs, and for an extraction that stopped; one that went past failed
    /// entries has it, with `ok` false): a queue of extractions (a package's Extract all) adds these up instead of
    /// reading the message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extracted: Option<ExtractCounts>,
    /// The exit code of the last process a release job ran ([`crate::process::ProcessOutcome`]); `None` for other
    /// jobs, and for a process that never started.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The log of that process (`WORK\logs\<step>-<unix ms>.log`); `None` for other jobs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_path: Option<PathBuf>,
}

/// What an extract job wrote ([`studio_formats::archive::extract::ExtractReport`]).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtractCounts {
    /// Files written.
    pub written: usize,
    /// Entries left out because their file was already there.
    pub skipped: usize,
    /// Bytes written.
    pub bytes: u64,
}
