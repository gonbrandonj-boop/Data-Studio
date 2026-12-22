//! A new row looked at before it is made: what is found is told, nothing changes, and Create makes what was looked at.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::commands::legacy_stage::tests::{Opened, list};
use crate::commands::tables::{seen_of, undo, with_doc};

const ITEMS: &str = r"Item\Item.SData";

fn typed(field: &str, text: &str) -> FieldEdit {
    FieldEdit {
        path: vec![Step::Field(field.to_owned())],
        text: text.to_owned(),
    }
}

/// The small client with its item table open: a sword the client draws, one whose model its list does not have, and
/// an armour.
struct Shop {
    o: Opened,
    items: u64,
    list: Vec<Step>,
}

impl Shop {
    fn new() -> Self {
        let o = Opened::new();
        let items = o.table(ITEMS);
        Self {
            o,
            items,
            list: list("items"),
        }
    }

    fn form<'a>(&'a self, copy: Option<usize>, edits: &'a [FieldEdit]) -> Form<'a> {
        Form {
            list: &self.list,
            like: Some(1 << 8),
            key: None,
            copy,
            template: None,
            name: "New Sword",
            edits,
        }
    }

    fn seen(&self) -> Seen {
        with_doc(&self.o.state, self.items, |doc| Ok(seen_of(doc, None))).unwrap()
    }

    fn check(&self, copy: Option<usize>, edits: &[FieldEdit]) -> CommandResult<NewRowCheck> {
        check(
            &self.o.state,
            self.items,
            &self.form(copy, edits),
            &self.seen(),
        )
    }

    /// The table's count of edits, its rows and whether it has a step to undo.
    fn state(&self) -> (u64, usize, bool) {
        with_doc(&self.o.state, self.items, |doc| {
            let s = &doc.session;
            let rows = s.view_sorted(&self.list, 0, 1, "", &[], None)?.count;
            Ok((s.revision(), rows, s.can_undo()))
        })
        .unwrap()
    }
}

fn files(check: &NewRowCheck) -> Vec<&Found> {
    check.found.iter().filter(|f| f.kind == "file").collect()
}

#[test]
fn a_new_item_like_one_the_client_draws_has_no_file_found_and_looking_changes_nothing() {
    let s = Shop::new();
    let before = s.state();
    let looked = s.check(Some(0), &[]).unwrap();
    assert!(files(&looked).is_empty(), "{:?}", looked.found);
    assert!(looked.looked.contains(&"the table's rules"));
    assert!(looked.looked.contains(&"the files its model draws"));
    assert_eq!(looked.trial.id >> 8, 1);
    assert_eq!(s.state(), before);
}

#[test]
fn a_model_the_list_does_not_have_is_found_before_the_row_is_made() {
    let s = Shop::new();
    let before = s.state();
    // A copy of the sword whose model the list does not have, and an empty row with such a model typed.
    for looked in [
        s.check(Some(1), &[]).unwrap(),
        s.check(None, &[typed("model", "9")]).unwrap(),
    ] {
        let found = files(&looked);
        assert_eq!(found.len(), 1, "{:?}", looked.found);
        assert_eq!(found[0].field.as_deref(), Some("model"));
        assert_eq!(found[0].severity, "warning");
    }
    // The same row with a model the list has.
    let fine = s.check(None, &[typed("model", "1")]).unwrap();
    assert!(files(&fine).is_empty(), "{:?}", fine.found);
    assert_eq!(s.state(), before);
}

#[test]
fn what_create_would_refuse_is_refused_when_it_is_looked_at() {
    let s = Shop::new();
    let before = s.state();
    let twice = [typed("model", "1"), typed("model", "2")];
    let looked = s.check(None, &twice).unwrap_err();
    let made = create(&s.o.state, s.items, &s.form(None, &twice), &s.seen()).unwrap_err();
    assert_eq!(looked.message, made.message);
    assert_eq!((s.state().1, s.state().2), (before.1, before.2));
}

#[test]
fn create_makes_the_row_that_was_looked_at_with_its_typed_values_as_one_step() {
    let s = Shop::new();
    let before = s.state();
    // A random box from nothing: its use and its contents are typed.
    let typed = [typed("special", "42"), typed("word24", "7")];
    let looked = s.check(None, &typed).unwrap();
    let made = create(&s.o.state, s.items, &s.form(None, &typed), &s.seen()).unwrap();
    assert_eq!(made.value, looked.trial.at);
    let cells = with_doc(&s.o.state, s.items, |doc| {
        let view = (doc.session).view_sorted(&s.list, made.value, 1, "", &[], None)?;
        let cell = |key: &str| {
            let at = view.columns.iter().position(|c| c.key == key).unwrap();
            view.rows[0].cells[at].text.clone()
        };
        Ok([cell("name"), cell("special"), cell("word24")])
    })
    .unwrap();
    assert_eq!(cells, ["New Sword", "42", "7"]);
    assert_eq!(s.state().1, before.1 + 1);
    undo(&s.o.state, s.items).unwrap();
    assert_eq!((s.state().1, s.state().2), (before.1, false));
}
