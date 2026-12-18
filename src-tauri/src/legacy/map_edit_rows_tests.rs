//! Portal and NPC rows added after the last and the last taken out, through the tab's edits: the client reads the
//! file after each, a row added and taken out leaves it byte for byte as it was, and a row that is not the last, or a
//! list that takes no rows, is refused with nothing changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::world::read_wld;

use super::super::map_edit_tests::{field, field_with, set};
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

fn put(list: &str, name: &str, x: f32) -> Op {
    Op::Add {
        list: list.into(),
        name: name.into(),
        like: None,
        place: Some([x, 1.0, x, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]),
        held: None,
    }
}

/// Two houses, at x 1 and 2.
fn houses() -> Vec<u8> {
    field_with(false, &[b"house.smod"], &[(0, 1.0), (0, 2.0)])
}

fn opened_houses(dir: &Path) -> (AppState, u64, usize, String) {
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("EP4"), &[("world", vec![("0.wld", houses())])]);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    (state, id, at, base)
}

#[test]
fn a_place_put_down_where_asked_and_taken_out_leaves_the_file_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at, base) = opened_houses(dir.path());
    let ops = vec![put("place0", "house.smod", 12.5)];
    let bytes = edited_bytes(&state, id, at, Some(&base), ops.clone()).unwrap();
    let w = read_wld(&bytes, false).unwrap();
    let last = w.placements[0].rows.last().unwrap().placement.position;
    assert_eq!(
        (last.x, last.y, last.z, w.placements[0].rows.len()),
        (12.5, 1.0, 12.5, 3)
    );
    let mut back = ops;
    back.push(remove("place0", 2));
    assert_eq!(
        edited_bytes(&state, id, at, Some(&base), back).unwrap(),
        houses()
    );
}

#[test]
fn a_placement_goes_from_anywhere_but_an_object_only_when_last() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at, base) = opened_houses(dir.path());
    let bytes = edited_bytes(&state, id, at, Some(&base), vec![remove("place0", 0)]).unwrap();
    let rows = &read_wld(&bytes, false).unwrap().placements[0].rows;
    assert_eq!((rows.len(), rows[0].placement.position.x), (1, 2.0));
    // Two ladders, the last taken out again: as after the first.
    let one = vec![put("objects", "ladder.smod", 3.0)];
    let first = edited_bytes(&state, id, at, Some(&base), one.clone()).unwrap();
    let mut two = one.clone();
    two.extend([put("objects", "ladder.smod", 4.0), remove("objects", 1)]);
    assert_eq!(
        edited_bytes(&state, id, at, Some(&base), two).unwrap(),
        first
    );
    let mut middle = one;
    middle.extend([put("objects", "ladder.smod", 4.0), remove("objects", 0)]);
    let refused = edited_bytes(&state, id, at, Some(&base), middle)
        .unwrap_err()
        .message;
    assert!(refused.contains("Only the last row"), "{refused}");
    let nan = vec![put("place0", "house.smod", f32::NAN)];
    assert!(edited_bytes(&state, id, at, Some(&base), nan).is_err());
}

fn add_box(list: &str, names: &[&str], kind: Option<u32>) -> Op {
    Op::AddBox {
        list: list.into(),
        minimum: [1.0, -50.0, 2.0],
        maximum: [9.0, 200.0, 8.0],
        names: names.iter().map(|n| (*n).to_owned()).collect(),
        kind,
    }
}

#[test]
fn a_sound_zone_and_a_named_box_drawn_on_the_ground_are_edits_of_the_tab_and_go_again() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path());
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    let before = edited_bytes(&state, id, at, Some(&base), Vec::new()).unwrap();
    let was = read_wld(&before, false).unwrap();
    let (zone, area) = (was.sound_zones.len(), was.named_boxes.len());
    let ops = vec![
        add_box("soundZones", &["bird.wav", "wind.wav"], None),
        add_box("areas", &["Harbour"], Some(2)),
    ];
    let bytes = edited_bytes(&state, id, at, Some(&base), ops.clone()).unwrap();
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(w.sound_zones[zone].sounds.len(), 2);
    assert_eq!(
        w.sound_assets.len(),
        was.sound_assets.len() + 2 - usize::from(was.sound_assets.iter().any(|n| n == b"bird.wav"))
    );
    assert_eq!(
        (
            w.named_boxes[area].name.as_slice(),
            w.named_boxes[area].kind
        ),
        (&b"Harbour"[..], 2)
    );
    // Taken out again: the zone and the box from anywhere; the new sound name stays in its slot.
    let mut back = ops.clone();
    back.extend([remove("areas", area), remove("soundZones", zone)]);
    let gone = edited_bytes(&state, id, at, Some(&base), back).unwrap();
    assert_eq!(gone.len(), bytes.len() - 548 - 36);
    // A box before the last goes too: the one after it moves up (the save re-points the label files).
    let mut first = ops;
    first.extend([add_box("areas", &["Quay"], None), remove("areas", area)]);
    let quay = edited_bytes(&state, id, at, Some(&base), first).unwrap();
    let left = read_wld(&quay, false).unwrap().named_boxes;
    assert_eq!(left[area].name, b"Quay");
    let bad = vec![add_box("areas", &["a", "b"], None)];
    assert!(edited_bytes(&state, id, at, Some(&base), bad).is_err());
    let none = vec![add_box("portals", &["a"], None)];
    assert!(edited_bytes(&state, id, at, Some(&base), none).is_err());
}
