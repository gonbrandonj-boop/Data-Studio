//! Changes of the numbers of many NPCs at once, and of everything that points at them: an NPC deleted from the middle of
//! its type (kept as an empty one, or every later one numbered anew), and the repair of numbers that do not agree or have
//! a gap. Each table gives its own part ([`NpcStep`]); the app makes one undo step of them all.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::npc_numbers::{Columns, gap_words, new_gaps, npc_number};
use super::npcs::known_group;
use super::{
    At, Edit, FormatError, Inline, Path, Result, Session, Step, number_at, refuse, resolve,
};
use crate::fb::{Scalar, Value};
use crate::tables::labels::{Label, LabelSource, Target};
use crate::tables::links::links;

/// The client's "no NPC" of a quest ([`crate::tables::labels::is_sentinel`]).
const NOBODY: u64 = 7 << 16;

/// What is done to the numbers of a table's NPCs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum NpcChange {
    /// Deletes rows. One that is not the last of its type stays as an empty NPC, or with `close` every later NPC of its
    /// type gets the number before its own.
    Delete { rows: Vec<usize>, close: bool },
    /// Gives the NPC at `row` the number `key`, which leaves a gap where it was: an empty NPC takes its old number, or with
    /// `close` every later NPC of that type gets the number before its own. Behind the last of its new type it gets the
    /// next number there.
    Number { row: usize, key: u64, close: bool },
    /// Gives each NPC of a type but the first that has its Key the next number after the last of the type. What points at
    /// the number stays with the first.
    Apart { kind: u64 },
    /// Gives each NPC of a type whose columns do not agree the Key of its Type and Type ID.
    KeyFromId { kind: u64 },
    /// Or the Type and Type ID of its Key.
    IdFromKey { kind: u64 },
    /// Numbers the NPCs of a type 1, 2, 3... in their order.
    CloseGaps { kind: u64 },
    /// Puts an empty NPC at every number of a type that none has.
    FillGaps { kind: u64 },
    /// The numbers were changed already, from the first to the second: only what points at them follows.
    Moved { moves: Vec<(u64, u64)> },
}

/// Which NPCs have another number now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NpcMoves {
    /// By the old key: the new one; `None` when the NPC is gone and its number another's.
    pub to: BTreeMap<u64, Option<u64>>,
    /// The NPCs that are empty now.
    pub emptied: BTreeSet<u64>,
}

impl NpcMoves {
    pub fn is_empty(&self) -> bool {
        self.to.is_empty() && self.emptied.is_empty()
    }
}

/// One value that changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcLine {
    pub what: String,
    pub was: String,
    pub now: String,
}

/// What a change does to one table.
#[derive(Debug, Default)]
pub struct NpcStep {
    edits: Vec<Edit>,
    /// Rows taken out, done last: their places are the ones before anything is.
    gone: Vec<(Path, usize)>,
    pub lines: Vec<NpcLine>,
}

impl NpcStep {
    /// Whether an empty NPC takes a number that would be missing.
    pub(super) fn holds(&self) -> bool {
        self.edits.iter().any(|e| matches!(e, Edit::Insert { .. }))
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// Finds only the references to NPCs of other numbers now: they have no row, every other one has.
struct Pointing<'a>(&'a NpcMoves);

impl LabelSource for Pointing<'_> {
    fn label(&self, _: Target, key: u64) -> Option<Label> {
        (!self.0.to.contains_key(&key)).then(|| Label {
            name: "x".to_owned(),
            server: None,
            note: None,
        })
    }

    fn covers(&self, target: Target) -> bool {
        target == Target::Npc
    }
}

impl Session {
    /// What `change` does to this table's own NPCs, and which NPCs have another number after it.
    pub fn npc_change(&self, change: &NpcChange) -> Result<(NpcStep, NpcMoves)> {
        self.require_editable()?;
        if let NpcChange::Moved { moves } = change {
            let to = moves.iter().filter(|(a, b)| a != b);
            let moves = NpcMoves {
                to: to.map(|(a, b)| (*a, Some(*b))).collect(),
                ..NpcMoves::default()
            };
            return Ok((NpcStep::default(), moves));
        }
        let (list, columns) = self
            .npc_columns()
            .ok_or_else(|| refuse("this table has no NPCs"))?;
        let path = vec![Step::Field(list.to_owned())];
        let numbers = self.npc_number_rows()?;
        let mut work = Work {
            s: self,
            path,
            columns,
            numbers,
            step: NpcStep::default(),
            moves: NpcMoves::default(),
        };
        match change {
            NpcChange::Delete { rows, close } => work.delete(rows, *close)?,
            NpcChange::Number { row, key, close } => work.number(*row, *key, *close)?,
            NpcChange::Apart { kind } => work.apart(*kind)?,
            NpcChange::KeyFromId { kind } => work.agree(*kind, |[_, kind, id]| kind << 16 | id)?,
            NpcChange::IdFromKey { kind } => work.agree(*kind, |[key, ..]| key)?,
            NpcChange::CloseGaps { kind } => work.close_gaps(*kind)?,
            NpcChange::FillGaps { kind } => work.fill_gaps(*kind)?,
            NpcChange::Moved { .. } => {}
        }
        // A row of the NPC actor table is no NPC that others point at: it points at one itself.
        let moves = match list {
            "npcs" => work.moves,
            _ => NpcMoves::default(),
        };
        Ok((work.step, moves))
    }

    /// What has to change in this table for it to point at the same NPCs after `moves`: the quests' NPCs, the places in a
    /// map, the rows of the NPC actor table. A quest of an NPC that is gone has none then; its place in a map and
    /// its row go.
    pub fn npc_follow(&self, moves: &NpcMoves) -> Result<NpcStep> {
        let mut step = NpcStep::default();
        let Some(rules) = self.rules else {
            return Ok(step);
        };
        if let Some(("actors", columns)) = self.npc_columns() {
            self.actors_follow(moves, columns, &mut step)?;
        }
        if moves.to.is_empty() {
            return Ok(step);
        }
        let found = links(&self.doc, rules, &Pointing(moves), &|| false)?;
        for link in found.map(|l| l.broken).unwrap_or_default() {
            let Some((Step::Field(last), row)) = link.path.split_last() else {
                continue;
            };
            let npc = |r: &&crate::tables::labels::RefRule| {
                r.target == Target::Npc && r.fields.last() == Some(&last.as_str())
            };
            let Some([kind, id]) = rules.refs.iter().find(npc).map(|r| r.fields) else {
                continue;
            };
            let at = |field: &str| [row, &[Step::Field(field.to_owned())]].concat();
            let read = |field: &str| {
                let text = number_at(self.schema(), &self.doc.root, &at(field));
                text.and_then(|t| t.parse::<u64>().ok()).unwrap_or(0)
            };
            let was = (read(kind) & 0xFF) << 16 | read(id) & 0xFFFF;
            let Some(to) = moves.to.get(&was) else {
                continue;
            };
            let place = matches!(row, [Step::Field(list), Step::Index(_)] if list == "npcs");
            let what = self.pointer_name(row, kind);
            let now = match (to, row) {
                (None, [Step::Field(_), Step::Index(index)]) if place => {
                    step.gone.push((row[..1].to_vec(), *index));
                    "removed".to_owned()
                }
                _ => {
                    let key = to.unwrap_or(NOBODY);
                    step.edits.push(self.number_edit(&at(kind), key >> 16)?);
                    step.edits.push(self.number_edit(&at(id), key & 0xFFFF)?);
                    to.map_or_else(|| "no NPC".to_owned(), npc_number)
                }
            };
            step.lines.push(NpcLine {
                what,
                was: npc_number(was),
                now,
            });
        }
        Ok(step)
    }

    /// What the row at `row` is, which points at an NPC by its column `kind`.
    fn pointer_name(&self, row: &[Step], kind: &str) -> String {
        let [Step::Field(list), Step::Index(index), ..] = row else {
            return String::new();
        };
        if list == "npcs" {
            return format!("NPC place {index}");
        }
        let path = [Step::Field(list.clone())];
        let name = self.row(&path, *index).and_then(|r| self.name_of(&path, r));
        let side = if kind.starts_with("start") {
            "start"
        } else {
            "end"
        };
        format!(
            "Quest {} {}, {side}",
            self.row_id(&path, *index),
            name.unwrap_or_default()
        )
    }

    /// The edit that puts `n` in the number at `path`, also in a list the grid shows only: every file that holds the
    /// number gets it.
    fn number_edit(&self, path: &[Step], n: u64) -> Result<Edit> {
        let path = path.to_vec();
        match resolve(self.schema(), &self.doc.root, &path)? {
            At::Slot(row, i) => {
                let base = self.schema().object(row.object)?.fields[i].ty.base;
                Ok(Edit::Slot {
                    path,
                    old: row.fields[i].clone(),
                    new: (n != 0).then(|| Value::Scalar(Scalar::new(base, n))),
                })
            }
            At::Bytes(old, Inline::Scalar(base)) => Ok(Edit::Bytes {
                path,
                old: old.to_vec(),
                new: Scalar::new(base, n).to_le_bytes(),
            }),
            _ => Err(refuse("that is not a number")),
        }
    }

    fn actors_follow(&self, moves: &NpcMoves, columns: Columns, step: &mut NpcStep) -> Result<()> {
        let path = vec![Step::Field("actors".to_owned())];
        for (row, [key, ..]) in self.npc_number_rows()?.into_iter().enumerate() {
            let now = match moves.to.get(&key) {
                Some(Some(new)) => {
                    step.edits
                        .extend(self.renumber(&path, row, columns, *new, true)?);
                    npc_number(*new)
                }
                Some(None) => {
                    step.gone.push((path.clone(), row));
                    "removed".to_owned()
                }
                None if moves.emptied.contains(&key) => {
                    let edits = self.emptied(&path, row, key)?;
                    if edits.is_empty() {
                        continue;
                    }
                    step.edits.extend(edits);
                    "empty".to_owned()
                }
                None => continue,
            };
            step.lines.push(NpcLine {
                what: self.npc_name(&path, row),
                was: npc_number(key),
                now,
            });
        }
        Ok(())
    }

    fn npc_name(&self, list: &[Step], row: usize) -> String {
        let name = self.row(list, row).and_then(|r| self.name_of(list, r));
        format!("NPC {}", name.unwrap_or_default())
            .trim_end()
            .to_owned()
    }

    /// The edits that make the NPC at row `row` of `list` an empty one of the number `key`, as the game's own files hold
    /// them: no name, no model, no goods, and a gate keeper's three destinations empty.
    fn emptied(&self, list: &[Step], row: usize, key: u64) -> Result<Vec<Edit>> {
        let old = self.row(list, row);
        let old = old.ok_or_else(|| refuse(format!("row {row} does not exist")))?;
        let new = self.empty_npc(old.object, key)?;
        self.row_slots(list, row, old, new, |_| true)
    }

    fn empty_npc(&self, object: usize, key: u64) -> Result<crate::fb::Table> {
        let mut new = self.empty_table(object)?;
        self.set_table_scalar(&mut new, "key", key)?;
        self.shape_npc(&mut new, key)?;
        Ok(new)
    }

    /// What in this table points at the NPCs `keys`.
    pub fn npc_pointers(&self, keys: &BTreeSet<u64>) -> Result<Vec<NpcLine>> {
        if self.npc_columns().is_some_and(|(list, _)| list != "npcs") {
            return Ok(Vec::new());
        }
        let same = NpcMoves {
            to: keys.iter().map(|k| (*k, Some(*k))).collect(),
            ..NpcMoves::default()
        };
        Ok(self.npc_follow(&same)?.lines)
    }

    /// [`Session::npc_apply`] of what follows the last edit, which gave the NPCs other numbers ([`Session::npc_moved`]): it
    /// becomes a part of that undo step. A step of its own when the table was saved between the two.
    pub fn npc_apply_to_last(&mut self, steps: Vec<NpcStep>) -> Result<usize> {
        let before = self.undo.len();
        let count = self.npc_apply(steps)?;
        self.moved.1.clear();
        let free = |edit: &Edit| edit.group().is_none() && self.saved.at != before;
        let last = before.checked_sub(1).filter(|at| free(&self.undo[*at]));
        if let Some(at) = last.filter(|_| self.undo.len() == before + 1) {
            let both = self.undo.split_off(at);
            self.undo.push(Edit::Group(both));
        }
        Ok(count)
    }

    /// Does `steps`, all of this table as it is now, as one undo step. Returns how many values change.
    pub fn npc_apply(&mut self, steps: Vec<NpcStep>) -> Result<usize> {
        self.require_editable()?;
        let (mut edits, mut gone, mut count) = (Vec::new(), Vec::new(), 0);
        for step in steps {
            count += step.lines.len();
            edits.extend(step.edits);
            gone.extend(step.gone);
        }
        gone.sort_by_key(|(_, row)| std::cmp::Reverse(*row));
        gone.dedup();
        for (list, row) in gone {
            if !self.list_policy(&list).0 {
                return Err(refuse("this list keeps its rows: nothing was changed"));
            }
            edits.push(self.remove_edit(&list, row)?);
        }
        if !edits.is_empty() {
            self.commit(Edit::Group(edits))?;
            // What points at them was asked about already.
            self.moved.1.clear();
        }
        Ok(count)
    }
}

/// A change of the NPCs of one table as it is worked out.
struct Work<'a> {
    s: &'a Session,
    path: Path,
    columns: Columns,
    numbers: Vec<[u64; 3]>,
    step: NpcStep,
    moves: NpcMoves,
}

impl Work<'_> {
    fn line(&mut self, row: usize, was: u64, now: String) {
        self.step.lines.push(NpcLine {
            what: self.s.npc_name(&self.path, row),
            was: npc_number(was),
            now,
        });
    }

    /// Refuses to count the NPCs of type `kind` anew while the Key of one is not its Type and Type ID: which of the two is
    /// right is not known, and the Keys would win.
    fn agreed(&self, kind: u64) -> Result<()> {
        let wrong =
            |[key, of, id]: &[u64; 3]| *key != of << 16 | id && (*of == kind || key >> 16 == kind);
        match self.numbers.iter().position(wrong) {
            None => Ok(()),
            Some(row) => Err(FormatError::Npc {
                code: "npc_numbers",
                why: format!(
                    "The Key of row {row} is not the one of its Type and Type ID. Repair the numbers of type {kind} first: \
                     nothing was changed"
                ),
                token: kind.to_string(),
            }),
        }
    }

    /// The highest key of type `kind` among `keys`, or the one before its first.
    fn last(keys: &BTreeSet<u64>, kind: u64) -> u64 {
        let mut of = keys.range(kind << 16..=(kind << 16 | 0xFFFF));
        of.next_back().copied().unwrap_or(kind << 16)
    }

    fn after(last: u64) -> Result<u64> {
        match last & 0xFFFF {
            0xFFFF => Err(refuse(format!("type {} is full", last >> 16))),
            _ => Ok(last + 1),
        }
    }

    fn number(&mut self, row: usize, key: u64, close: bool) -> Result<()> {
        let Some([was, ..]) = self.numbers.get(row).copied() else {
            return Err(refuse(format!("row {row} does not exist")));
        };
        let kind = known_group(key >> 16)?;
        if key & 0xFFFF == 0 {
            return Err(refuse("Type ID counts from 1: nothing was changed"));
        }
        let keys = self.numbers.iter().map(|n| n[0]).enumerate();
        let others = keys.filter(|(at, _)| *at != row);
        let mut others: BTreeSet<u64> = others.map(|(_, key)| key).collect();
        let gap = !others.contains(&was) && Self::last(&others, was >> 16) > was;
        if gap && !close {
            others.insert(was);
        }
        let key = key.min(Self::after(Self::last(&others, kind))?);
        if key == was || others.contains(&key) && !(gap && close) {
            let mut all: Vec<u64> = self.numbers.iter().map(|n| n[0]).collect();
            all[row] = key;
            self.s.refuse_twins(&self.path, &all, &[row])?;
            return Err(refuse(format!(
                "NPC {} is the last of its type and has the last number already: a higher one leaves a gap",
                npc_number(was)
            )));
        }
        let down = |key: u64| key - u64::from(gap && close && key >> 16 == was >> 16 && key > was);
        if gap && close {
            self.agreed(was >> 16)?;
            let mut all: Vec<u64> = self.numbers.iter().map(|n| down(n[0])).collect();
            all[row] = down(key);
            self.s.refuse_twins(&self.path, &all, &[row])?;
        }
        self.renumber(row, down(key))?;
        if others.contains(&was) && !gap {
            self.moves.to.clear(); // another NPC has the number still, and what points at it
        }
        if !gap {
            return Ok(());
        }
        if !close {
            return self.insert_empty(row + 1, was);
        }
        for at in 0..self.numbers.len() {
            let key = self.numbers[at][0];
            if at != row && down(key) != key {
                self.renumber(at, down(key))?;
            }
        }
        Ok(())
    }

    /// Puts an empty NPC of the number `key` in at row `at`.
    fn insert_empty(&mut self, at: usize, key: u64) -> Result<()> {
        let object = self.s.list_object(&self.path)?;
        self.step.edits.push(Edit::Insert {
            path: self.path.clone(),
            index: at,
            element: super::Element::Table(self.s.empty_npc(object, key)?),
        });
        self.step.lines.push(NpcLine {
            what: "New empty NPC".to_owned(),
            was: "none".to_owned(),
            now: npc_number(key),
        });
        Ok(())
    }

    fn apart(&mut self, kind: u64) -> Result<()> {
        let all: BTreeSet<u64> = self.numbers.iter().map(|n| n[0]).collect();
        let mut last = Self::last(&all, kind);
        let mut seen = BTreeSet::new();
        for row in 0..self.numbers.len() {
            let [key, of, id] = self.numbers[row];
            if key >> 16 != kind || seen.insert(key) {
                continue;
            }
            // Its Type and Type ID say a number of its own.
            if key != of << 16 | id && !all.contains(&(of << 16 | id)) {
                self.agreed(kind)?;
            }
            last = Self::after(last)?;
            let edits = self.s.renumber(&self.path, row, self.columns, last, true)?;
            self.step.edits.extend(edits);
            self.line(row, key, npc_number(last));
        }
        Ok(())
    }

    /// Gives row `row` the number `key`.
    fn renumber(&mut self, row: usize, key: u64) -> Result<()> {
        let was = self.numbers[row][0];
        let edits = self.s.renumber(&self.path, row, self.columns, key, true)?;
        self.step.edits.extend(edits);
        if was != key {
            self.moves.to.insert(was, Some(key));
        }
        self.line(row, was, npc_number(key));
        Ok(())
    }

    fn delete(&mut self, rows: &[usize], close: bool) -> Result<()> {
        let gone: BTreeSet<usize> = rows.iter().copied().collect();
        if let Some(row) = gone.iter().find(|r| **r >= self.numbers.len()) {
            return Err(refuse(format!("row {row} does not exist")));
        }
        let keys = self.numbers.iter().map(|n| n[0]).enumerate();
        let (out, left): (Vec<_>, Vec<_>) = keys.partition(|(row, _)| gone.contains(row));
        let stay: BTreeSet<u64> = left.iter().map(|(_, key)| *key).collect();
        // The numbers no NPC would have, with a later one of the type behind them.
        let last = |key: u64| stay.range(key..=(key | 0xFFFF)).next_back().copied();
        let gap = |key: u64| !stay.contains(&key) && last(key).is_some();
        let gaps: BTreeSet<u64> = out.iter().map(|o| o.1).filter(|k| gap(*k)).collect();
        for (row, key) in out {
            if gaps.contains(&key) && !close {
                let edits = self.s.emptied(&self.path, row, key)?;
                self.step.edits.extend(edits);
                self.moves.emptied.insert(key);
                self.line(row, key, "empty".to_owned());
            } else {
                if gaps.contains(&key) {
                    self.moves.to.insert(key, None);
                }
                self.step.gone.push((self.path.clone(), row));
                self.line(row, key, "removed".to_owned());
            }
        }
        if !close {
            return Ok(());
        }
        for kind in gaps.iter().map(|k| k >> 16).collect::<BTreeSet<_>>() {
            self.agreed(kind)?;
        }
        for (row, key) in left {
            let before = gaps.range(key >> 16 << 16..key).count() as u64;
            if before > 0 {
                self.renumber(row, key - before)?;
            }
        }
        Ok(())
    }

    /// Gives every NPC of type `kind` (by its key or its column) whose columns do not agree the number `want`.
    /// Refused, before anything is done, when another NPC has such a number or they leave a gap.
    fn agree(&mut self, kind: u64, want: impl Fn([u64; 3]) -> u64) -> Result<()> {
        let before: Vec<u64> = self.numbers.iter().map(|n| n[0]).collect();
        let (mut after, mut changed) = (before.clone(), Vec::new());
        for row in 0..self.numbers.len() {
            let [key, of, id] = self.numbers[row];
            if key != of << 16 | id && (of == kind || key >> 16 == kind) {
                after[row] = want([key, of, id]);
                changed.push(row);
                self.renumber(row, after[row])?;
            }
        }
        self.s.refuse_twins(&self.path, &after, &changed)?;
        let own = self.columns[2] == "template_id"; // the NPC actor table may have gaps
        let gaps = new_gaps(&before, &after);
        if own && !gaps.is_empty() {
            return Err(refuse(format!(
                "This {}. Make the numbers the other way, or change them by hand",
                gap_words(&gaps)
            )));
        }
        Ok(())
    }

    /// The rows of type `kind` by their keys, in order.
    fn of_kind(&self, kind: u64) -> Result<Vec<(u64, usize)>> {
        let keys = self.numbers.iter().map(|n| n[0]).enumerate();
        let of = keys.filter(|(_, key)| key >> 16 == kind);
        let mut of: Vec<_> = of.map(|(row, key)| (key, row)).collect();
        of.sort_unstable();
        match of.windows(2).find(|two| two[0].0 == two[1].0) {
            Some(two) => Err(FormatError::Npc {
                code: "npc_twins",
                why: format!(
                    "Rows {} and {} have one Key, {}. Give one of them another number first: nothing was changed",
                    two[0].1,
                    two[1].1,
                    npc_number(two[0].0)
                ),
                token: kind.to_string(),
            }),
            None => Ok(of),
        }
    }

    fn close_gaps(&mut self, kind: u64) -> Result<()> {
        self.agreed(kind)?;
        for (n, (key, row)) in (1..).zip(self.of_kind(kind)?) {
            if key != kind << 16 | n {
                self.renumber(row, kind << 16 | n)?;
            }
        }
        Ok(())
    }

    fn fill_gaps(&mut self, kind: u64) -> Result<()> {
        self.agreed(kind)?;
        let of = self.of_kind(kind)?;
        let has: BTreeSet<u64> = of.iter().map(|o| o.0).collect();
        let mut order: Vec<u64> = self.numbers.iter().map(|n| n[0]).collect();
        for key in (kind << 16 | 1)..has.last().copied().unwrap_or(0) {
            if has.contains(&key) {
                continue;
            }
            let at = order.iter().rposition(|k| *k < key).map_or(0, |i| i + 1);
            order.insert(at, key);
            self.insert_empty(at, key)?;
        }
        Ok(())
    }
}
