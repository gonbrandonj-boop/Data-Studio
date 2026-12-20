//! "Apply them to the file as it is now" re-applies the tab's edits to a file that changed under
//! them only where each edit's row (or name) still holds the bytes it was made against. The rest are refused in words
//! that name the edit, and kept listed; nothing is written to another row.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::crypto::sha256;

use super::map_edit::{self, Also, EditView, Op};
use super::map_edit_tests::{field_with, set};
use super::route::tests::{client_of, entry, state};
use super::tables::{Part, stage_files};
use crate::commands::legacy_open::open;
use crate::state::AppState;

const WLD: &str = r"world\0.wld";
const FILES: [&[u8]; 2] = [b"house.smod", b"barn.smod"];
/// Buildings A, B and C: rows 0, 1 and 2, at x 1, 2 and 3.
const ROWS: [(u32, f32); 3] = [(0, 1.0), (1, 2.0), (0, 3.0)];

/// A client whose `world\0.wld` is `wld`, open in a state, and the file's entry.
fn opened(dir: &Path, wld: Vec<u8>) -> (AppState, u64, usize) {
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("EP4"), &[("world", vec![("0.wld", wld)])]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    (state, id, at)
}

/// `ops` made on the file as the client holds it (the tab's own reading, with its base), then the file changed under
/// them to `after` (in the change list, as another tab's save does), then "Apply them to the file as it is now": the
/// reading without a base, as the Edit view sends it. The edits as the tab kept them, and that last view.
fn applied_after_a_change(
    files: &[&[u8]],
    rows: &[(u32, f32)],
    ops: Vec<Op>,
    after: Vec<u8>,
) -> (Vec<Op>, EditView) {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path(), field_with(false, files, rows));
    let base = map_edit::edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let kept = map_edit::edit_view(&state, id, at, Some(&base), ops, None)
        .unwrap()
        .ops;
    let was = sha256(&super::route::bytes_now(&state, id, at).unwrap());
    stage_files(
        &state,
        id,
        vec![Part {
            entry: at,
            was,
            bytes: after,
        }],
    )
    .unwrap();
    let stale = map_edit::edit_view(&state, id, at, Some(&base), kept.clone(), None).unwrap_err();
    assert!(stale.message.contains("changed since its edits began"));
    // The advice fits a change made by this tab's own save too.
    assert!(
        !stale.message.contains("close the tab") && stale.message.contains("the edits are kept"),
        "{}",
        stale.message
    );
    let view = map_edit::edit_view(&state, id, at, None, kept.clone(), Some("place0")).unwrap();
    (kept, view)
}

/// A move in 3D as the view sends it: x and z of row `row`, one edit.
fn moved(row: usize, x: &str, z: &str) -> Op {
    Op::Set {
        list: "place0".into(),
        row,
        column: "x".into(),
        value: x.into(),
        also: vec![Also {
            column: "z".into(),
            value: z.into(),
        }],
        held: None,
        was: Vec::new(),
    }
}

fn renamed(at: usize, name: &str) -> Op {
    Op::Rename {
        names: "place0".into(),
        at,
        name: name.into(),
        held: None,
        was: None,
    }
}

/// Each row's file and x, as the view shows them.
fn shown(view: &EditView) -> Vec<(&str, &str)> {
    (view.rows.iter())
        .map(|r| (r[0].as_str(), r[1].as_str()))
        .collect()
}

#[test]
fn a_typed_edit_and_a_3d_move_whose_rows_still_hold_their_bytes_apply_as_before() {
    let ops = vec![set("place0", 1, "x", "7"), moved(2, "8", "-3")];
    // Another tab moved building A: rows 1 and 2 are as they were.
    let after = field_with(false, &FILES, &[(0, 5.0), (1, 2.0), (0, 3.0)]);
    let (kept, view) = applied_after_a_change(&FILES, &ROWS, ops, after);
    // The first reading kept what each row held, and the tab sends it back.
    let sent = serde_json::to_value(&kept).unwrap();
    assert!(sent[0]["held"].is_string() && sent[1]["held"].is_string());
    assert!(view.refused.is_empty(), "{:?}", view.refused);
    assert_eq!(view.ops, kept);
    assert_eq!(shown(&view), [("0", "5"), ("1", "7"), ("0", "8")]);
    assert_eq!(view.rows[2][3], "-3");
}

#[test]
fn a_row_added_or_taken_out_before_an_edits_row_refuses_it_and_keeps_it_listed() {
    for after in [
        // A building added before A: row 1 is A now.
        vec![(1, 9.0), (0, 1.0), (1, 2.0), (0, 3.0)],
        // A taken out: row 1 is C now, and there is no row 2.
        vec![(1, 2.0), (0, 3.0)],
    ] {
        let ops = vec![set("place0", 1, "x", "7"), moved(2, "8", "-3")];
        let (kept, view) =
            applied_after_a_change(&FILES, &ROWS, ops, field_with(false, &FILES, &after));
        assert!(view.ops.is_empty(), "{:?}", view.ops);
        assert_eq!(view.refused.len(), 2);
        let refused: Vec<Op> = view.refused.iter().map(|r| r.op.clone()).collect();
        assert_eq!(refused, kept);
        // Each names its row and its typed values, so it can be typed again; no number that matches
        // nothing on screen.
        let why = &view.refused[0].why;
        assert!(
            why.starts_with("Row 1 of ") && why.contains(r#": X "7" (was "2"). Not applied:"#),
            "{why}"
        );
        let why = &view.refused[1].why;
        assert!(
            why.starts_with("Row 2 of ")
                && why.contains(r#": X "8" (was "3"), Z "-3" (was "1"). Not applied:"#),
            "{why}"
        );
        assert!(!why.contains("Edit "), "{why}");
        // Nothing was written: the file is as the other tab left it.
        assert!(!view.changed);
        let x: Vec<String> = after.iter().map(|r| r.1.to_string()).collect();
        assert_eq!(
            view.rows.iter().map(|r| r[1].clone()).collect::<Vec<_>>(),
            x
        );
    }
}

#[test]
fn a_value_changed_on_an_edits_own_row_refuses_it() {
    // B's x changed under an edit of B's y.
    let ops = vec![set("place0", 1, "y", "4")];
    let after = field_with(false, &FILES, &[(0, 1.0), (1, 2.5), (0, 3.0)]);
    let (kept, view) = applied_after_a_change(&FILES, &ROWS, ops, after);
    assert!(view.ops.is_empty() && !view.changed);
    assert_eq!(view.refused.len(), 1);
    assert_eq!(view.refused[0].op, kept[0]);
    assert!(
        view.refused[0].why.contains("no longer holds"),
        "{}",
        view.refused[0].why
    );
    assert_eq!(view.rows[1][2], "0");
}

#[test]
fn a_mix_applies_the_edits_that_match_and_refuses_the_rest_losing_none() {
    let ops = vec![
        set("place0", 0, "x", "5"),
        set("place0", 1, "y", "4"),
        renamed(0, "hut.smod"),
        renamed(1, "shed.smod"),
        moved(2, "8", "-3"),
    ];
    // B moved and the barn renamed by another tab; A, C and the house are as they were.
    let after = field_with(
        false,
        &[b"house.smod", b"stable.smod"],
        &[(0, 1.0), (1, 2.5), (0, 3.0)],
    );
    let (kept, view) = applied_after_a_change(&FILES, &ROWS, ops, after);
    assert_eq!(
        view.ops,
        [kept[0].clone(), kept[2].clone(), kept[4].clone()]
    );
    let refused: Vec<Op> = view.refused.iter().map(|r| r.op.clone()).collect();
    assert_eq!(refused, [kept[1].clone(), kept[3].clone()]);
    let why = &view.refused[0].why;
    assert!(
        why.starts_with(r#"Row 1 of "#) && why.contains(r#": Y "4" (was "0"). Not applied:"#),
        "{why}"
    );
    let why = &view.refused[1].why;
    assert!(
        why.starts_with(r#"Name 1 of "#)
            && why.contains(r#": renamed "shed.smod" (was "barn.smod"). Not applied:"#),
        "{why}"
    );
    assert_eq!(view.ops.len() + view.refused.len(), kept.len());
    assert_eq!(shown(&view), [("0", "5"), ("1", "2.5"), ("0", "8")]);
    assert_eq!(view.rows[1][2], "0");
    let names = &view.names.iter().find(|n| n.key == "place0").unwrap().names;
    assert_eq!(names, &["hut.smod", "stable.smod"]);
    // Each says the edit stays listed, so nothing typed is lost.
    assert!(
        view.refused
            .iter()
            .all(|r| r.why.contains("It stays listed"))
    );
}

/// An edit that reaches the file with no base, before its row was ever read, is not
/// written where the file as it is now has that row number: the studio cannot tell it is the row the user saw. It is
/// refused with its value, and kept listed.
#[test]
fn an_edit_never_read_on_the_file_it_was_made_on_is_refused_not_filled_from_the_file_as_it_is_now()
{
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path(), field_with(false, &FILES, &ROWS));
    let typed = set("place0", 1, "x", "7.25");
    let view =
        map_edit::edit_view(&state, id, at, None, vec![typed.clone()], Some("place0")).unwrap();
    assert!(view.ops.is_empty() && !view.changed);
    assert_eq!(view.refused.len(), 1);
    assert_eq!(view.refused[0].op, typed);
    let why = &view.refused[0].why;
    assert!(
        why.starts_with("Row 1 of ") && why.contains(r#"X "7.25""#),
        "{why}"
    );
    assert!(why.contains("which reading of the file"), "{why}");
    // With the base of the reading it was made on, it applies, and keeps what its row held.
    let based = map_edit::edit_view(
        &state,
        id,
        at,
        Some(&view.base),
        vec![typed],
        Some("place0"),
    )
    .unwrap();
    assert!(based.refused.is_empty());
    assert_eq!(based.rows[1][1], "7.25");
    // A heights edit and a file added at 0 have no row: they apply with no base, as before.
    let add = Op::Add {
        list: "place0".into(),
        name: "shed.smod".into(),
        like: None,
        place: None,
        held: None,
    };
    let view = map_edit::edit_view(&state, id, at, None, vec![add], Some("place0")).unwrap();
    assert!(view.refused.is_empty() && view.changed);
}

/// "Edit N" in a refusal counts the edits the tab still keeps, as the screen does: one moved to the
/// refused list before it is not counted.
#[test]
fn a_refusal_numbers_the_edit_among_the_kept_ones() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path(), field_with(false, &FILES, &ROWS));
    let base = map_edit::edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let ops = vec![set("place0", 1, "y", "4"), set("place0", 0, "file", "1")];
    let kept = map_edit::edit_view(&state, id, at, Some(&base), ops, None)
        .unwrap()
        .ops;
    // Another tab took the barn out: row 1 changed, row 0 did not, and there is no file 1 now.
    let after = field_with(false, &[b"house.smod"], &[(0, 1.0), (0, 2.5), (0, 3.0)]);
    let was = sha256(&super::route::bytes_now(&state, id, at).unwrap());
    stage_files(
        &state,
        id,
        vec![Part {
            entry: at,
            was,
            bytes: after,
        }],
    )
    .unwrap();
    let refused = map_edit::edit_view(&state, id, at, None, kept, None).unwrap_err();
    assert!(
        refused.message.starts_with("Edit 1 was refused"),
        "{}",
        refused.message
    );
}

#[test]
fn an_edit_keeps_what_it_took_the_place_of_from_its_first_reading() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path(), field_with(false, &FILES, &ROWS));
    let base = map_edit::edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let ops = vec![
        set("place0", 1, "x", "7"),
        moved(2, "8", "-3"),
        renamed(1, "shed.smod"),
        // The same value set again: what it took the place of is the 7 typed before it, not the file's 2.
        set("place0", 1, "x", "9"),
    ];
    let kept = map_edit::edit_view(&state, id, at, Some(&base), ops, None)
        .unwrap()
        .ops;
    let sent = serde_json::to_value(&kept).unwrap();
    assert_eq!(sent[0]["was"], serde_json::json!(["2"]));
    assert_eq!(sent[1]["was"], serde_json::json!(["3", "1"]));
    assert_eq!(sent[2]["was"], serde_json::json!("barn.smod"));
    assert_eq!(sent[3]["was"], serde_json::json!(["7"]));
    // Sent back, they are kept as they are: no later reading fills them again.
    let again = map_edit::edit_view(&state, id, at, Some(&base), kept.clone(), None).unwrap();
    assert_eq!(again.ops, kept);
    // An edit the tab kept before the studio kept these still reads.
    let older: Op =
        serde_json::from_str(r#"{"op":"set","list":"place0","row":0,"column":"x","value":"4"}"#)
            .unwrap();
    assert!(matches!(older, Op::Set { ref was, .. } if was.is_empty()));
}

/// A field with one NPC, and where its row begins.
fn with_an_npc() -> (Vec<u8>, usize) {
    use studio_formats::legacy::world_write::{self as ww, Form, rows_npc};
    let mut wld = field_with(false, &FILES, &ROWS);
    rows_npc::append_npc(false, &mut wld, 1, 5, [1.0, 0.0, 1.0], 0.5).unwrap();
    let form = Form::World { episode8: false };
    let row = ww::map(form, &wld).unwrap().list("npcs").unwrap().rows[0];
    (wld, row)
}

#[test]
fn a_byte_of_an_edits_row_that_no_column_names_ties_the_edit_too() {
    // The NPC's bytes 20 to 23 are in its row and in none of its columns.
    let (wld, row) = with_an_npc();
    let mut after = wld.clone();
    after[row + 21] ^= 0x40;
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path(), wld.clone());
    let base = map_edit::edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let ops = vec![set("npcs", 0, "id", "9")];
    let kept = map_edit::edit_view(&state, id, at, Some(&base), ops.clone(), None)
        .unwrap()
        .ops;
    let was = sha256(&super::route::bytes_now(&state, id, at).unwrap());
    let part = Part {
        entry: at,
        was,
        bytes: after,
    };
    stage_files(&state, id, vec![part]).unwrap();
    let view = map_edit::edit_view(&state, id, at, None, kept.clone(), None).unwrap();
    assert!(view.ops.is_empty() && !view.changed);
    assert!(
        view.refused[0].why.contains("no longer holds"),
        "{}",
        view.refused[0].why
    );
    // An edit kept before the row's whole bytes were counted holds the SHA-256 of its values alone: it still
    // applies where those are as they were.
    let Op::Set { held, .. } = &kept[0] else {
        panic!()
    };
    let whole = held.clone().unwrap();
    let values: Vec<u8> = [
        &wld[row..row + 4],
        &wld[row + 4..row + 8],
        &wld[row + 8..row + 20],
    ]
    .iter()
    .flat_map(|v| v.chunks(4))
    .flat_map(|v| [&4usize.to_le_bytes()[..], v].concat())
    .collect();
    let older = hex::encode(sha256(&values));
    assert_ne!(whole, older);
    let mut op = ops[0].clone();
    if let Op::Set { held, .. } = &mut op {
        *held = Some(older);
    }
    let view = map_edit::edit_view(&state, id, at, None, vec![op], Some("npcs")).unwrap();
    assert!(view.refused.is_empty(), "{:?}", view.refused);
    assert_eq!(view.rows[0][1], "9");
}

/// A map with bytes after its last list, and one kept under a name that is no map's: the first is shown with the
/// reason and takes no edit (none is tried on it, so nothing can be written); the second is a map by its first bytes
/// and is edited as one.
#[test]
fn a_map_with_a_tail_is_shown_and_never_edited_and_a_map_under_another_name_is_edited() {
    let dir = tempfile::tempdir().unwrap();
    let mut tailed = field_with(false, &FILES, &ROWS);
    tailed.extend([9u8; 5]);
    let state = state(&dir.path().join("profile"));
    let files = vec![
        ("0.wld", tailed.clone()),
        ("0.old", field_with(false, &FILES, &ROWS)),
    ];
    let client = client_of(&dir.path().join("EP4"), &[("world", files)]);
    let id = open(&state, &client).unwrap().id;

    let at = entry(&state, id, WLD);
    let shown = crate::commands::legacy_maps::open_map(&state, id, at).unwrap();
    let why = shown.read_only.clone().unwrap();
    assert!(why.contains("holds 5 bytes after its last list"), "{why}");
    assert_eq!(shown.notes, std::slice::from_ref(&why));
    for ops in [Vec::new(), vec![set("place0", 0, "x", "7")]] {
        let refused = map_edit::edit_view(&state, id, at, None, ops.clone(), None).unwrap_err();
        assert!(
            refused
                .message
                .contains("is shown, not edited, and nothing was changed.")
                && refused.message.ends_with(&why),
            "{}",
            refused.message
        );
        let refused = map_edit::save(&state, id, at, "", &shown.sha256, ops, None).unwrap_err();
        assert!(
            refused.message.contains("is shown, not edited"),
            "{}",
            refused.message
        );
    }
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), tailed);

    let other = entry(&state, id, r"world\0.old");
    let read = crate::commands::legacy_maps::open_map(&state, id, other).unwrap();
    assert_eq!(read.read_only, None);
    let ops = vec![set("place0", 0, "x", "7")];
    let view =
        map_edit::edit_view(&state, id, other, Some(&read.sha256), ops, Some("place0")).unwrap();
    assert!(view.changed && view.refused.is_empty());
    assert_eq!(view.rows[0][1], "7");
}
