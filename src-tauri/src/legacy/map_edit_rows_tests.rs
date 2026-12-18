//! Portal and NPC rows added after the last and the last taken out, through the tab's edits: the client reads the
//! file after each, a row added and taken out leaves it byte for byte as it was, and a row that is not the last, or a
//! list that takes no rows, is refused with nothing changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::world::read_wld;

use super::super::map_edit_tests::{field, set};
use super::super::route::tests::{client_of, entry, state};
use super::{Op, edit_view, edited_bytes};
use crate::commands::legacy_open::open;
use crate::state::AppState;

const WLD: &str = r"world\0.wld";

fn opened(dir: &Path) -> (AppState, u64, usize) {
    let state = state(&dir.join("profile"));
    let client = client_of(
        &dir.join("EP4"),
        &[("world", vec![("0.wld", field(false))])],
    );
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    (state, id, at)
}

fn append(list: &str, like: Option<usize>) -> Op {
    Op::AppendRow {
        list: list.into(),
        like,
        held: None,
    }
}

fn remove(list: &str, row: usize) -> Op {
    Op::RemoveRow {
        list: list.into(),
        row,
        held: None,
    }
}

#[test]
fn a_new_portal_and_npc_go_after_the_last_and_take_their_values_from_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path());
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let ops = vec![
        append("npcs", None),
        set("npcs", 0, "id", "77"),
        set("npcs", 0, "x", "5.5"),
        append("npcs", Some(0)),
        append("portals", None),
        set("portals", 0, "map", "303"),
        append("portals", Some(0)),
    ];
    let bytes = edited_bytes(&state, id, at, Some(&base), ops.clone()).unwrap();
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(w.npcs.len(), 2);
    assert_eq!(w.npcs[1], w.npcs[0]);
    assert_eq!((w.npcs[1].id, w.npcs[1].position.x), (77, 5.5));
    assert_eq!(w.portals.len(), 2);
    assert_eq!(w.portals[1], w.portals[0]);
    assert_eq!(w.portals[1].destination_map, 47);
    let view = edit_view(&state, id, at, Some(&base), ops, Some("portals")).unwrap();
    assert!(view.changed);
    assert_eq!(view.rows.len(), 2);
}

#[test]
fn rows_added_then_taken_out_leave_the_file_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path());
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let ops = vec![
        append("npcs", None),
        append("portals", None),
        append("npcs", Some(0)),
        remove("npcs", 1),
        remove("portals", 0),
        remove("npcs", 0),
    ];
    let bytes = edited_bytes(&state, id, at, Some(&base), ops).unwrap();
    assert_eq!(bytes, field(false));
}

#[test]
fn a_row_not_the_last_or_a_list_without_new_rows_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path());
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let refused = |ops: Vec<Op>| {
        edited_bytes(&state, id, at, Some(&base), ops)
            .unwrap_err()
            .message
    };
    let middle = refused(vec![
        append("npcs", None),
        append("npcs", None),
        remove("npcs", 0),
    ]);
    assert!(middle.contains("Only the last row of NPCs"), "{middle}");
    let none = refused(vec![remove("portals", 0)]);
    assert!(none.contains("not the last of its 0"), "{none}");
    let other = refused(vec![append("place0", None)]);
    assert!(other.contains("only Portals and NPCs"), "{other}");
    let missing = refused(vec![append("npcs", Some(3))]);
    assert!(missing.contains("no row 3"), "{missing}");
}

#[test]
fn a_remove_made_on_one_last_row_is_not_applied_to_another() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path());
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    // Each edit made on the tab's reading keeps what its row held: an NPC of zeros.
    let held = |op: Op| {
        let ops = vec![append("npcs", None), op];
        edit_view(&state, id, at, Some(&base), ops, None)
            .unwrap()
            .ops[1]
            .clone()
    };
    let (changed, taken) = (held(set("npcs", 0, "id", "9")), held(remove("npcs", 0)));
    // On the file as it is now the NPC's id changed first: the remove is listed, not applied.
    let ops = vec![append("npcs", None), changed, taken];
    let view = edit_view(&state, id, at, None, ops, None).unwrap();
    assert_eq!(view.refused.len(), 1);
    assert!(matches!(view.refused[0].op, Op::RemoveRow { .. }));
    let npcs = |b: &[u8]| read_wld(b, false).unwrap().npcs;
    let bytes = edited_bytes(&state, id, at, Some(&view.base), view.ops).unwrap();
    assert_eq!(npcs(&bytes)[0].id, 9);
}
