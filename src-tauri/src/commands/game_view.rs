//! The game view's commands, driven by the page's [Studio | Game] switch. The work is in
//! [`crate::game_view`]; each command runs on a blocking thread, as a request waits up to 5 s (`open` 30 s) for the
//! view tool.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use tauri::ipc::Response;
use tauri::webview::Color;
use tauri::{AppHandle, Emitter, Manager, Webview, WebviewWindow};

use crate::commands::project::blocking;
use crate::error::{CommandError, CommandResult};
use crate::game_view::actor_source::{ActorSource, actor_source, actor_walls};
use crate::game_view::edits::{self, Edits};
use crate::game_view::protocol::{Actor, Hit, Look, Op, Picked};
use crate::game_view::service::Service;
use crate::game_view::{
    CompositorSink, FileView, GameFile, GameViewInfo, bundled, data_root, file_args, file_view,
    not_saved_why, tool_path,
};
use crate::prefs;
use crate::state::AppState;

const NO_TOOL: &str = "No view tool found. Settings names it.";

/// The page's 3D box in device pixels.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The app's game view service; its events go to the page as `game-view-state`, and its installed actor lists as
/// `game-view-actors`.
pub fn service(app: AppHandle) -> Service {
    let to = app.clone();
    Service::new(Arc::new(move |state| {
        let _ = app.emit("game-view-state", state);
    }))
    .with_actors(Arc::new(move |installed| {
        let _ = to.emit("game-view-actors", installed);
    }))
}

fn main_window(app: &AppHandle) -> CommandResult<WebviewWindow> {
    app.get_webview_window("main")
        .ok_or_else(|| CommandError::new("internal", "the studio's window is gone"))
}

#[cfg(windows)]
fn hwnd(window: &WebviewWindow) -> CommandResult<isize> {
    let hwnd = window
        .hwnd()
        .map_err(|e| CommandError::new("internal", e.to_string()))?;
    Ok(hwnd.0 as isize)
}

#[cfg(not(windows))]
fn hwnd(_window: &WebviewWindow) -> CommandResult<isize> {
    Err(CommandError::new(
        "unsupported",
        "the game view runs on Windows only",
    ))
}

/// The view tool Settings names, else the bundled one; and whether the studio has one bundled.
fn the_tool(app: &AppHandle, view_tool: Option<PathBuf>) -> CommandResult<(PathBuf, bool)> {
    let resources = app
        .path()
        .resource_dir()
        .map_err(|e| CommandError::new("io", e.to_string()))?;
    Ok((tool_path(view_tool, &resources), bundled(&resources)))
}

fn ask(app: &AppHandle, op: Op) -> CommandResult<crate::game_view::protocol::Answer> {
    app.state::<Service>().request(op)
}

/// Opens map `map` at world revision `revision` in the view tool, starting it when none runs, at `x`, `z`: the studio
/// camera's look point. The source is the archive or folder the studio reads the map from, or with `file` (the
/// old-client map page) that world file's own client, drawn with the page's `edits` as Save would stage
/// them, or as saved with the words why.
#[tauri::command]
pub async fn game_view_start(
    app: AppHandle,
    map: u16,
    revision: u64,
    x: f32,
    z: f32,
    file: GameFile,
    edits: Option<Edits>,
) -> CommandResult<GameViewInfo> {
    blocking(move || {
        let state = app.state::<AppState>();
        let prefs = prefs::load(&prefs::config_dir()?)?;
        let (tool, bundled) = the_tool(&app, prefs.view_tool)?;
        if !tool.is_file() {
            return Err(CommandError::not_found(NO_TOOL));
        }
        let args = file_args(&state, file, map, [x, z], revision)?;
        // A client under `data\` is read through a stand-in pair, kept until the tool lets go of it.
        let args = data_root::stand_in(args, &data_root::root())?;
        let window = hwnd(&main_window(&app)?)?;
        let service = app.state::<Service>();
        // No edits: the file as the studio reads it, the change list's copy (review).
        let edits = edits.unwrap_or_default();
        // A sink for each open: one the tool refuses ends a new tool, and the open without the file starts another.
        let started = edits::start(&state, Some((file, &edits)), &edits::root(), args, |args| {
            let sink = CompositorSink::new(window);
            service.start(&state, &tool, args, Box::new(sink))
        })?;
        Ok(GameViewInfo {
            edits_refused: started.edits_refused,
            ..GameViewInfo::running(started.hello, tool, bundled)
        })
    })
    .await
}

/// Map `map` of the world file `file` opened again at world revision `revision` with the page's `edits`,
/// as Save would stage them, in the tool of the page's start `start`, which keeps its camera and look; `x`, `z` as
/// a start's. Nothing is written into the client or its change list.
#[allow(clippy::too_many_arguments)] // a Tauri command's arguments are the page's call
#[tauri::command]
pub async fn game_view_edits(
    app: AppHandle,
    start: u64,
    revision: u64,
    map: u16,
    x: f32,
    z: f32,
    file: GameFile,
    edits: Edits,
) -> CommandResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let args = file_args(&state, file, map, [x, z], revision)?;
        let service = app.state::<Service>();
        edits::reload(&state, &service, start, args, file, &edits, &edits::root()).map(drop)
    })
    .await
}

/// The map the game view draws for the world file `entry` of the open archive `archive_id` (the old-client map page)
/// and what the page says beside its picture, or why it draws none, in words: the page
/// greys Game with them.
#[tauri::command]
pub async fn game_view_file(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<FileView> {
    let file = GameFile { archive_id, entry };
    blocking(move || file_view(&app.state::<AppState>(), file)).await
}

/// The monsters and NPCs the old-client page's game view draws for its world file, read only.
#[tauri::command]
pub async fn game_view_actor_source(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<ActorSource> {
    let file = GameFile { archive_id, entry };
    blocking(move || actor_source(&app.state::<AppState>(), file)).await
}

/// The walls of that map, a bit for each cell, in binary: once per map and source.
#[tauri::command]
pub async fn game_view_actor_walls(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<Response> {
    let file = GameFile { archive_id, entry };
    blocking(move || actor_walls(&app.state::<AppState>(), file).map(Response::new)).await
}

/// The 3D box's place and size in device pixels.
#[tauri::command]
pub async fn game_view_place(app: AppHandle, rect: Rect) -> CommandResult<()> {
    let rect = studio_view::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    };
    blocking(move || app.state::<Service>().place(rect)).await
}

/// The studio's camera: eye and look point in game coordinates, y up.
#[tauri::command]
pub async fn game_view_camera(
    app: AppHandle,
    eye: [f32; 3],
    target: [f32; 3],
) -> CommandResult<()> {
    blocking(move || ask(&app, Op::Camera { eye, target }).map(drop)).await
}

#[tauri::command]
pub async fn game_view_look(app: AppHandle, look: Look) -> CommandResult<()> {
    blocking(move || ask(&app, Op::Look(look)).map(drop)).await
}

/// The page's monsters and NPCs, at most 1,024, as its list `list`, for the tool of its start `start`. Answered
/// once the tool has the list; its `game-view-actors` event says when it is drawn. Refused in words, with nothing sent,
/// for a bad list, another start or a tool that draws none.
#[tauri::command]
pub async fn game_view_actors(
    app: AppHandle,
    start: u64,
    list: u32,
    actors: Vec<Actor>,
) -> CommandResult<()> {
    blocking(move || app.state::<Service>().actors(start, list, actors)).await
}

/// `game_view_pick`'s answer: the hit alone, as before, or with `notes` the hit and the tool's note.
#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum PickAnswer {
    Hit(Option<Hit>),
    Picked(Picked),
}

/// The client placement (or monster or NPC) at pixel `x`, `y` of the picture, if any; with `notes` also why
/// no monster or NPC can be picked there, in the tool's words.
#[tauri::command]
pub async fn game_view_pick(
    app: AppHandle,
    x: u32,
    y: u32,
    notes: Option<bool>,
) -> CommandResult<PickAnswer> {
    blocking(move || Ok(pick_answer(ask(&app, Op::Pick { x, y })?.picked()?, notes))).await
}

/// `game_view_pick`'s answer: the hit alone as before, or with `notes` the hit and the note.
pub fn pick_answer(picked: Picked, notes: Option<bool>) -> PickAnswer {
    match notes {
        Some(true) => PickAnswer::Picked(picked),
        _ => PickAnswer::Hit(picked.hit),
    }
}

/// The picture as a PNG at `path` (the studio's save dialog chose it); the tool writes it. A refusal names the OS's
/// reason where the studio finds one ([`not_saved_why`]).
#[tauri::command]
pub async fn game_view_save(app: AppHandle, path: PathBuf) -> CommandResult<()> {
    blocking(move || {
        let refused = |e: CommandError| match e.code {
            "refused" => CommandError::new(e.code, not_saved_why(&path, &e.message)),
            _ => e,
        };
        let save = Op::Save { path: path.clone() };
        ask(&app, save).map(drop).map_err(refused)
    })
    .await
}

#[tauri::command]
pub async fn game_view_stop(app: AppHandle) -> CommandResult<()> {
    blocking(move || {
        app.state::<Service>().stop();
        Ok(())
    })
    .await
}

/// Game on: the main webview's background clear, so the picture behind it shows through the page's hole; off: the
/// studio's own background. A running tool is told to draw (`show`) only while it is on.
#[tauri::command]
pub async fn game_view_backdrop(app: AppHandle, on: bool) -> CommandResult<()> {
    let window = main_window(&app)?;
    let color = if on {
        Color(0, 0, 0, 0)
    } else {
        Color(0x0e, 0x0e, 0x10, 255)
    };
    AsRef::<Webview>::as_ref(&window)
        .set_background_color(Some(color))
        .map_err(|e| CommandError::new("internal", e.to_string()))?;
    blocking(move || {
        let service = app.state::<Service>();
        if service.running().is_some() {
            service.request(Op::Show { on })?;
        }
        Ok(())
    })
    .await
}

/// The running tool's build, adapter and path; with none running, or one other than Settings names now (which the next
/// start replaces), the build the named tool's `--about` names (`None`: no tool, or it does not answer).
#[tauri::command]
pub async fn game_view_info(app: AppHandle) -> CommandResult<GameViewInfo> {
    blocking(move || {
        let service = app.state::<Service>();
        let prefs = prefs::load(&prefs::config_dir()?)?;
        let (tool, bundled) = the_tool(&app, prefs.view_tool)?;
        if let Some((hello, path)) = service.running().filter(|(_, path)| *path == tool) {
            return Ok(GameViewInfo::running(hello, path, bundled));
        }
        let build = tool
            .is_file()
            .then(|| service.about(&app.state::<AppState>(), &tool))
            .flatten();
        Ok(GameViewInfo {
            build,
            luid: None,
            adapter: None,
            warp: None,
            tool_path: tool,
            bundled,
            draws_edits: false,
            draws_actors: false,
            edits_refused: None,
        })
    })
    .await
}
