//! The backups of an open table's file: what each save kept of it (`.bak` beside it; a linked server's, in its client's place), and putting one back. What the file holds now is kept first.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde::Serialize;
use tauri::AppHandle;

use crate::commands::table_files::{
    DiskFile, TableFile, invalid, keep, may_write, read_file, refuse_tab, replace,
    require_unchanged,
};
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::file_io::{name_of, read, shown};
use crate::legacy;
use crate::state::on_state;
use crate::state::{AppState, TableDoc};

/// Told by the window apart from other refusals: it asks, and calls again with `discard`.
const UNSAVED: &str = "unsaved";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub path: PathBuf,
    /// The table's file it is a backup of: an Episode 8 table has two.
    pub of: String,
    /// When it was written, in milliseconds since 1970.
    pub time: Option<u64>,
    pub size: u64,
    /// It holds what the file holds now.
    pub same: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutBack {
    /// The file to open again: the table is closed.
    pub file: PathBuf,
    /// Where what the file held is kept.
    pub kept: PathBuf,
}

/// The backups of an open table's files, newest first.
#[tauri::command]
pub async fn table_backups(app: AppHandle, table_id: u64) -> CommandResult<Vec<Backup>> {
    on_state(&app, move |state| backups(state, table_id)).await
}

/// Puts `backup`, one of [`table_backups`], in its file's place and closes the table. Refused with the code `unsaved`
/// while the table has edits that are not saved, unless they are to be dropped (`discard`).
#[tauri::command]
pub async fn table_put_back(
    app: AppHandle,
    table_id: u64,
    backup: PathBuf,
    discard: bool,
) -> CommandResult<PutBack> {
    on_state(&app, move |state| {
        put_back(state, table_id, &backup, discard)
    })
    .await
}

pub(crate) fn backups(state: &AppState, table_id: u64) -> CommandResult<Vec<Backup>> {
    let file = with_doc(state, table_id, |doc| file_of(doc))?;
    let mut found: Vec<Backup> = file.files().flat_map(|f| of_file(state, f)).collect();
    found.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.path.cmp(&a.path)));
    Ok(found)
}

fn file_of(doc: &TableDoc) -> CommandResult<TableFile> {
    doc.file
        .clone()
        .ok_or_else(|| invalid("this table has no backups: it was not opened from a file"))
}

fn of_file(state: &AppState, file: &DiskFile) -> Vec<Backup> {
    let now = std::fs::read(&file.path).ok();
    let backup = |path: PathBuf| {
        let meta = std::fs::symlink_metadata(&path).ok()?;
        let time = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok();
        let same = now.as_ref().is_some_and(|now| {
            now.len() as u64 == meta.len() && std::fs::read(&path).is_ok_and(|b| b == *now)
        });
        meta.is_file().then(|| Backup {
            path: shown(&path).into(),
            of: name_of(&file.path),
            time: time.and_then(|t| t.as_millis().try_into().ok()),
            size: meta.len(),
            same,
        })
    };
    let known = beside(&file.path)
        .into_iter()
        .chain(legacy::server::backups(state, &file.path));
    known.filter_map(backup).collect()
}

/// `<file>.bak`, `<file>.2.bak` and so on, beside the file at `path`.
fn beside(path: &Path) -> Vec<PathBuf> {
    let name = name_of(path).to_lowercase();
    let is_backup = |other: &str| {
        let other = other.to_lowercase();
        let number = other
            .strip_prefix(&name)
            .and_then(|rest| rest.strip_suffix(".bak"));
        number.is_some_and(|n| {
            n.is_empty()
                || n.strip_prefix('.')
                    .is_some_and(|n| n.parse::<u32>().is_ok())
        })
    };
    let entries = path.parent().and_then(|dir| std::fs::read_dir(dir).ok());
    let paths = entries.into_iter().flatten().flatten().map(|e| e.path());
    paths.filter(|p| is_backup(&name_of(p))).collect()
}

pub(crate) fn put_back(
    state: &AppState,
    table_id: u64,
    backup: &Path,
    discard: bool,
) -> CommandResult<PutBack> {
    let _one = state
        .file_save
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    refuse_tab(state, table_id)?;
    let (file, revision) = with_doc(state, table_id, |doc| {
        if let Some(why) = &doc.older {
            return Err(invalid(why.clone()));
        }
        // `save_file` needs edits, which such a table never has.
        if !doc.session.editable() {
            return Err(invalid(
                "the studio only shows this table and never writes its file",
            ));
        }
        if doc.session.dirty() && !discard {
            return Err(CommandError::new(
                UNSAVED,
                "this table has edits that are not saved",
            ));
        }
        Ok((file_of(doc)?, doc.session.revision()))
    })?;
    let listed = |f| {
        let mut found = of_file(state, f).into_iter();
        found.any(|b| b.path == backup).then_some(f)
    };
    let Some(one) = file.files().find_map(listed) else {
        return Err(invalid(format!(
            "{} is not a backup of this table's file",
            shown(backup)
        )));
    };
    for each in file.files() {
        require_unchanged(each)?;
    }
    may_write(state, &file, &one.path)?;
    let bytes: Arc<[u8]> = read(backup)?.into();
    let kept = keep(state, one, &one.original)?;
    replace(one, &bytes)?;
    // A table of two files is opened by its texts, so the same language opens again.
    let open = &file.texts.as_ref().unwrap_or(&file.data).path;
    if let Err(e) = read_file(state, open) {
        let now = DiskFile {
            original: bytes.clone(),
            ..one.clone()
        };
        let undone = match replace(&now, &one.original) {
            Ok(()) => format!("{} is as it was", one.shown()),
            Err(again) => format!(
                "{} could not be put as it was ({}): what it held is in {}",
                one.shown(),
                again.message,
                shown(&kept)
            ),
        };
        return Err(invalid(format!(
            "{} does not open with the table's files as they are now ({}); {undone}",
            shown(backup),
            e.message
        )));
    }
    tracing::info!(
        "table file put back: {} from {}",
        one.shown(),
        shown(backup)
    );
    close(state, table_id, revision, one, &bytes)?;
    Ok(PutBack {
        file: shown(open).into(),
        kept: shown(&kept).into(),
    })
}

/// Closes the table whose file `one` holds `bytes` now. One edited since `revision` stays open, its edits to be saved
/// over them.
fn close(
    state: &AppState,
    table_id: u64,
    revision: u64,
    one: &DiskFile,
    bytes: &Arc<[u8]>,
) -> CommandResult<()> {
    let mut tables = state.tables();
    if let Some(doc) = tables.get_mut(&table_id)
        && doc.session.revision() != revision
    {
        if let Some(file) = &mut doc.file {
            let texts = file.texts.iter_mut();
            for f in std::iter::once(&mut file.data).chain(texts) {
                if f.path == one.path {
                    f.original = bytes.clone();
                }
            }
        }
        doc.session.mark_unsaved();
        return Err(invalid(format!(
            "{} is put back, but a value was changed meanwhile, so this table stays open as it was. Save writes it over \
             the file again; to see what was put back, close it without saving and open the file",
            one.shown()
        )));
    }
    tables.remove(&table_id);
    Ok(())
}
