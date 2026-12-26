//! Saving an old client's change list: its edits go into the client through `sah::apply` alone,
//! so only a save's appended bytes, its new index and the index kept from before ever reach a client. The
//! studio lets go of the client's files for the save, then opens it again under the same id with the index it finds.
//!
//! A save holds the list ([`changes::hold`]) and the client's folder (the folder lock builds and
//! extractions take), and is refused while a file of the client is open in the studio.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::archive::client::OpenedClient;
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::{sha256, sha256_file};
use studio_formats::file_name::fold;
use studio_formats::sah::{Edit, Sah};

use super::changes::{
    self, COPIES, Change, ChangeList, ClientChanges, Imported, Staged, refuse, shown,
};
use super::hold;
use crate::commands::archive::{self, ArchiveView};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOutcome {
    pub saved: bool,
    pub message: String,
    /// The client as it is open now; `None` when it did not open again.
    pub archive: Option<ArchiveView>,
    pub changes: Option<ClientChanges>,
}

/// The episode `sah::apply` is given, as the open path knows it: version 1 is Episode 8's layout;
/// a version-0 index is Episode 4's, 5's or 6's, and none of them is guessed.
pub(crate) fn episode_of(index: &Sah) -> Option<u32> {
    (index.version == 1).then_some(8)
}

/// Whether a save of the open client `id` runs now: [`save_with`] claims it from its first check to its end, and lets go
/// of the client while it writes (the game view then says so, not that the client is not open).
pub(crate) fn is_running(state: &AppState, id: u64) -> bool {
    let runs = (state.client_runs.lock()).unwrap_or_else(std::sync::PoisonError::into_inner);
    runs.get(&id).is_some_and(|(what, _)| *what == hold::SAVED)
}

/// [`save_with`] with nothing told before the write: the tests' save.
#[cfg(test)]
pub(crate) fn save(state: &AppState, id: u64, seen: &str, at: &str) -> CommandResult<SaveOutcome> {
    save_with(state, id, seen, at, &|_| ())
}

/// Saves the change list of the open client `id` into it; `seen` is the index the user's view shows, `at` the local
/// date and time that names the index kept beside data.sah. A save refused once it started keeps every change, with the
/// reason in the list. `before_write` is told the client's data.sah just before the write, after every check that
/// refuses a save (the game view stops a view tool that holds it, [`crate::game_view::save_client`]); an
/// extracted folder's root, before its files are held.
pub(crate) fn save_with(
    state: &AppState,
    id: u64,
    seen: &str,
    at: &str,
    before_write: &dyn Fn(&Path),
) -> CommandResult<SaveOutcome> {
    // Refused while the client is rebuilt, before anything is read or written; never queued.
    let _running = hold::running(state, id, hold::SAVED).map_err(|other| {
        refuse(format!(
            "This client is being {other} right now. Nothing was saved, and the change list keeps every change: save \
             it when that is done."
        ))
    })?;
    let archive = changes::client_seen(state, id, seen)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let list = changes::current(&archive, &work)?;
    if list.changes.is_empty() {
        return Err(CommandError::new(
            "invalid_input",
            "There are no changes to save",
        ));
    }
    let client = archive.pack.client();
    let folder = client.is_folder();
    let (sah, pin, episode, saf_len) = (
        archive.pack.path().to_path_buf(),
        *client.index_sha256(),
        episode_of(client.index()),
        client.saf_len(),
    );
    // An encrypted index is saved and opened again with the key it opened with, not the saved keys as they are now.
    let keys = client.index().keys();
    let reuses = client.index().reuses_nonce();
    // I-b: what the save leaves nothing of is named, not counted as saved.
    let went: Vec<String> = super::rebase::went_with_deletes(client.index(), &list.changes)
        .into_iter()
        .map(|c| changes::describe(client.index(), c).1)
        .collect();
    let lost = list.changes.iter().filter(|s| s.lost.is_some()).count();
    let edits = match lost {
        0 => refuse_made_twice(client.index(), &list.changes)
            .and_then(|()| edits(&work, client.index(), &list)),
        lost => Err(CommandError::new(
            "invalid_input",
            format!(
                "{lost} change(s) no longer find their file or folder in {}. Nothing was saved: Undo them first.",
                if folder { "the folder" } else { "data.sah" }
            ),
        )),
    };
    let edits = match (edits, state.open_documents(id, None)) {
        (Ok(edits), open) if open.is_empty() => edits,
        (Ok(_), open) => {
            let message = format!(
                "Files of this client are open in the studio ({}): close them before saving, so nothing typed there is \
                 lost. Nothing was saved.",
                open.join(", ")
            );
            return refused(id, &archive, &work, list, message);
        }
        (Err(e), _) => return refused(id, &archive, &work, list, e.message),
    };
    // No Episode 8 table is left with text files that do not fit it.
    if let Err(e) = super::tables::fit_after_save(state, id, &archive, &list) {
        return refused(id, &archive, &work, list, e.message);
    }
    // An extracted folder's edits are written into the folder.
    if folder {
        return super::extracted::save(
            state,
            id,
            archive,
            &work,
            (list, edits),
            &went,
            before_write,
        );
    }
    // The one folder lock builds and extractions take; none of them writes into the client meanwhile.
    let folder = sah.parent().unwrap_or(Path::new("."));
    let _folder = match FolderLock::take(folder) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            let message = "The client's folder is being written by another studio, a build or an extraction right \
                           now. Nothing was saved: save again when it is done.";
            return refused(id, &archive, &work, list, message.to_owned());
        }
        Err(e) => {
            let message = format!(
                "The client's folder could not be held for the save ({e}). Nothing was saved."
            );
            return refused(id, &archive, &work, list, message);
        }
    };
    // what an earlier save that ended before it finished appended stays in data.saf: this save names it.
    let earlier = list
        .saving_from
        .and_then(|from| saf_len.checked_sub(from))
        .filter(|&n| n > 0);
    let mut list = list;
    let first = list.saving_from.is_none();
    if first {
        list.saving_from = Some(saf_len);
        changes::write(&work, &list)?;
    }
    let canonical = archive.canonical.clone();
    #[cfg(test)]
    BEFORE_LET_GO.with(|hook| hook.borrow().as_ref().map(|hook| hook(state, id)));
    // sah::apply holds data.sah and data.saf alone: the studio lets go of both first.
    if !let_go(state, id, archive)? {
        // nothing was applied, so no bytes appended from here on are this list's own.
        if first {
            list.saving_from = None;
        }
        let message =
            "The client is being read right now. Nothing was saved: save again in a moment.";
        let archive = state.archive(id)?;
        return refused(id, &archive, &work, list, message.to_owned());
    }
    // a document opened after the check above. A table's open looks for its client again under the
    // tables' lock, so with the client let go it is either here now or refused; nothing is applied, the client opens
    // again and the document keeps its edits. (Checked after, not under, the let-go: an open takes the archives' lock
    // inside the tables' one.)
    let open = state.open_documents(id, None);
    if !open.is_empty() {
        if first {
            list.saving_from = None;
        }
        let message = format!(
            "Files of this client were opened while it was being saved ({}): close them before saving, so nothing \
             typed there is lost. Nothing was saved.",
            open.join(", ")
        );
        return match reopen(state, id, &sah, canonical, &keys) {
            Ok(archive) => refused(id, &archive, &work, list, message),
            Err(why) => {
                list.refused = Some(message.clone());
                changes::write(&work, &list)?;
                Ok(SaveOutcome {
                    saved: false,
                    message: format!(
                        "{message} The client did not open again ({why}): open it again."
                    ),
                    archive: None,
                    changes: None,
                })
            }
        };
    }
    // only a save that goes on to write closes what holds the client; the refusals above leave it.
    before_write(&sah);
    let applied = studio_formats::sah::apply_with_keys(&sah, episode, &pin, at, &edits, &keys);
    #[cfg(test)]
    let applied =
        match AFTER_APPLY.with(|hook| hook.borrow().as_ref().is_some_and(|hook| hook(state, id))) {
            true => applied.and_then(|_| {
                Err(studio_formats::FormatError::Invalid(
                    "came back as an error".into(),
                ))
            }),
            false => applied,
        };
    drop(edits);
    // Data.sah is read again before the kept list is trusted, as a save that took effect can come
    // back as an error.
    let now = std::fs::read(&sah).ok().map(|bytes| sha256(&bytes));
    // entries are numbered anew whenever data.sah changed: nothing that shows the old numbers stays open. Dropped
    // before the client opens again, so no document opened on the new numbers goes with them.
    if now != Some(pin) {
        state.drop_archive_documents(id);
        // A table read before the save opens again on the new numbers.
        state.bump_change_generation();
        // The saves of maps Undo could step back over were steps of the list this save wrote into the client.
        super::map_edit::steps::forget(&canonical);
    }
    let reopened = reopen(state, id, &sah, canonical, &keys);
    // The engine's warnings of the index it wrote (a key-exposing recipe saved with key writes allowed): told, never
    // refused.
    let warnings = applied
        .as_ref()
        .map(|s| s.warnings.clone())
        .unwrap_or_default();
    let (saved, mut message, list) = match applied {
        Ok(saved) => saved_list(&work, list, now, &saved, earlier, &went),
        Err(e) => {
            // data.sah and data.saf as they were, so nothing of this save is in the client.
            let saf_now = std::fs::metadata(studio_formats::disk::with_extension(&sah, "saf"))
                .map(|m| m.len());
            if first && now == Some(pin) && saf_now.ok() == Some(saf_len) {
                list.saving_from = None;
            }
            let mut message = CommandError::from(e).message;
            message.push_str(match now {
                Some(now) if now == pin => "",
                Some(_) => {
                    " data.sah is not the index the list was made against any more: the list is found again in it, \
                     and what it holds already goes from the list."
                }
                None => {
                    " data.sah could not be read again, so the studio cannot tell whether the save took effect: the \
                     list keeps every change. Open the client again to look."
                }
            });
            list.refused = Some(message.clone());
            // a reason the list cannot keep is said, with what the list on the disk holds.
            if let Err(e) = changes::write(&work, &list) {
                message.push_str(&format!(
                    " This reason was not written into the change list ({}): the list on the disk keeps every change, \
                     as it was before this save.",
                    e.message
                ));
            }
            (false, message, list)
        }
    };
    // Saved with the nonce it had (the game reads only that one), and the user told.
    if saved && reuses {
        message.push(' ');
        message.push_str(NONCE_REUSE);
    }
    for warning in warnings.iter().filter(|_| saved) {
        message.push_str(&format!(" Warning: {warning}."));
    }
    let (archive, changes) = match reopened {
        Ok(archive) => {
            let list = changes::current(&archive, &work).unwrap_or(list);
            let view = changes::view_of(id, &archive, &work, &list)?;
            (Some(archive::archive_view(id, &sah, &archive)), Some(view))
        }
        Err(why) => {
            message.push_str(&format!(
                " The client did not open again ({why}): open it again."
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

/// m17's test seam: run once `sah::apply` answered, on the saving thread; `true` makes a save that took effect come back
/// as an error.
#[cfg(test)]
pub(super) type AfterApply = Box<dyn Fn(&AppState, u64) -> bool>;

/// The test seam: run after the open-documents check, just before the client is let go.
#[cfg(test)]
pub(crate) type BeforeLetGo = Box<dyn Fn(&AppState, u64)>;

#[cfg(test)]
thread_local! {
    pub(super) static AFTER_APPLY: std::cell::RefCell<Option<AfterApply>> = const { std::cell::RefCell::new(None) };
    pub(crate) static BEFORE_LET_GO: std::cell::RefCell<Option<BeforeLetGo>> = const { std::cell::RefCell::new(None) };
}

/// Said where an index whose recipe writes the same nonce or IV with every save ([`Sah::reuses_nonce`]) is shown or
/// saved: the save keeps that nonce, as the client reads only that one.
pub(crate) const NONCE_REUSE: &str = "This format reuses its nonce, which weakens its encryption.";

/// A save that took effect: the list emptied (written before its copies go, so a kept list never names a copy that is
/// gone), and the words. `earlier` is what an ended save left in data.saf; `went`, the changes it left nothing
/// of (I-b).
fn saved_list(
    work: &Path,
    list: ChangeList,
    now: Option<[u8; 32]>,
    saved: &studio_formats::sah::Saved,
    earlier: Option<u64>,
    went: &[String],
) -> (bool, String, ChangeList) {
    let copies: Vec<String> = (list.changes.iter())
        .filter_map(|s| s.change.copy().map(|c| c.file.clone()))
        .collect();
    let empty = ChangeList {
        index_sha256: now.map(hex::encode).unwrap_or_default(),
        next: list.next,
        changes: Vec::new(),
        refused: None,
        saving_from: None,
        found: None,
    };
    let mut message = format!(
        "Saved {} change(s): {} bytes appended to data.saf; the index from before is kept as {}.",
        list.changes.len() - went.len(),
        saved.appended,
        saved.kept.file_name().unwrap_or_default().to_string_lossy()
    );
    if !went.is_empty() {
        message.push_str(&format!(
            " {} more went with a file or folder this save deleted, so nothing of them is in the client: {}.",
            went.len(),
            went.join("; ")
        ));
    }
    if let Some(bytes) = earlier {
        message.push_str(&format!(
            " data.saf still holds the {bytes} bytes an earlier save that ended before it finished appended: the game \
             does not read them."
        ));
    }
    match changes::write(work, &empty) {
        Ok(()) => changes::remove_copies(work, &copies),
        Err(e) => message.push_str(&format!(
            " The emptied list was not written ({}): when the client is looked at again, the changes this save made \
             go from the list.",
            e.message
        )),
    }
    (true, message, empty)
}

/// A save refused before anything was written: the list keeps every change, with `message` as its reason.
pub(super) fn refused(
    id: u64,
    archive: &OpenArchive,
    work: &Path,
    mut list: ChangeList,
    message: String,
) -> CommandResult<SaveOutcome> {
    list.refused = Some(message.clone());
    changes::write(work, &list)?;
    Ok(SaveOutcome {
        saved: false,
        message,
        archive: Some(archive::archive_view(id, archive.pack.path(), archive)),
        changes: Some(changes::view_of(id, archive, work, &list)?),
    })
}

/// Takes the open client `id` out of the open archives, closing its files; `false` (and it stays open) while another
/// command still reads it.
pub(super) fn let_go(state: &AppState, id: u64, archive: Arc<OpenArchive>) -> CommandResult<bool> {
    let mut archives = state
        .archives
        .write()
        .map_err(|_| CommandError::new("internal", "archive lock poisoned"))?;
    drop(archive);
    let Some(held) = archives.remove(&id) else {
        return Ok(false);
    };
    match Arc::try_unwrap(held) {
        Ok(owned) => {
            drop(owned);
            Ok(true)
        }
        Err(held) => {
            archives.insert(id, held);
            Ok(false)
        }
    }
}

/// Opens the client `sah` again as `id`, with the index it has now.
fn reopen(
    state: &AppState,
    id: u64,
    sah: &Path,
    canonical: PathBuf,
    keys: &[studio_formats::sah::SahKey],
) -> Result<Arc<OpenArchive>, String> {
    let pack = ClientArchive::from_sah_with_keys(sah, super::build_pin::is_at, keys)
        .map_err(|e| e.to_string())?;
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
    Ok(opened)
}

/// What a save that ended before it finished leaves beside the client `sah`, named: a `data.sah.new`,
/// kept indexes equal to data.sah now, and bytes of data.saf past its length when the list's save started
/// (`saving_from`).
// The bytes are measured from the save's start, not from the end of what data.sah names: three of the four samples
// (EP4, EP5, EP8) have one byte of data.saf past every file and free-list record as they came.
pub(crate) fn leftovers(
    sah: &Path,
    client: &OpenedClient,
    saving_from: Option<u64>,
) -> Vec<String> {
    let mut out = Vec::new();
    // An extracted folder has no data.sah or data.saf a save leaves anything beside.
    if client.is_folder() {
        return out;
    }
    let name = sah
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let new = sah.with_file_name(format!("{name}.new"));
    if new.exists() {
        out.push(format!(
            "{} is left from a save that ended before it finished: it is not the client's index, and may be deleted.",
            new.display()
        ));
    }
    let kept = kept_equal(sah, &name, client.index_sha256());
    if !kept.is_empty() {
        let copies = if kept.len() == 1 { "copy" } else { "copies" };
        out.push(format!(
            "{} kept {copies} of data.sah ({}) equal data.sah now: a save ended after keeping it and changed nothing. \
             It may be deleted.",
            kept.len(),
            kept.join(", ")
        ));
    }
    if let Some(past) = saving_from
        .and_then(|from| client.saf_len().checked_sub(from))
        .filter(|&n| n > 0)
    {
        out.push(format!(
            "data.saf has {past} bytes past where it ended when this list's save started: a save that ended before it \
             finished appended them. The game does not read them."
        ));
    }
    out
}

/// The SHA-256 of a kept index, by its path, length and time: a view hashes each one once.
type Hashed = HashMap<PathBuf, (u64, Option<SystemTime>, [u8; 32])>;
static HASHED: Mutex<Option<Hashed>> = Mutex::new(None);

fn hashed(path: &Path, meta: &std::fs::Metadata) -> Option<[u8; 32]> {
    let key = (meta.len(), meta.modified().ok());
    let mut cache = HASHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let cache = cache.get_or_insert_with(HashMap::new);
    match cache.get(path) {
        Some(&(len, time, sha)) if (len, time) == key => Some(sha),
        _ => {
            let sha = sha256_file(path).ok()?;
            cache.insert(path.to_path_buf(), (key.0, key.1, sha));
            Some(sha)
        }
    }
}

/// The `<name>.before-…` files beside `sah` with the bytes of the index whose SHA-256 is `pin`.
fn kept_equal(sah: &Path, name: &str, pin: &[u8; 32]) -> Vec<String> {
    let (Some(folder), Ok(len)) = (sah.parent(), std::fs::metadata(sah).map(|m| m.len())) else {
        return Vec::new();
    };
    let prefix = format!("{name}.before-").to_lowercase();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_lowercase()
                .starts_with(&prefix)
        })
        .filter(|e| {
            e.metadata()
                .is_ok_and(|m| m.is_file() && m.len() == len && hashed(&e.path(), &m) == Some(*pin))
        })
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// Refuses two changes of the list that make one path, naming both: an Undo of a delete can bring back a change whose
/// name another has taken since.
fn refuse_made_twice(index: &Sah, list: &[Staged]) -> CommandResult<()> {
    let mut made: HashMap<Vec<u8>, &Change> = HashMap::new();
    let went = super::rebase::went_with_deletes(index, list);
    for change in list.iter().map(|s| &s.change) {
        let Some(path) = changes::made_by(change).filter(|_| !went.contains(&change)) else {
            continue;
        };
        if let Some(first) = made.insert(fold(&path), change) {
            let words = |c| changes::describe(index, c).1;
            return Err(refuse(format!(
                "Two changes make {}: {} / {}. Nothing was saved: undo one of the two, then save again.",
                shown(index, &path),
                words(first),
                words(change)
            )));
        }
    }
    Ok(())
}

/// The edits of `list` in the order `sah::apply` reads them: first those naming entries (numbers of the index the list
/// was made against), then new folders and files (paths of that index), then folder renames and deletes, the deepest
/// first, so every path is still the index's when its edit runs. The new files' bytes are bounded before
/// any is read, and each copy is checked against what was imported.
fn edits(work: &Path, index: &Sah, list: &ChangeList) -> CommandResult<Vec<Edit>> {
    let copies = || list.changes.iter().filter_map(|s| s.change.copy());
    if super::import::too_much(copies().map(|c| c.size)) {
        let bytes: u64 = copies().map(|c| c.size).sum();
        return Err(refuse(format!(
            "The new files of this save come to {bytes} bytes: more than 2 GiB is not held at once. Nothing was \
             saved: undo some imports, save, then import them again."
        )));
    }
    let bytes = |path: &[u8], copy: &Imported| -> CommandResult<Vec<u8>> {
        let file = work.join(COPIES).join(&copy.file);
        let bytes = std::fs::read(&file)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", file.display())))?;
        if bytes.len() as u64 != copy.size || hex::encode(sha256(&bytes)) != copy.sha256 {
            return Err(refuse(format!(
                "The studio's copy of {} ({}) is not as it was imported. Nothing was saved: undo that change and \
                 import the file again.",
                shown(index, path),
                file.display()
            )));
        }
        Ok(bytes)
    };
    let rank = |change: &Change| match change {
        Change::Replace { .. } | Change::RenameFile { .. } | Change::DeleteFile { .. } => (0, 0),
        Change::CreateFolder { .. } | Change::Add { .. } => (1, 0),
        Change::RenameFolder { path, .. } | Change::DeleteFolder { path, .. } => {
            (2, usize::MAX - path.iter().filter(|&&b| b == b'\\').count())
        }
    };
    // A folder renamed and deleted in the list is deleted by its path in the index.
    let deleted = |path: &[u8]| {
        (list.changes.iter()).any(
            |s| matches!(&s.change, Change::DeleteFolder { path: p, .. } if fold(p) == fold(path)),
        )
    };
    // A file renamed and deleted is only deleted: another change may make its new name, staged before the delete.
    let goes = |file: usize| {
        (list.changes.iter())
            .any(|s| matches!(s.change, Change::DeleteFile { entry, .. } if entry == file))
    };
    let mut ordered: Vec<&Change> = (list.changes.iter())
        .map(|s| &s.change)
        .filter(|c| !matches!(c, Change::RenameFile { entry, .. } if goes(*entry)))
        .filter(|c| !matches!(c, Change::RenameFolder { path, .. } if deleted(path)))
        .collect();
    ordered.sort_by_key(|c| rank(c));
    ordered
        .into_iter()
        .map(|change| {
            Ok(match change.clone() {
                Change::Add { path, copy } => Edit::Add {
                    bytes: bytes(&path, &copy)?,
                    path,
                },
                Change::Replace {
                    entry, path, copy, ..
                } => Edit::Replace {
                    entry,
                    bytes: bytes(&path, &copy)?,
                },
                Change::RenameFile { entry, name, .. } => Edit::RenameFile { entry, name },
                Change::RenameFolder { path, name, .. } => Edit::RenameFolder { path, name },
                Change::DeleteFile { entry, .. } => Edit::DeleteFile { entry },
                Change::DeleteFolder { path, .. } => Edit::DeleteFolder { path },
                Change::CreateFolder { path } => Edit::CreateFolder { path },
            })
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod nonce_tests {
    use studio_formats::sah::encryption::doc::RecipeDoc;

    fn recipe(layers: serde_json::Value) -> RecipeDoc {
        let doc: RecipeDoc = serde_json::from_value(
            serde_json::json!({"format": "sah-recipe", "version": 1, "layers": layers}),
        )
        .unwrap();
        doc.check().unwrap();
        doc
    }

    fn gcm(iv: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "kind": "cipher",
            "recipe": {"mode": "gcm", "kdf": {"kind": "raw"}, "header": 64, "iv": iv, "tag": {"at": 28}}
        })
    }

    /// The engine's query, which the save and the protection note ask: a zero or key-made nonce is told, also in a
    /// group; one stored anew in the file, or no cipher at all, is not.
    #[test]
    fn a_fixed_nonce_is_told_and_a_stored_one_is_not() {
        let zero = gcm(serde_json::json!({"kind": "zero"}));
        assert!(recipe(serde_json::json!([zero.clone()])).reuses_nonce());
        assert!(
            recipe(serde_json::json!([gcm(
                serde_json::json!({"kind": "fromKey"})
            )]))
            .reuses_nonce()
        );
        assert!(recipe(serde_json::json!([{"kind": "group", "layers": [zero]}])).reuses_nonce());
        assert!(
            !recipe(serde_json::json!([gcm(
                serde_json::json!({"kind": "at", "pos": {"at": 16}})
            )]))
            .reuses_nonce()
        );
        assert!(!recipe(serde_json::json!([{"kind": "reverse"}])).reuses_nonce());
        assert!(super::NONCE_REUSE.contains("reuses its nonce"));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod key_writes_tests {
    use studio_formats::sah::Sah;
    use studio_formats::sah::encryption::doc::{Context, KEY_WRITES, KEY_WRITES_SAVED, Kept};
    use zeroize::Zeroizing;

    use crate::prefs::{Prefs, SahRecipeEntry};

    /// A library entry for a bytewise xor keyed by its `key` role, bound to `key`, its key writes as given.
    fn entry(key: &std::path::Path, key_writes: bool) -> SahRecipeEntry {
        serde_json::from_value(serde_json::json!({
            "doc": {"format": "sah-recipe", "version": 1, "layers": [{"kind": "bytewise", "scheme": {"kind": "xor"}}]},
            "roles": {"key": key},
            "keyWrites": key_writes,
        }))
        .unwrap()
    }

    /// A key-exposing recipe opens read only with the engine's reason until the key writes, set in the
    /// preferences, reach its key; then it saves, and its seal warns.
    #[test]
    fn a_key_exposing_recipe_saves_only_with_key_writes_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        // A throwaway key, made here.
        let key: Vec<u8> = b"0123456789abcdef".to_vec();
        let key_file = dir.path().join("test.key");
        std::fs::write(&key_file, &key).unwrap();
        let plain = Sah {
            version: 0,
            reserved: [0; 40],
            root: studio_formats::sah::Folder {
                name: Vec::new(),
                files: Vec::new(),
                folders: Vec::new(),
            },
            tail: vec![0; 8],
            keyed: None,
            protection: None,
        }
        .to_bytes()
        .unwrap();
        let on = entry(&key_file, true);
        let roles = vec![("key".to_string(), Zeroizing::new(key))];
        let ctx = Context::new(&roles, "data.sah").with_key_writes(true);
        let file = on.doc.encrypt(&plain, &ctx, &[Kept::None]).unwrap();

        let open = |e: SahRecipeEntry| {
            let prefs = Prefs {
                sah_recipes: vec![e],
                ..Prefs::default()
            };
            Sah::parse_with_keys(&file, &crate::commands::prefs::keys_of(&prefs)).unwrap()
        };
        let off = open(entry(&key_file, false));
        assert!(off.read_only_reason().unwrap().contains(KEY_WRITES));
        assert!(off.to_bytes_noting().is_err());
        let on = open(on);
        assert_eq!(on.read_only_reason(), None);
        let (bytes, warnings) = on.to_bytes_noting().unwrap();
        assert_eq!(bytes, file);
        assert_eq!(warnings, vec![KEY_WRITES_SAVED.to_string()]);
        // A plain index has none.
        assert!(
            Sah::parse(&plain)
                .unwrap()
                .to_bytes_noting()
                .unwrap()
                .1
                .is_empty()
        );
    }

    /// The save of a client opened with a key-exposing recipe, key writes on, says so in its message.
    #[test]
    fn a_save_with_key_writes_on_carries_the_engine_s_warning() {
        let dir = tempfile::tempdir().unwrap();
        let state = super::super::tests::state(&dir.path().join("profile"));
        let sah = super::super::tests::client(&dir.path().join("EP4"), false);
        // A throwaway key, made here.
        let key: Vec<u8> = b"fedcba9876543210".to_vec();
        let key_file = dir.path().join("test.key");
        std::fs::write(&key_file, &key).unwrap();
        let on = entry(&key_file, true);
        let roles = vec![("key".to_string(), Zeroizing::new(key))];
        let ctx = Context::new(&roles, "data.sah").with_key_writes(true);
        let plain = std::fs::read(&sah).unwrap();
        std::fs::write(&sah, on.doc.encrypt(&plain, &ctx, &[Kept::None]).unwrap()).unwrap();
        let prefs = Prefs {
            sah_recipes: vec![on],
            ..Prefs::default()
        };
        // Opened as the studio's open would with these preferences: the open finds it already held.
        let canonical = crate::commands::archive::canonical(&sah);
        let keys = crate::commands::prefs::keys_of(&prefs);
        super::reopen(&state, 1, &sah, canonical, &keys).unwrap();
        let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
        assert_eq!(id, 1);
        let seen = super::super::changes_tests::seen(&state, id);
        super::changes::rename(
            &state,
            id,
            &seen,
            super::changes::Target::File(0),
            "readme2.txt",
        )
        .unwrap();
        let seen = super::super::changes_tests::seen(&state, id);
        let out = super::save(&state, id, &seen, super::super::changes_tests::AT).unwrap();
        assert!(out.saved, "{}", out.message);
        assert!(out.message.contains(KEY_WRITES_SAVED), "{}", out.message);
    }
}
