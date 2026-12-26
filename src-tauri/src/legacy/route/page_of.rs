//! Which code page an old client's tables are read in. A file does not say it, so it is decided here, in one place,
//! for every reader of a client's tables (the table editor, the search, the checks, the comparisons), first to last:
//!
//! 1. the page chosen for a table by hand ([`super::pages`]), kept until it is given back to what the rest says: for
//!    a client's table in that client's setup, by the table's path ([`of_table`]); for a table file on the disk in
//!    the studio's own folder, for as long as the file has the bytes it had ([`super::file_pages`]);
//! 2. the page chosen for its client, kept in that client's own setup and so in no other client's;
//! 3. the project's page, when the open project has one;
//! 4. what the table's own texts say, when they settle it ([`page_fit::Advice::settled`]);
//! 5. what the texts of its client's large tables say, when they settle it;
//! 6. Windows-1252, and the table says that nothing told its page.
//!
//! A page changes only how bytes are shown and typed. No byte of a file changes because a page was told or chosen, and
//! a table with edits never changes its page (`pages.rs`).
//!
//! A reader of many tables shows each table's names in the page that table is shown in ([`TablePages`]): the search
//! index, where-used, the checks of links, rules, files and effects, and the names maps show. An Episode 8 table's
//! other language files are each read in the page their own table opens in ([`opens_in`]), and a comparison shows each
//! side in the page its own table tells. The pairing with a server's file reads the client's table in the page that
//! table opens in ([`opens_in`]), and the server's copy of it in the same page: the two are one table's, shown side by
//! side, and a text typed into both is written in one page.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use studio_formats::tables::page_fit::{self, Advice};
use studio_formats::tables::text::CodePage;
use tauri::AppHandle;

use crate::error::CommandResult;
use crate::legacy::setup;
use crate::state::{AppState, on_state};

/// Where a table's code page came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PageFrom {
    /// Chosen for this table by hand, and kept for it.
    Table,
    /// Chosen for its client.
    Client,
    /// The project's.
    Project,
    /// Told by the table's own texts.
    Texts,
    /// Told by the texts of its client's large tables.
    ClientTexts,
    /// Nothing told it: Windows-1252.
    #[default]
    Default,
}

impl PageFrom {
    /// Whether nobody chose the page, so a table's own texts may still tell it.
    pub(crate) fn told(self) -> bool {
        matches!(self, Self::Texts | Self::ClientTexts | Self::Default)
    }
}

/// A page and where it came from.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PageNow {
    pub page: CodePage,
    pub from: PageFrom,
}

/// What a table says of the page it opened in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Told {
    pub from: PageFrom,
    /// It has texts with letters past ASCII, nobody chose its page, and some may be shown wrong: its texts did not
    /// settle a page that shows them, or they settled one and some of them look written in another
    /// ([`page_fit::Advice::foreign`]: rows left in another language, which the one page of a table cannot show). Also a
    /// table that may have a page kept by hand which could not be read ([`choice_unread`]), whatever told this one.
    pub unsure: bool,
}

/// What is kept of a client's page while it is open, by archive id ([`AppState::client_pages`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct KeptPage {
    /// The page chosen for it, as its setup keeps it; unread until asked.
    chosen: Option<Option<CodePage>>,
    /// The pages chosen by hand for single tables of it, as its setup keeps them, by [`key_of`]; unread until asked.
    tables: Option<HashMap<String, CodePage>>,
    /// What its large tables' texts settle, and the client's [`revision`] they were read at; unread until asked.
    detected: Option<(u64, Option<CodePage>)>,
    /// The page a table of it that is not open would open in ([`opens_in`]), by its entry, and the client's
    /// [`revision`] it was read at.
    opened: HashMap<usize, (u64, CodePage, Told)>,
    /// How many times a choice for one of its tables was kept or taken away ([`choices`]).
    choices: u64,
}

/// A number that is another once a page was chosen by hand for a table of the client `id`, or such a choice was
/// taken away: what was read of its tables before is late then (the search's index).
pub(crate) fn choices(state: &AppState, id: u64) -> u64 {
    kept(state).get(&id).map_or(0, |k| k.choices)
}

pub(crate) type KeptPages = std::sync::Mutex<HashMap<u64, KeptPage>>;

fn kept(state: &AppState) -> std::sync::MutexGuard<'_, HashMap<u64, KeptPage>> {
    (state.client_pages.lock()).unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The project's page, when a project is open and has one.
pub(crate) fn of_project(state: &AppState) -> Option<CodePage> {
    let label = state.project().ok()?.manifest.text_code_page?;
    CodePage::from_label(&label).ok()
}

/// The page of a table that belongs to no client: the project's, else Windows-1252 until its texts tell another.
pub(crate) fn of_file(state: &AppState) -> PageNow {
    match of_project(state) {
        Some(page) => PageNow {
            page,
            from: PageFrom::Project,
        },
        None => PageNow {
            page: CodePage::default(),
            from: PageFrom::Default,
        },
    }
}

/// The page the tables of the client open as `id` are read in, before a table's own texts are asked.
pub(crate) fn of_client(state: &AppState, id: u64) -> PageNow {
    if let Some(page) = chosen(state, id) {
        return PageNow {
            page,
            from: PageFrom::Client,
        };
    }
    if let Some(page) = of_project(state) {
        return PageNow {
            page,
            from: PageFrom::Project,
        };
    }
    match detected(state, id) {
        Some(page) => PageNow {
            page,
            from: PageFrom::ClientTexts,
        },
        None => PageNow {
            page: CodePage::default(),
            from: PageFrom::Default,
        },
    }
}

/// The page chosen for the client, read from its setup once and kept. A setup that names a page that is not offered
/// chooses none: the client then opens as if none was chosen, and its setup is left as it is. One that does not read
/// just now chooses none this once and is asked again the next time, so a file held for a moment is never taken for a
/// client without a choice.
fn chosen(state: &AppState, id: u64) -> Option<CodePage> {
    if let Some(known) = kept(state).get(&id).and_then(|k| k.chosen) {
        return known;
    }
    read_setup(state, id)?;
    kept(state).get(&id).and_then(|k| k.chosen).flatten()
}

/// Reads what the client's setup keeps of its pages, its own and its single tables', and keeps it; `None` when the
/// setup does not read just now.
fn read_setup(state: &AppState, id: u64) -> Option<()> {
    let setup = match setup::work_of(state, id).and_then(|work| setup::read(&work)) {
        Ok(setup) => setup,
        Err(e) => {
            tracing::warn!(
                "a client's setup was not read for its code page: {}",
                e.message
            );
            return None;
        }
    };
    let own = (setup.code_page).and_then(|label| CodePage::from_label(&label).ok());
    let tables = pages_of(&setup.table_pages);
    let mut all = kept(state);
    let known = all.entry(id).or_default();
    // A choice made while the setup was read ([`choose`], [`choose_table`]) is the later word, and stays.
    known.chosen.get_or_insert(own);
    known.tables.get_or_insert(tables);
    Some(())
}

/// The pages a setup keeps for single tables; one that is not offered is passed over, and left in the setup.
fn pages_of(kept: &std::collections::BTreeMap<String, String>) -> HashMap<String, CodePage> {
    (kept.iter())
        .filter_map(|(table, label)| Some((table.clone(), CodePage::from_label(label).ok()?)))
        .collect()
}

/// What a page chosen for one table of a client is kept by: the path, in small letters, of the file its texts are in.
/// That is the table's own file, but for Episode 8's data file, whose texts are in the language file it opens with
/// ([`super::texts_entry`]): the choice is that file's, whichever of the two the table was opened from.
fn key_of(archive: &crate::state::OpenArchive, entry: usize) -> String {
    let texts = super::texts_entry(&archive.pack, entry);
    archive.pack.display_name(texts).to_lowercase()
}

/// The page chosen by hand for the table kept as `key` ([`key_of`]) of the client open as `id`.
fn chosen_table(state: &AppState, id: u64, key: &str) -> Option<CodePage> {
    look_for_table(state, id, key).flatten()
}

/// [`chosen_table`], with a setup that does not read just now (`None`) told apart from one that keeps no page for the
/// table (`Some(None)`).
fn look_for_table(state: &AppState, id: u64, key: &str) -> Option<Option<CodePage>> {
    let known = |state: &AppState| {
        let all = kept(state);
        (all.get(&id)?.tables.as_ref()).map(|tables| tables.get(key).copied())
    };
    if let Some(known) = known(state) {
        return Some(known);
    }
    // The studio has no folder to keep a setup in: nothing is kept.
    if state.profile.is_none() {
        return Some(None);
    }
    read_setup(state, id)?;
    known(state)
}

/// Whether the table of entry `entry` of the client open as `id` may have a page chosen by hand that is not known: its
/// client's setup does not read just now. The page it opens in may then be another than the kept one.
pub(crate) fn choice_unread(state: &AppState, id: u64, entry: usize) -> bool {
    (state.archive(id))
        .is_ok_and(|archive| look_for_table(state, id, &key_of(&archive, entry)).is_none())
}

/// The page the table of entry `entry` of the client open as `id` is read in, before its own texts are asked: the one
/// chosen for it by hand, else its client's ([`of_client`]). For every reader of that table, open or not.
pub(crate) fn of_table(state: &AppState, id: u64, entry: usize) -> PageNow {
    match state.archive(id) {
        Ok(archive) => of_kept(state, id, &key_of(&archive, entry)),
        Err(_) => of_client(state, id),
    }
}

/// [`of_table`] for the table whose texts are in entry `texts` ([`super::texts_entry`]).
pub(super) fn of_texts_entry(
    state: &AppState,
    id: u64,
    archive: &crate::state::OpenArchive,
    texts: usize,
) -> PageNow {
    of_kept(state, id, &archive.pack.display_name(texts).to_lowercase())
}

fn of_kept(state: &AppState, id: u64, key: &str) -> PageNow {
    match chosen_table(state, id, key) {
        Some(page) => PageNow {
            page,
            from: PageFrom::Table,
        },
        None => of_client(state, id),
    }
}

/// Keeps `page` as the page chosen by hand for the table of entry `entry` of the client open as `id`, in the client's
/// setup; `None` keeps none any more. Nothing is done when that is what is kept already. What was read of the client's
/// tables for the search and the names maps was read with the choice of before: the search's index is late from here
/// on, the names maps are forgotten, and both are read again when next asked.
pub(crate) fn choose_table(
    state: &AppState,
    id: u64,
    entry: usize,
    page: Option<CodePage>,
) -> CommandResult<()> {
    let archive = state.archive(id)?;
    let key = key_of(&archive, entry);
    if chosen_table(state, id, &key) == page
        && kept(state).get(&id).is_some_and(|k| k.tables.is_some())
    {
        return Ok(());
    }
    let work = setup::work_of(state, id)?;
    // One choice at a time, from the setup's change to what is kept of it here: two at once would else each keep the
    // setup as it wrote it, and the earlier one's last.
    static CHOOSING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = CHOOSING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut now = HashMap::new();
    setup::change(&work, |kept| {
        match page {
            Some(page) => kept.table_pages.insert(key, page.label().to_owned()),
            None => kept.table_pages.remove(&key),
        };
        now = pages_of(&kept.table_pages);
        Ok(())
    })?;
    {
        let mut all = kept(state);
        let known = all.entry(id).or_default();
        known.tables = Some(now);
        // What the search read of the client's tables is late now ([`choices`]), and is read again when next asked.
        known.choices += 1;
    }
    // A table that is being opened just now took the page before: its opening starts again (`open_table`).
    state.bump_change_generation();
    state.map_names.forget(id);
    Ok(())
}

/// The page the table of entry `entry` of the client open as `id` shows its texts in when it is opened now, and what
/// it says of it: for a reader of a table that is not open (an Episode 8 table's other language files, each a table of
/// its own). Its own texts are asked as its opening asks them ([`super::Entry::open_told`]); read once, and again when
/// the client's files, its change list or a choice of page moved ([`revision`]). While a page kept for it by hand may be
/// there and does not read ([`choice_unread`]), it may be shown wrong, and nothing is kept of what was read.
pub(crate) fn opens_in(state: &AppState, id: u64, entry: usize) -> CommandResult<(CodePage, Told)> {
    let unread = choice_unread(state, id, entry);
    let now = of_table(state, id, entry);
    if !now.from.told() {
        let told = Told {
            from: now.from,
            unsure: unread && now.from != PageFrom::Table,
        };
        return Ok((now.page, told));
    }
    let at = revision(state, id);
    let known = (kept(state).get(&id))
        .and_then(|k| k.opened.get(&entry).copied())
        .filter(|_| !unread);
    if let Some((_, page, told)) = known.filter(|(read_at, ..)| *read_at == at) {
        return Ok((page, told));
    }
    let path = state.archive(id)?.pack.display_name(entry);
    // An `.SData`'s names are decoded as it opens: read in Windows-1252, which keeps every byte.
    let decoded = path.to_ascii_lowercase().ends_with(".sdata");
    let raw = CodePage::default();
    let read_in = if decoded { raw } else { now.page };
    let (session, _) = super::read_again(state, id, entry, read_in)?;
    let texts = session.page_texts(decoded.then_some(raw));
    let (page, told) = of_texts(now, texts.as_ref());
    if unread {
        return Ok((
            page,
            Told {
                unsure: true,
                ..told
            },
        ));
    }
    (kept(state).entry(id).or_default().opened).insert(entry, (at, page, told));
    Ok((page, told))
}

/// The page a reader of the table of entry `entry` of the client open as `id` reads it in: the one it opens in
/// ([`opens_in`]), so one chosen for it by hand first; for a file that does not read as a table, the one chosen for
/// it, else its client's.
pub(crate) fn reads_in(state: &AppState, id: u64, entry: usize) -> CodePage {
    opens_in(state, id, entry).map_or_else(|_| of_table(state, id, entry).page, |(page, _)| page)
}

/// Whether the client open as `id` has a page chosen for it: the project's page then leaves its tables alone. `id` 0 is
/// no client's (a table file on the disk).
pub(crate) fn has_own(state: &AppState, id: u64) -> bool {
    id != 0 && state.archive(id).is_ok() && chosen(state, id).is_some()
}

/// The page chosen for the open client `archive`, for a reader that has the client and not its id (its text files).
/// `None` when none was chosen, or the client is not open any more.
pub(crate) fn chosen_for(
    state: &AppState,
    archive: &crate::state::OpenArchive,
) -> Option<CodePage> {
    let id = {
        let archives = state.archives.read().ok()?;
        let same = |(_, a): &(&u64, &std::sync::Arc<crate::state::OpenArchive>)| {
            a.canonical == archive.canonical
        };
        *archives.iter().find(same)?.0
    };
    chosen(state, id)
}

/// What the client's large tables settle, read once and kept until its files or its change list move ([`revision`]):
/// a table replaced in the list, or a save, can make it a client of another language. Read outside the hold on the kept
/// pages: two askers at once read twice and keep the same answer.
fn detected(state: &AppState, id: u64) -> Option<CodePage> {
    // Taken before the reading: a change made while the tables are read makes the next asker read them again.
    let at = revision(state, id);
    let known = kept(state).get(&id).and_then(|k| k.detected);
    if let Some((_, known)) = known.filter(|(read_at, _)| *read_at == at) {
        return known;
    }
    let found = detect(state, id);
    kept(state).entry(id).or_default().detected = Some((at, found));
    found
}

/// A number that is another once the client's files were saved or its change list was written, as
/// [`crate::legacy::per_client`] counts it for what it keeps of a client.
fn revision(state: &AppState, id: u64) -> u64 {
    let work = (state.archive(id).ok())
        .and_then(|archive| crate::legacy::changes::work_of(state, &archive).ok());
    let written = work.map_or(0, |work| crate::legacy::changes::written(&work));
    state.change_generation().wrapping_add(written)
}

/// The tables a client's page is told from, the ones with the most text first: the old clients' and Episode 8's.
const EVIDENCE: [&str; 9] = [
    "item.sdata",
    "dbitemdata.sdata",
    "skill.sdata",
    "dbskilldata.sdata",
    "monster.sdata",
    "dbmonsterdata.sdata",
    "npcquest.sdata",
    "cash.sdata",
    "dbitemselldata.sdata",
];

/// Reads the [`EVIDENCE`] tables the client has, each the copy the game reads (the later one of a name), in
/// Windows-1252, which keeps every byte, until their texts settle a page. A table that does not read is passed over.
fn detect(state: &AppState, id: u64) -> Option<CodePage> {
    let archive = state.archive(id).ok()?;
    let count = archive.pack.client().index().files().len();
    let mut last: HashMap<String, usize> = HashMap::new();
    for entry in 0..count {
        let path = archive.pack.display_name(entry);
        let name = path.rsplit_once('\\').map_or(&path[..], |(_, n)| n);
        let name = name.to_ascii_lowercase();
        if EVIDENCE.contains(&name.as_str()) {
            last.insert(name, entry);
        }
    }
    let raw = CodePage::default();
    let mut texts: BTreeSet<Vec<u8>> = BTreeSet::new();
    for name in EVIDENCE {
        let Some(&entry) = last.get(name) else {
            continue;
        };
        let Ok((session, _)) = super::read_again(state, id, entry, raw) else {
            continue;
        };
        texts.extend(session.page_texts(Some(raw)).unwrap_or_default());
        let settled = page_fit::advise(texts.iter().map(Vec::as_slice)).settled();
        if settled.is_some() {
            return settled;
        }
    }
    None
}

/// What a table's own texts `texts` say, for one that opens as `now`: the page they settle when nobody chose one, else
/// `now`'s, and whether they may be shown wrong in it.
pub(crate) fn of_texts(now: PageNow, texts: Option<&BTreeSet<Vec<u8>>>) -> (CodePage, Told) {
    let advice = texts.map(|t| page_fit::advise(t.iter().map(Vec::as_slice)));
    let settled = advice.as_ref().and_then(Advice::settled);
    match settled.filter(|_| now.from.told()) {
        Some(page) => (
            page,
            Told {
                from: PageFrom::Texts,
                // Rows left in another language: the page is the table's, and those rows are shown wrong in it.
                unsure: advice.is_some_and(|a| a.foreign > 0),
            },
        ),
        None => {
            // Shown right for certain only when this page is an answer of the texts in which they read, and the only
            // one or the one the client's large tables told: with two answers that show other letters (ő or õ) and
            // nothing else to go by, the page it has is one guess of two.
            let shown = |a: &Advice| {
                a.reads(now.page) && (a.fits.len() == 1 || now.from == PageFrom::ClientTexts)
            };
            let unsure = now.from.told() && advice.is_some_and(|a| a.texts > 0 && !shown(&a));
            (
                now.page,
                Told {
                    from: now.from,
                    unsure,
                },
            )
        }
    }
}

/// A client's page as its page of the window shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientPage {
    /// The page chosen for the client, or none: its tables then take what their texts say.
    pub chosen: Option<String>,
    /// The page its tables open in when their own texts say nothing.
    pub code_page: String,
    pub from: PageFrom,
    /// The pages that can be chosen, each with its name.
    pub code_pages: Vec<(String, String)>,
    /// The open tables of the client that took the page.
    pub changed: Vec<u64>,
    /// The open tables that keep their own, and why, in one message.
    pub kept: Option<String>,
}

fn view(state: &AppState, id: u64, changed: Vec<u64>, kept: Option<String>) -> ClientPage {
    let now = of_client(state, id);
    ClientPage {
        chosen: chosen(state, id).map(|p| p.label().to_owned()),
        code_page: now.page.label().to_owned(),
        from: now.from,
        code_pages: crate::commands::tables::code_pages(),
        changed,
        kept,
    }
}

/// The page of the client open as `id`.
#[tauri::command]
pub async fn legacy_client_page(app: AppHandle, id: u64) -> CommandResult<ClientPage> {
    on_state(&app, move |state| {
        state.archive(id)?;
        Ok(view(state, id, Vec::new(), None))
    })
    .await
}

/// Chooses the page `label` for the client open as `id`, or none (`None`: its tables take what their texts say again).
/// Kept in the client's setup, so in no other client's. Its open tables take it, but one with edits, which keeps the
/// page they were typed in and is named.
#[tauri::command]
pub async fn legacy_client_page_set(
    app: AppHandle,
    id: u64,
    label: Option<String>,
) -> CommandResult<ClientPage> {
    on_state(&app, move |state| choose(state, id, label.as_deref())).await
}

/// [`legacy_client_page_set`] on the app state.
pub(crate) fn choose(state: &AppState, id: u64, label: Option<&str>) -> CommandResult<ClientPage> {
    state.archive(id)?;
    let page = label.map(CodePage::from_label).transpose()?;
    let work = setup::work_of(state, id)?;
    setup::change(&work, |kept| {
        kept.code_page = page.map(|p| p.label().to_owned());
        Ok(())
    })?;
    kept(state).entry(id).or_default().chosen = Some(page);
    // A table that is being opened just now took the page before: its opening starts again (`open_table`).
    state.bump_change_generation();
    // What the search read of its tables was read in the page before: it is read again when next asked.
    state.graphs.forget(id);
    state.map_names.forget(id);
    let (changed, kept) = super::pages::client_changed(state, id);
    Ok(view(state, id, changed, kept))
}

/// Forgets what is kept of the client `id`'s page: it is closed. (One saved and opened again under its id keeps its
/// choice, and what its tables tell is read again by its [`revision`].)
pub(crate) fn forget(state: &AppState, id: u64) {
    kept(state).remove(&id);
}

/// The code page the texts of a table that was read are shown in, by the table's entry in its client: what a reader of
/// many tables (the search, the checks) is given, so each table's names are shown as the table itself shows them.
pub(crate) trait PageAt {
    fn at(&self, entry: usize) -> CodePage;
}

/// One page for every table: tables of no client, and tests.
impl PageAt for CodePage {
    fn at(&self, _: usize) -> CodePage {
        *self
    }
}

/// The page of each table of a client as it was read: an open one's own, else the one it opens in, which its own
/// texts may have told ([`of_texts`]); the client's for a table that was not read.
#[derive(Debug, Clone)]
pub(crate) struct TablePages {
    own: HashMap<usize, CodePage>,
    rest: CodePage,
}

impl TablePages {
    /// For the tables of the client open as `id`, none read yet.
    pub(crate) fn of_client(state: &AppState, id: u64) -> Self {
        Self {
            own: HashMap::new(),
            rest: of_client(state, id).page,
        }
    }

    /// The table at `entry` was read in `page`.
    pub(crate) fn read_in(&mut self, entry: usize, page: CodePage) {
        self.own.insert(entry, page);
    }
}

impl PageAt for TablePages {
    fn at(&self, entry: usize) -> CodePage {
        self.own.get(&entry).copied().unwrap_or(self.rest)
    }
}

impl<T: PageAt + ?Sized> PageAt for &T {
    fn at(&self, entry: usize) -> CodePage {
        (**self).at(entry)
    }
}

#[cfg(all(test, windows))]
mod kept_tests;
#[cfg(test)]
mod open_tests;
#[cfg(test)]
mod report_tests;
#[cfg(test)]
mod review_tests;
#[cfg(test)]
mod tests;
