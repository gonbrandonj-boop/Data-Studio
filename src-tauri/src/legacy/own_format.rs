//! A client's pictures (DDS, TGA, BMP, JPG, PNG) and WAV sounds replaced in their own form ([`legacy_write`],
//! [`legacy_wave`]), saved, and pictures saved as another kind.
//!
//! A replacement is built on the bytes the entry holds now, in the entry's kind and shape. A picture's is kept as the
//! texture document's replacement (so the editor compares it); a sound's is heard here and named by a token (the
//! SHA-256 of its bytes). Save builds it again from the same file and refuses when anything moved since: the file, the
//! entry's bytes, the document. It is then one Replace in the client's change list: nothing is written into data.sah or
//! data.saf here. A refused save changes nothing.

use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;
use studio_formats::sound::shape::{self as sound_shape, Levels, Shape};
use studio_formats::sound::{ImportReport, WaveInfo, legacy_wave, read_sound};
use studio_formats::texture::import::{self, BuildReport, Image, Stored};
use studio_formats::texture::ktx2::{TexFormat, Texture};
use studio_formats::texture::legacy_read::client_alpha;
use studio_formats::texture::legacy_write::{self, Form, Own, Written};
use tauri::State;
use tauri::ipc::Response;

use super::changes::{self, Change, ClientChanges, Imported, Which};
use super::hold::part_of;
pub(crate) use super::import::refuse_key;
use crate::commands::sounds::{Loaded, SoundDoc};
use crate::commands::textures::{self, TextureDoc};
use crate::error::{CommandError, CommandResult, MISFIT};
use crate::fits::asked_name;
use crate::state::{AppState, OpenArchive};

/// A replacement built in the entry's own form.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnReplaced {
    /// The entry's kind: `dds`, `tga`, `bmp`, `jpg`, `png` or `wav`.
    pub kind: String,
    /// The form the user chose, when it is not the entry's own.
    pub chosen: Option<String>,
    /// What changed on the way (a new size, transparency dropped, channels mixed, ...).
    pub notes: Vec<String>,
    /// The SHA-256 of the bytes built: a sound's save passes it back.
    pub token: String,
}

/// What a save changed: the client's change list.
#[derive(Debug, Clone, Serialize)]
pub struct OwnSaved {
    pub client: ClientChanges,
}

pub(crate) fn refuse(message: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", message)
}

pub(crate) fn read_file(path: &Path) -> CommandResult<Vec<u8>> {
    std::fs::read(path).map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CommandError::new("internal", format!("task failed: {e}")))?
}

/// The bytes entry `entry` of archive `id` holds now: its staged copy (an old client's change list, a pack's or a
/// folder's staged changes) or the archive's own.
pub(crate) fn bytes_now(state: &AppState, id: u64, entry: usize) -> CommandResult<Vec<u8>> {
    match state.staged_replacement(id, entry) {
        Some(p) => read_file(&p),
        None => Ok(state.archive(id)?.pack.read_entry(entry)?),
    }
}

fn changed(title: &str) -> CommandError {
    CommandError::new(
        "conflict",
        format!(
            "{title} is not the file this tab opened any more (a change replaced it or took its replacement back): \
             nothing was changed. Close the tab, open the file again and replace it again."
        ),
    )
}

/// What a picture's replacement is built from, and how.
#[derive(Clone)]
pub(crate) struct Build {
    /// The image file; empty for the picture itself.
    pub file: PathBuf,
    /// The form the user chose; `None` keeps the entry's.
    pub to: Option<Form>,
    pub hotspot: Option<[u16; 2]>,
}

/// The replacement `how` says of `base`, the entry's bytes, which show `current`: in the form of `base`, a cursor's with
/// its hotspot set or kept, or in the form chosen.
fn own_picture(base: &[u8], current: &Texture, how: &Build) -> CommandResult<Written> {
    let Build { file, to, hotspot } = how;
    let image = if file.as_os_str().is_empty() {
        image_of(current)?
    } else {
        super::import::refuse_key(file)?;
        let ext = file
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        import::read_image(&read_file(file)?, &ext)?
    };
    if let Some(form) = to {
        return Ok(legacy_write::write_form(base, &image, *form)?);
    }
    Ok(legacy_write::write_with(
        base,
        &image,
        hotspot.map(|[x, y]| (x, y)),
    )?)
}

/// Why an old client's picture or sound is read only: `why` nothing here writes it back, then how the client changes.
pub(crate) fn not_written(why: &str) -> String {
    format!(
        "Read-only: {why}. An old client's files change through its change list (Import, Replace, Rename, Delete)."
    )
}

/// The decoded picture of `bytes`, as the client reads it.
fn picture(bytes: &[u8], title: &str) -> CommandResult<Texture> {
    let mut texture = textures::load(bytes, title)?.1;
    if let Some(level) = texture.levels.first_mut() {
        client_alpha(bytes, level);
    }
    Ok(texture)
}

/// The texture `texture_id` when it is a client's picture, not a file from the disk.
fn picture_doc(
    docs: &mut std::collections::HashMap<u64, TextureDoc>,
    texture_id: u64,
) -> CommandResult<&mut TextureDoc> {
    let doc = docs
        .get_mut(&texture_id)
        .ok_or_else(|| CommandError::not_found(format!("texture {texture_id} is not open")))?;
    if doc.file.is_some() {
        return Err(refuse(textures::FROM_DISK));
    }
    Ok(doc)
}

/// The document `texture_id` when it is still at `revision`.
fn same_texture(
    docs: &mut std::collections::HashMap<u64, TextureDoc>,
    texture_id: u64,
    revision: u64,
) -> CommandResult<&mut TextureDoc> {
    let doc = picture_doc(docs, texture_id)?;
    if doc.revision != revision {
        return Err(CommandError::new(
            "conflict",
            "the texture changed while this ran: nothing was changed (do it again)",
        ));
    }
    Ok(doc)
}

/// Builds a replacement of the picture `texture_id` from the image file `file`, in the entry's own form, and keeps it
/// as the document's replacement. A cursor's `hotspot` is set (`Some`) or kept.
#[tauri::command]
pub async fn legacy_texture_replace(
    state: State<'_, AppState>,
    texture_id: u64,
    file: PathBuf,
    hotspot: Option<[u16; 2]>,
) -> CommandResult<OwnReplaced> {
    replace_texture_with(&state, texture_id, file, hotspot).await
}

/// The form chosen for a picture's replacement.
fn chosen(doc: &TextureDoc) -> Option<Form> {
    doc.to.as_deref().and_then(Form::from_name)
}

#[cfg(test)]
pub(crate) async fn replace_texture(
    state: &AppState,
    texture_id: u64,
    file: PathBuf,
) -> CommandResult<OwnReplaced> {
    replace_texture_with(state, texture_id, file, None).await
}

/// [`legacy_texture_replace`] on the app state. The format chosen earlier holds for `file` too, unless it cannot hold it.
pub(crate) async fn replace_texture_with(
    state: &AppState,
    texture_id: u64,
    file: PathBuf,
    hotspot: Option<[u16; 2]>,
) -> CommandResult<OwnReplaced> {
    let to = chosen(picture_doc(&mut state.textures(), texture_id)?);
    let mut how = Build { file, to, hotspot };
    let built = build_picture(state, texture_id, how.clone()).await;
    let (Some(form), Err(e)) = (to, &built) else {
        return built;
    };
    if e.code != MISFIT {
        return built;
    }
    how.to = None;
    let mut own = build_picture(state, texture_id, how).await?;
    let why = format!("It is not {}, the format you chose: {e}.", form.name());
    own.notes.insert(0, why);
    Ok(own)
}

/// Builds the replacement `how` says of the picture `texture_id` and keeps it as the document's.
pub(crate) async fn build_picture(
    state: &AppState,
    texture_id: u64,
    how: Build,
) -> CommandResult<OwnReplaced> {
    let (id, entry, title, revision) = {
        let mut docs = state.textures();
        let doc = picture_doc(&mut docs, texture_id)?;
        (doc.archive_id, doc.entry, doc.title.clone(), doc.revision)
    };
    let base = bytes_now(state, id, entry)?;
    let asked = asked_name(&state.archive(id)?.pack, entry);
    let shown = title.clone();
    let Build { file, to, hotspot } = how.clone();
    let (opened, texture, written, kind) = blocking(move || {
        let kind = Own::of(&base).ok_or_else(|| {
            refuse(format!(
                "{shown} is not a DDS, TGA, BMP, JPG, PNG or cursor the studio writes back"
            ))
        })?;
        let opened = picture(&base, &shown)?;
        let written = own_picture(&base, &opened, &how)?;
        // The client's change list has no such check of its own.
        if how.to.is_some()
            && let Some(why) = crate::fits::misfit(asked.as_deref(), &written.bytes)
        {
            return Err(CommandError::new(MISFIT, format!("{shown}: {why}")));
        }
        let kind = how.to.map_or(kind, Form::kind);
        let texture = picture(&written.bytes, &shown)?;
        Ok((opened, texture, written, kind))
    })
    .await?;
    let mut docs = state.textures();
    let doc = same_texture(&mut docs, texture_id, revision)?;
    if doc.current != opened {
        return Err(changed(&title));
    }
    let report = BuildReport {
        source: kind.extension().to_ascii_uppercase(),
        format: texture.format,
        width: texture.width,
        height: texture.height,
        levels: texture.levels.len() as u32,
        file_levels: texture.file_levels,
        psnr: None,
        reason: match to {
            Some(form) => format!("written as {}, the format you chose", form.name()),
            None => format!(
                "kept as a {} like the file it replaces",
                kind.extension().to_ascii_uppercase()
            ),
        },
        notes: match to {
            Some(_) => written.notes.clone(),
            None => Vec::new(),
        },
        size: written.bytes.len(),
    };
    doc.replacement = Some((texture, report, file.display().to_string()));
    doc.to = to.map(|form| form.name().to_owned());
    doc.hotspot = hotspot;
    doc.revision += 1;
    tracing::info!("picture replacement built: {title} from {}", file.display());
    Ok(OwnReplaced {
        kind: kind.extension().to_owned(),
        chosen: doc.to.clone(),
        notes: written.notes,
        token: hex::encode(sha256(&written.bytes)),
    })
}

/// Saves the picture `texture_id`'s replacement in its own form: one Replace in an old client's change list (`seen`:
/// the index its view showed), or an editor's save in a pack or a folder (`over`: the question said yes to).
#[tauri::command]
pub async fn legacy_texture_save(
    state: State<'_, AppState>,
    texture_id: u64,
    seen: Option<String>,
) -> CommandResult<OwnSaved> {
    save_texture(&state, texture_id, seen.as_deref()).await
}

pub(crate) async fn save_texture(
    state: &AppState,
    texture_id: u64,
    seen: Option<&str>,
) -> CommandResult<OwnSaved> {
    let (id, entry, title, revision, how, current, wanted) = {
        let mut docs = state.textures();
        let doc = picture_doc(&mut docs, texture_id)?;
        let (wanted, _, file) = (doc.replacement.clone())
            .ok_or_else(|| refuse("this picture has no replacement to save"))?;
        let at = (doc.archive_id, doc.entry, doc.title.clone(), doc.revision);
        (
            at.0,
            at.1,
            at.2,
            at.3,
            Build {
                file: PathBuf::from(file),
                to: chosen(doc),
                hotspot: doc.hotspot,
            },
            doc.current.clone(),
            wanted.clone(),
        )
    };
    let base = bytes_now(state, id, entry)?;
    let shown = title.clone();
    let to = how.to;
    let (base_sha, bytes) = blocking(move || {
        if picture(&base, &shown)? != current {
            return Err(changed(&shown));
        }
        let written = own_picture(&base, &current, &how)?;
        if picture(&written.bytes, &shown)? != wanted {
            return Err(refuse(format!(
                "{} is not the picture it was when it was chosen: nothing was saved. Replace again from it.",
                how.file.display()
            )));
        }
        Ok((sha256(&base), written.bytes))
    })
    .await?;
    // A cursor's kind names its hotspot, which the save may have set.
    let cursor = studio_formats::legacy::cursor::read(&bytes).ok();
    let keep = |doc: &mut TextureDoc| {
        if let Some((texture, _, _)) = doc.replacement.take() {
            doc.current = texture;
        }
        if let Some(c) = &cursor {
            doc.container = studio_formats::legacy::cursor::words(c);
        }
        if let Some(form) = to {
            // As `import::read_image` names it when the file is opened again.
            doc.container = match form.kind() {
                Own::Dds => form.name().to_owned(),
                kind => kind.extension().to_ascii_uppercase(),
            };
        }
        doc.to = None;
        doc.current_bytes = bytes.len();
        doc.revision += 1;
    };
    let saved = save_bytes(state, id, entry, &base_sha, &bytes, seen, |save| {
        let mut docs = state.textures();
        let doc = same_texture(&mut docs, texture_id, revision)?;
        let saved = save()?;
        keep(doc);
        doc.from_staged = true;
        Ok(saved)
    })?;
    tracing::info!(
        "picture saved in its own form: {title} ({} bytes)",
        bytes.len()
    );
    Ok(saved)
}

/// Keeps `bytes` as entry `entry` of archive `id`, built on its bytes of SHA-256 `base`. `with_doc` locks the editor's
/// document, checks it, calls the save it is given and updates the document; it runs after the client's change list is
/// held (the order the list's save and Undo take them in).
pub(crate) fn save_bytes(
    state: &AppState,
    id: u64,
    entry: usize,
    base: &[u8; 32],
    bytes: &[u8],
    seen: Option<&str>,
    with_doc: impl FnOnce(&dyn Fn() -> CommandResult<OwnSaved>) -> CommandResult<OwnSaved>,
) -> CommandResult<OwnSaved> {
    let still = |title: &str| match sha256(&bytes_now(state, id, entry)?) == *base {
        true => Ok(()),
        false => Err(changed(title)),
    };
    let archive = state.archive(id)?;
    let title = archive.pack.display_name(entry);
    drop(archive);
    let seen = seen.ok_or_else(|| refuse("the client's index was not given: nothing was saved"))?;
    let archive = changes::client_seen(state, id, seen)?;
    let work = changes::work_of(state, &archive)?;
    let _held = changes::hold(&work)?;
    let archive = changes::client_seen(state, id, seen)?;
    with_doc(&|| {
        still(&title)?;
        let view = replace_in_list(&work, &archive, id, entry, bytes)?;
        Ok(OwnSaved { client: view })
    })
}

/// One Replace of `entry` by `bytes` in the client's change list, which the caller holds. Refused, its copy goes and
/// the list is as it was ([`changes::commit`]).
pub(crate) fn replace_in_list(
    work: &Path,
    archive: &OpenArchive,
    id: u64,
    entry: usize,
    bytes: &[u8],
) -> CommandResult<ClientChanges> {
    let mut list = changes::current(archive, work)?;
    let index = archive.pack.client().index();
    let path = (index.files().get(entry).map(|(path, _)| path.clone()))
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let n = changes::reserve(&mut list);
    write_atomically(&part_of(work, n), bytes)?;
    let copy = Imported {
        file: format!("{n}.copy"),
        size: bytes.len() as u64,
        sha256: hex::encode(sha256(bytes)),
        from: None,
        sealed: false,
        opened: false,
        paired: None,
    };
    let which = Which::at(&index.files(), entry);
    let made = [copy.file.clone()];
    let change = Change::Replace {
        entry,
        path,
        copy,
        which,
    };
    changes::commit(work, archive, id, list, vec![(n, change)], &made)
}

/// The image a texture holds: its stored levels, as blocks when they are DXT blocks.
fn image_of(texture: &Texture) -> CommandResult<Image> {
    let stored: Vec<Vec<u8>> = (texture.levels.iter())
        .take((texture.file_levels as usize).max(1))
        .cloned()
        .collect();
    let first = stored
        .first()
        .ok_or_else(|| refuse("the picture holds no pixels"))?;
    let stored = match texture.format {
        TexFormat::Bc1 | TexFormat::Bc2 | TexFormat::Bc3 => Stored::Blocks {
            format: texture.format,
            levels: stored,
        },
        TexFormat::Rgba8 => Stored::Rgba(stored),
        other => Stored::Rgba(vec![studio_formats::texture::codec::decode_level(
            other,
            texture.width,
            texture.height,
            first,
        )?]),
    };
    Ok(Image {
        width: texture.width,
        height: texture.height,
        stored,
        kind: String::new(),
    })
}

/// Saves the picture `texture_id` as the file `target`, of the kind its extension names: in the entry's own kind,
/// the entry's bytes as they are; in any other, as [`legacy_write::write_new`] writes it. Never into an old client's
/// folder or an install.
#[tauri::command]
pub async fn legacy_texture_save_as(
    state: State<'_, AppState>,
    texture_id: u64,
    target: PathBuf,
) -> CommandResult<Vec<String>> {
    save_texture_as(&state, texture_id, target).await
}

pub(crate) async fn save_texture_as(
    state: &AppState,
    texture_id: u64,
    target: PathBuf,
) -> CommandResult<Vec<String>> {
    let ext = target
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kind = Own::from_extension(&ext)
        .ok_or_else(|| refuse("save a picture as .dds, .tga, .bmp, .jpg or .png"))?;
    super::import::refuse_key(&target).map_err(|_| {
        refuse("A place holding key material was chosen: the studio never writes a picture there. Nothing was written.")
    })?;
    crate::project::refuse_export_into(state, &target, "The file")?;
    let (id, entry, title, texture, file) = {
        let docs = state.textures();
        let doc = docs
            .get(&texture_id)
            .ok_or_else(|| CommandError::not_found(format!("texture {texture_id} is not open")))?;
        (
            doc.archive_id,
            doc.entry,
            doc.title.clone(),
            doc.current.clone(),
            doc.file.clone(),
        )
    };
    let base = match file {
        Some(file) => textures::read_disk(&file)?,
        None => bytes_now(state, id, entry)?,
    };
    let to = target.clone();
    let notes = blocking(move || {
        let written = if Own::of(&base) == Some(kind) && picture(&base, &title)? == texture {
            Written {
                bytes: base,
                notes: Vec::new(),
            }
        } else {
            legacy_write::write_new(kind, &image_of(&texture)?)?
        };
        write_atomically(&to, &written.bytes)?;
        Ok(written.notes)
    })
    .await?;
    tracing::info!("picture saved as {}", target.display());
    Ok(notes)
}

fn sound_doc(
    docs: &mut std::collections::HashMap<u64, SoundDoc>,
    sound_id: u64,
) -> CommandResult<&mut SoundDoc> {
    docs.get_mut(&sound_id)
        .ok_or_else(|| CommandError::not_found(format!("sound {sound_id} is not open")))
}

/// What a sound's replacement starts from: `file` (a WAV) built in the form of the sound `stored`, or (no file)
/// `stored` itself, turned into PCM when it is ADPCM.
fn base_sound(stored: &[u8], file: &Path) -> CommandResult<Written> {
    if !file.as_os_str().is_empty() {
        super::import::refuse_key(file)?;
        return Ok(legacy_wave::replace(stored, &read_file(file)?)?);
    }
    if legacy_wave::is_adpcm(stored) {
        return Ok(legacy_wave::to_pcm(stored)?);
    }
    Ok(Written {
        bytes: stored.to_vec(),
        notes: Vec::new(),
    })
}

/// A sound's replacement: its base ([`base_sound`]) with `shape` applied when there is one, and what the sound tab
/// shows of it. With no file and no shape the sound itself is turned from ADPCM into PCM.
fn own_sound(
    stored: &[u8],
    file: &Path,
    shape: Option<&Shape>,
) -> CommandResult<(Written, WaveInfo)> {
    let written = match shape {
        None if file.as_os_str().is_empty() => legacy_wave::to_pcm(stored)?,
        None => base_sound(stored, file)?,
        Some(shape) => {
            let base = base_sound(stored, file)?;
            let cut = sound_shape::apply(&base.bytes, shape)?;
            Written {
                bytes: cut.bytes,
                notes: [base.notes, cut.notes].concat(),
            }
        }
    };
    // The game's own reader shows it; one it refuses (a chunk it cannot read, kept from the file it replaces) is shown
    // as the 16-bit copy it is heard from.
    let shown = match read_sound(&written.bytes) {
        Ok(sound) => sound,
        Err(_) => read_sound(&legacy_wave::listen(&written.bytes)?)?,
    };
    Ok((written, shown))
}

/// What a replacement was made from, in words.
fn source_words(stored: &[u8], file: &Path, shape: Option<&Shape>) -> String {
    let base = match (file.as_os_str().is_empty(), legacy_wave::is_adpcm(stored)) {
        (true, true) => "This sound, turned from ADPCM into PCM",
        (true, false) => "This sound",
        (false, _) => "WAV, kept in the sound's own encoding and channels",
    };
    match shape {
        Some(shape) => format!("{base}, {}", shape.words()),
        None => base.to_owned(),
    }
}

/// Builds a replacement of the WAV `sound_id` from the WAV file `file`, in the sound's own encoding and channels, and
/// keeps it as the document's replacement.
#[tauri::command]
pub async fn legacy_sound_replace(
    state: State<'_, AppState>,
    sound_id: u64,
    file: PathBuf,
) -> CommandResult<OwnReplaced> {
    replace_sound(&state, sound_id, file).await
}

/// A replacement from `file` (none: the sound itself as PCM), neither trimmed nor levelled.
pub(crate) async fn replace_sound(
    state: &AppState,
    sound_id: u64,
    file: PathBuf,
) -> CommandResult<OwnReplaced> {
    build_sound(state, sound_id, file, None).await
}

/// Trims and levels the sound `sound_id` as `shape` says, or (none) takes the trim and level away. It acts on what the
/// replacement was made from (the file chosen, else the sound itself), never on an earlier trim: the same recipe
/// gives the same sound. The sound stored is not changed; the result waits as the replacement.
#[tauri::command]
pub async fn legacy_sound_shape(
    state: State<'_, AppState>,
    sound_id: u64,
    shape: Option<Shape>,
) -> CommandResult<OwnReplaced> {
    shape_sound(&state, sound_id, shape).await
}

pub(crate) async fn shape_sound(
    state: &AppState,
    sound_id: u64,
    shape: Option<Shape>,
) -> CommandResult<OwnReplaced> {
    let file = {
        let mut docs = state.sounds();
        let doc = sound_doc(&mut docs, sound_id)?;
        let file = (doc.replacement.as_ref()).map_or_else(PathBuf::new, |r| PathBuf::from(&r.2));
        let plain = file.as_os_str().is_empty() && !legacy_wave::is_adpcm(&doc.stored);
        if shape.is_none() && plain {
            // The sound itself with nothing done to it is no replacement.
            let was = doc.replacement.take().is_some();
            doc.shape = None;
            doc.revision += u64::from(was);
            return Ok(OwnReplaced {
                kind: "wav".into(),
                chosen: None,
                notes: Vec::new(),
                token: String::new(),
            });
        }
        file
    };
    build_sound(state, sound_id, file, shape).await
}

async fn build_sound(
    state: &AppState,
    sound_id: u64,
    file: PathBuf,
    shape: Option<Shape>,
) -> CommandResult<OwnReplaced> {
    let (stored, revision) = {
        let mut docs = state.sounds();
        let doc = sound_doc(&mut docs, sound_id)?;
        (doc.stored.clone(), doc.revision)
    };
    let path = file.clone();
    let (written, sound, source) = blocking(move || {
        let (written, sound) = own_sound(&stored, &path, shape.as_ref())?;
        Ok((written, sound, source_words(&stored, &path, shape.as_ref())))
    })
    .await?;
    let mut docs = state.sounds();
    let doc = sound_doc(&mut docs, sound_id)?;
    if doc.revision != revision {
        return Err(CommandError::new(
            "conflict",
            "the sound changed while this ran: nothing was changed (do it again)",
        ));
    }
    let token = hex::encode(sha256(&written.bytes));
    let report = ImportReport {
        source,
        sound,
        notes: written.notes.clone(),
    };
    doc.replacement = Some((written.bytes, report, file.display().to_string()));
    doc.shape = shape;
    doc.revision += 1;
    tracing::info!(
        "sound replacement built in its own form: {} from {}",
        doc.title,
        file.display()
    );
    Ok(OwnReplaced {
        kind: "wav".into(),
        chosen: None,
        notes: written.notes,
        token,
    })
}

/// What the sound editor's Trim and level panel shows: the sound a trim acts on, the sound built, and the recipe.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundLevels {
    /// What the replacement is made from before any trim or level: the file chosen, else the sound itself.
    pub base: Levels,
    /// The replacement waiting, when there is one.
    pub built: Option<Levels>,
    pub shape: Option<Shape>,
}

/// The levels of the sound `sound_id` and of its replacement ([`SoundLevels`]).
#[tauri::command]
pub async fn legacy_sound_levels(
    state: State<'_, AppState>,
    sound_id: u64,
) -> CommandResult<SoundLevels> {
    sound_levels(&state, sound_id).await
}

pub(crate) async fn sound_levels(state: &AppState, sound_id: u64) -> CommandResult<SoundLevels> {
    let (stored, replacement, shape) = {
        let mut docs = state.sounds();
        let doc = sound_doc(&mut docs, sound_id)?;
        let replacement = (doc.replacement.as_ref()).map(|r| (r.0.clone(), PathBuf::from(&r.2)));
        (doc.stored.clone(), replacement, doc.shape)
    };
    blocking(move || {
        let (base, built) = match (&replacement, shape) {
            (None, _) => (sound_shape::levels(&stored)?, None),
            (Some((bytes, _)), None) => {
                let levels = sound_shape::levels(bytes)?;
                (levels.clone(), Some(levels))
            }
            (Some((bytes, file)), Some(_)) => (
                sound_shape::levels(&base_sound(&stored, file)?.bytes)?,
                Some(sound_shape::levels(bytes)?),
            ),
        };
        Ok(SoundLevels { base, built, shape })
    })
    .await
}

/// A 16-bit PCM WAV to listen to: the sound as stored (IMA ADPCM decoded too), or its replacement.
#[tauri::command]
pub async fn legacy_sound_listen(
    state: State<'_, AppState>,
    sound_id: u64,
    replacement: bool,
) -> CommandResult<Response> {
    Ok(Response::new(
        listen_sound(&state, sound_id, replacement).await?,
    ))
}

pub(crate) async fn listen_sound(
    state: &AppState,
    sound_id: u64,
    replacement: bool,
) -> CommandResult<Vec<u8>> {
    let bytes = {
        let mut docs = state.sounds();
        let doc = sound_doc(&mut docs, sound_id)?;
        match (replacement, &doc.replacement) {
            (false, _) => doc.stored.clone(),
            (true, Some((bytes, ..))) => bytes.clone(),
            (true, None) => return Err(refuse("this sound has no replacement")),
        }
    };
    blocking(move || Ok(legacy_wave::listen(&bytes)?)).await
}

/// Saves the sound `sound_id`'s replacement in its own form: built again from its file on the sound's bytes, and
/// refused unless it is the same.
#[tauri::command]
pub async fn legacy_sound_save(
    state: State<'_, AppState>,
    sound_id: u64,
    seen: Option<String>,
) -> CommandResult<OwnSaved> {
    save_sound(&state, sound_id, seen.as_deref()).await
}

pub(crate) async fn save_sound(
    state: &AppState,
    sound_id: u64,
    seen: Option<&str>,
) -> CommandResult<OwnSaved> {
    let (id, entry, title, stored, revision, file, wanted, shape) = {
        let mut docs = state.sounds();
        let doc = sound_doc(&mut docs, sound_id)?;
        let (wanted, _, file) = (doc.replacement.clone())
            .ok_or_else(|| refuse("this sound has no replacement to save"))?;
        let at = (
            doc.archive_id,
            doc.entry,
            doc.title.clone(),
            doc.stored.clone(),
            doc.revision,
        );
        let file = PathBuf::from(file);
        (at.0, at.1, at.2, at.3, at.4, file, wanted, doc.shape)
    };
    let base_sha = sha256(&stored);
    let bytes = blocking(move || {
        let (written, _) = own_sound(&stored, &file, shape.as_ref())?;
        if written.bytes != wanted {
            return Err(refuse(format!(
                "{} is not the sound it was when it was chosen: nothing was saved. Replace again from it.",
                file.display()
            )));
        }
        Ok(written.bytes)
    })
    .await?;
    let keep = |doc: &mut SoundDoc| {
        doc.current = match read_sound(&bytes) {
            Ok(sound) => Loaded::Wave {
                bytes: bytes.clone(),
                sound,
            },
            Err(e) => Loaded::Refused {
                error: e.to_string(),
            },
        };
        doc.own_form = legacy_wave::writable(&bytes).map_err(|e| e.to_string());
        doc.stored = bytes.clone();
        doc.current_bytes = bytes.len();
        doc.replacement = None;
        doc.shape = None;
        doc.revision += 1;
    };
    let saved = save_bytes(state, id, entry, &base_sha, &bytes, seen, |save| {
        let mut docs = state.sounds();
        let doc = sound_doc(&mut docs, sound_id)?;
        if doc.revision != revision {
            return Err(CommandError::new(
                "conflict",
                "the sound changed while this ran: nothing was saved (do it again)",
            ));
        }
        let saved = save()?;
        keep(doc);
        doc.from_staged = true;
        Ok(saved)
    })?;
    tracing::info!(
        "sound saved in its own form: {title} ({} bytes)",
        bytes.len()
    );
    Ok(saved)
}
