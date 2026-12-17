//! An extracted folder is read as the episode its place keeps, and Make patch
//! counts its saved changes from the listing its place keeps, so it gives what its data.sah gives. On small clients and
//! folders made here, and on four real clients (ignored: they are read only, and need `STUDIO_LEGACY_SAMPLES`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::sah::Sah;

use super::changes::delete;
use super::changes_tests::{AT, seen, write};
use super::extract::open_folder;
use super::extracted::refresh;
use super::folder_facts::{self, EPISODE_NEEDED, Facts};
use super::folder_view_tests::{extracted, mini_client};
use super::import::{import, replace};
use super::patch::{self, PatchFrom};
use super::places;
use super::save::save;
use super::tests::{Saf, folder, state};
use crate::commands::archive::{canonical, close};
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

/// A client in Episode 8's form (version 1, root `data`): `readme.txt`, and `world\x.wld`, an "FL2" field that Episode
/// 8's rule refuses in its own words and Episodes 4 to 6's in theirs.
fn ep8_client(dir: &Path) -> PathBuf {
    let mut saf = Saf::default();
    let readme = saf.file(b"readme.txt", b"hello");
    let world = folder(
        b"world",
        vec![saf.file(b"x.wld", b"FL2\0 a scrambled field")],
        vec![],
    );
    let index = Sah {
        version: 1,
        reserved: [0; 40],
        root: folder(b"data", vec![readme], vec![world]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

/// The entry of the archive open as `id` named `name`.
fn entry(state: &AppState, id: u64, name: &[u8]) -> usize {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    (0..pack.entries().len())
        .find(|&i| pack.entry_name_bytes(i) == Some(name))
        .unwrap()
}

/// The tree's folder named `name` in the archive open as `id`.
fn node(state: &AppState, id: u64, name: &str) -> usize {
    let nodes = tree_of(state, id).unwrap();
    nodes.iter().position(|n| n.name == name).unwrap()
}

/// What Check says of the client open as `id`: each flag's group, words, file and its own words; and the files found
/// fine.
type Flags = (
    BTreeSet<(String, Option<String>, String, Option<String>)>,
    usize,
);

fn flags(state: &AppState, id: u64) -> Flags {
    let never = AtomicBool::new(false);
    let check = super::check::check(state, id, &never, &mut |_, _| {})
        .unwrap()
        .unwrap();
    let flagged = (check.flagged.iter())
        .flat_map(|g| {
            (g.files.iter()).map(|f| {
                (
                    g.title.clone(),
                    g.why.clone(),
                    f.path.clone(),
                    f.why.clone(),
                )
            })
        })
        .collect();
    (flagged, check.fine)
}

/// The folder extracted from an Episode 8 client is read as Episode 8's, as its place keeps from the extraction,
/// with no question: Check gives it the flags its data.sah gets, Episode 8's words among them.
#[test]
fn an_episode_8_folders_check_gives_the_flags_of_its_data_sah() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = open(&state, &ep8_client(&dir.path().join("EP8"))).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let data = extracted(&state, client.id, &out);

    let opened = open_folder(&state, &data, None).unwrap();
    let facts = opened.client.unwrap();
    assert_eq!((facts.version, facts.base_taken), (1, None));
    let (of_client, of_folder) = (flags(&state, client.id), flags(&state, opened.id));
    assert!(
        (of_client.0.iter()).any(|f| f.3.as_deref().is_some_and(|w| w.contains("FL2"))),
        "{of_client:?}"
    );
    assert_eq!(of_folder, of_client);
}

/// A folder the studio did not extract is Episode 8's when its files prove it (one of Episode 8's own tables);
/// with no proof, the user is asked, once: nothing is kept before the answer, and the answer is kept for the folder.
/// The first open takes the listing Make patch counts from, and says so once.
#[test]
fn a_folders_files_prove_episode_8_or_the_user_is_asked_once() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let work_of = |data: &Path| places::folder(&profile, &places::id_of(&canonical(data)));

    let proved = dir.path().join("A").join("Data");
    write(
        &proved.join("BinarySData").join("DBItemData.SData"),
        b"rows",
    );
    write(&proved.join("readme.txt"), b"hello");
    let facts = open_folder(&state, &proved, None).unwrap().client.unwrap();
    assert_eq!(facts.version, 1);
    let said = facts.base_taken.unwrap();
    assert!(said.contains("no listing of them was kept"), "{said}");
    let kept = folder_facts::read(&work_of(&proved));
    let from = kept.episode_from.unwrap();
    assert!(from.contains(r"BinarySData\DBItemData.SData"), "{from}");

    let asked = dir.path().join("B").join("Data");
    write(&asked.join("Item").join("Item.SData"), b"ITEMS");
    let question = open_folder(&state, &asked, None).unwrap_err();
    assert_eq!(question.code, EPISODE_NEEDED);
    assert!(
        question.message.contains("Choose the episode once"),
        "{}",
        question.message
    );
    assert_eq!(folder_facts::read(&work_of(&asked)), Facts::default());
    let view = open_folder(&state, &asked, Some(true)).unwrap();
    assert_eq!(view.client.unwrap().version, 1);
    close(&state, view.id).unwrap();
    let again = open_folder(&state, &asked, None).unwrap().client.unwrap();
    assert_eq!((again.version, again.base_taken), (1, None), "asked once");
}

/// R-T40-8: the episode a folder keeps is changed from its page. Refused, naming them, while the change list
/// holds changes; once they are undone it changes, the folder is read again as that episode's under the same id, no file
/// of the folder is written, and the folder opens as that episode's from then on, not asked.
#[test]
fn the_episode_a_folder_keeps_is_changed_only_with_no_change_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let data = dir.path().join("B").join("Data");
    write(&data.join("Item").join("Item.SData"), b"ITEMS");
    write(&data.join("readme.txt"), b"hello");
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let files = || {
        let mut out: Vec<(PathBuf, Vec<u8>)> = (walkdir(&data).into_iter())
            .map(|p| (p.clone(), std::fs::read(&p).unwrap()))
            .collect();
        out.sort();
        out
    };
    let before = files();
    let staged = delete(
        &state,
        id,
        &seen(&state, id),
        &[entry(&state, id, b"readme.txt")],
        &[],
    )
    .unwrap();
    let why = refresh(&state, id, Some(true), &[]).unwrap_err().message;
    assert!(
        why.contains("readme.txt") && why.contains("not saved"),
        "{why}"
    );
    let work = places::folder(&profile, &places::id_of(&canonical(&data)));
    assert_eq!(folder_facts::read(&work).episode8, Some(false));
    assert_eq!(state.archive(id).unwrap().pack.client().index().version, 0);

    super::changes::undo(&state, id, staged.rows[0].id).unwrap();
    let view = refresh(&state, id, Some(true), &[]).unwrap().archive;
    assert_eq!((view.id, view.client.unwrap().version), (id, 1));
    assert_eq!(files(), before, "a file of the folder was written");
    let kept = folder_facts::read(&work);
    assert_eq!(kept.episode8, Some(true));
    assert!(kept.episode_from.unwrap().contains("changed"));
    close(&state, id).unwrap();
    let again = open_folder(&state, &data, None).unwrap();
    assert_eq!(again.client.unwrap().version, 1);
}

/// Every file below `dir`.
fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        match entry.path() {
            path if path.is_dir() => out.extend(walkdir(&path)),
            path => out.push(path),
        }
    }
    out
}

/// The same edits on a client and on its extracted folder (a file replaced, one imported, one deleted), saved: Make
/// patch counts the same files from the same start (the first save's index, the files as extracted), and the two patches
/// are byte for byte the same. After them, the next edits count from those patches alike.
#[test]
fn a_folder_edited_and_saved_gives_the_patch_its_data_sah_gives() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = open(&state, &mini_client(&dir.path().join("EP4")))
        .unwrap()
        .id;
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let data = extracted(&state, client, &out);
    let folder = open_folder(&state, &data, None).unwrap().id;
    let a = write(&dir.path().join("mine").join("a.txt"), b"A, longer now");
    let new = write(&dir.path().join("mine").join("new.txt"), b"a new file");
    let items = write(&dir.path().join("mine").join("Item.SData"), b"ITEMS, more");

    let edited = |id: u64, last: bool| {
        let at = seen(&state, id);
        if last {
            replace(
                &state,
                id,
                &at,
                entry(&state, id, br"Item\Item.SData"),
                &items,
            )
            .unwrap();
        } else {
            replace(&state, id, &at, entry(&state, id, br"Item\a.txt"), &a).unwrap();
            let into = node(&state, id, "Item");
            import(&state, id, &at, into, std::slice::from_ref(&new), &[], None).unwrap();
            delete(&state, id, &at, &[entry(&state, id, b"readme.txt")], &[]).unwrap();
        }
        // A client's second save keeps its index under another time.
        let when = if last { "2026-12-11 15.00.00" } else { AT };
        let saved = save(&state, id, &seen(&state, id), when).unwrap();
        assert!(saved.saved, "{}", saved.message);
    };
    let planned = |id: u64| {
        let plan = patch::plan(&state, id).unwrap();
        let counted = (plan.count, plan.bytes, plan.files, plan.deleted, plan.last);
        (counted, plan.since.unwrap())
    };
    let made = |id: u64, number: u32| {
        let into = dir.path().join(format!("patch {id} {number}"));
        std::fs::create_dir(&into).unwrap();
        let from = PatchFrom::Client {
            id,
            seen: seen(&state, id),
        };
        let never = AtomicBool::new(false);
        let making = patch::making(&state, &from, &into, number, &never)
            .unwrap()
            .unwrap();
        patch::run(&making, AT, &never, |_, _, _| {}).unwrap();
        std::fs::read(&making.patch).unwrap()
    };

    edited(client, false);
    edited(folder, false);
    let (of_client, of_folder) = (planned(client), planned(folder));
    assert!(
        of_folder.1.contains("as the studio extracted them"),
        "{}",
        of_folder.1
    );
    assert_eq!(of_folder.0, of_client.0);
    assert_eq!(of_client.0.0, 2, "{of_client:?}");
    assert_eq!(of_client.0.3, [r"Data\readme.txt"]);
    assert_eq!(made(folder, 1), made(client, 1));

    edited(client, true);
    edited(folder, true);
    let (of_client, of_folder) = (planned(client), planned(folder));
    assert_eq!(of_folder, of_client);
    assert_eq!(
        (of_client.0.0, of_client.0.4),
        (1, Some(1)),
        "{of_client:?}"
    );
    assert_eq!(made(folder, 2), made(client, 2));
}

/// Only a table where the client reads it, in `BinarySData` at the top of the data folder, proves
/// Episode 8; a copy of one anywhere else, or at the top, proves nothing.
#[test]
fn only_a_table_in_binarysdata_at_the_top_proves_episode_8() {
    let found = |name: &[u8]| folder_facts::episode8_table([name]);
    assert!(found(b"BinarySData\\DBItemData.SData").is_some());
    assert!(found(b"binarysdata\\DBItemData.SData").is_some());
    for stray in [
        b"DBItemData.SData".as_slice(),
        b"Other\\BinarySData\\DBItemData.SData",
        b"BinarySData\\old\\DBItemData.SData",
        b"backup\\DBItemData.SData",
    ] {
        assert_eq!(found(stray), None, "{}", String::from_utf8_lossy(stray));
    }
}

/// Four real clients, only read: of the four clients only Episode 8's holds a table that proves its episode, so a
/// folder of Episode 4's to 6's files is never taken for Episode 8's.
#[test]
#[ignore]
fn on_the_owners_samples_only_episode_8_has_a_table_that_proves_it() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let index = Sah::read(&samples.join(name).join("data.sah")).unwrap();
        // As a folder the studio extracts them to: relative to the data folder, the root's name taken off.
        let root = index
            .root
            .name
            .strip_suffix(b"\0")
            .unwrap_or(&index.root.name);
        let names: Vec<Vec<u8>> = (index.files().into_iter())
            .map(|(n, _)| match root.is_empty() {
                true => n,
                false => n[root.len() + 1..].to_vec(),
            })
            .collect();
        let found = folder_facts::episode8_table(names.iter().map(Vec::as_slice));
        assert_eq!(found.is_some(), name == "EP8", "{name}: {found:?}");
        eprintln!("{name}: {found:?}");
    }
}
