//! What is different from the state last saved: every changed value, added row and removed row, and taking one of them or
//! all of them back as an ordinary edit.
//!
//! Nothing is kept for it: the undo steps since the last save ([`Saved`](super::Saved)), taken back on a copy, give the
//! document as it was saved, and their inserts and removals say which row of it each row of the open document is. So a row
//! whose ID was changed is still the same row, and one that moved because of a row above it did not change.

mod compare;
pub use compare::Differences;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::lineage::{Known, Lineage, gone, pair_rest, rows_in, same_row};
use super::{
    At, CellKind, Edit, Field, Identity, Inline, KEY_COPIES, Object, Path, Result, RowView,
    Session, Shown, Step, Table, Value, Vector, default_bits, element_at, item_record, number_at,
    refuse, resolve, resolve_container, show_codepage, show_scalar, show_scalars, show_utf8,
    shown_fields,
};
use crate::error::FormatError;
use crate::fb::Scalar;
use crate::tables::item_types::base_item_type;
use crate::tables::labels::LabelSource;

/// The most changes one page holds.
pub const MAX_PAGE: usize = 500;
/// A value shown longer than this is cut: the list is for finding a change, not for reading a whole text.
const MAX_TEXT: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Cell,
    Added,
    Removed,
}

/// One change since the last save.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: ChangeKind,
    /// The value or the added row in the open document; a removed row: its list there and its number when saved. With
    /// `kind` it names the change ([`Session::revert_change`]).
    pub path: Path,
    /// The innermost list the change is in; empty for a value of the table itself.
    pub list: Path,
    /// The row there; for a removed row the place it goes back to.
    pub row: Option<usize>,
    /// What the row of the table's own list is found by: its key, else its number.
    pub id: Option<String>,
    /// The value of the field that row is found by, for the filter that shows only it (an item's is not its `id`).
    pub key: Option<String>,
    /// The saved row's `id`, when it was another one.
    pub id_was: Option<String>,
    /// The row's own name.
    pub name: Option<String>,
    /// The record the value is in, its column there and the column that holds it ([`super::ColumnView::part_of`]): what
    /// the window names the column by.
    pub type_name: String,
    pub field: String,
    pub part_of: Option<&'static str>,
    /// An item's type, which decides what its values mean.
    pub item_type: Option<u64>,
    pub was: String,
    pub now: String,
    /// Beside another file: the column that says the same ([`item_record::twin`]) and is taken with it, when it says
    /// something else in one of the two.
    pub twin: Option<Twin>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Twin {
    pub field: &'static str,
    pub was: String,
    pub now: String,
}

/// A page of the changes since the last save.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// The document's revision they were read on.
    pub revision: u64,
    /// How many there are in all.
    pub total: usize,
    /// What was saved is saved nowhere any more ([`Session::mark_unsaved`]): the table is unsaved whatever is listed.
    pub gone: bool,
    pub changes: Vec<Change>,
}

/// A change as the comparison finds it: where, not yet what it says.
struct Found<'a> {
    kind: ChangeKind,
    /// [`Change::path`].
    path: &'a [Step],
    /// The same value or row in the saved document; of an added row, its list there and its own number.
    was: &'a [Step],
    /// How long the path of its innermost list is (0: it is in none).
    list: usize,
    place: usize,
    object: Option<usize>,
    field: &'a str,
    part_of: Option<&'static str>,
    /// Of an item beside another file's, the column that is taken with it.
    twin: Option<&'static str>,
}

/// [`Found`], kept.
struct Spot {
    kind: ChangeKind,
    path: Path,
    was: Path,
    list: usize,
    place: usize,
    object: Option<usize>,
    field: String,
    part_of: Option<&'static str>,
    twin: Option<&'static str>,
}

impl Spot {
    fn of(f: &Found<'_>) -> Self {
        Self {
            kind: f.kind,
            path: f.path.to_vec(),
            was: f.was.to_vec(),
            list: f.list,
            place: f.place,
            object: f.object,
            field: f.field.to_owned(),
            part_of: f.part_of,
            twin: f.twin,
        }
    }

    fn found(&self) -> Found<'_> {
        Found {
            kind: self.kind,
            path: &self.path,
            was: &self.was,
            list: self.list,
            place: self.place,
            object: self.object,
            field: &self.field,
            part_of: self.part_of,
            twin: self.twin,
        }
    }
}

/// The comparison of two documents of one table.
struct Compare<'a> {
    was: &'a Session,
    now: &'a Session,
    /// The path of what is compared, in each.
    at_was: Path,
    at_now: Path,
    /// `was` is another file of the table, not what this one was (changes/compare.rs).
    other: bool,
    /// The value told is an item's own.
    item: bool,
    /// How long `at_now` is up to the innermost list, and the row there.
    list: usize,
    row: usize,
    found: &'a mut dyn FnMut(&Found<'_>),
}

impl Compare<'_> {
    fn tell(
        &mut self,
        kind: ChangeKind,
        field: &str,
        object: usize,
        part_of: Option<&'static str>,
    ) {
        (self.found)(&Found {
            kind,
            path: &self.at_now,
            was: &self.at_was,
            list: self.list,
            place: self.row,
            object: (kind == ChangeKind::Cell).then_some(object),
            field,
            part_of,
            twin: item_record::twin(field).filter(|_| self.other && self.item),
        });
    }

    fn enter(&mut self, was: Step, now: Step) {
        self.at_was.push(was);
        self.at_now.push(now);
    }

    fn leave(&mut self) {
        self.at_was.pop();
        self.at_now.pop();
    }

    /// `inside`: the row both are in, with the fields from it to them; `None` when nothing is known of it.
    fn table(&mut self, a: &Table, b: &Table, inside: Option<(&Lineage, &[Step])>) {
        let schema = self.now.schema();
        let Ok(object) = schema.object(b.object) else {
            return;
        };
        let two_pages = self.two_pages();
        if a.object != b.object || (a == b && !two_pages) {
            return;
        }
        let item = item_record::stats(object).next().is_some();
        let other = self.other;
        let sides = (self.was.schema(), schema);
        let (theirs, ours) = (self.was, self.now);
        let differs = |fi: usize| {
            let (x, y) = (&a.fields[fi], &b.fields[fi]);
            let field = &object.fields[fi];
            if same_value(field, x, y) {
                return two_pages && ours.reads_apart(theirs.code_page, (object, field), y);
            }
            !(other
                && (compare::both_empty(x, y)
                    || compare::not_in_both(sides, field, x, y)
                    || compare::same_text((theirs, ours), (object, field), x, y)))
        };
        let key = item && object.field_index(item_record::KEY).is_some_and(differs);
        let mut said: Vec<&str> = Vec::new();
        for at in shown_fields(schema, object) {
            let fi = match at {
                Shown::Field(fi) if differs(fi) => fi,
                Shown::Stat(stat) => {
                    let step = Step::Field(stat.name.to_owned());
                    let path = std::slice::from_ref(&step);
                    if number_at(schema, a, path) != number_at(schema, b, path) {
                        self.enter(step.clone(), step);
                        self.tell(
                            ChangeKind::Cell,
                            stat.name,
                            b.object,
                            Some(item_record::RECORD),
                        );
                        self.leave();
                    }
                    continue;
                }
                // The same, or worked out from the row's other values or its place.
                Shown::Field(_) | Shown::Place(_) | Shown::KeyPart(_) | Shown::Inside(_) => {
                    continue;
                }
            };
            let name = object.fields[fi].name.as_str();
            let follows = item
                && (key && KEY_COPIES.contains(&name)
                    || name == item_record::RECORD && told_elsewhere(object, a, b, fi, key));
            // Beside another file, two columns that say the same are one line: the first that differs.
            let told = other && item && item_record::twin(name).is_some_and(|t| said.contains(&t));
            if follows || told {
                continue;
            }
            said.push(name);
            let step = Step::Field(name.to_owned());
            let fields = inside.map(|(row, f)| (row, [f, std::slice::from_ref(&step)].concat()));
            self.enter(step.clone(), step);
            match (&a.fields[fi], &b.fields[fi]) {
                (Some(Value::Table(a)), Some(Value::Table(b))) => {
                    self.table(a, b, fields.as_ref().map(|(row, f)| (*row, &f[..])));
                }
                (Some(Value::Vector(x)), Some(Value::Vector(y)))
                    if rows_in(schema, x).is_some() && rows_in(schema, y).is_some() =>
                {
                    let known = match &fields {
                        Some((row, fields)) => row.known(fields),
                        None => Known::Nothing,
                    };
                    self.rows(x, y, &known);
                }
                _ => {
                    self.item = item;
                    self.tell(ChangeKind::Cell, name, b.object, None);
                }
            }
            self.leave();
        }
    }

    /// The saved row of each row of `b`.
    fn pairs(&self, a: &Vector, b: &Vector, known: &Known<'_>) -> Vec<Option<usize>> {
        let schema = self.now.schema();
        let were = rows_in(schema, a).unwrap_or(0);
        let are = rows_in(schema, b).unwrap_or(0);
        let identity = self.now.row_rule(&self.at_now).map(|r| r.identity);
        if let Some(Identity::Position | Identity::IdIsPosition { .. }) = identity {
            // A row's number is what it is found by.
            return (0..are).map(|j| (j < were).then_some(j)).collect();
        }
        if self.other
            && let Some(from) = self.by_key(were, are)
        {
            return from;
        }
        let (mut from, nothing): (Vec<_>, _) = match known {
            Known::Rows(rows) if rows.len() == are => {
                (rows.iter().map(|r| r.from).collect(), false)
            }
            Known::Same if were == are => ((0..are).map(Some).collect(), false),
            _ => (vec![None; are], true),
        };
        if from.iter().any(Option::is_none) {
            let was = |i: usize| self.was.row_key(&self.at_was, i).unwrap_or_default();
            let now = |j: usize| self.now.row_key(&self.at_now, j).unwrap_or_default();
            let keyed = self.now.row_key(&self.at_now, 0).is_some();
            let keys = keyed.then_some((&was as &dyn Fn(usize) -> String, &now as _));
            let same = |i, j| same_row(schema, a, i, b, j);
            pair_rest(&mut from, were, same, keys, nothing);
        }
        from
    }

    fn rows(&mut self, a: &Vector, b: &Vector, known: &Known<'_>) {
        let schema = self.now.schema();
        let were = rows_in(schema, a).unwrap_or(0);
        let from = self.pairs(a, b, known);
        let outer = (self.list, self.row);
        self.list = self.at_now.len();
        let mut gone = gone(&from, were).into_iter().peekable();
        for (j, i) in from.into_iter().map(Some).chain([None]).enumerate() {
            self.row = j;
            while let Some((_, i)) = gone.next_if(|(place, _)| *place == j) {
                self.enter(Step::Index(i), Step::Index(i));
                self.tell(ChangeKind::Removed, "", 0, None);
                self.leave();
            }
            let Some(i) = i else {
                break; // the end of the list
            };
            let Some(i) = i else {
                self.enter(Step::Index(j), Step::Index(j));
                self.tell(ChangeKind::Added, "", 0, None);
                self.leave();
                continue;
            };
            // Equal bytes may still show two texts in two pages; a row of numbers has none.
            let texts = matches!(b, Vector::Tables(_)) && self.two_pages();
            if !texts && same_row(schema, a, i, b, j) {
                continue;
            }
            self.enter(Step::Index(i), Step::Index(j));
            match (a, b) {
                (Vector::Tables(a), Vector::Tables(b)) => {
                    let untouched = Lineage::default();
                    let inside = match known {
                        Known::Rows(rows) => rows.get(j).filter(|r| r.from == Some(i)),
                        _ => None,
                    };
                    let inside = match (inside, known) {
                        (Some(row), _) => Some(&row.inside),
                        (None, Known::Same) => Some(&untouched),
                        _ => None,
                    };
                    self.table(&a[i], &b[j], inside.map(|row| (row, &[][..])));
                }
                (Vector::Structs { object, .. }, _) => self.packed(*object),
                _ => {}
            }
            self.leave();
        }
        (self.list, self.row) = outer;
    }

    /// The values of one row of a list of structs.
    fn packed(&mut self, object: usize) {
        let Ok(of) = self.now.schema().object(object) else {
            return;
        };
        for &fi in &of.declared {
            let name = &of.fields[fi].name;
            let step = Step::Field(name.clone());
            self.enter(step.clone(), step);
            let (was, now) = (self.was, self.now);
            let differ = match (
                resolve(was.schema(), &was.doc.root, &self.at_was),
                resolve(now.schema(), &now.doc.root, &self.at_now),
            ) {
                (Ok(At::Bytes(a, _)), Ok(At::Bytes(b, _))) => a != b,
                _ => false,
            };
            if differ {
                self.tell(ChangeKind::Cell, name, object, None);
            }
            self.leave();
        }
    }
}

/// Whether the two say the same: an absent number is its default.
fn same_value(field: &Field, a: &Option<Value>, b: &Option<Value>) -> bool {
    let default = || Value::Scalar(Scalar::new(field.ty.base, default_bits(field)));
    match (a, b) {
        (None, Some(v @ Value::Scalar(_))) | (Some(v @ Value::Scalar(_)), None) => *v == default(),
        _ => a == b,
    }
}

/// Whether every byte that differs in an item's record belongs to a column that tells the change itself.
fn told_elsewhere(object: &Object, a: &Table, b: &Table, record: usize, key: bool) -> bool {
    let (
        Some(Value::Vector(Vector::Scalars { bytes: x, .. })),
        Some(Value::Vector(Vector::Scalars { bytes: y, .. })),
    ) = (&a.fields[record], &b.fields[record])
    else {
        return false;
    };
    let copies = (0..object.fields.len())
        .filter(|&fi| !same_value(&object.fields[fi], &a.fields[fi], &b.fields[fi]))
        .flat_map(|fi| item_record::copies(&object.fields[fi].name, None))
        .map(|(at, width)| at..at + width);
    let stats = item_record::stats(object).map(item_record::Stat::range);
    let ids = item_record::ids(0, 0).map(|(at, _)| at..at + 1);
    let ids = ids.into_iter().filter(|_| key);
    let told: Vec<_> = copies.chain(stats).chain(ids).collect();
    let is_told = |i: usize| told.iter().any(|r| r.contains(&i));
    x.len() == y.len() && (0..x.len()).all(|i| x[i] == y[i] || is_told(i))
}

/// A row as it was when its table was last saved ([`Session::saved_views`]).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedRow {
    /// Its number in its list then.
    pub row: usize,
    /// The list's page that holds that row alone.
    pub head: super::GridView,
    /// The row's lists that were asked for, by name.
    pub views: Vec<(String, super::GridView)>,
}

/// Why a table takes no save of some of its changes once [`Session::mark_unsaved`] was said of it.
pub const SAVED_NOWHERE: &str = "what this table counts as saved is saved nowhere any more (its saved copy was taken \
     back or replaced), so its list of changes is not what the file lacks: save the whole table first";

fn cut(text: String) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}

/// The root list a path goes into and its row there.
fn top(path: &[Step]) -> Option<(Path, usize)> {
    match path {
        [list @ Step::Field(_), Step::Index(i), ..] => Some((vec![list.clone()], *i)),
        _ => None,
    }
}

impl Session {
    /// The edits that lead from the depth the saved state is at to the document as it is.
    pub(super) fn past_saved_depth(&self) -> Vec<Cow<'_, Edit>> {
        match self.undo.get(self.saved.at..) {
            Some(since) => since.iter().map(Cow::Borrowed).collect(),
            // Undone past the save: the redo steps lead there, the last of them first.
            None => {
                let back = (self.saved.at - self.undo.len()).min(self.redo.len());
                let redo = &self.redo[self.redo.len() - back..];
                redo.iter().map(|e| Cow::Owned(e.inverse())).collect()
            }
        }
    }

    /// The edits that lead from the saved state to the document as it is.
    fn since_saved(&self) -> Vec<Cow<'_, Edit>> {
        let lost = self.saved.since.iter().map(Cow::Borrowed);
        lost.chain(self.past_saved_depth()).collect()
    }

    /// Whether `other`, a table read from a file, holds exactly what this table holds as saved: every row and every
    /// value. Never so for a table whose saved state is saved nowhere any more ([`Session::mark_unsaved`]).
    pub fn saved_is(&self, other: &Session) -> Result<bool> {
        Ok(!self.saved.gone && self.as_saved()?.0.doc.root == other.doc.root)
    }

    /// The document as it was saved, and which of its rows those of the open document are.
    pub(super) fn as_saved(&self) -> Result<(Session, Lineage)> {
        let steps = self.since_saved();
        let mut was = Session::of(self.doc.clone(), self.code_page);
        was.rules = self.rules;
        was.base.clone_from(&self.base);
        for step in steps.iter().rev() {
            was.apply(&step.inverse())?;
        }
        let mut lineage = Lineage::default();
        for step in &steps {
            lineage.follow(&was, step);
        }
        Ok((was, lineage))
    }

    /// The number row `index` of the table's own list `list` had when the table was last saved (or opened); `None` for a row
    /// that was not there, and where nothing says which it was: also once that state is saved nowhere any more.
    pub fn saved_row(&self, list: &[Step], index: usize) -> Result<Option<usize>> {
        if self.saved.gone {
            return Ok(None);
        }
        if self.since_saved().is_empty() {
            return Ok(Some(index));
        }
        let (_, lineage) = self.as_saved()?;
        Ok(match lineage.known(list) {
            Known::Same => Some(index),
            Known::Rows(rows) => rows.get(index).and_then(|r| r.from),
            Known::Nothing => None,
        })
    }

    /// Row `index` of the table's own list `list` as it was when the table was last saved (or opened): the page of
    /// the list that holds it alone, then the first `most` rows of each list of the row named in `inside` (an item's
    /// `fixed_record`), in that order. `None` for a row that was not there then, and where nothing says which row it
    /// was ([`Session::saved_row`]): so also for a list inside a row, whose rows the lineage keeps under their
    /// outer row and this does not follow. It reads only: the open document and its undo steps are as they were.
    pub fn saved_views(
        &self,
        list: &[Step],
        index: usize,
        inside: &[String],
        most: usize,
        labels: Option<&dyn LabelSource>,
    ) -> Result<Option<SavedRow>> {
        if self.saved.gone || list.iter().any(|s| matches!(s, Step::Index(_))) {
            return Ok(None);
        }
        let (was, lineage) = self.as_saved()?;
        let row = match lineage.known(list) {
            Known::Same => Some(index),
            Known::Rows(rows) => rows.get(index).and_then(|r| r.from),
            Known::Nothing => None,
        };
        let Some(row) = row else {
            return Ok(None);
        };
        let head = was.view(list, row, 1, "", None, labels)?;
        let Some(step) = head.rows.first().map(|r| r.step.clone()) else {
            return Ok(None);
        };
        let mut views = Vec::with_capacity(inside.len());
        for name in inside {
            let mut at = list.to_vec();
            at.push(step.clone());
            at.push(Step::Field(name.clone()));
            // A row with no such list has none to show: the caller draws without it, as for the open row. A list
            // the row has and that cannot be read is an error, never a row drawn without it.
            if head.columns.iter().any(|c| c.key == *name) {
                views.push((name.clone(), was.view(&at, 0, most, "", None, None)?));
            }
        }
        Ok(Some(SavedRow { row, head, views }))
    }

    /// `lineage`: which rows those of `was` are; `None`: `was` is another file of the table.
    fn compare(&self, was: &Session, lineage: Option<&Lineage>, found: &mut dyn FnMut(&Found<'_>)) {
        let mut compare = Compare {
            was,
            now: self,
            at_was: Path::new(),
            at_now: Path::new(),
            other: lineage.is_none(),
            item: false,
            list: 0,
            row: 0,
            found,
        };
        compare.table(&was.doc.root, &self.doc.root, lineage.map(|l| (l, &[][..])));
    }

    /// What [`Session::changes`] reads, as a session of its own: the list is made from it while the open one goes on.
    pub fn for_changes(&self) -> Session {
        Session {
            rules: self.rules,
            entry_name: self.entry_name.clone(),
            undo: self.undo.clone(),
            redo: self.redo.clone(),
            saved: self.saved.clone(),
            revision: self.revision,
            base: self.base.clone(),
            ..Session::of(self.doc.clone(), self.code_page)
        }
    }

    /// A page of what changed since the last save, in the order of the table. `labels`: names for rows that have none of
    /// their own.
    pub fn changes(
        &self,
        offset: usize,
        limit: usize,
        labels: &dyn LabelSource,
    ) -> Result<Changes> {
        let (was, lineage) = self.as_saved()?;
        Ok(self.page(&was, Some(&lineage), offset, limit, labels))
    }

    /// The rows of `list` that hold a change since the last save: a value of the row or of anything inside it, the row
    /// itself when it was added, or a row removed from a list inside it. A row removed from `list` itself is in no
    /// list any more. What the filter part `:edited` leaves ([`super::EDITED`]); the dots of the record view's list say
    /// the same (`src/features/table/changedRows.ts`).
    pub fn changed_rows(&self, list: &[Step]) -> Result<HashSet<usize>> {
        let mut rows = HashSet::new();
        // Nothing since the save: no copy of the document is made to find that out.
        if self.since_saved().is_empty() {
            return Ok(rows);
        }
        let (was, lineage) = self.as_saved()?;
        self.compare(&was, Some(&lineage), &mut |found| {
            // A removed row's path ends with the number it had when saved: in `list` itself that is no row of now.
            let inside = found.kind != ChangeKind::Removed || found.path.len() > list.len() + 1;
            if let (true, Some(Step::Index(row))) = (
                inside && found.path.starts_with(list),
                found.path.get(list.len()),
            ) {
                rows.insert(*row);
            }
        });
        Ok(rows)
    }

    /// Whether a row was added or removed anywhere since the last save: in all of the changes, not a page of them.
    pub fn rows_changed(&self) -> Result<bool> {
        let (was, lineage) = self.as_saved()?;
        let mut rows = false;
        self.compare(&was, Some(&lineage), &mut |found| {
            rows |= found.kind != ChangeKind::Cell;
        });
        Ok(rows)
    }

    fn page(
        &self,
        was: &Session,
        lineage: Option<&Lineage>,
        offset: usize,
        limit: usize,
        labels: &dyn LabelSource,
    ) -> Changes {
        let page = offset..offset.saturating_add(limit.min(MAX_PAGE));
        let (mut total, mut changes) = (0, Vec::new());
        self.compare(was, lineage, &mut |found| {
            if page.contains(&total) {
                changes.push(self.told(was, found, labels));
            }
            total += 1;
        });
        Changes {
            revision: self.revision,
            total,
            gone: self.saved.gone,
            changes,
        }
    }

    fn told(&self, was: &Session, found: &Found<'_>, labels: &dyn LabelSource) -> Change {
        let schema = self.schema();
        // A row of the table's own list that is in one of the two documents only.
        let whole = found.path.len() == 2 && found.kind != ChangeKind::Cell;
        let before = top(found.was).filter(|_| !(whole && found.kind == ChangeKind::Added));
        let (here, now) = match whole && found.kind == ChangeKind::Removed {
            true => (was, before.clone()),
            false => (self, top(found.path)),
        };
        let id = now.as_ref().map(|(list, i)| here.row_id(list, *i));
        let key = now.as_ref().map(|(list, i)| {
            here.identity_field(list)?;
            here.row_key(list, *i)
        });
        let id_was = before.map(|(list, i)| was.row_id(&list, i));
        let item_type = now.as_ref().and_then(|(list, i)| {
            let row = here.row(list, *i)?;
            let item = item_record::key_parts(schema.object(row.object).ok()?).next();
            let own = (here.item_key(row) >> 8) as u8;
            item.map(|_| u64::from(base_item_type(schema, own)))
        });
        let cell = found.kind == ChangeKind::Cell;
        let text = |s: &Session, path: &[Step]| match cell {
            true => cut(s.full_text(path)),
            false => String::new(),
        };
        let object = found.object.and_then(|o| schema.object(o).ok());
        let (before, after) = (text(was, found.was), text(self, found.path));
        let twin = found.twin.map(|field| {
            let of = |s: &Session, path: &[Step]| {
                let row = &path[..path.len().saturating_sub(1)];
                text(s, &[row, &[Step::Field(field.to_owned())]].concat())
            };
            Twin {
                field,
                was: of(was, found.was),
                now: of(self, found.path),
            }
        });
        Change {
            kind: found.kind,
            path: found.path.to_vec(),
            list: found.path[..found.list].to_vec(),
            row: (found.list > 0).then_some(found.place),
            name: now.and_then(|(list, i)| here.shown_name(&list, i, labels)),
            key: key.flatten(),
            id_was: id_was.filter(|w| Some(w) != id.as_ref()),
            id,
            type_name: object.map_or_else(String::new, |o| o.short_name().to_owned()),
            field: found.field.to_owned(),
            part_of: found.part_of,
            item_type,
            twin: twin.filter(|t| t.was != before || t.now != after),
            was: before,
            now: after,
        }
    }

    /// What row `index` of the root list `list` is found by: an item's ItemID, the list's key or keys, else its number.
    pub(super) fn row_id(&self, list: &[Step], index: usize) -> String {
        let item = self.row(list, index).and_then(|t| {
            let object = self.schema().object(t.object).ok()?;
            let id = item_record::key_parts(object).find(|p| p.name == "item_id")?;
            Some((id.of)(self.item_key(t)).to_string())
        });
        item.or_else(|| self.row_key(list, index))
            .unwrap_or_else(|| index.to_string())
    }

    /// The values that identify row `index` of the root list `list`, in a list whose rows are found by some.
    fn row_key(&self, list: &[Step], index: usize) -> Option<String> {
        let one = self.identity_field(list);
        let fields = one.as_slice().iter().chain(self.together(list));
        let text = |field: &&str| {
            let field = Step::Field((*field).to_owned());
            self.full_text(&[list, &[Step::Index(index), field]].concat())
        };
        let texts: Vec<String> = fields.map(text).collect();
        (!texts.is_empty()).then(|| texts.join(", "))
    }

    /// The name the grid shows for row `index` of the root list `list`.
    fn shown_name(&self, list: &[Step], index: usize, labels: &dyn LabelSource) -> Option<String> {
        let at = resolve_container(self.schema(), &self.doc.root, list).ok()?;
        let mut row = RowView {
            index,
            step: Step::Index(index),
            label: String::new(),
            name: None,
            name_placeholder: false,
            cells: Vec::new(),
            icon: None,
            form: None,
        };
        self.labeller(at, list, &[], labels)?(index, &mut row);
        row.name
    }

    /// What the row a path goes into is found by, as a list of changes names it; `None` for a path into no row.
    pub fn row_id_at(&self, path: &[Step]) -> Option<String> {
        top(path).map(|(list, row)| self.row_id(&list, row))
    }

    /// The whole value at `path` as text; an empty one when there is none.
    pub fn full_text(&self, path: &[Step]) -> String {
        match resolve(self.schema(), &self.doc.root, path) {
            Ok(At::Slot(t, i)) => {
                let cell = self.table_cell(t, i);
                match &t.fields[i] {
                    Some(Value::Vector(Vector::Scalars { base, bytes })) => match cell.kind {
                        CellKind::CodePage => show_codepage(bytes, self.code_page),
                        _ => show_scalars(*base, bytes),
                    },
                    Some(Value::Vector(Vector::Strings { items, .. })) => {
                        let texts: Vec<_> = items.iter().map(|b| show_utf8(b)).collect();
                        texts.join(", ")
                    }
                    _ => cell.text,
                }
            }
            Ok(At::Bytes(bytes, Inline::Scalar(base))) => show_scalar(Scalar::from_le(base, bytes)),
            Ok(At::Bytes(bytes, Inline::Struct(object))) => self.struct_text(object, bytes),
            Ok(At::Bytes(
                bytes,
                Inline::Array {
                    element,
                    object: None,
                    ..
                },
            )) => show_scalars(element, bytes),
            _ => String::new(),
        }
    }

    fn unchanged_since(&self, seen: u64) -> Result<()> {
        self.require_editable()?;
        if self.revision == seen {
            return Ok(());
        }
        Err(refuse(
            "the table changed after this list was read: look at the list again, then revert",
        ))
    }

    /// Takes back the change `kind` at `path` of the list read at revision `seen` ([`Session::changes`]), as one undo step
    /// by the rules of any edit: a value as a typed one, an added row by removing it, a removed one by putting it back.
    /// Refused when the document changed since, and when another row has the key that would come back.
    pub fn revert_change(&mut self, seen: u64, kind: ChangeKind, path: &[Step]) -> Result<()> {
        self.unchanged_since(seen)?;
        let (was, lineage) = self.as_saved()?;
        let spot = self.spot(&was, Some(&lineage), kind, path)?;
        let list = &spot.path[..spot.list];
        match kind {
            ChangeKind::Added => {
                self.remove_rows(list, &[spot.place])?;
            }
            ChangeKind::Removed => {
                let edit = self.put_back(&was, list, &spot)?;
                self.commit(edit).map_err(earlier_first)?;
            }
            ChangeKind::Cell => match self.put_number_back(&was, list, &spot)? {
                Some(edit) => self.commit_as_is(edit, Self::record)?,
                None => self.commit(self.put_value_back(&was, list, &spot)?)?,
            },
        }
        self.settle(&was);
        Ok(())
    }

    fn spot(
        &self,
        was: &Session,
        lineage: Option<&Lineage>,
        kind: ChangeKind,
        path: &[Step],
    ) -> Result<Spot> {
        let mut spot = None;
        self.compare(was, lineage, &mut |f| {
            if f.kind == kind && f.path == path {
                spot = Some(Spot::of(f));
            }
        });
        spot.ok_or_else(|| refuse("that change is not there any more"))
    }

    /// Takes back every change since the last save as one undo step: the same steps Undo would take, so nothing is refused
    /// that Undo would do. `seen`: as [`Session::revert_change`].
    pub fn revert_all(&mut self, seen: u64) -> Result<()> {
        self.unchanged_since(seen)?;
        let steps = self.since_saved();
        if steps.is_empty() {
            return Err(refuse("nothing changed since the last save"));
        }
        let back = steps.iter().rev().map(|e| e.inverse()).collect();
        let (was, _) = self.as_saved()?;
        // As Undo: the saved numbers come back, with the gaps they had.
        self.commit_as_is(Edit::Group(back), |s, edit| {
            s.record_as_is(edit);
            Ok(())
        })?;
        self.settle(&was);
        Ok(())
    }

    /// Takes back every change since the last save but those `keep` names, as one undo step, so that a save writes only
    /// `keep`; Undo gives the others back. False: `keep` is all of them, and nothing was done. `seen`: as
    /// [`Session::revert_change`]. Refused, nothing changed, when `keep` is empty or names a change that is not there,
    /// and when a row added or removed is among the others: the places of the rows after it depend on it.
    pub fn revert_but(&mut self, seen: u64, keep: &[(ChangeKind, Path)]) -> Result<bool> {
        self.unchanged_since(seen)?;
        if keep.is_empty() {
            return Err(refuse("no change is picked"));
        }
        // The list of changes is against a state no file holds any more: a save of "these changes only" would write
        // every other difference too, unnamed.
        if self.saved.gone {
            return Err(refuse(SAVED_NOWHERE));
        }
        let (was, lineage) = self.as_saved()?;
        let mut found = Vec::new();
        self.compare(&was, Some(&lineage), &mut |f| found.push(Spot::of(f)));
        let kept = |s: &Spot| keep.iter().any(|(k, p)| *k == s.kind && *p == s.path);
        if keep
            .iter()
            .any(|(k, p)| !found.iter().any(|s| s.kind == *k && s.path == *p))
        {
            return Err(refuse("a picked change is not there any more"));
        }
        let others: Vec<&Spot> = found.iter().filter(|s| !kept(s)).collect();
        if others.is_empty() {
            return Ok(false);
        }
        if others.iter().any(|s| s.kind != ChangeKind::Cell) {
            return Err(refuse(
                "a row added or removed is not picked, and the rows after it stand on it: pick it too, or save the whole table",
            ));
        }
        // Worked out on a copy, each on what the one before it left, then done here as one step.
        let mut copy = self.for_save();
        for spot in others {
            let list = &spot.path[..spot.list];
            match copy.put_number_back(&was, list, spot)? {
                Some(edit) => copy.commit_as_is(edit, Self::record)?,
                None => copy.commit(copy.put_value_back(&was, list, spot)?)?,
            }
        }
        // A value another follows (an item's two names) takes that one back too: what is left must be `keep`, as it is.
        let mut left = Vec::new();
        copy.compare(&was, Some(&lineage), &mut |f| left.push(Spot::of(f)));
        let whole = left.len() == found.iter().filter(|s| kept(s)).count()
            && left
                .iter()
                .all(|s| kept(s) && copy.full_text(&s.path) == self.full_text(&s.path));
        if !whole {
            return Err(refuse(
                "a picked change and one that is not picked are of values that change together: pick both",
            ));
        }
        self.commit_as_is(Edit::Group(copy.undo), Self::record)?;
        Ok(true)
    }

    /// Nothing is unsaved once the document is `was`, what was saved, again.
    pub(super) fn settle(&mut self, was: &Session) {
        // After a change of format a save starts from another file, whatever the values are.
        let base = match (&self.base, &was.base) {
            (Some(a), Some(b)) => std::sync::Arc::ptr_eq(&a.file, &b.file),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !self.saved.gone && base && self.doc.root == was.doc.root {
            self.mark_saved();
        }
    }

    /// Refuses to give a row of `list` the key that row `index` had when saved while another row than `but` has it, unless
    /// the saved rows shared it too.
    fn refuse_taken(
        &self,
        was: &Session,
        list: &[Step],
        index: usize,
        but: Option<usize>,
    ) -> Result<()> {
        let Some(key) = was.row_key(list, index) else {
            return Ok(());
        };
        let has = |s: &Session, but: Option<usize>| {
            let count = match resolve_container(s.schema(), &s.doc.root, list) {
                Ok(At::Vector(v)) => rows_in(s.schema(), v).unwrap_or(0),
                _ => 0,
            };
            (0..count).any(|i| Some(i) != but && s.row_key(list, i).as_ref() == Some(&key))
        };
        if has(self, but) && !has(was, Some(index)) {
            return Err(refuse(format!(
                "another row has the ID {} now: give that row another ID or remove it first",
                was.row_id(list, index)
            )));
        }
        Ok(())
    }

    fn put_back(&self, was: &Session, list: &[Step], spot: &Spot) -> Result<Edit> {
        self.refuse_locked(list)?;
        let (growable, identity) = self.list_policy(list);
        if !growable {
            return Err(refuse(
                "this list has a fixed length: the client rejects any other",
            ));
        }
        let Some((Step::Index(index), saved_list)) = spot.was.split_last() else {
            return Err(refuse("not a row"));
        };
        if let Some(Identity::Position | Identity::IdIsPosition { .. }) = identity
            && spot.place != *index
        {
            return Err(refuse(format!(
                "rows here are numbered by position: put row {} back first, or this row would get another number",
                spot.place
            )));
        }
        self.refuse_taken(was, list, *index, None)?;
        let At::Vector(rows) = resolve_container(was.schema(), &was.doc.root, saved_list)? else {
            return Err(refuse("not a list"));
        };
        let element = element_at(was.schema(), rows, *index)?;
        // Another file's number may be too large for the column here (`ep8_columns::monsters_as`).
        if let super::Element::Table(row) = &element {
            let object = self.schema().object(row.object)?;
            for (field, value) in object.fields.iter().zip(&row.fields) {
                if let Some(Value::Scalar(n)) = value
                    && n.base != field.ty.base
                {
                    let n = n.as_i64().unwrap_or_default().to_string();
                    super::parse_scalar(field.ty.base, &n)
                        .map_err(|e| refuse(format!("{}: {e}", field.name)))?;
                }
            }
        }
        Ok(Edit::Insert {
            path: list.to_vec(),
            index: spot.place,
            element,
        })
    }

    /// The edit that gives `path` the bytes `was` has at `saved`.
    fn exact(&self, was: &Session, path: &[Step], saved: &[Step]) -> Result<Edit> {
        match (
            resolve(self.schema(), &self.doc.root, path)?,
            resolve(was.schema(), &was.doc.root, saved)?,
        ) {
            (At::Slot(now, i), At::Slot(then, k)) => Ok(Edit::Slot {
                path: path.to_vec(),
                old: now.fields[i].clone(),
                new: then.fields[k].clone(),
            }),
            (At::Bytes(now, _), At::Bytes(then, _)) if now.len() == then.len() => Ok(Edit::Bytes {
                path: path.to_vec(),
                old: now.to_vec(),
                new: then.to_vec(),
            }),
            _ => Err(refuse("that value cannot be put back on its own")),
        }
    }

    /// The edit that gives an NPC the number it had when saved: all of its columns, also where they did not agree. `None`
    /// for any other value.
    fn put_number_back(&self, was: &Session, list: &[Step], spot: &Spot) -> Result<Option<Edit>> {
        let ([_, Step::Index(row), Step::Field(field)], Some((_, index))) =
            (&spot.path[..], top(&spot.was))
        else {
            return Ok(None);
        };
        let columns = self.one_number(list);
        if !columns.contains(&field.as_str()) {
            return Ok(None);
        }
        self.refuse_taken(was, list, index, Some(*row))?;
        let (Some(now), Some(then)) = (self.row(list, *row), was.row(list, index)) else {
            return Err(refuse("not a row"));
        };
        // The destinations go with the type.
        let kind = |s: &Session, row: usize| s.npc_number_rows().map(|n| n[row][1]);
        let reshaped = kind(self, *row)? != kind(was, index)?;
        let back = |field: &str| columns.contains(&field) || reshaped && field == "gates";
        let edits = self.row_slots(list, *row, now, then.clone(), back)?;
        Ok(Some(Edit::Group(edits)))
    }

    fn put_value_back(&self, was: &Session, list: &[Step], spot: &Spot) -> Result<Edit> {
        let path = &spot.path;
        // The key of a row of the table's own list: no two rows may end up with one.
        if let [_, Step::Index(row), Step::Field(field)] = &path[..]
            && let Some((_, index)) = top(&spot.was)
            && (self.identity_field(list) == Some(field)
                || self.together(list).contains(&field.as_str()))
        {
            self.refuse_taken(was, list, index, Some(*row))?;
        }
        let exact = self.exact(was, path, &spot.was)?;
        // As typed, so that what follows the value follows it here too (an item's record, its second name), but with the
        // bytes that were saved. A value no one can type (a text of another code page, a whole list) goes back as it was.
        let edit = match self.edit_alone(path, &was.full_text(&spot.was)) {
            Ok(typed) => typed,
            Err(_) => {
                let copies = self.record_copies(path, &exact)?;
                Edit::Group(std::iter::once(exact.clone()).chain(copies).collect())
            }
        };
        Ok(as_it_was(edit, &exact, was, &spot.was))
    }
}

/// A row put back behind others that are still gone.
pub(super) fn earlier_first(e: FormatError) -> FormatError {
    match e {
        FormatError::Npc { why, .. } => refuse(format!("{why}. Put the earlier NPCs back first")),
        other => other,
    }
}

/// `edit` with what was saved in place of what it works out: `exact` for its own edit of the value, and the saved bytes
/// where it writes an item's record or the copies of its key. `saved`: the path of the value in `was`.
fn as_it_was(edit: Edit, exact: &Edit, was: &Session, saved: &[Step]) -> Edit {
    let copy = |path: &[Step]| match path {
        [_, Step::Index(_), Step::Field(f), rest @ ..]
            if f == item_record::RECORD || KEY_COPIES.contains(&f.as_str()) =>
        {
            Some([&saved[..2], &[Step::Field(f.clone())], rest].concat())
        }
        _ => None,
    };
    let at = |path: &[Step]| resolve(was.schema(), &was.doc.root, path).ok();
    match (edit, exact) {
        (Edit::Group(edits), _) => {
            let edits = edits.into_iter();
            Edit::Group(edits.map(|e| as_it_was(e, exact, was, saved)).collect())
        }
        (Edit::Slot { path, .. }, Edit::Slot { path: own, .. })
        | (Edit::Bytes { path, .. }, Edit::Bytes { path: own, .. })
            if path == *own =>
        {
            exact.clone()
        }
        (Edit::Slot { path, old, new }, _) => {
            let was = copy(&path).and_then(|p| match at(&p)? {
                At::Slot(t, i) => Some(t.fields[i].clone()),
                _ => None,
            });
            let new = was.unwrap_or(new);
            Edit::Slot { path, old, new }
        }
        (Edit::Bytes { path, old, new }, _) => {
            let was = copy(&path).and_then(|p| match at(&p)? {
                At::Element(Vector::Scalars { base, bytes }, i) => {
                    let from = i * base.size();
                    bytes.get(from..from + new.len()).map(<[u8]>::to_vec)
                }
                _ => None,
            });
            let new = was.unwrap_or(new);
            Edit::Bytes { path, old, new }
        }
        (other, _) => other,
    }
}
