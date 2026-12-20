//! A session's undo and redo steps in words, for a history that lists them: what each step changed and where, read
//! from the step itself (its paths), never kept beside it. A step that is a part of an action over several tables has
//! the action's name ([`super::group::StepGroup`]).

use serde::Serialize;

use super::{Edit, MAX_UNDO, Session};
use crate::tables::Step;

/// The steps a session holds, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StepsHeld {
    /// The steps Undo takes back, the newest first; no more than were asked for.
    pub undo: Vec<String>,
    /// The steps Redo makes again, the next first; no more than were asked for.
    pub redo: Vec<String>,
    /// How many of each there are.
    pub undo_count: usize,
    pub redo_count: usize,
    /// The most undo steps a table keeps: past it the oldest is let go, and Undo stops there.
    pub most: usize,
    /// How many steps were done at the last save, counted as `undo_count` counts; `None` when no Undo or Redo leads
    /// back to what was saved.
    pub saved_at: Option<usize>,
}

/// How many fields of one row a step names before it counts the rest.
const NAMED: usize = 4;

/// `path` in words, the innermost first: `x of row 3 of ladders`.
fn place(path: &[Step]) -> String {
    place_from(path, 0)
}

/// [`place`] for the part of a path that lies `under` steps deep: only the table's own list has rows, so an index
/// further in is an entry (`x of entry 1 of pts`).
fn place_from(path: &[Step], under: usize) -> String {
    let words: Vec<String> = (path.iter().enumerate().rev())
        .map(|(depth, step)| match step {
            Step::Field(name) => name.clone(),
            Step::Index(row) if depth + under == 1 => format!("row {row}"),
            Step::Index(at) => format!("entry {at}"),
        })
        .collect();
    match words.is_empty() {
        true => "the table".to_owned(),
        false => words.join(" of "),
    }
}

/// A list at `path` in words; the table itself when the path is empty.
fn list(path: &[Step]) -> String {
    place(path)
}

impl Edit {
    /// What the step changed, each edit of it with the path it changed; those that change no value of the table (a
    /// copied row's source, the file a save starts from, an action's tag) are left out.
    fn parts<'a>(&'a self, out: &mut Vec<(&'static str, &'a [Step], Option<usize>)>) {
        match self {
            Edit::Slot { path, new, .. } => {
                let verb = if new.is_some() { "Changed" } else { "Cleared" };
                out.push((verb, path, None));
            }
            Edit::Bytes { path, .. } | Edit::Str { path, .. } => out.push(("Changed", path, None)),
            Edit::Insert { path, index, .. } => out.push(("Added", path, Some(*index))),
            Edit::Remove { path, index, .. } => out.push(("Removed", path, Some(*index))),
            Edit::Group(edits) => edits.iter().for_each(|e| e.parts(out)),
            Edit::Source { .. } | Edit::Base { .. } | Edit::Tag(_) => {}
        }
    }

    /// The step in words.
    pub(super) fn words(&self) -> String {
        if let Some(group) = self.group() {
            return group.name.clone();
        }
        let mut parts = Vec::new();
        self.parts(&mut parts);
        let one = |(verb, path, index): &(&str, &[Step], Option<usize>)| match (*verb, index) {
            ("Added", Some(row)) => format!("Added row {row} to {}", list(path)),
            ("Removed", Some(row)) => format!("Removed row {row} of {}", list(path)),
            (verb, _) => format!("{verb} {}", place(path)),
        };
        let Some(first) = parts.first() else {
            return match self {
                Edit::Base { .. } => "Changed the file its save starts from".to_owned(),
                Edit::Source { .. } => "Changed where a copied row came from".to_owned(),
                _ => "A step that changed no value".to_owned(),
            };
        };
        if parts.len() == 1 {
            return one(first);
        }
        // Several values of one row: the row, with the fields by name.
        let row = first
            .1
            .get(..2)
            .filter(|row| matches!(row, [_, Step::Index(_)]));
        let of_row = |(verb, path, _): &(&str, &[Step], Option<usize>)| {
            *verb == "Changed" && path.len() > 2 && path.get(..2) == row
        };
        if row.is_some() && parts.iter().all(of_row) {
            let mut names: Vec<String> = Vec::new();
            for (_, path, _) in &parts {
                let name = place_from(&path[2..], 2);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            let more = names.len().saturating_sub(NAMED);
            names.truncate(NAMED);
            let rest = match more {
                0 => String::new(),
                more => format!(", and {more} more"),
            };
            return format!(
                "Changed {}: {}{rest}",
                place(row.unwrap_or_default()),
                names.join(", ")
            );
        }
        format!("{}, and {} more with it", one(first), parts.len() - 1)
    }
}

impl Session {
    /// What the next Undo takes back and the next Redo makes again, in words; `None` where there is no such step.
    pub fn next_steps(&self) -> (Option<String>, Option<String>) {
        let words = |steps: &[Edit]| steps.last().map(Edit::words);
        (words(&self.undo), words(&self.redo))
    }

    /// The undo and redo steps in words, at most `most` of each.
    pub fn steps_held(&self, most: usize) -> StepsHeld {
        let words = |steps: &[Edit]| -> Vec<String> {
            steps.iter().rev().take(most).map(Edit::words).collect()
        };
        StepsHeld {
            undo: words(&self.undo),
            redo: words(&self.redo),
            undo_count: self.undo.len(),
            redo_count: self.redo.len(),
            most: MAX_UNDO,
            saved_at: (!self.lost()).then_some(self.saved.at),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::super::RowsEdit;
    use super::*;
    use crate::tables::server_map::open;
    use crate::tables::session::FieldEdit;
    use crate::tables::text::CodePage;
    use crate::tables::{Path, Session};
    use crate::world::svmap;
    use crate::world::svmap::tests::sample;

    fn path(text: &str) -> Path {
        let step = |s: &str| {
            s.parse()
                .map_or_else(|_| Step::Field(s.to_owned()), Step::Index)
        };
        text.split('/').map(step).collect()
    }

    fn set(row: &str, fields: &[(&str, &str)]) -> RowsEdit {
        RowsEdit::Set {
            row: path(row),
            edits: (fields.iter())
                .map(|(field, text)| FieldEdit {
                    path: path(field),
                    text: (*text).to_owned(),
                })
                .collect(),
        }
    }

    fn opened() -> Session {
        Session::of(open(&svmap::write(&sample())).unwrap(), CodePage::default())
    }

    #[test]
    fn every_step_has_words_that_say_what_it_changed_and_where() {
        let mut s = opened();
        assert_eq!(
            s.steps_held(10),
            StepsHeld {
                undo: vec![],
                redo: vec![],
                undo_count: 0,
                redo_count: 0,
                most: MAX_UNDO,
                saved_at: Some(0)
            }
        );
        s.set(&path("ladders/0/x"), "6").unwrap();
        s.edit_rows(&[set("ladders/0", &[("x", "7"), ("z", "8")])])
            .unwrap();
        s.edit_rows(&[
            set("monster_areas/0", &[("x0", "2")]),
            set("ladders/0", &[("x", "9")]),
        ])
        .unwrap();
        let held = s.steps_held(10);
        assert_eq!(
            held.undo,
            vec![
                "Changed x0 of row 0 of monster_areas, and 1 more with it",
                "Changed row 0 of ladders: x, z",
                "Changed x of row 0 of ladders",
            ]
        );
        assert_eq!((held.undo_count, held.redo_count), (3, 0));

        // Undo moves a step to Redo's list, the next Redo first; a save is a depth among them.
        s.mark_saved();
        assert!(s.undo().unwrap() && s.undo().unwrap());
        let held = s.steps_held(10);
        assert_eq!(held.undo, vec!["Changed x of row 0 of ladders"]);
        assert_eq!(
            held.redo,
            vec![
                "Changed row 0 of ladders: x, z",
                "Changed x0 of row 0 of monster_areas, and 1 more with it",
            ]
        );
        assert_eq!(held.saved_at, Some(3), "saved with all three done");
        // No more than asked for are put in words; the counts say how many there are.
        let few = s.steps_held(1);
        assert_eq!((few.redo.len(), few.redo_count), (1, 2));
        // A new edit in place of the steps that led to the saved state: no step leads back to it.
        s.set(&path("ladders/0/x"), "1").unwrap();
        assert_eq!(s.steps_held(10).saved_at, None);
    }

    #[test]
    fn only_the_tables_own_list_has_rows_and_an_index_further_in_is_an_entry() {
        assert_eq!(place(&path("ladders/3/x")), "x of row 3 of ladders");
        assert_eq!(
            place(&path("npcs/3/pts/1/x")),
            "x of entry 1 of pts of row 3 of npcs"
        );
        // The part of a path under its row, as a step of several values of one row names each.
        assert_eq!(place_from(&path("pts/1/x"), 2), "x of entry 1 of pts");
        assert_eq!(place_from(&path("x"), 2), "x");
    }

    #[test]
    fn rows_added_and_removed_are_named_with_their_list() {
        let mut s = opened();
        let rows = s.remove_rows(&path("ladders"), &[0]).unwrap();
        assert_eq!(rows, 1);
        assert_eq!(s.steps_held(10).undo, vec!["Removed row 0 of ladders"]);
    }
}
