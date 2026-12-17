//! A save is judged by where its file lies, not by how it was opened;
//! key folders inside `Data`; the leftovers of a save that did not finish.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::server::{self, AT_START};
use super::server_tests::{contents, linked, put};
use super::setup::choose_server;
use super::tests::refusal;
use crate::commands::table_files::{open_file, save_file};
use crate::server_maps::tests::COUNT;
use crate::state::AppState;
use crate::test_support::steps;

/// The server's map 0 opened as Home's "Open a table file" or a drop opens it (by its path, not from the Server root),
/// its monster count set to 5.
fn opened_from_home(state: &AppState, data: &Path) -> u64 {
    let id = open_file(state, &data.join("Map").join("0.svmap"))
        .unwrap()
        .table_id;
    let mut tables = state.tables();
    tables
        .get_mut(&id)
        .unwrap()
        .session
        .set(&steps(&COUNT), "5")
        .unwrap();
    id
}

/// Key folders and files are never listed or opened, and a refusal of one names no
/// path; a folder chosen inside a `Keys` folder, or holding a key at its top, is refused without its path.
#[test]
fn key_folders_are_never_listed_opened_or_named() {
    let l = linked(Some(false));
    let listed = server::files(&l.state, l.id).unwrap();
    let all: Vec<_> = listed
        .folders
        .iter()
        .chain(listed.files.iter().map(|f| &f.path))
        .collect();
    assert!(
        all.iter()
            .all(|p| !p.contains("Keys") && !p.contains("Old")),
        "{all:?}"
    );
    for path in [
        l.data.join("Keys").join("secret.bin"),
        l.data.join("AI").join("Old").join("notes.txt"),
    ] {
        let why = refusal(server::table(&l.state, l.id, &path.display().to_string()));
        let hex = super::text::hex_page(
            &l.state,
            l.id,
            &super::text::TextAt::Server(path.display().to_string()),
            0,
        );
        assert!(
            !why.contains("secret") && !why.contains("Old") && hex.is_err(),
            "{why}"
        );
    }
    let d = l._dir.path();
    put(d, "Keys/Data/Map.ini", b"x");
    put(d, "Held/Data/Map.ini", b"x");
    put(d, "Held/Data/server.key", b"KEY");
    // A junction with an ordinary name leading into a key folder is judged by the folder Windows opens.
    super::build_guard_tests::junction(&d.join("Plain"), &d.join("Keys").join("Data"));
    for at in [
        d.join("Keys").join("Data"),
        d.join("Held").join("Data"),
        d.join("Plain"),
    ] {
        let why = refusal(choose_server(&l.state, l.id, &at));
        assert!(
            why.contains("key material") && !why.contains(&*d.to_string_lossy()),
            "{why}"
        );
    }
}

/// The files a save left when it did not finish are named under the Server root and left
/// as they are: the studio removes no file it cannot tell it made.
#[test]
fn a_saves_leftovers_are_named_and_left_as_they_are() {
    let l = linked(Some(false));
    put(&l.data, "Map/0.svmap.partial", b"half");
    put(&l.data, "AI/.studio-save-3.tmp", b"half");
    put(&l.data, "notes.partial", b"a file of someone else's");
    let before = contents(&l.data);
    let listed = server::files(&l.state, l.id).unwrap();
    assert_eq!(
        listed.leftovers,
        ["AI\\.studio-save-3.tmp", "Map\\0.svmap.partial"]
    );
    assert_eq!(contents(&l.data), before);
}

/// The words of the switch are this PC's in general.
#[test]
fn the_live_game_words_are_this_pcs_in_general() {
    let l = linked(None);
    let why = refusal(save_file(&l.state, opened_from_home(&l.state, &l.data)));
    assert!(
        why.contains("This PC runs the live game")
            && why.contains("nothing that could change a live game"),
        "{why}"
    );
    assert!(AT_START.contains("at its start"));
}
