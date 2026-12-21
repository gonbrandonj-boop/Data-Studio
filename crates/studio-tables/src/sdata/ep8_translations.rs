//! One language of an Episode 8 table beside another: which of the table's records a language has no text row for,
//! where a text is empty that the compared language has, and which rows hold the compared language's texts byte for
//! byte (most likely never translated). Read only: nothing here writes a file. For the `DB*` tables, whose text rows
//! are found by their key; NpcQuest's are matched by position and either fit or do not (`quest_texts_fit`).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::ep8::{Db, Held, Key, Text, Texts};
use super::ep8_file::Ep8Format;
use super::ep8_languages::spec_of;
use crate::error::Result;

/// What a language lacks of one record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gap {
    /// Its text file has no row for the record.
    Missing,
    /// A text is empty where the compared language has one.
    Empty,
    /// Every text is the compared language's byte for byte, and at least one is not empty.
    Same,
}

/// One language's text file beside the table's records and the compared language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanguageGaps {
    /// The rows its text file holds.
    pub rows: usize,
    pub missing: usize,
    pub empty: usize,
    pub same: usize,
    /// The records that are none of the three: texts of its own, or nothing to translate.
    pub fine: usize,
    /// Rows whose key no record of the table has.
    pub unused: usize,
    /// Rows whose key an earlier row of the file has already.
    pub doubled: usize,
}

/// The table's languages compared: `base` the language the others are compared with (of it only the rows it lacks,
/// holds unused or twice are counted), `others` in the order they were given.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Translations {
    /// The records of the table.
    pub records: usize,
    /// The compared language's text columns, in its file's order.
    pub columns: Vec<String>,
    pub base: LanguageGaps,
    pub others: Vec<LanguageGaps>,
}

/// A record a language lacks something of: its key, and its texts in the compared language and in this one, under
/// [`Translations::columns`] (a column the language's file does not have is empty).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GapRow {
    pub key: Vec<i64>,
    pub base: Vec<String>,
    pub here: Vec<String>,
}

/// A text file as the comparison reads it: its columns, and the first row of each key.
struct Language {
    columns: Vec<String>,
    rows: HashMap<Key, Vec<Text>>,
    count: usize,
    doubled: usize,
}

impl Language {
    fn read(name: &str, bytes: &[u8], keys: &[&str]) -> Result<Self> {
        let held = Held::read(format!("{name}.SData"), bytes);
        let texts = Texts::parse(&held.body, keys)?;
        let (count, mut rows) = (texts.rows.len(), HashMap::new());
        for (key, row) in texts.rows {
            rows.entry(key).or_insert(row);
        }
        Ok(Self {
            columns: texts.columns,
            doubled: count - rows.len(),
            rows,
            count,
        })
    }

    /// The row of `key` under the columns `columns`, by their names; `None` without a row.
    fn under(&self, key: &Key, columns: &[String]) -> Option<Vec<&[u8]>> {
        let row = self.rows.get(key)?;
        let text = |name: &String| {
            let at = self.columns.iter().position(|c| c == name);
            at.and_then(|at| row.get(at)).map_or(&[][..], Vec::as_slice)
        };
        Some(columns.iter().map(text).collect())
    }
}

/// What `here` lacks of the record `key` beside `base`, if anything.
fn gap_of(key: &Key, base: &Language, here: &Language) -> Option<Gap> {
    let Some(own) = here.under(key, &base.columns) else {
        return Some(Gap::Missing);
    };
    // A record the compared language has no row for cannot be told translated or not.
    let theirs = base.under(key, &base.columns)?;
    if own
        .iter()
        .zip(&theirs)
        .any(|(o, t)| o.is_empty() && !t.is_empty())
    {
        return Some(Gap::Empty);
    }
    (own == theirs && theirs.iter().any(|t| !t.is_empty())).then_some(Gap::Same)
}

impl Ep8Format {
    /// The keys of the table's records, in the data file's order; `None` for a table whose texts are not found by key.
    fn record_keys(self, data: &[u8]) -> Result<Option<(Vec<Key>, &'static [&'static str])>> {
        let (Some(_), Some(spec)) = (self.texts, spec_of(self.data)) else {
            return Ok(None);
        };
        let data = Held::read(format!("{}.SData", self.data), data);
        let records = Db::open(spec(), std::slice::from_ref(&data))?.held()?;
        Ok(Some((
            records.into_iter().map(|r| r.key).collect(),
            spec().keys,
        )))
    }

    /// The table's languages compared with `base`; `None` for a table whose texts are not found by their key.
    pub fn translations(
        self,
        data: &[u8],
        base: &[u8],
        others: &[&[u8]],
    ) -> Result<Option<Translations>> {
        let (Some(name), Some((keys, key_names))) = (self.texts, self.record_keys(data)?) else {
            return Ok(None);
        };
        let held: HashSet<&Key> = keys.iter().collect();
        let base = Language::read(name, base, key_names)?;
        let counted = |language: &Language, of: Option<&Language>| {
            let mut gaps = LanguageGaps {
                rows: language.count,
                doubled: language.doubled,
                unused: language.rows.keys().filter(|k| !held.contains(k)).count(),
                ..LanguageGaps::default()
            };
            for key in &keys {
                let gap = match of {
                    Some(base) => gap_of(key, base, language),
                    None => (!language.rows.contains_key(key)).then_some(Gap::Missing),
                };
                match gap {
                    Some(Gap::Missing) => gaps.missing += 1,
                    Some(Gap::Empty) => gaps.empty += 1,
                    Some(Gap::Same) => gaps.same += 1,
                    None => gaps.fine += 1,
                }
            }
            gaps
        };
        let others = (others.iter())
            .map(|bytes| {
                Ok(counted(
                    &Language::read(name, bytes, key_names)?,
                    Some(&base),
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Some(Translations {
            records: keys.len(),
            columns: base.columns.clone(),
            base: counted(&base, None),
            others,
        }))
    }

    /// The records `here` lacks `gap` of beside `base`, in the data file's order: how many there are, and those from
    /// `offset`, `limit` at most, their texts read in the table's code page. `None` as [`Ep8Format::translations`].
    pub fn translation_rows(
        self,
        data: &[u8],
        (base, here): (&[u8], &[u8]),
        gap: Gap,
        (offset, limit): (usize, usize),
    ) -> Result<Option<(usize, Vec<GapRow>)>> {
        let (Some(name), Some((keys, key_names))) = (self.texts, self.record_keys(data)?) else {
            return Ok(None);
        };
        let base = Language::read(name, base, key_names)?;
        let here = Language::read(name, here, key_names)?;
        let found: Vec<&Key> = (keys.iter())
            .filter(|key| gap_of(key, &base, &here) == Some(gap))
            .collect();
        let shown = |language: &Language, key: &Key| -> Vec<String> {
            let texts = language.under(key, &base.columns).unwrap_or_default();
            texts.iter().map(|t| self.page.decode_lossy(t)).collect()
        };
        let rows = (found.iter().skip(offset).take(limit))
            .map(|&key| GapRow {
                key: key.clone(),
                base: shown(&base, key),
                here: shown(&here, key),
            })
            .collect();
        Ok(Some((found.len(), rows)))
    }
}
