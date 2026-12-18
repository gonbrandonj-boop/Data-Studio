//! The library's counts: which files are a map's world file, and (real, `STUDIO_LEGACY_SAMPLES`) a client's maps
//! counted once each, the counts kept for the next call.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use super::{art_use, is_world};
use crate::commands::legacy_open::open;
use crate::legacy::real_tests::samples;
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
