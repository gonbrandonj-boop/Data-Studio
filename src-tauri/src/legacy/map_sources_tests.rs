//! Map `n` opens from the linked server's `Map\<n>.svmap` when the client has a server folder linked that holds it, else
//! from the client's own `.svmap`; the client's `world\<n>.wld` is found either way.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::map_sources::{list, sources, staged_bytes};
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
        server
            .replace("/", r"\")
            .to_ascii_lowercase()
            .ends_with(r"map\0.svmap"),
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

/// `text` as the client's `sysmsg-uni.txt` has it: UTF-16LE after its mark.
fn sysmsg(text: &str) -> Vec<u8> {
    let mut out = vec![0xFF, 0xFE];
    out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

/// A client with maps 0 and 1 of its own, the ground of maps 0 and 5 (5 has no `.svmap`), an earlier copy's name that
/// is not map 1's ("01.wld"), and the names of maps 0 and 5 in its messages.
fn listed() -> (crate::state::AppState, u64, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let world = vec![
        ("0.svmap", map(8)),
        ("1.SVMAP", map(8)),
        ("0.wld", b"WLD".to_vec()),
        ("5.WLD", b"WLD".to_vec()),
        ("01.wld", b"WLD".to_vec()),
    ];
    // Map 0 is named by message 0x13cc (5068), map 5 by 0x13d0 (5072).
    let messages = sysmsg("5068\t\"Erina\"\r\n5072 Reikeuseu\r\n");
    let folders = [
        ("data", vec![("sysmsg-uni.txt", messages)]),
        ("world", world),
    ];
    let sah = client_of(&dir.path().join("C"), &folders);
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    (state, id, dir)
}

#[test]
fn without_a_server_the_list_is_the_clients_maps_with_their_names() {
    let (state, id, _dir) = listed();
    let rows = list(&state, id).unwrap();
    let numbers: Vec<u32> = rows.iter().map(|r| r.number).collect();
    assert_eq!(numbers, [0, 1, 5]);
    assert_eq!(rows[0].name.as_deref(), Some("Erina"));
    assert_eq!(rows[1].name, None, "message 0x13cd is not in the file");
    assert_eq!(rows[2].name.as_deref(), Some("Reikeuseu"));
    // Each row's files are the ones its map opens from.
    for row in &rows {
        assert_eq!(row.sources, sources(&state, id, row.number).unwrap());
    }
    let five = &rows[2].sources;
    assert_eq!((five.server.as_ref(), five.client_svmap), (None, None));
    assert_eq!(five.wld, Some(entry(&state, id, r"world\5.WLD")));
}

#[test]
fn a_linked_server_adds_its_maps_and_comes_first() {
    let (state, id, dir) = listed();
    let data = old_server(&dir.path().join("Server")); // holds Map\0.svmap
    std::fs::write(data.join("Map").join("9.svmap"), map(8)).unwrap();
    choose_server(&state, id, &data).unwrap();
    let rows = list(&state, id).unwrap();
    let numbers: Vec<u32> = rows.iter().map(|r| r.number).collect();
    assert_eq!(numbers, [0, 1, 5, 9]);
    for row in &rows {
        assert_eq!(row.sources, sources(&state, id, row.number).unwrap());
    }
    assert!(rows[0].sources.server.is_some(), "the server's map 0");
    assert_eq!(rows[1].sources.server, None, "the server has no map 1");
    let nine = &rows[3].sources;
    assert!(
        nine.server
            .as_deref()
            .is_some_and(|s| s.ends_with("9.svmap"))
    );
    assert_eq!((nine.client_svmap, nine.wld), (None, None));
}

#[test]
fn a_client_without_maps_lists_none() {
    let dir = tempfile::tempdir().unwrap();
    let sah = client_of(
        &dir.path().join("C"),
        &[("world", vec![("a.txt", b"x".to_vec())])],
    );
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    assert!(list(&state, id).unwrap().is_empty());
}

#[test]
fn a_staged_message_table_over_64_mib_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let small = dir.path().join("small.txt");
    std::fs::write(&small, sysmsg("5068 Erina")).unwrap();
    assert!(staged_bytes(&small).is_some());
    let large = dir.path().join("large.txt");
    std::fs::File::create(&large)
        .unwrap()
        .set_len((64 << 20) + 1)
        .unwrap();
    assert_eq!(staged_bytes(&large), None);
}
