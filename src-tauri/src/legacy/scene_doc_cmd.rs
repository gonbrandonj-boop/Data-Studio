//! The commands of a scene document ([`super`]).

use std::path::PathBuf;

use studio_formats::edit::check::Report;
use studio_formats::edit::ops::Op;
use studio_formats::scene::join::Seen;
use studio_formats::scene::ops::SceneOp;
use studio_formats::scene::{MeshId, ObjectId, RefId};
use studio_formats::texture::codec::decode_level;
use studio_formats::texture::ktx2::level_size;
use tauri::AppHandle;
use tauri::ipc::Response;

use super::keep::{self, SceneKept};
use super::{Go, RefFound, SceneStepped, SceneView, Stands};
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;

/// A new scene with nothing in it.
#[tauri::command]
pub async fn scene_new(app: AppHandle) -> CommandResult<SceneView> {
    on_state(&app, super::new).await
}

/// Opens the source project at `file`: layout 2, or a layout 1 project as a scene of one object.
#[tauri::command]
pub async fn scene_open(app: AppHandle, file: PathBuf) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::open(state, &file)).await
}

#[tauri::command]
pub async fn scene_view(app: AppHandle, doc_id: u64) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::view(state, doc_id)).await
}

/// Makes `op` the scene's next step. `seen`: the revision of the scene it was asked of.
#[tauri::command]
pub async fn scene_step(
    app: AppHandle,
    doc_id: u64,
    op: SceneOp,
    seen: Option<u64>,
) -> CommandResult<SceneStepped> {
    on_state(&app, move |state| super::step(state, doc_id, op, seen)).await
}

/// What the edit `op` would make of the mesh of `object`, with nothing made ([`super::would_edit`]).
#[tauri::command]
pub async fn scene_edit_seen(
    app: AppHandle,
    doc_id: u64,
    object: ObjectId,
    op: Op,
    seen: Option<u64>,
) -> CommandResult<Response> {
    on_state(&app, move |state| {
        super::would_edit(state, doc_id, object, op, seen)
    })
    .await
    .map(Response::new)
}

/// What a source mesh of the scene is checked for ([`super::checked`]).
#[tauri::command]
pub async fn scene_mesh_check(app: AppHandle, doc_id: u64, mesh: MeshId) -> CommandResult<Report> {
    on_state(&app, move |state| super::checked(state, doc_id, mesh)).await
}

/// Where the objects would stand after `op`, with nothing changed ([`super::would_stand`]).
#[tauri::command]
pub async fn scene_would_stand(
    app: AppHandle,
    doc_id: u64,
    op: SceneOp,
) -> CommandResult<Vec<Stands>> {
    on_state(&app, move |state| super::would_stand(state, doc_id, &op)).await
}

/// A new object of the game's mesh file `file` on disk.
#[tauri::command]
pub async fn scene_add_file(
    app: AppHandle,
    doc_id: u64,
    file: PathBuf,
) -> CommandResult<SceneStepped> {
    on_state(&app, move |state| super::add_file(state, doc_id, &file)).await
}

#[tauri::command]
pub async fn scene_undo(app: AppHandle, doc_id: u64) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::go(state, doc_id, Go::Undo)).await
}

#[tauri::command]
pub async fn scene_redo(app: AppHandle, doc_id: u64) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::go(state, doc_id, Go::Redo)).await
}

/// `done` of the scene's steps in effect.
#[tauri::command]
pub async fn scene_go(app: AppHandle, doc_id: u64, done: usize) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::go(state, doc_id, Go::To(done))).await
}

/// The scene as it stands is given `name`.
#[tauri::command]
pub async fn scene_checkpoint(
    app: AppHandle,
    doc_id: u64,
    name: String,
) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::checkpoint(state, doc_id, &name)).await
}

/// The scene goes back to a checkpoint, as a step that can be undone.
#[tauri::command]
pub async fn scene_restore(
    app: AppHandle,
    doc_id: u64,
    checkpoint: u32,
) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::restore(state, doc_id, checkpoint)).await
}

#[tauri::command]
pub async fn scene_checkpoint_drop(
    app: AppHandle,
    doc_id: u64,
    checkpoint: u32,
) -> CommandResult<SceneView> {
    on_state(&app, move |state| {
        super::drop_checkpoint(state, doc_id, checkpoint)
    })
    .await
}

/// One source mesh of the scene for a view ([`super::mesh`]).
#[tauri::command]
pub async fn scene_mesh(app: AppHandle, doc_id: u64, mesh: MeshId) -> CommandResult<Response> {
    on_state(&app, move |state| super::mesh(state, doc_id, mesh))
        .await
        .map(Response::new)
}

/// What the view draws of an object with modifiers, or of a curve ([`super::built::built`]).
#[tauri::command]
pub async fn scene_built(app: AppHandle, doc_id: u64, object: ObjectId) -> CommandResult<Response> {
    on_state(&app, move |state| {
        super::built::built(state, doc_id, object)
    })
    .await
    .map(Response::new)
}

/// What the view would draw after a step on an object's modifiers or curve, with nothing made
/// ([`super::built::would_build`]).
#[tauri::command]
pub async fn scene_built_seen(
    app: AppHandle,
    doc_id: u64,
    op: SceneOp,
    seen: Option<u64>,
) -> CommandResult<Response> {
    on_state(&app, move |state| {
        super::built::would_build(state, doc_id, &op, seen)
    })
    .await
    .map(Response::new)
}

/// What the export would be, with nothing written.
#[tauri::command]
pub async fn scene_export_seen(app: AppHandle, doc_id: u64) -> CommandResult<Seen> {
    on_state(&app, move |state| super::export_seen(state, doc_id)).await
}

/// Writes what the game gets of the scene as the new file `file`.
#[tauri::command]
pub async fn scene_export(app: AppHandle, doc_id: u64, file: PathBuf) -> CommandResult<Seen> {
    on_state(&app, move |state| super::export(state, doc_id, &file)).await
}

#[tauri::command]
pub async fn scene_save(app: AppHandle, doc_id: u64) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::save(state, doc_id)).await
}

#[tauri::command]
pub async fn scene_save_as(app: AppHandle, doc_id: u64, file: PathBuf) -> CommandResult<SceneView> {
    on_state(&app, move |state| super::save_as(state, doc_id, &file)).await
}

/// Names the picture file `file` in the scene; with `relink`, as the file of a picture the scene names already.
#[tauri::command]
pub async fn scene_ref_add(
    app: AppHandle,
    doc_id: u64,
    file: PathBuf,
    relink: Option<RefId>,
) -> CommandResult<SceneStepped> {
    on_state(&app, move |state| {
        super::ref_add(state, doc_id, &file, relink)
    })
    .await
}

#[tauri::command]
pub async fn scene_refs_found(app: AppHandle, doc_id: u64) -> CommandResult<Vec<RefFound>> {
    on_state(&app, move |state| super::refs_found(state, doc_id)).await
}

/// A picture the scene names, decoded for a view: width, height and whether it has alpha (a word each), then RGBA.
#[tauri::command]
pub async fn scene_ref_picture(
    app: AppHandle,
    doc_id: u64,
    reference: RefId,
) -> CommandResult<Response> {
    on_state(&app, move |state| {
        let (name, bytes) = super::ref_bytes(state, doc_id, reference)?;
        let (_, t) = crate::commands::textures::load(&bytes, &name)?;
        let (w, h) = level_size(t.width, t.height, 0);
        let level = (t.levels.first()).ok_or_else(|| {
            CommandError::new("invalid_data", "The picture holds no level to draw.")
        })?;
        let rgba = decode_level(t.format, w, h, level)?;
        Ok(crate::commands::models::texture_bytes(w, h, &rgba))
    })
    .await
    .map(Response::new)
}

/// Closes the scene ([`super::close`]). Answers what could not be cleaned up, a line each.
#[tauri::command]
pub async fn scene_close(
    app: AppHandle,
    doc_id: u64,
    discard: bool,
    seen: Option<u64>,
) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| {
        super::close(state, doc_id, discard, seen)
    })
    .await
}

/// The scenes a studio that is not running left unsaved.
#[tauri::command]
pub async fn scene_kept(app: AppHandle) -> CommandResult<Vec<SceneKept>> {
    on_state(&app, keep::found).await
}

#[tauri::command]
pub async fn scene_kept_open(app: AppHandle, file: String) -> CommandResult<SceneView> {
    on_state(&app, move |state| keep::bring_back(state, &file)).await
}

#[tauri::command]
pub async fn scene_kept_discard(app: AppHandle, file: String) -> CommandResult<()> {
    on_state(&app, move |state| keep::discard(state, &file)).await
}
