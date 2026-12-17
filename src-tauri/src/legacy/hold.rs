//! Holding an old client's change list: one change of a list, or one save, at a time in
//! this studio and in any other on this machine and the copies being made outside that hold.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use studio_formats::archive::folder_write::FolderLock;

use super::changes::{COPIES, ChangeList};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// One change of a list, or one save, at a time.
static CHANGING: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    // The list is on the disk, written whole or not at all: a panic in another change leaves nothing half done.
    CHANGING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Held while a change list is read, changed and written: [`lock`] in this studio, and the folder lock of the list's
/// copies (the one builds and extractions take) against another studio on this machine.
pub(crate) struct Held {
    _studio: FolderLock,
    _here: MutexGuard<'static, ()>,
}

/// Takes the change list kept in `work`; refused while another studio changes it.
pub(crate) fn hold(work: &Path) -> CommandResult<Held> {
    let here = lock();
    let copies = work.join(COPIES);
    std::fs::create_dir_all(&copies)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", copies.display())))?;
    match FolderLock::take_for(&copies, "a change of an old client's change list")? {
        Ok(studio) => Ok(Held {
            _studio: studio,
            _here: here,
        }),
        // The lock's own words: a job of this studio above the work folder is not another studio.
        Err(by) => Err(CommandError::new(
            "conflict",
            format!(
                "This client's change list is held right now by {by}: nothing was changed. Try again when it is done."
            ),
        )),
    }
}

/// What a save of an open client runs as ([`running`]).
pub(crate) const SAVED: &str = "saved";
/// What a rebuild, which reads the open client whole, runs as ([`running`]).
pub(crate) const REBUILT: &str = "rebuilt";
/// What a Refresh of an open extracted folder, which opens it anew, runs as ([`running`]).
pub(crate) const REFRESHED: &str = "refreshed";

/// A save or a rebuild running on an open client ([`running`]), given back when dropped.
pub(crate) struct Running {
    runs: Arc<Mutex<HashMap<u64, (&'static str, usize)>>>,
    id: u64,
}

/// Claims the open client `id` for a save ([`SAVED`]) or a rebuild ([`REBUILT`]) of it, never waiting: while the other
/// runs on it, `Err` gives what that runs as, and the caller refuses. Saves still wait for each other on [`lock`], and
/// rebuilds only read the client, so neither refuses its own kind.
pub(crate) fn running(
    state: &AppState,
    id: u64,
    what: &'static str,
) -> Result<Running, &'static str> {
    let mut runs = (state.client_runs.lock()).unwrap_or_else(PoisonError::into_inner);
    let (kind, count) = runs.entry(id).or_insert((what, 0));
    if *kind != what {
        return Err(*kind);
    }
    *count += 1;
    Ok(Running {
        runs: Arc::clone(&state.client_runs),
        id,
    })
}

impl Drop for Running {
    fn drop(&mut self) {
        let mut runs = (self.runs.lock()).unwrap_or_else(PoisonError::into_inner);
        if let Some((_, count)) = runs.get_mut(&self.id) {
            *count -= 1;
            if *count == 0 {
                runs.remove(&self.id);
            }
        }
    }
}

/// The `<n>.part` copies being made now, in this studio: never named as left by an ended import.
static COPYING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// The copies `parts` being made, named in [`COPYING`] until it is dropped.
pub(super) struct Copying(Vec<PathBuf>);

impl Copying {
    pub(super) fn new(parts: Vec<PathBuf>) -> Self {
        let mut copying = COPYING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        copying.extend(parts.iter().cloned());
        Self(parts)
    }
}

impl Drop for Copying {
    fn drop(&mut self) {
        let mut copying = COPYING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for part in &self.0 {
            copying.remove(part);
        }
    }
}

/// The unfinished copy of change `n` in `work`.
pub(super) fn part_of(work: &Path, n: u64) -> PathBuf {
    work.join(COPIES).join(format!("{n}.part"))
}

/// The `<n>.<extension>` files of `work`'s copies with `n` below the list's next number that no change names; for
/// `part`, none being made now ([`COPYING`]).
pub(super) fn unnamed(work: &Path, list: &ChangeList, extension: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(work.join(COPIES)) else {
        return Vec::new();
    };
    let named: BTreeSet<String> = (list.changes.iter())
        .filter_map(|s| {
            s.change
                .copy()
                .map(|c| c.file.replace(".copy", &format!(".{extension}")))
        })
        .collect();
    let copying = COPYING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut out: Vec<String> = (entries.filter_map(Result::ok))
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|name| {
            let n = name.strip_suffix(&format!(".{extension}"));
            n.and_then(|n| n.parse::<u64>().ok())
                .is_some_and(|n| n < list.next)
        })
        .filter(|name| !named.contains(name) && !copying.contains(&work.join(COPIES).join(name)))
        .collect();
    out.sort();
    out
}
