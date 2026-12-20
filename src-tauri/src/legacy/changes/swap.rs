//! What one staging did to an old client's change list, kept so it can be taken back whole later: the changes it
//! took out (with the bytes of the copies it removed) and the ones it put in. A map's save keeps one, and Undo on the
//! map's tab steps back over that save with it (`map_edit::steps`). Taken back only while the list still holds
//! exactly what the staging put in; refused, nothing is changed.

use std::path::Path;

use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;
use studio_formats::file_name::{decode_ansi, fold};

use super::{
    COPIES, Change, ChangeList, ClientChanges, Staged, current, refuse, refuse_deleted,
    refuse_made_twice, remove_copies, tidy, view_of, write,
};
use crate::error::{CommandError, CommandResult};
use crate::state::OpenArchive;

/// A change the staging took out, and the bytes of its copy when the staging removed that file.
#[derive(Debug)]
struct Row {
    staged: Staged,
    copy: Option<Vec<u8>>,
}

/// The list before a staging, with the bytes of the copies the staging may remove.
pub(crate) struct Before {
    list: ChangeList,
    copies: Vec<(String, Vec<u8>)>,
}

#[derive(Debug)]
pub(crate) struct Swap {
    index_sha256: String,
    before: Vec<Row>,
    after: Vec<Staged>,
}

fn copy_bytes(work: &Path, file: &str, sha: &str) -> CommandResult<Vec<u8>> {
    let path = work.join(COPIES).join(file);
    let bytes = std::fs::read(&path)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))?;
    match hex::encode(sha256(&bytes)) == sha {
        true => Ok(bytes),
        false => Err(refuse(format!(
            "{} is not the copy the studio kept",
            path.display()
        ))),
    }
}

impl Before {
    /// `list` as it is before files `entries` are replaced and paths `added` are added: the copies of the changes
    /// such a staging takes the place of are read now, as it removes them. Run while holding the list.
    pub(crate) fn of(
        work: &Path,
        list: &ChangeList,
        entries: &[usize],
        added: &[Vec<u8>],
    ) -> CommandResult<Self> {
        let goes = |s: &&Staged| match &s.change {
            Change::Replace { entry, .. } => entries.contains(entry),
            Change::Add { path, .. } => added.iter().any(|a| fold(a) == fold(path)),
            _ => false,
        };
        let mut copies = Vec::new();
        for staged in list.changes.iter().filter(goes) {
            if let Some(copy) = staged.change.copy() {
                copies.push((
                    copy.file.clone(),
                    copy_bytes(work, &copy.file, &copy.sha256)?,
                ));
            }
        }
        Ok(Self {
            list: list.clone(),
            copies,
        })
    }

    /// What the staging that left the list as `now` did; why not, when a copy it removed was not read before and
    /// cannot be read now: that staging cannot be taken back.
    pub(crate) fn to(self, work: &Path, now: &ChangeList) -> Result<Swap, String> {
        let Self { list, mut copies } = self;
        let named = |file: &str| {
            now.changes
                .iter()
                .any(|s| s.change.copy().is_some_and(|c| c.file == file))
        };
        let mut before = Vec::new();
        for staged in list.changes.iter().filter(|s| !now.changes.contains(s)) {
            let copy = match staged.change.copy() {
                // Still named by the list: the file stays, and is checked when the staging is taken back.
                Some(c) if named(&c.file) => None,
                Some(c) => {
                    let at = copies.iter().position(|(file, _)| *file == c.file);
                    let bytes = match at {
                        Some(at) => copies.swap_remove(at).1,
                        None => copy_bytes(work, &c.file, &c.sha256).map_err(|e| e.message)?,
                    };
                    Some(bytes)
                }
                None => None,
            };
            before.push(Row {
                staged: staged.clone(),
                copy,
            });
        }
        let after = (now.changes.iter())
            .filter(|s| !list.changes.contains(s))
            .cloned()
            .collect();
        Ok(Swap {
            index_sha256: now.index_sha256.clone(),
            before,
            after,
        })
    }
}

impl Swap {
    /// A staging that changed nothing, for tests of what is kept.
    #[cfg(test)]
    pub(crate) fn of_nothing() -> Self {
        Self {
            index_sha256: String::new(),
            before: Vec::new(),
            after: Vec::new(),
        }
    }

    /// The bytes it holds in memory.
    pub(crate) fn bytes(&self) -> usize {
        (self.before.iter())
            .map(|r| r.copy.as_ref().map_or(0, Vec::len))
            .sum()
    }

    /// Takes the staging back in the list of client `id`: its changes go out, with their copies, and the ones it took
    /// out go in again, with theirs. All of it or nothing. Refused when the list no longer holds exactly what the
    /// staging put in.
    #[cfg(test)]
    pub(crate) fn back(
        &self,
        state: &crate::state::AppState,
        id: u64,
    ) -> CommandResult<ClientChanges> {
        let archive = state.archive(id)?;
        let work = super::work_of(state, &archive)?;
        let _held = super::hold(&work)?;
        self.back_held(id, &archive, &work)
    }

    /// [`Swap::back`] for a caller that holds the list of `archive`, kept in `work`, already (`hold`).
    pub(crate) fn back_held(
        &self,
        id: u64,
        archive: &OpenArchive,
        work: &Path,
    ) -> CommandResult<ClientChanges> {
        let index = archive.pack.client().index();
        let mut list = current(archive, work)?;
        if list.index_sha256 != self.index_sha256 {
            return Err(refuse(
                "the client's data.sah was saved or changed since, so its change list is another one",
            ));
        }
        let mut gone = Vec::new();
        for row in &self.after {
            let Some(at) = list.changes.iter().position(|s| s == row) else {
                return Err(refuse(format!(
                    "the change of {} in the client's change list was undone or changed since that save",
                    decode_ansi(row.change.path())
                )));
            };
            let change = list.changes.remove(at);
            gone.extend(change.change.copy().map(|c| c.file.clone()));
        }
        let mut made: Vec<(String, &Vec<u8>)> = Vec::new();
        for Row { staged, copy } in &self.before {
            let entry = match &staged.change {
                Change::Replace { entry, .. } | Change::RenameFile { entry, .. } => Some(*entry),
                _ => None,
            };
            refuse_deleted(&list.changes, index, staged.change.path(), entry)?;
            refuse_made_twice(&list.changes, &staged.change, index)?;
            match (staged.change.copy(), copy) {
                (Some(of), Some(bytes)) => made.push((of.file.clone(), bytes)),
                // Its file stayed when the staging ran: it must still be the copy the change names.
                (Some(of), None) => drop(copy_bytes(work, &of.file, &of.sha256)?),
                _ => {}
            }
            list.changes.push(staged.clone());
        }
        list.changes.sort_by_key(|s| s.id);
        tidy(&mut list);
        let names: Vec<String> = made.iter().map(|(file, _)| file.clone()).collect();
        let written = (made.iter())
            .try_for_each(|(file, bytes)| -> CommandResult<()> {
                write_atomically(&work.join(COPIES).join(file), bytes)?;
                Ok(())
            })
            .and_then(|()| write(work, &list));
        if let Err(e) = written {
            remove_copies(work, &names);
            return Err(e);
        }
        let kept = |file: &String| {
            list.changes
                .iter()
                .any(|s| s.change.copy().is_some_and(|c| c.file == *file))
        };
        gone.retain(|file| !kept(file));
        remove_copies(work, &gone);
        view_of(id, archive, work, &list)
    }
}
