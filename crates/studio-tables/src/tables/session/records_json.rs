//! Whole records as JSON clipboard text, for scripts and other tools: a list of objects, one a record, whose names are
//! the list's column keys in schema order. It stands for the same lines as the tab-separated text ([`super::records`]):
//! a paste turns it into those lines, and everything after that (which columns are written, what is refused) is the
//! one rule of record pastes.

use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;

use super::{CellKind, Result, refuse};

/// The largest whole number a JSON reader that keeps numbers as doubles (JavaScript) reads back exactly.
const SAFE_INTEGER: u64 = (1 << 53) - 1;

/// Whether clipboard text is read as JSON: it starts with a list or an object. Tab-separated records start with a
/// column key, which is neither.
pub(super) fn is_json(text: &str) -> bool {
    text.trim_start().starts_with(['[', '{'])
}

/// A cell's text as a JSON value: a whole number of an integer column as a number, when it is written the one way
/// a number is and a reader of doubles keeps it exactly; `true` and `false` of a yes/no column as they are; anything
/// else as text, so that what is pasted back is the text that was copied.
fn value(kind: CellKind, text: &str) -> String {
    let whole = || {
        let digits = text.strip_prefix('-').unwrap_or(text);
        digits.parse::<u64>().is_ok_and(|n| {
            n <= SAFE_INTEGER && n.to_string() == digits && (n != 0 || digits == text)
        })
    };
    match kind {
        CellKind::Integer if whole() => text.to_owned(),
        CellKind::Bool if text == "true" || text == "false" => text.to_owned(),
        _ => Value::from(text).to_string(),
    }
}

/// Records as JSON text: one object a line, the names in the order of `keys`.
pub(super) fn format_json(keys: &[String], kinds: &[CellKind], records: &[Vec<String>]) -> String {
    let lines: Vec<String> = records
        .iter()
        .map(|record| {
            let fields: Vec<String> = keys
                .iter()
                .zip(kinds)
                .zip(record)
                .map(|((key, kind), text)| {
                    format!("{}: {}", Value::from(key.as_str()), value(*kind, text))
                })
                .collect();
            format!("  {{{}}}", fields.join(", "))
        })
        .collect();
    format!("[\r\n{}\r\n]", lines.join(",\r\n"))
}

/// An object as it is written: its names in order, one named twice kept twice (a map would keep the last without a
/// word).
struct Record(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Record {
    fn deserialize<D: Deserializer<'de>>(from: D) -> std::result::Result<Self, D::Error> {
        struct Fields;
        impl<'de> Visitor<'de> for Fields {
            type Value = Record;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a record: an object of column names and their values")
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Record, A::Error> {
                let mut fields = Vec::new();
                while let Some(field) = map.next_entry::<String, Value>()? {
                    fields.push(field);
                }
                Ok(Record(fields))
            }
        }
        from.deserialize_map(Fields)
    }
}

/// The text a JSON value stands for in a cell, or what it is when it is none.
fn text_of(value: &Value) -> std::result::Result<String, &'static str> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(yes) => Ok(yes.to_string()),
        Value::Null => Err("null"),
        Value::Array(_) => Err("a list"),
        Value::Object(_) => Err("an object"),
    }
}

/// The lines JSON records stand for: the first record's names, then one line a record with its values under them. A
/// list of objects, or one object for one record. Every record names the same columns, each once; a value is text, a
/// number, `true` or `false`. Anything else is refused by its record's number, and nothing is left out or guessed.
pub(super) fn json_lines(text: &str) -> Result<Vec<Vec<String>>> {
    let not_json =
        |e: serde_json::Error| refuse(format!("the clipboard starts like JSON but is not: {e}"));
    let records: Vec<Record> = if text.trim_start().starts_with('[') {
        serde_json::from_str(text).map_err(not_json)?
    } else {
        vec![serde_json::from_str(text).map_err(not_json)?]
    };
    let Some(first) = records.first() else {
        return Err(refuse("the clipboard holds a JSON list with no records"));
    };
    let header: Vec<String> = first.0.iter().map(|(name, _)| name.clone()).collect();
    if header.is_empty() {
        return Err(refuse("record 1 names no column"));
    }
    let mut lines = vec![header.clone()];
    for (i, Record(fields)) in records.iter().enumerate() {
        let n = i + 1;
        let mut line = Vec::with_capacity(header.len());
        for name in &header {
            let mut named = fields.iter().filter(|(k, _)| k == name);
            let Some((_, value)) = named.next() else {
                return Err(refuse(format!(
                    "record {n} has no \"{name}\", which record 1 has: every record names the same columns"
                )));
            };
            if named.next().is_some() {
                return Err(refuse(format!("record {n} names \"{name}\" twice")));
            }
            line.push(text_of(value).map_err(|what| {
                refuse(format!(
                    "record {n}: \"{name}\" is {what}: a value is text, a number, true or false"
                ))
            })?);
        }
        if let Some((extra, _)) = fields.iter().find(|(k, _)| !header.contains(k)) {
            return Err(refuse(format!(
                "record {n} names \"{extra}\", which record 1 does not: every record names the same columns"
            )));
        }
        lines.push(line);
    }
    Ok(lines)
}
