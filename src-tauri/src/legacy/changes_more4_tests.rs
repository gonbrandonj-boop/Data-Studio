//! A change on a path held more than once is kept only while
//! data.sah holds that path as many times as when the change was made, and on the same copy (place, offset and size);
//! two copies naming one offset and size are the hard case. A change data.sah does not show reached the client is
//! never dropped: it stays on the list as lost, with its reason, and the banner counts it. A lost change keeps its
//! own identity, not an entry number, so no later change takes its place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::crypto::sha256;
use studio_formats::sah::{Edit, Sah};

use super::changes::{Target, delete, rename, staged_copy, undo, view};
use super::changes_more1_tests::work;
use super::changes_more2_tests::node;
use super::changes_more3_tests::{another_program, save_then_kill_at_apply};
use super::changes_tests::{AT, Opened, copies, kept, seen};
use super::import::replace;
use super::save::save;
use super::tests::{Saf, folder, state};
use crate::commands::legacy_open::open;

const AT2: &str = "2026-12-11 21.04.05";
const B: &[u8] = b"world\\dungeon\\B.dg";
const SHOWN_B: &str = "Data\\world\\dungeon\\B.dg";
/// The earlier of the test client's two copies of `B.dg` (`tests::client_with_copies`: `DEAD`, then `LIVE`).
const DEAD: usize = 7;

/// The client's files in entry order: each full name and its bytes.
fn files(sah: &Path) -> Vec<(String, Vec<u8>)> {
    let index = Sah::read(sah).unwrap();
    let saf = std::fs::read(sah.with_extension("saf")).unwrap();
    (index.files().into_iter())
        .map(|(n, f)| {
            let at = usize::try_from(f.offset).unwrap();
            let bytes = saf[at..][..f.size as usize].to_vec();
            (String::from_utf8_lossy(&n).into_owned(), bytes)
        })
        .collect()
}

/// The entries named exactly `B.dg` now.
fn copies_of_b(sah: &Path) -> Vec<usize> {
    let index = Sah::read(sah).unwrap();
    (index.files().iter().enumerate())
        .filter(|(_, (n, _))| n == B)
        .map(|(i, _)| i)
        .collect()
}

/// The bytes of each copy of `B.dg` now, in order.
fn bytes_of_b(sah: &Path) -> Vec<Vec<u8>> {
    (files(sah).into_iter())
        .filter(|(n, _)| n.as_bytes() == B)
        .map(|(_, b)| b)
        .collect()
}

/// A client whose `world\dungeon` holds `B.dg` twice, both entries naming the same bytes (one offset and size), as a
/// packer that stores equal files once writes them; then `c.dg`.
fn shared() -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let ep = dir.path().join("EP");
    let mut saf = Saf::default();
    let readme = saf.file(b"readme.txt", b"hello");
    let b = saf.file(b"B.dg", b"SAME");
    let c = saf.file(b"c.dg", b"C");
    let dungeon = folder(b"dungeon", vec![b.clone(), b, c], vec![]);
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![readme],
            vec![folder(b"world", vec![], vec![dungeon])],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(&ep).unwrap();
    std::fs::write(ep.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(ep.join("data.saf"), saf.0).unwrap();
    let sah = ep.join("data.sah");
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &sah).unwrap().id;
    Opened {
        dir,
        sah,
        state,
        id,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Delete,
    Replace,
    Rename,
}

impl Act {
    const ALL: [Act; 3] = [Act::Delete, Act::Replace, Act::Rename];

    fn make(self, o: &Opened, entry: usize) {
        let s = o.seen();
        match self {
            Act::Delete => delete(&o.state, o.id, &s, &[entry], &[]),
            Act::Replace => replace(&o.state, o.id, &s, entry, &o.file("B.dg", b"REPL")),
            Act::Rename => rename(&o.state, o.id, &s, Target::File(entry), "N.dg"),
        }
        .unwrap();
    }
}

/// Another program deletes readme.txt from the client open as `id` (every later entry takes another number), as its
/// second save of the test: answers the id the client is open under again.
fn renumbered(o: &Opened, id: u64) -> u64 {
    crate::commands::archive::close(&o.state, id).unwrap();
    let pin = sha256(&std::fs::read(&o.sah).unwrap());
    let edits = [Edit::DeleteFile { entry: 0 }];
    studio_formats::sah::apply(&o.sah, None, &pin, "2026-12-11 10.00.01", &edits).unwrap();
    open(&o.state, &o.sah).unwrap().id
}

/// The list of the client open as `id` holds one row, lost, naming `path`, and the banner counts it; a save is refused
/// and the Undo empties the list, neither writing anything into the client. Answers the reason.
fn stays_lost(o: &Opened, id: u64, label: &str, path: &str) -> String {
    let before = files(&o.sah);
    let found = view(&o.state, id).unwrap();
    assert_eq!(found.rows.len(), 1, "{label}: {:?}", found.rows);
    let Some(why) = found.rows[0].lost.clone() else {
        panic!("{label}: kept, not lost: {:?}", found.rows);
    };
    assert!(why.contains(path), "{label}: {why}");
    let banner = found.refused.clone().unwrap_or_default();
    assert!(banner.contains("1 no longer find"), "{label}: {banner}");
    let out = save(&o.state, id, &found.index_sha256, AT2).unwrap();
    assert!(
        !out.saved && out.message.contains("Undo them first"),
        "{label}: {}",
        out.message
    );
    assert_eq!(files(&o.sah), before, "{label}: the refused save wrote");
    let undone = undo(&o.state, id, found.rows[0].id).unwrap();
    assert!(undone.rows.is_empty(), "{label}: {:?}", undone.rows);
    assert_eq!(files(&o.sah), before, "{label}: the Undo wrote");
    why
}

// ---- two copies naming the same bytes ------------------------------------------------------------------------

/// Both copies of `B.dg` name the same bytes, and another program removed the earlier one. A
/// delete, Replace or rename made on the earlier copy is lost, never saved onto the copy left (the one the game reads),
/// and the editor of that copy shows nothing staged. Found again once more (another program renumbers the files), the
/// lost change stays lost: its own new name, not its old one, is where a rename is looked for.
#[test]
fn c1_shared_bytes_a_change_on_the_removed_earlier_copy_never_lands_on_the_live_one() {
    for act in Act::ALL {
        let label = format!("{act:?} on the earlier copy");
        let o = shared();
        act.make(&o, copies_of_b(&o.sah)[0]);
        let earlier = copies_of_b(&o.sah)[0];
        let id = another_program(&o, &[Edit::DeleteFile { entry: earlier }]);
        let live = copies_of_b(&o.sah);
        assert_eq!(live.len(), 1, "{label}");
        assert!(
            staged_copy(&o.state, id, live[0]).is_none(),
            "{label}: the live copy's editor shows the change"
        );
        let found = view(&o.state, id).unwrap();
        assert!(found.rows[0].lost.is_some(), "{label}: {:?}", found.rows);
        let id = renumbered(&o, id);
        let live = copies_of_b(&o.sah)[0];
        assert!(staged_copy(&o.state, id, live).is_none(), "{label}");
        stays_lost(&o, id, &label, SHOWN_B);
        assert_eq!(bytes_of_b(&o.sah), [b"SAME"], "{label}: the live copy");
    }
}

/// Both copies name the same bytes; a change made on the earlier copy is saved, and the studio
/// ends right after the save took effect (the list as the save wrote it, with where data.saf ended). Found again, the
/// delete is lost (the copy left names the same bytes, so data.sah cannot show which copy went) and is never saved a
/// second time; the Replace and the rename went. The live copy stays, and nothing is written twice.
#[test]
fn c1_shared_bytes_after_a_kill_no_delete_is_saved_twice_and_the_live_copy_stays() {
    for act in Act::ALL {
        let label = format!("{act:?} on the earlier copy");
        let o = shared();
        act.make(&o, copies_of_b(&o.sah)[0]);
        save_then_kill_at_apply(&o);
        let saved = files(&o.sah);
        let expected: &[&[u8]] = match act {
            Act::Delete | Act::Rename => &[b"SAME"],
            Act::Replace => &[b"REPL", b"SAME"],
        };
        assert_eq!(bytes_of_b(&o.sah), expected, "{label}: save 1");
        if act == Act::Delete {
            stays_lost(&o, o.id, &label, SHOWN_B);
        } else {
            let found = view(&o.state, o.id).unwrap();
            assert!(found.rows.is_empty(), "{label}: {:?}", found.rows);
            let again = save(&o.state, o.id, &found.index_sha256, AT2);
            let again = again.expect_err("nothing to save").message;
            assert!(
                again.contains("There are no changes to save"),
                "{label}: {again}"
            );
        }
        assert_eq!(files(&o.sah), saved, "{label}: saved twice");
    }
}

// ---- what data.sah does not show reached the client stays, lost ----------------------------------------------

/// The user deleted a file, then another program renamed it. data.sah does not show the delete
/// reached the client (the file is there under its new name), so the delete stays on the list as lost, naming where
/// the file is, and nothing is saved. A file held once, and the earlier of two copies.
#[test]
fn i1_a_delete_of_a_file_another_program_renamed_stays_as_lost() {
    for (entry, name, path) in [(0, "Z.txt", "Data\\readme.txt"), (DEAD, "Z.dg", SHOWN_B)] {
        let label = format!("{path} renamed to {name}");
        let o = Opened::new(false);
        delete(&o.state, o.id, &o.seen(), &[entry], &[]).unwrap();
        let name = name.as_bytes().to_vec();
        let id = another_program(&o, &[Edit::RenameFile { entry, name }]);
        let why = stays_lost(&o, id, &label, path);
        assert!(why.contains("Z."), "{label}: {why}");
    }
}

/// A save refused before it applied anything (the client was being read) leaves no
/// `saving_from`, so bytes another program appends afterwards are never taken for the list's own save's. A rename of
/// the earlier copy, after another program removed it and added a file of the new name, and a Replace of it, after
/// another program wrote the same bytes onto the other copy, stay as lost.
#[test]
fn i1_a_refused_save_leaves_nothing_that_makes_another_program_s_bytes_the_list_s() {
    for act in [Act::Rename, Act::Replace] {
        let label = format!("{act:?} of the earlier copy");
        let o = Opened::new(false);
        act.make(&o, DEAD);
        let reading = o.state.archive(o.id).unwrap();
        let out = save(&o.state, o.id, &o.seen(), AT).unwrap();
        drop(reading);
        assert!(
            !out.saved && out.message.contains("being read"),
            "{label}: {}",
            out.message
        );
        assert_eq!(
            kept(&o.state, o.id).saving_from,
            None,
            "{label}: the refused save left where data.saf ended"
        );
        let edits = match act {
            Act::Rename => vec![
                Edit::DeleteFile { entry: DEAD },
                Edit::Add {
                    path: b"world\\dungeon\\N.dg".to_vec(),
                    bytes: b"THEIRS".to_vec(),
                },
            ],
            _ => vec![
                Edit::Replace {
                    entry: DEAD,
                    bytes: b"OTHER".to_vec(),
                },
                Edit::Replace {
                    entry: DEAD + 1,
                    bytes: b"REPL".to_vec(),
                },
            ],
        };
        let id = another_program(&o, &edits);
        stays_lost(&o, id, &label, SHOWN_B);
    }
}

/// A save whose apply came back as an error, data.sah and data.saf as they were, leaves no `saving_from` either:
/// nothing of it is in the client.
#[test]
fn i1_a_save_that_wrote_nothing_leaves_no_saving_from() {
    let o = Opened::new(false);
    rename(&o.state, o.id, &o.seen(), Target::File(0), "r.txt").unwrap();
    // The index a save keeps from before is there already: sah::apply refuses before anything is written.
    let kept_before = o.sah.with_file_name(format!("data.sah.before-{AT}"));
    std::fs::write(kept_before, b"older").unwrap();
    let out = save(&o.state, o.id, &o.seen(), AT).unwrap();
    assert!(!out.saved, "{}", out.message);
    assert_eq!(kept(&o.state, o.id).saving_from, None);
}

/// A rename went only when the new name holds the file as it was read, or bytes the list's own save appended. A
/// file of the new name another program made, after removing the old one, does not show the rename reached the client.
#[test]
fn i1_a_file_of_the_new_name_another_program_made_does_not_take_the_rename_as_saved() {
    let o = Opened::new(false);
    rename(&o.state, o.id, &o.seen(), Target::File(0), "r.txt").unwrap();
    let edits = [
        Edit::DeleteFile { entry: 0 },
        Edit::Add {
            path: b"r.txt".to_vec(),
            bytes: b"THEIRS".to_vec(),
        },
    ];
    let id = another_program(&o, &edits);
    stays_lost(&o, id, "readme.txt renamed", "Data\\readme.txt");
}

/// The user replaced a file in `Item`, then deleted the folder; another program renamed `Item`. data.sah does not
/// show the delete reached the client (what it held is there, in the renamed folder), so both changes stay on the list
/// as lost, the Replace's copy with them, and nothing is saved.
#[test]
fn i1_a_folder_delete_another_program_moved_keeps_it_and_the_change_inside() {
    let o = Opened::new(false);
    let s = o.seen();
    let mesh = o.file("mesh.3do", b"A NEW MESH");
    replace(&o.state, o.id, &s, 4, &mesh).unwrap();
    let item = node(&o.state, o.id, "Item");
    delete(&o.state, o.id, &s, &[], &[item]).unwrap();
    let made = copies(&o.state, o.id);
    assert_eq!(made.len(), 1);
    let moved = Edit::RenameFolder {
        path: b"Item".to_vec(),
        name: b"Gear".to_vec(),
    };
    let id = another_program(&o, &[moved]);
    let before = files(&o.sah);
    let found = view(&o.state, id).unwrap();
    assert_eq!(found.rows.len(), 2, "{:?}", found.rows);
    assert!(
        found.rows.iter().all(|r| r.lost.is_some()),
        "{:?}",
        found.rows
    );
    let why = found.rows[1].lost.clone().unwrap_or_default();
    assert!(
        why.contains("Data\\Item") && why.contains("Data\\Gear"),
        "{why}"
    );
    let banner = found.refused.clone().unwrap_or_default();
    assert!(banner.contains("2 no longer find"), "{banner}");
    assert_eq!(copies(&o.state, id), made, "the Replace's copy stays");
    let out = save(&o.state, id, &found.index_sha256, AT2).unwrap();
    assert!(!out.saved, "{}", out.message);
    assert_eq!(files(&o.sah), before);
}

/// A folder rename went only when no file the folder held is elsewhere: another program that moved `Item` away and
/// made an empty `Item2` does not show the rename reached the client.
#[test]
fn i1_a_folder_rename_whose_files_are_elsewhere_stays_as_lost() {
    let o = Opened::new(false);
    let item = node(&o.state, o.id, "Item");
    rename(&o.state, o.id, &o.seen(), Target::Folder(item), "Item2").unwrap();
    let edits = [
        Edit::CreateFolder {
            path: b"Item2".to_vec(),
        },
        Edit::RenameFolder {
            path: b"Item".to_vec(),
            name: b"Gear".to_vec(),
        },
    ];
    let id = another_program(&o, &edits);
    let why = stays_lost(&o, id, "Item renamed", "Data\\Item");
    assert!(why.contains("Data\\Gear"), "{why}");
}

// ---- a lost change keeps its own identity ----------------------------------------------------------------------

/// The delete of `b.dds` is lost (another program changed its bytes) after a renumber, and the
/// entry number it was made with names `FireA02.dds` now. A delete of `FireA02.dds` is put beside it, never in its
/// place: both rows stay, and no note says one took the other's place.
#[test]
fn ma_a_lost_change_is_never_taken_the_place_of_by_a_change_on_another_file() {
    let o = Opened::new(false);
    delete(&o.state, o.id, &o.seen(), &[2], &[]).unwrap();
    let edits = [
        Edit::Replace {
            entry: 2,
            bytes: b"B2".to_vec(),
        },
        Edit::DeleteFile { entry: 0 },
    ];
    let id = another_program(&o, &edits);
    assert_eq!(files(&o.sah)[2].0, "Effect\\DDS\\FireA02.dds");
    let found = view(&o.state, id).unwrap();
    assert_eq!(found.rows.len(), 1, "{:?}", found.rows);
    assert!(found.rows[0].lost.is_some(), "{:?}", found.rows);

    let after = delete(&o.state, id, &seen(&o.state, id), &[2], &[]).unwrap();
    assert_eq!(after.note, None, "a change took the lost one's place");
    assert_eq!(after.rows.len(), 2, "{:?}", after.rows);
    assert!(after.rows[0].text.contains("b.dds") && after.rows[0].lost.is_some());
    assert!(after.rows[1].text.contains("FireA02.dds") && after.rows[1].lost.is_none());
}

// ---- What a kill, an empty folder or a case-only rename leaves -------------------------

/// The studio was ended after a save began (the list keeps where data.saf ended) and before
/// data.sah changed; then another program deleted readme.txt and made `r.txt`, appending its bytes. The rename to
/// `r.txt` did not reach the client: it stays, lost, and nothing is saved onto another program's file.
#[test]
fn mf_a_kill_before_data_sah_changed_never_takes_another_program_s_file_for_a_rename() {
    let o = Opened::new(false);
    rename(&o.state, o.id, &o.seen(), Target::File(0), "r.txt").unwrap();
    let archive = o.state.archive(o.id).unwrap();
    let work = super::changes::work_of(&o.state, &archive).unwrap();
    let mut list = super::changes::current(&archive, &work).unwrap();
    list.saving_from = Some(archive.pack.client().saf_len());
    super::changes::write(&work, &list).unwrap();
    drop(archive);
    let edits = [
        Edit::DeleteFile { entry: 0 },
        Edit::Add {
            path: b"r.txt".to_vec(),
            bytes: b"THEIRS".to_vec(),
        },
    ];
    let id = another_program(&o, &edits);
    stays_lost(&o, id, "readme.txt renamed", "Data\\readme.txt");
}

/// The user renamed `Item` to `Item2`; another program deleted `Item` with its file and made an
/// empty `Item2`. The rename did not reach the client (none of the files `Item` held is anywhere): it stays, lost.
#[test]
fn mg_an_empty_folder_of_the_new_name_does_not_take_a_folder_rename_as_saved() {
    let o = Opened::new(false);
    let item = node(&o.state, o.id, "Item");
    rename(&o.state, o.id, &o.seen(), Target::Folder(item), "Item2").unwrap();
    let edits = [
        Edit::DeleteFolder {
            path: b"Item".to_vec(),
        },
        Edit::CreateFolder {
            path: b"Item2".to_vec(),
        },
    ];
    let id = another_program(&o, &edits);
    let why = stays_lost(&o, id, "Item renamed", "Data\\Item");
    assert!(why.contains("Data\\Item2"), "{why}");
}

/// Both copies of `B.dg` name the same bytes; the user deleted the earlier and renamed the later
/// to `N.dg`, and the studio was ended right after the save took effect. The delete is lost (data.sah cannot show which
/// copy went), and its words do not say another program moved the file: the list's own rename did.
#[test]
fn mh_a_lost_delete_does_not_blame_another_program_for_the_list_s_own_rename() {
    let o = shared();
    let both = copies_of_b(&o.sah);
    delete(&o.state, o.id, &o.seen(), &[both[0]], &[]).unwrap();
    rename(&o.state, o.id, &o.seen(), Target::File(both[1]), "N.dg").unwrap();
    save_then_kill_at_apply(&o);
    let found = view(&o.state, o.id).unwrap();
    for row in &found.rows {
        let why = row.lost.clone().unwrap_or_default();
        assert!(!why.contains("another program"), "{why}");
    }
}

/// The Undo of a lost Replace keeps the bytes it held: they may be all there is of what the user
/// typed. Its copy is set aside in the place's `undone` folder, and the Undo's note says where.
#[test]
fn mb_the_undo_of_a_lost_replace_keeps_its_bytes_and_says_where() {
    let o = Opened::new(false);
    let typed = o.file("readme.txt", b"TYPED");
    replace(&o.state, o.id, &o.seen(), 0, &typed).unwrap();
    let edits = [Edit::Replace {
        entry: 0,
        bytes: b"THEIRS".to_vec(),
    }];
    let id = another_program(&o, &edits);
    let found = view(&o.state, id).unwrap();
    assert!(found.rows[0].lost.is_some(), "{:?}", found.rows);
    let row = found.rows[0].id;
    let undone = undo(&o.state, id, row).unwrap();
    assert!(undone.rows.is_empty(), "{:?}", undone.rows);
    let kept = work(&o.state, id)
        .join("undone")
        .join(format!("{row} readme.txt"));
    assert_eq!(std::fs::read(&kept).unwrap(), b"TYPED");
    let note = undone.note.unwrap_or_default();
    assert!(note.contains(&kept.display().to_string()), "{note}");
}

/// A case-only rename of one of two names the game reads as one (two copies of `B.dg`, or `A.dg`
/// beside `a.dg`) is refused when it is made, not staged to be refused at the save.
#[test]
fn me_a_case_only_rename_beside_a_name_of_the_same_letters_is_refused_at_once() {
    let o = Opened::new(false);
    for (entry, name) in [(DEAD, "b.dg"), (5, "a.dg")] {
        let out = rename(&o.state, o.id, &o.seen(), Target::File(entry), name);
        let words = out.expect_err(name).message;
        assert!(words.contains("is there already"), "{name}: {words}");
    }
    assert!(view(&o.state, o.id).unwrap().rows.is_empty());
}

/// A save that changed data.sah moves the change generation on, so a table read before it
/// is read again on the new index's numbers; a refused one does not.
#[test]
fn a_save_that_changed_data_sah_moves_the_change_generation_on() {
    let o = Opened::new(false);
    rename(&o.state, o.id, &o.seen(), Target::File(0), "r.txt").unwrap();
    let before = o.state.change_generation();
    let reading = o.state.archive(o.id).unwrap();
    assert!(!save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    drop(reading);
    assert_eq!(o.state.change_generation(), before, "a refused save");
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    assert!(o.state.change_generation() > before);
}
