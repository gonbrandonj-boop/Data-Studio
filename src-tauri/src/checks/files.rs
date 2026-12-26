//! Files the tables name that are not there, and files of the model folders that no table names. What a row names
//! comes from [`studio_formats::tables::files`], by the routes of the grid and F6; a file is found as the game finds
//! it. The game's code can load a file by its name too, so "not used by a table" never means "not needed".

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use studio_formats::file_name::{decode_ansi, encode_ansi};
use studio_formats::legacy::looks::{EP8_COSTUMES, in_client};
use studio_formats::legacy::uses::{mask_of, other_ani};
use studio_formats::tables::characters::{item_uses, stem};
use studio_formats::tables::files::{Drawn, Uses, named, picks, sheets};
use studio_formats::tables::icons::atlas_path;
use studio_formats::tables::model_choices::{Records, Source, records};
use studio_formats::tables::{Path, Step, TableDocument};
use tauri::AppHandle;

use super::links::{
    BrokenLink, EVENT, IdleFile, LinkCheck, Place, SHOWN, Unread, UnusedFile, at_row,
};
use super::start;

pub(crate) mod uses;
use crate::commands::legacy_models::ids_of;
use crate::commands::legacy_stage::{client, table_told};
use crate::error::CommandResult;
use crate::legacy::route::page_of::{PageAt, TablePages};
use crate::legacy::tables::{TableSet, list};
use crate::legacy::{ani6, changes};
use crate::state::{AppState, OpenArchive};

const LABEL: &str = "Check files";

/// A file of an archive.
type At = (u64, usize);
/// Where each of these names is, if anywhere.
type Find<'a> = &'a dyn Fn(&[String]) -> CommandResult<Vec<Option<At>>>;
/// A file that was added and is not saved yet: it has no entry.
const ADDED: At = (0, usize::MAX);

/// Lists the files of the folders it says yes to.
type Files<'a> = Box<dyn Fn(&dyn Fn(&str) -> bool) -> Vec<UnusedFile> + 'a>;

/// What is looked at.
struct Input<'a> {
    /// Each table with its path in the client.
    tables: Vec<(Place, String, TableDocument)>,
    unread: Vec<Unread>,
    /// The files that have a name.
    files: Files<'a>,
    /// The NPCs' table is an old client's `NpcQuest.SData`.
    sdata: bool,
    /// An Episode 8 client: whether its game plays its bodies' clips from `ANI6` ([`ani6::plays_ani6`]).
    episode8: Option<bool>,
    /// Packs that did not open: a file that is not found may be in one, so none is said not to be there.
    unopened: usize,
}

/// A file that rows name.
struct Wanted {
    file: String,
    /// The file the game takes when this one is not there.
    fallback: Option<String>,
    table: usize,
    path: Path,
    rows: usize,
    /// What draws them.
    by: Drawn,
}

/// A line of the list: the table and the row it opens, its words, and the files it stands for.
struct Line {
    table: usize,
    path: Path,
    why: String,
    files: Vec<String>,
}

/// An item that lacks this many files is one line.
const MANY: usize = 5;
/// The files of one line sent to the window; its words count all.
const FILES: usize = 200;

fn count(n: usize, one: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    }
}

/// "153 files are not there"
fn not_there(files: &[String]) -> String {
    let are = if files.len() == 1 { "is" } else { "are" };
    format!("{} {are} not there", count(files.len(), "file"))
}

/// The item `key` in the item tables: its table and its row.
fn item_row(tables: &[(Place, String, TableDocument)], key: u64) -> Option<(usize, Path)> {
    let list = Step::Field("items".to_owned());
    let items = (tables.iter().enumerate()).filter(|(_, t)| t.2.schema_id == *b"ITEM");
    items.into_iter().find_map(|(at, (_, _, doc))| {
        let row = item_uses(doc).iter().position(|i| i.key == key)?;
        Some((at, vec![list.clone(), Step::Index(row)]))
    })
}

/// The folder of `path`, in one case.
fn folder(path: &str) -> String {
    let path = in_client(path);
    let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
    folder.to_ascii_lowercase()
}

fn named_by(rows: usize) -> String {
    match rows {
        1 => String::new(),
        rows => format!(", named by {rows} rows"),
    }
}

/// Looks at `input`, its files found by `find`; `None` once `cancel` says so.
fn compare(
    input: Input,
    pages: impl PageAt,
    find: Find,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<LinkCheck>> {
    let mut out = LinkCheck {
        unread: input.unread,
        ..LinkCheck::default()
    };
    // By their name in one case, as the game finds them.
    let mut wanted: BTreeMap<String, Wanted> = BTreeMap::new();
    // Those that only rows nothing draws name, and the first list that does.
    let mut idle: BTreeMap<String, (String, usize)> = BTreeMap::new();
    let docs: Vec<&TableDocument> = input.tables.iter().map(|t| &t.2).collect();
    let newer = |at: usize| {
        (input.tables.get(at)).is_some_and(|t| in_client(&t.1).eq_ignore_ascii_case(EP8_COSTUMES))
    };
    let uses = Uses::read(&docs, input.sdata, &newer)?;
    let mut listed: Vec<String> = Vec::new();
    // The models that no list has, by the table that names them: the first row and how many.
    let mut unlisted: BTreeMap<(usize, String, usize), (Path, usize)> = BTreeMap::new();
    let mut models: HashMap<(usize, &'static str), HashSet<usize>> = HashMap::new();
    let mut without: BTreeMap<String, usize> = BTreeMap::new();
    let total = input.tables.len() + 1;
    let catalog = |source: &Source| {
        let by_id = |id: &[u8; 4]| input.tables.iter().position(|t| t.2.schema_id == *id);
        match source {
            Source::File(path) => input.tables.iter().position(|t| stem(&t.1) == stem(path)),
            Source::Monsters => by_id(b"MONS"),
            Source::Costumes => by_id(b"DLCL"),
        }
    };
    for (i, (place, path, doc)) in input.tables.iter().enumerate() {
        tell(i, total);
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let parent = path.rsplit_once('\\').map_or("", |(parent, _)| parent);
        let mut want = |file: String, fallback: Option<String>, path: Path, by: Drawn| {
            let key = file.to_ascii_lowercase();
            let first = Wanted {
                file,
                fallback,
                table: i,
                path,
                rows: 0,
                by: Drawn::default(),
            };
            let want = wanted.entry(key).or_insert(first);
            want.rows += 1;
            if !want.by.alone {
                want.by.item = by.item;
            }
            want.by.alone |= by.alone;
            want.by.costumes.extend(by.costumes);
        };
        let mut read = || -> studio_formats::Result<()> {
            if let Some(files) = named(doc, parent)? {
                let drawn = uses.of(doc, path);
                let clips = input.episode8.filter(|_| doc.schema_id == *b"ALT_");
                for mut row in files.rows {
                    // The client's game plays one folder's copy of a body's clip; the other's is no left-over file.
                    if let Some(ani6) = clips {
                        row.file = ani6::played(ani6, row.file);
                        listed.extend(other_ani(&row.file));
                    }
                    let by = match (&drawn, &row.path[..]) {
                        (Some(rows), [_, Step::Index(at), ..]) => rows.get(at).cloned(),
                        _ => Some(Drawn::by(None)),
                    };
                    if let Some(by) = by {
                        want(row.file, None, row.path, by);
                    } else {
                        let key = row.file.to_ascii_lowercase();
                        idle.entry(key).or_insert((row.file, i));
                    }
                }
                // The game looks for the colour mask beside each texture of an `.MLT` (ps0032 0x51f6b4).
                if input.episode8.is_some() && doc.schema_id == *b"MLT_" {
                    listed.extend(files.listed.iter().filter_map(|f| mask_of(f)));
                }
                listed.extend(files.listed);
            }
            for (path, cell) in sheets(doc)? {
                want(
                    atlas_path(&cell.file),
                    cell.fallback.as_deref().map(atlas_path),
                    path,
                    Drawn::by(None),
                );
            }
            for (path, pick) in picks(doc, input.sdata, &uses)? {
                // A cloak's list is no table of rows.
                if pick.records == Records::Cloaks {
                    continue;
                }
                let name = match &pick.source {
                    Source::File(path) => path.as_str(),
                    Source::Monsters => "the monster table",
                    Source::Costumes => "the costume table",
                };
                let Some(at) = catalog(&pick.source) else {
                    *without.entry(name.to_owned()).or_default() += 1;
                    continue;
                };
                let kind = pick.records.list().unwrap_or_default();
                let known = match models.entry((at, kind)) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        let doc = &input.tables[at].2;
                        let all = records(pick.records, &doc.schema, &doc.root)?;
                        e.insert(all.into_iter().map(|r| r.model).collect())
                    }
                };
                out.checked += 1;
                if !known.contains(&pick.model) {
                    let key = (i, name.to_owned(), pick.model);
                    unlisted.entry(key).or_insert((path, 0)).1 += 1;
                }
            }
            Ok(())
        };
        if let Err(e) = read() {
            out.unread.push(Unread {
                title: place.title.clone(),
                why: e.to_string(),
            });
        }
    }
    for (title, rows) in without {
        out.unread.push(Unread {
            title,
            why: format!("it was not found, so the models of {rows} rows were not checked"),
        });
    }

    tell(total - 1, total);
    idle.retain(|key, _| !wanted.contains_key(key));
    listed.extend(idle.values().map(|(file, _)| file.clone()));
    let names: Vec<String> = wanted.values().map(|w| w.file.clone()).collect();
    let fallbacks = wanted.values().filter_map(|w| w.fallback.clone());
    listed.extend(fallbacks);
    let here = find(&names)?;
    let other: HashMap<&str, Option<At>> = listed
        .iter()
        .map(String::as_str)
        .zip(find(&listed)?)
        .collect();
    let used: HashSet<At> = here
        .iter()
        .chain(other.values())
        .flatten()
        .copied()
        .collect();
    out.checked += names.len();
    let mut lost: Vec<Line> = (unlisted.into_iter())
        .map(|((table, name, model), (path, rows))| Line {
            table,
            path,
            why: format!("{name} has no model {model}{}", named_by(rows)),
            files: Vec::new(),
        })
        .collect();
    out.found = lost.len();
    let mut of_costumes: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut of_items: BTreeMap<u64, Vec<(Line, String)>> = BTreeMap::new();
    let (mut unsure, mut unwritten) = (0, 0);
    for (want, at) in wanted.values().zip(here) {
        let file = &want.file;
        let fallback = want.fallback.as_deref().and_then(|f| other.get(f).copied());
        if at.is_some() || fallback.flatten().is_some() {
            continue;
        }
        if encode_ansi(file).is_none() {
            unwritten += 1;
            continue;
        }
        if input.unopened > 0 {
            unsure += 1;
            continue;
        }
        out.found += 1;
        for costume in want.by.costumes.iter().collect::<BTreeSet<_>>() {
            let files = of_costumes.entry(*costume).or_default();
            files.push(file.clone());
        }
        // One that a costume alone draws is in the costume's line.
        if !want.by.alone {
            continue;
        }
        let more = named_by(want.rows);
        let drawn = want.by.item.map_or(String::new(), |item| {
            format!("; item {}, {} draws it", item >> 8, item & 0xff)
        });
        let line = Line {
            table: want.table,
            path: want.path.clone(),
            why: format!("{file} is not there{more}{drawn}"),
            files: Vec::new(),
        };
        match want.by.item {
            Some(item) => of_items.entry(item).or_default().push((line, file.clone())),
            None => lost.push(line),
        }
    }
    for (model, files) in of_costumes {
        let Some(costume) = uses.costume(model) else {
            continue;
        };
        let by = count(costume.items.len(), "item");
        out.costumes += 1;
        lost.push(Line {
            table: costume.doc,
            path: vec![Step::Field("records".to_owned()), Step::Index(costume.row)],
            why: format!("costume {model}, named by {by}: {}", not_there(&files)),
            files,
        });
    }
    for (item, lines) in of_items {
        let row = (lines.len() >= MANY).then(|| item_row(&input.tables, item));
        let Some((table, path)) = row.flatten() else {
            lost.extend(lines.into_iter().map(|(line, _)| line));
            continue;
        };
        let files: Vec<String> = lines.into_iter().map(|(_, file)| file).collect();
        out.items += 1;
        lost.push(Line {
            table,
            path,
            why: format!("item {}, {}: {}", item >> 8, item & 0xff, not_there(&files)),
            files,
        });
    }

    out.checked -= unsure + unwritten;
    if unwritten > 0 {
        out.unread.push(Unread {
            title: format!("{unwritten} files with a name that no pack can hold"),
            why: "the name has a letter the game's alphabet does not have".to_owned(),
        });
    }
    let mut gone: Vec<IdleFile> = (idle.into_values())
        .filter(|(file, _)| input.unopened == 0 && other.get(&**file) == Some(&None))
        .map(|(name, table)| IdleFile {
            name,
            list: input.tables[table].0.title.clone(),
        })
        .collect();
    out.idle_found = gone.len();
    gone.truncate(SHOWN);
    out.idle = gone;
    if unsure > 0 {
        out.unread.push(Unread {
            title: format!("{unsure} files that were not found"),
            why: format!(
                "{} packs could not be opened (the Output panel says why), and the files may be in them",
                input.unopened
            ),
        });
    }

    // The files of the folders the character tables name, the icon sheets' aside: the game's code names most of those.
    let folders: HashSet<String> = (names.iter().chain(&listed))
        .map(|f| folder(f))
        .filter(|f| *f != folder(&atlas_path("")))
        .collect();
    let mut unused = (input.files)(&|name| folders.contains(&folder(name)));
    unused.retain(|f| !used.contains(&(f.archive_id, f.entry)));
    unused.sort_by(|a, b| a.name.cmp(&b.name));
    out.unused_found = unused.len();
    unused.truncate(SHOWN);
    out.unused = unused;

    lost.sort_by_key(|line| line.table);
    // Each table has its share of the list: one can name thousands of files that are not there.
    let of_tables = lost.chunk_by(|a, b| a.table == b.table);
    let share = (SHOWN / of_tables.clone().count().max(1)).max(20);
    for rows in of_tables {
        let (place, _, doc) = &input.tables[rows[0].table];
        // Its rows are named as the table itself shows them.
        let page = pages.at(place.entry);
        for line in rows.iter().take(share) {
            let table = out.tables.len();
            let row = at_row(doc, page, table, line.path.clone(), line.why.clone());
            out.broken.push(BrokenLink {
                files: line.files.iter().take(FILES).cloned().collect(),
                files_found: line.files.len(),
                ..row
            });
        }
        out.tables.push(Place {
            found: rows.len(),
            ..place.clone()
        });
    }
    tell(total, total);
    Ok(Some(out))
}

/// Tables of an old client, read.
pub(super) struct ClientTables {
    /// Each with its path in the client.
    pub(super) tables: Vec<(Place, String, TableDocument)>,
    pub(super) unread: Vec<Unread>,
    /// The path an entry has with the change list; none: it is deleted.
    pub(super) moved: HashMap<usize, Option<String>>,
    /// How many there are.
    count: usize,
    /// The code page each was read in.
    pub(super) pages: TablePages,
}

/// The tables of the client `id` whose path `wanted` says yes to; `None` once it was cancelled.
pub(super) fn client_tables(
    state: &AppState,
    (id, archive): (u64, &Arc<OpenArchive>),
    after: &changes::AfterSave<'_>,
    wanted: &dyn Fn(&str) -> bool,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<ClientTables>> {
    let shown = |path: &[u8]| in_client(&decode_ansi(path)).to_owned();
    let moved: HashMap<usize, Option<String>> = (after.moved.iter())
        .map(|(entry, path)| (*entry, path.as_deref().map(shown)))
        .collect();
    let (mut tables, mut unread) = (Vec::new(), Vec::new());
    let mut pages = TablePages::of_client(state, id);
    let mut all = list(state, id)?.tables;
    all.retain(|t| moved.get(&t.entry) != Some(&None));
    all.retain(|t| matches!(t.set, TableSet::Game | TableSet::Other) && wanted(&t.path));
    let count = all.len();
    for (done, table) in all.into_iter().enumerate() {
        tell(done, 2 * count);
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let place = Place {
            title: table.path.clone(),
            archive_id: Some(id),
            entry: table.entry,
            ..Place::default()
        };
        match table_told(state, archive, id, table.entry) {
            Ok((doc, page)) => {
                pages.read_in(table.entry, page);
                let now = moved.get(&table.entry).cloned().flatten();
                let path = now.unwrap_or_else(|| in_client(&table.path).to_owned());
                tables.push((place, path, doc));
            }
            Err(why) => unread.push(Unread {
                title: table.path,
                why,
            }),
        }
    }
    Ok(Some(ClientTables {
        tables,
        unread,
        moved,
        count,
        pages,
    }))
}

/// The files of the old client `id`: those its own tables name, and those of its model folders.
pub(crate) fn check_client(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<LinkCheck>> {
    with_client(state, id, cancel, tell, |input, pages, find, rest| {
        compare(input, pages, find, cancel, rest)
    })
}

/// The files each row of the client `id` names and where each is, for "what this uses" and "what uses this file"
/// ([`uses`]): the same tables, the same names and the same way of finding a file as [`check_client`].
pub(crate) fn client_links(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
) -> CommandResult<Option<uses::FileLinks>> {
    with_client(state, id, cancel, &mut |_, _| {}, |input, _, find, _| {
        uses::links(input, id, find, cancel)
    })
}

/// Reads the client's tables and hands them to `then` with the way a file of the client is found by its name.
fn with_client<T>(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
    then: impl FnOnce(
        Input,
        &TablePages,
        Find,
        &mut dyn FnMut(usize, usize),
    ) -> CommandResult<Option<T>>,
) -> CommandResult<Option<T>> {
    let archive = client(state, id)?;
    // Where the files are once the change list is saved, as the tables are read with it too.
    let staged = changes::looked_at(&archive, &changes::work_of(state, &archive)?)?.changes;
    let after = changes::after_save(archive.pack.client().index(), &staged);
    let Some(ClientTables {
        tables,
        unread,
        moved,
        count,
        pages,
    }) = client_tables(state, (id, &archive), &after, &|_| true, cancel, tell)?
    else {
        return Ok(None);
    };
    let shown = |path: &[u8]| in_client(&decode_ansi(path)).to_owned();
    // As `legacy_models::find` finds a name, under the root `data` too, but for many names. A file behind a later one
    // of its name has id 0, which no name has: "Check client" says so.
    let mut by_id: HashMap<u64, usize> = HashMap::new();
    let entries = (archive.pack.entries().iter().enumerate()).filter(|(_, e)| e.id != 0);
    for (entry, e) in entries.clone() {
        by_id.entry(e.id).or_insert(entry);
    }
    let files = |wanted: &dyn Fn(&str) -> bool| {
        let named = entries.clone().filter_map(|(entry, e)| {
            let name = match moved.get(&entry) {
                Some(now) => now.clone()?,
                None => archive.pack.display_name(entry),
            };
            wanted(&name).then_some(UnusedFile {
                archive_id: id,
                entry,
                name,
                size: e.size,
            })
        });
        named.collect()
    };
    let input = Input {
        tables,
        unread,
        files: Box::new(files),
        sdata: true,
        episode8: ani6::episode8(&archive).then(|| ani6::plays_ani6(&archive)),
        unopened: 0,
    };
    let mut by_name: HashMap<String, At> = (after.added.iter())
        .map(|(path, _)| (shown(path).to_ascii_lowercase(), ADDED))
        .collect();
    for (entry, now) in &moved {
        by_name.extend(now.iter().map(|n| (n.to_ascii_lowercase(), (id, *entry))));
    }
    let find = |names: &[String]| {
        let at = |name: &String| {
            let path = encode_ansi(name)?;
            let ids = ids_of(&path);
            let found = ids.iter().filter_map(|i| by_id.get(i));
            let entry = found.filter(|entry| !moved.contains_key(entry)).min();
            let entry = entry.map(|entry| (id, *entry));
            entry.or_else(|| by_name.get(&name.to_ascii_lowercase()).copied())
        };
        Ok(names.iter().map(at).collect())
    };
    let mut rest = |done: usize, of: usize| tell(count + done * count / of.max(1), 2 * count);
    then(input, &pages, &find, &mut rest)
}

fn summary(check: &LinkCheck) -> String {
    format!(
        "{} models and files looked up, {} not there, {} files not used by a table",
        check.checked, check.found, check.unused_found
    )
}

/// Looks for the files that the tables of the open old client `id` name and it does not have, and those that no table
/// names, as a job; its id.
#[tauri::command]
pub async fn files_check_client(app: AppHandle, id: u64) -> CommandResult<u64> {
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
#[path = "files_tests.rs"]
pub(super) mod tests;
