//! The format a texture is written in, chosen in the texture editor. The choice builds the texture's replacement in that
//! format (from the image it was built from, or from the texture itself); it is compared, discarded and saved as any
//! other replacement. Only formats the game reads for that file are offered.

use std::path::PathBuf;

use serde::Serialize;
use studio_formats::texture::legacy_write::Form;
use tauri::State;

use super::textures::{TextureInfo, clear_replacement, texture_info_of};
use crate::error::{CommandError, CommandResult};
use crate::fits::asked_name;
use crate::legacy::own_format::{Build, build_picture, bytes_now};
use crate::state::AppState;

/// The formats of an open texture.
#[derive(Debug, Clone, Serialize)]
pub struct Formats {
    /// The id of the one the file holds now.
    pub own: String,
    /// The id of the one Save writes: the replacement's, else the file's own.
    pub chosen: String,
    /// The file's own first, then the others the game reads there.
    pub formats: Vec<Choice>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

impl Choice {
    fn new(id: &str, label: &str) -> Self {
        Self {
            id: id.to_owned(),
            label: label.to_owned(),
        }
    }
}

fn not_open(texture_id: u64) -> CommandError {
    CommandError::not_found(format!("texture {texture_id} is not open"))
}

#[tauri::command]
pub async fn texture_formats(
    state: State<'_, AppState>,
    texture_id: u64,
) -> CommandResult<Formats> {
    formats(&state, texture_id)
}

/// [`texture_formats`] on the app state.
pub(crate) fn formats(state: &AppState, texture_id: u64) -> CommandResult<Formats> {
    let (id, entry, title, to, (width, height)) = {
        let docs = state.textures();
        let doc = docs.get(&texture_id).ok_or_else(|| not_open(texture_id))?;
        let shown = (doc.replacement.as_ref()).map_or(&doc.current, |(t, ..)| t);
        (
            doc.archive_id,
            doc.entry,
            doc.title.clone(),
            doc.to.clone(),
            (shown.width, shown.height),
        )
    };
    let base = bytes_now(state, id, entry)?;
    // A cursor's bytes start as a TGA's.
    let cursor = studio_formats::legacy::cursor::read(&base).is_ok();
    let form = Form::of(&base).filter(|_| !cursor);
    let (own, label) = match form {
        Some(form) => (form.name().to_owned(), form.name().to_owned()),
        // A form none of those written anew: a 32-bit BMP, other channel masks.
        None => {
            let words = crate::fits::picture_words(&base).filter(|_| !cursor);
            let own = words
                .as_deref()
                .and_then(|w| w.split(" · ").next())
                .unwrap_or("This file's own")
                .to_owned();
            let label = format!("{own} (as it is)");
            (own, label)
        }
    };
    let asked = asked_name(&state.archive(id)?.pack, entry).unwrap_or(title);
    let others = (crate::fits::forms(&asked, &base, width, height).into_iter())
        .filter(|&f| !cursor && Some(f) != form)
        .map(|f| Choice::new(f.name(), f.name()));
    Ok(Formats {
        chosen: to.unwrap_or_else(|| own.clone()),
        formats: std::iter::once(Choice::new(&own, &label))
            .chain(others)
            .collect(),
        own,
    })
}

/// Builds the texture's replacement in `format`, one of [`texture_formats`]; the file's own format takes back a
/// replacement that was only another format.
#[tauri::command]
pub async fn texture_set_format(
    state: State<'_, AppState>,
    texture_id: u64,
    format: String,
) -> CommandResult<TextureInfo> {
    set_format(&state, texture_id, format).await
}

/// [`texture_set_format`] on the app state.
pub(crate) async fn set_format(
    state: &AppState,
    texture_id: u64,
    format: String,
) -> CommandResult<TextureInfo> {
    let offered = formats(state, texture_id)?;
    if !offered.formats.iter().any(|c| c.id == format) {
        return Err(CommandError::new(
            "invalid_input",
            format!("the game does not read this texture as {format}"),
        ));
    }
    let (file, hotspot) = {
        let docs = state.textures();
        let doc = docs.get(&texture_id).ok_or_else(|| not_open(texture_id))?;
        let file = (doc.replacement.as_ref())
            .filter(|(_, _, file)| !file.is_empty())
            .map(|(_, _, file)| PathBuf::from(file));
        (file, doc.hotspot)
    };
    let own = format == offered.own;
    if own && file.is_none() {
        return clear_replacement(state, texture_id);
    }
    let how = Build {
        file: file.unwrap_or_default(),
        to: Form::from_name(&format).filter(|_| !own),
        hotspot,
    };
    build_picture(state, texture_id, how).await?;
    texture_info_of(state, texture_id)
}
