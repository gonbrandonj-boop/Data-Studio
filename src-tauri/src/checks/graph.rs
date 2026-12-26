//! What the records of an old client's own tables name, and what names them: every reference the rules know
//! ([`studio_formats::tables::links::edges`]), kept by the record that holds it and by the record it names, so "what
//! uses this" and "what this uses" are answered without reading the tables again. A table is read as it is now: an open
//! one with its edits, else the change list's copy, else the pack's.
//!
//! It knows only what the rules call a reference. A table that could not be read, a target whose table the client does
//! not have, a map (named, never looked up) and a drop grade (the server's) are each said as what they are, never as
//! "nothing uses it": [`State`], [`Uses::unread`], [`Uses::gaps`]. It only reads.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use studio_formats::sdata::ep8_translations::language_texts;
use studio_formats::tables::labels::{KeyOf, Target, read_rows};
use studio_formats::tables::links::{edges, is_own_file};
use studio_formats::tables::relations::{Gap, gaps_of};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::texts::{TextAt, texts};
use studio_formats::tables::{RootRules, Step, TableDocument, rules_for};
use tauri::AppHandle;

use super::files::uses::{FileLinks, FileUsers, RecordFiles};
use super::links::{BrokenLink, Place, Unread, at_row};
use super::maps::{MapNames, MapRefs, RecordMaps};
use super::start;
use crate::error::{CommandError, CommandResult};
use crate::labels::{Table, names_in};
use crate::legacy::route::page_of::{PageAt, PageFrom, TablePages};
use crate::legacy::tables::{TableSet, list};
use crate::state::AppState;

const LABEL: &str = "Index what refers to what";
/// The event that carries a finished index's numbers ([`Built`]).
const EVENT: &str = "graph-built";
/// The lines of one list sent to the window; its count says how many there are.
pub(crate) const SHOWN: usize = 500;
/// The records one impact follows before it says that it stopped.
pub(crate) const MOST_REACHED: usize = 20_000;

/// A record: what it is and its key there.
pub(crate) type Node = (Target, u64);

/// A table to read, or why it could not be.
pub(crate) type Read = (Place, Result<TableDocument, String>);

/// The texts of a table in a language it is not opened in: the language, its file's name, and the texts at the fields
/// of the table's rows they go to, or why the file could not be read.
pub(crate) struct Language {
    pub name: String,
    pub file: String,
    pub texts: Result<Vec<TextAt>, String>,
}

/// The other languages of a table that is being read ([`Graph::of`]).
pub(crate) type Languages<'a> = &'a dyn Fn(&Place, &TableDocument) -> Vec<Language>;

/// No other language: a table's texts are those it holds.
#[cfg(test)]
pub(crate) fn one_language(_: &Place, _: &TableDocument) -> Vec<Language> {
    Vec::new()
}

/// A row that holds references: a root list's row, labelled as the check of links labels one.
struct Holder {
    table: u32,
    list: Box<str>,
    row: u32,
    key: Option<Box<str>>,
    held: Option<Box<str>>,
    name: Option<Box<str>>,
    /// The record the row is, when ids elsewhere name such rows.
    node: Option<Node>,
}

/// Whether the rows of the records an impact is asked of are removed, taking what they hold with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gone {
    /// They stay: their number changes.
    No,
    /// Every row that is one of the records goes, in whatever table.
    Everywhere,
    /// Their rows in this table go ([`Graph::table_at`]): a row of another table that is the same record stays.
    From(usize),
}

/// One reference: who holds it, where in that row, and what it names.
struct Link {
    holder: u32,
    /// The path below the row, `/` between steps: a field's name, a place as its number.
    rest: Box<str>,
    to: Node,
}

/// One text of a row.
struct Text {
    holder: u32,
    /// The path below the row, as a [`Link`]'s.
    rest: Box<str>,
    /// In [`Graph::languages`]; 0 is the language the table opens in.
    language: u16,
    text: Box<str>,
}

/// A record's own row: the table, the list of it and the row's place in that list as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRow {
    pub table: Place,
    pub list: String,
    pub row: u32,
}

/// How a reference stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// A row answers it.
    Found,
    /// The table it names was read and has no such row.
    Missing,
    /// The table it names is not in the client or could not be read: nothing is known of the row.
    NotIndexed,
    /// A map: its number is named, and no table of the client says which maps there are.
    NamedOnly,
    /// A drop grade: the server's items have it, not the client's.
    NotConnected,
}

/// Everything read from one client.
#[derive(Default)]
pub(crate) struct Graph {
    pub tables: Vec<Place>,
    pub unread: Vec<Unread>,
    /// The rows there are, by what they are, each with its name (empty when it has none).
    all: HashMap<Target, HashMap<u64, String>>,
    /// Each table's own rows: a table's references are looked up in its own lists first, as the check of links does.
    own: Vec<HashMap<Target, HashSet<u64>>>,
    holders: Vec<Holder>,
    links: Vec<Link>,
    /// The references to each record, and those each record's rows hold.
    into: HashMap<Node, Vec<u32>>,
    out: HashMap<Node, Vec<u32>>,
    /// Where each record's own rows are: the table, its list and the row's place there. More than one: the
    /// client holds the number twice.
    homes: HashMap<Node, Vec<(u32, &'static str, u32)>>,
    /// The languages texts were read in: the first is "", the one each table opens in.
    languages: Vec<Box<str>>,
    texts: Vec<Text>,
}

/// The rows of the table being read that hold something, each made a [`Holder`] once.
struct Rows<'a> {
    doc: &'a TableDocument,
    page: CodePage,
    table: usize,
    rules: &'a RootRules,
    /// The records its rows are, by list and place.
    nodes: HashMap<(&'static str, usize), Node>,
    made: HashMap<(String, usize), u32>,
}

impl Rows<'_> {
    /// The holder of the row `path` is in, and the path below that row.
    fn holder<'p>(&mut self, out: &mut Vec<Holder>, path: &'p [Step]) -> (u32, &'p [Step]) {
        let (list, row, below) = match path {
            [Step::Field(list), Step::Index(row), below @ ..] => (list.clone(), *row, below),
            whole => (String::new(), 0, whole),
        };
        let holder = *self.made.entry((list.clone(), row)).or_insert_with(|| {
            let at = at_row(
                self.doc,
                self.page,
                self.table,
                path.to_vec(),
                String::new(),
            );
            let node = self.rules.rows.iter().find(|r| r.field == list);
            let node = node.and_then(|r| self.nodes.get(&(r.field, row)).copied());
            out.push(Holder {
                table: self.table as u32,
                list: list.as_str().into(),
                row: row as u32,
                key: at.key.map(Into::into),
                held: at.held.map(Into::into),
                name: at.name.map(Into::into),
                node,
            });
            (out.len() - 1) as u32
        });
        (holder, below)
    }
}

fn rest_of(path: &[Step]) -> Box<str> {
    let step = |s: &Step| match s {
        Step::Field(f) => f.clone(),
        Step::Index(i) => i.to_string(),
    };
    path.iter().map(step).collect::<Vec<_>>().join("/").into()
}

/// The inverse of [`rest_of`]: no field of a table is named by digits alone.
fn steps_of(rest: &str) -> Vec<Step> {
    let step = |s: &str| match s.parse::<usize>() {
        Ok(i) => Step::Index(i),
        Err(_) => Step::Field(s.to_owned()),
    };
    rest.split('/')
        .filter(|s| !s.is_empty())
        .map(step)
        .collect()
}

impl Graph {
    /// Reads `read`, one table after the other; `None` once `stop` says so.
    pub(crate) fn of(
        read: Vec<Read>,
        pages: impl PageAt,
        languages: Languages,
        stop: &dyn Fn() -> bool,
        tell: &mut dyn FnMut(usize, usize),
    ) -> CommandResult<Option<Self>> {
        let mut out = Self::default();
        out.languages.push("".into());
        let count = read.len();
        for (done, (place, doc)) in read.into_iter().enumerate() {
            tell(done, count);
            if stop() {
                return Ok(None);
            }
            let doc = match doc {
                Ok(doc) => doc,
                Err(why) => {
                    let title = place.title;
                    out.unread.push(Unread { title, why });
                    continue;
                }
            };
            let Some(rules) = rules_for(&doc.schema_id) else {
                continue;
            };
            let table = out.tables.len();
            // Its names and texts are shown as the table itself shows them.
            let page = pages.at(place.entry);
            let others = languages(&place, &doc);
            out.tables.push(place);
            // The records its rows are.
            let mut own: HashMap<Target, HashSet<u64>> = HashMap::new();
            let mut nodes: HashMap<(&'static str, usize), Node> = HashMap::new();
            for rows in rules.rows {
                let Some((target, key_of)) = rows.names else {
                    continue;
                };
                let read = read_rows(&doc, rows.field, key_of, &[], &[])?;
                if read.is_empty() {
                    continue;
                }
                let keys = own.entry(target).or_default();
                let all = out.all.entry(target).or_default();
                for (at, row) in read.iter().enumerate() {
                    keys.insert(row.key);
                    all.entry(row.key).or_default();
                    nodes.insert((rows.field, at), (target, row.key));
                    let home = (table as u32, rows.field, at as u32);
                    out.homes.entry((target, row.key)).or_default().push(home);
                }
            }
            // A costume is its row of the costume table, by `index` ([`Target::Costume`]); the rules give that list
            // no name of its own, so it is read here.
            if doc.schema_id == *b"DLCL" {
                let read = read_rows(&doc, "records", KeyOf::Field("index"), &[], &[])?;
                if !read.is_empty() {
                    let keys = own.entry(Target::Costume).or_default();
                    let all = out.all.entry(Target::Costume).or_default();
                    for (at, row) in read.iter().enumerate() {
                        keys.insert(row.key);
                        all.entry(row.key).or_default();
                        let home = (table as u32, "records", at as u32);
                        out.homes
                            .entry((Target::Costume, row.key))
                            .or_default()
                            .push(home);
                    }
                }
            }
            let of = |t: &Table| *t.schema_id() == doc.schema_id;
            if let Some(names) = Table::ALL.into_iter().find(of) {
                // The rows themselves were read above, so what names them is still found; only their names are
                // not shown.
                let named = names_in(&doc, names, page).unwrap_or_else(|why| {
                    tracing::warn!("the names of {} were not read: {why}", doc.root_name());
                    Default::default()
                });
                for (target, names) in named {
                    let all = out.all.entry(target).or_default();
                    for (key, name) in names {
                        // The first table that names a row names it, as the game's lookups take the first.
                        let kept = all.entry(key).or_default();
                        if kept.is_empty() {
                            *kept = name;
                        }
                    }
                }
            }
            out.own.push(own);
            let Some(found) = edges(&doc, rules, stop)? else {
                return Ok(None);
            };
            let mut rows = Rows {
                doc: &doc,
                page,
                table,
                rules,
                nodes,
                made: HashMap::new(),
            };
            for edge in found {
                // A place in a list of the same file is no record of the client's.
                if is_own_file(edge.target) {
                    continue;
                }
                let (holder, below) = rows.holder(&mut out.holders, &edge.path);
                out.links.push(Link {
                    holder,
                    rest: rest_of(below),
                    to: (edge.target, edge.key),
                });
            }
            let Some(own_texts) = texts(&doc, rules, page, stop)? else {
                return Ok(None);
            };
            let mut keep = |out: &mut Self, language: u16, found: Vec<TextAt>| {
                for text in found {
                    let (holder, below) = rows.holder(&mut out.holders, &text.path);
                    out.texts.push(Text {
                        holder,
                        rest: rest_of(below),
                        language,
                        text: text.text.into(),
                    });
                }
            };
            keep(&mut out, 0, own_texts);
            for other in others {
                match other.texts {
                    Ok(found) => {
                        let known = out.languages.iter().position(|l| **l == *other.name);
                        let language = known.unwrap_or_else(|| {
                            out.languages.push(other.name.as_str().into());
                            out.languages.len() - 1
                        });
                        keep(&mut out, language as u16, found);
                    }
                    Err(why) => out.unread.push(Unread {
                        title: other.file,
                        why,
                    }),
                }
            }
        }
        tell(count, count);
        for (at, link) in out.links.iter().enumerate() {
            out.into.entry(link.to).or_default().push(at as u32);
            if let Some(node) = out.holders[link.holder as usize].node {
                out.out.entry(node).or_default().push(at as u32);
            }
        }
        out.holders.shrink_to_fit();
        out.links.shrink_to_fit();
        out.texts.shrink_to_fit();
        Ok(Some(out))
    }

    pub(crate) fn links(&self) -> usize {
        self.links.len()
    }

    pub(crate) fn texts(&self) -> usize {
        self.texts.len()
    }

    /// The path of row `holder`, then `rest` below it.
    fn path(&self, holder: &Holder, rest: &str) -> Vec<Step> {
        let mut path = match &*holder.list {
            "" => Vec::new(),
            list => vec![
                Step::Field(list.to_owned()),
                Step::Index(holder.row as usize),
            ],
        };
        path.extend(steps_of(rest));
        path
    }

    fn place(&self, holder: &Holder, rest: &str) -> BrokenLink {
        BrokenLink {
            table: holder.table as usize,
            path: self.path(holder, rest),
            key: holder.key.as_deref().map(str::to_owned),
            held: holder.held.as_deref().map(str::to_owned),
            name: holder.name.as_deref().map(str::to_owned),
            why: String::new(),
            files: Vec::new(),
            files_found: 0,
            npc: None,
            severity: None,
        }
    }

    /// The texts that hold `typed`, letters compared without their case: those that hold it whole first, then those
    /// that hold each of its words, each in the order read; `most` at most. `language`: only texts of that language
    /// ("" is the one a table opens in).
    pub(crate) fn find_text(&self, typed: &str, language: Option<&str>, most: usize) -> Texts {
        let phrase: Vec<char> = typed.chars().map(low).collect();
        let words: Vec<Vec<char>> = (typed.split_whitespace())
            .map(|w| w.chars().map(low).collect())
            .collect();
        let only = language.map(|l| self.languages.iter().position(|have| **have == *l));
        let mut whole = Vec::new();
        let mut parts = Vec::new();
        let mut found = 0;
        if !phrase.is_empty() && only != Some(None) {
            for (at, text) in self.texts.iter().enumerate() {
                if only
                    .flatten()
                    .is_some_and(|l| l != usize::from(text.language))
                {
                    continue;
                }
                if let Some(start) = find_low(&text.text, &phrase) {
                    found += 1;
                    if whole.len() < most {
                        whole.push((at, start));
                    }
                } else if words.len() > 1
                    && let Some(start) = find_low(&text.text, &words[0])
                    && words[1..].iter().all(|w| find_low(&text.text, w).is_some())
                {
                    found += 1;
                    if parts.len() < most {
                        parts.push((at, start));
                    }
                }
            }
        }
        let hit = |(at, start): (usize, usize), whole: bool| {
            let text = &self.texts[at];
            let holder = &self.holders[text.holder as usize];
            let field = text.rest.rsplit('/').find(|s| s.parse::<usize>().is_err());
            TextHit {
                at: self.place(holder, &text.rest),
                holder: holder.node.map(|n| self.seen(n)),
                language: self.languages[usize::from(text.language)].to_string(),
                field: field.unwrap_or_default().to_owned(),
                snippet: snippet(&text.text, start, phrase.len()),
                whole,
            }
        };
        let hits: Vec<TextHit> = (whole.into_iter().map(|h| hit(h, true)))
            .chain(parts.into_iter().map(|h| hit(h, false)))
            .take(most)
            .collect();
        Texts {
            more: found > hits.len(),
            hits,
            found,
            searched: self.texts.len(),
            languages: self.languages.iter().map(|l| l.to_string()).collect(),
            tables: self.tables.clone(),
            unread: self.unread.clone(),
        }
    }

    /// The records there are, of every kind.
    pub(crate) fn records(&self) -> usize {
        self.all.values().map(HashMap::len).sum()
    }

    /// How `link` stands, looked up as the check of links looks one up: in its own table's rows of the target when it
    /// has any, else in every table's.
    fn state(&self, link: &Link) -> State {
        let (target, key) = link.to;
        match target {
            Target::Map => return State::NamedOnly,
            Target::Grade => return State::NotConnected,
            _ => {}
        }
        let table = self.holders[link.holder as usize].table as usize;
        let there = match self.own.get(table).and_then(|own| own.get(&target)) {
            Some(own) => own.contains(&key),
            None => match self.all.get(&target) {
                Some(all) => all.contains_key(&key),
                None => return State::NotIndexed,
            },
        };
        if there { State::Found } else { State::Missing }
    }

    /// How a reference to `node` from outside the client's tables stands (a map's): looked up in every table's rows.
    pub(crate) fn stands(&self, node: Node) -> State {
        match node.0 {
            Target::Map => State::NamedOnly,
            Target::Grade => State::NotConnected,
            target => match self.all.get(&target) {
                None => State::NotIndexed,
                Some(all) if all.contains_key(&node.1) => State::Found,
                Some(_) => State::Missing,
            },
        }
    }

    /// The texts of the record `node`: every text field of its rows, in each language that was read for its
    /// table. A language whose file was read and holds no text for a field that another language has is said as
    /// missing, never left out.
    pub(crate) fn texts_of(&self, node: Node) -> RecordTexts {
        // The languages each table has texts in, and this record's texts by row and field.
        let mut spoken: HashMap<u32, Vec<u16>> = HashMap::new();
        let mut own: Vec<OwnText<'_>> = Vec::new();
        let mut at: HashMap<(u32, &str), usize> = HashMap::new();
        for text in &self.texts {
            let holder = &self.holders[text.holder as usize];
            let languages = spoken.entry(holder.table).or_default();
            if !languages.contains(&text.language) {
                languages.push(text.language);
            }
            if holder.node != Some(node) {
                continue;
            }
            let line = *at.entry((text.holder, &*text.rest)).or_insert_with(|| {
                own.push((text.holder, &*text.rest, Vec::new()));
                own.len() - 1
            });
            own[line].2.push((text.language, &*text.text));
        }
        let name = |language: u16| self.languages[usize::from(language)].to_string();
        let (mut lines, mut missing) = (Vec::new(), 0);
        for (holder, rest, have) in own {
            let holder = &self.holders[holder as usize];
            let mut languages = spoken.get(&holder.table).cloned().unwrap_or_default();
            languages.sort_unstable();
            let field = rest.rsplit('/').find(|s| s.parse::<usize>().is_err());
            let texts = languages.into_iter().map(|language| {
                let text = have.iter().find(|(l, _)| *l == language).map(|(_, t)| *t);
                missing += usize::from(text.is_none());
                TextIn {
                    language: name(language),
                    text: text.map(|t| snippet(t, 0, TEXT_SHOWN)),
                }
            });
            lines.push(TextLine {
                at: self.place(holder, rest),
                field: field.unwrap_or_default().to_owned(),
                texts: texts.collect(),
            });
        }
        let found = lines.len();
        lines.truncate(MOST_TEXT_LINES);
        RecordTexts {
            tables: self.tables.clone(),
            lines,
            found,
            missing,
            unread: self.unread.clone(),
        }
    }

    /// The table of the client at the pack entry `entry`, among those read.
    pub(crate) fn table_at(&self, entry: usize) -> Option<usize> {
        self.tables.iter().position(|t| t.entry == entry)
    }

    /// What a reference held in the table `table` would find if it named `node`: looked up where [`Graph::state`]
    /// looks one up, in that table's own rows of the kind when it has any, else in every table's.
    pub(crate) fn would_find(&self, table: usize, node: Node) -> Finds {
        let (target, key) = node;
        if matches!(target, Target::Map | Target::Grade) {
            return Finds::NotLookedUp;
        }
        let own = self.own.get(table).and_then(|own| own.get(&target));
        let homes = self.homes.get(&node).map_or(&[][..], Vec::as_slice);
        let rows = match own {
            Some(own) if !own.contains(&key) => {
                return match self
                    .all
                    .get(&target)
                    .is_some_and(|all| all.contains_key(&key))
                {
                    true => Finds::OnlyElsewhere,
                    false => Finds::Nothing,
                };
            }
            Some(_) => homes.iter().filter(|h| h.0 as usize == table).count(),
            None => match self.all.get(&target) {
                None => return Finds::NotIndexed,
                Some(all) if !all.contains_key(&key) => return Finds::Nothing,
                Some(_) => homes.len(),
            },
        };
        match rows {
            0 | 1 => Finds::One,
            rows => Finds::Several(rows),
        }
    }

    /// How many rows of the table `table` are the record `node`.
    pub(crate) fn rows_in(&self, node: Node, table: usize) -> usize {
        let rows = self.homes.get(&node).map_or(&[][..], Vec::as_slice);
        rows.iter().filter(|home| home.0 as usize == table).count()
    }

    /// The rows the record `node` is, in the order the client's tables were read: the first is the one the
    /// game's lookups take.
    pub(crate) fn homes(&self, node: Node) -> Vec<RecordRow> {
        let rows = self.homes.get(&node).map(Vec::as_slice).unwrap_or_default();
        rows.iter()
            .map(|(table, list, row)| RecordRow {
                table: self.tables[*table as usize].clone(),
                list: (*list).to_owned(),
                row: *row,
            })
            .collect()
    }

    pub(crate) fn seen(&self, node: Node) -> Seen {
        let row = self.all.get(&node.0).and_then(|rows| rows.get(&node.1));
        Seen {
            target: node.0,
            key: node.1,
            name: row.filter(|n| !n.is_empty()).cloned(),
            there: row.is_some(),
        }
    }

    fn line(&self, at: u32) -> Line {
        let link = &self.links[at as usize];
        let holder = &self.holders[link.holder as usize];
        Line {
            at: self.place(holder, &link.rest),
            holder: holder.node.map(|n| self.seen(n)),
            to: self.seen(link.to),
            state: self.state(link),
        }
    }

    /// Every reference to `node`, up to `most` of them, and how many there are.
    pub(crate) fn lines_into(&self, node: Node, most: usize) -> (usize, Vec<Line>) {
        let of = self.into.get(&node).map_or(&[][..], Vec::as_slice);
        let lines = of.iter().take(most).map(|&l| self.line(l)).collect();
        (of.len(), lines)
    }

    /// The records that are named and are not there, each with how many references name it and the tables those are
    /// in ([`Graph::tables`]), the most named first; up to `most` of them, and whether there are more.
    pub(crate) fn missing_records(&self, most: usize) -> (Vec<(Seen, usize, Vec<usize>)>, bool) {
        let mut by: HashMap<Node, (usize, Vec<usize>)> = HashMap::new();
        for link in self
            .links
            .iter()
            .filter(|l| self.state(l) == State::Missing)
        {
            let of = by.entry(link.to).or_default();
            of.0 += 1;
            let table = self.holders[link.holder as usize].table as usize;
            if !of.1.contains(&table) {
                of.1.push(table);
            }
        }
        let mut all: Vec<_> = by.into_iter().collect();
        let order = |n: &Node| (n.0 as u8, n.1);
        all.sort_by(|(a, (an, _)), (b, (bn, _))| bn.cmp(an).then(order(a).cmp(&order(b))));
        let more = all.len() > most;
        let shown = all.into_iter().take(most);
        let records = shown.map(|(node, (refs, tables))| (self.seen(node), refs, tables));
        (records.collect(), more)
    }

    /// What `node` names and what names it: the first [`SHOWN`] lines of each, and how many there are.
    pub(crate) fn uses(&self, node: Node) -> Uses {
        let lines = |of: Option<&Vec<u32>>| -> (usize, Vec<Line>) {
            let of = of.map_or(&[][..], Vec::as_slice);
            (
                of.len(),
                of.iter().take(SHOWN).map(|&l| self.line(l)).collect(),
            )
        };
        let (out_found, out) = lines(self.out.get(&node));
        let (into_found, into) = lines(self.into.get(&node));
        let mut tables = self.tables.clone();
        for line in out.iter().chain(&into) {
            tables[line.at.table].found += 1;
        }
        let gaps = gaps_of(node.0);
        Uses {
            node: self.seen(node),
            complete: self.unread.is_empty() && gaps.is_empty(),
            tables,
            out,
            out_found,
            into,
            into_found,
            unread: self.unread.clone(),
            gaps,
        }
    }

    /// What a change of `node` (its number changed) reaches: the references to it, then the references to the
    /// records that hold those, and so on, each record once at its nearest.
    pub(crate) fn impact(&self, node: Node) -> Impact {
        self.impact_of(&[node], Gone::No)
    }

    /// [`Graph::impact`] for several records changed together. `gone`: their rows are removed, so what those rows
    /// themselves hold goes with them and is not counted as left behind.
    pub(crate) fn impact_of(&self, nodes: &[Node], gone: Gone) -> Impact {
        // One kind's gaps once, however many of its records are given.
        let mut gaps: Vec<Gap> = Vec::new();
        let mut kinds = HashSet::new();
        for node in nodes.iter().filter(|node| kinds.insert(node.0)) {
            for gap in gaps_of(node.0) {
                if !gaps.iter().any(|g| g.what == gap.what) {
                    gaps.push(gap);
                }
            }
        }
        let mut out = Impact {
            node: nodes.first().map(|&n| self.seen(n)).unwrap_or_default(),
            tables: self.tables.clone(),
            unread: self.unread.clone(),
            gaps,
            ..Impact::default()
        };
        let mut reached: HashSet<Node> = nodes.iter().copied().collect();
        out.nodes = reached.len();
        let first: HashSet<Node> = reached.clone();
        let mut next: VecDeque<(Node, u32, Vec<Node>)> = VecDeque::new();
        let mut given = HashSet::new();
        for &node in nodes.iter().filter(|&&node| given.insert(node)) {
            next.push_back((node, 1, Vec::new()));
        }
        while let Some((of, depth, through)) = next.pop_front() {
            for &at in self.into.get(&of).map_or(&[][..], Vec::as_slice) {
                let link = &self.links[at as usize];
                let holder = &self.holders[link.holder as usize];
                let one_of_them = holder.node.is_some_and(|node| first.contains(&node));
                // A row of another table that is the same record stays, and so does what it names.
                let goes = match gone {
                    Gone::No => false,
                    Gone::Everywhere => one_of_them,
                    Gone::From(table) => one_of_them && holder.table as usize == table,
                };
                if goes {
                    continue;
                }
                let severity = match depth {
                    1 => Severity::Breaks,
                    _ => Severity::Follows,
                };
                match severity {
                    Severity::Breaks => out.breaks += 1,
                    _ => out.follows += 1,
                }
                if out.hits.len() < SHOWN {
                    let line = self.line(at);
                    out.tables[line.at.table].found += 1;
                    out.hits.push(Hit {
                        line,
                        depth,
                        level: severity,
                        through: through.iter().map(|&n| self.seen(n)).collect(),
                    });
                }
                let Some(holder) = self.holders[link.holder as usize].node else {
                    continue;
                };
                if reached.len() >= MOST_REACHED {
                    out.cut = true;
                    continue;
                }
                if reached.insert(holder) {
                    let mut through = through.clone();
                    through.push(holder);
                    next.push_back((holder, depth + 1, through));
                }
            }
        }
        out.records = reached.len() - out.nodes;
        out.complete = out.unread.is_empty() && out.gaps.is_empty() && !out.cut;
        out
    }

    /// Every reference, in the order it was read.
    #[cfg(test)]
    pub(crate) fn every(&self) -> impl Iterator<Item = Line> + '_ {
        (0..self.links.len()).map(|at| self.line(at as u32))
    }

    /// The references that lead nowhere, by table: what the check of links would list as broken.
    #[cfg(test)]
    pub(crate) fn missing(&self) -> Vec<Line> {
        let missing = |(at, link): (usize, &Link)| {
            (self.state(link) == State::Missing).then(|| self.line(at as u32))
        };
        self.links.iter().enumerate().filter_map(missing).collect()
    }
}

/// What a reference of one table would find if it named a record ([`Graph::would_find`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Finds {
    /// One row.
    One,
    /// This many rows hold the number where the reference looks: which of them it finds is the game's to say.
    Several(usize),
    /// No row where the reference looks, though a row of another table of the client holds the number: the table
    /// looks its references of this kind up in its own rows.
    OnlyElsewhere,
    /// No row of the client.
    Nothing,
    /// No table of that kind was read.
    NotIndexed,
    /// A map or a drop grade: never looked up.
    NotLookedUp,
}

impl Finds {
    /// Why a reference cannot be made to name the record, in words; `None`: it can.
    pub(crate) fn refusal(self) -> Option<String> {
        match self {
            Self::One => None,
            Self::Several(rows) => Some(format!(
                "{rows} rows hold that number where this reference looks: which of them it would find is not \
                 established. Give one of them the number alone first"
            )),
            Self::OnlyElsewhere => Some(
                "this table looks such a reference up in its own rows, and none of them is that record: a row of \
                 another table is, which this reference does not reach"
                    .to_owned(),
            ),
            Self::Nothing => Some("no row of this client is that record".to_owned()),
            Self::NotIndexed => Some(
                "no table of that kind was read in this client: whether the record is there is not known"
                    .to_owned(),
            ),
            Self::NotLookedUp => Some(
                "a reference of this kind is never looked up, so nothing says that record is there".to_owned(),
            ),
        }
    }
}

/// A letter without its case, as a search compares letters.
fn low(c: char) -> char {
    match c.is_ascii() {
        true => c.to_ascii_lowercase(),
        false => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Where `needle`, which is lower case, starts in `hay`, in bytes; letters are compared without their case.
fn find_low(hay: &str, needle: &[char]) -> Option<usize> {
    let (&first, rest) = needle.split_first()?;
    if needle.iter().all(char::is_ascii) {
        // Bytes: an ASCII letter is one byte, and no byte of a longer letter is one.
        let bytes = hay.as_bytes();
        let last = bytes.len().checked_sub(needle.len())?;
        let is = |at: usize| {
            let same = |(b, c): (&u8, &char)| b.to_ascii_lowercase() == *c as u8;
            bytes[at..at + needle.len()].iter().zip(needle).all(same)
        };
        return (0..=last).find(|&at| bytes[at].to_ascii_lowercase() == first as u8 && is(at));
    }
    hay.char_indices().find_map(|(at, c)| {
        let mut after = hay[at + c.len_utf8()..].chars().map(low);
        (low(c) == first && rest.iter().all(|want| after.next() == Some(*want))).then_some(at)
    })
}

/// The letters a line of a found text shows before what was found, and from it on.
const BEFORE: usize = 30;
const FROM: usize = 90;

/// `text` around the `len` letters found at byte `start`, on one line; an ellipsis where it is cut.
fn snippet(text: &str, start: usize, len: usize) -> String {
    let before = text[..start].chars().rev().take(BEFORE).count();
    let from = text[..start].chars().count() - before;
    let shown: String = (text.chars().skip(from).take(before + len.max(1) + FROM))
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let cut = from + shown.chars().count() < text.chars().count();
    format!(
        "{}{}{}",
        if from > 0 { "…" } else { "" },
        shown.trim(),
        if cut { "…" } else { "" }
    )
}

/// A text found: its row (told as the check of links tells a row), the record that row is, and the line to show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextHit {
    #[serde(flatten)]
    pub at: BrokenLink,
    pub holder: Option<Seen>,
    /// The language of the file it is from; empty for the one its table opens in.
    pub language: String,
    /// The field it is in.
    pub field: String,
    pub snippet: String,
    /// It holds what was typed as it was typed, not only each word of it.
    pub whole: bool,
}

/// The texts a search found in one client.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Texts {
    pub hits: Vec<TextHit>,
    /// More texts answer than `hits` holds; `found` is how many.
    pub more: bool,
    pub found: usize,
    /// The texts looked through.
    pub searched: usize,
    pub languages: Vec<String>,
    pub tables: Vec<Place>,
    /// The tables and language files that could not be read: their texts were not searched.
    pub unread: Vec<Unread>,
}

/// A record as a list names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    pub target: Target,
    pub key: u64,
    /// Its own name, when it has one.
    pub name: Option<String>,
    /// Whether a row of the client is it.
    pub there: bool,
}

/// One reference in a list: the row that holds it (told as the check of links tells a row), the record that row is,
/// the record it names, and how it stands.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    #[serde(flatten)]
    pub at: BrokenLink,
    pub holder: Option<Seen>,
    pub to: Seen,
    pub state: State,
}

/// What a record names and what names it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Uses {
    pub node: Seen,
    /// Every table read, each with how many of the lines below are in it.
    pub tables: Vec<Place>,
    /// What its own rows name.
    pub out: Vec<Line>,
    pub out_found: usize,
    /// What names it.
    pub into: Vec<Line>,
    pub into_found: usize,
    /// The tables that could not be read: what they name is not known.
    pub unread: Vec<Unread>,
    /// What the studio has no rule for, or cannot see from the client: never counted above.
    pub gaps: Vec<Gap>,
    /// Nothing is unread and nothing is left out: only then is "none" the whole answer.
    pub complete: bool,
}

/// How a change reaches a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// It names the changed record itself: after the change the reference leads nowhere.
    Breaks,
    /// It names a record that breaks, or one that follows such a record.
    Follows,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    #[serde(flatten)]
    pub line: Line,
    /// 1: it names the changed record.
    pub depth: u32,
    /// How the change reaches it. Not named `severity`: the line's own row has a field of that name.
    pub level: Severity,
    /// The records between the changed one and this line's, nearest first.
    pub through: Vec<Seen>,
}

/// What a change of one record reaches.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Impact {
    /// The changed record; the first of them when several change together ([`Impact::nodes`]).
    pub node: Seen,
    /// How many records change together.
    pub nodes: usize,
    pub tables: Vec<Place>,
    /// The first [`SHOWN`], nearest first.
    pub hits: Vec<Hit>,
    pub breaks: usize,
    pub follows: usize,
    /// The records reached, the changed one not counted.
    pub records: usize,
    /// It stopped at [`MOST_REACHED`] records: there are more.
    pub cut: bool,
    pub unread: Vec<Unread>,
    pub gaps: Vec<Gap>,
    pub complete: bool,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            target: Target::Item,
            key: 0,
            name: None,
            there: false,
        }
    }
}

/// How each table of a client stood when it was read: its entry, the change list's copy of it, and the open document
/// of it with its count of edits.
type Stand = Vec<(usize, Option<PathBuf>, Option<Open>)>;
/// An open table of a client: its number, its revision, whether it is as its file reads (no change made, texts
/// shown in the page the file opens in and not one chosen for the table by hand), and the page its texts are shown in.
type Open = (u64, u64, bool, &'static str);

/// The page a client's tables are read in before a table's own texts are asked, and whose it is: a page chosen for
/// the client or the project since, or a project opened or closed, makes what was read of its closed tables late. So
/// does a page chosen by hand for one of its tables, or such a choice taken away: counted in the third.
type ClientPage = (&'static str, PageFrom, u64);

struct Kept {
    stand: Stand,
    page: ClientPage,
    graph: Arc<Graph>,
    serial: u64,
    took_ms: u64,
    /// The client's file references and its maps' references, each read when first asked for ([`beside`]) and kept
    /// with the index it was read beside.
    files: Slot<FileLinks>,
    maps: Slot<MapRefs>,
}

/// Something read beside an index, with the client's change list as it stood then: a list that changed since
/// names other files, so what was read is read again.
type Slot<B> = Arc<Mutex<Option<(String, Arc<B>)>>>;

/// The index last built for each open client, by archive id.
#[derive(Default)]
pub struct KeptGraphs(Mutex<HashMap<u64, Kept>>);

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl KeptGraphs {
    /// Forgets a closed client's.
    pub(crate) fn forget(&self, id: u64) {
        lock(&self.0).remove(&id);
    }
}

/// Whether what was read with a client's tables standing as `built` is late now that they stand as `now`. A table
/// opened since and not changed holds what its file holds, so that alone makes nothing late; a table closed, changed,
/// undone, read in another code page, or listed otherwise does.
fn late(built: &Stand, now: &Stand) -> bool {
    let same = |(b, n): (&(usize, Option<PathBuf>, Option<Open>), _)| {
        let n: &(usize, Option<PathBuf>, Option<Open>) = n;
        let opened_since = b.2.is_none() && matches!(n.2, Some((_, _, true, _)));
        (b.0, &b.1) == (n.0, &n.1) && (b.2 == n.2 || opened_since)
    };
    built.len() != now.len() || !built.iter().zip(now).all(same)
}

/// The client's own tables, those the game reads, and how each stands now.
fn stand(state: &AppState, id: u64) -> CommandResult<(Vec<Listed>, Stand, ClientPage)> {
    let before = before_stand(state, id)?;
    let tables = state.tables();
    let stood = before.stand_in(id, &tables);
    Ok((before.listed, stood, before.page))
}

/// What [`stand`] needs of a client besides its open tables, read before those are locked.
pub(crate) struct BeforeStand {
    listed: Vec<Listed>,
    /// Each table's entry, then its language files' entries.
    entries: Vec<usize>,
    copies: HashMap<usize, PathBuf>,
    page: ClientPage,
}

pub(crate) fn before_stand(state: &AppState, id: u64) -> CommandResult<BeforeStand> {
    let mut listed = list(state, id)?.tables;
    listed.retain(|t| matches!(t.set, TableSet::Game));
    // A table's language files stand with it: a change of one makes what was read of it late.
    let entries = (listed.iter())
        .flat_map(|t| {
            let texts = t.texts.iter().map(|text| text.entry);
            std::iter::once(t.entry).chain(texts)
        })
        .collect();
    let listed = (listed.into_iter())
        .map(|t| Listed {
            // The first is the one the table opens in: its texts are the table's own.
            others: (t.texts.iter().skip(1))
                .map(|text| (text.language.clone(), text.entry))
                .collect(),
            title: t.path,
            entry: t.entry,
        })
        .collect();
    let page = crate::legacy::route::page_of::of_client(state, id);
    Ok(BeforeStand {
        listed,
        entries,
        copies: crate::legacy::changes::staged_copies(state, id),
        page: (
            page.page.label(),
            page.from,
            crate::legacy::route::page_of::choices(state, id),
        ),
    })
}

impl BeforeStand {
    /// How the tables of the client `id` stand with the open tables `tables`.
    fn stand_in(&self, id: u64, tables: &HashMap<u64, crate::state::TableDoc>) -> Stand {
        let copies = &self.copies;
        let of = |&entry: &usize| {
            let mut docs = tables.iter();
            let open = docs
                .find(|(_, d)| d.archive_id == id && d.entry == entry)
                .map(|(&table, d)| {
                    let revision = d.session.revision();
                    (
                        table,
                        revision,
                        revision == 0 && d.page_told.from != PageFrom::Table,
                        d.session.code_page.label(),
                    )
                });
            (entry, copies.get(&entry).cloned(), open)
        };
        self.entries.iter().map(of).collect()
    }
}

/// The index of the client `id`, when it is the one numbered `serial` and still of the tables as `tables` holds
/// them: for a write that was planned from it and must not go on once anything it was planned from is another.
pub(crate) fn kept_as_planned(
    state: &AppState,
    before: &BeforeStand,
    id: u64,
    serial: u64,
    tables: &HashMap<u64, crate::state::TableDoc>,
) -> Option<Arc<Graph>> {
    kept_now(state, before, id, tables)
        .filter(|(_, kept)| *kept == serial)
        .map(|(graph, _)| graph)
}

/// The index of the client `id` and its serial, when it is of the tables as `tables` holds them now.
pub(crate) fn kept_now(
    state: &AppState,
    before: &BeforeStand,
    id: u64,
    tables: &HashMap<u64, crate::state::TableDoc>,
) -> Option<(Arc<Graph>, u64)> {
    let now = before.stand_in(id, tables);
    let kept = lock(&state.graphs.0);
    let k = kept.get(&id)?;
    (!late(&k.stand, &now) && k.page == before.page).then(|| (k.graph.clone(), k.serial))
}

/// A table of the client to read: its path, its entry, and its other languages' files by language.
struct Listed {
    title: String,
    entry: usize,
    others: Vec<(String, usize)>,
}

/// Reads the client `id` and keeps what was read; `None` once it was cancelled.
pub(crate) fn build(
    state: &AppState,
    id: u64,
    cancel: &AtomicBool,
    tell: &mut dyn FnMut(usize, usize),
) -> CommandResult<Option<Built>> {
    static SERIAL: AtomicU64 = AtomicU64::new(1);
    // A few clients are read at a time ([`crate::turns`]); one that is stopped while it waits reads nothing.
    let Some(_turn) = crate::turns::wait(&|| cancel.load(Ordering::SeqCst)) else {
        return Ok(None);
    };
    let started = std::time::Instant::now();
    let archive = crate::commands::legacy_stage::client(state, id)?;
    // Taken before the reading: a change during it makes the index late again.
    let (listed, stood, page) = stand(state, id)?;
    let open = |entry: usize| {
        let tables = state.tables();
        let mut docs = tables.iter();
        docs.find(|(_, d)| d.archive_id == id && d.entry == entry)
            .map(|(table, _)| *table)
    };
    let texts_of: HashMap<usize, Vec<(String, usize)>> = (listed.iter())
        .map(|t| (t.entry, t.others.clone()))
        .collect();
    let mut pages = TablePages::of_client(state, id);
    let read: Vec<Read> = (listed.into_iter())
        .map(|Listed { title, entry, .. }| {
            // Once it is stopped no further table is read: what is made of them below ends at its first look.
            let doc = match cancel.load(Ordering::SeqCst) {
                true => Err("the reading was stopped".into()),
                false => crate::commands::legacy_stage::table_told(state, &archive, id, entry),
            };
            let doc = doc.map(|(doc, page)| {
                pages.read_in(entry, page);
                doc
            });
            let place = Place {
                title,
                table_id: open(entry),
                archive_id: Some(id),
                entry,
                ..Place::default()
            };
            (place, doc)
        })
        .collect();
    let stop = || cancel.load(Ordering::SeqCst);
    let pages = &pages;
    // An Episode 8 table opens in one language; the others are read from their own files.
    let others = |place: &Place, doc: &TableDocument| -> Vec<Language> {
        let files = texts_of.get(&place.entry).map_or(&[][..], Vec::as_slice);
        let read = |&(ref name, at): &(String, usize)| {
            let file = archive.pack.display_name(at);
            let short = file.rsplit('\\').next().unwrap_or(&file).to_owned();
            let texts = crate::legacy::route::bytes_now(state, id, at)
                .map_err(|e| e.message)
                .and_then(|bytes| {
                    // In the page that language's own table opens in, which its own texts may tell: not the page of
                    // the language this table is open in.
                    let page = crate::legacy::route::page_of::opens_in(state, id, at)
                        .map_or_else(|_| pages.at(place.entry), |(page, _)| page);
                    language_texts(&short, &bytes, doc, page).map_err(|e| e.to_string())
                });
            Language {
                name: name.clone(),
                file,
                texts,
            }
        };
        files.iter().map(read).collect()
    };
    let Some(graph) = Graph::of(read, pages, &others, &stop, tell)? else {
        return Ok(None);
    };
    let took_ms = started.elapsed().as_millis() as u64;
    let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
    let built = Built {
        archive_id: id,
        serial,
        tables: graph.tables.len(),
        unread: graph.unread.len(),
        records: graph.records(),
        links: graph.links(),
        texts: graph.texts(),
        took_ms,
    };
    let kept = Kept {
        stand: stood,
        page,
        graph: Arc::new(graph),
        serial,
        took_ms,
        files: Arc::default(),
        maps: Arc::default(),
    };
    lock(&state.graphs.0).insert(id, kept);
    Ok(Some(built))
}

/// The numbers of a finished index.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Built {
    pub archive_id: u64,
    /// Another one for each index built.
    pub serial: u64,
    pub tables: usize,
    pub unread: usize,
    pub records: usize,
    pub links: usize,
    /// The texts kept for the search of texts, of every language read.
    pub texts: usize,
    pub took_ms: u64,
}

/// Whether a client has an index and whether it is of the tables as they are now.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Indexed {
    pub archive_id: u64,
    /// `None`: none was built since the client was opened.
    pub built: Option<Built>,
    /// A table was edited, staged or put back since: what is kept is of the tables before that.
    pub stale: bool,
}

/// The index kept for `id` and whether it is late; `None` when there is none.
pub(crate) fn kept(state: &AppState, id: u64) -> CommandResult<Option<(Arc<Graph>, Indexed)>> {
    let (_, now, page) = stand(state, id)?;
    let kept = lock(&state.graphs.0);
    Ok(kept.get(&id).map(|k| {
        let built = Built {
            archive_id: id,
            serial: k.serial,
            tables: k.graph.tables.len(),
            unread: k.graph.unread.len(),
            records: k.graph.records(),
            links: k.graph.links(),
            texts: k.graph.texts(),
            took_ms: k.took_ms,
        };
        let indexed = Indexed {
            archive_id: id,
            built: Some(built),
            stale: late(&k.stand, &now) || k.page != page,
        };
        (k.graph.clone(), indexed)
    }))
}

fn not_indexed(id: u64) -> Indexed {
    Indexed {
        archive_id: id,
        built: None,
        stale: false,
    }
}

/// Builds the index of the open old client `id` as a job that Cancel stops; its job id.
#[tauri::command]
pub async fn legacy_graph_build(app: AppHandle, id: u64) -> CommandResult<u64> {
    Ok(start(app, LABEL, EVENT, move |state, cancel, tell| {
        let built = build(state, id, cancel, tell)?;
        Ok(built.map(|b| {
            let words = format!(
                "{} references and {} texts of {} records in {} tables{}",
                b.links,
                b.texts,
                b.records,
                b.tables,
                match b.unread {
                    0 => String::new(),
                    1 => ", 1 table not read".to_owned(),
                    n => format!(", {n} tables not read"),
                }
            );
            (b, words)
        }))
    }))
}

/// Whether each of the open old clients `ids` is indexed, and whether its index is late.
#[tauri::command]
pub async fn legacy_graph_state(app: AppHandle, ids: Vec<u64>) -> CommandResult<Vec<Indexed>> {
    crate::state::on_state(&app, move |state| {
        let one = |id: u64| Ok(kept(state, id)?.map_or_else(|| not_indexed(id), |(_, i)| i));
        ids.into_iter().map(one).collect()
    })
    .await
}

/// A text field of a record's row while its languages are gathered: the row's holder, the path below the row, and
/// the text in each language that has one.
type OwnText<'a> = (u32, &'a str, Vec<(u16, &'a str)>);

/// How much of a text a line of a record's texts shows, and how many lines one answer carries.
const TEXT_SHOWN: usize = 160;
const MOST_TEXT_LINES: usize = 200;

/// A text of a record in one language; `text` `None`: the language was read for the table and has none here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextIn {
    /// The language's file; empty for the one the table opens in.
    pub language: String,
    pub text: Option<String>,
}

/// One text field of a record's row, in every language of its table.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextLine {
    #[serde(flatten)]
    pub at: BrokenLink,
    pub field: String,
    pub texts: Vec<TextIn>,
}

/// The texts of a record.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordTexts {
    pub tables: Vec<Place>,
    pub lines: Vec<TextLine>,
    pub found: usize,
    /// How many texts a language that was read does not have.
    pub missing: usize,
    /// The tables and language files that could not be read: their texts are not known.
    pub unread: Vec<Unread>,
}

/// What a record of a client names and what names it, with how the index stands.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer<T> {
    pub indexed: Indexed,
    /// `None`: the client has no index yet.
    pub found: Option<T>,
}

pub(crate) fn answer<T>(
    state: &AppState,
    id: u64,
    of: impl FnOnce(&Graph) -> T,
) -> CommandResult<Answer<T>> {
    // A client that is not open is an error; one that is not indexed is an answer.
    crate::commands::legacy_stage::client(state, id)?;
    Ok(match kept(state, id)? {
        Some((graph, indexed)) => Answer {
            indexed,
            found: Some(of(&graph)),
        },
        None => Answer {
            indexed: not_indexed(id),
            found: None,
        },
    })
}

/// The client's change list as it stands, as one text: what a file's name leads to depends on it.
fn list_now(state: &AppState, id: u64) -> CommandResult<String> {
    use crate::legacy::changes;
    let archive = crate::commands::legacy_stage::client(state, id)?;
    let list = changes::looked_at(&archive, &changes::work_of(state, &archive)?)?;
    serde_json::to_string(&list).map_err(|e| CommandError::new("internal", e.to_string()))
}

/// An answer from what is read beside the index of the open old client `id`: read once per index and change list,
/// when first asked for, by `read`, and kept in `slot`. `found` is `None` when there is no index, when it is late,
/// and when the tables changed while `read` ran: whoever asks has the client read again and asks again, so nothing
/// is shown of the tables as they were. `fresh`: whether what is kept is still what `read` would read.
fn beside<B, T>(
    state: &AppState,
    id: u64,
    slot: impl Fn(&Kept) -> Slot<B>,
    fresh: impl Fn(&B) -> bool,
    read: impl FnOnce() -> CommandResult<Option<B>>,
    of: impl FnOnce(&Graph, &B) -> T,
) -> CommandResult<Answer<T>> {
    crate::commands::legacy_stage::client(state, id)?;
    let none = |indexed: Indexed| Answer {
        indexed,
        found: None,
    };
    let Some((graph, indexed)) = kept(state, id)? else {
        return Ok(none(not_indexed(id)));
    };
    let serial = indexed.built.as_ref().map(|b| b.serial);
    if indexed.stale {
        return Ok(none(indexed));
    }
    let slot = {
        let kept = lock(&state.graphs.0);
        let now = kept.get(&id).filter(|k| Some(k.serial) == serial);
        now.map(&slot)
    };
    let Some(slot) = slot else {
        return Ok(none(not_indexed(id)));
    };
    let list = list_now(state, id)?;
    // One reading at a time for a client: a second asker waits for the first one's and takes it.
    let mut held = lock(&slot);
    let have = held.as_ref().filter(|(of, b)| *of == list && fresh(b));
    let read = match have {
        Some((_, read)) => read.clone(),
        None => {
            let Some(read) = read()? else {
                return Ok(none(indexed));
            };
            // Read beside the index only if the tables and the change list stood still meanwhile.
            let still = kept(state, id)?
                .filter(|(_, now)| !now.stale && now.built.as_ref().map(|b| b.serial) == serial);
            if still.is_none() || list_now(state, id)? != list {
                return Ok(none(not_indexed(id)));
            }
            let read = Arc::new(read);
            *held = Some((list, read.clone()));
            read
        }
    };
    drop(held);
    Ok(Answer {
        indexed,
        found: Some(of(&graph, &read)),
    })
}

/// An answer from the file references of the open old client `id` ([`FileLinks`]): every table of the client, as
/// Check files reads them.
pub(crate) fn with_files<T>(
    state: &AppState,
    id: u64,
    of: impl FnOnce(&Graph, &FileLinks) -> T,
) -> CommandResult<Answer<T>> {
    let never = AtomicBool::new(false);
    let read = || super::files::client_links(state, id, &never);
    beside(state, id, |k| k.files.clone(), |_| true, read, of)
}

/// An answer from the references the maps of the open old client `id` hold ([`MapRefs`]): its world files, the
/// server maps in it, and those of the server folder linked to it.
pub(crate) fn with_maps<T>(
    state: &AppState,
    id: u64,
    of: impl FnOnce(&Graph, &MapRefs) -> T,
) -> CommandResult<Answer<T>> {
    let never = AtomicBool::new(false);
    let read = || {
        let archive = crate::commands::legacy_stage::client(state, id)?;
        // An Episode 8 client's world files are read by its own rule; any other client's by the older one.
        let episode8 = crate::legacy::ani6::episode8(&archive);
        super::maps::read(state, id, Some(episode8), &never)
    };
    let fresh = |maps: &MapRefs| super::maps::same_disk(maps, state, id);
    beside(state, id, |k| k.maps.clone(), fresh, read, of)
}

/// The maps that name the record `key` of `target` in the open old client `id`: its own world files, the server
/// maps in it and those of the server folder linked to it. Reads only.
#[tauri::command]
pub async fn legacy_record_maps(
    app: AppHandle,
    id: u64,
    target: Target,
    key: u64,
) -> CommandResult<Answer<RecordMaps>> {
    crate::state::on_state(&app, move |state| {
        with_maps(state, id, |_, maps| maps.of((target, key)))
    })
    .await
}

/// The records the map file `entry` of the open old client `id` names; `map` false for a file that is no map.
/// Reads only.
#[tauri::command]
pub async fn legacy_map_names(
    app: AppHandle,
    id: u64,
    entry: usize,
) -> CommandResult<Answer<MapNames>> {
    crate::state::on_state(&app, move |state| {
        with_maps(state, id, |graph, maps| maps.names(graph, entry))
    })
    .await
}

/// The texts of the record `key` of `target` in the open old client `id`, in every language read: each of its
/// text fields, and the languages that have no text for it. Reads only what the index keeps.
#[tauri::command]
pub async fn legacy_record_texts(
    app: AppHandle,
    id: u64,
    target: Target,
    key: u64,
) -> CommandResult<Answer<RecordTexts>> {
    crate::state::on_state(&app, move |state| {
        answer(state, id, |g| g.texts_of((target, key)))
    })
    .await
}

/// The files and models the record `key` of `target` names in the open old client `id`: its icon sheet, the model
/// its row picks, and the meshes, textures and clips of that model's row. Reads only.
#[tauri::command]
pub async fn legacy_record_files(
    app: AppHandle,
    id: u64,
    target: Target,
    key: u64,
) -> CommandResult<Answer<RecordFiles>> {
    crate::state::on_state(&app, move |state| record_files(state, id, (target, key))).await
}

/// [`legacy_record_files`] on the app state.
pub(crate) fn record_files(
    state: &AppState,
    id: u64,
    node: Node,
) -> CommandResult<Answer<RecordFiles>> {
    let archive = crate::commands::legacy_stage::client(state, id)?;
    with_files(state, id, |graph, links| {
        let rows = graph.homes(node).into_iter().filter_map(|home| {
            let table = links.table_of(home.table.entry)?;
            Some((table, home.list, home.row as usize))
        });
        let mut files = links.of_rows(&rows.collect::<Vec<_>>());
        // What opens a found file: its own name and format, as the client's file list gives them.
        for file in &mut files.files {
            let entry = file.entry.filter(|e| *e < archive.pack.entries().len());
            if let (Some(entry), Some(_)) = (entry, file.archive_id.filter(|a| *a == id)) {
                let row = crate::commands::archive::entry_row(&archive.pack, entry);
                (file.entry_name, file.format_id) = (Some(row.name), Some(row.format_id));
            }
        }
        files
    })
}

/// The rows that name the file `entry` of the open old client `id`: those that name it themselves, and the items,
/// monsters and NPCs whose model's row does. Reads only.
#[tauri::command]
pub async fn legacy_file_named_by(
    app: AppHandle,
    id: u64,
    entry: usize,
) -> CommandResult<Answer<FileUsers>> {
    crate::state::on_state(&app, move |state| file_users(state, id, entry)).await
}

/// [`legacy_file_named_by`] on the app state.
pub(crate) fn file_users(
    state: &AppState,
    id: u64,
    entry: usize,
) -> CommandResult<Answer<FileUsers>> {
    let archive = crate::commands::legacy_stage::client(state, id)?;
    if entry >= archive.pack.entries().len() {
        return Err(CommandError::new(
            "not_found",
            "that file is not in the client",
        ));
    }
    let file = archive.pack.display_name(entry);
    with_files(state, id, |_, links| links.users_of(entry, file))
}

/// What the record `key` of `target` names in the open old client `id` and what names it. Reads only.
#[tauri::command]
pub async fn legacy_uses(
    app: AppHandle,
    id: u64,
    target: Target,
    key: u64,
) -> CommandResult<Answer<Uses>> {
    crate::state::on_state(&app, move |state| {
        answer(state, id, |g| g.uses((target, key)))
    })
    .await
}

/// The rows the record `key` of `target` is in the open old client `id`: none when no table of it has such a
/// row. Reads only.
#[tauri::command]
pub async fn legacy_record_rows(
    app: AppHandle,
    id: u64,
    target: Target,
    key: u64,
) -> CommandResult<Answer<Vec<RecordRow>>> {
    crate::state::on_state(&app, move |state| {
        answer(state, id, |g| g.homes((target, key)))
    })
    .await
}

/// What a change of the record `key` of `target` reaches in each of the open old clients `ids`. Reads only.
#[tauri::command]
pub async fn legacy_impact(
    app: AppHandle,
    ids: Vec<u64>,
    target: Target,
    key: u64,
) -> CommandResult<Vec<Answer<Impact>>> {
    crate::state::on_state(&app, move |state| {
        if ids.is_empty() {
            return Err(CommandError::new("invalid", "No client was named."));
        }
        let one = |id: u64| answer(state, id, |g| g.impact((target, key)));
        ids.into_iter().map(one).collect()
    })
    .await
}

/// The records the rows `rows` of the root list `list` of an open table are, and the client they are of.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowsRecords {
    pub archive_id: u64,
    pub records: Vec<(Target, u64)>,
}

/// [`legacy_rows_records`] on a document: `None` when ids elsewhere name no rows of this list.
pub(crate) fn rows_records(
    doc: &TableDocument,
    list: &str,
    rows: &[usize],
) -> CommandResult<Option<Vec<Node>>> {
    let rule = rules_for(&doc.schema_id).and_then(|r| r.rows.iter().find(|r| r.field == list));
    let named = match (rule.and_then(|r| r.names), &doc.schema_id, list) {
        (Some(named), _, _) => named,
        // A costume is its row of the costume table, by `index` ([`Graph::of`]).
        (None, b"DLCL", "records") => (Target::Costume, KeyOf::Field("index")),
        _ => return Ok(None),
    };
    let read = read_rows(doc, list, named.1, &[], &[])?;
    let of = |row: &usize| read.get(*row).map(|r| (named.0, r.key));
    Ok(Some(rows.iter().filter_map(of).collect()))
}

/// The records that the rows `rows` (places in the list as it is stored) of the root list `list` of the open table
/// `table_id` are; `None` for a table of no open old client, and for a list whose rows no id elsewhere names.
#[tauri::command]
pub async fn legacy_rows_records(
    app: AppHandle,
    table_id: u64,
    list: String,
    rows: Vec<usize>,
) -> CommandResult<Option<RowsRecords>> {
    crate::state::on_state(&app, move |state| {
        let found = crate::commands::tables::with_doc(state, table_id, |doc| {
            let records = rows_records(&doc.session.doc, &list, &rows)?;
            Ok(records.map(|records| (doc.archive_id, records)))
        })?;
        Ok(found
            .filter(|(id, _)| crate::commands::legacy_stage::client(state, *id).is_ok())
            .map(|(archive_id, records)| RowsRecords {
                archive_id,
                records,
            }))
    })
    .await
}

/// What a change of the records `nodes` together reaches in the open old client `id`. `gone`: their rows are
/// removed, so what those rows hold is not counted as left behind. Reads only.
#[tauri::command]
pub async fn legacy_impact_of(
    app: AppHandle,
    id: u64,
    nodes: Vec<(Target, u64)>,
    gone: bool,
) -> CommandResult<Answer<Impact>> {
    crate::state::on_state(&app, move |state| {
        if nodes.is_empty() {
            return Err(CommandError::new("invalid", "No record was named."));
        }
        let gone = match gone {
            true => Gone::Everywhere,
            false => Gone::No,
        };
        answer(state, id, |g| g.impact_of(&nodes, gone))
    })
    .await
}

/// The most texts one search of one client sends.
const MOST_TEXTS: usize = 40;

/// The texts of the open old client `id` that hold `text`: names, descriptions, greetings and quest texts, in every
/// language read. `language`: only that one ("" is the one a table opens in). Reads only what the index keeps.
#[tauri::command]
pub async fn legacy_find_text(
    app: AppHandle,
    id: u64,
    text: String,
    language: Option<String>,
) -> CommandResult<Answer<Texts>> {
    crate::state::on_state(&app, move |state| {
        let typed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        answer(state, id, |g| {
            g.find_text(&typed, language.as_deref(), MOST_TEXTS)
        })
    })
    .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "graph_tests.rs"]
mod tests;
