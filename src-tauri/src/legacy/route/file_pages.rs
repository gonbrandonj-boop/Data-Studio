//! The code page chosen by hand for a table file on the disk, kept in the studio's own folder so the file opens in it
//! the next time: a file belongs to no client, whose setup keeps such a choice for its own tables
//! ([`super::page_of`]). The choice is kept for the file the table's texts are in
//! ([`crate::commands::table_files::TableFile::texts_file`]): an Episode 8 table's text file, whichever of its two
//! files it was opened from, as a client keeps it by [`super::texts_entry`]; any other table's own file. So each
//! language file of a table has its own choice. Each choice is kept with the SHA-256 of that file as it was when
//! chosen (or last saved by the studio): a file of that path with other bytes is another file, and opens as if
//! nothing was chosen. Nothing here reads or writes the table file itself.
//!
//! Every studio of this Windows account keeps its choices in the one file: each change reads it again, changes its own
//! entry and writes it, while no other studio does ([`LOCKED`]). Of two choices for one file the later one is kept.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;
use studio_formats::tables::text::CodePage;

use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// The file in the profile that keeps the choices.
const FILE: &str = "table-pages.json";

/// The folder in the studio's own folder of the profile that is locked while the choices are changed. It holds nothing
/// else, so no other job of a studio waits for it.
const LOCKED: &str = "table-pages";

/// One change of the kept choices at a time.
static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    /// By the file's full path.
    #[serde(default)]
    files: BTreeMap<String, Choice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Choice {
    /// The page's label.
    page: String,
    /// [`stamp`] of the file when the page was chosen, or when the studio last saved it.
    sha256: String,
    /// [`stamp`] of the bytes a studio is writing as this file just now ([`writing`]): the file with those is the file
    /// the page was chosen for too. A studio that opens it between that write and the new `sha256` finds the choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// The files the studio wrote whose kept choice could not be given their new [`stamp`], by [`key`]: the choice is
/// theirs still, and the next change of the kept choices that is written gives it to them. Lost when the studio ends.
#[derive(Default)]
pub(crate) struct Owed(Mutex<BTreeMap<String, Stamp>>);

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    /// The stamp the choice was kept with; `None` when the kept choices did not read then.
    was: Option<String>,
    now: String,
}

impl Stamp {
    /// Whether it is owed to `choice`: one chosen anew since has a stamp of its own.
    fn is_of(&self, choice: &Choice) -> bool {
        self.was.as_ref().is_none_or(|was| *was == choice.sha256)
    }
}

impl Owed {
    fn held(&self) -> MutexGuard<'_, BTreeMap<String, Stamp>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What tells the bytes `texts` of the file a table's texts are in from another file's: their SHA-256.
pub(crate) fn stamp(texts: &[u8]) -> String {
    hex::encode(sha256(texts))
}

/// What the file at `path` is kept by: its full path, so one file has one choice however its path was written.
pub(crate) fn kept_as(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

fn file_of(state: &AppState) -> Option<PathBuf> {
    Some(state.profile.as_ref()?.join(FILE))
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The kept choices; none when there is no file yet. One that does not read is refused, and left as it is.
fn read(file: &Path) -> CommandResult<Kept> {
    let unread = |e: &dyn std::fmt::Display| {
        CommandError::new(
            "invalid_data",
            format!(
                "{} cannot be read: {e}; it is left as it is",
                file.display()
            ),
        )
    };
    match std::fs::read_to_string(file) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| unread(&e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Kept::default()),
        Err(e) => Err(unread(&e)),
    }
}

/// Keeps every other studio from changing the kept choices until it is dropped; refused, in words, when one is still
/// at it after a short wait.
fn lock(profile: &Path) -> CommandResult<FolderLock> {
    let folder = profile.join(crate::edition::NAME).join(LOCKED);
    std::fs::create_dir_all(&folder)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", folder.display())))?;
    FolderLock::take_waiting(&folder, "a change of the kept code pages")?.map_err(|by| {
        CommandError::new(
            "conflict",
            format!("the kept code pages are being changed by {by}"),
        )
    })
}

/// Changes the kept choices with `edit`, which says whether anything changed, and gives those that are [`Owed`] one
/// their stamp; written whole or not at all.
fn change(state: &AppState, edit: impl FnOnce(&mut Kept) -> bool) -> CommandResult<()> {
    let (Some(profile), Some(file)) = (&state.profile, file_of(state)) else {
        return Err(CommandError::new(
            "io",
            "%LOCALAPPDATA% is not set: the studio has no folder to keep the choice in",
        ));
    };
    let _one = CHANGING.lock().unwrap_or_else(PoisonError::into_inner);
    let _alone = lock(profile)?;
    // Read only now: what another studio kept until here stays.
    let mut kept = read(&file)?;
    let owed = state.owed_pages.held().clone();
    let mut changed = false;
    for (key, stamp) in &owed {
        if let Some(choice) = kept.files.get_mut(key)
            && stamp.is_of(choice)
            && choice.sha256 != stamp.now
        {
            choice.sha256.clone_from(&stamp.now);
            changed = true;
        }
    }
    changed |= edit(&mut kept);
    // A write that was said beforehand and is kept on now is said no more.
    for choice in kept.files.values_mut() {
        if choice.next.as_ref() == Some(&choice.sha256) {
            choice.next = None;
            changed = true;
        }
    }
    if changed {
        let text = serde_json::to_string_pretty(&kept).map_err(|e| {
            CommandError::new("internal", format!("the choice could not be written: {e}"))
        })?;
        crate::commands::working::write_atomic(&file, text.as_bytes())?;
    }
    // One owed since stays owed.
    (state.owed_pages.held()).retain(|key, stamp| owed.get(key) != Some(stamp));
    Ok(())
}

/// The page chosen for the file at `path` (its full path), and each [`stamp`] the file it was chosen for may have: the
/// one it is kept with, and the one it is [`Owed`]. `None` when none was chosen, or the kept choices do not read
/// just now.
pub(crate) fn chosen(state: &AppState, path: &Path) -> Option<(CodePage, Vec<String>)> {
    look(state, path).unwrap_or_else(|e| {
        tracing::warn!("{}", e.message);
        None
    })
}

/// [`chosen`], with kept choices that do not read told apart from no choice.
fn look(state: &AppState, path: &Path) -> CommandResult<Option<(CodePage, Vec<String>)>> {
    let Some(file) = file_of(state) else {
        return Ok(None);
    };
    let kept = read(&file)?;
    Ok(kept.files.get(&key(path)).and_then(|choice| {
        let page = CodePage::from_label(&choice.page).ok()?;
        let owed = state.owed_pages.held();
        let owed = owed.get(&key(path)).filter(|stamp| stamp.is_of(choice));
        let stamps = std::iter::once(&choice.sha256)
            .chain(&choice.next)
            .chain(owed.map(|stamp| &stamp.now));
        Some((page, stamps.cloned().collect()))
    }))
}

/// Whether the file at `path` has a page chosen by hand, or may have one: the kept choices do not read just now.
pub(crate) fn may_be_chosen(state: &AppState, path: &Path) -> bool {
    !matches!(look(state, path), Ok(None))
}

/// Whether the kept choices do not read just now, so the file at `path` may have one that is not known.
pub(crate) fn unread(state: &AppState, path: &Path) -> bool {
    look(state, path).is_err()
}

/// Keeps `page` for the file at `path`, whose bytes have the [`stamp`] `stamp` now.
pub(crate) fn choose(
    state: &AppState,
    path: &Path,
    page: CodePage,
    stamp: String,
) -> CommandResult<()> {
    let choice = Choice {
        page: page.label().to_owned(),
        sha256: stamp,
        next: None,
    };
    change(state, |kept| {
        kept.files.insert(key(path), choice.clone()) != Some(choice)
    })
}

/// Keeps no page for the file at `path` any more. Refused when the kept choices do not read: one may be among them.
pub(crate) fn forget(state: &AppState, path: &Path) -> CommandResult<()> {
    // Nothing kept and no place to keep it: nothing to forget.
    if kept_stamp(state, path)?.is_none() {
        return Ok(());
    }
    change(state, |kept| kept.files.remove(&key(path)).is_some())
}

/// The file at `path` was read with other bytes than the choice kept for it was made for; `seen`: each stamp the
/// choice had when that was found ([`chosen`]). The choice is another file's and is kept no more, unless it is not
/// as it was found: a studio that saved the file meanwhile gave it a new stamp, or said the bytes it is about to
/// write ([`writing`]), and the choice is that file's. Whether it was taken away.
pub(crate) fn outdated(state: &AppState, path: &Path, seen: &[String]) -> CommandResult<bool> {
    if kept_stamp(state, path)?.is_none() {
        return Ok(false);
    }
    let mut gone = false;
    change(state, |kept| {
        let as_found = kept.files.get(&key(path)).is_some_and(|choice| {
            seen.contains(&choice.sha256) && choice.next.iter().all(|next| seen.contains(next))
        });
        gone = as_found && kept.files.remove(&key(path)).is_some();
        gone
    })?;
    Ok(gone)
}

/// The studio is about to write `bytes` as the file at `path`: from now on the choice kept for the file is the file's
/// with those bytes too. Without this, a studio that opens the file after the write and before [`saved`] or
/// [`written`] gave the choice its new stamp would take the file for another, and the choice away. Nothing is said
/// when it cannot be kept: what follows the write says what could not be.
pub(crate) fn writing(state: &AppState, path: &Path, bytes: &[u8]) {
    let path = kept_as(path);
    let next = stamp(bytes);
    if !matches!(kept_stamp(state, &path), Ok(Some(was)) if was != next) {
        return;
    }
    let said = change(state, |kept| match kept.files.get_mut(&key(&path)) {
        Some(choice) if choice.sha256 != next && choice.next.as_ref() != Some(&next) => {
            choice.next = Some(next.clone());
            true
        }
        _ => false,
    });
    if let Err(e) = said {
        tracing::warn!(
            "the bytes about to be written were not said with the file's kept code page: {}",
            e.message
        );
    }
}

/// The studio itself wrote `bytes` as the file at `path`, outside a table's own save (a backup put back, a paired
/// save into a server's file, the Undo of one): a page kept for that file by hand stays its page. As [`saved`] says.
#[must_use = "says to the user that a choice may be lost"]
pub(crate) fn written(state: &AppState, path: &Path, bytes: &[u8]) -> Option<String> {
    saved(state, &kept_as(path), stamp(bytes))
}

/// The stamp kept with the choice for `path`, also with a page that is not offered any more; `None`: nothing is kept.
fn kept_stamp(state: &AppState, path: &Path) -> CommandResult<Option<String>> {
    let Some(file) = file_of(state) else {
        return Ok(None);
    };
    let mut kept = read(&file)?;
    Ok(kept.files.remove(&key(path)).map(|choice| choice.sha256))
}

/// The studio saved the file at `path`, which has the [`stamp`] `stamp` now: a page kept for it stays its page. When
/// that could not be written it stays so for as long as this studio runs ([`Owed`]), and the user is to be told what
/// is returned: the choice may not be there when the studio is started again.
#[must_use = "says to the user that a choice may be lost"]
pub(crate) fn saved(state: &AppState, path: &Path, stamp: String) -> Option<String> {
    let was = kept_stamp(state, path);
    let known = was.is_ok();
    let done = match was {
        Ok(None) => return None,
        Ok(Some(was)) => {
            let owed = Stamp {
                was: Some(was),
                now: stamp,
            };
            state.owed_pages.held().insert(key(path), owed);
            change(state, |_| false)
        }
        Err(e) => {
            let mut owed = state.owed_pages.held();
            let was = owed.get(&key(path)).and_then(|stamp| stamp.was.clone());
            owed.insert(key(path), Stamp { was, now: stamp });
            Err(e)
        }
    };
    let why = done.err()?.message;
    tracing::warn!("a saved file's kept code page was not kept on: {why}");
    let name = crate::file_io::name_of(path);
    let why = why.trim_end_matches('.');
    Some(match known {
        true => format!(
            "{name} is written, but the code page chosen for it by hand could not be kept for the file as it is now \
             ({why}). Until the studio is closed the file still opens in it; after that, look at its texts when you \
             open it, and choose the page again if they are wrong."
        ),
        false => format!(
            "{name} is written, but a code page chosen for it by hand, if there is one, could not be kept for the file \
             as it is now ({why}). Look at its texts when you open it again, and choose the page again if they are \
             wrong."
        ),
    })
}
