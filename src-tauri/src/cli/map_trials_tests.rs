//! The longer trials on a client made here: a folder with two fields that share a water layout, the first field's
//! coverage, and a dungeon with its layout. What each trial says, what it refuses, and that no file is written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use studio_formats::legacy::coverage;

use super::{ALL, EVERY, STARTS, Scratch, check_in};
use crate::cli::map_trials::walk;
use crate::legacy::map_edit::Op;
use crate::legacy::map_edit_tests::field;
use studio_formats::legacy::world_write::Form;

/// A water layout of two frames with the tile size `tile`.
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

/// A coverage picture of four by four texels, one level, every alpha `fill`.
fn picture(fill: u8) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    out[..4].copy_from_slice(b"DDS ");
    out[4..8].copy_from_slice(&124u32.to_le_bytes());
    out[12..16].copy_from_slice(&4u32.to_le_bytes());
    out[16..20].copy_from_slice(&4u32.to_le_bytes());
    out[28..32].copy_from_slice(&1u32.to_le_bytes());
    out[84..88].copy_from_slice(b"DXT3");
    out.extend_from_slice(&[fill; 8]);
    out.extend_from_slice(&[0x10, 0x84, 0x10, 0x84, 0, 0, 0, 0]);
    out
}

/// A dungeon with no placement that names the layout `dg` (the clients' `Login2.wld` is one such, 688 bytes).
fn dungeon(dg: &[u8]) -> Vec<u8> {
    let mut w = b"DUN\0".to_vec();
    let mut name = [0u8; 256];
    name[..dg.len()].copy_from_slice(dg);
    w.extend(name);
    w.extend([0u8; 7 * 8 + 8]);
    w.extend([0u8; 256 + 4 + 12 + 12 * 4 + 11 * 4]);
    w
}

/// A dungeon layout with no texture and no octree: its box, no name, no lightmap, no root.
fn empty_dg() -> Vec<u8> {
    let mut out = Vec::new();
    for v in [0.0f32, 0.0, 0.0, 8.0, 8.0, 8.0] {
        out.extend(v.to_le_bytes());
    }
    out.extend([0u8; 12]);
    out
}

/// The client: `world\0.wld` and `world\1.wld` name the water layout `lake`, `world\2.wld` is a dungeon.
fn client(dir: &Path) {
    let put = |name: &str, bytes: &[u8]| {
        let at = dir.join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    };
    put(r"world/0.wld", &field(false));
    put(r"world/1.wld", &field(false));
    put(r"world/2.wld", &dungeon(b"cave.dg"));
    put(r"Entity/Water/lake", &layout(64.0));
    put(r"Dungeon/cave.dg", &empty_dg());
    let (folder, map) = coverage::folder_of(r"world\0.wld").unwrap();
    let name = format!("{folder}\\{}", coverage::file_name(&map, 0, 0, 0));
    put(&name.replace('\\', "/"), &picture(0));
}

/// Every file below `dir`, by its path, with its bytes.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut walk = vec![dir.to_path_buf()];
    while let Some(at) = walk.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                true => walk.push(path),
                false => {
                    let name = path.strip_prefix(dir).unwrap().to_string_lossy();
                    out.insert(name.into_owned(), std::fs::read(&path).unwrap());
                }
            }
        }
    }
    out
}

fn trials_of(start: &str) -> &'static [&'static str] {
    // `--test-all` runs every trial of a map, and the client's other kinds of file with them (test_all.rs).
    match start {
        "--test-all" => EVERY,
        _ => STARTS.iter().find(|(name, _)| *name == start).unwrap().1,
    }
}

fn report(path: &Path, start: &str) -> (Value, bool) {
    let base = tempfile::tempdir().unwrap();
    let (text, failed) = check_in(path, Some(false), base.path(), trials_of(start)).unwrap();
    assert_eq!(
        std::fs::read_dir(base.path()).unwrap().count(),
        0,
        "the scratch folder goes with the run"
    );
    (serde_json::from_str(&text).unwrap(), failed)
}

fn said<'a>(v: &'a Value, map: usize, trial: &str) -> &'a str {
    v["files"][map]["trials"][trial].as_str().unwrap_or("")
}

#[test]
fn every_trial_runs_on_a_folder_client_and_writes_no_file_of_it() {
    let dir = tempfile::tempdir().unwrap();
    client(dir.path());
    let before = files(dir.path());
    let (v, failed) = report(dir.path(), "--test-all");
    assert!(!failed, "{v:#}");
    assert_eq!((&v["maps"], &v["failed"]), (&3.into(), &0.into()));
    // The first field: every trial of a field runs.
    for trial in ["save", "move", "add"] {
        assert_eq!(said(&v, 0, trial), "ok", "{trial}");
    }
    assert_eq!(
        said(&v, 0, "edit"),
        "ok: moved, turned, tilted, copied and removed; five edits undone and redone"
    );
    let terrain = said(&v, 0, "terrain");
    assert!(
        terrain.starts_with(
            "ok: a layer added, a layer's texture replaced, the ground sculpted, the ground painted, coverage \
             painted ("
        ) && terrain.ends_with("; 5 edits undone and redone"),
        "{terrain}"
    );
    assert_eq!(
        said(&v, 0, "dungeon"),
        "skipped: a field has no dungeon layout"
    );
    let water = said(&v, 0, "water");
    assert!(
        water.starts_with(
            "ok: given a layout of its own with a tile size of 65 (was 64), a copy under its own name; the shared \
             lake, which 1 other map(s) name, is not what the edit writes"
        ),
        "{water}"
    );
    // The second field has no coverage in the client: its terrain trial says what it left out.
    let terrain = said(&v, 1, "terrain");
    assert!(
        terrain.starts_with("ok: ")
            && terrain.contains("4 edits undone and redone")
            && terrain.contains(
                "no coverage painted: no coverage texture of the map's first tile was found"
            ),
        "{terrain}"
    );
    // The dungeon: its layout is written back, and it has no ground and no place.
    let dungeon = said(&v, 2, "dungeon");
    assert!(
        dungeon.starts_with("ok: cave.dg written back byte for byte; 0 storey(s) at no height"),
        "{dungeon}"
    );
    assert_eq!(said(&v, 2, "terrain"), "skipped: a dungeon has no ground");
    assert_eq!(said(&v, 2, "edit"), "skipped: the map has no place");
    assert!(said(&v, 2, "water").starts_with("skipped: "), "{v:#}");
    let note = v["note"].as_str().unwrap();
    assert!(
        note.contains("The maps' other files were read from") && !note.contains("not listed"),
        "{note}"
    );
    assert_eq!(
        files(dir.path()),
        before,
        "no file of the client was written"
    );
}

#[test]
fn each_named_start_runs_its_own_trial_and_a_loose_map_reads_the_folder_above_its_world_folder() {
    let dir = tempfile::tempdir().unwrap();
    client(dir.path());
    let before = files(dir.path());
    let map = dir.path().join("world").join("0.wld");
    for (start, trial) in [
        ("--test-edits", "edit"),
        ("--test-terrain", "terrain"),
        ("--test-water", "water"),
        ("--test-dungeon", "dungeon"),
    ] {
        let (v, failed) = report(&map, start);
        let ran = v["files"][0]["trials"].as_object().unwrap();
        assert_eq!(ran.len(), 1, "{start}: {v:#}");
        assert!(ran.contains_key(trial), "{start}: {v:#}");
        // The map is a field: the dungeon trial is skipped on it, and a start whose one trial ran on no map fails.
        assert_eq!(failed, trial == "dungeon", "{start}: {v:#}");
    }
    // The loose map's coverage and water are found in the folder above `world`.
    let (v, _) = report(&map, "--test-terrain");
    assert!(
        said(&v, 0, "terrain").contains("coverage painted ("),
        "{v:#}"
    );
    let (v, _) = report(&map, "--test-water");
    assert!(said(&v, 0, "water").starts_with("ok: "), "{v:#}");
    let (v, _) = report(&dir.path().join("world").join("2.wld"), "--test-dungeon");
    assert!(said(&v, 0, "dungeon").starts_with("ok: cave.dg"), "{v:#}");
    // The three trials of `--map-check` open no client at all.
    let (v, failed) = report(&map, "--map-check");
    assert!(!failed && !v["note"].as_str().unwrap().contains("other files"));
    assert_eq!(trials_of("--map-check"), ALL);
    assert_eq!(files(dir.path()), before);
}

#[test]
fn what_a_trial_cannot_read_is_said_and_what_reads_wrongly_fails_the_start() {
    // A map alone in a folder: the client has none of its other files, and each trial says which.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("0.wld"), field(false)).unwrap();
    std::fs::write(dir.path().join("2.wld"), dungeon(b"cave.dg")).unwrap();
    let (v, failed) = report(dir.path(), "--test-all");
    assert!(!failed, "{v:#}");
    assert_eq!(
        said(&v, 0, "water"),
        r"skipped: the client has no Entity\Water\lake"
    );
    assert_eq!(said(&v, 1, "dungeon"), "skipped: the client has no cave.dg");
    assert!(
        said(&v, 0, "terrain").contains("no coverage painted"),
        "{v:#}"
    );

    // A layout the client holds and the reader refuses fails its trial, with the reader's words: a damaged file and
    // a damaged reader look the same, and neither is a dungeon or a water that was tried.
    let dir = tempfile::tempdir().unwrap();
    client(dir.path());
    std::fs::write(dir.path().join("Dungeon").join("cave.dg"), b"short").unwrap();
    std::fs::write(dir.path().join("Entity").join("Water").join("lake"), b"no").unwrap();
    let (v, failed) = report(dir.path(), "--test-all");
    assert!(failed, "{v:#}");
    assert!(
        said(&v, 2, "dungeon").starts_with("failed: cave.dg is not read ("),
        "{v:#}"
    );
    assert!(
        said(&v, 0, "water").starts_with(r"failed: Entity\Water\lake is not read ("),
        "{v:#}"
    );
    assert_eq!(
        v["trials"]["water"],
        json!({ "ok": 0, "skipped": 1, "failed": 2 })
    );

    // A coverage texture that is no coverage picture fails the terrain trial, and with it the start.
    let dir = tempfile::tempdir().unwrap();
    client(dir.path());
    let (folder, map) = coverage::folder_of(r"world\0.wld").unwrap();
    let name = format!("{folder}\\{}", coverage::file_name(&map, 0, 0, 0));
    std::fs::write(dir.path().join(name.replace('\\', "/")), b"DDS no").unwrap();
    let (v, failed) = report(dir.path(), "--test-terrain");
    assert!(failed, "{v:#}");
    let why = said(&v, 0, "terrain");
    assert!(
        why.starts_with("failed: ") && why.contains("does not read as coverage"),
        "{why}"
    );
    assert_eq!(v["failed"], 1);

    // A client that already holds the trial's own water layout: the trial would take its name, so it fails.
    let dir = tempfile::tempdir().unwrap();
    client(dir.path());
    let own = dir
        .path()
        .join("Entity")
        .join("Water")
        .join("studio-map-check.wtr");
    std::fs::write(own, layout(1.0)).unwrap();
    let (v, failed) = report(dir.path(), "--test-water");
    assert!(failed, "{v:#}");
    assert!(
        said(&v, 0, "water").contains("the trial would take its name"),
        "{v:#}"
    );
}

#[test]
fn a_step_that_does_not_check_fails_the_walk_with_its_number_and_an_edit_refused_fails_it_in_the_editors_words()
 {
    let base = tempfile::tempdir().unwrap();
    let scratch = Scratch::under(base.path()).unwrap();
    let form = Form::World { episode8: false };
    let bytes = field(false);
    let op = |x: &str| Op::Set {
        list: "place0".to_owned(),
        row: 0,
        column: "x".to_owned(),
        value: x.to_owned(),
        also: Vec::new(),
        held: None,
        was: Vec::new(),
    };
    let ops = [op("7"), op("9")];
    walk(form, &bytes, &ops, &scratch, &|_, _, _| Ok(())).unwrap();
    let why = walk(form, &bytes, &ops, &scratch, &|k, before, now| match k {
        2 if before != now => Err("not as wanted".to_owned()),
        _ => Ok(()),
    })
    .unwrap_err();
    assert_eq!(why, "step 2: not as wanted");
    // A row the map does not have: the editor's own refusal, and nothing else is tried.
    let none = [Op::RemoveRow {
        list: "place0".to_owned(),
        row: 99,
        held: None,
        with_server: None,
    }];
    let why = walk(form, &bytes, &none, &scratch, &|_, _, _| Ok(())).unwrap_err();
    assert!(!why.is_empty() && !why.starts_with("step"), "{why}");
    scratch.finish().unwrap();
}
