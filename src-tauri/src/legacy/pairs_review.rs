//! Review changes for an old client's table whose server keeps its own file (`NpcQuest.SData`, `KillStatus.SData`):
//! what that file holds for each unsaved value of the open table, and one save of the picked values into it and, when
//! asked, into the client's change list. The save is the pair's own ([`super::pairs_save::save_pair`]): both files or
//! neither, the server's old bytes kept, the client's change marked paired so its Undo asks. A value goes into the
//! server's file as the table holds it, never retyped. Only values: a row added or removed is refused for the server's
//! file. A review made of the server's file as it was before it changed elsewhere writes nothing.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use studio_formats::crypto::sha256;
use studio_formats::tables::legacy_layout;
use studio_formats::tables::path::resolve;
use studio_formats::tables::session::ChangeKind;
use studio_formats::tables::{Session, Step};
use tauri::AppHandle;

use super::changes::{ClientChanges, refuse};
use super::changes_table::{client_table, kept_for, kept_form, opened_from};
use super::pairs::{self, Pair, PairKind};
use super::pairs_edits::put_raw;
use super::pairs_save::save_pair_told;
use super::pairs_values::take;
use super::route;
use crate::commands::tables::{self, Only, ROWS_MOVED, TableState, state_of, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, on_state};

/// The changes a review lists (rules.ts `MOST`).
const LISTED: usize = 500;

const ROWS: &str = "A row was added or removed in this table. The server's file takes changed values only here: save the \
                    client alone, or change both files in the side by side view.";

/// Said after a save during which the table was edited.
const EDITED: &str = "The table was edited while this was saved: it still counts as unsaved, and its next save writes \
                      these values again.";
const EDITED_TAKEN: &str = "The table was edited while this was saved, so the changes that were not picked are still \
                            taken back in it: Undo gives them back.";

/// What the server's file holds at the place of one changed value.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileValue {
    pub path: Vec<Step>,
    pub server: String,
    /// It holds the table's new value already.
    pub same: bool,
}

/// The server's own file beside the unsaved changes of a client's table.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileBeside {
    pub kind: PairKind,
    /// The server's file, by name.
    pub name: String,
    /// Where it is on the disk: the folder linked to the client can be another one later, holding a file of that name.
    pub file: String,
    /// What the server's file was when it was read, its place on the disk and its bytes as one SHA-256: a save names
    /// it, and is refused when the file is another now, or the same bytes in another folder.
    pub seen: String,
    pub values: Vec<FileValue>,
    /// Why the server's file takes no change of the table as it is now.
    pub refused: Option<String>,
}

/// What a review's save into the server's file did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSaved {
    pub message: String,
    /// The server's file as it was, kept in the client's place.
    pub kept: Option<PathBuf>,
    /// The client's change list, when the save added to it.
    pub changes: Option<ClientChanges>,
    pub state: TableState,
}

/// One review's save at a time: the table stands without its unpicked changes while its files are written.
static ONE: Mutex<()> = Mutex::new(());

/// The client and the pair the table `table_id` is the client's file of.
fn pair_of(state: &AppState, table_id: u64) -> CommandResult<(u64, usize, PairKind)> {
    let none = || refuse("The server keeps no file of its own for this table.");
    let (id, entry) =
        with_doc(state, table_id, |doc| Ok(client_table(state, doc)))?.ok_or_else(none)?;
    let archive = state.archive(id)?;
    [PairKind::NpcQuest, PairKind::KillStatus]
        .into_iter()
        .find(|kind| pairs::entry_of(&archive.pack, *kind) == Some(entry))
        .map(|kind| (id, entry, kind))
        .ok_or_else(none)
}

fn seen_of(pair: &Pair) -> String {
    let place = pair.file.to_string_lossy();
    let mut of = Vec::with_capacity(place.len() + 1 + pair.server_was.len());
    of.extend_from_slice(place.as_bytes());
    of.push(0);
    of.extend_from_slice(&pair.server_was);
    hex::encode(sha256(&of))
}

/// What stands at one place of the server's file: the row there, as a list of changes names it, and the value.
pub(crate) type HeldAt = (Option<String>, String);

/// The server's file of the client's table `table_id` as it is on the disk now: where it is, and for each of `paths`
/// the row that stands there and the value it holds.
pub(crate) fn server_now(
    state: &AppState,
    table_id: u64,
    paths: &[Vec<studio_formats::tables::Step>],
) -> CommandResult<(String, Vec<HeldAt>)> {
    let (id, _, kind) = pair_of(state, table_id)?;
    let archive = state.archive(id)?;
    let pair = pairs::read(state, id, &archive, kind)?;
    let held = |path: &Vec<studio_formats::tables::Step>| {
        (pair.server.row_id_at(path), pair.server.full_text(path))
    };
    Ok((
        pair.file.to_string_lossy().into_owned(),
        paths.iter().map(held).collect(),
    ))
}

/// The server's file beside the first [`LISTED`] unsaved changes of the client's table `table_id`. Refused, in words,
/// when no server folder is linked or the two files do not pair.
pub(crate) fn beside(state: &AppState, table_id: u64) -> CommandResult<FileBeside> {
    let (id, _, kind) = pair_of(state, table_id)?;
    let archive = state.archive(id)?;
    let pair = pairs::read(state, id, &archive, kind)?;
    let list = tables::changes(state, table_id, 0, LISTED)?;
    // In all of the table's changes: one past the listed ones moves the rows as well.
    let rows = with_doc(state, table_id, |doc| Ok(doc.session.for_changes()))?.rows_changed()?;
    let value = |c: &studio_formats::tables::session::Change| {
        let server = pair.server.full_text(&c.path);
        FileValue {
            same: server == c.now,
            path: c.path.clone(),
            server,
        }
    };
    Ok(FileBeside {
        kind,
        name: pair.name.clone(),
        file: pair.file.to_string_lossy().into_owned(),
        seen: seen_of(&pair),
        values: match rows {
            true => Vec::new(),
            false => list.changes.iter().map(value).collect(),
        },
        refused: rows.then(|| ROWS.to_owned()),
    })
}

/// The values of `from` at `keep`'s places put into the server's side of `pair`, as the table holds them.
fn put_all(pair: &mut Pair, from: &Session, keep: &[(ChangeKind, Vec<Step>)]) -> CommandResult<()> {
    for (_, path) in keep {
        let raw = take(resolve(&from.doc.schema, &from.doc.root, path)?).ok_or_else(|| {
            refuse("A picked value cannot be taken from the table: nothing was written.")
        })?;
        put_raw(&mut pair.server, path, raw)?;
    }
    Ok(())
}

/// The table as a save takes it: a copy with the picked changes only when the client is saved too (`taken`: the others
/// were taken back in the open table, as one undo step), else as it is.
struct Taken {
    copy: Session,
    taken: bool,
    revision: u64,
    form: Option<route::Form>,
}

fn take_picked(
    state: &AppState,
    table_id: u64,
    only: &Only,
    client: bool,
    pair: &Pair,
) -> CommandResult<Taken> {
    let sha = sha256(&pair.client_was);
    with_edit(state, table_id, |doc| {
        if !opened_from(doc, &pair.client_was, None) {
            return Err(refuse(format!(
                "{} is not the file this table was opened from any more (the client's change list replaced it or took \
                 its replacement back). Nothing was written, and your edits stay here: close the table, open it again \
                 and make them again.",
                pair.shown
            )));
        }
        // Also a row that was not picked, or one past the changes the review listed: every value after it stands in
        // another row than the server's.
        if doc.session.rows_changed()? {
            return Err(refuse(ROWS));
        }
        let taken = match client {
            true => doc.session.revert_but(only.seen, &only.keep)?,
            false if doc.session.revision() != only.seen => {
                return Err(CommandError::new(
                    ROWS_MOVED,
                    "the table was edited since this review listed its changes: nothing was written",
                ));
            }
            false => false,
        };
        Ok(Taken {
            copy: doc.session.for_save(),
            taken,
            revision: doc.session.revision(),
            form: kept_for(doc, sha),
        })
    })
}

/// Saves the changes `only` names of the client's table `table_id` into the server's own file, and with `client` into
/// the client's change list as well: both or neither. `seen`: the server's file as the review read it
/// ([`FileBeside::seen`]). The changes not named stay in the table, unsaved; without `client` all of them do.
pub(crate) fn save(
    state: &AppState,
    table_id: u64,
    only: &Only,
    client: bool,
    seen: &str,
) -> CommandResult<FileSaved> {
    let written = save_written(state, table_id, only, client, seen)?;
    match (written.state, written.left) {
        (Some(state), None) => Ok(FileSaved {
            message: written.message,
            kept: written.kept,
            changes: written.changes,
            state,
        }),
        (_, left) => Err(CommandError::new(
            left.as_ref().map_or("not_found", |l| l.code),
            format!(
                "The files WERE written ({}), but the changes that were not picked could not be put back in the table: \
                 {}. Undo gives them back.",
                written.message,
                left.map_or_else(|| "the table is not open".to_owned(), |l| l.message)
            ),
        )),
    }
}

/// What [`save_written`] wrote. `left`: the files were written, and the changes that were not picked could not be
/// given back to the table (it was closed meanwhile), in which case there is no `state` of it to give.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Written {
    pub message: String,
    pub kept: Option<PathBuf>,
    pub changes: Option<ClientChanges>,
    pub state: Option<TableState>,
    /// The table was edited while the files were written: what that left, in words (it is in `message` too).
    pub edited: Option<String>,
    #[serde(skip)]
    pub left: Option<CommandError>,
}

/// [`save`], with files that were written told apart from files that were not: once they are, the answer is `Ok`, and
/// what could not be done after it is in [`Written::left`]. Whoever records the save can then record it.
pub(crate) fn save_written(
    state: &AppState,
    table_id: u64,
    only: &Only,
    client: bool,
    seen: &str,
) -> CommandResult<Written> {
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    if only.keep.is_empty() {
        return Err(refuse("No change was picked: nothing was written."));
    }
    if only.keep.iter().any(|(kind, _)| *kind != ChangeKind::Cell) {
        return Err(refuse(ROWS));
    }
    let (id, entry, kind) = pair_of(state, table_id)?;
    let archive = state.archive(id)?;
    let mut pair = pairs::read(state, id, &archive, kind)?;
    if seen_of(&pair) != seen {
        return Err(CommandError::new(
            "conflict",
            format!(
                "The server's {} changed since this review read it. Nothing was written: the review shows the file as \
                 it is now.",
                pair.name
            ),
        ));
    }
    let Taken {
        copy,
        taken,
        revision,
        form,
    } = take_picked(state, table_id, only, client, &pair)?;
    // The table's journal is told first that the save of this revision holds only the picked changes, and then, just
    // before the client's bytes are written, which bytes: a studio that stops anywhere after that gives the others
    // back when the table is opened again.
    if taken {
        state.journals.some_next(table_id, revision);
    }
    let told = |bytes: &[u8]| state.journals.saving(table_id, sha256(bytes), revision);
    let was = sha256(&pair.client_was);
    let saved = put_all(&mut pair, &copy, &only.keep).and_then(|()| {
        if client {
            // The form the table's own Save writes in: the one it was read in, else the one its bytes say now.
            let form = match form {
                Some(form) => form,
                None => {
                    let now = |at: usize| route::bytes_now(state, id, at);
                    let store = legacy_layout::store()?;
                    let page = copy.code_page;
                    route::open_table(&archive.pack, entry, &pair.client_was, &store, page, &now)?.1
                }
            };
            pair.form = pairs::own_form(form, &pair.shown)?;
            pair.client = copy;
        }
        save_pair_told(state, &mut pair, &told)
    });
    #[cfg(test)]
    if let Some(then) = tables::AFTER_STAGE.with(|a| a.borrow_mut().take()) {
        then(state, table_id);
    }
    let now = with_edit(state, table_id, |doc| {
        // Edited while the files were written: what was written stays written and is said, and the table is left as
        // it is now.
        let moved = doc.session.revision() != revision;
        if saved.is_ok() && client {
            let sha = sha256(&pair.client_was);
            if sha != was {
                doc.on_disk = Some(sha);
                doc.from_staged = true;
                doc.read_as = kept_form(sha, pair.form);
            }
            // Not marked when it moved: the table then still counts what was saved as unsaved, and saves it again.
            // What is saved is then not known from the mark any more, as after any save an edit was made during.
            if !doc.session.mark_saved_at(revision) {
                doc.session.mark_unsaved();
            }
        }
        if taken && !moved {
            doc.session.undo()?;
        }
        // Without the client nothing of the table was saved, so an edit made meanwhile changes nothing to say.
        Ok((state_of(&doc.session), (moved && client).then_some(taken)))
    });
    let edited = |taken: bool| match taken {
        true => EDITED_TAKEN,
        false => EDITED,
    };
    match (saved, now) {
        (Ok(saved), Ok((state, moved))) => Ok(Written {
            message: match moved {
                Some(taken) => format!("{} {}", saved.message, edited(taken)),
                None => saved.message,
            },
            kept: saved.kept,
            changes: saved.changes,
            state: Some(state),
            edited: moved.map(|taken| edited(taken).to_owned()),
            left: None,
        }),
        (Err(why), Ok((_, Some(true)))) => Err(CommandError::new(
            why.code,
            format!("{} {EDITED_TAKEN}", why.message),
        )),
        (Err(why), Ok(_)) => Err(why),
        (Ok(saved), Err(left)) => Ok(Written {
            message: saved.message,
            kept: saved.kept,
            changes: saved.changes,
            state: None,
            edited: None,
            left: Some(left),
        }),
        (Err(why), Err(left)) => Err(CommandError::new(
            why.code,
            format!("{}. Also, {}", why.message, left.message),
        )),
    }
}

#[tauri::command]
pub async fn legacy_pair_review(app: AppHandle, table_id: u64) -> CommandResult<FileBeside> {
    on_state(&app, move |state| beside(state, table_id)).await
}

#[tauri::command]
pub async fn legacy_pair_review_save(
    app: AppHandle,
    table_id: u64,
    only: Only,
    client: bool,
    seen: String,
) -> CommandResult<FileSaved> {
    on_state(&app, move |state| {
        save(state, table_id, &only, client, &seen)
    })
    .await
}
