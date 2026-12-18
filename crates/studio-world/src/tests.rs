#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use studio_formats::world::svmap::{self, Npc, Portal, ServerMap};

use crate::{Half, Notes, Store, problems};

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
