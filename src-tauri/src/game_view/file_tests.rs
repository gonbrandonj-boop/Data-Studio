//! The game view in the old-client map page. The page names a world file by its open archive and entry;
//! the game draws map n from `world\<n>.wld` of the client the file is
//! in, read by the view tool from that client's data.sah or data folder with no key. Made-up clients only, in temporary
//! folders, and the fake tool of [`super::tests`].
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::GameFile;
use super::protocol::{Keys, OpenArgs};
use crate::commands::archive::canonical;
use crate::commands::legacy_open::open;
use crate::legacy::route::tests::{Folders, client_of};
use crate::state::AppState;

/// An app state with a profile of its own, where a client's change list is kept. No project is open: an old client's
/// world file opens without one.
fn state(dir: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(dir.join("profile"));
    state
}

/// The open archive `id`'s entry named `name`: the last of that name (the one the game reads), or `nth` of them.
fn entry(state: &AppState, id: u64, name: &str, nth: usize) -> usize {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    let all: Vec<usize> = (0..pack.entries().len())
        .filter(|&i| pack.display_name(i) == name)
        .collect();
    all[nth]
}

/// An old client in `dir` with `folders`, opened.
fn opened(state: &AppState, dir: &Path, folders: &Folders<'_>) -> (u64, PathBuf) {
    let sah = client_of(dir, folders);
    (open(state, &sah).unwrap().id, sah)
}

fn file(archive_id: u64, entry: usize) -> GameFile {
    GameFile { archive_id, entry }
}

/// The source and the map of a world file, or the words of its refusal.
fn source(state: &AppState, f: GameFile) -> Result<(PathBuf, u16), String> {
    super::file_source(state, f).map_err(|e| e.message)
}

/// The client's own `world\<n>.wld` is drawn from that client's data.sah, the source the tool reads with no key, with
/// no project open; the map the page sends must be the file's.
#[test]
fn an_old_clients_world_file_is_drawn_from_its_own_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (id, sah) = opened(
        &state,
        &dir.path().join("EP6"),
        &[(
            "world",
            vec![("3.wld", b"WLD".to_vec()), ("3.zon", b"ZON".to_vec())],
        )],
    );
    let three = file(id, entry(&state, id, r"world\3.wld", 0));
    let (found, map) = source(&state, three).unwrap();
    assert_eq!((canonical(&found), map), (canonical(&sah), 3));
    let args = super::file_args(&state, three, 3, [12.5, 40.0], 7).unwrap();
    assert_eq!(
        args,
        OpenArgs {
            source: found,
            keys: Keys::default(),
            map: 3,
            x: 12.5,
            z: 40.0,
            revision: 7,
            world: None,
            stand_in: None,
        }
    );
    let other = super::file_args(&state, three, 4, [0.0; 2], 8).unwrap_err();
    assert_eq!(
        other.message,
        "The page asked for map 4, but the file is map 3."
    );
}

/// The game reads map n only as `world\<n>.wld`, n a u16 written as `%d` writes it: another name, folder or number is
/// never a map it draws.
#[test]
fn only_world_n_wld_is_a_map_the_game_reads() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let files = vec![
        ("03.wld", b"A".to_vec()),
        ("70000.wld", b"B".to_vec()),
        ("+3.wld", b"C".to_vec()),
        ("3.wld.bak", b"D".to_vec()),
        ("65535.WLD", b"E".to_vec()),
    ];
    let (id, _) = opened(
        &state,
        &dir.path().join("EP5"),
        &[("WORLD", files), ("maps", vec![("3.wld", b"F".to_vec())])],
    );
    let words = |name: &str| {
        let at = entry(&state, id, name, 0);
        source(&state, file(id, at))
    };
    for name in [
        r"WORLD\03.wld",
        r"WORLD\70000.wld",
        r"WORLD\+3.wld",
        r"WORLD\3.wld.bak",
        r"maps\3.wld",
    ] {
        assert_eq!(
            words(name).unwrap_err(),
            format!(
                "The game reads a map only as world\\<number>.wld, numbered 0 to 65535 as the game writes it: this \
                 file is {name}."
            ),
            "{name}"
        );
    }
    assert_eq!(words(r"WORLD\65535.WLD").unwrap().1, 65535, "any case");
    let refused = source(&state, file(id, 999)).unwrap_err();
    assert_eq!(refused, "entry 999 is not in this archive");
}

/// Episode 8's data.sah names its root `data`, so the tool would name the map `data\world\<n>.wld`
/// and not find `world\<n>.wld`. The start hands it a stand-in pair without `data\`
/// ([`super::data_root`]), so the file is drawn from its own client, as map n.
#[test]
fn an_episode_8_root_data_is_drawn_from_its_own_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let sah = client_of(
        &dir.path().join("EP8"),
        &[("world", vec![("3.wld", b"WLD".to_vec())])],
    );
    let mut index = studio_formats::sah::Sah::read(&sah).unwrap();
    (index.version, index.root.name) = (1, b"data\0".to_vec());
    std::fs::write(&sah, index.to_bytes().unwrap()).unwrap();
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"data\world\3.wld", 0);
    let (found, map) = source(&state, file(id, at)).unwrap();
    assert_eq!((canonical(&found), map), (canonical(&sah), 3));
}

/// Of two files with one name the game reads the later: the earlier copy is refused in
/// words, the later is drawn.
#[test]
fn an_earlier_copy_the_game_does_not_read_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let (id, _) = opened(
        &state,
        &dir.path().join("EP6"),
        &[(
            "world",
            vec![("3.wld", b"OLD".to_vec()), ("3.wld", b"NEW".to_vec())],
        )],
    );
    let earlier = entry(&state, id, r"world\3.wld", 0);
    let later = entry(&state, id, r"world\3.wld", 1);
    assert_eq!(
        source(&state, file(id, earlier)).unwrap_err(),
        r"This is an earlier copy of world\3.wld, which the game does not read: it reads the later one in this client."
    );
    assert_eq!(source(&state, file(id, later)).unwrap().1, 3);
}
