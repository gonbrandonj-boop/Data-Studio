//! The references of a whole table that find no row: each value the rules name a reference ([`RootRules::refs`]), asked
//! as the grid asks for its label ([`reference_label`]).

use std::collections::HashMap;

use super::TableDocument;
use super::cells::show_scalar;
use super::labels::{
    Formula, Held, LabelSource, LabelState, RefRule, Target, Values, held, is_sentinel, key_of,
    reference_label, struct_values, table_values,
};
use super::path::{Inline, Path, Step, inline_of};
pub use super::relations::is_own_file;
use super::rules::{Identity, RootRules};
use crate::error::Result;
use crate::fb::{Schema, Table, Value, Vector};

/// A reference that finds no row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    /// Its field, or its place in an id list.
    pub path: Path,
    pub target: Target,
    /// The grid's words for it.
    pub why: String,
}

/// What [`links`] found.
#[derive(Debug, Default)]
pub struct Links {
    /// The references that were looked up.
    pub checked: usize,
    pub broken: Vec<Broken>,
    /// The references whose target the source does not have, by target.
    pub not_checked: HashMap<Target, usize>,
}

/// Looks up every reference of `doc` in `source`. Empty ones and the data's values for "none" are no references. `None`
/// once `stop`, asked at each row of a root list, says so.
pub fn links(
    doc: &TableDocument,
    rules: &RootRules,
    source: &dyn LabelSource,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Links>> {
    let mut walk = Walk {
        schema: &doc.schema,
        rules,
        source,
        stop,
        path: Vec::new(),
        out: Links::default(),
        edges: None,
    };
    Ok(walk.table(&doc.root)?.then_some(walk.out))
}

/// A reference a table makes, whether a row answers it or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    /// Its field, or its place in an id list, as [`Broken::path`] gives one.
    pub path: Path,
    pub target: Target,
    /// The key the values name ([`key_of`]).
    pub key: u64,
}

/// No row of any target: [`edges`] asks nothing of it.
struct Nothing;

impl LabelSource for Nothing {
    fn label(&self, _: Target, _: u64) -> Option<super::labels::Label> {
        None
    }
}

/// Every reference `doc` makes, a row's own before those of the rows inside it: what the rules call a reference, read as [`links`] reads
/// one, with the row it would name. Empty ones and the data's values for "none" are no references; a map and a drop
/// grade are listed, though [`links`] looks neither up. `None` once `stop` says so.
pub fn edges(
    doc: &TableDocument,
    rules: &RootRules,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Vec<Edge>>> {
    let mut walk = Walk {
        schema: &doc.schema,
        rules,
        source: &Nothing,
        stop,
        path: Vec::new(),
        out: Links::default(),
        edges: Some(Vec::new()),
    };
    Ok(walk
        .table(&doc.root)?
        .then(|| walk.edges.unwrap_or_default()))
}

/// Where `doc` names row `key` of `target`: each reference to it, at its field or its place in an id list. What the
/// rules call a reference is one here, read as [`links`] reads it; the data's values for "none" are none. `None` once
/// `stop` says so.
pub fn users(
    doc: &TableDocument,
    rules: &RootRules,
    target: Target,
    key: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Vec<Path>>> {
    /// Every row of the target but the one asked for: the references to that one are then the ones that find no row.
    struct AllBut(Target, u64);
    impl LabelSource for AllBut {
        fn label(&self, target: Target, key: u64) -> Option<super::labels::Label> {
            ((target, key) != (self.0, self.1)).then(|| super::labels::Label {
                name: String::new(),
                server: None,
                note: None,
            })
        }

        fn covers(&self, target: Target) -> bool {
            target == self.0
        }
    }
    let found = links(doc, rules, &AllBut(target, key), stop)?;
    Ok(found.map(|found| {
        let of_it = found.broken.into_iter().filter(|b| b.target == target);
        of_it.map(|b| b.path).collect()
    }))
}

/// The value that finds row `row` of the root list `list`, as the grid's filter takes it; `None` in a list without one.
pub fn row_key(doc: &TableDocument, rules: &RootRules, list: &str, row: usize) -> Option<String> {
    let rule = rules.rows.iter().find(|r| r.field == list)?;
    let (Identity::UniqueKey { field }
    | Identity::FirstMatchId { field }
    | Identity::LastMatchId { field }
    | Identity::IdIsPosition { field }) = rule.identity
    else {
        return None;
    };
    let row = root_row(doc, list, row)?;
    let object = doc.schema.object(row.object).ok()?;
    match row.fields.get(object.field_index(field)?)?.as_ref()? {
        Value::Scalar(s) => Some(show_scalar(*s)),
        _ => None,
    }
}

/// Row `row` of the root list `list`.
pub fn root_row<'a>(doc: &'a TableDocument, list: &str, row: usize) -> Option<&'a Table> {
    let root = doc.schema.object(doc.root.object).ok()?;
    match doc.root.fields.get(root.field_index(list)?)?.as_ref()? {
        Value::Vector(Vector::Tables(rows)) => rows.get(row),
        _ => None,
    }
}

struct Walk<'a> {
    schema: &'a Schema,
    rules: &'a RootRules,
    source: &'a dyn LabelSource,
    stop: &'a dyn Fn() -> bool,
    /// Where the walk is.
    path: Path,
    out: Links,
    /// For [`edges`]: every reference is kept here and none is looked up.
    edges: Option<Vec<Edge>>,
}

impl Walk<'_> {
    /// False once stopped, as the two below.
    fn table(&mut self, table: &Table) -> Result<bool> {
        let schema = self.schema;
        let object = schema.object(table.object)?;
        self.references(object.short_name(), &|name| {
            table_values(schema, table, name)
        });
        for (field, value) in object.fields.iter().zip(&table.fields) {
            self.path.push(Step::Field(field.name.clone()));
            let on = match value {
                Some(Value::Table(inner)) => self.table(inner)?,
                Some(Value::Struct(bytes)) => match usize::try_from(field.ty.index) {
                    Ok(object) => self.in_struct(object, bytes)?,
                    Err(_) => true,
                },
                Some(Value::Vector(Vector::Tables(rows))) => {
                    self.each(rows.iter(), |walk, row| walk.table(row))?
                }
                Some(Value::Vector(Vector::Structs { object, bytes })) => {
                    let size = schema.object(*object)?.bytesize.max(1);
                    self.each(bytes.chunks_exact(size), |walk, row| {
                        walk.in_struct(*object, row)
                    })?
                }
                _ => true,
            };
            self.path.pop();
            if !on {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn in_struct(&mut self, object: usize, bytes: &[u8]) -> Result<bool> {
        let schema = self.schema;
        let of = schema.object(object)?;
        self.references(of.short_name(), &|name| {
            struct_values(schema, object, bytes, name)
        });
        for field in &of.fields {
            let inline = inline_of(schema, field)?;
            let start = usize::from(field.offset);
            let Some(held) = bytes.get(start..start + inline.size(schema)?) else {
                continue;
            };
            self.path.push(Step::Field(field.name.clone()));
            let on = match inline {
                Inline::Struct(inner) => self.in_struct(inner, held)?,
                Inline::Array {
                    object: Some(inner),
                    ..
                } => {
                    let size = schema.object(inner)?.bytesize.max(1);
                    self.each(held.chunks_exact(size), |walk, row| {
                        walk.in_struct(inner, row)
                    })?
                }
                _ => true,
            };
            self.path.pop();
            if !on {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn each<T>(
        &mut self,
        rows: impl Iterator<Item = T>,
        mut look: impl FnMut(&mut Self, T) -> Result<bool>,
    ) -> Result<bool> {
        for (i, row) in rows.enumerate() {
            if self.path.len() == 1 && (self.stop)() {
                return Ok(false);
            }
            self.path.push(Step::Index(i));
            let on = look(self, row)?;
            self.path.pop();
            if !on {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn references(&mut self, object: &str, values: &dyn Fn(&str) -> Option<Values>) {
        let rules = self.rules.refs;
        for rule in rules.iter().filter(|r| r.object == object) {
            match held(self.schema, rule, values) {
                Some(Held::One(values)) => self.reference(rule, &values, None),
                Some(Held::Each(ids)) => {
                    for (i, id) in ids.into_iter().enumerate() {
                        self.reference(rule, &[id], Some(i));
                    }
                }
                None => {}
            }
        }
    }

    fn reference(&mut self, rule: &RefRule, values: &[u64], place: Option<usize>) {
        let target = rule.target;
        let Some(key) = key_of(rule.formula, values) else {
            return;
        };
        if let Some(edges) = &mut self.edges {
            // What the lookup below calls "none" ([`reference_label`]): a material that is not five digits, and the
            // data's own values for nothing.
            let none =
                (rule.formula == Formula::MaterialId && key == 0) || is_sentinel(target, key);
            if !none {
                let mut path = self.path.clone();
                path.extend(rule.fields.last().map(|f| Step::Field((*f).to_owned())));
                path.extend(place.map(Step::Index));
                edges.push(Edge { path, target, key });
            }
            return;
        }
        // A map is named only here, and the game has maps without a name: no name does not say there is no map.
        if target == Target::Map || !self.source.covers(target) {
            *self.out.not_checked.entry(target).or_default() += 1;
            return;
        }
        let Some(label) = reference_label(target, rule.formula, values, self.source) else {
            return;
        };
        if label.state == LabelState::Sentinel {
            return;
        }
        self.out.checked += 1;
        if label.state != LabelState::Unresolved {
            return;
        }
        let mut path = self.path.clone();
        path.extend(rule.fields.last().map(|f| Step::Field((*f).to_owned())));
        path.extend(place.map(Step::Index));
        self.out.broken.push(Broken {
            path,
            target,
            why: label.detail.unwrap_or(label.text),
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "links_tests.rs"]
mod tests;
