//! The editors' path, the list found again through its own renames and
//! deletes, and the Minors of the list and its save. Imports: [`super::changes_more1_import_tests`].
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use studio_formats::archive::folder_write::FolderLock;
use studio_formats::crypto::sha256;
use studio_formats::sah::Sah;

use super::changes::{self, Target, delete, rename, view};
use super::changes_tests::{AT, Opened, copies, file_of, kept, seen, write};
use super::import::{import, replace};
use super::save::save;
use super::tests::refusal;
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

const AT2: &str = "2026-12-11 15.06.07";

/// The full names of the client `sah`'s files as they are on the disk now.
fn names(sah: &Path) -> Vec<String> {
    let index = Sah::read(sah).unwrap();
    let mut out: Vec<String> = index
        .files()
        .into_iter()
        .map(|(n, _)| String::from_utf8_lossy(&n).into_owned())
        .collect();
    out.sort();
    out
}

pub(super) fn work(state: &AppState, id: u64) -> PathBuf {
    let archive = state.archive(id).unwrap();
    changes::work_of(state, &archive).unwrap()
}

// ---- the editors' path -----------------------------------------------------------------------------------------

// ---- the list's own renames and deletes ------------------------------------------------------------------------

/// A save took effect, then the studio was ended before the emptied list was written. Found
/// again through the list's own folder delete, folder rename and file rename, every change is done: none is saved twice
/// and none is lost.
#[test]
fn i3_a_save_that_took_effect_is_found_through_the_list_s_own_renames_and_deletes() {
    let o = Opened::new(false);
    let s = o.seen();
    let nodes = tree_of(&o.state, o.id).unwrap();
    let node = |name: &str| nodes.iter().position(|n| n.name == name).unwrap();
    let (dungeon, item) = (node("dungeon"), node("Item"));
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
    delete(&o.state, o.id, &s, &[], &[dungeon]).unwrap();
    import(
        &o.state,
        o.id,
        &s,
        item,
        &[o.file("y.bin", b"YY")],
        &[],
        None,
    )
    .unwrap();
    rename(&o.state, o.id, &s, Target::Folder(item), "Item2").unwrap();
    replace(&o.state, o.id, &s, 2, &o.file("nb", b"NEWB")).unwrap();
    rename(&o.state, o.id, &s, Target::File(2), "c.dds").unwrap();
    assert_eq!(view(&o.state, o.id).unwrap().rows.len(), 6);
    // The list as the save writes it before it applies, with where data.saf ended; a renamed file
    // that holds other bytes than it did shows the rename went only by bytes appended since then.
    let mut list = changes::read(&work(&o.state, o.id)).unwrap();
    list.saving_from = Some(o.state.archive(o.id).unwrap().pack.client().saf_len());
    changes::write(&work(&o.state, o.id), &list).unwrap();
    let list_file = work(&o.state, o.id).join("changes.json");
    let before = std::fs::read(&list_file).unwrap();
    let kept_copies: Vec<(PathBuf, Vec<u8>)> = copies(&o.state, o.id)
        .into_iter()
        .map(|p| {
            let b = std::fs::read(&p).unwrap();
            (p, b)
        })
        .collect();
    assert!(save(&o.state, o.id, &s, AT).unwrap().saved);
    let saved = names(&o.sah);
    assert!(saved.contains(&"Item2\\y.bin".to_owned()), "{saved:?}");
    assert!(
        saved.contains(&"Effect\\DDS\\c.dds".to_owned()),
        "{saved:?}"
    );
    assert!(!saved.iter().any(|n| n.contains("dungeon")), "{saved:?}");
    assert_eq!(file_of(&o.sah, b"Effect\\DDS\\c.dds").unwrap(), b"NEWB");

    // Ended after data.sah was renamed, before the emptied list was written: the list and its copies as before.
    std::fs::write(&list_file, &before).unwrap();
    for (p, b) in &kept_copies {
        std::fs::write(p, b).unwrap();
    }
    let found = view(&o.state, o.id).unwrap();
    assert!(found.rows.is_empty(), "{:?}", found.rows);
    // An empty list, nothing left beside the client, shows no banner.
    assert_eq!(found.refused, None);
    assert!(copies(&o.state, o.id).is_empty());
    assert!(refusal(save(&o.state, o.id, &o.seen(), AT2)).contains("no changes"));
    assert_eq!(names(&o.sah), saved, "nothing is saved twice");
}

/// A file renamed, then replaced, in a list another program's change met (nothing of the list done) keeps both
/// changes, found by the file's own path; the Replace is not lost.
#[test]
fn i3_a_renamed_and_replaced_file_is_not_lost_when_another_change_met_the_list() {
    let o = Opened::new(false);
    let s = o.seen();
    rename(&o.state, o.id, &s, Target::File(2), "c.dds").unwrap();
    replace(&o.state, o.id, &s, 2, &o.file("nb", b"NEWB")).unwrap();
    crate::commands::archive::close(&o.state, o.id).unwrap();
    let opened = sha256(&std::fs::read(&o.sah).unwrap());
    let edits = [studio_formats::sah::Edit::CreateFolder {
        path: b"Other".to_vec(),
    }];
    studio_formats::sah::apply(&o.sah, None, &opened, "2026-12-11 10.00.00", &edits).unwrap();
    let id = open(&o.state, &o.sah).unwrap().id;
    let found = view(&o.state, id).unwrap();
    assert_eq!(found.rows.len(), 2, "{:?}", found.rows);
    assert!(
        found.rows.iter().all(|r| r.lost.is_none()),
        "{:?}",
        found.rows
    );
    // Found again whole, the list still says data.sah changed under it.
    assert!(
        found
            .refused
            .as_deref()
            .unwrap_or_default()
            .contains("changed"),
        "{:?}",
        found.refused
    );
    assert!(save(&o.state, id, &seen(&o.state, id), AT).unwrap().saved);
    assert_eq!(file_of(&o.sah, b"Effect\\DDS\\c.dds").unwrap(), b"NEWB");
}

// ---- Minors --------------------------------------------------------------------------------------------------------

/// A name a sibling has (folded alike, or with the same name hash the game finds files by) is refused
/// when the change is made, not at Save.
#[test]
fn m3_a_name_a_sibling_has_is_refused_when_staged() {
    let o = Opened::new(false);
    let s = o.seen();
    // Effect\DDS holds fire_r2.dds (1), b.dds (2) and FireA02.dds (3).
    for name in ["FireA02.dds", "firea02.DDS"] {
        let refused = refusal(rename(&o.state, o.id, &s, Target::File(2), name));
        assert!(refused.contains("there already"), "{name}: {refused}");
    }
    // "`pdds" has b.dds's name hash: the game would take them for one file.
    let refused = refusal(rename(&o.state, o.id, &s, Target::File(1), "`pdds"));
    assert!(refused.contains("one file to the game"), "{refused}");
    let nodes = tree_of(&o.state, o.id).unwrap();
    let item = nodes.iter().position(|n| n.name == "Item").unwrap();
    let refused = refusal(rename(&o.state, o.id, &s, Target::Folder(item), "effect"));
    assert!(refused.contains("there already"), "{refused}");
    // A file imported under a folder's name.
    let refused = refusal(import(
        &o.state,
        o.id,
        &s,
        0,
        &[o.file("EFFECT", b"x")],
        &[],
        None,
    ));
    assert!(refused.contains("there already"), "{refused}");
    // A case-only rename is the same file to the game.
    rename(&o.state, o.id, &s, Target::File(2), "B.DDS").unwrap();
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
}

/// The bytes an ended save left past data.saf's end are named by the next save that finishes, as they stop being
/// listed then.
#[test]
fn m7_a_save_names_the_bytes_an_earlier_ended_save_left() {
    let o = Opened::new(false);
    let s = o.seen();
    import(&o.state, o.id, &s, 0, &[o.file("n.txt", b"N")], &[], None).unwrap();
    let w = work(&o.state, o.id);
    let mut list = changes::read(&w).unwrap();
    let length = o.state.archive(o.id).unwrap().pack.client().saf_len();
    list.saving_from = Some(length - 5);
    changes::write(&w, &list).unwrap();
    let out = save(&o.state, o.id, &s, AT).unwrap();
    assert!(out.saved, "{}", out.message);
    assert!(out.message.contains("5 bytes"), "{}", out.message);
}

/// A refusal whose reason cannot be written into the list says so, and what the list on the disk holds; it is not
/// answered as an error that hides the save's own words.
#[test]
fn m8_a_reason_the_list_cannot_keep_is_said_so() {
    let o = Opened::new(false);
    let s = o.seen();
    import(&o.state, o.id, &s, 0, &[o.file("n.txt", b"N")], &[], None).unwrap();
    let w = work(&o.state, o.id);
    let mut list = changes::read(&w).unwrap();
    list.saving_from = Some(o.state.archive(o.id).unwrap().pack.client().saf_len());
    changes::write(&w, &list).unwrap();
    // The save is refused once it started (the index to keep from before is there already), and the list is held by
    // another program that lets it be read, not replaced.
    write(
        &o.sah.with_file_name(format!("data.sah.before-{AT}")),
        b"older",
    );
    let held = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &w.join("changes.json"),
        studio_formats::share::Hold::Reader,
    )
    .unwrap();
    let out = save(&o.state, o.id, &s, AT).unwrap();
    drop(held);
    assert!(!out.saved);
    assert!(
        out.message.contains("was not written into the change list"),
        "{}",
        out.message
    );
    assert!(out.message.contains("every change"), "{}", out.message);
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
}

/// Copies no change names (a save ended between writing the emptied list and removing them) are removed when the
/// list is read; an unfinished copy is named, never removed.
#[test]
fn m9_copies_no_list_names_are_removed_when_it_is_read() {
    let o = Opened::new(false);
    let s = o.seen();
    import(&o.state, o.id, &s, 0, &[o.file("n.txt", b"N")], &[], None).unwrap();
    let w = work(&o.state, o.id);
    let list = changes::read(&w).unwrap();
    let saved = w
        .join("changes")
        .join(&list.changes[0].change.copy().unwrap().file);
    let orphan = write(
        &w.join("changes").join(format!("{}.copy", list.next)),
        b"OLD",
    );
    let part = write(
        &w.join("changes").join(format!("{}.part", list.next)),
        b"HALF",
    );
    // As a save leaves it when it ends after writing the emptied list, before removing the copies.
    let mut emptied = list.clone();
    emptied.changes.clear();
    emptied.next = list.next + 1;
    changes::write(&w, &emptied).unwrap();
    let v = view(&o.state, o.id).unwrap();
    assert!(
        !saved.exists() && !orphan.exists(),
        "copies no change names go"
    );
    assert!(part.exists(), "an unfinished copy is never removed");
    assert!(
        v.leftovers.iter().any(|l| l.contains("unfinished")),
        "{:?}",
        v.leftovers
    );
}

/// A second studio changing the same client's list is refused while one changes it; nothing is lost.
#[test]
fn m10_a_second_studio_changing_the_list_is_refused() {
    let o = Opened::new(false);
    let s = o.seen();
    import(&o.state, o.id, &s, 0, &[o.file("n.txt", b"N")], &[], None).unwrap();
    let copies_folder = work(&o.state, o.id).join("changes");
    let other = FolderLock::take(&copies_folder).unwrap().expect("free");
    let refused = refusal(rename(&o.state, o.id, &s, Target::File(0), "r.txt"));
    // The hold names what holds the list: here a save, taken in this process.
    let held =
        "This client's change list is held right now by a save of a folder project in this studio";
    assert!(refused.contains(held), "{refused}");
    assert!(refusal(save(&o.state, o.id, &s, AT)).contains("held right now by"));
    drop(other);
    rename(&o.state, o.id, &s, Target::File(0), "r.txt").unwrap();
    assert_eq!(kept(&o.state, o.id).changes.len(), 2);
}

/// A change that takes the place of an earlier one says so.
#[test]
fn m15_a_change_taking_an_earlier_one_s_place_says_so() {
    let o = Opened::new(false);
    let s = o.seen();
    let first = replace(&o.state, o.id, &s, 2, &o.file("b1", b"B1")).unwrap();
    assert_eq!(first.note, None);
    let second = replace(&o.state, o.id, &s, 2, &o.file("b2", b"B2")).unwrap();
    let note = second.note.unwrap_or_default();
    assert!(
        note.contains("takes the place of") && note.contains("b.dds"),
        "{note}"
    );
    assert_eq!(second.rows.len(), 1);
}

/// A client whose path cannot be made canonical (or is not the one it was opened by) keeps no change list: one
/// client never gets two places.
#[test]
fn m16_a_client_without_one_canonical_path_keeps_no_list() {
    let o = Opened::new(false);
    let s = o.seen();
    let held = o.state.archives.write().unwrap().remove(&o.id).unwrap();
    let mut archive = Arc::try_unwrap(held).ok().unwrap();
    archive.canonical = o.dir.path().join("elsewhere").join("data.sah");
    o.state
        .archives
        .write()
        .unwrap()
        .insert(o.id, Arc::new(archive));
    let refused = refusal(rename(&o.state, o.id, &s, Target::File(0), "r.txt"));
    assert!(refused.contains("one path"), "{refused}");
    assert!(refusal(view(&o.state, o.id)).contains("one path"));
}

/// A save takes the same folder lock as builds and extractions: while another holds the client's folder, it is
/// refused in words and the list is kept.
#[test]
fn r388_a_save_waits_for_the_client_folder_s_lock() {
    let o = Opened::new(false);
    let s = o.seen();
    import(&o.state, o.id, &s, 0, &[o.file("n.txt", b"N")], &[], None).unwrap();
    let before = std::fs::read(&o.sah).unwrap();
    let other = FolderLock::take(o.sah.parent().unwrap())
        .unwrap()
        .expect("free");
    let out = save(&o.state, o.id, &s, AT).unwrap();
    assert!(!out.saved);
    assert!(out.message.contains("being written"), "{}", out.message);
    assert_eq!(std::fs::read(&o.sah).unwrap(), before);
    assert_eq!(kept(&o.state, o.id).changes.len(), 1);
    drop(other);
    assert!(save(&o.state, o.id, &s, AT).unwrap().saved);
}

/// A kept index is hashed once by its path, length and time: one whose bytes change with its length and time as
/// they were is not read again; one with a later time is.
#[test]
fn m6_kept_indexes_are_hashed_again_only_when_they_change() {
    let o = Opened::new(false);
    let kept_copy = o.sah.with_file_name("data.sah.before-2026-12-10 09.00.00");
    std::fs::copy(&o.sah, &kept_copy).unwrap();
    let named = |o: &Opened| {
        let leftovers = view(&o.state, o.id).unwrap().leftovers;
        leftovers.iter().any(|l| l.contains("1 kept copy"))
    };
    assert!(named(&o));
    let time = std::fs::metadata(&kept_copy).unwrap().modified().unwrap();
    let mut bytes = std::fs::read(&kept_copy).unwrap();
    bytes[0] ^= 0xFF;
    std::fs::write(&kept_copy, &bytes).unwrap();
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&kept_copy)
        .unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    assert!(named(&o), "not hashed again");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&kept_copy)
        .unwrap();
    file.set_modified(time + Duration::from_secs(60)).unwrap();
    drop(file);
    assert!(!named(&o), "hashed again");
}
