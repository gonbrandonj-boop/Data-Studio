//! A map's own water layout, on a client made here: what the page is told, what a save stages with the map as one
//! change and what it leaves, what Undo takes back, and what is refused with nothing written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::crypto::sha256;
use studio_formats::error::FormatError;
use studio_formats::legacy::water_write as wtr;
use studio_formats::legacy::world_write as ww;
use studio_formats::sah::{Folder, Sah};

use super::super::{Op, edit_view, edited_bytes, save};
use super::{Own, water_info};
use crate::commands::legacy_open::open;
use crate::legacy::changes::{self, Change};
use crate::legacy::changes_tests::{copies, kept};
use crate::legacy::map_edit_tests::field;
use crate::legacy::rebase::added_copy;
use crate::legacy::route::bytes_now;
use crate::legacy::route::tests::{entry, file, state};
use crate::legacy::tables::{AddedPart, Part, stage_files_added};
use crate::state::AppState;

const LAKE: &str = r"Entity\Water\lake.wtr";

/// A layout of two frames with the tile size `tile`.
fn layout(tile: f32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(tile.to_le_bytes());
    out.extend(0x98ff_ffffu32.to_le_bytes());
    out.extend(40i32.to_le_bytes());
    out.extend(2i32.to_le_bytes());
    for name in [&b"caust00.dds"[..], b"caust01.dds"] {
        let mut slot = [0u8; 256];
        slot[..name.len()].copy_from_slice(name);
        out.extend(slot);
    }
    out
}

/// The test field naming the water layout `water`.
fn field_naming(water: &[u8]) -> Vec<u8> {
    let mut bytes = field(false);
    let at = bytes.windows(4).position(|w| w == b"lake").unwrap();
    bytes[at..at + 4].fill(0);
    bytes[at..at + water.len()].copy_from_slice(water);
    bytes
}

/// An Episode 4 client: maps 0 and 1 name `lake.wtr`, map 2 names `pond.wtr`, map 3 names a layout the client does
/// not have; `spare.wtr` is named by none.
fn opened(dir: &Path) -> (AppState, u64) {
    opened_with(dir, &[], &[])
}

/// [`opened`], with the maps `more_maps` (each a file's name and the layout it names) and the layouts `more_layouts`
/// after its own.
fn opened_with(
    dir: &Path,
    more_maps: &[(&[u8], &[u8])],
    more_layouts: &[(&[u8], Vec<u8>)],
) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let mut saf = Vec::new();
    let named = |name: &[u8], files, folders| Folder {
        name: [name, b"\0"].concat(),
        files,
        folders,
    };
    let mut maps = vec![
        file(&mut saf, b"0.wld", &field_naming(b"lake.wtr")),
        file(&mut saf, b"1.wld", &field_naming(b"LAKE.WTR")),
        file(&mut saf, b"2.wld", &field_naming(b"pond.wtr")),
        file(&mut saf, b"3.wld", &field_naming(b"gone.wtr")),
    ];
    for (name, water) in more_maps {
        maps.push(file(&mut saf, name, &field_naming(water)));
    }
    let mut layouts = vec![
        file(&mut saf, b"lake.wtr", &layout(64.0)),
        file(&mut saf, b"pond.wtr", &layout(128.0)),
        file(&mut saf, b"spare.wtr", &layout(8.0)),
    ];
    for (name, bytes) in more_layouts {
        layouts.push(file(&mut saf, name, bytes));
    }
    let water = named(b"Water", layouts, Vec::new());
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: named(
            b"",
            Vec::new(),
            vec![
                named(b"world", maps, Vec::new()),
                named(b"Entity", Vec::new(), vec![water]),
            ],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let client = dir.join("EP4");
    std::fs::create_dir_all(&client).unwrap();
    std::fs::write(client.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(client.join("data.saf"), saf).unwrap();
    let id = open(&state, &client.join("data.sah")).unwrap().id;
    (state, id)
}

fn own(from: &str, to: &str, tile: f32) -> Vec<Op> {
    set(from, to, |o| o.tile = Some(tile))
}

/// The edit that gives the map the layout `to`, a copy of `from`, with what `with` names set in it.
fn set(from: &str, to: &str, with: impl FnOnce(&mut Own)) -> Vec<Op> {
    let mut o = Own {
        from: from.to_owned(),
        to: to.to_owned(),
        ..Own::default()
    };
    with(&mut o);
    vec![Op::Water(o)]
}

/// The water layout the map at `path` names now.
fn named_now(state: &AppState, id: u64, path: &str) -> String {
    let bytes = bytes_now(state, id, entry(state, id, path)).unwrap();
    String::from_utf8(ww::water_name(&bytes).unwrap().unwrap()).unwrap()
}

fn saved(
    state: &AppState,
    id: u64,
    path: &str,
    ops: Vec<Op>,
) -> crate::error::CommandResult<String> {
    let at = entry(state, id, path);
    let view = edit_view(state, id, at, None, Vec::new(), None)?;
    save(state, id, at, &view.seen, &view.base, ops, None).map(|s| s.message)
}

#[test]
fn a_setting_of_one_maps_water_is_a_copy_under_a_new_name_saved_with_the_map_as_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    let info = water_info(&state, id, at, "lake.wtr").unwrap();
    assert_eq!(
        (info.tile, info.color, info.interval, info.frames.len()),
        (Some(64.0), Some(0x98ff_ffff), Some(40), 2)
    );
    assert_eq!(info.shared_by, ["1.wld"]);
    assert_eq!(
        (info.own, info.staged, info.to.as_str()),
        (false, false, "0_water.wtr")
    );
    assert_eq!(info.layouts, ["lake.wtr", "pond.wtr", "spare.wtr"]);
    let shared = bytes_now(&state, id, entry(&state, id, LAKE)).unwrap();

    let message = saved(
        &state,
        id,
        r"world\0.wld",
        own("lake.wtr", "0_water.wtr", 32.0),
    )
    .unwrap();
    for words in [
        r"its own water layout Entity\Water\0_water.wtr (the tile size 32",
        "lake.wtr, which 1 other map names, is as it was",
        "staged with the map as one change",
    ] {
        assert!(message.contains(words), "{words}: {message}");
    }
    // One change of two files: the map replaced, the layout added; Undo takes both.
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 2);
    assert!(matches!(&list.changes[0].change, Change::Replace { entry, .. } if *entry == at));
    assert!(
        matches!(&list.changes[1].change, Change::Add { path, .. } if path == br"Entity\Water\0_water.wtr")
    );
    assert_eq!(list.changes[1].with, Some(list.changes[0].id));
    // The map names its own layout; the other map and the layout they shared are as they were.
    assert_eq!(named_now(&state, id, r"world\0.wld"), "0_water.wtr");
    assert_eq!(named_now(&state, id, r"world\1.wld"), "LAKE.WTR");
    assert_eq!(
        bytes_now(&state, id, entry(&state, id, LAKE)).unwrap(),
        shared
    );
    // The copy: the tile size in its first four bytes, every other byte the shared layout's.
    let copy = std::fs::read(added_copy(&state, id, r"Entity\Water\0_water.wtr").unwrap()).unwrap();
    assert_eq!(copy[..4], 32.0f32.to_le_bytes());
    assert_eq!(copy[4..], shared[4..]);

    // Asked again, the layout is the map's own: the next setting is written into it, under the same name.
    let info = water_info(&state, id, at, "0_water.wtr").unwrap();
    assert_eq!(
        (info.own, info.staged, info.to.as_str()),
        (true, true, "0_water.wtr")
    );
    assert_eq!((info.tile, info.shared_by.len()), (Some(32.0), 0));
    assert!(info.layouts.contains(&"0_water.wtr".to_owned()));
    let map = bytes_now(&state, id, at).unwrap();
    saved(
        &state,
        id,
        r"world\0.wld",
        own("0_water.wtr", "0_water.wtr", 16.0),
    )
    .unwrap();
    let list = kept(&state, id);
    assert_eq!(
        list.changes.len(),
        2,
        "the layout added again takes the first one's place"
    );
    assert_eq!(bytes_now(&state, id, at).unwrap(), map);
    let copy = std::fs::read(added_copy(&state, id, r"Entity\Water\0_water.wtr").unwrap()).unwrap();
    assert_eq!(copy[..4], 16.0f32.to_le_bytes());
    assert_eq!(copy[4..], shared[4..]);
    assert_eq!(copies(&state, id).len(), 2, "no copy is left over");

    // Undo takes the map and its layout back together.
    changes::undo(&state, id, list.changes[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(named_now(&state, id, r"world\0.wld"), "lake.wtr");
    assert!(added_copy(&state, id, r"Entity\Water\0_water.wtr").is_none());
    assert!(copies(&state, id).is_empty());
}

#[test]
fn two_settings_in_one_tab_are_one_copy_of_the_layout_the_map_named_first() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let mut ops = own("lake.wtr", "0_water.wtr", 32.0);
    ops.extend(own("0_water.wtr", "0_water.wtr", 12.5));
    saved(&state, id, r"world\0.wld", ops).unwrap();
    let copy = std::fs::read(added_copy(&state, id, r"Entity\Water\0_water.wtr").unwrap()).unwrap();
    assert_eq!(copy[..4], 12.5f32.to_le_bytes());
    assert_eq!(copy[4..], layout(64.0)[4..]);
    assert_eq!(kept(&state, id).changes.len(), 2);
}

#[test]
fn an_edit_that_cannot_be_a_maps_own_layout_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    // Refused as an edit: the tab never holds it.
    for (ops, words) in [
        (
            own("lake.wtr", "0_water.wtr", 0.0),
            "A water texture covers",
        ),
        (
            own("lake.wtr", "0_water.wtr", f32::NAN),
            "A water texture covers",
        ),
        (
            own("pond.wtr", "0_water.wtr", 8.0),
            "names the water layout lake.wtr now",
        ),
        (own("lake.wtr", r"..\0_water.wtr", 8.0), "letters, digits"),
        (own("lake.wtr", "0_water.dds", 8.0), "letters, digits"),
        (own("lake.wtr", "", 8.0), "letters, digits"),
    ] {
        let why = edited_bytes(&state, id, at, None, ops).unwrap_err();
        assert!(why.message.contains(words), "{words}: {}", why.message);
    }
    // Refused at the save: another map's layout, the shared one itself, a layout of the client that is not the map's
    // own, and a copy of a layout the client does not have.
    for (map, ops, words) in [
        (
            r"world\0.wld",
            own("lake.wtr", "pond.wtr", 8.0),
            "is the water layout of 2.wld too",
        ),
        (
            r"world\0.wld",
            own("lake.wtr", "lake.wtr", 8.0),
            "is the water layout of 1.wld too",
        ),
        (
            r"world\0.wld",
            own("lake.wtr", "spare.wtr", 8.0),
            "not this map's own by its name",
        ),
        (
            r"world\3.wld",
            own("gone.wtr", "3_water.wtr", 8.0),
            r"The client has no Entity\Water\gone.wtr",
        ),
    ] {
        let why = saved(&state, id, map, ops).unwrap_err();
        assert!(why.message.contains(words), "{words}: {}", why.message);
        assert!(
            why.message.contains("Nothing was written"),
            "{}",
            why.message
        );
    }
    assert!(kept(&state, id).changes.is_empty());
    assert!(copies(&state, id).is_empty());
    assert_eq!(named_now(&state, id, r"world\0.wld"), "lake.wtr");
    // What the page is told of a layout the client does not have.
    let info = water_info(&state, id, entry(&state, id, r"world\3.wld"), "gone.wtr").unwrap();
    assert_eq!((info.path, info.tile), (None, None));
    assert!(info.problem.unwrap().contains("The client has no"));
}

#[test]
fn a_layout_that_fails_once_staged_leaves_the_list_as_it_was_and_no_copy() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    let before = bytes_now(&state, id, at).unwrap();
    let part = || Part {
        entry: at,
        was: sha256(&before),
        bytes: field_naming(b"0_water.wtr"),
    };
    let new = |check| AddedPart {
        path: br"Entity\Water\0_water.wtr".to_vec(),
        bytes: layout(32.0),
        check,
    };
    // The layout does not read once written: the map's copy made before it goes too.
    fn never(_: &[u8]) -> studio_formats::error::Result<()> {
        Err(FormatError::invalid("not a layout"))
    }
    let why = stage_files_added(&state, id, vec![part()], vec![new(never)], None).unwrap_err();
    assert!(why.message.contains("not a layout"), "{}", why.message);
    assert!(kept(&state, id).changes.is_empty());
    assert!(copies(&state, id).is_empty());
    // The map fails read through the list that names both: the list is as it was, and the layout is not left added.
    let seen = std::cell::Cell::new(0);
    let third = |_: usize, _: &[u8]| {
        seen.set(seen.get() + 1);
        match seen.get() {
            3 => Err(FormatError::invalid("not a map")),
            _ => Ok(()),
        }
    };
    let why = stage_files_added(
        &state,
        id,
        vec![part()],
        vec![new(super::reads)],
        Some(&third),
    )
    .unwrap_err();
    assert!(why.message.contains("not a map"), "{}", why.message);
    assert!(kept(&state, id).changes.is_empty());
    assert!(copies(&state, id).is_empty());
    assert!(added_copy(&state, id, r"Entity\Water\0_water.wtr").is_none());
    assert_eq!(bytes_now(&state, id, at).unwrap(), before);
    // A path the client holds is never added over.
    let there = AddedPart {
        path: br"entity\water\LAKE.wtr".to_vec(),
        bytes: layout(32.0),
        check: super::reads,
    };
    let why = stage_files_added(&state, id, vec![part()], vec![there], None).unwrap_err();
    assert!(why.message.contains("is there already"), "{}", why.message);
    assert!(kept(&state, id).changes.is_empty());
}

#[test]
fn a_save_as_puts_the_maps_own_layout_beside_the_copy_and_never_over_another_file() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let target = out.join("mine.wld");
    let ops = || own("lake.wtr", "0_water.wtr", 32.0);
    std::fs::write(out.join("0_water.wtr"), b"mine").unwrap();
    let no = save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap_err();
    assert!(
        no.message.contains("is there and is not a water layout"),
        "{}",
        no.message
    );
    assert!(!target.exists());
    assert_eq!(std::fs::read(out.join("0_water.wtr")).unwrap(), b"mine");
    std::fs::remove_file(out.join("0_water.wtr")).unwrap();
    let saved = save(&state, id, at, &view.seen, &view.base, ops(), Some(&target)).unwrap();
    assert!(
        saved.message.contains("read again as a water layout"),
        "{}",
        saved.message
    );
    let map = std::fs::read(&target).unwrap();
    assert_eq!(ww::water_name(&map).unwrap().unwrap(), b"0_water.wtr");
    let beside = std::fs::read(out.join("0_water.wtr")).unwrap();
    assert_eq!(wtr::read(&beside).unwrap().tile, 32.0);
    assert_eq!(beside[4..], layout(64.0)[4..]);
    // The client itself has no change.
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(named_now(&state, id, r"world\0.wld"), "lake.wtr");
}

#[test]
fn a_maps_own_name_is_one_no_file_has_and_a_dungeon_has_no_water() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    // Map 0's first own name staged: map 0 asked again about the shared layout is offered the next.
    saved(
        &state,
        id,
        r"world\0.wld",
        own("lake.wtr", "0_water.wtr", 32.0),
    )
    .unwrap();
    let at = entry(&state, id, r"world\0.wld");
    let info = water_info(&state, id, at, "lake.wtr").unwrap();
    assert_eq!(info.to, "0_water2.wtr");
    assert!(super::own_name(r"world\0.wld", "0_WATER12.WTR"));
    assert!(!super::own_name(r"world\0.wld", "10_water.wtr"));
    assert!(!super::own_name(r"world\0.wld", "0_waterx.wtr"));
    // A map that names none.
    let none = water_info(&state, id, at, "").unwrap();
    assert_eq!(
        (none.tile, none.to.as_str(), none.problem),
        (None, "", None)
    );
    let mut dungeon = b"DUN\0".to_vec();
    dungeon.extend([0u8; 64]);
    let why = super::own(
        false,
        &mut dungeon,
        &Own {
            from: "lake.wtr".into(),
            to: "0_water.wtr".into(),
            tile: Some(8.0),
            ..Own::default()
        },
    )
    .unwrap_err();
    assert!(
        why.message.contains("A dungeon has no water"),
        "{}",
        why.message
    );
}

#[test]
fn a_field_holds_sky_names_and_a_dungeon_only_when_bytes_follow_its_fog() {
    // FLD, the side, four heights, four slots, one layer (name, tile size, name) and the water's name.
    const TERRAIN: usize = 4 + 4 + 8 + 4 + 4 + 256 + 4 + 256 + 256;
    const NAMES: usize = 3 * 256;
    assert!(super::sky_names(&field(false)));
    // A dungeon: its start and its layout's name, then the field's file from its placed things on.
    let mut dungeon = b"DUN\0".to_vec();
    dungeon.extend([0u8; 256]);
    dungeon.extend(&field(false)[TERRAIN..]);
    assert!(super::sky_names(&dungeon));
    dungeon.truncate(dungeon.len() - NAMES);
    assert!(!super::sky_names(&dungeon));
    assert!(!super::sky_names(b"not a map"));
}

/// What the game view is handed beside a map's file: the layout that map names as a save would write it, or as the
/// change list holds it, or the client's own; none for a map without one; refused as the save refuses.
#[test]
fn the_game_view_is_handed_the_layout_the_map_names_as_the_save_would_write_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    let handed = |ops: Vec<Op>| {
        let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
        let after = edited_bytes(&state, id, at, Some(&view.base), ops.clone()).unwrap();
        super::handed(&state, id, at, &after, &ops)
    };
    // No edits: the client's own, as it is.
    assert_eq!(
        handed(Vec::new()).unwrap(),
        Some(("lake.wtr".to_owned(), layout(64.0)))
    );
    // A setting not saved yet: the copy the save would write, under its name.
    assert_eq!(
        handed(own("lake.wtr", "0_water.wtr", 32.0)).unwrap(),
        Some(("0_water.wtr".to_owned(), layout(32.0)))
    );
    // A copy of a layout the client does not have is refused, as the save refuses it.
    let gone = entry(&state, id, r"world\3.wld");
    let after = bytes_now(&state, id, gone).unwrap();
    assert_eq!(super::handed(&state, id, gone, &after, &[]).unwrap(), None);
    let ops = own("gone.wtr", "3_water.wtr", 32.0);
    let view = edit_view(&state, id, gone, None, Vec::new(), None).unwrap();
    let after = edited_bytes(&state, id, gone, Some(&view.base), ops.clone()).unwrap();
    let why = super::handed(&state, id, gone, &after, &ops).unwrap_err();
    assert!(why.message.contains("cannot be copied"), "{}", why.message);
    // Saved: the change list's copy, which the client does not hold yet.
    saved(
        &state,
        id,
        r"world\0.wld",
        own("lake.wtr", "0_water.wtr", 32.0),
    )
    .unwrap();
    assert_eq!(
        handed(Vec::new()).unwrap(),
        Some(("0_water.wtr".to_owned(), layout(32.0)))
    );
    // A dungeon names none.
    let mut dungeon = b"DUN\0".to_vec();
    dungeon.extend([0u8; 64]);
    assert_eq!(super::handed(&state, id, at, &dungeon, &[]).unwrap(), None);
}

/// Names a map's file or a client's list may hold, with characters of more than one byte, are told apart without a
/// cut inside one; a device's name is never a layout's; and a layout the change list adds that is not this map's own
/// by its name is not written over.
#[test]
fn odd_names_are_told_apart_and_only_the_maps_own_layout_is_written() {
    assert_eq!(
        super::map_file("World\\\u{4e16}\u{754c}\u{5730}\u{56f3}"),
        None
    );
    assert_eq!(super::map_file("World\\\u{20ac}.wld"), Some("\u{20ac}.wld"));
    assert!(!super::own_name(r"world\0.wld", "0_water\u{20ac}\u{20ac}"));
    assert!(!super::own_name(r"world\0.wld", "0_water\u{20ac}.wtr"));
    assert!(super::own_name(r"world\0.wld", "0_WATER12.WTR"));
    assert!(super::check_name("0_water.wtr").is_ok());
    for device in ["CON.wtr", "nul.wtr", "COM1.wtr", "LPT9.wtr"] {
        assert!(super::check_name(device).is_err(), "{device}");
    }
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    // Map 2's own layout is staged; map 0 may not write over it though no map of the client's own files names it.
    saved(
        &state,
        id,
        r"world\2.wld",
        own("pond.wtr", "2_water.wtr", 16.0),
    )
    .unwrap();
    let why = saved(
        &state,
        id,
        r"world\0.wld",
        own("lake.wtr", "2_water.wtr", 8.0),
    )
    .unwrap_err();
    assert!(
        why.message.contains("2.wld") || why.message.contains("not this map's own by its name"),
        "{}",
        why.message
    );
    assert_eq!(named_now(&state, id, r"world\0.wld"), "lake.wtr");
    // What the window is told agrees with what the save does: a staged layout is a map's own by its name only.
    let own = |map: &str, name: &str| {
        let info = super::water_info(&state, id, entry(&state, id, map), name).unwrap();
        (info.own, info.staged, info.to)
    };
    assert_eq!(
        own(r"world\2.wld", "2_water.wtr"),
        (true, true, "2_water.wtr".to_owned())
    );
    // `spare.wtr` is named by no map and is no map's own by its name: a size for map 3 would be a copy of it.
    assert_eq!(
        own(r"world\3.wld", "spare.wtr"),
        (false, false, "3_water.wtr".to_owned())
    );
}

/// Bytes after a layout's last name, which the client does not read.
const TAIL: &[u8] = b"bytes after the last name";
/// Where a layout's first name lies, and the bytes of each name's place.
const NAMES_AT: usize = 16;
const PLACE: usize = 256;

/// A layout of two frames with bytes after its last name, and a byte after the NUL that ends its first name.
fn tailed(tile: f32) -> Vec<u8> {
    let mut out = layout(tile);
    out[NAMES_AT + 40] = 0x7f;
    out.extend(TAIL);
    out
}

/// [`opened`], with map 4 naming `tail.wtr` (a [`tailed`] layout no other map names) and map 5 naming
/// `5_water.wtr`, its own by its name, which the client holds.
fn opened_tailed(dir: &Path) -> (AppState, u64) {
    opened_with(
        dir,
        &[(b"4.wld", b"tail.wtr"), (b"5.wld", b"5_water.wtr")],
        &[(b"tail.wtr", tailed(64.0)), (b"5_water.wtr", tailed(16.0))],
    )
}

/// A name's 256-byte place as a writer leaves it: the name, then zeros.
fn place(name: &[u8]) -> [u8; PLACE] {
    let mut out = [0u8; PLACE];
    out[..name.len()].copy_from_slice(name);
    out
}

fn names(frames: &[&str]) -> Option<Vec<String>> {
    Some(frames.iter().map(|f| (*f).to_owned()).collect())
}

/// The layout the change list adds at `path`.
fn added(state: &AppState, id: u64, path: &str) -> Vec<u8> {
    std::fs::read(added_copy(state, id, path).unwrap()).unwrap()
}

#[test]
fn an_edit_kept_from_before_reads_as_it_was_kept_and_saves_as_it_did() {
    let kept_text = r#"{"op":"water","from":"lake.wtr","to":"0_water.wtr","tile":32.0}"#;
    // As the tab kept it, with the tile size typed as a whole number too.
    for text in [
        kept_text,
        r#"{"op":"water","from":"lake.wtr","to":"0_water.wtr","tile":32}"#,
    ] {
        let op: Op = serde_json::from_str(text).unwrap();
        assert_eq!(vec![op.clone()], own("lake.wtr", "0_water.wtr", 32.0));
        // Written again it names nothing it did not name.
        assert_eq!(serde_json::to_string(&op).unwrap(), kept_text);
    }
    // An edit of every setting, with what the page showed when it was made, is kept and read as it was written.
    let whole = concat!(
        r#"{"op":"water","from":"0_water.wtr","to":"0_water.wtr","tile":12.5,"color":4294967295,"interval":90,"#,
        r#""frames":["caust00.dds",""],"was":{"tile":64.0,"color":2566914047,"interval":40,"frames":["caust00.dds"]}}"#
    );
    let op: Op = serde_json::from_str(whole).unwrap();
    assert_eq!(serde_json::to_string(&op).unwrap(), whole);
    let Op::Water(o) = &op else {
        panic!("not a water edit")
    };
    assert_eq!(
        (o.tile, o.color, o.interval, o.frames.clone()),
        (
            Some(12.5),
            Some(u32::MAX),
            Some(90),
            names(&["caust00.dds", ""])
        )
    );
    assert_eq!(o.was.as_ref().map(|w| w.color), Some(0x98ff_ffff));
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let ops = vec![serde_json::from_str(kept_text).unwrap()];
    let message = saved(&state, id, r"world\0.wld", ops).unwrap();
    let words = r"its own water layout Entity\Water\0_water.wtr (the tile size 32, a copy of lake.wtr in everything";
    assert!(message.contains(words), "{message}");
    let copy = added(&state, id, r"Entity\Water\0_water.wtr");
    assert_eq!(copy[..4], 32.0f32.to_le_bytes());
    assert_eq!(copy[4..], layout(64.0)[4..]);
    assert_eq!(named_now(&state, id, r"world\0.wld"), "0_water.wtr");
}

/// Each setting saved alone: the copy is the layout it was made from in every byte but the ones that setting owns,
/// the bytes after the last name follow the names still, and the map's file differs in its water name alone.
#[test]
fn each_setting_saved_changes_only_the_bytes_it_owns_in_the_layout_and_the_water_name_in_the_map() {
    let origin = tailed(64.0);
    let names_end = NAMES_AT + 2 * PLACE;
    let spliced = |at: std::ops::Range<usize>, with: &[u8]| {
        let mut out = origin.clone();
        out.splice(at, with.iter().copied());
        out
    };
    let counted = |mut bytes: Vec<u8>, count: i32| {
        bytes[12..16].copy_from_slice(&count.to_le_bytes());
        bytes
    };
    type Case = (fn(&mut Own), Vec<u8>, &'static str);
    let cases: Vec<Case> = vec![
        (
            |o| o.color = Some(0x8000_40ff),
            spliced(4..8, &0x8000_40ffu32.to_le_bytes()),
            "(the colour 0x800040FF, a copy of tail.wtr in everything else",
        ),
        (
            |o| o.interval = Some(75),
            spliced(8..12, &75i32.to_le_bytes()),
            "(the frame time 75, a copy of",
        ),
        // The first frame reads as its name already: its place keeps the byte after its NUL.
        (
            |o| o.frames = names(&["caust00.dds", "wave.dds"]),
            spliced(NAMES_AT + PLACE..names_end, &place(b"wave.dds")),
            "(frame 2 named \"wave.dds\", a copy of",
        ),
        // A name not ending in dds is written as typed, and said to be read as the game reads it.
        (
            |o| o.frames = names(&["caust00.dds", "caust01.dds", "foam.tga"]),
            counted(spliced(names_end..names_end, &place(b"foam.tga")), 3),
            "(a frame \"foam.tga\" (read by the game as foam.dds) added after the last, a copy of",
        ),
        (
            |o| o.frames = names(&["caust00.dds"]),
            counted(spliced(NAMES_AT + PLACE..names_end, &[]), 1),
            "(its last frame taken away, a copy of",
        ),
        (
            |o| o.frames = names(&["caust00.dds", "caust01.dds"]),
            origin.clone(),
            "(its frames as they were, a copy of",
        ),
    ];
    for (with, expected, words) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (state, id) = opened_tailed(dir.path());
        let at = entry(&state, id, r"world\4.wld");
        let map = bytes_now(&state, id, at).unwrap();
        let message = saved(
            &state,
            id,
            r"world\4.wld",
            set("tail.wtr", "4_water.wtr", with),
        )
        .unwrap();
        assert!(message.contains(words), "{words}: {message}");
        let copy = added(&state, id, r"Entity\Water\4_water.wtr");
        assert_eq!(copy, expected, "{words}");
        assert!(copy.ends_with(TAIL), "{words}");
        // The layout it was copied from is as it was.
        let from = entry(&state, id, r"Entity\Water\tail.wtr");
        assert_eq!(bytes_now(&state, id, from).unwrap(), origin);
        // The map: its water name's 256 bytes, and no other.
        let now = bytes_now(&state, id, at).unwrap();
        let name_at = map.windows(8).position(|w| w == b"tail.wtr").unwrap();
        assert_eq!(now.len(), map.len());
        assert_eq!(now[..name_at], map[..name_at]);
        assert_eq!(now[name_at + PLACE..], map[name_at + PLACE..]);
        assert!(now[name_at..].starts_with(b"4_water.wtr\0"));
    }
}

#[test]
fn settings_made_one_after_another_are_one_copy_with_each_as_the_last_edit_left_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let own_now = |with: fn(&mut Own)| set("0_water.wtr", "0_water.wtr", with);
    let mut ops = own("lake.wtr", "0_water.wtr", 32.0);
    ops.extend(own_now(|o| o.color = Some(0x4010_2030)));
    ops.extend(own_now(|o| {
        o.interval = Some(90);
        o.frames = names(&["caust00.dds", "caust01.dds", "caust02.dds"]);
    }));
    ops.extend(own_now(|o| o.color = Some(0x5010_2030)));
    // An edit that names the tile size alone, as one kept from before does, takes nothing the others set.
    ops.extend(own("0_water.wtr", "0_water.wtr", 12.5));
    let mut expected = layout(12.5);
    expected[4..8].copy_from_slice(&0x5010_2030u32.to_le_bytes());
    expected[8..12].copy_from_slice(&90i32.to_le_bytes());
    expected[12..16].copy_from_slice(&3i32.to_le_bytes());
    expected.extend(place(b"caust02.dds"));
    // The game view is handed what the save writes.
    let at = entry(&state, id, r"world\0.wld");
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let after = edited_bytes(&state, id, at, Some(&view.base), ops.clone()).unwrap();
    assert_eq!(
        super::handed(&state, id, at, &after, &ops).unwrap(),
        Some(("0_water.wtr".to_owned(), expected.clone()))
    );
    let message = saved(&state, id, r"world\0.wld", ops).unwrap();
    let words = "(the tile size 12.5, the colour 0x50102030, the frame time 90, a frame \"caust02.dds\" added after \
                 the last, a copy of lake.wtr in everything else";
    assert!(message.contains(words), "{message}");
    assert_eq!(added(&state, id, r"Entity\Water\0_water.wtr"), expected);
    assert_eq!(kept(&state, id).changes.len(), 2);
    // The page is told what the layout holds now.
    let info = water_info(&state, id, at, "0_water.wtr").unwrap();
    assert_eq!(
        (info.tile, info.color, info.interval, info.frames.as_slice()),
        (
            Some(12.5),
            Some(0x5010_2030),
            Some(90),
            &["caust00.dds", "caust01.dds", "caust02.dds"].map(String::from)[..]
        )
    );
    // The same edits made again on the layout they left change nothing in it.
    let again = set("0_water.wtr", "0_water.wtr", |o| {
        o.tile = Some(12.5);
        o.color = Some(0x5010_2030);
        o.interval = Some(90);
        o.frames = names(&["caust00.dds", "caust01.dds", "caust02.dds"]);
    });
    saved(&state, id, r"world\0.wld", again).unwrap();
    assert_eq!(added(&state, id, r"Entity\Water\0_water.wtr"), expected);
}

#[test]
fn an_edit_on_another_layout_starts_again_with_its_own_settings_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let mut ops = set("lake.wtr", "0_water.wtr", |o| o.color = Some(0x4010_2030));
    ops.push(Op::Rename {
        names: "water".to_owned(),
        at: 0,
        name: "pond.wtr".to_owned(),
        held: None,
        was: None,
    });
    ops.extend(set("pond.wtr", "0_water.wtr", |o| o.interval = Some(90)));
    saved(&state, id, r"world\0.wld", ops).unwrap();
    // A copy of the second layout with its frame time alone: the colour set in the copy of the first went with it.
    let mut expected = layout(128.0);
    expected[8..12].copy_from_slice(&90i32.to_le_bytes());
    assert_eq!(added(&state, id, r"Entity\Water\0_water.wtr"), expected);
}

#[test]
fn a_setting_the_studio_does_not_write_is_refused_as_an_edit_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, r"world\0.wld");
    let lake = bytes_now(&state, id, entry(&state, id, LAKE)).unwrap();
    let full = "f".repeat(PLACE);
    type With<'a> = Box<dyn Fn(&mut Own) + 'a>;
    let cases: Vec<(With<'_>, &str)> = vec![
        (
            Box::new(|_| ()),
            "names no tile size, colour, frame time or frames",
        ),
        (
            Box::new(|o| o.interval = Some(0)),
            "what the game does with one of 0 or less is not known",
        ),
        (
            Box::new(|o| o.interval = Some(-40)),
            "A water layout's frame time of -40 is not written",
        ),
        (
            Box::new(|o| o.frames = names(&["caust00.dds", "a\0b.dds"])),
            "Water frame 2: A water frame's name holds at most 256 bytes and no NUL",
        ),
        (
            Box::new(|o| o.frames = names(&["\u{4e16}.dds"])),
            "Water frame 1: \"\u{4e16}.dds\" has a character a water frame's name cannot hold",
        ),
        (
            Box::new(|o| o.frames = names(&[&full])),
            "fills its whole place, with no NUL after it: what the game does with one is not known",
        ),
        (
            Box::new(|o| o.frames = names(&[&format!("{full}f")])),
            "holds at most 256 bytes and no NUL",
        ),
        (
            Box::new(|o| o.frames = Some(vec![String::new(); wtr::FRAMES_MOST + 1])),
            "A water layout holds at most 65536 frames, not 65537",
        ),
        (
            Box::new(|o| o.frames = Some(Vec::new())),
            "A water layout with no frame is not written: what the game does with one is not known",
        ),
    ];
    for (with, words) in &cases {
        let ops = || set("lake.wtr", "0_water.wtr", with);
        // Refused as an edit: the tab never holds it, and a save of it writes nothing.
        let why = edited_bytes(&state, id, at, None, ops()).unwrap_err();
        assert!(why.message.contains(words), "{words}: {}", why.message);
        assert!(
            why.message.contains("nothing was changed"),
            "{}",
            why.message
        );
        saved(&state, id, r"world\0.wld", ops()).unwrap_err();
    }
    assert!(kept(&state, id).changes.is_empty());
    assert!(copies(&state, id).is_empty());
    assert_eq!(named_now(&state, id, r"world\0.wld"), "lake.wtr");
    assert_eq!(
        bytes_now(&state, id, entry(&state, id, LAKE)).unwrap(),
        lake
    );
    // A name one byte short of its place, a frame without a name and the largest colour are written.
    let longest = "f".repeat(PLACE - 1);
    let ops = set("lake.wtr", "0_water.wtr", |o| {
        o.color = Some(u32::MAX);
        o.interval = Some(1);
        o.frames = names(&[&longest, ""]);
    });
    saved(&state, id, r"world\0.wld", ops).unwrap();
    let read = wtr::read(&added(&state, id, r"Entity\Water\0_water.wtr")).unwrap();
    assert_eq!((read.color, read.interval), (u32::MAX, 1));
    assert_eq!(
        read.textures,
        [wtr::name_as_read(longest.as_bytes()), Vec::new()]
    );
}

#[test]
fn undo_takes_back_the_map_and_every_setting_of_its_layout_together() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened_tailed(dir.path());
    // A layout the save adds: the map and the new file are one change, and go together.
    let ops = set("lake.wtr", "0_water.wtr", |o| {
        o.color = Some(0x4010_2030);
        o.interval = Some(90);
        o.frames = names(&["wave.dds"]);
    });
    saved(&state, id, r"world\0.wld", ops).unwrap();
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 2);
    assert_eq!(list.changes[1].with, Some(list.changes[0].id));
    assert_eq!(named_now(&state, id, r"world\0.wld"), "0_water.wtr");
    changes::undo(&state, id, list.changes[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(named_now(&state, id, r"world\0.wld"), "lake.wtr");
    assert!(added_copy(&state, id, r"Entity\Water\0_water.wtr").is_none());
    assert!(copies(&state, id).is_empty());
    assert_eq!(
        bytes_now(&state, id, entry(&state, id, LAKE)).unwrap(),
        layout(64.0)
    );

    // A layout the client holds, the map's own: written again in its place, the map's file as it was.
    let (map, own_layout) = (
        entry(&state, id, r"world\5.wld"),
        entry(&state, id, r"Entity\Water\5_water.wtr"),
    );
    let info = water_info(&state, id, map, "5_water.wtr").unwrap();
    assert_eq!(
        (info.own, info.staged, info.to.as_str()),
        (true, false, "5_water.wtr")
    );
    let before = bytes_now(&state, id, map).unwrap();
    let ops = set("5_water.wtr", "5_water.wtr", |o| {
        o.color = Some(0x4010_2030);
        o.frames = names(&["caust00.dds", "caust01.dds", "wave.dds"]);
    });
    let message = saved(&state, id, r"world\5.wld", ops).unwrap();
    assert!(
        message.contains(
            r#"its own water layout Entity\Water\5_water.wtr (the colour 0x40102030, a frame "wave.dds" added after the last)"#
        ),
        "{message}"
    );
    // The words are the layout's, not a painted texture's: the map's file is said to be as it was.
    for words in [
        r"Of world\5.wld, its own water layout",
        "The map file itself is as it was",
        "reads as a water layout",
    ] {
        assert!(message.contains(words), "{words}: {message}");
    }
    assert!(!message.contains("coverage"), "{message}");
    let mut expected = tailed(16.0);
    expected[4..8].copy_from_slice(&0x4010_2030u32.to_le_bytes());
    expected[12..16].copy_from_slice(&3i32.to_le_bytes());
    let names_end = NAMES_AT + 2 * PLACE;
    expected.splice(names_end..names_end, place(b"wave.dds"));
    assert_eq!(bytes_now(&state, id, own_layout).unwrap(), expected);
    assert_eq!(bytes_now(&state, id, map).unwrap(), before);
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    assert!(
        matches!(&list.changes[0].change, Change::Replace { entry, .. } if *entry == own_layout)
    );
    changes::undo(&state, id, list.changes[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(bytes_now(&state, id, own_layout).unwrap(), tailed(16.0));
    assert_eq!(bytes_now(&state, id, map).unwrap(), before);
    assert!(copies(&state, id).is_empty());
}

#[test]
fn settings_made_for_a_layout_the_map_no_longer_names_are_said_and_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    // A layout of the map's own with a tile size set, then another layout picked for the map: the settings were
    // made for the first, and the save says they are not written.
    let mut ops = own("lake.wtr", "0_water.wtr", 8.0);
    ops.push(Op::Rename {
        names: ww::WATER.to_owned(),
        at: 0,
        name: "pond.wtr".to_owned(),
        held: None,
        was: None,
    });
    let message = saved(&state, id, r"world\0.wld", ops).unwrap();
    assert!(
        message.contains(
            "The water settings made for 0_water.wtr are not written: the map names pond.wtr now."
        ),
        "{message}"
    );
    assert_eq!(named_now(&state, id, r"world\0.wld"), "pond.wtr");
    let staged = kept(&state, id).changes;
    assert!(
        !staged
            .iter()
            .any(|c| matches!(c.change, Change::Add { .. })),
        "no layout is added for settings that are not written"
    );
    // Settings that are written say nothing of the kind.
    let message = saved(
        &state,
        id,
        r"world\1.wld",
        own("LAKE.WTR", "1_water.wtr", 8.0),
    )
    .unwrap();
    assert!(!message.contains("are not written"), "{message}");
}

#[test]
fn a_map_that_does_not_read_is_taken_to_name_a_layout_its_bytes_hold() {
    // A map with bytes after its last list is not read as a map, so its lists cannot be told apart.
    let mut odd = field_naming(b"Lake.wtr");
    odd.extend([7u8; 5]);
    assert!(
        ww::water_name(&odd).is_err()
            || studio_formats::legacy::world::read_wld(&odd, false).is_err()
    );
    assert!(super::holds_name(&odd, "lake.wtr"));
    assert!(super::holds_name(&odd, "LAKE.WTR"));
    assert!(!super::holds_name(&odd, "pond.wtr"));
    assert!(!super::holds_name(&odd, ""));
    // Only a whole name to its end: not the start of a longer one.
    assert!(!super::holds_name(&odd, "lake.wt"));
}

#[test]
fn frames_changed_one_by_one_are_held_to_what_one_save_can_copy() {
    // A layout of 2,048 frames is 512 KiB: every frame named again would copy it 2,048 times, a gibibyte.
    let mut big = layout(64.0);
    big[12..16].copy_from_slice(&2048i32.to_le_bytes());
    big.truncate(16);
    for n in 0..2048 {
        big.extend(place(format!("f{n}.dds").as_bytes()));
    }
    let had: Vec<String> = (0..2048).map(|n| format!("f{n}.dds")).collect();
    let mut words = Vec::new();
    // One frame named again, and one added: a few copies.
    let mut one = had.clone();
    one[7] = "g7.dds".to_owned();
    one.push("last.dds".to_owned());
    let out = super::with_frames(&big, &one, &mut words).unwrap();
    assert_eq!(wtr::read(&out).unwrap().textures.len(), 2049);
    // Every frame named again: refused before any copy is made.
    let all: Vec<String> = (0..2048).map(|n| format!("g{n}.dds")).collect();
    let why = super::with_frames(&big, &all, &mut words)
        .unwrap_err()
        .to_string();
    assert!(
        why.contains(
            "2048 of its frames would change: that is more than the studio changes in one save"
        ),
        "{why}"
    );
}
