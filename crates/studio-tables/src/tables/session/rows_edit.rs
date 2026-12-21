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
                    self.take_back(steps);
                    (self.redo, self.saved, self.moved) = (redo, saved, moved);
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

    /// Takes the last `steps` undo steps back, last first, without keeping them to redo.
    fn take_back(&mut self, steps: usize) {
        for _ in 0..steps {
            let Some(edit) = self.undo.pop() else { break };
            self.count(edit.moves_rows());
            if let Err(why) = self.apply(&edit.inverse()) {
                tracing::error!("a gesture's part could not be taken back: {why}");
                self.mark_unsaved();
            }
        }
    }
}

#[cfg(test)]
#[path = "rows_edit_tests.rs"]
mod tests;
