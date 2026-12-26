//! The list of changes since the last save (changes.rs): what it names, taking one or all of them back as undo steps, and
//! what stays true of "unsaved" when the saved state falls off the undo steps.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::create_tests::{item_file, open};
use super::tests::{document, many_items, path, session};
use super::*;
use crate::tables::labels::{Label, Target};

pub(super) struct NoNames;

impl LabelSource for NoNames {
    fn label(&self, _: Target, _: u64) -> Option<Label> {
        None
    }
}

fn changes(s: &Session) -> Vec<Change> {
    let found = s.changes(0, 500, &NoNames).unwrap();
    assert_eq!(found.revision, s.revision());
    assert_eq!(found.total, found.changes.len());
    // The app lists them from a copy, so that the table is free meanwhile.
    let copied = s.for_changes().changes(0, 500, &NoNames).unwrap();
    assert_eq!(format!("{copied:?}"), format!("{found:?}"));
    found.changes
}

/// `kind path: was > now`, one per change.
fn told(s: &Session) -> Vec<String> {
    let steps = |p: &[Step]| {
        let steps = p.iter().map(|s| match s {
            Step::Index(i) => i.to_string(),
            Step::Field(f) => f.clone(),
        });
        steps.collect::<Vec<_>>().join("/")
    };
    let one = |c: &Change| match c.kind {
        ChangeKind::Cell => format!("{}: {} > {}", steps(&c.path), c.was, c.now),
        kind => format!("{kind:?} {}", steps(&c.path)),
    };
    changes(s).iter().map(one).collect()
}

fn revert(s: &mut Session, kind: ChangeKind, at: &[&str]) -> Result<()> {
    s.revert_change(s.revision(), kind, &path(at))
}

#[test]
fn a_changed_value_names_its_row_its_field_and_both_values() {
    let mut s = session(document());
    assert!(changes(&s).is_empty());
    s.set(&path(&["quests", "1", "previous_quest_id"]), "1")
        .unwrap();
    let list = changes(&s);
    let [c] = &list[..] else {
        panic!("{list:?}");
    };
    assert_eq!(c.kind, ChangeKind::Cell);
    assert_eq!((&c.list, c.row), (&path(&["quests"]), Some(1)));
    assert_eq!(c.id.as_deref(), Some("2"));
    assert_eq!(c.name.as_deref(), Some("Second Mission"));
    assert_eq!(
        (c.type_name.as_str(), c.field.as_str()),
        ("Quest", "previous_quest_id")
    );
    assert_eq!((c.was.as_str(), c.now.as_str()), ("9999", "1"));
    // Typed back by hand it is no change, whatever the undo steps say.
    s.set(&path(&["quests", "1", "previous_quest_id"]), "9999")
        .unwrap();
    assert!(changes(&s).is_empty() && s.dirty());
}

#[test]
fn a_reverted_value_is_one_undo_step_and_leaves_nothing_unsaved() {
    let mut s = session(document());
    let at = ["npcs", "0", "name"];
    s.set(&path(&at), "Guard").unwrap();
    revert(&mut s, ChangeKind::Cell, &at).unwrap();
    assert!(told(&s).is_empty());
    assert!(!s.dirty(), "the table is what was saved again");
    assert_eq!(s.undo.len(), 2);
    assert!(s.undo().unwrap());
    assert_eq!(told(&s), ["npcs/0/name: Beika Guard > Guard"]);
    assert!(s.dirty());
    assert!(s.undo().unwrap());
    assert!(told(&s).is_empty());
}

#[test]
fn a_removed_row_goes_back_to_its_place_and_undo_takes_it_out_again() {
    let mut s = session(document());
    let root = s.doc.root.clone();
    s.remove_rows(&path(&["npcs"]), &[0]).unwrap();
    assert_eq!(told(&s), ["Removed npcs/0"]);
    let gone = &changes(&s)[0];
    assert_eq!(gone.name.as_deref(), Some("Beika Guard"));
    assert_eq!(gone.id.as_deref(), Some("524371"));
    revert(&mut s, ChangeKind::Removed, &["npcs", "0"]).unwrap();
    assert!(s.doc.root == root && !s.dirty());
    s.undo().unwrap();
    assert_eq!(told(&s), ["Removed npcs/0"]);
    s.redo().unwrap();
    assert!(told(&s).is_empty());
}

#[test]
fn an_added_row_is_one_change_whatever_is_typed_in_it() {
    let mut s = session(document());
    let root = s.doc.root.clone();
    let at = 1;
    let (list, row) = (path(&["npcs"]), at.to_string());
    let mut new = s.row(&list, 0).unwrap().clone();
    s.set_table_scalar(&mut new, "key", 9).unwrap();
    let insert = Edit::Insert {
        path: list,
        index: at,
        element: Element::Table(new),
    };
    s.commit(insert).unwrap();
    s.set(&path(&["npcs", &row, "name"]), "New").unwrap();
    s.set(&path(&["npcs", "0", "name"]), "Guard").unwrap();
    let added = format!("Added npcs/{at}");
    assert_eq!(told(&s), ["npcs/0/name: Beika Guard > Guard", &added]);
    revert(&mut s, ChangeKind::Added, &["npcs", &row]).unwrap();
    assert_eq!(told(&s), ["npcs/0/name: Beika Guard > Guard"]);
    s.undo().unwrap();
    assert_eq!(changes(&s)[1].name.as_deref(), Some("New"));
    s.redo().unwrap();
    revert(&mut s, ChangeKind::Cell, &["npcs", "0", "name"]).unwrap();
    assert!(s.doc.root == root && !s.dirty());
}

#[test]
fn a_row_that_moved_did_not_change_and_its_values_are_found_where_it_is_now() {
    let mut s = session(document());
    s.remove_rows(&path(&["npcs"]), &[0]).unwrap();
    s.set(&path(&["npcs", "0", "name"]), "Second").unwrap();
    assert_eq!(told(&s), ["Removed npcs/0", "npcs/0/name:  > Second"]);
    revert(&mut s, ChangeKind::Cell, &["npcs", "0", "name"]).unwrap();
    assert_eq!(told(&s), ["Removed npcs/0"]);
}

#[test]
fn rows_inside_a_row_are_listed_with_it() {
    let mut s = session(document());
    let goods = ["npcs", "0", "shop_items"];
    s.remove_rows(&path(&goods), &[1]).unwrap();
    s.set(&path(&["npcs", "0", "shop_items", "2", "type_id"]), "9")
        .unwrap();
    s.set(&path(&["npcs", "0", "start_quests"]), "1 2").unwrap();
    assert_eq!(
        told(&s),
        [
            "Removed npcs/0/shop_items/1",
            "npcs/0/shop_items/2/type_id: 5 > 9",
            "npcs/0/start_quests: 1 2 0 400 > 1 2",
        ]
    );
    assert!(
        changes(&s)
            .iter()
            .all(|c| c.id.as_deref() == Some("524371"))
    );
    for (kind, at) in [
        (
            ChangeKind::Cell,
            &["npcs", "0", "shop_items", "2", "type_id"][..],
        ),
        (ChangeKind::Removed, &["npcs", "0", "shop_items", "1"]),
        (ChangeKind::Cell, &["npcs", "0", "start_quests"]),
    ] {
        revert(&mut s, kind, at).unwrap();
    }
    assert!(told(&s).is_empty() && !s.dirty());
}

#[test]
fn a_changed_id_is_said_and_never_comes_back_over_another_row() {
    let mut s = session(document());
    s.set(&path(&["npcs", "0", "key"]), "7").unwrap();
    s.set(&path(&["npcs", "0", "name"]), "Guard").unwrap();
    let list = changes(&s);
    assert!(list.iter().all(|c| c.id.as_deref() == Some("7")));
    assert!(list.iter().all(|c| c.id_was.as_deref() == Some("524371")));
    // Another row takes the old ID.
    s.set(&path(&["npcs", "1", "key"]), "524371").unwrap();
    let before = s.revision();
    let why = revert(&mut s, ChangeKind::Cell, &["npcs", "0", "key"]).unwrap_err();
    assert!(
        why.to_string()
            .contains("another row has the ID 524371 now"),
        "{why}"
    );
    assert_eq!(s.revision(), before);
    // A removed row does not come back over it either.
    s.remove_rows(&path(&["npcs"]), &[0]).unwrap();
    let why = revert(&mut s, ChangeKind::Removed, &["npcs", "0"]).unwrap_err();
    assert!(
        why.to_string()
            .contains("another row has the ID 524371 now"),
        "{why}"
    );
    revert(&mut s, ChangeKind::Cell, &["npcs", "0", "key"]).unwrap();
    revert(&mut s, ChangeKind::Removed, &["npcs", "0"]).unwrap();
    assert!(told(&s).is_empty());
}

#[test]
fn rows_numbered_by_position_go_back_in_order() {
    let mut s = session(document());
    s.remove_rows(&path(&["quests"]), &[1, 2]).unwrap();
    assert_eq!(told(&s), ["Removed quests/1", "Removed quests/2"]);
    let why = revert(&mut s, ChangeKind::Removed, &["quests", "2"]).unwrap_err();
    assert!(why.to_string().contains("put row 1 back first"), "{why}");
    revert(&mut s, ChangeKind::Removed, &["quests", "1"]).unwrap();
    revert(&mut s, ChangeKind::Removed, &["quests", "2"]).unwrap();
    assert!(told(&s).is_empty() && !s.dirty());
}

#[test]
fn a_save_of_some_changes_leaves_the_others_unsaved() {
    let mut s = session(document());
    let (first, second) = (path(&["npcs", "0", "name"]), path(&["npcs", "1", "name"]));
    s.set(&first, "Guard").unwrap();
    s.set(&second, "Other").unwrap();
    let all = told(&s);
    assert_eq!(all.len(), 2, "{all:?}");
    let edited = s.doc.root.clone();
    let keep = [(ChangeKind::Cell, first.clone())];

    // Refused, nothing changed: no pick, one that is not there, a list read before an edit.
    let gone = [(ChangeKind::Cell, path(&["npcs", "2", "name"]))];
    assert!(s.revert_but(s.revision(), &[]).is_err());
    assert!(s.revert_but(s.revision(), &gone).is_err());
    assert!(s.revert_but(s.revision() - 1, &keep).is_err());
    assert!(s.doc.root == edited);

    // One step takes the other back; saved there, Undo gives it back as the only unsaved change.
    let steps = s.undo.len();
    assert!(s.revert_but(s.revision(), &keep).unwrap());
    assert_eq!(s.undo.len(), steps + 1);
    assert_eq!(told(&s), all[..1]);
    s.mark_saved();
    assert!(s.undo().unwrap() && s.doc.root == edited);
    assert!(s.dirty());
    assert_eq!(told(&s), all[1..]);

    // All of them picked: nothing to take back.
    let keep = [(ChangeKind::Cell, second)];
    assert!(!s.revert_but(s.revision(), &keep).unwrap());
}

#[test]
fn a_save_of_some_changes_refuses_to_leave_out_a_row_added_or_removed() {
    let mut s = session(document());
    let at = path(&["npcs", "0", "name"]);
    s.set(&at, "Guard").unwrap();
    s.remove_rows(&path(&["quests"]), &[2]).unwrap();
    let edited = s.doc.root.clone();
    let why = s
        .revert_but(s.revision(), &[(ChangeKind::Cell, at)])
        .unwrap_err();
    assert!(why.to_string().contains("added or removed"), "{why}");
    assert!(s.doc.root == edited);
}

#[test]
fn a_list_read_before_another_edit_reverts_nothing() {
    let mut s = session(document());
    let at = path(&["npcs", "0", "name"]);
    s.set(&at, "Guard").unwrap();
    let seen = s.revision();
    s.set(&at, "Other").unwrap();
    let root = s.doc.root.clone();
    assert!(s.revert_change(seen, ChangeKind::Cell, &at).is_err());
    assert!(s.revert_all(seen).is_err());
    assert!(s.doc.root == root);
    assert_eq!(s.undo.len(), 2);
}

#[test]
fn after_a_save_the_list_is_empty_and_starts_again() {
    let mut s = session(document());
    let at = ["npcs", "0", "name"];
    s.set(&path(&at), "Guard").unwrap();
    s.mark_saved();
    assert!(told(&s).is_empty());
    s.set(&path(&at), "Other").unwrap();
    assert_eq!(told(&s), ["npcs/0/name: Guard > Other"]);
    // Undone past the save: what is saved is ahead.
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(told(&s), ["npcs/0/name: Guard > Beika Guard"]);
    assert_eq!(s.unsaved(), 1);
    // A new edit drops the redo steps that led back to what is saved: the list still knows it.
    s.set(&path(&["npcs", "1", "name"]), "Nameless").unwrap();
    assert!(s.dirty() && s.unsaved() >= 1);
    let both = [
        "npcs/0/name: Guard > Beika Guard",
        "npcs/1/name:  > Nameless",
    ];
    assert_eq!(told(&s), both);
    s.revert_all(s.revision()).unwrap();
    assert!(told(&s).is_empty() && !s.dirty());
    s.undo().unwrap();
    assert_eq!(told(&s), both);
}

#[test]
fn changes_older_than_the_undo_steps_are_still_listed() {
    let mut s = session(document());
    s.set(&path(&["npcs", "0", "name"]), "Guard").unwrap();
    for i in 0..MAX_UNDO + 20 {
        let text = (i % 100).to_string();
        s.set(&path(&["quests", "0", "previous_quest_id"]), &text)
            .unwrap();
    }
    assert_eq!(s.undo.len(), MAX_UNDO);
    while s.undo().unwrap() {}
    assert!(s.dirty(), "the first edits have no undo step any more");
    assert_eq!(told(&s)[0], "npcs/0/name: Beika Guard > Guard");
    revert(&mut s, ChangeKind::Cell, &["npcs", "0", "name"]).unwrap();
    s.revert_all(s.revision()).unwrap();
    assert!(told(&s).is_empty() && !s.dirty());
}

#[test]
fn a_table_whose_saved_copy_is_gone_stays_unsaved() {
    let mut s = session(document());
    s.set(&path(&["npcs", "0", "name"]), "Guard").unwrap();
    s.mark_unsaved();
    assert!(s.changes(0, 10, &NoNames).unwrap().gone);
    s.revert_all(s.revision()).unwrap();
    assert!(told(&s).is_empty() && s.dirty());
    s.mark_saved();
    assert!(!s.dirty());
}

#[test]
fn many_changes_come_in_pages() {
    let mut s = session(document());
    for _ in 0..600 {
        s.insert_row(&path(&["quests"]), None, None).unwrap();
    }
    let page = s.changes(590, 100, &NoNames).unwrap();
    assert_eq!((page.total, page.changes.len()), (600, 10));
    assert_eq!(s.changes(0, 9999, &NoNames).unwrap().changes.len(), 500);
    s.revert_all(s.revision()).unwrap();
    assert!(!s.dirty());
    assert_eq!(s.undo.len(), MAX_UNDO);
}

#[test]
fn a_save_of_some_of_an_items_changes_keeps_its_record_right() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let at = |field: &'static str| path(&["items", "0", field]);
    s.set(&at("name_text"), "Long Sword").unwrap();
    let names = changes(&s);
    // Where both names are columns, one alone is refused: they are typed as one.
    if names.len() > 1 {
        let one = [(ChangeKind::Cell, names[0].path.clone())];
        let why = s.revert_but(s.revision(), &one).unwrap_err();
        assert!(why.to_string().contains("pick both"), "{why}");
    }
    s.set(&at("str"), "9").unwrap();
    let edited = s.doc.root.clone();
    let keep: Vec<_> = names.iter().map(|c| (c.kind, c.path.clone())).collect();
    assert!(s.revert_but(s.revision(), &keep).unwrap());
    // As if only the name had been typed: the record's own copy of the other value went back with it.
    let (mut alone, _, _) = open("Item.SData", &item_file());
    alone.set(&at("name_text"), "Long Sword").unwrap();
    assert!(s.doc.root == alone.doc.root);
    s.undo().unwrap();
    assert!(s.doc.root == edited);
}

/// The text of column `key` of the one row of `v`.
fn value(v: &GridView, key: &str) -> String {
    let at = v.columns.iter().position(|c| c.key == key).unwrap();
    v.rows[0].cells[at].text.clone()
}

#[test]
fn a_row_as_it_was_saved_is_read_with_its_record_and_changes_nothing() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let list = path(&["items"]);
    let inside = ["fixed_record".to_owned()];
    // Nothing typed: the saved row is the open row.
    let same = s
        .saved_views(&list, 0, &inside, 200, None)
        .unwrap()
        .unwrap();
    assert_eq!(
        (same.row, value(&same.head, "required_level").as_str()),
        (0, "5")
    );
    let str_saved = value(&same.head, "str");
    assert_ne!(str_saved, "9");
    s.set(&path(&["items", "0", "required_level"]), "77")
        .unwrap();
    s.set(&path(&["items", "0", "str"]), "9").unwrap();
    let (root, revision, undo) = (s.doc.root.clone(), s.revision(), s.undo.len());
    let was = s
        .saved_views(&list, 0, &inside, 200, None)
        .unwrap()
        .unwrap();
    assert_eq!(was.row, 0);
    assert_eq!(value(&was.head, "required_level"), "5");
    assert_eq!(value(&was.head, "str"), str_saved);
    // The record's own bytes are the saved ones too: the level is bytes 4 and 5 of it.
    let (name, record) = &was.views[0];
    assert_eq!(name, "fixed_record");
    assert_eq!(record.rows[4].cells[0].text, "5");
    let now = s
        .view(
            &path(&["items", "0", "fixed_record"]),
            0,
            200,
            "",
            None,
            None,
        )
        .unwrap();
    assert_eq!(now.rows[4].cells[0].text, "77");
    assert_eq!(record.rows.len(), now.rows.len());
    // Reading it took nothing back and added no step.
    assert!(s.doc.root == root && s.revision() == revision && s.undo.len() == undo);
    // A list the row does not have is left out, not an error.
    let none = s
        .saved_views(&list, 0, &["no_such_list".to_owned()], 200, None)
        .unwrap()
        .unwrap();
    assert!(none.views.is_empty());
}

#[test]
fn a_row_added_since_the_save_has_no_saved_row_and_a_row_under_it_keeps_its_own() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let list = path(&["items"]);
    let third = value(&s.view(&list, 2, 1, "", None, None).unwrap(), "name_text");
    s.insert_row(&list, Some(1), None).unwrap();
    assert!(s.saved_views(&list, 1, &[], 200, None).unwrap().is_none());
    // The row that was third stands fourth now: its saved row is the third.
    let moved = s.saved_views(&list, 3, &[], 200, None).unwrap().unwrap();
    assert_eq!(moved.row, 2);
    assert_eq!(value(&moved.head, "name_text"), third);
    // Past the end of the list: none.
    assert!(s.saved_views(&list, 99, &[], 200, None).unwrap().is_none());
    // A list inside a row: nothing here says which of its rows was which, so none, never a row by its place.
    let inner = vec![
        list[0].clone(),
        Step::Index(0),
        Step::Field("fixed_record".to_owned()),
    ];
    assert!(s.saved_views(&inner, 0, &[], 200, None).unwrap().is_none());
    // Once what was saved is saved nowhere any more, nothing says what a row was.
    s.mark_unsaved();
    assert!(s.saved_views(&list, 0, &[], 200, None).unwrap().is_none());
}

#[test]
fn an_items_record_follows_what_is_reverted() {
    let (mut s, _, _) = open("Item.SData", &item_file());
    let root = s.doc.root.clone();
    let row = |field: &'static str| ["items", "0", field];
    s.set(&path(&row("required_level")), "77").unwrap();
    s.set(&path(&row("str")), "9").unwrap();
    s.set(&path(&row("name_text")), "Long Sword").unwrap();
    let list = told(&s);
    assert!(
        list.iter()
            .any(|c| c.starts_with("items/0/required_level: 5 > 77")),
        "{list:?}"
    );
    assert!(
        list.iter().any(|c| c.starts_with("items/0/str: ")),
        "{list:?}"
    );
    assert!(!list.iter().any(|c| c.contains("fixed_record")), "{list:?}");
    assert_eq!(changes(&s)[0].id.as_deref(), Some("1001"));
    assert_eq!(changes(&s)[0].item_type, Some(1));
    for field in ["required_level", "str", "name_text"] {
        revert(&mut s, ChangeKind::Cell, &row(field)).unwrap();
    }
    assert!(s.doc.root == root && !s.dirty(), "{:?}", told(&s));
    // A new ID is one change, and its copies go back with it.
    s.set(&path(&row("key")), &(1 << 8 | 9).to_string())
        .unwrap();
    assert_eq!(
        told(&s),
        [format!("items/0/key: {} > {}", 1 << 8 | 1, 1 << 8 | 9)]
    );
    assert_eq!(changes(&s)[0].id_was.as_deref(), Some("1001"));
    revert(&mut s, ChangeKind::Cell, &row("key")).unwrap();
    assert!(s.doc.root == root && !s.dirty());
}

/// Timing, not a check: `cargo test -p studio-formats --lib --release -- --ignored --nocapture changes_timing`.
/// A read holds the lock on the open tables while it copies (`for_changes`), a revert all the time.
#[test]
#[ignore = "timing only"]
fn changes_timing_over_50000_rows_and_500_edits() {
    let ms = |t: std::time::Instant| (t.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
    for width in [14, 100] {
        for removed in [0, 50] {
            let mut s = many_items(width);
            let items = path(&["items"]);
            for i in 0..500 - removed {
                let row = (i * 97).to_string();
                s.set(&path(&["items", &row, "model"]), "77").unwrap();
            }
            for i in 0..removed {
                s.remove_rows(&items, &[49_000 - i * 10]).unwrap();
            }
            let read = || {
                let t = std::time::Instant::now();
                let copy = s.for_changes();
                let locked = ms(t);
                let found = copy.changes(0, 200, &NoNames).unwrap();
                drop(copy);
                assert_eq!((found.total, found.changes.len()), (500, 200));
                ((locked, ms(t)), found)
            };
            let (reads, mut lists): (Vec<_>, Vec<_>) = (0..5).map(|_| read()).unzip();
            let change = lists.remove(0).changes.remove(100);
            let t = std::time::Instant::now();
            s.revert_change(s.revision(), change.kind, &change.path)
                .unwrap();
            let one = ms(t);
            let t = std::time::Instant::now();
            s.revert_all(s.revision()).unwrap();
            println!(
                "{width} columns, {removed} rows removed, ms: reads (locked, whole) {reads:?}, one revert {one}, revert all {}",
                ms(t)
            );
            assert!(changes(&s).is_empty());
        }
    }
}
