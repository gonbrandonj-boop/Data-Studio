//! A change list as the client view shows it, moved out of `changes.rs` as it was: its rows in words,
//! what a save or an import left behind, and the bytes its copies hold.

use std::path::Path;

use studio_formats::file_name::decode_ansi;
use studio_formats::sah::Sah;

use super::{
    COPIES, Change, ChangeList, ChangeRow, ClientChanges, Imported, TOGETHER, banner, copy_words,
    current, hold, remove_copies, shown, unnamed, work_of,
};
use crate::error::CommandResult;
use crate::state::{AppState, OpenArchive};

/// The change list of the open client `id`. Copies no change names (a save that ended after writing its emptied
/// list) go.
pub(crate) fn view(state: &AppState, id: u64) -> CommandResult<ClientChanges> {
    let archive = state.archive(id)?;
    let work = work_of(state, &archive)?;
    let _held = hold(&work)?;
    let list = current(&archive, &work)?;
    remove_copies(&work, &unnamed(&work, &list, "copy"));
    view_of(id, &archive, &work, &list)
}

pub(crate) fn view_of(
    id: u64,
    archive: &OpenArchive,
    work: &Path,
    list: &ChangeList,
) -> CommandResult<ClientChanges> {
    let client = archive.pack.client();
    let index = client.index();
    let mut leftovers =
        crate::legacy::save::leftovers(archive.pack.path(), client, list.saving_from);
    let parts = unnamed(work, list, "part");
    if !parts.is_empty() {
        leftovers.push(format!(
            "{} unfinished copies are in the studio's folder for this client ({}): an import that ended before it \
             finished, or one another studio is making, left them. They are not in the list.",
            parts.len(),
            work.join(COPIES).display()
        ));
    }
    Ok(ClientChanges {
        archive_id: id,
        index_sha256: hex::encode(client.index_sha256()),
        rows: (list.changes.iter())
            .map(|s| {
                let (kind, mut text) = describe(index, &s.change);
                let also = s
                    .with
                    .and_then(|group| crate::legacy::groups::also(list, group, index));
                if s.with.is_some() {
                    text.push_str(TOGETHER);
                }
                if let Some(also) = &also {
                    text.push_str(&format!(", and {also}"));
                }
                // Its own or its group's paired save, which its Undo asks about.
                let paired = (list.changes.iter())
                    .filter(|o| o.id == s.id || (s.with.is_some() && o.with == s.with))
                    .find_map(|o| o.change.copy().and_then(|c| c.paired.as_ref()))
                    .map(crate::legacy::pairs_undo::row);
                ChangeRow {
                    id: s.id,
                    kind,
                    text,
                    lost: s.lost.clone(),
                    also,
                    paired,
                }
            })
            .collect(),
        refused: banner(list, client.is_folder()),
        leftovers,
        bytes: (list.changes.iter())
            .filter_map(|s| s.change.copy())
            .map(|c| c.size)
            .sum(),
        note: None,
        replaced: Vec::new(),
    })
}

pub(in crate::legacy) fn describe(index: &Sah, change: &Change) -> (&'static str, String) {
    let shown = |path: &[u8]| shown(index, path);
    let from = |copy: &Imported| {
        let source = match (&copy.from, &copy.paired) {
            (_, Some(paired)) => crate::legacy::pairs_undo::words(paired),
            (Some(from), None) => format!("from {}", from.display()),
            (None, None) => "saved from its editor".to_owned(),
        };
        let sealed = match (copy.sealed, copy.opened) {
            (true, _) => ", sealed in the SData envelope the client reads it in",
            (_, true) => ", opened from its SData envelope, as the client reads it plain",
            _ => "",
        };
        format!("{} bytes, {source}{sealed}", copy.size)
    };
    match change {
        Change::Add { path, copy } => ("add", format!("Add {} ({})", shown(path), from(copy))),
        Change::Replace {
            path, copy, which, ..
        } => (
            "replace",
            format!(
                "Replace {}{} ({})",
                shown(path),
                copy_words(*which),
                from(copy)
            ),
        ),
        Change::RenameFile {
            path, name, which, ..
        } => (
            "renameFile",
            format!(
                "Rename {}{} to {}",
                shown(path),
                copy_words(*which),
                decode_ansi(name)
            ),
        ),
        Change::RenameFolder { path, name, .. } => (
            "renameFolder",
            format!("Rename the folder {} to {}", shown(path), decode_ansi(name)),
        ),
        Change::DeleteFile { path, which, .. } => (
            "deleteFile",
            format!("Delete {}{}", shown(path), copy_words(*which)),
        ),
        Change::DeleteFolder { path, .. } => (
            "deleteFolder",
            format!("Delete the folder {} and everything in it", shown(path)),
        ),
        Change::CreateFolder { path } => ("createFolder", format!("New folder {}", shown(path))),
    }
}
