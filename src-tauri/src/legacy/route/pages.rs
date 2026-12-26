//! Which code page the open tables' texts fit, and the page of several of them changed at once. What a table opens
//! in is decided in [`super::page_of`]; here a page is chosen by hand for tables, kept for them and given back to what
//! the rest says (Automatic), and the open tables follow a page chosen for their client or their project. Choosing a
//! page changes how a table's bytes are shown and typed, never the bytes: no table file is written here, only the
//! choice, in the client's setup or the studio's own folder.

use std::collections::BTreeSet;
use std::sync::Arc;

use serde::Serialize;
use studio_formats::sdata;
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{LayoutStore, Session, page_fit};
use tauri::AppHandle;

use super::page_of::{self, PageFrom, Told};
use super::{archived_sdata, file_pages, keeps_page, read_again, take_place};
use crate::commands::table_files::FileFormat;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;
use crate::state::{AppState, TableDoc};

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
    /// Always false: a table of any kind can be shown in another page. Kept for a window that still reads it.
    fixed: bool,
    /// The different texts with a letter past ASCII.
    texts: usize,
    /// Each answer: the pages that show every text the same, and how many texts do not read in them.
    fits: Vec<PageFit>,
    /// Whether the one answer is more than likely ([`page_fit::Advice::sure`]).
    sure: bool,
    /// With one answer: how many texts look written in another page than it, rows left in another language
    /// ([`page_fit::Advice::foreign`]).
    mixed: usize,
    /// Why its texts could not be read.
    problem: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct PageFit {
    pages: Vec<&'static str>,
    unread: usize,
    /// A few of the table's own texts as the first of `pages` shows them, the same texts in every answer: what tells
    /// two answers apart is reading them.
    samples: Vec<String>,
}

/// So many texts each answer shows.
const SAMPLES: usize = 3;

/// What became of one table; `why` when it keeps the page it had.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageChange {
    pub(crate) table_id: u64,
    pub(crate) why: Option<String>,
    /// The table has the page, but the choice could not be kept for the next time it opens, and why.
    pub(crate) not_kept: Option<String>,
}

/// The page of one table of a client, by its entry, after a choice for it ([`legacy_table_page_set`]).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPage {
    pub entry: usize,
    /// The page the table opens in now.
    pub code_page: String,
    pub from: PageFrom,
    /// Whether its texts may be shown wrong in it.
    pub unsure: bool,
    /// What became of each open table of that entry.
    pub tables: Vec<PageChange>,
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

/// Gives the tables `table_ids` back to Automatic: each keeps no page chosen by hand any more, and takes the page it
/// would open in now (its client's or the project's, else what its own texts say). Refused for a table as
/// [`table_set_pages`] refuses it, which then keeps its page and its choice.
#[tauri::command]
pub async fn table_reset_pages(
    app: AppHandle,
    table_ids: Vec<u64>,
) -> CommandResult<Vec<PageChange>> {
    on_state(&app, move |state| Ok(reset_pages(state, &table_ids))).await
}

/// Chooses the page `label` for the table of entry `entry` of the client open as `id`, open or not, or gives it back to
/// Automatic (`None`). An open table of that entry takes it first, and a refusal there changes and keeps nothing; then
/// the choice is kept in the client's setup, for every reader of that table.
#[tauri::command]
pub async fn legacy_table_page_set(
    app: AppHandle,
    id: u64,
    entry: usize,
    label: Option<String>,
) -> CommandResult<EntryPage> {
    on_state(&app, move |state| {
        set_table_page(state, id, entry, label.as_deref())
    })
    .await
}

/// [`legacy_table_page_set`] on the app state.
pub(crate) fn set_table_page(
    state: &AppState,
    id: u64,
    entry: usize,
    label: Option<&str>,
) -> CommandResult<EntryPage> {
    let archive = state.archive(id)?;
    let page = label.map(CodePage::from_label).transpose()?;
    if !super::is_table(&archive.pack.display_name(entry)) {
        return Err(keeps(
            "That file is no table: it has no code page of its own.",
        ));
    }
    // The open tables whose texts are in the same file: the one opened from it, and one opened from its data file.
    let texts = super::texts_entry(&archive.pack, entry);
    let mut open: Vec<(u64, usize)> = (state.tables().iter())
        .filter(|(_, doc)| doc.archive_id == id && doc.file.is_none())
        .map(|(&table, doc)| (table, doc.entry))
        .collect();
    open.retain(|(_, at)| super::texts_entry(&archive.pack, *at) == texts);
    open.sort_unstable();
    let _one = one_choice();
    let mut tables: Vec<PageChange> = Vec::new();
    for (table, _) in open {
        let done = match page {
            Some(page) => set_one(state, table, page),
            None => reset_one(state, table).map(|()| None),
        };
        match done {
            Ok(not_kept) => tables.push(PageChange {
                table_id: table,
                why: None,
                not_kept,
            }),
            // Closed meanwhile.
            Err(e) if e.code == "not_found" => {}
            // Nothing was changed yet: nothing is, and nothing is kept.
            Err(e) if tables.is_empty() => return Err(e),
            Err(e) => tables.push(PageChange {
                table_id: table,
                why: Some(e.message),
                not_kept: None,
            }),
        }
    }
    // Given back to Automatic while another open table of the file keeps its page: the file's choice stays for that one.
    let keeps = (tables.iter().find(|t| t.why.is_some())).filter(|_| page.is_none());
    let stays = keeps.and_then(|t| choice_stays(state, t.table_id));
    // A choice that could not be written down is refused only when it changed nothing. An open table that took the
    // page has it: that is said with why the choice was not kept, as [`table_set_pages`] says it, and not as a
    // refusal, which would tell the user nothing happened.
    if stays.is_some() {
        for took in tables.iter_mut().filter(|t| t.why.is_none()) {
            took.not_kept.clone_from(&stays);
        }
    } else if let Err(e) = page_of::choose_table(state, id, entry, page) {
        if tables.iter().all(|t| t.why.is_some()) {
            return Err(e);
        }
        for took in tables.iter_mut().filter(|t| t.why.is_none()) {
            took.not_kept.get_or_insert_with(|| e.message.clone());
        }
    }
    let (page, told) = match page_of::opens_in(state, id, entry) {
        Ok(found) => found,
        // A table that does not read shows nothing in any page: what it would be read in is told all the same.
        Err(_) => {
            let now = page_of::of_table(state, id, entry);
            let told = Told {
                from: now.from,
                unsure: false,
            };
            (now.page, told)
        }
    };
    Ok(EntryPage {
        entry,
        code_page: page.label().to_owned(),
        from: told.from,
        unsure: told.unsure,
        tables,
    })
}

/// Gives each table the page beside it, all of them or none: the Undo and the Redo of [`table_set_pages`]. `told`,
/// for an Undo, says where each table's page had come from before the change and whether its texts may be shown wrong
/// in it, so a table that had its client's page is its client's again; without it each page is one chosen by hand. A
/// page that is the table's by hand is kept for it, any other takes the kept choice away. Gives, in one message, the
/// tables whose choice could not be kept or taken away.
#[tauri::command]
pub async fn table_put_pages(
    app: AppHandle,
    pages: Vec<(u64, String)>,
    told: Option<Vec<(PageFrom, bool)>>,
) -> CommandResult<Option<String>> {
    on_state(&app, move |state| put_pages(state, &pages, told.as_deref())).await
}

/// The open tables that belong with the tables `table_ids` of a change of pages and were opened after it, each with the
/// table of the change whose texts are in the same file: a choice by hand is that file's, so an Undo or a Redo that
/// left them out would leave them, and the kept choice, behind. `open`: the tables that were open at the change; one
/// of those that is not among `table_ids` kept its own page then, and is not named.
#[tauri::command]
pub async fn table_pages_since(
    app: AppHandle,
    table_ids: Vec<u64>,
    open: Vec<u64>,
) -> CommandResult<Vec<(u64, u64)>> {
    on_state(&app, move |state| {
        Ok(opened_since(state, &table_ids, &open))
    })
    .await
}

/// [`table_pages_since`] on the app state.
pub(crate) fn opened_since(state: &AppState, ids: &[u64], open: &[u64]) -> Vec<(u64, u64)> {
    let mut since: Vec<(u64, u64)> = Vec::new();
    for &id in ids {
        for other in siblings(state, id) {
            let known = ids.contains(&other) || open.contains(&other);
            if !known && since.iter().all(|(named, _)| *named != other) {
                since.push((other, id));
            }
        }
    }
    since
}

/// [`table_put_pages`] on the app state.
pub(crate) fn put_pages(
    state: &AppState,
    pages: &[(u64, String)],
    told: Option<&[(PageFrom, bool)]>,
) -> CommandResult<Option<String>> {
    if told.is_some_and(|told| told.len() != pages.len()) {
        return Err(keeps(
            "No table was changed: the pages to go back to were not told whole.",
        ));
    }
    let told_at = |at: usize| match told {
        Some(told) => Told {
            from: told[at].0,
            unsure: told[at].1,
        },
        None => BY_HAND,
    };
    let refuse = |id: u64, e: CommandError| {
        let title = with_doc(state, id, |doc| Ok(doc.title.clone()));
        let title = title.unwrap_or_else(|_| "A table that was closed".to_owned());
        keeps(format!("No table was changed. {title}: {}", e.message))
    };
    let _one = one_choice();
    let (mut ready, mut marks) = (Vec::new(), Vec::new());
    for (at, (id, label)) in pages.iter().enumerate() {
        let page = CodePage::from_label(label)?;
        if told.is_some() {
            still_told(state, *id, page, told_at(at)).map_err(|e| refuse(*id, e))?;
        }
        let read = may_have(state, *id, page).and_then(|free| {
            let Some(free) = free else { return Ok(None) };
            let again = read_for(state, *id, &free, page)?;
            Ok(Some((free, again)))
        });
        match read.map_err(|e| refuse(*id, e))? {
            Some((free, read)) => ready.push((*id, page, free, read, told_at(at))),
            // It has the page already: where it came from is put back alone, once no table refused. So for a Redo
            // too, whose pages are all by hand: the table may have the page from its client or its own texts, and
            // the choice done again is one by hand, kept as the first time.
            None => {
                let was =
                    with_doc(state, *id, |doc| Ok(doc.page_told)).map_err(|e| refuse(*id, e))?;
                marks.push((*id, page, was, told_at(at)));
            }
        }
    }
    let mut tables = state.tables();
    // A table given another page since it was looked at, or another word of where its page came from, is not the
    // table the pages were asked for: a marked one as one that is read again.
    let moved = (ready.iter())
        .find(|(id, _, free, ..)| tables.get(id).is_none_or(|doc| !still(doc, free)))
        .map(|(id, ..)| *id)
        .or_else(|| {
            let other = |doc: &TableDoc, page: CodePage, was: Told| {
                doc.session.code_page != page || doc.page_told != was
            };
            (marks.iter())
                .find(|(id, page, was, _)| tables.get(id).is_none_or(|doc| other(doc, *page, *was)))
                .map(|(id, ..)| *id)
        });
    if let Some(id) = moved {
        drop(tables);
        return Err(refuse(id, keeps(MOVED)));
    }
    // What is kept for each table once it has its page: the page when it is its own by hand, else nothing.
    let mut choices = Vec::new();
    for (id, page, _, read, told) in ready {
        if let Some(doc) = tables.get_mut(&id) {
            put(doc, page, read, told);
            choices.push((id, (told.from == PageFrom::Table).then_some(page)));
        }
    }
    for (id, page, _, told) in marks {
        if let Some(doc) = tables.get_mut(&id) {
            doc.page_told = told;
            choices.push((id, (told.from == PageFrom::Table).then_some(page)));
        }
    }
    drop(tables);
    choices.sort_by_key(|(id, _)| pages.iter().position(|(asked, _)| asked == id));
    let not_kept: Vec<String> = (one_a_file(state, &choices).into_iter())
        .filter_map(|(id, page)| {
            let why = keep_choice(state, id, page).err()?;
            let title = with_doc(state, id, |doc| Ok(doc.title.clone())).ok()?;
            Some(format!("{title} ({})", why.message))
        })
        .collect();
    Ok((!not_kept.is_empty()).then(|| format!("{NOT_KEPT} {}", not_kept.join("; "))))
}

/// Of `choices` (each open table, and the page it has by hand now, or none), one for each text file: the page by hand of
/// the first of its tables that has one. None is taken away while another open table of the file still has its page
/// by hand: that choice is kept as it was.
fn one_a_file(
    state: &AppState,
    choices: &[(u64, Option<CodePage>)],
) -> Vec<(u64, Option<CodePage>)> {
    let mut done: BTreeSet<u64> = BTreeSet::new();
    let mut one = Vec::new();
    for &(id, page) in choices {
        if !done.insert(id) {
            continue;
        }
        let others = siblings(state, id);
        done.extend(&others);
        let by_hand = |&&(of, page): &&(u64, Option<CodePage>)| {
            page.is_some() && (of == id || others.contains(&of))
        };
        let still = |&other: &u64| {
            with_doc(state, other, |doc| Ok(doc.page_told.from)).ok() == Some(PageFrom::Table)
        };
        match choices.iter().find(by_hand) {
            Some(own) => one.push(*own),
            None if others.iter().any(still) => {}
            None => one.push((id, page)),
        }
    }
    one
}

/// What is said when a table has its page and the choice could not be kept, before the tables and why.
const NOT_KEPT: &str =
    "The page was changed, but the choice could not be kept for the next time the table opens:";

/// Where a table's choice of page is kept.
enum Place {
    /// In its client's setup: the client and the table's entry.
    Client(u64, usize),
    /// In the studio's own folder, for the file the table's texts are in
    /// ([`crate::commands::table_files::TableFile::texts_file`]): that file's path, and its bytes as the disk has them.
    File(std::path::PathBuf, Arc<[u8]>),
    /// A table with no texts a page is for (a server map).
    Nowhere,
}

/// Where the choice of `doc` is kept. Nothing is read or hashed here: it is asked while the open tables are held.
fn place_of(doc: &TableDoc) -> Place {
    match &doc.file {
        None if doc.archive_id != 0 => Place::Client(doc.archive_id, doc.entry),
        Some(file) if doc.archive_id == 0 && !matches!(file.format, FileFormat::ServerMap) => {
            let texts = file.texts_file();
            Place::File(texts.path.clone(), texts.original.clone())
        }
        _ => Place::Nowhere,
    }
}

/// Keeps `page` as the page chosen by hand for the open table `id`, or keeps none any more (`None`).
fn keep_choice(state: &AppState, id: u64, page: Option<CodePage>) -> CommandResult<()> {
    match with_doc(state, id, |doc| Ok(place_of(doc)))? {
        Place::Client(archive, entry) => page_of::choose_table(state, archive, entry, page),
        Place::File(path, bytes) => {
            let kept_as = file_pages::kept_as(&path);
            match page {
                Some(page) => file_pages::choose(state, &kept_as, page, file_pages::stamp(&bytes)),
                None => file_pages::forget(state, &kept_as),
            }
        }
        Place::Nowhere => Ok(()),
    }
}

/// Whether a page is kept by hand for the file the open table `id`'s texts are in, whatever the table shows now: a
/// table that kept its own page when the choice was made (it had edits typed in it) shows another. A page of its
/// client or of the project leaves such a table alone, as it leaves one that shows its choice. So for a table whose kept
/// choice cannot be read just now: it may have one.
fn kept_by_hand(state: &AppState, id: u64) -> bool {
    match with_doc(state, id, |doc| Ok(place_of(doc))) {
        Ok(Place::Client(archive, entry)) => {
            page_of::choice_unread(state, archive, entry)
                || page_of::of_table(state, archive, entry).from == PageFrom::Table
        }
        Ok(Place::File(path, _)) => file_pages::may_be_chosen(state, &file_pages::kept_as(&path)),
        _ => false,
    }
}

/// One choice by hand at a time, from the change of the open table to what is kept of it: of two at once for one
/// table, one's page could else be the table's and the other's the kept one.
static CHOOSING: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_choice() -> std::sync::MutexGuard<'static, ()> {
    CHOOSING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The other open tables whose texts are in the same file as the open table `id`'s: an Episode 8 table of a client
/// can be open from its data file and from its text file at once. A choice by hand is that file's, so both take it.
fn siblings(state: &AppState, id: u64) -> Vec<u64> {
    let of_client = |doc: &mut TableDoc| {
        Ok((doc.archive_id != 0 && doc.file.is_none()).then_some((doc.archive_id, doc.entry)))
    };
    let Ok(Some((archive_id, entry))) = with_doc(state, id, of_client) else {
        return Vec::new();
    };
    let Ok(archive) = state.archive(archive_id) else {
        return Vec::new();
    };
    let mut open: Vec<(u64, usize)> = (state.tables().iter())
        .filter(|(other, doc)| **other != id && doc.archive_id == archive_id && doc.file.is_none())
        .map(|(&other, doc)| (other, doc.entry))
        .collect();
    let texts = super::texts_entry(&archive.pack, entry);
    open.retain(|(_, at)| super::texts_entry(&archive.pack, *at) == texts);
    open.sort_unstable();
    open.into_iter().map(|(other, _)| other).collect()
}

/// What `choose` made of each table of `ids`, and after them of each [`siblings`] of one that took the choice: both
/// are told, the asked ones first.
fn with_siblings(
    state: &AppState,
    ids: &[u64],
    choose: impl Fn(u64) -> CommandResult<Option<String>>,
) -> Vec<PageChange> {
    let mut said: Vec<PageChange> = ids.iter().map(|&id| changed(id, choose(id))).collect();
    let mut more: Vec<PageChange> = Vec::new();
    for took in said.iter().filter(|c| c.why.is_none()) {
        for other in siblings(state, took.table_id) {
            if !ids.contains(&other) && more.iter().all(|m| m.table_id != other) {
                more.push(changed(other, choose(other)));
            }
        }
    }
    said.extend(more);
    said
}

/// Refuses to give a table back a page that is no longer the one it would have: a page was chosen for its client or
/// the project since, or such a choice was taken away, and that comes before what the table had.
fn still_told(state: &AppState, id: u64, page: CodePage, told: Told) -> CommandResult<()> {
    if told.from == PageFrom::Table {
        return Ok(());
    }
    let archive = with_doc(state, id, |doc| Ok(doc.archive_id))?;
    let now = match archive {
        0 => page_of::of_file(state),
        _ => page_of::of_client(state, archive),
    };
    let same = match told.from.told() {
        true => now.from.told(),
        false => now.from == told.from && now.page == page,
    };
    match same {
        true => Ok(()),
        false => Err(keeps(
            "the code page of its client or of the project was changed since, and that comes before the page it had",
        )),
    }
}

/// A page chosen for the table itself.
const BY_HAND: Told = Told {
    from: PageFrom::Table,
    unsure: false,
};

/// The table read again in another page, when its page is not changed in place.
enum Again {
    /// An old client's `.SData`, with the SHA-256 its save checks.
    Entry((Session, [u8; 32])),
    /// An `.SData` file on the disk, and the format its save writes its names in.
    File(Session, FileFormat),
}

/// Reads the table `id` again in `page` when it is one whose names were decoded as it opened (`free.again`); `None`
/// for a table that only shows its bytes in a page.
fn read_for(
    state: &AppState,
    id: u64,
    free: &Free,
    page: CodePage,
) -> CommandResult<Option<Again>> {
    match free.again {
        Some(From::Entry(archive, entry)) => {
            Ok(Some(Again::Entry(read_again(state, archive, entry, page)?)))
        }
        Some(From::File) => {
            let file = with_doc(state, id, |doc| {
                opened_file(doc).ok_or_else(|| keeps(MOVED))
            })?;
            let format = file.format.in_page(page);
            let mut session = file.read_in(page)?;
            crate::commands::table_files::checked(&mut session, format, &file.path);
            Ok(Some(Again::File(session, format)))
        }
        None => Ok(None),
    }
}

/// Gives `doc` the page `page`: the table read again in its place (`read`), or the page alone.
fn put(doc: &mut TableDoc, page: CodePage, read: Option<Again>, told: Told) {
    match read {
        Some(Again::Entry(read)) => take_place(doc, read),
        Some(Again::File(mut session, format)) => {
            session.entry_name = doc.session.entry_name.take();
            session.kept_keys = std::mem::take(&mut doc.session.kept_keys);
            doc.session = session;
            doc.read_as = None;
            if let Some(file) = &mut doc.file {
                file.format = format;
            }
        }
        None => {
            doc.session.code_page = page;
            // The form kept from the opening holds the old page.
            doc.read_as = None;
        }
    }
    doc.page_told = told;
}

fn advice_of(state: &AppState, id: u64) -> Option<PageAdvice> {
    let page = with_doc(state, id, |doc| Ok(doc.session.code_page)).ok()?;
    let fixed = false;
    let mut said = PageAdvice {
        table_id: id,
        code_page: page.label().to_owned(),
        fixed,
        texts: 0,
        fits: Vec::new(),
        sure: false,
        mixed: 0,
        problem: None,
    };
    match texts_of(state, id) {
        Ok(texts) => {
            let texts = texts?;
            let found = page_fit::advise(texts.iter().map(Vec::as_slice));
            // The texts with the most bytes past ASCII say the most: the longest of them, the same in each answer.
            let mut telling: Vec<&Vec<u8>> = texts.iter().filter(|t| !t.is_ascii()).collect();
            telling.sort_by_key(|t| std::cmp::Reverse(t.iter().filter(|b| !b.is_ascii()).count()));
            telling.truncate(SAMPLES);
            let shown = |page: CodePage, text: &[u8]| -> String {
                let whole = (page.decode_exact(text)).unwrap_or_else(|| page.decode_lossy(text));
                let cut: String = whole.chars().take(NAMED).collect();
                let more = if cut.len() < whole.len() { "…" } else { "" };
                format!("{cut}{more}")
            };
            said.texts = found.texts;
            said.sure = found.sure();
            said.mixed = found.foreign;
            said.fits = (found.fits.into_iter())
                .map(|f| PageFit {
                    pages: f.pages.iter().map(CodePage::label).collect(),
                    unread: f.unread,
                    samples: telling.iter().map(|t| shown(f.pages[0], t)).collect(),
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
    enum Texts {
        Session(Option<BTreeSet<Vec<u8>>>),
        Archive(u64, usize),
        File(OpenedFile),
    }
    let from = with_doc(state, id, |doc| {
        Ok(match opened_file(doc) {
            Some(file) => Texts::File(file),
            None if archived_sdata(doc) => Texts::Archive(doc.archive_id, doc.entry),
            None => Texts::Session(doc.session.page_texts(None)),
        })
    })?;
    let session = match from {
        Texts::Session(texts) => return Ok(texts),
        Texts::Archive(archive, entry) => read_again(state, archive, entry, raw)?.0,
        Texts::File(file) => file.read_in(raw)?,
    };
    Ok(session.page_texts(Some(raw)))
}

/// What the `.SData` file on the disk `doc` was opened from; `None` for any other table.
fn opened_file(doc: &TableDoc) -> Option<OpenedFile> {
    let file = doc.file.as_ref().filter(|_| keeps_page(doc))?;
    Some(OpenedFile {
        path: file.data.path.clone(),
        name: (file.data.path.file_name().unwrap_or_default())
            .to_string_lossy()
            .into_owned(),
        data: file.data.opened.clone(),
        texts: file.texts.as_ref().map(|t| t.opened.clone()),
        format: file.format,
        layout: doc.session.doc.layout_id,
        layouts: file.layouts.clone(),
    })
}

pub(crate) fn set_pages(
    state: &AppState,
    ids: &[u64],
    label: &str,
) -> CommandResult<Vec<PageChange>> {
    let page = CodePage::from_label(label)?;
    let _one = one_choice();
    Ok(with_siblings(state, ids, |id| set_one(state, id, page)))
}

/// What became of the table `id`, for the window.
fn changed(id: u64, done: CommandResult<Option<String>>) -> PageChange {
    let (why, not_kept) = match done {
        Ok(not_kept) => (None, not_kept),
        Err(e) => (Some(e.message), None),
    };
    PageChange {
        table_id: id,
        why,
        not_kept,
    }
}

/// Gives the open table `id` the page `page` as its own choice by hand, and keeps the choice once the table has it.
/// `Ok(Some(why))`: it has the page, and the choice could not be kept.
fn set_one(state: &AppState, id: u64, page: CodePage) -> CommandResult<Option<String>> {
    match may_have(state, id, page)? {
        Some(free) => change(state, id, page, free, BY_HAND)?,
        // It has the page already: now it is its own choice, which its client's or project's page leaves alone.
        None => with_doc(state, id, |doc| {
            doc.page_told = BY_HAND;
            Ok(())
        })?,
    }
    Ok(keep_choice(state, id, Some(page)).err().map(|e| e.message))
}

/// [`table_reset_pages`] on the app state.
pub(crate) fn reset_pages(state: &AppState, ids: &[u64]) -> Vec<PageChange> {
    let _one = one_choice();
    let mut said = with_siblings(state, ids, |id| reset_one(state, id).map(|()| None));
    // The kept choice is a text file's: it goes once every open table of that file was asked, and only when none of
    // them keeps its page.
    let refused: Vec<u64> = (said.iter().filter(|c| c.why.is_some()))
        .map(|c| c.table_id)
        .collect();
    for took in said.iter_mut().filter(|c| c.why.is_none()) {
        let of_file = siblings(state, took.table_id);
        let keeps = refused.iter().find(|id| of_file.contains(id));
        took.not_kept = match keeps.and_then(|&id| choice_stays(state, id)) {
            Some(why) => Some(why),
            None => (keep_choice(state, took.table_id, None).err()).map(|e| e.message),
        };
    }
    said
}

/// What a table given back to Automatic says when the open table `keeps` of the same text file refused: the page kept
/// by hand for that file stays kept, for that table. `None` when none is kept.
fn choice_stays(state: &AppState, keeps: u64) -> Option<String> {
    if !kept_by_hand(state, keeps) {
        return None;
    }
    let title = with_doc(state, keeps, |doc| Ok(doc.title.clone())).ok()?;
    Some(format!(
        "the page chosen by hand for its texts is still kept, for {title}, which is open on the same texts and could \
         not change its page. Save that table and close it, then choose Automatic again"
    ))
}

/// Gives the open table `id` back to Automatic: the page it would open in now with no choice by hand, and what it
/// says of it. Refused as [`set_one`] refuses, and the table then keeps its page. The kept choice is the caller's to
/// take away: it is the text file's, which another open table may be of too.
fn reset_one(state: &AppState, id: u64) -> CommandResult<()> {
    let (archive, map) = with_doc(state, id, |doc| {
        Ok((doc.archive_id, doc.archive_id != 0 && doc.file.is_some()))
    })?;
    let now = match archive {
        0 => page_of::of_file(state),
        _ => page_of::of_client(state, archive),
    };
    // Its own texts are asked only when nobody chose its client's or the project's page.
    let (page, told) = match map || !now.from.told() {
        true => {
            let told = Told {
                from: now.from,
                unsure: false,
            };
            (now.page, told)
        }
        false => page_of::of_texts(now, texts_of(state, id)?.as_ref()),
    };
    match may_have(state, id, page)? {
        Some(free) => change(state, id, page, free, told)?,
        None => with_doc(state, id, |doc| {
            doc.page_told = told;
            Ok(())
        })?,
    }
    Ok(())
}

/// The table as it can take `page`, or why it keeps its own; `None` when it has that page already.
fn may_have(state: &AppState, id: u64, page: CodePage) -> CommandResult<Option<Free>> {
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
    /// What it said of that page: a page given to it since, by hand or by its client, is another word than this one.
    told: Told,
    revision: u64,
    /// What an `.SData` is read again from for another page: its names were decoded as it opened.
    again: Option<From>,
}

/// Where a table is read again from.
#[derive(Clone, Copy)]
enum From {
    /// The archive and entry of an old client's `.SData`.
    Entry(u64, usize),
    /// The file on the disk it was opened from.
    File,
}

/// Why a file saved since it opened keeps its page: it would be read again from the bytes it was opened with.
const SAVED: &str = "it was saved since it was opened, and would be read again as it was before: close it and open it \
                     again";

/// Refuses, as [`TYPED`], a table with unsaved edits, or with a step of Undo or Redo that `page` shows otherwise; `None`
/// when it has that page already. The steps are copied out of the open tables, and decoded once nothing waits for them.
fn free(state: &AppState, id: u64, page: CodePage) -> CommandResult<Option<Free>> {
    let Some((free, steps)) = with_doc(state, id, |doc| {
        let session = &doc.session;
        if session.code_page == page {
            return Ok(None);
        }
        let again = match keeps_page(doc) {
            true => Some(From::File),
            false => archived_sdata(doc).then_some(From::Entry(doc.archive_id, doc.entry)),
        };
        // Reading the file again would also empty Undo and Redo.
        let emptied = again.is_some() && (session.can_undo() || session.can_redo());
        if session.dirty() || emptied {
            return Err(keeps(TYPED));
        }
        let saved = |f: &crate::commands::table_files::TableFile| {
            let changed = |d: &crate::commands::table_files::DiskFile| d.opened != d.original;
            changed(&f.data) || f.texts.as_ref().is_some_and(changed)
        };
        if matches!(again, Some(From::File)) && doc.file.as_ref().is_some_and(saved) {
            return Err(keeps(SAVED));
        }
        let free = Free {
            now: session.code_page,
            told: doc.page_told,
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

/// Whether the table is as it was when it was found [`free`]: not edited since, and not given another page, or another
/// word of where its page came from, by a choice that landed meanwhile.
fn still(doc: &TableDoc, free: &Free) -> bool {
    let session = &doc.session;
    session.revision() == free.revision
        && !session.dirty()
        && session.code_page == free.now
        && doc.page_told == free.told
}

/// Gives the table `page`, unless it was edited or given a page since it was found [`free`]; `told` says where the
/// page came from.
fn change(state: &AppState, id: u64, page: CodePage, free: Free, told: Told) -> CommandResult<()> {
    let read = read_for(state, id, &free, page)?;
    with_doc(state, id, |doc| {
        if !still(doc, &free) {
            return Err(keeps(MOVED));
        }
        put(doc, page, read, told);
        Ok(())
    })
}

/// The code of the refusal of a page for a table that has one chosen by hand ([`give`]).
const BY_HAND_CODE: &str = "page_by_hand";

/// Refuses, under the hold on the open tables, a table whose page was chosen by hand: a page of its client or of the
/// project, however late it comes, never replaces that.
fn not_by_hand(doc: &TableDoc) -> CommandResult<()> {
    match doc.page_told.from {
        PageFrom::Table => Err(CommandError::new(
            BY_HAND_CODE,
            "its page was chosen for it by hand",
        )),
        _ => Ok(()),
    }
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

/// Every open table takes the project's new page `page`, but one whose page was chosen for itself, and one of a client
/// that has a page of its own chosen ([`page_of`]): those choices come before the project's page, which never replaces
/// them. An `.SData` is read again in `page`, since its names were decoded when it opened. A table that is not
/// [`free`], or cannot be read again, keeps its own and is named.
pub(crate) fn set_project_page(state: &AppState, page: CodePage) -> ProjectPage {
    let told = Told {
        from: PageFrom::Project,
        unsure: false,
    };
    // A table that is being opened just now took the page before: its opening starts again (`open_table`).
    state.bump_change_generation();
    let of_all: Vec<(u64, u64, String)> = (state.tables().iter())
        .filter(|(_, doc)| doc.page_told.from != PageFrom::Table)
        .map(|(&id, doc)| (id, doc.archive_id, doc.title.clone()))
        .collect();
    // Asked of the client itself, not of what the table was last told: a table that kept its page for its edits when
    // the client's was chosen is still that client's.
    // Nor does it replace a page kept by hand for a table's file that the table does not show ([`kept_by_hand`]).
    let mut open: Vec<Given> = (of_all.into_iter())
        .filter(|(_, archive, _)| !page_of::has_own(state, *archive))
        .filter(|(id, ..)| !kept_by_hand(state, *id))
        .map(|(id, _, title)| (id, title, page, told))
        .collect();
    open.sort_unstable_by_key(|(id, ..)| *id);
    let (changed, kept) = give(state, open);
    // What the search read of each client's tables was read in the page before: it is read again when next asked.
    let clients: Vec<u64> = (state.archives.read())
        .map(|archives| archives.keys().copied().collect())
        .unwrap_or_default();
    for id in clients {
        state.graphs.forget(id);
    }
    let label = page.label();
    ProjectPage {
        code_page: label.to_owned(),
        changed,
        kept: kept.map(|kept| format!("The code page is now {label}, but {kept}")),
    }
}

/// The open tables of the client `id` take the page that is theirs now, after the client's own choice changed: the
/// chosen page, or, with none chosen, what each one's texts say ([`page_of`]). A table whose page was chosen for
/// itself keeps it. The tables that changed, and, in one message, those that keep their own and why.
pub(crate) fn client_changed(state: &AppState, id: u64) -> (Vec<u64>, Option<String>) {
    let now = page_of::of_client(state, id);
    // A server map of the client's is a table of it too (`client_map`): it has a file and no texts that tell a page.
    let mut of_it: Vec<(u64, String, bool)> = (state.tables().iter())
        .filter(|(_, doc)| doc.archive_id == id)
        .filter(|(_, doc)| doc.page_told.from != PageFrom::Table)
        .map(|(&table, doc)| (table, doc.title.clone(), doc.file.is_some()))
        .collect();
    of_it.sort_unstable();
    // Asked once the open tables are let go: a page kept by hand for a table's file that the table does not show.
    of_it.retain(|(table, ..)| !kept_by_hand(state, *table));
    let plain = Told {
        from: now.from,
        unsure: false,
    };
    let open = (of_it.into_iter())
        .map(|(table, title, map)| {
            // Its own texts are asked only when nobody chose the client's page.
            let (page, told) = match (map || !now.from.told()).then_some(()) {
                Some(()) => (now.page, plain),
                None => match texts_of(state, table) {
                    Ok(texts) => page_of::of_texts(now, texts.as_ref()),
                    // Texts that do not read tell nothing: the client's page, and it may be the wrong one.
                    Err(_) => {
                        let unsure = Told {
                            unsure: true,
                            ..plain
                        };
                        (now.page, unsure)
                    }
                },
            };
            (table, title, page, told)
        })
        .collect();
    let (changed, kept) = give(state, open);
    let label = now.page.label();
    let kept = kept.map(|kept| format!("The client's code page is now {label}, but {kept}"));
    (changed, kept)
}

/// A table, its title, the page it takes and where that came from.
type Given = (u64, String, CodePage, Told);

/// Gives each table of `open` its page. The tables that have it now, and, in one message, those that keep their own:
/// one with edits that are not saved, or that Undo and Redo still hold, and one that could not be read again.
fn give(state: &AppState, open: Vec<Given>) -> (Vec<u64>, Option<String>) {
    let (mut changed, mut typed, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for (id, title, page, told) in open {
        // A page chosen for the table by hand since it was picked comes first: looked at here, and again when the
        // page is put in, both under the hold on the open tables.
        let done = with_doc(state, id, |doc| not_by_hand(doc))
            .and_then(|()| free(state, id, page))
            .and_then(|free| match free {
                Some(free) => {
                    let read = read_for(state, id, &free, page)?;
                    with_doc(state, id, |doc| {
                        not_by_hand(doc)?;
                        if !still(doc, &free) {
                            return Err(keeps(MOVED));
                        }
                        put(doc, page, read, told);
                        Ok(())
                    })
                }
                None => with_doc(state, id, |doc| {
                    not_by_hand(doc)?;
                    doc.page_told = told;
                    Ok(())
                }),
            });
        match done {
            Ok(()) => changed.push(id),
            // Closed meanwhile, or its own by hand since: it is none of this page's tables.
            Err(e) if e.code == "not_found" || e.code == BY_HAND_CODE => {}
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
    (changed, (!kept.is_empty()).then(|| kept.join(" Also, ")))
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
    path: std::path::PathBuf,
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
