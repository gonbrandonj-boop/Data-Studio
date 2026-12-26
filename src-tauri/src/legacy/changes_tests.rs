//! An old client's change list and its save, on small clients made here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::crypto::sha256;
use studio_formats::sah::{Edit, Sah, name_text};
use studio_formats::sdata::envelope;

use super::changes::{self, Change, Target, create_folder, delete, rename, undo, view};
use super::import::{import, import_plan, replace};
use super::save::{episode_of, save};
use super::tests::{Saf, client, client_with_copies, folder, refusal, state};
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

pub(super) const AT: &str = "2026-12-11 14.05.33";

/// The index the open client `id` shows, as its view has it.
pub(super) fn seen(state: &AppState, id: u64) -> String {
    let archive = state.archive(id).unwrap();
    hex::encode(archive.pack.client().index_sha256())
}

/// The list kept for the client open as `id`.
pub(super) fn kept(state: &AppState, id: u64) -> changes::ChangeList {
    let archive = state.archive(id).unwrap();
    changes::read(&changes::work_of(state, &archive).unwrap()).unwrap()
}

/// The files in the place's folder of imported copies.
pub(super) fn copies(state: &AppState, id: u64) -> Vec<PathBuf> {
    let archive = state.archive(id).unwrap();
    let work = changes::work_of(state, &archive).unwrap().join("changes");
    let Ok(dir) = std::fs::read_dir(work) else {
        return Vec::new();
    };
    dir.map(|e| e.unwrap().path()).collect()
}

pub(super) fn write(path: &Path, bytes: &[u8]) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    path.to_path_buf()
}

/// The bytes of the file `name` (a full name) of the client `sah` as it is on the disk now.
pub(super) fn file_of(sah: &Path, name: &[u8]) -> Option<Vec<u8>> {
    let index = Sah::read(sah).unwrap();
    let saf = std::fs::read(sah.with_extension("saf")).unwrap();
    index
        .files()
        .into_iter()
        .rev()
        .find(|(n, _)| n == name)
        .map(|(_, f)| {
            let at = usize::try_from(f.offset).unwrap();
            saf[at..at + f.size as usize].to_vec()
        })
}

/// The client tests build (`tests::client_with_copies`, EP4's shape): its folders are 0 Data, 1 Effect, 2 DDS, 3 Item,
/// 4 3DO, 5 world, 6 dungeon, 7 Empty; its files 0 readme.txt, 1 fire_r2.dds, 2 b.dds, 3 FireA02.dds, 4 the .3do,
/// 5 A.dg (the earlier copy), 6 a.dg, 7 B.dg (`DEAD`, the earlier of two spelled exactly alike) and 8 B.dg (`LIVE`).
pub(super) struct Opened {
    pub(super) sah: PathBuf,
    pub(super) state: AppState,
    pub(super) id: u64,
    /// Last: removed once what the state holds open in it is let go.
    pub(super) dir: tempfile::TempDir,
}

impl Opened {
    pub(super) fn new(ep8: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let sah = client_with_copies(&dir.path().join("EP"), ep8);
        let state = state(&dir.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        Self {
            dir,
            sah,
            state,
            id,
        }
    }

    pub(super) fn seen(&self) -> String {
        seen(&self.state, self.id)
    }

    pub(super) fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        write(&self.dir.path().join("in").join(name), bytes)
    }

    pub(super) fn texts(&self) -> Vec<String> {
        view(&self.state, self.id)
            .unwrap()
            .rows
            .into_iter()
            .map(|r| r.text)
            .collect()
    }
}

/// Every change is kept at once in the place's folder: dropped state, a new start and the client opened again bring the
/// list back, and an import is the studio's own copy, so the user's file may go before the save.
#[test]
fn the_list_is_read_again_after_the_state_is_dropped() {
    let o = Opened::new(false);
    let seen = o.seen();
    let new = o.file("new.txt", b"a new file");
    let mesh = o.file("mesh.3do", b"A BIGGER MESH");
    import(
        &o.state,
        o.id,
        &seen,
        7,
        std::slice::from_ref(&new),
        &[],
        None,
    )
    .unwrap();
    rename(&o.state, o.id, &seen, Target::File(0), "readme2.txt").unwrap();
    delete(&o.state, o.id, &seen, &[2], &[]).unwrap();
    create_folder(&o.state, o.id, &seen, 0, "New").unwrap();
    replace(&o.state, o.id, &seen, 4, &mesh).unwrap();
    let before = o.texts();
    assert_eq!(before.len(), 5, "{before:?}");
    std::fs::remove_file(&new).unwrap();
    std::fs::remove_file(&mesh).unwrap();

    let profile = o.dir.path().join("profile");
    let Opened {
        dir, sah, state, ..
    } = o;
    drop(state);
    let state = super::tests::state(&profile);
    let id = open(&state, &sah).unwrap().id;
    let again = Opened {
        dir,
        sah,
        state,
        id,
    };
    assert_eq!(again.texts(), before);

    let saved = save(&again.state, id, &again.seen(), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(
        file_of(&again.sah, b"Empty\\new.txt").unwrap(),
        b"a new file"
    );
    assert_eq!(
        file_of(&again.sah, b"Item\\3DO\\10051\xbf\xf8.3do").unwrap(),
        b"A BIGGER MESH"
    );
    assert_eq!(file_of(&again.sah, b"readme2.txt").unwrap(), b"hello");
    assert!(file_of(&again.sah, b"readme.txt").is_none());
    assert!(file_of(&again.sah, b"Effect\\DDS\\b.dds").is_none());
    let index = Sah::read(&again.sah).unwrap();
    assert!(
        index
            .root
            .folders
            .iter()
            .any(|f| name_text(&f.name) == b"New")
    );
}

/// A save applies the list, empties it, drops the copies, keeps the old index beside data.sah, and opens the client
/// again under the same id with the new index.
#[test]
fn a_save_empties_the_list_and_the_client_shows_the_new_index() {
    let o = Opened::new(true);
    let seen = o.seen();
    let old = std::fs::read(&o.sah).unwrap();
    let new = o.file("new.dds", b"NEW");
    import(&o.state, o.id, &seen, 0, &[new], &[], None).unwrap();
    assert_eq!(copies(&o.state, o.id).len(), 1);

    let saved = save(&o.state, o.id, &seen, AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    let archive = saved.archive.expect("the client opens again");
    assert_eq!(archive.id, o.id);
    let now = std::fs::read(&o.sah).unwrap();
    assert_eq!(
        archive.client.unwrap().index_sha256,
        hex::encode(sha256(&now))
    );
    assert_eq!(o.seen(), hex::encode(sha256(&now)));
    let list = kept(&o.state, o.id);
    assert!(list.changes.is_empty() && list.refused.is_none());
    assert_eq!(list.index_sha256, hex::encode(sha256(&now)));
    assert!(copies(&o.state, o.id).is_empty());
    let before = o.sah.with_file_name(format!("data.sah.before-{AT}"));
    assert_eq!(std::fs::read(before).unwrap(), old);
    let files = tree_of(&o.state, o.id).unwrap()[0].files;
    assert_eq!(files, 2, "readme.txt and new.dds in data");
    assert_eq!(file_of(&o.sah, b"data\\new.dds").unwrap(), b"NEW");
}

/// A refused save keeps every change and its reason; data.sah and data.saf are as they were, and the client is open
/// again as before.
#[test]
fn a_refused_save_keeps_every_change_and_its_reason() {
    let o = Opened::new(false);
    let seen = o.seen();
    let new = o.file("new.txt", b"x");
    import(&o.state, o.id, &seen, 0, &[new], &[], None).unwrap();
    delete(&o.state, o.id, &seen, &[], &[7]).unwrap();
    let before = o.texts();
    let (sah, saf) = (
        std::fs::read(&o.sah).unwrap(),
        std::fs::read(o.sah.with_extension("saf")).unwrap(),
    );
    // Another program reads data.saf while the save runs.
    let other = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &o.sah.with_extension("saf"),
        studio_formats::share::Hold::Reader,
    )
    .unwrap();

    let refused = save(&o.state, o.id, &seen, AT).unwrap();
    assert!(!refused.saved);
    assert!(
        refused.message.contains("open in another program"),
        "{}",
        refused.message
    );
    drop(other);
    assert_eq!(o.texts(), before);
    let list = kept(&o.state, o.id);
    assert_eq!(list.refused.as_deref(), Some(refused.message.as_str()));
    assert_eq!(view(&o.state, o.id).unwrap().refused, list.refused);
    assert!(
        view(&o.state, o.id).unwrap().leftovers.is_empty(),
        "nothing was appended"
    );
    assert_eq!(std::fs::read(&o.sah).unwrap(), sah);
    assert_eq!(std::fs::read(o.sah.with_extension("saf")).unwrap(), saf);
    assert_eq!(o.seen(), seen, "the client is open again with its index");
    assert_eq!(refused.archive.unwrap().id, o.id);

    // The next save goes through.
    assert!(save(&o.state, o.id, &seen, AT).unwrap().saved);
    assert!(kept(&o.state, o.id).changes.is_empty());
}

/// Where Check files says the files will be is where the save leaves them.
#[test]
fn the_files_after_a_save_are_known_before_it() {
    let o = Opened::new(false);
    let seen = o.seen();
    let new = o.file("new.dds", b"a new file");
    import(&o.state, o.id, &seen, 2, &[new], &[], None).unwrap();
    rename(&o.state, o.id, &seen, Target::File(0), "readme2.txt").unwrap();
    rename(&o.state, o.id, &seen, Target::File(1), "ice.dds").unwrap();
    rename(&o.state, o.id, &seen, Target::Folder(1), "Fx").unwrap();
    rename(&o.state, o.id, &seen, Target::File(4), "lost.3do").unwrap();
    delete(&o.state, o.id, &seen, &[2, 4], &[5]).unwrap();
    let was = Sah::read(&o.sah).unwrap();
    let list = kept(&o.state, o.id).changes;
    let after = changes::after_save(&was, &list);
    let moved = &after.moved;
    assert!(moved.len() > 5 && moved.contains_key(&0), "{moved:?}");
    let stay = was.files().into_iter().enumerate();
    let mut told: Vec<Vec<u8>> = stay
        .filter_map(|(i, (path, _))| moved.get(&i).cloned().unwrap_or(Some(path)))
        .chain(after.added.into_iter().map(|(path, _)| path))
        .collect();
    let saved = save(&o.state, o.id, &seen, AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    let now = Sah::read(&o.sah).unwrap();
    let mut now: Vec<Vec<u8>> = now.files().into_iter().map(|(path, _)| path).collect();
    told.sort_unstable();
    now.sort_unstable();
    assert_eq!(told, now);
}

/// Undo of one change leaves the others, and its copy goes.
#[test]
fn undo_of_one_change_leaves_the_rest() {
    let o = Opened::new(false);
    let seen = o.seen();
    let (a, b) = (o.file("a.txt", b"A"), o.file("b.txt", b"B"));
    import(&o.state, o.id, &seen, 0, &[a], &[], None).unwrap();
    import(&o.state, o.id, &seen, 0, &[b], &[], None).unwrap();
    rename(&o.state, o.id, &seen, Target::Folder(7), "Full").unwrap();
    let list = kept(&o.state, o.id);
    let ids: Vec<u64> = list.changes.iter().map(|c| c.id).collect();
    assert_eq!(copies(&o.state, o.id).len(), 2);

    let left = undo(&o.state, o.id, ids[0]).unwrap();
    assert_eq!(left.rows.iter().map(|r| r.id).collect::<Vec<_>>(), ids[1..]);
    assert_eq!(copies(&o.state, o.id).len(), 1);
    let list = kept(&o.state, o.id);
    assert!(matches!(&list.changes[0].change, Change::Add { path, .. } if path == b"b.txt"));
    assert!(
        matches!(&list.changes[1].change, Change::RenameFolder { path, name, .. } if path == b"Empty" && name == b"Full")
    );
    assert!(refusal(undo(&o.state, o.id, ids[0])).contains("not in the list"));
}

/// A delete leaves the earlier changes of what it deletes in the list: Undo of the delete brings them back, and a save
/// with both deletes.
#[test]
fn a_delete_keeps_the_earlier_changes_of_what_it_deletes() {
    let o = Opened::new(false);
    let seen = o.seen();
    replace(&o.state, o.id, &seen, 2, &o.file("b.dds", b"NEW B")).unwrap();
    rename(&o.state, o.id, &seen, Target::Folder(7), "Full").unwrap();
    let deleted = delete(&o.state, o.id, &seen, &[2], &[7]).unwrap();
    assert_eq!(deleted.rows.len(), 4);
    let refused = refusal(replace(&o.state, o.id, &seen, 2, &o.file("c.dds", b"C")));
    assert!(refused.contains("undo the delete first"), "{refused}");

    let ids: Vec<u64> = deleted.rows.iter().map(|r| r.id).collect();
    let left = undo(&o.state, o.id, ids[2]).unwrap();
    assert_eq!(
        left.rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        [ids[0], ids[1], ids[3]]
    );
    assert!(save(&o.state, o.id, &seen, AT).unwrap().saved);
    assert_eq!(file_of(&o.sah, b"Effect\\DDS\\b.dds").unwrap(), b"NEW B");
    let index = Sah::read(&o.sah).unwrap();
    let names: Vec<&[u8]> = index
        .root
        .folders
        .iter()
        .map(|f| name_text(&f.name))
        .collect();
    assert!(
        !names.contains(&&b"Empty"[..]) && !names.contains(&&b"Full"[..]),
        "the renamed folder is deleted"
    );
}

/// A change made against a view of another index is refused: its numbers would name other files.
#[test]
fn a_change_from_a_view_of_another_index_is_refused() {
    let o = Opened::new(false);
    let wrong = "00".repeat(32);
    let refused = refusal(delete(&o.state, o.id, &wrong, &[0], &[]));
    assert!(refused.contains("changed since"), "{refused}");
    assert!(refusal(save(&o.state, o.id, &wrong, AT)).contains("changed since"));
    assert!(kept(&o.state, o.id).changes.is_empty());
}

/// A client whose root holds `Item.SData` with `sdata` as its bytes, and `x.txt`.
pub(super) fn sdata_client(dir: &Path, sdata: &[u8]) -> PathBuf {
    let mut saf = Saf::default();
    let files = vec![saf.file(b"Item.SData", sdata), saf.file(b"x.txt", b"x")];
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", files, vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf.0).unwrap();
    dir.join("data.sah")
}

/// A plain SData imported over an enveloped one is sealed to match; an enveloped one in that form goes as it is.
#[test]
fn a_plain_sdata_over_an_enveloped_one_is_sealed_to_match() {
    let dir = tempfile::tempdir().unwrap();
    let sah = sdata_client(
        &dir.path().join("EP"),
        &envelope::seal(b"OLD BODY").unwrap(),
    );
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    let seen = seen(&state, id);
    let plain = write(&dir.path().join("in").join("Item.SData"), b"NEW PLAIN BODY");
    import(
        &state,
        id,
        &seen,
        0,
        std::slice::from_ref(&plain),
        &[],
        None,
    )
    .unwrap();
    let list = kept(&state, id);
    let Change::Replace { entry: 0, copy, .. } = &list.changes[0].change else {
        panic!("{:?}", list.changes)
    };
    assert!(copy.sealed);
    let copied = std::fs::read(&copies(&state, id)[0]).unwrap();
    assert_eq!(envelope::open(&copied).unwrap(), b"NEW PLAIN BODY");
    assert!(view(&state, id).unwrap().rows[0].text.contains("sealed"));
    assert_eq!(
        std::fs::read(&plain).unwrap(),
        b"NEW PLAIN BODY",
        "the user's file is not changed"
    );

    // Already enveloped: kept as it is.
    let sealed = envelope::seal(b"OTHER").unwrap();
    std::fs::write(&plain, &sealed).unwrap();
    replace(&state, id, &seen, 0, &plain).unwrap();
    let list = kept(&state, id);
    assert_eq!(
        list.changes.len(),
        1,
        "the second replace takes the first one's place"
    );
    let Change::Replace { copy, .. } = &list.changes[0].change else {
        panic!()
    };
    assert!(!copy.sealed);
    assert_eq!(std::fs::read(&copies(&state, id)[0]).unwrap(), sealed);

    // A damaged envelope the plain file is sealed by the entry's name, as the game reads it.
    let dir2 = tempfile::tempdir().unwrap();
    let mut other = envelope::SIGNATURE.to_vec();
    other.extend([0xEE; 40]);
    let sah = sdata_client(&dir2.path().join("EP"), &other);
    let state = super::tests::state(&dir2.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    std::fs::write(&plain, b"PLAIN").unwrap();
    replace(&state, id, &seen_of(&state, id), 0, &plain).unwrap();
    let copied = std::fs::read(&copies(&state, id)[0]).unwrap();
    assert_eq!(envelope::open(&copied).unwrap(), b"PLAIN");
}

fn seen_of(state: &AppState, id: u64) -> String {
    seen(state, id)
}

/// Import a folder: a folder of that name in the client is merged (named in the plan), a file of that name replaces the
/// client's, and a file the user said not to replace is left out.
#[test]
fn an_imported_folder_merges_and_skips_what_the_user_keeps() {
    let o = Opened::new(false);
    let seen = o.seen();
    let effect = o.dir.path().join("in").join("Effect");
    let b = write(&effect.join("DDS").join("b.dds"), b"NEW B");
    write(&effect.join("new.txt"), b"NEW");
    let plan = import_plan(&o.state, o.id, &seen, 0, std::slice::from_ref(&effect)).unwrap();
    assert_eq!(plan.merges, [r"Data\Effect"]);
    let mut files: Vec<(String, bool)> = plan
        .files
        .iter()
        .map(|f| (f.path.clone(), f.replaces))
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            (r"Data\Effect\DDS\b.dds".to_owned(), true),
            (r"Data\Effect\new.txt".to_owned(), false)
        ]
    );

    import(
        &o.state,
        o.id,
        &seen,
        0,
        std::slice::from_ref(&effect),
        &[b],
        None,
    )
    .unwrap();
    let list = kept(&o.state, o.id);
    assert_eq!(list.changes.len(), 1);
    assert!(
        matches!(&list.changes[0].change, Change::Add { path, .. } if path == br"Effect\new.txt")
    );
}

/// A list met by another index (another program changed data.sah, or a save
/// that came back as an error took effect) is found again by path: a change already in the index goes, the others take
/// their entries' new numbers, and one whose file is not there any more is marked and refuses the save until undone.
#[test]
fn a_list_met_by_another_index_is_found_again_by_path() {
    let o = Opened::new(false);
    let seen = o.seen();
    let a = o.file("a.dg", b"NEW A");
    let b = o.file("b.dds", b"NEW B");
    replace(&o.state, o.id, &seen, 6, &a).unwrap();
    replace(&o.state, o.id, &seen, 2, &b).unwrap();
    rename(&o.state, o.id, &seen, Target::File(1), "fire_r3.dds").unwrap();
    delete(&o.state, o.id, &seen, &[4], &[]).unwrap();
    crate::commands::archive::close(&o.state, o.id).unwrap();

    // Another program: a new file first in the client (every entry moves one on), the .3do deleted (the list's own
    // delete, done), b.dds renamed (the list's replace of it is lost).
    let opened = sha256(&std::fs::read(&o.sah).unwrap());
    let edits = [
        Edit::Add {
            path: b"aaa.txt".to_vec(),
            bytes: b"A".to_vec(),
        },
        Edit::DeleteFile { entry: 4 },
        Edit::RenameFile {
            entry: 2,
            name: b"c.dds".to_vec(),
        },
    ];
    studio_formats::sah::apply(&o.sah, None, &opened, "2026-12-11 10.00.00", &edits).unwrap();
    let before = std::fs::read(&o.sah).unwrap();

    let id = open(&o.state, &o.sah).unwrap().id;
    let rows = view(&o.state, id).unwrap().rows;
    assert_eq!(rows.len(), 3, "{rows:?}");
    let list = kept(&o.state, id);
    assert_eq!(list.index_sha256, hex::encode(sha256(&before)));
    let entries: Vec<(usize, bool)> = list
        .changes
        .iter()
        .map(|c| match &c.change {
            Change::Replace { entry, .. } | Change::RenameFile { entry, .. } => {
                (*entry, c.lost.is_some())
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        entries,
        [(6, false), (2, true), (2, false)],
        "a.dg is 6 again, fire_r2 is 2"
    );
    assert!(
        rows[1]
            .lost
            .as_deref()
            .unwrap()
            .contains(r"Data\Effect\DDS\b.dds")
    );

    let refused = save(&o.state, id, &seen_of(&o.state, id), AT).unwrap();
    assert!(
        !refused.saved && refused.message.contains("Undo"),
        "{}",
        refused.message
    );
    assert_eq!(
        std::fs::read(&o.sah).unwrap(),
        before,
        "nothing was written"
    );
    undo(&o.state, id, list.changes[1].id).unwrap();
    assert!(
        save(&o.state, id, &seen_of(&o.state, id), AT)
            .unwrap()
            .saved
    );
    assert_eq!(file_of(&o.sah, b"world\\dungeon\\a.dg").unwrap(), b"NEW A");
    assert_eq!(
        file_of(&o.sah, b"Effect\\DDS\\fire_r3.dds").unwrap(),
        b"FIRE-R2"
    );
}

/// A change the index already holds goes when the list is found again: a save that took effect is not saved twice.
#[test]
fn a_save_that_took_effect_is_not_saved_twice() {
    let o = Opened::new(false);
    let seen = o.seen();
    let a = o.file("a.dg", b"NEW A");
    replace(&o.state, o.id, &seen, 6, &a).unwrap();
    create_folder(&o.state, o.id, &seen, 0, "Made").unwrap();
    rename(&o.state, o.id, &seen, Target::Folder(7), "Full").unwrap();
    crate::commands::archive::close(&o.state, o.id).unwrap();
    let opened = sha256(&std::fs::read(&o.sah).unwrap());
    let edits = [
        Edit::Replace {
            entry: 6,
            bytes: b"NEW A".to_vec(),
        },
        Edit::CreateFolder {
            path: b"Made".to_vec(),
        },
        Edit::RenameFolder {
            path: b"Empty".to_vec(),
            name: b"Full".to_vec(),
        },
    ];
    studio_formats::sah::apply(&o.sah, None, &opened, "2026-12-11 10.00.00", &edits).unwrap();

    let id = open(&o.state, &o.sah).unwrap().id;
    assert!(view(&o.state, id).unwrap().rows.is_empty());
    assert!(copies(&o.state, id).is_empty());
}

/// The new files of one save are bounded before any is read: past 2 GiB the save is refused in words, and
/// nothing is written.
#[test]
fn a_save_past_the_memory_bound_is_refused_before_anything_is_read() {
    let o = Opened::new(false);
    let seen = o.seen();
    import(
        &o.state,
        o.id,
        &seen,
        0,
        &[o.file("a.txt", b"A")],
        &[],
        None,
    )
    .unwrap();
    let archive = o.state.archive(o.id).unwrap();
    let work = changes::work_of(&o.state, &archive).unwrap();
    drop(archive);
    let file = work.join("changes.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"size\": 1", "\"size\": 3221225472")).unwrap();
    let sah = std::fs::read(&o.sah).unwrap();

    let refused = save(&o.state, o.id, &seen, AT).unwrap();
    assert!(
        !refused.saved && refused.message.contains("2 GiB"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read(&o.sah).unwrap(), sah);
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
    assert_eq!(o.seen(), seen);
}

/// Only a known episode is passed: version 1 is EP8's layout; a version-0 index is EP4's, EP5's
/// or EP6's, and none is guessed.
#[test]
fn only_a_known_episode_is_passed() {
    let dir = tempfile::tempdir().unwrap();
    for (ep8, episode) in [(false, None), (true, Some(8))] {
        let sah = client(&dir.path().join(format!("EP{ep8}")), ep8);
        assert_eq!(episode_of(&Sah::read(&sah).unwrap()), episode);
    }
}

/// What an ended save leaves beside the client is named: a data.sah.new, kept copies equal to data.sah
/// now, and bytes of data.saf past its length when the list's save started.
#[test]
fn an_ended_save_s_leftovers_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let sah = client(&dir.path().join("EP"), false);
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    assert!(view(&state, id).unwrap().leftovers.is_empty());
    // A save started (the list keeps data.saf's length first), then the studio was ended while it wrote.
    let archive = state.archive(id).unwrap();
    let work = changes::work_of(&state, &archive).unwrap();
    let mut list = changes::current(&archive, &work).unwrap();
    list.saving_from = Some(archive.pack.client().saf_len());
    changes::write(&work, &list).unwrap();
    drop(archive);
    crate::commands::archive::close(&state, id).unwrap();

    std::fs::write(sah.with_file_name("data.sah.new"), b"SAH half").unwrap();
    std::fs::copy(
        &sah,
        sah.with_file_name("data.sah.before-2026-12-10 09.00.00"),
    )
    .unwrap();
    std::fs::write(
        sah.with_file_name("data.sah.before-2026-12-09 09.00.00"),
        b"an older index",
    )
    .unwrap();
    let mut saf = std::fs::read(sah.with_extension("saf")).unwrap();
    saf.extend([0xAB; 5]);
    std::fs::write(sah.with_extension("saf"), saf).unwrap();

    let id = open(&state, &sah).unwrap().id;
    let leftovers = view(&state, id).unwrap().leftovers;
    assert_eq!(leftovers.len(), 3, "{leftovers:?}");
    assert!(leftovers[0].contains("data.sah.new"));
    assert!(leftovers[1].contains("1 kept copy"));
    assert!(leftovers[2].contains("5 bytes"));
}

/// The fixture lets go of what its state holds open before its folder is removed, so none of it is left.
#[test]
fn the_fixture_leaves_no_folder_behind() {
    let o = Opened::new(false);
    let dir = o.dir.path().to_path_buf();
    drop(o);
    assert!(!dir.exists(), "{}", dir.display());
}

/// A lost change waits to be undone: what it would add stands in no other file's way, and is told of nowhere.
#[test]
fn a_lost_add_is_not_counted_as_added() {
    let add = |path: &str, lost: Option<&str>| changes::Staged {
        id: 1,
        change: Change::Add {
            path: path.as_bytes().to_vec(),
            copy: changes::Imported {
                file: String::new(),
                size: 0,
                sha256: String::new(),
                from: None,
                sealed: false,
                opened: false,
                paired: None,
            },
        },
        lost: lost.map(str::to_owned),
        with: None,
        took: Vec::new(),
        joined: false,
    };
    let list = [add("a", None), add("b", Some("gone"))];
    assert_eq!(changes::added(&list).collect::<Vec<_>>(), [b"a"]);
}

/// A change the save drops, as the list deletes its file or folder, holds no name: another change may make it.
#[test]
fn a_name_given_to_something_the_list_deletes_is_free_again() {
    let o = Opened::new(false);
    let seen = o.seen();
    let file = |entry, name| rename(&o.state, o.id, &seen, Target::File(entry), name);
    file(2, "x.dds").unwrap();
    assert!(file(1, "X.dds").is_err(), "b.dds has it");
    delete(&o.state, o.id, &seen, &[2], &[]).unwrap();
    file(1, "X.dds").unwrap();
    let twice = file(3, "x.dds").unwrap_err();
    assert!(twice.message.contains("makes already"), "{}", twice.message);
    rename(&o.state, o.id, &seen, Target::Folder(7), "Z").unwrap();
    delete(&o.state, o.id, &seen, &[], &[7]).unwrap();
    create_folder(&o.state, o.id, &seen, 0, "Z").unwrap();
    // The delete undone, both make the name: the save refuses, and the list stays to be put right.
    let gone = kept(&o.state, o.id).changes;
    let gone = (gone.iter()).find(|s| matches!(s.change, Change::DeleteFile { .. }));
    undo(&o.state, o.id, gone.unwrap().id).unwrap();
    let refused = save(&o.state, o.id, &seen, AT).unwrap();
    assert!(!refused.saved);
    for part in [
        "X.dds",
        "Rename",
        "undo one of the two",
        "Nothing was saved",
    ] {
        assert!(refused.message.contains(part), "{}", refused.message);
    }
    delete(&o.state, o.id, &seen, &[2], &[]).unwrap();
    let saved = save(&o.state, o.id, &seen, AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    assert_eq!(file_of(&o.sah, b"Effect\\DDS\\X.dds").unwrap(), b"FIRE-R2");
    let folders = tree_of(&o.state, o.id).unwrap();
    assert!(folders.iter().any(|n| n.name == "Z") && folders.iter().all(|n| n.name != "Empty"));
}
