//! Which code page the open tables' texts fit, and the page of several of them changed at once. A suggestion is
//! only said, never applied. Choosing a page changes how a table's bytes are shown and typed, never the bytes: no file
//! and no setting of the project is written here.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Serialize;
use studio_formats::sdata;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{LayoutStore, Session, page_fit};
use tauri::AppHandle;

use super::{archived_sdata, keeps_page, read_again, take_place};
use crate::commands::table_files::FileFormat;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::AppState;
use crate::state::on_state;

/// Why a table with edits keeps its page: they were typed in it, and their bytes may read in no other.
const TYPED: &str = "it has edits that are not saved, or that Undo and Redo still hold, typed in the page it has: save \
                     it, then close it and open it again";
/// So much of a text is named.
const NAMED: usize = 60;

/// What one open table's texts say of the code page.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageAdvice {
    table_id: u64,
    /// The page it is shown in now.
    code_page: String,
    /// An `.SData` file on the disk: it keeps the page it was opened with.
    fixed: bool,
    /// The different texts with a letter past ASCII.
    texts: usize,
    /// Each answer: the pages that show every text the same, and how many texts do not read in them.
    fits: Vec<PageFit>,
    /// Whether the one answer is more than likely ([`page_fit::Advice::sure`]).
    sure: bool,
    /// Why its texts could not be read.
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PageFit {
    pages: Vec<&'static str>,
    unread: usize,
}

/// What became of one table; `why` when it keeps the page it had.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageChange {
    table_id: u64,
    why: Option<String>,
}

/// The advice for the open table `table_id`; `None` when it has no text a code page is for, or was closed meanwhile.
#[tauri::command]
pub async fn table_page_advice(app: AppHandle, table_id: u64) -> CommandResult<Option<PageAdvice>> {
    on_state(&app, move |state| Ok(advice_of(state, table_id))).await
}

/// Shows the tables `table_ids` in the page `label`. A table with a text that reads now and would not in that page keeps
/// the page it has, and the text is named; the others change.
#[tauri::command]
pub async fn table_set_pages(
    app: AppHandle,
    table_ids: Vec<u64>,
    label: String,
) -> CommandResult<Vec<PageChange>> {
    on_state(&app, move |state| set_pages(state, &table_ids, &label)).await
}

/// Gives each table the page beside it, all of them or none: the Undo and the Redo of [`table_set_pages`].
#[tauri::command]
pub async fn table_put_pages(app: AppHandle, pages: Vec<(u64, String)>) -> CommandResult<()> {
    on_state(&app, move |state| put_pages(state, &pages)).await
}

fn put_pages(state: &AppState, pages: &[(u64, String)]) -> CommandResult<()> {
    let refuse = |id: u64, e: CommandError| {
        let title = with_doc(state, id, |doc| Ok(doc.title.clone()));
        let title = title.unwrap_or_else(|_| "A table that was closed".to_owned());
        keeps(format!("No table was changed. {title}: {}", e.message))
    };
    let mut ready = Vec::new();
    for (id, label) in pages {
        let page = CodePage::from_label(label)?;
        let read = may_have(state, *id, page).and_then(|free| {
            let Some(free) = free else { return Ok(None) };
            let again = (free.again).map(|(a, entry)| read_again(state, a, entry, page));
            Ok(Some((free, again.transpose()?)))
        });
        if let Some((free, read)) = read.map_err(|e| refuse(*id, e))? {
            ready.push((*id, page, free, read));
        }
    }
    let mut tables = state.tables();
    let moved = ready
        .iter()
        .find(|(id, _, free, _)| tables.get(id).is_none_or(|doc| !still(&doc.session, free)));
    if let Some((id, ..)) = moved {
        let id = *id;
        drop(tables);
        return Err(refuse(id, keeps(MOVED)));
    }
    for (id, page, _, read) in ready {
        if let Some(doc) = tables.get_mut(&id) {
            match read {
                Some(read) => take_place(doc, read),
                None => {
                    doc.session.code_page = page;
                    // The form kept from the opening holds the old page.
                    doc.read_as = None;
                }
            }
        }
    }
    Ok(())
}

fn advice_of(state: &AppState, id: u64) -> Option<PageAdvice> {
    let (page, fixed) = with_doc(state, id, |doc| {
        Ok((doc.session.code_page, keeps_page(doc)))
    })
    .ok()?;
    let mut said = PageAdvice {
        table_id: id,
        code_page: page.label().to_owned(),
        fixed,
        texts: 0,
        fits: Vec::new(),
        sure: false,
        problem: None,
    };
    match texts_of(state, id) {
        Ok(texts) => {
            let found = page_fit::advise(texts?.iter().map(Vec::as_slice));
            said.texts = found.texts;
            said.sure = found.sure();
            said.fits = (found.fits.into_iter())
                .map(|f| PageFit {
                    pages: f.pages.iter().map(CodePage::label).collect(),
                    unread: f.unread,
                })
                .collect();
        }
        // Closed meanwhile.
        Err(e) if e.code == "not_found" => return None,
        Err(e) => said.problem = Some(e.message),
    }
    Some(said)
}

/// The table's texts as the file has their bytes ([`Session::page_texts`]). An `.SData`'s names were decoded when it
/// opened, so it is read again in Windows-1252, which keeps every byte; after the hold on the open tables, which only the
/// copying needs.
fn texts_of(state: &AppState, id: u64) -> CommandResult<Option<BTreeSet<Vec<u8>>>> {
    let raw = CodePage::default();
    enum From {
        Session(Option<BTreeSet<Vec<u8>>>),
        Archive(u64, usize),
        File(OpenedFile),
    }
    let from = with_doc(state, id, |doc| {
        Ok(match &doc.file {
            Some(file) if keeps_page(doc) => From::File(OpenedFile {
                name: (file.data.path.file_name().unwrap_or_default())
                    .to_string_lossy()
                    .into_owned(),
                data: file.data.opened.clone(),
                texts: file.texts.as_ref().map(|t| t.opened.clone()),
                format: file.format,
                layout: doc.session.doc.layout_id,
                layouts: file.layouts.clone(),
            }),
            _ if archived_sdata(doc) => From::Archive(doc.archive_id, doc.entry),
            _ => From::Session(doc.session.page_texts(None)),
        })
    })?;
    let session = match from {
        From::Session(texts) => return Ok(texts),
        From::Archive(archive, entry) => read_again(state, archive, entry, raw)?.0,
        From::File(file) => file.read_in(raw)?,
    };
    Ok(session.page_texts(Some(raw)))
}

fn set_pages(state: &AppState, ids: &[u64], label: &str) -> CommandResult<Vec<PageChange>> {
    let page = CodePage::from_label(label)?;
    Ok(ids
        .iter()
        .map(|&id| PageChange {
            table_id: id,
            why: set_one(state, id, page).err().map(|e| e.message),
        })
        .collect())
}

fn set_one(state: &AppState, id: u64, page: CodePage) -> CommandResult<()> {
    match may_have(state, id, page)? {
        Some(free) => change(state, id, page, free),
        None => Ok(()),
    }
}

/// The table as it can take `page`, or why it keeps its own; `None` when it has that page already.
fn may_have(state: &AppState, id: u64, page: CodePage) -> CommandResult<Option<Free>> {
    if with_doc(state, id, |doc| Ok(keeps_page(doc)))? {
        return Err(keeps(
            "an .SData file on the disk keeps the code page it was opened with: choose the project's code page, then \
             close the file and open it again",
        ));
    }
    let Some(free) = free(state, id, page)? else {
        return Ok(None);
    };
    let texts = texts_of(state, id)?.unwrap_or_default();
    if let Some(why) = named(&lost(&texts, free.now, page)) {
        return Err(keeps(why));
    }
    Ok(Some(free))
}

fn keeps(why: impl Into<String>) -> CommandError {
    CommandError::new("invalid_data", why)
}

/// A table whose page nothing typed holds in place, as it was when that was looked at.
struct Free {
    now: CodePage,
    revision: u64,
    /// The archive and entry of an `.SData` that is read again for another page.
    again: Option<(u64, usize)>,
}

/// Refuses, as [`TYPED`], a table with unsaved edits, or with a step of Undo or Redo that `page` shows otherwise; `None`
/// when it has that page already. The steps are copied out of the open tables, and decoded once nothing waits for them.
fn free(state: &AppState, id: u64, page: CodePage) -> CommandResult<Option<Free>> {
    let Some((free, steps)) = with_doc(state, id, |doc| {
        let session = &doc.session;
        if session.code_page == page {
            return Ok(None);
        }
        let again = archived_sdata(doc).then_some((doc.archive_id, doc.entry));
        // Reading the file again would also empty Undo and Redo.
        let emptied = again.is_some() && (session.can_undo() || session.can_redo());
        if session.dirty() || emptied {
            return Err(keeps(TYPED));
        }
        let free = Free {
            now: session.code_page,
            revision: session.revision(),
            again,
        };
        Ok(Some((free, session.step_texts())))
    })?
    else {
        return Ok(None);
    };
    match (steps.iter()).any(|t| free.now.decode_exact(t) != page.decode_exact(t)) {
        true => Err(keeps(TYPED)),
        false => Ok(Some(free)),
    }
}

const MOVED: &str = "it was changed while its texts were read: try again";

fn still(session: &Session, free: &Free) -> bool {
    session.revision() == free.revision && !session.dirty()
}

/// Gives the table `page`, unless it was edited since it was found [`free`].
fn change(state: &AppState, id: u64, page: CodePage, free: Free) -> CommandResult<()> {
    let read = (free.again)
        .map(|(archive, entry)| read_again(state, archive, entry, page))
        .transpose()?;
    with_doc(state, id, |doc| {
        if !still(&doc.session, &free) {
            return Err(keeps(MOVED));
        }
        match read {
            Some(read) => take_place(doc, read),
            None => {
                doc.session.code_page = page;
                // The form kept from the opening holds the old page.
                doc.read_as = None;
            }
        }
        Ok(())
    })
}

/// What the project's new page did to the open tables.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPage {
    pub code_page: String,
    /// The tables that have it now.
    pub changed: Vec<u64>,
    /// The tables that keep their own, and why, in one message.
    pub kept: Option<String>,
}

/// Every open table takes the project's new page `page`, but an `.SData` file on the disk, which keeps the one it was
/// opened with: its names are read and written in that one. An old client's `.SData` opened from an archive is read
/// again in `page`, since its names were decoded when it opened. A table that is not [`free`], or cannot be read
/// again, keeps its own and is named.
pub(crate) fn set_project_page(state: &AppState, page: CodePage) -> ProjectPage {
    let mut open: Vec<(u64, String)> = (state.tables().iter())
        .filter(|(_, doc)| !keeps_page(doc))
        .map(|(&id, doc)| (id, doc.title.clone()))
        .collect();
    open.sort_unstable();
    let (mut changed, mut typed, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for (id, title) in open {
        let done = free(state, id, page).and_then(|free| match free {
            Some(free) => change(state, id, page, free),
            None => Ok(()),
        });
        match done {
            Ok(()) => changed.push(id),
            // Closed meanwhile.
            Err(e) if e.code == "not_found" => {}
            Err(e) if e.message == TYPED => typed.push(title),
            Err(e) => failed.push(format!("{title} ({})", e.message)),
        }
    }
    let mut kept = Vec::new();
    if !typed.is_empty() {
        let (tables, it, has, again) = match typed.len() {
            1 => ("1 table keeps its".to_owned(), "It", "has", "it"),
            n => (format!("{n} tables keep their"), "They", "have", "them"),
        };
        kept.push(format!(
            "{tables} page: {}. {it} {has} edits that are not saved, or that Undo and Redo still hold: save {again} \
             first, then close {again} and open {again} again.",
            typed.join(", ")
        ));
    }
    if !failed.is_empty() {
        kept.push(format!(
            "these could not be read again and keep theirs: {}.",
            failed.join("; ")
        ));
    }
    let label = page.label();
    ProjectPage {
        code_page: label.to_owned(),
        changed,
        kept: (!kept.is_empty())
            .then(|| format!("The code page is now {label}, but {}", kept.join(" Also, "))),
    }
}

/// Those of `texts` that read in the page `now` and not in `page`, as `now` shows them.
fn lost(texts: &BTreeSet<Vec<u8>>, now: CodePage, page: CodePage) -> Vec<String> {
    (texts.iter())
        .filter(|t| page.decode_exact(t).is_none())
        .filter_map(|t| now.decode_exact(t))
        .collect()
}

/// Why the texts `lost` keep a table in its page, the first one named; `None` when there is none.
fn named(lost: &[String]) -> Option<String> {
    let (first, more) = lost.split_first()?;
    let named: String = first.chars().take(NAMED).collect();
    let cut = if named.len() < first.len() { "…" } else { "" };
    let more = match more.len() {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    Some(format!(
        "the text “{named}{cut}”{more} reads in the page it has and would not read in the new one"
    ))
}

/// What an `.SData` file on the disk was opened from.
struct OpenedFile {
    name: String,
    data: Arc<[u8]>,
    texts: Option<Arc<[u8]>>,
    format: FileFormat,
    layout: u32,
    layouts: Arc<LayoutStore>,
}

impl OpenedFile {
    fn read_in(&self, page: CodePage) -> CommandResult<Session> {
        let (data, layout, store) = (&self.data, self.layout, &*self.layouts);
        let table = match self.format {
            FileFormat::Ep8(format) => {
                let format = sdata::ep8_file::Ep8Format { page, ..format };
                format.open(data, self.texts.as_deref(), layout, store)?
            }
            _ => sdata::file::open(&self.name, data, layout, store, page)?.0,
        };
        Ok(Session::open(&table, store, page)?)
    }
}

#[cfg(test)]
mod tests;
