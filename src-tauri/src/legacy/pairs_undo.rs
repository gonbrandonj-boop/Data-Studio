//! A paired save's client change, marked in the client's change list with
//! the server's file it wrote and that file's old bytes, kept. Its Undo asks first: both files (the server's kept bytes
//! put back through a temporary file and a rename, only over the bytes this save wrote, by SHA-256) or the client's
//! only. A change that takes the place of a paired change of the same file keeps the server's side, with the bytes
//! from before the first paired save, so its Undo gives both files back as they were before either.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;

use super::changes::{Change, Staged, refuse};
use super::route::file_pages;
use super::{server, text};
use crate::error::{CommandError, CommandResult};
use crate::file_io::shown;
use crate::state::AppState;

/// The server's side of a paired save, as the client's change keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedServer {
    /// The server's file the save wrote.
    pub file: PathBuf,
    /// Its bytes from before the first paired save of this change, kept in the client's place.
    pub kept: PathBuf,
    /// The SHA-256 of the bytes the save wrote there.
    pub sha256: String,
}

/// What the Undo of a paired change takes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PairedUndo {
    Both,
    Client,
}

/// A paired change's row: the server's file and its kept copy, which its Undo names before it acts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedRow {
    pub server: String,
    pub kept: String,
}

pub(super) fn row(paired: &PairedServer) -> PairedRow {
    PairedRow {
        server: shown(&paired.file),
        kept: shown(&paired.kept),
    }
}

/// How a paired change's row says where it came from.
pub(super) fn words(paired: &PairedServer) -> String {
    format!(
        "saved with the server's {} as one paired save; that file as it was is kept in {}",
        shown(&paired.file),
        shown(&paired.kept)
    )
}

/// `change` takes the place of the `dropped` changes: a paired one's server side stays with it.
pub(super) fn carry(change: &mut Change, dropped: &[Staged]) {
    let Change::Replace { copy, .. } = change else {
        return;
    };
    let earlier = (dropped.iter()).find_map(|s| match &s.change {
        Change::Replace { copy, .. } => copy.paired.as_ref(),
        _ => None,
    });
    let Some(earlier) = earlier else {
        return;
    };
    match &mut copy.paired {
        None => copy.paired = Some(earlier.clone()),
        Some(now) if now.file == earlier.file => now.kept = earlier.kept.clone(),
        Some(_) => {}
    }
}

/// What an Undo did to the servers' files, to put them again if the list cannot be written, and to say.
#[derive(Default)]
pub(super) struct TakenBack {
    /// Each file put back, with the bytes the paired save wrote there.
    put: Vec<(PathBuf, Vec<u8>)>,
    note: Option<String>,
    _locks: Vec<FolderLock>,
}

impl TakenBack {
    pub(super) fn note(&self) -> Option<String> {
        self.note.clone()
    }

    /// The list was not written: each server file takes the bytes the paired save wrote again.
    pub(super) fn undone(self, state: &AppState, e: CommandError) -> CommandError {
        let mut pages = String::new();
        let mut again = |file: &Path, bytes: &[u8]| -> bool {
            file_pages::writing(state, file, bytes);
            let put = text::write_in_place(folder(file), file, bytes).is_ok();
            if put && let Some(why) = file_pages::written(state, file, bytes) {
                pages.push(' ');
                pages.push_str(&why);
            }
            put
        };
        let failed: Vec<String> = (self.put.iter())
            .filter(|(file, bytes)| !again(file, bytes))
            .map(|(file, _)| shown(file))
            .collect();
        let words = match failed.is_empty() {
            true => "The server's file is as the paired save wrote it again: nothing was undone."
                .to_owned(),
            false => format!(
                "Writing the paired save's bytes back into {} failed too: it holds its kept bytes, and the client's \
                 change is still in the list.",
                failed.join(", ")
            ),
        };
        CommandError::new(e.code, format!("{} {words}{pages}", e.message))
    }
}

fn folder(file: &Path) -> &Path {
    file.parent().unwrap_or(file)
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", shown(path)))
}

/// The servers' files of the paired changes an Undo takes back (`servers`), as `how` says; refused, with nothing
/// written, when they were not asked about, or when a server's file is not the one its paired save wrote.
pub(super) fn take_back(
    state: &AppState,
    servers: &[PairedServer],
    how: Option<PairedUndo>,
) -> CommandResult<TakenBack> {
    let named = (servers.iter())
        .map(|p| {
            format!(
                "the server's {} (its file as it was is kept in {})",
                shown(&p.file),
                shown(&p.kept)
            )
        })
        .collect::<Vec<_>>()
        .join(" and ");
    match how {
        _ if servers.is_empty() => Ok(TakenBack::default()),
        None => Err(refuse(format!(
            "This change was saved with {named} as one paired save: choose whether its Undo takes back both files or \
             the client's only. Nothing was changed."
        ))),
        Some(PairedUndo::Client) => Ok(TakenBack {
            note: Some(format!(
                "The client's file is back as it was; {named} stays as the paired save wrote it."
            )),
            ..TakenBack::default()
        }),
        Some(PairedUndo::Both) => both(state, servers, &named),
    }
}

fn both(state: &AppState, servers: &[PairedServer], named: &str) -> CommandResult<TakenBack> {
    let mut back = TakenBack::default();
    let mut ready = Vec::new();
    for p in servers {
        let name = shown(&p.file);
        server::may_save(state, &p.file)?;
        let lock = FolderLock::take_for(folder(&p.file), "an Undo of a paired save")?.map_err(|by| {
            CommandError::new(
                "conflict",
                format!("The server's folder of {name} is being written by {by} right now. Nothing was undone."),
            )
        })?;
        back._locks.push(lock);
        let now = std::fs::read(&p.file).map_err(|e| io(&p.file, e))?;
        if hex::encode(sha256(&now)) != p.sha256 {
            return Err(refuse(format!(
                "The server's {name} changed since the paired save wrote it (another save, or another program): \
                 nothing was undone. Undo the client's file only, or copy its file as it was back by hand from {}.",
                shown(&p.kept)
            )));
        }
        let old = std::fs::read(&p.kept).map_err(|e| {
            refuse(format!(
                "The server's {name} as it was is not in {} any more ({e}): nothing was undone. Undo the client's file \
                 only.",
                shown(&p.kept)
            ))
        })?;
        ready.push((p, now, old));
    }
    // What could not be kept of a page chosen by hand for a file, in words.
    let mut pages = String::new();
    for (p, now, old) in ready {
        // Said before the write, so that another studio opening the file meanwhile leaves its kept page.
        file_pages::writing(state, &p.file, &old);
        if let Err(e) = text::write_in_place(folder(&p.file), &p.file, &old) {
            let e = CommandError::new(
                e.code,
                format!("{}: nothing was undone.", e.message.trim_end_matches('.')),
            );
            return Err(back.undone(state, e));
        }
        // The studio wrote it: a code page chosen by hand for the file, opened as a table, stays its page.
        if let Some(why) = file_pages::written(state, &p.file, &old) {
            pages.push(' ');
            pages.push_str(&why);
        }
        back.put.push((p.file.clone(), now));
    }
    back.note = Some(format!(
        "Both files are back as they were: {named} took its kept bytes again. {}{pages}",
        server::AT_START
    ));
    Ok(back)
}
