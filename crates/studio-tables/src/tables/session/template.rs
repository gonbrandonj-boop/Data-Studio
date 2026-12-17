//! A row kept as a template for new rows ("Create new Item / Skill / Monster"): its values without its key or id, as bytes
//! the app keeps between sessions.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use super::create::Thing;
use super::{Result, Session, Step, refuse, strip_origins};
use crate::fb::{Limits, Table, Value, Vector, decode_root, encode_root};

/// A kept row. `of` names the table it fits ([`Session::template_table`]); `kind` is an item's type (0 for others).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub of: String,
    pub kind: u64,
    pub bytes: String,
}

impl Session {
    /// What a template must be of to be used for `list`: the same list, layout and code page. `older`: Episode 4's and
    /// 5's items, which hold less than the session shows (`NewRowPlan::newer`).
    pub fn template_table(&self, list: &[Step], older: bool) -> Result<String> {
        self.thing(list)?;
        let object = self.schema().object(self.list_object(list)?)?.short_name();
        let older = if older { ":older" } else { "" };
        Ok(format!(
            "{}:{}:{object}:{:08X}:{}{older}",
            self.rules.map_or("", |r| r.schema_id),
            match list {
                [Step::Field(name)] => name,
                _ => "",
            },
            self.doc.layout_id,
            self.code_page.label(),
        ))
    }

    /// Row `row` of `list` as a template: every value but its key or id.
    pub fn template(&self, list: &[Step], row: usize, older: bool) -> Result<Template> {
        let of = self.template_table(list, older)?;
        let mut t = self
            .rows_of(list)?
            .get(row)
            .cloned()
            .ok_or_else(|| refuse(format!("row {row} does not exist")))?;
        let kind = match self.thing(list)? {
            Thing::Item => self.scalars_of(list, "key")?[row] >> 8,
            _ => 0,
        };
        strip_origins(&mut t);
        self.clear_ids(list, &mut t)?;
        let bytes = encode_root(self.schema(), &t, &[])?;
        Ok(Template {
            of,
            kind,
            bytes: STANDARD.encode(bytes),
        })
    }

    /// The row a template holds, for a new row of `list` of the item type `kind` (0 for others).
    pub(super) fn kept_row(
        &self,
        list: &[Step],
        kind: u64,
        template: &Template,
        older: bool,
    ) -> Result<Table> {
        if template.of != self.template_table(list, older)? {
            return Err(refuse("this template is of another table"));
        }
        if template.kind != kind && template.kind != self.base_kind(kind) {
            return Err(refuse(format!(
                "this template is an item of type {}, not {kind}",
                template.kind
            )));
        }
        let broken = |_| refuse("this template cannot be read: keep the row again");
        let bytes = STANDARD
            .decode(&template.bytes)
            .map_err(|_| refuse("this template cannot be read: keep the row again"))?;
        let object = self.list_object(list)?;
        let mut t =
            decode_root(self.schema(), object, &bytes, Limits::default()).map_err(broken)?;
        strip_origins(&mut t);
        // Kept without them; a template changed outside has none either.
        self.clear_ids(list, &mut t)?;
        Ok(t)
    }

    fn clear_ids(&self, list: &[Step], t: &mut Table) -> Result<()> {
        let object = self.schema().object(t.object)?;
        for field in self.protected_fields(list) {
            if object.field_index(field).is_some() {
                self.set_table_scalar(t, field, 0)?;
            }
        }
        if self.item_list(list) {
            self.set_item_ids(t, 0)?;
        }
        let Some(inner) = self.row_rule(list).and_then(|r| r.inner) else {
            return Ok(());
        };
        if let Some(fi) = object.field_index(inner.list)
            && let Some(Value::Vector(Vector::Tables(rows))) = t.fields[fi].as_mut()
        {
            for row in rows {
                self.set_table_scalar(row, inner.id, 0)?;
            }
        }
        Ok(())
    }
}
