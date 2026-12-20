#![allow(clippy::unwrap_used)]

use studio_formats::world::svmap;

use super::*;
use crate::server_maps::tests::{Game, MAP_2};

/// A map of a server folder with no client: its history is kept by the folder, in the profile.
fn opened() -> (Game, MapRef) {
    let mut g = Game::new();
    g.state.profile = Some(g.at("profile"));
    let table_id = g.open(MAP_2).table_id;
    (
        g,
        MapRef {
            table_id,
            archive_id: None,
            entry: None,
        },
    )
}

#[test]
fn a_save_is_recorded_with_its_rows_and_taken_back_as_an_edit_to_save() {
    let (g, m) = opened();
    let first = record(&g.state, m).unwrap().entry.unwrap();
    assert!(first.server.as_ref().unwrap().first);
    assert!(
        record(&g.state, m).unwrap().entry.is_none(),
        "nothing changed"
    );
    let was = svmap::read(&std::fs::read(g.at(MAP_2)).unwrap())
        .unwrap()
        .portals[0]
        .map;

    g.edit(m.table_id, &["portals", "0", "map"], "4").unwrap();
    assert!(
        record(&g.state, m).unwrap().entry.is_none(),
        "edits not saved are not recorded"
    );
    g.save(m.table_id).unwrap();
    let saved = record(&g.state, m).unwrap().entry.unwrap();
    let changes = &saved.server.as_ref().unwrap().changes;
    assert!(
        changes
            .iter()
            .any(|c| c.list == "portals" && c.row == Some(0)),
        "{changes:?}"
    );

    assert!(
        take_back(&g.state, m, first.id, false).is_err(),
        "nothing before the first copy"
    );
    let back = take_back(&g.state, m, saved.id, false).unwrap();
    assert!(back.table.unwrap().dirty, "Save writes it");
    let now = server_now(&g.state, m.table_id, false).unwrap().unwrap();
    assert_eq!(svmap::read(&now).unwrap().portals[0].map, was);
    assert!(
        take_back(&g.state, m, saved.id, false).is_err(),
        "the table has edits not saved now"
    );

    let kept = g.at("profile").join(crate::edition::NAME).join("world");
    assert!(kept.exists(), "kept in the profile, never beside the map");
}

#[test]
fn a_snapshot_is_kept_by_name_with_what_was_saved_since_and_is_not_taken_back() {
    let (g, m) = opened();
    record(&g.state, m).unwrap();
    g.edit(m.table_id, &["portals", "0", "map"], "4").unwrap();
    g.save(m.table_id).unwrap();
    // The save since the last record is recorded as a save, then the snapshot as a record of its own.
    let entries = snapshot(&g.state, m, "Gate to map 4").unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Gate to map 4", "", ""], "newest first");
    let snap = &entries[0];
    assert!(snap.server.as_ref().unwrap().changes.is_empty());
    assert_eq!(
        snap.server.as_ref().unwrap().sha,
        entries[1].server.as_ref().unwrap().sha
    );
    let e = take_back(&g.state, m, snap.id, false).unwrap_err();
    assert!(e.message.contains("not a save"), "{}", e.message);
    let e = snapshot(&g.state, m, "gate to MAP 4").unwrap_err();
    assert!(e.message.contains("already a snapshot"), "{}", e.message);
    assert_eq!(store_of(&g.state, m).unwrap().1.len(), 3);
    // A refused snapshot keeps nothing: not the record of what was saved since, either.
    g.edit(m.table_id, &["portals", "0", "map"], "5").unwrap();
    g.save(m.table_id).unwrap();
    for bad in ["gate to map 4", "  "] {
        assert!(snapshot(&g.state, m, bad).is_err());
        assert_eq!(store_of(&g.state, m).unwrap().1.len(), 3);
    }
}

#[test]
fn a_save_is_taken_back_to_the_copy_before_it_after_the_saves_before_it_were_removed() {
    let (g, m) = opened();
    record(&g.state, m).unwrap();
    for to in 4..=10 {
        g.edit(m.table_id, &["portals", "0", "map"], &to.to_string())
            .unwrap();
        g.save(m.table_id).unwrap();
        record(&g.state, m).unwrap().entry.unwrap();
    }
    let (store, before) = store_of(&g.state, m).unwrap();
    assert_eq!(before.len(), 8);
    // The first look and the saves of 4 and 5 go: the save of 6 is the oldest left.
    store.trim(5).unwrap();
    let (store, entries) = store_of(&g.state, m).unwrap();
    assert_eq!(entries.len(), 5);
    let oldest = entries[0].clone();
    assert_eq!(oldest.id, before[3].id);
    // The map as that save left it, saved: the save can be taken back.
    let sha = oldest.server.as_ref().unwrap().sha.clone();
    put_back(&g.state, m, &store, &[(Half::Server, sha)], false).unwrap();
    g.save(m.table_id).unwrap();
    take_back(&g.state, m, oldest.id, false).unwrap();
    let now = server_now(&g.state, m.table_id, false).unwrap().unwrap();
    assert_eq!(
        svmap::read(&now).unwrap().portals[0].map,
        5,
        "the copy just before it, whose record is gone"
    );
}

#[test]
fn the_client_half_is_refused_while_the_tab_holds_edits_of_it() {
    let (g, m) = opened();
    let store = Store::new(folder(&g.state, m).unwrap());
    let e = store.record(1, [None, Some(b"wld")]).unwrap().unwrap();
    let sha = e.client.unwrap().sha;
    let err = put_back(&g.state, m, &store, &[(Half::Client, sha)], true).unwrap_err();
    assert_eq!(err.message, CLIENT_HELD);
}

#[test]
fn neither_half_goes_back_when_one_of_them_cannot() {
    let (g, m) = opened();
    let saved = record(&g.state, m).unwrap().entry.unwrap();
    let server = saved.server.unwrap().sha;
    let store = Store::new(folder(&g.state, m).unwrap());
    let client = store
        .record(2, [None, Some(b"wld")])
        .unwrap()
        .unwrap()
        .client
        .unwrap()
        .sha;
    let wanted = [(Half::Server, server.clone()), (Half::Client, client)];
    assert!(
        put_back(&g.state, m, &store, &wanted, false).is_err(),
        "the tab has no client's map"
    );
    let dirty = with_doc(&g.state, m.table_id, |d| Ok(d.session.dirty())).unwrap();
    assert!(!dirty, "the server half was not put back either");

    let back = put_back(&g.state, m, &store, &[(Half::Server, server)], false).unwrap();
    assert_eq!(back.applied, [Half::Server]);
    assert!(!back.partial);
}

#[test]
fn a_maps_outline_is_kept_in_the_maps_own_folder() {
    let (g, m) = opened();
    assert_eq!(
        outline_of(&g.state, m).unwrap().list().unwrap(),
        Outline::default()
    );
    let given = Outline {
        folders: vec![studio_world::Folder {
            id: 1,
            name: " Camp ".to_owned(),
            ..studio_world::Folder::default()
        }],
        group: "kind".to_owned(),
        ..Outline::default()
    };
    let kept = outline_of(&g.state, m).unwrap().set(given).unwrap();
    assert_eq!(kept.folders[0].name, "Camp");
    assert!(folder(&g.state, m).unwrap().join("outline.json").is_file());
    assert_eq!(outline_of(&g.state, m).unwrap().list().unwrap(), kept);
}
