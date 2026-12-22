//! Several rows changed by one gesture, as one undo step: values set, rows added at the end, rows taken out. Each part
//! goes through the session's own edit, with its own checks; the steps it makes are then joined into one. A part that is
//! refused takes the parts before it back, so the table is as it was.

use serde::Deserialize;

use super::super::path::{At, Step, resolve_container};
use super::draft::FieldEdit;
use super::{Edit, Path, Result, Session, refuse};

/// One part of a gesture.
#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RowsEdit {
    /// The values of `edits` written into the row at `row`.
    Set { row: Path, edits: Vec<FieldEdit> },
    /// A new row after the last of `list`: a copy of row `duplicate`, or an empty one, with the values of `edits`.
    Add {
        list: Path,
        duplicate: Option<usize>,
        edits: Vec<FieldEdit>,
    },
    /// Rows of `list` taken out.
    Remove { list: Path, rows: Vec<usize> },
}

/// A table's undo and redo steps at one moment ([`Session::steps_now`]).
pub struct StepsNow {
    undo: usize,
    fallen: u64,
    /// The undo steps themselves, kept only where the list is so full that the steps to come would push its oldest
    /// ones off.
    kept: Option<Vec<Edit>>,
    redo: Vec<Edit>,
    saved: super::Saved,
    moved: (u64, Vec<(u64, u64)>),
    counted: (u64, u64),
    note: Option<String>,
}

impl Session {
    /// How many rows the list at `list` has.
    fn rows_in(&self, list: &[Step]) -> Result<usize> {
        match resolve_container(&self.doc.schema, &self.doc.root, list)? {
            At::Vector(v) => Ok(v.len(self.vector_struct_size(v))),
            _ => Err(refuse("not a list")),
        }
    }

    /// Makes every part of `parts`, in order, as one undo step, or none of them. The rows that `Add` parts got, in order.
    pub fn edit_rows(&mut self, parts: &[RowsEdit]) -> Result<Vec<usize>> {
        self.require_editable()?;
        // A gesture that is refused, or changes nothing, leaves the redo steps, the saved state and the NPCs last moved
        // as they were: each part's edit drops or changes them, so they are kept aside and put back.
        let redo = std::mem::take(&mut self.redo);
        let (saved, moved) = (self.saved.clone(), self.moved.clone());
        let (mut added, mut steps) = (Vec::new(), 0);
        for part in parts {
            let before = self.revision;
            let made = match part {
                RowsEdit::Set { row, edits } => self.set_fields(row, edits),
                RowsEdit::Add {
                    list,
                    duplicate,
                    edits,
                } => self
                    // At the end, also for a copy: without a place the session puts one under the row it copies
                    // (the table's "Duplicate row"), and every row after it would be another row to the gesture.
                    .rows_in(list)
                    .and_then(|end| self.insert_with(list, Some(end), *duplicate, edits))
                    .map(|at| added.push(at)),
                RowsEdit::Remove { list, rows } => self.remove_rows(list, rows).map(drop),
            };
            match made {
                // Each edit recorded counts one revision; a part with nothing to change records none.
                Ok(()) if self.revision > before => steps += 1,
                Ok(()) => {}
                Err(why) => {
                    let clean = self.take_back(steps);
                    (self.redo, self.saved, self.moved) = (redo, saved, moved);
                    if !clean {
                        // A part is still in the table: an unsaved change, whatever was saved before.
                        self.mark_unsaved();
                    }
                    return Err(why);
                }
            }
        }
        if steps == 0 {
            self.redo = redo;
        }
        if steps > 1 {
            let joined = self.undo.split_off(self.undo.len().saturating_sub(steps));
            self.undo.push(Edit::Group(joined));
        }
        Ok(added)
    }

    /// The table's steps as they stand, for [`Session::back_to`]: an action over several tables keeps one of each table
    /// before it changes the first. `most`: how many steps the action may record before it is done or taken back.
    pub fn steps_now(&self, most: usize) -> StepsNow {
        StepsNow {
            undo: self.undo.len(),
            fallen: self.fallen,
            kept: (self.undo.len() + most > super::MAX_UNDO).then(|| self.undo.clone()),
            redo: self.redo.clone(),
            saved: self.saved.clone(),
            moved: self.moved.clone(),
            counted: (self.revision, self.shape),
            note: self.note.clone(),
        }
    }

    /// How many undo steps were recorded since `then`, those that pushed older ones off a full list included.
    fn steps_since(&self, then: &StepsNow) -> usize {
        let fell = usize::try_from(self.fallen - then.fallen).unwrap_or(usize::MAX);
        (self.undo.len().saturating_add(fell)).saturating_sub(then.undo)
    }

    /// Takes back every step made since `then` ([`Session::steps_now`]) for good: the table is as it was before an
    /// action that was refused, or only shown. For steps made and taken back within one hold of the table, which
    /// nothing read in between: the table also counts as it did (its revision, and the revision its rows last moved
    /// at), so what the page read before is still good; what a view kept meanwhile is dropped. The redo steps, the
    /// saved state, the NPCs last moved and the last paste's note are as they were.
    pub fn back_to(&mut self, then: StepsNow) {
        let fell = self.fallen != then.fallen;
        let clean = self.take_back(self.steps_since(&then));
        (self.redo, self.saved, self.moved) = (then.redo, then.saved, then.moved);
        self.note = then.note;
        self.views = super::ViewCache::default();
        match then.kept {
            Some(kept) => (self.undo, self.fallen) = (kept, then.fallen),
            // More steps were made than `steps_now` was told: the oldest undo steps are gone, and with them the way
            // back to what was saved. Said as unsaved, never as a table that looks saved.
            None if fell => self.mark_unsaved(),
            None => {}
        }
        if clean {
            (self.revision, self.shape) = then.counted;
        } else {
            // A step is still in the table: a change, counted, and unsaved whatever was saved before.
            self.mark_unsaved();
        }
    }

    /// Joins the steps made since `then` into one undo step.
    pub(super) fn join_since(&mut self, then: &StepsNow) {
        let steps = self.steps_since(then).min(self.undo.len());
        if steps > 1 {
            let joined = self.undo.split_off(self.undo.len() - steps);
            self.undo.push(Edit::Group(joined));
        }
    }

    /// Takes the last `steps` undo steps back, last first, without keeping them to redo. False: one could not be
    /// taken back and is still in the table, which is marked unsaved; a caller that puts the saved state back marks
    /// it again.
    fn take_back(&mut self, steps: usize) -> bool {
        let mut clean = true;
        for _ in 0..steps {
            let Some(edit) = self.undo.pop() else { break };
            self.count(edit.moves_rows());
            if let Err(why) = self.apply(&edit.inverse()) {
                tracing::error!("a gesture's part could not be taken back: {why}");
                self.mark_unsaved();
                clean = false;
            }
        }
        clean
    }
}

#[cfg(test)]
#[path = "rows_edit_tests.rs"]
mod tests;
