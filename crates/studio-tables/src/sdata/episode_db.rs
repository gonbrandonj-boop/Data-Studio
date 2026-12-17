//! Episode 8's BinarySData, a data file with its six `<text>_<language>` files, as a source and a target of a change of
//! format: its items here, its skills and NPC skills in
//! `episode_skill/db.rs`, through the same [`Table`] steps.
//!
//! As a source, the data file and its one text file are the 134-byte Item.SData Episode 8's own build makes of them
//! ([`item_file`]). What Item.SData has no place for is listed: rows outside item types and ids 1-255, the earlier rows
//! of an item listed twice, the cast time, cells too large for their bytes, columns no field reads, texts without an item.
//!
//! As a target, a 134-byte table is written over Episode 8's own seven files (the base, which the user chooses). A row the
//! base has keeps its cast time and its own texts, in each language it has one (none where it has none, so an unchanged
//! table writes the files back byte for byte); a name or description of the table that none of its six has is listed as
//! not kept. A row new to the files gets the table's own text in each language without a row of its own (all six when
//! it has none), cast time 0, and 0 in the columns no field reads. An item of the base
//! the table does not have is removed, and listed. The six text files keep one row count when they had one.
//!
//! Both directions read what they made again and compare it with what they meant to make.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::Output;
use super::ep8::{Db, Held, Key, Record, Spec, Text, texts_of, texts_twice, with_nul, without_nul};
use super::ep8_tables::{item_file, items};
use super::episode::Lost;
use super::episode_item::differing;
use super::item::{EP64_RECORD, ItemFile, sample};
use crate::error::{FormatError, Result};

/// Episode 8's languages, in the order their text files are written.
pub(super) const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];
/// Where a row's cast time is: after the 134 bytes, which have no place for it.
const CAST: Range<usize> = EP64_RECORD..EP64_RECORD + 4;

/// A table as Episode 8's files hold it, and the words its lists use.
pub(super) struct Table {
    pub spec: fn() -> Spec,
    /// The data file (`DBItemData.SData`).
    pub data: &'static str,
    /// How its text files' names start.
    pub text: &'static str,
    /// The legacy file it stands for.
    pub legacy: &'static str,
    /// What a row is (`item`), as [`Lost::unit`].
    pub unit: &'static str,
    /// The keys the legacy file has a place for.
    pub keys: &'static str,
}

const ITEMS: Table = Table {
    spec: items,
    data: "DBItemData.SData",
    text: "DBItemText",
    legacy: "Item.SData",
    unit: "item",
    keys: "item types and ids 1-255",
};

pub(super) fn bare(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

pub(super) fn held(named: &[(String, Vec<u8>)]) -> Vec<Held> {
    let file = |(name, bytes): &(String, Vec<u8>)| Held::read(bare(name).to_owned(), bytes);
    named.iter().map(file).collect()
}

pub(super) fn row(key: &[i64]) -> String {
    let parts: Vec<String> = key.iter().map(i64::to_string).collect();
    parts.join(":")
}

fn rows(keys: &[Key]) -> Vec<String> {
    keys.iter().map(|k| row(k)).collect()
}

pub(super) fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// `unit` with its article: `an item`, `a skill level`.
fn one(unit: &str) -> String {
    let an = unit.starts_with(['a', 'e', 'i', 'o', 'u']);
    format!("{} {unit}", if an { "an" } else { "a" })
}

impl Table {
    /// Values of `what` in `rows`, as a list line of this table's rows.
    pub fn lost(&self, what: impl Into<String>, rows: Vec<String>) -> Lost {
        Lost {
            unit: self.unit,
            ..Lost::of(what, rows)
        }
    }

    /// The seven files a change into Episode 8's BinarySData is written over.
    pub fn base_names(&self) -> Vec<String> {
        let texts = LANGUAGES.iter().map(|l| format!("{}_{l}.SData", self.text));
        std::iter::once(self.data.to_owned()).chain(texts).collect()
    }

    /// Whether `source` is this table's Episode 8 files.
    pub fn is_db(&self, source: &[(String, Vec<u8>)]) -> bool {
        source
            .iter()
            .any(|(name, _)| bare(name).eq_ignore_ascii_case(self.data))
    }

    /// The rows of `files` (the data file with its text file) the legacy file is made of, the last of each key in the
    /// file's order, with what it has no place for. `extra`: the column after the record, by its name and place.
    pub fn source(
        &self,
        files: &[Held],
        extra: Option<(&str, Range<usize>)>,
    ) -> Result<(Vec<Record>, Vec<Lost>)> {
        let (legacy, unit) = (self.legacy, self.unit);
        let db = Db::open((self.spec)(), files)?;
        let all = db.records()?;
        let records = db.held()?;
        let mut last: HashMap<&Key, usize> = HashMap::new();
        for (i, r) in records.iter().enumerate() {
            last.insert(&r.key, i);
        }
        let kept = |(i, r): &(usize, &Record)| last[&r.key] == *i;
        let (lasts, twice): (Vec<_>, Vec<_>) = records.iter().enumerate().partition(kept);

        let mut lost = Vec::new();
        let mut add = |what: String, rows: Vec<String>| {
            if !rows.is_empty() {
                lost.push(self.lost(what, rows));
            }
        };
        let outside = all.iter().filter(|r| !last.contains_key(&r.key));
        add(
            format!(
                "rows outside {} ({legacy} has no place for them)",
                self.keys
            ),
            outside.map(|r| row(&r.key)).collect(),
        );
        add(
            format!(
                "earlier rows of {} listed twice (the last one is kept)",
                one(unit)
            ),
            twice.iter().map(|(_, r)| row(&r.key)).collect(),
        );
        if let Some((name, at)) = extra {
            let set = lasts
                .iter()
                .filter(|(_, r)| r.fixed[at.clone()].iter().any(|&b| b != 0));
            add(name.to_owned(), set.map(|(_, r)| row(&r.key)).collect());
        }
        for (name, width, keys) in db.cut_cells() {
            let what = format!(
                "{name} (too large for its {width} byte{} in {legacy})",
                plural(width)
            );
            add(what, rows(&keys));
        }
        for (name, keys) in db.unread() {
            add(
                format!("{name} ({legacy} has no place for it)"),
                rows(&keys),
            );
        }
        let keys: HashSet<&Key> = all.iter().map(|r| &r.key).collect();
        let spec = (self.spec)();
        if let Some(text) = files.iter().find(|f| f.name().starts_with(self.text)) {
            let alone = texts_of(text, &spec)?.into_iter().map(|(key, _)| key);
            let alone: Vec<Key> = alone.filter(|key| !keys.contains(key)).collect();
            let data = self.data.trim_end_matches(".SData");
            add(
                format!("texts in {} without {} in {data}", text.name(), one(unit)),
                rows(&alone),
            );
            // Of a key listed twice the table holds the last row.
            let what = format!(
                "earlier texts of {} listed twice in {} (the last one is kept)",
                one(unit),
                text.name()
            );
            add(what, rows(&texts_twice(text, &spec)?));
            // The table holds the one language it was opened with; the other five files are not read.
            let upper = text.name().to_ascii_uppercase();
            for l in LANGUAGES
                .iter()
                .filter(|l| !upper.contains(&format!("_{l}")))
            {
                let what = format!(
                    "texts in {}_{l}.SData ({legacy} holds one language: {}'s)",
                    self.text,
                    text.name()
                );
                lost.push(self.lost(what, Vec::new()));
            }
        }
        let lasts = lasts.into_iter().map(|(_, r)| r.clone()).collect();
        Ok((lasts, lost))
    }
}

/// `source`, DBItemData with its text file, as the 134-byte Item.SData, with what Item.SData has no place for.
pub(super) fn from_db(source: &[(String, Vec<u8>)]) -> Result<(ItemFile, Vec<Lost>)> {
    let files = held(source);
    let (lasts, lost) = ITEMS.source(&files, Some(("cast_time", CAST)))?;
    let file = item_file(&lasts);
    read_again(&file, &lasts)?;
    Ok((file, lost))
}

/// The seven files a change into Episode 8's BinarySData items is written over.
pub(super) fn base_names() -> Vec<String> {
    ITEMS.base_names()
}

/// Whether `source` is Episode 8's BinarySData item table.
pub(super) fn is_db(source: &[(String, Vec<u8>)]) -> bool {
    ITEMS.is_db(source)
}

/// Refuses `file` unless it reads again as `items`, byte for byte and text for text, and holds no other item.
fn read_again(file: &ItemFile, items: &[Record]) -> Result<()> {
    let again = ItemFile::parse(&file.write())?;
    let same = |r: &Record| {
        let key = (r.key[0] as u16) << 8 | r.key[1] as u16;
        again.at(key).is_some_and(|item| {
            item.fixed == r.fixed[..EP64_RECORD]
                && item.texts[0] == with_nul(&r.texts[0])
                && item.texts[1] == with_nul(&r.texts[1])
        })
    };
    if again.keyed().count() != items.len() || !items.iter().all(same) {
        return Err(FormatError::invalid(
            "DBItemData does not read again as the items made of it, so nothing was made",
        ));
    }
    Ok(())
}

/// What a change into Episode 8's files makes.
pub(super) struct Made {
    /// The data file, then the six text files in [`LANGUAGES`]' order.
    pub outputs: Vec<Output>,
    pub lost: Vec<Lost>,
    pub filled: Vec<String>,
}

/// A row of the table as a row of Episode 8's files: its key, its source record, the record written, its texts.
pub(super) struct Item {
    pub key: Key,
    pub source: Vec<u8>,
    pub fixed: Vec<u8>,
    pub texts: [Text; 2],
}

/// Episode 8's files a table is written over, the user's choice: the data file, its six text files, what they hold.
pub(super) struct Over<'a> {
    table: &'a Table,
    data: &'a Held,
    texts: Vec<&'a Held>,
    db: Db<'a>,
    /// The base's rows by key.
    pub was: HashMap<Key, Record>,
    /// Each language's texts by key.
    theirs: Vec<HashMap<Key, Vec<Text>>>,
}

impl<'a> Over<'a> {
    pub fn open(table: &'a Table, base: &'a [Held]) -> Result<Self> {
        let find = |name: &str| {
            base.iter()
                .find(|f| f.name().eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    FormatError::invalid(format!(
                        "Episode 8's files to write over have no {name}: choose the folder with {} and its six text files",
                        table.data
                    ))
                })
        };
        let data = find(table.data)?;
        let texts: Vec<&Held> = LANGUAGES
            .iter()
            .map(|l| find(&format!("{}_{l}.SData", table.text)))
            .collect::<Result<_>>()?;
        let spec = (table.spec)();
        let theirs: Vec<HashMap<Key, Vec<Text>>> = texts
            .iter()
            .map(|t| Ok(texts_of(t, &spec)?.into_iter().collect()))
            .collect::<Result<_>>()?;
        let db = Db::open((table.spec)(), std::slice::from_ref(data))?;
        let was: HashMap<Key, Record> =
            db.held()?.into_iter().map(|r| (r.key.clone(), r)).collect();
        Ok(Self {
            table,
            data,
            texts,
            db,
            was,
            theirs,
        })
    }

    /// `fixed` as the files read it again: a field without a column reads 0.
    pub fn expected(&self, fixed: &[u8]) -> Vec<u8> {
        let mut fixed = fixed.to_vec();
        for (_, at, width) in self.db.missing() {
            fixed[at..at + width].fill(0);
        }
        fixed
    }

    /// Whether `key` is a row of the base with a text row in some language: it keeps its own rows, and none where it has
    /// none (Episode 8's own gaps, so an unchanged table writes the files back byte for byte). Any other row gets the
    /// table's texts in each language without a row of its own.
    fn gapped(&self, key: &Key) -> bool {
        self.was.contains_key(key) && self.theirs.iter().any(|t| t.contains_key(key))
    }

    /// The table's names and descriptions no language keeps: the row keeps its own in each language it has one.
    pub fn texts_not_kept(&self, made: &[Item]) -> Vec<Lost> {
        let mut lost = Vec::new();
        for (c, text) in ["name", "description"].into_iter().enumerate() {
            let other = |m: &&Item| {
                let own: Vec<&Text> = self
                    .theirs
                    .iter()
                    .filter_map(|t| t.get(&m.key))
                    .map(|t| &t[c])
                    .collect();
                // Written nowhere: each language has its own row, or keeps its gap.
                let nowhere = self.gapped(&m.key) || own.len() == self.theirs.len();
                !m.texts[c].is_empty() && !own.is_empty() && nowhere && !own.contains(&&m.texts[c])
            };
            let rows: Vec<String> = made.iter().filter(other).map(|m| row(&m.key)).collect();
            if !rows.is_empty() {
                let what = format!(
                    "{text} (not kept: the EP8 row keeps its own {text} in each language it has one)"
                );
                lost.push(self.table.lost(what, rows));
            }
        }
        lost
    }

    /// The base's rows the table does not have: removed from the files.
    pub fn removed(&self, made: &[Item]) -> Option<Lost> {
        let now: HashSet<&Key> = made.iter().map(|m| &m.key).collect();
        let mut removed: Vec<&Key> = self.was.keys().filter(|k| !now.contains(k)).collect();
        removed.sort();
        let what = format!(
            "{}s of Episode 8's files the table does not have (removed from them)",
            self.table.unit
        );
        (!removed.is_empty()).then(|| {
            self.table
                .lost(what, removed.into_iter().map(|k| row(k)).collect())
        })
    }

    /// What a row new to the files gets: `extra` (the column after the record, by name) 0, the columns no field reads
    /// 0, and the table's texts where a language has no row of its own.
    pub fn filled(&self, made: &[Item], extra: Option<&str>) -> Vec<String> {
        let (unit, legacy) = (self.table.unit, self.table.legacy);
        let mut filled = Vec::new();
        let new: Vec<String> = made
            .iter()
            .filter(|m| !self.was.contains_key(&m.key))
            .map(|m| row(&m.key))
            .collect();
        if !new.is_empty() {
            let (n, s) = (new.len(), plural(new.len()));
            if let Some(extra) = extra {
                filled.push(format!(
                    "{extra}: 0 for {n} new {unit}{s} ({}); {legacy} has no place for it",
                    sample(&new)
                ));
            }
            let zero = self.db.unread_columns();
            if !zero.is_empty() {
                filled.push(format!(
                    "{}: 0 for {n} new {unit}{s} ({}); {legacy} has no place for {}",
                    zero.join(", "),
                    sample(&new),
                    if zero.len() == 1 { "it" } else { "them" }
                ));
            }
        }
        let given: Vec<String> = made
            .iter()
            .filter(|m| !self.gapped(&m.key) && self.theirs.iter().any(|t| !t.contains_key(&m.key)))
            .map(|m| row(&m.key))
            .collect();
        if !given.is_empty() {
            let (n, s) = (given.len(), plural(given.len()));
            filled.push(format!("names and descriptions of {n} {unit}{s} with no text row yet in some or all six languages ({}): the table's own there", sample(&given)));
        }
        filled
    }

    /// The data file and the six text files of `made`, each read again: every row must be the record meant, the data
    /// file the same for all six, and the six keep one row count when they had one. The writer's notes go to `filled`.
    pub fn write(&self, made: &[Item], filled: &mut Vec<String>) -> Result<Vec<Output>> {
        let data_name = self.table.data;
        let spec = (self.table.spec)();
        let mut outputs: Vec<Output> = Vec::new();
        let mut counts = Vec::new();
        for (l, text) in self.texts.iter().enumerate() {
            let texts_of_row = |m: &Item| match self.theirs[l].get(&m.key) {
                Some(own) => own.clone(),
                None if self.gapped(&m.key) => vec![Vec::new(); m.texts.len()],
                None => m.texts.to_vec(),
            };
            let records: Vec<Record> = made
                .iter()
                .map(|m| Record {
                    key: m.key.clone(),
                    fixed: m.fixed.clone(),
                    texts: texts_of_row(m),
                })
                .collect();
            let pair = [self.data.clone(), (*text).clone()];
            let mut notes = Vec::new();
            let written = Db::open((self.table.spec)(), &pair)?.write(&records, &mut notes)?;
            let [data_out, text_out]: [Output; 2] = written
                .try_into()
                .map_err(|_| FormatError::invalid("Episode 8's files were not all written"))?;
            let again = [
                Held::read(data_out.name.clone(), &data_out.bytes),
                Held::read(text_out.name.clone(), &text_out.bytes),
            ];
            let read = Db::open((self.table.spec)(), &again)?.held()?;
            let read: HashMap<&Key, &Record> = read.iter().map(|r| (&r.key, r)).collect();
            let as_meant = |r: &Record| {
                let meant = Record {
                    fixed: self.expected(&r.fixed),
                    ..r.clone()
                };
                read.get(&r.key).is_some_and(|got| **got == meant)
            };
            if read.len() != records.len() || !records.iter().all(as_meant) {
                return Err(FormatError::invalid(format!(
                    "{data_name} and {} do not read again as written, so nothing was made",
                    text_out.name
                )));
            }
            counts.push(texts_of(&again[1], &spec)?.len());
            if l == 0 {
                filled.extend(notes);
                outputs.push(data_out);
            } else if data_out.bytes != outputs[0].bytes {
                return Err(FormatError::invalid(format!(
                    "{data_name} came out other by language, so nothing was made"
                )));
            }
            outputs.push(text_out);
        }
        let before: Vec<usize> = self.theirs.iter().map(HashMap::len).collect();
        let one = |c: &[usize]| c.windows(2).all(|w| w[0] == w[1]);
        if one(&before) && !one(&counts) {
            return Err(FormatError::invalid(
                "the six text files would not keep one row count, so nothing was made",
            ));
        }
        if !one(&before) {
            filled.push(format!(
                "the six text files had different row counts already ({before:?}); now {counts:?}"
            ));
        }
        Ok(outputs)
    }
}

/// `file` (134 bytes a record; `rest` after its last) written over `base`, Episode 8's DBItemData and its six text files.
pub(super) fn to_db(file: &ItemFile, rest: &[u8], base: &[(String, Vec<u8>)]) -> Result<Made> {
    let base = held(base);
    let over = Over::open(&ITEMS, &base)?;
    let made = made_items(file, &over.was);

    let differ = made
        .iter()
        .map(|m| (row(&m.key), m.source.clone(), over.expected(&m.fixed)));
    let mut lost = differing(differ);
    lost.extend(rowless(file, &made));
    lost.extend(over.texts_not_kept(&made));
    if !rest.is_empty() {
        let what = format!(
            "{} bytes after the last item (Episode 8's files have no place for them)",
            rest.len()
        );
        lost.push(Lost::of(what, Vec::new()));
    }
    lost.extend(over.removed(&made));

    let mut filled = over.filled(&made, Some("cast_time"));
    let outputs = over.write(&made, &mut filled)?;
    Ok(Made {
        outputs,
        lost,
        filled,
    })
}

/// Each item of `file` as the row it becomes: the key's type and id in its type and id bytes, and the cast time of the
/// base's row of that key, else 0.
fn made_items(file: &ItemFile, was: &HashMap<Key, Record>) -> Vec<Item> {
    let item = |(key, item): (u16, &super::item::ItemRecord)| {
        let [id, group] = key.to_le_bytes();
        let key: Key = vec![i64::from(group), i64::from(id)];
        let mut fixed = item.fixed.clone();
        (fixed[0], fixed[1]) = (group, id);
        fixed[14..16].fill(group);
        let cast = was.get(&key).map_or(&[0u8; 4][..], |r| &r.fixed[CAST]);
        fixed.extend_from_slice(cast);
        Item {
            key,
            source: item.fixed.clone(),
            fixed,
            texts: [without_nul(&item.texts[0]), without_nul(&item.texts[1])],
        }
    };
    file.keyed().map(item).collect()
}

/// The items of `file` that have no row in Episode 8's files: no type and id, or past id 255.
fn rowless(file: &ItemFile, made: &[Item]) -> Option<Lost> {
    let keyed: HashSet<String> = made.iter().map(|m| row(&m.key)).collect();
    let mut rowless = Vec::new();
    for (g, group) in file.groups.iter().enumerate() {
        for (i, item) in group.iter().enumerate() {
            let at = format!("{}:{}", g + 1, i + 1);
            let empty = item.fixed.iter().all(|&b| b == 0)
                && item.texts.iter().all(|t| without_nul(t).is_empty());
            if !empty && !keyed.contains(&at) {
                rowless.push(at);
            }
        }
    }
    let what = "items without a type and id, or past id 255 (DBItemData has no row for them)";
    (!rowless.is_empty()).then(|| Lost::of(what, rowless))
}
