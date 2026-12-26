//! A snapshot of a table (journal/snapshot.rs): put back, it gives the table as it was when it was taken, as one change
//! that one Undo takes back; it is the same after the session that took it is gone; bytes that are not a whole
//! snapshot of this table change nothing.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::create_tests::{item_file, monster_file, open};
use super::tests::path;
use super::*;

fn taken(s: &Session, name: &str) -> Vec<u8> {
    s.snapshot(
        name.to_owned(),
        "Item.SData".to_owned(),
        false,
        "test".to_owned(),
        1_700_000_000_000,
        None,
    )
    .unwrap()
}

/// The file the item table `s`, opened from `bytes`, is saved as.
fn file_of(s: &Session, bytes: &[u8]) -> Vec<u8> {
    let (_, format, store) = open("Item.SData", bytes);
    format
        .write(&s.doc, bytes, &store, &mut Vec::new())
        .unwrap()
}

fn at(row: usize, field: &str) -> Path {
    path(&["items", &row.to_string(), field])
}

/// Edits the table takes: a text, and on odd rounds a row taken out.
fn edited(s: &mut Session, round: usize) {
    s.set(&at(0, "name"), &format!("Round {round}")).unwrap();
    if round % 2 == 1 {
        s.remove_rows(&path(&["items"]), &[1]).unwrap();
    }
}

#[test]
fn a_snapshot_put_back_gives_the_table_as_it_was_and_one_undo_takes_it_back() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    edited(&mut s, 1);
    let (then_root, then_file) = (s.doc.root.clone(), file_of(&s, &bytes));
    let snap = taken(&s, "Before the event");
    let head = snapshot_head(&snap).unwrap();
    assert_eq!(
        (head.name.as_str(), head.schema.as_str(), head.auto),
        ("Before the event", "ITEM", false)
    );
    assert_eq!(head.unsaved, s.unsaved());
    assert!(
        s.snapshot_differs(&snap, None).unwrap().1.is_empty(),
        "the table is as its own snapshot"
    );
    assert_eq!(s.restore(&snap, None).unwrap(), 0, "nothing to put back");

    edited(&mut s, 2);
    s.remove_rows(&path(&["items"]), &[0]).unwrap();
    let (later_root, steps) = (s.doc.root.clone(), s.undo.len());
    let (_, differs) = s.snapshot_differs(&snap, None).unwrap();
    assert_eq!(differs.len(), 1);
    assert_eq!(differs[0].field, "items");
    assert_eq!(
        differs[0].then.unwrap(),
        differs[0].now.unwrap() + 1,
        "one more row then"
    );
    assert!(s.doc.root == later_root, "looking changes nothing");

    assert_eq!(s.restore(&snap, None).unwrap(), 1);
    assert!(s.doc.root == then_root, "the values as they were");
    assert_eq!(file_of(&s, &bytes), then_file, "and the file a save writes");
    assert_eq!(s.undo.len(), steps + 1, "one change");
    assert!(s.dirty());
    assert!(s.undo().unwrap());
    assert!(
        s.doc.root == later_root,
        "one Undo gives back what the table held before"
    );
    assert!(s.redo().unwrap());
    assert!(s.doc.root == then_root);
    assert_eq!(
        s.restore(&snap, None).unwrap(),
        0,
        "a second time changes nothing and is no step"
    );
    assert_eq!(s.undo.len(), steps + 1);
}

#[test]
fn a_snapshot_is_put_back_by_a_studio_started_again() {
    let bytes = item_file();
    let snap = {
        let (mut s, _, _) = open("Item.SData", &bytes);
        edited(&mut s, 3);
        (
            taken(&s, "Kept over a restart"),
            s.doc.root.clone(),
            file_of(&s, &bytes),
        )
    };
    // The session that took it is gone: another one, of the file as it is on the disk.
    let (mut again, _, _) = open("Item.SData", &bytes);
    assert!(!again.dirty());
    let (head, differs) = again.snapshot_differs(&snap.0, None).unwrap();
    assert_eq!(head.name, "Kept over a restart");
    assert!(!differs.is_empty());
    assert_eq!(again.restore(&snap.0, None).unwrap(), differs.len());
    assert!(again.doc.root == snap.1);
    assert_eq!(file_of(&again, &bytes), snap.2);
    assert!(again.dirty(), "put back, not saved");
    assert!(again.undo().unwrap());
    assert!(!again.dirty(), "and Undo is the file as it is on the disk");
}

#[test]
fn bytes_that_are_not_a_whole_snapshot_of_this_table_change_nothing() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    edited(&mut s, 1);
    let snap = taken(&s, "Whole");
    edited(&mut s, 2);
    let (root, steps) = (s.doc.root.clone(), s.undo.len());
    let refused = |s: &mut Session, what: &str, bad: &[u8]| {
        assert!(s.restore(bad, None).is_err(), "{what}: refused");
        assert!(
            s.snapshot_differs(bad, None).is_err(),
            "{what}: not looked at either"
        );
        assert!(s.doc.root == root, "{what}: nothing changed");
        assert_eq!(s.undo.len(), steps, "{what}: no step");
    };
    // Cut short anywhere.
    for len in (0..snap.len()).step_by(7) {
        refused(&mut s, &format!("cut at {len}"), &snap[..len]);
    }
    // One byte other than it was, anywhere: the layout's name and number, a length, a sum, a value.
    for at in (0..snap.len()).step_by(11) {
        let mut bad = snap.clone();
        bad[at] ^= 0x41;
        refused(&mut s, &format!("byte {at}"), &bad);
    }
    let mut longer = snap.clone();
    longer.push(0);
    refused(&mut s, "bytes after its end", &longer);
    refused(&mut s, "no snapshot at all", b"DSTJ\x01\0\0\0");
    refused(&mut s, "nothing", b"");
    // Another kind of table's snapshot.
    let (monsters, _, _) = open("Monster.SData", &monster_file());
    let other = monsters
        .snapshot(
            "Monsters".to_owned(),
            "Monster.SData".to_owned(),
            false,
            "test".to_owned(),
            1,
            None,
        )
        .unwrap();
    let why = s.restore(&other, None).unwrap_err().to_string();
    assert!(why.contains("MONS") || why.contains("is of a"), "{why}");
    refused(&mut s, "another kind of table", &other);
    // The whole one still goes back.
    assert_eq!(s.restore(&snap, None).unwrap(), 1);
}

/// A snapshot's texts were read under the code page it names. A table whose texts are read under another page now
/// does not take it back, or even look at it: its names would be shown and saved as other characters. Read under
/// the first page again, it goes back.
#[test]
fn a_snapshot_taken_under_another_code_page_is_refused_until_the_page_is_back() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let snap = taken(&s, "Under the first page");
    edited(&mut s, 0);
    let (root, steps, first) = (s.doc.root.clone(), s.undo.len(), s.code_page);
    s.code_page = crate::tables::text::CodePage::from_label("euc-kr").unwrap();
    let why = s.restore(&snap, None).unwrap_err().to_string();
    assert!(why.contains("read as") && why.contains("EUC-KR"), "{why}");
    assert!(s.snapshot_differs(&snap, None).is_err(), "not looked at");
    assert!(s.doc.root == root, "nothing changed");
    assert_eq!(s.undo.len(), steps, "no step");
    s.code_page = first;
    assert_eq!(s.restore(&snap, None).unwrap(), 1);
}

#[test]
fn a_table_that_is_not_edited_takes_no_snapshot_back() {
    let bytes = item_file();
    let (mut s, _, _) = open("Item.SData", &bytes);
    let snap = taken(&s, "Clean");
    edited(&mut s, 1);
    let root = s.doc.root.clone();
    s.rules = None; // a table with no rules is shown and not edited
    if s.editable() {
        return; // this table is edited without them: nothing to hold here
    }
    assert!(s.restore(&snap, None).is_err());
    assert!(s.doc.root == root);
}
