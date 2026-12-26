//! A row's model, a mesh or a clip of an old client as a `.glb` (plan 2026-12-15, T15). The client never holds a `.glb`
//! (D7): an export is a new file of the user's, and "Replace from GLB" ([`super::glb_replace`]) makes the client's own
//! files of one, as one change of its change list.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::legacy::looks::{self, Drawn, Part, Wanted, in_client};
use studio_formats::legacy::{Reader, ani, read, reader_of};
use studio_formats::model::PreviewModel;
use studio_formats::model::anim::Animation;
use studio_formats::model::glb::to_original::embedded;
use studio_formats::model::glb::{CLIP_NAMES, GlbKind, write};
use studio_formats::model::texture_ref::EmbeddedImage;
use studio_formats::tables::{Path as ListPath, Step, TableDocument};
use tauri::AppHandle;

use super::convert::users_by;
use super::glb_forms::{self, ModelForm};
use super::rebase::added_copy;
use super::route::bytes_now;
use super::{ani6, changes};
use crate::commands::legacy_stage::{client, client_table, wanted};
use crate::error::{CommandError, CommandResult};
use crate::file_io::read_source;
use crate::legacy::row_files::entry_now;
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

pub(super) fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message.into())
}

/// What the user exports or replaces.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Of {
    /// A row of the client's `.MON`, `.MLT`, `.ITM` or `.ALT`.
    #[serde(rename_all = "camelCase")]
    Row {
        table_id: u64,
        list: ListPath,
        row: usize,
    },
    /// A mesh or a clip by itself.
    #[serde(rename_all = "camelCase")]
    File { archive_id: u64, entry: usize },
}

/// The files a `.glb` stands for.
pub(super) struct Shape {
    pub id: u64,
    pub archive: Arc<OpenArchive>,
    pub kind: GlbKind,
    pub parts: Vec<Part>,
    /// A clip's name in the `.glb` and its file. A worn part has none.
    pub clips: Vec<(&'static str, String)>,
    /// The clip a worn part's body stands in.
    pub idle: Option<String>,
    /// What the user is told of it.
    pub notes: Vec<String>,
    /// What an export leaves out before any file is read.
    pub lost: Vec<String>,
}

/// What an export leaves out, or on a dry run would.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlbExport {
    /// A name for the file.
    pub name: String,
    /// The files written, or on a dry run those that would be: the one the user names, then those beside it.
    pub files: Vec<String>,
    pub lost: Vec<String>,
    pub notes: Vec<String>,
}

/// The model `of` as a new file of the kind `form` at `target` (a `.glb` without one), with the files that kind
/// keeps beside itself; without a target, only what it would leave out. `seen`: the index the view shows, whose
/// entry numbers `of` speaks of.
#[tauri::command]
pub async fn legacy_glb_export(
    app: AppHandle,
    of: Of,
    seen: String,
    target: Option<PathBuf>,
    form: Option<ModelForm>,
) -> CommandResult<GlbExport> {
    on_state(&app, move |state| {
        export(
            state,
            &of,
            &seen,
            target.as_deref(),
            form.unwrap_or_default(),
        )
    })
    .await
}

impl Of {
    pub(super) fn shape(&self, state: &AppState) -> CommandResult<Shape> {
        let (table_id, list, row) = match self {
            Self::File { archive_id, entry } => return of_file(state, *archive_id, *entry),
            Self::Row {
                table_id,
                list,
                row,
            } => (*table_id, list, *row),
        };
        let (id, wanted, own) = wanted(state, table_id, list, row, &[])?;
        let archive = client(state, id)?;
        let wanted = wanted.map_err(no_model)?;
        shape_of(state, archive, id, &wanted, own)
    }
}

fn no_model(why: String) -> CommandError {
    refuse(format!("This row has no model: {why}."))
}

/// The model a row of the client's own lists draws; `own`, an `.MLT`'s own document.
fn shape_of(
    state: &AppState,
    archive: Arc<OpenArchive>,
    id: u64,
    wanted: &Wanted,
    own: Option<(String, Arc<TableDocument>)>,
) -> CommandResult<Shape> {
    if own.is_none() && !matches!(wanted, Wanted::Own { .. }) {
        return Err(refuse(
            "Only a row of a .MON, .MLT, .ITM or .ALT is exported as a GLB or replaced from one",
        ));
    }
    let mut tables = |path: &str| match &own {
        Some((title, doc)) if path.eq_ignore_ascii_case(in_client(title)) => Ok(Some(doc.clone())),
        _ => client_table(state, &archive, id, path),
    };
    let Drawn {
        parts,
        clips,
        slots,
        optional,
        worn,
        ..
    } = looks::drawn(wanted, &mut tables).map_err(no_model)?;
    // An `.ALT`'s clips, a body's or its own row's, are where the client's game takes them.
    let ani6 = (worn || parts.is_empty()) && ani6::plays_ani6(&archive);
    let clips = clips.into_iter().map(|path| ani6::played(ani6, path));
    let clips: Vec<String> = clips.collect();
    let mut shape = Shape {
        id,
        archive: archive.clone(),
        kind: GlbKind::Item,
        parts,
        clips: Vec::new(),
        idle: None,
        notes: Vec::new(),
        lost: Vec::new(),
    };
    if worn {
        // The body around the row's own part stays as it is.
        let all = std::mem::take(&mut shape.parts).into_iter().enumerate();
        let own = all.filter(|(at, _)| !optional.contains(at));
        shape.parts = own.map(|(_, part)| part).collect();
        shape.kind = GlbKind::Part;
        shape.idle = clips.into_iter().next();
    } else if shape.parts.is_empty() {
        shape.kind = GlbKind::Clip;
        shape.clips = clips.into_iter().map(|path| ("motion", path)).collect();
    } else if !slots.is_empty() {
        shape.kind = GlbKind::Entity;
        let named = |(slot, path): (usize, String)| Some((*CLIP_NAMES.get(slot)?, path));
        shape.clips = slots.into_iter().filter_map(named).collect();
    }
    Ok(shape)
}

/// A mesh or clip by itself: a mesh as the first row of an `.MLT` or `.ITM` that names it draws it, else without its
/// picture, which only a row names.
fn of_file(state: &AppState, id: u64, entry: usize) -> CommandResult<Shape> {
    let archive = client(state, id)?;
    let title = archive.pack.display_name(entry);
    let path = in_client(&title).to_owned();
    let mut shape = Shape {
        id,
        archive: archive.clone(),
        kind: GlbKind::Clip,
        parts: Vec::new(),
        clips: Vec::new(),
        idle: None,
        notes: Vec::new(),
        lost: Vec::new(),
    };
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".ani") {
        shape.clips.push(("motion", path));
        return Ok(shape);
    }
    let Some(reader @ (Reader::Character | Reader::Item)) = reader_of(&path) else {
        return Err(refuse(format!(
            "{path} has no GLB form: only a character mesh (.3DC), an item mesh (.3DO) and a clip (.ANI) have one"
        )));
    };
    if let Some(shape) = drawn_by_a_row(state, &archive, id, (entry, &path), reader) {
        return Ok(shape);
    }
    shape.kind = match reader {
        Reader::Item => GlbKind::Item,
        _ if lower.starts_with("character\\") && !lower.starts_with("character\\wing") => {
            GlbKind::Part
        }
        _ => GlbKind::Entity,
    };
    shape.lost.push(
        "Its picture: no row of an .MLT or .ITM draws this mesh, so it is not known here and the mesh is white. A row of a \
         .MON has its meshes, pictures and clips together."
            .to_owned(),
    );
    shape.parts.push(Part {
        mesh: path,
        reader,
        texture: None,
        alpha: 1,
        hold: None,
    });
    Ok(shape)
}

/// The mesh at `path` as the first row that names it draws it; `None` when no row does, or none that reads.
fn drawn_by_a_row(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    id: u64,
    (entry, path): (usize, &str),
    reader: Reader,
) -> Option<Shape> {
    // A mesh in a folder without such lists beside it has no users.
    let (schema, kind) = match reader {
        Reader::Item => ("ITM_", "itm"),
        _ => ("MLT_", "mlt"),
    };
    // Only looked at: opening a mesh waits for no change of the list and writes none.
    let work = changes::work_of(state, archive).ok()?;
    let now = changes::looked_at(archive, &work).ok()?;
    let only = (&now, Some(kind));
    let named = users_by(state, archive, id, path, &mut Default::default(), only).ok()?;
    let list = [Step::Field("entries".to_owned())];
    named.iter().find_map(|user| {
        let &(row, _) = user.rows.first()?;
        let doc = client_table(state, archive, id, &user.file).ok()??;
        let wanted = looks::wanted(schema, &user.file, &doc.schema, &doc.root, &list, row).ok()?;
        let own = (schema == "MLT_").then(|| (user.file.clone(), doc));
        let mut shape = shape_of(state, archive.clone(), id, &wanted, own).ok()?;
        // By its entry: a row can name it by the new name the change list gives it.
        let draws = |p: &Part| entry_now(state, archive, &p.mesh) == Some(entry);
        shape.parts.iter().any(draws).then(|| {
            let file = user.file.rsplit('\\').next().unwrap_or(&user.file);
            shape.notes.push(format!(
                "With the picture of row {row} of {file}, which draws this mesh."
            ));
            shape
        })
    })
}

/// The alpha byte the mesh at `path` is drawn with: of the first row that draws it, as that row's model has it; a
/// monster's parts have none, so 0. `None` when no row says it.
pub(crate) fn alpha_of(
    state: &AppState,
    id: u64,
    entry: usize,
    reader: Reader,
) -> CommandResult<Option<u8>> {
    let archive = &state.archive(id)?;
    if entry >= archive.pack.entries().len() || !matches!(reader, Reader::Character | Reader::Item)
    {
        return Ok(None);
    }
    let title = archive.pack.display_name(entry);
    let path = in_client(&title);
    let by_row = drawn_by_a_row(state, archive, id, (entry, path), reader).and_then(|shape| {
        let mut parts = shape.parts.into_iter();
        parts.find(|p| entry_now(state, archive, &p.mesh) == Some(entry))
    });
    let worn = path.to_ascii_lowercase().starts_with("character\\");
    Ok(by_row
        .map(|part| part.alpha)
        .or((reader == Reader::Character && !worn).then_some(0)))
}

impl Shape {
    /// The file at `path` as the change list has it, and its entry (none: the list adds it); `None` when the client has
    /// none.
    pub fn bytes(&self, state: &AppState, path: &str) -> CommandResult<Old> {
        let entry = entry_now(state, &self.archive, path);
        Ok(match entry {
            Some(at) => Some((entry, bytes_now(state, self.id, at)?)),
            None => added_copy(state, self.id, path)
                .map(|source| read_source(&source))
                .transpose()?
                .map(|bytes| (None, bytes)),
        })
    }

    /// The clip a worn part's body stands in, when the client has it.
    fn body(&self, state: &AppState) -> CommandResult<Option<Animation>> {
        let Some(path) = &self.idle else {
            return Ok(None);
        };
        match self.bytes(state, path)? {
            Some((_, bytes)) => read_clip(path, &bytes).map(Some),
            None => Ok(None),
        }
    }

    fn needed(&self, state: &AppState, path: &str) -> CommandResult<Vec<u8>> {
        (self.bytes(state, path)?)
            .map(|(_, bytes)| bytes)
            .ok_or_else(|| refuse(format!("{path} is not in this client")))
    }

    fn clip(&self, state: &AppState, path: &str) -> CommandResult<Animation> {
        read_clip(path, &self.needed(state, path)?)
    }

    fn mesh(&self, state: &AppState, part: &Part) -> CommandResult<PreviewModel> {
        let bytes = self.needed(state, &part.mesh)?;
        let opened = read(part.reader, &bytes, false, 0);
        Ok(opened
            .map_err(|e| refuse(format!("{}: {e}", part.mesh)))?
            .model)
    }

    /// The name of the first file, without its extension.
    fn name(&self) -> &str {
        let first = (self.parts.first().map(|p| &p.mesh)).or(self.clips.first().map(|c| &c.1));
        let file = first.map_or("model", |p| p.rsplit('\\').next().unwrap_or(p));
        file.rsplit_once('.').map_or(file, |(stem, _)| stem)
    }
}

/// A file of the client and its entry.
pub(super) type Old = Option<(Option<usize>, Vec<u8>)>;

pub(super) fn read_clip(path: &str, bytes: &[u8]) -> CommandResult<Animation> {
    ani::read(bytes).map_err(|e| refuse(format!("{path}: {e}")))
}

pub(super) fn extension(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, e)| e)
}

/// How many vertex frames move an item's mesh.
pub(crate) fn frames(model: &PreviewModel) -> usize {
    (model.vertex_animation.as_ref()).map_or(0, |v| v.frames.len())
}

/// The words for the `count` vertex frames of `path` that a `.glb` leaves out.
pub(crate) fn no_frames(path: &str, count: usize) -> Option<String> {
    (count > 0).then(|| {
        format!(
            "The {count} vertex frames that move {path}: a .glb of an item holds its mesh standing still"
        )
    })
}

/// [`legacy_glb_export`] on the app state. Nothing in the client changes.
pub(crate) fn export(
    state: &AppState,
    of: &Of,
    seen: &str,
    target: Option<&Path>,
    form: ModelForm,
) -> CommandResult<GlbExport> {
    // The files beside the chosen one are named after it; a name of another ending is refused before anything.
    let stem = target.map(|t| form.stem(t)).transpose()?;
    if let Some(target) = target {
        // Before any file of the client is read: the place itself.
        glb_forms::places(state, target, &[(file_name(target), Vec::new())])?;
    }
    let shape = of.shape(state)?;
    super::changes::client_seen(state, shape.id, seen)?;
    let (glb, mut lost) = written(state, &shape)?;
    let made = form.files(glb, stem.as_deref().unwrap_or(shape.name()))?;
    lost.extend(made.lost);
    if let Some(target) = target {
        let places = glb_forms::places(state, target, &made.files)?;
        glb_forms::write_all(&places, &made.files)?;
        tracing::info!(
            "model exported as {} new file(s): {}",
            places.len(),
            target.display()
        );
    }
    let name = format!("{}.{}", shape.name(), form.ending());
    let mut notes = shape.notes;
    if !shape.clips.is_empty() && form != ModelForm::Obj {
        notes.push("Motion is sampled at 30 fps, the game's whole frames.".to_owned());
    }
    notes.extend(made.notes);
    notes.push(format!(
        "{} does not say how the client's files were stored: the layout of a .3DC (333 or 444), the ANI_V2 mark, \
         bytes the game does not read.",
        form.a()
    ));
    let files = made.files.into_iter().map(|(name, _)| name).collect();
    Ok(GlbExport {
        name,
        files,
        lost,
        notes,
    })
}

/// The last part of `path`, as text.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `shape` as a `.glb`, read again by its writer, and what it leaves out.
fn written(state: &AppState, shape: &Shape) -> CommandResult<(Vec<u8>, Vec<String>)> {
    let mut lost = shape.lost.clone();
    let mut read = Vec::new();
    for part in &shape.parts {
        let model = shape.mesh(state, part)?;
        lost.extend(no_frames(&part.mesh, frames(&model)));
        let image = match &part.texture {
            Some(path) => match shape.bytes(state, path)? {
                Some((_, bytes)) => {
                    embedded(&bytes, extension(path)).map_err(|e| refuse(format!("{path}: {e}")))?
                }
                None => {
                    lost.push(format!(
                        "{path}: it is not in this client, so its mesh is white"
                    ));
                    white()
                }
            },
            None => white(),
        };
        read.push((model, image, part.alpha));
    }
    let clips: Vec<(&str, Animation)> = (shape.clips.iter())
        .map(|(name, path)| Ok((*name, shape.clip(state, path)?)))
        .collect::<CommandResult<_>>()?;
    let body = shape.body(state)?;
    let glb = pack(shape.kind, shape.name(), &read, &clips, body.as_ref())?;
    Ok((glb, lost))
}

/// The `.glb` called `name` of these meshes, each with its picture and alpha byte, and these clips; `body`: the clip a
/// worn part's body stands in.
pub(crate) fn pack(
    kind: GlbKind,
    name: &str,
    read: &[(PreviewModel, EmbeddedImage, u8)],
    clips: &[(&str, Animation)],
    body: Option<&Animation>,
) -> CommandResult<Vec<u8>> {
    let mut drawn = Vec::new();
    for (model, image, alpha) in read {
        let mesh = (model.meshes.first()).ok_or_else(|| refuse("The file holds no mesh"))?;
        let one = write::Drawn {
            mesh,
            image,
            alpha: *alpha,
        };
        drawn.push((one, model.skeleton.as_ref()));
    }
    if kind == GlbKind::Item {
        let [(one, _)] = &drawn[..] else {
            return Err(refuse("An item is one mesh"));
        };
        return Ok(write::item(name, one)?);
    }
    let mut skinned = Vec::new();
    for (one, skeleton) in drawn {
        skinned.push((
            one,
            skeleton.ok_or_else(|| refuse("The mesh has no bones"))?,
        ));
    }
    // Without a clip the bones stand where the mesh with the most of them has them.
    let most = skinned.iter().max_by_key(|(_, s)| s.joints.len());
    let standing = most.map(|(_, s)| write::standing(s));
    let idle = clips.iter().find(|(name, _)| *name == "idle");
    let skeleton = (idle.or(clips.first()).map(|(_, clip)| clip))
        .or(body)
        .or(standing.as_ref())
        .ok_or_else(|| refuse("There is nothing to export"))?;
    let clips: Vec<_> = clips.iter().map(|(name, clip)| (*name, clip)).collect();
    Ok(write::model(kind, skeleton, &skinned, &clips)?)
}

/// What a mesh without a picture is drawn with.
pub(crate) fn white() -> EmbeddedImage {
    EmbeddedImage {
        width: 4,
        height: 4,
        rgba: vec![255; 64],
    }
}
