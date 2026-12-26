//! A model's view saved as a picture file: a square PNG, see-through around the model.
//!
//! The page draws the model once more off screen, cuts it out and sends the square as plain RGBA bytes
//! (`lib/legacy/iconPicture.ts`). Here it is checked whole, written as a PNG with its alpha as it came, and put on
//! disk in one move, so a file that was there is replaced whole or not at all. Nothing of a client is read or
//! changed: the picture goes to a file outside every open client, and an icon in a client's sheet is a separate
//! thing ([`super::icon_sheet`]).

use std::path::{Path, PathBuf};

use serde::Serialize;
use studio_formats::texture::codec::encode_png;
use tauri::State;

use super::own_format::{blocking, refuse};
use crate::commands::textures::write_atomic;
use crate::error::CommandResult;
use crate::state::AppState;

/// The longest side of the picture a model's view sends.
pub(crate) const MAX_SIDE: u32 = 512;

/// What was written: the file's size, and how much of the square is see-through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewSaved {
    pub bytes: usize,
    pub side: u32,
    /// Pixels nothing is drawn on, and pixels drawn partly through (the model's rim).
    pub clear: usize,
    pub partly: usize,
}

/// The square `rgba`, `side` pixels wide, written to `file` as a PNG.
#[tauri::command]
pub async fn legacy_view_png(
    state: State<'_, AppState>,
    side: u32,
    rgba: Vec<u8>,
    file: PathBuf,
) -> CommandResult<ViewSaved> {
    view_png(&state, side, rgba, &file).await
}

pub(crate) async fn view_png(
    state: &AppState,
    side: u32,
    mut rgba: Vec<u8>,
    file: &Path,
) -> CommandResult<ViewSaved> {
    let whole = (1..=MAX_SIDE).contains(&side) && rgba.len() == (side as usize).pow(2) * 4;
    if !whole {
        return Err(refuse(
            "The picture of the model did not arrive whole: no file was written.",
        ));
    }
    let png = (file.extension()).is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if !png {
        return Err(refuse(
            "The picture is saved as a .png file: give it a name that ends in .png. No file was written.",
        ));
    }
    crate::project::refuse_export_into(state, file, "The picture file")?;
    let (mut clear, mut partly) = (0, 0);
    for pixel in rgba.as_chunks_mut::<4>().0 {
        match pixel[3] {
            // A clear pixel holds no colour: none shows at the rim when the picture is made smaller or drawn on
            // another one.
            0 => {
                *pixel = [0; 4];
                clear += 1;
            }
            255 => {}
            _ => partly += 1,
        }
    }
    if clear == (side as usize).pow(2) {
        return Err(refuse(
            "Nothing of the model is in the picture: no file was written.",
        ));
    }
    let to = file.to_path_buf();
    let bytes = blocking(move || {
        let png = encode_png(side, side, &rgba)?;
        write_atomic(&to, &png)?;
        Ok(png.len())
    })
    .await?;
    tracing::info!("model view saved as a {side}x{side} PNG ({bytes} bytes)");
    Ok(ViewSaved {
        bytes,
        side,
        clear,
        partly,
    })
}

#[cfg(test)]
#[path = "view_png_tests.rs"]
mod tests;
