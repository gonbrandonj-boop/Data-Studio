//! A row's identity across a tab's edits: the view gives it for each row shown, with what the file the edits began on
//! holds for the row.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::Op;
use crate::commands::legacy_open::open;
use crate::legacy::map_edit_tests::{field_with, set};
use crate::legacy::route::tests::{client_of, entry, state};

const FILES: [&[u8]; 2] = [b"house.smod", b"barn.smod"];
/// Buildings at x 1 to 5: rows 0 to 4; rows 1 and 3 name the barn.
const ROWS: [(u32, f32); 5] = [(0, 1.0), (1, 2.0), (0, 3.0), (1, 4.0), (0, 5.0)];

fn op(json: &str) -> Op {
    serde_json::from_str(json).unwrap()
}

/// The ids, each row's x, and each row's x in the file the edits began on, after `ops`.
fn after(ops: Vec<Op>) -> (Vec<String>, Vec<String>, Vec<Option<String>>) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let wld = field_with(false, &FILES, &ROWS);
    let client = client_of(&dir.path().join("EP4"), &[("world", vec![("0.wld", wld)])]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, r"world\0.wld");
    let base = super::edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let view = super::edit_view(&state, id, at, Some(&base), ops, Some("place0")).unwrap();
    assert_eq!(view.ids.len(), view.rows.len());
    assert_eq!(view.as_read.len(), view.rows.len());
    let x = |r: &Vec<String>| r[1].clone();
    (
        view.ids,
        view.rows.iter().map(x).collect(),
        view.as_read.iter().map(|r| r.as_ref().map(x)).collect(),
    )
}

const ADD: &str =
    r#"{"op":"add","list":"place0","name":"house.smod","like":null,"place":[9,0,1,0,0,1,0,1,0]}"#;

#[test]
fn a_row_keeps_its_identity_while_rows_before_it_are_added_and_taken_out() {
    let (ids, x, read) = after(Vec::new());
    assert_eq!(ids, ["0", "1", "2", "3", "4"]);
    assert_eq!(x, ["1", "2", "3", "4", "5"]);
    assert_eq!(read, x.iter().cloned().map(Some).collect::<Vec<_>>());

    // The row at x 3 is moved, then the rows before it go one by one: it is row 2, then 1, then 0, and "2" each time,
    // with the 3 the file holds for it beside the 7 it holds now.
    let moved = set("place0", 2, "x", "7");
    let remove = |row: usize| {
        op(&format!(
            r#"{{"op":"removeRow","list":"place0","row":{row}}}"#
        ))
    };
    let (ids, x, read) = after(vec![moved.clone(), remove(0)]);
    assert_eq!(ids, ["1", "2", "3", "4"]);
    assert_eq!((x[1].as_str(), read[1].as_deref()), ("7", Some("3")));
    let (ids, x, read) = after(vec![moved.clone(), remove(0), remove(0), op(ADD)]);
    assert_eq!(ids, ["2", "3", "4", "+4.0"]);
    assert_eq!(x, ["7", "4", "5", "9"]);
    assert_eq!(
        read,
        [Some("3".into()), Some("4".into()), Some("5".into()), None]
    );

    // A row added by one edit and moved by a later one is still that edit's row, and the file holds nothing for it.
    let (ids, x, read) = after(vec![
        op(ADD),
        set("place0", 5, "x", "6"),
        remove(4),
        op(ADD),
    ]);
    assert_eq!(ids, ["0", "1", "2", "3", "+1.0", "+4.0"]);
    assert_eq!((x[4].as_str(), &read[4], &read[5]), ("6", &None, &None));
}

#[test]
fn a_file_taken_out_takes_the_identities_of_the_rows_that_named_it_and_a_rules_rows_have_their_own()
{
    // The barn is the last file: it goes with rows 1 and 3, and the rows around them keep their identities.
    let delete = op(r#"{"op":"delete","list":"place0","at":1}"#);
    let (ids, x, _) = after(vec![delete.clone()]);
    assert_eq!(ids, ["0", "2", "4"]);
    assert_eq!(x, ["1", "3", "5"]);

    // A rule's places are laid after every other edit, whichever edit holds the rule.
    let rule = op(
        r#"{"op":"scatter","rule":"yard","list":"place0","name":"house.smod","places":[{"x":1,"z":1},{"x":1.5,"z":0.5}]}"#,
    );
    let (ids, _, read) = after(vec![rule, delete, op(ADD)]);
    assert_eq!(ids, ["0", "2", "4", "+3.0", "~0", "~1"]);
    assert_eq!(read[3..], [None, None, None]);

    // An edit that was refused took nothing out and added nothing.
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let wld = field_with(false, &FILES, &ROWS);
    let client = client_of(&dir.path().join("EP4"), &[("world", vec![("0.wld", wld)])]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, r"world\0.wld");
    let ops = vec![op(r#"{"op":"removeRow","list":"place0","row":9}"#)];
    assert!(super::edit_view(&state, id, at, None, ops, Some("place0")).is_err());
}
