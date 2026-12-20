//! The library's counts: which files are a map's world file, and (real, `STUDIO_LEGACY_SAMPLES`) a client's maps
//! counted once each, the counts kept for the next call.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use super::{art_maps, art_use, is_world};
use crate::commands::legacy_open::open;
use crate::legacy::map_edit_tests::field_with;
use crate::legacy::real_tests::samples;
use crate::legacy::route::tests::{client_of, state};
use crate::state::AppState;

#[test]
fn only_a_maps_own_world_file_is_counted() {
    for yes in [r"world\0.wld", r"World\12.WLD", r"data\world\3.wld"] {
        assert!(is_world(yes), "{yes}");
    }
    for no in [
        r"world\0.zon",
        r"world\.wld",
        r"world\sub\1.wld",
        r"other\1.wld",
        "1.wld",
    ] {
        assert!(!is_world(no), "{no}");
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn a_real_clients_maps_are_counted_once_and_kept() {
    let Some(dir) = samples() else { return };
    let sah = dir.join("data.sah");
    if !sah.is_file() {
        return;
    }
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    let id = open(&state, &sah).unwrap().id;
    let first = art_use(&state, id).unwrap();
    assert!(first.maps > 0, "no map read: {:?}", first.unread);
    let models = first.lists.get("place0").unwrap();
    // Every count is at least one and at most the maps read.
    assert!(models.values().all(|&n| n >= 1 && n as usize <= first.maps));
    assert!(Arc::ptr_eq(&first, &art_use(&state, id).unwrap()));
}

#[test]
fn the_maps_that_name_a_file_are_found_by_its_name_in_its_own_list() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let at = &[(0, 1.0)];
    let folders = [(
        "world",
        vec![
            ("0.wld", field_with(false, &[b"house.smod"], at)),
            (
                "1.wld",
                field_with(false, &[b"Tower.smod", b"HOUSE.SMOD"], at),
            ),
            ("2.wld", field_with(false, &[b"tower.smod"], at)),
        ],
    )];
    let id = open(&state, &client_of(&dir.path().join("EP4"), &folders))
        .unwrap()
        .id;
    let maps = |list: &str, name: &str| art_maps(&state, id, list, name).unwrap();
    assert_eq!(
        maps("place0", "House.smod"),
        [r"world\0.wld", r"world\1.wld"]
    );
    assert_eq!(
        maps("place0", "tower.SMOD"),
        [r"world\1.wld", r"world\2.wld"]
    );
    // Another list's names, a file no map names, and a list that is none.
    assert!(maps("place1", "house.smod").is_empty());
    assert!(maps("place0", "barn.smod").is_empty());
    assert!(maps("portals", "house.smod").is_empty());
    assert_eq!(
        art_use(&state, id).unwrap().lists["place0"]["house.smod"],
        2
    );
}
