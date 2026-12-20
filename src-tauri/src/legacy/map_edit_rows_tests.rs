//! Portal and NPC rows added after the last and the last taken out, through the tab's edits: the client reads the
//! file after each, a row added and taken out leaves it byte for byte as it was, and a row that is not the last, or a
//! list that takes no rows, is refused with nothing changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::Form;

use super::super::map_edit_tests::{field, field_with, set};
use super::super::route::tests::{client_of, entry, state};
use super::{Op, ServerNpc, applied, edit_view, edited_bytes};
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
        with_server: None,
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

/// NPC `row` taken out with the server map's NPC of type 0 and id `id`.
fn remove_with(list: &str, row: usize, id: u32) -> Op {
    Op::RemoveRow {
        list: list.into(),
        row,
        held: None,
        with_server: Some(ServerNpc {
            kind: 0,
            id,
            x: 0.0,
            z: 0.0,
        }),
    }
}

/// Three NPCs of ids 1, 2 and 3, the second with a place of its own.
fn three_npcs() -> Vec<Op> {
    vec![
        append("npcs", None),
        set("npcs", 0, "id", "1"),
        append("npcs", None),
        set("npcs", 1, "id", "2"),
        set("npcs", 1, "x", "7.5"),
        append("npcs", None),
        set("npcs", 2, "id", "3"),
    ]
}

#[test]
fn an_npc_goes_from_the_middle_with_its_server_row_and_each_edit_is_proven() {
    let form = Form::World { episode8: false };
    let with = |more: Vec<Op>| [three_npcs(), more].concat();
    let ids = |b: &[u8]| -> Vec<u32> {
        let w = read_wld(b, false).unwrap();
        w.npcs.iter().map(|n| n.id).collect()
    };
    // As a save applies them: every edit proven to have changed nothing but its own row.
    let bytes = applied(form, &field(false), &with(vec![remove_with("npcs", 1, 2)])).unwrap();
    assert_eq!(ids(&bytes), [1, 3]);
    // The file is the one that never held the NPC: the rows after it moved up and nothing else changed.
    let never = [&three_npcs()[..2], &three_npcs()[5..]].concat();
    let mut never = never;
    never[3] = set("npcs", 1, "id", "3");
    assert_eq!(bytes, applied(form, &field(false), &never).unwrap());
    // The first goes the same way, and the last with or without its server row.
    let first = applied(form, &field(false), &with(vec![remove_with("npcs", 0, 1)])).unwrap();
    assert_eq!(ids(&first), [2, 3]);
    let last = applied(form, &field(false), &with(vec![remove_with("npcs", 2, 3)])).unwrap();
    assert_eq!(ids(&last), [1, 2]);
}

#[test]
fn an_npc_from_the_middle_without_its_server_row_or_with_another_is_refused() {
    let form = Form::World { episode8: false };
    let refused = |more: Vec<Op>| {
        applied(form, &field(false), &[three_npcs(), more].concat())
            .unwrap_err()
            .message
    };
    let alone = refused(vec![remove("npcs", 1)]);
    assert!(alone.contains("Only the last row of NPCs"), "{alone}");
    assert!(
        alone.contains("with its row of the server's map"),
        "{alone}"
    );
    // The server's NPC named is of another id than the row: not its other half.
    let other = refused(vec![remove_with("npcs", 1, 3)]);
    assert!(other.contains("type 0, id 2"), "{other}");
    assert!(other.contains("type 0, id 3"), "{other}");
    // No other list pairs a row with a server NPC.
    let portal = refused(vec![append("portals", None), remove_with("portals", 0, 2)]);
    assert!(portal.contains("Only an NPC"), "{portal}");
    let none = refused(vec![remove_with("npcs", 3, 2)]);
    assert!(none.contains("no row"), "{none}");
}

#[test]
fn a_remove_with_its_server_row_is_kept_as_asked_and_named_in_words() {
    let op = remove_with("npcs", 1, 2);
    let json = serde_json::to_string(&op).unwrap();
    assert_eq!(
        json,
        r#"{"op":"removeRow","list":"npcs","row":1,"withServer":{"kind":0,"id":2,"x":0.0,"z":0.0}}"#
    );
    assert_eq!(serde_json::from_str::<Op>(&json).unwrap(), op);
    // An edit kept by an older run of the studio has no such part.
    let old: Op = serde_json::from_str(r#"{"op":"removeRow","list":"npcs","row":1}"#).unwrap();
    assert_eq!(old, remove("npcs", 1));
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at) = opened(dir.path());
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    // Each edit made on the tab's reading keeps what its row held.
    let held = |op: Op| {
        let ops = [three_npcs(), vec![op]].concat();
        edit_view(&state, id, at, Some(&base), ops, None)
            .unwrap()
            .ops
    };
    let (changed, taken) = (held(set("npcs", 1, "x", "9")), held(op));
    // On the file as it is now the NPC moved first: the remove is listed in its own words, not applied.
    let ops = [changed, vec![taken[7].clone()]].concat();
    let view = edit_view(&state, id, at, None, ops, None).unwrap();
    assert_eq!(view.refused.len(), 1);
    let why = &view.refused[0].why;
    assert!(
        why.contains("taken out with its row of the server's map"),
        "{why}"
    );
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

/// Where each object row of `bytes` lies (`.wld` by Episodes 4 to 6's rule).
fn object_rows(bytes: &[u8]) -> Vec<usize> {
    use studio_formats::legacy::world_write::{Form, map};
    let m = map(Form::World { episode8: false }, bytes).unwrap();
    m.list("objects").unwrap().rows.clone()
}

/// Two ladders added to the houses' map, then the model number of object row `passed` set to `model`, outside the
/// names, so the client passes that row over: opened as a client of its own.
fn passed_over_as(
    dir: &Path,
    passed: usize,
    model: i32,
) -> (AppState, u64, usize, String, Vec<u8>) {
    let (state, id, at, base) = opened_houses(&dir.join("first"));
    let ops = vec![
        put("objects", "ladder.smod", 3.0),
        put("objects", "ladder.smod", 4.0),
    ];
    let mut bytes = edited_bytes(&state, id, at, Some(&base), ops).unwrap();
    let row = object_rows(&bytes)[passed];
    bytes[row..row + 4].copy_from_slice(&model.to_le_bytes());
    let state = super::super::route::tests::state(&dir.join("profile"));
    let client = client_of(
        &dir.join("EP4"),
        &[("world", vec![("0.wld", bytes.clone())])],
    );
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, WLD);
    let base = edit_view(&state, id, at, None, Vec::new(), None)
        .unwrap()
        .base;
    (state, id, at, base, bytes)
}

fn opened_with_passed_over(dir: &Path, passed: usize) -> (AppState, u64, usize, String, Vec<u8>) {
    passed_over_as(dir, passed, 9)
}

#[test]
fn a_new_object_file_that_would_show_a_passed_over_row_is_refused_and_one_the_list_has_is_placed() {
    let dir = tempfile::tempdir().unwrap();
    // Row 0 names file 1; the list has one name, so a new one would be file 1.
    let (state, id, at, base, bytes) = passed_over_as(dir.path(), 0, 1);
    assert_eq!(read_wld(&bytes, false).unwrap().skipped_objects, vec![0]);
    let refused = edited_bytes(
        &state,
        id,
        at,
        Some(&base),
        vec![put("objects", "rope.smod", 5.0)],
    )
    .unwrap_err();
    assert!(
        refused.message.contains("passes over names file 1"),
        "{}",
        refused.message
    );
    let placed = edited_bytes(
        &state,
        id,
        at,
        Some(&base),
        vec![put("objects", "ladder.smod", 5.0)],
    )
    .unwrap();
    let now = read_wld(&placed, false).unwrap();
    assert_eq!((now.objects.len(), now.skipped_objects), (2, vec![0]));
}

#[test]
fn an_object_after_a_passed_over_row_is_edited_on_its_own_file_row_and_the_passed_over_row_stays() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at, base, bytes) = opened_with_passed_over(dir.path(), 0);
    let was = read_wld(&bytes, false).unwrap();
    assert_eq!(
        (was.objects.len(), was.skipped_objects.clone()),
        (1, vec![0])
    );
    // The one object shown is file row 1: the studio sends that row.
    let moved = edited_bytes(
        &state,
        id,
        at,
        Some(&base),
        vec![set("objects", 1, "x", "40")],
    )
    .unwrap();
    let now = read_wld(&moved, false).unwrap();
    assert_eq!(now.objects[0].placement.position.x, 40.0);
    assert_eq!(now.skipped_objects, vec![0]);
    let rows = object_rows(&bytes);
    assert_eq!(moved[rows[0]..rows[0] + 40], bytes[rows[0]..rows[0] + 40]);
    // It is the last the client shows: taken out, the file is as before the second ladder was added.
    let gone = edited_bytes(&state, id, at, Some(&base), vec![remove("objects", 1)]).unwrap();
    assert_eq!(read_wld(&gone, false).unwrap().skipped_objects, vec![0]);
    assert_eq!(object_rows(&gone).len(), 1);
}

#[test]
fn the_last_object_shown_goes_when_only_passed_over_rows_follow_it_and_they_stay() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at, base, bytes) = opened_with_passed_over(dir.path(), 1);
    assert_eq!(read_wld(&bytes, false).unwrap().skipped_objects, vec![1]);
    let gone = edited_bytes(&state, id, at, Some(&base), vec![remove("objects", 0)]).unwrap();
    let now = read_wld(&gone, false).unwrap();
    assert_eq!((now.objects.len(), now.skipped_objects), (0, vec![0]));
    let (was, left) = (object_rows(&bytes)[1], object_rows(&gone)[0]);
    assert_eq!(gone[left..left + 40], bytes[was..was + 40]);
    // A passed-over row is not the last the client shows when a shown row follows it: still refused.
    let (state, id, at, base, _) = opened_with_passed_over(&dir.path().join("again"), 0);
    let refused =
        edited_bytes(&state, id, at, Some(&base), vec![remove("objects", 0)]).unwrap_err();
    assert!(
        refused.message.contains("Only the last row"),
        "{}",
        refused.message
    );
}

/// The top `world` folder's `.wld` files of the real clients at hand: the folder client `STUDIO_FOLDER_CLIENT` (the
/// folder holding `data\`), the EP6-era `STUDIO_EP6_DATA` and `STUDIO_NOTORIOUS_DATA` (default
/// `D:\NotoriousCaptureData`), each of the last two holding `data.sah`. A client not there is passed over.
fn real_maps() -> Vec<(String, Vec<u8>)> {
    use std::path::PathBuf;
    use studio_formats::file_name::decode_ansi;
    use studio_formats::sah::{Saf, Sah};
    let wld = |n: &str| n.to_ascii_lowercase().ends_with(".wld");
    let mut out = Vec::new();
    if let Some(dir) = std::env::var_os("STUDIO_FOLDER_CLIENT") {
        let world = Path::new(&dir).join("data").join("world");
        for e in std::fs::read_dir(&world).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if wld(&n) {
                out.push((
                    format!("folder {n}"),
                    std::fs::read(world.join(&n)).unwrap(),
                ));
            }
        }
    }
    let notorious = std::env::var_os("STUDIO_NOTORIOUS_DATA")
        .map_or_else(|| PathBuf::from(r"D:\NotoriousCaptureData"), PathBuf::from);
    let indexed = [
        (
            "ep6",
            std::env::var_os("STUDIO_EP6_DATA").map(PathBuf::from),
        ),
        ("notorious", Some(notorious)),
    ];
    for (client, dir) in indexed {
        let Some(dir) =
            dir.filter(|d| d.join("data.sah").is_file() && d.join("data.saf").is_file())
        else {
            continue;
        };
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        for (path, e) in index.files() {
            let p = decode_ansi(&path).replace('\\', "/").to_ascii_lowercase();
            if let Some(n) = p
                .strip_prefix("world/")
                .filter(|n| !n.contains('/') && wld(n))
            {
                out.push((format!("{client} {n}"), saf.read(e.offset, e.size).unwrap()));
            }
        }
    }
    out
}

/// On the real clients, every map whose objects list has rows the client passes over: the first object shown after
/// such a row (else the first shown) moved on its own file row moves that object and no other, every passed-over row
/// stays byte for byte, and no byte outside the row moved changes.
#[test]
fn on_the_real_clients_an_object_past_passed_over_rows_moves_on_its_own_file_row() {
    let maps = real_maps();
    if maps.is_empty() {
        eprintln!("skipped: no real client at hand");
        return;
    }
    let (mut tried, count) = (Vec::new(), maps.len());
    for (name, bytes) in maps {
        let Ok(was) = read_wld(&bytes, false) else {
            continue;
        };
        if was.skipped_objects.is_empty() || was.objects.is_empty() {
            continue;
        }
        let file_row = |shown: usize| {
            let mut row = shown;
            for &s in &was.skipped_objects {
                if s as usize <= row {
                    row += 1;
                }
            }
            row
        };
        let shown = (0..was.objects.len())
            .find(|&i| file_row(i) != i)
            .unwrap_or(0);
        let row = file_row(shown);
        let dir = tempfile::tempdir().unwrap();
        let state = super::super::route::tests::state(&dir.path().join("profile"));
        let client = client_of(
            &dir.path().join("EP4"),
            &[("world", vec![("0.wld", bytes.clone())])],
        );
        let id = open(&state, &client).unwrap().id;
        let at = entry(&state, id, WLD);
        let base = edit_view(&state, id, at, None, Vec::new(), None)
            .unwrap()
            .base;
        let x = was.objects[shown].placement.position.x + 7.0;
        let ops = vec![set("objects", row, "x", &x.to_string())];
        let moved = edited_bytes(&state, id, at, Some(&base), ops).unwrap();
        let now = read_wld(&moved, false).unwrap();
        assert_eq!(now.skipped_objects, was.skipped_objects, "{name}");
        for (i, (a, b)) in was.objects.iter().zip(&now.objects).enumerate() {
            match i == shown {
                true => assert_eq!(b.placement.position.x, x, "{name}: object {i}"),
                false => assert_eq!(a, b, "{name}: object {i}"),
            }
        }
        let rows = object_rows(&bytes);
        let changed = rows[row]..rows[row] + 40;
        assert_eq!(moved.len(), bytes.len(), "{name}");
        let outside = (0..bytes.len())
            .filter(|k| !changed.contains(k))
            .find(|&k| moved[k] != bytes[k]);
        assert_eq!(
            outside, None,
            "{name}: a byte outside file row {row} changed"
        );
        tried.push(format!(
            "{name}: shown {shown} is file row {row}, passed over {:?}",
            was.skipped_objects
        ));
    }
    eprintln!(
        "{count} maps; with passed-over object rows: {}\n{}",
        tried.len(),
        tried.join("\n")
    );
}

#[test]
fn an_effect_goes_from_anywhere_and_a_remove_made_on_one_row_is_not_applied_to_another() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, at, base) = opened_houses(dir.path());
    let sequences = |b: &[u8]| -> Vec<i32> {
        let w = read_wld(b, false).unwrap();
        w.effects.iter().map(|e| e.sequence).collect()
    };
    assert!(sequences(&houses()).is_empty());
    let with = |more: &[Op]| {
        let mut ops = vec![
            put("effects", "5", 1.0),
            put("effects", "6", 2.0),
            put("effects", "7", 3.0),
        ];
        ops.extend(more.iter().cloned());
        ops
    };
    let after = |more: &[Op]| edited_bytes(&state, id, at, Some(&base), with(more));
    // The middle one, then the first: the others keep their order.
    assert_eq!(sequences(&after(&[remove("effects", 1)]).unwrap()), [5, 7]);
    let two = [remove("effects", 1), remove("effects", 0)];
    assert_eq!(sequences(&after(&two).unwrap()), [7]);
    // Every one put down taken out again: the file is as it was, byte for byte.
    let all = [
        remove("effects", 2),
        remove("effects", 0),
        remove("effects", 0),
    ];
    assert_eq!(after(&all).unwrap(), houses());
    let none = after(&[remove("effects", 3)]).unwrap_err().message;
    assert!(none.contains("no row 4"), "{none}");
    // A remove keeps what its row held: once the row holds another effect, it is listed and not applied.
    let made = with(&[remove("effects", 1)]);
    let held = edit_view(&state, id, at, Some(&base), made, None)
        .unwrap()
        .ops[3]
        .clone();
    let ops = vec![put("effects", "5", 1.0), put("effects", "9", 2.0), held];
    let view = edit_view(&state, id, at, None, ops, None).unwrap();
    assert_eq!(view.refused.len(), 1);
    assert!(matches!(view.refused[0].op, Op::RemoveRow { .. }));
    let bytes = edited_bytes(&state, id, at, Some(&view.base), view.ops).unwrap();
    assert_eq!(sequences(&bytes), [5, 9]);
}
