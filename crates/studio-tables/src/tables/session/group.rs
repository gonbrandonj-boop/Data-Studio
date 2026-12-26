//! One action over several tables or files: its step in each table carries the action's [`StepGroup`], so whoever steps
//! one table knows what goes with it. The tag is part of the step: it goes where the step goes, and is gone with it.

use std::any::Any;
use std::sync::Arc;

use serde::Serialize;

use super::{Edit, Session};

/// The action a step is a part of.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepGroup {
    pub id: u64,
    /// What the action is called.
    pub name: String,
    /// Every table it changed.
    pub tables: Vec<GroupTable>,
    /// The archives whose files it changed besides.
    pub archives: Vec<u64>,
    /// What it did to files, for who steps the group; gone with the last step that holds it.
    #[serde(skip)]
    pub files: Option<Arc<dyn Any + Send + Sync>>,
    /// What the tables' journals were told of it: a journal started again says the same of this step.
    #[serde(skip)]
    pub marks: Marks,
}

/// What the journals of an action's tables were told of it ([`Session::tell_part`], [`Session::tell_whole`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Marks {
    /// Nothing: after a stop its step in a table is a step of that table alone.
    #[default]
    None,
    /// Each table's journal holds the marks around its part. `StepGroup::id` is then the action's number in them.
    Parts,
    /// And each was told that every table has its part.
    Whole,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupTable {
    pub id: u64,
    pub title: String,
}

impl GroupTable {
    /// The id of a table of an action whose own part is not there to step: after a stop, a table whose kept steps
    /// were not brought back yet. No open table has it.
    pub const NOT_BACK: u64 = u64::MAX;
}

impl Edit {
    pub(super) fn group(&self) -> Option<&StepGroup> {
        match self {
            Edit::Tag(group) => Some(group),
            Edit::Group(edits) => match edits.first() {
                Some(Edit::Tag(group)) => Some(group),
                _ => None,
            },
            _ => None,
        }
    }
}

impl Session {
    /// Makes the last undo step a part of `group`. `false`: there is no step, or it is a part of another action.
    pub fn tie(&mut self, group: StepGroup) -> bool {
        if self.undo_group().is_some() {
            return false;
        }
        let Some(step) = self.undo.pop() else {
            return false;
        };
        self.undo.push(Edit::Group(vec![Edit::Tag(group), step]));
        true
    }

    /// Makes the next Undo, or Redo, a step of this table alone. `false`: it is a part of no action.
    pub fn untie(&mut self, redo: bool) -> bool {
        let steps = if redo { &mut self.redo } else { &mut self.undo };
        match steps.last_mut() {
            Some(Edit::Group(edits)) if matches!(edits.first(), Some(Edit::Tag(_))) => {
                edits.remove(0);
                true
            }
            _ => false,
        }
    }

    /// The action the next Undo takes back a part of.
    pub fn undo_group(&self) -> Option<&StepGroup> {
        self.undo.last().and_then(Edit::group)
    }

    /// The action the next Redo does a part of again.
    pub fn redo_group(&self) -> Option<&StepGroup> {
        self.redo.last().and_then(Edit::group)
    }

    /// Gives the step of the action `group.id`, wherever it is in Undo or Redo, the action as `group` says it now
    /// (its tables, once another of them has its part back). `false`: no step here is a part of it.
    pub fn retie(&mut self, group: &StepGroup) -> bool {
        let mut done = false;
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            if let Edit::Group(edits) = step
                && let Some(Edit::Tag(held)) = edits.first_mut()
                && held.id == group.id
            {
                let marks = held.marks.max(group.marks);
                *held = StepGroup {
                    marks,
                    ..group.clone()
                };
                done = true;
            }
        }
        done
    }

    /// Notes on the step of the action `id` that its journals were told the action is whole.
    pub fn mark_whole(&mut self, id: u64) {
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            if let Edit::Group(edits) = step
                && let Some(Edit::Tag(held)) = edits.first_mut()
                && held.id == id
                && held.marks == Marks::Parts
            {
                held.marks = Marks::Whole;
            }
        }
    }

    /// Makes the step of the action `id`, wherever it is in Undo or Redo, a step of this table alone. `false`: no
    /// step here is a part of it.
    pub fn untie_group(&mut self, id: u64) -> bool {
        let mut done = false;
        for step in self.undo.iter_mut().chain(&mut self.redo) {
            if let Edit::Group(edits) = step
                && matches!(edits.first(), Some(Edit::Tag(held)) if held.id == id)
            {
                edits.remove(0);
                done = true;
            }
        }
        done
    }

    /// Whether the step of the action `id` is among the Redo steps (`Some(true)`) or the Undo steps; `None`: no
    /// step here is a part of it.
    pub fn group_undone(&self, id: u64) -> Option<bool> {
        let holds = |steps: &[Edit]| steps.iter().any(|s| s.group().is_some_and(|g| g.id == id));
        match (holds(&self.undo), holds(&self.redo)) {
            (true, _) => Some(false),
            (false, true) => Some(true),
            (false, false) => None,
        }
    }

    /// Whether this table's step of the action `id` is in what is saved: among the Undo steps the saved state is
    /// past. The table's file then holds its part, whatever its journal holds.
    pub fn group_saved(&self, id: u64) -> bool {
        let saved = self.saved.at.min(self.undo.len());
        let is_it = |step: &Edit| step.group().is_some_and(|g| g.id == id);
        !self.lost() && self.undo[..saved].iter().any(is_it)
    }

    /// Whether a step of action `id` is anywhere in Undo or Redo.
    pub fn holds_group(&self, id: u64) -> bool {
        let mut steps = self.undo.iter().chain(&self.redo);
        steps.any(|step| step.group().is_some_and(|g| g.id == id))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::create_tests::{item_file, open};
    use super::super::{MAX_UNDO, Step};
    use super::*;

    fn set(s: &mut Session, level: usize) {
        let list = [Step::Field("items".to_owned())];
        let op = format!("={level}");
        assert_eq!(s.batch(&list, &[0], "required_level", &op).unwrap(), 1);
    }

    fn group(id: u64) -> StepGroup {
        StepGroup {
            id,
            name: "Batch edit".to_owned(),
            tables: Vec::new(),
            archives: Vec::new(),
            files: None,
            marks: Marks::None,
        }
    }

    #[test]
    fn a_step_past_the_limit_takes_its_tag_and_files_with_it() {
        let (mut s, _, _) = open("Item.SData", &item_file());
        let files: Arc<dyn Any + Send + Sync> = Arc::new(5u8);
        set(&mut s, 41);
        s.tie(StepGroup {
            files: Some(files.clone()),
            ..group(7)
        });
        s.mark_saved();
        assert_eq!(Arc::strong_count(&files), 2);
        for step in 0..MAX_UNDO {
            set(&mut s, 42 + step % 2);
        }
        assert!(!s.holds_group(7));
        assert_eq!(Arc::strong_count(&files), 1);
    }

    /// A table's part of an action is in its file once a save is past its step, and only then: not before the
    /// save, not when the step is undone to before it, not for another action.
    #[test]
    fn a_part_is_in_the_file_once_a_save_is_past_its_step() {
        let (mut s, _, _) = open("Item.SData", &item_file());
        set(&mut s, 41);
        s.tie(group(7));
        assert!(!s.group_saved(7), "not saved yet");
        s.mark_saved();
        assert!(s.group_saved(7) && !s.group_saved(8));
        set(&mut s, 42);
        assert!(
            s.group_saved(7),
            "an edit after the save changes nothing of it"
        );
        s.undo().unwrap();
        s.undo().unwrap();
        assert!(!s.group_saved(7), "undone: the table is before it again");
    }
}
