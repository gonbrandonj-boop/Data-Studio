//! An old client's world files opened from a small client made here, without a project.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::{Folder, Sah, SahFile};
use studio_formats::world::scene::{Scene, WorldKind, WorldModel};

use super::{open_map, read_entry, terrain_bytes};
use crate::state::AppState;

/// A field of extent 2 (two samples a side) with one material slot and water `lake`, nothing placed, no environment
/// lists (Episode 8's three empty lists read as Episodes 4 to 6's 12 bytes).
fn field(heights: [u16; 4]) -> Vec<u8> {
    let mut w = Vec::new();
    let name = |w: &mut Vec<u8>, t: &[u8]| {
        let mut field = [0u8; 256];
        field[..t.len()].copy_from_slice(t);
        w.extend(field);
    };
    w.extend(b"FLD\0");
    w.extend(2u32.to_le_bytes());
    heights.iter().for_each(|h| w.extend(h.to_le_bytes()));
    w.extend([0u8; 4]);
    w.extend(1u32.to_le_bytes());
    name(&mut w, b"grass.tga");
    w.extend(4.0f32.to_le_bytes());
    name(&mut w, b"");
    name(&mut w, b"lake");
    w.extend([0u8; 7 * 8]); // seven empty placement lists
    w.extend([0u8; 8]); // no MANI names or rows
    name(&mut w, b"0.eft");
    w.extend([0u8; 4 + 12 + 12 * 4]); // the effects, the 12 bytes, then twelve empty counts up to the NPCs
    for sky in [&b"sky"[..], b"", b""] {
        name(&mut w, sky);
    }
    w.extend([0u8; 9 * 4]);
    w.extend(10.0f32.to_le_bytes());
    w.extend(300.0f32.to_le_bytes());
    w
}

fn zones() -> Vec<u8> {
    let mut w = Vec::new();
    w.extend(5u32.to_le_bytes());
    w.extend(1i32.to_le_bytes());
    w.extend([1, 0, 0]);
    for v in [
        0.0f32, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 0.0, 10.0, 0.0, 0.0, 10.0, 0.0, 50.0,
    ] {
        w.extend(v.to_le_bytes());
    }
    w.extend(0u16.to_le_bytes());
    w.extend(0u32.to_le_bytes());
    w
}

fn folder(name: &[u8], files: Vec<SahFile>, folders: Vec<Folder>) -> Folder {
    Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    }
}

/// An Episode 4 client in `dir`: a field, a field the client refuses, a zone table and a text.
fn client(dir: &Path) -> PathBuf {
    let mut saf = Vec::new();
    let mut file = |name: &[u8], bytes: &[u8]| {
        let offset = saf.len() as u64;
        saf.extend(bytes);
        SahFile {
            name: [name, b"\0"].concat(),
            offset,
            size: u32::try_from(bytes.len()).unwrap(),
            kept: 0,
        }
    };
    let mut odd = field([0; 4]);
    odd[4] = 3;
    let world = folder(
        b"world",
        vec![
            file(b"0.wld", &field([0, 100, 200, 300])),
            file(b"1.wld", &odd),
            file(b"TacticsZone.zon", &zones()),
        ],
        vec![],
    );
    let root = folder(b"", vec![file(b"readme.txt", b"hello")], vec![world]);
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root,
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

#[test]
fn a_clients_world_files_open_in_the_map_layers_or_are_refused_in_the_clients_words() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(dir.path().join("profile"));
    let sah = client(&dir.path().join("EP4"));
    let id = crate::commands::legacy_open::open(&state, &sah).unwrap().id;
    let entry = |name: &str| {
        let archive = state.archive(id).unwrap();
        (0..archive.pack.entries().len())
            .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(name))
            .unwrap()
    };

    let map = open_map(&state, id, entry("world\\0.wld")).unwrap();
    assert_eq!(map.title, "world\\0.wld");
    assert_eq!(map.view.kind, WorldKind::World);
    assert_eq!(map.view.scene, Scene::WorldView);
    assert!(
        map.layout.starts_with("FLD field, extent 2"),
        "{}",
        map.layout
    );
    assert!(map.notes.is_empty() && map.view.issues.is_empty());
    let value = map.view.value.as_ref().unwrap();
    assert_eq!(value["water"], "lake");
    assert_eq!(value["layers"][0]["texture"], "grass.tga");
    assert_eq!(value["skyClouds"][0], "sky");
    assert!(value.get("heights").is_none() && value.get("materials").is_none());
    let terrain = map.view.terrain.as_ref().unwrap();
    assert_eq!((terrain.side, terrain.extent), (2, 2));
    assert!(terrain.max_y > terrain.min_y);
    assert_eq!(map.view.placement_lists.len(), 7);
    assert!(map.view.bounds.is_some());

    let (_, opened, ..) = read_entry(&state, id, entry("world\\0.wld")).unwrap();
    let WorldModel::World(w) = opened.value else {
        panic!("not a world")
    };
    let grid = terrain_bytes(&w);
    assert_eq!(grid.len(), 8 + 4 * 4 + 4);
    assert_eq!(grid[..8], [2, 0, 0, 0, 2, 0, 0, 0]);

    let zone = open_map(&state, id, entry("world\\TacticsZone.zon")).unwrap();
    assert_eq!(zone.view.kind, WorldKind::TacticsZones);
    assert_eq!(zone.view.value.as_ref().unwrap()["zones"][0]["high"], 50.0);
    assert!(zone.view.terrain.is_none() && zone.view.placement_lists.is_empty());

    let odd = open_map(&state, id, entry("world\\1.wld")).unwrap_err();
    assert_eq!(
        odd.message,
        "Unsupported field terrain extent (even, 2..2048 required)"
    );
    let text = open_map(&state, id, entry("readme.txt")).unwrap_err();
    assert!(
        text.message
            .contains("is not a world file the client reads"),
        "{}",
        text.message
    );
}
