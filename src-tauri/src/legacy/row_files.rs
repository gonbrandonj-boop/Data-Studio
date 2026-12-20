//! A row's files renamed with the row. A row of an old client's `.MLT` or `.ITM` names its mesh
//! and texture by their places in the file's name lists, a `.MON` record its parts' files and its clips itself
//! ([`uses`]); the files get their new names and the list its new names as one change of the client's change list (a
//! group): one Undo takes all back, and a refused change changes nothing. Every row of the list naming the file
//! follows the new name, by any place of its name list (a name in another case is the same file to Windows). A file
//! another list or set still names by the old name is renamed only once the user says so, after the dialog names them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::crypto::sha256;
use studio_formats::file_name::{basename, decode_ansi, encode_ansi};
use studio_formats::legacy::looks::in_client;
use studio_formats::legacy::uses::{self, Kind, Named};
use studio_formats::tables::session::FieldEdit;
use studio_formats::tables::{Step, raw_file};
use tauri::AppHandle;

use super::ani6;
use super::changes::{self, Change, ChangeList, ClientChanges, Imported, ListStep, Staged, Which};
use super::convert::{Users, mask_words, users_of, words};
use super::hold::part_of;
use super::rebase::refuse_deleted;
use super::route::bytes_now;
use crate::commands::legacy_models::find;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};
use crate::undo_group::group_of;

fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// A file a row names, and what else names it: other lists' rows and sets. This list's rows naming it follow a rename.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowFile {
    pub named: Named,
    /// Whether the client has the file: one it lacks is not renamed.
    pub held: bool,
    /// Its entry when it has.
    #[serde(skip)]
    pub entry: Option<usize>,
    /// The rows of this list naming the file, which follow the new name.
    pub follow: Vec<usize>,
    /// Where this list holds the file's name: each takes the new name.
    #[serde(skip)]
    pub places: Vec<Vec<Step>>,
    pub others: Vec<Users>,
    /// The colour mask the client has beside a body part's texture: renamed with it.
    pub mask: Option<Mask>,
}

/// The colour mask of a texture ([`uses::mask_of`]), by its path in the client.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mask {
    pub path: String,
    #[serde(skip)]
    pub entry: usize,
    /// The rows that find it by another texture's name, or name it themselves: they do not follow.
    pub others: Vec<Users>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowFiles {
    pub table: String,
    pub files: Vec<RowFile>,
}

/// The old client's table `table_id`: its client, its entry and its path; refused for any other than a `.MLT`, `.ITM` or
/// `.MON` of an old client read through the built-in layout.
fn character_list(state: &AppState, table_id: u64) -> CommandResult<(u64, usize, String)> {
    with_doc(state, table_id, |doc| {
        let schema = doc.session.rules.map_or("", |r| r.schema_id);
        match super::changes_table::client_table(state, doc) {
            Some((id, entry)) if matches!(schema, "MLT_" | "ITM_" | "MON_") => {
                Ok((id, entry, in_client(&doc.title).to_owned()))
            }
            _ => Err(refuse(
                "Only a row of an old client's .MLT, .ITM or .MON names files that are renamed with it",
            )),
        }
    })
}

/// The files row `row` of the table `table_id` names.
#[tauri::command]
pub async fn legacy_row_files(
    app: AppHandle,
    table_id: u64,
    row: usize,
) -> CommandResult<RowFiles> {
    on_state(&app, move |state| row_files(state, table_id, row)).await
}

/// [`legacy_row_files`] on the app state.
pub(crate) fn row_files(state: &AppState, table_id: u64, row: usize) -> CommandResult<RowFiles> {
    let (id, _, table) = character_list(state, table_id)?;
    let archive = state.archive(id)?;
    let named = with_doc(state, table_id, |doc| {
        Ok(uses::of_row(
            &table,
            &doc.session.doc.schema,
            &doc.session.doc.root,
            row,
        )?)
    })?;
    let work = changes::work_of(state, &archive)?;
    let renamed = {
        let _held = changes::hold(&work)?;
        changes::current(&archive, &work)?.changes
    };
    let (mut files, mut read) = (Vec::new(), Default::default());
    for named in named {
        let entry = entry_of(&archive.pack, &renamed, &named.path);
        let mut others = users_of(state, &archive, id, &named.path, &mut read)?;
        // This list's rows follow, by whichever place of the name list they name the file; other files do not.
        let own = |u: &Users| !u.sets && !u.mask && u.file.eq_ignore_ascii_case(&table);
        let rows: Vec<(usize, usize)> = (others.iter().filter(|u| own(u)))
            .flat_map(|u| u.rows.iter().copied())
            .chain([(row, named.at)])
            .collect();
        others.retain(|u| !own(u));
        let mut follow: Vec<usize> = rows.iter().map(|(r, _)| *r).collect();
        follow.sort_unstable();
        follow.dedup();
        let mut places: Vec<Vec<Step>> = Vec::new();
        for (r, at) in rows {
            let place = uses::name_path(&table, named.kind, r, at);
            if !places.contains(&place) {
                places.push(place);
            }
        }
        // Only Episode 8's game has colour masks (ps0032 0x51f6b4), for the textures of an `.MLT`.
        let masked = named.kind == Kind::Texture
            && table.to_ascii_lowercase().ends_with(".mlt")
            && ani6::episode8(&archive);
        let mask = masked.then(|| uses::mask_of(&named.path)).flatten();
        let deleted = |at: usize| {
            (renamed.iter())
                .any(|s| matches!(&s.change, Change::DeleteFile { entry, .. } if *entry == at))
        };
        let mask = mask.and_then(|path| {
            let entry = entry_of(&archive.pack, &renamed, &path).filter(|at| !deleted(*at))?;
            Some((path, entry))
        });
        let mask = match mask {
            Some((path, entry)) => {
                let mut users = users_of(state, &archive, id, &path, &mut read)?;
                // This list's rows that follow the new name keep the mask; any other row loses it, one that keeps the old name
                // too.
                for user in &mut users {
                    if user.mask && user.file.eq_ignore_ascii_case(&table) {
                        user.rows.retain(|(r, _)| !follow.contains(r));
                        user.words = mask_words(&user.file, &user.rows);
                    }
                }
                users.retain(|u| !u.rows.is_empty());
                Some(Mask {
                    path,
                    entry,
                    others: users,
                })
            }
            None => None,
        };
        files.push(RowFile {
            named,
            held: entry.is_some(),
            entry,
            follow,
            places,
            others,
            mask,
        });
    }
    Ok(RowFiles { table, files })
}

/// [`entry_of`] with the change list as it is now; one that does not read renames nothing.
pub(crate) fn entry_now(state: &AppState, archive: &OpenArchive, path: &str) -> Option<usize> {
    let list = change_list(state, archive);
    let staged = list.as_ref().map_or(&[][..], |l| &l.changes);
    entry_of(&archive.pack, staged, path)
}

/// The client's change list as it is now, the same `Arc` until its file or the client's index changes: what is
/// read from the client is the same while it is; `None` when there is none to read.
pub(crate) fn change_list(state: &AppState, archive: &OpenArchive) -> Option<Arc<ChangeList>> {
    changes::work_of(state, archive)
        .and_then(|w| list_now(archive, &w))
        .ok()
}

/// A list read, with its file's time and size (`None`: there was no file) and the client's index then.
type Kept = ((Option<(SystemTime, u64)>, [u8; 32]), Arc<ChangeList>);

/// By work folder: a model asks for its files at every frame of a clip, and the list can be long.
static KEPT: LazyLock<Mutex<HashMap<PathBuf, Kept>>> = LazyLock::new(Mutex::default);

/// [`changes::looked_at`], read again only once the list's file (made, changed or gone) or the client's index is
/// another. No file is kept too: a row asks for hundreds of files, and reading "none" each time cost milliseconds each.
pub(super) fn list_now(archive: &OpenArchive, work: &Path) -> CommandResult<Arc<ChangeList>> {
    let stamp = (changes::stamp(work), *archive.pack.client().index_sha256());
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, list)) = kept().get(work)
        && *at == stamp
    {
        return Ok(list.clone());
    }
    let list = Arc::new(changes::looked_at(archive, work)?);
    kept().insert(work.to_owned(), (stamp, list.clone()));
    Ok(list)
}

/// Lets go of the list kept for `work`, which is written: two writes can have one time and size.
pub(super) fn forget_list(work: &Path) {
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    kept.remove(work);
}

/// The entry of the file the client has at `path` once its change list is saved: a file renamed there is found by its new
/// name, and by its old one, which a row can still name.
fn entry_of(pack: &ClientArchive, staged: &[Staged], path: &str) -> Option<usize> {
    let wanted = encode_ansi(path)?;
    renamed_to(staged, &wanted).or_else(|| find(pack, &wanted))
}

/// The entry of the file `staged` renames to `wanted` (its path as the game reads it, any case).
fn renamed_to(staged: &[Staged], wanted: &[u8]) -> Option<usize> {
    staged
        .iter()
        .filter(|s| s.lost.is_none())
        .find_map(|s| match &s.change {
            Change::RenameFile {
                entry, path, name, ..
            } => {
                let now = changes::join(changes::parent(path), name);
                in_client(&decode_ansi(&now))
                    .eq_ignore_ascii_case(&decode_ansi(wanted))
                    .then_some(*entry)
            }
            _ => None,
        })
}

/// The entry of the file the client's change list, as it is now, renames to `path`; `None` when it renames none to
/// it, or does not read. The half of [`entry_now`] that the client's own names do not answer.
pub(crate) fn renamed_now(state: &AppState, archive: &OpenArchive, path: &[u8]) -> Option<usize> {
    renamed_to(&change_list(state, archive)?.changes, path)
}

/// What a rename asks or did: `asked`, the words of the rows and sets that would still name an old file (nothing was
/// changed; the same call with `confirm` renames); else the client's change list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowRenamed {
    pub asked: Option<String>,
    pub changes: Option<ClientChanges>,
}

/// Renames files of row `row` (`names`: each file's path in the client and its new name) with the list's names, as one
/// change of the client's change list; `seen`, the index the user's view shows. Without `confirm`, a file another row or
/// set names too is asked about first.
#[tauri::command]
pub async fn legacy_rename_row_files(
    app: AppHandle,
    table_id: u64,
    row: usize,
    seen: String,
    names: Vec<(String, String)>,
    confirm: bool,
) -> CommandResult<RowRenamed> {
    on_state(&app, move |state| {
        rename_row_files(state, table_id, row, &seen, &names, confirm)
    })
    .await
}

/// [`legacy_rename_row_files`] on the app state. Refused, nothing changes: not the list, not the table.
pub(crate) fn rename_row_files(
    state: &AppState,
    table_id: u64,
    row: usize,
    seen: &str,
    names: &[(String, String)],
    confirm: bool,
) -> CommandResult<RowRenamed> {
    let files = row_files(state, table_id, row)?;
    let mut wanted: Vec<(RowFile, String)> = Vec::new();
    for (path, name) in names {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let Some(file) = files.files.iter().find(|f| f.named.path == *path) else {
            return Err(refuse(format!(
                "Row {row} does not name {path} any more: open the rename again"
            )));
        };
        if name == file.named.name {
            continue;
        }
        if !file.held {
            return Err(refuse(format!(
                "{path} is not in this client: there is no file to rename. Change the name in the table instead."
            )));
        }
        changes::name_bytes(name)?;
        if file.named.kind == Kind::Clip && name.eq_ignore_ascii_case(uses::NO_CLIP) {
            return Err(refuse(format!(
                "{name} is the game's word for no clip: choose another name"
            )));
        }
        wanted.push((file.clone(), name.to_owned()));
    }
    if wanted.is_empty() {
        return Err(refuse("Type a new name for a file: nothing was changed"));
    }
    if let (false, Some(asked)) = (confirm, question(row, &wanted)) {
        return Ok(RowRenamed {
            asked: Some(asked),
            changes: None,
        });
    }
    // A mask goes by the texture's new name; the same name, or one too short to have a mask, leaves it as it is.
    let masks: Vec<(RowFile, String)> = (wanted.iter())
        .filter_map(|(file, name)| {
            let mask = file.mask.as_ref()?;
            let new =
                uses::mask_of(name).filter(|new| !mask.path.ends_with(&format!("\\{new}")))?;
            let mut file = file.clone();
            (file.entry, file.places) = (Some(mask.entry), Vec::new());
            file.named.path.clone_from(&mask.path);
            Some((file, new))
        })
        .collect();
    wanted.extend(masks);
    stage(state, table_id, seen, &wanted).map(|changes| RowRenamed {
        asked: None,
        changes: Some(changes),
    })
}

/// What else names the files of `wanted`: the list's other rows, which follow, and other lists, which do not.
fn question(row: usize, wanted: &[(RowFile, String)]) -> Option<String> {
    let mut out = Vec::new();
    for (file, _) in wanted {
        let rows: Vec<(usize, usize)> = (file.follow.iter().filter(|r| **r != row))
            .map(|r| (*r, 0))
            .collect();
        if !rows.is_empty() {
            out.push(format!(
                "{} is also named by {} of this list: they follow the new name.",
                file.named.path,
                words("", &rows, false).trim_start()
            ));
        }
    }
    for mask in wanted.iter().filter_map(|(f, _)| f.mask.as_ref()) {
        let words: Vec<&str> = mask.others.iter().map(|u| u.words.as_str()).collect();
        if !words.is_empty() {
            out.push(format!(
                "The colour mask {} is renamed with its texture, and is also used by {}: there the game finds no mask then.",
                mask.path,
                words.join("; ")
            ));
        }
    }
    // A list with no rows was not looked at: its words say why.
    let users = |looked: bool| {
        (wanted.iter()).filter_map(move |(f, _)| {
            let words: Vec<&str> = (f.others.iter())
                .filter(|u| u.rows.is_empty() != looked)
                .map(|u| u.words.as_str())
                .collect();
            (!words.is_empty()).then(|| (&f.named.path, words.join("; ")))
        })
    };
    let others: Vec<String> = users(true)
        .map(|(path, words)| format!("{path} is also named by {words}"))
        .collect();
    if !others.is_empty() {
        out.push(format!(
            "{}. Renamed, those keep the old name, which then names no file: the game draws nothing there.",
            others.join(". ")
        ));
    }
    let mut unread: Vec<String> = users(false).map(|(_, words)| words).collect();
    unread.sort();
    unread.dedup();
    if !unread.is_empty() {
        out.push(format!("{}.", unread.join("; ")));
    }
    (!out.is_empty()).then(|| out.join(" "))
}

/// The renames and the list's Replace staged together, the list held; the table takes the new file as its own.
fn stage(
    state: &AppState,
    table_id: u64,
    seen: &str,
    wanted: &[(RowFile, String)],
) -> CommandResult<ClientChanges> {
    let (id, entry, table) = character_list(state, table_id)?;
    let archive = changes::client_seen(state, id, seen)?;
    let work = changes::work_of(state, &archive)?;
    // The list first, then the documents: the order the list's save and Undo take them in.
    let _held = changes::hold(&work)?;
    let mut list = changes::current(&archive, &work)?;
    let (before, old) = (list.clone(), changes::copy_of(&work, &list, entry)?);
    let index = archive.pack.client().index();
    let indexed = index.files();
    let was = bytes_now(state, id, entry)?;
    let edits: Vec<FieldEdit> = (wanted.iter())
        .flat_map(|(file, name)| {
            (file.places.iter()).map(move |place| FieldEdit {
                path: place.clone(),
                text: name.clone(),
            })
        })
        .collect();
    with_doc(state, table_id, |doc| {
        if doc.session.dirty() {
            return Err(refuse(format!(
                "{table} has edits not saved: save or undo them first, as the rename saves the list with its new names. \
                 Nothing was changed."
            )));
        }
        if doc.on_disk != Some(sha256(&was)) {
            return Err(refuse(format!(
                "{table} is not the file this table was opened from any more: close it, open it again and rename there"
            )));
        }
        let (bytes, problems) = doc
            .session
            .with_draft(&[], &edits, |s| raw_file::write(&s.doc, &was));
        if let Some((_, why)) = problems.first() {
            return Err(refuse(format!(
                "The new name is not taken: {why}. Nothing was changed."
            )));
        }
        let bytes = bytes?;
        let mut made = Vec::new();
        let n = changes::reserve(&mut list);
        let path = (indexed.get(entry).map(|(p, _)| p.clone()))
            .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
        let mut staged = Vec::new();
        for (file, name) in wanted {
            let at =
                (file.entry).ok_or_else(|| CommandError::not_found(file.named.path.clone()))?;
            let (old, _) = (indexed.get(at))
                .ok_or_else(|| CommandError::not_found(file.named.path.clone()))?;
            let name = changes::name_bytes(name)?;
            if basename(old) == name.as_slice() {
                return Err(refuse(format!(
                    "{} has that name in data.sah: undo its rename in the change list instead",
                    decode_ansi(old)
                )));
            }
            let new = changes::join(changes::parent(old), &name);
            refuse_deleted(&list.changes, index, old, Some(at))?;
            refuse_deleted(&list.changes, index, &new, None)?;
            changes::refuse_twin(index, &new, Some(old), true)?;
            staged.push((
                changes::reserve(&mut list),
                Change::RenameFile {
                    entry: at,
                    path: old.clone(),
                    name,
                    which: Which::at(&indexed, at),
                },
            ));
        }
        studio_formats::archive::extract::write_atomically(&part_of(&work, n), &bytes)?;
        let copy = Imported {
            file: format!("{n}.copy"),
            size: bytes.len() as u64,
            sha256: hex::encode(sha256(&bytes)),
            from: None,
            sealed: false,
            opened: false,
            paired: None,
        };
        made.push(copy.file.clone());
        staged.insert(
            0,
            (
                n,
                Change::Replace {
                    entry,
                    path,
                    copy,
                    which: Which::at(&indexed, entry),
                },
            ),
        );
        let view = changes::commit_as(&work, &archive, id, list.clone(), staged, &made, true)?;
        // The draft read the same edits: the table takes them, and the staged file as its own.
        doc.session.set_fields(&[], &edits)?;
        doc.session.mark_saved();
        let on_disk = [doc.on_disk, Some(sha256(&bytes))];
        doc.on_disk = on_disk[1];
        doc.from_staged = true;
        // The renames go with the names in one Undo.
        let now = changes::read(&work)?;
        let step = ListStep::new(id, entry, (&before, &now), [old, Some(bytes)], on_disk);
        let group = group_of(state, "Rename files", (table_id, doc), vec![id], step);
        doc.session.tie(group);
        tracing::info!("a row's files renamed with it in the old client's change list: {table}");
        Ok(view)
    })
}

#[cfg(test)]
#[path = "row_files_tests.rs"]
mod tests;
