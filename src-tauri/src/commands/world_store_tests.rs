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
