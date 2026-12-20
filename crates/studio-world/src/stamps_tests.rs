#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;

use super::*;
use crate::{Linked, LinkedCopy};

fn rows(n: usize) -> Value {
    json!({ "server": vec![json!({ "list": "npcs" }); n], "client": [] })
}

#[test]
fn a_stamp_is_saved_then_given_versions_and_keeps_the_last_ones() {
    let dir = tempfile::tempdir().unwrap();
    let stamps = Stamps::new(dir.path().to_owned());
    assert!(stamps.list().unwrap().is_empty());
    let made = stamps.save(None, " Camp ", None, rows(1), 5).unwrap();
    assert_eq!(
        (made[0].id, made[0].name.as_str(), made[0].version),
        (1, "Camp", 1)
    );
    for k in 0..25 {
        stamps.save(Some(1), "Camp", None, rows(2), 10 + k).unwrap();
    }
    let now = &stamps.list().unwrap()[0];
    assert_eq!(now.version, 26);
    assert_eq!(now.versions.len(), VERSIONS);
    assert_eq!(now.versions.last().unwrap().version, 26);
    assert_eq!(now.versions[0].version, 7);
    let renamed = stamps.set(1, Some("Big camp"), false).unwrap();
    assert_eq!(renamed[0].name, "Big camp");
    assert!(stamps.set(1, None, true).unwrap().is_empty());
}

#[test]
fn a_stamp_says_what_it_is_and_keeps_saying_it_until_told_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let stamps = Stamps::new(dir.path().to_owned());
    let made = stamps
        .save_of_kind(None, "Mill", Some(" Village "), None, rows(1), 1)
        .unwrap();
    assert_eq!(made[0].kind.as_deref(), Some("Village"));
    // A new version that says nothing of the kind leaves it; one that names another changes it; an empty one takes
    // it away.
    let again = stamps.save(Some(1), "Mill", None, rows(2), 2).unwrap();
    assert_eq!(
        (again[0].kind.as_deref(), again[0].version),
        (Some("Village"), 2)
    );
    let camp = stamps
        .save_of_kind(Some(1), "Mill", Some("Camp"), None, rows(2), 3)
        .unwrap();
    assert_eq!(camp[0].kind.as_deref(), Some("Camp"));
    let none = stamps
        .save_of_kind(Some(1), "Mill", Some("  "), None, rows(2), 4)
        .unwrap();
    assert_eq!(none[0].kind, None);
    // One with no kind is written as it always was, and a file kept before kinds is read.
    let text = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
    assert!(!text.contains("\"kind\""), "{text}");
    assert_eq!(stamps.list().unwrap()[0].kind, None);
    // Too long a kind is refused, and nothing is saved.
    let long = "k".repeat(LONGEST_KIND + 1);
    assert!(
        stamps
            .save_of_kind(None, "Wall", Some(&long), None, rows(1), 5)
            .is_err()
    );
    assert_eq!(stamps.list().unwrap().len(), 1);
    let plain = stamps.save(None, "Wall", None, rows(1), 6).unwrap();
    assert_eq!(plain[1].kind, None);
}

#[test]
fn a_stamp_without_rows_a_name_or_a_picture_of_its_kind_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let stamps = Stamps::new(dir.path().to_owned());
    assert!(stamps.save(None, " ", None, rows(1), 0).is_err());
    assert!(stamps.save(None, "a", None, rows(0), 0).is_err());
    assert!(
        stamps
            .save(None, "a", None, json!({ "server": 1 }), 0)
            .is_err()
    );
    assert!(
        stamps
            .save(None, "a", Some("javascript:1".into()), rows(1), 0)
            .is_err()
    );
    assert!(stamps.save(Some(9), "a", None, rows(1), 0).is_err());
    assert!(
        stamps
            .save(
                None,
                "a",
                Some("data:image/png;base64,AA".into()),
                rows(1),
                0
            )
            .is_ok()
    );
}

#[test]
fn linked_copies_are_put_numbered_replaced_and_taken_off() {
    let dir = tempfile::tempdir().unwrap();
    let linked = Linked::new(dir.path().to_owned());
    let copy = LinkedCopy {
        id: 0,
        stamp: 1,
        version: 1,
        at: [1.0, 2.0, 3.0],
        turn: 1,
        rows: rows(1),
        cut: None,
    };
    linked.put(copy.clone()).unwrap();
    let put = linked
        .put(LinkedCopy {
            at: [9.0, 0.0, 9.0],
            ..copy.clone()
        })
        .unwrap();
    assert_eq!(put.iter().map(|c| c.id).collect::<Vec<_>>(), vec![1, 2]);
    let cut = linked
        .put(LinkedCopy {
            id: 2,
            cut: Some("rows taken out".into()),
            ..copy.clone()
        })
        .unwrap();
    assert_eq!(cut[1].cut.as_deref(), Some("rows taken out"));
    assert!(
        linked
            .put(LinkedCopy {
                turn: 4,
                ..copy.clone()
            })
            .is_err()
    );
    assert!(
        linked
            .put(LinkedCopy {
                at: [f32::NAN, 0.0, 0.0],
                ..copy.clone()
            })
            .is_err()
    );
    assert!(linked.put(LinkedCopy { id: 7, ..copy }).is_err());
    assert_eq!(linked.remove(1).unwrap().len(), 1);
}

/// The parts the window sends to put a stamp's NPC and monster area down (stamps/stampWrite.ts): each row after the last,
/// with every value given; a new row has no points or monsters of its own, so the stamp's are added to it. The rows
/// before are left as they were.
#[test]
fn a_stamps_server_rows_go_after_the_last_with_their_own_points_and_monsters() {
    use studio_formats::tables::session::RowsEdit;
    use studio_formats::tables::text::CodePage;
    use studio_formats::tables::{Session, server_map};
    use studio_formats::world::svmap::{self, MonsterArea, Npc, ServerMap};

    let map = ServerMap {
        size: 64,
        walls: vec![0; 64 * 64 / 8],
        objects: Vec::new(),
        ladders: Vec::new(),
        areas: vec![MonsterArea {
            corners: [1.0, 0.0, 1.0, 5.0, 2.0, 5.0],
            monsters: vec![(12, 3), (13, 1)],
        }],
        npcs: vec![Npc {
            kind: 1,
            id: 2,
            points: vec![[10.0, 0.0, 10.0, 0.0]; 2],
        }],
        portals: Vec::new(),
        respawns: Vec::new(),
        named: Vec::new(),
    };
    let mut s = Session::of(
        server_map::open(&svmap::write(&map)).unwrap(),
        CodePage::default(),
    );
    let parts: Vec<RowsEdit> = serde_json::from_value(json!([
        { "kind": "add", "list": ["npcs"], "duplicate": null, "edits": [{ "path": ["type"], "text": "3" }, { "path": ["id"], "text": "4" }] },
        { "kind": "add", "list": ["npcs", 1, "points"], "duplicate": null, "edits": [{ "path": ["x"], "text": "20" }, { "path": ["y"], "text": "1" }, { "path": ["z"], "text": "21" }, { "path": ["angle"], "text": "0.5" }] },
        { "kind": "add", "list": ["monster_areas"], "duplicate": null, "edits": [{ "path": ["x0"], "text": "30" }, { "path": ["x1"], "text": "34" }] },
        { "kind": "add", "list": ["monster_areas", 1, "monsters"], "duplicate": null, "edits": [{ "path": ["mob_id"], "text": "15" }, { "path": ["count"], "text": "6" }] }
    ]))
    .unwrap();
    s.edit_rows(&parts).unwrap();
    let saved = svmap::read(&server_map::write(&s.doc, &svmap::write(&map)).unwrap()).unwrap();
    assert_eq!(saved.npcs[1].kind, 3);
    assert_eq!(saved.npcs[1].points, vec![[20.0, 1.0, 21.0, 0.5]]);
    assert_eq!(saved.npcs[0], map.npcs[0]);
    assert_eq!(saved.areas[1].monsters, vec![(15, 6)]);
    assert_eq!(saved.areas[1].corners[0], 30.0);
    assert_eq!(saved.areas[0], map.areas[0]);
}
