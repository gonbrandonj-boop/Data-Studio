//! The files a record's rows name, and the rows that name a file: what "What this uses" and "What uses this" show of
//! a client's files, beside the references by number ([`super::super::graph`]). The names come from the readers
//! Check files uses ([`studio_formats::tables::files`]) and a file is found as Check files finds it ([`super`]), so
//! the two never disagree. Nothing is taken from a name that merely looks alike, or from a number that happens to
//! match: a row names a file only where the game's own route from that row leads to it.
//!
//! A row names a file in two ways. Directly: an item's, a skill level's or a mall product's icon sheet, and a
//! character table's row its mesh, texture or clip. Through its model: an item, a monster or an NPC picks a record
//! of a character table (or a monster template, which picks one in turn), and that record's row names the files.
//! An item worn on the body draws its row of every body's own list, and a costume its six part rows of each body
//! an item wears it on ([`Uses::drawn_by`]): those rows' files are its files too.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;
use studio_formats::tables::characters::{item_uses, stem};
use studio_formats::tables::files::{By, Uses, named, picks, sheets};
use studio_formats::tables::icons::atlas_path;
use studio_formats::tables::model_choices::{Records, Source, records};
use studio_formats::tables::{Path, Step, TableDocument};

use super::super::links::{Place, Unread};
use super::{ADDED, At, Find, Input};
use crate::error::CommandResult;
use crate::legacy::ani6;

/// How many lines one answer carries; its counts are of all of them.
pub(crate) const MOST: usize = 300;
/// How many picks are followed from a row to the files: an item's wing names a monster template, which names a
/// record of a catalog.
const DEEP: usize = 3;

/// How a file a row names stands in the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileState {
    /// A file of the client has that name.
    Found,
    /// The client's change list adds it: it is not in the client's files until that list is saved.
    Added,
    /// It is not there, and the file the game takes in its place is.
    Fallback,
    Missing,
}

/// How a row's model stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelState {
    Found,
    /// The list it picks from was read and has no such record.
    Missing,
    /// The list it picks from is not in the client, or could not be read: nothing is known of the record.
    NotIndexed,
}

/// A file a row names.
struct Ref {
    table: u32,
    path: Path,
    file: String,
    at: Option<At>,
    /// The file the game takes when this one is not there, and where that is.
    fallback: Option<(String, Option<At>)>,
    sheet: bool,
}

/// The record of a list of models a row picks.
struct Picked {
    table: u32,
    path: Path,
    /// The list it picks from, in words, and that table when it was read.
    source: String,
    catalog: Option<u32>,
    list: &'static str,
    model: usize,
    /// The record's row in `catalog`, when the list was read and has it.
    row: Option<usize>,
    known: bool,
}

/// A row: its table, its list and its place there.
type RowAt = (u32, String, usize);

fn row_at(table: u32, path: &[Step]) -> Option<RowAt> {
    match path {
        [Step::Field(list), Step::Index(row), ..] => Some((table, list.clone(), *row)),
        _ => None,
    }
}

/// Every file reference of a client's tables.
pub(crate) struct FileLinks {
    pub(crate) tables: Vec<Place>,
    refs: Vec<Ref>,
    picks: Vec<Picked>,
    pub(crate) unread: Vec<Unread>,
    by_row: HashMap<RowAt, Vec<u32>>,
    picks_by_row: HashMap<RowAt, Vec<u32>>,
    /// The picks that lead to a row of a list of models.
    into_row: HashMap<RowAt, Vec<u32>>,
    /// The items and costumes that draw a row of a character table, beside the picks: who, the row, and the row
    /// in words.
    draws: Vec<(RowAt, RowAt, String)>,
    draws_from: HashMap<RowAt, Vec<u32>>,
    draws_into: HashMap<RowAt, Vec<u32>>,
    by_entry: HashMap<usize, Vec<u32>>,
}

/// What a file is, by the ending of its name: only a word for the list, never a way to find it.
fn what(file: &str, sheet: bool) -> &'static str {
    if sheet {
        return "icon sheet";
    }
    let ending = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ending.as_str() {
        "3dc" | "3do" | "smod" | "vani" => "model",
        "dds" | "tga" | "bmp" | "png" | "jpg" => "texture",
        "ani" | "mani" | "al0" => "animation",
        "wav" | "ogg" | "mp3" => "sound",
        "eft" => "effect",
        _ => "file",
    }
}

/// Reads the references of `input`; `None` once it was stopped.
pub(super) fn links(
    input: Input,
    client: u64,
    find: Find,
    cancel: &AtomicBool,
) -> CommandResult<Option<FileLinks>> {
    let docs: Vec<&TableDocument> = input.tables.iter().map(|t| &t.2).collect();
    // As the check of the files itself reads them (`files.rs`): Episode 8's own costume table goes by the row its
    // game takes.
    let newer = |at: usize| {
        (input.tables.get(at))
            .is_some_and(|t| super::in_client(&t.1).eq_ignore_ascii_case(super::EP8_COSTUMES))
    };
    let uses = Uses::read(&docs, input.sdata, &newer)?;
    let catalog = |source: &Source| {
        let by_id = |id: &[u8; 4]| input.tables.iter().position(|t| t.2.schema_id == *id);
        match source {
            Source::File(path) => input.tables.iter().position(|t| stem(&t.1) == stem(path)),
            Source::Monsters => by_id(b"MONS"),
            Source::Costumes => by_id(b"DLCL"),
        }
    };
    let (mut refs, mut picked) = (Vec::new(), Vec::new());
    let mut unread = input.unread;
    // The records of each list of models, by the number a model field names them by.
    let mut models: HashMap<(usize, &'static str), HashMap<usize, Option<usize>>> = HashMap::new();
    for (i, (place, path, doc)) in input.tables.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let table = i as u32;
        let parent = path.rsplit_once('\\').map_or("", |(parent, _)| parent);
        let mut read = || -> studio_formats::Result<()> {
            if let Some(files) = named(doc, parent)? {
                let clips = input.episode8.filter(|_| doc.schema_id == *b"ALT_");
                for mut row in files.rows {
                    // The client's game plays one folder's copy of a body's clip (Check files does the same).
                    if let Some(ani6) = clips {
                        row.file = ani6::played(ani6, row.file);
                    }
                    refs.push(Ref {
                        table,
                        path: row.path,
                        file: row.file,
                        at: None,
                        fallback: None,
                        sheet: false,
                    });
                }
            }
            for (path, cell) in sheets(doc)? {
                refs.push(Ref {
                    table,
                    path,
                    file: atlas_path(&cell.file),
                    at: None,
                    fallback: cell.fallback.as_deref().map(|f| (atlas_path(f), None)),
                    sheet: true,
                });
            }
            for (path, pick) in picks(doc, input.sdata, &uses)? {
                // A cloak's list is no table of rows.
                if pick.records == Records::Cloaks {
                    continue;
                }
                let source = match &pick.source {
                    Source::File(path) => path.clone(),
                    Source::Monsters => "the monster table".to_owned(),
                    Source::Costumes => "the costume table".to_owned(),
                };
                let list = pick.records.list().unwrap_or_default();
                let at = catalog(&pick.source);
                let found = match at {
                    Some(at) => {
                        let known = match models.entry((at, list)) {
                            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                            std::collections::hash_map::Entry::Vacant(e) => {
                                let of = &input.tables[at].2;
                                let all = records(pick.records, &of.schema, &of.root)?;
                                e.insert(all.into_iter().map(|r| (r.model, r.row)).collect())
                            }
                        };
                        known.get(&pick.model).copied()
                    }
                    None => None,
                };
                picked.push(Picked {
                    table,
                    path,
                    source,
                    catalog: at.map(|at| at as u32),
                    list,
                    model: pick.model,
                    row: found.flatten(),
                    known: found.is_some(),
                });
            }
            Ok(())
        };
        if let Err(e) = read() {
            unread.push(Unread {
                title: place.title.clone(),
                why: e.to_string(),
            });
        }
    }
    // The rows the items and the costumes draw of each body's own list.
    let mut draws: Vec<(RowAt, RowAt, String)> = Vec::new();
    let mut item_rows: HashMap<u64, Vec<RowAt>> = HashMap::new();
    for (i, (_, _, doc)) in input.tables.iter().enumerate() {
        if doc.schema_id == *b"ITEM" {
            for (row, item) in item_uses(doc).iter().enumerate() {
                let at = (i as u32, "items".to_owned(), row);
                item_rows.entry(item.key).or_default().push(at);
            }
        }
    }
    for (i, (_, path, doc)) in input.tables.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let list = match &doc.schema_id {
            b"MLT_" | b"ITM_" => "entries",
            b"MON_" => "records",
            _ => continue,
        };
        for (row, by) in uses.drawn_by(doc, path).unwrap_or_default() {
            let into = (i as u32, list.to_owned(), row);
            let (from, words) = match by {
                By::Item(key) => {
                    let rows = item_rows.get(&key).cloned().unwrap_or_default();
                    (rows, format!("row {row} of {path}"))
                }
                By::Costume(model) => {
                    let at = uses
                        .costume(model)
                        .map(|c| (c.doc as u32, "records".to_owned(), c.row));
                    (
                        at.into_iter().collect(),
                        format!("part row {row} of {path}"),
                    )
                }
            };
            draws.extend(
                from.into_iter()
                    .map(|from| (from, into.clone(), words.clone())),
            );
        }
    }
    // Each name is looked up once, as the game finds it.
    let mut names: Vec<String> = Vec::new();
    let mut place: HashMap<String, usize> = HashMap::new();
    let mut ask = |name: &str| {
        *place.entry(name.to_ascii_lowercase()).or_insert_with(|| {
            names.push(name.to_owned());
            names.len() - 1
        })
    };
    let asked: Vec<(usize, Option<usize>)> = (refs.iter())
        .map(|r| (ask(&r.file), r.fallback.as_ref().map(|(f, _)| ask(f))))
        .collect();
    let here = find(&names)?;
    for (r, (file, fallback)) in refs.iter_mut().zip(asked) {
        r.at = here[file];
        if let (Some((_, at)), Some(asked)) = (r.fallback.as_mut(), fallback) {
            *at = here[asked];
        }
    }
    let mut out = FileLinks {
        tables: input.tables.into_iter().map(|t| t.0).collect(),
        refs,
        picks: picked,
        unread,
        by_row: HashMap::new(),
        picks_by_row: HashMap::new(),
        into_row: HashMap::new(),
        draws,
        draws_from: HashMap::new(),
        draws_into: HashMap::new(),
        by_entry: HashMap::new(),
    };
    for (i, (from, into, _)) in out.draws.iter().enumerate() {
        out.draws_from
            .entry(from.clone())
            .or_default()
            .push(i as u32);
        out.draws_into
            .entry(into.clone())
            .or_default()
            .push(i as u32);
    }
    for (i, r) in out.refs.iter().enumerate() {
        if let Some(row) = row_at(r.table, &r.path) {
            out.by_row.entry(row).or_default().push(i as u32);
        }
        // A file is named by the rows that name it, and by those that name the file it stands in for.
        let fallback = r.fallback.as_ref().and_then(|(_, at)| *at);
        for (archive, entry) in [r.at, fallback].into_iter().flatten() {
            if archive == client && (archive, entry) != ADDED {
                out.by_entry.entry(entry).or_default().push(i as u32);
            }
        }
    }
    for (i, p) in out.picks.iter().enumerate() {
        if let Some(row) = row_at(p.table, &p.path) {
            out.picks_by_row.entry(row).or_default().push(i as u32);
        }
        if let (Some(catalog), Some(row)) = (p.catalog, p.row) {
            let into = (catalog, p.list.to_owned(), row);
            out.into_row.entry(into).or_default().push(i as u32);
        }
    }
    Ok(Some(out))
}

/// A file a row names, as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileLine {
    /// In the answer's `tables`: the table whose row names the file.
    pub table: usize,
    /// The row, and the field where one field holds the name.
    pub path: Path,
    pub what: &'static str,
    pub file: String,
    pub state: FileState,
    /// The file of the client that is it (or stands in for it), to open: its archive and entry.
    pub archive_id: Option<u64>,
    pub entry: Option<usize>,
    /// That file's own name in the client and the format it opens as, for whoever opens it.
    pub entry_name: Option<String>,
    pub format_id: Option<&'static str>,
    /// The file the game takes in its place, when that is what was found.
    pub fallback: Option<String>,
    /// The picks that lead from the record to the row that names the file, in words; none: its own row names it.
    pub through: Vec<String>,
}

/// A model a row picks, as a list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelLine {
    pub table: usize,
    pub path: Path,
    /// The list it picks from, in words.
    pub source: String,
    pub model: usize,
    pub state: ModelState,
    /// The list's table in the answer's `tables`, and the record's row there, to go to.
    pub catalog: Option<usize>,
    pub list: &'static str,
    pub row: Option<usize>,
}

/// The files and models the rows of a record name.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordFiles {
    pub tables: Vec<Place>,
    pub files: Vec<FileLine>,
    /// How many files there are; `files` holds the first of them.
    pub files_found: usize,
    pub missing: usize,
    pub models: Vec<ModelLine>,
    pub unread: Vec<Unread>,
    /// Every table was read, so what is listed is all there is by the routes followed.
    pub complete: bool,
}

/// A row that names a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserLine {
    pub table: usize,
    pub path: Path,
    /// It names the file itself; else it picks the model whose row does, by the picks in `through`.
    pub direct: bool,
    pub through: Vec<String>,
}

/// The rows that name a file of the client.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileUsers {
    pub tables: Vec<Place>,
    pub file: String,
    pub rows: Vec<UserLine>,
    pub found: usize,
    pub unread: Vec<Unread>,
    pub complete: bool,
}

impl FileLinks {
    /// The table read from the client's entry `entry`.
    pub(crate) fn table_of(&self, entry: usize) -> Option<u32> {
        let at = self.tables.iter().position(|t| t.entry == entry);
        at.map(|at| at as u32)
    }

    fn state(&self, r: &Ref) -> (FileState, Option<At>, Option<String>) {
        let open = |at: At| (at != ADDED).then_some(at);
        match (r.at, &r.fallback) {
            (Some(at), _) if at == ADDED => (FileState::Added, None, None),
            (Some(at), _) => (FileState::Found, open(at), None),
            (None, Some((name, Some(at)))) => (FileState::Fallback, open(*at), Some(name.clone())),
            (None, _) => (FileState::Missing, None, None),
        }
    }

    fn file_line(&self, at: u32, through: &[String]) -> FileLine {
        let r = &self.refs[at as usize];
        let (state, found, fallback) = self.state(r);
        FileLine {
            table: r.table as usize,
            path: r.path.clone(),
            what: what(&r.file, r.sheet),
            file: r.file.clone(),
            state,
            archive_id: found.map(|f| f.0),
            entry: found.map(|f| f.1),
            entry_name: None,
            format_id: None,
            fallback,
            through: through.to_vec(),
        }
    }

    fn pick_words(&self, p: &Picked) -> String {
        format!("model {} of {}", p.model, p.source)
    }

    /// What the rows `rows` name: their own files, the models they pick, and the files of those models' rows.
    pub(crate) fn of_rows(&self, rows: &[RowAt]) -> RecordFiles {
        let mut out = RecordFiles {
            tables: self.tables.clone(),
            unread: self.unread.clone(),
            complete: self.unread.is_empty(),
            ..RecordFiles::default()
        };
        let mut seen: HashSet<RowAt> = HashSet::new();
        let mut next: Vec<(RowAt, Vec<String>)> =
            rows.iter().map(|row| (row.clone(), Vec::new())).collect();
        let mut files: Vec<FileLine> = Vec::new();
        for _ in 0..=DEEP {
            let mut after = Vec::new();
            for (row, through) in next {
                if !seen.insert(row.clone()) {
                    continue;
                }
                let own = self.by_row.get(&row).map_or(&[][..], Vec::as_slice);
                files.extend(own.iter().map(|&at| self.file_line(at, &through)));
                let picks = self.picks_by_row.get(&row).map_or(&[][..], Vec::as_slice);
                for p in picks.iter().map(|&at| &self.picks[at as usize]) {
                    let state = match (p.catalog, p.known) {
                        (None, _) => ModelState::NotIndexed,
                        (Some(_), false) => ModelState::Missing,
                        (Some(_), true) => ModelState::Found,
                    };
                    out.models.push(ModelLine {
                        table: p.table as usize,
                        path: p.path.clone(),
                        source: p.source.clone(),
                        model: p.model,
                        state,
                        catalog: p.catalog.map(|c| c as usize),
                        list: p.list,
                        row: p.row,
                    });
                    if let (Some(catalog), Some(at)) = (p.catalog, p.row) {
                        let mut by = through.clone();
                        by.push(self.pick_words(p));
                        after.push(((catalog, p.list.to_owned(), at), by));
                    }
                }
                let draws = self.draws_from.get(&row).map_or(&[][..], Vec::as_slice);
                for (_, into, words) in draws.iter().map(|&at| &self.draws[at as usize]) {
                    let mut by = through.clone();
                    by.push(words.clone());
                    after.push((into.clone(), by));
                }
            }
            next = after;
        }
        // A list of models that could not be found leaves its files unknown.
        if out.models.iter().any(|m| m.state == ModelState::NotIndexed) {
            out.complete = false;
        }
        out.files_found = files.len();
        out.missing = (files.iter())
            .filter(|f| f.state == FileState::Missing)
            .count();
        // What is not there first: it is what there is to do.
        files.sort_by_key(|f| f.state != FileState::Missing);
        files.truncate(MOST);
        out.files = files;
        out
    }

    /// The rows that name the client's file `entry` (called `file`): those that name it themselves, and those
    /// that pick a model whose row does.
    pub(crate) fn users_of(&self, entry: usize, file: String) -> FileUsers {
        let mut rows: Vec<UserLine> = Vec::new();
        let mut seen: HashSet<(u32, Path)> = HashSet::new();
        let naming = self.by_entry.get(&entry).map_or(&[][..], Vec::as_slice);
        for r in naming.iter().map(|&at| &self.refs[at as usize]) {
            if seen.insert((r.table, r.path.clone())) {
                rows.push(UserLine {
                    table: r.table as usize,
                    path: r.path.clone(),
                    direct: true,
                    through: Vec::new(),
                });
            }
            // The rows that pick this row's model, and those that pick theirs.
            let Some(row) = row_at(r.table, &r.path) else {
                continue;
            };
            let mut next: Vec<(RowAt, Vec<String>)> = vec![(row, Vec::new())];
            let mut walked: HashSet<RowAt> = HashSet::new();
            for _ in 0..DEEP {
                let mut after = Vec::new();
                for (row, through) in next {
                    if !walked.insert(row.clone()) {
                        continue;
                    }
                    let into = self.into_row.get(&row).map_or(&[][..], Vec::as_slice);
                    for p in into.iter().map(|&at| &self.picks[at as usize]) {
                        let mut by = vec![self.pick_words(p)];
                        by.extend(through.iter().cloned());
                        if seen.insert((p.table, p.path.clone())) {
                            rows.push(UserLine {
                                table: p.table as usize,
                                path: p.path.clone(),
                                direct: false,
                                through: by.clone(),
                            });
                        }
                        after.extend(row_at(p.table, &p.path).map(|row| (row, by)));
                    }
                    let drawn = self.draws_into.get(&row).map_or(&[][..], Vec::as_slice);
                    for (from, _, words) in drawn.iter().map(|&at| &self.draws[at as usize]) {
                        let mut by = vec![words.clone()];
                        by.extend(through.iter().cloned());
                        let path = vec![Step::Field(from.1.clone()), Step::Index(from.2)];
                        if seen.insert((from.0, path.clone())) {
                            rows.push(UserLine {
                                table: from.0 as usize,
                                path,
                                direct: false,
                                through: by.clone(),
                            });
                        }
                        after.push((from.clone(), by));
                    }
                }
                next = after;
            }
        }
        let found = rows.len();
        rows.truncate(MOST);
        FileUsers {
            tables: self.tables.clone(),
            file,
            rows,
            found,
            unread: self.unread.clone(),
            complete: self.unread.is_empty(),
        }
    }

    /// How many file names, and how many picks and drawn rows, were read.
    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, usize) {
        (self.refs.len(), self.picks.len() + self.draws.len())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "uses_tests.rs"]
mod tests;
