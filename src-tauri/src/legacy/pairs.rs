//! An old client's table and the linked old server's copy of it, side by side. Step one
//! measured which pairs hold the same values: `NpcQuest.SData` (the
//! server's is Episode 6's) and `KillStatus.SData` (Episodes 4 to 6 byte for byte); `SetItem.SData` with `SetItem.ini`
//! and `GuildHouse.SData` with `GuildHouse.ini` are not paired. Both files open through the built-in layout, each in
//! its own form; differing layouts, or rows that are not the same rows, are refused. A value is typed into one side
//! or both, or one side's value (a cell or a whole row) is used for the other as the table holds it, never retyped.
//! A save writes both or neither: the server's file first, through a temporary file and a rename once its old bytes
//! are kept in the client's place; then the client's, as one Replace in its change list (one Undo; an
//! extracted folder's list too). When the list refuses it, the server's kept bytes are put back. Pair saves never run
//! two at once, nor beside a table file's save, a write of the server's folder or a change to the client's list.
//! A server map of the linked folder finds its ground in that folder's client ([`map_client`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use studio_formats::archive::ClientArchive;
use studio_formats::sdata::file::{self as sdata_file, SDataFormat};
use studio_formats::tables::legacy_layout::{self, LAYOUT};
use studio_formats::tables::path::{At, resolve};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{CellView, GridView, Session, Step};
use tauri::AppHandle;

use super::changes::{self, ClientChanges, refuse};
use super::pairs_edits::{Edit, EditView, Put, put_raw, replay, set_both};
use super::pairs_values::{Found, differences, rows_in, rows_of, same_at, same_layout, take};
use super::route::{self, Form};
use super::{server, setup};
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::state::on_state;
use crate::state::{AppState, OpenArchive};

/// How many differences are listed; the rest are counted.
pub(super) const LISTED: usize = 500;

/// The pairs Step one found the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PairKind {
    NpcQuest,
    KillStatus,
}

impl PairKind {
    /// The client's file, below Data.
    fn client(self) -> &'static str {
        match self {
            Self::NpcQuest => r"Npc\NpcQuest.SData",
            Self::KillStatus => r"Character\KillStatus.SData",
        }
    }

    /// The server's file, at the top of its Data folder.
    fn server(self) -> &'static str {
        match self {
            Self::NpcQuest => "NpcQuest.SData",
            Self::KillStatus => "KillStatus.SData",
        }
    }
}

/// Which side a value is typed into or taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Client,
    Server,
    Both,
}

/// A value that is not the same on both sides: the list it is in (its path), its row there, its column.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub list: Vec<Step>,
    /// `None` for a field of a record (the root's own fields).
    pub row: Option<usize>,
    /// The field; `value` for a text of a list of texts, empty for a whole record of a list of records.
    pub column: String,
    /// Where, in words: `quests 12 › results 0 › experience`.
    pub at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairState {
    /// Edits that are not saved, on either side.
    pub dirty: bool,
    /// The first [`LISTED`] differences, in file order.
    pub differences: Vec<Difference>,
    /// Every difference.
    pub all: usize,
    /// The pair's edits not saved yet, in order.
    pub edits: Vec<EditView>,
    /// Why the pair cannot be saved as it is: a file changed elsewhere, or the table was given another code page. The
    /// edits wait to be applied to the files as they are now, or dropped.
    pub stale: Option<String>,
    /// The edits the last apply could not apply, in words.
    pub left: Vec<String>,
    /// The code page both files' texts are read in, and written in.
    pub code_page: String,
    /// Whether that page is a guess, so the texts may be shown wrong.
    pub page_unsure: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairOpened {
    pub pair: u64,
    pub kind: PairKind,
    /// The client's file, as its tree names it.
    pub client: String,
    /// The server's file, as its folder names it.
    pub server: String,
    pub state: PairState,
}

/// A page of a list on both sides: the client's grid, and the server's cells and which are the same, row by row.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairGrid {
    pub grid: GridView,
    pub server: Vec<Vec<CellView>>,
    pub same: Vec<Vec<bool>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairSaved {
    pub message: String,
    /// The server's file as it was, kept in the client's place.
    pub kept: Option<PathBuf>,
    /// The client's change list, when the save added to it.
    pub changes: Option<ClientChanges>,
}

/// The client a server map's ground comes from.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapClient {
    /// The map lies in an old server's Data folder linked to a client: its ground is never the open project's.
    pub linked: bool,
    /// That client, when it is open.
    pub client: Option<u64>,
}

/// An open pair: each side's file as opened or last saved, the form it is written in, and its edits.
pub(super) struct Pair {
    id: u64,
    /// The state that opened it (tests open several).
    owner: usize,
    kind: PairKind,
    pub(super) client_id: u64,
    canonical: PathBuf,
    /// The client's file: its path in the index, found again by it at the save.
    pub(super) path: Vec<u8>,
    pub(super) shown: String,
    pub(super) client_was: Vec<u8>,
    pub(super) form: Form,
    pub(super) client: Session,
    pub(super) root: PathBuf,
    pub(super) file: PathBuf,
    pub(super) name: String,
    pub(super) server_was: Vec<u8>,
    pub(super) format: SDataFormat,
    pub(super) server: Session,
    /// The edits not saved yet, in order.
    pub(super) edits: Vec<Edit>,
    /// Why it cannot be saved as it is ([`PairState::stale`]).
    pub(super) stale: Option<String>,
    /// The edits the last apply could not apply, in words.
    pub(super) left: Vec<String>,
    /// The page both files were read in, and whether it is a guess.
    page: CodePage,
    page_unsure: bool,
}

/// The open pairs. Every call on them takes this lock first, so two saves never run at once.
static PAIRS: Mutex<Vec<Pair>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

// A failure of the change list's commit, for the tests: the second write of a save.
#[cfg(test)]
thread_local! {
    pub(super) static FAIL_LIST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The state a pair belongs to (tests open several), by an allocation it holds: the same when the state moves.
fn owner_of(state: &AppState) -> usize {
    std::sync::Arc::as_ptr(&state.client_runs) as usize
}

fn pairs() -> MutexGuard<'static, Vec<Pair>> {
    PAIRS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with_pair<T>(id: u64, f: impl FnOnce(&mut Pair) -> CommandResult<T>) -> CommandResult<T> {
    let mut all = pairs();
    let pair = (all.iter_mut().find(|p| p.id == id))
        .ok_or_else(|| CommandError::not_found(format!("the paired tables {id} are not open")))?;
    f(pair)
}

fn io(path: &Path, e: std::io::Error) -> CommandError {
    CommandError::new("io", format!("{}: {e}", crate::file_io::shown(path)))
}

/// Opens the pair `kind` of the client open as `id`, or gives the one open already with its edits. When the client's
/// table was given another code page since, one without edits is read again in it, and one with edits says that it must
/// be ([`PairState::stale`]).
pub(crate) fn open(state: &AppState, id: u64, kind: PairKind) -> CommandResult<PairOpened> {
    let archive = state.archive(id)?;
    let owner = owner_of(state);
    let mut all = pairs();
    // A client closed since: its pairs go.
    all.retain(|p| p.owner != owner || state.archive(p.client_id).is_ok());
    let same = |p: &&mut Pair| {
        (p.owner, p.client_id, p.kind) == (owner, id, kind) && p.canonical == archive.canonical
    };
    if let Some(pair) = all.iter_mut().find(same) {
        // A page that cannot be asked just now is asked again at the save, which refuses then.
        match pair.page_moved(state) {
            Ok(Some(_)) if pair.edits.is_empty() && !pair.state().dirty => {
                let mut fresh = read(state, id, &archive, kind)?;
                fresh.id = pair.id;
                *pair = fresh;
            }
            Ok(Some(why)) => pair.stale = Some(format!("{why} Your edits stay here.")),
            Ok(None) => {}
            Err(e) => tracing::warn!("an open pair's code page was not asked: {}", e.message),
        }
        return Ok(pair.opened());
    }
    let pair = read(state, id, &archive, kind)?;
    let opened = pair.opened();
    all.push(pair);
    Ok(opened)
}

/// Reads both files again: `keep`, with the pair's edits applied to them where their row is still that row
/// and their column still there; the others are named. Refused (the pair as it was) when the files no longer pair.
pub(crate) fn renew(state: &AppState, id: u64, keep: bool) -> CommandResult<PairState> {
    with_pair(id, |pair| {
        let archive = state.archive(pair.client_id)?;
        let mut fresh = read(state, pair.client_id, &archive, pair.kind)?;
        let edits = match keep {
            true => std::mem::take(&mut pair.edits),
            false => Vec::new(),
        };
        // A value used from the other side is text as the tables showed it in the page of then. Read in another
        // page now, the tables would take it as other bytes: it is held back and named, to be used again.
        let moved = fresh.page != pair.page;
        let (held, edits): (Vec<_>, Vec<_>) =
            (edits.into_iter()).partition(|edit| moved && edit.text_as_read());
        let (edits, mut left) = replay(&mut fresh.client, &mut fresh.server, edits);
        left.extend(held.iter().map(|edit| {
            format!(
                "{}: it was read in the code page {} and the tables are read in {} now. Use it again",
                edit.words(),
                pair.page.label(),
                fresh.page.label()
            )
        }));
        (fresh.id, fresh.edits, fresh.left) = (pair.id, edits, left);
        *pair = fresh;
        Ok(pair.state())
    })
}

/// Forgets the pair `id` and its edits.
pub(crate) fn close(id: u64) {
    pairs().retain(|p| p.id != id);
}

/// The entry of `name` (below Data) in `pack`, in any case, with Episode 8's leading `data\` or without, not a copy
/// the game does not read (as [`super::client_map::world_file`]).
fn client_entry(pack: &ClientArchive, name: &str) -> Option<usize> {
    let is = |path: String| {
        let data = path
            .get(..5)
            .is_some_and(|h| h.eq_ignore_ascii_case(r"data\"));
        path[if data { 5 } else { 0 }..].eq_ignore_ascii_case(name)
    };
    (0..pack.entries().len()).find(|&i| !pack.is_shadowed(i) && is(pack.display_name(i)))
}

/// The client's file of the pair `kind` in `pack`, when it has one.
pub(super) fn entry_of(pack: &ClientArchive, kind: PairKind) -> Option<usize> {
    client_entry(pack, kind.client())
}

pub(super) fn read(
    state: &AppState,
    id: u64,
    archive: &OpenArchive,
    kind: PairKind,
) -> CommandResult<Pair> {
    let entry = client_entry(&archive.pack, kind.client()).ok_or_else(|| {
        refuse(format!(
            "This client has no {}: there is nothing to pair.",
            kind.client()
        ))
    })?;
    let index = archive.pack.client().index();
    let path = (index.files().get(entry).map(|(p, _)| p.clone()))
        .ok_or_else(|| CommandError::not_found(format!("entry {entry}")))?;
    let shown = changes::shown(index, &path);
    let folder = setup::setup_of(state, id)?.server.ok_or_else(|| {
        refuse("No server folder is linked to this client: choose the old server's Data folder under the Server root")
    })?;
    let at = std::fs::canonicalize(&folder.path).map_err(|e| io(&folder.path, e))?;
    let (root, file, name) = server::file_of(
        state,
        id,
        &studio_formats::disk::below(&at, kind.server()).to_string_lossy(),
    )?;
    // Both sides in the page the client's table opens in, one chosen for it by hand first: what the table editor
    // shows of this file, the pair shows too, and a text typed here is written in that page on both sides. A page that
    // cannot be told refuses the pair: its texts would else be typed in another one, and nothing would say so.
    let (page, told) = route::page_of::opens_in(state, id, entry)?;
    let store = legacy_layout::store()?;
    let client_was = route::bytes_now(state, id, entry)?;
    let now = |at: usize| route::bytes_now(state, id, at);
    let (table, form) = route::open_table(&archive.pack, entry, &client_was, &store, page, &now)?;
    let form = own_form(form, &shown)?;
    let client = Session::open(&table, &store, page)?;
    let server_was = std::fs::read(&file).map_err(|e| io(&file, e))?;
    let (table, format) = sdata_file::open(&name, &server_was, LAYOUT, &store, page)
        .map_err(|e| refuse(format!("The server's {name} does not open: {e}")))?;
    if format.old.is_some() {
        return Err(refuse(format!(
            "The server's {name} is in Episode 4's or 5's form, which {shown} is not: they are not laid out the \
             same, so they are not paired."
        )));
    }
    let server = Session::open(&table, &store, page)?;
    same_layout(&client, &server).map_err(|why| {
        refuse(format!(
            "{shown} and the server's {name} are not paired: {why}. Only two files laid out the same, with the same \
             rows, are shown side by side."
        ))
    })?;
    Ok(Pair {
        id: NEXT.fetch_add(1, Ordering::Relaxed),
        owner: owner_of(state),
        kind,
        client_id: id,
        canonical: archive.canonical.clone(),
        path,
        shown,
        client_was,
        form,
        client,
        root,
        file,
        name,
        server_was,
        format,
        server,
        edits: Vec::new(),
        stale: None,
        left: Vec::new(),
        page,
        page_unsure: told.unsure,
    })
}

/// The client's form, refused unless it is one file the server's form can stand beside.
pub(super) fn own_form(form: Form, shown: &str) -> CommandResult<Form> {
    match form {
        Form::SData(f) if f.old.is_some() => Err(refuse(format!(
            "{shown} is in Episode 4's or 5's form, which the server's file is not: they are not laid out the same, \
             so they are not paired."
        ))),
        Form::SData(_) | Form::Ep8(_) => Ok(form),
        Form::Paired(_) => Err(refuse(format!(
            "{shown} keeps its texts in a second file beside it, as Episode 8 does, and the server's file keeps them \
             in itself: they are not laid out the same, so they are not paired."
        ))),
        Form::Raw | Form::Damaged => Err(refuse(format!(
            "{shown} is not read as one table here, so it is not paired."
        ))),
    }
}

impl Pair {
    fn state(&self) -> PairState {
        let (x, y) = (&self.client.doc, &self.server.doc);
        let mut found = Found {
            listed: Vec::new(),
            all: 0,
        };
        differences(&x.schema, &x.root, &y.root, &mut Vec::new(), &mut found);
        PairState {
            dirty: self.client.dirty() || self.server.dirty(),
            differences: found.listed,
            all: found.all,
            edits: self.edits.iter().map(Edit::view).collect(),
            stale: self.stale.clone(),
            left: self.left.clone(),
            code_page: self.page.label().to_owned(),
            page_unsure: self.page_unsure,
        }
    }

    /// Why the pair must be read again: the client's table opens in another code page now than the pair was read in.
    /// `None` when it opens in the same one, and when the client's file is another now, which the save says itself.
    fn page_moved(&mut self, state: &AppState) -> CommandResult<Option<String>> {
        let archive = state.archive(self.client_id)?;
        let Some(entry) = entry_of(&archive.pack, self.kind) else {
            return Ok(None);
        };
        if route::bytes_now(state, self.client_id, entry)? != self.client_was {
            return Ok(None);
        }
        let (page, told) = route::page_of::opens_in(state, self.client_id, entry)?;
        if page == self.page {
            self.page_unsure = told.unsure;
            return Ok(None);
        }
        Ok(Some(format!(
            "The code page of {} is {} now, and these tables were read in {}: they must be read again.",
            self.shown,
            page.label(),
            self.page.label()
        )))
    }

    fn opened(&self) -> PairOpened {
        PairOpened {
            pair: self.id,
            kind: self.kind,
            client: self.shown.clone(),
            server: self.name.clone(),
            state: self.state(),
        }
    }
}

/// Rows `offset..offset + limit` of the list or record at `path`, on both sides; `differing`: only a list's rows
/// that are not the same on both.
pub(crate) fn view(
    id: u64,
    path: &[Step],
    offset: usize,
    limit: usize,
    differing: bool,
) -> CommandResult<PairGrid> {
    with_pair(id, |pair| {
        let (client, server) = (&pair.client, &pair.server);
        let doc = &client.doc;
        let rows = match resolve(&doc.schema, &doc.root, path) {
            Ok(At::Slot(t, i)) => t.fields[i].as_ref().and_then(|v| rows_in(&doc.schema, v)),
            Ok(At::Vector(v)) => rows_of(&doc.schema, v),
            _ => None,
        };
        let (grid, theirs) = match (differing, rows) {
            (true, Some(count)) => {
                let other: Vec<usize> = (0..count)
                    .filter(|&n| {
                        let mut at = path.to_vec();
                        at.push(Step::Index(n));
                        !same_at(&client.doc, &server.doc, &at)
                    })
                    .collect();
                let page = other.iter().skip(offset).take(limit);
                let one =
                    |s: &Session, n: usize| s.view(path, n, 1, "", None, None).map(|g| g.rows);
                let (mut mine, mut yours) = (Vec::new(), Vec::new());
                for &n in page {
                    mine.extend(one(client, n)?);
                    yours.extend(one(server, n)?);
                }
                let mut grid = client.view(path, 0, 0, "", None, None)?;
                (grid.rows, grid.matched) = (mine, other.len());
                (grid, yours)
            }
            _ => {
                let theirs = server.view(path, offset, limit, "", None, None)?.rows;
                (client.view(path, offset, limit, "", None, None)?, theirs)
            }
        };
        let mut same = Vec::new();
        for row in &grid.rows {
            let cells = (grid.columns.iter()).map(|c| {
                let mut at = path.to_vec();
                at.push(row.step.clone());
                at.extend(c.step.clone());
                same_at(&client.doc, &server.doc, &at)
            });
            same.push(cells.collect());
        }
        let server = theirs.into_iter().map(|r| r.cells).collect();
        Ok(PairGrid { grid, server, same })
    })
}

/// Types `text` at `path` into one side or both: both or neither.
pub(crate) fn set(id: u64, side: Side, path: &[Step], text: &str) -> CommandResult<PairState> {
    with_pair(id, |pair| {
        match side {
            Side::Client => pair.client.set(path, text)?,
            Side::Server => pair.server.set(path, text)?,
            Side::Both => set_both(&mut pair.client, &mut pair.server, path, text)?,
        }
        let doc = if side == Side::Server {
            &pair.server
        } else {
            &pair.client
        };
        let edit = Edit::new(doc, side, path, Put::Typed(text.to_owned()));
        pair.edits.push(edit);
        Ok(pair.state())
    })
}

/// Uses `from`'s value at `path` (a cell, or a whole row) for the other side, as the table holds it.
pub(crate) fn use_value(id: u64, from: Side, path: &[Step]) -> CommandResult<PairState> {
    with_pair(id, |pair| {
        let (source, target, side) = match from {
            Side::Client => (&pair.client, &mut pair.server, Side::Server),
            Side::Server => (&pair.server, &mut pair.client, Side::Client),
            Side::Both => {
                return Err(refuse(
                    "A value is used from one side, the client's or the server's",
                ));
            }
        };
        let doc = &source.doc;
        let raw = take(resolve(&doc.schema, &doc.root, path)?)
            .ok_or_else(|| refuse("That value cannot be taken: nothing was changed."))?;
        if put_raw(target, path, raw.clone())? {
            let edit = Edit::new(target, side, path, Put::Used(raw));
            pair.edits.push(edit);
        }
        Ok(pair.state())
    })
}

/// Saves the pair `id`: both files, or neither. Refused when the client's table was given another code page since the
/// pair was read: its texts would be written in the page of before.
pub(crate) fn save(state: &AppState, id: u64) -> CommandResult<PairSaved> {
    with_pair(id, |pair| match pair.page_moved(state)? {
        Some(why) => Err(super::pairs_save::stale(pair, "invalid_input", why)),
        None => super::pairs_save::save_pair(state, pair),
    })
}

/// The client the ground of the server map open as `table_id` comes from: the client linked to the old server's Data
/// folder the map lies in, when it is open (a legacy map's ground is never the open project's).
pub(crate) fn map_client(state: &AppState, table_id: u64) -> CommandResult<MapClient> {
    let file = with_doc(state, table_id, |doc| {
        Ok(doc.file.as_ref().map(|f| f.data.path.clone()))
    })?;
    let Some(file) = file.filter(|f| server::holds(state, f)) else {
        return Ok(MapClient {
            linked: false,
            client: None,
        });
    };
    let mut clients: Vec<u64> = (state.archives.read())
        .map(|a| a.keys().copied().collect())
        .unwrap_or_default();
    clients.sort_unstable();
    let path = file.to_string_lossy();
    let client = clients
        .into_iter()
        .find(|&id| server::file_of(state, id, &path).is_ok());
    Ok(MapClient {
        linked: true,
        client,
    })
}

#[tauri::command]
pub async fn legacy_pair_open(
    app: AppHandle,
    id: u64,
    kind: PairKind,
) -> CommandResult<PairOpened> {
    on_state(&app, move |state| open(state, id, kind)).await
}

#[tauri::command]
pub async fn legacy_pair_view(
    app: AppHandle,
    pair: u64,
    path: Vec<Step>,
    offset: usize,
    limit: usize,
    differing: bool,
) -> CommandResult<PairGrid> {
    on_state(&app, move |_| view(pair, &path, offset, limit, differing)).await
}

#[tauri::command]
pub async fn legacy_pair_set(
    app: AppHandle,
    pair: u64,
    side: Side,
    path: Vec<Step>,
    text: String,
) -> CommandResult<PairState> {
    on_state(&app, move |_| set(pair, side, &path, &text)).await
}

#[tauri::command]
pub async fn legacy_pair_use(
    app: AppHandle,
    pair: u64,
    from: Side,
    path: Vec<Step>,
) -> CommandResult<PairState> {
    on_state(&app, move |_| use_value(pair, from, &path)).await
}

#[tauri::command]
pub async fn legacy_pair_save(app: AppHandle, pair: u64) -> CommandResult<PairSaved> {
    on_state(&app, move |state| save(state, pair)).await
}

#[tauri::command]
pub async fn legacy_pair_renew(app: AppHandle, pair: u64, keep: bool) -> CommandResult<PairState> {
    on_state(&app, move |state| renew(state, pair, keep)).await
}

#[tauri::command]
pub async fn legacy_pair_close(app: AppHandle, pair: u64) -> CommandResult<()> {
    on_state(&app, move |_| {
        close(pair);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn legacy_map_client(app: AppHandle, table_id: u64) -> CommandResult<MapClient> {
    on_state(&app, move |state| map_client(state, table_id)).await
}
