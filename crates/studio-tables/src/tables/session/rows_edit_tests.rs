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

/// "Balance by level" (the studio's record/BalanceAdjust.tsx) writes a value of its own into each of many rows of a
/// table, an item's lowest attack and its spread among them, which are bytes of the row's record: one undo step
/// for all of them, and a row that is refused leaves every row as it was.
#[test]
fn rows_given_values_of_their_own_are_one_undo_step_or_none() {
    use super::super::create_tests::{item_file, open as open_table};
    let (mut s, ..) = open_table("Item.SData", &item_file());
    let items = path("items");
    let cells = |s: &Session| {
        let v = s.view(&items, 0, 1000, "", None, None).unwrap();
        let at = |key: &str| v.columns.iter().position(|c| c.key == key).unwrap();
        let keys = ["name", "attack", "attack_spread", "required_level"].map(at);
        let row = |r: &crate::tables::RowView| keys.map(|c| r.cells[c].text.clone());
        v.rows.iter().map(row).collect::<Vec<_>>()
    };
    let before = cells(&s);
    let named = |name: &str| before.iter().position(|r| r[0] == name).unwrap();
    let (sword, axe, bow) = (named("Short Sword"), named("Axe"), named("Bow"));
    let attack = |row: usize, least: &str, spread: &str| RowsEdit::Set {
        row: path(&format!("items/{row}")),
        edits: vec![
            FieldEdit {
                path: path("attack"),
                text: least.to_owned(),
            },
            FieldEdit {
                path: path("attack_spread"),
                text: spread.to_owned(),
            },
        ],
    };
    let parts = [
        attack(sword, "12", "3"),
        attack(axe, "40", "9"),
        set(&format!("items/{bow}"), "required_level", "15"),
    ];
    assert!(s.edit_rows(&parts).unwrap().is_empty());
    let after = cells(&s);
    assert_eq!(after[sword][1..3], ["12", "3"]);
    assert_eq!(after[axe][1..3], ["40", "9"]);
    assert_eq!(after[bow][3], "15");
    assert!(s.dirty());
    // One step holds all three rows.
    assert!(s.undo().unwrap());
    assert_eq!(cells(&s), before);
    assert!(!s.can_undo() && !s.dirty());
    assert!(s.redo().unwrap());
    assert_eq!(cells(&s), after);
    assert!(s.undo().unwrap());
    // A value that does not fit its two bytes is refused, and the row written before it is as it was.
    let refused = [attack(sword, "13", "2"), attack(axe, "70000", "0")];
    assert!(s.edit_rows(&refused).is_err());
    assert_eq!(cells(&s), before);
    assert!(!s.can_undo() && !s.dirty());
    assert!(s.can_redo(), "the step taken back before is still there");
}

/// The levels of the item file's rows, to hold a table to what it was.
fn levels(s: &Session) -> Vec<String> {
    let v = s.view(&path("items"), 0, 1000, "", None, None).unwrap();
    let at = (v.columns.iter().position(|c| c.key == "required_level")).unwrap();
    v.rows.iter().map(|r| r.cells[at].text.clone()).collect()
}

fn level(row: usize, text: &str) -> RowsEdit {
    set(&format!("items/{row}"), "required_level", text)
}

/// The undo list has 500 places. A gesture of more parts than that is still one step: one Undo takes every part
/// back, and the step made before the gesture is still there to take back after it.
#[test]
fn a_gesture_of_more_parts_than_the_undo_list_holds_is_one_step_that_takes_all_of_them_back() {
    use super::super::create_tests::{item_file, open as open_table};
    let (mut s, ..) = open_table("Item.SData", &item_file());
    let first = levels(&s);
    s.edit_rows(&[level(0, "200")]).unwrap();
    let before = levels(&s);
    // 1,300 parts over the rows, each another value than the row holds.
    let rows = before.len();
    let parts: Vec<RowsEdit> = (0..1300)
        .map(|i| level(i % rows, &(i / rows + 1).to_string()))
        .collect();
    s.edit_rows(&parts).unwrap();
    assert_ne!(levels(&s), before);
    assert!(s.undo().unwrap());
    assert_eq!(levels(&s), before, "every part, the first ones too");
    assert!(s.undo().unwrap(), "the step before the gesture");
    assert_eq!(levels(&s), first);
    assert!(!s.can_undo() && !s.dirty());
    // Refused at its last part, it leaves no part behind, however many came before it.
    let mut refused = parts;
    refused.push(level(0, "not a number"));
    let revision = s.revision();
    assert!(s.edit_rows(&refused).is_err());
    assert_eq!(levels(&s), first);
    assert!(!s.can_undo() && !s.dirty() && s.can_redo());
    assert_eq!(
        s.revision(),
        revision,
        "nothing changed: what was read before is still good"
    );
}

/// On a full undo list a gesture costs the one oldest step, as any edit does, and a refused one costs none.
#[test]
fn a_gesture_on_a_full_undo_list_pushes_one_step_off_and_a_refused_one_none() {
    use super::super::create_tests::{item_file, open as open_table};
    // A table with 500 steps: its undo list is full.
    let filled = || {
        let (mut s, ..) = open_table("Item.SData", &item_file());
        for i in 0..500 {
            s.edit_rows(&[level(0, &(i % 7 + 30).to_string())]).unwrap();
        }
        s
    };
    let first = levels(&open_table("Item.SData", &item_file()).0);
    let undo_all = |s: &mut Session| {
        let mut steps = 0;
        while s.undo().unwrap() {
            steps += 1;
        }
        steps
    };
    // Refused after more parts than the list has places: all 500 steps are still there, the table saved as it was
    // counts as saved still, and the steps lead back to the table as it was opened.
    let mut s = filled();
    let full = levels(&s);
    s.mark_saved();
    let rows = full.len();
    let mut refused: Vec<RowsEdit> = (0..600)
        .map(|i| level(1 + i % (rows - 1), &(i % 5 + 60).to_string()))
        .collect();
    refused.push(level(0, "not a number"));
    assert!(s.edit_rows(&refused).is_err());
    assert_eq!(levels(&s), full);
    assert!(!s.dirty(), "saved before, and nothing changed");
    assert_eq!(undo_all(&mut s), 500);
    assert_eq!(levels(&s), first);
    // Made: 500 steps still, the gesture the last of them; the oldest step is the one that went, so the steps lead
    // back to the table as that step left it, and no further.
    let (mut one, ..) = open_table("Item.SData", &item_file());
    one.edit_rows(&[level(0, "30")]).unwrap();
    let after_oldest = levels(&one);
    let mut s = filled();
    s.mark_saved();
    s.edit_rows(&[level(1, "9"), level(2, "8")]).unwrap();
    assert!(s.dirty());
    assert!(s.undo().unwrap());
    assert_eq!(levels(&s), full);
    assert!(!s.dirty(), "back at what was saved");
    assert!(s.redo().unwrap());
    assert_eq!(undo_all(&mut s), 500);
    assert_eq!(levels(&s), after_oldest);
}

/// What the journal is told of a gesture: one step when it is made, nothing when it is refused or changes nothing.
#[test]
fn the_journal_hears_of_a_gesture_as_one_step_and_of_a_refused_one_not_at_all() {
    use super::super::create_tests::{item_file, open as open_table};
    use crate::tables::session::{RECORD_STEP, StepSink};
    use std::sync::{Arc, Mutex};
    #[derive(Debug, Default, Clone)]
    struct Told(Arc<Mutex<Vec<Vec<u8>>>>);
    impl StepSink for Told {
        fn keep(&mut self, record: Vec<u8>) {
            self.0.lock().unwrap().push(record);
        }
    }
    let (mut s, ..) = open_table("Item.SData", &item_file());
    let told = Told::default();
    s.keep_steps(Box::new(told.clone()));
    let kinds = || -> Vec<u8> { told.0.lock().unwrap().iter().map(|r| r[0]).collect() };
    s.edit_rows(&[level(0, "9"), level(1, "8"), level(2, "7")])
        .unwrap();
    assert_eq!(kinds(), [RECORD_STEP]);
    assert!(s.keeps_steps(), "the journal is the table's again");
    assert!(
        s.edit_rows(&[level(0, "11"), level(1, "not a number")])
            .is_err()
    );
    s.edit_rows(&[]).unwrap();
    assert_eq!(kinds(), [RECORD_STEP], "refused, or no part at all");
    // After each of them the journal is the table's again: the next step is told.
    assert!(s.keeps_steps());
    s.edit_rows(&[level(2, "6")]).unwrap();
    assert_eq!(kinds(), [RECORD_STEP, RECORD_STEP]);
    assert!(s.undo().unwrap());
    // Brought back onto the file as it was opened, the one record gives the three rows, as one step.
    let record = told.0.lock().unwrap()[0].clone();
    let (mut other, ..) = open_table("Item.SData", &item_file());
    let was = levels(&other);
    other.bring_back(&record).unwrap();
    assert_eq!(levels(&other), levels(&s));
    assert!(other.undo().unwrap());
    assert_eq!(levels(&other), was);
    assert!(!other.can_undo());
}
