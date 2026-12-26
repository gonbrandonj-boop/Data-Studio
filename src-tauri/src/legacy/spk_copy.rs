//! A changed copy of an open `data.spk`, made from a folder of its files (an extraction the user changed).
//!
//! The `data.spk` itself is never written: the studio compares the folder with it, shows what differs, and writes a
//! new file elsewhere that holds the changed files ([`studio_formats::archive::spk::save_spk_copy`]). A file counts
//! as changed when its bytes differ from the ones the `data.spk` gives; a file the folder lacks stays in the copy as
//! it is; a file the `data.spk` does not have goes in only when the user says so. The comparison is kept, and a save
//! is refused when a file it named has changed since.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::archive::folder::list_folder_or_cancel;
use studio_formats::archive::spk::{
    SpkChange, SpkCopy, SpkKeys, SpkPut, SpkSaved, SpkStep, save_spk_copy, spk_piece_size,
};
use studio_formats::file_name::decode_ansi;
use tauri::{AppHandle, Emitter as _, State};

use super::changes::refuse;
use crate::error::CommandResult;
use crate::jobs::{JobFinished, JobProgress};
use crate::state::AppState;

/// How many names of each kind the page is given.
const SHOWN: usize = 300;
/// What a save says of itself until a copy made by the studio has run in the game.
pub(crate) const UNTRIED: &str =
    "A data.spk saved by the studio has not been tried in the game yet: keep the original.";

/// One file of the folder that the copy would take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// Its path below the folder, as the folder lists it.
    pub name: Vec<u8>,
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// The size the `data.spk`'s file has; none for a file it does not have.
    pub was: Option<u64>,
}

/// A folder compared with a `data.spk`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Compared {
    pub folder: PathBuf,
    pub changed: Vec<Found>,
    pub added: Vec<Found>,
    pub same: usize,
    /// Files of the `data.spk` the folder lacks: they stay.
    pub absent: usize,
    /// Files of the folder that are never taken: keys, temporary files, names the game cannot ask for.
    pub left_out: usize,
    pub piece_size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpkFile {
    pub name: String,
    pub bytes: u64,
    pub was: Option<u64>,
}

/// What the page is shown of a comparison.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpkReview {
    pub folder: PathBuf,
    pub changed: usize,
    pub changed_bytes: u64,
    /// Changed files larger than the piece size before they are packed: each may pack above it.
    pub changed_large: usize,
    pub changed_shown: Vec<SpkFile>,
    pub added: usize,
    pub added_bytes: u64,
    pub added_large: usize,
    pub added_shown: Vec<SpkFile>,
    pub same: usize,
    pub absent: usize,
    pub left_out: usize,
    pub piece_size: u64,
}

/// The last comparison of each open `data.spk`, by its archive id, and the comparison that runs now.
static REVIEWS: Mutex<Option<HashMap<u64, Compared>>> = Mutex::new(None);
static COMPARING: Mutex<Option<HashMap<u64, Arc<AtomicBool>>>> = Mutex::new(None);

fn with<T, R>(
    kept: &Mutex<Option<HashMap<u64, T>>>,
    f: impl FnOnce(&mut HashMap<u64, T>) -> R,
) -> R {
    f(kept
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(HashMap::new))
}

fn shown(found: &[Found]) -> Vec<SpkFile> {
    (found.iter().take(SHOWN))
        .map(|f| SpkFile {
            name: decode_ansi(&f.name),
            bytes: f.size,
            was: f.was,
        })
        .collect()
}

impl Compared {
    pub(crate) fn review(&self) -> SpkReview {
        let bytes = |v: &[Found]| v.iter().map(|f| f.size).sum();
        let large = |v: &[Found]| v.iter().filter(|f| f.size > self.piece_size).count();
        SpkReview {
            folder: self.folder.clone(),
            changed: self.changed.len(),
            changed_bytes: bytes(&self.changed),
            changed_large: large(&self.changed),
            changed_shown: shown(&self.changed),
            added: self.added.len(),
            added_bytes: bytes(&self.added),
            added_large: large(&self.added),
            added_shown: shown(&self.added),
            same: self.same,
            absent: self.absent,
            left_out: self.left_out,
            piece_size: self.piece_size,
        }
    }
}

/// Compares `folder` with the open `data.spk` `pack`: `None` when `cancel` was set. `progress` is told the folder's
/// files done, of how many.
pub(crate) fn compare(
    pack: &ClientArchive,
    folder: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(usize, usize),
) -> CommandResult<Option<Compared>> {
    if !pack.client().is_spk() {
        return Err(refuse(
            "This is for a data.spk: a data.sah client saves its changes in place.",
        ));
    }
    if !folder.is_dir() {
        return Err(refuse(format!("{} is not a folder.", folder.display())));
    }
    let Some(listing) = list_folder_or_cancel(folder, cancel)? else {
        return Ok(None);
    };
    // By the place its name's hash gives, not by the name the studio lists it under: a file the studio knows no name
    // for is found by the name it has in the folder.
    let by_place: HashMap<u64, usize> = (pack.entries().iter().enumerate())
        .map(|(i, e)| (e.offset, i))
        .collect();
    let own = std::fs::canonicalize(pack.path()).ok();
    let mut out = Compared {
        folder: folder.to_path_buf(),
        left_out: listing.left_out,
        piece_size: spk_piece_size(pack.path())?,
        ..Compared::default()
    };
    let (total, mut met) = (listing.files.len(), 0usize);
    for (n, file) in listing.files.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        progress(n, total);
        let path = studio_formats::disk::below(folder, decode_ansi(&file.name));
        let mut found = Found {
            name: file.name,
            path,
            size: file.size,
            modified: file.modified,
            was: None,
        };
        let listed = (pack.spk_place_of(&found.name)).and_then(|place| by_place.get(&place));
        let Some(&at) = listed else {
            // The data.spk itself, when the folder chosen is the one it lies in, is not a file of its own.
            if own.is_none() || std::fs::canonicalize(&found.path).ok() != own {
                out.added.push(found);
            }
            continue;
        };
        met += 1;
        let entry = &pack.entries()[at];
        found.was = Some(entry.size);
        // Another length is another file; the same length is read on both sides.
        let same = entry.size == found.size && {
            let here = std::fs::read(&found.path)
                .map_err(|e| studio_formats::FormatError::io(&found.path, e))?;
            here == pack.read_entry(at)?
        };
        match same {
            true => out.same += 1,
            false => out.changed.push(found),
        }
    }
    progress(total, total);
    out.absent = pack.entries().len() - met.min(pack.entries().len());
    Ok(Some(out))
}

/// The changes a save makes of a comparison, refused when a file it names is no longer the one that was compared.
fn changes_of(compared: &Compared, add_new: bool) -> CommandResult<Vec<SpkChange>> {
    let taken = (compared.changed.iter()).chain(compared.added.iter().filter(|_| add_new));
    let mut out = Vec::new();
    let mut moved = Vec::new();
    for f in taken {
        let now = std::fs::metadata(&f.path).ok();
        if now.as_ref().map(std::fs::Metadata::len) != Some(f.size)
            || now.and_then(|m| m.modified().ok()) != f.modified
        {
            moved.push(decode_ansi(&f.name));
            continue;
        }
        out.push(SpkChange {
            name: f.name.clone(),
            put: Some(SpkPut::File(f.path.clone())),
        });
    }
    if let Some(first) = moved.first() {
        return Err(refuse(format!(
            "{first}{} changed after the folder was compared. Compare it again: nothing was saved.",
            match moved.len() - 1 {
                0 => String::new(),
                n => format!(" and {n} more"),
            }
        )));
    }
    if out.is_empty() {
        return Err(refuse(
            "No file of the folder differs from the data.spk, so a copy would be the same file: nothing was saved.",
        ));
    }
    Ok(out)
}

/// What a finished save says.
pub(crate) fn words(saved: &SpkSaved, dest: &Path) -> String {
    let n = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let mut said = format!(
        "Saved {}: {} replaced, {} added, {} in all.",
        dest.display(),
        n(saved.replaced, "file", "files"),
        saved.added,
        n(saved.files, "file", "files"),
    );
    if !saved.whole_above_piece.is_empty() {
        said += &format!(
            " {} kept in one piece above the piece size (the game's own packer would cut {} in pieces).",
            n(saved.whole_above_piece.len(), "file is", "files are"),
            if saved.whole_above_piece.len() == 1 {
                "it"
            } else {
                "them"
            },
        );
    }
    said + " The data.spk it was made from is unchanged. " + UNTRIED
}

/// Saves the copy of the comparison `compared` of the `data.spk` at `source` to `dest`.
pub(crate) fn save(
    source: &Path,
    sets: &[SpkKeys],
    compared: &Compared,
    dest: &Path,
    (add_new, whole_above_piece): (bool, bool),
    cancel: &AtomicBool,
    progress: impl FnMut(SpkStep, u64, u64),
) -> CommandResult<Option<SpkSaved>> {
    if super::build::is_key_material(dest) {
        return Err(refuse(
            "The copy cannot be written where keys are kept: nothing was saved.",
        ));
    }
    if dest.is_dir() {
        return Err(refuse(format!(
            "{} is a folder: the copy needs a file name.",
            dest.display()
        )));
    }
    let changes = changes_of(compared, add_new)?;
    let job = SpkCopy {
        source,
        dest,
        sets,
        changes: &changes,
        whole_above_piece,
    };
    Ok(save_spk_copy(&job, cancel, progress)?)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Comparing {
    archive_id: u64,
    done: usize,
    total: usize,
}

/// Compares `folder` with the open `data.spk` `id`, and keeps the result for [`legacy_spk_save_copy`]. `None` when it
/// was stopped ([`legacy_spk_compare_cancel`]). How far it is arrives as `spk-compare-progress`.
#[tauri::command]
pub async fn legacy_spk_compare(
    app: AppHandle,
    id: u64,
    folder: PathBuf,
) -> CommandResult<Option<SpkReview>> {
    let cancel = Arc::new(AtomicBool::new(false));
    // A comparison that still runs for this data.spk is stopped: the page shows one.
    if let Some(before) = with(&COMPARING, |c| c.insert(id, cancel.clone())) {
        before.store(true, Ordering::Relaxed);
    }
    let told = app.clone();
    let flag = cancel.clone();
    let result = crate::state::on_state(&app, move |state| {
        let archive = state.archive(id)?;
        let mut last = 0usize;
        compare(&archive.pack, &folder, &flag, |done, total| {
            if done == total || done - last >= (total / 200).max(1) {
                last = done;
                let _ = told.emit(
                    "spk-compare-progress",
                    Comparing {
                        archive_id: id,
                        done,
                        total,
                    },
                );
            }
        })
    })
    .await;
    with(&COMPARING, |c| {
        if c.get(&id).is_some_and(|now| Arc::ptr_eq(now, &cancel)) {
            c.remove(&id);
        }
    });
    let compared = result?;
    Ok(compared.map(|c| {
        let review = c.review();
        with(&REVIEWS, |r| r.insert(id, c));
        review
    }))
}

/// Stops the comparison of the open `data.spk` `id`, when one runs.
#[tauri::command]
pub fn legacy_spk_compare_cancel(id: u64) {
    if let Some(flag) = with(&COMPARING, |c| c.get(&id).cloned()) {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Starts saving the copy of the open `data.spk` `id` that its last comparison (of `folder`) describes, to `dest`;
/// returns the job's id. `add_new`: the files the `data.spk` does not have go in too.
#[tauri::command]
pub fn legacy_spk_save_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u64,
    folder: PathBuf,
    dest: PathBuf,
    add_new: bool,
    whole_above_piece: bool,
) -> CommandResult<u64> {
    let archive = state.archive(id)?;
    let compared = with(&REVIEWS, |r| {
        r.get(&id).filter(|c| c.folder == folder).cloned()
    })
    .ok_or_else(|| refuse("Compare the folder with the data.spk first."))?;
    let sets = crate::commands::prefs::spk_key_sets()?;
    let (job_id, cancel) = state.register_job();
    let label = "Save a changed copy of data.spk".to_string();
    tracing::info!("{label}: started");
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (mut step_before, mut last) = (None, 0u64);
        let source = archive.pack.path().to_path_buf();
        let result = save(
            &source,
            &sets,
            &compared,
            &dest,
            (add_new, whole_above_piece),
            &cancel,
            |step, done, total| {
                if step_before != Some(step) || done == total || done - last >= (total / 200).max(1)
                {
                    (step_before, last) = (Some(step), done);
                    let what = match step {
                        SpkStep::Packing => "packing the changed files",
                        SpkStep::Writing => "writing the copy",
                        SpkStep::Checking => "reading the copy back",
                    };
                    let progress = JobProgress {
                        job_id,
                        label: format!("{label}: {what}"),
                        done: usize::try_from(done).unwrap_or(usize::MAX),
                        total: usize::try_from(total).unwrap_or(usize::MAX),
                    };
                    let _ = app.emit("job-progress", progress);
                }
            },
        );
        let (ok, cancelled, message) = match result {
            Ok(Some(saved)) => {
                with(&REVIEWS, |r| r.remove(&id));
                (true, false, words(&saved, &dest))
            }
            Ok(None) => (
                false,
                true,
                "Stopped: no copy was made, and the data.spk is unchanged.".to_string(),
            ),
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
        if let Some(state) = tauri::Manager::try_state::<AppState>(&handle) {
            state.finish_job(job_id);
        }
    });
    Ok(job_id)
}
