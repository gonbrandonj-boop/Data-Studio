//! A folder of extracted files opened as a place: never a client's own folder, a folder
//! above clients or a server's `Data`; never a client's `data.sah`, `data.saf` or program
//! written through it; none of a project's release, keys or layouts.
//! Beside an open client: a place inside it opens and writes whichever opens first; any other folder project there
//! does not. On temporary folders only.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::changes::{ClientChanges, Target, delete, rename, undo};
use super::changes_tests::{AT, seen};
use super::extract::open_folder;
use super::import::{import, replace};
use super::places;
use super::save::save;
use super::tests::{client, listing, state};
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

/// A client as the samples are: `data.sah`, `data.saf`, `game.exe`, and the folder an old tool extracted it to.
fn client_folder(dir: &Path) -> PathBuf {
    client(dir, false);
    std::fs::write(dir.join("game.exe"), b"MZ the game").unwrap();
    let data = dir.join("Extracted at 12.10.2026 9.09.20 PM").join("Data");
    std::fs::create_dir_all(data.join("tools")).unwrap();
    std::fs::write(data.join("readme.txt"), b"hello").unwrap();
    std::fs::write(data.join("tools").join("eft.exe"), b"MZ a tool").unwrap();
    data
}

fn refused<T: std::fmt::Debug>(result: crate::error::CommandResult<T>) -> String {
    result.unwrap_err().message
}

/// Nothing was kept for a refused folder: no place, no work folder.
fn nothing_kept(profile: &Path) {
    assert!(places::recent(profile).is_empty());
}

/// P2 and P3: a client's own folder, and a folder above two clients, are refused before anything is written, in words
/// that say why; nothing of them is listed again or changed.
#[test]
fn a_client_folder_or_one_above_clients_never_opens_as_an_extracted_folder() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let clients = dir.path().join("Clients");
    client_folder(&clients.join("EP4"));
    client(&clients.join("EP8"), true);
    let before = files(&clients);
    for picked in [clients.join("EP4"), clients.clone()] {
        let why = refused(open_folder(&state, &picked, Some(false)));
        assert!(why.contains("holds an old client"), "{why}");
        assert!(why.contains("data.sah"), "{why}");
    }
    assert_eq!(files(&clients), before);
    assert!(state.project().is_err());
    nothing_kept(&profile);
}

/// Every file below `dir` with its size and time (a folder's own time is left out: NTFS shows it late in its parent's
/// listing, though nothing was written).
fn files(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    listing(dir)
        .into_iter()
        .filter(|(path, ..)| path.is_file())
        .collect()
}

/// A server's `Data` (its `Map.ini`, `Map\*.svmap`, `NpcQuest.SData`), and a folder above it, are refused in words that
/// say what it is and where the studio opens its files today; a client's `World\*.svmap` is not a server's.
#[test]
fn a_servers_folder_never_opens_as_an_extracted_folder() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let server = dir.path().join("Server").join("Bin").join("Data");
    std::fs::create_dir_all(server.join("Map")).unwrap();
    std::fs::write(server.join("Map").join("0.svmap"), b"map").unwrap();
    std::fs::write(server.join("Map.ini"), b"[Map]").unwrap();
    for (marks, picked) in [
        ("all", server.clone()),
        ("above", dir.path().join("Server")),
    ] {
        let why = refused(open_folder(&state, &picked, Some(false)));
        assert!(why.contains("holds a server's file"), "{marks}: {why}");
        assert!(why.contains("“Open a table file”"), "{marks}: {why}");
        assert!(!why.contains("later"), "{marks}: {why}");
        // The folder above a server's Data is not called one, and Server maps is found.
        assert!(
            !why.contains("it is a server's Data folder"),
            "{marks}: {why}"
        );
        assert!(
            why.contains("Server maps on the Worlds page of an open project"),
            "{marks}: {why}"
        );
    }
    for mark in ["Map.ini", "NpcQuest.SData"] {
        let one = dir.path().join(format!("only {mark}"));
        std::fs::create_dir_all(&one).unwrap();
        std::fs::write(one.join(mark), b"x").unwrap();
        assert!(
            refused(open_folder(&state, &one, Some(false))).contains("holds a server's file"),
            "{mark}"
        );
    }
    let svmap = dir.path().join("only svmap");
    std::fs::create_dir_all(svmap.join("map")).unwrap();
    std::fs::write(svmap.join("map").join("12.SVMAP"), b"x").unwrap();
    assert!(refused(open_folder(&state, &svmap, Some(false))).contains("holds a server's file"));
    nothing_kept(&profile);

    let client_data = dir.path().join("EP6 Data");
    std::fs::create_dir_all(client_data.join("World")).unwrap();
    std::fs::write(client_data.join("World").join("0.svmap"), b"map").unwrap();
    open_folder(&state, &client_data, Some(false)).unwrap();
}

/// An extracted folder inside a client's folder opens, and the words say that edits change its files, not the
/// client's data.sah or data.saf.
#[test]
fn an_extracted_folder_inside_a_client_opens_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let extracted = client_folder(&dir.path().join("EP4"));
    let beside = dir.path().join("EP4").join("Data");
    std::fs::create_dir_all(&beside).unwrap();
    std::fs::write(beside.join("readme.txt"), b"hello").unwrap();
    let words =
        "This folder is inside the client EP4: edits change these files, not data.sah or data.saf.";
    for data in [extracted, beside] {
        let note = open_folder(&state, &data, Some(false))
            .unwrap()
            .client
            .unwrap()
            .note;
        assert_eq!(note.as_deref(), Some(words), "{}", data.display());
    }
    let elsewhere = dir.path().join("Mine").join("Data");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("readme.txt"), b"hello").unwrap();
    assert_eq!(
        open_folder(&state, &elsewhere, Some(false))
            .unwrap()
            .client
            .unwrap()
            .note,
        None
    );
}

/// Every change `tries` stages, saved: each Save is refused, the list keeps the change with the reason, and it is undone.
fn refused_saves(state: &AppState, id: u64, tries: &[Stage<'_>]) {
    for stage in tries {
        let staged = stage(state, id, &seen(state, id));
        let saved = save(state, id, &seen(state, id), AT).unwrap();
        assert!(!saved.saved);
        assert!(
            saved
                .message
                .contains("never written from an extracted folder"),
            "{}",
            saved.message
        );
        assert_eq!(saved.changes.unwrap().rows.len(), 1);
        undo(state, id, staged.rows[0].id).unwrap();
    }
}

/// A change a test stages in the open extracted folder `id`, whose view shows `seen`.
type Stage<'a> = Box<dyn Fn(&AppState, u64, &str) -> ClientChanges + 'a>;

/// A file named `name` in a new folder below `dir`, to import.
fn named(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(format!("import {name}")).join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"NEW").unwrap();
    path
}

/// Defence in depth (through the change list and its Save): an extracted folder's Save never writes, replaces
/// or removes a file named data.sah or data.saf, or a program (`.exe`), whatever the folder holds; the folder is left as
/// it was.
#[test]
fn a_place_never_writes_a_clients_index_data_or_programs() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = client_folder(&dir.path().join("EP4"));
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let tool = entry(&state, id, b"tools\\eft.exe");
    let tools = node(&state, id, "tools");
    let before = files(&dir.path().join("EP4"));
    let new = named(dir.path(), "eft.exe");
    let (sah, saf) = (named(dir.path(), "data.sah"), named(dir.path(), "DATA.SAF"));
    let tries: [Stage<'_>; 4] = [
        Box::new(|s, id, seen| replace(s, id, seen, tool, &new).unwrap()),
        Box::new(|s, id, seen| delete(s, id, seen, &[tool], &[]).unwrap()),
        Box::new(|s, id, seen| {
            import(s, id, seen, 0, std::slice::from_ref(&sah), &[], None).unwrap()
        }),
        Box::new(|s, id, seen| {
            import(s, id, seen, tools, std::slice::from_ref(&saf), &[], None).unwrap()
        }),
    ];
    refused_saves(&state, id, &tries);
    assert_eq!(files(&dir.path().join("EP4")), before);
}

/// A folder that holds the local profile is refused in a place's words (it never says "project folder"), before
/// anything is written.
#[test]
fn a_folder_that_holds_the_profile_is_refused_in_a_places_words() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let profile = home.join("AppData").join("Local");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(home.join("readme.txt"), b"hello").unwrap();
    let why = refused(open_folder(&state(&profile), &home, Some(false)));
    assert!(
        why.contains("pick the extracted Data folder itself"),
        "{why}"
    );
    assert!(!why.contains("project folder"), "{why}");
    nothing_kept(&profile);
}

/// The entry of the open folder `id` named `name`.
fn entry(state: &AppState, id: u64, name: &[u8]) -> usize {
    let archive = state.archive(id).unwrap();
    (0..archive.pack.entries().len())
        .find(|&i| archive.pack.entry_name_bytes(i) == Some(name))
        .unwrap()
}

/// The tree's folder named `name` in the archive open as `id`.
fn node(state: &AppState, id: u64, name: &str) -> usize {
    let nodes = tree_of(state, id).unwrap();
    nodes.iter().position(|n| n.name == name).unwrap()
}

/// The client in `ep4` and the place at `data` inside it, opened in `state`, the client first or last; the place's
/// header words and its folder's archive id.
fn open_both(
    state: &AppState,
    ep4: &Path,
    data: &Path,
    client_first: bool,
) -> (Option<String>, u64) {
    let sah = ep4.join("data.sah");
    if client_first {
        open(state, &sah).unwrap();
    }
    let view = open_folder(state, data, Some(false)).unwrap();
    if !client_first {
        open(state, &sah).unwrap();
    }
    (view.client.unwrap().note, view.id)
}

/// An extracted folder inside a client opens, and its own files are saved, the same whichever opens
/// first, the client or the folder; the client's own files stay as they were.
#[test]
fn a_place_inside_a_client_opens_and_writes_the_same_whichever_opens_first() {
    let dir = tempfile::tempdir().unwrap();
    let ep4 = dir.path().join("EP4");
    let data = client_folder(&ep4);
    let the_clients = || {
        files(&ep4)
            .into_iter()
            .filter(|(path, ..)| !path.starts_with(&data))
            .collect::<Vec<_>>()
    };
    let before = the_clients();
    let mut notes = Vec::new();
    for (order, client_first) in [("client, then place", true), ("place, then client", false)] {
        let state = state(&dir.path().join(order));
        let (note, id) = open_both(&state, &ep4, &data, client_first);
        let readme = entry(&state, id, b"readme.txt");
        let new = dir.path().join(order).join("readme.txt");
        std::fs::write(&new, order.as_bytes()).unwrap();
        replace(&state, id, &seen(&state, id), readme, &new).unwrap();
        let saved = save(&state, id, &seen(&state, id), AT).unwrap();
        assert!(saved.saved, "{order}: {}", saved.message);
        assert_eq!(
            std::fs::read(data.join("readme.txt")).unwrap(),
            order.as_bytes()
        );
        notes.push(note);
    }
    assert_eq!(notes[0], notes[1]);
    assert!(
        notes[0]
            .as_deref()
            .is_some_and(|n| n.contains("inside the client EP4"))
    );
    assert_eq!(the_clients(), before);
}

/// Whichever opened first, a place inside an open client never writes, replaces, removes or renames to a file
/// named data.sah or data.saf, or a program; the client's folder lists the same.
#[test]
fn a_place_inside_an_open_client_never_writes_its_index_data_or_programs() {
    let dir = tempfile::tempdir().unwrap();
    let ep4 = dir.path().join("EP4");
    let data = client_folder(&ep4);
    let before = files(&ep4);
    let new = named(dir.path(), "eft.exe");
    let imports = ["data.saf", "Game.EXE"].map(|name| named(dir.path(), name));
    let into_tools = named(dir.path(), "DATA.SAF");
    for client_first in [true, false] {
        let state = state(&dir.path().join(format!("profile {client_first}")));
        let (_, id) = open_both(&state, &ep4, &data, client_first);
        let tool = entry(&state, id, b"tools\\eft.exe");
        let readme = entry(&state, id, b"readme.txt");
        let tools = node(&state, id, "tools");
        let mut tries: Vec<Stage<'_>> = vec![
            Box::new(|s, id, seen| replace(s, id, seen, tool, &new).unwrap()),
            Box::new(|s, id, seen| delete(s, id, seen, &[tool], &[]).unwrap()),
            Box::new(|s, id, seen| rename(s, id, seen, Target::File(tool), "eft.txt").unwrap()),
            Box::new(|s, id, seen| rename(s, id, seen, Target::File(readme), "Data.Sah").unwrap()),
            Box::new(|s, id, seen| {
                import(
                    s,
                    id,
                    seen,
                    tools,
                    std::slice::from_ref(&into_tools),
                    &[],
                    None,
                )
                .unwrap()
            }),
        ];
        for path in &imports {
            tries.push(Box::new(move |s, id, seen| {
                import(s, id, seen, 0, std::slice::from_ref(path), &[], None).unwrap()
            }));
        }
        refused_saves(&state, id, &tries);
        assert_eq!(files(&ep4), before, "client first {client_first}");
    }
}

/// At Home's door too: with a client open, a folder that holds it does not open as an extracted folder, also when
/// the client is in a folder whose name has no Windows-1252 spelling (refused as any folder above a client is);
/// nothing is written there.
#[test]
fn a_folder_holding_an_open_client_does_not_open_as_an_extracted_folder() {
    let dir = tempfile::tempdir().unwrap();
    let games = dir.path().join("Games");
    let sah = client(&games.join("샤이아 EP4"), false);
    std::fs::write(games.join("readme.txt"), b"hello").unwrap();
    let before = files(&games);
    let state = state(&dir.path().join("profile"));
    open(&state, &sah).unwrap();
    let why = refused(open_folder(&state, &games, Some(false)));
    assert!(
        why.contains("holds an old client's data.sah or data.saf"),
        "{why}"
    );
    assert!(state.project().is_err());
    assert_eq!(files(&games), before);
}

/// A place's first open refused (its folder holds an open client, in a folder whose name has no Windows-1252
/// spelling) keeps no manifest, so no file or folder is kept in the profile and no place is listed.
#[test]
fn a_refused_first_open_of_a_place_keeps_no_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let games = dir.path().join("Games");
    let sah = client(&games.join("샤이아 EP4"), false);
    std::fs::write(games.join("readme.txt"), b"x").unwrap();
    open(&state, &sah).unwrap();
    let before = (
        super::build_tests::listing(&profile),
        places::recent(&profile).len(),
    );
    let why = refused(open_folder(&state, &games, Some(false)));
    assert!(
        why.contains("holds an old client's data.sah or data.saf"),
        "{why}"
    );
    let after = (
        super::build_tests::listing(&profile),
        places::recent(&profile).len(),
    );
    assert_eq!(after, before);
}

/// `path` made `len` bytes long without taking the disk: a sparse file (fsutil, as the archive tests make them).
fn sparse(path: &Path, len: u64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::File::create(path).unwrap();
    if cfg!(windows) {
        let marked = std::process::Command::new("fsutil")
            .args(["sparse", "setflag"])
            .arg(path)
            .output()
            .unwrap();
        assert!(marked.status.success(), "{marked:?}");
    }
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_len(len).unwrap();
}

/// A client the folder's list leaves out still keeps the folder above it from opening: one
/// in a folder whose name has no Windows-1252 spelling, a data.saf over 4 GiB, one deeper than the game reads.
#[test]
fn a_client_the_folders_list_leaves_out_still_keeps_the_folder_above_it_closed() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let games = dir.path().join("Games");
    client(&games.join("사이아").join("EP4"), false);
    let big = dir.path().join("Big");
    sparse(&big.join("EP6").join("data.saf"), 5 << 30);
    let deep = dir.path().join("Deep");
    client(&(0..40).fold(deep.clone(), |p, _| p.join("d")), false);
    for picked in [games, big, deep] {
        let why = refused(open_folder(&state, &picked, Some(false)));
        assert!(
            why.contains("holds an old client"),
            "{}: {why}",
            picked.display()
        );
    }
    nothing_kept(&profile);
}
