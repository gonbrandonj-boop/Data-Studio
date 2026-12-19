//! A gesture on a server map's rows: one undo step, or nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::RowsEdit;
use crate::tables::server_map::{open, write};
use crate::tables::session::FieldEdit;
use crate::tables::text::CodePage;
use crate::tables::{Path, Session, Step};
use crate::world::svmap;
use crate::world::svmap::tests::sample;

fn path(text: &str) -> Path {
    let step = |s: &str| {
        s.parse()
            .map_or_else(|_| Step::Field(s.to_owned()), Step::Index)
    };
    text.split('/').map(step).collect()
}

fn set(row: &str, field: &str, text: &str) -> RowsEdit {
    RowsEdit::Set {
        row: path(row),
        edits: vec![FieldEdit {
            path: path(field),
            text: text.to_owned(),
        }],
    }
}

fn opened() -> (Session, Vec<u8>) {
    let bytes = svmap::write(&sample());
    (
        Session::of(open(&bytes).unwrap(), CodePage::default()),
        bytes,
    )
}

#[test]
fn several_rows_moved_together_are_one_undo_step() {
    let (mut s, bytes) = opened();
    let parts = [
        set("monster_areas/0", "x0", "2"),
        set("ladders/0", "x", "6"),
        set("npcs/0", "points/0/x", "4"),
    ];
    assert!(s.edit_rows(&parts).unwrap().is_empty());
    let moved = svmap::read(&write(&s.doc, &bytes).unwrap()).unwrap();
    assert_eq!(
        (
            moved.areas[0].corners[0],
            moved.ladders[0][0],
            moved.npcs[0].points[0][0]
        ),
        (2.0, 6.0, 4.0)
    );
    assert!(s.undo().unwrap());
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    assert!(!s.can_undo());
}

#[test]
fn rows_added_at_the_end_and_taken_out_come_back_byte_for_byte() {
    let (mut s, bytes) = opened();
    let add = RowsEdit::Add {
        list: path("monster_areas"),
        duplicate: Some(0),
        edits: vec![FieldEdit {
            path: path("x0"),
            text: "3".to_owned(),
        }],
    };
    let portal = RowsEdit::Add {
        list: path("portals"),
        duplicate: Some(0),
        edits: vec![],
    };
    assert_eq!(s.edit_rows(&[add, portal]).unwrap(), [1, 1]);
    let grown = svmap::read(&write(&s.doc, &bytes).unwrap()).unwrap();
    assert_eq!(
        (
            grown.areas.len(),
            grown.portals.len(),
            grown.areas[1].corners[0]
        ),
        (2, 2, 3.0)
    );
    let gone = [
        RowsEdit::Remove {
            list: path("monster_areas"),
            rows: vec![1],
        },
        RowsEdit::Remove {
            list: path("portals"),
            rows: vec![1],
        },
    ];
    s.edit_rows(&gone).unwrap();
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
}

#[test]
fn a_copy_goes_after_the_last_row_not_after_the_row_it_copies() {
    // The map's gestures count on it: the copy is the list's last row, and the rows before it keep their numbers.
    let (mut s, _) = opened();
    let copy = |x0: &str| RowsEdit::Add {
        list: path("monster_areas"),
        duplicate: Some(0),
        edits: vec![FieldEdit {
            path: path("x0"),
            text: x0.to_owned(),
        }],
    };
    assert_eq!(s.edit_rows(&[copy("3")]).unwrap(), [1]);
    assert_eq!(s.edit_rows(&[copy("7"), copy("9")]).unwrap(), [2, 3]);
    let bytes = svmap::write(&sample());
    let grown = svmap::read(&write(&s.doc, &bytes).unwrap()).unwrap();
    let firsts: Vec<f32> = grown.areas.iter().map(|a| a.corners[0]).collect();
    assert_eq!(firsts[1..], [3.0, 7.0, 9.0]);
}

#[test]
fn a_refused_part_takes_the_parts_before_it_back() {
    let (mut s, bytes) = opened();
    let parts = [
        set("ladders/0", "x", "6"),
        RowsEdit::Add {
            list: path("portals"),
            duplicate: Some(0),
            edits: vec![],
        },
        // Portals are numbered by position: one in the middle is refused.
        RowsEdit::Remove {
            list: path("portals"),
            rows: vec![0],
        },
    ];
    assert!(s.edit_rows(&parts).is_err());
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    assert!(!s.can_undo());
}

#[test]
fn a_guards_point_is_added_and_taken_out_in_its_own_list() {
    let (mut s, bytes) = opened();
    let points = svmap::read(&bytes).unwrap().npcs[0].points.len();
    let add = RowsEdit::Add {
        list: path("npcs/0/points"),
        duplicate: Some(points - 1),
        edits: vec![FieldEdit {
            path: path("x"),
            text: "9".to_owned(),
        }],
    };
    assert_eq!(s.edit_rows(&[add]).unwrap(), [points]);
    let grown = svmap::read(&write(&s.doc, &bytes).unwrap()).unwrap();
    assert_eq!(grown.npcs[0].points.len(), points + 1);
    assert_eq!(grown.npcs[0].points[points][0], 9.0);
    let gone = RowsEdit::Remove {
        list: path("npcs/0/points"),
        rows: vec![points],
    };
    s.edit_rows(&[gone]).unwrap();
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
}

#[test]
fn a_refused_gesture_keeps_the_redo_step_and_leaves_the_table_clean() {
    let (mut s, bytes) = opened();
    s.set(&path("ladders/0/x"), "6").unwrap();
    assert!(s.undo().unwrap());
    assert!(!s.dirty());
    let refused = [
        set("ladders/0", "x", "7"),
        RowsEdit::Add {
            list: path("portals"),
            duplicate: Some(0),
            edits: vec![],
        },
        RowsEdit::Remove {
            list: path("portals"),
            rows: vec![0],
        },
    ];
    assert!(s.edit_rows(&refused).is_err());
    assert_eq!(write(&s.doc, &bytes).unwrap(), bytes);
    assert!(
        s.can_redo(),
        "the step undone before is still there to redo"
    );
    assert!(!s.dirty());
    // A gesture that changes nothing keeps it too.
    s.edit_rows(&[]).unwrap();
    assert!(s.can_redo());
}
