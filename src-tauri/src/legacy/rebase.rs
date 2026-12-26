//! A change list met by another index, found again by path: a change the index
//! holds already goes, the others take their files' numbers there, and one whose file or folder is not there any more is
//! marked lost. Each change is also looked for where the list's own save leaves it, through the list's
//! own file renames, folder renames and deletes, in the order a save runs them; a save that took effect is never saved
//! twice. A change is found again by its exact name only; one found only in another letter case is
//! lost, with its reason, and never saved onto that file or folder (two names that fold alike are twins).
//! Data.sah can hold one path more than once, spelled alike; a change on a file records
//! which copy it was made on ([`Which`]) and is kept only on that same copy, else it went (its save took effect) or it is
//! lost. What a finding did is kept apart from a save's reason ([`FoundAgain`]), and the list's banner is made from both
//! each time; the changes that went with a delete are counted apart.
//! A change on a path held more than once is kept only while data.sah holds that path as many times
//! as when it was made (two copies can name one offset and size). A change goes only when data.sah shows it reached
//! the client: a deleted file or folder is nowhere, under any name; a renamed one is the file as read, or bytes the list's
//! own save appended; else it stays, lost, with its reason. A lost change's entry number is of another index: only
//! kept changes are matched by number (m-A).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::file_name::{decode_ansi, encode_ansi, fold};
use studio_formats::legacy::looks::in_client;
use studio_formats::sah::{Sah, SahFile};

use super::changes::{
    COPIES, Change, ChangeList, Imported, Staged, describe, folder_paths, has_folder, join,
    looked_at, parent, refuse, shown, work_of,
};
use crate::error::CommandResult;
use crate::state::{AppState, OpenArchive};

type Files<'a> = [(Vec<u8>, &'a SahFile)];

/// Which of the entries named exactly its path a change on a file was made on. data.sah can hold a path
/// more than once, spelled alike (EP4 and EP5 hold four such pairs; the game reads the last): the change's place among
/// them, how many there were, and the entry's offset and size as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Which {
    pub nth: usize,
    pub count: usize,
    pub offset: u64,
    pub size: u32,
}

impl Which {
    /// The copy file `entry` of `files` is.
    pub(super) fn at(files: &Files, entry: usize) -> Option<Self> {
        let (path, file) = files.get(entry)?;
        let named = named(files, path);
        Some(Self {
            nth: named.iter().position(|&i| i == entry)?,
            count: named.len(),
            offset: file.offset,
            size: file.size,
        })
    }

    /// Whether `file` is this copy as it was read.
    fn is(&self, file: &SahFile) -> bool {
        file.offset == self.offset && file.size == self.size
    }
}

/// The words that tell a change's copy apart, when its path was held more than once.
pub(super) fn copy_words(which: Option<Which>) -> String {
    match which {
        Some(w) if w.count > 1 => format!(
            " (copy {} of {} of that name, {})",
            w.nth + 1,
            w.count,
            match w.nth + 1 == w.count {
                true => "the one the game reads",
                false => "not read by the game",
            }
        ),
        _ => String::new(),
    }
}

/// What the list's last finding again in another index did: how many of its changes that index holds
/// already, and the changes that went with a file or folder deleted in it, so nothing of them is in the client.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundAgain {
    pub done: usize,
    pub went: Vec<String>,
}

impl FoundAgain {
    /// Its words, with the `lost` changes the list holds now; `what` changed: data.sah, or an extracted folder's files.
    fn note(&self, lost: usize, what: &str) -> String {
        if self.done == 0 && self.went.is_empty() && lost == 0 {
            return format!(
                "{what} changed since this list was made (another program changed it, or a save came back as an \
                 error): every change was found again in it, on the file or folder it was made on. Look them over \
                 before saving."
            );
        }
        let mut note = format!(
            "{what} changed since this list was made. {} change(s) it holds already went from the list.",
            self.done
        );
        if !self.went.is_empty() {
            note.push_str(&format!(
                " {} more went with a file or folder deleted in it, so nothing of them is in the client: {}.",
                self.went.len(),
                self.went.join("; ")
            ));
        }
        if lost > 0 {
            note.push_str(&format!(
                " {lost} no longer find their file or folder and wait to be undone."
            ));
        }
        note
    }
}

/// An empty list keeps no reason and no note: they spoke of changes it no longer holds.
pub(super) fn tidy(list: &mut ChangeList) {
    if list.changes.is_empty() {
        list.refused = None;
        list.found = None;
    }
}

/// The list's banner, made each time from what the list holds now: the last save's reason, then what its last
/// finding again did, with the changes lost now; none over an empty list.
pub(super) fn banner(list: &ChangeList, folder: bool) -> Option<String> {
    if list.changes.is_empty() {
        return None;
    }
    let lost = list.changes.iter().filter(|s| s.lost.is_some()).count();
    let what = match folder {
        true => "The folder has",
        false => "data.sah has",
    };
    let note = list.found.as_ref().map(|f| f.note(lost, what));
    match (list.refused.clone(), note) {
        (Some(reason), Some(note)) => Some(format!("{reason} {note}")),
        (reason, note) => reason.or(note),
    }
}

/// The entries named exactly `path`, in order.
fn named(files: &Files, path: &[u8]) -> Vec<usize> {
    (files.iter().enumerate())
        .filter(|(_, (n, _))| n == path)
        .map(|(i, _)| i)
        .collect()
}

/// The entry of exactly `path` (a change is found again by its exact name only).
fn exact(files: &Files, path: &[u8]) -> Option<usize> {
    files.iter().rposition(|(n, _)| n == path)
}

/// The entry of copy `which` of `path` while the index holds it as it was read: the same place among as many
/// entries of exactly that name as then (two copies can name one offset and size, so the one left after the other
/// went would match), the same offset and size. A change that names no copy is found on its path
/// while that is held once.
pub(super) fn same_copy(files: &Files, path: &[u8], which: Option<Which>) -> Option<usize> {
    let named = named(files, path);
    match which {
        Some(w) if named.len() != w.count => None,
        Some(w) => named.get(w.nth).copied().filter(|&i| w.is(files[i].1)),
        None => match named.as_slice() {
            [one] => Some(*one),
            _ => None,
        },
    }
}

/// Whether copy `which` of `path` left the index: fewer entries have exactly that name, no entry at all is
/// the copy as read (a file another program renamed is still there), and no file or folder has its name in another
/// letter case.
fn copy_gone(files: &Files, folders: &[Vec<u8>], path: &[u8], which: Option<Which>) -> bool {
    let named = named(files, path);
    let fewer = match which {
        Some(w) => named.len() < w.count && !files.iter().any(|(_, f)| w.is(f)),
        None => named.is_empty(),
    };
    fewer && other_case(files, folders, path).is_none()
}

/// An entry of another name than `path` that is copy `which` as read: the file, moved by another program.
fn moved_to<'a>(files: &'a Files, path: &[u8], which: Option<Which>) -> Option<&'a [u8]> {
    let w = which?;
    (files.iter())
        .find(|(n, f)| n != path && w.is(f))
        .map(|(n, _)| n.as_slice())
}

/// Whether `path` lies in the folder `folder`, spelled exactly.
fn in_folder(path: &[u8], folder: &[u8]) -> bool {
    (path.strip_prefix(folder)).is_some_and(|rest| rest.first() == Some(&b'\\'))
}

/// The files in the folder `path` of `files` as read (offset and size): a folder delete or rename is found again by
/// what it held, not by its name alone.
pub(super) fn held_in(files: &Files, path: &[u8]) -> Vec<(u64, u32)> {
    (files.iter())
        .filter(|(n, _)| in_folder(n, path))
        .map(|(_, f)| (f.offset, f.size))
        .collect()
}

/// A file outside the folder `inside` (anywhere, for none) that is one of `held` as read: a file of a folder,
/// still in data.sah, moved by another program.
fn held_outside<'a>(
    files: &'a Files,
    held: &[(u64, u32)],
    inside: Option<&[u8]>,
) -> Option<&'a [u8]> {
    let held: HashSet<&(u64, u32)> = held.iter().collect();
    (files.iter())
        .filter(|(n, _)| !inside.is_some_and(|d| in_folder(n, d)))
        .find(|(_, f)| held.contains(&(f.offset, f.size)))
        .map(|(n, _)| n.as_slice())
}

/// Whether the folder `change` (a delete) left the index: no folder has its name in any letter case, and none of
/// the files it held is anywhere.
fn folder_gone(files: &Files, folders: &[Vec<u8>], change: &Change) -> bool {
    match change {
        Change::DeleteFolder { path, held } => {
            !has_folder(folders, path) && held_outside(files, held, None).is_none()
        }
        _ => false,
    }
}

/// m-G: whether none of the files a folder held, but those the list's own changes take away, is in the index.
fn none_left(ix: &Index, held: &[(u64, u32)]) -> bool {
    let kept: Vec<(u64, u32)> = (held.iter().copied())
        .filter(|h| !ix.changed.contains(h))
        .collect();
    !kept.is_empty() && held_outside(ix.files, &kept, None).is_none()
}

fn exact_folder(folders: &[Vec<u8>], path: &[u8]) -> bool {
    folders.iter().any(|f| f == path)
}

/// A file or folder of the index named `path` in another letter case only.
fn other_case<'a>(files: &'a Files, folders: &'a [Vec<u8>], path: &[u8]) -> Option<&'a [u8]> {
    let folded = fold(path);
    (files.iter().map(|(n, _)| n.as_slice()))
        .chain(folders.iter().map(Vec::as_slice))
        .find(|n| *n != path && fold(n) == folded)
}

/// What became of one change found again in another index.
enum Found {
    Done,
    Kept,
    Lost(String),
}

/// Where the list's save leaves a change's file or folder.
enum After {
    At(Vec<u8>),
    /// Gone with a file or folder the list deletes; `done` when that one is not in the index any more.
    Gone {
        done: bool,
    },
}

/// Whether `path` is `folder` or lies in it, whatever their case.
fn under(path: &[u8], folder: &[u8]) -> bool {
    let n = folder.len();
    path.len() >= n && fold(&path[..n]) == fold(folder) && (path.len() == n || path[n] == b'\\')
}

/// The folder renames and deletes of `list` in the order a save runs them (`save::edits`): the deepest first; a rename
/// of a folder the list deletes is not run.
fn folder_ops(list: &[Staged]) -> Vec<&Change> {
    let deleted = |path: &[u8]| {
        list.iter().any(
            |s| matches!(&s.change, Change::DeleteFolder { path: p, .. } if fold(p) == fold(path)),
        )
    };
    let mut ops: Vec<&Change> = (list.iter().map(|s| &s.change))
        .filter(|c| match c {
            Change::RenameFolder { path, .. } => !deleted(path),
            Change::DeleteFolder { .. } => true,
            _ => false,
        })
        .collect();
    let depth = |c: &Change| match c {
        Change::RenameFolder { path, .. } | Change::DeleteFolder { path, .. } => {
            path.iter().filter(|&&b| b == b'\\').count()
        }
        _ => 0,
    };
    ops.sort_by_key(|c| std::cmp::Reverse(depth(c)));
    ops
}

/// `path` after `ops`: moved by each folder rename it lies in, or gone with a folder delete (`done` when that folder is
/// not in the index, `files` and `folders`, any more, nor anything it held).
fn moved(ops: &[&Change], files: &Files, folders: &[Vec<u8>], path: &[u8]) -> After {
    match run(ops, path) {
        Ok(path) => After::At(path),
        Err(delete) => After::Gone {
            done: folder_gone(files, folders, delete),
        },
    }
}

/// `path` after `ops`, or the folder delete that takes it.
fn run<'a>(ops: &[&'a Change], path: &[u8]) -> Result<Vec<u8>, &'a Change> {
    let mut path = path.to_vec();
    for &op in ops {
        match op {
            Change::DeleteFolder { path: f, .. } if under(&path, f) => return Err(op),
            Change::RenameFolder { path: f, name, .. } if under(&path, f) => {
                path = [join(parent(f), name).as_slice(), &path[f.len()..]].concat();
            }
            _ => {}
        }
    }
    Ok(path)
}

/// Where a save leaves the files its list changes.
pub(crate) struct AfterSave<'a> {
    /// Those it moves or deletes, by their entry; `None`: deleted.
    pub(crate) moved: HashMap<usize, Option<Vec<u8>>>,
    /// Those it adds, each with its copy.
    pub(crate) added: Vec<(Vec<u8>, &'a Imported)>,
}

/// Where a save of `list` leaves the files of `index` and its own.
pub(crate) fn after_save<'a>(index: &Sah, list: &'a [Staged]) -> AfterSave<'a> {
    let ops = folder_ops(list);
    let mut own: HashMap<usize, Option<&[u8]>> = HashMap::new();
    let mut added = Vec::new();
    for staged in list.iter().filter(|s| s.lost.is_none()) {
        match &staged.change {
            Change::DeleteFile { entry, .. } => {
                own.insert(*entry, None);
            }
            Change::RenameFile { entry, name, .. } => {
                let name = Some(name.as_slice());
                own.entry(*entry)
                    .and_modify(|was| *was = was.and(name))
                    .or_insert(name);
            }
            Change::Add { path, copy } => added.extend(run(&ops, path).ok().map(|p| (p, copy))),
            _ => {}
        }
    }
    let mut moved = HashMap::new();
    for (entry, (path, _)) in index.files().into_iter().enumerate() {
        let named = match own.get(&entry) {
            Some(None) => None,
            Some(Some(name)) => Some(join(parent(&path), name)),
            None => Some(path.clone()),
        };
        let now = named.and_then(|named| run(&ops, &named).ok());
        if now.as_ref() != Some(&path) {
            moved.insert(entry, now);
        }
    }
    AfterSave { moved, added }
}

/// Where a save of `list` leaves new files at `paths`, as it moves the list's own.
pub(super) fn at_save<'a>(
    list: &[Staged],
    paths: impl Iterator<Item = &'a Vec<u8>>,
) -> Vec<Vec<u8>> {
    let ops = folder_ops(list);
    paths.filter_map(|path| run(&ops, path).ok()).collect()
}

/// I-b: the folder of `list` whose delete takes `path` (a path of the index the list was made against) with it, as a
/// save runs the list's folder renames and deletes.
fn deleted_with<'a>(list: &'a [Staged], path: &[u8]) -> Option<&'a [u8]> {
    run(&folder_ops(list), path).err().map(Change::path)
}

/// Refuses a change on `path` of `index` (and on its file `entry`, for a Replace or a rename) when the list
/// deletes it or a folder it lies in: the save would leave nothing of it. A new folder or a new name is refused in the
/// same words as a file.
pub(super) fn refuse_deleted(
    list: &[Staged],
    index: &Sah,
    path: &[u8],
    entry: Option<usize>,
) -> CommandResult<()> {
    let deleted = || {
        Err(refuse(format!(
            "{} is deleted in the change list: undo the delete first",
            shown(index, path)
        )))
    };
    if let Some(folder) = deleted_with(list, path) {
        if fold(folder) == fold(path) {
            return deleted();
        }
        return Err(refuse(format!(
            "{} is in the folder {}, which is deleted in the change list: undo that delete first",
            shown(index, path),
            shown(index, folder)
        )));
    }
    // m-A: a lost delete's entry number is of another index.
    let file = (list.iter().filter(|s| s.lost.is_none()))
        .any(|s| matches!(s.change, Change::DeleteFile { entry: e, .. } if Some(e) == entry));
    match file {
        true => deleted(),
        false => Ok(()),
    }
}

/// I-b: the changes of `list` a save leaves nothing of in the client `index`: those of a file or inside a folder the
/// list deletes (staged before that delete, so its Undo brings them back), and renames of a folder it deletes.
pub(super) fn went_with_deletes<'a>(index: &Sah, list: &'a [Staged]) -> Vec<&'a Change> {
    let (files, folders) = (index.files(), folder_paths(index));
    let ops = folder_ops(list);
    (list.iter())
        .filter(|s| {
            !matches!(
                s.change,
                Change::DeleteFile { .. } | Change::DeleteFolder { .. }
            )
        })
        .filter(|s| matches!(after(list, &ops, &files, &folders, s), After::Gone { .. }))
        .map(|s| &s.change)
        .collect()
}

/// Where the list's save leaves `staged`'s file or folder. m-A: a lost change's entry number is of another index, so
/// only kept changes are matched by number, and a lost one with none but itself.
fn after(
    list: &[Staged],
    ops: &[&Change],
    files: &Files,
    folders: &[Vec<u8>],
    staged: &Staged,
) -> After {
    let by_number = |s: &&Staged| match staged.lost {
        Some(_) => s.id == staged.id,
        None => s.lost.is_none(),
    };
    let kept = || list.iter().filter(by_number).map(|s| &s.change);
    let file = |entry: usize, path: &[u8], which: Option<Which>| {
        let deleted =
            kept().any(|c| matches!(c, Change::DeleteFile { entry: e, .. } if *e == entry));
        if deleted {
            return After::Gone {
                done: copy_gone(files, folders, path, which),
            };
        }
        let renamed = kept().rev().find_map(|c| match c {
            Change::RenameFile { entry: e, name, .. } if *e == entry => {
                Some(join(parent(path), name))
            }
            _ => None,
        });
        moved(ops, files, folders, renamed.as_deref().unwrap_or(path))
    };
    match &staged.change {
        Change::Replace {
            entry, path, which, ..
        }
        | Change::RenameFile {
            entry, path, which, ..
        } => file(*entry, path, *which),
        Change::Add { path, .. }
        | Change::CreateFolder { path }
        | Change::RenameFolder { path, .. }
        | Change::DeleteFile { path, .. }
        | Change::DeleteFolder { path, .. } => moved(ops, files, folders, path),
    }
}

/// What finding a change again looks at: the index (its files and folders), whether file `i` holds a copy's bytes, and
/// where data.saf ended when the list's first save began (`from`, the list's `saving_from`).
struct Index<'a> {
    sah: &'a Sah,
    files: &'a Files<'a>,
    folders: &'a [Vec<u8>],
    same: &'a dyn Fn(usize, &Imported) -> CommandResult<bool>,
    from: Option<u64>,
    /// The copies the list's changes hold: the only bytes its own save appends (m-F).
    copies: Vec<Imported>,
    /// An extracted folder's: its offsets stand for paths, so a folder's files are not found again by them.
    folder: bool,
    /// The files as read (offset and size) the list's changes replace or delete: its own save takes them away.
    changed: HashSet<(u64, u32)>,
}

/// One change found again, `after` where the list's save leaves it. A file or folder is found by its exact name
/// only; one of its name in another letter case alone makes the change lost. A change on a file is kept only on
/// the copy it was made on; for a path held more than once, it went only when bytes the list's save appended show it.
/// it went only when data.sah shows it reached the client; a file or folder another program moved keeps it lost.
fn find_again(ix: &Index, after: After, change: &mut Change) -> CommandResult<Found> {
    let (index, files, folders, same) = (ix.sah, ix.files, ix.folders, ix.same);
    let other = |path: &[u8]| other_case(files, folders, path);
    let missing = |path: &[u8]| {
        Found::Lost(match other(path) {
            Some(other) => format!(
                "{} is found only in another letter case, as {}: the change is not saved onto it. Look it over, then \
                 undo the change",
                shown(index, path),
                shown(index, other)
            ),
            None => format!("{} is not in data.sah any more", shown(index, path)),
        })
    };
    let lost_copy = |path: &[u8], which: Option<Which>| {
        let n = named(files, path).len();
        let path = shown(index, path);
        Found::Lost(match which {
            Some(w) if w.count > 1 || n > 1 => format!(
                "{path} was held {} time(s) in data.sah when this change was made on copy {} of them, and is held {n} \
                 time(s) now: that copy is not there as it was, so the change is not saved onto another copy. Look it \
                 over, then undo the change",
                w.count,
                w.nth + 1
            ),
            Some(_) => format!(
                "{path} has changed in data.sah since this change was made: the change is not saved onto it. Look it \
                 over, then undo the change"
            ),
            None => format!(
                "{path} is held more than once in data.sah, and this change does not say which copy it was made on: it \
                 is not saved onto any. Look it over, then undo the change"
            ),
        })
    };
    // a file or folder whose files another program moved is still in the client: the change did not reach it.
    let moved_away = |path: &[u8], to: &[u8]| {
        Found::Lost(format!(
            "{} is in data.sah under another name now, as {}: the change is not taken as saved, nor saved onto it. Look \
             it over, then undo the change",
            shown(index, path),
            shown(index, to)
        ))
    };
    let not_there = |path: &[u8], which: Option<Which>| {
        if other(path).is_none()
            && let Some(to) = moved_to(files, path, which)
        {
            return moved_away(path, to);
        }
        match named(files, path).is_empty() {
            true => missing(path),
            false => lost_copy(path, which),
        }
    };
    let keep = |entry: &mut usize, which: &mut Option<Which>, i: usize| {
        *entry = i;
        *which = Which::at(files, i);
        Found::Kept
    };
    // A file the list's save wrote holds bytes appended since that save began (`from`, set only by a save
    // that may have taken effect), or (for a Replace) its bytes at its own copy's place among as many as then. An
    // untouched copy, or a file another program appended, may hold the same bytes.
    let appended = |i: usize| ix.from.is_some_and(|f| files[i].1.offset >= f);
    let at = match &after {
        After::At(at) => Some(at.as_slice()),
        After::Gone { .. } => None,
    };
    let saved_file = |copy: &Imported, which: Option<Which>| -> CommandResult<bool> {
        let named = at.map(|at| named(files, at)).unwrap_or_default();
        // An Add or a Replace that names no copy: its bytes at its path show it.
        let placed =
            |i: usize| which.is_none_or(|w| named.len() == w.count && named.get(w.nth) == Some(&i));
        for &i in &named {
            if (appended(i) || placed(i)) && same(i, copy)? {
                return Ok(true);
            }
        }
        Ok(false)
    };
    // a file named `to` is the renamed copy only when it is the copy as read (a rename keeps its offset and size), or
    // holds bytes the list's own save appended: a file of that name another program made shows nothing. m-F: appended
    // bytes are the list's own only when they are one of its copies, as a save killed before data.sah changed leaves
    // `from` set while another program appends.
    let renamed_to = |to: &[u8], which: Option<Which>| -> CommandResult<bool> {
        for i in named(files, to) {
            if which.is_some_and(|w| w.is(files[i].1)) {
                return Ok(true);
            }
            if appended(i) {
                for copy in &ix.copies {
                    if same(i, copy)? {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    };
    // a folder's files, as it held them, elsewhere than `inside`: another program moved them.
    let away = |path: &[u8], held: &[(u64, u32)], inside: Option<&[u8]>| {
        held_outside(files, held, inside).map(|to| {
            Found::Lost(format!(
                "Files {} held are in data.sah elsewhere now, such as {}: another program moved them, so the change \
                 is not taken as saved. Look it over, then undo the change",
                shown(index, path),
                shown(index, to)
            ))
        })
    };
    let gone_done = matches!(after, After::Gone { done: true });
    let at_folder = || at.is_some_and(|at| exact_folder(folders, at));
    Ok(match change {
        Change::Add { .. } | Change::Replace { .. } if gone_done => Found::Done,
        Change::Add { copy, .. } if saved_file(copy, None)? => Found::Done,
        Change::Add { path, copy } => match exact(files, path) {
            Some(i) if same(i, copy)? => Found::Done,
            Some(_) => Found::Lost(format!(
                "{} is in data.sah now, with other bytes",
                shown(index, path)
            )),
            None if other(path).is_some() => missing(path),
            None => Found::Kept,
        },
        Change::Replace {
            entry,
            path,
            copy,
            which,
        } => match same_copy(files, path, *which) {
            Some(i) if same(i, copy)? => Found::Done,
            Some(i) => keep(entry, which, i),
            None if saved_file(copy, *which)? => Found::Done,
            None => not_there(path, *which),
        },
        Change::RenameFile {
            entry,
            path,
            name,
            which,
        } => match same_copy(files, path, *which) {
            Some(i) => keep(entry, which, i),
            None if gone_done => Found::Done,
            None if at.map_or(Ok(false), |at| renamed_to(at, *which))? => Found::Done,
            None if renamed_to(&join(parent(path), name), *which)? => Found::Done,
            None => not_there(path, *which),
        },
        Change::DeleteFile { entry, path, which } => match same_copy(files, path, *which) {
            Some(i) => keep(entry, which, i),
            None if copy_gone(files, folders, path, *which) => Found::Done,
            None => not_there(path, *which),
        },
        Change::RenameFolder { path, name, held } => {
            // The folder of the new name: where the list's save leaves it, else beside the old one.
            let to = match at.filter(|at| exact_folder(folders, at)) {
                Some(at) => at.to_vec(),
                None => join(parent(path), name),
            };
            if exact_folder(folders, path) {
                Found::Kept
            } else if gone_done {
                Found::Done
            } else if !exact_folder(folders, &to) {
                missing(path)
            } else if !ix.folder && none_left(ix, held) {
                // m-G: none of the files it held is anywhere, so an empty folder of the new name is another program's.
                Found::Lost(format!(
                    "None of the files {} held is in data.sah now, and {} holds none of them: another program removed \
                     them, so the change is not taken as saved. Look it over, then undo the change",
                    shown(index, path),
                    shown(index, &to)
                ))
            } else {
                away(path, held, Some(&to)).unwrap_or(Found::Done)
            }
        }
        Change::DeleteFolder { path, .. } if exact_folder(folders, path) => Found::Kept,
        Change::CreateFolder { .. } if gone_done || at_folder() => Found::Done,
        Change::DeleteFolder { path, .. } | Change::CreateFolder { path }
            if other(path).is_some() =>
        {
            missing(path)
        }
        Change::CreateFolder { path } if !exact_folder(folders, path) => Found::Kept,
        Change::DeleteFolder { path, held } => away(path, held, None).unwrap_or(Found::Done),
        Change::CreateFolder { .. } => Found::Done,
    })
}

/// Finds `list`'s changes again in the open client's index: a change the index holds already goes, the others take
/// their files' numbers there, and one whose file or folder (or copy) is not there as it was is marked lost (the save is
/// refused until it is undone). What this finding did replaces what an earlier one did, the changes that went
/// with a delete counted apart. A group ([`Staged::with`]) part of which is not in the client yet is kept whole
/// ([`rejoin`]), so one Undo still takes it all back. Answers the copies of the changes that went.
pub(super) fn rebase(archive: &OpenArchive, list: &mut ChangeList) -> CommandResult<Vec<String>> {
    let sah = archive.pack.client().index();
    let files = sah.files();
    let folders = folder_paths(sah);
    let same = |i: usize, copy: &Imported| -> CommandResult<bool> {
        Ok(u64::from(files[i].1.size) == copy.size
            && hex::encode(sha256(&archive.pack.read_entry(i)?)) == copy.sha256)
    };
    let staged = std::mem::take(&mut list.changes);
    let ix = Index {
        sah,
        files: &files,
        folders: &folders,
        same: &same,
        from: list.saving_from,
        copies: (staged.iter())
            .filter_map(|s| s.change.copy().cloned())
            .collect(),
        folder: archive.pack.client().is_folder(),
        changed: (staged.iter())
            .flat_map(|s| match &s.change {
                Change::Replace { which, .. } | Change::DeleteFile { which, .. } => {
                    which.iter().map(|w| (w.offset, w.size)).collect()
                }
                Change::DeleteFolder { held, .. } => held.clone(),
                _ => Vec::new(),
            })
            .collect(),
    };
    let ops = folder_ops(&staged);
    let afters: Vec<After> = (staged.iter())
        .map(|s| after(&staged, &ops, &files, &folders, s))
        .collect();
    let mut results = Vec::with_capacity(staged.len());
    for (mut staged, after) in staged.into_iter().zip(afters) {
        let with_delete = matches!(after, After::Gone { .. })
            && !matches!(
                staged.change,
                Change::DeleteFile { .. } | Change::DeleteFolder { .. }
            );
        let result = find_again(&ix, after, &mut staged.change)?;
        results.push((staged, result, with_delete));
    }
    let waiting: Vec<u64> = (results.iter())
        .filter(|(_, result, _)| !matches!(result, Found::Done))
        .filter_map(|(s, ..)| s.with)
        .collect();
    let (mut found, mut gone) = (FoundAgain::default(), Vec::new());
    for (mut staged, result, with_delete) in results {
        staged.lost = match result {
            Found::Done if staged.with.is_some_and(|w| waiting.contains(&w)) => {
                rejoin(&ix, &mut staged.change)?
            }
            Found::Done => {
                match with_delete {
                    true => found.went.push(describe(sah, &staged.change).1),
                    false => found.done += 1,
                }
                gone.extend(staged.change.copy().map(|c| c.file.clone()));
                continue;
            }
            Found::Kept => None,
            Found::Lost(why) => Some(why),
        };
        list.changes.push(staged);
    }
    list.found = Some(found);
    Ok(gone)
}

/// A change of a group that is in the client already, while the rest of its group is not: kept on the file that
/// holds its bytes now, at its copy's place among as many of its name (saved again, it writes the same bytes), so the
/// group stays whole and one Undo takes it all back. Lost, with the reason, when no such file is found.
fn rejoin(ix: &Index, change: &mut Change) -> CommandResult<Option<String>> {
    if let Change::Replace {
        entry,
        path,
        copy,
        which,
    } = change
    {
        let named = named(ix.files, path);
        let placed =
            |i: usize| which.is_none_or(|w| named.len() == w.count && named.get(w.nth) == Some(&i));
        for &i in &named {
            if placed(i) && (ix.same)(i, copy)? {
                *entry = i;
                *which = Which::at(ix.files, i);
                return Ok(None);
            }
        }
    }
    Ok(Some(format!(
        "{} is in data.sah as this change makes it already, but the other files saved with it as one change are not: it \
         stays with them, so one Undo takes them all. Look it over, then undo the change",
        shown(ix.sah, change.path())
    )))
}

/// The bytes the change list keeps for entry `entry` of the open client `id` (its replacement's copy), so an editor
/// or a viewer opened on it shows them; `None` for anything else. Read without the list's hold: it is written whole.
/// m-d: a list made against another index (it waits to be found again) is found again here in memory alone, nothing
/// written and no hold taken (an editor may ask under a documents lock), so its numbers are never this index's.
pub(crate) fn staged_copy(state: &AppState, id: u64, entry: usize) -> Option<std::path::PathBuf> {
    copy_of(
        state,
        id,
        |change| matches!(change, Change::Replace { entry: e, .. } if *e == entry),
    )
}

/// [`staged_copy`] of every entry, in one reading of the list.
pub(crate) fn staged_copies(state: &AppState, id: u64) -> HashMap<usize, std::path::PathBuf> {
    let read = || {
        let archive = state.archive(id).ok()?;
        let work = work_of(state, &archive).ok()?;
        Some(copies(
            &work,
            &*super::row_files::list_now(&archive, &work).ok()?,
        ))
    };
    read().unwrap_or_default()
}

/// The files of an open client that its change list names, for a search that says how a file it found stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedEntries {
    /// The entries a change replaces, renames or deletes.
    pub entries: Vec<usize>,
    /// The list also changes whole folders, or holds a change that lost its file: a file not among `entries` may
    /// be changed by it all the same, so it is not known to be as saved.
    pub unsure: bool,
}

/// [`ListedEntries`] of the open client `id`; `None`: its change list could not be read, so nothing is known.
pub(crate) fn listed_entries(state: &AppState, id: u64) -> Option<ListedEntries> {
    let archive = state.archive(id).ok()?;
    let work = work_of(state, &archive).ok()?;
    let list = super::row_files::list_now(&archive, &work).ok()?;
    Some(listed_in(&list))
}

fn listed_in(list: &ChangeList) -> ListedEntries {
    let (mut entries, mut unsure) = (Vec::new(), false);
    for staged in &list.changes {
        match &staged.change {
            _ if staged.lost.is_some() => unsure = true,
            Change::Replace { entry, .. }
            | Change::RenameFile { entry, .. }
            | Change::DeleteFile { entry, .. } => entries.push(*entry),
            Change::RenameFolder { .. } | Change::DeleteFolder { .. } => unsure = true,
            Change::Add { .. } | Change::CreateFolder { .. } => {}
        }
    }
    entries.sort_unstable();
    entries.dedup();
    ListedEntries { entries, unsure }
}

/// [`staged_copy`] of the file the change list adds at `path`, as the client's own lists name it.
pub(crate) fn added_copy(state: &AppState, id: u64, path: &str) -> Option<std::path::PathBuf> {
    let wanted = fold(&encode_ansi(in_client(path))?);
    copy_of(state, id, |change| match change {
        Change::Add { path, .. } => {
            encode_ansi(in_client(&decode_ansi(path))).is_some_and(|p| fold(&p) == wanted)
        }
        _ => false,
    })
}

/// The copy of the last change of the list that `is` picks.
fn copy_of(state: &AppState, id: u64, is: impl Fn(&Change) -> bool) -> Option<std::path::PathBuf> {
    let archive = state.archive(id).ok()?;
    let work = work_of(state, &archive).ok()?;
    let list = looked_at(&archive, &work).ok()?;
    let mut changes = list.changes.iter().rev();
    let staged = changes.find(|s| s.lost.is_none() && is(&s.change))?;
    let copy = staged.change.copy()?;
    Some(work.join(COPIES).join(&copy.file))
}

/// The copy that takes the place of each entry the changes of `list`, kept in `work`, replace: the last one of each.
pub(crate) fn copies(work: &Path, list: &ChangeList) -> HashMap<usize, std::path::PathBuf> {
    let copy = |s: &Staged| match &s.change {
        Change::Replace { entry, copy, .. } if s.lost.is_none() => {
            let file = work.join(COPIES).join(&copy.file);
            Some((*entry, file))
        }
        _ => None,
    };
    list.changes.iter().filter_map(copy).collect()
}
