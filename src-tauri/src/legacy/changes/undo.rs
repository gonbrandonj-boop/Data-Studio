//! A change list's Undo, moved out of `changes.rs` as it
//! was: one change, with those staged with it as one, taken out under the list's hold; a lost change's copy set aside.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use studio_formats::file_name::{basename, decode_ansi};

use super::{
    COPIES, Change, ClientChanges, PairedServer, PairedUndo, Staged, current, hold, refuse,
    remove_copies, same_copy, shown, tidy, view_of, work_of, write,
};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// [`undo_as`] of a change not saved with a server's file (the tests' Undo).
#[cfg(test)]
pub(crate) fn undo(state: &AppState, id: u64, change: u64) -> CommandResult<ClientChanges> {
    undo_as(state, id, change, None)
}

/// Takes change `change` out of the list, with the changes staged with it as one; their copies go.
/// A replacement whose file is open in a document waits until it is closed, so no document shows bytes the list no
/// longer keeps. `paired`: what the Undo of a paired change takes back, asked first.
pub(crate) fn undo_as(
    state: &AppState,
    id: u64,
    change: u64,
    paired: Option<PairedUndo>,
) -> CommandResult<ClientChanges> {
    // A server file put back is written as a paired save writes it: never beside a table file's save.
    let _saves = (paired == Some(PairedUndo::Both))
        .then(|| (state.file_save.lock()).unwrap_or_else(std::sync::PoisonError::into_inner));
    let archive = state.archive(id)?;
    let work = work_of(state, &archive)?;
    let _held = hold(&work)?;
    let mut list = current(&archive, &work)?;
    let with = (list.changes.iter().find(|s| s.id == change))
        .ok_or_else(|| refuse("That change is not in the list: it was saved or undone already"))?
        .with;
    let undone = |s: &Staged| s.id == change || (with.is_some() && s.with == with);
    let index = archive.pack.client().index();
    for staged in list.changes.iter().filter(|s| undone(s)) {
        let Change::Replace {
            entry, path, which, ..
        } = &staged.change
        else {
            continue;
        };
        // The tabs of the file the replacement is on now; a lost one is on none, by its own copy.
        let entry = match staged.lost {
            None => Some(*entry),
            Some(_) => same_copy(&index.files(), path, *which),
        };
        let open = entry.map(|e| state.open_documents(id, Some(e)));
        if let Some(open) = open.filter(|open| !open.is_empty()) {
            return Err(refuse(format!(
                "{} is open in the studio ({}): close it, then undo its replacement. Nothing was changed.",
                shown(index, path),
                open.join(", ")
            )));
        }
    }
    let servers: Vec<PairedServer> = (list.changes.iter().filter(|s| undone(s)))
        .filter_map(|s| s.change.copy().and_then(|c| c.paired.clone()))
        .collect();
    let back = crate::legacy::pairs_undo::take_back(state, &servers, paired)?;
    let (gone, kept): (Vec<Staged>, Vec<Staged>) = std::mem::take(&mut list.changes)
        .into_iter()
        .partition(|s| undone(s));
    // A lost change's copy may hold the only bytes of what was typed, so its Undo sets it aside
    // first; refused, with nothing changed (the paired server rows put back too), when it cannot.
    let (lost, copies): (Vec<&Staged>, Vec<&Staged>) = gone.iter().partition(|s| s.lost.is_some());
    let aside = match set_aside(&work, &lost) {
        Ok(aside) => aside,
        Err(e) => return Err(back.undone(state, e)),
    };
    list.changes = kept;
    tidy(&mut list);
    if let Err(e) = write(&work, &list) {
        aside
            .iter()
            .rev()
            .for_each(|(from, to)| drop(std::fs::rename(to, from)));
        return Err(back.undone(state, e));
    }
    let copies: Vec<String> = (copies.iter())
        .filter_map(|s| s.change.copy().map(|c| c.file.clone()))
        .collect();
    remove_copies(&work, &copies);
    let mut view = view_of(id, &archive, &work, &list)?;
    let kept = (!aside.is_empty()).then(|| {
        let kept: Vec<String> = aside
            .iter()
            .map(|(_, to)| to.display().to_string())
            .collect();
        format!(
            "The change was lost, so the bytes it held are kept, not removed: {}.",
            kept.join(", ")
        )
    });
    view.note = match (back.note(), kept) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (a, b) => a.or(b),
    };
    Ok(view)
}

/// The folder of a place where the copies of undone lost changes are set aside.
const UNDONE: &str = "undone";

/// Moves the copies of the lost changes `lost` out of the list's folder into [`UNDONE`], each named by its change and
/// file; each copy's place before and after. Refused, with every copy moved back, when one does not move.
fn set_aside(work: &Path, lost: &[&Staged]) -> CommandResult<Vec<(PathBuf, PathBuf)>> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for staged in lost {
        let Some(copy) = staged.change.copy() else {
            continue;
        };
        let name = decode_ansi(basename(staged.change.path()));
        let (from, to) = (
            work.join(COPIES).join(&copy.file),
            work.join(UNDONE).join(format!("{} {name}", staged.id)),
        );
        let made = std::fs::create_dir_all(work.join(UNDONE)).and_then(|()| match to.exists() {
            true => Err(std::io::Error::new(
                ErrorKind::AlreadyExists,
                "it is there already",
            )),
            false => std::fs::rename(&from, &to),
        });
        if let Err(e) = made {
            moved
                .iter()
                .rev()
                .for_each(|(from, to)| drop(std::fs::rename(to, from)));
            return Err(CommandError::new(
                "io",
                format!(
                    "The bytes this change held could not be kept in {} ({e}). Nothing was changed.",
                    to.display()
                ),
            ));
        }
        moved.push((from, to));
    }
    Ok(moved)
}
