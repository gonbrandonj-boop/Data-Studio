//! A copy of an item written over another row of its type, which keeps its own key. The official clients fill every
//! item type with 255 rows, the unused ones named "???007": there a new item has no free id to take, and an unused row
//! is the only place a copy can go. Which row is unused is the user's choice; nothing here guesses it.

use super::create::Thing;
use super::draft::FieldEdit;
use super::records::RecordTarget;
use super::{Result, Session, Span, Step, refuse};
use crate::tables::clipboard::{format_tsv, parse_tsv};

/// The columns that hold an item's name (`create.rs` `name_edits`; the twin follows, draft.rs).
const NAMES: [&str; 2] = ["name_text", "name"];

impl Session {
    /// [`Session::copy_over`], then the values of `edits` written into the copy: one undo step, or nothing. A value
    /// that is refused leaves the table as it was, counted as it was.
    pub fn copy_over_with(
        &mut self,
        list: &[Step],
        from: usize,
        to: usize,
        key: u64,
        name: &str,
        edits: &[FieldEdit],
    ) -> Result<()> {
        if edits.is_empty() {
            return self.copy_over(list, from, to, key, name);
        }
        self.require_editable()?;
        let then = self.steps_now(2);
        let row = [list, &[Step::Index(to)]].concat();
        let made =
            (self.copy_over(list, from, to, key, name)).and_then(|()| self.set_fields(&row, edits));
        match made {
            Ok(()) => self.join_since(&then),
            Err(why) => {
                self.back_to(then);
                return Err(why);
            }
        }
        Ok(())
    }

    /// Writes every value of the item at row `from` over the item at row `to`, whose key must be `key`, and names it
    /// `name`: one undo step, or nothing. Row `to` keeps what says which item it is (its type and id), so no number
    /// moves; it must be of the same type.
    pub fn copy_over(
        &mut self,
        list: &[Step],
        from: usize,
        to: usize,
        key: u64,
        name: &str,
    ) -> Result<()> {
        if self.thing(list)? != Thing::Item {
            return Err(refuse(
                "only an item is copied over another row: a new skill or monster goes at the end",
            ));
        }
        let keys = self.scalars_of(list, "key")?;
        let at = |row: usize| {
            let missing = || refuse(format!("row {row} is not in the list"));
            keys.get(row).copied().ok_or_else(missing)
        };
        let (source, target) = (at(from)?, at(to)?);
        if target != key {
            return Err(refuse(format!(
                "row {to} is item {}:{} now, not {}:{}: the list changed, nothing was written",
                target >> 8,
                target & 255,
                key >> 8,
                key & 255
            )));
        }
        if from == to {
            return Err(refuse("an item is not copied over itself"));
        }
        if source >> 8 != target >> 8 {
            return Err(refuse(format!(
                "a copy goes into a row of its own item type: the item copied is of type {}, and {}:{} is not",
                source >> 8,
                target >> 8,
                target & 255
            )));
        }
        // As a new row is named (`create.rs`): without the spaces around it.
        let name = name.trim();
        if name.is_empty() {
            return Err(refuse("give the copy a name"));
        }
        let one = |row| vec![Span { top: row, rows: 1 }];
        let text = self.copy_records(list, "", &[], None, &one(from))?;
        let mut lines = parse_tsv(&text);
        let [header, record] = lines.as_mut_slice() else {
            return Err(refuse("the item could not be read as one record"));
        };
        let mut named = false;
        for (column, value) in header.iter().zip(record.iter_mut()) {
            if NAMES.contains(&column.as_str()) {
                name.clone_into(value);
                named = true;
            }
        }
        if !named {
            return Err(refuse("this list has no column for an item's name"));
        }
        let over = RecordTarget::Over { spans: one(to) };
        self.paste_records(list, "", &[], None, &format_tsv(&lines), &over)?;
        Ok(())
    }
}
