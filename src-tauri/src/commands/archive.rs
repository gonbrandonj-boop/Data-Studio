//! Archive commands: paginated listing, entry detail, preview bytes, extraction.

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::archive::ClientArchive;
use studio_formats::archive::extract::{ExtractOptions, ExtractReport};
use studio_formats::crypto::sha256;
use studio_formats::registry::{FormatCategory, FormatInfo, classify};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, State};

use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, EntryRow, OpenArchive};

// The job events live in `crate::jobs`; the views that send them import them from here.
pub use crate::jobs::{ExtractCounts, JobFinished, JobProgress};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveView {
    pub id: u64,
    pub path: PathBuf,
    pub entry_count: usize,
    pub total_size: u64,
    pub extensions: Vec<(String, usize)>,
    /// Entries per registry format id, most frequent first; `unknown`
    /// counts the entries nothing identified.
    pub formats: Vec<(String, usize)>,
    /// What its tree's header shows.
    pub client: Option<crate::legacy::tree::ClientFacts>,
}

/// Counts `keys` and lists them most frequent first (ties in key order).
fn counted<'a>(keys: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
    for key in keys {
        *counts.entry(key).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().map(|(k, n)| (k.to_owned(), n)).collect();
    counts.sort_by_key(|e| std::cmp::Reverse(e.1));
    counts
}

/// What the Type column shows, as a sort key: the name's extension, else the format found by content, else nothing
/// (shown as "—"), in that group order.
fn type_key(row: &EntryRow) -> (u8, &str) {
    if !row.extension.is_empty() {
        (0, &row.extension)
    } else if row.format_id != "unknown" {
        (1, row.format_id)
    } else {
        (2, "")
    }
}

/// The listing rows of `pack`.
pub(crate) fn build_rows(pack: &ClientArchive) -> Vec<EntryRow> {
    (0..pack.entries().len())
        .map(|i| entry_row(pack, i))
        .collect()
}

/// The listing row of entry `i` of `pack`.
pub(crate) fn entry_row(pack: &ClientArchive, i: usize) -> EntryRow {
    let entry = &pack.entries()[i];
    let name = pack.display_name(i);
    let file = name.rsplit('\\').next().unwrap_or(&name);
    let extension = file
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let info = classify(&name, None);
    EntryRow {
        index: i,
        name_lower: name.to_lowercase(),
        folder: studio_formats::file_name::decode_ansi(&entry.folder),
        extension,
        size: entry.size,
        format_id: info.id,
        category: info.category,
        name,
    }
}

/// Entries per extension, most frequent first, `(none)` counting the names without one.
pub(crate) fn extension_counts(rows: &[EntryRow]) -> Vec<(String, usize)> {
    counted(rows.iter().map(|row| {
        if row.extension.is_empty() {
            "(none)"
        } else {
            row.extension.as_str()
        }
    }))
}

/// Entries per registry format id, most frequent first.
pub(crate) fn format_counts(rows: &[EntryRow]) -> Vec<(String, usize)> {
    counted(rows.iter().map(|row| row.format_id))
}

pub(crate) fn archive_view(id: u64, path: &std::path::Path, archive: &OpenArchive) -> ArchiveView {
    let extensions = extension_counts(&archive.rows);
    let formats = format_counts(&archive.rows);
    ArchiveView {
        id,
        path: path.to_path_buf(),
        entry_count: archive.rows.len(),
        total_size: archive.rows.iter().map(|r| r.size).sum(),
        extensions,
        formats,
        client: crate::legacy::tree::facts(archive),
    }
}

/// `path` as open archives are compared: canonical, or as given when it cannot be resolved.
pub(crate) fn canonical(path: &std::path::Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The open archive of the file whose canonical path is `canonical`, if any. An opened folder that is gone has no
/// canonical path: it is found as it was opened.
fn find_open(
    archives: &std::collections::HashMap<u64, Arc<OpenArchive>>,
    canonical: &std::path::Path,
) -> Option<(u64, Arc<OpenArchive>)> {
    archives
        .iter()
        .find(|(_, a)| a.canonical == canonical || a.pack.path() == canonical)
        .map(|(id, a)| (*id, a.clone()))
}

/// Keeps `archive` open under a new id, unless an archive of the same file was kept while it was being opened (two
/// opens of one client at once): that one is returned and `archive` dropped, so a
/// file is open once. The bool says whether `archive` was kept.
pub(crate) fn keep_open(
    state: &AppState,
    archive: OpenArchive,
) -> CommandResult<(u64, Arc<OpenArchive>, bool)> {
    let mut archives = state
        .archives
        .write()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?;
    if let Some((id, existing)) = find_open(&archives, &archive.canonical) {
        return Ok((id, existing, false));
    }
    let id = state.next_id();
    let archive = Arc::new(archive);
    archives.insert(id, archive.clone());
    Ok((id, archive, true))
}

/// Drops archive `id` again, if it is still `archive` (just kept, then refused).
pub(crate) fn forget_open(state: &AppState, id: u64, archive: &Arc<OpenArchive>) {
    if let Ok(mut archives) = state.archives.write()
        && archives.get(&id).is_some_and(|a| Arc::ptr_eq(a, archive))
    {
        archives.remove(&id);
    }
}

#[tauri::command]
pub fn archive_close(state: State<'_, AppState>, id: u64) -> CommandResult<()> {
    close(&state, id)
}

/// [`archive_close`] on the app state.
pub(crate) fn close(state: &AppState, id: u64) -> CommandResult<()> {
    // The archive goes first: an editor opening one of its entries checks, under its document lock, that the archive
    // is still open before inserting its document, so nothing new is inserted once the documents are dropped next.
    // (Their unsaved work was confirmed away by the UI.)
    if let Ok(archive) = state.archive(id) {
        // The saves Undo could step back over were its tabs': they go with it.
        crate::legacy::map_edit::steps::forget(&archive.canonical);
    }
    state
        .archives
        .write()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?
        .remove(&id);
    state.drop_archive_documents(id);
    state.map_names.forget(id);
    state.graphs.forget(id);
    crate::legacy::route::page_of::forget(state, id);
    state.bump_change_generation();
    Ok(())
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryQuery {
    pub text: String,
    pub extension: Option<String>,
    pub category: Option<FormatCategory>,
    /// Only entries identified as one of these formats.
    pub formats: Option<Vec<String>>,
    pub offset: usize,
    pub limit: usize,
    pub sort: Option<String>,
    pub descending: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryRowView {
    pub index: usize,
    pub name: String,
    pub folder: String,
    pub extension: String,
    pub size: u64,
    pub format_id: &'static str,
    pub category: FormatCategory,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPage {
    pub total: usize,
    pub offset: usize,
    pub rows: Vec<EntryRowView>,
}

/// The rows `query` keeps, in its order: its text (in the lower-case path), extension, category and formats filters,
/// then its sort (`size`, `type`, `name`; `match`: the best matches of the text first, [`match_rank`]; otherwise the
/// rows' own order), reversed when `descending`. The caller pages the result ([`page_size`]).
pub(crate) fn select<'a>(rows: &'a [EntryRow], query: &EntryQuery) -> Vec<&'a EntryRow> {
    let text = query.text.trim().to_lowercase();
    let mut matched: Vec<&EntryRow> = rows
        .iter()
        .filter(|r| text.is_empty() || r.name_lower.contains(&text))
        .filter(|r| {
            query
                .extension
                .as_ref()
                .is_none_or(|e| e.eq_ignore_ascii_case(&r.extension))
        })
        .filter(|r| query.category.is_none_or(|c| c == r.category))
        .filter(|r| {
            query
                .formats
                .as_ref()
                .is_none_or(|f| f.iter().any(|x| x == r.format_id))
        })
        .collect();
    match query.sort.as_deref() {
        Some("size") => matched.sort_by_key(|r| r.size),
        Some("type") => matched.sort_by(|a, b| {
            type_key(a)
                .cmp(&type_key(b))
                .then(a.name_lower.cmp(&b.name_lower))
        }),
        Some("name") => matched.sort_by(|a, b| a.name_lower.cmp(&b.name_lower)),
        Some("match") => matched.sort_by_cached_key(|r| match_rank(&r.name_lower, &text)),
        _ => {}
    }
    if query.descending {
        matched.reverse();
    }
    matched
}

/// How well `path` is what `text` names, 0 the best: the path itself, the end of it from a folder on (a whole file name),
/// a file name without its ending, its start, a part of it, a folder. Both in lower case.
fn match_rank(path: &str, text: &str) -> u8 {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let ends_whole = path
        .strip_suffix(text)
        .is_some_and(|folder| folder.ends_with(['\\', '/']));
    if path == text {
        0
    } else if ends_whole {
        1
    } else if name.rsplit_once('.').is_some_and(|(stem, _)| stem == text) {
        2
    } else if name.starts_with(text) {
        3
    } else if name.contains(text) {
        4
    } else {
        5
    }
}

/// The rows a page holds at most: `limit`, 0 meaning 200, never more than 2000.
pub(crate) fn page_size(limit: usize) -> usize {
    if limit == 0 { 200 } else { limit.min(2000) }
}

/// Off the window's thread: a large client's rows take some milliseconds to look through, and more to sort.
#[tauri::command]
pub async fn archive_entries(
    state: State<'_, AppState>,
    id: u64,
    query: EntryQuery,
) -> CommandResult<EntryPage> {
    let archive = state.archive(id)?;
    tauri::async_runtime::spawn_blocking(move || entry_page(&archive, &query))
        .await
        .map_err(|e| CommandError::new("internal", format!("search task failed: {e}")))
}

fn entry_page(archive: &OpenArchive, query: &EntryQuery) -> EntryPage {
    let matched = select(&archive.rows, query);
    let limit = page_size(query.limit);
    let rows = matched
        .iter()
        .skip(query.offset)
        .take(limit)
        .map(|r| EntryRowView {
            index: r.index,
            name: r.name.clone(),
            folder: r.folder.clone(),
            extension: r.extension.clone(),
            size: r.size,
            format_id: r.format_id,
            category: r.category,
        })
        .collect();
    EntryPage {
        total: matched.len(),
        offset: query.offset,
        rows,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDetail {
    pub index: usize,
    pub name: String,
    pub folder: String,
    pub size: u64,
    /// Of the bytes read; `None` when they were not.
    pub sha256: Option<String>,
    pub storage: String,
    pub format: FormatInfo,
    /// Whether the file was read.
    pub verified: bool,
    pub verify_error: Option<String>,
}

/// Entries above this size are not read just to show their details.
const DETAIL_READ_LIMIT: u64 = 64 * 1024 * 1024;

#[tauri::command]
pub async fn archive_entry_detail(
    state: State<'_, AppState>,
    id: u64,
    index: usize,
) -> CommandResult<EntryDetail> {
    let archive = state.archive(id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let pack = &archive.pack;
        let entry = pack
            .entries()
            .get(index)
            .ok_or_else(|| CommandError::not_found(format!("entry {index}")))?;
        let name = pack.display_name(index);
        let storage = if pack.client().is_folder() {
            "File in the extracted folder".to_owned()
        } else {
            let mut at = format!("In data.saf at 0x{:X}", entry.offset);
            // A per-entry recipe's label: it reads as decoded, and no save rewrites it.
            let stored = u32::try_from(entry.size).ok();
            if let Some(why) = stored.and_then(|n| pack.client().unconfirmed(entry.offset, n)) {
                at.push_str(&format!("; {why}"));
            }
            at
        };
        let mut digest = None;
        let (format, verified, verify_error) = if entry.size <= DETAIL_READ_LIMIT {
            match pack.read_entry(index) {
                Ok(bytes) => {
                    digest = Some(sha256(&bytes));
                    (
                        classify(&name, Some(&bytes[..bytes.len().min(64)])),
                        true,
                        None,
                    )
                }
                Err(e) => (classify(&name, None), false, Some(e.to_string())),
            }
        } else {
            (
                classify(&name, None),
                false,
                Some("not read: larger than 64 MiB".into()),
            )
        };
        Ok(EntryDetail {
            index,
            folder: studio_formats::file_name::decode_ansi(&entry.folder),
            size: entry.size,
            sha256: digest.map(hex::encode),
            storage,
            format,
            verified,
            verify_error,
            name,
        })
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("detail task failed: {e}")))?
}

/// The first `max` bytes of a verified entry, as raw bytes (an `ArrayBuffer` in the UI).
#[tauri::command]
pub async fn archive_entry_bytes(
    state: State<'_, AppState>,
    id: u64,
    index: usize,
    max: usize,
) -> CommandResult<Response> {
    let archive = state.archive(id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut bytes = archive.pack.read_entry(index)?;
        bytes.truncate(max.min(16 * 1024 * 1024));
        Ok(Response::new(bytes))
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("read task failed: {e}")))?
}

/// Refuses an extraction folder that holds key material, or that is a client's folder or inside it: the studio never
/// writes into the client, whichever view starts the extraction.
pub(crate) fn refuse_extract_into_client(
    state: &AppState,
    dest: &std::path::Path,
) -> CommandResult<()> {
    super::extract_job::refuse_key_material(dest)?;
    crate::project::refuse_export_into(state, dest, "The extraction folder")
}

/// Starts extracting `indices` (all entries when empty) into `dest`. Returns the job id; progress arrives as
/// `job-progress` events and the result as `job-finished`. A `dest` in the client folder
/// is refused before a job starts ([`refuse_extract_into_client`]).
#[tauri::command]
pub fn archive_extract(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    indices: Vec<usize>,
    dest: PathBuf,
    overwrite: bool,
) -> CommandResult<u64> {
    refuse_extract_into_client(&state, &dest)?;
    let archive = state.archive(id)?;
    let indices = if indices.is_empty() {
        archive.rows.iter().map(|r| r.index).collect()
    } else {
        indices
    };
    let options = ExtractOptions::overwrite(overwrite);
    let then = |_: &ExtractReport| String::new();
    Ok(start_extract(
        app, &state, archive, indices, dest, options, then,
    ))
}

/// Starts the extract job of `indices` and returns its id. `then` runs once the files are written, its words added to
/// the job's message.
pub(crate) fn start_extract(
    app: AppHandle,
    state: &AppState,
    archive: Arc<OpenArchive>,
    indices: Vec<usize>,
    dest: PathBuf,
    options: ExtractOptions,
    then: impl FnOnce(&ExtractReport) -> String + Send + 'static,
) -> u64 {
    let (job_id, cancel) = state.register_job();
    let label = format!("Extract {} entries", indices.len());
    tracing::info!("{label}: started");
    let state_handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut last_emit = 0usize;
        let result: Result<(ExtractReport, String), _> = super::extract_job::extract_locked(
            &archive.pack,
            &indices,
            &dest,
            &options,
            &cancel,
            |done, total| {
                if done == total || done - last_emit >= (total / 200).max(1) {
                    last_emit = done;
                    let _ = app.emit(
                        "job-progress",
                        JobProgress {
                            job_id,
                            label: label.clone(),
                            done,
                            total,
                        },
                    );
                }
            },
        );
        let finished = match result {
            Ok((report, unnoted)) => {
                let message = super::extract_words::extract_message(&report)
                    + crate::legacy::extract::named(&report).as_str()
                    + unnoted.as_str()
                    + &*then(&report);
                tracing::info!("extract finished: {message}");
                JobFinished {
                    job_id,
                    label,
                    ok: report.failed == 0,
                    cancelled: report.cancelled,
                    message,
                    // No counts on a full disk: a package's queue stops there, as every other object would fail too.
                    extracted: report.stopped.is_none().then_some(ExtractCounts {
                        written: report.written,
                        skipped: report.skipped_existing,
                        bytes: report.bytes,
                    }),
                    exit_code: None,
                    log_path: None,
                }
            }
            Err(e) => {
                tracing::error!("extract failed: {e}");
                JobFinished {
                    job_id,
                    label,
                    ok: false,
                    cancelled: false,
                    message: e.to_string(),
                    extracted: None,
                    exit_code: None,
                    log_path: None,
                }
            }
        };
        let _ = app.emit("job-finished", finished);
        if let Some(state) = tauri::Manager::try_state::<AppState>(&state_handle) {
            state.finish_job(job_id);
        }
    });
    job_id
}

/// Asks a running job to stop, and kills the process tree it runs at once ([`AppState::cancel_job`]). Returns whether
/// the job is running.
#[tauri::command]
pub fn job_cancel(state: State<'_, AppState>, job_id: u64) -> bool {
    state.cancel_job(job_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, extension: &str, format_id: &'static str) -> EntryRow {
        EntryRow {
            index: 0,
            name: name.into(),
            name_lower: name.to_lowercase(),
            folder: String::new(),
            extension: extension.into(),
            size: 0,
            format_id,
            category: FormatCategory::Other,
        }
    }

    #[test]
    fn formats_are_counted_most_frequent_first() {
        let rows = [
            row("~0\\a", "", "bbb"),
            row("~1\\b", "", "bbb"),
            row("x.aaa", "aaa", "aaa"),
            row("~3\\c", "", "unknown"),
            row("~4\\d", "", "bbb"),
            row("y.aaa", "aaa", "aaa"),
        ];
        assert_eq!(
            counted(rows.iter().map(|r| r.format_id)),
            [
                ("bbb".to_owned(), 3),
                ("aaa".to_owned(), 2),
                ("unknown".to_owned(), 1)
            ]
        );
    }

    /// An extraction's counts reach the UI as numbers (a queue adds them up); other jobs carry none.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_finished_extraction_carries_its_counts() {
        let finished = |extracted| JobFinished {
            job_id: 7,
            label: "Extract 3 entries".into(),
            ok: true,
            cancelled: false,
            message: "3 written".into(),
            extracted,
            exit_code: None,
            log_path: None,
        };
        let json = serde_json::to_value(finished(Some(ExtractCounts {
            written: 2,
            skipped: 1,
            bytes: 4096,
        })))
        .unwrap();
        assert_eq!(
            json["extracted"],
            serde_json::json!({ "written": 2, "skipped": 1, "bytes": 4096 })
        );
        let json = serde_json::to_value(finished(None)).unwrap();
        assert!(json.get("extracted").is_none(), "{json}");
        assert_eq!(json["jobId"], 7);
    }

    #[test]
    fn the_type_sort_follows_what_the_column_shows() {
        let mut rows = [
            row("~0\\a", "", "unknown"),
            row("~1\\b", "", "ccc"),
            row("z.bbb", "bbb", "bbb"),
            row("~2\\c", "", "bbb"),
            row("a.aaa", "aaa", "aaa"),
        ];
        rows.sort_by(|a, b| {
            type_key(a)
                .cmp(&type_key(b))
                .then(a.name_lower.cmp(&b.name_lower))
        });
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        // Extensions first, then formats found by content, then entries nothing identified ("—").
        assert_eq!(names, ["a.aaa", "z.bbb", "~2\\c", "~1\\b", "~0\\a"]);
    }

    /// Find and a pin ask for one page: the file they name is on it, however many others hold its name.
    #[test]
    fn the_best_matches_come_first_past_any_number_of_others() {
        let mut rows: Vec<EntryRow> = (0..500)
            .map(|i| row(&format!("sword\\{i}.dds"), "dds", "dds"))
            .collect();
        for name in [
            "tex\\longsword.dds",
            "tex\\swords.dds",
            "old\\tex\\Sword.dds",
            "tex/sword.dds",
        ] {
            rows.push(row(name, "dds", "dds"));
        }
        let first = |text: &str, most: usize| -> Vec<String> {
            let query = EntryQuery {
                text: text.into(),
                sort: Some("match".into()),
                ..EntryQuery::default()
            };
            let found = select(&rows, &query);
            found.iter().take(most).map(|r| r.name.clone()).collect()
        };
        assert_eq!(
            first("Sword", 5),
            [
                "old\\tex\\Sword.dds",
                "tex/sword.dds",
                "tex\\swords.dds",
                "tex\\longsword.dds",
                "sword\\0.dds"
            ]
        );
        assert_eq!(first("sword.dds", 1), ["old\\tex\\Sword.dds"]);
        rows.push(row("tex\\sword.dds", "dds", "dds"));
        let path = EntryQuery {
            text: "tex\\sword.dds".into(),
            sort: Some("match".into()),
            ..EntryQuery::default()
        };
        assert_eq!(select(&rows, &path)[0].name, "tex\\sword.dds");
    }
}
