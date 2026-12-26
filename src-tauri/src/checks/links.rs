//! Links that lead nowhere: the ids in the game's tables that no row has. The rules say which values are links and the
//! labels say what they find ([`studio_formats::tables::links`]), as in the grid. A table is read as it is now: an open
//! one with its edits, else the change list's copy, else the pack's. A link whose table is not there is counted as not
//! checked.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use studio_formats::fb::{Table as FbTable, Value, Vector};
use studio_formats::table_kind::fourcc_text;
use studio_formats::tables::labels::{Label, LabelSource, Target, row_name};
use studio_formats::tables::links::{links, root_row, row_key};
use studio_formats::tables::session::{NpcWrong, npc_faults};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Step, TableDocument, rules_for};
use tauri::{AppHandle, State};

use super::start;
use crate::error::CommandResult;
use crate::labels::{Table, names_in};
use crate::legacy::route::page_of::{PageAt, TablePages};
use crate::legacy::tables::{TableSet, list};
use crate::state::AppState;

/// The event that carries a finished check.
pub(super) const EVENT: &str = "link-check";
const LABEL: &str = "Check links";
/// Broken links sent to the window; the total counts all.
pub(super) const SHOWN: usize = 2000;

/// A table with a link that leads nowhere, as the window opens it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub title: String,
    /// An open document's.
    pub table_id: Option<u64>,
    pub archive_id: Option<u64>,
    pub entry: usize,
    /// The pack of an entry whose archive is not open.
    pub pack: Option<PathBuf>,
    /// A file of the server's.
    pub file: Option<PathBuf>,
    /// The file is one of the server's tables, opened by its name.
    pub server: bool,
    /// All of its lines; the list holds the first of them.
    pub found: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrokenLink {
    /// In [`LinkCheck::tables`].
    pub table: usize,
    pub path: Vec<Step>,
    /// What finds the link's row in its list; `None`: its number.
    pub key: Option<String>,
    /// Without a key, what the row held ([`link_row_is`]): its place says nothing once rows moved.
    pub held: Option<String>,
    /// The row's own name.
    pub name: Option<String>,
    pub why: String,
    /// Check files: the files that a costume or an item lacks, for one line that stands for them; the first of them.
    pub files: Vec<String>,
    pub files_found: usize,
    /// The line is no link but an NPC's own number, which the NPC window repairs.
    pub npc: Option<NpcFix>,
    /// Check tables ([`super::rules`]): `error` when the client refuses the table for it, else `warning`.
    pub severity: Option<&'static str>,
}

/// What is wrong with the numbers of the NPCs of type `kind`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcFix {
    pub kind: u64,
    pub wrong: NpcWrong,
}

/// Links whose table was not there to look in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotChecked {
    pub target: Target,
    pub links: usize,
}

/// A table whose links were not looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unread {
    pub title: String,
    pub why: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkCheck {
    pub tables: Vec<Place>,
    /// The links that were looked up.
    pub checked: usize,
    /// Those that lead nowhere; [`Self::broken`] holds the first of them.
    pub found: usize,
    pub broken: Vec<BrokenLink>,
    /// NPCs with a wrong number and gaps in the numbers, in the list too.
    pub npc_numbers: usize,
    /// Check files: the lines that stand for a costume, and for an item with many files.
    pub costumes: usize,
    pub items: usize,
    pub not_checked: Vec<NotChecked>,
    pub unread: Vec<Unread>,
    /// Check files ([`super::files`]): those that no table names; [`Self::unused`] holds the first of them.
    pub unused_found: usize,
    pub unused: Vec<UnusedFile>,
    /// Check files: those that are not there and that only rows nothing draws name; [`Self::idle`] holds the first.
    pub idle_found: usize,
    pub idle: Vec<IdleFile>,
    /// Check tables ([`super::rules`]): those of [`Self::found`] the client refuses a table for.
    pub errors: usize,
}

/// A file that is not there, and the list that names it in rows that no item, monster or NPC draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdleFile {
    pub name: String,
    pub list: String,
}

/// A file in a folder of models that no table names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnusedFile {
    pub archive_id: u64,
    pub entry: usize,
    pub name: String,
    pub size: u64,
}

/// The row of `doc` at `path`, for the list: `table` is its place in [`LinkCheck::tables`].
pub(super) fn at_row(
    doc: &TableDocument,
    page: CodePage,
    table: usize,
    path: Vec<Step>,
    why: String,
) -> BrokenLink {
    let rules = rules_for(&doc.schema_id);
    let at = match &path[..] {
        [Step::Field(list), Step::Index(row), ..] => rules.map(|r| (r, list.as_str(), *row)),
        _ => None,
    };
    let name = at.and_then(|(rules, list, row)| {
        let label = rules.rows.iter().find(|r| r.field == list)?.label?;
        row_name(&doc.schema, root_row(doc, list, row)?, &label, page)
    });
    let key = at.and_then(|(rules, list, row)| row_key(doc, rules, list, row));
    BrokenLink {
        table,
        held: match key {
            Some(_) => None,
            None => held(doc, &path),
        },
        key,
        name,
        path,
        why,
        files: Vec::new(),
        files_found: 0,
        npc: None,
        severity: None,
    }
}

/// What the list row at `path` holds, as a short text to compare.
fn held(doc: &TableDocument, path: &[Step]) -> Option<String> {
    fn add(hasher: &mut DefaultHasher, value: &Value) {
        match value {
            Value::Table(table) => fields(hasher, table),
            Value::Vector(Vector::Tables(rows)) => rows.iter().for_each(|r| fields(hasher, r)),
            // Of these the debug text holds no place in the file.
            other => format!("{other:?}").hash(hasher),
        }
    }
    fn fields(hasher: &mut DefaultHasher, table: &FbTable) {
        for field in &table.fields {
            field.is_some().hash(hasher);
            if let Some(value) = field {
                add(hasher, value);
            }
        }
    }
    let [Step::Field(list), Step::Index(row), ..] = path else {
        return None;
    };
    let mut hasher = DefaultHasher::new();
    fields(&mut hasher, root_row(doc, list, *row)?);
    Some(format!("{:016x}", hasher.finish()))
}

/// Whether the row at `path` of the open table `table_id` still holds what it held when it was checked.
#[tauri::command]
pub fn link_row_is(
    state: State<'_, AppState>,
    table_id: u64,
    path: Vec<Step>,
    was: String,
) -> bool {
    let tables = state.tables();
    let now = tables.get(&table_id);
    now.and_then(|t| held(&t.session.doc, &path)) == Some(was)
}

/// A table to look at, or why it cannot be.
type Read = (Place, Result<TableDocument, String>);
type Names = Arc<dyn LabelSource + Send + Sync>;
/// A table, read when its turn comes, and the names its links are looked up in.
type ToRead<'a> = (Box<dyn FnOnce() -> Read + 'a>, Names);

/// Whether a table of `schema_id` holds links, or NPC numbers (one table has only these).
fn looked_at(schema_id: &[u8; 4]) -> bool {
    schema_id == b"NACT" || rules_for(schema_id).is_some_and(|r| !r.refs.is_empty())
}

/// Looks at `tables` one after the other, each with the names it is given; `None` once `cancel` says so.
fn check_tables(
    tables: Vec<ToRead>,
    pages: impl PageAt,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> Option<LinkCheck> {
    let stop = || cancel.load(Ordering::SeqCst);
    let mut out = LinkCheck::default();
    let mut missing: HashMap<Target, usize> = HashMap::new();
    let total = tables.len();
    for (done, (read, names)) in tables.into_iter().enumerate() {
        tell(done, total);
        if stop() {
            return None;
        }
        let (place, doc) = read();
        // Its rows are named as the table itself shows them.
        let page = pages.at(place.entry);
        let looked = doc.and_then(|doc| {
            let id = doc.schema_id;
            let rules =
                rules_for(&id).ok_or_else(|| format!("no rules for {}", fourcc_text(&id)))?;
            let found = links(&doc, rules, &*names, &stop).map_err(|e| e.to_string())?;
            Ok((doc, found))
        });
        let (doc, found) = match looked {
            Ok((doc, Some(found))) => (doc, found),
            Ok((_, None)) => return None,
            Err(why) => {
                out.unread.push(Unread {
                    title: place.title,
                    why,
                });
                continue;
            }
        };
        out.checked += found.checked;
        out.found += found.broken.len();
        let faults = npc_faults(&doc);
        out.npc_numbers += faults.len();
        let place = Place {
            found: found.broken.len() + faults.len(),
            ..place
        };
        for (target, n) in found.not_checked {
            *missing.entry(target).or_default() += n;
        }
        // These come first: one of them can be why a link leads nowhere.
        for fault in faults.into_iter().take(SHOWN - out.broken.len()) {
            let path = vec![Step::Field(fault.list.to_owned()), Step::Index(fault.row)];
            let mut row = at_row(&doc, page, out.tables.len(), path, fault.why);
            row.npc = Some(NpcFix {
                kind: fault.kind,
                wrong: fault.wrong,
            });
            out.broken.push(row);
        }
        let room = SHOWN - out.broken.len();
        for link in found.broken.into_iter().take(room) {
            let row = at_row(&doc, page, out.tables.len(), link.path, link.why);
            out.broken.push(row);
        }
        if out
            .broken
            .last()
            .is_some_and(|b| b.table == out.tables.len())
        {
            out.tables.push(place);
        }
    }
    tell(total, total);
    let left = missing.into_iter();
    out.not_checked = left
        .map(|(target, links)| NotChecked { target, links })
        .collect();
    out.not_checked.sort_by_key(|n| std::cmp::Reverse(n.links));
    Some(out)
}

type ById = HashMap<Target, HashMap<u64, String>>;

/// The names an old client's own tables give, for the links of one of them.
struct ClientNames {
    /// Its own lists, which come first: a client can hold two editions of a table (Episode 8's `NpcQuest.SData`).
    own: ById,
    /// Every table's; of two editions, a row of either.
    all: Arc<ById>,
}

impl LabelSource for ClientNames {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        let lists = self.own.get(&target).or_else(|| self.all.get(&target));
        let name = lists?.get(&key)?;
        Some(Label {
            name: name.clone(),
            server: None,
            note: None,
        })
    }

    fn covers(&self, target: Target) -> bool {
        self.all.contains_key(&target)
    }
}

/// The links of the old client `id`'s own tables, those the game reads.
pub(crate) fn check_client(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<LinkCheck>> {
    let archive = crate::commands::legacy_stage::client(state, id)?;
    let mut pages = TablePages::of_client(state, id);
    let mut all = ById::new();
    let mut tables: Vec<(Read, ById)> = Vec::new();
    let mut listed = list(state, id)?.tables;
    listed.retain(|t| matches!(t.set, TableSet::Game));
    let count = listed.len();
    for (done, table) in listed.into_iter().enumerate() {
        // Each table is read, then its links are looked up.
        tell(done, 2 * count);
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let doc = crate::commands::legacy_stage::table_told(state, &archive, id, table.entry);
        let doc = doc.map(|(doc, page)| {
            pages.read_in(table.entry, page);
            doc
        });
        let page = pages.at(table.entry);
        let mut own = ById::new();
        if let Ok(doc) = &doc {
            let of = |t: &Table| *t.schema_id() == doc.schema_id;
            if let Some(table) = Table::ALL.into_iter().find(of) {
                own.extend(names_in(doc, table, page).unwrap_or_default());
            }
            // The player's and the NPCs' skills are two files of one table, each with the other's list empty.
            own.retain(|_, names| !names.is_empty());
            for (target, names) in &own {
                let rows = names.iter().map(|(key, name)| (*key, name.clone()));
                all.entry(*target).or_default().extend(rows);
            }
            if !looked_at(&doc.schema_id) {
                continue;
            }
        }
        let place = Place {
            title: table.path,
            archive_id: Some(id),
            entry: table.entry,
            ..Place::default()
        };
        tables.push(((place, doc), own));
    }
    let all = Arc::new(all);
    let tables = tables
        .into_iter()
        .map(|(read, own)| {
            let all = all.clone();
            let read: Box<dyn FnOnce() -> Read> = Box::new(move || read);
            (read, Arc::new(ClientNames { own, all }) as Names)
        })
        .collect();
    let mut rest = |done: usize, of: usize| tell(2 * count - (of - done), 2 * count);
    Ok(check_tables(tables, &pages, cancel, &mut rest))
}

fn summary(check: &LinkCheck) -> String {
    let left: usize = check.not_checked.iter().map(|n| n.links).sum();
    let npcs = match check.npc_numbers {
        0 => String::new(),
        n => format!(", {n} wrong NPC numbers or gaps"),
    };
    format!(
        "{} links looked up, {} lead nowhere, {left} not checked{npcs}",
        check.checked, check.found
    )
}

/// The same in the tables of the open old client `id`.
#[tauri::command]
pub async fn links_check_client(app: AppHandle, id: u64) -> CommandResult<u64> {
    Ok(start(app, LABEL, EVENT, move |state, cancel, tell| {
        let check = check_client(state, id, cancel, tell)?;
        Ok(check.map(|c| {
            let words = summary(&c);
            (c, words)
        }))
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "links_tests.rs"]
mod tests;
