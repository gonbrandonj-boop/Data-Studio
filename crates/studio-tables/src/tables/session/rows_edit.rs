//! Several rows changed by one gesture, as one undo step: values set, rows added at the end, rows taken out. Each part
//! goes through the session's own edit, with its own checks; the steps it makes are then joined into one. A part that is
//! refused takes the parts before it back, so the table is as it was.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::Deserialize;

use crate::error::FormatError;

use super::super::path::{At, Step, resolve_container};
use super::draft::FieldEdit;
use super::{
    Edit, Path, RECORD_BROKE, RECORD_STEP, RECORD_UNSAVED, Result, Session, StepSink, refuse,
};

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

/// What a gesture's parts tell while they are made, in the journal's place ([`Session::edit_rows`]): their steps are
/// not the journal's, which hears of the one step they are joined into. Kept: whether a part said that it failed
/// part way ([`BROKE`]), or that the saved state is gone ([`UNSAVED`]), which is true of the table whatever becomes
/// of the gesture: the journal is told so afterwards.
#[derive(Debug)]
struct Parts(Arc<AtomicU8>);

const BROKE: u8 = 1;
const UNSAVED: u8 = 2;

impl StepSink for Parts {
    fn keep(&mut self, record: Vec<u8>) {
        let said = match record.first() {
            Some(&RECORD_BROKE) => BROKE,
            Some(&RECORD_UNSAVED) => UNSAVED,
            _ => return,
        };
        self.0.fetch_or(said, Ordering::Relaxed);
    }
}

/// The journal out of the table while a gesture's parts are made, and back in it however their making ends: a part
/// that panics must not leave the table telling its steps to no one.
struct Quiet<'a> {
    session: &'a mut Session,
    sink: Option<Box<dyn StepSink>>,
}

impl Drop for Quiet<'_> {
    fn drop(&mut self) {
        self.session.journal = self.sink.take();
    }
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
        // A gesture that is refused, or whose parts record no step, leaves the undo and redo steps, the saved state
        // and the NPCs last moved as they were: each part's edit drops or changes them, so they are kept aside and
        // put back. (A part records a step as the same edit made alone does: also one that writes a value the row
        // holds already.)
        // A gesture can have more parts than the undo list has places ("Balance by level" over a whole item table), so
        // each part's step is taken off the list as it is made and held here: none of them pushes an older step off,
        // or falls off itself, and the list grows by the one step they are joined into. The journal hears of that one
        // step, once every part is made: a gesture that is refused is in no journal, and one brought back after a
        // stop is one step again.
        let then = self.steps_now(1);
        let said = Arc::new(AtomicU8::new(0));
        let sink = self.journal.replace(Box::new(Parts(Arc::clone(&said))));
        let (mut added, mut held) = (Vec::new(), Vec::new());
        let refused = {
            let quiet = Quiet {
                session: &mut *self,
                sink,
            };
            quiet.session.make_parts(parts, &mut added, &mut held)
        };
        let said = said.load(Ordering::Relaxed);
        if refused.is_some() || held.is_empty() {
            let clean = self.unmake(held) && said == 0;
            self.back_to(then);
            if !clean {
                // A part is still in the table, or may be (one failed part way): a change, counted, in no step, and
                // unsaved whatever was saved before.
                self.count(true);
                self.tell(RECORD_BROKE, None);
                self.mark_unsaved();
            }
            return refused.map_or(Ok(added), Err);
        }
        // What a part that was made said of the table besides its step is as true with the journal listening.
        if said & BROKE != 0 {
            self.tell(RECORD_BROKE, None);
        }
        if said & UNSAVED != 0 {
            self.tell(RECORD_UNSAVED, None);
        }
        let step = match held.len() {
            1 => held.remove(0),
            _ => Edit::Group(held),
        };
        self.tell(RECORD_STEP, Some(&step));
        self.undo.push(step);
        Ok(added)
    }

    /// Makes `parts` in order until one is refused ([`Session::edit_rows`]): the step of each is taken off the undo
    /// list into `held`, the rows that `Add` parts got go to `added`. The refusal, if any.
    fn make_parts(
        &mut self,
        parts: &[RowsEdit],
        added: &mut Vec<usize>,
        held: &mut Vec<Edit>,
    ) -> Option<FormatError> {
        for part in parts {
            let (depth, fallen) = (self.undo.len(), self.fallen);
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
            if let Err(why) = made {
                return Some(why);
            }
            // What the part recorded, counted with the older step its first one may have pushed off a full list.
            let fell = usize::try_from(self.fallen - fallen).unwrap_or(usize::MAX);
            let recorded = (self.undo.len().saturating_add(fell)).saturating_sub(depth);
            let from = self.undo.len().saturating_sub(recorded);
            held.extend(self.undo.drain(from..));
        }
        None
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
        let from = self.undo.len().saturating_sub(steps);
        let last = self.undo.split_off(from);
        self.unmake(last)
    }

    /// Takes `edits` back, last first: steps that were made and are in no list any more. False as
    /// [`Session::take_back`].
    fn unmake(&mut self, edits: Vec<Edit>) -> bool {
        let mut clean = true;
        for edit in edits.into_iter().rev() {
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
