//! Texture viewer commands. A picture of a client (DDS, TGA, BMP, JPG, PNG, GIF, CUR) or a KTX2 texture is decoded in Rust; the UI asks for one
//! mip level at a time as raw RGBA. A picture is replaced in its own form ([`crate::legacy::own_format`]).

use std::io::Read as _;
use std::path::{Component, Path, PathBuf, Prefix};

use serde::Serialize;
use studio_formats::texture::codec::{box_filter_half, decode_level, encode_png};
use studio_formats::texture::import::{self, BuildReport, Stored};
use studio_formats::texture::ktx2::{self, Texture, level_size};
use studio_formats::texture::{gif, ktx2_file, legacy_read, legacy_write};
use tauri::State;
use tauri::ipc::Response;

use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// Why a picture opened from a file on disk is read-only.
pub(crate) const FROM_DISK: &str =
    "Read-only: opened from a file on your disk. Save as… writes it as a new file.";
/// The largest file opened from disk: a full chain of 8192x8192 in 32 bits fits.
const MAX_DISK_FILE: u64 = 512 << 20;
/// The files opened from disk, by extension (`PICTURE_FILES` in ownRules.ts).
const PICTURES: [&str; 9] = [
    "dds", "tga", "bmp", "png", "jpg", "jpeg", "gif", "cur", "ktx2",
];

/// An open texture and the archive entry it came from.
pub struct TextureDoc {
    /// 0, which no archive has, for a file on disk; `entry` is then the document's own id.
    pub archive_id: u64,
    pub entry: usize,
    /// The file on disk it was opened from ([`texture_open_file`]).
    pub file: Option<PathBuf>,
    pub title: String,
    /// The image kind ("DDS (DXT5)", "TGA", ...).
    pub container: String,
    pub current: Texture,
    pub current_bytes: usize,
    /// The texture built, its report and the image file it was built from: empty for this texture in another format.
    pub replacement: Option<(Texture, BuildReport, String)>,
    /// The format the user chose for the replacement, by name (`texture_format.rs`); `None` leaves it to the
    /// file it replaces.
    pub to: Option<String>,
    /// The current bytes come from the client's change list, not its archive.
    pub from_staged: bool,
    /// Bumped on every change to the current texture or the replacement: a stage that began before a change is refused,
    /// and the UI keys its pixel cache on it.
    pub revision: u64,
    /// `Ok` when the entry is a picture written back in its own form, else why not.
    pub own_form: Result<(), String>,
    /// The hotspot a cursor's replacement is built with; `None` keeps the cursor's.
    pub hotspot: Option<[u16; 2]>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TexView {
    pub format: String,
    pub width: u32,
    pub height: u32,
    /// Width and height of every level held, largest first.
    pub levels: Vec<(u32, u32)>,
    /// Levels the source file held; the rest were generated with the client's filter.
    pub file_levels: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Replacement {
    pub view: TexView,
    pub report: BuildReport,
    /// The image file it was built from; empty for this texture in another format.
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureInfo {
    pub texture_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub container: String,
    pub read_only_reason: Option<String>,
    pub current: TexView,
    pub current_bytes: usize,
    pub replacement: Option<Replacement>,
    pub from_staged: bool,
    pub revision: u64,
    /// Differences between the replacement and the current texture worth a second look.
    pub warnings: Vec<String>,
    /// The hotspot a waiting cursor replacement was built with; `None` with none
    /// waiting, or when it keeps the cursor's own.
    pub hotspot: Option<[u16; 2]>,
    /// How many icons across the game cuts this texture into, when it is one of a client's icon sheets
    /// (`texture_part::atlas_columns`); `None` for any other texture.
    pub atlas_columns: Option<u32>,
}

fn view(t: &Texture) -> TexView {
    TexView {
        format: t.format.name().to_owned(),
        width: t.width,
        height: t.height,
        levels: (0..t.levels.len() as u32)
            .map(|n| level_size(t.width, t.height, n))
            .collect(),
        file_levels: t.file_levels,
    }
}

fn warnings(doc: &TextureDoc) -> Vec<String> {
    let Some((r, report, _)) = &doc.replacement else {
        return Vec::new();
    };
    let c = &doc.current;
    let mut out = Vec::new();
    if (r.width, r.height) != (c.width, c.height) {
        out.push(format!(
            "The replacement is {}×{}; the current texture is {}×{}. Interface textures are often read by pixel position, so a \
             different size can misplace parts of an atlas.",
            r.width, r.height, c.width, c.height
        ));
    }
    if r.format != c.format {
        out.push(format!(
            "Stored as {} (the current texture is {}): {}.",
            r.format.name(),
            c.format.name(),
            report.reason
        ));
    }
    out.extend(report.notes.iter().cloned());
    out
}

pub(crate) fn info(id: u64, doc: &TextureDoc) -> TextureInfo {
    let read_only_reason = match (&doc.file, &doc.own_form) {
        (Some(_), _) => Some(FROM_DISK.to_owned()),
        (None, Err(why)) => Some(crate::legacy::own_format::not_written(why)),
        (None, Ok(())) => None,
    };
    TextureInfo {
        hotspot: doc.replacement.as_ref().and(doc.hotspot),
        atlas_columns: super::texture_part::atlas_columns(doc),
        texture_id: id,
        archive_id: doc.archive_id,
        entry: doc.entry,
        title: doc.title.clone(),
        container: doc.container.clone(),
        read_only_reason,
        current: view(&doc.current),
        current_bytes: doc.current_bytes,
        replacement: doc
            .replacement
            .as_ref()
            .map(|(t, report, file)| Replacement {
                view: view(t),
                report: report.clone(),
                file: file.clone(),
            }),
        from_staged: doc.from_staged,
        revision: doc.revision,
        warnings: warnings(doc),
    }
}

fn with_doc<T>(
    state: &AppState,
    id: u64,
    f: impl FnOnce(&mut TextureDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    let mut docs = state.textures();
    let doc = docs
        .get_mut(&id)
        .ok_or_else(|| CommandError::not_found(format!("texture {id} is not open")))?;
    f(doc)
}

/// Decodes an entry's bytes: its container name and the texture.
pub(crate) fn load(bytes: &[u8], name: &str) -> CommandResult<(String, Texture)> {
    // A picture is known by its bytes, as the game tells it: an unnamed entry (`~<n>\<folder>\<id>`) has no extension
    // to go by.
    let ext = match crate::fits::picture(bytes) {
        // A cursor's bytes start as a TGA's; its name tells it.
        _ if name.to_ascii_lowercase().ends_with(".cur") => "cur".to_owned(),
        Some(kind) => kind.to_owned(),
        None => name.rsplit('.').next().unwrap_or("").to_ascii_lowercase(),
    };
    let image = if ktx2_file::is(bytes) || ext == "ktx2" {
        ktx2_file::read(bytes)?
    } else if ext == "gif" || bytes.starts_with(b"GIF8") {
        gif::read(bytes)?
    } else {
        import::read_image(bytes, &ext)?
    };
    let (format, levels) = match image.stored {
        Stored::Blocks { format, levels } => (format, levels),
        Stored::Rgba(levels) => (ktx2::TexFormat::Rgba8, levels),
    };
    let file_levels = levels.len() as u32;
    Ok((
        image.kind,
        Texture {
            format,
            width: image.width,
            height: image.height,
            levels,
            file_levels,
        },
    ))
}

/// Reads an entry (its staged replacement when there is one) into a new document.
fn read_doc(
    archive: &OpenArchive,
    archive_id: u64,
    entry: usize,
    name: String,
    staged: Option<PathBuf>,
) -> CommandResult<TextureDoc> {
    let (bytes, from_staged) = match staged {
        Some(p) => (
            std::fs::read(&p)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", p.display())))?,
            true,
        ),
        None => (archive.pack.read_entry(entry)?, false),
    };
    let (container, mut current) = load(&bytes, &name)?;
    if let Some(level) = current.levels.first_mut() {
        legacy_read::client_alpha(&bytes, level);
    }
    Ok(TextureDoc {
        archive_id,
        entry,
        file: None,
        title: name,
        container,
        current,
        current_bytes: bytes.len(),
        replacement: None,
        to: None,
        from_staged,
        revision: 0,
        own_form: legacy_write::writable(&bytes).map_err(|e| e.to_string()),
        hotspot: None,
    })
}

/// Opens a texture entry of an open archive. An entry already open returns the same document; an entry with a staged
/// replacement opens the staged bytes.
#[tauri::command]
pub async fn texture_open(
    state: State<'_, AppState>,
    archive_id: u64,
    entry: usize,
) -> CommandResult<TextureInfo> {
    open_texture(&state, archive_id, entry).await
}

/// [`texture_open`] on the app state.
pub(crate) async fn open_texture(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<TextureInfo> {
    // Staged changes can move while the entry decodes; the entry is then read again from what is staged now.
    for _ in 0..3 {
        if let Some((id, doc)) = state
            .textures()
            .iter()
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
        {
            return Ok(info(*id, doc));
        }
        let generation = state.change_generation();
        let archive = state.archive(archive_id)?;
        let staged = state.staged_replacement(archive_id, entry);
        let name = archive.pack.display_name(entry);
        let doc = tauri::async_runtime::spawn_blocking(move || {
            read_doc(&archive, archive_id, entry, name, staged)
        })
        .await
        .map_err(|e| CommandError::new("internal", format!("open task failed: {e}")))??;
        let mut docs = state.textures();
        if let Some((existing, d)) = docs
            .iter()
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
        {
            return Ok(info(*existing, d));
        }
        if state.change_generation() != generation {
            continue;
        }
        state.archive(archive_id)?;
        let id = state.next_id();
        tracing::trace!(
            "texture opened: {} ({}, {} {}x{}, {} levels)",
            doc.title,
            doc.container,
            doc.current.format.name(),
            doc.current.width,
            doc.current.height,
            doc.current.levels.len()
        );
        let out = info(id, &doc);
        docs.insert(id, doc);
        return Ok(out);
    }
    Err(CommandError::new(
        "busy",
        "the archive's staged changes kept moving while the texture opened; open it again",
    ))
}

/// The picture or texture file `path` as Windows finally opens it: a plain file on a drive or a share, by its name one
/// the viewer opens, and no key material.
fn disk_file(path: &Path) -> CommandResult<PathBuf> {
    let refuse = |why: &str| {
        let why = format!("{} {why}", path.display());
        Err(CommandError::new("invalid_input", why))
    };
    crate::legacy::own_format::refuse_key(path).map_err(|_| {
        CommandError::new("invalid_input", "this is key material: it is not opened")
    })?;
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", path.display()));
    let file = std::fs::canonicalize(path).map_err(io)?;
    let extension = (file.extension()).map(|e| e.to_string_lossy().to_ascii_lowercase());
    let extension = extension.as_deref().unwrap_or_default();
    if !PICTURES.contains(&extension) {
        return refuse("is not a picture or texture file the studio opens");
    }
    let stored = match file.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(_) | Prefix::VerbatimDisk(_) => true,
            Prefix::UNC(_, share) | Prefix::VerbatimUNC(_, share) => {
                !share.eq_ignore_ascii_case("pipe")
            }
            _ => false,
        },
        _ => false,
    };
    if !stored || !std::fs::metadata(&file).map_err(io)?.is_file() {
        return refuse("is not a file");
    }
    Ok(file)
}

/// The bytes of the picture or texture file `path` ([`disk_file`]), never more than [`MAX_DISK_FILE`].
pub(crate) fn read_disk(path: &Path) -> CommandResult<Vec<u8>> {
    let io = |e: std::io::Error| CommandError::new("io", format!("{}: {e}", path.display()));
    let file = std::fs::File::open(disk_file(path)?).map_err(io)?;
    let mut bytes = Vec::new();
    let mut size = file.metadata().map_err(io)?.len();
    if size <= MAX_DISK_FILE {
        // It may grow meanwhile.
        size = (file.take(MAX_DISK_FILE + 1).read_to_end(&mut bytes)).map_err(io)? as u64;
    }
    if size > MAX_DISK_FILE {
        let why = format!(
            "{} is over 512 MiB: no texture is that large",
            path.display()
        );
        return Err(CommandError::new("invalid_input", why));
    }
    Ok(bytes)
}

/// Opens a picture or texture file from disk, to look at and to save as another kind. One open already is the same
/// document.
#[tauri::command]
pub async fn texture_open_file(
    state: State<'_, AppState>,
    path: PathBuf,
) -> CommandResult<TextureInfo> {
    open_file(&state, &path).await
}

/// [`texture_open_file`] on the app state.
pub(crate) async fn open_file(state: &AppState, path: &Path) -> CommandResult<TextureInfo> {
    let file = disk_file(path)?;
    let open = |docs: &std::collections::HashMap<u64, TextureDoc>| {
        (docs.iter())
            .find(|(_, d)| d.file.as_ref() == Some(&file))
            .map(|(id, d)| info(*id, d))
    };
    if let Some(info) = open(&state.textures()) {
        return Ok(info);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (title, from) = (name.into_owned(), file.clone());
    let mut doc = tauri::async_runtime::spawn_blocking(move || -> CommandResult<TextureDoc> {
        let bytes = read_disk(&from)?;
        let (container, mut current) = load(&bytes, &title)?;
        if let Some(level) = current.levels.first_mut() {
            legacy_read::client_alpha(&bytes, level);
        }
        Ok(TextureDoc {
            archive_id: 0,
            entry: 0,
            file: Some(from),
            title,
            container,
            current,
            current_bytes: bytes.len(),
            replacement: None,
            to: None,
            from_staged: false,
            revision: 0,
            own_form: Ok(()),
            hotspot: None,
        })
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("open task failed: {e}")))??;
    let mut docs = state.textures();
    if let Some(info) = open(&docs) {
        return Ok(info);
    }
    let id = state.next_id();
    doc.entry = id as usize;
    tracing::info!("texture file opened: {} ({})", doc.title, doc.container);
    let out = info(id, &doc);
    docs.insert(id, doc);
    Ok(out)
}

#[tauri::command]
pub fn texture_info(state: State<'_, AppState>, texture_id: u64) -> CommandResult<TextureInfo> {
    texture_info_of(&state, texture_id)
}

/// [`texture_info`] on the app state.
pub(crate) fn texture_info_of(state: &AppState, texture_id: u64) -> CommandResult<TextureInfo> {
    with_doc(state, texture_id, |doc| Ok(info(texture_id, doc)))
}

fn side(doc: &TextureDoc, replacement: bool) -> CommandResult<&Texture> {
    if replacement {
        doc.replacement
            .as_ref()
            .map(|(t, _, _)| t)
            .ok_or_else(|| CommandError::new("invalid_input", "this texture has no replacement"))
    } else {
        Ok(&doc.current)
    }
}

/// One mip level as tightly packed RGBA (`width * height * 4` bytes; an `ArrayBuffer` in the UI).
#[tauri::command]
pub async fn texture_level(
    state: State<'_, AppState>,
    texture_id: u64,
    replacement: bool,
    level: usize,
) -> CommandResult<Response> {
    let (format, width, height, data) = with_doc(&state, texture_id, |doc| {
        let t = side(doc, replacement)?;
        let data = t
            .levels
            .get(level)
            .ok_or_else(|| CommandError::not_found(format!("level {level}")))?;
        let (w, h) = level_size(t.width, t.height, level as u32);
        Ok((t.format, w, h, data.clone()))
    })?;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(Response::new(decode_level(format, width, height, &data)?))
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("decode task failed: {e}")))?
}

/// The level a small picture of a texture is taken from: the smallest whose longer side is still `least` pixels,
/// the largest when the texture itself is smaller.
fn peek_level(width: u32, height: u32, levels: usize, least: u32) -> usize {
    (0..levels)
        .rev()
        .find(|&l| {
            let (w, h) = level_size(width, height, l as u32);
            w.max(h) >= least
        })
        .unwrap_or(0)
}

/// The largest `least` a small picture is asked with: the page draws it no wider.
const PEEK_MOST: u32 = 1024;

/// [`texture_peek`]'s answer for a texture read: four little-endian `u32`s (the picture's width and height, then the
/// texture's own), then the picture's tightly packed RGBA. A texture stored with one level only (a TGA, a BMP, a DDS
/// without smaller levels) is halved here until one more halving would make it smaller than `least`: its whole
/// size never goes to the page for a small picture.
fn peek_of(texture: &Texture, least: u32) -> CommandResult<Vec<u8>> {
    let level = peek_level(texture.width, texture.height, texture.levels.len(), least);
    let data = texture
        .levels
        .get(level)
        .ok_or_else(|| CommandError::not_found("the texture holds no level"))?;
    let (mut w, mut h) = level_size(texture.width, texture.height, level as u32);
    let mut rgba = decode_level(texture.format, w, h, data)?;
    while w.max(h) / 2 >= least && w.max(h) > 1 {
        (w, h, rgba) = box_filter_half(w, h, &rgba);
    }
    let mut out = Vec::with_capacity(16 + rgba.len());
    for n in [w, h, texture.width, texture.height] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    out.extend_from_slice(&rgba);
    Ok(out)
}

/// A client's texture as a small picture, for a file's Properties: see [`peek_of`]. Nothing is opened or kept, so a
/// texture open in an editor is not touched by it; an entry with a staged replacement shows the staged bytes, as
/// its editor would.
#[tauri::command]
pub async fn texture_peek(
    state: State<'_, AppState>,
    archive_id: u64,
    entry: usize,
    least: u32,
) -> CommandResult<Response> {
    let archive = state.archive(archive_id)?;
    let staged = state.staged_replacement(archive_id, entry);
    let name = archive.pack.display_name(entry);
    tauri::async_runtime::spawn_blocking(move || {
        let doc = read_doc(&archive, archive_id, entry, name, staged)?;
        Ok(Response::new(peek_of(
            &doc.current,
            least.clamp(1, PEEK_MOST),
        )?))
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("decode task failed: {e}")))?
}

#[tauri::command]
pub fn texture_clear_replacement(
    state: State<'_, AppState>,
    texture_id: u64,
) -> CommandResult<TextureInfo> {
    clear_replacement(&state, texture_id)
}

/// [`texture_clear_replacement`] on the app state.
pub(crate) fn clear_replacement(state: &AppState, texture_id: u64) -> CommandResult<TextureInfo> {
    with_doc(state, texture_id, |doc| {
        doc.replacement = None;
        doc.to = None;
        doc.revision += 1;
        Ok(info(texture_id, doc))
    })
}

/// `bytes` to `file` through the studio's one atomic write (`working::write_atomic`: a temporary file of its own
/// under a unique name, created new, renamed over `file`, removed on a failure). It was a `<file>.partial` beside
/// the file, which wrote over, and on a failure removed, a file of that name the user already had.
pub(crate) fn write_atomic(file: &std::path::Path, bytes: &[u8]) -> CommandResult<()> {
    super::working::write_atomic(file, bytes)
}

/// Exports one level as PNG; with `part` (`[x, y, width, height]` in that level's pixels) only that part of it,
/// which must lie inside the level; with `shown` (red, green, blue, alpha) the channels as the page shows them
/// (`texture_part::planes`). Only `file` is written (`write_atomic`): no texture, sheet or client
/// changes.
#[tauri::command]
pub async fn texture_export(
    state: State<'_, AppState>,
    texture_id: u64,
    replacement: bool,
    level: usize,
    part: Option<[u32; 4]>,
    shown: Option<[bool; 4]>,
    file: PathBuf,
) -> CommandResult<usize> {
    crate::project::refuse_export_into(&state, &file, "The export file")?;
    let texture = with_doc(
        &state,
        texture_id,
        |doc| Ok(side(doc, replacement)?.clone()),
    )?;
    let path = file.clone();
    let size = tauri::async_runtime::spawn_blocking(move || -> CommandResult<usize> {
        let data = texture
            .levels
            .get(level)
            .ok_or_else(|| CommandError::not_found(format!("level {level}")))?;
        let (w, h) = level_size(texture.width, texture.height, level as u32);
        let mut rgba = decode_level(texture.format, w, h, data)?;
        if let Some(shown) = shown {
            super::texture_part::planes(&mut rgba, shown);
        }
        let bytes = match part {
            Some(part) => {
                let (pw, ph, cut) = super::texture_part::cut(&rgba, (w, h), part)?;
                encode_png(pw, ph, &cut)?
            }
            None => encode_png(w, h, &rgba)?,
        };
        write_atomic(&path, &bytes)?;
        Ok(bytes.len())
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("export task failed: {e}")))??;
    tracing::info!("texture exported to {} ({size} bytes)", file.display());
    Ok(size)
}

#[tauri::command]
pub fn texture_close(state: State<'_, AppState>, texture_id: u64) -> CommandResult<()> {
    state.textures().remove(&texture_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// A 4x4 DXT1 DDS: `DDS `, the 124-byte header with a FourCC pixel format, one 8-byte block.
    fn dxt1_dds() -> Vec<u8> {
        let mut b = b"DDS ".to_vec();
        let u32s = |b: &mut Vec<u8>, values: &[u32]| {
            for v in values {
                b.extend_from_slice(&v.to_le_bytes());
            }
        };
        // size, flags (caps | height | width | pixel format | linear size), height, width, linear size, depth, mips
        u32s(&mut b, &[124, 0x0008_1007, 4, 4, 8, 0, 1]);
        u32s(&mut b, &[0; 11]);
        // pixel format: size, flags (FourCC), "DXT1", bit count and masks
        u32s(&mut b, &[32, 0x4]);
        b.extend_from_slice(b"DXT1");
        u32s(&mut b, &[0; 5]);
        // caps (texture), caps2..4, reserved
        u32s(&mut b, &[0x1000, 0, 0, 0, 0]);
        assert_eq!(b.len(), 128);
        b.extend_from_slice(&[0xFF, 0xFF, 0, 0, 0, 0, 0, 0]);
        b
    }

    #[test]
    fn a_small_picture_comes_from_the_smallest_level_still_wide_enough() {
        // 1024x512 with its full chain of 11 levels: 1024, 512, 256, 128...
        assert_eq!(
            peek_level(1024, 512, 11, 320),
            1,
            "512 wide is the last at least 320"
        );
        assert_eq!(peek_level(1024, 512, 11, 256), 2);
        assert_eq!(peek_level(512, 1024, 11, 320), 1, "the longer side counts");
        assert_eq!(
            peek_level(64, 64, 7, 320),
            0,
            "a texture smaller than asked is shown whole"
        );
        assert_eq!(peek_level(1024, 1024, 1, 320), 0, "one level: that one");
        assert_eq!(peek_level(4, 4, 0, 320), 0);
    }

    #[test]
    fn a_small_picture_is_its_size_and_its_rgba() {
        let (_, texture) = load(&dxt1_dds(), "Interface\\icon.dds").unwrap();
        let out = peek_of(&texture, 320).unwrap();
        assert_eq!(
            &out[..16],
            &[4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0],
            "4 by 4 shown, of 4 by 4"
        );
        assert_eq!(out.len(), 16 + 4 * 4 * 4);
        // The block's two colours are white and black, every pixel the first: opaque white.
        assert_eq!(&out[16..20], &[255, 255, 255, 255]);
        // It has one level only: asked for a smaller picture, it is halved here, never sent whole.
        let half = peek_of(&texture, 2).unwrap();
        assert_eq!(
            &half[..16],
            &[2, 0, 0, 0, 2, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0]
        );
        assert_eq!(half.len(), 16 + 2 * 2 * 4);
        assert_eq!(&half[16..20], &[255, 255, 255, 255]);
        let least = peek_of(&texture, 1).unwrap();
        assert_eq!(
            (&least[..8], least.len()),
            (&[1, 0, 0, 0, 1, 0, 0, 0][..], 16 + 4)
        );
    }

    #[test]
    fn an_unnamed_dds_entry_opens_by_its_magic() {
        let dds = dxt1_dds();
        for name in ["~12\\Interface\\00a1b2c3d4e5f607", "Interface\\icon.dds"] {
            let (container, texture) = load(&dds, name).unwrap();
            assert_eq!(container, "DDS DXT1", "{name}");
            assert_eq!((texture.width, texture.height), (4, 4), "{name}");
        }
        // Without the magic an extensionless name is still refused, as before.
        assert!(load(b"not an image", "~3\\0011223344556677").is_err());
    }

    /// A 1x1 KTX 2.0 file in sRGB RGBA8: the identifier, the header, one level's place and its four bytes.
    fn ktx2_file() -> Vec<u8> {
        let mut b = ktx2_file::IDENTIFIER.to_vec();
        for field in [43u32, 1, 1, 1, 0, 0, 1, 1, 0] {
            b.extend_from_slice(&field.to_le_bytes());
        }
        b.extend_from_slice(&[0; 32]);
        for field in [104u64, 4, 4] {
            b.extend_from_slice(&field.to_le_bytes());
        }
        b.extend_from_slice(&[10, 20, 30, 255]);
        b
    }

    #[test]
    fn a_ktx2_texture_opens_by_its_bytes_and_is_never_written() {
        let file = ktx2_file();
        for name in ["new\\stone.ktx2", "~4\\00112233", "Interface\\named.dds"] {
            let (container, texture) = load(&file, name).unwrap();
            assert_eq!(container, "KTX2 R8G8B8A8, sRGB colours, 1 level", "{name}");
            assert_eq!((texture.width, texture.height), (1, 1));
            assert_eq!(texture.levels, [[10, 20, 30, 255]]);
        }
        let why = legacy_write::writable(&file).unwrap_err().to_string();
        assert!(why.contains("the studio writes none"), "{why}");
        // A file named .ktx2 that is none says so, by the reader's own words.
        let not = load(b"nothing of the kind", "a.ktx2").unwrap_err().message;
        assert!(
            not.contains("KTX2: the file does not start as one"),
            "{not}"
        );
        assert!(PICTURES.contains(&"ktx2"));
    }

    #[test]
    fn a_gif_is_read_and_never_written() {
        // 1x1, two colours, one frame of one pixel (LZW: clear, 1, end).
        let gif = [
            b"GIF89a".as_slice(),
            &[1, 0, 1, 0, 0x80, 0, 0],
            &[0, 0, 0, 200, 100, 50],
            &[b',', 0, 0, 0, 0, 1, 0, 1, 0, 0],
            &[2, 2, 0x4C, 0x01, 0, b';'],
        ]
        .concat();
        let (container, texture) = load(&gif, "ui\\spin.gif").unwrap();
        assert_eq!(container, "GIF, 2 colours");
        assert_eq!(texture.levels, [[200, 100, 50, 255]]);
        let why = legacy_write::writable(&gif).unwrap_err().to_string();
        assert!(why.contains("would drop the rest of an animation"), "{why}");
    }
}
