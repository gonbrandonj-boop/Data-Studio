//! An old client's change list: the imports, replacements, renames, deletes and new folders
//! made since its last save, kept at once in its place's work folder ([`places`]) as `changes.json`, each new file's
//! bytes copied beside it (`changes\<n>.copy`): the list survives a restart, and the user's own files may change or go.
//! Nothing here writes into the client; only [`super::save`] does, through `sah::apply`.
//!
//! Entries are numbered as the index the list was made against (`index_sha256`) numbers them. A list met by another
//! index (another program changed data.sah, or a save that came back as an error took effect) is found again by path
//! ([`super::rebase`]), never pinned to the new index with its old numbers.
//!
//! One change of a list at a time in this studio and in any other on this machine ([`hold`]); new
//! files are copied outside that hold as `<n>.part` and become `<n>.copy` when their changes are kept; copies no
//! change names go when the list is looked at.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::file_name::{basename, decode_ansi, encode_ansi, fold, name_problem};
use studio_formats::sah::{Sah, SahFile, name_hash, name_text};

pub(crate) use super::hold::hold;
use super::hold::{Held, unnamed};
use super::pairs_undo::{PairedRow, PairedServer, PairedUndo};
use super::places;
pub(crate) use super::rebase::{
    AfterSave, FoundAgain, ListedEntries, Which, after_save, listed_entries, staged_copies,
    staged_copy,
};
use super::rebase::{
    banner, copy_words, held_in, refuse_deleted, same_copy, tidy, went_with_deletes,
};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

mod step;
mod swap;
mod undo;
mod view;
pub(crate) use step::{ListStep, StepFile, copy_of, put_back, write_copy_of};
pub(crate) use swap::{Before, Swap};
#[cfg(test)]
pub(crate) use undo::undo;
pub(crate) use undo::undo_as;
pub(super) use view::describe;
pub(crate) use view::{view, view_of};

const FILE: &str = "changes.json";
/// What a change staged with others as one says ([`Staged::with`]).
pub(crate) const TOGETHER: &str =
    ", saved with its table's other files as one change: Undo takes them all";
pub(super) const COPIES: &str = "changes";

/// A new file's bytes, as the studio keeps them: its own copy in the place's folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// The copy's file name in the place's `changes` folder.
    pub file: String,
    pub size: u64,
    pub sha256: String,
    /// The user's file it was copied from; `None` when an editor saved it.
    #[serde(default)]
    pub from: Option<PathBuf>,
    /// A plain SData sealed in the envelope of the one it replaces.
    #[serde(default)]
    pub sealed: bool,
    /// An enveloped SData kept as its plain body, as the game reads that name, or the plain file it replaces, raw.
    #[serde(default)]
    pub opened: bool,
    /// Saved with the linked server's file as one paired save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired: Option<PairedServer>,
}

/// Paths are full names as `Sah::files` gives them (the root's name first when it has one), in the bytes of the index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    Add {
        path: Vec<u8>,
        copy: Imported,
    },
    Replace {
        entry: usize,
        path: Vec<u8>,
        copy: Imported,
        /// The copy of `path` it was made on.
        #[serde(default)]
        which: Option<Which>,
    },
    RenameFile {
        entry: usize,
        path: Vec<u8>,
        name: Vec<u8>,
        #[serde(default)]
        which: Option<Which>,
    },
    RenameFolder {
        path: Vec<u8>,
        name: Vec<u8>,
        /// The files in it as read (offset and size), so a folder another program moved is told from this change.
        #[serde(default)]
        held: Vec<(u64, u32)>,
    },
    DeleteFile {
        entry: usize,
        path: Vec<u8>,
        #[serde(default)]
        which: Option<Which>,
    },
    DeleteFolder {
        path: Vec<u8>,
        #[serde(default)]
        held: Vec<(u64, u32)>,
    },
    CreateFolder {
        path: Vec<u8>,
    },
}

impl Change {
    pub(crate) fn copy(&self) -> Option<&Imported> {
        match self {
            Self::Add { copy, .. } | Self::Replace { copy, .. } => Some(copy),
            _ => None,
        }
    }

    /// The path of the file or folder the change is about, in the index the list was made against.
    pub(super) fn path(&self) -> &[u8] {
        match self {
            Self::Add { path, .. }
            | Self::Replace { path, .. }
            | Self::RenameFile { path, .. }
            | Self::RenameFolder { path, .. }
            | Self::DeleteFile { path, .. }
            | Self::DeleteFolder { path, .. }
            | Self::CreateFolder { path } => path,
        }
    }

    fn entry(&self) -> Option<usize> {
        match self {
            Self::Replace { entry, .. }
            | Self::RenameFile { entry, .. }
            | Self::DeleteFile { entry, .. } => Some(*entry),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub id: u64,
    pub change: Change,
    /// Why the change no longer finds its file or folder in data.sah; the save is refused until it is undone.
    #[serde(default)]
    pub lost: Option<String>,
    /// The number of the first of the changes staged with it as one (a table and its texts): Undo
    /// takes them all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<u64>,
    /// The earlier changes, each staged alone, whose file this one took the place of in its group: they are
    /// in its copy, so the group's Undo takes them back too, and its rows say so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub took: Vec<String>,
    /// Staged alone, it took the place of a change of a group and joined that group, so its Undo takes the
    /// group back too and the group's rows say so first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joined: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeList {
    /// The SHA-256 of the index the entries are numbered by.
    pub index_sha256: String,
    pub next: u64,
    pub changes: Vec<Staged>,
    /// Why the last save was refused.
    #[serde(default)]
    pub refused: Option<String>,
    /// What finding the list again in another index last did.
    #[serde(default)]
    pub found: Option<FoundAgain>,
    /// The bytes of data.saf when this list's first save started: more, under the same index, were
    /// appended by a save that ended before it finished.
    #[serde(default)]
    pub saving_from: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeRow {
    pub id: u64,
    pub kind: &'static str,
    pub text: String,
    pub lost: Option<String>,
    /// What else its Undo takes back, which the UI says before it acts: the earlier changes its group took
    /// the place of ([`Staged::took`]).
    pub also: Option<String>,
    /// Saved with the linked server's file as one paired save; its Undo asks first.
    pub paired: Option<PairedRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientChanges {
    pub archive_id: u64,
    pub index_sha256: String,
    pub rows: Vec<ChangeRow>,
    pub refused: Option<String>,
    /// What a save that ended before it finished left beside the client.
    pub leftovers: Vec<String>,
    /// The bytes of the new files the list holds.
    pub bytes: u64,
    /// The earlier changes the last one took the place of, said once.
    pub note: Option<String>,
    /// The entries the last change gives new bytes (a Replace, an Import over a file the client has): the tabs open on
    /// them are told, and show them anew.
    pub replaced: Vec<usize>,
}

/// A file (its entry) or a folder (its place in the tree, the root first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    File(usize),
    Folder(usize),
}

pub(super) fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

/// The open client `id`, refused when `seen` (the index the user's view was read from) is not its index: the view's
/// numbers would name other files.
pub(crate) fn client_seen(
    state: &AppState,
    id: u64,
    seen: &str,
) -> CommandResult<Arc<OpenArchive>> {
    let archive = state.archive(id)?;
    let client = archive.pack.client();
    if !hex::encode(client.index_sha256()).eq_ignore_ascii_case(seen) {
        // An extracted folder's view speaks of the folder.
        let what = match client.is_folder() {
            true => "The folder has",
            false => "data.sah has",
        };
        return Err(CommandError::new(
            "conflict",
            format!(
                "{what} changed since this view was read: nothing was changed. Look at it again, then make the \
                 change again."
            ),
        ));
    }
    Ok(archive)
}

/// The work folder of the client `archive`'s place. A client whose path does not resolve to the one it was opened
/// by keeps no list, so one client never gets two places.
pub(crate) fn work_of(state: &AppState, archive: &OpenArchive) -> CommandResult<PathBuf> {
    if std::fs::canonicalize(archive.pack.path()).ok().as_ref() != Some(&archive.canonical) {
        return Err(refuse(
            "The studio could not resolve this client's data.sah to one path, so it keeps no change list for it: one \
             client never gets two. Close it and open it again from its folder.",
        ));
    }
    Ok(places::folder(
        places::profile(state)?,
        &places::id_of(&archive.canonical),
    ))
}

/// The list kept in `work`; none kept is an empty one. One that does not read is refused and left as it is.
pub(crate) fn read(work: &Path) -> CommandResult<ChangeList> {
    let file = work.join(FILE);
    let unread = |e: String| {
        CommandError::new(
            "invalid_data",
            format!(
                "The change list {} does not read ({e}): it is left as it is, and nothing is changed until it reads",
                file.display()
            ),
        )
    };
    match std::fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| unread(e.to_string())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(ChangeList::default()),
        Err(e) => Err(unread(e.to_string())),
    }
}

/// The words for a change to a `data.spk`, which is read only.
pub(crate) const SPK_READ_ONLY: &str = "A data.spk is read only: nothing is changed or saved in it. Extract its \
     files and change them there, then use Save a changed copy on its page; or build a data.sah and data.saf from them.";

pub(crate) fn write(work: &Path, list: &ChangeList) -> CommandResult<()> {
    // Every change to a client's files is written here first, so a data.spk never gets one.
    if super::places::record_of(work).is_some_and(|r| super::places::is_spk(&r.place.path)) {
        return Err(refuse(SPK_READ_ONLY));
    }
    let text = serde_json::to_string_pretty(list)?;
    write_atomically(&work.join(FILE), text.as_bytes())?;
    super::row_files::forget_list(work);
    let mut written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    *written.entry(work.to_owned()).or_default() += 1;
    Ok(())
}

/// How many times the list of each work folder was written in this run. One small entry per client changed.
static WRITTEN: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());

/// How many times the list in `work` was written in this run: what was read of a client and kept
/// ([`super::per_client`]) is read again once its list was written since, whatever wrote it (a change staged, undone,
/// done again, rebased, saved).
pub(crate) fn written(work: &Path) -> u64 {
    let written = WRITTEN.lock().unwrap_or_else(PoisonError::into_inner);
    written.get(work).copied().unwrap_or(0)
}

/// When the list in `work` was written, and its size; `None` when none is.
pub(super) fn stamp(work: &Path) -> Option<(std::time::SystemTime, u64)> {
    let file = std::fs::metadata(work.join(FILE)).ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// The list of the client `archive`, found again in its index when it was made against another ([`rebase`]).
pub(crate) fn current(archive: &OpenArchive, work: &Path) -> CommandResult<ChangeList> {
    let pin = hex::encode(archive.pack.client().index_sha256());
    let mut list = read(work)?;
    if list.index_sha256 == pin {
        return Ok(list);
    }
    let kept = !list.changes.is_empty() || list.refused.is_some() || list.saving_from.is_some();
    let gone = match list.changes.is_empty() {
        true => Vec::new(),
        false => super::rebase::rebase(archive, &mut list)?,
    };
    list.index_sha256 = pin;
    list.saving_from = None;
    tidy(&mut list);
    if kept {
        write(work, &list)?;
        remove_copies(work, &gone);
    }
    Ok(list)
}

/// [`current`] for who only looks at the client: the list stays on the disk as it is, so nothing is held for it.
pub(crate) fn looked_at(archive: &OpenArchive, work: &Path) -> CommandResult<ChangeList> {
    let mut list = read(work)?;
    if list.index_sha256 != hex::encode(archive.pack.client().index_sha256()) {
        super::rebase::rebase(archive, &mut list)?;
    }
    Ok(list)
}

/// The full path of every folder of `index` (the root's name for the root), in the order of the tree's nodes.
pub(super) fn folder_paths(index: &Sah) -> Vec<Vec<u8>> {
    fn walk(folder: &studio_formats::sah::Folder, path: Vec<u8>, out: &mut Vec<Vec<u8>>) {
        for child in &folder.folders {
            out.push(join(&path, name_text(&child.name)));
            let at = out.len() - 1;
            walk(child, out[at].clone(), out);
        }
    }
    let root = name_text(&index.root.name).to_vec();
    let mut out = vec![root.clone()];
    walk(&index.root, root, &mut out);
    out
}

pub(super) fn join(folder: &[u8], name: &[u8]) -> Vec<u8> {
    if folder.is_empty() {
        name.to_vec()
    } else {
        [folder, b"\\", name].concat()
    }
}

pub(super) fn parent(path: &[u8]) -> &[u8] {
    &path[..path.iter().rposition(|&b| b == b'\\').unwrap_or(0)]
}

/// The path of folder `node` of `index`.
pub(super) fn folder_path(index: &Sah, node: usize) -> CommandResult<Vec<u8>> {
    folder_paths(index)
        .into_iter()
        .nth(node)
        .ok_or_else(|| CommandError::not_found(format!("folder {node}")))
}

/// `path` as the tree shows it, below `Data`.
pub(crate) fn shown(index: &Sah, path: &[u8]) -> String {
    let root = name_text(&index.root.name);
    let rest = match path.strip_prefix(root) {
        Some(rest) if !root.is_empty() => rest.strip_prefix(b"\\").unwrap_or(rest),
        _ => path,
    };
    match rest {
        [] => "Data".to_owned(),
        rest => format!("Data\\{}", decode_ansi(rest)),
    }
}

/// That Episode 8's game cannot tell the files `a` and `b` of `index` apart (`studio_formats::sah::path_twins`).
pub(super) fn twin_words(index: &Sah, a: &[u8], b: &[u8]) -> String {
    format!(
        "{} and {} have the same path number, and Episode 8's game finds files by that number: it reads one of them \
         for both names. Rename one, and everything that names it",
        shown(index, a),
        shown(index, b)
    )
}

/// The entry at `path`: the later of those the game folds alike, whatever their case, which is the copy it reads (the game keys a file by its folded
/// folder and name and keeps the later).
pub(super) fn find_file(files: &[(Vec<u8>, &SahFile)], path: &[u8]) -> Option<usize> {
    let folded = fold(path);
    files.iter().rposition(|(n, _)| fold(n) == folded)
}

pub(super) fn has_folder(folders: &[Vec<u8>], path: &[u8]) -> bool {
    let folded = fold(path);
    folders.iter().any(|f| fold(f) == folded)
}

/// Refuses `path` as a new name in its folder of `index` when a file or folder there has it, whatever its
/// case, or (for a file) a file there has its name hash, which the game finds a folder's files by. `own` is the file or
/// folder being renamed: a rename of its case alone is kept.
pub(super) fn refuse_twin(
    index: &Sah,
    path: &[u8],
    own: Option<&[u8]>,
    file: bool,
) -> CommandResult<()> {
    let files = index.files();
    let folders = folder_paths(index);
    let not_own = |p: &[u8]| own.is_none_or(|o| fold(o) != fold(p));
    let folded = fold(path);
    let names: Vec<&[u8]> = (files.iter().map(|(n, _)| n.as_slice()))
        .chain(folders.iter().map(Vec::as_slice))
        .collect();
    // One copy of a path held twice is renamed; a rename of its case alone leaves the other there.
    let copies_of_own = own.map_or(0, |o| names.iter().filter(|p| fold(p) == fold(o)).count());
    let there = (names.iter().copied())
        .find(|p| fold(p) == folded && not_own(p))
        .or(own.filter(|o| copies_of_own > 1 && fold(o) == folded));
    if let Some(there) = there {
        return Err(refuse(format!(
            "{} is there already: a folder holds one file or folder of a name, whatever its case. Nothing was changed.",
            shown(index, there)
        )));
    }
    if !file {
        return Ok(());
    }
    let (hash, folder) = (name_hash(basename(path)), fold(parent(path)));
    let twin = files
        .iter()
        .find(|(n, _)| fold(parent(n)) == folder && name_hash(basename(n)) == hash && not_own(n));
    match twin {
        Some((twin, _)) => Err(one_to_the_game(index, path, twin)),
        None => Ok(()),
    }
}

/// Refuses `path` as a new file when one the list adds to the same folder has its name hash, as [`refuse_twin`] does for
/// the files of the index. The same path again takes that one's place.
pub(super) fn refuse_added_twin<'a>(
    index: &Sah,
    added: impl IntoIterator<Item = &'a [u8]>,
    path: &[u8],
) -> CommandResult<()> {
    let twin = added.into_iter().find(|n| {
        fold(parent(n)) == fold(parent(path))
            && name_hash(basename(n)) == name_hash(basename(path))
            && fold(n) != fold(path)
    });
    twin.map_or(Ok(()), |twin| Err(one_to_the_game(index, path, twin)))
}

fn one_to_the_game(index: &Sah, path: &[u8], twin: &[u8]) -> CommandError {
    refuse(format!(
        "{} and {} would be one file to the game: their names have the same hash, which the game finds a folder's \
         files by. Nothing was changed.",
        shown(index, path),
        shown(index, twin)
    ))
}

/// The paths of the files the list adds; a lost change adds none, and waits to be undone.
pub(super) fn added(list: &[Staged]) -> impl Iterator<Item = &[u8]> {
    let live = list.iter().filter(|s| s.lost.is_none());
    live.filter_map(|s| match &s.change {
        Change::Add { path, .. } => Some(path.as_slice()),
        _ => None,
    })
}

/// The next change's number.
pub(super) fn reserve(list: &mut ChangeList) -> u64 {
    let id = list.next;
    list.next += 1;
    id
}

/// The path `change` makes: a new name or a new file or folder.
pub(super) fn made_by(change: &Change) -> Option<Cow<'_, [u8]>> {
    match change {
        Change::RenameFile { path, name, .. } | Change::RenameFolder { path, name, .. } => {
            Some(Cow::Owned(join(parent(path), name)))
        }
        Change::Add { path, .. } | Change::CreateFolder { path } => Some(Cow::Borrowed(path)),
        Change::Replace { .. } | Change::DeleteFile { .. } | Change::DeleteFolder { .. } => None,
    }
}

/// Refuses `change` when one of `kept` makes its path already, or a file the game takes for the same one ([`refuse_twin`]
/// looks at the files of data.sah alone): the save would refuse the whole list, or the game read one of the two. One the
/// save drops, as the list deletes its file or folder, makes nothing.
fn refuse_made_twice(kept: &[Staged], change: &Change, index: &Sah) -> CommandResult<()> {
    let is_file = |c: &Change| matches!(c, Change::RenameFile { .. } | Change::Add { .. });
    let Some(new) = made_by(change) else {
        return Ok(());
    };
    let (folded, hash) = (fold(&new), name_hash(basename(&new)));
    for old in kept.iter().filter(|s| s.lost.is_none()) {
        let Some(other) = made_by(&old.change) else {
            continue;
        };
        let same = other.len() == new.len() && fold(&other) == folded;
        let twin = is_file(change)
            && is_file(&old.change)
            && name_hash(basename(&other)) == hash
            && fold(parent(&other)) == fold(parent(&new));
        if (same || twin) && !went_with_deletes(index, kept).contains(&&old.change) {
            return Err(refuse(format!(
                "{} would be one file or folder with {}, which the change list makes already: choose another name. \
                 Nothing was changed.",
                shown(index, &new),
                shown(index, &other)
            )));
        }
    }
    Ok(())
}

/// Puts `change` last in `list`, in the place of an earlier change it makes pointless (the same file replaced or
/// renamed again, the same path added again). A delete leaves the changes of what it deletes, so its Undo brings them
/// back. Answers the changes it took the place of ([`commit_as`] joins their groups). A change inside a folder the list deletes is refused, as the
/// save would leave nothing of it. A lost change, whose entry number is of another index, is never taken the place
/// of: it waits to be undone.
fn stage(
    list: &mut ChangeList,
    id: u64,
    mut change: Change,
    index: &Sah,
) -> CommandResult<Vec<Staged>> {
    let entry = match change {
        Change::Replace { .. } | Change::RenameFile { .. } => change.entry(),
        _ => None,
    };
    refuse_deleted(&list.changes, index, change.path(), entry)?;
    if let Change::Add { path, .. } = &change {
        refuse_added_twin(index, added(&list.changes), path)?;
    }
    let same = |a: &[u8], b: &[u8]| fold(a) == fold(b);
    let pointless = |old: &Change| match (old, &change) {
        (Change::Replace { entry: a, .. }, Change::Replace { entry: b, .. })
        | (Change::RenameFile { entry: a, .. }, Change::RenameFile { entry: b, .. })
        | (Change::DeleteFile { entry: a, .. }, Change::DeleteFile { entry: b, .. }) => a == b,
        (Change::Add { path: a, .. }, Change::Add { path: b, .. })
        | (Change::RenameFolder { path: a, .. }, Change::RenameFolder { path: b, .. })
        | (Change::DeleteFolder { path: a, .. }, Change::DeleteFolder { path: b, .. })
        | (Change::CreateFolder { path: a }, Change::CreateFolder { path: b }) => same(a, b),
        _ => false,
    };
    let (dropped, kept): (Vec<Staged>, Vec<Staged>) = std::mem::take(&mut list.changes)
        .into_iter()
        .partition(|s| s.lost.is_none() && pointless(&s.change));
    refuse_made_twice(&kept, &change, index)?;
    list.changes = kept;
    // A paired change's server side stays with the change taking its place.
    super::pairs_undo::carry(&mut change, &dropped);
    list.changes.push(Staged {
        id,
        change,
        lost: None,
        with: None,
        took: Vec::new(),
        joined: false,
    });
    Ok(dropped)
}

/// Stages `changes` (their copies `made` already written as `<n>.part`, made `<n>.copy` here), writes the list, then
/// drops the copies no change names. Refused, the new copies go and the kept list is as it was. Run while [`hold`]ing
/// the list.
pub(super) fn commit(
    work: &Path,
    archive: &OpenArchive,
    id: u64,
    list: ChangeList,
    changes: Vec<(u64, Change)>,
    made: &[String],
) -> CommandResult<ClientChanges> {
    commit_as(work, archive, id, list, changes, made, false)
}

/// [`commit`]; `together` stages `changes` as one change: each is marked [`Staged::with`] the first.
/// A change that takes the place of a change of a group joins that group, so one Undo always takes back the
/// whole set, never a table without its texts.
pub(super) fn commit_as(
    work: &Path,
    archive: &OpenArchive,
    id: u64,
    list: ChangeList,
    changes: Vec<(u64, Change)>,
    made: &[String],
    together: bool,
) -> CommandResult<ClientChanges> {
    commit_read(
        work,
        archive,
        id,
        list,
        changes,
        (made, &|| Ok(())),
        together,
    )
}

/// [`commit_as`], then `read` once the list names the new copies (`copies.1`; the copies are `copies.0`): when it
/// fails, the list is written again as it was, the new copies go, and the copies they took the place of stay.
pub(super) fn commit_read(
    work: &Path,
    archive: &OpenArchive,
    id: u64,
    mut list: ChangeList,
    changes: Vec<(u64, Change)>,
    (made, read): (&[String], &dyn Fn() -> CommandResult<()>),
    together: bool,
) -> CommandResult<ClientChanges> {
    let before = list.clone();
    let index = archive.pack.client().index();
    // Numbers just reserved: above every change the list held. One change alone is no group.
    let first = (changes.first().map(|(n, _)| *n)).filter(|_| together && changes.len() > 1);
    let replaced: Vec<usize> = (changes.iter())
        .filter_map(|(_, c)| match c {
            Change::Replace { entry, .. } => Some(*entry),
            _ => None,
        })
        .collect();
    let mut dropped: Vec<(u64, Vec<Staged>)> = Vec::new();
    let staged: CommandResult<()> = (made.iter()).try_for_each(|copy| {
        let to = work.join(COPIES).join(copy);
        let from = to.with_extension("part");
        // Tried again when another program holds the copy a moment, as every file put in its place is.
        studio_formats::archive::extract::rename_retried(&from, &to)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", from.display())))
    });
    let staged = staged.and_then(|()| {
        changes.into_iter().try_for_each(|(n, change)| {
            dropped.push((n, stage(&mut list, n, change, index)?));
            Ok(())
        })
    });
    // One group of them all when `together`, else each its own.
    let units: Vec<Vec<&(u64, Vec<Staged>)>> = match first {
        Some(_) => vec![dropped.iter().collect()],
        None => dropped.iter().map(|d| vec![d]).collect(),
    };
    let (mut absorbed, mut joined) = (false, false);
    for unit in units {
        let (took, alone) = super::groups::join(&mut list, &unit, first, index);
        absorbed |= took;
        joined |= alone;
    }
    if let Err(e) = staged.and_then(|()| write(work, &list)) {
        remove_copies(work, made);
        let parts: Vec<String> = made.iter().map(|c| c.replace(".copy", ".part")).collect();
        remove_copies(work, &parts);
        return Err(e);
    }
    if let Err(mut e) = read() {
        match write(work, &before) {
            Ok(()) => {
                remove_copies(work, made);
                e.message += " The change list is as it was before: nothing was staged.";
            }
            Err(back) => {
                e.message += &format!(
                    " The change list could not be written as it was before ({}): the change is in it, so undo it \
                     there.",
                    back.message
                );
            }
        }
        return Err(e);
    }
    let dropped: Vec<&Change> = dropped
        .iter()
        .flat_map(|(_, d)| d)
        .map(|s| &s.change)
        .collect();
    let gone: Vec<String> = (dropped.iter())
        .filter_map(|c| c.copy().map(|c| c.file.clone()))
        .collect();
    remove_copies(work, &gone);
    let mut view = view_of(id, archive, work, &list)?;
    view.replaced = replaced;
    if !dropped.is_empty() {
        let earlier: Vec<String> = dropped.iter().map(|c| describe(index, c).1).collect();
        let also = match absorbed {
            true => {
                " It is in the new change's copy, so the new change's Undo takes it back too, with every file saved with it."
            }
            false => "",
        };
        let joins = match joined {
            true => {
                " That one was saved with its table's other files as one change, and the new change joins it: its Undo \
                 takes them all back."
            }
            false => "",
        };
        view.note = Some(format!(
            "The new change takes the place of the earlier one: {}.{also}{joins}",
            earlier.join("; ")
        ));
    }
    Ok(view)
}

pub(crate) fn remove_copies(work: &Path, files: &[String]) {
    for file in files {
        let path = work.join(COPIES).join(file);
        if let Err(e) = std::fs::remove_file(&path)
            && e.kind() != ErrorKind::NotFound
        {
            tracing::warn!(
                "a copy the change list no longer names stays: {}: {e}",
                path.display()
            );
        }
    }
}

/// A name the user typed, in the index's bytes; refused when the game cannot read it.
pub(super) fn name_bytes(name: &str) -> CommandResult<Vec<u8>> {
    let bytes = encode_ansi(name).ok_or_else(|| {
        refuse(format!(
            "{name}: a character of this name has no Windows-1252 byte"
        ))
    })?;
    if bytes.is_empty() || bytes.contains(&b'\\') || name_problem(&bytes).is_some() {
        return Err(refuse(format!(
            "\"{name}\" cannot be a name in the client: it needs one, without \\ / : * ? \" < > | or control \
             characters, not ending in a dot or a space, and not CON, PRN, AUX, NUL, COM1-9 or LPT1-9"
        )));
    }
    Ok(bytes)
}

/// Runs one change made of the open client's index and the list's next number.
fn change_with(
    state: &AppState,
    id: u64,
    seen: &str,
    make: impl FnOnce(&Sah, &mut ChangeList) -> CommandResult<Vec<(u64, Change)>>,
) -> CommandResult<ClientChanges> {
    let archive = client_seen(state, id, seen)?;
    let work = work_of(state, &archive)?;
    let _held = hold(&work)?;
    let mut list = current(&archive, &work)?;
    let changes = make(archive.pack.client().index(), &mut list)?;
    commit(&work, &archive, id, list, changes, &[])
}

/// Renames a file or a folder. Tables naming a renamed file still name it by its old name.
pub(crate) fn rename(
    state: &AppState,
    id: u64,
    seen: &str,
    target: Target,
    name: &str,
) -> CommandResult<ClientChanges> {
    let name = name_bytes(name)?;
    change_with(state, id, seen, |index, list| {
        let change = match target {
            Target::File(entry) => {
                let files = index.files();
                let (path, _) = files
                    .get(entry)
                    .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
                if basename(path) == name.as_slice() {
                    return Err(refuse(format!(
                        "{} has that name already",
                        shown(index, path)
                    )));
                }
                // A file or a name the list deletes gets its words, before a twin's.
                refuse_deleted(&list.changes, index, path, Some(entry))?;
                refuse_deleted(&list.changes, index, &join(parent(path), &name), None)?;
                refuse_twin(index, &join(parent(path), &name), Some(path), true)?;
                Change::RenameFile {
                    entry,
                    path: path.clone(),
                    name,
                    which: Which::at(&files, entry),
                }
            }
            Target::Folder(0) => return Err(refuse("The client's top folder keeps its name")),
            Target::Folder(node) => {
                let path = folder_path(index, node)?;
                refuse_deleted(&list.changes, index, &path, None)?;
                refuse_deleted(&list.changes, index, &join(parent(&path), &name), None)?;
                refuse_twin(index, &join(parent(&path), &name), Some(&path), false)?;
                let held = held_in(&index.files(), &path);
                Change::RenameFolder { path, name, held }
            }
        };
        Ok(vec![(reserve(list), change)])
    })
}

/// Deletes files (their entries) and folders (their places in the tree) with everything in them.
pub(crate) fn delete(
    state: &AppState,
    id: u64,
    seen: &str,
    files: &[usize],
    folders: &[usize],
) -> CommandResult<ClientChanges> {
    change_with(state, id, seen, |index, list| {
        let names = index.files();
        let mut changes = Vec::new();
        for &entry in files {
            let (path, _) = names
                .get(entry)
                .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
            let (path, which) = (path.clone(), Which::at(&names, entry));
            let change = Change::DeleteFile { entry, path, which };
            changes.push((reserve(list), change));
        }
        for &node in folders {
            if node == 0 {
                return Err(refuse("The client's top folder is not deleted"));
            }
            let path = folder_path(index, node)?;
            let held = held_in(&names, &path);
            changes.push((reserve(list), Change::DeleteFolder { path, held }));
        }
        if changes.is_empty() {
            return Err(refuse("Nothing to delete was chosen"));
        }
        Ok(changes)
    })
}

/// Makes the empty folder `name` in folder `folder`.
pub(crate) fn create_folder(
    state: &AppState,
    id: u64,
    seen: &str,
    folder: usize,
    name: &str,
) -> CommandResult<ClientChanges> {
    let name = name_bytes(name)?;
    change_with(state, id, seen, |index, list| {
        let path = join(&folder_path(index, folder)?, &name);
        refuse_deleted(&list.changes, index, &path, None)?;
        refuse_twin(index, &path, None, false)?;
        Ok(vec![(reserve(list), Change::CreateFolder { path })])
    })
}
