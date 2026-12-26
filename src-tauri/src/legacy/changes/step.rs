//! What an action of an open table did to its old client's change list, undone and redone with the table's own step
//! (B17): the changes it took out, the ones it put in, and the bytes of their copies.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;
use studio_formats::file_name::decode_ansi;

use super::{
    COPIES, Change, ChangeList, Held, Staged, current, hold, refuse, refuse_deleted,
    refuse_made_twice, remove_copies, tidy, work_of, write,
};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::undo_group::Way;

/// A change of the list, and the bytes of its copy.
#[derive(Debug)]
struct Row {
    staged: Staged,
    copy: Option<Vec<u8>>,
}

#[derive(Debug)]
pub(crate) struct ListStep {
    archive: u64,
    /// The table's file. A later save of the table, undone since, left another change of it in the list. `None`: the
    /// action changed no table's file, only put files of its own into the list ([`ListStep::of_files`]).
    pub entry: Option<usize>,
    index_sha256: String,
    before: Vec<Row>,
    after: Vec<Row>,
    /// What the table's file holds before and after ([`crate::state::TableDoc::on_disk`]).
    on_disk: [Option<[u8; 32]>; 2],
    /// The files of the client this step's files take the place of that name each other's rows (a costume's table
    /// and its lists): one of them changed again since refuses the step whole ([`StepFile::tied`]).
    tied: Vec<usize>,
    /// An Undo left this step's tied files in the list, because a saved table names them: its Redo finds them
    /// there, under whatever a later action made of them, and steps the tables alone ([`ListStep::in_place`]).
    in_place: AtomicBool,
}

/// A file an action put into the list: the entry it takes the place of (none: a new file, at `path` of the index)
/// and its bytes.
pub(crate) struct StepFile {
    pub entry: Option<usize>,
    pub path: Vec<u8>,
    pub bytes: Vec<u8>,
    /// Its rows name, or are named by, other files of the action: it goes with them or not at all. An icon sheet is
    /// not: it only loses or gets a picture.
    pub tied: bool,
}

/// What [`ListStep::put`] did: the SHA-256 of the table's file then, whether it is a staged one, and whether a file
/// of the step was left as it is now because it was changed again since.
pub(crate) struct Put {
    pub on_disk: Option<[u8; 32]>,
    pub staged: bool,
    pub left: bool,
}

/// The list of an old client, held for a step.
pub(crate) struct HeldList {
    work: PathBuf,
    _held: Held,
}

impl ListStep {
    /// The step from `was` to `now`, two lists of the client `archive`, of which the action changed the file `entry`:
    /// `copies` are the bytes of the file's staged copy in each, if any.
    pub(crate) fn new(
        archive: u64,
        entry: usize,
        (was, now): (&ChangeList, &ChangeList),
        copies: [Option<Vec<u8>>; 2],
        on_disk: [Option<[u8; 32]>; 2],
    ) -> Self {
        let rows = |of: &ChangeList, other: &ChangeList, copy: Option<Vec<u8>>| {
            let changed = of.changes.iter().filter(|s| !other.changes.contains(s));
            let row = |s: &Staged| Row {
                staged: s.clone(),
                copy: copy.clone().filter(|_| replaces(s, Some(entry))),
            };
            changed.map(row).collect()
        };
        let [old, new] = copies;
        Self {
            archive,
            entry: Some(entry),
            index_sha256: now.index_sha256.clone(),
            before: rows(was, now, old),
            after: rows(now, was, new),
            on_disk,
            tied: Vec::new(),
            in_place: AtomicBool::new(false),
        }
    }

    /// The step from `was` to `now`, two lists of the client `archive`, of an action that only put files of its own
    /// into the list: new ones, and ones that take the place of a file the client has (an icon sheet with one more
    /// icon). `files` are those, kept so that Redo can put each back after Undo took its copy away; `earlier` are
    /// the bytes of the staged copies they took the place of, by entry, which Undo puts back.
    pub(crate) fn of_files(
        archive: u64,
        (was, now): (&ChangeList, &ChangeList),
        files: &[StepFile],
        earlier: &[(usize, Vec<u8>)],
    ) -> Self {
        let made = |s: &Staged| match &s.change {
            Change::Add { path, .. } => (files.iter())
                .find(|f| f.entry.is_none() && f.path == *path)
                .map(|f| f.bytes.clone()),
            Change::Replace { entry, .. } => (files.iter())
                .find(|f| f.entry == Some(*entry))
                .map(|f| f.bytes.clone()),
            _ => None,
        };
        let taken = |s: &Staged| match &s.change {
            Change::Replace { entry, .. } => {
                (earlier.iter().find(|(e, _)| e == entry)).map(|(_, bytes)| bytes.clone())
            }
            _ => None,
        };
        let rows =
            |of: &ChangeList, other: &ChangeList, copy: &dyn Fn(&Staged) -> Option<Vec<u8>>| {
                let changed = of.changes.iter().filter(|s| !other.changes.contains(s));
                let row = |s: &Staged| Row {
                    staged: s.clone(),
                    copy: copy(s),
                };
                changed.map(row).collect()
            };
        Self {
            archive,
            entry: None,
            index_sha256: now.index_sha256.clone(),
            before: rows(was, now, &taken),
            after: rows(now, was, &made),
            on_disk: [None, None],
            tied: (files.iter())
                .filter_map(|f| f.entry.filter(|_| f.tied))
                .collect(),
            in_place: AtomicBool::new(false),
        }
    }

    /// Whether the step changed no table's file, only put files of its own into the list. Such files stay in the list
    /// when Undo finds a table of the action saved with them (`undo_group::step_list`), and may have been taken out
    /// of it by hand or changed again since (an icon sheet that got another icon); so either side of the step goes as
    /// far as it still can, and a file that is no longer as the step left it stays as it is. Only a file deleted in
    /// the list since refuses the step, with nothing changed, until that is undone there; and so does a file tied to
    /// the others ([`StepFile::tied`]) that was changed again since.
    pub(crate) fn only_files(&self) -> bool {
        self.entry.is_none()
    }

    /// Whether the last Undo left this step's files where they were ([`ListStep::left_in_place`]): asked of a step
    /// whose files are tied to each other, any other answers no. A later copy of the same costume writes the same
    /// tables again, so files left in place are no longer this step's alone to look for.
    pub(crate) fn in_place(&self) -> bool {
        !self.tied.is_empty() && self.in_place.load(Ordering::Relaxed)
    }

    /// Whether the files this step put into the held list are all still there: each new file as the step added it,
    /// and a change of every file tied to the others, its own or a later action's on top of it. Files an Undo left
    /// in place may have been taken out of the list since, as that Undo's note says they can be.
    pub(crate) fn files_there(&self, state: &AppState, held: &HeldList) -> CommandResult<bool> {
        let archive = state.archive(self.archive)?;
        let list = current(&archive, &held.work)?;
        let own = |r: &Row| {
            (list.changes.iter()).any(|s| s.id == r.staged.id && s.change == r.staged.change)
        };
        let added = |r: &&Row| matches!(r.staged.change, Change::Add { .. });
        let changed = |entry: &usize| list.changes.iter().any(|s| live(s, *entry));
        Ok(self.after.iter().filter(added).all(own) && self.tied.iter().all(changed))
    }

    /// Notes, once a step is done, whether it left this step's files where they were.
    pub(crate) fn left_in_place(&self, left: bool) {
        self.in_place.store(left, Ordering::Relaxed);
    }

    /// Whether the client's index is another one than the step was made against: the client was saved since, the
    /// step's files with it, or changed outside. `held`: its list, held.
    pub(crate) fn client_moved_on(&self, state: &AppState, held: &HeldList) -> CommandResult<bool> {
        let archive = state.archive(self.archive)?;
        Ok(current(&archive, &held.work)?.index_sha256 != self.index_sha256)
    }

    /// Holds the list: before the documents are locked, as everywhere.
    pub(crate) fn hold(&self, state: &AppState) -> CommandResult<HeldList> {
        let archive = state.archive(self.archive)?;
        let work = work_of(state, &archive)?;
        let _held = hold(&work)?;
        Ok(HeldList { work, _held })
    }

    /// Refuses while a file of the client that this step's files take the place of is open in the studio: its tab
    /// would go on showing bytes the list no longer has (the change list's own Undo refuses the same). Asked
    /// before the tables are locked: the open documents are locked one after the other.
    pub(crate) fn refuse_open(&self, state: &AppState) -> CommandResult<()> {
        if !self.only_files() {
            return Ok(());
        }
        for row in self.before.iter().chain(&self.after) {
            let Some(entry) = replaced(&row.staged) else {
                continue;
            };
            let open = state.open_documents(self.archive, Some(entry));
            if !open.is_empty() {
                return Err(refuse(format!(
                    "{} is open in the studio ({}): close it, then try again. Nothing was changed.",
                    decode_ansi(row.staged.change.path()),
                    open.join(", ")
                )));
            }
        }
        Ok(())
    }

    /// Takes one side's changes out of the held list and puts the other side's in: all of it or nothing.
    pub(crate) fn put(&self, state: &AppState, held: &HeldList, way: Way) -> CommandResult<Put> {
        let work = &held.work;
        let archive = state.archive(self.archive)?;
        let index = archive.pack.client().index();
        let mut list = current(&archive, work)?;
        let (from, to, on_disk) = match way {
            Way::Undo => (&self.after, &self.before, self.on_disk[0]),
            Way::Redo => (&self.before, &self.after, self.on_disk[1]),
        };
        if list.index_sha256 != self.index_sha256 {
            return Err(refuse(
                "the client's data.sah was saved or changed since, so its change list is another one",
            ));
        }
        // Files that name each other's rows go together or not at all: one that has a change by now which is neither
        // side's own was changed again since, and nothing is taken out or put in around it.
        let either = |s: &Staged| {
            (from.iter().chain(to)).any(|r| s.id == r.staged.id && s.change == r.staged.change)
        };
        let again = |s: &&Staged| self.tied.iter().any(|&entry| live(s, entry)) && !either(s);
        if let Some(changed) = list.changes.iter().find(again) {
            return Err(refuse(format!(
                "{} was changed again in the client's change list since (saved from its tab, or by a later action), \
                 and the files of this action name each other's rows, so it is not stepped here. Undoing that change \
                 in the change list takes back every file staged with it, this action's too. Nothing was changed.",
                decode_ansi(changed.change.path())
            )));
        }
        // Its own tied files are all where this side left them, or all taken out of the list since (the change
        // list's own Undo takes them as one). Taken out, an Undo has nothing of them to take back and puts nothing
        // in their place: what was there before was built on by them and went with them. A Redo was built on
        // them, and is refused. A part of them alone is no state either side made.
        let tied = |staged: &Staged| replaced(staged).is_some_and(|e| self.tied.contains(&e));
        let there = |r: &&Row| {
            (list.changes.iter()).any(|s| s.id == r.staged.id && s.change == r.staged.change)
        };
        let expected = from.iter().filter(|r| tied(&r.staged)).count();
        let found = (from.iter().filter(|r| tied(&r.staged)).filter(there)).count();
        let taken_out = match (found, way) {
            _ if found == expected => false,
            (0, Way::Undo) => true,
            (0, Way::Redo) => {
                return Err(refuse(
                    "the files this was built on were taken out of the client's change list since, so it cannot be \
                     put back here: make the copy again. Nothing was changed.",
                ));
            }
            _ => {
                return Err(refuse(
                    "some of this action's files were taken out of the client's change list since, and they name \
                     each other's rows: undo the rest of them there too. Nothing was changed.",
                ));
            }
        };
        let mut gone = Vec::new();
        // Files of the client this side expected a change of and found none: taken out by hand, or changed again.
        let mut missing: Vec<usize> = Vec::new();
        // Changes this side expected and found none of. One that is on the other side too is not this step's own: the
        // action only grouped it with its files. It went with its copy, and is not put back without one.
        let mut absent: Vec<&Staged> = Vec::new();
        let mut any_left = false;
        // A change that gives a file of the client its bytes now and is neither side's own was made since: it
        // stays as it is. A lost change gives none, and is nothing a side has to make way for.
        let ours =
            |s: &Staged| (to.iter()).any(|r| s.id == r.staged.id && s.change == r.staged.change);
        let newer = |list: &ChangeList, entry: usize| {
            (list.changes.iter()).any(|s| live(s, entry) && !ours(s))
        };
        for row in from {
            let same = |s: &Staged| {
                let later = replaces(s, self.entry) && replaces(&row.staged, self.entry);
                *s == row.staged || later && s.with == row.staged.with && s.lost.is_none()
            };
            // A new file is this step's by its number and what it adds: what it was grouped with since is not asked.
            let own = |s: &Staged| s.id == row.staged.id && s.change == row.staged.change;
            let found = match self.only_files() {
                true => list.changes.iter().position(own),
                false => list.changes.iter().position(same),
            };
            let Some(at) = found else {
                // A file the user took out of the list already is out, which is all this side asks. Whether the
                // client's file has another change by now is asked where the other side's change would go in.
                if self.only_files() {
                    missing.extend(replaced(&row.staged));
                    absent.push(&row.staged);
                    continue;
                }
                return Err(refuse(format!(
                    "the change of {} in the client's change list was undone or changed since",
                    decode_ansi(row.staged.change.path())
                )));
            };
            let change = list.changes.remove(at);
            if change.change.copy().is_some_and(|c| c.paired.is_some()) {
                return Err(refuse(
                    "the table was saved with the old server's file: undo that save in the client's change list",
                ));
            }
            gone.extend(change.change.copy().map(|c| c.file.clone()));
        }
        let mut made = Vec::new();
        for Row { staged, copy } in to {
            // A new file that stayed in the list ([`ListStep::only_files`]) is there already; its copy is written
            // again if it is gone from the folder.
            let own = |s: &Staged| s.id == staged.id && s.change == staged.change;
            if self.only_files() && list.changes.iter().any(own) {
                if let (Some(of), Some(bytes)) = (staged.change.copy(), copy)
                    && !work.join(COPIES).join(&of.file).exists()
                {
                    made.push((of.file.clone(), bytes));
                }
                continue;
            }
            if taken_out && tied(staged) {
                continue;
            }
            if (absent.iter()).any(|s| s.id == staged.id && s.change == staged.change) {
                continue;
            }
            // A file of the client that was changed again since stays as it is: this side's change of it is not
            // put in that one's place.
            if self.only_files()
                && let Some(entry) = replaced(staged)
                && newer(&list, entry)
            {
                any_left = true;
                continue;
            }
            let entry = staged.change.entry();
            refuse_deleted(&list.changes, index, staged.change.path(), entry)?;
            refuse_made_twice(&list.changes, &staged.change, index)?;
            if let (Some(of), Some(bytes)) = (staged.change.copy(), copy) {
                made.push((of.file.clone(), bytes));
            }
            list.changes.push(staged.clone());
        }
        list.changes.sort_by_key(|s| s.id);
        tidy(&mut list);
        let names = |made: &[(String, &Vec<u8>)]| -> Vec<String> {
            made.iter().map(|(file, _)| file.clone()).collect()
        };
        let written = (made.iter())
            .try_for_each(|(file, bytes)| -> CommandResult<()> {
                write_atomically(&work.join(COPIES).join(file), bytes)?;
                Ok(())
            })
            .and_then(|()| write(work, &list));
        if let Err(e) = written {
            remove_copies(work, &names(&made));
            return Err(e);
        }
        // Only a copy the list no longer names goes: a change that only moved to another group keeps its own.
        let named = |file: &String| {
            (list.changes.iter()).any(|s| s.change.copy().is_some_and(|c| c.file == *file))
        };
        gone.retain(|file| !named(file));
        remove_copies(work, &gone);
        Ok(Put {
            on_disk,
            staged: list.changes.iter().any(|s| replaces(s, self.entry)),
            left: any_left || missing.iter().any(|&entry| newer(&list, entry)),
        })
    }
}

/// Writes the held list of `work` as it was (`before`) after a change of it that cannot be kept, and takes the
/// `copies` that change made away.
pub(crate) fn put_back(
    work: &std::path::Path,
    before: &ChangeList,
    copies: &[String],
) -> CommandResult<()> {
    write(work, before)?;
    remove_copies(work, copies);
    Ok(())
}

/// The file of the client a change takes the place of.
fn replaced(staged: &Staged) -> Option<usize> {
    match &staged.change {
        Change::Replace { entry, .. } => Some(*entry),
        _ => None,
    }
}

fn replaces(staged: &Staged, entry: Option<usize>) -> bool {
    matches!(&staged.change, Change::Replace { entry: e, .. } if Some(*e) == entry)
}

/// Whether `staged` gives the client's file `entry` its bytes now: a lost change no longer finds its file.
fn live(staged: &Staged, entry: usize) -> bool {
    staged.lost.is_none() && replaces(staged, Some(entry))
}

/// Writes the staged copy of file `entry` that `list` names again, from `bytes`: a change that took its place took
/// its copy with it, and the list is about to be written as it was.
pub(crate) fn write_copy_of(
    work: &std::path::Path,
    list: &ChangeList,
    entry: usize,
    bytes: &[u8],
) -> CommandResult<()> {
    let staged = list.changes.iter().find(|s| live(s, entry));
    if let Some(copy) = staged.and_then(|s| s.change.copy()) {
        write_atomically(&work.join(COPIES).join(&copy.file), bytes)?;
    }
    Ok(())
}

/// The bytes of the staged copy of file `entry` in `list`, if it has one.
pub(crate) fn copy_of(
    work: &std::path::Path,
    list: &ChangeList,
    entry: usize,
) -> CommandResult<Option<Vec<u8>>> {
    let staged = list.changes.iter().find(|s| live(s, entry));
    let Some(copy) = staged.and_then(|s| s.change.copy()) else {
        return Ok(None);
    };
    let file = work.join(COPIES).join(&copy.file);
    let bytes = std::fs::read(&file)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", file.display())))?;
    match hex::encode(sha256(&bytes)) == copy.sha256 {
        true => Ok(Some(bytes)),
        false => Err(refuse(format!(
            "{} is not the copy the studio kept",
            file.display()
        ))),
    }
}
