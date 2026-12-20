//! The dungeon builder: an old client's `.DG` edited piece by piece (a piece is an object of an octree node:
//! [`dungeon_write`]). As the `.wld` side ([`super::map_edit`]), the tab keeps its edits as a list (Undo drops the
//! last), and each call reads the file again ([`bytes_now`]: its change list's copy when it has one), checks it is
//! still the file the edits began on, and applies them; what the client's reader would refuse is refused. Saved to the
//! change list as one change that Undo takes back whole (the `.DG`, and each lightmap a piece of another dungeon brought
//! along); never in place.
//!
//! Lightmaps: the client reads lightmap `n` of `<folder>\<name>.DG` from `<folder>\<name>\<name>_L<n>.dds` (every real
//! dungeon's set is so), and a mesh names its lightmap by number. A piece of another dungeon brings each of its
//! lightmaps as one more of this dungeon's, the file copied under the next number no file of the client or of its
//! change list has (the count grows to it). One whose file is not in the client is made: a plain lightmap of this
//! dungeon's average light, and the edit's words say so.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::dungeon_write::{Doc, Piece, Source};
use studio_formats::legacy::looks::in_client;
use studio_formats::legacy::{Reader, reader_of};
use studio_formats::texture::import::{Image, Stored, read_image};
use studio_formats::texture::legacy_write::{Own, level0, write_new};
use tauri::AppHandle;

use super::changes::{self, ClientChanges, client_seen, refuse};
use super::glb_replace::{Made, stage};
use super::map_edit::{Saving, bad};
use super::route::bytes_now;
use super::row_files::{entry_now, list_now};
use super::tables::{Part, stage_files};
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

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
    /// The lightmap files a save adds, brought with pieces of other dungeons.
    pub new_lightmaps: Vec<String>,
}

/// Where a brought lightmap's bytes come from: the client's entry, or made here.
enum Bytes {
    Entry(usize),
    Made(Vec<u8>),
}

/// A lightmap of another dungeon brought into this one's set, written as `path`.
struct Brought {
    from: Bytes,
    path: String,
}

/// The lightmaps brought so far, each once: by the other dungeon's entry and its number, this dungeon's number; and the
/// plain lightmap of this dungeon's average light, once made.
#[derive(Default)]
struct Lightmaps {
    by: HashMap<(usize, i32), i32>,
    brought: Vec<Brought>,
    plain: Option<Vec<u8>>,
}

/// The most of a dungeon's own lightmaps read for its average light.
const MOST_LIGHTMAPS_READ: i32 = 16;
/// The side of a plain lightmap.
const PLAIN_SIDE: u32 = 8;

/// The average colour of the lightmaps of the dungeon `title` (of `count`), the first [`MOST_LIGHTMAPS_READ`] that
/// can be read; `None` when none can.
fn average_light(
    state: &AppState,
    id: u64,
    title: &str,
    count: i32,
) -> CommandResult<Option<[u8; 3]>> {
    let (mut sum, mut pixels) = ([0u64; 3], 0u64);
    for n in 0..count.clamp(0, MOST_LIGHTMAPS_READ) {
        let Some(entry) = found(state, id, &lightmap_path(title, n))?.0 else {
            continue;
        };
        let Ok(rgba) = bytes_now(state, id, entry)
            .map_err(|e| e.message)
            .and_then(|b| {
                let image = read_image(&b, "dds").map_err(|e| e.to_string())?;
                level0(&image).map_err(|e| e.to_string())
            })
        else {
            continue;
        };
        for px in rgba.as_chunks::<4>().0 {
            (0..3).for_each(|k| sum[k] += u64::from(px[k]));
            pixels += 1;
        }
    }
    // Each sum is at most 255 times the pixels, so each average fits a byte.
    Ok((pixels > 0).then(|| sum.map(|v| (v / pixels) as u8)))
}

/// A plain lightmap of colour `rgb`: a small DDS the client reads as any other.
fn plain_lightmap(rgb: [u8; 3]) -> CommandResult<Vec<u8>> {
    let pixel = [rgb[0], rgb[1], rgb[2], 255];
    let image = Image {
        width: PLAIN_SIDE,
        height: PLAIN_SIDE,
        stored: Stored::Rgba(vec![pixel.repeat((PLAIN_SIDE * PLAIN_SIDE) as usize)]),
        kind: String::new(),
    };
    Ok(write_new(Own::Dds, &image).map_err(bad)?.bytes)
}

struct Edited {
    title: String,
    seen: String,
    was: [u8; 32],
    bytes: Vec<u8>,
    doc: Doc,
    notes: Vec<String>,
    brought: Vec<Brought>,
}

/// Where the client reads lightmap `n` of the dungeon `title`: `<folder>\<name>\<name>_L<n>.dds`, in the client.
fn lightmap_path(title: &str, n: i32) -> String {
    let path = in_client(title);
    let (folder, file) = path.rsplit_once('\\').unwrap_or(("", path));
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    let at = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}\\")
    };
    format!("{at}{name}\\{name}_L{n}.dds")
}

/// The entry the client reads `path` from now, and whether the change list adds a file of that name.
fn found(state: &AppState, id: u64, path: &str) -> CommandResult<(Option<usize>, bool)> {
    let archive = state.archive(id)?;
    let entry = entry_now(state, &archive, path);
    let list = changes::work_of(state, &archive).and_then(|w| list_now(&archive, &w));
    let added = list.is_ok_and(|l| {
        changes::added(&l.changes).any(|p| in_client(&decode_ansi(p)).eq_ignore_ascii_case(path))
    });
    Ok((entry, added))
}

/// The first of the new names of the lightmaps `brought` that a file of the client or of its change list has now: read
/// again while the list is held, as another edit may have taken one since the builder's edits were applied.
fn taken(
    state: &AppState,
    archive: &OpenArchive,
    work: &Path,
    brought: &[Brought],
) -> CommandResult<Option<String>> {
    let list = list_now(archive, work)?;
    let added = |path: &str| {
        changes::added(&list.changes).any(|p| in_client(&decode_ansi(p)).eq_ignore_ascii_case(path))
    };
    let first = brought
        .iter()
        .find(|b| entry_now(state, archive, &b.path).is_some() || added(&b.path));
    Ok(first.map(|b| b.path.clone()))
}

/// The lightmaps of piece `source` of the dungeon `from` (entry `entry`) brought into `doc` (the dungeon `title`), each
/// under the next number no file of the client or of its change list has: their numbers there by theirs, and words
/// for those made here as their file is not in the client.
fn bring(
    state: &AppState,
    id: u64,
    (title, doc): (&str, &mut Doc),
    (entry, from_title, from): (usize, &str, &Doc),
    source: Source,
    lightmaps: &mut Lightmaps,
) -> CommandResult<(HashMap<i32, i32>, Vec<String>)> {
    let (mut map, mut words) = (HashMap::new(), Vec::new());
    for k in from.piece_lightmaps(source).map_err(bad)? {
        if let Some(&n) = lightmaps.by.get(&(entry, k)) {
            map.insert(k, n);
            continue;
        }
        let mut n = doc.lightmap_count().max(0);
        while n < 1024 && found(state, id, &lightmap_path(title, n))? != (None, false) {
            n += 1;
        }
        let n = doc.add_lightmap_as(n).map_err(bad)?;
        let ours = lightmap_path(title, n);
        let theirs = lightmap_path(from_title, k);
        let from = match found(state, id, &theirs)?.0 {
            Some(file) => Bytes::Entry(file),
            None => {
                let plain = match &lightmaps.plain {
                    Some(made) => made.clone(),
                    None => {
                        let light = average_light(state, id, title, doc.lightmap_count())?;
                        let made = plain_lightmap(light.unwrap_or([255; 3]))?;
                        lightmaps.plain.insert(made).clone()
                    }
                };
                words.push(format!(
                    "its lightmap {theirs} is not in the client, so {ours} was made plain, of this dungeon's average light"
                ));
                Bytes::Made(plain)
            }
        };
        lightmaps.by.insert((entry, k), n);
        lightmaps.brought.push(Brought { from, path: ours });
        map.insert(k, n);
    }
    Ok((map, words))
}

/// Whether `name` names the file the list calls `title`. The client finds its files whatever the case of their
/// letters, and a map's .wld names its dungeon as `World\Dungeon\x.dg` where the folder's list may say
/// `world\dungeon\x.dg`: those are one file.
fn same_file(name: &str, title: &str) -> bool {
    name.eq_ignore_ascii_case(title)
}

/// The file at entry `entry` of client `id` as a dungeon, refused when it is not one or not the file `name`.
pub(super) fn dungeon_at(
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
    if let Some(name) = name.filter(|n| !same_file(n, &title)) {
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

/// The other dungeons read so far, by entry and the name each edit gave: their title and their file.
type Others = HashMap<(usize, Option<String>), (String, Doc)>;

fn apply(
    state: &AppState,
    id: u64,
    (title, doc): (&str, &mut Doc),
    (others, lightmaps): (&mut Others, &mut Lightmaps),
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
            let Some(entry) = from else {
                return doc
                    .place_piece(None, source, at, (quarters, solid), &HashMap::new())
                    .map_err(bad);
            };
            // Kept by entry and name, so each edit's name is checked once.
            let (from_title, other) = &*match others.entry((entry, from_name.clone())) {
                Entry::Occupied(o) => o.into_mut(),
                Entry::Vacant(v) => {
                    let (t, bytes) = dungeon_at(state, id, entry, from_name.as_deref())?;
                    v.insert((t, Doc::parse(&bytes).map_err(bad)?))
                }
            };
            let from = (entry, from_title.as_str(), other);
            let (map, made) = bring(state, id, (title, doc), from, source, lightmaps)?;
            let mut words = doc
                .place_piece(Some(other), source, at, (quarters, solid), &map)
                .map_err(bad)?;
            if !made.is_empty() {
                words.push_str(&format!(" Made: {}.", made.join("; ")));
            }
            return Ok(words);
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
    let (mut others, mut lightmaps) = (HashMap::new(), Lightmaps::default());
    let mut notes = Vec::new();
    for (n, op) in ops.iter().enumerate() {
        let kept = (&mut others, &mut lightmaps);
        let words = apply(state, id, (&title, &mut doc), kept, op).map_err(|e| CommandError {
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
        brought: lightmaps.brought,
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
        new_lightmaps: e.brought.into_iter().map(|b| b.path).collect(),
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
    if !same_file(name, &listed.pack.display_name(entry)) {
        return Err(CommandError::new(
            "conflict",
            format!("{name} is not at its place in the folder's list any more: nothing was saved."),
        ));
    }
    let changes = match e.brought.is_empty() {
        true => {
            let part = Part {
                entry,
                was: e.was,
                bytes: e.bytes,
            };
            stage_files(state, id, vec![part])?
        }
        false => Some(stage_with_lightmaps(state, &listed, id, (entry, &e))?),
    };
    drop(listed);
    Ok(DungeonSaved {
        message: format!(
            "{} is saved in the change list: save the client to write it into data.saf.",
            e.title
        ),
        changes,
    })
}

/// The `.DG` (entry `entry`) and the lightmaps `e` brought, staged as one change while the list is held; refused, with
/// nothing staged, when the `.DG` is not the file the edits began on any more.
fn stage_with_lightmaps(
    state: &AppState,
    archive: &OpenArchive,
    id: u64,
    (entry, e): (usize, &Edited),
) -> CommandResult<ClientChanges> {
    let work = changes::work_of(state, archive)?;
    let _held = changes::hold(&work)?;
    if sha256(&bytes_now(state, id, entry)?) != e.was {
        return Err(refuse(format!(
            "{} is not the file it was read from any more: nothing was staged.",
            e.title
        )));
    }
    if let Some(name) = taken(state, archive, &work, &e.brought)? {
        return Err(refuse(format!(
            "The lightmap's new name {name} is a file of the client or the change list now: nothing was staged. Save again: it is brought under the next free name."
        )));
    }
    let mut files = vec![Made {
        path: in_client(&e.title).to_owned(),
        entry: Some(entry),
        bytes: e.bytes.clone(),
    }];
    for b in &e.brought {
        let bytes = match &b.from {
            Bytes::Entry(from) => bytes_now(state, id, *from)?,
            Bytes::Made(made) => made.clone(),
        };
        files.push(Made {
            path: b.path.clone(),
            entry: None,
            bytes,
        });
    }
    stage(&work, archive, id, &files)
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
