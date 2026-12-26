//! A client's setup: beside the client, the old server's `Data` folder and the connections to its
//! databases, shown under the Server and Databases roots of the client's view. Kept in the client's place, as
//! `setup.json` in its work folder, so the client opened again, from Recent too, brings them back. Nothing is
//! written into the server's folder here: a link looks only for its marks ([`super::server`]).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use tauri::AppHandle;

use super::places;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::state::on_state;

const SETUP_FILE: &str = "setup.json";

/// One change of a setup at a time: two read-change-writes at once would drop the first one's change. A move of the
/// client's work into its project holds it too, so no change is written into the folder it leaves.
pub(super) static CHANGING: Mutex<()> = Mutex::new(());

#[cfg(test)]
thread_local! {
    /// Test seam: called in a setup change between its read and its write.
    pub(super) static AFTER_READ: std::cell::RefCell<Option<Box<dyn Fn()>>> = const { std::cell::RefCell::new(None) };
}

/// What a client's setup keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    /// The old server's `Data` folder linked to the client.
    #[serde(default)]
    pub server: Option<PathBuf>,
    /// The connections to the old server's databases, never with a password.
    #[serde(default)]
    pub connections: Vec<Connection>,
    /// Where a monster's window takes the server's values from, once the user chose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monster_source: Option<MonsterSource>,
    /// The code page chosen for this client's texts, by its label; none leaves it to what the texts say
    /// ([`super::route::page_of`]). Kept here, in the client's own place, so it is no other client's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_page: Option<String>,
    /// The code page chosen by hand for single tables of this client, by the table's path in the client, in small
    /// letters; it comes before the client's own ([`super::route::page_of::of_table`]).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub table_pages: std::collections::BTreeMap<String, String>,
}

/// What holds a monster's stats, money and drops, which the client's own list does not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MonsterSource {
    /// One of the client's connections.
    Database { connection: Connection },
    /// A monsterEx.SData of the client, by its name there.
    Client { name: String },
    /// One on the disk.
    File { path: PathBuf },
}

/// A connection to one of the old server's databases: engine, host, port, database (`PS_GameDefs`) and user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub engine: Engine,
    pub host: String,
    pub port: u16,
    pub database: String,
    /// Empty for SQL Server's Windows sign-in, which sends no password the studio holds.
    pub user: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Engine {
    SqlServer,
    Postgres,
    /// A file on this PC: `database` is its path; no host, port or user.
    Sqlite,
}

/// What a connection is doing: open read only ([`super::db`]), or Writing, switched on for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    Offline,
    ReadOnly,
    Writing,
}

/// The server folder as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerFolder {
    pub path: PathBuf,
    /// The folder's name (`Data`).
    pub name: String,
    /// Why it cannot be found, or `None`.
    pub gone: Option<String>,
}

/// A connection as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionView {
    #[serde(flatten)]
    pub connection: Connection,
    pub state: ConnectionState,
}

/// A client's setup as its view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupView {
    pub server: Option<ServerFolder>,
    pub connections: Vec<ConnectionView>,
}

/// The setup of the client open as `id`.
#[tauri::command]
pub async fn legacy_setup(app: AppHandle, id: u64) -> CommandResult<SetupView> {
    on_state(&app, move |state| setup_of(state, id)).await
}

/// Choose: links the old server's `Data` folder `path` to the client open as `id`, replacing a linked one. Off the
/// window's thread, as a network path can be slow.
#[tauri::command]
pub async fn legacy_setup_server(
    app: AppHandle,
    id: u64,
    path: PathBuf,
) -> CommandResult<SetupView> {
    on_state(&app, move |state| choose_server(state, id, &path)).await
}

/// A folder dropped while the Server root is shown: links `path` to the client open as `id` only when no folder is
/// linked (one that cannot be seen now included). It never replaces: it has no way to.
#[tauri::command]
pub async fn legacy_setup_drop(app: AppHandle, id: u64, path: PathBuf) -> CommandResult<SetupView> {
    on_state(&app, move |state| drop_server(state, id, &path)).await
}

/// Unlinks the server folder of the client open as `id`.
#[tauri::command]
pub async fn legacy_setup_unlink(app: AppHandle, id: u64) -> CommandResult<SetupView> {
    on_state(&app, move |state| unlink_server(state, id)).await
}

/// "Reveal in File Explorer": the folder of the client open as `id` in Windows' file window. The page names no path:
/// only an open client's own folder is ever shown.
#[tauri::command]
pub async fn legacy_client_show(app: AppHandle, id: u64) -> CommandResult<()> {
    on_state(&app, move |state| {
        crate::process::show_folder(&super::client_folder(state, id)?)
    })
    .await
}

/// [`legacy_setup`] on the app state.
pub(crate) fn setup_of(state: &AppState, id: u64) -> CommandResult<SetupView> {
    let work = work_of(state, id)?;
    Ok(view(&work, read(&work)?))
}

/// Links `path`, replacing a linked folder (there or not) only when `replace` ([`choose_server`], [`drop_server`]). The
/// folder is only recorded: nothing in it is written. A client's folder is refused: one holding data.sah or data.saf at
/// its top (one look at each name, no listing), or the open client's own, whatever its index is named; so is one that
/// is not an old server's `Data` ([`super::server::refused_folder`]). The folder linked already, in any letter case, is
/// kept as it was linked.
fn link_server(state: &AppState, id: u64, path: &Path, replace: bool) -> CommandResult<SetupView> {
    let work = work_of(state, id)?;
    let folder = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    if !folder.is_dir() {
        return Err(CommandError::new(
            "invalid_input",
            format!(
                "{} is not a folder: choose the old server's Data folder",
                folder.display()
            ),
        ));
    }
    let own = state.archive(id)?.canonical.parent().map(Path::to_path_buf);
    if ["data.sah", "data.saf"]
        .iter()
        .any(|file| studio_formats::disk::below(&folder, file).is_file())
        || own == Some(crate::commands::archive::canonical(&folder))
    {
        return Err(CommandError::new(
            "invalid_input",
            format!(
                "{} is an old client's folder, not the old server's Data folder. Nothing was linked.",
                folder.display()
            ),
        ));
    }
    // Not an old server's Data folder.
    if let Some(why) = super::server::refused_link(state, &folder) {
        return Err(CommandError::new(
            "invalid_input",
            format!("{why} Nothing was linked."),
        ));
    }
    change(&work, |setup| match &setup.server {
        Some(linked) if same_folder(linked, &folder) => Ok(()),
        Some(linked) if !replace => Err(CommandError::new(
            "invalid_input",
            format!(
                "This client's server folder is {} already: a drop fills only an empty Server root. Unlink it from \
                 the Server menu first, or replace it with Choose there.",
                linked.display()
            ),
        )),
        _ => {
            setup.server = Some(folder);
            Ok(())
        }
    })
}

/// Whether `a` and `b` name one folder: Windows, and only it, reads a path in any letter case.
fn same_folder(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        Path::new(&a.to_string_lossy().to_lowercase())
            == Path::new(&b.to_string_lossy().to_lowercase())
    } else {
        a == b
    }
}

/// [`legacy_setup_server`] on the app state: links `path`, replacing a linked folder.
pub(crate) fn choose_server(state: &AppState, id: u64, path: &Path) -> CommandResult<SetupView> {
    link_server(state, id, path, true)
}

/// [`legacy_setup_drop`] on the app state: links `path` only when no folder is linked.
pub(crate) fn drop_server(state: &AppState, id: u64, path: &Path) -> CommandResult<SetupView> {
    link_server(state, id, path, false)
}

/// [`legacy_setup_unlink`] on the app state.
pub(crate) fn unlink_server(state: &AppState, id: u64) -> CommandResult<SetupView> {
    change(&work_of(state, id)?, |setup| {
        setup.server = None;
        Ok(())
    })
}

/// The work folder of the client open as `id`: its place's, where its setup is kept.
pub(super) fn work_of(state: &AppState, id: u64) -> CommandResult<PathBuf> {
    let archive = state.archive(id)?;
    Ok(places::folder(
        places::profile(state)?,
        &places::id_of(&archive.canonical),
    ))
}

/// The setup kept in `work`; none yet is an empty one. One that cannot be read is refused and left as it is.
pub(super) fn read(work: &Path) -> CommandResult<Setup> {
    let file = work.join(SETUP_FILE);
    let unread = |e: &dyn std::fmt::Display| {
        CommandError::new(
            "invalid_data",
            format!(
                "{} cannot be read: {e}; it is left as it is",
                file.display()
            ),
        )
    };
    match std::fs::read_to_string(&file) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| unread(&e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Setup::default()),
        Err(e) => Err(unread(&e)),
    }
}

/// Reads the setup kept in `work`, changes it with `edit` and keeps it, one change at a time; a refusal keeps nothing.
pub(super) fn change(
    work: &Path,
    edit: impl FnOnce(&mut Setup) -> CommandResult<()>,
) -> CommandResult<SetupView> {
    // The list's hold first, in the order a move takes them. Its folder lock keeps another studio's setup change
    // or move from crossing this one, which setup's lock alone, one per process, never did. Its refusal names the holder
    // This studio's own job or another program.
    let _held = super::hold::hold(work)?;
    // The setup is written whole or not at all: a panic in another change, or in a move, leaves nothing half
    // done.
    let _one = CHANGING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut setup = read(work)?;
    #[cfg(test)]
    AFTER_READ.with(|hook| hook.borrow().as_ref().map(|hook| hook()));
    edit(&mut setup)?;
    let text = serde_json::to_string_pretty(&setup).map_err(|e| {
        CommandError::new("internal", format!("the setup could not be written: {e}"))
    })?;
    write_atomically(&work.join(SETUP_FILE), text.as_bytes())?;
    Ok(view(work, setup))
}

/// `setup` (kept in `work`) as the view shows it: a server folder that is not there any more says so; each connection
/// open or Offline.
fn view(work: &Path, setup: Setup) -> SetupView {
    SetupView {
        server: setup.server.map(|path| ServerFolder {
            name: path.file_name().map_or_else(
                || path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            ),
            gone: (!path.is_dir()).then(|| format!("{} is not there any more", path.display())),
            path,
        }),
        connections: setup
            .connections
            .into_iter()
            .map(|connection| ConnectionView {
                state: super::db::state_of(work, &connection),
                connection,
            })
            .collect(),
    }
}
