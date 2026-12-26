//! Files dragged out of a list into Explorer, or copied to the clipboard.
//!
//! Windows drags files that are on disk, so the chosen ones are written first, by Extract's own code
//! ([`extract_locked`]), into a new folder of the studio's, `%TEMP%\<product>\drag-out\<n>\files`: what Extract refuses is
//! refused here too. Each item then lands under its own name, a folder with all it holds; when two items share a name
//! they land in their folders, as Extract writes them.
//!
//! A program may still be copying after the drop, so its folder stays for a while: a marker beside `files` says by its
//! time when it may go ([`clear`], at the start and every [`LOOK_EVERY`]). Only folders with that marker are removed,
//! never through a link, and never with a file changed since: a program it was dropped on may have saved into it. A run that was never dropped goes at once.

use std::collections::HashSet;
use std::fs::FileTimes;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use studio_drag::Ended;
use studio_formats::archive::extract::{ExtractOptions, ExtractReport, output_relative_path};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::extract_job::{extract_locked, refuse_key_material};
use crate::commands::extract_words::extract_message;
use crate::error::{CommandError, CommandResult};
use crate::jobs::{ExtractCounts, JobFinished, JobProgress};
use crate::legacy::extract::{entries, named};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

/// The most a drag takes; more goes through Extract, which writes the files once and where they are wanted.
const MOST_BYTES: u64 = 2 << 30;
const MOST_FILES: usize = 10_000;
/// What stays free on the temporary folder's drive.
const SPARE: u64 = 512 << 20;

/// How long a folder stays: while it is made or waits to be dragged, and on the clipboard.
const KEPT: Duration = Duration::from_hours(24);
/// How long after a drop: the program it went to may still be copying.
const KEPT_AFTER_DROP: Duration = Duration::from_hours(1);
pub(crate) const LOOK_EVERY: Duration = Duration::from_mins(15);

const WHAT: &str = "Windows' temporary folder";
const FILES: &str = "files";
const MARKER: &str = "made-by-the-studio.txt";
const MARK: &str =
    "Made by the studio to drag files out of its window. It removes this folder by itself.\r\n";

/// The one run of files written to be dragged.
struct Run {
    n: u64,
    folder: PathBuf,
    stop: Arc<AtomicBool>,
    /// What is dragged; `None` while the files are being written.
    items: Option<Vec<PathBuf>>,
    /// It was dropped or copied: a program may be reading it, so its folder goes by its time alone.
    given: bool,
}

#[derive(Default)]
struct Held {
    /// The last run's number: none is used twice, so a late word about one run never meets another.
    last: u64,
    run: Option<Run>,
    dragging: bool,
}

/// The studio's drags (managed beside [`AppState`]).
pub(crate) struct DragOut {
    root: PathBuf,
    held: Mutex<Held>,
}

impl DragOut {
    pub(crate) fn in_temp() -> Self {
        Self::at(
            std::env::temp_dir()
                .join(crate::edition::NAME)
                .join("drag-out"),
        )
    }

    fn at(root: PathBuf) -> Self {
        Self {
            root,
            held: Mutex::default(),
        }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Each change under the lock is whole, so a poisoned one is still right.
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A new run in place of the one before; the folder to write into. Refused while a drag is under way.
    fn begin(&self, stop: Arc<AtomicBool>) -> CommandResult<(u64, PathBuf)> {
        let mut held = self.lock();
        if held.dragging {
            return Err(refuse(
                "Files are being dragged already: let them go first.",
            ));
        }
        held.run.take().into_iter().for_each(end_run);
        let (n, folder) = new_folder(&self.root, held.last)?;
        held.last = n;
        held.run = Some(Run {
            n,
            folder: folder.clone(),
            stop,
            items: None,
            given: false,
        });
        Ok((n, folder.join(FILES)))
    }

    /// The files of run `n` are written: it can be dragged. With nothing to drag, or when the run was given up
    /// meanwhile, its folder goes. Whether it can be dragged.
    fn ready(&self, n: u64, items: Vec<PathBuf>) -> bool {
        let mut held = self.lock();
        match &mut held.run {
            Some(run) if run.n == n && !items.is_empty() => {
                if let Err(e) = set_written(&run.folder, SystemTime::now()) {
                    tracing::warn!("{}: {e}", run.folder.display());
                }
                run.items = Some(items);
                true
            }
            _ => {
                drop(held);
                self.forget(n);
                // Given up while it was written: `forget` could not remove what was still being made.
                let _ = remove(&self.root.join(n.to_string()));
                false
            }
        }
    }

    /// Run `n` is not wanted any more.
    fn forget(&self, n: u64) {
        let mut held = self.lock();
        if !held.dragging && held.run.as_ref().is_some_and(|run| run.n == n) {
            held.run.take().into_iter().for_each(end_run);
        }
    }

    /// The items of run `n`, and that a drag (or copy) of them is under way from now on, until [`Self::gave`].
    fn give(&self, n: u64) -> CommandResult<Vec<PathBuf>> {
        let mut held = self.lock();
        if held.dragging {
            return Err(refuse(
                "Files are being dragged already: let them go first.",
            ));
        }
        let items = (held.run.as_ref())
            .filter(|run| run.n == n)
            .and_then(|run| run.items.clone())
            .filter(|items| items.iter().all(|item| item.exists()))
            .ok_or_else(|| refuse("These files are not ready to be dragged: drag them again."))?;
        held.dragging = true;
        Ok(items)
    }

    /// The drag or copy of run `n` is over; `kept`: how long its folder stays, when a program may have got it.
    fn gave(&self, n: u64, kept: Option<Duration>) {
        let mut held = self.lock();
        held.dragging = false;
        if let (Some(run), Some(kept)) = (held.run.as_mut().filter(|run| run.n == n), kept) {
            run.given = true;
            if let Err(e) = keep(&run.folder, kept) {
                tracing::warn!("{}: {e}", run.folder.display());
            }
        }
    }

    /// The studio ends: a run never dropped goes now.
    pub(crate) fn end(&self) {
        let mut held = self.lock();
        if !held.dragging {
            held.run.take().into_iter().for_each(end_run);
        }
    }
}

fn refuse(why: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", why)
}

fn end_run(run: Run) {
    run.stop.store(true, Ordering::SeqCst);
    // One still being written goes when its job sees the stop ([`DragOut::ready`]).
    if !run.given
        && run.items.is_some()
        && let Err(e) = remove(&run.folder)
    {
        tracing::warn!("{} was not removed yet: {e}", run.folder.display());
    }
}

/// A new `<root>\<n>`, `n` over `last`, with its marker.
fn new_folder(root: &Path, last: u64) -> std::io::Result<(u64, PathBuf)> {
    std::fs::create_dir_all(root)?;
    let mut n = last + 1;
    let folder = loop {
        let folder = root.join(n.to_string());
        match std::fs::create_dir(&folder) {
            Ok(()) => break folder,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e),
        }
    };
    std::fs::write(folder.join(MARKER), MARK)?;
    keep(&folder, KEPT)?;
    set_written(&folder, SystemTime::now() + KEPT)?; // not yet: one never finished has nothing a program saved
    Ok((n, folder))
}

/// Says by the marker's creation time when the files of `folder` were written.
fn set_written(folder: &Path, at: SystemTime) -> std::io::Result<()> {
    (std::fs::File::options()
        .write(true)
        .open(folder.join(MARKER))?)
    .set_times(written_time(at))
}

/// Windows lets a file's creation time be set; elsewhere the marker, which nothing else writes, keeps it as its own
/// time of writing.
#[cfg(windows)]
fn written_time(at: SystemTime) -> FileTimes {
    use std::os::windows::fs::FileTimesExt as _;
    FileTimes::new().set_created(at)
}

#[cfg(windows)]
fn written(marker: &std::fs::Metadata) -> std::io::Result<SystemTime> {
    marker.created()
}

#[cfg(not(windows))]
fn written_time(at: SystemTime) -> FileTimes {
    FileTimes::new().set_modified(at)
}

#[cfg(not(windows))]
fn written(marker: &std::fs::Metadata) -> std::io::Result<SystemTime> {
    marker.modified()
}

/// Whether a file below `folder` was changed after `at`, or that cannot be told; links are not followed.
fn changed_since(folder: &Path, at: SystemTime) -> std::io::Result<bool> {
    let listed = match std::fs::read_dir(folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        listed => listed?,
    };
    for entry in listed {
        let entry = entry?;
        let found = entry.metadata()?;
        let changed = match found.is_dir() {
            true => changed_since(&entry.path(), at)?,
            false => found.is_file() && found.modified()? > at,
        };
        if changed {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Lets `folder` stay for `kept` from now on.
fn keep(folder: &Path, kept: Duration) -> std::io::Result<()> {
    (std::fs::File::options()
        .write(true)
        .open(folder.join(MARKER))?)
    .set_modified(SystemTime::now() + kept)
}

/// Removes the run folder `folder`: what is in `files`, then the marker, so a folder that could not be emptied keeps its
/// marker and goes another time. Anything else in it stays, with it. Rust's removal takes a link away, never what it
/// leads to.
fn remove(folder: &Path) -> std::io::Result<()> {
    let gone = |done: std::io::Result<()>| match done {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        done => done,
    };
    gone(std::fs::remove_dir_all(folder.join(FILES)))?;
    gone(std::fs::remove_file(folder.join(MARKER)))?;
    gone(std::fs::remove_dir(folder))
}

/// Removes the run folders in `root` whose time is over: real folders, named by a number, with the studio's marker.
pub(crate) fn clear(root: &Path) {
    let real_folder = |path: &Path| path.symlink_metadata().is_ok_and(|m| m.is_dir());
    // `root` and the product's folder above it are the studio's own; a link in their place is not.
    if !real_folder(root) || !root.parent().is_some_and(real_folder) {
        return;
    }
    let Ok(listed) = std::fs::read_dir(root) else {
        return;
    };
    for folder in listed.flatten().map(|entry| entry.path()) {
        let numbered = folder
            .file_name()
            .is_some_and(|n| n.as_encoded_bytes().iter().all(u8::is_ascii_digit));
        let marker = folder.join(MARKER);
        let over = || {
            let found = marker.symlink_metadata().ok()?;
            let ours = found.is_file() && std::fs::read_to_string(&marker).ok()? == MARK;
            let over = ours && found.modified().ok()? <= SystemTime::now();
            Some(over && !changed_since(&folder.join(FILES), written(&found).ok()?).ok()?)
        };
        if numbered
            && real_folder(&folder)
            && over() == Some(true)
            && let Err(e) = remove(&folder)
        {
            tracing::warn!("{} was not removed yet: {e}", folder.display());
        }
    }
}

/// Refuses more than a drag takes, and what would fill the drive, of which `free` bytes are free.
fn refuse_size(files: usize, bytes: u64, free: u64) -> CommandResult<()> {
    let mib = |bytes: u64| bytes.div_ceil(1 << 20);
    let why = if files > MOST_FILES {
        format!("{files} files are more than a drag takes ({MOST_FILES})")
    } else if bytes > MOST_BYTES {
        format!(
            "{} MiB are more than a drag takes ({} MiB)",
            mib(bytes),
            mib(MOST_BYTES)
        )
    } else if bytes.saturating_add(SPARE) > free {
        format!(
            "the files are written to Windows' temporary folder first, and its drive has too little room: {} MiB free, \
             {} MiB needed",
            mib(free),
            mib(bytes + SPARE)
        )
    } else {
        return Ok(());
    };
    Err(refuse(format!(
        "Nothing was dragged: {why}. Use Extract instead."
    )))
}

/// Files of one archive to be written.
struct Part {
    from: Arc<OpenArchive>,
    indices: Vec<usize>,
    strip_root: Vec<u8>,
    /// What is dragged of them, below the folder they are written in.
    items: Vec<PathBuf>,
}

/// All that is written for one drag.
struct Plan {
    parts: Vec<Part>,
    /// The folder below `files` the parts are written in.
    into: &'static str,
    files: usize,
    bytes: u64,
}

fn size_of(opened: &OpenArchive, indices: &[usize]) -> u64 {
    let entries = opened.pack.entries();
    indices
        .iter()
        .filter_map(|&i| entries.get(i))
        .map(|e| e.size)
        .sum()
}

/// What is dragged of the open archive `id`: its entries `files` and, of an old client, its `folders` with all they hold.
fn plan(state: &AppState, id: u64, files: &[usize], folders: &[usize]) -> CommandResult<Plan> {
    let nothing = || refuse("Nothing was dragged: no file is selected, or the folder holds none.");
    if files.is_empty() && folders.is_empty() {
        return Err(nothing());
    }
    let opened = state.archive(id)?;
    let pack = &opened.pack;
    let client = pack.client();
    let index = client.index();
    let indices = entries(index, pack.entries().len(), files, folders)?;
    let strip_root = studio_formats::sah::name_text(&index.root.name).to_vec();
    let of_file = |i: usize| path_in(pack, i, &strip_root);
    let nodes = crate::legacy::tree::nodes(index);
    // A folder's path is that of a file below it, cut where the folder ends.
    let of_folder = |&at: &usize| {
        let below = entries(index, pack.entries().len(), &[], &[at]).ok()?;
        let path = below.into_iter().find_map(of_file)?;
        let depth = std::iter::successors(nodes[at].parent, |&up| nodes[up].parent).count();
        Some(path.iter().take(depth).collect())
    };
    let items = (folders.iter().filter_map(of_folder))
        .chain(files.iter().filter_map(|&i| of_file(i)))
        .collect();
    let part = Part {
        indices,
        strip_root,
        items,
        from: opened.clone(),
    };
    if part.indices.is_empty() {
        return Err(nothing());
    }
    Ok(Plan {
        // As Extract: an old client's files are in a folder `Data`, which is also what its root is dragged as.
        into: "Data",
        files: part.indices.len(),
        bytes: size_of(&opened, &part.indices),
        parts: vec![part],
    })
}

/// Where Extract writes entry `i`, below its folder; `None` when it refuses the name.
fn path_in(
    pack: &studio_formats::archive::ClientArchive,
    i: usize,
    strip_root: &[u8],
) -> Option<PathBuf> {
    let path = output_relative_path(pack, i).ok()?;
    let root = studio_formats::disk::relative(&studio_formats::file_name::decode_ansi(strip_root));
    Some(
        path.strip_prefix(root)
            .map(Path::to_path_buf)
            .unwrap_or(path),
    )
}

/// Refuses the temporary folder where Extract refuses a folder.
fn refuse_root(state: &AppState, root: &Path) -> CommandResult<()> {
    refuse_key_material(root)?;
    crate::project::refuse_export_into(state, root, WHAT)
}

/// Writes the parts of `plan` into `files`, with Extract's code; what can be dragged of them, and what was done.
fn write(
    plan: Plan,
    files: &Path,
    free: impl Fn() -> std::io::Result<u64>,
    stop: &AtomicBool,
    mut progress: impl FnMut(usize),
) -> CommandResult<(Vec<PathBuf>, ExtractReport)> {
    let dest = files.join(plan.into);
    let mut items = Vec::new();
    let mut all = ExtractReport::default();
    let (mut done, mut bytes) = (0, 0);
    for part in plan.parts {
        if stop.load(Ordering::Relaxed) {
            all.cancelled = true;
            break;
        }
        let opened = part.from;
        bytes += size_of(&opened, &part.indices);
        refuse_size(plan.files, bytes, free()?.saturating_add(all.bytes))?;
        let options = ExtractOptions {
            strip_root: part.strip_root.clone(),
            ..ExtractOptions::default()
        };
        let (report, unnoted) = extract_locked(
            &opened.pack,
            &part.indices,
            &dest,
            &options,
            stop,
            |at, _| {
                progress(done + at);
            },
        )?;
        if !unnoted.is_empty() {
            tracing::warn!("drag out{unnoted}");
        }
        done += part.indices.len();
        items.extend(part.items);
        all.written += report.written;
        all.skipped_existing += report.skipped_existing;
        all.bytes += report.bytes;
        all.failed += report.failed;
        all.shadowed += report.shadowed;
        all.failed_names.extend(report.failed_names);
        all.first_failure = all.first_failure.or(report.first_failure);
        all.cancelled |= report.cancelled;
        if report.stopped.is_some() {
            all.stopped = report.stopped;
            break;
        }
    }
    let items = items
        .into_iter()
        .map(|item| studio_formats::disk::below(&dest, item))
        .collect();
    Ok((to_drag(items, files)?, all))
}

/// What is dragged: those of `items` that were written, each once; when two of them have one name (whatever the case),
/// what is in `files` instead, where each lies in its folder.
fn to_drag(mut items: Vec<PathBuf>, files: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut seen = HashSet::new();
    items.retain(|item| item.exists() && seen.insert(item.clone()));
    let mut names = HashSet::new();
    let alike = |item: &PathBuf| {
        let name = item.file_name().unwrap_or_default();
        !names.insert(name.to_string_lossy().to_lowercase())
    };
    if items.iter().any(alike) {
        items = std::fs::read_dir(files)?
            .map(|entry| entry.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
    }
    // `dest.join("")`, a client's root, ends in a `\`, which a list of files does not.
    Ok(items
        .iter()
        .map(|item| item.components().collect())
        .collect())
}

/// What the page is told of files being written to be dragged.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preparing {
    pub run: u64,
    pub job_id: u64,
    pub files: usize,
    pub bytes: u64,
}

/// Starts the job that writes the files of `plan`. Its end says with `extracted` whether they can be dragged.
fn start(app: &AppHandle, plan: Plan) -> CommandResult<Preparing> {
    let state = app.state::<AppState>();
    let drags = app.state::<DragOut>();
    refuse_root(&state, &drags.root)?;
    let temp = std::env::temp_dir();
    refuse_size(plan.files, plan.bytes, fs4::available_space(&temp)?)?;
    let (job_id, stop) = state.register_job();
    let (run, files) = drags
        .begin(stop.clone())
        .inspect_err(|_| state.finish_job(job_id))?;
    let preparing = Preparing {
        run,
        job_id,
        files: plan.files,
        bytes: plan.bytes,
    };
    let total = plan.files;
    let label = format!(
        "Prepare {total} file{} to drag",
        if total == 1 { "" } else { "s" }
    );
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let step = (total / 200).max(1);
        let mut told = 0;
        let result = write(
            plan,
            &files,
            || fs4::available_space(&temp),
            &stop,
            |done| {
                if done == total || done - told >= step {
                    told = done;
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
        let stopped = stop.load(Ordering::SeqCst);
        let (items, finished) = match result {
            Ok((items, report)) => {
                let items = if stopped { Vec::new() } else { items };
                let finished = JobFinished {
                    job_id,
                    label,
                    ok: report.failed == 0 && report.stopped.is_none() && !items.is_empty(),
                    cancelled: stopped,
                    message: format!("{}{}", extract_message(&report), named(&report)),
                    extracted: Some(ExtractCounts {
                        written: report.written,
                        skipped: report.skipped_existing,
                        bytes: report.bytes,
                    }),
                    exit_code: None,
                    log_path: None,
                };
                (items, finished)
            }
            Err(e) => {
                let finished = JobFinished {
                    job_id,
                    label,
                    ok: false,
                    cancelled: stopped,
                    message: e.message,
                    extracted: None,
                    exit_code: None,
                    log_path: None,
                };
                (Vec::new(), finished)
            }
        };
        let can = app.state::<DragOut>().ready(run, items);
        tracing::info!("files to drag: {}", finished.message);
        let extracted = finished.extracted.filter(|_| can);
        let finished = JobFinished {
            extracted,
            ..finished
        };
        let _ = app.emit("job-finished", &finished);
        state.finish_job(job_id);
    });
    Ok(preparing)
}

/// Writes the entries `files`, and an old client's `folders` with all they hold, of the open archive `id`, to be dragged.
#[tauri::command]
pub async fn drag_out_prepare(
    app: AppHandle,
    id: u64,
    files: Vec<usize>,
    folders: Vec<usize>,
) -> CommandResult<Preparing> {
    let handle = app.clone();
    on_state(&app, move |state| {
        start(&handle, plan(state, id, &files, &folders)?)
    })
    .await
}

/// Drags the files of run `run` until the mouse button is let go; how it ended. On the window's thread: the press was in
/// its window, so only that thread gets the mouse (docs/superpowers/plans/2026-12-16-drag-out.md).
#[tauri::command]
pub async fn drag_out_start(app: AppHandle, run: u64) -> CommandResult<&'static str> {
    let handle = app.clone();
    on_state(&app, move |_| {
        let drags = handle.state::<DragOut>();
        let items = drags.give(run)?;
        let (tell, ended) = std::sync::mpsc::channel();
        let ended = handle
            .run_on_main_thread(move || {
                let _ = tell.send(studio_drag::drag(&items));
            })
            .map_err(std::io::Error::other)
            .and_then(|()| ended.recv().map_err(std::io::Error::other)?);
        let kept = match &ended {
            Ok(Ended::Cancelled | Ended::NotHeld) => None,
            // Also after an error: the program under the mouse may have got the files before it stopped answering.
            _ => Some(KEPT_AFTER_DROP),
        };
        drags.gave(run, kept);
        match ended {
            Ok(Ended::Dropped) => Ok("dropped"),
            Ok(Ended::NotTaken) => Ok("notTaken"),
            Ok(Ended::Cancelled) => Ok("cancelled"),
            Ok(Ended::NotHeld) => Ok("notHeld"),
            Err(e) => Err(CommandError::new(
                "io",
                format!("The drag ended early: the program under the mouse does not answer, or Windows refused it ({e})."),
            )),
        }
    })
    .await
}

/// Puts the files of run `run` on the clipboard, to be pasted as copies.
#[tauri::command]
pub async fn drag_out_copy(app: AppHandle, run: u64) -> CommandResult<()> {
    let handle = app.clone();
    on_state(&app, move |_| {
        let drags = handle.state::<DragOut>();
        let items = drags.give(run)?;
        // A thread of its own: the clipboard wants one set up for OLE, which the job threads are not.
        let copied = std::thread::spawn(move || studio_drag::copy(&items))
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("the copy stopped")));
        drags.gave(run, copied.is_ok().then_some(KEPT));
        copied.map_err(|e| CommandError::new("io", format!("The files were not copied: {e}")))
    })
    .await
}

/// The files of run `run` are not wanted any more.
#[tauri::command]
pub async fn drag_out_forget(app: AppHandle, run: u64) -> CommandResult<()> {
    let handle = app.clone();
    on_state(&app, move |_| {
        handle.state::<DragOut>().forget(run);
        Ok(())
    })
    .await
}

#[cfg(test)]
#[path = "drag_out_tests.rs"]
mod tests;
