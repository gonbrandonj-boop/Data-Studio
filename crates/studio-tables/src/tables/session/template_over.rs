//! A kept row ([`Template`]) written over an item of its type, which keeps its own key. The official clients fill
//! nearly every item type with 255 rows (`copy_over.rs`): there "Create new" has no free id for a template, and an
//! unused row is the only place its values can go. Which row is unused is the user's choice; nothing here guesses it.
//!
//! The values go the way a copy's do ([`Session::record_over`]): as one record over the row, so what says which item
//! the row is stays its own, the change is the row's fields in Review, and one Undo takes it back.

use super::clone_preview::ClonePreview;
use super::copy_over::still_item;
use super::create::Thing;
use super::draft::Restore;
use super::template::Template;
use super::{Edit, Element, Result, Session, Span, Step, refuse};
use crate::fb::Table;

impl Session {
    /// Writes every value of `template` over the item at row `to`, whose key must be `key`, and names it `name`: one
    /// undo step, or nothing. The template must be of this table and of the row's item type (or the type that one
    /// behaves as), as for a new row ([`Session::kept_row`]). `older`: see [`Session::template_table`].
    pub fn template_over(
        &mut self,
        list: &[Step],
        (template, older): (&Template, bool),
        to: usize,
        key: u64,
        name: &str,
    ) -> Result<()> {
        self.require_editable()?;
        if self.thing(list)? != Thing::Item {
            return Err(refuse(
                "only an item's template is written over a row: a new skill or monster goes at the end",
            ));
        }
        let keys = self.scalars_of(list, "key")?;
        let now = (keys.get(to)).ok_or_else(|| refuse(format!("row {to} is not in the list")))?;
        still_item(to, *now, key)?;
        let kept = self.kept_row(list, key >> 8, template, older)?;
        let (text, record) = self.kept_record(list, kept, key)?;
        self.record_over(list, (&text, record.as_deref()), to, name, "give it a name")
    }

    /// What [`Session::template_over`] would make of row `to`: every value of the row that would change, before and
    /// after. Nothing is changed, and the table counts as it did.
    pub fn template_over_preview(
        &mut self,
        list: &[Step],
        template: (&Template, bool),
        (to, key): (usize, u64),
        name: &str,
    ) -> Result<ClonePreview> {
        self.require_editable()?;
        let was = self.held(list, to)?;
        // The row written over is not another row of this name: it becomes the new item.
        let (same_name, named_so) = self.named_so(list, name.trim(), Some(to));
        // Two steps at most before they are joined: the columns, then the record's bytes (`record_over`).
        let then = self.steps_now(2);
        let made =
            (self.template_over(list, template, to, key, name)).and_then(|()| self.held(list, to));
        self.back_to(then);
        let (changes, copied) = super::clone_preview::told(was, made?)?;
        Ok(ClonePreview {
            id: key,
            at: to,
            copied,
            replaced: Some(changes.len()),
            changes,
            same_name,
            named_so,
        })
    }

    /// The kept row as one record, as the table shows its values, and the bytes of its own record: it is put at the
    /// end of the list as an item of `key`'s type, read, and taken out again however that ends (as a copy is looked
    /// at, `clone_preview.rs`). No undo step, no revision.
    fn kept_record(
        &mut self,
        list: &[Step],
        mut kept: Table,
        key: u64,
    ) -> Result<(String, Option<Vec<u8>>)> {
        let at = self.rows_of(list)?.len();
        // Its own number is never written (`record_over`): the type is what names its columns' values.
        let typed = key & !0xFF;
        self.set_table_scalar(&mut kept, "key", typed)?;
        self.set_item_ids(&mut kept, typed)?;
        let insert = Edit::Insert {
            path: list.to_vec(),
            index: at,
            element: Element::Table(kept),
        };
        self.apply(&insert)?;
        let draft = Restore {
            undo: insert.inverse(),
            session: self,
        };
        let one = [Span { top: at, rows: 1 }];
        let text = draft.session.copy_records(list, "", &[], None, &one)?;
        Ok((text, draft.session.item_record(list, at)))
    }
}
