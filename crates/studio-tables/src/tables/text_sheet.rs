//! A table's texts as a translator's sheet: every text the grid shows, an empty one too, with the record it belongs
//! to and a name that stays the same in another language's copy of the table and in another client's.
//!
//! The texts are read through [`Session::view`], so a text is here as it is typed into in the grid, and
//! [`Session::set`] at its path writes it. A cell is found again by its [`SheetCell::id`]: the list, what the row is
//! found by (the columns [`Session::view`] names as its identity, else its place), and the field. Two rows of one
//! list with the same identity have the same id: their cells are [`SheetCell::doubled`], and are never written by id.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::path::{Path, Step};
use super::session::{CellKind, Session};
use super::text::CodePage;
use crate::error::Result;

/// The lists of numbers a row may hold: they have no text, and are not opened.
const NUMBERS: [&str; 11] = [
    "bool", "byte", "ubyte", "short", "ushort", "int", "uint", "long", "ulong", "float", "double",
];
/// A text that is the same bytes under a second name ends its name so (an item's `name_text` beside its `name`,
/// `rules.rs`, `f("Item", "name_text", CodePageText, …)`): the sheet shows the first alone.
const SECOND_NAME: &str = "_text";

/// The lists whose rows people know by other columns than all that identify them: an item is its type and its
/// number in the type (`1:2`, as every message of the studio writes it), which its key and its record repeat.
const KNOWN_BY: [(&str, &[&str]); 1] = [("items", &["type", "type_id"])];

/// One text of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetCell {
    pub id: String,
    /// What its record is found by, as the grid shows it: `1:2`, `74`, or its place in a list without numbers.
    pub record: String,
    /// The field, from the record: `name`, `levels[3].description`.
    pub field: String,
    pub path: Path,
    pub text: String,
    /// Why it cannot be typed into, when it cannot.
    pub locked: Option<String>,
    /// Another row of its list is found by the same numbers.
    pub doubled: bool,
}

struct Walk<'a> {
    session: &'a Session,
    out: Vec<SheetCell>,
    /// The fields a look into found no text in, each as its record's type and its name: they are not opened again.
    textless: HashSet<String>,
}

/// Where the walk is: the path, the id so far, the record's own words and the field from the record.
struct At<'a> {
    path: &'a [Step],
    id: &'a str,
    record: &'a str,
    field: &'a str,
}

fn joined(of: &str, name: &str, with: char) -> String {
    match of.is_empty() {
        true => name.to_owned(),
        false => format!("{of}{with}{name}"),
    }
}

impl Walk<'_> {
    /// The texts under `at`: whether what was looked at settles that its type holds none (there were rows, and no
    /// list below them was empty or left open itself), and whether any text was among them.
    fn under(&mut self, at: &At) -> Result<(bool, bool)> {
        let view = self.session.view(at.path, 0, usize::MAX, "", None, None)?;
        let fields = matches!(view.kind, "record" | "struct");
        let top = at.record.is_empty() && !fields;
        let (mut found, mut open) = (false, false);
        for (place, row) in view.rows.iter().enumerate() {
            let here = [at.path, std::slice::from_ref(&row.step)].concat();
            // A row of a list is a record of its own at the top, and a numbered part of its record below it.
            let (id, record, field) = match (fields, top) {
                (true, _) => (at.id.to_owned(), at.record.to_owned(), at.field.to_owned()),
                (false, true) => {
                    let known = KNOWN_BY.iter().find(|(list, _)| at.id == *list);
                    let counts = |name: &str| match known {
                        Some((_, by)) => by.contains(&name),
                        None => view.protected_fields.contains(&name),
                    };
                    let key = (view.columns.iter().zip(&row.cells))
                        // A column that is a part of another's value says nothing more.
                        .filter(|(c, _)| known.is_some() || c.part_of.is_none())
                        .filter(|(c, _)| counts(&c.key))
                        .map(|(_, cell)| cell.text.as_str())
                        .collect::<Vec<_>>();
                    let key = match key.is_empty() {
                        // A list found by nothing but its order: the row's number as the grid counts it, which is
                        // the number the game knows a monster or a skill of such a list by.
                        true => row.label.clone(),
                        false => key.join(":"),
                    };
                    (joined(at.id, &key, '/'), key, String::new())
                }
                (false, false) => {
                    let part = format!("{}[{}]", at.field, place + 1);
                    (
                        format!("{}[{}]", at.id, place + 1),
                        at.record.to_owned(),
                        part,
                    )
                }
            };
            let names: Vec<&str> = match fields {
                true => vec![row.label.as_str()],
                false => view.columns.iter().map(|c| c.key.as_str()).collect(),
            };
            for (column, cell) in view.columns.iter().zip(&row.cells) {
                let name = if fields {
                    row.label.as_str()
                } else {
                    column.key.as_str()
                };
                let mut path = here.clone();
                path.extend(column.step.clone());
                // A value that is the row itself (a list of texts) has no name of its own.
                let named = fields || column.step.is_some();
                let (id, field) = match named {
                    true => (joined(&id, name, '/'), joined(&field, name, '.')),
                    false => (id.clone(), field.clone()),
                };
                match cell.kind {
                    CellKind::Utf8 | CellKind::CodePage => {
                        let first = name.strip_suffix(SECOND_NAME);
                        if first.is_some_and(|first| names.contains(&first)) {
                            continue;
                        }
                        found = true;
                        let typed = cell.editable && column.editable;
                        self.out.push(SheetCell {
                            id,
                            record: record.clone(),
                            field,
                            path,
                            text: cell.text.clone(),
                            locked: (!typed).then(|| locked(&column.note)),
                            doubled: false,
                        });
                    }
                    CellKind::List | CellKind::Record | CellKind::Struct => {
                        // A record's fields share one column, which does not say their types.
                        let inner = column.ty.trim_matches(['[', ']']);
                        let of = format!("{}.{name}", view.type_name);
                        if (!fields && NUMBERS.contains(&inner)) || self.textless.contains(&of) {
                            continue;
                        }
                        let below = At {
                            path: &path,
                            id: &id,
                            record: &record,
                            field: &field,
                        };
                        match self.under(&below)? {
                            (_, true) => found = true,
                            // An empty list says nothing of its type, and neither does one whose own lists were
                            // empty: only what was looked at to the bottom is remembered. Else a record whose
                            // inner lists have rows would be passed over for one before it whose lists had none.
                            (true, false) => drop(self.textless.insert(of)),
                            (false, false) => open = true,
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok((!view.rows.is_empty() && !open, found))
    }
}

fn locked(note: &str) -> String {
    match note.is_empty() {
        true => "the table shows it and takes no other text".to_owned(),
        false => note.to_owned(),
    }
}

/// Every text of `session`, in the grid's order.
pub fn cells(session: &Session) -> Result<Vec<SheetCell>> {
    let mut walk = Walk {
        session,
        out: Vec::new(),
        textless: HashSet::new(),
    };
    let root = At {
        path: &[],
        id: "",
        record: "",
        field: "",
    };
    walk.under(&root)?;
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for cell in &walk.out {
        *seen.entry(&cell.id).or_default() += 1;
    }
    let doubled: HashSet<String> = (seen.into_iter())
        .filter(|(_, n)| *n > 1)
        .map(|(id, _)| id.to_owned())
        .collect();
    for cell in &mut walk.out {
        cell.doubled = doubled.contains(&cell.id);
    }
    Ok(walk.out)
}

/// What a text is in its file: how long, and what of it the file's code page cannot hold.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Facts {
    /// Its bytes in the code page, without an ending NUL; of a text the page cannot hold, of what it can.
    pub bytes: usize,
    /// The characters the code page has no bytes for, each once, in the text's order.
    pub unheld: Vec<char>,
    /// The marks in it that are not drawn as they stand: `{c3}`, `{/c}`, `<name>`, `\n`, `%d`, each as often as it
    /// stands there, in order.
    pub marks: Vec<String>,
}

/// A text of the grid written out for bytes it could not read is not text to measure (`#` and hex digits,
/// `tables/text.rs`).
fn as_bytes(text: &str) -> bool {
    super::text::is_hex_form(text)
}

pub fn facts(text: &str, page: CodePage) -> Facts {
    if as_bytes(text) {
        return Facts::default();
    }
    let (mut bytes, mut unheld) = (0, Vec::new());
    match page.encode_exact(text) {
        Ok(all) => bytes = all.len(),
        Err(_) => {
            let mut one = [0u8; 4];
            for c in text.chars() {
                match page.encode_exact(c.encode_utf8(&mut one)) {
                    Ok(held) => bytes += held.len(),
                    Err(_) if !unheld.contains(&c) => unheld.push(c),
                    Err(_) => {}
                }
            }
        }
    }
    Facts {
        bytes,
        unheld,
        marks: marks(text),
    }
}

/// The marks of `text`, in order: a code in braces, a name in angle brackets, a typed line break (a backslash and an
/// n, `session/name_text.rs` `BREAKS`), and a percent sign with its letter. They are compared as text between two
/// languages; what the game does with each is its own matter.
pub fn marks(text: &str) -> Vec<String> {
    const CONVERSIONS: &str = "dsufxXc%";
    let chars: Vec<char> = text.chars().collect();
    let closed = |from: usize, close: char, open: char| {
        let rest = &chars[from + 1..];
        let end = rest.iter().position(|&c| c == close || c == open)?;
        (rest[end] == close && end > 0).then_some(from + 1 + end)
    };
    let (mut out, mut at) = (Vec::new(), 0);
    while at < chars.len() {
        let end = match chars[at] {
            '{' => closed(at, '}', '{'),
            '<' => closed(at, '>', '<'),
            '\\' => (chars.get(at + 1) == Some(&'n')).then_some(at + 1),
            '%' => {
                let digits = chars[at + 1..].iter().take_while(|c| c.is_ascii_digit());
                let letter = at + 1 + digits.count();
                (chars.get(letter))
                    .is_some_and(|c| CONVERSIONS.contains(*c))
                    .then_some(letter)
            }
            _ => None,
        };
        match end {
            Some(end) => {
                let mark: String = chars[at..=end].iter().collect();
                // Letter case tells no two codes apart (`{C3}`, `{/C}`).
                out.push(match mark.starts_with('{') {
                    true => mark.to_ascii_lowercase(),
                    false => mark,
                });
                at = end + 1;
            }
            None => at += 1,
        }
    }
    out
}

/// The marks one text has more often than the other, each with how often in `base` and in `here`; empty when they
/// have the same marks as often (their order may differ: languages order their words differently).
pub fn marks_differ(base: &[String], here: &[String]) -> Vec<(String, usize, usize)> {
    let count = |of: &[String], mark: &String| of.iter().filter(|m| *m == mark).count();
    let mut all: Vec<&String> = base.iter().chain(here).collect();
    all.sort();
    all.dedup();
    (all.into_iter())
        .map(|mark| (mark.clone(), count(base, mark), count(here, mark)))
        .filter(|(_, a, b)| a != b)
        .collect()
}

#[cfg(test)]
#[path = "text_sheet_tests.rs"]
mod tests;
