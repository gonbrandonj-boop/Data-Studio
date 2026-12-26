//! What a cloned row gets of its own in an old client beside its values: files of its own for its model
//! ([`super::clone_skin`]) and an icon of its own ([`super::clone_icon`]). The client's change list is held once for
//! all of it ([`hold`]), before any table is locked, and all its files go into the list as one change ([`stage`])
//! that the copy's Undo takes back with the tables' steps (`changes/step.rs`, `undo_group::step_list`).

use std::path::PathBuf;
use std::sync::Arc;

use super::changes::{self, ChangeList, ClientChanges, ListStep, StepFile};
use super::changes_table::client_table;
use super::glb_replace::{self, Made};
use super::hold::Held;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// The client of a copy that gets something of its own: its change list is held until this is dropped.
pub(crate) struct HeldClient {
    pub archive: Arc<OpenArchive>,
    pub id: u64,
    pub work: PathBuf,
    /// The change list as it was when it was held.
    pub before: ChangeList,
    _held: Held,
}

/// One file of the copy's own: its path as the client's lists name it, its path in the index, the entry it takes the
/// place of (none: a new file), its bytes, and the bytes of the staged copy of that entry it takes the place of.
#[derive(Clone)]
pub(crate) struct OwnFile {
    pub path: String,
    pub index_path: Vec<u8>,
    pub entry: Option<usize>,
    pub bytes: Vec<u8>,
    pub earlier: Option<Vec<u8>>,
    /// It names, or is named by, rows of other files of the copy ([`StepFile::tied`]).
    pub tied: bool,
}

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// Holds the change list of the client the open table `main_id` is of, whose index the page saw as `seen`. The list
/// first, then the documents: the order the list's save and Undo take them in.
pub(crate) fn hold(state: &AppState, main_id: u64, seen: &str) -> CommandResult<HeldClient> {
    let id = with_doc(state, main_id, |main| {
        (client_table(state, main).map(|(id, _)| id)).ok_or_else(|| {
            refuse("Only a row of an old client's table gets files or an icon of its own")
        })
    })?;
    let archive = changes::client_seen(state, id, seen)?;
    let work = changes::work_of(state, &archive)?;
    let held = super::hold::hold(&work)?;
    let before = changes::current(&archive, &work)?;
    Ok(HeldClient {
        archive,
        id,
        work,
        before,
        _held: held,
    })
}

/// Puts `files` into the held change list as one change. What the list shows then, and the step that takes them out
/// again with the tables' steps.
pub(crate) fn stage(
    held: &HeldClient,
    files: &[OwnFile],
) -> CommandResult<(ClientChanges, u64, ListStep)> {
    let made: Vec<Made> = (files.iter())
        .map(|f| Made {
            path: f.path.clone(),
            entry: f.entry,
            bytes: f.bytes.clone(),
        })
        .collect();
    let view = glb_replace::stage(&held.work, &held.archive, held.id, &made)?;
    let now = match super::clone_skin::read_list(&held.work) {
        Ok(now) => now,
        // The files are in the list and the tables are about to be taken back: the list goes back with them, and
        // with it the copies it named before, which the new ones took the place of.
        Err(why) => return Err(back(held, files, why)),
    };
    let kept: Vec<StepFile> = (files.iter())
        .map(|f| StepFile {
            entry: f.entry,
            path: f.index_path.clone(),
            bytes: f.bytes.clone(),
            tied: f.tied,
        })
        .collect();
    let earlier: Vec<(usize, Vec<u8>)> = (files.iter())
        .filter_map(|f| Some((f.entry?, f.earlier.clone()?)))
        .collect();
    let step = ListStep::of_files(held.id, (&held.before, &now), &kept, &earlier);
    Ok((view, held.id, step))
}

/// The list written as it was before `files` went in; `why` it has to be, with what could not be put back.
fn back(held: &HeldClient, files: &[OwnFile], why: CommandError) -> CommandError {
    let copies: Vec<String> = (held.before.next..)
        .take(files.len())
        .map(|n| format!("{n}.copy"))
        .collect();
    // A copy the new one took the place of was removed with it: it is written again before the list names it.
    let rewritten = files.iter().try_for_each(|f| {
        let (Some(entry), Some(bytes)) = (f.entry, &f.earlier) else {
            return Ok(());
        };
        changes::write_copy_of(&held.work, &held.before, entry, bytes)
    });
    match rewritten.and_then(|()| changes::put_back(&held.work, &held.before, &copies)) {
        Ok(()) => why,
        Err(e) => refuse(format!(
            "The copy was not made ({}), and its files stayed in the client's change list ({}): undo them there",
            why.message, e.message
        )),
    }
}
