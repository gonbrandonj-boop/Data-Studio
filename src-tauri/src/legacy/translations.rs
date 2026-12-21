//! The languages of one Episode 8 table of an open client, compared: for each, the records it has no text row for,
//! where a text is empty that the compared language has, and the rows that still hold the compared language's texts
//! (`ep8_translations.rs`). Reads only, the files as they are now with what the change list holds; a table whose texts
//! are matched by position (the quests) has no such comparison and says so.

use serde::Serialize;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::ep8_translations::{Gap, GapRow, LanguageGaps};
use tauri::AppHandle;

use super::route;
use super::tables::language;
use crate::commands::tables::code_page;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;

/// The most rows one page of a gap's list holds.
const MOST_ROWS: usize = 500;

/// One language's text file and what it lacks.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageReport {
    /// As its file's name ends (`USA`, `GER`); empty for a file without one.
    pub language: String,
    /// Its text file, as the client's tree shows it.
    pub file: String,
    #[serde(flatten)]
    pub gaps: LanguageGaps,
}

/// A table's languages beside `base`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub records: usize,
    /// The compared language's text columns.
    pub columns: Vec<String>,
    pub base: LanguageReport,
    pub others: Vec<LanguageReport>,
}

/// A page of the records a language lacks something of.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowsPage {
    pub total: usize,
    pub rows: Vec<GapRow>,
}

/// A text file of the table: its language, its name and its bytes now.
struct TextNow {
    language: String,
    file: String,
    bytes: Vec<u8>,
}

/// A table as it is now: its format, its data file's bytes and its text files, the compared language first.
type TableNow = (Ep8Format, Vec<u8>, Vec<TextNow>);

/// The table of entry `entry` (its data file): its format, the data file's bytes and its text files, the language
/// named `base` first (the one the table opens with when none is named). `None` for a file of no Episode 8 table, or
/// of one without text files.
fn files_now(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    base: Option<&str>,
) -> CommandResult<Option<TableNow>> {
    let archive = state.archive(archive_id)?;
    let Some(pair) = route::pair_of(&archive.pack, entry, code_page(state))? else {
        return Ok(None);
    };
    if pair.is_text || pair.texts.is_empty() {
        return Ok(None);
    }
    let mut texts = Vec::with_capacity(pair.texts.len());
    for &at in &pair.texts {
        let file = archive.pack.display_name(at);
        texts.push(TextNow {
            language: language(&file),
            file,
            bytes: route::bytes_now(state, archive_id, at)?,
        });
    }
    if let Some(named) = base {
        let at = (texts.iter())
            .position(|t| t.language.eq_ignore_ascii_case(named))
            .ok_or_else(|| {
                CommandError::new(
                    "invalid_data",
                    format!(
                        "This table has no text file in {named} now. Look at its languages again."
                    ),
                )
            })?;
        texts.swap(0, at);
    }
    let data = route::bytes_now(state, archive_id, pair.data)?;
    Ok(Some((pair.format, data, texts)))
}

pub(super) fn report(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    base: Option<&str>,
) -> CommandResult<Option<Report>> {
    let Some((format, data, texts)) = files_now(state, archive_id, entry, base)? else {
        return Ok(None);
    };
    let Some((first, rest)) = texts.split_first() else {
        return Ok(None);
    };
    let others: Vec<&[u8]> = rest.iter().map(|t| t.bytes.as_slice()).collect();
    let Some(found) = format.translations(&data, &first.bytes, &others)? else {
        return Ok(None);
    };
    let named = |text: &TextNow, gaps: LanguageGaps| LanguageReport {
        language: text.language.clone(),
        file: text.file.clone(),
        gaps,
    };
    Ok(Some(Report {
        records: found.records,
        columns: found.columns,
        base: named(first, found.base),
        others: (rest.iter().zip(found.others))
            .map(|(text, gaps)| named(text, gaps))
            .collect(),
    }))
}

pub(super) fn rows(
    state: &AppState,
    archive_id: u64,
    entry: usize,
    (base, here): (&str, &str),
    gap: Gap,
    (offset, limit): (usize, usize),
) -> CommandResult<RowsPage> {
    let gone = || {
        CommandError::new(
            "invalid_data",
            "This table has no such languages now. Look at them again.",
        )
    };
    let (format, data, texts) =
        files_now(state, archive_id, entry, Some(base))?.ok_or_else(gone)?;
    let other = (texts.iter().skip(1))
        .find(|t| t.language.eq_ignore_ascii_case(here))
        .ok_or_else(gone)?;
    let page = (offset, limit.min(MOST_ROWS));
    let (total, rows) = format
        .translation_rows(&data, (&texts[0].bytes, &other.bytes), gap, page)?
        .ok_or_else(gone)?;
    Ok(RowsPage { total, rows })
}

/// The languages of the table whose data file is entry `entry`, compared with `base` (the language the table opens
/// with first when none is named); `None` for a table that has no texts found by key.
#[tauri::command]
pub async fn legacy_translations(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    base: Option<String>,
) -> CommandResult<Option<Report>> {
    crate::state::on_state(&app, move |state| {
        report(state, archive_id, entry, base.as_deref())
    })
    .await
}

/// The records the language `language` lacks `gap` of beside `base`, from `offset`, `limit` at most (500 a page).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_translation_rows(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    base: String,
    language: String,
    gap: Gap,
    offset: usize,
    limit: usize,
) -> CommandResult<RowsPage> {
    crate::state::on_state(&app, move |state| {
        rows(
            state,
            archive_id,
            entry,
            (&base, &language),
            gap,
            (offset, limit),
        )
    })
    .await
}
