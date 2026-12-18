//! The record editor's draft: typed values of one row, read as if they were written, then written together.

use serde::Deserialize;

use super::{Edit, Path, Result, Session, Step, refuse};
use crate::tables::characters::bad_name;

/// A typed value of a row: its path from the row (a field, or one number of a list in it) and its text.
#[derive(Debug, Clone, Deserialize)]
pub struct FieldEdit {
    pub path: Path,
    pub text: String,
}

/// Puts the document back when the read of a draft ends, however it ends.
pub(super) struct Restore<'a> {
    pub(super) session: &'a mut Session,
    pub(super) undo: Edit,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        // Every step was applied to this same document, so its inverse applies too. Should it not, the draft is in the
        // table: an unsaved change, never a table that looks untouched.
        if let Err(why) = self.session.apply(&self.undo) {
            tracing::error!("a draft could not be taken back, its values stay in the table: {why}");
            self.session.revision += 1;
            self.session.mark_unsaved();
        }
    }
}

impl Session {
    /// Writes every edit of the row at `row` as one undo step, or none of them. The fields that identify the row and a
    /// value given twice are refused.
    pub fn set_fields(&mut self, row: &[Step], edits: &[FieldEdit]) -> Result<()> {
        self.require_editable()?;
        let mut group = Vec::with_capacity(edits.len());
        for at in 0..edits.len() {
            group.push(self.draft_edit(row, edits, at)?);
        }
        if group.is_empty() {
            return Ok(());
        }
        self.commit(Edit::Group(group))
    }

    /// What `read` sees with the edits in the document, which is as before afterwards: no undo step, no revision. An
    /// edit [`Session::set_fields`] would refuse is left out and returned with its place in `edits` and the reason.
    pub fn with_draft<T>(
        &mut self,
        row: &[Step],
        edits: &[FieldEdit],
        read: impl FnOnce(&Session) -> T,
    ) -> (T, Vec<(usize, String)>) {
        let (mut group, mut problems) = (Vec::new(), Vec::new());
        for at in 0..edits.len() {
            match self.draft_edit(row, edits, at) {
                Ok(edit) => group.push(edit),
                Err(e) => problems.push((at, e.to_string())),
            }
        }
        let mut undo = Vec::with_capacity(group.len());
        for edit in group {
            match self.apply(&edit) {
                Ok(()) => undo.push(edit),
                Err(e) => problems.push((usize::MAX, e.to_string())),
            }
        }
        let draft = Restore {
            undo: Edit::Group(undo).inverse(),
            session: self,
        };
        (read(draft.session), problems)
    }

    /// Adds the file name `text` as the last row of a character table's `meshes` or `textures`, in one undo step, and
    /// returns its row.
    pub fn add_file_name(&mut self, list: &str, text: &str) -> Result<usize> {
        if !matches!(list, "meshes" | "textures") || text.is_empty() {
            return Err(refuse("that is not a file name of this table"));
        }
        if let Some(why) = bad_name(text.as_bytes()) {
            return Err(refuse(format!("\"{text}\" {why}")));
        }
        let list = [Step::Field(list.to_owned())];
        let (at, insert) = self.insert_edit(&list, None, None, None)?;
        self.insert_then(at, insert, |s| {
            let name = [Step::Index(at), Step::Field("bytes".to_owned())];
            s.edit_for(&[&list[..], &name].concat(), text)
        })
    }

    /// [`Session::insert_row`] with the values of `edits` in the new row, as [`Session::set_fields`] writes them: one undo
    /// step, or nothing.
    pub fn insert_with(
        &mut self,
        list: &[Step],
        index: Option<usize>,
        duplicate: Option<usize>,
        edits: &[FieldEdit],
    ) -> Result<usize> {
        let (at, insert) = self.insert_edit(list, index, duplicate, None)?;
        self.keep_keys(&insert)?;
        let row = [list, &[Step::Index(at)]].concat();
        self.insert_then(at, insert, |s| {
            let group = (0..edits.len()).map(|i| s.draft_edit(&row, edits, i));
            Ok(Edit::Group(group.collect::<Result<_>>()?))
        })
    }

    /// A new row at the end of `list` with `edits` set as the table sets typed values ([`Session::set`]), its identity
    /// fields too (a weapon skin's skin and type): one undo step, or nothing.
    pub fn insert_set(&mut self, list: &[Step], edits: &[FieldEdit]) -> Result<usize> {
        let (at, insert) = self.insert_edit(list, None, None, None)?;
        self.keep_keys(&insert)?;
        let row = [list, &[Step::Index(at)]].concat();
        self.insert_then(at, insert, |s| {
            let group = edits
                .iter()
                .map(|e| s.edit_for(&[&row[..], &e.path].concat(), &e.text));
            Ok(Edit::Group(group.collect::<Result<_>>()?))
        })
    }

    /// A new row (not a copy) at `index` with the values of `edits`, as [`Session::insert_with`] adds one; `like`: the key
    /// of a row whose kind it is (an item's type, an NPC's group), else the kind of the row before it.
    pub fn insert_like(
        &mut self,
        list: &[Step],
        index: Option<usize>,
        like: Option<u64>,
        edits: &[FieldEdit],
    ) -> Result<usize> {
        let (at, insert) = self.insert_edit(list, index, None, like)?;
        self.keep_keys(&insert)?;
        let row = [list, &[Step::Index(at)]].concat();
        self.insert_then(at, insert, |s| {
            let group = (0..edits.len()).map(|i| s.draft_edit(&row, edits, i));
            Ok(Edit::Group(group.collect::<Result<_>>()?))
        })
    }

    /// Applies `insert`, which adds row `at`, and what `then` makes of the document with it: one undo step, or nothing.
    pub(super) fn insert_then(
        &mut self,
        at: usize,
        insert: Edit,
        then: impl FnOnce(&Self) -> Result<Edit>,
    ) -> Result<usize> {
        self.apply(&insert)?;
        let set = then(self).and_then(|set| self.keep_numbers(set));
        match set.and_then(|set| self.apply(&set).map(|()| set)) {
            Ok(set) => self.record(Edit::Group(vec![insert, set])).map(|()| at),
            Err(e) => {
                self.revision += 1;
                self.apply(&insert.inverse())?;
                Err(e)
            }
        }
    }

    pub(super) fn draft_edit(&self, row: &[Step], edits: &[FieldEdit], at: usize) -> Result<Edit> {
        let edit = &edits[at];
        if edit.path.is_empty() {
            return Err(refuse("that is the row itself"));
        }
        let full = [row, edit.path.as_slice()].concat();
        // The row's own identity fields, and those of a row of a list inside it (a skill's levels).
        for at in row.len()..full.len() {
            if let (Some(Step::Index(_)), Step::Field(f)) = (full[..at].last(), &full[at])
                && self.protected_fields(&full[..at - 1]).contains(&f.as_str())
                && !self.one_number(&full[..at - 1]).contains(&f.as_str())
            {
                return Err(refuse(format!(
                    "{f} identifies the row: it is changed in the table, not here"
                )));
            }
        }
        if edits[..at]
            .iter()
            .any(|e| e.path.starts_with(&edit.path) || edit.path.starts_with(&e.path))
        {
            return Err(refuse("a value is given twice"));
        }
        // Two columns of an item that say the same follow each other, unless both were typed.
        let twin = match edit.path.as_slice() {
            [Step::Field(f)] => crate::tables::item_record::twin(f),
            _ => None,
        };
        let is_twin = |e: &FieldEdit| matches!(e.path.as_slice(), [Step::Field(f)] if Some(f.as_str()) == twin);
        if twin.is_none() || edits.iter().any(is_twin) {
            self.edit_for(&full, &edit.text)
        } else {
            self.edit_alone(&full, &edit.text)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::create_tests::{item_file, open};
    use super::*;

    /// A draft that cannot be taken back leaves its values in the table: that is a change, and the views read again.
    #[test]
    fn a_draft_that_cannot_be_taken_back_is_an_unsaved_change() {
        let (mut s, ..) = open("Item.SData", &item_file());
        let revision = s.revision();
        let undo = Edit::Bytes {
            path: vec![Step::Field("nothing".to_owned())],
            old: vec![1],
            new: vec![1],
        };
        drop(Restore {
            undo,
            session: &mut s,
        });
        assert!(s.dirty());
        assert_ne!(s.revision(), revision);
    }
}
