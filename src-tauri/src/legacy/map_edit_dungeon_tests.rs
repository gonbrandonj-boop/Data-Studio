//! The dungeon builder through a client's change list: edits applied on each reading, a stale tab refused, a refused
//! edit named by its number, a piece of another dungeon placed, and the save one Replace that reads again.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::legacy::dungeon_write::{Doc, Source};

use super::{DungeonOp, edit_view, save};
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

fn opened(dir: &Path) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let folders = [(
        "world",
        vec![
            ("a.dg", dungeon(b"floor.dds", 1.0)),
            ("b.dg", dungeon(b"stairs.dds", 3.0)),
        ],
    )];
    let client = client_of(&dir.join("EP4"), &folders);
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

#[test]
fn the_test_dungeon_is_one_the_client_reads() {
    let doc = Doc::parse(&dungeon(b"floor.dds", 1.0)).unwrap();
    assert_eq!(doc.pieces().len(), 1);
}

#[test]
fn pieces_moved_turned_placed_and_deleted_are_saved_as_one_replace() {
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
    assert_eq!(
        (
            placed.node,
            placed.texture.as_str(),
            placed.lightmap,
            placed.min
        ),
        (0, "stairs.dds", None, [4.0, 0.0, 4.0])
    );
    assert_eq!(view.pieces.len(), 2);

    let saved = save(&state, id, (at, DG), &view.seen, &view.base, &ops).unwrap();
    assert!(saved.message.contains("change list"), "{}", saved.message);
    let now = Doc::parse(&bytes_now(&state, id, at).unwrap()).unwrap();
    assert_eq!(now.pieces(), view.pieces);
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
