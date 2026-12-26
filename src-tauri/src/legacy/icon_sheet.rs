//! One icon of a client's icon sheet: replaced by a picture file or by a picture taken of a model, or saved as a PNG.
//!
//! A sheet (`interface\icon\<file>`) holds many icons in a grid, and many rows can show the same one. A replacement
//! writes over that one cell only ([`region::write_region`]): the other icons keep their bytes. It is one Replace of
//! the sheet in the client's change list, built on the sheet's bytes as they are now; nothing is written into data.sah
//! or data.saf here, and a refusal changes nothing.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::crypto::sha256;
use studio_formats::model::asset_ref;
use studio_formats::texture::codec::encode_png;
use studio_formats::texture::region::{self, Rect};
use tauri::State;

use super::changes::ClientChanges;
use super::own_format::{blocking, bytes_now, read_file, refuse, save_bytes};
use super::row_files::entry_now;
use crate::commands::table_assets::atlas_paths;
use crate::commands::textures::write_atomic;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// An icon as a row names it: its sheet under `interface\icon`, the sheet the client loads when that one stays empty,
/// how many icons it is wide and the cell. The rows a row names with it are not taken: they are counted from the
/// sheet ([`Rect::icon`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetCell {
    pub file: String,
    pub fallback: Option<String>,
    pub columns: u32,
    pub column: u32,
    pub row: u32,
}

/// What replacing an icon did: the client's change list, the sheet it is in, the icon's size there and what the
/// sheet's form dropped of the picture.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IconReplaced {
    pub client: ClientChanges,
    pub sheet: String,
    pub width: u32,
    pub height: u32,
    pub notes: Vec<String>,
}

/// The largest picture file an icon is replaced from: a full chain of 4096x4096 in 32 bits fits.
const MAX_PICTURE: u64 = 96 << 20;

/// A sheet of the client: its entry, its name as the client shows it, its bytes now and its size in pixels.
pub(super) struct Sheet {
    pub(super) entry: usize,
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
    pub(super) size: (u32, u32),
}

/// The sheet the game draws `cell` from, in its order (the file, then its fallback): the first that reads.
pub(super) fn sheet_of(
    state: &AppState,
    archive_id: u64,
    cell: &SheetCell,
) -> CommandResult<Sheet> {
    let archive = state.archive(archive_id)?;
    let paths = atlas_paths(&cell.file, cell.fallback.as_deref())?;
    if let Some(problem) = paths.iter().find_map(|p| asset_ref(p.as_bytes()).problem) {
        return Err(refuse(problem));
    }
    let mut first_error = None;
    for path in &paths {
        let Some(entry) = entry_now(state, &archive, path) else {
            continue;
        };
        let name = archive.pack.display_name(entry);
        let read = bytes_now(state, archive_id, entry).and_then(|bytes| {
            let (w, h, _) = region::read_level0(&bytes)?;
            Ok((bytes, (w, h)))
        });
        match read {
            Ok((bytes, size)) => {
                return Ok(Sheet {
                    entry,
                    name,
                    bytes,
                    size,
                });
            }
            Err(e) => {
                first_error
                    .get_or_insert(CommandError::new(e.code, format!("{name}: {}", e.message)));
            }
        }
    }
    Err(first_error.unwrap_or_else(|| {
        let nor: String = paths[1..].iter().map(|p| format!(", nor is {p}")).collect();
        CommandError::not_found(format!("{} is not in this client{nor}", paths[0]))
    }))
}

fn rect_of(cell: &SheetCell, sheet: (u32, u32)) -> CommandResult<Rect> {
    Ok(Rect::icon(sheet, cell.columns, (cell.column, cell.row))?)
}

/// The icon `cell` of the client `archive_id` replaced by the picture file `picture` (made the icon's size when it has
/// another), kept as one Replace of its sheet in the client's change list. `seen`: the index the view showed.
#[tauri::command]
pub async fn legacy_icon_replace(
    state: State<'_, AppState>,
    archive_id: u64,
    cell: SheetCell,
    picture: PathBuf,
    seen: Option<String>,
) -> CommandResult<IconReplaced> {
    replace_icon(&state, archive_id, cell, &picture, seen.as_deref()).await
}

pub(crate) async fn replace_icon(
    state: &AppState,
    archive_id: u64,
    cell: SheetCell,
    picture: &Path,
    seen: Option<&str>,
) -> CommandResult<IconReplaced> {
    // Key material is never read as a picture, whatever its name says (own_format.rs does the same).
    super::import::refuse_key(picture)?;
    let (from, shown) = (picture.to_path_buf(), picture.display().to_string());
    put_icon(state, archive_id, cell, seen, move |rect| {
        // A picture for one icon: a file past this is no icon's picture, and is not read into memory to find out.
        let length = std::fs::metadata(&from)
            .map_err(|e| CommandError::new("io", format!("{shown}: {e}")))?
            .len();
        if length > MAX_PICTURE {
            return Err(refuse(format!(
                "{shown} is {length} bytes: a picture for an icon is at most {MAX_PICTURE}"
            )));
        }
        let source = read_file(&from)?;
        let (w, h, rgba) = region::read_level0(&source)
            .map_err(|e| CommandError::new("invalid_input", format!("{shown}: {e}")))?;
        let mut notes = Vec::new();
        if (w, h) != (rect.width, rect.height) {
            notes.push(format!(
                "The picture is {w}x{h}: it was made {}x{}, the size of an icon in this sheet.",
                rect.width, rect.height
            ));
        }
        Ok((region::fit(rgba, (w, h), (rect.width, rect.height))?, notes))
    })
    .await
}

/// The longest side of the picture a model's view sends for an icon.
const MAX_VIEW_SIDE: u32 = 512;

/// The icon `cell` of the client `archive_id` replaced by a picture taken of a model: `rgba`, a square `side` pixels
/// wide, see-through around the model. It is made the icon's size and kept as [`replace_icon`] keeps a file's.
#[tauri::command]
pub async fn legacy_icon_from_view(
    state: State<'_, AppState>,
    archive_id: u64,
    cell: SheetCell,
    side: u32,
    rgba: Vec<u8>,
    seen: Option<String>,
) -> CommandResult<IconReplaced> {
    icon_from_view(&state, archive_id, cell, side, rgba, seen.as_deref()).await
}

pub(crate) async fn icon_from_view(
    state: &AppState,
    archive_id: u64,
    cell: SheetCell,
    side: u32,
    rgba: Vec<u8>,
    seen: Option<&str>,
) -> CommandResult<IconReplaced> {
    let whole = (1..=MAX_VIEW_SIDE).contains(&side) && rgba.len() == (side as usize).pow(2) * 4;
    if !whole {
        return Err(refuse(
            "The picture of the model did not arrive whole: nothing was changed.",
        ));
    }
    if rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        return Err(refuse(
            "Nothing of the model is in the picture: nothing was changed.",
        ));
    }
    put_icon(state, archive_id, cell, seen, move |rect| {
        Ok((
            region::fit(rgba, (side, side), (rect.width, rect.height))?,
            Vec::new(),
        ))
    })
    .await
}

/// One icon's pixels put in its sheet and kept as one Replace of the sheet in the client's change list. `picture`
/// answers the icon's RGBA at the size of `rect`, with what is to be said of it; it runs off the main thread.
async fn put_icon(
    state: &AppState,
    archive_id: u64,
    cell: SheetCell,
    seen: Option<&str>,
    picture: impl FnOnce(Rect) -> CommandResult<(Vec<u8>, Vec<String>)> + Send + 'static,
) -> CommandResult<IconReplaced> {
    let Sheet {
        entry,
        name: sheet,
        bytes: base,
        size,
    } = sheet_of(state, archive_id, &cell)?;
    let rect = rect_of(&cell, size)?;
    let (base_sha, written) = blocking(move || {
        let (rgba, mut notes) = picture(rect)?;
        let mut written = region::write_region(&base, rect, &rgba)?;
        // By what the game draws, the largest level: written twice, the smallest levels' blocks can still differ.
        if region::read_level0(&written.bytes)?.2 == region::read_level0(&base)?.2 {
            return Err(refuse(
                "the icon already is this picture: nothing was changed",
            ));
        }
        notes.append(&mut written.notes);
        written.notes = notes;
        Ok((sha256(&base), written))
    })
    .await?;
    let saved = save_bytes(
        state,
        archive_id,
        entry,
        &base_sha,
        &written.bytes,
        seen,
        |save| save(),
    )?;
    tracing::info!(
        "icon replaced in {sheet}: column {}, row {}",
        cell.column,
        cell.row
    );
    Ok(IconReplaced {
        client: saved.client,
        sheet,
        width: rect.width,
        height: rect.height,
        notes: written.notes,
    })
}

/// The icon `cell` of the client `archive_id` as it is now, written as a PNG to `file`; the PNG's size in bytes.
#[tauri::command]
pub async fn legacy_icon_export(
    state: State<'_, AppState>,
    archive_id: u64,
    cell: SheetCell,
    file: PathBuf,
) -> CommandResult<usize> {
    export_icon(&state, archive_id, cell, &file).await
}

pub(crate) async fn export_icon(
    state: &AppState,
    archive_id: u64,
    cell: SheetCell,
    file: &Path,
) -> CommandResult<usize> {
    crate::project::refuse_export_into(state, file, "The export file")?;
    let Sheet { bytes, size, .. } = sheet_of(state, archive_id, &cell)?;
    let rect = rect_of(&cell, size)?;
    let to = file.to_path_buf();
    let written = blocking(move || {
        let (w, _, rgba) = region::read_level0(&bytes)?;
        let png = encode_png(rect.width, rect.height, &region::crop(&rgba, w, rect)?)?;
        write_atomic(&to, &png)?;
        Ok(png.len())
    })
    .await?;
    tracing::info!("icon exported to {} ({written} bytes)", file.display());
    Ok(written)
}
