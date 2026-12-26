//! Two old clients beside each other (B5): which of their tables and files of the `Item` folder differ. Each client is
//! looked at as it is now, what is not saved included, and neither is written. A pair of tables then opens in the
//! comparison of one table with another ([`crate::commands::compare`]).

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::in_client;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::tables::Session;
use studio_formats::tables::text::CodePage;
use tauri::AppHandle;

use super::{changes, rebase, route};
use crate::checks::start;
use crate::commands::legacy_stage::client;
use crate::commands::models::read_bytes;
use crate::commands::tables::client_page;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

const LABEL: &str = "Compare clients";
const EVENT: &str = "clients-compared";
/// Files sent to the window; the counts are of all.
const SHOWN: usize = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    Changed,
    /// A table whose rows have other columns there, so that its lines cannot be compared.
    OtherForm,
    OnlyHere,
    OnlyThere,
}

/// A file the two clients do not have alike.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Difference {
    pub path: String,
    pub how: How,
    /// One the studio opens as a table.
    pub table: bool,
    /// Its entry in each client; `None` too for a file that was added and is not saved yet.
    pub here: Option<usize>,
    pub there: Option<usize>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    pub same: usize,
    pub changed: usize,
    pub other_form: usize,
    pub only_here: usize,
    pub only_there: usize,
    /// The tables first, by their path.
    pub files: Vec<Difference>,
    /// Tables of which one or both do not open, or are not saved yet: their bytes were compared alone.
    pub unread: Vec<String>,
    pub twins: Vec<Twin>,
    /// The SHA-256 of the index each client was read with: the entry numbers are of it ([`still`]).
    pub index: [String; 2],
}

/// A path that more than one file of a client has: the last was compared, which the game reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Twin {
    pub path: String,
    /// In the client compared, not in the other one.
    pub here: bool,
}

/// Refuses when the client `id` is closed, or its index is no longer `index`: the entry numbers a comparison gave would
/// name other files.
pub(crate) fn still(state: &AppState, id: u64, index: &str) -> CommandResult<()> {
    match state.archive(id).and_then(|archive| index_of(&archive)) {
        Ok(now) if now == index => Ok(()),
        _ => Err(CommandError::new(
            "conflict",
            "A client was saved or closed since the two were compared, so the list can name other files now. Compare \
             them again.",
        )),
    }
}

fn index_of(archive: &OpenArchive) -> CommandResult<String> {
    Ok(hex::encode(archive.pack.client().index_sha256()))
}

/// Where a file's bytes are.
enum Bytes {
    Entry(usize),
    /// The studio's copy of a file that was added.
    Copy(PathBuf),
}

struct File {
    path: String,
    bytes: Bytes,
    table: bool,
    /// The table has text files of its own, so its own bytes are not all of it.
    texts: bool,
    /// Such a text file, whose own bytes are what is compared: the table is in the list itself.
    text: bool,
}

impl File {
    fn entry(&self) -> Option<usize> {
        match self.bytes {
            Bytes::Entry(entry) => Some(entry),
            Bytes::Copy(_) => None,
        }
    }
}

/// A client as it was when the comparison began: what is changed in it meanwhile is not looked at.
struct Side {
    /// The id it is open as: its tables are read in its own code page.
    id: u64,
    archive: Arc<OpenArchive>,
    index: String,
    files: BTreeMap<String, File>,
    /// The copies that take the place of entries, and the tables that are open.
    staged: HashMap<usize, PathBuf>,
    open: HashMap<usize, Session>,
    twins: Vec<String>,
}

impl Side {
    /// The tables of the open client `id` and the files of its `Item` folder, by their path in one case.
    fn read(state: &AppState, id: u64) -> CommandResult<Self> {
        let archive = client(state, id)?;
        let work = changes::work_of(state, &archive)?;
        let list = changes::looked_at(&archive, &work)?;
        let after = changes::after_save(archive.pack.client().index(), &list.changes);
        let (pack, page) = (&archive.pack, client_page(state, id));
        let shown = |path: &[u8]| in_client(&decode_ansi(path)).to_owned();
        let (mut files, mut twins) = (BTreeMap::new(), Vec::new());
        // The later file of a path takes the place of the one before, as in the game.
        let mut put = |file: File| {
            let key = file.path.to_ascii_lowercase();
            if (file.table || key.starts_with(ITEMS)) && files.contains_key(&key) {
                twins.push(file.path.clone());
            }
            if file.table || key.starts_with(ITEMS) {
                files.insert(key, file);
            }
        };
        for entry in 0..pack.entries().len() {
            let name = pack.display_name(entry);
            let path = match after.moved.get(&entry) {
                Some(None) => continue,
                Some(Some(path)) => shown(path),
                None => in_client(&name).to_owned(),
            };
            let ep8 = Ep8Format::of_name(name.rsplit('\\').next().unwrap_or(&name), page);
            // A pair the studio cannot tell says why when it is opened.
            let pair = || route::pair_of(pack, entry, page).ok().flatten();
            put(File {
                path,
                bytes: Bytes::Entry(entry),
                table: route::is_table(&name),
                texts: ep8.is_some() && pair().is_some_and(|p| !p.texts.is_empty()),
                text: ep8.is_some_and(|(_, text)| text),
            });
        }
        for (path, copy) in after.added {
            let path = shown(&path);
            put(File {
                table: route::is_table(&path),
                path,
                bytes: Bytes::Copy(work.join(changes::COPIES).join(&copy.file)),
                texts: false,
                text: false,
            });
        }
        let open = (state.tables().values())
            .filter(|t| t.archive_id == id)
            .map(|t| (t.entry, t.session.for_changes()))
            .collect();
        Ok(Self {
            id,
            index: index_of(&archive)?,
            staged: rebase::copies(&work, &list),
            archive,
            files,
            open,
            twins,
        })
    }

    fn bytes(&self, file: &File) -> CommandResult<Vec<u8>> {
        match &file.bytes {
            Bytes::Entry(entry) => {
                read_bytes(&self.archive, *entry, self.staged.get(entry).cloned())
            }
            Bytes::Copy(path) => std::fs::read(path)
                .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display()))),
        }
    }

    /// The table of entry `entry`, with its texts, in the page it is shown in.
    fn table(&self, state: &AppState, entry: usize, bytes: Vec<u8>) -> CommandResult<Session> {
        if let Some(open) = self.open.get(&entry) {
            return Ok(open.for_changes());
        }
        let staged = |e: usize| self.staged.get(&e).cloned();
        let route = route::Entry::with(state, self.id, &self.archive, entry, &staged)?;
        Ok(route.open(bytes)?.0)
    }

    /// The page the table of entry `entry` opens in before its own texts are asked, and whether they may still tell
    /// another: the same bytes in two clients where both are alike are shown alike.
    fn page(&self, state: &AppState, entry: usize) -> (CodePage, bool) {
        let now = route::page_of::of_table(state, self.id, entry);
        (now.page, now.from.told())
    }
}

const ITEMS: &str = "item\\";

/// What two files of one path are to each other; `None`: the same. A table is compared by what it holds, so one that was
/// only saved in another form is not a difference, and one whose bytes read as other texts there, in another code page,
/// is one. `Err`: not opened as a table, with whether the bytes are the same.
type Beside = Result<Option<How>, bool>;

fn beside(state: &AppState, sides: [(&Side, &File); 2]) -> CommandResult<Beside> {
    let [(a, x), (b, y)] = sides;
    let (one, two) = (a.bytes(x)?, b.bytes(y)?);
    let alike = one == two;
    if !(x.table && y.table) || x.text || y.text {
        return Ok(Ok((!alike).then_some(How::Changed)));
    }
    let (Some(i), Some(j)) = (x.entry(), y.entry()) else {
        return Ok(Err(alike));
    };
    // The bytes are all there is of a table that has no texts and no unsaved edits.
    let whole = |side: &Side, file: &File, entry| !file.texts && !side.open.contains_key(&entry);
    if alike && whole(a, x, i) && whole(b, y, j) && a.page(state, i) == b.page(state, j) {
        return Ok(Ok(None));
    }
    let (Ok(one), Ok(two)) = (a.table(state, i, one), b.table(state, j, two)) else {
        return Ok(Err(alike));
    };
    Ok(Ok(between(&one, &two)?))
}

fn between(one: &Session, two: &Session) -> CommandResult<Option<How>> {
    // A table opened by its own columns keeps their names in its layout, not in its bytes: with other columns it is
    // another table, whatever its cells.
    if one.doc.schema_id == two.doc.schema_id
        && one.doc.schema.columns != two.doc.schema.columns
        && !one.doc.compares_with(&two.doc)
    {
        return Ok(Some(How::OtherForm));
    }
    Ok(match one.doc.encode()? == two.doc.encode()? {
        // The same bytes, shown as other texts in the page the other one is read in.
        true if one.code_page != two.code_page && one.reads_otherwise_in(two.code_page) => {
            Some(How::Changed)
        }
        true => None,
        false if one.doc.compares_with(&two.doc) => Some(How::Changed),
        false => Some(How::OtherForm),
    })
}

/// Compares the open client `here` with the open client `there`; `None` once `cancel` says so.
pub(crate) fn compare(
    state: &AppState,
    here: u64,
    there: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<Compared>> {
    if here == there {
        return Err(CommandError::new(
            "invalid_input",
            "Choose another client: this is the same one.",
        ));
    }
    let (a, b) = (Side::read(state, here)?, Side::read(state, there)?);
    let twins = [(&a, true), (&b, false)]
        .into_iter()
        .flat_map(|(side, here)| {
            let twin = move |path: &String| Twin {
                path: path.clone(),
                here,
            };
            side.twins.iter().map(twin)
        });
    // The bytes of a client that was saved or closed meanwhile are not where its index says.
    let unchanged = || still(state, here, &a.index).and_then(|()| still(state, there, &b.index));
    let mut out = Compared {
        twins: twins.collect(),
        index: [a.index.clone(), b.index.clone()],
        ..Compared::default()
    };
    let only = b
        .files
        .iter()
        .filter(|(key, _)| !a.files.contains_key(*key));
    let all = (a.files.iter()).map(|(key, file)| (Some(file), b.files.get(key)));
    let all: Vec<_> = all
        .chain(only.map(|(_, file)| (None, Some(file))))
        .collect();
    for (done, (x, y)) in all.iter().enumerate() {
        tell(done, all.len());
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let how = match (x, y) {
            (Some(x), Some(y)) => {
                let how =
                    match beside(state, [(&a, x), (&b, y)]).or_else(|e| unchanged().and(Err(e)))? {
                        Ok(how) => how,
                        Err(alike) => {
                            out.unread.push(x.path.clone());
                            (!alike).then_some(How::Changed)
                        }
                    };
                let Some(how) = how else {
                    out.same += 1;
                    continue;
                };
                match how {
                    How::OtherForm => out.other_form += 1,
                    _ => out.changed += 1,
                }
                how
            }
            (Some(_), None) => {
                out.only_here += 1;
                How::OnlyHere
            }
            _ => {
                out.only_there += 1;
                How::OnlyThere
            }
        };
        let Some(file) = x.or(*y) else { continue };
        out.files.push(Difference {
            path: file.path.clone(),
            how,
            table: x.is_none_or(|x| x.table) && y.is_none_or(|y| y.table),
            here: x.and_then(File::entry),
            there: y.and_then(File::entry),
        });
    }
    (out.files).sort_by_key(|f| (!f.table, f.path.to_ascii_lowercase()));
    out.files.truncate(SHOWN);
    unchanged()?;
    tell(all.len(), all.len());
    Ok(Some(out))
}

/// Compares two open old clients, as a job; its id.
#[tauri::command]
pub async fn legacy_compare_clients(app: AppHandle, here: u64, there: u64) -> CommandResult<u64> {
    Ok(start(app, LABEL, EVENT, move |state, cancel, tell| {
        let compared = compare(state, here, there, cancel, tell)?;
        Ok(compared.map(|c| {
            let words = format!(
                "{} files are the same, {} differ, {} only here, {} only there",
                c.same,
                c.changed + c.other_form,
                c.only_here,
                c.only_there
            );
            (c, words)
        }))
    }))
}

/// Refuses when one of `clients`, each with the index a comparison gave, is not as it was then ([`still`]).
#[tauri::command]
pub fn legacy_compare_still(
    state: tauri::State<'_, AppState>,
    clients: Vec<(u64, String)>,
) -> CommandResult<()> {
    (clients.iter()).try_for_each(|(id, index)| still(&state, *id, index))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "compare_tests.rs"]
mod tests;
