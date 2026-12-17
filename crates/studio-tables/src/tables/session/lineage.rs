//! Which row of the saved document each row of the open one is, for the list of changes (changes.rs): the inserts and
//! removals of the edits since the last save say it, and rows they say nothing of are paired by key or by being the same.

use std::collections::HashMap;

use super::{At, Edit, Path, Schema, Session, Step, Value, Vector, resolve_container};

/// The rows of a record's lists, each with its number in the saved document.
#[derive(Default)]
pub(super) struct Lineage {
    lists: Vec<(Path, Vec<Row>)>,
    /// Fields whose lists were given whole (a record paste, a change of format): nothing says which row is which.
    replaced: Vec<Path>,
}

pub(super) struct Row {
    pub(super) from: Option<usize>,
    pub(super) inside: Lineage,
}

/// What is known of a list's rows.
pub(super) enum Known<'a> {
    /// No row came or went.
    Same,
    Rows(&'a [Row]),
    Nothing,
}

/// How many rows a vector has, when its elements are rows.
pub(super) fn rows_in(schema: &Schema, v: &Vector) -> Option<usize> {
    match v {
        Vector::Tables(items) => Some(items.len()),
        Vector::Structs { object, bytes } => {
            Some(bytes.len() / schema.object(*object).ok()?.bytesize.max(1))
        }
        Vector::Scalars { .. } | Vector::Strings { .. } => None,
    }
}

fn holds_rows(value: &Option<Value>) -> bool {
    matches!(
        value,
        Some(Value::Table(_) | Value::Vector(Vector::Tables(_) | Vector::Structs { .. }))
    )
}

impl Lineage {
    /// The rows of the list at `fields` of the saved record at `at`; `None` when nothing is known of them.
    fn list(&mut self, saved: &Session, at: &[Step], fields: &[Step]) -> Option<&mut Vec<Row>> {
        if self.replaced.iter().any(|r| fields.starts_with(r)) {
            return None;
        }
        let known = match self.lists.iter().position(|(f, _)| f == fields) {
            Some(i) => i,
            None => {
                let path = [at, fields].concat();
                let schema = saved.schema();
                let At::Vector(v) = resolve_container(schema, &saved.doc.root, &path).ok()? else {
                    return None;
                };
                let rows = (0..rows_in(schema, v)?).map(|i| Row {
                    from: Some(i),
                    inside: Self::default(),
                });
                self.lists.push((fields.to_vec(), rows.collect()));
                self.lists.len() - 1
            }
        };
        Some(&mut self.lists[known].1)
    }

    /// The innermost row `path` goes through, with its path in the saved document and the fields that follow it; `None`
    /// inside an added row, which is one change whatever is in it.
    fn row<'p>(
        &mut self,
        saved: &Session,
        mut at: Path,
        path: &'p [Step],
    ) -> Option<(&mut Self, Path, &'p [Step])> {
        let Some(cut) = path.iter().position(|s| matches!(s, Step::Index(_))) else {
            return Some((self, at, path));
        };
        let (fields, rest) = path.split_at(cut);
        let Some((Step::Index(i), rest)) = rest.split_first() else {
            return None;
        };
        let row = self.list(saved, &at, fields)?.get_mut(*i)?;
        at.extend_from_slice(fields);
        at.push(Step::Index(row.from?));
        row.inside.row(saved, at, rest)
    }

    pub(super) fn follow(&mut self, saved: &Session, edit: &Edit) {
        match edit {
            Edit::Group(edits) => edits.iter().for_each(|e| self.follow(saved, e)),
            Edit::Insert { path, index, .. } => {
                if let Some((row, at, fields)) = self.row(saved, Path::new(), path)
                    && let Some(rows) = row.list(saved, &at, fields)
                    && *index <= rows.len()
                {
                    let inside = Self::default();
                    rows.insert(*index, Row { from: None, inside });
                }
            }
            Edit::Remove { path, index, .. } => {
                if let Some((row, at, fields)) = self.row(saved, Path::new(), path)
                    && let Some(rows) = row.list(saved, &at, fields)
                    && *index < rows.len()
                {
                    rows.remove(*index);
                }
            }
            Edit::Slot { path, old, new } if holds_rows(old) || holds_rows(new) => {
                if let Some((row, _, fields)) = self.row(saved, Path::new(), path) {
                    row.lists.retain(|(f, _)| !f.starts_with(fields));
                    row.replaced.push(fields.to_vec());
                }
            }
            Edit::Slot { .. }
            | Edit::Bytes { .. }
            | Edit::Str { .. }
            | Edit::Source { .. }
            | Edit::Base { .. }
            | Edit::Tag(_) => {}
        }
    }

    pub(super) fn known(&self, fields: &[Step]) -> Known<'_> {
        if self.replaced.iter().any(|r| fields.starts_with(r)) {
            return Known::Nothing;
        }
        match self.lists.iter().find(|(f, _)| f == fields) {
            Some((_, rows)) => Known::Rows(rows),
            None => Known::Same,
        }
    }
}

/// The keys of the saved rows and of the open document's, by their numbers.
pub(super) type Keys<'a> = (&'a dyn Fn(usize) -> String, &'a dyn Fn(usize) -> String);

/// Finds the saved row of the rows that have none (`from`, whose other numbers ascend) among the saved rows between
/// those of their neighbours: a row taken out and put back is no change. By their key where rows have one, else by being
/// the same from either end; `nothing`: none of them was ever known, so as many as are left are the same rows in order.
pub(super) fn pair_rest(
    from: &mut [Option<usize>],
    saved: usize,
    same: impl Fn(usize, usize) -> bool,
    keys: Option<Keys<'_>>,
    nothing: bool,
) {
    let (mut at, mut next) = (0, 0);
    while at < from.len() {
        if let Some(i) = from[at] {
            (at, next) = (at + 1, i + 1);
            continue;
        }
        let end = (at..from.len()).find(|&j| from[j].is_some());
        let end = end.unwrap_or(from.len());
        let to = from.get(end).copied().flatten().unwrap_or(saved).max(next);
        if let Some((was, now)) = keys {
            let mut of: HashMap<String, usize> = HashMap::new();
            for i in next..to {
                of.entry(was(i)).or_insert(i);
            }
            let mut least = next;
            for (j, slot) in from.iter_mut().enumerate().take(end).skip(at) {
                if let Some(&i) = of.get(&now(j)).filter(|&&i| i >= least) {
                    (*slot, least) = (Some(i), i + 1);
                }
            }
        } else {
            let (mut j, mut last, mut i, mut until) = (at, end, next, to);
            while j < last && i < until && same(i, j) {
                from[j] = Some(i);
                (i, j) = (i + 1, j + 1);
            }
            while j < last && i < until && same(until - 1, last - 1) {
                (until, last) = (until - 1, last - 1);
                from[last] = Some(until);
            }
            if nothing && last - j == until - i {
                (j..last).zip(i..until).for_each(|(j, i)| from[j] = Some(i));
            }
        }
        (at, next) = (end, to);
    }
}

/// The rows that are only in the one there, each before the row here that is the next of those after it; in that order.
/// `from`: the row there of each row here, of `were`.
pub(super) fn gone(from: &[Option<usize>], were: usize) -> Vec<(usize, usize)> {
    let mut here = vec![None; were];
    for (j, i) in from.iter().enumerate() {
        if let Some(slot) = i.and_then(|i| here.get_mut(i)) {
            *slot = Some(j);
        }
    }
    let mut place = from.len();
    let mut gone = Vec::new();
    for (i, j) in here.into_iter().enumerate().rev() {
        match j {
            Some(j) => place = j,
            None => gone.push((place, i)),
        }
    }
    gone.sort_unstable();
    gone
}

pub(super) fn same_row(schema: &Schema, a: &Vector, i: usize, b: &Vector, j: usize) -> bool {
    match (a, b) {
        (Vector::Tables(a), Vector::Tables(b)) => a.get(i) == b.get(j),
        (Vector::Structs { object, bytes: a }, Vector::Structs { bytes: b, .. }) => {
            let size = schema.object(*object).map_or(1, |o| o.bytesize.max(1));
            a.get(i * size..(i + 1) * size) == b.get(j * size..(j + 1) * size)
        }
        _ => false,
    }
}
