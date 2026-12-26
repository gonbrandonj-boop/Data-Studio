//! An extracted folder shown in the client view, the folder its source
//! ([`ClientArchive::from_extracted`]). Its edits wait in its place's change list as a client's do. Its Save writes them into
//! the folder through [`FolderWrite`]: each new file is written beside its place first, then renamed in, and every file
//! it replaces or removes is kept first in the place's work folder (`backup`, `deleted`), as an extraction keeps them. It never
//! writes a client's data.sah, data.saf or program ([`refuse_client_files`]), nor over a file another program changed
//! since the folder opened. "Kept files…" lists what was kept; a kept file put back is a change in the list.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::archive::folder_repair::CutOff;
use studio_formats::archive::folder_write::{FolderChange, FolderLock, FolderWrite, Kept};
use studio_formats::file_name::{decode_ansi, fold, name_problem};
use studio_formats::sah::{Edit, Sah};
use tauri::AppHandle;

use super::changes::{self, ChangeList, ClientChanges, find_file, folder_paths, refuse};
use super::extract::refuse_client_files;
use super::save::{SaveOutcome, let_go, refused};
use crate::commands::archive;
use crate::error::{CommandError, CommandResult};
use crate::folder::kept::{KeptFile, KeptList};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

/// The words for a client that is not an extracted folder.
const NOT_A_FOLDER: &str = "Only an extracted folder keeps the files its saves replace or remove: a client keeps the \
     index from before each save beside its data.sah";

/// The open extracted folder `id`, refused for a client.
fn folder_of(state: &AppState, id: u64) -> CommandResult<Arc<OpenArchive>> {
    let archive = state.archive(id)?;
    if !archive.pack.client().is_folder() {
        return Err(refuse(NOT_A_FOLDER));
    }
    Ok(archive)
}

/// Opens the folder `root` again under `id`, listed as it is now (what a studio ended while it wrote put right first, as
/// an open does), its files of the index `version` they were read as; `Err` gives why it does not.
pub(super) fn reopen(
    state: &AppState,
    id: u64,
    (root, work): (&Path, &Path),
    canonical: PathBuf,
    version: u32,
) -> Result<(Arc<OpenArchive>, Vec<CutOff>), String> {
    let (listing, cut_off) =
        crate::folder::list_repaired(root, work, Vec::new(), &HashSet::new(), |_| Ok(()))
            .map_err(|e| e.message)?;
    let pack = ClientArchive::from_extracted(root, &listing, version).map_err(|e| e.to_string())?;
    let rows = archive::build_rows(&pack);
    let opened = Arc::new(OpenArchive {
        pack,
        rows,
        canonical,
    });
    state
        .archives
        .write()
        .map_err(|_| "archive lock poisoned".to_owned())?
        .insert(id, opened.clone());
    Ok((opened, cut_off))
}

/// The files and folders one Save puts in the folder.
struct Planned {
    /// Every file to write or remove, in the order of the new index, then the removed.
    changes: Vec<FolderChange>,
    /// For each change, the entry whose listed file it replaces or removes; `None`: no file was listed there.
    over: Vec<Option<usize>>,
    /// The folders of the new index, and those of the old one it has no more.
    folders: Vec<Vec<u8>>,
    gone: Vec<Vec<u8>>,
}

/// What `edits` do to the folder `pack` shows as `index`: the new index planned as a save into a client plans it, every
/// new name checked as the game reads it. A renamed file is its old bytes under the new name, and the old name removed;
/// a file only the case of whose name changes keeps its place.
fn plan(pack: &ClientArchive, index: &Sah, edits: Vec<Edit>) -> CommandResult<Planned> {
    for edit in &edits {
        if let Edit::RenameFolder { path, name } = edit
            && fold(studio_formats::file_name::basename(path)) == fold(name)
        {
            return Err(refuse(format!(
                "{}: in a folder on the disk, a folder whose name changes only in case keeps its spelling. Nothing was \
                 saved: undo that rename, or give the folder another name.",
                decode_ansi(path)
            )));
        }
    }
    let (after, moved) = index.planned(&edits).map_err(|e| refuse(e.to_string()))?;
    let mut given: Vec<Option<Arc<[u8]>>> = (edits.into_iter())
        .map(|edit| match edit {
            Edit::Add { bytes, .. } | Edit::Replace { bytes, .. } => Some(bytes.into()),
            _ => None,
        })
        .collect();
    let old = index.files();
    let by_offset: HashMap<u64, usize> = (old.iter().enumerate())
        .map(|(i, (_, f))| (f.offset, i))
        .collect();
    let listed: HashMap<Vec<u8>, usize> = (old.iter().enumerate())
        .map(|(i, (name, _))| (fold(name), i))
        .collect();
    let moved: HashMap<usize, usize> = moved.into_iter().collect();
    let new = after.files();
    let mut out = Planned {
        changes: Vec::new(),
        over: Vec::new(),
        folders: folder_paths(&after),
        gone: Vec::new(),
    };
    let mut renamed = Vec::new();
    for (k, (name, file)) in new.iter().enumerate() {
        let bytes = match moved.get(&k) {
            Some(&edit) => given.get_mut(edit).and_then(Option::take),
            None => {
                let i = *by_offset.get(&file.offset).ok_or_else(|| {
                    CommandError::new(
                        "internal",
                        format!("{} has no file in the folder", decode_ansi(name)),
                    )
                })?;
                if &old[i].0 == name {
                    continue;
                }
                renamed.push(u64::from(file.size));
                if super::import::too_much(renamed.iter().copied()) {
                    return Err(refuse(
                        "The files this save renames come to more than 2 GiB, which is not held at once. Nothing was \
                         saved: save the renames in smaller steps.",
                    ));
                }
                Some(
                    pack.read_entry(i)
                        .map_err(|e| refuse(e.to_string()))?
                        .into(),
                )
            }
        };
        let bytes =
            bytes.ok_or_else(|| CommandError::new("internal", "a new file has no bytes"))?;
        out.over.push(listed.get(&fold(name)).copied());
        out.changes.push(FolderChange {
            name: name.clone(),
            bytes: Some(bytes),
        });
    }
    let kept: HashSet<Vec<u8>> = new.iter().map(|(name, _)| fold(name)).collect();
    for (i, (name, _)) in old.iter().enumerate() {
        if !kept.contains(&fold(name)) {
            out.over.push(Some(i));
            out.changes.push(FolderChange {
                name: name.clone(),
                bytes: None,
            });
        }
    }
    let folders: HashSet<Vec<u8>> = out.folders.iter().map(|f| fold(f)).collect();
    out.gone = (folder_paths(index).into_iter())
        .filter(|f| !f.is_empty() && !folders.contains(&fold(f)))
        .collect();
    Ok(out)
}

/// Refuses the write when a file it replaces or removes is not as the folder was listed, or one it adds is there
/// already: another program changed the folder since it opened, and its file is never written over.
fn refuse_changed(
    client: &studio_formats::archive::client::OpenedClient,
    held: &FolderWrite,
    planned: &Planned,
) -> CommandResult<()> {
    for (at, (change, over)) in planned.changes.iter().zip(&planned.over).enumerate() {
        let found = held.found(at).map(|f| (f.size, f.modified));
        let listed = over.and_then(|i| client.listed(i));
        if found != listed {
            return Err(refuse(format!(
                "{} was changed outside the studio since the folder was read. Nothing was saved: press Refresh, look \
                 at the file, then save.",
                decode_ansi(&change.name)
            )));
        }
    }
    Ok(())
}

/// The folder `path` below `root` (parts split by `\`), made with every folder on the way; never through a link, and
/// never a name the game would skip. `false` when it is not there now.
fn make_folder(root: &Path, path: &[u8]) -> bool {
    if path.is_empty() {
        return true;
    }
    if name_problem(path).is_some() {
        return false;
    }
    let mut at = root.to_path_buf();
    for part in path.split(|&b| b == b'\\') {
        at = studio_formats::disk::below(&at, decode_ansi(part));
        match at.symlink_metadata() {
            Ok(meta) if meta.is_dir() && !meta.is_symlink() => {}
            Ok(_) => return false,
            Err(_) => {
                if std::fs::create_dir(&at).is_err() {
                    return false;
                }
            }
        }
    }
    true
}

/// The folder below `root` whose path is `path`.
fn on_disk(root: &Path, path: &[u8]) -> PathBuf {
    studio_formats::disk::below(root, decode_ansi(path))
}

/// Saves the change list `list` of the open extracted folder `archive` (`id`, its place's folder `work`) into the folder:
/// [`super::save::save_with`]'s checks are made; `edits` are its edits in the order a save reads them, `went` the
/// changes a delete leaves nothing of. A refused save writes nothing and keeps every change, with the reason in the
/// list.
pub(super) fn save(
    state: &AppState,
    id: u64,
    archive: Arc<OpenArchive>,
    work: &Path,
    (list, edits): (ChangeList, Vec<Edit>),
    went: &[String],
    before_write: &dyn Fn(&Path),
) -> CommandResult<SaveOutcome> {
    let root = archive.pack.path().to_path_buf();
    // The one folder lock saves, builds and extractions take; only one Save writes the folder at a time.
    let _folder = match FolderLock::take_for(&root, "a save of an extracted folder") {
        Ok(Ok(lock)) => lock,
        Ok(Err(by)) => {
            let message = format!(
                "The folder is being written by {by} right now. Nothing was saved: save again when it is done."
            );
            return refused(id, &archive, work, list, message);
        }
        Err(e) => {
            let message =
                format!("The folder could not be held for the save ({e}). Nothing was saved.");
            return refused(id, &archive, work, list, message);
        }
    };
    // A folder in a linked old server's folder is not written on a live game's PC.
    if let Err(e) = super::server::may_save(state, &root) {
        return refused(id, &archive, work, list, e.message);
    }
    let client = archive.pack.client();
    let planned = match plan(&archive.pack, client.index(), edits) {
        Ok(planned) => planned,
        Err(e) => return refused(id, &archive, work, list, e.message),
    };
    let names = planned
        .changes
        .iter()
        .map(|c| (c.name.as_slice(), c.bytes.is_some()));
    if let Err(e) = refuse_client_files(names.clone())
        .and_then(|()| super::extract::refuse_gained_client(&root, names))
    {
        return refused(id, &archive, work, list, e.message);
    }
    // A view tool reading the folder (an `open` reads its files for up to 30 s) goes first, so the hold
    // never meets a file it reads; a save refused by the checks after the hold has then closed the view needlessly.
    before_write(&root);
    let held = match FolderWrite::hold(&root, planned.changes.clone()) {
        Ok(held) => held,
        Err(e) => return refused(id, &archive, work, list, format!("{e}. Nothing was saved.")),
    };
    if let Err(e) = refuse_changed(client, &held, &planned) {
        return refused(id, &archive, work, list, e.message);
    }
    let (canonical, version) = (archive.canonical.clone(), client.index().version);
    // As a client's save: nothing reads the folder's files through the studio while they are written.
    if !let_go(state, id, archive)? {
        drop(held);
        let archive = state.archive(id)?;
        let message =
            "The folder is being read right now. Nothing was saved: save again in a moment.";
        return refused(id, &archive, work, list, message.to_owned());
    }
    let open = state.open_documents(id, None);
    if !open.is_empty() {
        drop(held);
        let message = format!(
            "Files of this folder were opened while it was being saved ({}): close them before saving, so nothing typed \
             there is lost. Nothing was saved.",
            open.join(", ")
        );
        return again(
            state,
            id,
            (&root, version),
            canonical,
            work,
            list,
            message,
            false,
        );
    }
    let time = crate::server_maps::time_text(SystemTime::now());
    let written = held.write(&Kept {
        project: work,
        time: &time,
    });
    let written = match written {
        Ok(written) => written,
        Err(e) => {
            // Its words say what was not put back, when a file was not; nothing more is claimed.
            let message = format!("{e}. The save stopped: every change stays in the list.");
            return again(
                state,
                id,
                (&root, version),
                canonical,
                work,
                list,
                message,
                false,
            );
        }
    };
    for left in &written.left {
        tracing::warn!("extracted folder: {} could not be removed", left.display());
    }
    let mut message = format!(
        "Saved {} change(s) into the folder: {} file(s) written, {} removed. {} Every file it replaced or removed was \
         kept first in {}: Kept files… lists them.",
        list.changes.len() - went.len(),
        written.files.len(),
        written.deleted.len(),
        read_back_words(written.read_back),
        work.display()
    );
    let missing: Vec<String> = (planned.folders.iter())
        .filter(|f| !make_folder(&root, f))
        .map(|f| decode_ansi(f))
        .collect();
    if !missing.is_empty() {
        message.push_str(&format!(
            " These folders could not be made: {}.",
            missing.join(", ")
        ));
    }
    let mut gone = planned.gone;
    gone.sort_by_key(|f| std::cmp::Reverse(f.iter().filter(|&&b| b == b'\\').count()));
    let mut kept_folders = Vec::new();
    for folder in gone {
        // Only an empty one goes: a file another program put there, or one the folder's list leaves out, stays.
        let at = on_disk(&root, &folder);
        if std::fs::remove_dir(&at).is_err() && at.is_dir() {
            kept_folders.push(decode_ansi(&folder));
        }
    }
    // A folder renamed or deleted that still holds files the list leaves out is named.
    if !kept_folders.is_empty() {
        message.push_str(&format!(
            " These folders stay on the disk, as they still hold files the folder's list leaves out: {}.",
            kept_folders.join(", ")
        ));
    }
    if !went.is_empty() {
        message.push_str(&format!(
            " {} more went with a file or folder this save deleted: {}.",
            went.len(),
            went.join("; ")
        ));
    }
    // Entries are numbered anew: nothing that shows the old numbers stays open.
    state.drop_archive_documents(id);
    again(
        state,
        id,
        (&root, version),
        canonical,
        work,
        list,
        message,
        true,
    )
}

/// What a save says of the files it read again ([`studio_formats::archive::folder_write`]'s check): each was opened
/// again before it took its place and once more in it, and held the saved bytes, or the save had stopped.
fn read_back_words(files: usize) -> String {
    match files {
        0 => "No file needed writing.".to_owned(),
        1 => "The file written was opened again, before it took its place and in it, and holds the saved bytes."
            .to_owned(),
        n => format!(
            "Each of the {n} files written was opened again, before it took its place and in it, and holds the saved \
             bytes."
        ),
    }
}

/// Opens the folder again under `id` after a save that `saved` or wrote nothing, and tells what the list holds now: a
/// saved list is emptied (written before its copies go), a refused one keeps every change with `message` as its reason.
#[allow(clippy::too_many_arguments)]
fn again(
    state: &AppState,
    id: u64,
    (root, version): (&Path, u32),
    canonical: PathBuf,
    work: &Path,
    mut list: ChangeList,
    mut message: String,
    saved: bool,
) -> CommandResult<SaveOutcome> {
    let reopened = reopen(state, id, (root, work), canonical, version).map(|(archive, cut_off)| {
        for c in &cut_off {
            tracing::warn!(
                "extracted folder: a cut-off save was put right as it opened again: {c:?}"
            );
        }
        archive
    });
    if saved {
        let copies: Vec<String> = (list.changes.iter())
            .filter_map(|s| s.change.copy().map(|c| c.file.clone()))
            .collect();
        let pin = reopened
            .as_ref()
            .ok()
            .map(|a| hex::encode(a.pack.client().index_sha256()));
        list = ChangeList {
            index_sha256: pin.unwrap_or_default(),
            next: list.next,
            changes: Vec::new(),
            refused: None,
            saving_from: None,
            found: None,
        };
        match changes::write(work, &list) {
            Ok(()) => changes::remove_copies(work, &copies),
            Err(e) => message.push_str(&format!(
                " The emptied list was not written ({}): when the folder is looked at again, the changes this save made \
                 go from the list.",
                e.message
            )),
        }
    } else {
        list.refused = Some(message.clone());
        changes::write(work, &list)?;
    }
    let (archive, changes) = match reopened {
        Ok(archive) => {
            let list = changes::current(&archive, work).unwrap_or(list);
            let view = changes::view_of(id, &archive, work, &list)?;
            (Some(archive::archive_view(id, root, &archive)), Some(view))
        }
        Err(why) => {
            message.push_str(&format!(
                " The folder did not open again ({why}): open it again."
            ));
            (None, None)
        }
    };
    Ok(SaveOutcome {
        saved,
        message,
        archive,
        changes,
    })
}

/// What Refresh gives: the folder as listed now, and where each file it was asked to follow is in that list now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refreshed {
    pub archive: archive::ArchiveView,
    /// For each place of `follow`, the place of the same file (by its name) now; `None` when it is gone.
    pub follow: Vec<Option<usize>>,
    /// Why the episode asked for was not kept, the folder listed again all the same: the tabs follow
    /// their files whatever the episode.
    pub not_kept: Option<String>,
}

/// Refresh of the open extracted folder `id`: listed again under the same id as it is now, with what another program
/// added, changed or removed (a Refresh). Refused while one of its files is open in the
/// studio, so nothing typed there is lost, and while it is saved. Its change list is found again in the new listing.
/// R-T40-8: with `episode8`, the episode the folder keeps changes to it and the folder is read as that
/// episode's; no file of the folder is written. Refused while the change list holds changes, naming them.
/// A file added or removed moves the files after it to other places, and the studio's tabs name a file by its
/// place: each place of `follow` (the tabs') is answered with its file's place now, found by its name, or `None`.
pub(crate) fn refresh(
    state: &AppState,
    id: u64,
    episode8: Option<bool>,
    follow: &[usize],
) -> CommandResult<Refreshed> {
    let _running = super::hold::running(state, id, super::hold::REFRESHED).map_err(|other| {
        refuse(format!(
            "This folder is being {other} right now: refresh it when that is done."
        ))
    })?;
    let archive = folder_of(state, id)?;
    let open = state.open_documents(id, None);
    if !open.is_empty() {
        return Err(refuse(format!(
            "Files of this folder are open in the studio ({}): close them first, so nothing typed there is lost. The \
             folder was not read again.",
            open.join(", ")
        )));
    }
    let (root, canonical) = (archive.pack.path().to_path_buf(), archive.canonical.clone());
    let names: Vec<Option<Vec<u8>>> = (follow.iter())
        .map(|&at| archive.pack.entry_name_bytes(at).map(<[u8]>::to_vec))
        .collect();
    let mut version = archive.pack.client().index().version;
    let work = changes::work_of(state, &archive)?;
    // The list stays held to the end, so no change is made against the episode being left.
    let _held = match episode8 {
        Some(_) => Some(unchanged(&archive, &work)?),
        None => None,
    };
    if !let_go(state, id, archive)? {
        return Err(refuse(
            "The folder is being read right now: refresh it again in a moment.",
        ));
    }
    // Kept in the place alone; the folder is read again as it was when that cannot be written.
    let mut not_kept = None;
    if let Some(episode8) = episode8 {
        let mut facts = super::folder_facts::read(&work);
        facts.episode8 = Some(episode8);
        facts.episode_from = Some("your answer, changed on the folder's page".to_owned());
        match super::folder_facts::write(&work, &facts) {
            Ok(()) => version = u32::from(episode8),
            Err(e) => not_kept = Some(e.message),
        }
    }
    let (opened, cut_off) =
        reopen(state, id, (&root, &work), canonical, version).map_err(|why| {
            CommandError::new(
                "io",
                format!("The folder did not open again ({why}): open it again from Home."),
            )
        })?;
    let not_kept = not_kept.map(|why| {
        format!("The episode was not changed ({why}): the folder was read again as before.")
    });
    let mut view = archive::archive_view(id, &root, &opened);
    if let Some(facts) = view.client.as_mut() {
        facts.cut_off = cut_off;
    }
    let pack = &opened.pack;
    let now: HashMap<&[u8], usize> = (0..pack.entries().len())
        .filter_map(|at| pack.entry_name_bytes(at).map(|name| (name, at)))
        .collect();
    let follow = (names.iter())
        .map(|name| name.as_deref().and_then(|name| now.get(name).copied()))
        .collect();
    Ok(Refreshed {
        archive: view,
        follow,
        not_kept,
    })
}

/// The change list of the extracted folder `archive`, held, when it holds no change; else refused, naming them.
fn unchanged(archive: &OpenArchive, work: &Path) -> CommandResult<super::hold::Held> {
    let held = super::hold::hold(work)?;
    let list = changes::current(archive, work)?;
    if list.changes.is_empty() {
        return Ok(held);
    }
    let index = archive.pack.client().index();
    let named: Vec<String> = (list.changes.iter())
        .map(|s| changes::describe(index, &s.change).1)
        .collect();
    Err(refuse(format!(
        "The folder has changes that are not saved: {}. Save or undo them first, then change the episode. Nothing was \
         changed.",
        named.join("; ")
    )))
}

/// "Kept files…" of the open extracted folder `id`: what its saves replaced or removed, with `find` in their names.
pub(crate) fn kept(state: &AppState, id: u64, find: &str) -> CommandResult<KeptList> {
    let archive = folder_of(state, id)?;
    let work = changes::work_of(state, &archive)?;
    crate::folder::kept::kept_in(&work, find)
}

/// Puts the kept `file` back into the open extracted folder `id` (`seen`, the index its view shows): a change in its
/// list, which waits for Save as any other. It replaces the file of that name, or is added to its folder.
pub(crate) fn put_back(
    state: &AppState,
    id: u64,
    seen: &str,
    file: &KeptFile,
) -> CommandResult<ClientChanges> {
    let archive = folder_of(state, id)?;
    let work = changes::work_of(state, &archive)?;
    let (from, version) = crate::folder::kept::version(&work, file)?;
    let (path, name) = (
        studio_formats::disk::below(&from, decode_ansi(&version.name)),
        version.name,
    );
    let index = archive.pack.client().index();
    if let Some(entry) = find_file(&index.files(), &name) {
        drop(archive);
        return super::import::replace(state, id, seen, entry, &path);
    }
    let parent = name
        .iter()
        .rposition(|&b| b == b'\\')
        .map_or(&[][..], |at| &name[..at]);
    let folders = folder_paths(index);
    let Some(node) = folders.iter().position(|f| fold(f) == fold(parent)) else {
        return Err(refuse(format!(
            "{}'s folder is not in the folder any more: make it with New folder, then put the file back.",
            file.name
        )));
    };
    drop(archive);
    super::import::import(state, id, seen, node, &[path], &[], None)
}

/// Refresh of the open extracted folder `id`; with `episode8`, read as that episode's from now on; with where the files
/// at the places `follow` are now.
#[tauri::command]
pub async fn legacy_refresh(
    app: AppHandle,
    id: u64,
    episode8: Option<bool>,
    follow: Option<Vec<usize>>,
) -> CommandResult<Refreshed> {
    let follow = follow.unwrap_or_default();
    on_state(&app, move |state| refresh(state, id, episode8, &follow)).await
}

/// "Kept files…" of the open extracted folder `id`.
#[tauri::command]
pub async fn legacy_kept(app: AppHandle, id: u64, find: String) -> CommandResult<KeptList> {
    on_state(&app, move |state| kept(state, id, &find)).await
}

/// Puts the kept `file` back into the open extracted folder `id`, through its change list.
#[tauri::command]
pub async fn legacy_put_back(
    app: AppHandle,
    id: u64,
    seen: String,
    file: KeptFile,
) -> CommandResult<ClientChanges> {
    on_state(&app, move |state| put_back(state, id, &seen, &file)).await
}
