//! The History of a table: snapshots of it that the user names, kept as files of the local profile so that they are
//! there after the studio was closed, and put back as **one change** that one Undo takes back. What a snapshot holds
//! and how it is put back is the session's ([`studio_formats::tables::session`], journal/snapshot.rs); this is where
//! the files are and what is refused.
//!
//! - The files are in `%LOCALAPPDATA%\<studio>\history\<table>`, never in or under a client's folder. `<table>` is
//!   named after the client's file (or the table's own file) and the table's name, as a journal is.
//! - A snapshot is written whole under another name and then given its own: a stop in the middle leaves no half
//!   file that reads as a snapshot.
//! - Before a snapshot is put back, the table as it is then is kept as a snapshot of the studio's own. Only the last
//!   [`MOST_AUTO`] of those are kept, and one whose snapshot was then refused is not kept at all.
//! - A list reads the first bytes of each file ([`SNAPSHOT_START`]), not its values: those are read and checked when
//!   a snapshot is looked at or put back.
//! - Nothing here saves a table, writes into a client, or touches a file that is not a snapshot in a table's own
//!   folder: a file name with a folder in it is refused.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::tables::Session;
use studio_formats::tables::session::{
    SNAPSHOT_START, SnapshotDiff, SnapshotHead, rows_by_place, snapshot_start,
};
use tauri::AppHandle;

use crate::commands::tables::{TableState, doc_state, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, TableDoc, on_state};
use crate::table_journal::Journals;

const FOLDER: &str = "history";
const SUFFIX: &str = ".snap";
const TEMP: &str = ".tmp";
/// The most snapshots of one table the user keeps; one more is refused until one is removed.
pub(crate) const MOST: usize = 40;
/// The most snapshots of one table the studio keeps by itself; the oldest go.
pub(crate) const MOST_AUTO: usize = 5;
/// The longest name, in characters.
const NAME_MOST: usize = 80;
/// A file larger than this is not read as a snapshot.
const MOST_BYTES: u64 = 512 << 20;

/// One snapshot as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    /// Its file's name in the table's folder: what the other commands take.
    pub file: String,
    pub name: String,
    /// When it was taken, in milliseconds since 1970.
    pub at: u64,
    pub size: u64,
    /// How many unsaved changes the table held then.
    pub unsaved: usize,
    /// Taken by the studio, before it put another one back.
    pub auto: bool,
    /// Why it does not read; it is listed so that it can be removed.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub kept: Kept,
    /// The lists of the table the snapshot holds otherwise than the table does now; none: they are the same.
    pub differs: Vec<SnapshotDiff>,
    /// The table's revision this was looked at: a restore names it, and is refused when the table changed since.
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    pub state: TableState,
    /// How many lists of the table changed; 0: it held all of it already, and nothing was done.
    pub changed: usize,
    /// The table as it was before, kept by the studio first.
    pub before: Option<Kept>,
}

fn refuse(what: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", what)
}

fn io(what: &str, e: &std::io::Error) -> CommandError {
    CommandError::new("io", format!("{what}: {e}"))
}

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The folder of the snapshots of the table `title` of the file at `of`, in `profile` (`%LOCALAPPDATA%`).
pub(crate) fn dir_in(profile: &Path, of: &Path, title: &str) -> PathBuf {
    let studio = profile.join(crate::edition::NAME);
    studio.join(FOLDER).join(Journals::key(of, title))
}

/// The folder of the snapshots of the open table `doc`.
fn dir_of(state: &AppState, doc: &TableDoc) -> CommandResult<PathBuf> {
    let profile = (state.profile.as_ref())
        .ok_or_else(|| refuse("This studio has no folder of its own to keep snapshots in."))?;
    let of = match &doc.file {
        Some(file) => file.data.path.clone(),
        None => state.archive(doc.archive_id)?.canonical.clone(),
    };
    Ok(dir_in(profile, &of, &doc.title))
}

/// `file` as a snapshot's own name: digits, a dash, digits and the suffix. Anything else (a folder, a drive, dots)
/// is refused, so that no command here reaches a file outside the table's folder.
fn own_name(file: &str) -> CommandResult<&str> {
    let stem = file.strip_suffix(SUFFIX).unwrap_or("");
    let plain = !stem.is_empty() && stem.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    if plain && stem.len() <= 40 {
        Ok(file)
    } else {
        Err(refuse("That is not a snapshot of this table."))
    }
}

fn read(path: &Path) -> CommandResult<Vec<u8>> {
    let size = std::fs::metadata(path).map_err(|e| io("The snapshot could not be read", &e))?;
    if size.len() > MOST_BYTES {
        return Err(refuse("The file is too large to be a snapshot."));
    }
    std::fs::read(path).map_err(|e| io("The snapshot could not be read", &e))
}

/// The SHA-256 of the bytes the rows of `doc` were read from, for a table that holds rows by their place: its file
/// as it was opened (every save starts from it), or a client's entry as it was opened or last saved.
fn rows_of(doc: &TableDoc) -> Option<[u8; 32]> {
    match &doc.file {
        Some(file) if rows_by_place(&doc.session.doc.schema_id) => Some(sha256(&file.data.opened)),
        Some(_) => None,
        None => doc.on_disk,
    }
}

/// What the first bytes of the snapshot at `path` say of it. Refused: a file that is not as long as they say.
fn head_of(path: &Path, size: u64) -> Result<SnapshotHead, String> {
    let failed = |e: std::io::Error| format!("The snapshot could not be read: {e}");
    let mut start = Vec::new();
    let file = std::fs::File::open(path).map_err(failed)?;
    (file.take(SNAPSHOT_START as u64).read_to_end(&mut start)).map_err(failed)?;
    let (head, whole) = snapshot_start(&start).map_err(|e| e.to_string())?;
    if whole != size {
        return Err("the snapshot does not read: its values are not whole".to_owned());
    }
    Ok(head)
}

fn kept_of(file: &str, path: &Path) -> Kept {
    let size = std::fs::metadata(path).map_or(0, |m| m.len());
    let head = head_of(path, size);
    match head {
        Ok(head) => Kept {
            file: file.to_owned(),
            name: head.name,
            at: head.at,
            size,
            unsaved: head.unsaved,
            auto: head.auto,
            problem: None,
        },
        Err(problem) => Kept {
            file: file.to_owned(),
            name: file.to_owned(),
            at: 0,
            size,
            unsaved: 0,
            auto: false,
            problem: Some(problem),
        },
    }
}

/// The snapshots in `dir`, the newest first. No folder: none were taken.
pub(crate) fn list_in(dir: &Path) -> CommandResult<Vec<Kept>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io("The snapshots could not be listed", &e)),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if own_name(&name).is_ok() && entry.path().is_file() {
            out.push(kept_of(&name, &entry.path()));
        }
    }
    out.sort_by(|a, b| (b.at, &b.file).cmp(&(a.at, &a.file)));
    Ok(out)
}

/// The name as it is kept: trimmed, not empty, not too long, one line.
fn named(name: &str) -> CommandResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(refuse("Give the snapshot a name."));
    }
    if name.chars().count() > NAME_MOST {
        return Err(refuse(format!(
            "A snapshot's name is at most {NAME_MOST} characters."
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(refuse("A snapshot's name is one line of text."));
    }
    Ok(name.to_owned())
}

/// Writes `bytes` as a new snapshot in `dir`: whole under another name first, then under its own.
fn write_new(dir: &Path, at: u64, bytes: &[u8]) -> CommandResult<String> {
    let failed = |e: std::io::Error| io("The snapshot could not be written", &e);
    std::fs::create_dir_all(dir).map_err(failed)?;
    let free = (0..1000u32)
        .map(|n| format!("{at:013}-{n}{SUFFIX}"))
        .find(|name| !dir.join(name).exists());
    let name = free.ok_or_else(|| refuse("Too many snapshots were taken at once."))?;
    let temp = dir.join(format!("{name}{TEMP}"));
    let written = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, dir.join(&name))
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(failed(e));
    }
    Ok(name)
}

/// Keeps the table `doc` as it is now in `dir` under `name`. `auto`: the studio takes it by itself
/// ([`let_go_of_old`] afterwards).
pub(crate) fn keep_in(dir: &Path, doc: &TableDoc, name: &str, auto: bool) -> CommandResult<Kept> {
    let name = named(name)?;
    let had = list_in(dir)?;
    if !auto
        && had
            .iter()
            .filter(|k| !k.auto && k.problem.is_none())
            .count()
            >= MOST
    {
        return Err(refuse(format!(
            "This table has {MOST} snapshots, the most it keeps: remove one first."
        )));
    }
    let at = now_ms();
    let studio = env!("CARGO_PKG_VERSION").to_owned();
    let of = rows_of(doc);
    let bytes = (doc.session).snapshot(name, doc.title.clone(), auto, studio, at, of.as_ref())?;
    let file = write_new(dir, at, &bytes)?;
    Ok(kept_of(&file, &dir.join(&file)))
}

/// Lets go of the studio's own snapshots in `dir` past the newest [`MOST_AUTO`]: only files that read as its own,
/// and never `keep`, the one just taken, whatever the clock says of the others.
fn let_go_of_old(dir: &Path, keep: &str) {
    let kept = list_in(dir).unwrap_or_default();
    let others = kept.iter().filter(|k| k.auto && k.file != keep);
    for old in others.skip(MOST_AUTO - 1) {
        let _ = std::fs::remove_file(dir.join(&old.file));
    }
}

/// What the snapshot `file` of `dir` holds otherwise than `doc` does now. Nothing is changed.
pub(crate) fn look_in(dir: &Path, doc: &TableDoc, file: &str) -> CommandResult<Look> {
    let path = dir.join(own_name(file)?);
    let bytes = read(&path)?;
    let (_, differs) = (doc.session).snapshot_differs(&bytes, rows_of(doc).as_ref())?;
    Ok(Look {
        kept: kept_of(file, &path),
        differs,
        revision: doc.session.revision(),
    })
}

/// Puts the snapshot `file` of `dir` back onto `doc`, looked at when the table was at `revision`: one change of the
/// table, which one Undo takes back. The table as it is now is kept first. Refused, with nothing changed: a table
/// that is not edited or changed since it was looked at, a file that is no whole snapshot of this table, and a
/// table that could not be kept first.
pub(crate) fn restore_in(
    dir: &Path,
    doc: &mut TableDoc,
    file: &str,
    revision: u64,
) -> CommandResult<Restored> {
    restore_with(dir, doc, file, revision, |session, bytes, of| {
        Ok(session.restore(bytes, of)?)
    })
}

/// [`restore_in`], the table changed by `put` (a test's may refuse).
fn restore_with(
    dir: &Path,
    doc: &mut TableDoc,
    file: &str,
    revision: u64,
    put: impl FnOnce(&mut Session, &[u8], Option<&[u8; 32]>) -> CommandResult<usize>,
) -> CommandResult<Restored> {
    let path = dir.join(own_name(file)?);
    if let Some(why) = &doc.older {
        return Err(refuse(format!("{why} Nothing was changed.")));
    }
    if !doc.session.editable() {
        return Err(refuse(
            "This table is shown read-only: nothing is put back onto it. Nothing was changed.",
        ));
    }
    if doc.session.revision() != revision {
        return Err(refuse(
            "The table changed since you looked at the snapshot: look at it again. Nothing was changed.",
        ));
    }
    let bytes = read(&path)?;
    let of = rows_of(doc);
    let (head, differs) = doc.session.snapshot_differs(&bytes, of.as_ref())?;
    if differs.is_empty() {
        return Ok(Restored {
            state: doc_state(doc),
            changed: 0,
            before: None,
        });
    }
    let label = format!("Before “{}” was put back", head.name);
    let label: String = label.chars().take(NAME_MOST).collect();
    let before = keep_in(dir, doc, &label, true).map_err(|e| {
        let why = e.message;
        refuse(format!(
            "The table as it is now could not be kept first ({why}). Nothing was changed."
        ))
    })?;
    let changed = match put(&mut doc.session, &bytes, of.as_ref()) {
        Ok(changed) => changed,
        Err(e) => {
            // Refused, so the table is as it was: what was kept of it just now is of no use, and takes no older
            // one's place.
            let _ = std::fs::remove_file(dir.join(&before.file));
            return Err(e);
        }
    };
    let_go_of_old(dir, &before.file);
    tracing::info!("a snapshot put back: {changed} list(s) of {}", doc.title);
    Ok(Restored {
        state: doc_state(doc),
        changed,
        before: Some(before),
    })
}

/// Removes the snapshot `file` of `dir`: that file and no other.
pub(crate) fn remove_in(dir: &Path, file: &str) -> CommandResult<()> {
    let path = dir.join(own_name(file)?);
    if !path.is_file() {
        return Err(refuse("That snapshot is not there any more."));
    }
    std::fs::remove_file(&path).map_err(|e| io("The snapshot could not be removed", &e))
}

/// The snapshots of the open table `table_id`, the newest first. Reads only.
#[tauri::command]
pub async fn table_history(app: AppHandle, table_id: u64) -> CommandResult<Vec<Kept>> {
    on_state(&app, move |state| {
        with_doc(state, table_id, |doc| list_in(&dir_of(state, doc)?))
    })
    .await
}

/// Keeps the open table `table_id` as it is now, unsaved changes and all, under `name`. The table is not changed.
#[tauri::command]
pub async fn table_history_keep(
    app: AppHandle,
    table_id: u64,
    name: String,
) -> CommandResult<Kept> {
    on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            keep_in(&dir_of(state, doc)?, doc, &name, false)
        })
    })
    .await
}

/// What the snapshot `file` holds otherwise than the open table `table_id` does now. Reads only.
#[tauri::command]
pub async fn table_history_look(
    app: AppHandle,
    table_id: u64,
    file: String,
) -> CommandResult<Look> {
    on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            look_in(&dir_of(state, doc)?, doc, &file)
        })
    })
    .await
}

/// Puts the snapshot `file` back onto the open table `table_id` as one change ([`restore_in`]). Nothing is saved.
#[tauri::command]
pub async fn table_history_restore(
    app: AppHandle,
    table_id: u64,
    file: String,
    revision: u64,
) -> CommandResult<Restored> {
    on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            restore_in(&dir_of(state, doc)?, doc, &file, revision)
        })
    })
    .await
}

/// Removes the snapshot `file` of the open table `table_id`. The table is not changed.
#[tauri::command]
pub async fn table_history_remove(
    app: AppHandle,
    table_id: u64,
    file: String,
) -> CommandResult<()> {
    on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            remove_in(&dir_of(state, doc)?, &file)
        })
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "table_history_tests.rs"]
mod tests;
