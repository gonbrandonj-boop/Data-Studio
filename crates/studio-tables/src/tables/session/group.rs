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
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupTable {
    pub id: u64,
    pub title: String,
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
}
