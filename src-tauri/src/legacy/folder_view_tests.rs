//! An extracted folder opens in the client view a data.sah gets, the folder its source: the
//! same tree, rows and tables; edits wait for Save and Undo works; Save writes into the folder, each replaced or removed
//! file kept first in the place's work folder ("Kept files…", and put back through the list); the extraction's refusals hold.
//! On small clients and folders made here, and on an EP5 sample (ignored: heavy).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::archive::extract::extract_entries_with;
use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;
use studio_formats::sah::Sah;

use super::changes::{Target, create_folder, delete, rename, undo, view};
use super::changes_tests::{AT, seen, write};
use super::extract::{open_folder, plan};
use super::extracted::{kept, put_back};
use super::import::{import, replace};
use super::places;
use super::save::save;
use super::tests::{Saf, client, folder, listing, refusal, state};
use crate::commands::archive::canonical;
use crate::commands::legacy_open::{folder_rows, open, tree_of};
use crate::state::AppState;

/// A client of six files in three folders, EP4's shape, a pair of names the game hashes alike among them.
pub(super) fn mini_client(dir: &Path) -> PathBuf {
    let mut saf = Saf::default();
    let readme = saf.file(b"readme.txt", b"hello");
    let item = folder(
        b"Item",
        vec![saf.file(b"Item.SData", b"ITEMS"), saf.file(b"a.txt", b"A")],
        vec![],
    );
    let dds = folder(
        b"DDS",
        vec![
            saf.file(b"fire_r2.dds", b"FIRE-R2"),
            saf.file(b"b.dds", b"B"),
            saf.file(b"FireA02.dds", b"FIREA02"),
        ],
        vec![],
    );
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![readme],
            vec![folder(b"Effect", vec![], vec![dds]), item],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

/// The whole client open as `id` extracted into `out` as the extraction's job does: its new `Data` folder, whose place
/// keeps the client's episode and the files as written.
pub(super) fn extracted(state: &AppState, id: u64, out: &Path) -> PathBuf {
    let (archive, plan) = plan(state, id, &[], &[], out, false, AT).unwrap();
    let never = AtomicBool::new(false);
    let report = extract_entries_with(
        &archive.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &never,
        |_, _| {},
    )
    .unwrap();
    assert_eq!(report.failed, 0);
    let episode8 = archive.pack.client().index().version == 1;
    let profile = state.profile.as_deref();
    let kept = super::folder_facts::extracted_into(profile, &plan.data, episode8, "EP", AT);
    assert_eq!(kept, "");
    plan.data
}

/// A folder of extracted files made by hand: `readme.txt`, `Item\Item.SData`, `Item\a.txt`, `tools\eft.exe` and the
/// empty `Empty`.
fn hand_made(dir: &Path) -> PathBuf {
    let data = dir.join("Mine").join("Data");
    write(&data.join("readme.txt"), b"hello");
    write(&data.join("Item").join("Item.SData"), b"ITEMS");
    write(&data.join("Item").join("a.txt"), b"A");
    write(&data.join("tools").join("eft.exe"), b"MZ a tool");
    std::fs::create_dir_all(data.join("Empty")).unwrap();
    data
}

/// Every file below `root` by its path below it, with its bytes.
fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    listing(root)
        .into_iter()
        .filter(|(path, ..)| path.is_file())
        .map(|(path, ..)| {
            let below = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (below, std::fs::read(&path).unwrap())
        })
        .collect()
}

/// The entry of the archive open as `id` named `name`.
fn entry(state: &AppState, id: u64, name: &[u8]) -> usize {
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    (0..pack.entries().len())
        .find(|&i| pack.entry_name_bytes(i) == Some(name))
        .unwrap()
}

/// Every folder of the tree of the archive open as `id` by its path, with its counts and its files by name and size.
type Shape = BTreeSet<(String, usize, usize, BTreeSet<(String, u64)>)>;

fn shape(state: &AppState, id: u64) -> Shape {
    let nodes = tree_of(state, id).unwrap();
    let path = |at: usize| {
        let mut parts = vec![nodes[at].name.clone()];
        let mut up = nodes[at].parent;
        while let Some(p) = up {
            parts.push(nodes[p].name.clone());
            up = nodes[p].parent;
        }
        parts.reverse();
        parts.join("\\")
    };
    (0..nodes.len())
        .map(|at| {
            let rows = folder_rows(state, id, at).unwrap();
            let rows = rows.into_iter().map(|r| (r.name, r.size)).collect();
            (path(at), nodes[at].folders, nodes[at].files, rows)
        })
        .collect()
}

/// The paths of the tables the client view lists for the archive open as `id`.
fn tables(state: &AppState, id: u64) -> Vec<String> {
    let list = super::tables::list(state, id).unwrap();
    list.tables.into_iter().map(|t| t.path).collect()
}

/// A mini client's extracted folder opens in the client view with the same tree, rows and table list as its archive;
/// its header says it is a folder; opened again, the same tab comes back.
#[test]
fn a_mini_clients_folder_opens_with_the_same_tree_rows_and_tables_as_its_archive() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = open(&state, &mini_client(&dir.path().join("EP4"))).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let data = extracted(&state, client.id, &out);

    let opened = open_folder(&state, &data, Some(false)).unwrap();
    assert_ne!(opened.id, client.id);
    assert_eq!(opened.path, data);
    let (facts, of_client) = (
        opened.client.clone().unwrap(),
        client.client.clone().unwrap(),
    );
    assert!(facts.folder && !of_client.folder);
    assert_eq!(facts.note, None);
    assert_eq!(
        (facts.files, facts.folders, facts.saf_bytes),
        (of_client.files, of_client.folders, of_client.saf_bytes)
    );
    assert_eq!(shape(&state, opened.id), shape(&state, client.id));
    assert!(!tables(&state, client.id).is_empty());
    assert_eq!(tables(&state, opened.id), tables(&state, client.id));
    assert!(state.project().is_err(), "no project is opened for it");
    assert_eq!(
        open_folder(&state, &data, Some(false)).unwrap().id,
        opened.id
    );
    let item = entry(&state, opened.id, br"Item\Item.SData");
    let pack = &state.archive(opened.id).unwrap().pack;
    assert_eq!(pack.read_entry(item).unwrap(), b"ITEMS");
}

/// An edit of the folder waits for Save as in a client: staged, the folder is as it was; undone, the list is empty.
/// Saved, the folder holds the edits (a replace, a delete, a rename, a new folder), each replaced or removed file kept
/// first in the place's work folder and listed by "Kept files…"; the same tab shows the folder as it is now. A kept file
/// put back waits for Save too, then the folder has it again, byte for byte.
#[test]
fn an_edit_waits_for_save_is_undone_is_saved_and_its_old_file_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let data = hand_made(dir.path());
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let before = files(&data);
    let new = write(&dir.path().join("mine").join("readme.txt"), b"NEW");

    let readme = entry(&state, id, b"readme.txt");
    let staged = replace(&state, id, &seen(&state, id), readme, &new).unwrap();
    assert_eq!(staged.rows.len(), 1);
    assert_eq!(files(&data), before, "an edit waits for Save");
    undo(&state, id, staged.rows[0].id).unwrap();
    assert!(view(&state, id).unwrap().rows.is_empty());
    assert_eq!(files(&data), before);

    replace(&state, id, &seen(&state, id), readme, &new).unwrap();
    let a = entry(&state, id, br"Item\a.txt");
    delete(&state, id, &seen(&state, id), &[a], &[]).unwrap();
    let item = entry(&state, id, br"Item\Item.SData");
    rename(
        &state,
        id,
        &seen(&state, id),
        Target::File(item),
        "Items.SData",
    )
    .unwrap();
    create_folder(&state, id, &seen(&state, id), 0, "New").unwrap();
    assert_eq!(files(&data), before);
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert!(saved.message.contains("Kept files"), "{}", saved.message);
    let now = files(&data);
    assert_eq!(now["readme.txt"], b"NEW");
    assert_eq!(now[r"Item\Items.SData"], b"ITEMS");
    assert!(!now.contains_key(r"Item\a.txt") && !now.contains_key(r"Item\Item.SData"));
    assert_eq!(now[r"tools\eft.exe"], b"MZ a tool");
    assert!(data.join("New").is_dir() && data.join("Empty").is_dir());
    assert_eq!(saved.archive.as_ref().unwrap().id, id, "the same tab");
    assert!(saved.changes.unwrap().rows.is_empty());
    entry(&state, id, br"Item\Items.SData");

    let work = places::folder(&profile, &places::id_of(&canonical(&data)));
    let list = kept(&state, id, "").unwrap();
    assert_eq!(list.project, work);
    let kept_of = |name: &str| list.files.iter().find(|f| f.name == name).unwrap().clone();
    let old = kept_of("readme.txt");
    assert_eq!(
        std::fs::read(work.join("backup").join(&old.time).join("readme.txt")).unwrap(),
        b"hello"
    );
    let gone = kept_of(r"Item\a.txt");
    assert_eq!(
        std::fs::read(
            work.join("deleted")
                .join(&gone.time)
                .join("Item")
                .join("a.txt")
        )
        .unwrap(),
        b"A"
    );
    assert!(
        !data.parent().unwrap().join("backup").exists(),
        "nothing is kept beside the folder"
    );

    put_back(&state, id, &seen(&state, id), &old).unwrap();
    put_back(&state, id, &seen(&state, id), &gone).unwrap();
    assert_eq!(files(&data), now, "a put back waits for Save");
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    let back = files(&data);
    assert_eq!(back["readme.txt"], b"hello");
    assert_eq!(back[r"Item\a.txt"], b"A");
}

/// In the view, a client's folder and a server's Data never open as an extracted folder. A Save never
/// writes, removes or renames to a data.sah, data.saf or program; a refused Save changes nothing, and the list keeps
/// every change with the reason. One writer at a time: while another holds the folder, a Save is refused.
#[test]
fn the_refusals_hold_in_the_view() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    client(&dir.path().join("EP4"), false);
    let why = refusal(open_folder(&state, &dir.path().join("EP4"), Some(false)));
    assert!(why.contains("holds an old client"), "{why}");
    let server = dir.path().join("Server").join("Data");
    write(&server.join("Map.ini"), b"[Map]");
    let why = refusal(open_folder(&state, &server, Some(false)));
    assert!(why.contains("holds a server's file"), "{why}");

    let data = hand_made(dir.path());
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let before = files(&data);
    let sah = write(&dir.path().join("mine").join("data.sah"), b"SAH");
    let tool = entry(&state, id, br"tools\eft.exe");
    let readme = entry(&state, id, b"readme.txt");
    let tries: [Box<dyn Fn() -> super::changes::ClientChanges>; 4] = [
        Box::new(|| {
            import(
                &state,
                id,
                &seen(&state, id),
                0,
                std::slice::from_ref(&sah),
                &[],
                None,
            )
            .unwrap()
        }),
        Box::new(|| delete(&state, id, &seen(&state, id), &[tool], &[]).unwrap()),
        Box::new(|| rename(&state, id, &seen(&state, id), Target::File(tool), "eft.txt").unwrap()),
        Box::new(|| {
            rename(
                &state,
                id,
                &seen(&state, id),
                Target::File(readme),
                "Game.EXE",
            )
            .unwrap()
        }),
    ];
    for change in tries {
        let staged = change();
        let saved = save(&state, id, &seen(&state, id), AT).unwrap();
        assert!(!saved.saved);
        assert!(
            saved
                .message
                .contains("never written from an extracted folder"),
            "{}",
            saved.message
        );
        let list = saved.changes.unwrap();
        assert_eq!(list.rows.len(), 1);
        assert_eq!(list.refused.as_deref(), Some(saved.message.as_str()));
        assert_eq!(files(&data), before);
        undo(&state, id, staged.rows[0].id).unwrap();
    }

    let new = write(&dir.path().join("mine").join("readme.txt"), b"NEW");
    replace(&state, id, &seen(&state, id), readme, &new).unwrap();
    let lock = FolderLock::take(&data).unwrap().unwrap();
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(!saved.saved);
    assert!(saved.message.contains("being written"), "{}", saved.message);
    drop(lock);
    assert_eq!(files(&data), before);
    // A file changed outside since the folder opened is never written over.
    std::fs::write(data.join("readme.txt"), b"changed outside").unwrap();
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(!saved.saved);
    assert!(
        saved.message.contains("changed outside the studio"),
        "{}",
        saved.message
    );
    assert_eq!(
        std::fs::read(data.join("readme.txt")).unwrap(),
        b"changed outside"
    );
}

/// The words for an extracted folder inside a client's folder are in the view's header, once, not a toast per open;
/// the client's own files beside it are not the folder's to show or write.
/// The folder above `Data` (the studio's "Extracted
/// at …") opened with `Data` as its one entry, every path one level too deep; the client's own folder was refused with
/// no way on. Now the first opens its `Data`; the second is refused as before, offering the one extracted `Data` beside
/// data.sah (none when there are two: both are named).
#[test]
fn the_folder_above_data_opens_its_data_and_a_clients_folder_offers_its_extracted_data() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let ep4 = dir.path().join("EP4");
    client(&ep4, false);
    let at = ep4.join("Extracted at 12.10.2026 9.09.20 PM");
    let data = at.join("Data");
    write(&data.join("Item").join("Item.SData"), b"ITEMS");

    let e = open_folder(&state, &ep4, Some(false)).unwrap_err();
    assert_eq!(e.code, "client_folder");
    assert_eq!(
        e.token.as_deref(),
        Some(data.display().to_string().as_str())
    );
    assert!(
        e.message.contains("holds an old client's data.sah"),
        "{}",
        e.message
    );
    assert!(
        e.message.contains(&data.display().to_string()),
        "{}",
        e.message
    );
    assert!(state.archives.read().unwrap().is_empty());

    let opened = open_folder(&state, &at, Some(false)).unwrap();
    assert_eq!(canonical(&opened.path), canonical(&data));
    entry(&state, opened.id, br"Item\Item.SData");
    assert_eq!(
        open_folder(&state, &data, Some(false)).unwrap().id,
        opened.id
    );

    let out = ep4.join("out").join("data");
    write(&out.join("readme.txt"), b"hi");
    let e = open_folder(&state, &ep4, Some(false)).unwrap_err();
    assert_eq!(e.code, "client_folder");
    assert_eq!(e.token, None);
    for path in [&data, &out] {
        assert!(
            e.message.contains(&path.display().to_string()),
            "{}",
            e.message
        );
    }
}

#[test]
fn a_folder_inside_a_client_says_so_in_its_header() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    client(&dir.path().join("EP4"), false);
    let data = dir
        .path()
        .join("EP4")
        .join("Extracted at 12.10.2026 9.09.20 PM")
        .join("Data");
    write(&data.join("readme.txt"), b"hello");
    let opened = open_folder(&state, &data, Some(false)).unwrap();
    let facts = opened.client.unwrap();
    assert_eq!(
        facts.note.as_deref(),
        Some(
            "This folder is inside the client EP4: edits change these files, not data.sah or data.saf."
        )
    );
    let why = refusal(super::text::root_files(&state, opened.id));
    assert!(why.contains("no data.sah"), "{why}");
}

/// A folder inside a client opened through a junction says so in its header as well.
#[test]
fn a_folder_inside_a_client_opened_through_a_junction_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    client(&dir.path().join("EP4"), false);
    let data = dir.path().join("EP4").join("Extracted").join("Data");
    write(&data.join("readme.txt"), b"hello");
    let link = dir.path().join("J");
    super::build_guard_tests::junction(&link, &data);
    let opened = open_folder(&state, &link, Some(false)).unwrap();
    let note = opened.client.unwrap().note;
    assert!(
        note.as_deref()
            .is_some_and(|n| n.contains("inside the client EP4:")),
        "{note:?}"
    );
    crate::commands::archive::close(&state, opened.id).unwrap();
    std::fs::remove_dir(&link).unwrap();
}

/// EP5 extracted whole into a temporary folder opens with its data.sah's folder count and
/// its file count less the earlier copies of a path held twice; a `.dds` replaced and saved, then put back and
/// saved, is identical byte for byte. The samples are only read. Heavy (EP5 written and read back): run with
/// `--ignored`.
#[test]
#[ignore]
fn ep5_extracted_opens_with_its_counts_and_a_dds_comes_back_byte_for_byte() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let client = open(&state, &samples.join("EP5").join("data.sah")).unwrap();
    let out = tempfile::tempdir().unwrap();
    let (archive, plan) = plan(&state, client.id, &[], &[], out.path(), false, AT).unwrap();
    let never = AtomicBool::new(false);
    let report = extract_entries_with(
        &archive.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &never,
        |_, _| {},
    )
    .unwrap();
    assert_eq!(report.failed, 0);
    drop(archive);
    let of_client = client.client.unwrap();
    let opened = open_folder(&state, &plan.data, Some(false)).unwrap();
    let facts = opened.client.unwrap();
    assert_eq!(facts.files, of_client.files - plan.left_out.len());
    assert_eq!(facts.folders, of_client.folders);

    let id = opened.id;
    let dds = {
        let archive = state.archive(id).unwrap();
        let pack = &archive.pack;
        (0..pack.entries().len())
            .find(|&i| pack.display_name(i).to_ascii_lowercase().ends_with(".dds"))
            .unwrap()
    };
    let name = state.archive(id).unwrap().pack.display_name(dds);
    let on_disk = plan.data.join(&name);
    let original = sha256(&std::fs::read(&on_disk).unwrap());
    let other = write(&out.path().join("other.dds"), b"DDS other bytes");
    replace(&state, id, &seen(&state, id), dds, &other).unwrap();
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(std::fs::read(&on_disk).unwrap(), b"DDS other bytes");
    let list = kept(&state, id, &name).unwrap();
    let file = list.files.iter().find(|f| f.name == name).unwrap();
    put_back(&state, id, &seen(&state, id), file).unwrap();
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(sha256(&std::fs::read(&on_disk).unwrap()), original);
}

/// A folder renamed while it holds a file the folder's list leaves out stays on the disk
/// with that file, and the Save's words name it.
#[test]
fn a_renamed_folder_left_holding_a_left_out_file_is_named_by_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = hand_made(dir.path());
    let odd = data.join("Item").join("a\u{1F600}.txt");
    write(&odd, b"ODD");
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let nodes = tree_of(&state, id).unwrap();
    let item = nodes.iter().position(|n| n.name == "Item").unwrap();
    rename(&state, id, &seen(&state, id), Target::Folder(item), "Items").unwrap();

    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(
        std::fs::read(&odd).unwrap(),
        b"ODD",
        "the left-out file is where it was"
    );
    assert_eq!(files(&data)[r"Items\a.txt"], b"A");
    assert!(
        saved.message.contains("These folders stay on the disk, as they still hold files the folder's list leaves out: Item."),
        "{}",
        saved.message
    );
}

/// An open extracted folder that has gained a client's data.sah or data.saf since it opened
/// (copied in at its top, or into a folder a change goes into) is written no more: Save is refused, nothing is written
/// and the list keeps its change. Taken out again, the same Save goes through.
#[test]
fn a_folder_that_gained_a_clients_index_is_written_no_more() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let data = hand_made(dir.path());
    let id = open_folder(&state, &data, Some(false)).unwrap().id;
    let new = write(&dir.path().join("mine").join("a.txt"), b"NEW");
    let a = entry(&state, id, br"Item\a.txt");
    replace(&state, id, &seen(&state, id), a, &new).unwrap();
    for copied in [data.join("Item").join("data.saf"), data.join("data.sah")] {
        write(&copied, b"a client's");
        let before = files(&data);
        let saved = save(&state, id, &seen(&state, id), AT).unwrap();
        assert!(!saved.saved, "{}", copied.display());
        assert!(
            saved.message.contains("holds a client's"),
            "{}",
            saved.message
        );
        assert_eq!(saved.changes.unwrap().rows.len(), 1);
        assert_eq!(files(&data), before);
        std::fs::remove_file(&copied).unwrap();
    }
    let saved = save(&state, id, &seen(&state, id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(files(&data)[r"Item\a.txt"], b"NEW");
}
