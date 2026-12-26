//! The values of a pair (legacy/pairs.rs) compared and taken: whether the two files are laid out the
//! same with the same rows, which values differ, and a value taken from one side as the table holds it and put into the
//! other.

use studio_formats::fb::{Schema, Table, Value, Vector};
use studio_formats::tables::path::{At, AtMut, resolve};
use studio_formats::tables::{Identity, Session, Step, TableDocument};

use super::pairs::{Difference, LISTED};

/// Whether the two documents are the same table with the same rows: every list as long on both sides, and each row
/// of a root list the same row by its identity (its key or id). Why not, when not.
pub(super) fn same_layout(a: &Session, b: &Session) -> Result<(), String> {
    let (x, y) = (&a.doc, &b.doc);
    if (x.schema_id, x.layout_id, x.root_object) != (y.schema_id, y.layout_id, y.root_object) {
        return Err("they are not the same table".to_owned());
    }
    same_shape(&x.schema, &x.root, &y.root, &mut Vec::new())?;
    for rule in a.lists() {
        let key = match rule.identity {
            Identity::UniqueKey { field }
            | Identity::FirstMatchId { field }
            | Identity::LastMatchId { field }
            | Identity::IdIsPosition { field }
            | Identity::FirstMatchText { field } => field,
            _ => continue,
        };
        let list = Step::Field(rule.field.to_owned());
        let Ok(At::Slot(t, i)) = resolve(&x.schema, &x.root, std::slice::from_ref(&list)) else {
            continue;
        };
        let rows = match &t.fields[i] {
            Some(Value::Vector(Vector::Tables(rows))) => rows.len(),
            _ => 0,
        };
        for row in 0..rows {
            let at = [list.clone(), Step::Index(row), Step::Field(key.to_owned())];
            if !same_at(x, y, &at) {
                return Err(format!(
                    "row {row} of {} is another row on each side (its {key} differs)",
                    rule.field
                ));
            }
        }
    }
    Ok(())
}

/// Rows a value holds when it is a list of records, of records of bytes or of texts.
pub(super) fn rows_in(schema: &Schema, value: &Value) -> Option<usize> {
    match value {
        Value::Vector(v) => rows_of(schema, v),
        _ => None,
    }
}

pub(super) fn rows_of(schema: &Schema, v: &Vector) -> Option<usize> {
    match v {
        Vector::Tables(rows) => Some(rows.len()),
        Vector::Strings { items, .. } => Some(items.len()),
        Vector::Structs { object, bytes } => {
            let size = schema.object(*object).map_or(1, |o| o.bytesize.max(1));
            Some(bytes.len() / size)
        }
        Vector::Scalars { .. } => None,
    }
}

/// What a value is, to tell two layouts apart: a number, a text, bytes, a record or one kind of list.
fn kind_of(value: &Value) -> u8 {
    match value {
        Value::Scalar(_) => 0,
        Value::String(_) => 1,
        Value::Struct(_) => 2,
        Value::Table(_) => 3,
        Value::Vector(Vector::Scalars { .. }) => 4,
        Value::Vector(Vector::Structs { .. }) => 5,
        Value::Vector(Vector::Strings { .. }) => 6,
        Value::Vector(Vector::Tables(_)) => 7,
    }
}

fn same_shape(schema: &Schema, a: &Table, b: &Table, at: &mut Vec<String>) -> Result<(), String> {
    let place = |at: &[String]| match at.is_empty() {
        true => "the table".to_owned(),
        false => at.join(" › "),
    };
    if a.object != b.object || a.fields.len() != b.fields.len() {
        return Err(format!(
            "{} holds another kind of record on each side",
            place(at)
        ));
    }
    let object = schema.object(a.object).map_err(|e| e.to_string())?;
    for (i, (x, y)) in a.fields.iter().zip(&b.fields).enumerate() {
        at.push(
            object
                .fields
                .get(i)
                .map_or_else(|| i.to_string(), |f| f.name.clone()),
        );
        match (x, y) {
            (Some(Value::Table(x)), Some(Value::Table(y))) => same_shape(schema, x, y, at)?,
            (Some(Value::Vector(Vector::Tables(x))), Some(Value::Vector(Vector::Tables(y))))
                if x.len() == y.len() =>
            {
                for (n, (x, y)) in x.iter().zip(y).enumerate() {
                    at.push(n.to_string());
                    same_shape(schema, x, y, at)?;
                    at.pop();
                }
            }
            (x, y) => {
                let rows =
                    |v: &Option<Value>| v.as_ref().and_then(|v| rows_in(schema, v)).unwrap_or(0);
                let kinds = match (x, y) {
                    (Some(x), Some(y)) => kind_of(x) == kind_of(y),
                    // An absent value is the default: no rows, or the field's own default.
                    (Some(Value::Table(_)), None) | (None, Some(Value::Table(_))) => false,
                    _ => true,
                };
                if !kinds {
                    return Err(format!("{} is laid out differently", place(at)));
                }
                let (n, m) = (rows(x), rows(y));
                if n != m {
                    return Err(format!(
                        "{} has {n} rows in the client's file and {m} in the server's",
                        place(at)
                    ));
                }
            }
        }
        at.pop();
    }
    Ok(())
}

/// Element `i` of a list of numbers or texts, as bytes.
fn element(v: &Vector, i: usize) -> Option<&[u8]> {
    match v {
        Vector::Scalars { base, bytes } => bytes.get(i * base.size()..(i + 1) * base.size()),
        Vector::Strings { items, .. } => items.get(i).map(Vec::as_slice),
        _ => None,
    }
}

/// Whether both documents hold the same bytes at `path`.
pub(super) fn same_at(x: &TableDocument, y: &TableDocument, path: &[Step]) -> bool {
    match (
        resolve(&x.schema, &x.root, path),
        resolve(&y.schema, &y.root, path),
    ) {
        (Ok(a), Ok(b)) => match (a, b) {
            (At::Table(a), At::Table(b)) => a == b,
            (At::Slot(a, i), At::Slot(b, j)) => a.fields.get(i) == b.fields.get(j),
            (At::Vector(a), At::Vector(b)) => a == b,
            (At::Element(a, i), At::Element(b, j)) => element(a, i) == element(b, j),
            (At::Bytes(a, _), At::Bytes(b, _)) => a == b,
            _ => false,
        },
        _ => false,
    }
}

/// `steps` in words: `quests 12 › results 0`.
pub(super) fn words(steps: &[Step]) -> String {
    let mut out = String::new();
    for step in steps {
        match step {
            Step::Field(name) if out.is_empty() => out.push_str(name),
            Step::Field(name) => {
                out.push_str(" › ");
                out.push_str(name);
            }
            Step::Index(n) => {
                out.push(' ');
                out.push_str(&n.to_string());
            }
        }
    }
    out
}

pub(super) struct Found {
    pub(super) listed: Vec<Difference>,
    pub(super) all: usize,
}

impl Found {
    /// A difference in the record at `record` (a path), column `column`: in a list's row, or a record's field.
    fn add(&mut self, record: &[Step], column: &str) {
        let (list, row) = match record.split_last() {
            Some((Step::Index(n), list)) => (list.to_vec(), Some(*n)),
            _ => (record.to_vec(), None),
        };
        self.item(list, row, column);
    }

    fn item(&mut self, list: Vec<Step>, row: Option<usize>, column: &str) {
        self.all += 1;
        if self.listed.len() < LISTED {
            let mut at = list.clone();
            at.extend(row.map(Step::Index));
            let at = match column.is_empty() {
                true => words(&at),
                false => format!(
                    "{}{}{column}",
                    words(&at),
                    if at.is_empty() { "" } else { " › " }
                ),
            };
            let column = column.to_owned();
            self.listed.push(Difference {
                list,
                row,
                column,
                at,
            });
        }
    }
}

/// Every value that differs between `a` and `b`, the record at `path`.
pub(super) fn differences(
    schema: &Schema,
    a: &Table,
    b: &Table,
    path: &mut Vec<Step>,
    found: &mut Found,
) {
    let Ok(object) = schema.object(a.object) else {
        return;
    };
    for (i, (x, y)) in a.fields.iter().zip(&b.fields).enumerate() {
        let name = object.fields.get(i).map_or("", |f| f.name.as_str());
        let list = || {
            let mut list = path.clone();
            list.push(Step::Field(name.to_owned()));
            list
        };
        match (x, y) {
            (Some(Value::Table(x)), Some(Value::Table(y))) => {
                path.push(Step::Field(name.to_owned()));
                differences(schema, x, y, path, found);
                path.pop();
            }
            (Some(Value::Vector(Vector::Tables(x))), Some(Value::Vector(Vector::Tables(y)))) => {
                path.push(Step::Field(name.to_owned()));
                for (n, (x, y)) in x.iter().zip(y).enumerate() {
                    path.push(Step::Index(n));
                    differences(schema, x, y, path, found);
                    path.pop();
                }
                path.pop();
            }
            (
                Some(Value::Vector(Vector::Strings { items: x, .. })),
                Some(Value::Vector(Vector::Strings { items: y, .. })),
            ) => {
                for (n, _) in x.iter().zip(y).enumerate().filter(|(_, (x, y))| x != y) {
                    found.item(list(), Some(n), "value");
                }
            }
            (
                Some(Value::Vector(Vector::Structs { object, bytes: x })),
                Some(Value::Vector(Vector::Structs { bytes: y, .. })),
            ) => {
                let size = schema.object(*object).map_or(1, |o| o.bytesize.max(1));
                for (n, _) in
                    (x.chunks(size).zip(y.chunks(size)).enumerate()).filter(|(_, (x, y))| x != y)
                {
                    found.item(list(), Some(n), "");
                }
            }
            (x, y) if x != y => found.add(path, name),
            _ => {}
        }
    }
}

/// A value taken from a document, as its bytes.
#[derive(Clone)]
pub(super) enum Raw {
    Table(Table),
    Slot(Option<Value>),
    Vector(Vector),
    Bytes(Vec<u8>),
}

fn value_past_plain(value: &Value) -> bool {
    match value {
        Value::Scalar(_) => false,
        Value::String(text) | Value::Struct(text) => !text.is_ascii(),
        Value::Table(table) => table_past_plain(table),
        Value::Vector(vector) => vector_past_plain(vector),
    }
}

fn table_past_plain(table: &Table) -> bool {
    table.fields.iter().flatten().any(value_past_plain)
}

fn vector_past_plain(vector: &Vector) -> bool {
    match vector {
        Vector::Scalars { .. } => false,
        Vector::Structs { bytes, .. } => !bytes.is_ascii(),
        Vector::Strings { items, .. } => items.iter().any(|text| !text.is_ascii()),
        Vector::Tables(tables) => tables.iter().any(table_past_plain),
    }
}

impl Raw {
    /// Whether the value may hold a text with a letter past ASCII (bytes that are no number are taken for text: a
    /// value that only may be one is held back as one that is).
    pub(super) fn past_plain(&self) -> bool {
        match self {
            Raw::Table(table) => table_past_plain(table),
            Raw::Slot(value) => value.as_ref().is_some_and(value_past_plain),
            Raw::Vector(vector) => vector_past_plain(vector),
            Raw::Bytes(bytes) => !bytes.is_ascii(),
        }
    }
}

pub(super) fn take(at: At<'_>) -> Option<Raw> {
    Some(match at {
        At::Table(t) => Raw::Table(t.clone()),
        At::Slot(t, i) => Raw::Slot(t.fields.get(i).cloned().flatten()),
        At::Vector(v) => Raw::Vector(v.clone()),
        At::Element(v, i) => Raw::Bytes(element(v, i)?.to_vec()),
        At::Bytes(b, _) => Raw::Bytes(b.to_vec()),
    })
}

pub(super) fn put(at: AtMut<'_>, raw: Raw) -> Option<()> {
    match (at, raw) {
        (AtMut::Table(t), Raw::Table(n)) => *t = n,
        (AtMut::Slot(t, i), Raw::Slot(n)) => *t.fields.get_mut(i)? = n,
        (AtMut::Vector(v), Raw::Vector(n)) => *v = n,
        (AtMut::Element(Vector::Scalars { base, bytes }, i), Raw::Bytes(n)) => {
            let size = base.size();
            let to = bytes
                .get_mut(i * size..(i + 1) * size)
                .filter(|to| to.len() == n.len())?;
            to.copy_from_slice(&n);
        }
        (AtMut::Element(Vector::Strings { items, .. }, i), Raw::Bytes(n)) => *items.get_mut(i)? = n,
        (AtMut::Bytes(to, _), Raw::Bytes(n)) if to.len() == n.len() => to.copy_from_slice(&n),
        _ => return None,
    }
    Some(())
}
