//! An old client's file opened outside the studio through a copy in Windows' temporary folder,
//! and a changed copy offered back as one Replace in the change list ([`crate::legacy::outside`]). Every command runs
//! off the window's thread.

use std::path::PathBuf;

use tauri::{AppHandle, Manager};

use crate::error::CommandResult;
use crate::legacy::changes::ClientChanges;
use crate::legacy::outside::{self, How, Offers, Outside};
use crate::state::on_state;

/// Opens entry `entry` of the client open as `id` (its view showed the index `seen`) `how` asked, from a new copy.
#[tauri::command]
pub async fn legacy_outside_open(
    app: AppHandle,
    id: u64,
    seen: String,
    entry: usize,
    how: How,
) -> CommandResult<PathBuf> {
    let handle = app.clone();
    on_state(&app, move |state| {
        let copies = handle.state::<Outside>();
        outside::open(state, &copies, id, &seen, entry, how, &outside::start)
    })
    .await
}

/// The copies changed since they were last offered, each offered once for its bytes; `fresh`, the page's first look.
#[tauri::command]
pub async fn legacy_outside_offers(app: AppHandle, fresh: bool) -> CommandResult<Offers> {
    let handle = app.clone();
    on_state(&app, move |state| {
        outside::offers(state, &handle.state::<Outside>(), fresh)
    })
    .await
}

/// Yes to offer `n` of the bytes of SHA-256 `sha256`: one Replace in the change list.
#[tauri::command]
pub async fn legacy_outside_take(
    app: AppHandle,
    n: u64,
    sha256: String,
) -> CommandResult<ClientChanges> {
    let handle = app.clone();
    on_state(&app, move |state| {
        outside::take(state, &handle.state::<Outside>(), n, &sha256)
    })
    .await
}

/// No to offer `n`: nothing is staged; `again` when another question took its place.
#[tauri::command]
pub async fn legacy_outside_decline(
    app: AppHandle,
    n: u64,
    sha256: String,
    again: bool,
) -> CommandResult<()> {
    let handle = app.clone();
    on_state(&app, move |_| {
        outside::decline(&handle.state::<Outside>(), n, &sha256, again)
    })
    .await
}
