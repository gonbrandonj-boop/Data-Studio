//! An open client's asset index: made once, kept, made again when the change list moves; and its summary. On a small
//! client made here, and (real, `STUDIO_LEGACY_SAMPLES`) on the real ones when they are there.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use studio_formats::archive::assets::Category;

use super::{assets_of, summary};
use crate::commands::legacy_open::open;
use crate::legacy::real_tests::samples;
use crate::legacy::route::tests::{client_of, state};

/// A client whose terrain detail folder is spelled in two ways, with a `grass.dds` there and in two other folders.
/// Its files are `size` bytes long, a size of its own for each test: what is kept of a client is kept for the whole
/// program by the client's number and its index, and the tests run at once, each in a state of its own whose first
/// client has the same number. Two tests with the same client would be counted under one change list, and the one
/// asked second would never see its own list move (the first test below failed so in some runs of the whole suite).
fn client(dir: &std::path::Path, size: usize) -> std::path::PathBuf {
    let file = |name: &'static str| (name, vec![1u8; size]);
    let folders = [
        ("world", vec![file("0.wld")]),
        (r"Terrain\Detail", vec![file("grass.dds"), file("rock.dds")]),
        (r"terrain\DETAIL", vec![file("sand.dds")]),
        (r"Entity\Texture", vec![file("Grass.DDS"), file("wall.dds")]),
        ("Etc", vec![file("grass.dds")]),
    ];
    client_of(dir, &folders)
}

#[test]
fn the_index_is_made_once_for_the_client_and_again_when_its_change_list_moves() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"), 3))
        .unwrap()
        .id;
    let first = assets_of(&state, id).unwrap();
    assert!(Arc::ptr_eq(&first, &assets_of(&state, id).unwrap()));
    assert_eq!(first.count(Category::TerrainDetail), 3);
    // A change staged writes the client's change list: the next asking indexes the client again.
    let seen = hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    crate::legacy::changes::delete(&state, id, &seen, &[0], &[]).unwrap();
    let second = assets_of(&state, id).unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
    assert!(Arc::ptr_eq(&second, &assets_of(&state, id).unwrap()));
    assert_eq!(second.count(Category::TerrainDetail), 3);
    // So does a save or a close, which the app counts itself.
    state.bump_change_generation();
    let third = assets_of(&state, id).unwrap();
    assert!(!Arc::ptr_eq(&second, &third));
    // A client that is not open has no index.
    assert!(assets_of(&state, id + 1000).is_err());
}

#[test]
fn calls_at_once_wait_for_one_index() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"), 4))
        .unwrap()
        .id;
    let made: Vec<_> = std::thread::scope(|s| {
        let asking: Vec<_> = (0..8)
            .map(|_| s.spawn(|| assets_of(&state, id).unwrap()))
            .collect();
        asking.into_iter().map(|a| a.join().unwrap()).collect()
    });
    assert!(made.iter().all(|index| Arc::ptr_eq(index, &made[0])));
}

#[test]
fn the_summary_says_each_categorys_spellings_and_counts_and_the_names_in_more_than_one_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("EP4"), 5))
        .unwrap()
        .id;
    let s = summary(&state, id).unwrap();
    assert_eq!(s.files, 7);
    let of = |category: Category| {
        (s.categories.iter())
            .find(|c| c.category == category)
            .unwrap()
    };
    let detail = of(Category::TerrainDetail);
    assert_eq!(
        (detail.folder.as_str(), detail.files),
        (r"Terrain\Detail", 3)
    );
    let spelled: Vec<(&str, usize)> = (detail.spellings.iter())
        .map(|s| (s.path.as_str(), s.files))
        .collect();
    assert_eq!(spelled, [(r"Terrain\Detail", 2), (r"terrain\DETAIL", 1)]);
    assert_eq!(of(Category::World).files, 1);
    assert_eq!(of(Category::EntityTexture).files, 2);
    assert!(of(Category::Water).spellings.is_empty());
    assert_eq!(s.duplicate_names, 1);
    assert_eq!(s.duplicates[0].name, "grass.dds");
    assert_eq!(
        s.duplicates[0].paths,
        [
            r"Terrain\Detail\grass.dds",
            r"Entity\Texture\Grass.DDS",
            r"Etc\grass.dds"
        ]
    );
    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["duplicateNames"], 1);
    assert_eq!(json["categories"][0]["spellings"][0]["path"], "world");
}

/// Real (`STUDIO_LEGACY_SAMPLES`): each sample client's index through the studio's own open, kept after the first
/// asking, and its summary's size as the window would get it.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn a_real_clients_index_is_kept_and_its_summary_is_small() {
    let Some(dir) = samples() else { return };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let sah = dir.join(name).join("data.sah");
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let id = open(&state, &sah).unwrap().id;
        let started = std::time::Instant::now();
        let first = assets_of(&state, id).unwrap();
        let made = started.elapsed();
        let started = std::time::Instant::now();
        assert!(Arc::ptr_eq(&first, &assets_of(&state, id).unwrap()));
        let again = started.elapsed();
        let s = summary(&state, id).unwrap();
        let sent = serde_json::to_string(&s).unwrap().len();
        println!(
            "{name}: {} files indexed in {made:?}, asked again in {again:?}; {} names in more than one folder, \
             {} listed; the summary is {sent} bytes",
            s.files,
            s.duplicate_names,
            s.duplicates.len()
        );
        assert!(first.count(Category::TerrainDetail) > 0, "{name}");
        assert!(s.duplicates.len() <= 1000 && s.duplicates.len() <= s.duplicate_names);
    }
}
