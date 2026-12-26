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
use crate::tables::text::CodePage;

/// What a language lacks of one record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Gap {
    /// Its text file has no row for the record.
    Missing,
    /// A text is empty where the compared language has one.
    Empty,
    /// Every text is the compared language's, and at least one is not empty: byte for byte in one code page, the same
    /// letters when the two files are read in two.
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

/// A text file as the comparison reads it: its columns, and the last row of each key.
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
        // Of a key listed twice the last row counts, as the table itself reads it (`texts_of` in `ep8.rs`): what is
        // compared here is what the table shows.
        for (key, row) in texts.rows {
            rows.insert(key, row);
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

/// What `here` lacks of the record `key` beside `base`, if anything. `pages` are the code pages the two files are read
/// in, `base`'s first: a text is the same as the compared language's when it reads the same, which between two pages
/// is not when its bytes are the same.
fn gap_of(key: &Key, base: &Language, here: &Language, pages: (CodePage, CodePage)) -> Option<Gap> {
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
    let same = (own.iter().zip(&theirs)).all(|(o, t)| same_text(t, o, pages));
    (same && theirs.iter().any(|t| !t.is_empty())).then_some(Gap::Same)
}

/// Whether `base`, read in the first of `pages`, and `here`, read in the second, are one text. In one page, and for
/// plain ASCII, that is the same bytes. Between two pages it is the same letters; bytes that are no text in their page
/// are the same only as bytes.
fn same_text(base: &[u8], here: &[u8], (base_page, here_page): (CodePage, CodePage)) -> bool {
    if base_page == here_page || (base.is_ascii() && here.is_ascii()) {
        return base == here;
    }
    match (base_page.decode_exact(base), here_page.decode_exact(here)) {
        (Some(base), Some(here)) => base == here,
        _ => base == here,
    }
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
        let others: Vec<(&[u8], CodePage)> = others.iter().map(|o| (*o, self.page)).collect();
        self.translations_in(data, (base, self.page), &others)
    }

    /// [`Ep8Format::translations`], each language's file with the code page it is read in: two languages of one table
    /// are not always written in one page, and a text is the same in both when it reads the same.
    pub fn translations_in(
        self,
        data: &[u8],
        (base, base_page): (&[u8], CodePage),
        others: &[(&[u8], CodePage)],
    ) -> Result<Option<Translations>> {
        let (Some(name), Some((keys, key_names))) = (self.texts, self.record_keys(data)?) else {
            return Ok(None);
        };
        let held: HashSet<&Key> = keys.iter().collect();
        let base = Language::read(name, base, key_names)?;
        let counted = |language: &Language, of: Option<(&Language, CodePage)>| {
            let mut gaps = LanguageGaps {
                rows: language.count,
                doubled: language.doubled,
                unused: language.rows.keys().filter(|k| !held.contains(k)).count(),
                ..LanguageGaps::default()
            };
            for key in &keys {
                let gap = match of {
                    Some((base, page)) => gap_of(key, base, language, (base_page, page)),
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
            .map(|(bytes, page)| {
                Ok(counted(
                    &Language::read(name, bytes, key_names)?,
                    Some((&base, *page)),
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
        files: (&[u8], &[u8]),
        gap: Gap,
        page: (usize, usize),
    ) -> Result<Option<(usize, Vec<GapRow>)>> {
        self.translation_rows_in(data, files, (self.page, self.page), gap, page)
    }

    /// [`Ep8Format::translation_rows`], each language's texts read in the code page of its own file (`pages`, the
    /// compared language's first): two languages of one table are not always written in one page.
    pub fn translation_rows_in(
        self,
        data: &[u8],
        (base, here): (&[u8], &[u8]),
        (base_page, here_page): (CodePage, CodePage),
        gap: Gap,
        (offset, limit): (usize, usize),
    ) -> Result<Option<(usize, Vec<GapRow>)>> {
        let (Some(name), Some((keys, key_names))) = (self.texts, self.record_keys(data)?) else {
            return Ok(None);
        };
        let base = Language::read(name, base, key_names)?;
        let here = Language::read(name, here, key_names)?;
        let found: Vec<&Key> = (keys.iter())
            .filter(|key| gap_of(key, &base, &here, (base_page, here_page)) == Some(gap))
            .collect();
        let shown = |language: &Language, page: CodePage, key: &Key| -> Vec<String> {
            let texts = language.under(key, &base.columns).unwrap_or_default();
            texts.iter().map(|t| page.decode_lossy(t)).collect()
        };
        let rows = (found.iter().skip(offset).take(limit))
            .map(|&key| GapRow {
                key: key.clone(),
                base: shown(&base, base_page, key),
                here: shown(&here, here_page, key),
            })
            .collect();
        Ok(Some((found.len(), rows)))
    }
}

/// The texts of the language file `name` for the rows of the open table `doc` that have its keys, each at the field of
/// the row it would go to: what a search of a client's texts looks through for the languages a table is not opened in.
/// A row of the file that no row of the table answers is left out, as the game never shows it. Refused for a file that
/// is no language file of this table, and for the texts of NPCs and quests, which have no key.
pub fn language_texts(
    name: &str,
    bytes: &[u8],
    doc: &crate::tables::TableDocument,
    page: crate::tables::text::CodePage,
) -> Result<Vec<crate::tables::texts::TextAt>> {
    use super::ep8_texts::LanguageFile;
    use crate::tables::Step;
    use crate::tables::texts::{TextAt, readable};
    let lists = doc.schema.object(doc.root.object)?.fields.iter();
    let mut read = None;
    // The file says which list it is of: a table has one or two (the skills of players and of monsters).
    for list in lists {
        let at = [Step::Field(list.name.clone())];
        if let Ok(file) = LanguageFile::read(name, bytes, doc.schema_id, &at) {
            read = Some(file);
            break;
        }
    }
    let Some(file) = read else {
        return Err(crate::error::FormatError::invalid(format!(
            "{name} is no language file of this table"
        )));
    };
    let rows = file.table_rows(&doc.schema, &doc.root)?;
    let mut out = Vec::new();
    for (key, texts) in &file.rows {
        let Some(paths) = rows.get(key) else {
            continue;
        };
        for (column, text) in file.columns.iter().zip(texts) {
            let Some(text) = readable(text, |b| file.unicode(b, page)) else {
                continue;
            };
            let Some(to) = column.to.first() else {
                continue;
            };
            for row in paths {
                let path = [row.as_slice(), to.as_slice()].concat();
                out.push(TextAt {
                    path,
                    text: text.clone(),
                });
            }
        }
    }
    Ok(out)
}
