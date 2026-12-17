//! The server's definition files (the `gamedef` CSVs), changed so that only the edited values differ, and the
//! migration that makes the same change to the game database's `ps_gamedefs`.
//!
//! The world server reads the CSVs or the database, so a change is always both. The
//! migration runs one transaction per file (no `BEGIN`/`COMMIT` of its own) and
//! is guarded: a value the database no longer has as it was stops it, and nothing is applied.

use std::collections::HashMap;
use std::ops::Range;

use crate::error::{FormatError, Result};

/// A server table: its CSV and its `ps_gamedefs` table.
#[derive(Debug, PartialEq, Eq)]
pub struct ServerTable {
    /// The file in the `gamedef` folder.
    pub file: &'static str,
    /// The table in `ps_gamedefs`; its columns are the CSV's in lower case.
    pub table: &'static str,
    /// The columns that find a row.
    pub keys: &'static [&'static str],
    /// The text columns with the most bytes each holds (`v68_gamedefs.py` `NAME_WIDTH`, `read_products`); every other
    /// column is an integer (migration 0124).
    pub texts: &'static [(&'static str, usize)],
}

pub static ITEMS: ServerTable = ServerTable {
    file: "Items.csv",
    table: "items",
    keys: &["ItemID"],
    texts: &[("ItemName", 128)],
};

pub static PRODUCTS: ServerTable = ServerTable {
    file: "ProductList.csv",
    table: "productlist",
    keys: &["productcode"],
    // varchar(20): the 21 bytes of the server's and the client's records end in a NUL.
    texts: &[("productcode", 20), ("productname", 50)],
};

pub static MOBS: ServerTable = ServerTable {
    file: "Mobs.csv",
    table: "mobs",
    keys: &["MobID"],
    texts: &[("MobName", 128)],
};

/// Level 100 is a monster's or NPC's skill.
pub static SKILLS: ServerTable = ServerTable {
    file: "Skills.csv",
    table: "skills",
    keys: &["SkillID", "SkillLevel"],
    texts: &[("SkillName", 128), ("UpdateDate", 19)],
};

pub static EXP: ServerTable = ServerTable {
    file: "ExpDefs.csv",
    table: "expdefs",
    keys: &["Level", "Grow"],
    texts: &[],
};

pub static STATUS: ServerTable = ServerTable {
    file: "StatusDefs.csv",
    table: "statusdefs",
    keys: &["Level", "Job"],
    texts: &[],
};

pub static BASE_ITEMS: ServerTable = ServerTable {
    file: "BaseItemsDefs.csv",
    table: "baseitemsdefs",
    keys: &["Family", "Job", "Slot"],
    texts: &[],
};

/// A monster's nine drop slots. A rate is the percent as typed, in the CSV and in the grid; only the database keeps
/// slots 7 to 9 in parts of 1,000,000 ([`ServerTable::database`]).
pub static DROPS: ServerTable = ServerTable {
    file: "MobItems.csv",
    table: "mobitems",
    keys: &["MobID", "ItemOrder"],
    texts: &[],
};

/// 0 to 100 with up to 4 decimals: the database keeps no smaller part of a percent.
pub(crate) fn is_percent(value: f64) -> bool {
    let text = value.to_string();
    let decimals = text.split_once('.').map_or(0, |(_, d)| d.len());
    (0.0..=100.0).contains(&value) && value.is_sign_positive() && decimals <= 4
}

/// Digits, with up to `decimals` more after a dot: no sign, exponent or other way to write a number.
pub(crate) fn is_plain(text: &str, decimals: usize) -> bool {
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    match text.trim().split_once('.') {
        Some((whole, part)) => {
            digits(whole) && digits(part) && (1..=decimals).contains(&part.len())
        }
        None => digits(text.trim()) && !text.trim().is_empty(),
    }
}

fn invalid(message: impl Into<String>) -> FormatError {
    FormatError::Invalid(message.into())
}

/// A CSV with the place of every field, so a field can be changed without touching another.
pub struct Csv<'a> {
    text: &'a str,
    /// The header's columns.
    pub columns: Vec<String>,
    /// Each data row's extent with its line end, and its fields' with their quotes.
    rows: Vec<Row>,
}

impl<'a> Csv<'a> {
    /// Every row must have the header's width (refuses the file otherwise).
    pub fn parse(text: &'a str) -> Result<Self> {
        let mut rows = split(text)?.into_iter();
        let header = rows.next().ok_or_else(|| invalid("the file is empty"))?;
        let columns: Vec<String> = header.1.iter().map(|f| unquote(&text[f.clone()])).collect();
        let rows: Vec<_> = rows.collect();
        for (i, (_, fields)) in rows.iter().enumerate() {
            if fields.len() != columns.len() {
                return Err(invalid(format!(
                    "row {} has {} values, the header {}",
                    i + 1,
                    fields.len(),
                    columns.len()
                )));
            }
        }
        Ok(Self {
            text,
            columns,
            rows,
        })
    }

    /// The place of `column`, whatever its case.
    pub fn column(&self, name: &str) -> Result<usize> {
        let at = self
            .columns
            .iter()
            .position(|c| c.eq_ignore_ascii_case(name));
        at.ok_or_else(|| invalid(format!("there is no column {name}")))
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// A value of a row, without its quotes.
    pub fn value(&self, row: usize, column: usize) -> String {
        unquote(&self.text[self.rows[row].1[column].clone()])
    }

    /// The rows by key, the first of a key kept (as the server's loader keeps one).
    pub fn by_key(&self, table: &ServerTable) -> Result<HashMap<String, usize>> {
        let keys = table.keys.iter().map(|k| self.column(k));
        let keys = keys.collect::<Result<Vec<_>>>()?;
        let mut rows = HashMap::with_capacity(self.len());
        for row in 0..self.len() {
            let key: Vec<String> = keys.iter().map(|&k| self.value(row, k)).collect();
            rows.entry(key.join("/")).or_insert(row);
        }
        Ok(rows)
    }
}

type Row = (Range<usize>, Vec<Range<usize>>);

fn split(text: &str) -> Result<Vec<Row>> {
    let bytes = text.as_bytes();
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let (mut rows, mut fields) = (Vec::new(), Vec::new());
    let (mut row, mut field, mut quoted) = (start, start, false);
    for at in start..bytes.len() {
        match bytes[at] {
            b'"' => quoted = !quoted,
            b',' if !quoted => {
                fields.push(field..at);
                field = at + 1;
            }
            b'\n' if !quoted => {
                let end = at - usize::from(at > field && bytes[at - 1] == b'\r');
                if !(fields.is_empty() && field == end) {
                    fields.push(field..end);
                    rows.push((row..at + 1, std::mem::take(&mut fields)));
                }
                (row, field) = (at + 1, at + 1);
            }
            _ => {}
        }
    }
    if quoted {
        return Err(invalid("the file ends inside a quoted value"));
    }
    if field < bytes.len() || !fields.is_empty() {
        fields.push(field..bytes.len());
        rows.push((row..bytes.len(), fields));
    }
    Ok(rows)
}

fn unquote(raw: &str) -> String {
    match raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => raw.to_owned(),
    }
}

/// A text as SQL. With a backslash in it as `E'..'`, which reads the same whatever `standard_conforming_strings` is.
pub fn literal(text: &str) -> String {
    let quoted = text.replace('\'', "''");
    if quoted.contains('\\') {
        return format!("E'{}'", quoted.replace('\\', "\\\\"));
    }
    format!("'{quoted}'")
}
