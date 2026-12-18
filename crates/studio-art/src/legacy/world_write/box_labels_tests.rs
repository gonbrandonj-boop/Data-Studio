#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::box_labels::{is_label_of, moved_rows, relabel};

fn utf16(text: &str) -> Vec<u8> {
    let mut b = vec![0xFF, 0xFE];
    b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    b
}

#[test]
fn label_files_are_the_maps_own_txt_and_its_language_copies() {
    assert!(is_label_of("world/0.wld", "world/0.txt"));
    assert!(is_label_of("World\\0.WLD", "world/0_USA.txt"));
    assert!(!is_label_of("world/0.wld", "world/10_USA.txt"));
    assert!(!is_label_of("world/0.wld", "world/01.txt"));
    assert!(!is_label_of("world/0.wld", "other/0.txt"));
    assert!(!is_label_of("world/0.wld", "world/0.svmap"));
}

#[test]
fn rows_after_the_one_taken_out_move_up_and_its_lines_go() {
    // Box 1 of 4 out; a box added after does not move them.
    let moved = moved_rows(4, [(true, 0), (false, 1)]);
    assert_eq!(moved, [Some(0), None, Some(1), Some(2)]);
    let was = utf16("0\tGate\r\n1\tGone\r\n2\tHill\r\n 3\tLake\r\n\r\n9\tPast\r\n3\tLake again");
    let now = relabel(&was, &moved).unwrap().unwrap();
    assert_eq!(
        now,
        utf16("0\tGate\r\n1\tHill\r\n 2\tLake\r\n\r\n9\tPast\r\n2\tLake again")
    );
}

#[test]
fn nothing_moved_writes_nothing_and_unreadable_files_are_refused() {
    let file = utf16("0\tGate\r\n1\tHill");
    assert_eq!(relabel(&file, &moved_rows(2, [(true, 0)])).unwrap(), None);
    assert!(relabel(b"0\tGate", &moved_rows(2, [(false, 0)])).is_err());
    assert!(relabel(&utf16("Gate\t0"), &moved_rows(2, [(false, 0)])).is_err());
    assert!(relabel(&utf16("-1\tGate"), &moved_rows(2, [(false, 0)])).is_err());
}

#[test]
fn a_removed_added_box_moves_no_label() {
    // Added after the last, then taken out again: every row is where it was.
    assert_eq!(moved_rows(2, [(true, 0), (false, 2)]), [Some(0), Some(1)]);
}
