//! Every text a table holds, with where it is: what a search of texts looks through.
//!
//! A text is a `string` field, or a `[ubyte]` field the rules call text in the client's code page
//! ([`FieldKind::CodePageText`]). It is read up to its first NUL, as the game reads it; one that is empty there, or
//! that holds control characters, is no text anyone searches for and is left out.

use std::collections::HashSet;

use super::TableDocument;
use super::path::{Path, Step};
use super::rules::{FieldKind, RootRules};
use super::text::CodePage;
use crate::error::Result;
use crate::fb::{BaseType, Schema, Table, Value, Vector};

/// One text and the field it is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextAt {
    pub path: Path,
    pub text: String,
}

/// `bytes` as a text people read, or `None` ([the module's rule](self)).
pub fn readable(bytes: &[u8], decode: impl Fn(&[u8]) -> String) -> Option<String> {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    let text = decode(&bytes[..end]);
    let text = text.trim();
    let odd = |c: char| c.is_control() && !matches!(c, '\t' | '\r' | '\n');
    (!text.is_empty() && !text.contains(odd)).then(|| text.to_owned())
}

/// The texts of `doc`, row after row, a row's fields in the order its layout keeps them. `None` once `stop` says so.
pub fn texts(
    doc: &TableDocument,
    rules: &RootRules,
    page: CodePage,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Vec<TextAt>>> {
    let in_page = (rules.fields.iter())
        .filter(|f| matches!(f.kind, FieldKind::CodePageText))
        .map(|f| (f.object, f.field))
        .collect();
    let mut walk = Walk {
        schema: &doc.schema,
        in_page,
        page,
        stop,
        path: Vec::new(),
        out: Vec::new(),
    };
    Ok(walk.table(&doc.root)?.then_some(walk.out))
}

struct Walk<'a> {
    schema: &'a Schema,
    /// The `[ubyte]` fields that are text, by their object's short name.
    in_page: HashSet<(&'static str, &'static str)>,
    page: CodePage,
    stop: &'a dyn Fn() -> bool,
    path: Path,
    out: Vec<TextAt>,
}

impl Walk<'_> {
    fn keep(&mut self, text: Option<String>) {
        if let Some(text) = text {
            let path = self.path.clone();
            self.out.push(TextAt { path, text });
        }
    }

    /// False once stopped.
    fn table(&mut self, table: &Table) -> Result<bool> {
        let object = self.schema.object(table.object)?;
        let of = object.short_name();
        for (field, value) in object.fields.iter().zip(&table.fields) {
            let Some(value) = value else {
                continue;
            };
            self.path.push(Step::Field(field.name.clone()));
            let utf8 = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
            match value {
                Value::String(bytes) => self.keep(readable(bytes, utf8)),
                Value::Vector(Vector::Scalars {
                    base: BaseType::UByte,
                    bytes,
                }) if self.in_page.contains(&(of, field.name.as_str())) => {
                    let page = self.page;
                    self.keep(readable(bytes, |b| page.decode_lossy(b)));
                }
                Value::Vector(Vector::Strings { items, .. }) => {
                    for (i, item) in items.iter().enumerate() {
                        self.path.push(Step::Index(i));
                        self.keep(readable(item, utf8));
                        self.path.pop();
                    }
                }
                Value::Table(inner) => {
                    if !self.table(inner)? {
                        return Ok(false);
                    }
                }
                Value::Vector(Vector::Tables(rows)) => {
                    for (i, row) in rows.iter().enumerate() {
                        if self.path.len() == 1 && (self.stop)() {
                            return Ok(false);
                        }
                        self.path.push(Step::Index(i));
                        let on = self.table(row)?;
                        self.path.pop();
                        if !on {
                            return Ok(false);
                        }
                    }
                }
                _ => {}
            }
            self.path.pop();
        }
        Ok(true)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "texts_tests.rs"]
mod tests;
