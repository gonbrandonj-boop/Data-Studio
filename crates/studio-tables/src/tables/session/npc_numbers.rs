//! An NPC's Key, Type and Type ID are one number in three columns (key = type << 16 | type id, npcs.rs): the client finds
//! the NPC by its key, the server by its place among its type. Whatever changes one of them changes the others, in one
//! undo step, and no two NPCs get one number. The NPC actor table's rows are keyed alike, without the rule of the
//! places.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::npcs::known_group;
use super::{
    At, Edit, FormatError, Result, Session, Step, TableDocument, element_at, refuse,
    resolve_container,
};
use crate::fb::{Schema, Table, Value, Vector};

/// The columns of an NPC's number: the key, the type, the id in its type.
pub(super) type Columns = &'static [&'static str; 3];

/// The numbers of the NPCs before an edit: the rows it writes, and every key.
pub(super) struct Before {
    rows: Vec<Touched>,
    keys: HashSet<u64>,
}

/// The list of a table whose rows are keyed as NPCs are, with its columns.
pub(super) fn npc_rows(schema_id: &str) -> Option<(&'static str, Columns)> {
    match schema_id {
        "NPCQ" => Some(("npcs", &["key", "type", "template_id"])),
        "NACT" => Some(("actors", &["key", "type", "id"])),
        _ => None,
    }
}

/// `1:538`, as the labels say it.
pub fn npc_number(key: u64) -> String {
    format!("{}:{}", key >> 16, key & 0xFFFF)
}

pub(super) fn number_of(schema: &Schema, row: &Table, columns: Columns) -> Option<[u64; 3]> {
    let object = schema.object(row.object).ok()?;
    let mut out = [0; 3];
    for (n, column) in out.iter_mut().zip(columns) {
        if let Some(Value::Scalar(s)) = row.fields.get(object.field_index(column)?)? {
            *n = s.as_u64()?;
        }
    }
    Some(out)
}

/// A row whose number an edit writes: where it ends up, and what its columns held before.
struct Touched {
    row: usize,
    was: [Option<u64>; 3],
}

fn touched(edit: &Edit, list: &str, columns: Columns, rows: &mut Vec<Touched>) {
    let here = |path: &[Step]| matches!(path, [Step::Field(f)] if f == list);
    match edit {
        Edit::Group(edits) => edits.iter().for_each(|e| touched(e, list, columns, rows)),
        Edit::Insert { path, index, .. } if here(path) => {
            let behind = rows.iter_mut().filter(|t| t.row >= *index);
            behind.for_each(|t| t.row += 1);
        }
        Edit::Remove { path, index, .. } if here(path) => {
            rows.retain(|t| t.row != *index);
            let behind = rows.iter_mut().filter(|t| t.row > *index);
            behind.for_each(|t| t.row -= 1);
        }
        Edit::Slot { path, old, .. } => {
            let [Step::Field(of), Step::Index(row), Step::Field(field)] = &path[..] else {
                return;
            };
            let Some(column) = columns
                .iter()
                .position(|c| c == field)
                .filter(|_| of == list)
            else {
                return;
            };
            let old = match old {
                Some(Value::Scalar(s)) => s.as_u64().unwrap_or(0),
                _ => 0,
            };
            let at = rows.iter().position(|t| t.row == *row).unwrap_or_else(|| {
                rows.push(Touched {
                    row: *row,
                    was: [None; 3],
                });
                rows.len() - 1
            });
            rows[at].was[column].get_or_insert(old);
        }
        _ => {}
    }
}

/// Whether `edit` writes a number of `list`, or changes how many rows it has.
fn writes_numbers(edit: &Edit, list: &str, columns: Columns) -> bool {
    match edit {
        Edit::Group(edits) => edits.iter().any(|e| writes_numbers(e, list, columns)),
        Edit::Insert { path, .. } | Edit::Remove { path, .. } => {
            matches!(&path[..], [Step::Field(f)] if f == list)
        }
        Edit::Slot { path, .. } => {
            matches!(&path[..], [Step::Field(f), _, Step::Field(c)] if f == list && columns.contains(&c.as_str()))
        }
        _ => false,
    }
}

/// The highest id of each type and how many ids up to it no NPC has.
fn missing(keys: &BTreeSet<u64>) -> BTreeMap<u64, (u64, u64)> {
    let mut out = BTreeMap::new();
    for key in keys.iter().filter(|k| *k & 0xFFFF != 0) {
        let id = key & 0xFFFF;
        let (last, gone) = out.entry(key >> 16).or_insert((0, 0));
        *gone += id - *last - 1;
        *last = id;
    }
    out
}

/// The keys, from and to, that no NPC has any more when `before` became `now`: of each type with more missing numbers than
/// it had. An old gap may so be moved up by hand, one NPC at a time, until it is gone.
pub(super) fn new_gaps(before: &[u64], now: &[u64]) -> Vec<(u64, u64)> {
    let (before, now) = [before, now].map(|k| k.iter().copied().collect()).into();
    let had = missing(&before);
    let mut out: Vec<(u64, u64)> = Vec::new();
    for (kind, (last, gone)) in missing(&now) {
        let (was_last, was_gone) = had.get(&kind).copied().unwrap_or_default();
        if gone <= was_gone {
            continue;
        }
        let old = |key: &u64| key & 0xFFFF < was_last && !before.contains(key);
        for key in (kind << 16 | 1..kind << 16 | last).filter(|k| !now.contains(k) && !old(k)) {
            match out.last_mut().filter(|(_, to)| to + 1 == key) {
                Some((_, to)) => *to = key,
                None => out.push((key, key)),
            }
        }
    }
    out
}

/// "would leave a gap: no NPC has 1:538 and 1:541 to 1:599"
pub(super) fn gap_words(gaps: &[(u64, u64)]) -> String {
    const SAID: usize = 3;
    let one = |&(from, to): &(u64, u64)| match from == to {
        true => npc_number(from),
        false => format!("{} to {}", npc_number(from), npc_number(to)),
    };
    let said: Vec<_> = gaps.iter().take(SAID).map(one).collect();
    let more = if gaps.len() > SAID { " and more" } else { "" };
    format!("would leave a gap: no NPC has {}{more}", said.join(" and "))
}

/// What is wrong with a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NpcWrong {
    /// The key is not the one of the type and type id.
    Mismatch,
    /// Numbers that no NPC has.
    Gap,
    /// Another NPC has the key too.
    Twin,
}

/// One thing wrong with the numbers of a table's NPCs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcFault {
    pub list: &'static str,
    /// The NPC; of a gap, the one after it.
    pub row: usize,
    /// The type by its key.
    pub kind: u64,
    pub wrong: NpcWrong,
    pub why: String,
}

/// Every NPC whose key is not the one of its type and type id or is another's too, and every gap in a type's numbers.
pub fn npc_faults(doc: &TableDocument) -> Vec<NpcFault> {
    let id = String::from_utf8_lossy(&doc.schema_id);
    let Some((list, columns)) = npc_rows(&id) else {
        return Vec::new();
    };
    let path = [Step::Field(list.to_owned())];
    let Ok(At::Vector(Vector::Tables(rows))) = resolve_container(&doc.schema, &doc.root, &path)
    else {
        return Vec::new();
    };
    let numbers = rows.iter().map(|r| number_of(&doc.schema, r, columns));
    let mut out = Vec::new();
    let mut keys = Vec::new();
    for (row, number) in numbers.enumerate() {
        let Some([key, kind, id]) = number else {
            continue;
        };
        keys.push((key, row));
        if key != kind << 16 | id {
            out.push(NpcFault {
                list,
                row,
                kind: key >> 16,
                wrong: NpcWrong::Mismatch,
                why: format!(
                    "Key {key} is {}, but Type {kind} and Type ID {id} are {}: the client finds it by the Key only",
                    npc_number(key),
                    npc_number(kind << 16 | id)
                ),
            });
        }
    }
    if list != "npcs" {
        return out;
    }
    keys.sort_unstable();
    for same in keys.chunk_by(|a, b| a.0 == b.0).filter(|s| s.len() > 1) {
        for (at, (key, row)) in same.iter().enumerate() {
            out.push(NpcFault {
                list,
                row: *row,
                kind: key >> 16,
                wrong: NpcWrong::Twin,
                why: format!(
                    "Key {key} ({}) is also the one of row {}: no two NPCs may have one number",
                    npc_number(*key),
                    same[usize::from(at == 0)].1
                ),
            });
        }
    }
    let mut before = 0;
    for (key, row) in keys {
        // The numbers of a type count from 1: the place before it is the key of number 0.
        if before >> 16 != key >> 16 {
            before = key >> 16 << 16;
        }
        if key > before + 1 {
            let (first, last) = (npc_number(before + 1), npc_number(key - 1));
            let which = match first == last {
                true => format!("No NPC has the number {first}"),
                false => format!("No NPC has the numbers {first} to {last}"),
            };
            out.push(NpcFault {
                list,
                row,
                kind: key >> 16,
                wrong: NpcWrong::Gap,
                why: format!(
                    "{which}: the server finds an NPC by its place, so every later one of type {} is taken for another",
                    key >> 16
                ),
            });
        }
        before = key;
    }
    out
}

impl Session {
    /// The list of this table whose rows are keyed as NPCs are; `None` also in a layout without the columns.
    pub(super) fn npc_columns(&self) -> Option<(&'static str, Columns)> {
        let (list, columns) = npc_rows(self.rules?.schema_id)?;
        let object = self.list_object(&[Step::Field(list.to_owned())]).ok()?;
        let object = self.schema().object(object).ok()?;
        let all = columns.iter().all(|c| object.field_index(c).is_some());
        all.then_some((list, columns))
    }

    /// The columns of `list` that hold one number between them: a change of one, by whatever way, changes the others.
    pub(super) fn one_number(&self, list: &[Step]) -> &'static [&'static str] {
        match (self.npc_columns(), list) {
            (Some((of, columns)), [Step::Field(f)]) if f == of => columns,
            _ => &[],
        }
    }

    /// The numbers of the table's NPCs: key, type, id.
    pub(super) fn npc_number_rows(&self) -> Result<Vec<[u64; 3]>> {
        let (list, columns) = self.npc_columns().ok_or_else(|| refuse("no NPCs here"))?;
        let rows = self.rows_of(&[Step::Field(list.to_owned())])?;
        let number = |r| number_of(self.schema(), r, columns);
        let numbers: Option<Vec<_>> = rows.iter().map(number).collect();
        numbers.ok_or_else(|| refuse("the NPCs of this table have no number"))
    }

    /// The keys of the NPCs; none in a table without NPCs of its own.
    pub(super) fn npc_keys(&self) -> Vec<u64> {
        let own = self.npc_columns().is_some_and(|(list, _)| list == "npcs");
        let numbers = own.then(|| self.npc_number_rows().ok()).flatten();
        numbers.unwrap_or_default().iter().map(|n| n[0]).collect()
    }

    /// Refuses `done`, an edit applied already, when a type has more missing numbers by it than before: the server finds an
    /// NPC by its place, so every later one would be taken for another.
    pub(super) fn refuse_new_gap(&mut self, done: &Edit) -> Result<()> {
        let own = self.npc_columns().filter(|(list, _)| *list == "npcs");
        let Some((list, columns)) = own.filter(|(l, c)| writes_numbers(done, l, c)) else {
            return Ok(());
        };
        let now = self.npc_keys();
        let mut rows = Vec::new();
        touched(done, list, columns, &mut rows);
        self.apply(&done.inverse())?;
        let before = self.npc_keys();
        let gaps = new_gaps(&before, &now);
        // One NPC that got another number: the window asks what to do with the gap.
        let one = rows
            .first()
            .filter(|_| !gaps.is_empty() && rows.len() == 1 && before.len() == now.len());
        let token = one.and_then(|t| self.gap_choices(t.row, now[t.row]));
        self.apply(done)?;
        if gaps.is_empty() {
            return Ok(());
        }
        Err(FormatError::Npc {
            code: "npc_gap",
            why: format!(
                "This {}. The server finds an NPC by its place in its type. Nothing was changed",
                gap_words(&gaps)
            ),
            token: token.unwrap_or_default(),
        })
    }

    /// What the window asks with when the NPC at `row` may get the number `key`, or the one nearest to it, without a gap
    /// ([`super::NpcChange::Number`]).
    fn gap_choices(&self, row: usize, key: u64) -> Option<String> {
        let change = super::NpcChange::Number {
            row,
            key,
            close: false,
        };
        let (step, _) = self.npc_change(&change).ok()?;
        let last = if step.holds() { "" } else { ":last" };
        Some(format!("{row}:{key}{last}"))
    }

    /// Refuses a change that would give a row of `changed` a key that another row has too; `keys`: every row's after it.
    pub(super) fn refuse_twins(
        &self,
        list: &[Step],
        keys: &[u64],
        changed: &[usize],
    ) -> Result<()> {
        let mut owner = std::collections::HashMap::new();
        for (row, key) in keys.iter().enumerate() {
            owner.entry(*key).or_insert_with(Vec::new).push(row);
        }
        for row in changed {
            let key = keys[*row];
            let Some(other) = owner[&key].iter().find(|r| *r != row) else {
                continue;
            };
            let name = self
                .rows_of(list)?
                .get(*other)
                .and_then(|r| self.name_of(list, r))
                .filter(|n| !n.is_empty())
                .map_or_else(String::new, |n| format!(", {n}"));
            return Err(refuse(format!(
                "Type {}, Type ID {} (Key {key}) is in use already, by row {other}{name}: nothing was changed. Choose a \
                 free number",
                key >> 16,
                key & 0xFFFF
            )));
        }
        Ok(())
    }

    /// `edit` with what keeps each changed NPC's Key, Type and Type ID one number: the columns it left alone follow the
    /// ones it changed. Refused whole, with nothing changed, when they cannot be one number or another NPC has it.
    pub(super) fn keep_numbers(&mut self, edit: Edit) -> Result<Edit> {
        let Some((list, columns)) = self.npc_columns() else {
            return Ok(edit);
        };
        let mut rows = Vec::new();
        touched(&edit, list, columns, &mut rows);
        if rows.is_empty() {
            return Ok(edit);
        }
        // What the rows hold once it is done is what counts: two numbers may change places in one paste.
        self.apply(&edit)?;
        let follows = self.numbers_follow(list, columns, &rows);
        self.apply(&edit.inverse())?;
        let follows = follows?;
        Ok(match follows.is_empty() {
            true => edit,
            false => Edit::Group(std::iter::once(edit).chain(follows).collect()),
        })
    }

    /// The NPCs whose number `edit` writes, and the keys there are before it. None for the NPC actor table: its rows
    /// point at NPCs, not the other way.
    pub(super) fn npc_numbers_before(&self, edit: &Edit) -> Option<Before> {
        let (list, columns) = self.npc_columns().filter(|(list, _)| *list == "npcs")?;
        let mut rows = Vec::new();
        touched(edit, list, columns, &mut rows);
        let keys = || self.npc_number_rows().ok();
        (!rows.is_empty()).then(keys)?.map(|keys| Before {
            rows,
            keys: keys.into_iter().map(|n| n[0]).collect(),
        })
    }

    /// The NPCs of `before` that have another number now, from and to.
    pub(super) fn moved_since(&self, before: Option<Before>) -> Vec<(u64, u64)> {
        let (Some(Before { rows, keys }), Ok(now)) = (before, self.npc_number_rows()) else {
            return Vec::new();
        };
        let changed: HashSet<usize> = rows.iter().map(|t| t.row).collect();
        let others = now.iter().enumerate();
        let others = others.filter(|(row, _)| !changed.contains(row));
        let others: HashSet<u64> = others.map(|(_, n)| n[0]).collect();
        let one = |t: &Touched| {
            let to = now.get(t.row)?[0];
            let was = t.was[0].unwrap_or(to);
            // A new row's number was nobody's, and an NPC that has the old one still keeps what points at it.
            (was != to && keys.contains(&was) && !others.contains(&was)).then_some((was, to))
        };
        rows.iter().filter_map(one).collect()
    }

    /// The NPCs that got another number by the last edit, from and to: what points at them points at the old ones yet
    /// ([`super::NpcChange::Moved`]). None after an undo, or a change that asked about it itself.
    pub fn npc_moved(&self) -> &[(u64, u64)] {
        match self.moved.0 == self.revision {
            true => &self.moved.1,
            false => &[],
        }
    }

    fn numbers_follow(
        &self,
        list: &'static str,
        columns: Columns,
        rows: &[Touched],
    ) -> Result<Vec<Edit>> {
        let path = [Step::Field(list.to_owned())];
        let mut now = self.npc_number_rows()?;
        let (mut edits, mut changed) = (Vec::new(), Vec::new());
        for Touched { row, was } in rows {
            let [key, kind, id] = now[*row];
            let is = |n: usize| was[n].is_some_and(|was| was != now[*row][n]);
            let (of_key, of_id) = ((key >> 16, key & 0xFFFF), kind << 16 | id);
            let want = match (is(0), is(1), is(2)) {
                (false, false, false) => continue,
                (false, ..) => of_id,
                (true, a, b) if a && kind != of_key.0 || b && id != of_key.1 => {
                    return Err(refuse(format!(
                        "row {row}: Key {key} is {}, but Type {kind} and Type ID {id} are {}: nothing was changed",
                        npc_number(key),
                        npc_number(of_id)
                    )));
                }
                _ => key,
            };
            if list == "npcs" {
                known_group(want >> 16)?;
            }
            if want & 0xFFFF == 0 || want >> 16 == 0 {
                return Err(refuse(format!(
                    "row {row}: Type and Type ID count from 1: nothing was changed"
                )));
            }
            edits.extend(self.renumber(&path, *row, columns, want, is(1) || kind != want >> 16)?);
            now[*row] = [want, want >> 16, want & 0xFFFF];
            changed.push(*row);
        }
        let keys: Vec<u64> = now.iter().map(|n| n[0]).collect();
        self.refuse_twins(&path, &keys, &changed)?;
        Ok(edits)
    }

    /// The edits that give row `row` of `list` the number `key`: its columns and, for another type, its destinations.
    pub(super) fn renumber(
        &self,
        list: &[Step],
        row: usize,
        columns: Columns,
        key: u64,
        reshape: bool,
    ) -> Result<Vec<Edit>> {
        let old = self.row(list, row);
        let old = old.ok_or_else(|| refuse(format!("row {row} does not exist")))?;
        let mut new = old.clone();
        self.set_table_scalar(&mut new, columns[0], key)?;
        self.shape_npc(&mut new, key)?;
        let only = |field: &str| reshape || columns.contains(&field);
        self.row_slots(list, row, old, new, only)
    }

    /// The edits that turn `old`, row `row` of `list`, into `new`, of the fields `only` says.
    pub(super) fn row_slots(
        &self,
        list: &[Step],
        row: usize,
        old: &Table,
        new: Table,
        only: impl Fn(&str) -> bool,
    ) -> Result<Vec<Edit>> {
        let object = self.schema().object(old.object)?;
        let fields = object.fields.iter().zip(&old.fields).zip(new.fields);
        let edits = fields
            .filter(|((field, old), new)| *old != new && only(&field.name))
            .map(|((field, old), new)| Edit::Slot {
                path: [list, &[Step::Index(row), Step::Field(field.name.clone())]].concat(),
                old: old.clone(),
                new,
            });
        Ok(edits.collect())
    }

    /// Why the NPCs at `rows` cannot simply be taken out: the first that is not the last of its type, so its number would
    /// be a gap.
    pub fn npc_gap(&self, list: &[Step], rows: &[usize]) -> Option<String> {
        if !self.npc_list(list) {
            return None;
        }
        let numbers = self.npc_number_rows().ok()?;
        let gone = |row: &usize| rows.contains(row);
        let left = || {
            (0..numbers.len())
                .filter(|r| !gone(r))
                .map(|r| numbers[r][0])
        };
        rows.iter().filter_map(|r| numbers.get(*r)).find_map(|[key, ..]| {
            let gap = left().any(|k| k >> 16 == key >> 16 && k > *key) && left().all(|k| k != *key);
            gap.then(|| {
                format!(
                    "NPC {} is not the last of type {}: without it every later NPC of that type has a wrong number. \
                     Delete it in the NPC list, which asks whether to keep the numbers or close the gap",
                    npc_number(*key),
                    key >> 16
                )
            })
        })
    }

    /// The edit that takes row `row` out of `list`.
    pub(super) fn remove_edit(&self, list: &[Step], row: usize) -> Result<Edit> {
        match resolve_container(self.schema(), &self.doc.root, list)? {
            At::Vector(v) => Ok(Edit::Remove {
                path: list.to_vec(),
                index: row,
                element: element_at(self.schema(), v, row)?,
            }),
            _ => Err(refuse("not a list")),
        }
    }
}
