//! The dungeon builder through a client's change list: edits applied on each reading, a stale tab refused, a refused
//! edit named by its number, a piece of another dungeon placed with its lightmap, and the save one change that reads again.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::dungeon_write::{Doc, Source};

use studio_formats::sah::Sah;

use super::{Brought, DungeonOp, edit_view, found, lightmap_path, save, taken};
use crate::commands::legacy_open::open;
use crate::legacy::route::bytes_now;
use crate::legacy::route::tests::{client_of, entry, state};
use crate::state::AppState;

/// A dungeon of one triangle (its corner at `x`) on texture `texture`, in the root's one child.
fn dungeon(texture: &[u8], x: f32) -> Vec<u8> {
    let mut w = Vec::new();
    let f = |w: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|v| w.extend(v.to_le_bytes()));
    let u = |w: &mut Vec<u8>, v: u32| w.extend(v.to_le_bytes());
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    u(&mut w, 1);
    let mut name = [0u8; 256];
    name[..texture.len()].copy_from_slice(texture);
    w.extend(name);
    u(&mut w, 1); // one lightmap
    u(&mut w, 1); // the root
    f(&mut w, &[5.0; 3]);
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    f(
        &mut w,
        &[99999.0, 99999.0, 99999.0, -99999.0, -99999.0, -99999.0],
    );
    u(&mut w, 0); // no objects of its own
    u(&mut w, 0); // no collision
    u(&mut w, 1); // one child
    f(&mut w, &[2.5; 3]);
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    f(&mut w, &[0.0, 0.0, 0.0, 10.0, 10.0, 10.0]);
    u(&mut w, 1);
    u(&mut w, 0); // texture 0
    u(&mut w, 1);
    u(&mut w, 0); // lightmap 0
    u(&mut w, 3);
    for p in [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 0.0, 1.0]] {
        f(&mut w, &p);
        f(&mut w, &[0.0, 1.0, 0.0]);
        u(&mut w, u32::MAX);
        f(&mut w, &[0.0; 4]);
    }
    u(&mut w, 1);
    [0u16, 1, 2].iter().for_each(|i| w.extend(i.to_le_bytes()));
    u(&mut w, 0); // no collision
    w.extend([0u8; 32]); // no children
    w.extend([0u8; 28]); // the root's other seven
    w
}

const DG: &str = r"world\a.dg";
const OTHER: &str = r"world\b.dg";

/// The lightmap file of `b.dg` (a DDS's first bytes are enough: it is copied, not read).
const LIGHT: &[u8] = b"DDS |b's lightmap 0";

/// A client of `world\a.dg` and `world\b.dg`, with b's lightmap 0 at `world\b\b_L0.dds`, and the files `more` in
/// `world\a`.
fn opened_with(dir: &Path, more: Vec<(&str, Vec<u8>)>) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let folders = [
        (
            "world",
            vec![
                ("a.dg", dungeon(b"floor.dds", 1.0)),
                ("b.dg", dungeon(b"stairs.dds", 3.0)),
            ],
        ),
        ("b", vec![("b_L0.dds", LIGHT.to_vec())]),
        ("a", more),
    ];
    let client = client_of(&dir.join("EP4"), &folders);
    // The lightmap folders go below world, where the client reads them.
    let mut index = Sah::read(&client).unwrap();
    let below: Vec<_> = index.root.folders.drain(1..).collect();
    index.root.folders[0].folders.extend(below);
    std::fs::write(&client, index.to_bytes().unwrap()).unwrap();
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

fn opened(dir: &Path) -> (AppState, u64) {
    opened_with(dir, Vec::new())
}

fn place_from(from: usize, name: &str) -> DungeonOp {
    DungeonOp::Place {
        from: Some(from),
        from_name: Some(name.into()),
        source: Source {
            node: 1,
            object: 0,
            mesh: None,
        },
        at: [4.0, 0.0, 4.0],
        quarters: 0,
        solid: true,
    }
}

#[test]
fn a_lightmap_is_read_beside_its_dungeon() {
    assert_eq!(
        lightmap_path(r"data\World\Dungeon\A1.DG", 3),
        r"World\Dungeon\A1\A1_L3.dds"
    );
    assert_eq!(lightmap_path("x.dg", 0), r"x\x_L0.dds");
}

#[test]
fn the_test_dungeon_is_one_the_client_reads() {
    let doc = Doc::parse(&dungeon(b"floor.dds", 1.0)).unwrap();
    assert_eq!(doc.pieces().len(), 1);
}

#[test]
fn pieces_moved_turned_placed_and_deleted_are_saved_as_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (at, from) = (entry(&state, id, DG), entry(&state, id, OTHER));
    let read = edit_view(&state, id, (at, Some(DG)), None, &[]).unwrap();
    assert!(!read.changed);
    assert_eq!(read.pieces[0].min, [1.0, 0.0, 0.0]);
    let ops = vec![
        DungeonOp::Move {
            node: 1,
            object: 0,
            by: [2.0, 0.0, 0.0],
        },
        DungeonOp::Turn {
            node: 1,
            object: 0,
            quarters: 1,
        },
        DungeonOp::Place {
            from: Some(from),
            from_name: Some(OTHER.into()),
            source: Source {
                node: 1,
                object: 0,
                mesh: None,
            },
            at: [4.0, 0.0, 4.0],
            quarters: 0,
            solid: true,
        },
        DungeonOp::Place {
            from: None,
            from_name: None,
            source: Source {
                node: 1,
                object: 0,
                mesh: Some(0),
            },
            at: [6.0, 0.0, 6.0],
            quarters: 2,
            solid: false,
        },
        DungeonOp::Delete { node: 0, object: 1 },
    ];
    let view = edit_view(&state, id, (at, Some(DG)), Some(&read.base), &ops).unwrap();
    assert!(view.changed);
    assert_eq!(view.notes.len(), 5);
    assert_eq!(view.textures, ["floor.dds", "stairs.dds"]);
    let placed = &view.pieces[0];
    // b's lightmap 0 comes as a's lightmap 1.
    assert_eq!(
        (
            placed.node,
            placed.texture.as_str(),
            placed.lightmap,
            placed.min
        ),
        (0, "stairs.dds", Some(1), [4.0, 0.0, 4.0])
    );
    assert_eq!(view.pieces.len(), 2);
    assert_eq!(
        (view.lightmaps, view.new_lightmaps.as_slice()),
        (2, &[r"world\a\a_L1.dds".to_owned()][..])
    );

    let saved = save(&state, id, (at, DG), &view.seen, &view.base, &ops).unwrap();
    assert!(saved.message.contains("change list"), "{}", saved.message);
    let now = Doc::parse(&bytes_now(&state, id, at).unwrap()).unwrap();
    assert_eq!(now.pieces(), view.pieces);
    assert_eq!(now.lightmap_count(), 2);
    // The lightmap is added with the .DG as one change, a copy of b's.
    assert_eq!(
        found(&state, id, r"world\a\a_L1.dds").unwrap(),
        (None, true)
    );
    let changes = saved.changes.unwrap();
    assert_eq!(changes.rows.len(), 2, "{:?}", changes.rows);
    let archive = state.archive(id).unwrap();
    let work = crate::legacy::changes::work_of(&state, &archive).unwrap();
    let list = crate::legacy::changes::current(&archive, &work).unwrap();
    let copy = list.changes.iter().find_map(|s| match &s.change {
        crate::legacy::changes::Change::Add { copy, .. } => Some(copy.file.clone()),
        _ => None,
    });
    let copy = std::fs::read(work.join("changes").join(copy.unwrap())).unwrap();
    assert_eq!(copy, LIGHT);
    drop(archive);
    // The tab's old base is stale now: nothing is saved over the change list's copy.
    let stale = save(&state, id, (at, DG), &view.seen, &view.base, &ops).unwrap_err();
    assert!(
        stale.message.contains("changed since its edits began"),
        "{}",
        stale.message
    );
}

#[test]
fn a_refused_edit_is_named_and_a_file_that_is_not_a_dungeon_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, DG);
    let ops = [
        DungeonOp::Move {
            node: 1,
            object: 0,
            by: [1.0, 0.0, 0.0],
        },
        DungeonOp::Delete { node: 1, object: 4 },
    ];
    let e = edit_view(&state, id, (at, Some(DG)), None, &ops).unwrap_err();
    assert!(e.message.starts_with("Edit 2 was refused"), "{}", e.message);
    let far = [DungeonOp::Move {
        node: 1,
        object: 0,
        by: [5_000_000.0, 0.0, 0.0],
    }];
    let e = edit_view(&state, id, (at, Some(DG)), None, &far).unwrap_err();
    assert!(
        e.message.contains("the client does not read"),
        "{}",
        e.message
    );
    let e = edit_view(&state, id, (at, Some(OTHER)), None, &[]).unwrap_err();
    assert_eq!(e.code, "conflict");
    // The same file named in other letters' case is that file: a .wld names `World\Dungeon\x.dg` where the
    // folder's list says `world\dungeon\x.dg`, and the client reads either.
    let shouted = DG.to_uppercase();
    assert!(edit_view(&state, id, (at, Some(shouted.as_str())), None, &[]).is_ok());
    // A place from a file that is not where its name was is refused, not applied there.
    let wrong = [DungeonOp::Place {
        from: Some(at),
        from_name: Some(OTHER.into()),
        source: Source {
            node: 1,
            object: 0,
            mesh: None,
        },
        at: [0.0; 3],
        quarters: 0,
        solid: false,
    }];
    assert!(edit_view(&state, id, (at, Some(DG)), None, &wrong).is_err());
}

#[test]
fn a_lightmap_whose_name_is_taken_goes_under_the_next_free_one_and_a_missing_one_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened_with(dir.path(), vec![("a_L1.dds", b"DDS |taken".to_vec())]);
    let (at, from) = (entry(&state, id, DG), entry(&state, id, OTHER));
    // a's next lightmap name, world\a\a_L1.dds, is a file already: it goes as a_L2, the count grows to 3.
    let view = edit_view(&state, id, (at, Some(DG)), None, &[place_from(from, OTHER)]).unwrap();
    assert_eq!((view.pieces[0].lightmap, view.lightmaps), (Some(2), 3));
    assert_eq!(view.new_lightmaps, [r"world\a\a_L2.dds"]);
    // a.dg's lightmap 0 is not in the client at all: b gets a plain one, of b's average light, and says so.
    let ops = [place_from(at, DG)];
    let view = edit_view(&state, id, (from, Some(OTHER)), None, &ops).unwrap();
    assert!(view.notes[0].contains("made plain"), "{}", view.notes[0]);
    assert_eq!((view.pieces[0].lightmap, view.lightmaps), (Some(1), 2));
    assert_eq!(view.new_lightmaps, [r"world\b\b_L1.dds"]);
    let saved = save(&state, id, (from, OTHER), &view.seen, &view.base, &ops).unwrap();
    assert_eq!(saved.changes.unwrap().rows.len(), 2);
    let (made, added) = found(&state, id, r"world\b\b_L1.dds").unwrap();
    assert_eq!((made, added), (None, true));
}

#[test]
fn a_plain_lightmap_is_a_dds_of_one_colour() {
    let bytes = super::plain_lightmap([10, 200, 30]).unwrap();
    let image = studio_formats::texture::import::read_image(&bytes, "dds").unwrap();
    let rgba = studio_formats::texture::legacy_write::level0(&image).unwrap();
    for px in rgba.as_chunks::<4>().0 {
        // DXT1 keeps 5-6-5 bits.
        assert!(
            px[0].abs_diff(10) < 9 && px[1].abs_diff(200) < 5 && px[2].abs_diff(30) < 9,
            "{px:?}"
        );
    }
}

/// At the save, while the change list is held, each brought lightmap's new name is read again: one a file of the client
/// or of the change list has by then is named, and nothing is staged.
#[test]
fn a_lightmap_name_taken_before_the_save_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (at, from) = (entry(&state, id, DG), entry(&state, id, OTHER));
    let new = |path: &str| {
        [Brought {
            from: super::Bytes::Entry(from),
            path: path.into(),
        }]
    };
    let ours = new(r"world\a\a_L1.dds");
    let taken_now = |b: &[Brought]| {
        let archive = state.archive(id).unwrap();
        let work = crate::legacy::changes::work_of(&state, &archive).unwrap();
        taken(&state, &archive, &work, b).unwrap()
    };
    assert_eq!(taken_now(&ours), None);
    // A file of the client.
    assert_eq!(
        taken_now(&new(r"world\b\b_L0.dds")).as_deref(),
        Some(r"world\b\b_L0.dds")
    );
    // A file the change list adds: a save of a's piece of b staged a_L1.
    let ops = [place_from(from, OTHER)];
    let view = edit_view(&state, id, (at, Some(DG)), None, &ops).unwrap();
    save(&state, id, (at, DG), &view.seen, &view.base, &ops).unwrap();
    assert_eq!(taken_now(&ours).as_deref(), Some(r"world\a\a_L1.dds"));
}

#[test]
fn a_lightmap_brought_twice_is_copied_once() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (at, from) = (entry(&state, id, DG), entry(&state, id, OTHER));
    let ops = [place_from(from, OTHER), place_from(from, OTHER)];
    let view = edit_view(&state, id, (at, Some(DG)), None, &ops).unwrap();
    assert_eq!((view.lightmaps, view.new_lightmaps.len()), (2, 1));
    let lit: Vec<_> = view
        .pieces
        .iter()
        .filter(|p| p.node == 0)
        .map(|p| p.lightmap)
        .collect();
    assert_eq!(lit, [Some(1), Some(1)]);
}

/// The `.DG` files of the real folder client (`STUDIO_FOLDER_CLIENT`, the folder holding `data\`) that the client
/// reads and that have lightmaps, with their lightmap files: (name, bytes, lightmaps by name).
type RealDungeon = (String, Vec<u8>, Vec<(String, Vec<u8>)>);

fn named(list: &[(String, Vec<u8>)]) -> Vec<(&str, Vec<u8>)> {
    list.iter().map(|(n, b)| (n.as_str(), b.clone())).collect()
}

fn real_dungeons() -> Vec<RealDungeon> {
    let Some(dir) = std::env::var_os("STUDIO_FOLDER_CLIENT") else {
        return Vec::new();
    };
    let dir = Path::new(&dir).join("data").join("world").join("dungeon");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let path = e.path();
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("dg"))
        {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let Ok(doc) = Doc::parse(&bytes) else {
            continue;
        };
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let lights: Vec<_> = (0..doc.lightmap_count())
            .filter_map(|n| {
                let name = format!("{stem}_L{n}.dds");
                std::fs::read(dir.join(&stem).join(&name))
                    .ok()
                    .map(|b| (name, b))
            })
            .collect();
        if lights.len() as i32 == doc.lightmap_count() && !lights.is_empty() {
            out.push((stem, bytes, lights));
        }
    }
    out
}

/// Two real dungeons in a client of their own (`World\Dungeon\<name>.dg`, each lightmap beside it): a piece of the
/// second placed in the first brings its lightmaps, the first's pieces are moved and taken out with their collision, and
/// the save adds each lightmap as a copy of the second's file, with the .DG the client's reader reads.
#[test]
fn a_real_dungeon_built_from_another_brings_its_lightmaps() {
    let real = real_dungeons();
    let [(a, a_bytes, a_lights), (b, b_bytes, b_lights), ..] = real.as_slice() else {
        eprintln!("skipped: STUDIO_FOLDER_CLIENT has no two dungeons with lightmaps");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (a_dg, b_dg) = (format!("{a}.dg"), format!("{b}.dg"));
    let folders = [
        ("World", Vec::new()),
        (
            "Dungeon",
            vec![
                (a_dg.as_str(), a_bytes.clone()),
                (b_dg.as_str(), b_bytes.clone()),
            ],
        ),
        (a.as_str(), named(a_lights)),
        (b.as_str(), named(b_lights)),
    ];
    let client = client_of(&dir.path().join("EP"), &folders);
    let mut index = Sah::read(&client).unwrap();
    let lights: Vec<_> = index.root.folders.drain(2..).collect();
    let dungeon = index.root.folders.pop().unwrap();
    index.root.folders[0].folders.push(dungeon);
    index.root.folders[0].folders[0].folders.extend(lights);
    std::fs::write(&client, index.to_bytes().unwrap()).unwrap();
    let id = open(&state, &client).unwrap().id;
    let (a_path, b_path) = (
        format!(r"World\Dungeon\{a_dg}"),
        format!(r"World\Dungeon\{b_dg}"),
    );
    let (at, from) = (entry(&state, id, &a_path), entry(&state, id, &b_path));

    let read = edit_view(&state, id, (at, Some(&a_path)), None, &[]).unwrap();
    let theirs = edit_view(&state, id, (from, Some(&b_path)), None, &[]).unwrap();
    let source = theirs.pieces.iter().find(|p| p.lightmap.is_some()).unwrap();
    let (first, last) = (&read.pieces[0], read.pieces.last().unwrap());
    let ops = vec![
        DungeonOp::Delete {
            node: last.node,
            object: last.object,
        },
        DungeonOp::Move {
            node: first.node,
            object: first.object,
            by: [2.0, 0.0, 2.0],
        },
        DungeonOp::Place {
            from: Some(from),
            from_name: Some(b_path.clone()),
            source: Source {
                node: source.node,
                object: source.object,
                mesh: None,
            },
            at: [first.min[0], first.min[1], first.min[2]],
            quarters: 1,
            solid: true,
        },
    ];
    let view = edit_view(&state, id, (at, Some(&a_path)), Some(&read.base), &ops).unwrap();
    assert!(
        view.notes[2].contains("lightmap brought"),
        "{}",
        view.notes[2]
    );
    let n = read.lightmaps;
    assert_eq!(
        view.new_lightmaps[0],
        format!(r"World\Dungeon\{a}\{a}_L{n}.dds")
    );
    assert_eq!(view.lightmaps, n + view.new_lightmaps.len() as i32);
    // A lightmap made where its file is missing takes the dungeon's real average light.
    let light = super::average_light(&state, id, &a_path, n)
        .unwrap()
        .unwrap();
    let plain = super::plain_lightmap(light).unwrap();
    assert!(studio_formats::texture::import::read_image(&plain, "dds").is_ok());
    eprintln!("{a}'s average light: {light:?}");

    let saved = save(&state, id, (at, &a_path), &view.seen, &view.base, &ops).unwrap();
    assert!(saved.message.contains("change list"), "{}", saved.message);
    let now = Doc::parse(&bytes_now(&state, id, at).unwrap()).unwrap();
    assert_eq!(now.pieces(), view.pieces);
    // Each new lightmap is a copy of the second dungeon's file the piece names.
    let archive = state.archive(id).unwrap();
    let work = crate::legacy::changes::work_of(&state, &archive).unwrap();
    let list = crate::legacy::changes::current(&archive, &work).unwrap();
    let added: Vec<_> = list
        .changes
        .iter()
        .filter_map(|s| match &s.change {
            crate::legacy::changes::Change::Add { copy, .. } => {
                Some(std::fs::read(work.join("changes").join(&copy.file)).unwrap())
            }
            _ => None,
        })
        .collect();
    assert_eq!(added.len(), view.new_lightmaps.len());
    assert!(
        added
            .iter()
            .all(|bytes| b_lights.iter().any(|(_, l)| l == bytes))
    );
    eprintln!(
        "{a} built with a piece of {b}: {} lightmaps brought; {}",
        added.len(),
        view.notes.join(" ")
    );
}
