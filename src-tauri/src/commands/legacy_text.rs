//! The text editor and hex view of an old client's files ([`crate::legacy::text`]): the files beside
//! data.sah, a file opened as text, its save (into the change list, or beside data.sah) and a page of any file in hex.
//! Every command runs off the window's thread.

use tauri::AppHandle;

use crate::error::CommandResult;
use crate::legacy::text::{self, HexPage, RootFile, Shown, TextAt, TextFile, TextSaved};
use crate::state::on_state;

/// The files beside data.sah of the client open as `id`.
#[tauri::command]
pub async fn legacy_root_files(app: AppHandle, id: u64) -> CommandResult<Vec<RootFile>> {
    on_state(&app, move |state| text::root_files(state, id)).await
}

/// The file `file` of the client open as `id`, as text.
#[tauri::command]
pub async fn legacy_text_open(app: AppHandle, id: u64, file: TextAt) -> CommandResult<TextFile> {
    on_state(&app, move |state| text::open(state, id, &file)).await
}

/// Saves `text` over the file `file` as the editor `shown` it (the client's index, its bytes and their encoding);
/// `stamp`, the local date and time, names where a file beside data.sah is kept.
#[tauri::command]
pub async fn legacy_text_save(
    app: AppHandle,
    id: u64,
    file: TextAt,
    shown: Shown,
    text: String,
    stamp: String,
) -> CommandResult<TextSaved> {
    on_state(&app, move |state| {
        text::save(state, id, &file, &shown, &text, &stamp)
    })
    .await
}

/// Up to 64 KiB of the file `file` from `offset`, in hex.
#[tauri::command]
pub async fn legacy_hex_page(
    app: AppHandle,
    id: u64,
    file: TextAt,
    offset: u64,
) -> CommandResult<HexPage> {
    on_state(&app, move |state| text::hex_page(state, id, &file, offset)).await
}
