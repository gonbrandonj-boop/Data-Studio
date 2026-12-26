//! Table editor commands. Documents are read and edited in Rust; the UI receives pages of cells and sends typed text
//! back. Saving writes the table in its own file format, reads it again to check it, and puts it in its client's change
//! list: nothing is written into the client until the list is saved.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use studio_formats::sdata::Kind;
use studio_formats::table_kind::fourcc_text;
use studio_formats::tables::characters::FileNames;
use studio_formats::tables::clipboard::utf8_text;
use studio_formats::tables::labels::Target;
use studio_formats::tables::server_map::map_of;
use studio_formats::tables::session::{
    Block, ChangeKind, Changes, FieldEdit, ImportPlan, NewRowPlan, NextNumber, RecordTarget,
    SavedRow, Span, StepGroup, TableFormat, Template,
};
use studio_formats::tables::text::{CODE_PAGES, CodePage};
use studio_formats::tables::{
    GridView, Identity, Issue, LabelSource, Path, RowView, Session, Step,
};
use tauri::{AppHandle, State};

use crate::checks::guard::{Change, guarded_edit};
use crate::commands::table_files::FileFormat;
use crate::error::{CommandError, CommandResult};
use crate::file_io::name_of;
use crate::labels::NoLabels;
use crate::legacy::map_names::OwnNames;
use crate::legacy::route::pages::{ProjectPage, set_project_page};
use crate::server_maps::check;
use crate::state::{AppState, TableDoc};
use crate::undo_group::{self, Way};

/// Refuses an edit made on a view of the table read at revision `seen` when the table changed since: its row numbers may
/// name other rows now. `None`: the caller names rows that cannot have moved.
pub(crate) fn shown_at(doc: &TableDoc, seen: Option<u64>) -> CommandResult<()> {
    match seen {
        Some(seen) if seen != doc.session.revision() => Err(CommandError::new(
            "conflict",
            "the table changed after this view of it was read: nothing was changed, do it once more",
        )),
        _ => Ok(()),
    }
}

/// What the page saw of a table when an edit of rows by their places was made, sent with the edit and checked under
/// the lock the edit is written under ([`still`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Seen {
    /// The table's revision the view was read at: nothing may have changed since ([`shown_at`]). For places in a
    /// filtered or sorted view, which a changed value moves too.
    Revision(u64),
    /// The view's `table_revision` and `shape` (`GridView`), for a row named by its place in its list: taken while the rows
    /// did not move. `old`: the text the value showed when its editor opened; it must still be the value.
    #[serde(rename_all = "camelCase")]
    Rows {
        revision: u64,
        shape: u64,
        #[serde(default)]
        old: Option<String>,
    },
}

/// The code of a refusal because other rows may sit at the places the page named.
pub const ROWS_MOVED: &str = "rows_moved";

/// An edit sent by the window says what the window showed when it was made (`seen`), so that one made on a table that
/// moved since is refused and not written to another row. The one editor that sends none is the server map's, whose
/// rows are named by the map's own ids and drawn from its own revision; for any other table an edit without it is
/// refused here, at the door, and changes nothing.
pub(crate) fn seen_or_refused(
    state: &AppState,
    table_id: u64,
    seen: Option<&Seen>,
) -> CommandResult<()> {
    if seen.is_some() {
        return Ok(());
    }
    with_doc(state, table_id, |doc| {
        let map = (doc.file.as_ref()).is_some_and(|f| matches!(f.format, FileFormat::ServerMap));
        match map {
            true => Ok(()),
            false => Err(CommandError::new(
                ROWS_MOVED,
                "This edit did not say which state of the table it was made on, so it could have landed on another row: \
                 nothing was changed. Do it again.",
            )),
        }
    })
}
/// The code of a refusal because the value typed over is not the one the page showed.
pub const VALUE_CHANGED: &str = "value_changed";

/// What a page that reads `doc` now sees ([`Seen::Rows`]); `old`: the text of the value an editor opens on.
#[cfg(test)]
pub(crate) fn seen_of(doc: &TableDoc, old: Option<&str>) -> Seen {
    Seen::Rows {
        revision: doc.session.revision(),
        shape: doc.session.shape(),
        old: old.map(str::to_owned),
    }
}

/// How an edit of many rows names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    /// By their places in a view. `plain`: the view shows the list as it is, neither sorted nor filtered, so its
    /// places move only when rows do; in any other view a changed value moves them too.
    Places { plain: bool },
    /// By their places in the list itself: only a row added, removed or put back moves them.
    Rows,
}

/// Whether a view with this filter and sort shows its list as it is ([`Named::Places`]).
pub(crate) fn plain(filter: &str, sort: &[(&str, bool)]) -> bool {
    filter.trim().is_empty() && sort.is_empty()
}

/// Refuses an edit of rows named as `named` on the table as the page saw it (`seen`), when other rows may be the ones
/// named now. Called under the lock the edit is written under. Nothing to check without `seen`: the caller names rows
/// that cannot have moved (a command of the studio's own, on a table it holds).
pub(crate) fn rows_still(doc: &TableDoc, seen: Option<&Seen>, named: Named) -> CommandResult<()> {
    let s = &doc.session;
    let (revision, shape) = match seen {
        None => return Ok(()),
        Some(Seen::Revision(revision)) => return shown_at(doc, Some(*revision)),
        Some(Seen::Rows {
            revision, shape, ..
        }) => (*revision, *shape),
    };
    if revision == s.revision() {
        return Ok(());
    }
    if shape != s.shape() {
        return Err(CommandError::new(
            ROWS_MOVED,
            "rows were added, removed or put back after these rows were shown, so other rows may be at their places now: \
             nothing was changed",
        ));
    }
    match named {
        Named::Places { plain: false } => Err(CommandError::new(
            ROWS_MOVED,
            "a value changed after these rows were shown, and a sorted or filtered list can show other rows at their \
             places then: nothing was changed",
        )),
        _ => Ok(()),
    }
}

/// Refuses an edit of the value or row at `path` made on the table as the page saw it (`seen`), when the place may
/// name another row now, or holds another value than the one typed over. Called under the lock the edit is written
/// under, so nothing comes between the check and the write. A table that did not change since is taken as it is;
/// one whose rows did not move is taken when the value is still the one shown.
pub(crate) fn still(doc: &TableDoc, path: &[Step], seen: &Seen) -> CommandResult<()> {
    let s = &doc.session;
    let (revision, shape, old) = match seen {
        Seen::Revision(revision) => return shown_at(doc, Some(*revision)),
        Seen::Rows {
            revision,
            shape,
            old,
        } => (*revision, *shape, old),
    };
    if revision == s.revision() {
        return Ok(());
    }
    if shape != s.shape() {
        return Err(CommandError::new(
            ROWS_MOVED,
            "rows were added, removed or put back after this was shown, so its place may hold another row now: \
             nothing was changed",
        ));
    }
    match old {
        Some(old) if !s.holds(path, old) => Err(CommandError::new(
            VALUE_CHANGED,
            format!(
                "this value was changed after it was shown ({old} then): nothing was changed, look at it again"
            ),
        )),
        _ => Ok(()),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableState {
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// Why Undo is off when it is off for a reason of its own (the last step is a take-in, which it never undoes).
    pub undo_why: Option<String>,
    /// Undo steps since the last save.
    pub unsaved: usize,
    /// Counts the table's edits. A save runs beside the window, so its answer can come after a later edit's: the UI
    /// keeps the state with the higher count.
    pub revision: u64,
    /// The revision of the last change that may have moved rows (`Session::shape`).
    pub shape: u64,
    /// The action over several tables or files that the next Undo or Redo takes whole ([`crate::undo_group`]).
    pub undo_group: Option<StepGroup>,
    pub redo_group: Option<StepGroup>,
    /// What the next Undo takes back and the next Redo makes again, in the step's own words (`Session::next_steps`);
    /// absent when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redo_name: Option<String>,
    /// The NPCs that the last edit gave another number, from and to: the window asks whether what points at them follows
    /// ([`crate::npc_numbers`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub npc_moved: Vec<(u64, u64)>,
    /// Why the table's steps are not being kept for crash recovery ([`crate::table_journal`]); absent while they are.
    /// The edits themselves are never refused for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps_trouble: Option<String>,
    /// What the step just taken has to say of files of its action that it left alone ([`crate::undo_group`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListInfo {
    pub field: String,
    pub identity: Identity,
    pub referenced_by: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableInfo {
    pub table_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub schema_id: String,
    pub layout: String,
    pub root: String,
    pub editable: bool,
    /// Why the document is read-only, when it is.
    pub read_only_reason: Option<String>,
    pub main_path: Path,
    pub lists: Vec<ListInfo>,
    pub notes: Vec<String>,
    /// Told once, when it opens.
    pub warning: Option<String>,
    pub code_page: String,
    pub code_pages: Vec<(String, String)>,
    /// Where the page came from: chosen for the table or its client, the project's, told by texts, or nothing.
    pub page_from: crate::legacy::route::page_of::PageFrom,
    /// Nobody chose the page and the texts did not settle one that shows them: they may be shown wrong.
    pub page_unsure: bool,
    /// True when the document was opened from bytes staged earlier (a previous save), not the pack.
    pub from_staged: bool,
    /// The file on disk it was opened from, and is saved to.
    pub file: Option<String>,
    /// The file format and what the table was made from.
    pub format: String,
    /// The table has other episodes' formats (its Format menu).
    pub formats: bool,
    /// A file of the disk whose game the studio cannot tell ([`of_unknown_game`]).
    pub unknown_game: bool,
    /// An item table's item types, each once: a kind of item no row has (a newer client's sigils) gets no tab.
    pub item_types: Vec<u8>,
    pub state: TableState,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    pub state: TableState,
    /// Rows or cells changed, or the index of an inserted row.
    pub value: usize,
    /// What is to be said about the numbers of the new rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StageResult {
    pub state: TableState,
    pub size: usize,
    pub warnings: Vec<Issue>,
    /// The files of an old client staged together as one change, by name; empty for one file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The other tables saved with it, as an action changed them together ([`crate::undo_group::saved_with`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<u64>,
}

/// One sort key of a view: a column key, and whether it runs high to low.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortKey {
    pub key: String,
    pub descending: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearResult {
    pub state: TableState,
    pub cleared: usize,
    pub skipped: usize,
}

pub(crate) fn sort_refs(sort: &[SortKey]) -> Vec<(&str, bool)> {
    sort.iter()
        .map(|k| (k.key.as_str(), k.descending))
        .collect()
}

/// The table's state; a map of the world is never unsaved, and undoes its own commands.
pub(crate) fn doc_state(doc: &TableDoc) -> TableState {
    state_of(&doc.session)
}

pub(crate) fn state_of(s: &Session) -> TableState {
    let (undo_name, redo_name) = s.next_steps();
    TableState {
        undo_name,
        redo_name,
        dirty: s.dirty(),
        can_undo: s.can_undo(),
        can_redo: s.can_redo(),
        undo_why: None,
        unsaved: s.unsaved(),
        revision: s.revision(),
        shape: s.shape(),
        undo_group: s.undo_group().cloned(),
        redo_group: s.redo_group().cloned(),
        npc_moved: s.npc_moved().to_vec(),
        steps_trouble: s.steps_trouble(),
        files_note: None,
    }
}

/// What [`TableInfo::format`] says.
pub(crate) fn format_text(doc: &TableDoc) -> String {
    let sdata = |f: &studio_formats::sdata::file::SDataFormat| {
        format!(
            ".SData, Episode {}{}",
            if f.ep54 { "5.4" } else { "5 and 6" },
            if f.sealed { "" } else { ", not encrypted" }
        )
    };
    match doc.file.as_ref().map(|f| (f.now(&doc.session).0, &f.texts)) {
        Some((FileFormat::SData(f), _)) => return sdata(&f),
        Some((FileFormat::Ep8(f), texts)) => {
            return match texts {
                Some(t) => format!(".SData, Episode 8, texts from {}", name_of(&t.path)),
                None if f.texts.is_some() => ".SData, Episode 8, no text file".to_owned(),
                None => ".SData, Episode 8".to_owned(),
            };
        }
        Some((FileFormat::Raw, _)) => {
            // After a change in place, the form its save writes.
            let bytes = match doc.session.base() {
                Some(base) => &base.file[..],
                None => doc.file.as_ref().map_or(&[][..], |f| &f.data.original),
            };
            return raw_text(doc, bytes);
        }
        Some((FileFormat::ServerMap, _)) => return "Server map (.svmap)".to_owned(),
        None => {}
    }
    // An old client's table changed into another format here: the one its save writes.
    if let Some(base) = doc.session.base() {
        return match &base.format {
            Some(format) => sdata(format),
            None => raw_text(doc, &base.file),
        };
    }
    crate::legacy::route::format_text(doc)
}

/// `.MON (MO4)`: a character file's table and the signature of `bytes`, the file its save starts from.
fn raw_text(doc: &TableDoc, bytes: &[u8]) -> String {
    let length = if bytes.starts_with(b"panda") { 8 } else { 3 };
    let signature: String = bytes.iter().take(length).map(|&b| char::from(b)).collect();
    // The table's id is the file's extension: MON_, ITM_, MLT_ or ALT_.
    let table = fourcc_text(&doc.session.doc.schema_id);
    format!(".{} ({signature})", table.trim_end_matches('_'))
}

/// The item types of an item table's rows, each once and in order; none for any other table.
fn item_types(doc: &studio_formats::tables::TableDocument) -> Vec<u8> {
    use studio_formats::sdata::fields::{int_of, tables_of};
    if &doc.schema_id != b"ITEM" {
        return Vec::new();
    }
    let Ok(rows) = tables_of(&doc.schema, &doc.root, "items") else {
        return Vec::new();
    };
    let mut seen = [false; 256];
    for row in rows {
        if let Ok(key) = int_of(&doc.schema, row, "key") {
            seen[(key >> 8 & 0xFF) as usize] = true;
        }
    }
    (0..=255u8).filter(|t| seen[usize::from(*t)]).collect()
}

pub(crate) fn info(id: u64, doc: &TableDoc) -> TableInfo {
    let s = &doc.session;
    TableInfo {
        table_id: id,
        archive_id: doc.archive_id,
        entry: doc.entry,
        title: doc.title.clone(),
        schema_id: fourcc_text(&s.doc.schema_id),
        layout: format!("{:08X}", s.doc.layout_id),
        root: s.doc.root_name().to_owned(),
        editable: s.editable() && doc.older.is_none(),
        read_only_reason: doc.older.clone().or_else(|| {
                (!s.editable()).then(|| {
                    format!(
                        "{} ({}) is shown read-only: the client's rules for it are not ported yet, so a change could \
                         be refused by the game",
                        s.doc.root_name(),
                        fourcc_text(&s.doc.schema_id)
                    )
                })
            }),
        main_path: match crate::legacy::route::list_kind(doc) {
            // Skill.SData fills the table's first list, NpcSkill.SData its second.
            Some(Kind::NpcSkill) => vec![Step::Field("npc_skills".to_owned())],
            _ => s.main_path(),
        },
        lists: s
            .lists()
            .map(|row| ListInfo {
                field: row.field.to_owned(),
                identity: row.identity,
                referenced_by: row.referenced_by.to_owned(),
            })
            .collect(),
        notes: s
            .rules
            .into_iter()
            .flat_map(|r| r.notes.iter().copied())
            .map(str::to_owned)
            .collect(),
        warning: None,
        item_types: item_types(&s.doc),
        code_page: s.code_page.label().to_owned(),
        code_pages: code_pages(),
        page_from: doc.page_told.from,
        page_unsure: doc.page_told.unsure,
        from_staged: doc.from_staged,
        file: doc
            .file
            .as_ref()
            // A client's map is an entry of its archive (`archive_id`), saved into its change list.
            .filter(|_| doc.archive_id == 0)
            .map(|f| f.data.shown()),
        format: format_text(doc),
        formats: super::table_format::switch::kind_of(doc).is_some() || super::table_format::raw::has_formats(doc),
        unknown_game: doc.file.as_ref().is_some_and(of_unknown_game),
        state: doc_state(doc),
    }
}

/// The project's code page of `[ubyte]` text (windows-1252 without a project or setting): for a table that belongs to
/// no client. A client's tables are read in [`client_page`].
pub(crate) fn code_page(state: &AppState) -> CodePage {
    crate::legacy::route::page_of::of_project(state).unwrap_or_default()
}

/// The code page the tables of the client open as `archive_id` are read in, when a table's own texts say nothing
/// else: chosen for the client, the project's, or what its large tables' texts say
/// ([`crate::legacy::route::page_of`]).
pub(crate) fn client_page(state: &AppState, archive_id: u64) -> CodePage {
    crate::legacy::route::page_of::of_client(state, archive_id).page
}

/// The code pages offered, each with its name.
pub(crate) fn code_pages() -> Vec<(String, String)> {
    (CODE_PAGES.iter())
        .map(|(label, name)| ((*label).to_owned(), (*name).to_owned()))
        .collect()
}

/// [`with_doc`] for an edit: a table that cannot be saved takes none (a map file that went into the world while open
/// turns read-only under its tab), so nothing typed is kept only to be refused at the save. It is the one door for
/// every edit; a map of the world sends what the edit changed to the world as one command.
pub(crate) fn with_edit<T>(
    state: &AppState,
    id: u64,
    f: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    with_doc(state, id, |doc| match &doc.older {
        Some(why) => Err(CommandError::new("invalid_input", why.clone())),
        None => f(doc),
    })
}

pub(crate) fn with_doc<T>(
    state: &AppState,
    id: u64,
    f: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    let mut tables = state.tables();
    doc_in(state, &mut tables, id, f)
}

/// [`with_doc`] on tables that are locked already.
fn doc_in<T>(
    state: &AppState,
    tables: &mut HashMap<u64, TableDoc>,
    id: u64,
    f: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    let doc = tables
        .get_mut(&id)
        .ok_or_else(|| CommandError::not_found(format!("table {id} is not open")))?;
    // The table's journal is of the table as it is, before anything is done to it and after: an Undo, and a save
    // that told the journal nothing, go through here as an edit does. Mostly this compares two hashes.
    state.journals.settle(id, doc);
    let done = f(doc);
    state.journals.settle(id, doc);
    // A save may be what an action over several tables waited for to be said whole in the other tables' journals.
    state.journals.tell_whole_late(tables);
    done
}

/// [`with_edit`] on tables that are locked already: for an edit that looked at other tables first, under the same
/// lock ([`crate::checks::guard::guarded_edit`]).
pub(crate) fn edit_in<T>(
    state: &AppState,
    tables: &mut HashMap<u64, TableDoc>,
    id: u64,
    f: impl FnOnce(&mut TableDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    doc_in(state, tables, id, |doc| match &doc.older {
        Some(why) => Err(CommandError::new("invalid_input", why.clone())),
        None => f(doc),
    })
}

/// Opens an entry of an open archive. An entry already open returns the same document; an entry with a
/// staged replacement opens the staged bytes.
#[tauri::command]
pub async fn table_open(
    app: AppHandle,
    state: State<'_, AppState>,
    archive_id: u64,
    entry: usize,
) -> CommandResult<TableInfo> {
    // An old client's map is parsed off the async thread, as every other table is.
    let map = crate::state::on_state(&app, move |state| {
        crate::legacy::client_map::open(state, archive_id, entry)
    });
    if let Some(info) = map.await? {
        return Ok(info);
    }
    open_table(&state, archive_id, entry).await
}

/// [`table_open`] on the app state.
pub(crate) async fn open_table(
    state: &AppState,
    archive_id: u64,
    entry: usize,
) -> CommandResult<TableInfo> {
    // An old client's server map, in the Server maps editor.
    if let Some(info) = crate::legacy::client_map::open(state, archive_id, entry)? {
        return Ok(info);
    }
    // Staged changes can move while the entry decodes; the entry is then read again from what is staged now.
    for _ in 0..3 {
        if let Some((id, doc)) = state
            .tables()
            .iter()
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
        {
            return Ok(info(*id, doc));
        }
        let generation = state.change_generation();
        let archive = state.archive(archive_id)?;
        let staged = state.staged_replacement(archive_id, entry);
        let title = archive.pack.display_name(entry);
        // Asked before the table's page is: a page kept for it by hand that does not read just now.
        let unread = crate::legacy::route::page_of::choice_unread(state, archive_id, entry);
        let route = crate::legacy::route::Entry::of(state, archive_id, &archive, entry)?;
        type Form = crate::legacy::route::Form;
        type Monsters = Option<studio_formats::sdata::monster_ex::MonsterExFile>;
        type ReadAs = Option<([u8; 32], Form)>;
        type Told = crate::legacy::route::page_of::Told;
        type Opened = (
            Session,
            Form,
            bool,
            Option<[u8; 32]>,
            ReadAs,
            Monsters,
            Told,
        );
        let (mut session, form, from_staged, on_disk, read_as, monsters, page_told) =
            tauri::async_runtime::spawn_blocking(move || -> CommandResult<Opened> {
                let (bytes, from_staged) = match staged {
                    Some(p) => (
                        std::fs::read(&p).map_err(|e| {
                            CommandError::new("io", format!("{}: {e}", p.display()))
                        })?,
                        true,
                    ),
                    None => (archive.pack.read_entry(entry)?, false),
                };
                // An old client's table is staged over the bytes it was read from, and only those.
                let sha = studio_formats::crypto::sha256(&bytes);
                // The bytes as they are, which a table's text does not always give back.
                let monsters = studio_formats::sdata::monster_ex::MonsterExFile::parse(&bytes);
                let (session, form, told) = route.open_told(bytes)?;
                let on_disk = crate::legacy::route::on_disk(form, Some(sha));
                let read_as = crate::legacy::changes_table::kept_form(sha, form);
                Ok((
                    session,
                    form,
                    from_staged,
                    on_disk,
                    read_as,
                    monsters.ok(),
                    told,
                ))
            })
            .await
            .map_err(|e| CommandError::new("internal", format!("open task failed: {e}")))??;
        // It opened in another page than the kept one may be: that is said beside the table, not only in the log.
        let by_hand = page_told.from == crate::legacy::route::page_of::PageFrom::Table;
        let page_told = Told {
            unsure: page_told.unsure || (unread && !by_hand),
            ..page_told
        };
        // Its checks can depend on its name (a map is checked in the scene the client loads it in).
        session.entry_name = Some(title.clone());
        // Another open of the same entry may have finished while this one decoded: keep the first document, so two
        // documents can never stage over each other.
        let mut tables = state.tables();
        if let Some((existing, doc)) = tables
            .iter()
            .find(|(_, d)| d.archive_id == archive_id && d.entry == entry)
        {
            return Ok(info(*existing, doc));
        }
        if state.change_generation() != generation {
            continue;
        }
        state.archive(archive_id)?;
        let id = state.next_id();
        tracing::info!(
            "table opened: {title} ({}, layout {:08X}{})",
            fourcc_text(&session.doc.schema_id),
            session.doc.layout_id,
            if session.editable() {
                ""
            } else {
                ", read-only"
            }
        );
        let mut doc = TableDoc {
            older: crate::legacy::route::read_only(true, form),
            session,
            archive_id,
            entry,
            title,
            from_staged,
            on_disk,
            read_as,
            file: None,
            database: Default::default(),
            page_told,
        };
        state.journals.prune(&tables);
        if let Some(profile) = &state.profile {
            let client = state.archive(archive_id)?.canonical.clone();
            state.journals.start(profile, &client, id, &mut doc);
        }
        let out = info(id, &doc);
        crate::legacy::monster_ex::opened(state, &tables, id, &doc, monsters)?;
        tables.insert(id, doc);
        return Ok(out);
    }
    Err(CommandError::new(
        "busy",
        "the archive's staged changes kept moving while the table opened; open it again",
    ))
}

#[tauri::command]
pub async fn table_info(app: AppHandle, table_id: u64) -> CommandResult<TableInfo> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| Ok(info(table_id, doc)))
    })
    .await
}

/// The labels a view of table `table_id` needs: the label index's current snapshot when the table's rules have
/// reference fields or its rows are named after items (costumes), else a source that finds nothing (row names still show). Taken before the table's lock: a
/// refresh may read other open documents, so it never runs inside [`with_doc`].
///
/// An old client's table takes that client's own names only, as far as they are read ([`OwnNames::now`]): the rows a
/// filter by name shows and those an edit by their places reaches are then found by the same names.
pub(super) fn labels_for(state: &AppState, table_id: u64) -> CommandResult<Labels> {
    labels(state, table_id, false)
}

/// [`labels_for`], an old client's names read first when they are late: for what is written out, or not shown again.
pub(crate) fn labels_read(state: &AppState, table_id: u64) -> CommandResult<Labels> {
    labels(state, table_id, true)
}

type Labels = Arc<dyn LabelSource + Send + Sync>;

/// What a page says its rows were found by ([`GridView::names`]).
fn names_of(labels: &Labels) -> Option<String> {
    labels.cache_key().map(|key| format!("{key:x}"))
}

/// Refuses an act by places on a page whose rows were found by the names `seen` ([`GridView::names`]), once they are
/// others: the same places can be other rows now. Nothing to check without `seen`.
pub(crate) fn same_names(now: Option<&str>, seen: Option<&str>) -> CommandResult<()> {
    if seen.is_none() || seen == now {
        return Ok(());
    }
    Err(CommandError::new(
        "names_changed",
        "The names in this table have just changed. Look at the rows again, then repeat it.",
    ))
}

/// Reads the names a page of the table showed without ([`GridView::names_late`]); the UI then asks for its pages again.
#[tauri::command]
pub async fn table_read_names(app: AppHandle, table_id: u64) -> CommandResult<()> {
    crate::state::on_state(&app, move |state| labels_read(state, table_id).map(|_| ())).await
}

/// Whether the file of the disk is of a game the studio cannot tell, so no client's names go with it: a character file
/// or an `.SData` (under any name).
pub(crate) fn of_unknown_game(file: &super::table_files::TableFile) -> bool {
    !matches!(file.format, FileFormat::ServerMap)
}

fn labels(state: &AppState, table_id: u64, read: bool) -> CommandResult<Labels> {
    let (refs, targets, character, own, id) = with_doc(state, table_id, |doc| {
        let refs = doc.session.rules.map_or(&[][..], |r| r.refs);
        Ok((
            !refs.is_empty() || doc.session.rules.is_some_and(|r| r.schema_id == "DLCL"),
            refs.iter().map(|r| r.target).collect::<Vec<_>>(),
            matches!(
                &doc.session.doc.schema_id,
                b"MLT_" | b"ITM_" | b"ALT_" | b"MON_"
            ),
            doc.file.as_ref().and_then(|f| f.names.clone()),
            doc.archive_id,
        ))
    })?;
    if character {
        // A character table names its rows itself.
        return with_doc(state, table_id, |doc| {
            let s = &doc.session;
            Ok(Arc::new(FileNames::new(&s.doc, s.code_page, [])) as _)
        });
    }
    if !refs {
        return Ok(Arc::new(NoLabels));
    }
    // A client's ids are named from that client's own tables.
    let client = state.archive(id).is_ok();
    let Some(own) = own.or_else(|| client.then(|| Arc::new(OwnNames::Client(id, targets)))) else {
        return Ok(Arc::new(NoLabels));
    };
    let names = if read {
        own.read(state)
    } else {
        own.now(state)
    };
    Ok(Arc::new(names))
}

/// A page of a table's view with its id labels ([`Session::view`] with the label index's snapshot).
#[allow(clippy::too_many_arguments)]
pub(crate) fn view_labelled(
    state: &AppState,
    table_id: u64,
    path: &[Step],
    offset: usize,
    limit: usize,
    filter: &str,
    sort: &[(&str, bool)],
) -> CommandResult<GridView> {
    let labels = labels_for(state, table_id)?;
    with_doc(state, table_id, |doc| {
        let s = &doc.session;
        let mut view = s.view_sorted(path, offset, limit, filter, sort, Some(&*labels))?;
        doc.database.mark(s, path, &mut view);
        view.names_late = labels.late();
        view.names_failed = labels.failed();
        view.names = names_of(&labels).filter(|_| !view.search.is_empty());
        Ok(view)
    })
}

/// A list's rows as CSV or TSV text ([`Session::export_rows`]), filtered with the same labels as the grid
/// ([`view_labelled`]), so the rows exported are the rows shown; with the rows written.
#[allow(clippy::too_many_arguments)]
pub(crate) fn export_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    columns: &[usize],
    spans: Option<&[Span]>,
    format: TableFormat,
    names: Option<&str>,
) -> CommandResult<(String, usize)> {
    let labels = labels_read(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    with_doc(state, table_id, |doc| {
        Ok(doc
            .session
            .export_rows(list, filter, sort, Some(&*labels), columns, spans, format)?)
    })
}

/// A page of a table's view, filtered and sorted, with id labels. Runs on a blocking thread: building the labels may
/// read packs and decode tables.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_view(
    app: AppHandle,
    table_id: u64,
    path: Path,
    offset: usize,
    limit: usize,
    filter: String,
    sort: Vec<SortKey>,
) -> CommandResult<GridView> {
    crate::state::on_state(&app, move |state| {
        view_labelled(
            state,
            table_id,
            &path,
            offset,
            limit.min(2000),
            &filter,
            &sort_refs(&sort),
        )
    })
    .await
}

/// The cells of `block` of the view (`list`, `filter`, `sort`) as clipboard text.
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    block: Block,
    columns: &[usize],
    names: Option<&str>,
) -> CommandResult<String> {
    let labels = labels_read(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    with_doc(state, table_id, |doc| {
        Ok(doc
            .session
            .copy_block(list, filter, sort, Some(&*labels), block, columns)?)
    })
}

/// Pastes clipboard text into the view; `value` is the number of cells changed. `seen`: [`shown_at`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn paste_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    selection: Block,
    text: &str,
    columns: &[usize],
    seen: Option<&Seen>,
    names: Option<&str>,
) -> CommandResult<EditResult> {
    let labels = labels_read(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    let named = Named::Places {
        plain: plain(filter, sort),
    };
    with_edit(state, table_id, |doc| {
        rows_still(doc, seen, named)?;
        let value = doc.session.paste_block(
            list,
            filter,
            sort,
            Some(&*labels),
            selection,
            text,
            columns,
        )?;
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: None,
        })
    })
}

/// Resets the cells of `block` to their defaults; cells that cannot be reset are counted as skipped. `seen`: [`shown_at`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn clear_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    block: Block,
    columns: &[usize],
    seen: Option<&Seen>,
    names: Option<&str>,
) -> CommandResult<ClearResult> {
    let labels = labels_for(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    let named = Named::Places {
        plain: plain(filter, sort),
    };
    with_edit(state, table_id, |doc| {
        rows_still(doc, seen, named)?;
        let done = doc
            .session
            .clear_block(list, filter, sort, Some(&*labels), block, columns)?;
        Ok(ClearResult {
            state: state_of(&doc.session),
            cleared: done.cleared,
            skipped: done.skipped,
        })
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_copy(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    block: Block,
    columns: Vec<usize>,
    names: Option<String>,
) -> CommandResult<String> {
    crate::state::on_state(&app, move |state| {
        copy_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            block,
            &columns,
            names.as_deref(),
        )
    })
    .await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn table_paste(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    selection: Block,
    text: String,
    columns: Vec<usize>,
    seen: Seen,
    names: Option<String>,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        paste_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            selection,
            &text,
            &columns,
            Some(&seen),
            names.as_deref(),
        )
    })
    .await
}

/// The rows at `spans` of the view as records (a header of column keys, then one line per row). `json`: as a JSON list
/// of objects named by the same keys instead, which a paste reads back as the same records.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_copy_records(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    spans: Vec<Span>,
    names: Option<String>,
    json: Option<bool>,
) -> CommandResult<String> {
    crate::state::on_state(&app, move |state| {
        let labels = labels_read(state, table_id)?;
        same_names(names_of(&labels).as_deref(), names.as_deref())?;
        with_doc(state, table_id, |doc| {
            let sort = sort_refs(&sort);
            let labels: Option<&dyn LabelSource> = Some(&*labels);
            Ok(if json == Some(true) {
                doc.session
                    .copy_records_json(&list, &filter, &sort, labels, &spans)?
            } else {
                doc.session
                    .copy_records(&list, &filter, &sort, labels, &spans)?
            })
        })
    })
    .await
}

/// Pastes records over rows of the view or as new rows; `value` is the number of rows changed or added.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn table_paste_records(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    text: String,
    target: RecordTarget,
    seen: Seen,
    names: Option<String>,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        paste_records_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            &text,
            &target,
            Some(&seen),
            names.as_deref(),
        )
    })
    .await
}

/// [`table_paste_records`] on the app state. `seen`: [`shown_at`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn paste_records_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    text: &str,
    target: &RecordTarget,
    seen: Option<&Seen>,
    names: Option<&str>,
) -> CommandResult<EditResult> {
    let labels = labels_read(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    let named = Named::Places {
        plain: plain(filter, sort),
    };
    with_edit(state, table_id, |doc| {
        rows_still(doc, seen, named)?;
        let value = doc
            .session
            .paste_records(list, filter, sort, Some(&*labels), text, target)?;
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: doc.session.note.take(),
        })
    })
}

/// The document rows behind the view positions in `spans`; shown on revision `seen` of a map tab of the world,
/// refused once the map moved since (the batch dialog's rows), so they are never the rows now at those places.
#[allow(clippy::too_many_arguments)]
pub(crate) fn rows_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    spans: &[Span],
    seen: Option<&Seen>,
    names: Option<&str>,
) -> CommandResult<Vec<usize>> {
    let labels = labels_for(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    let named = Named::Places {
        plain: plain(filter, sort),
    };
    with_doc(state, table_id, |doc| {
        rows_still(doc, seen, named)?;
        Ok(doc
            .session
            .rows_at(list, filter, sort, Some(&*labels), spans)?)
    })
}

/// The view position of each document row in `rows` (`None` when hidden).
pub(crate) fn positions_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    rows: &[usize],
) -> CommandResult<Vec<Option<usize>>> {
    let labels = labels_for(state, table_id)?;
    with_doc(state, table_id, |doc| {
        Ok(doc
            .session
            .positions_of(list, filter, sort, Some(&*labels), rows)?)
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_rows(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    spans: Vec<Span>,
    seen: Option<Seen>,
    names: Option<String>,
) -> CommandResult<Vec<usize>> {
    crate::state::on_state(&app, move |state| {
        rows_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            &spans,
            seen.as_ref(),
            names.as_deref(),
        )
    })
    .await
}

#[tauri::command]
pub async fn table_positions(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    rows: Vec<usize>,
) -> CommandResult<Vec<Option<usize>>> {
    crate::state::on_state(&app, move |state| {
        positions_labelled(state, table_id, &list, &filter, &sort_refs(&sort), &rows)
    })
    .await
}

/// The next cell holding a word of the filter ([`Session::find_cell`] with the label index's snapshot).
#[allow(clippy::too_many_arguments)]
pub(crate) fn find_labelled(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    filter: &str,
    sort: &[(&str, bool)],
    columns: &[usize],
    from: Option<(usize, usize)>,
    back: bool,
    names: Option<&str>,
) -> CommandResult<Option<(usize, usize)>> {
    let labels = labels_for(state, table_id)?;
    same_names(names_of(&labels).as_deref(), names)?;
    with_doc(state, table_id, |doc| {
        Ok(doc
            .session
            .find_cell(list, filter, sort, Some(&*labels), columns, from, back)?)
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_find(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    columns: Vec<usize>,
    from: Option<(usize, usize)>,
    back: bool,
    names: Option<String>,
) -> CommandResult<Option<(usize, usize)>> {
    crate::state::on_state(&app, move |state| {
        find_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            &columns,
            from,
            back,
            names.as_deref(),
        )
    })
    .await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn table_clear(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    block: Block,
    columns: Vec<usize>,
    seen: Seen,
    names: Option<String>,
) -> CommandResult<ClearResult> {
    crate::state::on_state(&app, move |state| {
        clear_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            block,
            &columns,
            Some(&seen),
            names.as_deref(),
        )
    })
    .await
}

/// Writes typed text at `path`. `seen`: what the page saw when the value's editor opened ([`still`]); a call without
/// it is refused before it runs. `impact`: the token of the question about the record the row would no longer be
/// ([`crate::checks::guard`]), once it was answered.
#[tauri::command]
pub async fn table_set(
    app: AppHandle,
    table_id: u64,
    path: Path,
    text: String,
    impact: Option<String>,
    seen: Seen,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| {
        set_asked(state, table_id, &path, &text, &seen, impact.as_deref())
    })
    .await
}

/// [`table_set`] on the app state, with nothing asked.
#[cfg(test)]
pub(crate) fn set(
    state: &AppState,
    table_id: u64,
    path: &[Step],
    text: &str,
    seen: &Seen,
) -> CommandResult<TableState> {
    set_asked(state, table_id, path, text, seen, None)
}

/// [`table_set`] on the app state.
pub(crate) fn set_asked(
    state: &AppState,
    table_id: u64,
    path: &[Step],
    text: &str,
    seen: &Seen,
    impact: Option<&str>,
) -> CommandResult<TableState> {
    guarded_edit(state, table_id, Change::Set { path, text }, impact, |doc| {
        still(doc, path, seen)?;
        doc.session.set(path, text)?;
        Ok(state_of(&doc.session))
    })
}

/// Points a reference column of a row at the row with `key`: a pair's type and id written in one undo step.
#[tauri::command]
pub async fn table_set_ref(
    app: AppHandle,
    table_id: u64,
    row: Path,
    column: String,
    key: u64,
    seen: Option<Seen>,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| {
        seen_or_refused(state, table_id, seen.as_ref())?;
        set_ref(state, table_id, &row, &column, key, seen.as_ref())
    })
    .await
}

/// [`table_set_ref`] on the app state. `seen`: [`still`], of the row.
pub(crate) fn set_ref(
    state: &AppState,
    table_id: u64,
    row: &[Step],
    column: &str,
    key: u64,
    seen: Option<&Seen>,
) -> CommandResult<TableState> {
    with_edit(state, table_id, |doc| {
        seen.map_or(Ok(()), |seen| still(doc, row, seen))?;
        doc.session.set_ref(row, column, key)?;
        Ok(state_of(&doc.session))
    })
}

/// What a reference of a row names ([`table_ref_target`]): the entity and its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefNamed {
    pub target: Target,
    pub key: u64,
}

/// What the reference column `column` of the row at `row` names, read from the row as it is now; `None` when the
/// reference is empty. A column that names no single row is refused.
#[tauri::command]
pub async fn table_ref_target(
    app: AppHandle,
    table_id: u64,
    row: Path,
    column: String,
) -> CommandResult<Option<RefNamed>> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            let named = doc.session.ref_target(&row, &column)?;
            Ok(named.map(|(target, key)| RefNamed { target, key }))
        })
    })
    .await
}

/// Where the row `key` of `target` names is in this table ([`table_row_named`]): its list and its place there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowAt {
    pub list: &'static str,
    pub row: usize,
}

/// The first row of the table that `target`'s key `key` names; `None` when the table has no such row, or its rows
/// are not what `target` names.
#[tauri::command]
pub async fn table_row_named(
    app: AppHandle,
    table_id: u64,
    target: Target,
    key: u64,
) -> CommandResult<Option<RowAt>> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            let at = doc.session.row_named(target, key)?;
            Ok(at.map(|(list, row)| RowAt { list, row }))
        })
    })
    .await
}

/// What the quest in row `row` of NpcQuest's quests is tied to, as the table is now (the quest form's flow): read
/// only.
#[tauri::command]
pub async fn table_quest_links(
    app: AppHandle,
    table_id: u64,
    row: usize,
) -> CommandResult<studio_formats::tables::session::QuestLinks> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| Ok(doc.session.quest_links(row)?))
    })
    .await
}

/// The fields [`table_set_ref`] would write and their text, for a draft.
#[tauri::command]
pub async fn table_ref_values(
    app: AppHandle,
    table_id: u64,
    row: Path,
    column: String,
    key: u64,
) -> CommandResult<Vec<(&'static str, String)>> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            Ok(doc.session.ref_values(&row, &column, key)?)
        })
    })
    .await
}

/// A mesh or texture a character table's row can name: one the file lists (`key`, its row), or one the open packs have. Or a
/// monster of a server map (`key`, its id).
#[derive(Debug, Clone, Serialize)]
pub struct FileHit {
    pub key: Option<usize>,
    pub name: String,
}

/// File names holding `query` for a reference of a character table, at most 60 of each kind: the table's own rows, then
/// the files in the folder the game reads them from that it does not list yet. For a server map, its monsters by the names
/// the grid shows, also with no client open. For an old client's table, the rows of that client's own tables; `category`: only
/// items of it.
#[tauri::command]
pub async fn table_file_names(
    app: AppHandle,
    table_id: u64,
    target: Target,
    query: String,
    category: Option<u8>,
) -> CommandResult<Vec<FileHit>> {
    crate::state::on_state(&app, move |state| {
        file_names(state, table_id, target, &query, category)
    })
    .await
}

pub(crate) fn file_names(
    state: &AppState,
    table_id: u64,
    target: Target,
    query: &str,
    category: Option<u8>,
) -> CommandResult<Vec<FileHit>> {
    const MOST: usize = 60;
    let (map, packed) = with_doc(state, table_id, |doc| {
        let file = doc.file.as_ref();
        let map = file.filter(|f| matches!(f.format, FileFormat::ServerMap));
        let packed = file.is_none().then_some(doc.archive_id);
        Ok((map.map(|f| f.names.clone()), packed))
    })?;
    let client = packed.filter(|id| state.archive(*id).is_ok());
    // A client's table refers to that client's rows.
    let named = client.filter(|_| crate::legacy::map_names::naming(target).is_some());
    let named = named.map(|id| OwnNames::Client(id, vec![target]));
    if let Some(own) = map.or(named.map(|own| Some(Arc::new(own)))) {
        let query = query.trim().to_lowercase();
        let Some(own) = own.filter(|_| !query.is_empty()) else {
            return Ok(Vec::new());
        };
        let names = own.read(state);
        if !names.covers(target) && client.is_some() {
            let none = "This client has no readable table with these names; type the number";
            let why = names.failed().unwrap_or_else(|| none.to_owned());
            return Err(CommandError::new("not_found", why));
        }
        let hit = |(key, name)| FileHit {
            key: usize::try_from(key).ok(),
            name,
        };
        let found = names.find(target, category, &query, MOST);
        return Ok(found.into_iter().map(hit).collect());
    }
    let names = with_doc(state, table_id, |doc| {
        Ok(FileNames::new(&doc.session.doc, doc.session.code_page, []))
    })?;
    let hits = names.find(target, query, MOST).into_iter();
    Ok(hits
        .map(|(key, name)| FileHit {
            key: Some(key),
            name,
        })
        .collect())
}

/// Adds a file name to a character table's `meshes` or `textures` (one undo step) and returns its row; a name the list
/// has already is not added again.
#[tauri::command]
pub async fn table_add_file_name(
    app: AppHandle,
    table_id: u64,
    target: Target,
    name: String,
) -> CommandResult<(TableState, usize)> {
    crate::state::on_state(&app, move |state| {
        let list = match target {
            Target::MeshFile => "meshes",
            Target::TextureFile => "textures",
            _ => return Err(CommandError::new("invalid_input", "not a file list")),
        };
        with_edit(state, table_id, |doc| {
            let s = &mut doc.session;
            let there = FileNames::new(&s.doc, s.code_page, [])
                .find(target, &name, usize::MAX)
                .into_iter()
                .find(|(_, n)| n.eq_ignore_ascii_case(&name));
            let row = match there {
                Some((row, _)) => row,
                None => s.add_file_name(list, &name)?,
            };
            Ok((state_of(s), row))
        })
    })
    .await
}

/// Writes the record editor's draft: every value of the row in one undo step, or none.
#[tauri::command]
pub async fn table_set_fields(
    app: AppHandle,
    table_id: u64,
    row: Path,
    edits: Vec<FieldEdit>,
    impact: Option<String>,
    seen: Option<Seen>,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| {
        seen_or_refused(state, table_id, seen.as_ref())?;
        set_fields_asked(
            state,
            table_id,
            &row,
            &edits,
            seen.as_ref(),
            impact.as_deref(),
        )
    })
    .await
}

/// [`table_set_fields`] on the app state; the 3D page's drag, drawn from revision `seen` of a map tab of the world,
/// refused once the map moved since.
#[cfg(test)]
pub(crate) fn set_fields(
    state: &AppState,
    table_id: u64,
    row: &[Step],
    edits: &[FieldEdit],
    seen: Option<&Seen>,
) -> CommandResult<TableState> {
    set_fields_asked(state, table_id, row, edits, seen, None)
}

/// [`set_fields`]; `impact`: the token of the question about the record the row would no longer be
/// ([`crate::checks::guard`]), once it was answered.
pub(crate) fn set_fields_asked(
    state: &AppState,
    table_id: u64,
    row: &[Step],
    edits: &[FieldEdit],
    seen: Option<&Seen>,
    impact: Option<&str>,
) -> CommandResult<TableState> {
    let change = Change::SetFields { row, edits };
    guarded_edit(state, table_id, change, impact, |doc| {
        seen.map_or(Ok(()), |seen| still(doc, row, seen))?;
        doc.session.set_fields(row, edits)?;
        Ok(state_of(&doc.session))
    })
}

/// A row as it would be with a draft's values in it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftView {
    pub row: RowView,
    /// The values that would be refused: their place in the draft, and why.
    pub problems: Vec<(usize, String)>,
}

/// [`table_draft`] on the app state.
pub(crate) fn draft_labelled(
    state: &AppState,
    table_id: u64,
    row: &[Step],
    edits: &[FieldEdit],
) -> CommandResult<DraftView> {
    let labels = labels_read(state, table_id)?;
    let Some((Step::Index(index), list)) = row.split_last() else {
        return Err(CommandError::new("invalid_input", "that is not a row"));
    };
    with_doc(state, table_id, |doc| {
        let (view, problems) = doc.session.with_draft(row, edits, |s| {
            Ok::<_, CommandError>(s.view_sorted(list, *index, 1, "", &[], Some(&*labels))?)
        });
        let row = view?.rows.pop().ok_or_else(|| {
            CommandError::not_found(format!("row {index} is no longer in the list"))
        })?;
        Ok(DraftView { row, problems })
    })
}

/// The row at `row` with the draft's values in it (names, icon), without writing them.
#[tauri::command]
pub async fn table_draft(
    app: AppHandle,
    table_id: u64,
    row: Path,
    edits: Vec<FieldEdit>,
) -> CommandResult<DraftView> {
    crate::state::on_state(&app, move |state| {
        draft_labelled(state, table_id, &row, &edits)
    })
    .await
}

#[tauri::command]
pub async fn table_batch(
    app: AppHandle,
    table_id: u64,
    list: Path,
    rows: Vec<usize>,
    column: String,
    op: String,
    seen: Seen,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        batch(state, table_id, &list, &rows, &column, &op, Some(&seen))
    })
    .await
}

/// [`table_batch`] on the app state; its rows shown on revision `seen` of a map tab of the world, refused once the
/// map moved since, as its rows were resolved ([`rows_labelled`]).
pub(crate) fn batch(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    rows: &[usize],
    column: &str,
    op: &str,
    seen: Option<&Seen>,
) -> CommandResult<EditResult> {
    with_edit(state, table_id, |doc| {
        rows_still(doc, seen, Named::Rows)?;
        let value = doc.session.batch(list, rows, column, op)?;
        tracing::info!("table {}: {column} {op} on {value} rows", doc.title);
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: None,
        })
    })
}

/// A new row, or a copy of one, with the values of `edits` in it: one undo step, or nothing.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_insert_row(
    app: AppHandle,
    table_id: u64,
    list: Path,
    index: Option<usize>,
    duplicate: Option<usize>,
    edits: Vec<FieldEdit>,
    seen: Option<Seen>,
    like: Option<u64>,
    key: Option<String>,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        seen_or_refused(state, table_id, seen.as_ref())?;
        let at = (index, duplicate, like);
        match key {
            Some(key) => insert_chosen(state, table_id, &list, at, &edits, &key, seen.as_ref()),
            None => insert_like_seen(state, table_id, &list, at, &edits, seen.as_ref()),
        }
    })
    .await
}

/// [`table_insert_row`] of an empty row with the number or code `key` chosen in the form; without one the row gets the
/// next free one.
pub(crate) fn insert_chosen(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    (index, duplicate, like): (Option<usize>, Option<usize>, Option<u64>),
    edits: &[FieldEdit],
    key: &str,
    seen: Option<&Seen>,
) -> CommandResult<EditResult> {
    if duplicate.is_some() || !edits.is_empty() {
        return Err(CommandError::new(
            "invalid",
            "a number is chosen for an empty new row only, not for a copy or one with values",
        ));
    }
    with_edit(state, table_id, |doc| {
        rows_still(doc, seen, Named::Rows)?;
        let value = doc.session.insert_number(list, index, like, key)?;
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: None,
        })
    })
}

/// [`table_insert_row`] on the app state. In a map of the world the row goes at the end. `seen`: [`shown_at`].
/// `like` (a new row, not a copy): the key of a row whose kind the new one is (an NPC's group, an
/// item's type), as `Session::insert_like` takes it.
pub(crate) fn insert_like_seen(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    (index, duplicate, like): (Option<usize>, Option<usize>, Option<u64>),
    edits: &[FieldEdit],
    seen: Option<&Seen>,
) -> CommandResult<EditResult> {
    with_edit(state, table_id, |doc| {
        rows_still(doc, seen, Named::Rows)?;
        let value = match (edits.is_empty(), duplicate, like) {
            (_, None, Some(_)) => doc.session.insert_like(list, index, like, edits)?,
            (true, ..) => doc.session.insert_row(list, index, duplicate)?,
            (false, ..) => doc.session.insert_with(list, index, duplicate, edits)?,
        };
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: doc.session.without_code(list, value),
        })
    })
}

/// The number, code or place a new row of the list at `list` gets when [`table_insert_row`] puts it at `index`, and the
/// ones that may be chosen instead (session/numbers.rs). `like`: as there.
#[tauri::command]
pub async fn table_next_number(
    app: AppHandle,
    table_id: u64,
    list: Path,
    index: Option<usize>,
    like: Option<u64>,
) -> CommandResult<NextNumber> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            Ok(doc.session.next_number(&list, index, like)?)
        })
    })
    .await
}

/// What "Create new Item / Skill / Monster" may make in the list at `list` (session/create.rs). `like`: an item of the
/// type wanted.
#[tauri::command]
pub async fn table_new_row_plan(
    app: AppHandle,
    table_id: u64,
    list: Path,
    like: Option<u64>,
) -> CommandResult<NewRowPlan> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            let mut plan = doc.session.new_row_plan(&list, like)?;
            plan.newer &= !older_items(doc);
            plan.of = doc.session.template_table(&list, older_items(doc))?;
            Ok(plan)
        })
    })
    .await
}

/// Episode 4's and 5's 81-byte items (episode_item.rs): no pets, wings or costumes.
pub(crate) fn older_items(doc: &TableDoc) -> bool {
    let format = doc.file.as_ref().map(|f| f.now(&doc.session).0);
    matches!(format, Some(FileFormat::SData(f)) if f.ep54)
}

/// Row `row` as a template for new rows (session/template.rs): its values without its key or id.
#[tauri::command]
pub async fn table_template(
    app: AppHandle,
    table_id: u64,
    list: Path,
    row: usize,
) -> CommandResult<Template> {
    crate::state::on_state(&app, move |state| {
        with_doc(state, table_id, |doc| {
            Ok(doc.session.template(&list, row, older_items(doc))?)
        })
    })
    .await
}

/// "Create new Item / Skill / Monster": a copy of row `copy` or of `template` (or an empty row) with key `key` and name
/// `name`, and the values typed for it (`edits`), as one undo step; its place in `value`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_create_row(
    app: AppHandle,
    table_id: u64,
    list: Path,
    like: Option<u64>,
    key: Option<u64>,
    copy: Option<usize>,
    template: Option<Template>,
    name: String,
    edits: Option<Vec<FieldEdit>>,
    seen: Seen,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        let form = super::new_row_check::Form {
            list: &list,
            like,
            key,
            copy,
            template: template.as_ref(),
            name: &name,
            edits: edits.as_deref().unwrap_or_default(),
        };
        super::new_row_check::create(state, table_id, &form, &seen)
    })
    .await
}

#[tauri::command]
pub async fn table_remove_rows(
    app: AppHandle,
    table_id: u64,
    list: Path,
    rows: Vec<usize>,
    impact: Option<String>,
    seen: Option<Seen>,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        seen_or_refused(state, table_id, seen.as_ref())?;
        remove_rows_asked(
            state,
            table_id,
            &list,
            &rows,
            seen.as_ref(),
            impact.as_deref(),
        )
    })
    .await
}

/// [`table_remove_rows`] on the app state; a map of the world's command names the rows' ids. `seen`: [`shown_at`]
/// (the page's rows, whose places `rows` are).
#[cfg(test)]
pub(crate) fn remove_rows_seen(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    rows: &[usize],
    seen: Option<&Seen>,
) -> CommandResult<EditResult> {
    remove_rows_asked(state, table_id, list, rows, seen, None)
}

/// [`remove_rows_seen`]; `impact`: the token of the question about what names the rows' records
/// ([`crate::checks::guard`]), once it was answered.
pub(crate) fn remove_rows_asked(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    rows: &[usize],
    seen: Option<&Seen>,
    impact: Option<&str>,
) -> CommandResult<EditResult> {
    guarded_edit(
        state,
        table_id,
        Change::Remove { list, rows },
        impact,
        |doc| {
            rows_still(doc, seen, Named::Rows)?;
            // The window asks then what is to become of the numbers ([`crate::npc_numbers`]).
            if let Some(why) = doc.session.npc_gap(list, rows) {
                return Err(CommandError::new("npc_gap", why));
            }
            let value = doc.session.remove_rows(list, rows)?;
            Ok(EditResult {
                state: state_of(&doc.session),
                value,
                note: None,
            })
        },
    )
}

#[tauri::command]
pub async fn table_undo(
    app: AppHandle,
    table_id: u64,
    over: Option<String>,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| {
        undo_with(state, table_id, over.as_deref())
    })
    .await
}

#[cfg(test)]
pub(crate) fn undo(state: &AppState, table_id: u64) -> CommandResult<TableState> {
    undo_with(state, table_id, None)
}

/// [`table_undo`] on the app state. `over`: the token of the question the user said yes to ([`undo_group::step`]).
pub(crate) fn undo_with(
    state: &AppState,
    table_id: u64,
    over: Option<&str>,
) -> CommandResult<TableState> {
    if let Some(done) = undo_group::step(state, table_id, Way::Undo, over)? {
        return Ok(done);
    }
    with_doc(state, table_id, |doc| match &doc.older {
        // Undo takes a read-only document's unsaved edits back toward what is saved, and stops there.
        Some(why) if !doc.session.dirty() => Err(CommandError::new("invalid_input", why.clone())),
        // Tied since it was looked at: never half of it.
        _ if doc.session.undo_group().is_some() => Err(busy()),
        _ => {
            doc.session.undo()?;
            Ok(state_of(&doc.session))
        }
    })
}

fn busy() -> CommandError {
    CommandError::new("conflict", "the table is being changed: press it again")
}

#[tauri::command]
pub async fn table_redo(
    app: AppHandle,
    table_id: u64,
    over: Option<String>,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| {
        redo_with(state, table_id, over.as_deref())
    })
    .await
}

#[cfg(test)]
pub(crate) fn redo(state: &AppState, table_id: u64) -> CommandResult<TableState> {
    redo_with(state, table_id, None)
}

/// [`table_redo`] on the app state; `over` as in [`undo_with`].
pub(crate) fn redo_with(
    state: &AppState,
    table_id: u64,
    over: Option<&str>,
) -> CommandResult<TableState> {
    if let Some(done) = undo_group::step(state, table_id, Way::Redo, over)? {
        return Ok(done);
    }
    with_doc(state, table_id, |doc| match &doc.older {
        Some(why) => Err(CommandError::new("invalid_input", why.clone())),
        None if doc.session.redo_group().is_some() => Err(busy()),
        None => {
            doc.session.redo()?;
            Ok(state_of(&doc.session))
        }
    })
}

/// The most steps of each kind [`table_steps`] puts in words.
const MOST_STEPS_LISTED: usize = 1000;

/// The table's undo and redo steps in words, the newest first, for a history that lists them; at most `most` of each
/// (and never more than the studio lists).
#[tauri::command]
pub async fn table_steps(
    app: AppHandle,
    table_id: u64,
    most: usize,
) -> CommandResult<studio_formats::tables::session::StepsHeld> {
    crate::state::on_state(&app, move |state| steps(state, table_id, most)).await
}

/// [`table_steps`] on the app state.
pub(crate) fn steps(
    state: &AppState,
    table_id: u64,
    most: usize,
) -> CommandResult<studio_formats::tables::session::StepsHeld> {
    with_doc(state, table_id, |doc| {
        Ok(doc.session.steps_held(most.min(MOST_STEPS_LISTED)))
    })
}

/// A page of what changed in a table since its last save: every changed value, added row and removed row.
#[tauri::command]
pub async fn table_changes(
    app: AppHandle,
    table_id: u64,
    offset: usize,
    limit: usize,
) -> CommandResult<Changes> {
    crate::state::on_state(&app, move |state| changes(state, table_id, offset, limit)).await
}

/// [`table_changes`] on the app state. A map of the world is kept with every edit: nothing in it waits for a save.
pub(crate) fn changes(
    state: &AppState,
    table_id: u64,
    offset: usize,
    limit: usize,
) -> CommandResult<Changes> {
    let labels = labels_read(state, table_id)?;
    // Compared outside the lock on the open tables: a wide table of 50,000 rows takes about 0.3 s.
    let copy = with_doc(state, table_id, |doc| Ok(doc.session.for_changes()))?;
    Ok(copy.changes(offset, limit, &*labels)?)
}

/// The most lists of a row [`table_saved_row`] reads, and the most rows of each.
const SAVED_LISTS: usize = 8;
const SAVED_ROWS: usize = 2000;

/// Row `index` of the table's own list `list` as it was when the table was last saved, with the row's lists named in
/// `inside` (an item's record); none for a row added since, and where nothing says which row it was. It reads only.
#[tauri::command]
pub async fn table_saved_row(
    app: AppHandle,
    table_id: u64,
    list: Path,
    index: usize,
    inside: Vec<String>,
    most: usize,
) -> CommandResult<Option<SavedRow>> {
    crate::state::on_state(&app, move |state| {
        saved_row(state, table_id, &list, index, &inside, most)
    })
    .await
}

/// [`table_saved_row`] on the app state.
pub(crate) fn saved_row(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    index: usize,
    inside: &[String],
    most: usize,
) -> CommandResult<Option<SavedRow>> {
    if inside.len() > SAVED_LISTS {
        return Err(CommandError::new(
            "invalid_input",
            format!("at most {SAVED_LISTS} lists of a row are read"),
        ));
    }
    let labels = labels_read(state, table_id)?;
    // Taken back on a copy outside the lock on the open tables, as the list of changes is.
    let copy = with_doc(state, table_id, |doc| Ok(doc.session.for_changes()))?;
    Ok(copy.saved_views(list, index, inside, most.min(SAVED_ROWS), Some(&*labels))?)
}

/// Takes back one change of the list read at revision `seen`, or all of them with no `change`, as one undo step.
#[tauri::command]
pub async fn table_revert(
    app: AppHandle,
    table_id: u64,
    seen: u64,
    change: Option<(ChangeKind, Path)>,
) -> CommandResult<TableState> {
    crate::state::on_state(&app, move |state| revert(state, table_id, seen, change)).await
}

/// [`table_revert`] on the app state.
pub(crate) fn revert(
    state: &AppState,
    table_id: u64,
    seen: u64,
    change: Option<(ChangeKind, Path)>,
) -> CommandResult<TableState> {
    with_edit(state, table_id, |doc| {
        match change {
            Some((kind, path)) => doc.session.revert_change(seen, kind, &path)?,
            None => doc.session.revert_all(seen)?,
        }
        Ok(state_of(&doc.session))
    })
}

#[tauri::command]
pub async fn table_validate(app: AppHandle, table_id: u64) -> CommandResult<Vec<Issue>> {
    crate::state::on_state(&app, move |state| validate(state, table_id)).await
}

/// What is wrong with table `id`; a server map and a server data file are also checked by the server's rules.
pub(crate) fn validate(state: &AppState, id: u64) -> CommandResult<Vec<Issue>> {
    let (mut issues, map) = with_doc(state, id, |doc| {
        let file = doc.file.as_ref();
        let file = file.filter(|f| matches!(f.format, FileFormat::ServerMap));
        let map = file
            .map(|f| map_of(&doc.session.doc, f.map_base(&doc.session)).map(|m| (f.clone(), m)));
        Ok((doc.session.validate(), map.transpose()?))
    })?;
    if let Some((file, now)) = map {
        issues.extend(check::issues(&file.data.opened, &now)?.0);
    }
    issues.extend(crate::legacy::monster_ex::missing(state, id)?);
    Ok(issues)
}

/// Validates the table, writes it in its own file format, checks that it reads back to the edited values, and puts it in
/// its client's change list.
#[tauri::command]
pub async fn table_stage(app: AppHandle, table_id: u64) -> CommandResult<StageResult> {
    crate::state::on_state(&app, move |state| stage(state, table_id)).await
}

/// [`table_stage`] on the app state.
pub(crate) fn stage(state: &AppState, table_id: u64) -> CommandResult<StageResult> {
    if let Some(staged) = crate::legacy::client_map::stage(state, table_id)? {
        return Ok(staged);
    }
    if let Some(staged) = crate::legacy::tables::stage(state, table_id)? {
        return Ok(staged);
    }
    if let Some(staged) = crate::legacy::changes_table::stage(state, table_id)? {
        return Ok(staged);
    }
    with_doc(state, table_id, |doc| {
        Err(CommandError::new(
            "invalid_input",
            match &doc.older {
                Some(why) => why.clone(),
                None => {
                    "this table is a file on disk: it is saved there, not in a client".to_owned()
                }
            },
        ))
    })
}

/// Changes picked out of a table's list of them, read at revision `seen`: a save takes these and leaves the others
/// unsaved.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Only {
    pub seen: u64,
    pub keep: Vec<(ChangeKind, Path)>,
}

/// [`table_stage`] of the changes `only` names. The others stay in the table, unsaved.
#[tauri::command]
pub async fn table_stage_only(
    app: AppHandle,
    table_id: u64,
    only: Only,
) -> CommandResult<StageResult> {
    crate::state::on_state(&app, move |state| stage_only(state, table_id, &only)).await
}

/// [`table_stage_only`] on the app state: the others are taken back as one step, the table is staged as it always is,
/// and Undo of that step gives them back, whether the stage was refused or not.
pub(crate) fn stage_only(
    state: &AppState,
    table_id: u64,
    only: &Only,
) -> CommandResult<StageResult> {
    match stage_picked(state, table_id, only)? {
        (staged, None) => Ok(staged),
        (_, Some(left)) => Err(CommandError::new(
            left.code,
            format!(
                "{}. The picked changes are in the client's change list",
                left.message
            ),
        )),
    }
}

/// What a test does to a table between its stage and the giving back of the changes that were not picked.
#[cfg(test)]
type AfterStage = Box<dyn FnOnce(&AppState, u64)>;
#[cfg(test)]
thread_local! {
    pub(crate) static AFTER_STAGE: std::cell::RefCell<Option<AfterStage>> = const { std::cell::RefCell::new(None) };
}

/// [`stage_only`], with a stage that was made told apart from one that was not: `Ok` with `Some(why)` says the picked
/// changes are in the change list, and that the others could not be given back to the table (it was edited while
/// they were saved). Whoever saves more after the stage must not go on then, and says what was written.
pub(crate) fn stage_picked(
    state: &AppState,
    table_id: u64,
    only: &Only,
) -> CommandResult<(StageResult, Option<CommandError>)> {
    let taken = with_edit(state, table_id, |doc| {
        let some = doc.session.revert_but(only.seen, &only.keep)?;
        Ok(some.then(|| doc.session.revision()))
    })?;
    // The journal is told that the save of this revision is of some changes: a studio that stops before the Undo
    // below then gives the others back when the table is opened again.
    if let Some(revision) = taken {
        state.journals.some_next(table_id, revision);
    }
    let staged = stage(state, table_id);
    let Some(revision) = taken else {
        return staged.map(|staged| (staged, None));
    };
    #[cfg(test)]
    if let Some(then) = AFTER_STAGE.with(|a| a.borrow_mut().take()) {
        then(state, table_id);
    }
    let now = with_edit(state, table_id, |doc| {
        if doc.session.revision() != revision {
            return Err(CommandError::new(
                ROWS_MOVED,
                "the table was edited while its picked changes were saved, so the changes that were not picked are still \
                 taken back in it: Undo gives them back",
            ));
        }
        doc.session.undo()?;
        Ok(state_of(&doc.session))
    });
    match (staged, now) {
        (Ok(mut staged), Ok(now)) => {
            staged.state = now;
            Ok((staged, None))
        }
        (Ok(staged), Err(why)) => Ok((staged, Some(why))),
        (Err(why), Ok(_)) => Err(why),
        (Err(why), Err(left)) => Err(CommandError::new(
            why.code,
            format!("{}. Also, {}", why.message, left.message),
        )),
    }
}

/// `if_saved`: a document an editor only borrowed (nactDoc.ts) is given back, and kept while it holds unsaved work.
///
/// On the main thread, so it is done before a command sent after it starts: a `table_open` of the same entry
/// never finds the document this close removes.
#[tauri::command]
pub fn table_close(
    state: State<'_, AppState>,
    table_id: u64,
    if_saved: Option<bool>,
) -> CommandResult<()> {
    close_table(&state, table_id, if_saved == Some(true))
}

/// [`table_close`]: with `if_saved`, the check and the close of a document that is no map of the world happen under one
/// lock of the tables, so unsaved work that arrives meanwhile is never closed away.
pub(crate) fn close_table(state: &AppState, table_id: u64, if_saved: bool) -> CommandResult<()> {
    if if_saved {
        let mut tables = state.tables();
        match tables.get(&table_id) {
            Some(doc) if doc.session.dirty() => return Ok(()),
            Some(_) => {
                state.journals.tell_whole_late(&mut tables);
                tables.remove(&table_id);
                state.journals.close(table_id);
                super::compare::stop(state, table_id);
                return Ok(());
            }
            None => {}
        }
    }
    {
        let mut tables = state.tables();
        state.journals.tell_whole_late(&mut tables);
        tables.remove(&table_id);
    }
    state.journals.close(table_id);
    super::compare::stop(state, table_id);
    Ok(())
}

/// Exports rows of a list as CSV or TSV: the rows at `spans` of the view (or all the rows the grid shows for the same
/// filter and sort, labels included in the filter), the columns in `columns` (display order; empty: all). Returns the
/// rows written.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_export(
    app: AppHandle,
    table_id: u64,
    list: Path,
    filter: String,
    sort: Vec<SortKey>,
    file: PathBuf,
    columns: Vec<usize>,
    spans: Option<Vec<Span>>,
    format: TableFormat,
    names: Option<String>,
) -> CommandResult<usize> {
    crate::state::on_state(&app, move |state| {
        crate::project::refuse_export_into(state, &file, "The export file")?;
        let (text, rows) = export_labelled(
            state,
            table_id,
            &list,
            &filter,
            &sort_refs(&sort),
            &columns,
            spans.as_deref(),
            format,
            names.as_deref(),
        )?;
        write_export(&text, &file, format)?;
        tracing::info!("exported {rows} rows to {}", file.display());
        Ok(rows)
    })
    .await
}

/// Writes an export beside `file` and renames it over it. CSV starts with a UTF-8 BOM (Excel reads the file as UTF-8
/// only with one); TSV never does.
fn write_export(text: &str, file: &std::path::Path, format: TableFormat) -> CommandResult<()> {
    let bom: &[u8] = match format {
        TableFormat::Csv => b"\xEF\xBB\xBF",
        TableFormat::Tsv => b"",
    };
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".partial");
    let tmp = PathBuf::from(tmp);
    // Written beside the target and renamed over it; the temporary file never outlives a failure.
    if let Err(e) = std::fs::write(&tmp, [bom, text.as_bytes()].concat()) {
        let _ = std::fs::remove_file(&tmp);
        return Err(crate::file_io::io_error(&tmp.display().to_string(), &e));
    }
    if let Err(e) = studio_formats::share::replace(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(crate::file_io::io_error(&file.display().to_string(), &e));
    }
    Ok(())
}

/// Larger import files are refused before they are read.
const MAX_IMPORT: u64 = 64 * 1024 * 1024;

/// How a CSV or TSV file is read; a language file has no choices.
pub(crate) struct ImportChoices {
    pub format: Option<TableFormat>,
    pub header: Option<bool>,
    pub mapping: Option<Vec<Option<String>>>,
    /// Lines whose key the table does not have become new rows.
    pub add: bool,
}

enum ImportFile {
    Rows(String, TableFormat),
    /// An Episode 8 language file: its name and its bytes.
    Texts(String, Vec<u8>),
}

/// An import file: an `.SData` is a language file. Any other is text (UTF-8 only, [`utf8_text`]) in `format`, else CSV
/// for a `.csv` file and TSV for the rest.
fn read_import(file: &std::path::Path, format: Option<TableFormat>) -> CommandResult<ImportFile> {
    let io = |e: std::io::Error| crate::file_io::io_error(&file.display().to_string(), &e);
    if std::fs::metadata(file).map_err(io)?.len() > MAX_IMPORT {
        return Err(CommandError::new(
            "invalid_input",
            format!("{} is larger than 64 MiB", file.display()),
        ));
    }
    let bytes = std::fs::read(file).map_err(io)?;
    let is = |ext: &str| {
        file.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    };
    if is("sdata") {
        return Ok(ImportFile::Texts(name_of(file), bytes));
    }
    let text = utf8_text(&bytes)
        .map_err(|why| CommandError::new("invalid_input", format!("{}: {why}", file.display())))?;
    let format = format.unwrap_or(if is("csv") {
        TableFormat::Csv
    } else {
        TableFormat::Tsv
    });
    Ok(ImportFile::Rows(text.to_owned(), format))
}

/// The code page somebody chose for the language file `file` on the disk, whose bytes are `bytes`: the one chosen for
/// it by hand, while it has the bytes it had then, else the project's. `None` when nobody chose one: its own texts
/// are asked then, as when it is opened ([`crate::legacy::route::page_of`]).
fn told_page(state: &AppState, file: &std::path::Path, bytes: &[u8]) -> Option<CodePage> {
    use crate::legacy::route::{file_pages, page_of};
    let by_hand = file_pages::chosen(state, &file_pages::kept_as(file))
        .filter(|(_, stamps)| stamps.contains(&file_pages::stamp(bytes)))
        .map(|(page, _)| page);
    by_hand.or_else(|| {
        // `told` is true when nobody chose the page, and a table's own texts may still tell it.
        let now = page_of::of_file(state);
        (!now.from.told()).then_some(now.page)
    })
}

/// The page told for an import file ([`told_page`]); a file of rows is text already, and has none.
fn told_of(state: &AppState, file: &std::path::Path, read: &ImportFile) -> Option<CodePage> {
    match read {
        ImportFile::Texts(_, bytes) => told_page(state, file, bytes),
        ImportFile::Rows(..) => None,
    }
}

/// What importing `file` into the list would change ([`Session::import_plan`], [`Session::texts_plan_in`]); changes
/// nothing. A language file is read in the page chosen for it, else in what its texts tell; the plan says which
/// page, and whether it is a guess (`code_page`, `page_unsure`): it is one too while the choices kept for table files
/// do not read, as when the file is opened, for one of them may be this file's.
pub(crate) fn import_plan(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    file: &std::path::Path,
    choices: &ImportChoices,
) -> CommandResult<ImportPlan> {
    let read = read_import(file, choices.format)?;
    let told = told_of(state, file, &read);
    let unread = {
        use crate::legacy::route::file_pages;
        file_pages::unread(state, &file_pages::kept_as(file))
    };
    let (header, mapping) = (choices.header, choices.mapping.as_deref());
    with_doc(state, table_id, |doc| {
        let (name, bytes) = match &read {
            ImportFile::Rows(text, format) => {
                let session = &mut doc.session;
                if !choices.add {
                    return Ok(session.import_plan(list, text, *format, header, mapping)?);
                }
                let plan = session.import_plan_adding(list, text, *format, header, mapping)?;
                return Ok(plan);
            }
            ImportFile::Texts(name, bytes) => (name, bytes),
        };
        let mut plan = doc.session.texts_plan_in(list, name, bytes, told)?;
        plan.page_unsure |= unread;
        // The save would refuse the names, and every later edit with them.
        match &doc.file {
            Some(f) if matches!(f.format, FileFormat::Ep8(_)) && f.texts.is_none() => {
                Err(CommandError::new(
                    "invalid_input",
                    format!(
                        "{} was opened without a text file, so it cannot hold names. Put it and {name} in a folder of \
                         their own and open {name}",
                        doc.title
                    ),
                ))
            }
            _ => Ok(plan),
        }
    })
}

/// Imports `file` as [`import_plan`] planned it.
pub(crate) fn import(
    state: &AppState,
    table_id: u64,
    list: &[Step],
    file: &std::path::Path,
    choices: &ImportChoices,
    token: &str,
) -> CommandResult<EditResult> {
    let read = read_import(file, choices.format)?;
    let told = told_of(state, file, &read);
    let (header, mapping) = (choices.header, choices.mapping.as_deref());
    with_edit(state, table_id, |doc| {
        let value = match &read {
            ImportFile::Rows(text, format) if choices.add => doc
                .session
                .import_previewed_adding(list, text, *format, header, mapping, token),
            ImportFile::Rows(text, format) => doc
                .session
                .import_previewed(list, text, *format, header, mapping, token),
            ImportFile::Texts(name, bytes) => {
                (doc.session).texts_previewed_in(list, name, bytes, told, token)
            }
        }?;
        tracing::info!("imported {value} changed cells from {}", file.display());
        Ok(EditResult {
            state: state_of(&doc.session),
            value,
            note: None,
        })
    })
}

/// [`import_plan`], for the Import dialog.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_import_plan(
    app: AppHandle,
    table_id: u64,
    list: Path,
    file: PathBuf,
    format: Option<TableFormat>,
    header: Option<bool>,
    mapping: Option<Vec<Option<String>>>,
    add: bool,
) -> CommandResult<ImportPlan> {
    crate::state::on_state(&app, move |state| {
        let choices = ImportChoices {
            format,
            header,
            mapping,
            add,
        };
        import_plan(state, table_id, &list, &file, &choices)
    })
    .await
}

/// Imports `file` into the list as [`table_import_plan`] planned it: all or nothing, one undo step; refused unless
/// `token` (the plan's) still names the table's revision and the file's content. `value` is the number of cells changed.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn table_import(
    app: AppHandle,
    table_id: u64,
    list: Path,
    file: PathBuf,
    format: Option<TableFormat>,
    header: Option<bool>,
    mapping: Option<Vec<Option<String>>>,
    add: bool,
    token: String,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        let choices = ImportChoices {
            format,
            header,
            mapping,
            add,
        };
        import(state, table_id, &list, &file, &choices, &token)
    })
    .await
}

/// Sets the code page of `[ubyte]` text for this project and every open table but those with edits typed in their own.
#[tauri::command]
pub async fn table_set_code_page(app: AppHandle, label: String) -> CommandResult<ProjectPage> {
    crate::state::on_state(&app, move |state| set_code_page(state, &label)).await
}

/// [`table_set_code_page`] on the app state.
pub(crate) fn set_code_page(state: &AppState, label: &str) -> CommandResult<ProjectPage> {
    let page = CodePage::from_label(label)?;
    {
        let mut guard = state
            .project
            .write()
            .map_err(|_| CommandError::new("internal", "project lock poisoned"))?;
        if let Some(project) = guard.as_mut() {
            // The open project takes the page once its file has it: a save that fails changes nothing.
            let mut changed = project.clone();
            changed.manifest.text_code_page = Some(page.label().to_owned());
            changed.manifest.modified_ms = crate::project::now_ms();
            changed.save()?;
            *project = changed;
        }
    }
    Ok(set_project_page(state, page))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn csv_export_files_start_with_a_utf8_bom_and_tsv_files_do_not() {
        let dir = std::env::temp_dir().join(format!("studio-export-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_export("#,name\r\n0,é\r\n", &dir.join("a.csv"), TableFormat::Csv).unwrap();
        write_export("#\tname\r\n0\té\r\n", &dir.join("a.tsv"), TableFormat::Tsv).unwrap();
        assert_eq!(
            &std::fs::read(dir.join("a.csv")).unwrap()[..3],
            b"\xEF\xBB\xBF"
        );
        assert_ne!(
            &std::fs::read(dir.join("a.tsv")).unwrap()[..3],
            b"\xEF\xBB\xBF"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
#[path = "tables_speed_tests.rs"]
mod speed_tests;

#[cfg(test)]
#[path = "tables_seen_tests.rs"]
mod seen_tests;
