//! An old client's map tab (its server `.svmap` and its client `.wld`): its history, saved copies, take back, bring
//! back, problems, notes and outline ([`studio_world`]). Everything is kept in `%LOCALAPPDATA%\Data Studio\world\<client>\map-<n>`,
//! never in the client's or the server's files.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::tables::{TableDocument, server_map};
use studio_formats::world::scene::WorldModel;
use studio_formats::world::svmap;
use studio_world::{Entry, Half, Note, Notes, Outline, Outlines, Problem, Store};
use tauri::AppHandle;

use crate::commands::table_files::FileFormat;
use crate::commands::tables::{TableState, state_of, with_doc, with_edit};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::ClientChanges;
use crate::legacy::map_edit::{Op, edited_bytes, stage_kept};
use crate::legacy::places;
use crate::legacy::route::bytes_now;
use crate::legacy::tables::Part;
use crate::server_maps::number_of;
use crate::state::{AppState, on_state};

/// A map tab: its server map's table, and its client's `.wld` when it has one.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapRef {
    pub(crate) table_id: u64,
    pub(crate) archive_id: Option<u64>,
    pub(crate) entry: Option<usize>,
}

impl MapRef {
    fn client(self) -> Option<(u64, usize)> {
        self.archive_id.zip(self.entry)
    }
}

/// What a take back or a bring back did: the server table's state when its half came back, the change list when the
/// client's did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BroughtBack {
    message: String,
    table: Option<TableState>,
    changes: Option<ClientChanges>,
    /// The halves that went back.
    applied: Vec<Half>,
    /// A half asked for did not go back: `message` says which and why.
    partial: bool,
}

/// One half of a version compared with the map now.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    half: Half,
    changes: Vec<studio_world::Change>,
    more: usize,
}

pub(crate) fn refuse(words: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", words)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |t| t.as_millis().try_into().unwrap_or(u64::MAX))
}

/// The map's own folder: by its client (the tab's, or the one its table is in), else by its server folder.
pub(crate) fn folder(state: &AppState, m: MapRef) -> CommandResult<PathBuf> {
    let (path, own) = with_doc(state, m.table_id, |doc| {
        let file = doc
            .file
            .as_ref()
            .filter(|f| matches!(f.format, FileFormat::ServerMap));
        Ok((file.map(|f| f.data.path.clone()), doc.archive_id))
    })?;
    let path = path.ok_or_else(|| refuse("This tab is not a server map"))?;
    let number = number_of(&path)
        .ok_or_else(|| refuse("The map's file name does not start with its number"))?;
    let key = match m.archive_id.or((own != 0).then_some(own)) {
        Some(id) => places::id_of(&state.archive(id)?.canonical),
        None => {
            let parent = path
                .parent()
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            format!("server-{}", hex::encode(&sha256(parent.as_bytes())[..8]))
        }
    };
    let profile = places::profile(state)?;
    Ok(profile
        .join(crate::edition::NAME)
        .join("world")
        .join(key)
        .join(format!("map-{number}")))
}

/// The server half as its table holds it; with `saved`, `None` while it has edits that are not saved.
pub(crate) fn server_now(
    state: &AppState,
    table_id: u64,
    saved: bool,
) -> CommandResult<Option<Vec<u8>>> {
    with_doc(state, table_id, |doc| {
        let file = doc
            .file
            .as_ref()
            .filter(|f| matches!(f.format, FileFormat::ServerMap));
        let file = file.ok_or_else(|| refuse("This tab is not a server map"))?;
        if saved && doc.session.dirty() {
            return Ok(None);
        }
        crate::server_maps::bytes_of(&doc.session, file.map_base(&doc.session)).map(Some)
    })
}

/// The client half as the change list holds it, else as the client does.
fn client_now(state: &AppState, m: MapRef) -> CommandResult<Option<Vec<u8>>> {
    m.client()
        .map(|(id, entry)| bytes_now(state, id, entry))
        .transpose()
}

pub(crate) fn now_of(
    state: &AppState,
    m: MapRef,
    half: Half,
    saved: bool,
) -> CommandResult<Option<Vec<u8>>> {
    match half {
        Half::Server => server_now(state, m.table_id, saved),
        Half::Client => client_now(state, m),
    }
}

pub(crate) fn store_of(state: &AppState, m: MapRef) -> CommandResult<(Store, Vec<Entry>)> {
    let store = Store::new(folder(state, m)?);
    let entries = store.entries().map_err(refuse)?;
    Ok((store, entries))
}

/// The server half, read and checked, ready to go back: its document and its size and walls.
struct ServerReady {
    doc: TableDocument,
    walls: Option<(u32, Vec<u8>)>,
}

/// Reads the copy `bytes` of the server half; refused while the table has edits that are not saved.
fn ready_server(state: &AppState, table_id: u64, bytes: &[u8]) -> CommandResult<ServerReady> {
    let doc = server_map::open(bytes)
        .map_err(|e| refuse(format!("The kept copy cannot be read: {e}")))?;
    let walls = svmap::read(bytes).map(|m| (m.size, m.walls)).ok();
    if with_doc(state, table_id, |doc| Ok(doc.session.dirty()))? {
        return Err(refuse(SERVER_HELD));
    }
    Ok(ServerReady { doc, walls })
}

const SERVER_HELD: &str =
    "The server map has edits that are not saved: save them or undo them first";
const CLIENT_HELD: &str =
    "The client's map has edits that are not saved here: save or undo them first";

/// Puts the server half in its table as an edit to save; refused while it has edits that are not saved.
fn put_server(
    state: &AppState,
    table_id: u64,
    ready: ServerReady,
) -> CommandResult<(TableState, bool)> {
    with_edit(state, table_id, |t| {
        if t.session.dirty() {
            return Err(refuse(SERVER_HELD));
        }
        let kept = t
            .file
            .as_ref()
            .and_then(|f| svmap::read(f.map_base(&t.session)).ok())
            .map(|m| (m.size, m.walls));
        t.session.replace(ready.doc);
        t.session.mark_unsaved();
        Ok((state_of(&t.session), kept != ready.walls))
    })
}

/// The copy `bytes` of the client's `.wld`, ready to stage over the change list's file as it is now; `None` when they
/// are the same. Refused while the tab holds edits of it that are not saved (`client_held`), which staging would lose.
fn ready_client(
    state: &AppState,
    m: MapRef,
    client_held: bool,
    bytes: Vec<u8>,
) -> CommandResult<Option<(u64, Part, Vec<u8>)>> {
    if client_held {
        return Err(refuse(CLIENT_HELD));
    }
    let (id, entry) = m
        .client()
        .ok_or_else(|| refuse("This map has no client's map open"))?;
    let now = bytes_now(state, id, entry)?;
    Ok((now != bytes).then(|| {
        let was = sha256(&now);
        (id, Part { entry, was, bytes }, now)
    }))
}

/// Puts the copy `sha` of each half back. Every copy is read and checked before either half goes back; the client's
/// goes first, and when the server's then fails the answer says so and keeps the change list the client's made.
fn put_back(
    state: &AppState,
    m: MapRef,
    store: &Store,
    wanted: &[(Half, String)],
    client_held: bool,
) -> CommandResult<BroughtBack> {
    let (mut server, mut client) = (None, None);
    for (half, sha) in wanted {
        let bytes = store.copy(*half, sha).map_err(refuse)?;
        match half {
            Half::Server => server = Some(ready_server(state, m.table_id, &bytes)?),
            Half::Client => client = Some(ready_client(state, m, client_held, bytes)?),
        }
    }
    let mut out = BroughtBack {
        message: String::new(),
        table: None,
        changes: None,
        applied: Vec::new(),
        partial: false,
    };
    let mut words = Vec::new();
    // What the list held before the version took its place, kept as a save of the map keeps it.
    let mut kept = String::new();
    if let Some(part) = client {
        if let Some((id, part, now)) = part {
            (out.changes, kept) = stage_kept(state, id, part, &now)?;
        }
        out.applied.push(Half::Client);
        words.push(
            "The client's map is back as it was, in the change list: save the client to write it.",
        );
    }
    if let Some(ready) = server {
        let (table, walls) = match put_server(state, m.table_id, ready) {
            Ok(done) => done,
            Err(e) if !out.applied.is_empty() => {
                out.partial = true;
                out.message = format!(
                    "The client's map is back as it was, in the change list, but the server map was not brought back: {}{kept}",
                    e.message
                );
                return Ok(out);
            }
            Err(e) => return Err(e),
        };
        out.table = Some(table);
        out.applied.insert(0, Half::Server);
        words.insert(0, match walls {
            true => "The server map is back as it was, but for its size and walls, which stay as the file has them: Save writes it.",
            false => "The server map is back as it was: Save writes it.",
        });
    }
    out.message = format!("{}{kept}", words.join(" "));
    Ok(out)
}

/// Puts `bytes`, a server map kept outside the history (the edits a tab had not saved, world_unsaved.rs), in the table
/// as an edit to save; refused while the table has edits that are not saved.
pub(crate) fn put_server_bytes(
    state: &AppState,
    m: MapRef,
    bytes: &[u8],
) -> CommandResult<BroughtBack> {
    let ready = ready_server(state, m.table_id, bytes)?;
    let (table, walls) = put_server(state, m.table_id, ready)?;
    let message = match walls {
        true => {
            "The server map's edits are back, but for its size and walls, which stay as the file has them: Save writes them."
        }
        false => "The server map's edits are back: Save writes them.",
    };
    Ok(BroughtBack {
        message: message.to_owned(),
        table: Some(table),
        changes: None,
        applied: vec![Half::Server],
        partial: false,
    })
}

/// Every record of the map, newest first.
#[tauri::command]
pub async fn world_history(app: AppHandle, map: MapRef) -> CommandResult<Vec<Entry>> {
    on_state(&app, move |state| {
        let (_, mut entries) = store_of(state, map)?;
        entries.reverse();
        Ok(entries)
    })
    .await
}

/// Records the halves as saved now: each one that changed since its last copy. The tab calls it when it opens and after
/// each Save; a server map with edits not saved is not recorded.
#[tauri::command]
pub async fn world_record(app: AppHandle, map: MapRef) -> CommandResult<Recorded> {
    on_state(&app, move |state| record(state, map)).await
}

/// What [`world_record`] kept, and what the user is told besides: the walked mark that had to be written anew.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recorded {
    pub entry: Option<Entry>,
    pub note: Option<String>,
}

/// [`world_record`] on the app state.
pub(crate) fn record(state: &AppState, map: MapRef) -> CommandResult<Recorded> {
    let store = Store::new(folder(state, map)?);
    let server = server_now(state, map.table_id, true)?;
    let client = client_now(state, map)?;
    let at = now_ms();
    let entry = store
        .record(at, [server.as_deref(), client.as_deref()])
        .map_err(refuse)?;
    // An edit of the walls, areas, portals or ground marks the map as not walked since (world_proof.rs). The entry is
    // stored already: a mark that cannot be read is written anew, red, rather than failing the record.
    let mut note = None;
    if let Some(e) = &entry {
        let walked = studio_world::Walked::new(store.dir().to_path_buf());
        if let Err(why) = walked.saved(at, e) {
            note = Some(match walked.saved_anew(at, e) {
                Ok(_) => format!(
                    "The map's walked mark could not be read ({why}): it is written anew, red until the map is walked"
                ),
                Err(again) => format!(
                    "The save is in the map's history, but its walked mark could not be kept: {again}"
                ),
            });
        }
    }
    Ok(Recorded { entry, note })
}

/// Keeps a snapshot named `name`: the map as saved now, both halves, as a record of its own that stays when the
/// oldest saves go. What changed since the last record is recorded first, as a save's is. The history, newest first.
#[tauri::command]
pub async fn world_snapshot(
    app: AppHandle,
    map: MapRef,
    name: String,
) -> CommandResult<Vec<Entry>> {
    on_state(&app, move |state| snapshot(state, map, &name)).await
}

/// [`world_snapshot`] on the app state.
pub(crate) fn snapshot(state: &AppState, map: MapRef, name: &str) -> CommandResult<Vec<Entry>> {
    let store = Store::new(folder(state, map)?);
    // Asked first: a snapshot that is refused keeps nothing, the save's record before it included.
    store.snapshot_allowed(name).map_err(refuse)?;
    let server = server_now(state, map.table_id, true)?;
    let client = client_now(state, map)?;
    if server.is_none() && client.is_none() {
        return Err(refuse("There is nothing of this map to keep"));
    }
    record(state, map)?;
    store
        .snapshot(now_ms(), [server.as_deref(), client.as_deref()], name)
        .map_err(refuse)?;
    let mut entries = store.entries().map_err(refuse)?;
    entries.reverse();
    Ok(entries)
}

/// Gives the snapshot `id` another name, or with an empty name makes it a record like any other (it then goes with
/// the oldest when the history is full). The history, newest first.
#[tauri::command]
pub async fn world_snapshot_name(
    app: AppHandle,
    map: MapRef,
    id: u64,
    name: String,
) -> CommandResult<Vec<Entry>> {
    on_state(&app, move |state| {
        let mut entries = Store::new(folder(state, map)?)
            .name_snapshot(id, &name)
            .map_err(refuse)?;
        entries.reverse();
        Ok(entries)
    })
    .await
}

/// What the map's history holds on the disk: its saves' records, its snapshots, the copies and their size.
#[tauri::command]
pub async fn world_kept(app: AppHandle, map: MapRef) -> CommandResult<studio_world::Usage> {
    on_state(&app, move |state| {
        Store::new(folder(state, map)?).usage().map_err(refuse)
    })
    .await
}

/// Keeps the newest `keep` saves of the map's history, every snapshot, and each half as it was just before the
/// oldest save left; the older saves' records and copies are removed. What the history holds after.
#[tauri::command]
pub async fn world_trim(
    app: AppHandle,
    map: MapRef,
    keep: usize,
) -> CommandResult<studio_world::Usage> {
    on_state(&app, move |state| {
        Store::new(folder(state, map)?).trim(keep).map_err(refuse)
    })
    .await
}

/// What changed in each half from version `id` to the map now (the server map with its edits not saved).
#[tauri::command]
pub async fn world_compare(app: AppHandle, map: MapRef, id: u64) -> CommandResult<Vec<Compared>> {
    on_state(&app, move |state| {
        let (store, entries) = store_of(state, map)?;
        let mut out = Vec::new();
        for half in Half::BOTH {
            let (Some(sha), Some(now)) = (
                Store::sha_at(&entries, id, half),
                now_of(state, map, half, false)?,
            ) else {
                continue;
            };
            let (changes, more) = store.changed(half, &sha, &now);
            out.push(Compared {
                half,
                changes,
                more,
            });
        }
        Ok(out)
    })
    .await
}

/// Brings back the halves `halves` as they were at version `id`. `client_held`: the tab holds edits of the client's map
/// that are not saved, so that half is refused.
#[tauri::command]
pub async fn world_bring_back(
    app: AppHandle,
    map: MapRef,
    id: u64,
    halves: Vec<Half>,
    client_held: bool,
) -> CommandResult<BroughtBack> {
    on_state(&app, move |state| {
        let (store, entries) = store_of(state, map)?;
        let mut wanted = Vec::new();
        for half in Half::BOTH.into_iter().filter(|h| halves.contains(h)) {
            let sha = Store::sha_at(&entries, id, half)
                .ok_or_else(|| refuse(format!("That version has no copy of {}", half.name())))?;
            wanted.push((half, sha));
        }
        put_back(state, map, &store, &wanted, client_held)
    })
    .await
}

/// Takes back the save `id`: each half it changed goes back to its copy before it, while that half is still as the save
/// left it. `client_held`: the tab holds edits of the client's map that are not saved, so that half is refused.
#[tauri::command]
pub async fn world_take_back(
    app: AppHandle,
    map: MapRef,
    id: u64,
    client_held: bool,
) -> CommandResult<BroughtBack> {
    on_state(&app, move |state| take_back(state, map, id, client_held)).await
}

/// [`world_take_back`] on the app state.
pub(crate) fn take_back(
    state: &AppState,
    map: MapRef,
    id: u64,
    client_held: bool,
) -> CommandResult<BroughtBack> {
    let (store, entries) = store_of(state, map)?;
    let entry = entries
        .iter()
        .find(|e| e.id == id)
        .ok_or_else(|| refuse("That save is not in the history any more"))?;
    if !entry.name.is_empty() {
        return Err(refuse(
            "A snapshot is not a save: there is nothing to take back. Versions brings a snapshot back.",
        ));
    }
    let mut wanted = Vec::new();
    for half in Half::BOTH {
        let Some(saved) = entry.half(half) else {
            continue;
        };
        let before = Store::sha_before(&entries, id, half).ok_or_else(|| {
            refuse(format!(
                "This is the first copy of {}: there is nothing before it to go back to",
                half.name()
            ))
        })?;
        let now = now_of(state, map, half, true)?.map(|b| hex::encode(sha256(&b)));
        if now.as_deref() != Some(saved.sha.as_str()) {
            return Err(refuse(format!(
                "{} changed after this save (or has edits that are not saved): nothing was taken back. Versions compares and brings back a whole copy.",
                capital(half.name())
            )));
        }
        wanted.push((half, before));
    }
    put_back(state, map, &store, &wanted, client_held)
}

pub(crate) fn capital(words: &str) -> String {
    let mut c = words.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// What is wrong with the map now: the server map with its edits not saved, and the client's with the tab's edits `ops`
/// over the file `base` names.
#[tauri::command]
pub async fn world_problems(
    app: AppHandle,
    map: MapRef,
    base: Option<String>,
    ops: Vec<Op>,
) -> CommandResult<Vec<Problem>> {
    on_state(&app, move |state| {
        let server = with_doc(state, map.table_id, |doc| {
            let file = doc
                .file
                .as_ref()
                .filter(|f| matches!(f.format, FileFormat::ServerMap));
            let file = file.ok_or_else(|| refuse("This tab is not a server map"))?;
            server_map::map_of(&doc.session.doc, file.map_base(&doc.session))
                .map_err(|e| refuse(e.to_string()))
        })?;
        let mut unread = None;
        let world = match map.client() {
            None => None,
            Some((id, entry)) => {
                let bytes = match ops.is_empty() {
                    true => bytes_now(state, id, entry)?,
                    false => edited_bytes(state, id, entry, base.as_deref(), ops)?,
                };
                match studio_formats::legacy::world::read("map.wld", &bytes, false) {
                    Ok(o) => match o.value {
                        WorldModel::World(w) => Some(w),
                        _ => None,
                    },
                    Err(e) => {
                        unread = Some(e.to_string());
                        None
                    }
                }
            }
        };
        let maps: Option<BTreeSet<u32>> = match map.archive_id {
            Some(id) => Some(
                crate::legacy::map_sources::list(state, id)?
                    .into_iter()
                    .map(|r| r.number)
                    .collect(),
            ),
            None => None,
        };
        let mut found = studio_world::problems(Some(&server), world.as_ref(), maps.as_ref());
        let mut other = crate::server_maps::walls::other_walls(state, map.table_id)?;
        let number = crate::server_maps::walls::number(state, map.table_id)?;
        found.extend(studio_world::wall_problems(&server, number, &mut other));
        if let Some((id, entry)) = map.client() {
            found.extend(crate::legacy::map_edit::rows_past_problems(
                state, id, entry,
            )?);
        }
        if let Some(why) = unread {
            let words = format!("The client's map cannot be read, so it was not checked: {why}");
            found.insert(
                0,
                Problem {
                    half: Half::Client,
                    list: String::new(),
                    row: 0,
                    rule: "unreadable",
                    words,
                    error: true,
                },
            );
        }
        Ok(found)
    })
    .await
}

fn notes_of(state: &AppState, map: MapRef) -> CommandResult<Notes> {
    Ok(Notes::new(folder(state, map)?))
}

/// The map's notes, oldest first.
#[tauri::command]
pub async fn world_notes(app: AppHandle, map: MapRef) -> CommandResult<Vec<Note>> {
    on_state(&app, move |state| {
        notes_of(state, map)?.list().map_err(refuse)
    })
    .await
}

/// Pins a note at `x`, `z` of the map.
#[tauri::command]
pub async fn world_note_add(
    app: AppHandle,
    map: MapRef,
    x: f32,
    z: f32,
    text: String,
) -> CommandResult<Vec<Note>> {
    on_state(&app, move |state| {
        notes_of(state, map)?
            .add(now_ms(), x, z, &text)
            .map_err(refuse)
    })
    .await
}

/// Marks note `id` done or open, or takes it out.
#[tauri::command]
pub async fn world_note_set(
    app: AppHandle,
    map: MapRef,
    id: u64,
    done: Option<bool>,
    remove: bool,
) -> CommandResult<Vec<Note>> {
    on_state(&app, move |state| {
        notes_of(state, map)?.set(id, done, remove).map_err(refuse)
    })
    .await
}

fn outline_of(state: &AppState, map: MapRef) -> CommandResult<Outlines> {
    Ok(Outlines::new(folder(state, map)?))
}

/// The map's outline as the user arranged it: its folders, labels and grouping.
#[tauri::command]
pub async fn world_outline(app: AppHandle, map: MapRef) -> CommandResult<Outline> {
    on_state(&app, move |state| {
        outline_of(state, map)?.list().map_err(refuse)
    })
    .await
}

/// Keeps `outline` as the map's, and gives back what was written.
#[tauri::command]
pub async fn world_outline_set(
    app: AppHandle,
    map: MapRef,
    outline: Outline,
) -> CommandResult<Outline> {
    on_state(&app, move |state| {
        outline_of(state, map)?.set(outline).map_err(refuse)
    })
    .await
}

#[cfg(test)]
#[path = "world_store_tests.rs"]
mod tests;
