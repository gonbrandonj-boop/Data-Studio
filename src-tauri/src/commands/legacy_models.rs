//! An old client's meshes: `.3DC`, `.3DO`, `.SMOD`, `.VANI` and `.DG` read from its archive as the
//! client reads them ([`studio_formats::legacy`]) and kept as model viewer documents, so `model_frame`,
//! `model_texture` and `model_close` work on them as on any. No project is needed. Its effects,
//! `.EFT`, `.3DE` and `.Seff`, are kept the same way for the effect inspector.

use serde::Serialize;
use studio_formats::archive::ClientArchive;
use studio_formats::effect::{EffectSummary, EntryLookup};
use studio_formats::file_name::{encode_ansi, id_of};
use studio_formats::legacy::{self, Reader};
use studio_formats::model::texture_ref::asset_ref;
use studio_formats::model::{PreviewModel, to_right_handed};
use tauri::AppHandle;
use tauri::ipc::Response;

use crate::commands::models::{Decoded, Located, ModelDoc, ModelInfo, model_info, read_bytes};
use crate::error::{CommandError, CommandResult};
use crate::legacy::mesh_doc;
use crate::legacy::row_files::entry_now;
use crate::state::{AppState, OpenArchive};

/// A mesh opened: what the viewer shows, the reader that read it and the one its path gives.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyModel {
    pub info: ModelInfo,
    pub reader: Reader,
    pub by_path: Option<Reader>,
}

/// Opens entry `entry` of the open archive `archive_id` with `reader`, or the reader its path gives.
#[tauri::command]
pub async fn legacy_model_open(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    reader: Option<Reader>,
) -> CommandResult<LegacyModel> {
    crate::state::on_state(&app, move |state| open(state, archive_id, entry, reader)).await
}

/// The alpha byte of the row that draws the mesh `entry` as `reader` reads it, for a page that shows it already: the
/// lists that can name it are read for this. `None` when no row does.
#[tauri::command]
pub async fn legacy_model_alpha(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    reader: Reader,
) -> CommandResult<Option<u8>> {
    crate::state::on_state(&app, move |state| {
        crate::legacy::glb::alpha_of(state, archive_id, entry, reader)
    })
    .await
}

/// What [`legacy_model_collision`] gives of one file: its collision meshes, or why it has none to give.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collision {
    meshes: Vec<legacy::CollisionMesh>,
    problem: Option<String>,
}

/// The most files one call of [`legacy_model_collision`] reads.
const MOST_COLLISIONS: usize = 4096;

/// The collision meshes of the static models at `entries` of the open archive `archive_id`, in that order and in the
/// client's space: what the game's world view collides with, and never draws. Only an .SMOD holds any the game reads
/// (a .VANI's is read by nothing: `vani.rs`); a file that does not read says why and gives none.
#[tauri::command]
pub async fn legacy_model_collision(
    app: AppHandle,
    archive_id: u64,
    entries: Vec<usize>,
) -> CommandResult<Vec<Collision>> {
    crate::state::on_state(&app, move |state| collisions(state, archive_id, &entries)).await
}

/// [`legacy_model_collision`] on the app state.
pub(crate) fn collisions(
    state: &AppState,
    archive_id: u64,
    entries: &[usize],
) -> CommandResult<Vec<Collision>> {
    if entries.len() > MOST_COLLISIONS {
        return Err(CommandError::new(
            "invalid_input",
            format!("at most {MOST_COLLISIONS} files are read at once"),
        ));
    }
    let archive = state.archive(archive_id)?;
    let episode8 = archive.pack.client().index().version == 1;
    let one = |entry: usize| -> CommandResult<Vec<legacy::CollisionMesh>> {
        if entry >= archive.pack.entries().len() {
            return Err(CommandError::not_found(format!(
                "entry {entry} is not in this archive"
            )));
        }
        if legacy::reader_of(&archive.pack.display_name(entry)) != Some(Reader::Static) {
            return Ok(Vec::new());
        }
        let bytes = read_bytes(&archive, entry, state.staged_replacement(archive_id, entry))?;
        Ok(legacy::collision(&bytes, episode8)?)
    };
    Ok(entries
        .iter()
        .map(|&entry| match one(entry) {
            Ok(meshes) => Collision {
                meshes,
                problem: None,
            },
            Err(e) => Collision {
                meshes: Vec::new(),
                problem: Some(e.to_string()),
            },
        })
        .collect())
}

/// Shows frame `frame` of the open VANI `model_id`: `model_frame` gives it next.
#[tauri::command]
pub async fn legacy_model_frame(app: AppHandle, model_id: u64, frame: u32) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| set_frame(state, model_id, frame)).await
}

/// Every frame of the open VANI `model_id`, for a picture that plays it: u32 frames, i32 milliseconds a frame, u32
/// meshes, each mesh's u32 vertex count; then frame after frame, mesh after mesh, the positions and then the normals
/// (three f32 a vertex each), in the space and vertex order `model_frame` gives a frame in.
#[tauri::command]
pub async fn legacy_model_frames(app: AppHandle, model_id: u64) -> CommandResult<Response> {
    crate::state::on_state(&app, move |state| frames(state, model_id))
        .await
        .map(Response::new)
}

/// Copy as text: the mesh as the client reads it, before any conversion: every vertex and triangle.
#[tauri::command]
pub async fn legacy_model_text(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    frame: u32,
) -> CommandResult<String> {
    crate::state::on_state(&app, move |state| {
        let archive = state.archive(archive_id)?;
        let opened = read(state, &archive, archive_id, entry, reader, frame)?;
        Ok(legacy::dump(&opened.model, &opened.layout))
    })
    .await
}

/// Another texture: the file `path` of the model's own archive, seen on texture slot `slot`, or on every mesh.
#[tauri::command]
pub async fn legacy_model_texture(
    app: AppHandle,
    model_id: u64,
    path: String,
    slot: Option<usize>,
) -> CommandResult<ModelInfo> {
    crate::state::on_state(&app, move |state| retexture(state, model_id, &path, slot)).await
}

const NOT_OPEN: &str = "This model is no longer open; open it again.";

/// The file the client would name as the type of `reader`'s files.
fn schema(reader: Reader) -> &'static str {
    match reader {
        Reader::Character | Reader::Cloth => "3DC",
        Reader::Item => "3DO",
        Reader::Static => "SMOD",
        Reader::Morph => "VANI",
        Reader::Dungeon => "DG",
    }
}

/// The entry `entry` read with `reader` at `frame`, its staged replacement when there is one. An SMOD's collision is
/// read by its client's rule first: Episode 8's for a version-1 index, else that of Episodes 4 to 6.
pub(crate) fn read(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    frame: u32,
) -> CommandResult<legacy::Opened> {
    let bytes = read_bytes(archive, entry, state.staged_replacement(archive_id, entry))?;
    let episode8 = archive.pack.client().index().version == 1;
    Ok(legacy::read(reader, &bytes, episode8, frame)?)
}

/// [`read`] for a view: through the file's document when it is being edited ([`mesh_doc`]), so every view of the file
/// draws the document's steps and its preview. What is exported, copied as text or checked reads the file itself.
pub(crate) fn read_shown(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    frame: u32,
) -> CommandResult<legacy::Opened> {
    match shown_now(state, archive, archive_id, entry, reader, frame) {
        Some(read) => read,
        None => read(state, archive, archive_id, entry, reader, frame),
    }
}

/// [`read_shown`] when the file's document shows a step or a preview; else none, and the view reads the file.
pub(crate) fn shown_now(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
    reader: Reader,
    frame: u32,
) -> Option<CommandResult<legacy::Opened>> {
    let bytes = mesh_doc::shown(state, archive, archive_id, entry)?;
    let episode8 = archive.pack.client().index().version == 1;
    Some(legacy::read(reader, &bytes, episode8, frame).map_err(Into::into))
}

/// The entry of `pack` named `path` (Windows-1252), as the client's lookup finds it: under the root `data` too.
pub(crate) fn find(pack: &ClientArchive, path: &[u8]) -> Option<usize> {
    let ids = ids_of(path);
    pack.entries().iter().position(|e| ids.contains(&e.id))
}

/// The ids [`find`] looks `path` up by. A shadowed entry's id is 0, which no name has.
pub(crate) fn ids_of(path: &[u8]) -> [u64; 2] {
    [id_of(path), id_of(&[b"data\\", path].concat())]
}

/// The entry of `path` in the client's own index, whatever its change list renames.
pub(crate) fn entry_at(archive: &OpenArchive, path: &str) -> Option<usize> {
    find(&archive.pack, &encode_ansi(path)?)
}

/// Where the client has the file `path`, one renamed in its change list by its new name too.
pub(crate) fn locate(
    state: &AppState,
    archive: &OpenArchive,
    archive_id: u64,
    path: Option<&str>,
) -> Option<Located> {
    let entry = entry_now(state, archive, path?)?;
    Some(Located { archive_id, entry })
}

/// The texture the client draws a `.3DO` of `Item\3DO` with as a dropped item: `Item\DDS\<its name>.DDS`
/// (the game takes no name with a `.` in it).
fn drop_texture(title: &str) -> Option<String> {
    let lower = title.to_ascii_lowercase();
    let folder = lower.strip_prefix("data\\").unwrap_or(&lower);
    let file = folder.strip_prefix("item\\3do\\")?;
    let stem = file.strip_suffix(".3do")?;
    if stem.is_empty() || stem.contains(['\\', '/', ':', '.']) {
        return None;
    }
    let name = &title[title.len() - file.len()..title.len() - 4];
    Some(format!("Item\\DDS\\{name}.DDS"))
}

/// Where the model's textures are in its own archive; a dropped item's texture added first. A character mesh or a
/// cloth names none: the client takes them from the item and monster tables.
fn textures(
    state: &AppState,
    model: &mut PreviewModel,
    archive: &OpenArchive,
    archive_id: u64,
    title: &str,
    reader: Reader,
) -> Vec<Option<Located>> {
    match reader {
        Reader::Item => {
            if let Some(path) = drop_texture(title) {
                model.textures.push(asset_ref(path.as_bytes()));
                for mesh in &mut model.meshes {
                    mesh.texture = Some(0);
                }
                model.notes.push(format!(
                    "shown with {path}, the texture the client draws it with as a dropped item \
; worn, it takes its item record's texture"
                ));
            }
        }
        Reader::Character | Reader::Cloth => model.notes.push(
            "the file names no texture: the client takes it from the item, monster or cloak tables. Another \
             texture shows one on it"
                .to_owned(),
        ),
        _ => {}
    }
    model
        .textures
        .iter()
        .map(|t| locate(state, archive, archive_id, t.path.as_deref()))
        .collect()
}

/// What the viewer shows of `d`, with the client's type and layout.
pub(crate) fn describe(
    _state: &AppState,
    id: u64,
    d: &ModelDoc,
    archive: &OpenArchive,
    reader: Reader,
    layout: &str,
) -> CommandResult<ModelInfo> {
    let mut info = model_info(id, d, &|e| archive.pack.display_name(e));
    info.schema_id = schema(reader).to_owned();
    layout.clone_into(&mut info.layout);
    Ok(info)
}

/// [`legacy_model_open`] on the app state.
pub(crate) fn open(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    reader: Option<Reader>,
) -> CommandResult<LegacyModel> {
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    let by_path = legacy::reader_of(&title);
    let reader = reader.or(by_path).ok_or_else(|| {
        CommandError::new(
            "unsupported",
            format!(
                "{title} is not a mesh the client reads: .3DC, .3DO, .SMOD, .VANI or .DG; choose a reader to try one"
            ),
        )
    })?;
    let opened = read_shown(state, &archive, archive_id, entry, reader, 0)?;
    let mut model = opened.model;
    to_right_handed(&mut model);
    let located = textures(state, &mut model, &archive, archive_id, &title, reader);
    let doc = ModelDoc {
        archive_id,
        entry,
        title,
        decoded: Decoded::Model(Box::new(model)),
        textures: located,
        meshes: Vec::new(),
        alphas: Vec::new(),
        look: false,
    };
    let id = state.next_id();
    let info = describe(state, id, &doc, &archive, reader, &opened.layout)?;
    state.models().insert(id, doc);
    Ok(LegacyModel {
        info,
        reader,
        by_path,
    })
}

/// Reads the item or character mesh the open view `id` shows again, as its document has it now ([`read_shown`]), keeping the
/// textures and the notes shown on it: the same view, drawn anew.
#[tauri::command]
pub async fn legacy_model_reshow(app: AppHandle, model_id: u64) -> CommandResult<ModelInfo> {
    crate::state::on_state(&app, move |state| reshow(state, model_id)).await
}

/// [`legacy_model_reshow`] on the app state.
pub(crate) fn reshow(state: &AppState, id: u64) -> CommandResult<ModelInfo> {
    let (archive_id, entry) = opened(state, id)?;
    let archive = state.archive(archive_id)?;
    let title = archive.pack.display_name(entry);
    let reader = match legacy::reader_of(&title) {
        Some(reader @ (Reader::Item | Reader::Character)) => reader,
        _ => {
            return Err(CommandError::new(
                "invalid_input",
                format!(
                    "{title} is no .3DO item mesh and no .3DC character mesh: only those are drawn anew from a \
                     document"
                ),
            ));
        }
    };
    let read = read_shown(state, &archive, archive_id, entry, reader, 0)?;
    let mut model = read.model;
    to_right_handed(&mut model);
    let mut docs = state.models();
    let d = docs
        .get_mut(&id)
        .ok_or_else(|| CommandError::not_found(NOT_OPEN))?;
    let Decoded::Model(old) = &mut d.decoded else {
        return Err(CommandError::not_found(NOT_OPEN));
    };
    if d.look || old.meshes.len() != model.meshes.len() {
        return Err(CommandError::new(
            "invalid_input",
            "this view is not this file alone, or its file changed: open it again",
        ));
    }
    for (new, was) in model.meshes.iter_mut().zip(&old.meshes) {
        new.texture = was.texture;
    }
    model.textures = std::mem::take(&mut old.textures);
    model.notes = std::mem::take(&mut old.notes);
    **old = model;
    describe(state, id, d, &archive, reader, &read.layout)
}

/// The archive and entry of the open legacy model `id`, with its model.
fn opened(state: &AppState, id: u64) -> CommandResult<(u64, usize)> {
    let docs = state.models();
    let d = docs
        .get(&id)
        .ok_or_else(|| CommandError::not_found(NOT_OPEN))?;
    match &d.decoded {
        Decoded::Model(_) if !d.look => Ok((d.archive_id, d.entry)),
        _ => Err(CommandError::new(
            "invalid_input",
            "this model is not an old client's mesh",
        )),
    }
}

/// The most bytes [`frames`] answers with; a file whose frames are more is refused, and stays on one frame.
const MOST_FRAME_BYTES: usize = 96 << 20;
/// The most frames [`frames`] gives, and the most bytes it reads for them: every frame is read from the whole file, so
/// the work is the frames times the file. A file that says more (its frame count is not checked when it holds no mesh)
/// is refused before any of that work, which is done with the models held.
const MOST_FRAMES: u32 = 4096;
const MOST_FRAME_WORK: u64 = 256 << 20;

/// [`legacy_model_frames`] on the app state.
pub(crate) fn frames(state: &AppState, id: u64) -> CommandResult<Vec<u8>> {
    let (archive_id, entry) = opened(state, id)?;
    let no_frames = || CommandError::new("invalid_input", "this model has no frames");
    // Only a model opened as a VANI is read as one.
    match state.models().get(&id).map(|d| &d.decoded) {
        Some(Decoded::Model(m)) if m.morph.is_some() => {}
        _ => return Err(no_frames()),
    }
    let archive = state.archive(archive_id)?;
    let bytes = read_bytes(&archive, entry, state.staged_replacement(archive_id, entry))?;
    let episode8 = archive.pack.client().index().version == 1;
    let at = |frame: u32| -> CommandResult<PreviewModel> {
        let mut model = legacy::read(Reader::Morph, &bytes, episode8, frame)?.model;
        to_right_handed(&mut model);
        Ok(model)
    };
    let first = at(0)?;
    let Some(morph) = first.morph else {
        return Err(no_frames());
    };
    if first.meshes.is_empty() || morph.frame_count == 0 {
        return Err(no_frames());
    }
    let work = u64::from(morph.frame_count).saturating_mul(bytes.len() as u64);
    if morph.frame_count > MOST_FRAMES || work > MOST_FRAME_WORK {
        return Err(CommandError::new(
            "too_large",
            format!(
                "its {} frames of a {} KiB file are more than a picture plays",
                morph.frame_count,
                bytes.len() >> 10
            ),
        ));
    }
    let floats: usize = first.meshes.iter().map(|m| m.positions.len()).sum();
    let size = floats
        .saturating_mul(8)
        .saturating_mul(morph.frame_count as usize);
    if size > MOST_FRAME_BYTES {
        return Err(CommandError::new(
            "too_large",
            format!(
                "its {} frames are {} MiB, more than the {} MiB a picture plays",
                morph.frame_count,
                size >> 20,
                MOST_FRAME_BYTES >> 20
            ),
        ));
    }
    let mut out = Vec::with_capacity(12 + first.meshes.len() * 4 + size);
    out.extend_from_slice(&morph.frame_count.to_le_bytes());
    out.extend_from_slice(&morph.frame_milliseconds.to_le_bytes());
    out.extend_from_slice(&(first.meshes.len() as u32).to_le_bytes());
    for mesh in &first.meshes {
        out.extend_from_slice(&((mesh.positions.len() / 3) as u32).to_le_bytes());
    }
    for frame in 0..morph.frame_count {
        let read;
        let model = if frame == 0 {
            &first
        } else {
            read = at(frame)?;
            &read
        };
        if model.meshes.len() != first.meshes.len() {
            return Err(CommandError::new(
                "invalid_data",
                "the frames of this model do not all have the same meshes",
            ));
        }
        for (mesh, one) in model.meshes.iter().zip(&first.meshes) {
            // The reader gives every frame of a mesh the same vertices, each with its normal.
            if mesh.positions.len() != one.positions.len()
                || mesh.normals.len() != one.positions.len()
            {
                return Err(CommandError::new(
                    "invalid_data",
                    "the frames of this model are not all the same size",
                ));
            }
            for v in mesh.positions.iter().chain(&mesh.normals) {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    Ok(out)
}

/// The VANI `id` at `frame`, keeping the textures shown on it.
pub(crate) fn set_frame(state: &AppState, id: u64, frame: u32) -> CommandResult<()> {
    let (archive_id, entry) = opened(state, id)?;
    let archive = state.archive(archive_id)?;
    let mut model = read(state, &archive, archive_id, entry, Reader::Morph, frame)?.model;
    to_right_handed(&mut model);
    let mut docs = state.models();
    let Some(Decoded::Model(old)) = docs.get_mut(&id).map(|d| &mut d.decoded) else {
        return Err(CommandError::not_found(NOT_OPEN));
    };
    if old.morph.is_none() || old.meshes.len() != model.meshes.len() {
        return Err(CommandError::new(
            "invalid_input",
            "this model has no frames, or its file changed: open it again",
        ));
    }
    for (new, was) in model.meshes.iter_mut().zip(&old.meshes) {
        new.texture = was.texture;
    }
    model.textures = std::mem::take(&mut old.textures);
    **old = model;
    Ok(())
}

/// [`legacy_model_texture`] on the app state.
pub(crate) fn retexture(
    state: &AppState,
    id: u64,
    path: &str,
    slot: Option<usize>,
) -> CommandResult<ModelInfo> {
    let (archive_id, _) = opened(state, id)?;
    let archive = state.archive(archive_id)?;
    let path = path.trim();
    let located = locate(state, &archive, archive_id, Some(path)).ok_or_else(|| {
        CommandError::not_found(format!(
            "No file {path} in this client: give its path in the client, as Item\\DDS\\name.dds"
        ))
    })?;
    let texture = asset_ref(&encode_ansi(path).unwrap_or_default());
    let mut docs = state.models();
    let d = docs
        .get_mut(&id)
        .ok_or_else(|| CommandError::not_found(NOT_OPEN))?;
    let Decoded::Model(m) = &mut d.decoded else {
        return Err(CommandError::not_found(NOT_OPEN));
    };
    match slot {
        Some(slot) if slot < m.textures.len() => {
            m.textures[slot] = texture;
            d.textures[slot] = Some(located);
        }
        Some(slot) => {
            return Err(CommandError::new(
                "invalid_input",
                format!("the model has no texture {slot}"),
            ));
        }
        None => {
            let at = m.textures.len();
            m.textures.push(texture);
            d.textures.push(Some(located));
            for mesh in &mut m.meshes {
                mesh.texture = Some(at);
            }
        }
    }
    let info = model_info(id, d, &|e| archive.pack.display_name(e));
    Ok(info)
}

/// Opens entry `entry` of the open archive `archive_id`, an `.EFT`, `.3DE` or `.Seff`, in the
/// effect inspector: as the client reads it ([`legacy::effect`]), its textures and meshes found in its own archive.
#[tauri::command]
pub async fn legacy_effect_open(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
) -> CommandResult<ModelInfo> {
    crate::state::on_state(&app, move |state| open_effect(state, archive_id, entry)).await
}

/// [`legacy_effect_open`] on the app state.
pub(crate) fn open_effect(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<ModelInfo> {
    let archive = state.archive(archive_id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::not_found(format!(
            "entry {entry} is not in this archive"
        )));
    }
    let title = archive.pack.display_name(entry);
    if legacy::effect::kind_of(&title).is_none() {
        return Err(CommandError::new(
            "unsupported",
            format!("{title} is not an effect the client reads: .EFT, .3DE or .Seff"),
        ));
    }
    let bytes = read_bytes(&archive, entry, state.staged_replacement(archive_id, entry))?;
    let opened = legacy::effect::read(&title, &bytes)?;
    // A lookup the studio refused (a name it cannot spell) names no file.
    let find = |l: Option<&EntryLookup>| {
        let l = l.filter(|l| l.refused.is_none())?;
        locate(state, &archive, archive_id, Some(&l.path))
    };
    let (textures, meshes) = match &opened.summary {
        EffectSummary::Effect(e) => (
            e.textures.iter().map(|t| find(Some(&t.lookup))).collect(),
            e.meshes.iter().map(|m| find(Some(&m.lookup))).collect(),
        ),
        EffectSummary::Seff(s) => (
            s.textures.iter().map(|t| find(t.lookup.as_ref())).collect(),
            Vec::new(),
        ),
        EffectSummary::ThreeDe(_) => (Vec::new(), Vec::new()),
    };
    let doc = ModelDoc {
        archive_id,
        entry,
        title,
        decoded: Decoded::Effect {
            summary: Box::new(opened.summary),
            mesh: opened.mesh.map(Box::new),
            file: opened.file.map(Box::new),
        },
        textures,
        meshes,
        alphas: Vec::new(),
        look: false,
    };
    let id = state.next_id();
    let mut info = model_info(id, &doc, &|e| archive.pack.display_name(e));
    info.schema_id = opened.schema;
    info.layout = opened.layout;
    state.models().insert(id, doc);
    Ok(info)
}

#[cfg(test)]
pub(crate) mod tests;
