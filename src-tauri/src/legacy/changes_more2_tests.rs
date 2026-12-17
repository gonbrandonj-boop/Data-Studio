//! A change found again by its exact name only, and no change
//! staged inside a folder the list deletes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::crypto::sha256;
use studio_formats::sah::{Edit, Sah};

use super::changes::{Target, create_folder, delete, rename, view};
use super::changes_more1_tests::work;
use super::changes_tests::{AT, Opened, copies};
use super::import::{import, replace};
use super::save::save;
use super::tests::refusal;
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

const AT2: &str = "2026-12-11 15.06.07";
/// The earlier of the test client's twins (`world\dungeon\A.dg`); the game reads the later, `a.dg` (entry 6).
pub(super) const EARLIER_TWIN: usize = 5;

/// The full names of the client `sah`'s files and (in brackets) folders as they are on the disk now.
pub(super) fn names(sah: &Path) -> Vec<String> {
    let index = Sah::read(sah).unwrap();
    let mut out: Vec<String> = (index.files().into_iter())
        .map(|(n, _)| String::from_utf8_lossy(&n).into_owned())
        .collect();
    out.extend(
        super::changes::folder_paths(&index)
            .into_iter()
            .map(|f| format!("[{}]", String::from_utf8_lossy(&f))),
    );
    out.sort();
    out
}

/// The list and its copies as they are now: put back, they are what a studio ended after a save took effect, before
/// the emptied list was written, leaves.
pub(super) fn snapshot(o: &Opened) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files = vec![work(&o.state, o.id).join("changes.json")];
    files.extend(copies(&o.state, o.id));
    files
        .into_iter()
        .map(|p| {
            let b = std::fs::read(&p).unwrap();
            (p, b)
        })
        .collect()
}

pub(super) fn put_back(files: &[(PathBuf, Vec<u8>)]) {
    for (p, b) in files {
        std::fs::write(p, b).unwrap();
    }
}

/// Saves the list, then puts it back as a kill before the emptied list leaves it: answers the client's names after the
/// save.
pub(super) fn save_then_kill(o: &Opened) -> Vec<String> {
    let kept = snapshot(o);
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    put_back(&kept);
    names(&o.sah)
}

/// Another program saves `edit` into the client: answers the id it is open under again.
fn another_program(o: &Opened, edit: Edit) -> u64 {
    crate::commands::archive::close(&o.state, o.id).unwrap();
    let pin = sha256(&std::fs::read(&o.sah).unwrap());
    studio_formats::sah::apply(&o.sah, None, &pin, "2026-12-11 10.00.00", &[edit]).unwrap();
    open(&o.state, &o.sah).unwrap().id
}

/// The one row of the list, lost, found only in another letter case.
fn lost_in_another_case(state: &AppState, id: u64) -> String {
    let found = view(state, id).unwrap();
    assert_eq!(found.rows.len(), 1, "{:?}", found.rows);
    let why = found.rows[0].lost.clone().expect("the change is lost");
    assert!(why.contains("another letter case"), "{why}");
    why
}

/// A save refused because a change is lost: nothing in the client changes.
pub(super) fn save_is_refused(state: &AppState, id: u64, sah: &Path) {
    let before = names(sah);
    let out = save(state, id, &super::changes_tests::seen(state, id), AT2).unwrap();
    assert!(!out.saved, "{}", out.message);
    assert!(out.message.contains("Undo them first"), "{}", out.message);
    assert_eq!(names(sah), before, "nothing was saved");
}

/// The names of the twins that differ in case (and what they are renamed to), not the pair spelled alike (`B.dg`).
fn dg(names: &[String]) -> Vec<&String> {
    (names.iter())
        .filter(|n| n.ends_with(".dg") && !n.ends_with("\\B.dg"))
        .collect()
}

// ---- a change is found again by its exact name only -------------------------------------------------------------

/// The earlier twin deleted, then the studio ended before the emptied
/// list was written. Found again, the delete never lands on the later twin `a.dg`: it is lost, with its reason.
#[test]
fn c1_a_twin_delete_after_a_kill_never_lands_on_the_other_twin() {
    let o = Opened::new(false);
    delete(&o.state, o.id, &o.seen(), &[EARLIER_TWIN], &[]).unwrap();
    let saved = save_then_kill(&o);
    assert_eq!(dg(&saved), ["world\\dungeon\\a.dg"]);
    let why = lost_in_another_case(&o.state, o.id);
    assert!(why.contains("world\\dungeon\\A.dg"), "{why}");
    save_is_refused(&o.state, o.id, &o.sah);
    assert_eq!(dg(&names(&o.sah)), ["world\\dungeon\\a.dg"]);
}

/// Another program removed the earlier twin. The list's
/// delete of it is lost; it is not saved onto `a.dg`.
#[test]
fn c1_a_twin_delete_after_another_program_never_lands_on_the_other_twin() {
    let o = Opened::new(false);
    delete(&o.state, o.id, &o.seen(), &[EARLIER_TWIN], &[]).unwrap();
    let id = another_program(
        &o,
        Edit::DeleteFile {
            entry: EARLIER_TWIN,
        },
    );
    lost_in_another_case(&o.state, id);
    save_is_refused(&o.state, id, &o.sah);
    assert_eq!(dg(&names(&o.sah)), ["world\\dungeon\\a.dg"]);
}

/// A rename of the earlier twin that was saved, then a kill: found again, it is done (its new name is there), and
/// the next save has nothing to save.
#[test]
fn c1_a_twin_rename_after_a_kill_is_done() {
    let o = Opened::new(false);
    let r = rename(
        &o.state,
        o.id,
        &o.seen(),
        Target::File(EARLIER_TWIN),
        "Z.dg",
    );
    r.unwrap();
    let saved = save_then_kill(&o);
    assert_eq!(dg(&saved), ["world\\dungeon\\Z.dg", "world\\dungeon\\a.dg"]);
    let found = view(&o.state, o.id).unwrap();
    assert!(found.rows.is_empty(), "{:?}", found.rows);
    assert!(refusal(save(&o.state, o.id, &o.seen(), AT2)).contains("no changes"));
    assert_eq!(names(&o.sah), saved);
}

/// The earlier twin removed by another program before its rename was saved: the rename is lost, never made on
/// `a.dg`.
#[test]
fn c1_a_twin_rename_after_another_program_never_lands_on_the_other_twin() {
    let o = Opened::new(false);
    let s = o.seen();
    rename(&o.state, o.id, &s, Target::File(EARLIER_TWIN), "Z.dg").unwrap();
    let id = another_program(
        &o,
        Edit::DeleteFile {
            entry: EARLIER_TWIN,
        },
    );
    lost_in_another_case(&o.state, id);
    save_is_refused(&o.state, id, &o.sah);
    assert_eq!(dg(&names(&o.sah)), ["world\\dungeon\\a.dg"]);
}

/// Renames of a file's and a folder's case alone, saved,
/// then a kill: found again they are done, and nothing is saved a second time (no second kept index).
#[test]
fn c1_case_only_renames_after_a_kill_are_saved_once() {
    let o = Opened::new(false);
    let s = o.seen();
    let empty = (tree_of(&o.state, o.id).unwrap().iter())
        .position(|n| n.name == "Empty")
        .unwrap();
    rename(&o.state, o.id, &s, Target::File(2), "B.dds").unwrap();
    rename(&o.state, o.id, &s, Target::Folder(empty), "EMPTY").unwrap();
    let saved = save_then_kill(&o);
    assert!(
        saved.contains(&"Effect\\DDS\\B.dds".to_owned()),
        "{saved:?}"
    );
    assert!(saved.contains(&"[EMPTY]".to_owned()), "{saved:?}");
    let found = view(&o.state, o.id).unwrap();
    assert!(found.rows.is_empty(), "{:?}", found.rows);
    assert!(refusal(save(&o.state, o.id, &o.seen(), AT2)).contains("no changes"));
    let kept = o.sah.with_file_name(format!("data.sah.before-{AT2}"));
    assert!(!kept.exists(), "saved once");
    assert_eq!(names(&o.sah), saved);
}

/// A folder whose case another program changed: the list's delete of it is lost, not saved onto the folder of the
/// other case; a Replace of a file whose case changed is lost too, not kept on it.
#[test]
fn c1_a_folder_or_file_of_another_case_is_lost_not_kept() {
    let o = Opened::new(false);
    let s = o.seen();
    let empty = (tree_of(&o.state, o.id).unwrap().iter())
        .position(|n| n.name == "Empty")
        .unwrap();
    delete(&o.state, o.id, &s, &[], &[empty]).unwrap();
    let id = another_program(
        &o,
        Edit::RenameFolder {
            path: b"Empty".to_vec(),
            name: b"EMPTY".to_vec(),
        },
    );
    lost_in_another_case(&o.state, id);
    save_is_refused(&o.state, id, &o.sah);
    assert!(names(&o.sah).contains(&"[EMPTY]".to_owned()));

    let o = Opened::new(false);
    replace(&o.state, o.id, &o.seen(), 2, &o.file("nb", b"NEWB")).unwrap();
    let id = another_program(
        &o,
        Edit::RenameFile {
            entry: 2,
            name: b"B.dds".to_vec(),
        },
    );
    lost_in_another_case(&o.state, id);
    save_is_refused(&o.state, id, &o.sah);
}

// ---- nothing is staged inside a folder the list deletes --------------------------------------------------------

pub(super) fn node(state: &AppState, id: u64, name: &str) -> usize {
    (tree_of(state, id).unwrap().iter())
        .position(|n| n.name == name)
        .unwrap()
}

/// Once the list deletes `world\dungeon`, an import into it, a Replace or rename of a
/// file in it and a new folder in it are refused, naming the delete; the list keeps the delete alone and no copy.
#[test]
fn ib_a_change_inside_a_folder_the_list_deletes_is_refused_naming_the_delete() {
    let o = Opened::new(false);
    let s = o.seen();
    let dungeon = node(&o.state, o.id, "dungeon");
    delete(&o.state, o.id, &s, &[], &[dungeon]).unwrap();
    let named = |why: String| {
        assert!(why.contains("Data\\world\\dungeon"), "{why}");
        assert!(why.contains("deleted in the change list"), "{why}");
    };
    named(refusal(import(
        &o.state,
        o.id,
        &s,
        dungeon,
        &[o.file("x.bin", b"XX")],
        &[],
        None,
    )));
    named(refusal(replace(
        &o.state,
        o.id,
        &s,
        EARLIER_TWIN,
        &o.file("A.dg", b"NEWDG"),
    )));
    named(refusal(rename(&o.state, o.id, &s, Target::File(6), "b.dg")));
    named(refusal(create_folder(&o.state, o.id, &s, dungeon, "sub")));
    named(refusal(delete(&o.state, o.id, &s, &[6], &[])));
    assert_eq!(o.texts().len(), 1, "{:?}", o.texts());
    assert!(copies(&o.state, o.id).is_empty());
}

/// `Item` renamed, then deleted; an import into `Item` is refused (the save deletes
/// `Item`, and the rename of a deleted folder is not run).
#[test]
fn ib_an_import_into_a_renamed_then_deleted_folder_is_refused() {
    let o = Opened::new(false);
    let s = o.seen();
    let item = node(&o.state, o.id, "Item");
    rename(&o.state, o.id, &s, Target::Folder(item), "Item2").unwrap();
    delete(&o.state, o.id, &s, &[], &[item]).unwrap();
    let why = refusal(import(
        &o.state,
        o.id,
        &s,
        item,
        &[o.file("y.bin", b"YY")],
        &[],
        None,
    ));
    assert!(why.contains("Data\\Item"), "{why}");
    assert!(why.contains("deleted in the change list"), "{why}");
    assert_eq!(o.texts().len(), 2, "{:?}", o.texts());
}

/// Changes staged before their folder's delete stay (so its Undo brings them back); a save counts only what it
/// did, and names what went with the folder it deleted.
#[test]
fn ib_a_save_counts_only_what_reached_the_client() {
    let o = Opened::new(false);
    let s = o.seen();
    let (dungeon, item) = (
        node(&o.state, o.id, "dungeon"),
        node(&o.state, o.id, "Item"),
    );
    import(
        &o.state,
        o.id,
        &s,
        dungeon,
        &[o.file("x.bin", b"XX")],
        &[],
        None,
    )
    .unwrap();
    rename(&o.state, o.id, &s, Target::Folder(item), "Item2").unwrap();
    delete(&o.state, o.id, &s, &[], &[dungeon, item]).unwrap();
    assert_eq!(o.texts().len(), 4, "{:?}", o.texts());
    let out = save(&o.state, o.id, &s, AT).unwrap();
    assert!(out.saved, "{}", out.message);
    assert!(
        out.message.starts_with("Saved 2 change(s)"),
        "{}",
        out.message
    );
    assert!(out.message.contains("2 more went with"), "{}", out.message);
    assert!(out.message.contains("x.bin"), "{}", out.message);
    assert!(
        out.message.contains("Rename the folder Data\\Item"),
        "{}",
        out.message
    );
    assert!(
        !names(&o.sah)
            .iter()
            .any(|n| n.contains("x.bin") || n.contains("Item"))
    );
}
