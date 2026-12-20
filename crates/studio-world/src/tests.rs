#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use studio_formats::world::svmap::{self, Npc, Portal, ServerMap};

use crate::{Half, LONGEST_SNAPSHOT, MOST_SNAPSHOTS, Notes, Store, problems};

fn map(portals: &[(u32, [f32; 3])], npcs: &[(u32, u32, usize)]) -> ServerMap {
    ServerMap {
        size: 64,
        walls: vec![0; 64 * 64 / 8],
        objects: Vec::new(),
        ladders: Vec::new(),
        areas: Vec::new(),
        npcs: npcs
            .iter()
            .map(|&(kind, id, n)| Npc {
                kind,
                id,
                points: vec![[10.0, 0.0, 10.0, 0.0]; n],
            })
            .collect(),
        portals: portals
            .iter()
            .map(|&(map, at)| Portal {
                at,
                faction: 0,
                min_level: 1,
                max_level: 80,
                map,
                to: [1.0, 0.0, 1.0],
            })
            .collect(),
        respawns: Vec::new(),
        named: Vec::new(),
    }
}

/// A field of extent 2 with one building of `house.smod` at (`x`, 0, 1), as Episodes 4 to 6 write it.
fn field(x: f32) -> Vec<u8> {
    let mut w = Vec::new();
    let name = |w: &mut Vec<u8>, t: &[u8]| {
        let mut slot = [0u8; 256];
        slot[..t.len()].copy_from_slice(t);
        w.extend(slot);
    };
    w.extend(b"FLD\0");
    w.extend(2u32.to_le_bytes());
    [0u16, 100, 200, 300]
        .iter()
        .for_each(|h| w.extend(h.to_le_bytes()));
    w.extend([0u8; 4]);
    w.extend(1u32.to_le_bytes());
    name(&mut w, b"grass.tga");
    w.extend(4.0f32.to_le_bytes());
    name(&mut w, b"");
    name(&mut w, b"lake");
    w.extend(1u32.to_le_bytes());
    name(&mut w, b"house.smod");
    w.extend(1u32.to_le_bytes());
    w.extend(0u32.to_le_bytes());
    [x, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0]
        .iter()
        .for_each(|v| w.extend(v.to_le_bytes()));
    w.extend([0u8; 6 * 8]);
    w.extend([0u8; 8]);
    name(&mut w, b"0.eft");
    w.extend([0u8; 4]);
    w.extend([0u8; 12]);
    w.extend([0u8; 12 * 4]);
    for sky in [&b"sky"[..], b"", b""] {
        name(&mut w, sky);
    }
    w.extend([0u8; 9 * 4]);
    w.extend(10.0f32.to_le_bytes());
    w.extend(300.0f32.to_le_bytes());
    w
}

#[test]
fn each_save_keeps_a_copy_of_the_half_that_changed_and_says_which_row() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("map-3"));
    let first = svmap::write(&map(&[(1, [5.0, 0.0, 5.0])], &[]));
    let wld = field(1.0);
    let e = store
        .record(10, [Some(&first), Some(&wld)])
        .unwrap()
        .unwrap();
    assert!(e.server.as_ref().unwrap().first && e.client.as_ref().unwrap().first);
    assert_eq!(
        store.record(11, [Some(&first), Some(&wld)]).unwrap(),
        None,
        "nothing changed: no record"
    );

    let second = svmap::write(&map(&[(2, [5.0, 0.0, 5.0])], &[]));
    let e = store
        .record(12, [Some(&second), Some(&wld)])
        .unwrap()
        .unwrap();
    assert!(e.client.is_none(), "the client half did not change");
    let s = e.server.unwrap();
    assert_eq!(s.changes.len(), 1);
    assert_eq!(s.changes[0].list, "portals");
    assert_eq!(s.changes[0].row, Some(0));
    assert!(
        s.changes[0].words.contains("map 1 to 2"),
        "{}",
        s.changes[0].words
    );

    let moved = field(1.5);
    let e = store.record(13, [None, Some(&moved)]).unwrap().unwrap();
    let c = e.client.unwrap();
    assert_eq!(c.changes.len(), 1, "{:?}", c.changes);
    assert_eq!(c.changes[0].list, "placements 0");

    let entries = store.entries().unwrap();
    assert_eq!(entries.iter().map(|e| e.id).collect::<Vec<_>>(), [1, 2, 3]);
    let was = Store::sha_at(&entries, 1, Half::Server).unwrap();
    assert_eq!(store.copy(Half::Server, &was).unwrap(), first);
    assert_eq!(
        Store::sha_at(&entries, 2, Half::Client),
        Store::sha_at(&entries, 1, Half::Client)
    );
}

#[test]
fn a_copy_is_named_only_by_its_sha() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    assert!(store.copy(Half::Server, r"..\..\secret").is_err());
    assert!(
        store.copy(Half::Client, &"0".repeat(64)).is_err(),
        "no such copy"
    );
}

#[test]
fn notes_are_pinned_marked_done_and_taken_out() {
    let dir = tempfile::tempdir().unwrap();
    let notes = Notes::new(dir.path().to_path_buf());
    assert!(notes.add(1, 1.0, 2.0, "   ").is_err());
    assert!(notes.add(1, f32::NAN, 2.0, "here").is_err());
    assert!(notes.add(1, 1.0, 2.0, &"x".repeat(501)).is_err());
    let list = notes.add(1, 1.0, 2.0, " a wall is missing ").unwrap();
    assert_eq!(list[0].text, "a wall is missing");
    let list = notes.set(list[0].id, Some(true), false).unwrap();
    assert!(list[0].done);
    assert!(notes.set(list[0].id, None, true).unwrap().is_empty());
    assert!(notes.set(99, Some(true), false).is_err());
}

#[test]
fn problems_name_missing_maps_halves_that_disagree_and_doubled_rows() {
    let server = map(
        &[
            (1, [5.0, 0.0, 5.0]),
            (9, [5.0, 0.0, 5.0]),
            (9, [5.0, 0.0, 5.0]),
        ],
        &[(1, 7, 1), (1, 8, 0)],
    );
    let maps: BTreeSet<u32> = [1, 3].into();
    let found = problems(Some(&server), None, Some(&maps));
    let has = |rule: &str, row: usize| {
        found
            .iter()
            .any(|p| p.rule == rule && p.row == row && p.half == Half::Server)
    };
    assert!(has("portal-missing-map", 1) && has("portal-missing-map", 2));
    assert!(!has("portal-missing-map", 0));
    assert!(has("doubled", 2));
    assert!(has("npc-no-points", 1));

    let world = match studio_formats::legacy::world::read("0.wld", &field(1.0), false)
        .unwrap()
        .value
    {
        studio_formats::world::scene::WorldModel::World(w) => w,
        _ => unreachable!(),
    };
    let found = problems(Some(&server), Some(&world), None);
    assert!(
        found.iter().any(|p| p.rule == "pair-count"),
        "three server portals, no client portal"
    );
    assert!(
        found.iter().any(|p| p.rule == "pair-npc" && p.row == 0),
        "the client has no NPC 1/7"
    );
}

#[test]
fn a_hand_edited_last_id_is_refused_not_wrapped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("history.json"),
        format!(
            r#"[{{"id":{},"at":0,"server":null,"client":null}}]"#,
            u64::MAX
        ),
    )
    .unwrap();
    let store = Store::new(dir.path().to_path_buf());
    assert!(store.record(1, [Some(b"a"), None]).is_err());

    std::fs::write(
        dir.path().join("notes.json"),
        format!(
            r#"[{{"id":{},"at":0,"x":0,"z":0,"text":"t","done":false}}]"#,
            u64::MAX
        ),
    )
    .unwrap();
    assert!(
        Notes::new(dir.path().to_path_buf())
            .add(1, 1.0, 1.0, "b")
            .is_err()
    );
}

#[test]
fn a_damaged_copy_is_written_again() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    let a = store.record(1, [Some(b"aaaa"), None]).unwrap().unwrap();
    store.record(2, [Some(b"bbbb"), None]).unwrap().unwrap();
    let sha = a.server.unwrap().sha;
    let path = dir.path().join("copies").join(format!("{sha}.svmap"));
    std::fs::write(&path, b"aa").unwrap();
    assert!(store.copy(Half::Server, &sha).is_err(), "damaged");
    store.record(3, [Some(b"aaaa"), None]).unwrap().unwrap();
    assert_eq!(store.copy(Half::Server, &sha).unwrap(), b"aaaa");
}

#[test]
fn records_made_at_once_each_get_their_own_id() {
    let dir = tempfile::tempdir().unwrap();
    let store = std::sync::Arc::new(Store::new(dir.path().to_path_buf()));
    let threads: Vec<_> = (0u8..8)
        .map(|n| {
            let store = store.clone();
            std::thread::spawn(move || store.record(u64::from(n), [Some(&[n; 4]), None]).unwrap())
        })
        .collect();
    for t in threads {
        assert!(t.join().unwrap().is_some());
    }
    let entries = store.entries().unwrap();
    assert_eq!(
        entries.iter().map(|e| e.id).collect::<Vec<_>>(),
        (1..=8).collect::<Vec<_>>()
    );
    for e in &entries {
        let sha = &e.server.as_ref().unwrap().sha;
        assert!(store.copy(Half::Server, sha).is_ok());
    }
}

/// The client's field of `field` with level ground at 10 over 8 by 8 units and no placed row.
fn level_world() -> studio_formats::world::scene::World {
    let mut world = match studio_formats::legacy::world::read("0.wld", &field(1.0), false)
        .unwrap()
        .value
    {
        studio_formats::world::scene::WorldModel::World(w) => w,
        _ => unreachable!(),
    };
    world.extent = 8;
    world.heights = vec![((10.0 + 200.0) / 0.02) as u16; 5 * 5];
    world.placements.iter_mut().for_each(|l| l.rows.clear());
    world
}

fn row(index: u32, at: [f32; 3], forward: [f32; 3]) -> studio_formats::world::scene::PlacementRow {
    use studio_formats::world::codec::{Object, Vec3};
    let v = |a: [f32; 3]| Vec3 {
        x: a[0],
        y: a[1],
        z: a[2],
    };
    studio_formats::world::scene::PlacementRow {
        index,
        placement: Object {
            position: v(at),
            forward: v(forward),
            up: v([0.0, 1.0, 0.0]),
        },
    }
}

#[test]
fn placed_models_are_checked_for_rotation_twins_and_the_ground() {
    const NORTH: [f32; 3] = [0.0, 0.0, 1.0];
    let mut world = level_world();
    world.placements[2].rows = vec![
        row(0, [4.0, 10.0, 4.0], NORTH),           // 0: as it should be
        row(0, [4.01, 10.0, 4.0], NORTH),          // 1: row 0 again, a hair beside it
        row(0, [2.0, 20.0, 2.0], NORTH),           // 2: 10 above the ground
        row(0, [6.0, 2.0, 6.0], NORTH),            // 3: 8 under it
        row(0, [100.0, 10.0, 4.0], NORTH),         // 4: off the field
        row(0, [5.0, 10.0, 5.0], [0.0; 3]),        // 5: no way it faces
        row(1, [4.0, 10.0, 4.0], NORTH),           // 6: another model in row 0's place
        row(0, [4.0, 10.0, 4.0], [1.0, 0.0, 0.0]), // 7: row 0's model and place, turned a quarter
        row(0, [f32::NAN, 10.0, 4.0], NORTH),      // 8: not a number
        row(0, [4.0, 15.9, 6.0], NORTH),           // 9: 5.9 above: within what a tree may be
    ];
    // A building 30 above the ground may stand on something: not said.
    world.placements[0].rows = vec![row(0, [4.0, 40.0, 4.0], NORTH)];
    let found = problems(None, Some(&world), None);
    let of = |rule: &str| -> Vec<usize> {
        (found.iter())
            .filter(|p| p.rule == rule && p.list == "pl:2" && p.half == Half::Client)
            .map(|p| p.row)
            .collect()
    };
    assert_eq!(of("placed-twice"), [1]);
    assert_eq!(of("floating"), [2]);
    assert_eq!(of("underground"), [3]);
    assert_eq!(of("off-map"), [4]);
    assert_eq!(of("bad-rotation"), [5, 8]);
    assert!(found.iter().all(|p| p.list != "pl:0"), "{found:?}");
    let words = |rule: &str| found.iter().find(|p| p.rule == rule).unwrap().words.clone();
    assert!(
        words("floating").contains("10.0 above"),
        "{}",
        words("floating")
    );
    assert!(words("underground").contains("8.0 under"));
    assert!(words("placed-twice").contains("row 0"));

    // A dungeon has no ground to measure from: only the rotation and the twins are said.
    world.field = false;
    let found = problems(None, Some(&world), None);
    let rules: BTreeSet<&str> = found.iter().map(|p| p.rule).collect();
    assert_eq!(rules, ["bad-rotation", "placed-twice"].into());

    // Many of one kind are named up to a hundred, and the rest counted in one line that goes to the first of them.
    let mut world = level_world();
    world.placements[3].rows = (0..150)
        .map(|i| row(0, [1.0 + i as f32 * 0.04, 30.0, 4.0], NORTH))
        .collect();
    let found = problems(None, Some(&world), None);
    assert_eq!(found.len(), 101);
    let last = found.last().unwrap();
    assert_eq!((last.row, last.rule), (100, "floating"));
    assert!(last.words.starts_with("50 more"), "{}", last.words);
}

#[test]
fn a_snapshot_names_every_half_and_outlives_the_oldest_records() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    store.record(1, [Some(b"aaaa"), Some(b"wwww")]).unwrap();
    // Nothing changed since the last record: a record would keep nothing, a snapshot is still one of its own.
    assert!(
        store
            .record(2, [Some(b"aaaa"), Some(b"wwww")])
            .unwrap()
            .is_none()
    );
    let snap = store
        .snapshot(3, [Some(b"aaaa"), Some(b"wwww")], "  Before the bridge ")
        .unwrap();
    assert_eq!((snap.id, snap.name.as_str()), (2, "Before the bridge"));
    let (s, c) = (snap.server.unwrap(), snap.client.unwrap());
    assert!(s.changes.is_empty() && c.changes.is_empty() && !s.first && !c.first);
    assert_eq!(store.copy(Half::Client, &c.sha).unwrap(), b"wwww");

    // Refused with nothing written: no name, a name over the limit, more than one line, a name that is taken.
    for bad in ["  ", &"n".repeat(LONGEST_SNAPSHOT + 1), "two\nlines"] {
        assert!(store.snapshot(4, [Some(b"aaaa"), None], bad).is_err());
    }
    let taken = store.snapshot(4, [Some(b"aaaa"), None], "before the BRIDGE");
    assert!(taken.unwrap_err().contains("already a snapshot"));
    assert!(store.snapshot(4, [None, None], "Empty").is_err());
    assert_eq!(store.entries().unwrap().len(), 2);

    // The history fills: the oldest records go, the snapshot and its copies stay.
    for n in 0..=(crate::store::MOST_ENTRIES_FOR_TESTS as u32) {
        store
            .record(10 + u64::from(n), [Some(&n.to_le_bytes()), None])
            .unwrap()
            .unwrap();
    }
    let entries = store.entries().unwrap();
    assert_eq!(entries.len(), crate::store::MOST_ENTRIES_FOR_TESTS);
    assert_eq!(entries[0].name, "Before the bridge");
    assert!(entries[1..].iter().all(|e| e.name.is_empty()));
    assert_eq!(store.copy(Half::Server, &s.sha).unwrap(), b"aaaa");
    assert_eq!(store.copy(Half::Client, &c.sha).unwrap(), b"wwww");

    // Given another name, then none: it is a record like any other, and goes with the oldest.
    let named = store.name_snapshot(2, "Bridge, before").unwrap();
    assert_eq!(named[0].name, "Bridge, before");
    assert!(store.name_snapshot(3, "Not a snapshot").is_err());
    assert!(store.name_snapshot(2, "").unwrap()[0].name.is_empty());
    assert!(
        store.name_snapshot(2, "Again").is_err(),
        "it is no snapshot any more"
    );
    store.record(999, [Some(b"last"), None]).unwrap().unwrap();
    let entries = store.entries().unwrap();
    assert!(entries.iter().all(|e| e.id != 2));
    // The client's half was in that record alone: the oldest record left says what it was, and its copy stays.
    assert_eq!(entries[0].before.client.as_ref(), Some(&c.sha));
    assert_eq!(
        Store::sha_at(&entries, u64::MAX, Half::Client),
        Some(c.sha.clone())
    );
    assert_eq!(store.copy(Half::Client, &c.sha).unwrap(), b"wwww");
}

#[test]
fn a_full_history_still_knows_the_half_that_was_saved_once() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    // Both halves once, then the server's alone until the oldest records go.
    let first = store.record(1, [Some(b"s0"), Some(b"the client's map")]);
    let client = first.unwrap().unwrap().client.unwrap().sha;
    for n in 0..=(crate::store::MOST_ENTRIES_FOR_TESTS as u32) {
        store
            .record(10 + u64::from(n), [Some(&n.to_le_bytes()), None])
            .unwrap()
            .unwrap();
    }
    let entries = store.entries().unwrap();
    assert_eq!(entries.len(), crate::store::MOST_ENTRIES_FOR_TESTS);
    assert!(entries.iter().all(|e| e.client.is_none()));
    for e in &entries {
        assert_eq!(
            Store::sha_at(&entries, e.id, Half::Client),
            Some(client.clone())
        );
    }
    assert_eq!(
        store.copy(Half::Client, &client).unwrap(),
        b"the client's map"
    );
    // The oldest record left changed the server's map from the copy before it, which is kept too.
    let oldest = &entries[0];
    let was = Store::sha_before(&entries, oldest.id, Half::Server).unwrap();
    assert_ne!(was, oldest.server.as_ref().unwrap().sha);
    assert_eq!(store.copy(Half::Server, &was).unwrap(), 0u32.to_le_bytes());
    // The next save of the client's half is compared with it, not taken for a first look.
    let next = store.record(9_999, [None, Some(b"the client's map, edited")]);
    assert!(!next.unwrap().unwrap().client.unwrap().first);
}

#[test]
fn a_record_left_by_a_trim_is_never_read_from_an_older_copy() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    // A snapshot early (server W), then a save that changes the server's map (X), then saves of the client's alone.
    store.record(1, [Some(b"W"), Some(b"c0")]).unwrap();
    store
        .snapshot(2, [Some(b"W"), Some(b"c0")], "early")
        .unwrap();
    let x = store.record(3, [Some(b"X"), None]).unwrap().unwrap();
    let x = (x.id, x.server.unwrap().sha);
    let mut last = 0;
    for n in 1..=6u8 {
        let made = store.record(10 + u64::from(n), [Some(b"X"), Some(&[n; 4])]);
        last = made.unwrap().unwrap().id;
    }
    let before = store.entries().unwrap();
    let said: Vec<_> = before
        .iter()
        .filter(|e| e.id > x.0)
        .map(|e| {
            (
                e.id,
                Half::BOTH.map(|h| Store::sha_at(&before, e.id, h)),
                Half::BOTH.map(|h| Store::sha_before(&before, e.id, h)),
            )
        })
        .collect();

    // Five saves left: records 1 and 3 and the first save of the client's go; the snapshot stays.
    let after = store.trim(5).unwrap();
    assert_eq!((after.records, after.snapshots), (5, 1));
    let entries = store.entries().unwrap();
    assert!(entries.iter().all(|e| e.id != x.0));
    let kept: Vec<_> = said
        .iter()
        .filter(|(id, ..)| entries.iter().any(|e| e.id == *id))
        .collect();
    assert_eq!(kept.len(), 5);
    for (id, at, was) in kept {
        // Each record left is read as before the trim, never from the snapshot's older copy.
        assert_eq!(&Half::BOTH.map(|h| Store::sha_at(&entries, *id, h)), at);
        assert_eq!(
            &Half::BOTH.map(|h| Store::sha_before(&entries, *id, h)),
            was
        );
        for sha in at.iter().chain(was).flatten() {
            assert!(
                Half::BOTH.iter().any(|h| store.copy(*h, sha).is_ok()),
                "the copy is kept"
            );
        }
    }
    assert_eq!(Store::sha_at(&entries, last, Half::Server), Some(x.1));
    // A second trim, and the history as written and read again, say the same.
    store.record(50, [Some(b"Y"), None]).unwrap().unwrap();
    store.trim(5).unwrap();
    let entries = store.entries().unwrap();
    let oldest = entries.iter().find(|e| e.name.is_empty()).unwrap();
    for half in Half::BOTH {
        let was = Store::sha_before(&entries, oldest.id, half).unwrap();
        store.copy(half, &was).unwrap();
    }
}

#[test]
fn a_map_keeps_only_so_many_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    for n in 0..MOST_SNAPSHOTS {
        store
            .snapshot(n as u64, [Some(b"aaaa"), None], &format!("s{n}"))
            .unwrap();
    }
    let full = store.snapshot(1000, [Some(b"aaaa"), None], "one more");
    assert!(full.unwrap_err().contains("at most"));
    assert_eq!(store.entries().unwrap().len(), MOST_SNAPSHOTS);
}

#[test]
fn a_trim_keeps_the_newest_saves_every_snapshot_and_each_half_as_it_was_before_them() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    // The client's half is saved once, first; the server's twenty times after it.
    store.record(1, [None, Some(b"the client's map")]).unwrap();
    for n in 0..20u8 {
        store
            .record(10 + u64::from(n), [Some(&[n; 8]), None])
            .unwrap();
        if n == 3 {
            store
                .snapshot(50, [Some(&[n; 8]), None], "kept by name")
                .unwrap();
        }
    }
    let before = store.usage().unwrap();
    assert_eq!(
        (before.records, before.snapshots, before.copies),
        (21, 1, 21)
    );
    assert!(before.bytes >= 20 * 8);

    // Too few is refused, and nothing goes.
    assert!(
        store
            .trim(crate::LEAST_KEPT - 1)
            .unwrap_err()
            .contains("at least")
    );
    assert_eq!(store.usage().unwrap(), before);
    // More than there are: nothing goes either.
    assert_eq!(store.trim(500).unwrap(), before);

    let after = store.trim(5).unwrap();
    // The five newest saves and the snapshot; the record of the client's half is gone.
    assert_eq!((after.records, after.snapshots), (5, 1));
    // Their copies: five server maps, the snapshot's (save 3's bytes), and each half as it was before the oldest
    // save left: the server map before it, and the client's, which the next save is compared with.
    assert_eq!(after.copies, 8);
    assert!(after.bytes < before.bytes);
    let entries = store.entries().unwrap();
    assert!(entries.iter().any(|e| e.name == "kept by name"));
    assert!(entries.iter().all(|e| e.client.is_none()));
    let oldest = entries.iter().find(|e| e.name.is_empty()).unwrap();
    // The snapshot, older than every save left, is the first record after the client's went: it says what it was.
    let client = Store::sha_before(&entries, oldest.id, Half::Client).unwrap();
    assert_eq!(
        store.copy(Half::Client, &client).unwrap(),
        b"the client's map"
    );
    let server = Store::sha_before(&entries, oldest.id, Half::Server).unwrap();
    assert_eq!(store.copy(Half::Server, &server).unwrap(), [14u8; 8]);
    for e in &entries {
        for half in Half::BOTH {
            if let Some(save) = e.half(half) {
                store.copy(half, &save.sha).unwrap();
            }
        }
    }
    // A save after it is compared with the copy before, not taken for a first look.
    let next = store.record(99, [Some(&[77; 8]), Some(b"the client's map, edited")]);
    let next = next.unwrap().unwrap();
    assert!(!next.server.unwrap().first && !next.client.unwrap().first);
}
