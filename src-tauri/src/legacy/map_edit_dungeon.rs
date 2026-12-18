//! The dungeon builder: an old client's `.DG` edited piece by piece (a piece is an object of an octree node:
//! [`dungeon_write`]). As the `.wld` side ([`super::map_edit`]), the tab keeps its edits as a list (Undo drops the
//! last), and each call reads the file again ([`bytes_now`]: its change list's copy when it has one), checks it is
//! still the file the edits began on, and applies them; what the client's reader would refuse is refused. Saved to the
//! change list as one Replace that Undo takes back; never in place.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::legacy::dungeon_write::{Doc, Piece, Source};
use studio_formats::legacy::{Reader, reader_of};
use tauri::AppHandle;

use super::changes::{ClientChanges, client_seen, refuse};
use super::map_edit::{Saving, bad};
use super::route::bytes_now;
use super::tables::{Part, stage_files};
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// One edit of a piece, as the tab keeps it. Pieces are named as the dungeon holds them after the edits before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DungeonOp {
    Move {
        node: usize,
        object: usize,
        by: [f32; 3],
    },
    /// Quarter turns seen from above, about the middle of the piece's box.
    Turn {
        node: usize,
        object: usize,
        quarters: i32,
    },
    Delete {
        node: usize,
        object: usize,
    },
    /// A copy of `source` of the `.DG` at entry `from` (named `fromName` when it was chosen), else of this one, its
    /// box's low corner at `at`; `solid` adds its triangles to the collision.
    Place {
        #[serde(default)]
        from: Option<usize>,
        #[serde(default)]
        from_name: Option<String>,
        source: Source,
        at: [f32; 3],
        #[serde(default)]
        quarters: i32,
        #[serde(default)]
        solid: bool,
    },
}

/// The dungeon with the tab's edits applied.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DungeonView {
    pub title: String,
    /// The client's index as this view read it (the save checks it).
    pub seen: String,
    /// The SHA-256 of the file the edits began on.
    pub base: String,
    pub changed: bool,
    /// What each edit did, in words.
    pub notes: Vec<String>,
    pub pieces: Vec<Piece>,
    pub textures: Vec<String>,
    pub lightmaps: i32,
}

struct Edited {
    title: String,
    seen: String,
    was: [u8; 32],
    bytes: Vec<u8>,
    doc: Doc,
    notes: Vec<String>,
}

/// The file at entry `entry` of client `id` as a dungeon, refused when it is not one or not the file `name`.
fn dungeon_at(
    state: &AppState,
    id: u64,
    entry: usize,
    name: Option<&str>,
) -> CommandResult<(String, Vec<u8>)> {
    let archive = state.archive(id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    drop(archive);
    if let Some(name) = name.filter(|n| *n != title) {
        return Err(CommandError::new(
            "conflict",
            format!(
                "{name} is not at its place in the folder's list any more: {title} is there now. Nothing was \
                 changed, and the edits are kept. Refresh the folder on its page, so the tab finds its file again."
            ),
        ));
    }
    if reader_of(&title) != Some(Reader::Dungeon) {
        return Err(refuse(format!("{title} is not a dungeon (.DG)")));
    }
    Ok((title.clone(), bytes_now(state, id, entry)?))
}

fn apply(
    state: &AppState,
    id: u64,
    doc: &mut Doc,
    others: &mut HashMap<(usize, Option<String>), Doc>,
    op: &DungeonOp,
) -> CommandResult<String> {
    match *op {
        DungeonOp::Move { node, object, by } => doc.move_piece(node, object, by),
        DungeonOp::Turn {
            node,
            object,
            quarters,
        } => doc.turn_piece(node, object, quarters),
        DungeonOp::Delete { node, object } => doc.delete_piece(node, object),
        DungeonOp::Place {
            from,
            ref from_name,
            source,
            at,
            quarters,
            solid,
        } => {
            let other = match from {
                // Kept by entry and name, so each edit's name is checked once.
                Some(entry) => Some(&*match others.entry((entry, from_name.clone())) {
                    Entry::Occupied(o) => o.into_mut(),
                    Entry::Vacant(v) => {
                        let (_, bytes) = dungeon_at(state, id, entry, from_name.as_deref())?;
                        v.insert(Doc::parse(&bytes).map_err(bad)?)
                    }
                }),
                None => None,
            };
            doc.place_piece(other, source, at, quarters, solid)
        }
    }
    .map_err(bad)
}

/// Reads dungeon `entry` of client `id` again and applies `ops`; refused when it is not the file `base` names any
/// more. An edit refused stops there, in its words: the tab keeps the edits before it.
fn edit(
    state: &AppState,
    id: u64,
    (entry, name): (usize, Option<&str>),
    base: Option<&str>,
    ops: &[DungeonOp],
) -> CommandResult<Edited> {
    let seen = hex::encode(state.archive(id)?.pack.client().index_sha256());
    let (title, bytes) = dungeon_at(state, id, entry, name)?;
    let was = sha256(&bytes);
    if base.is_some_and(|b| !b.eq_ignore_ascii_case(&hex::encode(was))) {
        return Err(CommandError::new(
            "conflict",
            format!(
                "{title} changed since its edits began (by a save of this tab, another tab, or in the change list). \
                 Nothing was changed, and the edits are kept: undo them, or close the builder to begin again on \
                 the file as it is now."
            ),
        ));
    }
    let mut doc = Doc::parse(&bytes).map_err(bad)?;
    let mut others = HashMap::new();
    let mut notes = Vec::new();
    for (n, op) in ops.iter().enumerate() {
        let words = apply(state, id, &mut doc, &mut others, op).map_err(|e| CommandError {
            message: format!("Edit {} was refused: {}", n + 1, e.message),
            ..e
        })?;
        notes.push(words);
    }
    let edited = doc.write().map_err(|e| {
        refuse(format!(
            "The edits make a dungeon the client does not read: {e}. Undo the last one."
        ))
    })?;
    Ok(Edited {
        title,
        seen,
        was,
        bytes: edited,
        doc,
        notes,
    })
}

/// [`legacy_dungeon_edit`] on the app state.
pub(crate) fn edit_view(
    state: &AppState,
    id: u64,
    place: (usize, Option<&str>),
    base: Option<&str>,
    ops: &[DungeonOp],
) -> CommandResult<DungeonView> {
    let e = edit(state, id, place, base, ops)?;
    Ok(DungeonView {
        title: e.title,
        seen: e.seen,
        base: hex::encode(e.was),
        changed: sha256(&e.bytes) != e.was,
        notes: e.notes,
        pieces: e.doc.pieces(),
        textures: e.doc.texture_names(),
        lightmaps: e.doc.lightmap_count(),
    })
}

/// What a save did, in words, with the change list after it when it staged.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DungeonSaved {
    pub message: String,
    pub changes: Option<ClientChanges>,
}

/// [`legacy_dungeon_save`] on the app state: the edits staged in the client's change list.
pub(crate) fn save(
    state: &AppState,
    id: u64,
    (entry, name): (usize, &str),
    seen: &str,
    base: &str,
    ops: &[DungeonOp],
) -> CommandResult<DungeonSaved> {
    let _one = Saving::start(&state.archive(id)?.canonical)?;
    let e = edit(state, id, (entry, Some(name)), Some(base), ops)?;
    if sha256(&e.bytes) == e.was {
        return Ok(DungeonSaved {
            message: format!("{} is as it was: nothing to save.", e.title),
            changes: None,
        });
    }
    // Held to the end: Refresh cannot list the folder again before the part is staged.
    let listed = client_seen(state, id, seen)?;
    if listed.pack.display_name(entry) != name {
        return Err(CommandError::new(
            "conflict",
            format!("{name} is not at its place in the folder's list any more: nothing was saved."),
        ));
    }
    let part = Part {
        entry,
        was: e.was,
        bytes: e.bytes,
    };
    let changes = stage_files(state, id, vec![part])?;
    drop(listed);
    Ok(DungeonSaved {
        message: format!(
            "{} is saved in the change list: save the client to write it into data.saf.",
            e.title
        ),
        changes,
    })
}

/// The dungeon `entry` of the open client `archive_id` with the builder's edits `ops`.
#[tauri::command]
pub async fn legacy_dungeon_edit(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: Option<String>,
    base: Option<String>,
    ops: Vec<DungeonOp>,
) -> CommandResult<DungeonView> {
    crate::state::on_state(&app, move |state| {
        edit_view(
            state,
            archive_id,
            (entry, name.as_deref()),
            base.as_deref(),
            &ops,
        )
    })
    .await
}

/// Stages the dungeon `entry` with the builder's edits `ops` in the client's change list.
#[tauri::command]
pub async fn legacy_dungeon_save(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    name: String,
    seen: String,
    base: String,
    ops: Vec<DungeonOp>,
) -> CommandResult<DungeonSaved> {
    crate::state::on_state(&app, move |state| {
        save(state, archive_id, (entry, &name), &seen, &base, &ops)
    })
    .await
}

#[cfg(test)]
#[path = "map_edit_dungeon_tests.rs"]
mod tests;
