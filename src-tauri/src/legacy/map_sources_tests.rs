//! Map `n` opens from the linked server's `Map\<n>.svmap` when the client has a server folder linked that holds it, else
//! from the client's own `.svmap`; the client's `world\<n>.wld` is found either way.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::map_sources::sources;
use super::route::tests::{client_of, entry, state};
use super::server_tests::old_server;
use super::setup::choose_server;
use crate::commands::legacy_open::open;
use crate::server_maps::tests::map;

/// A client with maps 0 and 1 of its own and map 0's ground, open in a fresh state; the state, its id and the folder.
fn opened() -> (crate::state::AppState, u64, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let files = vec![
        ("0.svmap", map(8)),
        ("1.SVMAP", map(8)),
        ("0.wld", b"WLD".to_vec()),
    ];
    let sah = client_of(&dir.path().join("C"), &[("world", files)]);
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    (state, id, dir)
}

#[test]
fn without_a_linked_server_the_clients_own_map_opens() {
    let (state, id, _dir) = opened();
    let found = sources(&state, id, 0).unwrap();
    assert_eq!(found.server, None);
    assert_eq!(
        found.client_svmap,
        Some(entry(&state, id, r"world\0.svmap"))
    );
    assert_eq!(found.wld, Some(entry(&state, id, r"world\0.wld")));
    // Any case.
    assert_eq!(
        sources(&state, id, 1).unwrap().client_svmap,
        Some(entry(&state, id, r"world\1.SVMAP"))
    );
    let none = sources(&state, id, 7).unwrap();
    assert_eq!(
        (none.server, none.client_svmap, none.wld),
        (None, None, None)
    );
}

#[test]
fn a_linked_server_with_the_map_comes_before_the_client() {
    let (state, id, dir) = opened();
    let data = old_server(&dir.path().join("Server")); // holds Map\0.svmap only
    choose_server(&state, id, &data).unwrap();
    let found = sources(&state, id, 0).unwrap();
    let server = found.server.expect("the server's map 0");
    assert!(
        server.to_ascii_lowercase().ends_with(r"map\0.svmap"),
        "{server}"
    );
    // The client's own half is still named, for the map's client half.
    assert_eq!(
        found.client_svmap,
        Some(entry(&state, id, r"world\0.svmap"))
    );
    assert_eq!(found.wld, Some(entry(&state, id, r"world\0.wld")));
}

#[test]
fn a_linked_server_without_the_map_leaves_the_clients() {
    let (state, id, dir) = opened();
    choose_server(&state, id, &old_server(&dir.path().join("Server"))).unwrap();
    let found = sources(&state, id, 1).unwrap();
    assert_eq!(found.server, None);
    assert_eq!(
        found.client_svmap,
        Some(entry(&state, id, r"world\1.SVMAP"))
    );
}
