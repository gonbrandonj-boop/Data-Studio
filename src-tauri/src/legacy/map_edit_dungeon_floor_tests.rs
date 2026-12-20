//! A dungeon's floors through the commands, on a client made here: what the view is given, the small map shown and
//! saved, what is refused with nothing written, and a placed thing put on a floor with the `.DG` left as it was.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::dungeon_write::FloorSource;
use studio_formats::legacy::world::read_wld;

use super::{floors_bytes, minimap_bytes, minimap_save};
use crate::commands::legacy_open::open;
use crate::legacy::changes::Change;
use crate::legacy::changes_tests::kept;
use crate::legacy::map_edit;
use crate::legacy::map_edit_tests::{field, set};
use crate::legacy::route::bytes_now;
use crate::legacy::route::tests::{client_of, entry, state};
use crate::state::AppState;

const DG: &str = r"world\dungeon\a.dg";
const WLD: &str = r"world\3.wld";

/// A dungeon of one node: a collision of a level floor 8 by 8 at height 2 (two triangles facing up) and a wall, and one
/// drawn triangle at height 5 whose normals bear out its winding.
fn dungeon() -> Vec<u8> {
    let mut w = Vec::new();
    let f = |w: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|v| w.extend(v.to_le_bytes()));
    let u = |w: &mut Vec<u8>, v: u32| w.extend(v.to_le_bytes());
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    u(&mut w, 1);
    let mut name = [0u8; 256];
    name[..9].copy_from_slice(b"floor.dds");
    w.extend(name);
    u(&mut w, 0); // no lightmaps
    u(&mut w, 1); // the root
    f(&mut w, &[5.0; 3]);
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    u(&mut w, 1); // one object
    u(&mut w, 0); // texture 0
    u(&mut w, 1); // one mesh
    u(&mut w, u32::MAX); // no lightmap
    u(&mut w, 3);
    for p in [[0.0, 5.0, 0.0], [0.0, 5.0, 1.0], [1.0, 5.0, 0.0]] {
        f(&mut w, &p);
        f(&mut w, &[0.0, 1.0, 0.0]);
        u(&mut w, u32::MAX);
        f(&mut w, &[0.0; 4]);
    }
    u(&mut w, 1);
    [0u16, 1, 2].iter().for_each(|i| w.extend(i.to_le_bytes()));
    u(&mut w, 1); // collision
    u(&mut w, 6);
    f(
        &mut w,
        &[1.0, 2.0, 1.0, 1.0, 2.0, 9.0, 9.0, 2.0, 9.0, 9.0, 2.0, 1.0],
    );
    f(&mut w, &[1.0, 9.0, 1.0, 9.0, 9.0, 1.0]);
    u(&mut w, 3);
    [0u16, 1, 2, 0, 2, 3, 0, 4, 5]
        .iter()
        .for_each(|i| w.extend(i.to_le_bytes()));
    w.extend([0u8; 32]); // no children
    w
}

/// A dungeon's map naming `a.dg`: the field's file from its placed things on, after the dungeon's own start.
fn dungeon_map() -> Vec<u8> {
    // FLD, the side, four heights, four slots, one layer (name, tile size, name) and the water's name.
    const TERRAIN: usize = 4 + 4 + 8 + 4 + 4 + 256 + 4 + 256 + 256;
    let mut w = b"DUN\0".to_vec();
    let mut name = [0u8; 256];
    name[..4].copy_from_slice(b"a.dg");
    w.extend(name);
    w.extend(&field(false)[TERRAIN..]);
    let world = read_wld(&w, false).unwrap();
    assert!(!world.field && world.layout == b"a.dg" && world.placements[0].rows.len() == 1);
    w
}

fn opened(dir: &Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let folders = [
        ("world", vec![("3.wld", dungeon_map())]),
        ("dungeon", vec![("a.dg", dungeon())]),
    ];
    let client = client_of(&dir.join("EP4"), &folders);
    // The dungeons' folder goes below world, where the client reads it.
    let mut index = studio_formats::sah::Sah::read(&client).unwrap();
    let below: Vec<_> = index.root.folders.drain(1..).collect();
    index.root.folders[0].folders.extend(below);
    std::fs::write(&client, index.to_bytes().unwrap()).unwrap();
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[test]
fn the_view_is_given_the_collision_s_triangles_with_what_each_is_and_the_storeys() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, DG);
    let bytes = floors_bytes(&state, id, at, None).unwrap();
    let json = word(&bytes, 0) as usize;
    let head: serde_json::Value = serde_json::from_slice(&bytes[4..4 + json]).unwrap();
    assert_eq!(head["source"], "collision");
    assert_eq!(head["triangles"], 3);
    assert_eq!(head["counts"]["collisionWalkable"], 2);
    assert_eq!(head["counts"]["drawn"], 1);
    assert_eq!(head["levels"][0]["floor"], 2.0);
    assert_eq!(head["levels"][0]["area"], 64.0);
    assert!(head["title"].as_str().unwrap().eq_ignore_ascii_case(DG));
    let floats = (4 + json).next_multiple_of(4);
    assert_eq!(bytes.len(), floats + 3 * 36 + 3);
    let first: Vec<f32> = (0..9)
        .map(|k| f32::from_bits(word(&bytes, floats + k * 4)))
        .collect();
    assert_eq!(first, [1.0, 2.0, 1.0, 1.0, 2.0, 9.0, 9.0, 2.0, 9.0]);
    // Level, level, wall.
    assert_eq!(bytes[floats + 3 * 36..], [0, 0, 2]);

    // What is drawn, on request: its one triangle.
    let drawn = floors_bytes(&state, id, at, Some(FloorSource::Drawn)).unwrap();
    let json = word(&drawn, 0) as usize;
    let head: serde_json::Value = serde_json::from_slice(&drawn[4..4 + json]).unwrap();
    assert_eq!(
        (&head["source"], &head["triangles"]),
        (&"drawn".into(), &1.into())
    );
    // Anything but a dungeon is refused.
    let wld = entry(&state, id, WLD);
    let no = floors_bytes(&state, id, wld, None).unwrap_err();
    assert!(no.message.contains("is not a dungeon"), "{}", no.message);
}

#[test]
fn the_small_map_is_shown_and_saved_as_a_picture_and_a_wrong_asking_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, DG);
    let bytes = minimap_bytes(&state, id, at, None, (1.0, 3.0, 32)).unwrap();
    assert_eq!(word(&bytes, 0), 32);
    assert_eq!(bytes.len(), 16 + 32 * 32 * 4);
    let size = f32::from_bits(word(&bytes, 12));
    assert!((8.0..9.0).contains(&size), "{size}");
    // The middle is floor.
    assert_eq!(bytes[16 + (16 * 32 + 16) * 4 + 3], 255);

    let out = dir.path().join("small.png");
    let n = minimap_save(&state, id, at, None, (1.0, 3.0, 64), &out).unwrap();
    let png = std::fs::read(&out).unwrap();
    assert_eq!(png.len(), n);
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let refused = |band: (f32, f32, u32), path: &Path, words: &str| {
        let e = minimap_save(&state, id, at, None, band, path).unwrap_err();
        assert!(e.message.contains(words), "{}", e.message);
        assert!(!path.exists() || path == out);
    };
    refused(
        (1.0, 3.0, 64),
        &dir.path().join("small.jpg"),
        "as a .png file",
    );
    refused((1.0, 3.0, 64), Path::new("small.png"), "by its whole path");
    refused((3.0, 1.0, 64), &dir.path().join("b.png"), "is no band");
    refused((f32::NAN, 1.0, 64), &dir.path().join("c.png"), "is no band");
    refused(
        (50.0, 60.0, 64),
        &dir.path().join("d.png"),
        "No floor lies between",
    );
    assert!(minimap_bytes(&state, id, at, None, (3.0, 1.0, 32)).is_err());
    assert_eq!(std::fs::read(&out).unwrap(), png);
}

#[test]
fn a_placed_thing_put_on_a_dungeon_s_floor_changes_the_map_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (dg, wld) = (entry(&state, id, DG), entry(&state, id, WLD));
    let before = bytes_now(&state, id, dg).unwrap();
    assert_eq!(before, dungeon());
    // The building is put on the floor's height at its place.
    let ops = vec![set("place0", 0, "x", "5"), set("place0", 0, "y", "2")];
    let read = map_edit::edit_view(&state, id, wld, None, Vec::new(), Some("place0")).unwrap();
    let view = map_edit::edit_view(
        &state,
        id,
        wld,
        Some(&read.base),
        ops.clone(),
        Some("place0"),
    )
    .unwrap();
    map_edit::save(&state, id, wld, &view.seen, &view.base, ops, None).unwrap();
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    assert!(
        matches!(list.changes[0].change, Change::Replace { entry, .. } if entry == wld),
        "{:?}",
        list.changes[0].change
    );
    let world = read_wld(&bytes_now(&state, id, wld).unwrap(), false).unwrap();
    let at = world.placements[0].rows[0].placement.position;
    assert_eq!((at.x, at.y, at.z), (5.0, 2.0, 1.0));
    // The dungeon's file is the bytes it was, and its floors read the same.
    assert_eq!(bytes_now(&state, id, dg).unwrap(), before);
    assert_eq!(
        floors_bytes(&state, id, dg, None).unwrap(),
        floors_bytes(&state, id, dg, Some(FloorSource::Collision)).unwrap()
    );
}
