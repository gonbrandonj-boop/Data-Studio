//! Client scan, native dialogs, logs and the format support matrix.

use std::path::PathBuf;

/// The studio owns this window and the three below, so it takes no key or click until something is chosen: what was shown
/// before stays true.
#[tauri::command]
pub async fn dialog_pick_folder(window: tauri::WebviewWindow, title: String) -> Option<PathBuf> {
    rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title(title)
        .pick_folder()
        .await
        .map(|h| h.path().to_path_buf())
}

#[tauri::command]
pub async fn dialog_pick_file(
    window: tauri::WebviewWindow,
    title: String,
    filter_name: Option<String>,
    extensions: Vec<String>,
) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title(title);
    if !extensions.is_empty() {
        dialog = dialog.add_filter(filter_name.unwrap_or_else(|| "Files".into()), &extensions);
    }
    dialog.pick_file().await.map(|h| h.path().to_path_buf())
}

#[tauri::command]
pub async fn dialog_save_file(
    window: tauri::WebviewWindow,
    title: String,
    file_name: String,
    filter_name: Option<String>,
    extensions: Vec<String>,
) -> Option<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title(title)
        .set_file_name(file_name);
    if !extensions.is_empty() {
        dialog = dialog.add_filter(filter_name.unwrap_or_else(|| "Files".into()), &extensions);
    }
    dialog.save_file().await.map(|h| h.path().to_path_buf())
}

#[tauri::command]
pub async fn dialog_pick_files(
    window: tauri::WebviewWindow,
    title: String,
    extensions: Vec<String>,
) -> Vec<PathBuf> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title(title);
    if !extensions.is_empty() {
        dialog = dialog.add_filter("Files", &extensions);
    }
    dialog
        .pick_files()
        .await
        .map(|v| v.iter().map(|h| h.path().to_path_buf()).collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn logs_recent() -> Vec<crate::logging::LogRecord> {
    crate::logging::recent()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
}
