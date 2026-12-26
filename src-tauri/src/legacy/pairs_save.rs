//! A pair's save, both files or neither. The server's file
//! is written first, through a temporary file and a rename once its old bytes are kept in the client's place; then the
//! client's, as one Replace in its change list marked paired with the server's file and its kept copy, so its Undo
//! asks first. When the list refuses it, the server's old bytes are put back. A save refused because a file changed
//! elsewhere keeps the edits and marks the pair, so the tab offers to apply them to the files as they are now.

use std::path::Path;
use std::sync::PoisonError;

use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;
use studio_formats::tables::legacy_layout;

use super::changes::{self, Change, Which, refuse};
use super::pairs::{Pair, PairSaved};
use super::pairs_undo::PairedServer;
use super::pairs_values::same_layout;
use super::{changes_table, hold, route, server, text};
use crate::error::{CommandError, CommandResult};
use crate::file_io::shown;
use crate::state::AppState;

const EDITS_STAY: &str = "Nothing was saved, and your edits stay here.";

/// The second write of a save, the change list's commit, refused for the tests.
fn commit_refused() -> CommandResult<()> {
    #[cfg(test)]
    if super::pairs::FAIL_LIST.with(std::cell::Cell::get) {
        return Err(CommandError::new(
            "io",
            "The change list could not be written (a test's failure)",
        ));
    }
    Ok(())
}

/// `words` with the `\\?\` of a canonical path taken out, ending in a period.
fn said(words: &str) -> String {
    let words = words.replace(r"\\?\", "");
    // the table writer's advice; a pair has no other format. shortcut: matches its words, upgrade if they change.
    let words = words.replace(", or use Save in another format", "");
    match words.ends_with('.') {
        true => words,
        false => format!("{words}."),
    }
}

/// A file, or the page its texts are read in, changed elsewhere since the pair read it: the save is refused, the edits
/// wait to be applied to the files as they are now or dropped.
pub(super) fn stale(pair: &mut Pair, code: &'static str, words: String) -> CommandError {
    let words = format!("{words} {EDITS_STAY}");
    pair.stale = Some(words.clone());
    CommandError::new(code, words)
}

pub(super) fn save_pair(state: &AppState, pair: &mut Pair) -> CommandResult<PairSaved> {
    save_pair_told(state, pair, &|_| {})
}

/// [`save_pair`]; `told` is given the client's bytes just before the first of them is written anywhere, for a table
/// whose journal must know of a save before its bytes exist.
pub(super) fn save_pair_told(
    state: &AppState,
    pair: &mut Pair,
    told: &dyn Fn(&[u8]),
) -> CommandResult<PairSaved> {
    let (shown_client, name) = (pair.shown.clone(), pair.name.clone());
    // an edit may have made a row another row on one side.
    same_layout(&pair.client, &pair.server).map_err(|why| {
        refuse(format!(
            "These edits leave {shown_client} and the server's {name} not paired: {why}. {EDITS_STAY}"
        ))
    })?;
    let store = legacy_layout::store()?;
    let mut notes = Vec::new();
    let mine = (pair.form)
        .write(&pair.client.doc, &pair.client_was, &store, &mut notes)
        .map_err(|e| {
            refuse(format!(
                "The client's {shown_client}: {} {EDITS_STAY}",
                said(&e.message)
            ))
        })?;
    let theirs = (pair.format)
        .write(&pair.server.doc, &pair.server_was, &store, &mut notes)
        .map_err(|e| {
            refuse(format!(
                "The server's {name}: {} {EDITS_STAY}",
                said(&e.to_string())
            ))
        })?;
    let (client, server) = (mine != pair.client_was, theirs != pair.server_was);
    if !client && !server {
        pair.client.mark_saved();
        pair.server.mark_saved();
        pair.edits.clear();
        pair.left.clear();
        return Ok(PairSaved {
            message: "Both files hold these values already: nothing was saved.".to_owned(),
            kept: None,
            changes: None,
        });
    }
    if server {
        server::may_save(state, &pair.file)?;
    }
    let archive = state.archive(pair.client_id)?;
    let work = changes::work_of(state, &archive)?;
    let _one = (state.file_save.lock()).unwrap_or_else(PoisonError::into_inner);
    let _folder = match FolderLock::take_for(
        &pair.root,
        "a save of a table paired with an old client",
    )? {
        Ok(lock) => lock,
        Err(by) => {
            return Err(CommandError::new(
                "conflict",
                format!(
                    "The server's Data folder is being written by {by} right now. Nothing was saved: save again when \
                     it is done."
                ),
            ));
        }
    };
    let _held = changes::hold(&work)?;
    let mut list = changes::current(&archive, &work)?;
    let index = archive.pack.client().index();
    // The client's file found again by its path (a save of the list numbers the entries anew), as it was opened.
    let Some(entry) = changes::find_file(&index.files(), &pair.path) else {
        return Err(stale(
            pair,
            "invalid_input",
            format!("The client has no {shown_client} any more."),
        ));
    };
    if sha256(&route::bytes_now(state, pair.client_id, entry)?) != sha256(&pair.client_was) {
        return Err(stale(
            pair,
            "invalid_input",
            format!(
                "{shown_client} is not the file these tables were opened from any more (its change list replaced \
                 it, or took its replacement back)."
            ),
        ));
    }
    let file = pair.file.clone();
    if std::fs::read(&file).map_err(|e| io(&file, e))? != pair.server_was {
        return Err(stale(
            pair,
            "conflict",
            format!("The server's {name} changed on disk since these tables were opened."),
        ));
    }
    let kept = match server {
        true => Some(server::back_up(state, &file, &pair.server_was).ok_or_else(|| {
            refuse(format!(
                "The server's {name} is not in a folder linked to a client any more. {EDITS_STAY}"
            ))
        })??),
        false => None,
    };
    let staged = match client {
        true => {
            let n = changes::reserve(&mut list);
            told(&mine);
            let mut copy = changes_table::copy(&work, n, &mine)?;
            // Marked paired, so its row says so and its Undo asks first.
            copy.paired = kept.as_ref().map(|kept| PairedServer {
                file: file.clone(),
                kept: kept.clone(),
                sha256: hex::encode(sha256(&theirs)),
            });
            Some((n, copy))
        }
        false => None,
    };
    let folder = file.parent().unwrap_or(&pair.root).to_path_buf();
    let gone = |n: u64| {
        let _ = std::fs::remove_file(hold::part_of(&work, n));
    };
    if server {
        // Said before the write, so that another studio opening the server's file meanwhile leaves its kept page.
        route::file_pages::writing(state, &file, &theirs);
    }
    if server && let Err(e) = text::write_in_place(&folder, &file, &theirs) {
        staged.iter().for_each(|(n, _)| gone(*n));
        return Err(CommandError::new(
            e.code,
            format!("{} {EDITS_STAY}", said(&e.message)),
        ));
    }
    if server {
        // The studio wrote it: a code page chosen by hand for the server's file, opened as a table, stays its page.
        // When that could not be kept, the save's words say so.
        notes.extend(route::file_pages::written(state, &file, &theirs));
    }
    let view = match staged {
        None => None,
        Some((n, copy)) => {
            let made = [copy.file.clone()];
            let change = Change::Replace {
                entry,
                path: pair.path.clone(),
                copy,
                which: Which::at(&index.files(), entry),
            };
            let committed = commit_refused().and_then(|()| {
                changes::commit(
                    &work,
                    &archive,
                    pair.client_id,
                    list,
                    vec![(n, change)],
                    &made,
                )
            });
            match committed {
                Ok(view) => Some(view),
                Err(e) => {
                    gone(n);
                    return Err(put_back(state, server, &folder, pair, kept.as_deref(), e));
                }
            }
        }
    };
    pair.client.mark_saved();
    pair.server.mark_saved();
    pair.edits.clear();
    pair.left.clear();
    if client {
        pair.client_was = mine;
    }
    if server {
        pair.server_was = theirs;
    }
    tracing::info!("paired tables saved: {shown_client} and the server's {name}");
    let client_words = match (client, server) {
        (true, true) => format!(
            "{shown_client} is one change in the client's change list, marked as saved with the server's {name}: its \
             Undo asks whether to take back both files or the client's only. The client's data.sah and data.saf take \
             it at the list's save."
        ),
        (true, false) => format!(
            "{shown_client} is one change in the client's change list (Undo there takes it back); the client's \
             data.sah and data.saf take it at the list's save."
        ),
        (false, _) => format!("{shown_client} held these values already."),
    };
    let server_words = match &kept {
        Some(kept) => format!(
            "The server's {name} is written in its Data folder, as {}. {} Its file as it was is kept in {}.",
            shown(&file),
            server::AT_START,
            shown(kept)
        ),
        None => format!("The server's {name} held these values already."),
    };
    // what the writers noted, as a table file's save says it.
    let noted = notes
        .iter()
        .map(|n| format!(" {}", said(n)))
        .collect::<String>();
    Ok(PairSaved {
        message: format!("{client_words} {server_words}{noted}"),
        kept,
        changes: view,
    })
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", shown(path)))
}

/// The change list refused the client's file (`e`) after the server's was written: the server's bytes as they were are
/// put back, so neither changed.
fn put_back(
    state: &AppState,
    server: bool,
    folder: &Path,
    pair: &Pair,
    kept: Option<&Path>,
    e: CommandError,
) -> CommandError {
    let (name, why) = (&pair.name, said(&e.message));
    if !server {
        return CommandError::new(e.code, format!("{why} {EDITS_STAY}"));
    }
    route::file_pages::writing(state, &pair.file, &pair.server_was);
    match text::write_in_place(folder, &pair.file, &pair.server_was) {
        Ok(()) => {
            let page = route::file_pages::written(state, &pair.file, &pair.server_was);
            CommandError::new(
                e.code,
                format!(
                    "{why} The server's {name} was put back as it was: {}{}",
                    EDITS_STAY.to_lowercase(),
                    page.map(|why| format!(" {why}")).unwrap_or_default()
                ),
            )
        }
        Err(back) => CommandError::new(
            "io",
            format!(
                "{why} The server's {name} was written, and putting it back failed too ({}): its old bytes are kept \
                 in {}. Copy that file over it before the server starts.",
                said(&back.message),
                kept.map_or_else(String::new, shown)
            ),
        ),
    }
}
