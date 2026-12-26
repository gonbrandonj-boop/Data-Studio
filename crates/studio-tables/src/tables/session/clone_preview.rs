//! What a copy of a row would be, before it is made ("Clone" in Quick edit): the row is made in the table as
//! [`Session::create_row_with`] makes it, read, and taken out again, so what is shown is what Create writes, value for
//! value, and the table is as it was: no undo step, no revision. A copy that would be refused is refused here with the
//! same words.

use serde::Serialize;

use super::create::{Drafted, NewRowFrom, Sample, Source, Thing};
use super::draft::{FieldEdit, Restore};
use super::{Edit, Result, Session, Step, refuse};
use crate::tables::item_record;

/// The rows of a list inside a row that are read for a copy (a skill has 15 levels).
const MOST_INSIDE: usize = 256;
/// The rows named as the copy is that are told.
const MOST_NAMED: usize = 5;

/// A value of the copy that is not the copied row's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValueChange {
    /// The column's key.
    pub column: String,
    /// The row of a list inside the row the value is in, as the table labels it (a skill's level); none: the row's own.
    pub inside: Option<String>,
    pub before: String,
    pub after: String,
}

/// A copy before it is made.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClonePreview {
    /// Its key or id, and the place it goes to.
    pub id: u64,
    pub at: usize,
    /// Every value of the copy that differs from the copied row's, in column order, then those of the rows inside it.
    pub changes: Vec<ValueChange>,
    /// How many values it takes as they are.
    pub copied: usize,
    /// Other rows of the list that have the copy's name already (the first few), and how many there are.
    pub same_name: Vec<Sample>,
    pub named_so: usize,
    /// For a copy written over a row: how many values that row loses for the copy's. None: a new row.
    pub replaced: Option<usize>,
}

/// A new row before it is made ([`Session::new_row_trial`]).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NewRowTrial {
    /// Its key or id, and the place it goes to.
    pub id: u64,
    pub at: usize,
    /// Other rows of the list that have its name already (the first few), and how many there are.
    pub same_name: Vec<Sample>,
    pub named_so: usize,
}

/// One value of a row as the table shows it.
pub(super) struct Held {
    column: String,
    inside: Option<String>,
    text: String,
}

/// The values of the copy (`after`) that are not the copied row's (`before`), and how many are.
pub(super) fn told(before: Vec<Held>, after: Vec<Held>) -> Result<(Vec<ValueChange>, usize)> {
    if before.len() != after.len() {
        return Err(refuse(
            "the copy could not be read beside the row it copies",
        ));
    }
    let differs = |(b, a): &(Held, Held)| b.text != a.text;
    let (changed, same): (Vec<_>, Vec<_>) = before.into_iter().zip(after).partition(differs);
    let change = |(b, a): (Held, Held)| ValueChange {
        column: a.column,
        inside: a.inside,
        before: b.text,
        after: a.text,
    };
    Ok((changed.into_iter().map(change).collect(), same.len()))
}

impl Session {
    /// What [`Session::create_row_with`] would make of a copy of row `copy`: nothing is changed.
    pub fn clone_preview(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        copy: usize,
        name: &str,
        edits: &[FieldEdit],
    ) -> Result<ClonePreview> {
        self.require_editable()?;
        let before = self.held(list, copy)?;
        let (same_name, named_so) = self.named_so(list, name.trim(), None);
        let source = Source::Row(copy);
        let (id, at, after) = self.trial(list, (like, key), source, name, edits, |s, at| {
            s.held(list, at)
        })?;
        let (changes, copied) = told(before, after)?;
        Ok(ClonePreview {
            id,
            at,
            copied,
            changes,
            same_name,
            named_so,
            replaced: None,
        })
    }

    /// What a new row from `from` would be ("Create new"): it is made as [`Session::create_new`] makes it, `read`
    /// looks at the table with the row at its place, and it is taken out again. Nothing is changed: no undo step, no
    /// revision. A row that would be refused is refused here with the same words.
    #[allow(clippy::too_many_arguments)]
    pub fn new_row_trial<T>(
        &mut self,
        list: &[Step],
        like: Option<u64>,
        key: Option<u64>,
        from: NewRowFrom<'_>,
        name: &str,
        edits: &[FieldEdit],
        read: impl FnOnce(&Session, usize) -> T,
    ) -> Result<(NewRowTrial, T)> {
        self.require_editable()?;
        let source = self.source(list, like, from)?;
        let (same_name, named_so) = self.named_so(list, name.trim(), None);
        let (id, at, read) = self.trial(list, (like, key), source, name, edits, |s, at| {
            Ok(read(s, at))
        })?;
        let trial = NewRowTrial {
            id,
            at,
            same_name,
            named_so,
        };
        Ok((trial, read))
    }

    /// Makes the new row, lets `read` look at the table with it at its place, and takes it out again however that
    /// ends. Answers its key or id, its place and what was read.
    fn trial<T>(
        &mut self,
        list: &[Step],
        (like, key): (Option<u64>, Option<u64>),
        source: Source,
        name: &str,
        edits: &[FieldEdit],
        read: impl FnOnce(&Session, usize) -> Result<T>,
    ) -> Result<(u64, usize, T)> {
        let Drafted {
            id,
            at,
            insert,
            edits,
        } = self.drafted(list, like, key, source, name, edits)?;
        self.keep_keys(&insert)?;
        self.apply(&insert)?;
        // From here the row is in the table: whatever ends this, a refusal or a panic, takes it out again.
        let mut draft = Restore {
            undo: insert.inverse(),
            session: self,
        };
        let row = [list, &[Step::Index(at)]].concat();
        let group = (0..edits.len())
            .map(|i| draft.session.draft_edit(&row, &edits, i))
            .collect::<Result<Vec<_>>>()?;
        let set = draft.session.keep_numbers(Edit::Group(group))?;
        draft.session.apply(&set)?;
        let step = Edit::Group(vec![insert, set]);
        draft.undo = step.inverse();
        draft.session.refuse_new_gap(&step)?;
        let read = read(draft.session, at)?;
        Ok((id, at, read))
    }

    /// What [`Session::copy_over_with`] would make of row `to`: nothing is changed, and the table counts as it did.
    pub fn clone_over_preview(
        &mut self,
        list: &[Step],
        from: usize,
        (to, key): (usize, u64),
        name: &str,
        edits: &[FieldEdit],
    ) -> Result<ClonePreview> {
        self.require_editable()?;
        let before = self.held(list, from)?;
        let was = self.held(list, to)?;
        // The row written over is not another row of this name: it becomes the copy.
        let (same_name, named_so) = self.named_so(list, name.trim(), Some(to));
        let then = self.steps_now(2);
        let made = (self.copy_over_with(list, from, to, key, name, edits))
            .and_then(|()| self.held(list, to));
        self.back_to(then);
        let after = made?;
        let lost = |(w, a): &(&Held, &Held)| w.text != a.text;
        let replaced = was.iter().zip(&after).filter(lost).count();
        let (changes, copied) = told(before, after)?;
        Ok(ClonePreview {
            id: key,
            at: to,
            copied,
            changes,
            same_name,
            named_so,
            replaced: Some(replaced),
        })
    }

    /// Every value of row `row` of `list` as the table shows it, then those of the rows of the list inside it that
    /// repeats its id (a skill's levels).
    pub(super) fn held(&self, list: &[Step], row: usize) -> Result<Vec<Held>> {
        let view = self.view_sorted(list, row, 1, "", &[], None)?;
        let shown =
            (view.rows.first()).ok_or_else(|| refuse(format!("row {row} is not in the list")))?;
        let record = self.item_record(list, row);
        // An item's record is told byte by byte below: as one cell it reads the same whatever it holds.
        let own = (view.columns.iter().zip(&shown.cells))
            .filter(|(c, _)| record.is_none() || c.key != item_record::RECORD);
        let mut held: Vec<Held> = own
            .map(|(c, cell)| Held {
                column: c.key.clone(),
                inside: None,
                text: cell.text.clone(),
            })
            .collect();
        // What no column holds of the record (a mount's speed, a wing's flag): each byte a value of its own.
        if let Some(bytes) = &record {
            held.extend(
                item_record::unnamed(bytes.len())
                    .into_iter()
                    .map(|at| Held {
                        column: item_record::RECORD.to_owned(),
                        inside: Some(format!("byte {at}")),
                        text: bytes[at].to_string(),
                    }),
            );
        }
        let Some(inner) = self.row_rule(list).and_then(|r| r.inner) else {
            return Ok(held);
        };
        let inside = [
            list,
            &[Step::Index(row), Step::Field(inner.list.to_owned())],
        ]
        .concat();
        let levels = self.view_sorted(&inside, 0, MOST_INSIDE, "", &[], None)?;
        for level in &levels.rows {
            held.extend(
                (levels.columns.iter().zip(&level.cells)).map(|(c, cell)| Held {
                    column: c.key.clone(),
                    inside: Some(level.label.clone()),
                    text: cell.text.clone(),
                }),
            );
        }
        Ok(held)
    }

    /// The rows of `list` named `name` (case and outer spaces aside), row `but` left out: the first few, and how many. Each with its key
    /// or id as a new row's plan tells one ([`Session::new_row_plan`]).
    pub(super) fn named_so(
        &self,
        list: &[Step],
        name: &str,
        but: Option<usize>,
    ) -> (Vec<Sample>, usize) {
        let (Ok(rows), Ok(thing)) = (self.rows_of(list), self.thing(list)) else {
            return (Vec::new(), 0);
        };
        let wanted = name.to_lowercase();
        if wanted.is_empty() {
            return (Vec::new(), 0);
        }
        let so = rows.iter().enumerate().filter_map(|(row, t)| {
            let name = self.name_of(list, t)?;
            (Some(row) != but && name.trim().to_lowercase() == wanted).then_some((row, name))
        });
        let all: Vec<_> = so.collect();
        let keys = match thing {
            Thing::Item => self.scalars_of(list, "key").ok(),
            Thing::ServerMonster => self.scalars_of(list, "mobid").ok(),
            _ => None,
        };
        let first = u64::from(thing == Thing::Skill);
        let sample = |(row, name): &(usize, String)| Sample {
            row: *row,
            key: (keys.as_ref())
                .and_then(|k| k.get(*row).copied())
                .unwrap_or(*row as u64 + first),
            name: Some(name.clone()),
            special: None,
        };
        (all.iter().take(MOST_NAMED).map(sample).collect(), all.len())
    }
}
