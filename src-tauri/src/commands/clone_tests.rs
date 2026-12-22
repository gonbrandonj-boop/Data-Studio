//! A copy and what follows it into other tables are one action: made in every table or in none, and tied so that one
//! Undo takes all of it back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::Step;
use studio_formats::tables::session::{FieldEdit, RowsEdit};

use super::{Copy, Linked, Over, clone};
use crate::commands::table_files::open_file;
use crate::commands::tables::{seen_of, with_doc};
use crate::state::AppState;

fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}

/// Sword 1:1, Axe 1:2 and Bow 1:3, of required level 11, 12 and 13.
fn items() -> Vec<u8> {
    let item = |name: &[u8], id: u8| {
        let mut fixed = vec![0u8; EP64_RECORD];
        (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (1, id, 10 + id, 1, 1);
        ItemRecord {
            texts: [[name, b"\0"].concat(), vec![0]],
            fixed,
        }
    };
    let file = ItemFile {
        record: EP64_RECORD,
        groups: vec![vec![item(b"Sword", 1), item(b"Axe", 2), item(b"Bow", 3)]],
    };
    file.write()
}

/// Two tables: the one the copy is made in, and another that takes a part of it.
fn opened(state: &AppState, dir: &Path) -> (u64, u64) {
    let open = |folder: &str| {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
        let path = dir.join(folder).join("Item.SData");
        std::fs::write(&path, items()).unwrap();
        open_file(state, &path).unwrap().table_id
    };
    (open("a"), open("b"))
}

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn list() -> Vec<Step> {
    vec![f("items")]
}

fn level(text: &str) -> Vec<FieldEdit> {
    vec![FieldEdit {
        path: vec![f("required_level")],
        text: text.to_owned(),
    }]
}

/// The part in the other table: the Axe's level written.
fn part(state: &AppState, table: u64, text: &str) -> Linked {
    Linked {
        table_id: table,
        revision: with_doc(state, table, |doc| Ok(doc.session.revision())).unwrap(),
        parts: vec![RowsEdit::Set {
            row: vec![f("items"), Step::Index(1)],
            edits: level(text),
        }],
    }
}

fn shown(state: &AppState, table: u64, field: &str) -> Vec<String> {
    with_doc(state, table, |doc| {
        let view = doc.session.view_sorted(&list(), 0, 100, "", &[], None)?;
        let at = view.columns.iter().position(|c| c.key == field).unwrap();
        Ok(view.rows.iter().map(|r| r.cells[at].text.clone()).collect())
    })
    .unwrap()
}

fn copy_of<'a>(table: u64, list: &'a [Step], edits: &'a [FieldEdit]) -> Copy<'a> {
    Copy {
        table_id: table,
        list,
        like: Some(1 << 8),
        key: None,
        copy: 0,
        name: "Great Sword",
        edits,
        over: None,
    }
}

#[test]
fn a_copy_and_its_part_in_another_table_are_one_action() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (a, b) = opened(&state, dir.path());
    let (list, edits) = (list(), level("50"));
    let seen = with_doc(&state, a, |doc| Ok(seen_of(doc, None))).unwrap();
    let linked = [part(&state, b, "77")];
    let made = clone(&state, &copy_of(a, &list, &edits), &seen, &linked, None).unwrap();

    assert_eq!(made.value, 3);
    assert_eq!(
        shown(&state, a, "name_text"),
        ["Sword", "Axe", "Bow", "Great Sword"]
    );
    assert_eq!(shown(&state, a, "required_level"), ["11", "12", "13", "50"]);
    assert_eq!(shown(&state, a, "key")[3], (1 << 8 | 4).to_string());
    assert_eq!(shown(&state, b, "required_level"), ["11", "77", "13"]);
    // One step in each table, and both are parts of the one action, by its name.
    let group = made
        .state
        .undo_group
        .expect("the copy's table is a part of an action");
    assert_eq!(group.name, "Clone as Great Sword");
    assert_eq!(made.linked.len(), 1);
    let other = made.linked[0].state.undo_group.as_ref().unwrap();
    assert_eq!((other.id, made.linked[0].table_id), (group.id, b));
    assert_eq!(group.tables.len(), 2);
    for table in [a, b] {
        with_doc(&state, table, |doc| {
            assert!(doc.session.undo()?);
            assert!(!doc.session.can_undo(), "one step in each table");
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(shown(&state, a, "name_text"), ["Sword", "Axe", "Bow"]);
    assert_eq!(shown(&state, b, "required_level"), ["11", "12", "13"]);
}

#[test]
fn a_part_that_is_refused_leaves_every_table_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (a, b) = opened(&state, dir.path());
    let (list, none) = (list(), Vec::new());
    // A redo step in the copy's table: a refused action leaves it.
    with_doc(&state, a, |doc| {
        let bow = [f("items"), Step::Index(2)];
        doc.session.set_fields(&bow, &level("99"))?;
        assert!(doc.session.undo()?);
        Ok(())
    })
    .unwrap();
    let seen = with_doc(&state, a, |doc| Ok(seen_of(doc, None))).unwrap();

    // The other table refuses its part (no number) after the copy was made: the copy is taken out again.
    let linked = [part(&state, b, "many")];
    let refused = clone(&state, &copy_of(a, &list, &none), &seen, &linked, None).unwrap_err();
    assert!(
        refused.message.contains("Nothing was changed"),
        "{}",
        refused.message
    );
    assert_eq!(shown(&state, a, "name_text"), ["Sword", "Axe", "Bow"]);
    assert_eq!(shown(&state, b, "required_level"), ["11", "12", "13"]);
    with_doc(&state, a, |doc| {
        let s = &doc.session;
        assert!(!s.can_undo() && s.can_redo() && !s.dirty());
        Ok(())
    })
    .unwrap();
    let untouched = with_doc(&state, b, |doc| {
        Ok(!doc.session.can_undo() && !doc.session.dirty())
    });
    assert!(untouched.unwrap());

    // The copy itself refused (a value that says which row it is), after the other table took its part: that part
    // is taken back for good. (A new row that is refused counts as a change of its table, as any refused new row
    // does: `insert_then`. A copy over a row does not: the test below.)
    let key = vec![FieldEdit {
        path: vec![f("key")],
        text: "999".to_owned(),
    }];
    let seen = with_doc(&state, a, |doc| Ok(seen_of(doc, None))).unwrap();
    let linked = [part(&state, b, "77")];
    let counted = with_doc(&state, b, |doc| {
        Ok((doc.session.revision(), doc.session.shape()))
    });
    assert!(clone(&state, &copy_of(a, &list, &key), &seen, &linked, None).is_err());
    assert_eq!(shown(&state, a, "name_text"), ["Sword", "Axe", "Bow"]);
    // The other table counts as it did: what the page read of it is still good.
    let now = with_doc(&state, b, |doc| {
        Ok((doc.session.revision(), doc.session.shape()))
    });
    assert_eq!(now.unwrap(), counted.unwrap());
    assert_eq!(shown(&state, b, "required_level"), ["11", "12", "13"]);
    let untouched = with_doc(&state, b, |doc| {
        let s = &doc.session;
        Ok(!s.can_undo() && !s.can_redo() && !s.dirty())
    });
    assert!(untouched.unwrap());

    // A table that changed since its places were read, one named twice, the copy's own table and a part that takes
    // rows out are refused before anything changes.
    let stale = part(&state, b, "77");
    with_doc(&state, b, |doc| {
        Ok(doc
            .session
            .set_fields(&[f("items"), Step::Index(0)], &level("5"))?)
    })
    .unwrap();
    let fresh = part(&state, b, "77");
    let takes_out = Linked {
        parts: vec![RowsEdit::Remove {
            list: list.clone(),
            rows: vec![0],
        }],
        ..fresh.clone()
    };
    let cases = [
        (vec![stale], "changed meanwhile"),
        (vec![fresh.clone(), fresh.clone()], "there twice"),
        (vec![part(&state, a, "77")], "made in this table"),
        (vec![takes_out], "only adds"),
    ];
    for (linked, why) in cases {
        let seen = with_doc(&state, a, |doc| Ok(seen_of(doc, None))).unwrap();
        let refused = clone(&state, &copy_of(a, &list, &none), &seen, &linked, None).unwrap_err();
        assert!(refused.message.contains(why), "{why}: {}", refused.message);
        assert_eq!(shown(&state, a, "name_text"), ["Sword", "Axe", "Bow"]);
        assert_eq!(shown(&state, b, "required_level"), ["5", "12", "13"]);
    }
}

#[test]
fn a_copy_written_over_a_row_and_its_part_in_another_table_are_one_action() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (a, b) = opened(&state, dir.path());
    let (list, edits) = (list(), level("50"));
    let counted = |table| {
        with_doc(&state, table, |doc| {
            Ok((doc.session.revision(), doc.session.shape()))
        })
        .unwrap()
    };
    // The Sword over the Bow, which keeps its number 1:3.
    let over = |key| Copy {
        over: Some(Over { row: 2, key }),
        ..copy_of(a, &list, &edits)
    };

    // The copy's table refuses (the Bow is 1:3, not 1:9): the other table's part is taken back, and the copy's own
    // table counts as it did, so the same form can be sent again.
    let was = counted(a);
    let seen = with_doc(&state, a, |doc| Ok(seen_of(doc, None))).unwrap();
    let linked = [part(&state, b, "77")];
    let refused = clone(&state, &over(1 << 8 | 9), &seen, &linked, None).unwrap_err();
    assert!(
        refused.message.contains("nothing was written"),
        "{}",
        refused.message
    );
    assert_eq!(shown(&state, b, "required_level"), ["11", "12", "13"]);
    assert_eq!(counted(a), was);
    let untouched = with_doc(&state, b, |doc| {
        Ok(!doc.session.can_undo() && !doc.session.dirty())
    });
    assert!(untouched.unwrap());

    let linked = [part(&state, b, "77")];
    let made = clone(&state, &over(1 << 8 | 3), &seen, &linked, None).unwrap();
    assert_eq!(made.value, 2);
    assert_eq!(
        shown(&state, a, "name_text"),
        ["Sword", "Axe", "Great Sword"]
    );
    assert_eq!(shown(&state, a, "required_level"), ["11", "12", "50"]);
    assert_eq!(shown(&state, a, "key")[2], (1 << 8 | 3).to_string());
    assert_eq!(shown(&state, b, "required_level"), ["11", "77", "13"]);
    assert_eq!(made.state.undo_group.unwrap().tables.len(), 2);
    for table in [a, b] {
        with_doc(&state, table, |doc| {
            assert!(doc.session.undo()?);
            assert!(!doc.session.can_undo(), "one step in each table");
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(shown(&state, a, "name_text"), ["Sword", "Axe", "Bow"]);
    assert_eq!(shown(&state, a, "required_level"), ["11", "12", "13"]);
}

#[test]
fn a_table_whose_part_changes_nothing_is_no_part_of_the_action() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (a, b) = opened(&state, dir.path());
    let (list, none) = (list(), Vec::new());
    // An edit of the other table's own, before the copy.
    let bow = [f("items"), Step::Index(2)];
    with_doc(&state, b, |doc| {
        Ok(doc.session.set_fields(&bow, &level("99"))?)
    })
    .unwrap();
    // A part with no value to write records no step.
    let seen = with_doc(&state, a, |doc| Ok(seen_of(doc, None))).unwrap();
    let mut nothing = part(&state, b, "12");
    nothing.parts = vec![RowsEdit::Set {
        row: vec![f("items"), Step::Index(1)],
        edits: Vec::new(),
    }];
    let linked = [nothing];
    let made = clone(&state, &copy_of(a, &list, &none), &seen, &linked, None).unwrap();

    assert!(
        made.state.undo_group.is_none(),
        "one table changed: no action over several"
    );
    assert!(made.linked[0].state.undo_group.is_none());
    // The copy's Undo leaves the other table's own edit alone.
    assert!(with_doc(&state, a, |doc| Ok(doc.session.undo()?)).unwrap());
    assert_eq!(shown(&state, b, "required_level"), ["11", "12", "99"]);
    assert!(with_doc(&state, b, |doc| Ok(doc.session.undo()?)).unwrap());
    assert_eq!(shown(&state, b, "required_level"), ["11", "12", "13"]);
}
