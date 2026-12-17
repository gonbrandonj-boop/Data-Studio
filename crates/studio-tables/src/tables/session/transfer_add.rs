//! An import that also adds the file's rows the table does not have: each is an empty row of the list with the line's
//! values, after the changes of the rows there are, all in one undo step.

use std::collections::HashSet;

use super::npc_numbers::{gap_words, new_gaps, npc_number};
use super::npcs::known_group;
use super::transfer::{ImportPlan, ImportSkipped, STALE, refusal};
use super::{
    ColumnView, Edit, Identity, Result, RowView, Session, Step, TableFormat, refuse, shown_fields,
};
use crate::fb::Vector;
use crate::tables::cells::parse_scalar;
use crate::tables::path::{At, resolve_container};

/// The lines of a file that name no row of the list.
pub(super) struct NewLines {
    pub columns: Vec<ColumnView>,
    /// (file column, list column): the values written, and those that must be what the new row has.
    pub writes: Vec<(usize, usize)>,
    pub checks: Vec<(usize, usize)>,
    /// The list's column of the key, where rows have one.
    pub key: Option<usize>,
    pub lines: Vec<NewLine>,
}

/// The keys of a list while lines are added to it, so that a line does not read every row again.
#[derive(Default)]
struct Keys {
    taken: HashSet<u64>,
    /// Of an item list each row's highest key up to it, of an NPC list the lowest group from it on: both only rise, so a
    /// new row goes behind the last that is not above it, where `item_place` and `npc_row` put one. Not read for a list
    /// whose new rows go last.
    bounds: Vec<u64>,
}

impl Keys {
    /// Takes `key`, whose row goes by `rank`, and returns its place.
    fn add(&mut self, key: u64, rank: u64) -> usize {
        self.taken.insert(key);
        let place = self.bounds.partition_point(|bound| *bound <= rank);
        self.bounds.insert(place, rank);
        place
    }
}

pub(super) struct NewLine {
    pub line: usize,
    /// The key, or the row number (empty: the next).
    pub name: String,
    pub cells: Vec<String>,
}

impl Session {
    /// [`Session::import_plan`], with the rows the file has and the table lacks as new rows. Everything is done and taken
    /// back, so a line refused here is refused by the import, and the other way round. No undo step, no new revision.
    pub fn import_plan_adding(
        &mut self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
    ) -> Result<ImportPlan> {
        let (mut plan, edits, new) = self.plan_import(list, text, format, header, mapping, true)?;
        if new.is_none() {
            return Ok(plan);
        }
        // Put back whole: to take thousands of rows out again one by one moves all rows behind each.
        let before = self.doc.root.clone();
        let done = self.add_lines(list, edits, new, &mut plan, &mut Vec::new());
        self.doc.root = before;
        done.map(|()| plan)
    }

    /// Imports what [`Session::import_plan_adding`] planned, `token` being that plan's: one undo step, or nothing. Returns
    /// the cells changed in the rows there were.
    pub fn import_previewed_adding(
        &mut self,
        list: &[Step],
        text: &str,
        format: TableFormat,
        header: Option<bool>,
        mapping: Option<&[Option<String>]>,
        token: &str,
    ) -> Result<usize> {
        if token != self.import_token(list, text, format, header, mapping, true) {
            return Err(refuse(STALE));
        }
        let (mut plan, edits, new) = self.plan_import(list, text, format, header, mapping, true)?;
        let mut applied = Vec::new();
        let done = self.add_lines(list, edits, new, &mut plan, &mut applied);
        if let Some(e) = done.err().or_else(|| refusal(&plan)) {
            self.revision += 1;
            self.apply(&Edit::Group(applied).inverse())?;
            return Err(e);
        }
        if !applied.is_empty() {
            self.record(Edit::Group(applied))?;
        }
        Ok(plan.changes)
    }

    /// Applies `edits` and adds `new`, keeping each piece in `applied`. A line that cannot be added is a problem of
    /// `plan`, which refuses the whole import.
    fn add_lines(
        &mut self,
        list: &[Step],
        edits: Vec<Edit>,
        new: Option<NewLines>,
        plan: &mut ImportPlan,
        applied: &mut Vec<Edit>,
    ) -> Result<()> {
        let before = self.npc_keys();
        for edit in edits {
            self.apply(&edit)?;
            applied.push(edit);
        }
        let Some(new) = new else {
            return Ok(());
        };
        let mut keys = self.keys_of(list)?;
        let mut added = ImportSkipped::new("New rows");
        for line in &new.lines {
            match self.add_line(list, &new, line, &mut keys, applied) {
                Ok(name) => {
                    added.add(name.clone());
                    plan.added_keys.push(name);
                }
                Err(why) => plan.problem(line.line, format!("line {}: {why}", line.line)),
            }
        }
        // All lines together: 542 may stand before 541.
        for (from, to) in new_gaps(&before, &self.npc_keys()) {
            let after = (to + 1).to_string();
            let line = new.lines.iter().find(|l| l.name == after);
            let line = line.map_or(0, |l| l.line);
            let why = format!(
                "line {line}: NPC {} {}",
                npc_number(to + 1),
                gap_words(&[(from, to)])
            );
            plan.problem(line, why);
        }
        plan.added = new.lines.len();
        if added.count > 0 {
            plan.skipped.push(added);
        }
        Ok(())
    }

    /// Adds one row and returns its key, or its number where rows have none.
    fn add_line(
        &mut self,
        list: &[Step],
        new: &NewLines,
        line: &NewLine,
        keys: &mut Keys,
        applied: &mut Vec<Edit>,
    ) -> Result<String> {
        let (at, insert) = self.new_line(list, &line.name, keys)?;
        self.apply(&insert)?;
        applied.push(insert);
        let text_key = match self.list_policy(list).1 {
            Some(Identity::FirstMatchText { .. }) => new.key,
            _ => None,
        };
        let key = text_key.map(|ci| (ci, &line.name));
        let values = new.writes.iter().map(|&(i, ci)| (ci, &line.cells[i]));
        let fresh = self.row_at(list, at)?;
        for (ci, value) in key.into_iter().chain(values) {
            let edit = self.cell_edit(list, &new.columns, &fresh, ci, value);
            let edit = edit.map_err(|why| refuse(format!("{}: {why}", new.columns[ci].key)))?;
            if let Some(edit) = edit {
                self.apply(&edit)?;
                applied.push(edit);
            }
        }
        let now = match new.checks.is_empty() {
            true => fresh,
            false => self.row_at(list, at)?,
        };
        for &(i, ci) in &new.checks {
            let (has, wanted) = (now.cells[ci].text.trim(), line.cells[i].trim());
            if has != wanted {
                return Err(refuse(format!(
                    "the new row would have {} {has}, not {wanted}",
                    new.columns[ci].key
                )));
            }
        }
        Ok(match line.name.is_empty() {
            true => at.to_string(),
            false => line.name.clone(),
        })
    }

    /// Row `at` of `list` as the list shows it; of a list of tables no other row is looked at.
    fn row_at(&self, list: &[Step], at: usize) -> Result<RowView> {
        let schema = self.schema();
        if let At::Vector(Vector::Tables(rows)) = resolve_container(schema, &self.doc.root, list)?
            && let Some(row) = rows.get(at)
        {
            let object = schema.object(self.list_object(list)?)?;
            let cells = shown_fields(schema, object).map(|f| self.shown_cell(at, row, f));
            return Ok(RowView {
                index: at,
                step: Step::Index(at),
                label: at.to_string(),
                name: None,
                name_placeholder: false,
                cells: cells.collect(),
                icon: None,
                form: None,
            });
        }
        let view = self.view_sorted(list, at, 1, "", &[], None)?;
        let row = view.rows.into_iter().next();
        row.ok_or_else(|| refuse(format!("the new row {at} is missing")))
    }

    /// The keys of `list`, where its rows have a number of their own.
    fn keys_of(&self, list: &[Step]) -> Result<Keys> {
        let Some(
            Identity::UniqueKey { field }
            | Identity::FirstMatchId { field }
            | Identity::LastMatchId { field },
        ) = self.list_policy(list).1
        else {
            return Ok(Keys::default());
        };
        let keys = self.scalars_of(list, field)?;
        let mut bounds = Vec::new();
        if self.item_list(list) {
            let highest = keys.iter().scan(0, |most, key| {
                *most = (*key).max(*most);
                Some(*most)
            });
            bounds.extend(highest);
        } else if self.npc_list(list) {
            let lowest = keys.iter().rev().scan(u64::MAX, |least, key| {
                *least = (key >> 16).min(*least);
                Some(*least)
            });
            bounds.extend(lowest);
            bounds.reverse();
        }
        Ok(Keys {
            taken: keys.into_iter().collect(),
            bounds,
        })
    }

    /// The edit that adds an empty row named `name` (its key, or its number), and its place.
    fn new_line(&self, list: &[Step], name: &str, keys: &mut Keys) -> Result<(usize, Edit)> {
        let len = match resolve_container(self.schema(), &self.doc.root, list)? {
            At::Vector(v) => v.len(self.vector_struct_size(v)),
            _ => return Err(refuse("not a list")),
        };
        let (growable, identity) = self.list_policy(list);
        let no = |why: &str| refuse(format!("no row can be added here: {why}"));
        if !growable {
            return Err(no("this list has a fixed length"));
        }
        if self.row_rule(list).is_some_and(|r| r.inner.is_some()) {
            return Err(no(
                "a new one needs levels, which a file of rows does not have; make it from a copy first",
            ));
        }
        if let Some(why) = self.thing(list).ok().and_then(|thing| thing.full(len)) {
            return Err(refuse(why));
        }
        match identity {
            Some(
                Identity::UniqueKey { field }
                | Identity::FirstMatchId { field }
                | Identity::LastMatchId { field },
            ) => self.keyed_line(list, field, name, keys),
            Some(Identity::FirstMatchText { field }) if name.is_empty() => {
                Err(refuse(format!("a new row needs its {field}")))
            }
            Some(Identity::FirstMatchText { .. }) => self.insert_edit(list, None, None, None),
            Some(Identity::IdIsPosition { .. }) => match name.parse::<usize>() {
                Ok(n) if n == len + 1 => self.insert_edit(list, None, None, None),
                _ => Err(refuse(format!(
                    "rows here are numbered by their place: the next new one is {}",
                    len + 1
                ))),
            },
            Some(Identity::Position) | None => match name.parse::<usize>() {
                Err(_) if name.is_empty() => self.insert_edit(list, None, None, None),
                Ok(n) if n == len => self.insert_edit(list, None, None, None),
                _ => Err(refuse(format!(
                    "rows here are numbered by their place: the next new one is {len}"
                ))),
            },
            Some(Identity::Together { fields }) => Err(no(&format!(
                "rows are found by {} together; add the row in the list, then import",
                fields.join(" and ")
            ))),
            Some(Identity::Free | Identity::Locked | Identity::ShownOnly { .. }) => {
                Err(no("nothing tells which row a line is"))
            }
        }
    }

    /// [`Session::new_line`] with the number `name` in `field`.
    fn keyed_line(
        &self,
        list: &[Step],
        field: &str,
        name: &str,
        keys: &mut Keys,
    ) -> Result<(usize, Edit)> {
        let object = self.schema().object(self.list_object(list)?)?;
        let fi = object
            .field_index(field)
            .ok_or_else(|| refuse(format!("no field {field}")))?;
        let wrong = |why: String| refuse(format!("{field}: {why}"));
        let key =
            parse_scalar(object.fields[fi].ty.base, name).map_err(|e| wrong(e.to_string()))?;
        let key = key
            .as_u64()
            .ok_or_else(|| wrong(format!("{name} is below 0")))?;
        if keys.taken.contains(&key) {
            return Err(wrong(format!("{key} is in the table already")));
        }
        let (item, npc) = (self.item_list(list), self.npc_list(list));
        if item && !((1..=255).contains(&(key >> 8)) && (1..=255).contains(&(key & 0xFF))) {
            return Err(refuse(format!(
                "{key} is no item key: the type and the id are each 1 to 255 (key = type x 256 + id)"
            )));
        }
        if npc && key & 0xFFFF == 0 {
            return Err(refuse(format!("{key} is no NPC key: its id is 0")));
        }
        let place = match (item, npc) {
            (true, _) => Some(keys.add(key, key)),
            (_, true) => Some(keys.add(key, known_group(key >> 16)?)),
            _ => {
                keys.taken.insert(key);
                None
            }
        };
        let like = (item || npc).then_some(key);
        self.insert_keyed(list, place, None, like, Some(super::Chosen::Key(key)))
    }
}
