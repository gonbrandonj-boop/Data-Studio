//! A named box taken out from the middle: the save stages the map and its label files as one change, each label line
//! re-pointed to its box's new row and the box's own lines gone; Undo takes all of them back. A label file that cannot
//! be read refuses the save with its name, and nothing is staged.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::add_named_box;

use super::super::changes::Change;
use super::super::changes_tests::kept;
use super::super::map_edit_tests::field;
use super::super::route::bytes_now;
use super::super::route::tests::{client_of, entry, state};
use super::{Op, edit_view, save};
use crate::commands::legacy_open::open;
use crate::state::AppState;

const WLD: &str = r"world\0.wld";

fn utf16(text: &str) -> Vec<u8> {
    let mut b = vec![0xFF, 0xFE];
    b.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    b
}

/// A field with three named boxes, `Gate`, `Hill` and `Lake`, and the label files given.
fn opened(dir: &Path, labels: Vec<(&'static str, Vec<u8>)>) -> (AppState, u64, usize) {
    let mut wld = field(false);
    for name in [&b"Gate"[..], b"Hill", b"Lake"] {
        add_named_box(false, &mut wld, [0.0; 3], [1.0; 3], name, 0).unwrap();
    }
    let mut files = vec![("0.wld", wld)];
    files.extend(labels);
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("EP4"), &[("world", files)]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    (state, id, at)
}

fn out(row: usize) -> Op {
    Op::RemoveRow {
        list: "areas".into(),
        row,
        held: None,
    }
}

#[test]
fn a_named_box_out_of_the_middle_re_points_its_label_files_in_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("0\tGate\r\n1\tHill\r\n2\tLake\r\n")),
        ("0_USA.txt", utf16("2\tLake\r\n1\tHill")),
        ("1.txt", utf16("1\tOther map")),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let saved = save(&state, id, at, &view.seen, &view.base, vec![out(1)], None).unwrap();
    assert!(saved.message.contains("0.txt"), "{}", saved.message);
    let now = |path: &str| bytes_now(&state, id, entry(&state, id, path)).unwrap();
    let boxes = read_wld(&now(WLD), false).unwrap().named_boxes;
    assert_eq!(
        boxes.iter().map(|b| b.name.as_slice()).collect::<Vec<_>>(),
        [&b"Gate"[..], b"Lake"]
    );
    assert_eq!(now(r"world\0.txt"), utf16("0\tGate\r\n1\tLake\r\n"));
    assert_eq!(now(r"world\0_USA.txt"), utf16("1\tLake\r\n"));
    assert_eq!(
        now(r"world\1.txt"),
        utf16("1\tOther map"),
        "another map's labels stay"
    );
    // One change: the map and both label files, staged together.
    let list = kept(&state, id);
    let replaced: Vec<_> = (list.changes.iter())
        .filter(|s| matches!(s.change, Change::Replace { .. }))
        .collect();
    assert_eq!(replaced.len(), 3);
    let first = replaced[0].id;
    assert!(
        replaced
            .iter()
            .all(|s| s.id == first || s.with == Some(first))
    );
}

#[test]
fn a_label_file_that_names_no_row_refuses_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path(), vec![("0.txt", utf16("w0\tGate\r\n1\tHill"))]);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let e = save(&state, id, at, &view.seen, &view.base, vec![out(0)], None).unwrap_err();
    assert!(e.message.contains(r"world\0.txt"), "{}", e.message);
    assert!(kept(&state, id).changes.is_empty());
    // The last box out moves no row: nothing to re-point, so it saves.
    save(&state, id, at, &view.seen, &view.base, vec![out(2)], None).unwrap();
}

#[test]
fn save_as_writes_the_re_pointed_label_files_beside_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let labels = vec![
        ("0.txt", utf16("0\tGate\r\n1\tHill\r\n2\tLake\r\n")),
        ("0_USA.txt", utf16("2\tLake\r\n1\tHill")),
    ];
    let (state, id, at) = opened(dir.path(), labels);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let into = dir.path().join("out");
    std::fs::create_dir(&into).unwrap();
    // A file of that name that is not a label file is never replaced: nothing is written.
    std::fs::write(into.join("copy.txt"), b"my notes").unwrap();
    let target = into.join("copy.wld");
    let ops = || vec![out(1)];
    let e = save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap_err();
    assert!(e.message.contains("not a label file"), "{}", e.message);
    assert!(!target.exists());
    assert_eq!(std::fs::read(into.join("copy.txt")).unwrap(), b"my notes");
    std::fs::remove_file(into.join("copy.txt")).unwrap();
    let saved = save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap();
    assert!(saved.message.contains("copy_USA.txt"), "{}", saved.message);
    let boxes = read_wld(&std::fs::read(&target).unwrap(), false)
        .unwrap()
        .named_boxes;
    assert_eq!(boxes.len(), 2);
    let read = |n: &str| std::fs::read(into.join(n)).unwrap();
    assert_eq!(read("copy.txt"), utf16("0\tGate\r\n1\tLake\r\n"));
    assert_eq!(read("copy_USA.txt"), utf16("1\tLake\r\n"));
    // The client's own files stay as they were: a Save As stages nothing.
    assert!(kept(&state, id).changes.is_empty());
    // Saved again over its own label files: they are label files, so they are replaced.
    save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap();
}
