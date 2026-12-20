#![allow(clippy::unwrap_used)]

use studio_formats::world::svmap;

use super::*;
use crate::server_maps::tests::{Game, MAP_2};

fn opened() -> (Game, MapRef) {
    let mut g = Game::new();
    g.state.profile = Some(g.at("profile"));
    let table_id = g.open(MAP_2).table_id;
    let map = serde_json::from_value(serde_json::json!({ "tableId": table_id })).unwrap();
    (g, map)
}

#[test]
fn the_server_maps_unsaved_edits_outlive_the_studio_and_come_back_as_an_edit_to_save() {
    let (g, m) = opened();
    assert!(!keep_server(&g.state, m).unwrap(), "no edits: nothing kept");
    g.edit(m.table_id, &["portals", "0", "map"], "4").unwrap();
    assert!(keep_server(&g.state, m).unwrap());
    // The studio stops here: the table and its edits are gone, the file on the disk is as it was.
    crate::commands::tables::close_table(&g.state, m.table_id, false).unwrap();
    let again = g.open(MAP_2).table_id;
    let m: MapRef = serde_json::from_value(serde_json::json!({ "tableId": again })).unwrap();
    let found = left(&g.state, m).unwrap();
    let server = found.server.unwrap();
    assert!(
        server
            .changes
            .iter()
            .any(|c| c.list == "portals" && c.row == Some(0)),
        "{:?}",
        server.changes
    );
    assert!(found.client.is_none() && found.server_problem.is_none());

    back_server(&g.state, m).unwrap();
    assert!(g.dirty(m.table_id), "Save writes it");
    let now = server_now(&g.state, m.table_id, false).unwrap().unwrap();
    assert_eq!(svmap::read(&now).unwrap().portals[0].map, 4);
    // It is the tab's unsaved edit again: nothing is offered twice, and a Save ends the keeping.
    assert!(left(&g.state, m).unwrap().server.is_none());
    g.save(m.table_id).unwrap();
    assert!(!keep_server(&g.state, m).unwrap());
    assert!(
        !Unsaved::new(folder(&g.state, m).unwrap()).any(),
        "saved: nothing is kept"
    );
}

#[test]
fn a_kept_server_half_is_not_brought_back_over_edits_that_are_not_saved() {
    let (g, m) = opened();
    g.edit(m.table_id, &["portals", "0", "map"], "4").unwrap();
    assert!(keep_server(&g.state, m).unwrap());
    let e = back_server(&g.state, m).unwrap_err();
    assert!(
        e.message.contains("edits that are not saved"),
        "{}",
        e.message
    );
}

#[test]
fn the_client_halfs_unsaved_edits_are_kept_listed_and_dropped() {
    let (g, m) = opened();
    let unsaved = unsaved_of(&g.state, m).unwrap();
    let kept = ClientLeft {
        at: 9,
        base: "cd".repeat(32),
        count: 2,
        draft: serde_json::json!({ "ops": [1, 2] }),
    };
    unsaved.keep_client(&kept).unwrap();
    assert_eq!(left(&g.state, m).unwrap().client, Some(kept));
    unsaved.drop_half(Half::Client).unwrap();
    assert!(left(&g.state, m).unwrap().client.is_none());
}
