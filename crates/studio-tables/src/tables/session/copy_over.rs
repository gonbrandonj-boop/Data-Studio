//! A copy of an item written over another row of its type, which keeps its own key. The official clients fill every
//! item type with 255 rows, the unused ones named "???007": there a new item has no free id to take, and an unused row
//! is the only place a copy can go. Which row is unused is the user's choice; nothing here guesses it.

use super::create::Thing;
use super::draft::FieldEdit;
use super::records::RecordTarget;
use super::{At, Edit, Result, Session, Span, Step, Vector, refuse, resolve_container};
use crate::tables::clipboard::{format_tsv, parse_tsv};
use crate::tables::item_record;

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
        let then = self.steps_now(3);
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
        still_item(to, target, key)?;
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
        let one = vec![Span { top: from, rows: 1 }];
        let text = self.copy_records(list, "", &[], None, &one)?;
        let record = self.item_record(list, from);
        self.record_over(
            list,
            (&text, record.as_deref()),
            to,
            name,
            "give the copy a name",
        )
    }

    /// Writes the one record of `text` (a header line and its values, as [`Session::copy_records`] gives them) over
    /// the item at row `to`, named `name`, and then the bytes of `bytes` (the copied item's own record) that no column
    /// holds: one undo step, or nothing. What says which item the row is stays its own (`paste_records` skips those
    /// columns, and the record's type and id bytes are the row's). `unnamed`: the refusal of an empty name.
    pub(super) fn record_over(
        &mut self,
        list: &[Step],
        (text, bytes): (&str, Option<&[u8]>),
        to: usize,
        name: &str,
        unnamed: &str,
    ) -> Result<()> {
        // As a new row is named (`create.rs`): without the spaces around it.
        let name = name.trim();
        if name.is_empty() {
            return Err(refuse(unnamed));
        }
        let mut lines = parse_tsv(text);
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
        let over = RecordTarget::Over {
            spans: vec![Span { top: to, rows: 1 }],
        };
        let then = self.steps_now(2);
        self.paste_records(list, "", &[], None, &format_tsv(&lines), &over)?;
        if let Err(why) = self.record_bytes_over(list, bytes, to) {
            self.back_to(then);
            return Err(why);
        }
        self.join_since(&then);
        Ok(())
    }

    /// The bytes of the record of the item at `row` of `list`; none where the rows have no such record.
    pub(super) fn item_record(&self, list: &[Step], row: usize) -> Option<Vec<u8>> {
        let at = [
            list,
            &[
                Step::Index(row),
                Step::Field(item_record::RECORD.to_owned()),
            ],
        ]
        .concat();
        match resolve_container(self.schema(), &self.doc.root, &at) {
            Ok(At::Vector(Vector::Scalars { bytes, .. })) => Some(bytes.clone()),
            _ => None,
        }
    }

    /// Makes the record of the item at row `to` the copied item's (`record`), byte for byte, but for the bytes that
    /// say which item the row is ([`item_record::ids`]), which stay as the row has them. The columns were written first, so what differs still is what no column holds: a
    /// mount's speed, seat and size, a wing's flag (the record editor's values). Nothing where either has no record,
    /// or the two are not of one length.
    fn record_bytes_over(&mut self, list: &[Step], record: Option<&[u8]>, to: usize) -> Result<()> {
        let (Some(record), Some(now)) = (record, self.item_record(list, to)) else {
            return Ok(());
        };
        if record.len() != now.len() {
            return Ok(());
        }
        let mut wanted = record.to_vec();
        // Where the record repeats the type and the id, the row keeps the bytes it has.
        for (at, _) in item_record::ids(0, 0) {
            if let (Some(b), Some(own)) = (wanted.get_mut(at), now.get(at)) {
                *b = *own;
            }
        }
        if wanted == now {
            return Ok(());
        }
        let path = [
            list,
            &[
                Step::Index(to),
                Step::Field(item_record::RECORD.to_owned()),
                Step::Index(0),
            ],
        ]
        .concat();
        self.commit(Edit::Bytes {
            path,
            old: now,
            new: wanted,
        })
    }
}

/// Refuses when row `to` is not the item the user was shown (`key`): the list changed since.
pub(super) fn still_item(to: usize, now: u64, key: u64) -> Result<()> {
    if now == key {
        return Ok(());
    }
    Err(refuse(format!(
        "row {to} is item {}:{} now, not {}:{}: the list changed, nothing was written",
        now >> 8,
        now & 255,
        key >> 8,
        key & 255
    )))
}
