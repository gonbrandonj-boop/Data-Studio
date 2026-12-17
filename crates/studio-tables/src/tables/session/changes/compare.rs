//! An open table beside another file of the same table: what differs, and taking one line of it as an ordinary edit. The
//! walk is the one for the changes since the last save, with the other file in the place of what was saved. Nothing says
//! which row is which, so rows match by their key wherever they are.

use std::collections::{BTreeSet, VecDeque};

use super::*;
use crate::fb::Schema;
use crate::sdata::ep8_columns::monsters_as;
use crate::sdata::ep8_tables::MONSTER_WIDE;
use crate::sdata::monster::COLOUR_SLOTS;
use crate::tables::TableDocument;
use crate::tables::text::CodePage;

impl Compare<'_> {
    /// The other file's row of each row of the list both are at, by key; `None`: its rows have none.
    pub(super) fn by_key(&self, were: usize, are: usize) -> Option<Vec<Option<usize>>> {
        self.now.row_key(&self.at_now, 0)?;
        let mut of: HashMap<String, VecDeque<usize>> = HashMap::new();
        for i in 0..were {
            let key = self.was.row_key(&self.at_was, i).unwrap_or_default();
            of.entry(key).or_default().push_back(i);
        }
        let find = |j| of.get_mut(&self.now.row_key(&self.at_now, j)?)?.pop_front();
        Some((0..are).map(find).collect())
    }
}

/// Whether neither holds anything: a file that has no such text or list, beside one where it is empty.
pub(super) fn both_empty(a: &Option<Value>, b: &Option<Value>) -> bool {
    let empty = |v: &Option<Value>| match v {
        None => true,
        Some(Value::Vector(Vector::Scalars { bytes, .. } | Vector::Structs { bytes, .. })) => {
            bytes.is_empty()
        }
        Some(Value::Vector(Vector::Tables(rows))) => rows.is_empty(),
        Some(Value::Vector(Vector::Strings { items, .. })) => items.is_empty(),
        Some(_) => false,
    };
    empty(a) && empty(b)
}

/// Whether only one of the two files, with these layouts, has the monsters' column `field`; of one the other has the low
/// byte of, whether that is the same.
pub(super) fn not_in_both(
    (was, now): (&Schema, &Schema),
    field: &Field,
    a: &Option<Value>,
    b: &Option<Value>,
) -> bool {
    let has = |s: &Schema| s.columns.contains(&field.name);
    if has(was) == has(now) || COLOUR_SLOTS.iter().any(|s| s.0 == field.name) {
        return false;
    }
    let byte = |v: &Option<Value>| match v {
        Some(Value::Scalar(s)) => s.bits & 0xFF,
        _ => 0,
    };
    !MONSTER_WIDE.contains(&field.name.as_str()) || byte(a) == byte(b)
}

/// What differs from the other file, as it was found at one revision of the table: how many lines, and [`KEPT`] of them
/// from the line `from` on.
pub struct Differences {
    revision: u64,
    total: usize,
    from: usize,
    spots: Vec<Spot>,
}

/// The lines that are kept, half of them before the page asked for; a page that is not in them is looked for again.
const KEPT: usize = 10_000;

impl Differences {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the page is told without looking through the table again.
    pub fn holds(&self, offset: usize, limit: usize) -> bool {
        let end = offset.saturating_add(limit).min(self.total);
        offset >= self.total || (self.from <= offset && end <= self.from + self.spots.len())
    }
}

impl Session {
    /// `doc`, another file of this table, as [`Session::compare_with`] reads it: by this table's rules and code page.
    /// Refused when it is another table, or has another layout.
    pub fn beside(&self, doc: TableDocument) -> Result<Session> {
        let (own, other) = (&self.doc.schema_id, &doc.schema_id);
        if own != other {
            return Err(refuse(format!(
                "that file is another table ({}, this one is {}): choose a file of the same table",
                String::from_utf8_lossy(other),
                String::from_utf8_lossy(own)
            )));
        }
        if !self.doc.compares_with(&doc) {
            return Err(refuse(
                "that file has another layout than this table, so their values cannot be compared",
            ));
        }
        let doc = match self.schema().objects == doc.schema.objects {
            true => doc,
            false => monsters_as(doc, self.schema())?,
        };
        let mut other = Session::of(doc, self.code_page);
        other.rules = self.rules;
        Ok(other)
    }

    /// Whether a text of it has a letter that the code page decides: the file does not say in which one it was written.
    pub fn needs_code_page(&self) -> bool {
        let mut needs = false;
        self.code_page_texts(&self.doc.root, None, &mut |text| needs |= !text.is_ascii());
        needs
    }

    /// The different texts with a letter past ASCII, as the file has their bytes, for [`crate::tables::page_fit`]; `None`
    /// when the table has no text a code page is for. `read_in`: the page the file's names were decoded in when it opened
    /// (an `.SData`); `None` for a table document, whose names are UTF-8.
    pub fn page_texts(&self, read_in: Option<CodePage>) -> Option<BTreeSet<Vec<u8>>> {
        let (mut any, mut texts) = (false, BTreeSet::new());
        self.code_page_texts(&self.doc.root, read_in, &mut |text| {
            any = true;
            if !text.is_ascii() && !texts.contains(text) {
                texts.insert(text.to_vec());
            }
        });
        any.then_some(texts)
    }

    /// The different code-page texts with a letter past ASCII that Undo and Redo hold, as bytes. A save keeps them.
    pub fn step_texts(&self) -> BTreeSet<Vec<u8>> {
        let mut texts = BTreeSet::new();
        let mut each = |text: &[u8]| {
            if !text.is_ascii() && !texts.contains(text) {
                texts.insert(text.to_vec());
            }
        };
        let mut steps: Vec<&Edit> = self.undo.iter().chain(&self.redo).collect();
        while let Some(step) = steps.pop() {
            match step {
                Edit::Group(edits) => steps.extend(edits),
                Edit::Insert { element, .. } | Edit::Remove { element, .. } => {
                    if let crate::tables::session::Element::Table(row) = element {
                        self.code_page_texts(row, None, &mut each);
                    }
                }
                Edit::Slot { path, old, new } => {
                    if let Some((object, field)) = self.field_of(path) {
                        for value in [old, new].into_iter().flatten() {
                            self.value_texts(object, field, value, None, &mut each);
                        }
                    }
                }
                _ => {}
            }
        }
        texts
    }

    /// The field `path` ends in, by the schema alone: the rows on the way may be gone since the step was made.
    fn field_of(&self, path: &[Step]) -> Option<(&Object, &Field)> {
        let schema = self.schema();
        let mut found: Option<(&Object, &Field)> = None;
        for step in path {
            let Step::Field(name) = step else { continue };
            let object = match found {
                None => schema.object(self.doc.root_object),
                Some((_, field)) => schema.object(usize::try_from(field.ty.index).ok()?),
            }
            .ok()?;
            found = Some((object, object.fields.iter().find(|f| &f.name == name)?));
        }
        found
    }

    /// The bytes of each code-page text of `table` and of the rows in it, and, with `read_in`, of each text that was read
    /// in that page into a string as the file was opened (an `.SData`'s names).
    fn code_page_texts(
        &self,
        table: &Table,
        read_in: Option<CodePage>,
        each: &mut dyn FnMut(&[u8]),
    ) {
        let Ok(object) = self.schema().object(table.object) else {
            return;
        };
        for (field, value) in object.fields.iter().zip(&table.fields) {
            if let Some(value) = value {
                self.value_texts(object, field, value, read_in, each);
            }
        }
    }

    /// [`Self::code_page_texts`] of one value, the one of `field` of `object`.
    fn value_texts(
        &self,
        object: &Object,
        field: &Field,
        value: &Value,
        read_in: Option<CodePage>,
        each: &mut dyn FnMut(&[u8]),
    ) {
        match value {
            Value::Table(inner) => self.code_page_texts(inner, read_in, each),
            Value::Vector(Vector::Tables(rows)) => {
                rows.iter()
                    .for_each(|row| self.code_page_texts(row, read_in, each));
            }
            Value::Vector(Vector::Scalars { bytes, .. })
                if self.column_kind(object, field).0 == CellKind::CodePage =>
            {
                each(bytes);
            }
            Value::String(text) => {
                let text = read_in.zip(std::str::from_utf8(text).ok());
                if let Some(Ok(bytes)) = text.map(|(page, text)| page.encode_exact(text)) {
                    each(&bytes);
                }
            }
            _ => {}
        }
    }

    /// Whether `other` ([`Session::beside`]) can still be compared: this table's code page, layout and rules are those it
    /// was read by.
    pub fn still_beside(&self, other: &Session) -> bool {
        let rules = |s: &Session| s.rules.map(std::ptr::from_ref);
        self.code_page.label() == other.code_page.label()
            && rules(self) == rules(other)
            && self.doc.compares_with(&other.doc)
    }

    /// Looks through the whole table once for what differs from `other`, and keeps the lines around the line `offset`.
    pub fn differences(&self, other: &Session, offset: usize) -> Differences {
        let from = offset.saturating_sub(KEPT / 2);
        let (mut total, mut spots) = (0, Vec::new());
        self.compare(other, None, &mut |found| {
            if total >= from && spots.len() < KEPT {
                spots.push(Spot::of(found));
            }
            total += 1;
        });
        Differences {
            revision: self.revision,
            total,
            from,
            spots,
        }
    }

    /// A page of what differs from `other` ([`Session::beside`]), `known` at this revision, in the order of this table: an added row is only here,
    /// a removed one only there, and `was` is the value there.
    pub fn compare_with(
        &self,
        other: &Session,
        known: &Differences,
        offset: usize,
        limit: usize,
        labels: &dyn LabelSource,
    ) -> Changes {
        if known.revision != self.revision || !known.holds(offset, limit) {
            return self.page(other, None, offset, limit, labels);
        }
        let spots = (known.spots.iter())
            .skip(offset.saturating_sub(known.from))
            .take(limit.min(MAX_PAGE));
        Changes {
            revision: self.revision,
            total: known.total,
            gone: self.saved.gone,
            changes: spots
                .map(|s| self.told(other, &s.found(), labels))
                .collect(),
        }
    }

    /// Makes the line `kind` at `path` of the list read at revision `seen` ([`Session::compare_with`]) as it is in
    /// `other`, as one undo step and by the rules of any edit: its value, its row put in, or a row only here taken out.
    pub fn use_from(
        &mut self,
        other: &Session,
        known: Option<&Differences>,
        seen: u64,
        kind: ChangeKind,
        path: &[Step],
    ) -> Result<()> {
        self.unchanged_since(seen)?;
        let known = known.filter(|k| k.revision == seen);
        let known = known.and_then(|k| k.spots.iter().find(|s| s.kind == kind && s.path == path));
        let walked;
        let spot = match known {
            Some(spot) => spot,
            None => {
                walked = self.spot(other, None, kind, path)?;
                &walked
            }
        };
        let list = &spot.path[..spot.list];
        let edit = match kind {
            ChangeKind::Added => return self.remove_rows(list, &[spot.place]).map(drop),
            ChangeKind::Removed => {
                if let Some((Step::Index(index), _)) = spot.was.split_last() {
                    self.refuse_key(other, list, *index, None)?;
                }
                let edit = self.put_back(other, list, spot)?;
                return self.commit(edit).map_err(super::earlier_first);
            }
            ChangeKind::Cell => self.value_from(other, spot)?,
        };
        self.commit(edit)
    }

    /// A key that a row but `but` has here takes no second row, whatever the other file does.
    fn refuse_key(
        &self,
        other: &Session,
        list: &[Step],
        index: usize,
        but: Option<usize>,
    ) -> Result<()> {
        let Some(key) = other.row_key(list, index) else {
            return Ok(());
        };
        let rows = match resolve_container(self.schema(), &self.doc.root, list)? {
            At::Vector(v) => rows_in(self.schema(), v).unwrap_or(0),
            _ => 0,
        };
        match (0..rows).any(|i| Some(i) != but && self.row_key(list, i).as_ref() == Some(&key)) {
            true => Err(refuse(format!(
                "this table has a row with the ID {} already",
                other.row_id(list, index)
            ))),
            false => Ok(()),
        }
    }

    /// The value there with its own bytes, and with the column that says the same ([`item_record::twin`]).
    fn value_from(&self, other: &Session, spot: &Spot) -> Result<Edit> {
        let edit = self.bytes_from(other, &spot.path, &spot.was)?;
        let (list, here) = spot.path.split_at(spot.list);
        let there = &spot.was[spot.list..];
        let ([Step::Index(row), Step::Field(field)], [Step::Index(index), _]) = (here, there)
        else {
            return Ok(edit);
        };
        if self.identity_field(list) == Some(field) || self.together(list).contains(&field.as_str())
        {
            self.refuse_key(other, list, *index, Some(*row))?;
        }
        let twin = item_record::twin(field).filter(|_| self.item_list(list));
        let Some(twin) = twin.map(|t| Step::Field(t.to_owned())) else {
            return Ok(edit);
        };
        let beside =
            |path: &[Step]| [&path[..path.len() - 1], std::slice::from_ref(&twin)].concat();
        let follows = self.bytes_from(other, &beside(&spot.path), &beside(&spot.was))?;
        Ok(Edit::Group(vec![edit, follows]))
    }

    /// The edit that gives `path` the bytes of `there` in the other file, an item's record with it. A value that no one
    /// may type here is refused; a text or a list that cannot be typed goes in as it is, where no rule locks it.
    fn bytes_from(&self, other: &Session, path: &[Step], there: &[Step]) -> Result<Edit> {
        let exact = self.exact(other, path, there)?;
        if let Err(why) = self.edit_for(path, &other.full_text(there)) {
            let At::Slot(table, i) = resolve(self.schema(), &self.doc.root, path)? else {
                return Err(why);
            };
            let object = self.schema().object(table.object)?;
            let (kind, editable) = self.column_kind(object, &object.fields[i]);
            let whole = matches!(
                kind,
                CellKind::Utf8
                    | CellKind::CodePage
                    | CellKind::Numbers
                    | CellKind::List
                    | CellKind::Record
            );
            if !editable || !whole {
                return Err(why);
            }
        }
        let mut edits = self.record_copies(path, &exact)?;
        edits.insert(0, exact.clone());
        Ok(as_it_was(Edit::Group(edits), &exact, other, there))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "compare_tests.rs"]
mod tests;
