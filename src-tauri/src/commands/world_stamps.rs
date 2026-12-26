//! The map tab's building blocks ([`studio_world`]): stamps, kept per client beside its maps' folders; the copies of
//! them linked on a map, kept in the map's own folder; and a `.glb` or an `.obj` made into a static model and its picture, put in the
//! client's change list as two new files. Nothing here writes the client's or the server's files.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use studio_formats::model::obj::{MAX_OBJ_BYTES, MAX_SIDE_FILE_BYTES, beside};
use studio_world::model_import::{static_model, static_model_obj};
use studio_world::{Linked, LinkedCopy, Stamp, Stamps};
use tauri::AppHandle;

use crate::commands::world_store::{MapRef, folder, now_ms, refuse};
use crate::error::CommandResult;
use crate::legacy::changes::ClientChanges;
use crate::legacy::import::{import, import_plan, refuse_key};
use crate::state::{AppState, on_state};

/// The largest `.glb` read, as "Replace from GLB" reads one.
const MAX_GLB: u64 = 128 * 1024 * 1024;
/// The folders of the placement lists a model goes in (the client's `PLACEMENT_LISTS`): Building, Shape, Tree, Grass.
const LIST_FOLDERS: [&str; 4] = ["Building", "Shape", "Tree", "Grass"];

/// The client's stamps folder: beside the folders of its maps.
fn stamps_of(state: &AppState, map: MapRef) -> CommandResult<Stamps> {
    let dir = folder(state, map)?;
    let parent = dir
        .parent()
        .ok_or_else(|| refuse("The map has no client folder"))?;
    Ok(Stamps::new(parent.join("stamps")))
}

fn linked_of(state: &AppState, map: MapRef) -> CommandResult<Linked> {
    Ok(Linked::new(folder(state, map)?))
}

/// The client's stamps, oldest first.
#[tauri::command]
pub async fn world_stamps(app: AppHandle, map: MapRef) -> CommandResult<Vec<Stamp>> {
    on_state(&app, move |state| {
        stamps_of(state, map)?.list().map_err(refuse)
    })
    .await
}

/// A new stamp of `rows`, or with `id` a new version of that stamp. `kind`: what it is (a village, a camp); none
/// leaves a stamp's kind as it is.
#[tauri::command]
pub async fn world_stamp_save(
    app: AppHandle,
    map: MapRef,
    id: Option<u64>,
    name: String,
    kind: Option<String>,
    picture: Option<String>,
    rows: Value,
) -> CommandResult<Vec<Stamp>> {
    on_state(&app, move |state| {
        (stamps_of(state, map)?)
            .save_of_kind(id, &name, kind.as_deref(), picture, rows, now_ms())
            .map_err(refuse)
    })
    .await
}

/// Renames stamp `id`, or takes it out.
#[tauri::command]
pub async fn world_stamp_set(
    app: AppHandle,
    map: MapRef,
    id: u64,
    name: Option<String>,
    remove: bool,
) -> CommandResult<Vec<Stamp>> {
    on_state(&app, move |state| {
        (stamps_of(state, map)?)
            .set(id, name.as_deref(), remove)
            .map_err(refuse)
    })
    .await
}

/// The map's linked copies, oldest first.
#[tauri::command]
pub async fn world_linked(app: AppHandle, map: MapRef) -> CommandResult<Vec<LinkedCopy>> {
    on_state(&app, move |state| {
        linked_of(state, map)?.list().map_err(refuse)
    })
    .await
}

/// Puts `copy` on the map's list: a new one with id 0.
#[tauri::command]
pub async fn world_linked_put(
    app: AppHandle,
    map: MapRef,
    copy: LinkedCopy,
) -> CommandResult<Vec<LinkedCopy>> {
    on_state(&app, move |state| {
        linked_of(state, map)?.put(copy).map_err(refuse)
    })
    .await
}

/// Takes copy `id` off the map's list; its rows stay.
#[tauri::command]
pub async fn world_linked_remove(
    app: AppHandle,
    map: MapRef,
    id: u64,
) -> CommandResult<Vec<LinkedCopy>> {
    on_state(&app, move |state| {
        linked_of(state, map)?.remove(id).map_err(refuse)
    })
    .await
}

/// A model made from a `.glb` and put in the client's change list.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelImported {
    /// The file name a placement list names: `<name>.smod`.
    name: String,
    /// The placement list it is for.
    list: usize,
    vertices: usize,
    triangles: usize,
    notes: Vec<String>,
    changes: ClientChanges,
}

/// At most `most` bytes of `path`: a key file, or a larger one, is refused.
fn read_bounded(path: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    if refuse_key(path).is_err() {
        return Err(std::io::Error::other("a key file is not read"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(most + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(std::io::Error::other(format!(
            "larger than the studio reads ({} MiB)",
            most / 1024 / 1024
        )));
    }
    Ok(bytes)
}

fn read_model(path: &Path, most: u64) -> CommandResult<Vec<u8>> {
    read_bounded(path, most).map_err(|e| refuse(format!("{}: {e}", path.display())))
}

/// The `.glb` or `.obj` (its `.mtl` and pictures beside it) at `path` made into `Entity\<list's folder>\<name>.smod` and `Entity\Texture\<name>.dds`, both new files
/// of the client's change list, for placement list `list` (0 to 3). Refused, with every reason, when it passes over a
/// limit of the game's readers, or when the client has a file of either name.
#[tauri::command]
pub async fn world_model_import(
    app: AppHandle,
    map: MapRef,
    path: PathBuf,
    list: usize,
) -> CommandResult<ModelImported> {
    on_state(&app, move |state| model_import(state, map, &path, list)).await
}

fn model_import(
    state: &AppState,
    map: MapRef,
    path: &Path,
    list: usize,
) -> CommandResult<ModelImported> {
    let id = map
        .archive_id
        .ok_or_else(|| refuse("The map's client is not open: a model goes into a client"))?;
    let place = LIST_FOLDERS
        .get(list)
        .ok_or_else(|| refuse("A model goes into placement list 0 to 3"))?;
    let extension = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let made = match extension.as_deref() {
        Some("glb") => static_model(&read_model(path, MAX_GLB)?, &name),
        Some("obj") => {
            let folder = path.parent().unwrap_or(Path::new(""));
            // The .obj names its .mtl and pictures: only files in its folder are read.
            let mut open = |rel: &str| {
                let rel = beside(rel).map_err(std::io::Error::other)?;
                read_bounded(
                    &studio_formats::disk::below(folder, rel),
                    MAX_SIDE_FILE_BYTES,
                )
            };
            static_model_obj(&read_model(path, MAX_OBJ_BYTES)?, &name, &mut open)
        }
        _ => return Err(refuse("The studio's importer reads a .glb or an .obj")),
    }
    .map_err(|why| refuse(format!("Not imported: {}", why.join("; "))))?;
    let seen = hex::encode(state.archive(id)?.pack.client().index_sha256());
    // The two files are laid out as the client has them, in a folder of the studio's own, then imported into its root.
    let staged = folder(state, map)?
        .join("import")
        .join(now_ms().to_string());
    let entity = staged.join("Entity");
    let write = |rel: PathBuf, bytes: &[u8]| -> CommandResult<()> {
        let to = studio_formats::disk::below(&entity, rel);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| refuse(format!("{}: {e}", dir.display())))?;
        }
        std::fs::write(&to, bytes).map_err(|e| refuse(format!("{}: {e}", to.display())))
    };
    let done = (|| {
        write(Path::new(place).join(format!("{name}.smod")), &made.smod)?;
        write(
            Path::new("Texture").join(format!("{name}.dds")),
            &made.texture,
        )?;
        let paths = [entity.clone()];
        let plan = import_plan(state, id, &seen, 0, &paths)?;
        if let Some(there) = plan.files.iter().find(|f| f.replaces) {
            return Err(refuse(format!(
                "The client has {} already: rename the model's file, so nothing of the client is replaced",
                there.path
            )));
        }
        import(state, id, &seen, 0, &paths, &[], Some(&plan.token))
    })();
    // The staged files were copied into the client's place by the import, or are not wanted.
    if let Err(e) = std::fs::remove_dir_all(&staged) {
        tracing::warn!(
            "the staged model {} was not taken away: {e}",
            staged.display()
        );
    }
    Ok(ModelImported {
        name: format!("{name}.smod"),
        list,
        vertices: made.vertices,
        triangles: made.triangles,
        notes: made.notes,
        changes: done?,
    })
}
