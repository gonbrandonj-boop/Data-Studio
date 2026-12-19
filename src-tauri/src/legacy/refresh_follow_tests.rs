//! After Refresh lists an extracted folder again, every file another program added or removed moves the files
//! after it to another place in the list. A tab names its file by that place, so Refresh tells it where its file is now,
//! or that it is gone: an edit made after Refresh lands in the tab's own file, never in the one now at its old place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::changes::Change;
use super::changes_tests::{kept, write};
use super::extract::open_folder;
use super::extracted::refresh;
use super::map_edit::{self, Op};
use super::map_edit_tests::field;
use super::places;
use super::tests::state;
use crate::commands::archive::canonical;
use crate::state::AppState;

/// A folder of extracted files: `world\0.txt`, then `world\a.wld` and `world\b.wld`, the same field byte for byte.
fn folder(dir: &Path) -> PathBuf {
    let data = dir.join("Client").join("Data");
    write(&data.join("world").join("0.txt"), b"first");
    write(&data.join("world").join("a.wld"), &field(false));
    write(&data.join("world").join("b.wld"), &field(false));
    data
}

/// The place in the list of the open archive `id` of the file named `name`, if it is listed.
fn place(state: &AppState, id: u64, name: &[u8]) -> Option<usize> {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    (0..pack.entries().len()).find(|&i| pack.entry_name_bytes(i) == Some(name))
}

fn name(state: &AppState, id: u64, at: usize) -> Vec<u8> {
    state
        .archive(id)
        .unwrap()
        .pack
        .entry_name_bytes(at)
        .unwrap()
        .to_vec()
}

fn x_of(list_row: usize, value: &str) -> Op {
    super::map_edit_tests::set("place0", list_row, "x", value)
}

/// The files the change list replaces, by name.
fn replaced(state: &AppState, id: u64) -> Vec<Vec<u8>> {
    let list = kept(state, id);
    (list.changes.iter())
        .filter_map(|s| match s.change {
            Change::Replace { entry, .. } => Some(name(state, id, entry)),
            _ => None,
        })
        .collect()
}

/// The folder `data` opened, with the places of `world\a.wld` and `world\b.wld`.
fn opened(state: &AppState, data: &Path) -> (u64, usize, usize) {
    let id = open_folder(state, data, Some(false)).unwrap().id;
    let a = place(state, id, br"world\a.wld").unwrap();
    let b = place(state, id, br"world\b.wld").unwrap();
    (id, a, b)
}

#[test]
fn refresh_follows_each_file_by_name_to_its_new_place_in_a_reordered_list() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = folder(dir.path());
    let (id, a, b) = opened(&state, &data);
    let txt = place(&state, id, br"world\0.txt").unwrap();

    // Another program adds files listed before them: every place moves.
    write(&data.join("Effect").join("new.dds"), b"NEW");
    write(&data.join("world").join("00.txt"), b"before");
    let r = refresh(&state, id, None, &[b, txt, a]).unwrap();
    let now: Vec<usize> = r.follow.iter().map(|p| p.unwrap()).collect();
    assert_ne!(
        now,
        vec![b, txt, a],
        "nothing moved: the test proves nothing"
    );
    let names: Vec<Vec<u8>> = now.iter().map(|&at| name(&state, id, at)).collect();
    assert_eq!(
        names,
        [&br"world\b.wld"[..], br"world\0.txt", br"world\a.wld"].map(<[u8]>::to_vec)
    );
    assert_eq!(r.archive.id, id);
}

#[test]
fn refresh_says_a_removed_file_is_gone_and_never_names_the_file_at_its_old_place() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = folder(dir.path());
    let (id, a, b) = opened(&state, &data);

    std::fs::remove_file(data.join("world").join("a.wld")).unwrap();
    let r = refresh(&state, id, None, &[a, b]).unwrap();
    assert_eq!(r.follow[0], None, "a.wld is gone");
    assert_eq!(
        r.follow[1].map(|at| name(&state, id, at)),
        Some(br"world\b.wld".to_vec())
    );
    // Its old place is b.wld's now: by its place alone, the tab would show and edit b.wld.
    assert_eq!(name(&state, id, a), br"world\b.wld".to_vec());
    // A place past the list's end follows nothing.
    assert_eq!(
        refresh(&state, id, None, &[usize::MAX]).unwrap().follow,
        vec![None]
    );
}

#[test]
fn an_edit_after_refresh_lands_in_the_tabs_own_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = folder(dir.path());
    let (id, a, _) = opened(&state, &data);
    // The tab's first reading: its edits begin on a.wld.
    let read = map_edit::edit_view(&state, id, a, None, Vec::new(), None).unwrap();

    std::fs::remove_file(data.join("world").join("0.txt")).unwrap();
    let r = refresh(&state, id, None, &[a]).unwrap();
    let now = r.follow[0].unwrap();
    // b.wld, the same bytes, is at a.wld's old place: only its name tells them apart.
    assert_eq!(name(&state, id, a), br"world\b.wld".to_vec());

    let ops = vec![x_of(0, "5.5")];
    let view = map_edit::edit_view(
        &state,
        id,
        now,
        Some(&read.base),
        ops.clone(),
        Some("place0"),
    )
    .unwrap();
    assert_eq!(view.rows[0][1], "5.5");
    map_edit::save(&state, id, now, &view.seen, &read.base, ops, None).unwrap();
    assert_eq!(replaced(&state, id), vec![br"world\a.wld".to_vec()]);
}

/// The hazard itself, kept as found: by its place alone, the backend writes the file at the place it is given. A
/// tab gives its file's name too (below), so it is refused instead; the tests' `save` names the file there.
#[test]
fn e1_1_a_save_by_the_old_place_after_refresh_lands_in_another_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = folder(dir.path());
    let (id, at, _) = opened(&state, &data);
    let read = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();

    std::fs::remove_file(data.join("world").join("0.txt")).unwrap();
    refresh(&state, id, None, &[]).unwrap();
    let view =
        map_edit::edit_view(&state, id, at, Some(&read.base), vec![x_of(0, "5.5")], None).unwrap();
    map_edit::save(
        &state,
        id,
        at,
        &view.seen,
        &read.base,
        vec![x_of(0, "5.5")],
        None,
    )
    .unwrap();
    assert_eq!(replaced(&state, id), vec![br"world\b.wld".to_vec()]);
}

/// What a tab's queued edit, save and heights out carry after Refresh moved its file: the old place and
/// the file's name. Each is refused in a conflict's words, so the tab keeps its edits, and nothing is written.
fn by_the_old_place(state: &AppState, id: u64, at: usize, base: &str, out: &Path) {
    let name = r"world\a.wld";
    let ops = vec![x_of(0, "5.5")];
    let edit = map_edit::edit_view_of(state, id, (at, Some(name)), Some(base), ops.clone(), None);
    let seen = super::changes_tests::seen(state, id);
    let save = map_edit::save_of(state, id, (at, name), &seen, base, ops.clone(), None);
    let heights = map_edit::heights_out(state, id, (at, Some(name)), base, ops, out);
    for e in [edit.err(), save.err(), heights.err()] {
        let e = e.expect("refused");
        assert_eq!(e.code, "conflict", "{}", e.message);
        assert!(
            e.message.contains(r"world\a.wld") && e.message.contains(r"world\b.wld"),
            "{}",
            e.message
        );
    }
    assert!(replaced(state, id).is_empty(), "something was staged");
    assert!(!out.exists(), "heights went out");
}

#[test]
fn a_job_queued_across_refresh_by_the_old_place_is_refused_and_the_followed_place_saves() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = folder(dir.path());
    let (id, a, _) = opened(&state, &data);
    let read = map_edit::edit_view_of(&state, id, (a, None), None, Vec::new(), None).unwrap();
    assert_eq!(read.title, r"world\a.wld");

    std::fs::remove_file(data.join("world").join("0.txt")).unwrap();
    let now = refresh(&state, id, None, &[a]).unwrap().follow[0].unwrap();
    by_the_old_place(&state, id, a, &read.base, &dir.path().join("h.raw"));

    let ops = vec![x_of(0, "5.5")];
    let view = map_edit::edit_view_of(
        &state,
        id,
        (now, Some(&read.title)),
        Some(&read.base),
        ops.clone(),
        None,
    )
    .unwrap();
    map_edit::save_of(
        &state,
        id,
        (now, &read.title),
        &view.seen,
        &read.base,
        ops,
        None,
    )
    .unwrap();
    assert_eq!(replaced(&state, id), vec![br"world\a.wld".to_vec()]);
}

#[test]
fn a_change_of_episode_not_kept_after_the_folder_was_listed_again_still_follows_the_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let data = folder(dir.path());
    let (id, a, _) = opened(&state, &data);
    let read = map_edit::edit_view_of(&state, id, (a, None), None, Vec::new(), None).unwrap();
    // The folder's facts cannot be written: a folder stands where they go.
    let work = places::folder(&profile, &places::id_of(&canonical(&data)));
    let facts = work.join("folder.json");
    std::fs::remove_file(&facts).unwrap();
    std::fs::create_dir_all(&facts).unwrap();

    std::fs::remove_file(data.join("world").join("0.txt")).unwrap();
    let r = refresh(&state, id, Some(true), &[a]).unwrap();
    let why = r.not_kept.expect("the episode was not kept");
    assert!(why.contains("The episode was not changed"), "{why}");
    assert_eq!(r.archive.client.unwrap().version, 0, "read as before");
    // The folder was listed again all the same: the answer still says where a.wld is now.
    let now = r.follow[0].unwrap();
    assert_eq!(name(&state, id, now), br"world\a.wld".to_vec());
    by_the_old_place(&state, id, a, &read.base, &dir.path().join("h.raw"));
    let ops = vec![x_of(0, "5.5")];
    let view = map_edit::edit_view_of(
        &state,
        id,
        (now, Some(&read.title)),
        Some(&read.base),
        ops.clone(),
        None,
    )
    .unwrap();
    map_edit::save_of(
        &state,
        id,
        (now, &read.title),
        &view.seen,
        &read.base,
        ops,
        None,
    )
    .unwrap();
    assert_eq!(replaced(&state, id), vec![br"world\a.wld".to_vec()]);
}

/// A save holds the listing it checked until its part is staged; while it is held, Refresh lists
/// nothing, so the part cannot be staged by its place in another listing.
#[test]
fn while_a_save_holds_the_listing_refresh_lists_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = folder(dir.path());
    let (id, a, _) = opened(&state, &data);
    let seen = super::changes_tests::seen(&state, id);
    std::fs::remove_file(data.join("world").join("0.txt")).unwrap();

    let listed = super::changes::client_seen(&state, id, &seen).unwrap();
    let why = refresh(&state, id, None, &[a]).unwrap_err().message;
    assert!(why.contains("being read right now"), "{why}");
    assert_eq!(
        name(&state, id, a),
        br"world\a.wld".to_vec(),
        "listed again under a held save"
    );
    drop(listed);
    assert_eq!(
        refresh(&state, id, None, &[a]).unwrap().follow,
        vec![Some(a - 1)]
    );
    let source = include_str!("map_edit.rs");
    let save = &source[source.find("pub(crate) fn save_of(").unwrap()..];
    let staged = save.find("stage_files_checked(state, id, parts").unwrap();
    let held = save
        .find("let listed = client_seen(state, id, seen)?;")
        .unwrap();
    assert!(
        held < staged && save[staged..].contains("drop(listed);"),
        "the save lets the listing go before staging"
    );
}
