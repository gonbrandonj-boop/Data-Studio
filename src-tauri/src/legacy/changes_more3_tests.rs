//! Data.sah can hold one path more than once, spelled
//! exactly alike (EP4 and EP5 do; the game reads the later copy). A change records which copy it was made on: its place
//! among the entries of that name, and the entry's offset and size as read. Found again in another index, it is kept
//! only on that same copy; otherwise it went (its save took effect) or it is lost, shown with its reason and never saved
//! onto another copy. Delete, Replace and rename, each on the earlier and on the later copy, after a renumber, a kill,
//! and another program's change to one of the copies.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use studio_formats::crypto::sha256;
use studio_formats::sah::{Edit, Sah};

use super::changes::{Target, delete, rename, staged_copy, undo, view};
use super::changes_more1_tests::work;
use super::changes_more2_tests::{put_back, snapshot};
use super::changes_tests::{AT, Opened};
use super::import::replace;
use super::save::{AFTER_APPLY, save};
use crate::commands::legacy_open::open;

const AT2: &str = "2026-12-11 16.07.08";
const B: &[u8] = b"world\\dungeon\\B.dg";
const C: &[u8] = b"world\\dungeon\\C.dg";
/// The entries of the test client's two copies of `world\dungeon\B.dg`: `DEAD`, then `LIVE`, the one the game reads.
const COPIES: [usize; 2] = [7, 8];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Delete,
    Replace,
    Rename,
}

/// What happens to the client after the change is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Then {
    /// Another program deletes readme.txt: every later entry takes another number.
    Renumber,
    /// The list is saved, then the studio ends before the emptied list is written.
    Kill,
    /// Another program removes the copy the change was made on.
    RemoveSame,
    /// Another program removes the other copy.
    RemoveOther,
    /// Another program gives the copy the change was made on other bytes.
    ChangeSame,
    /// Another program gives the other copy other bytes.
    ChangeOther,
}

/// What became of the change when the list is found again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ends {
    /// Kept on its copy, now the given one of that name.
    Kept(usize),
    /// Gone from the list: data.sah holds it already.
    Went,
    /// Lost: shown with its reason, never saved.
    Lost,
}

/// The bytes of each copy of `B.dg`, in order, and of `C.dg`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pair {
    b: Vec<Vec<u8>>,
    c: Option<Vec<u8>>,
}

/// What the client `sah` holds of the pair now.
fn pair(sah: &Path) -> Pair {
    let index = Sah::read(sah).unwrap();
    let saf = std::fs::read(sah.with_extension("saf")).unwrap();
    let files = index.files();
    let bytes = |name: &[u8]| -> Vec<Vec<u8>> {
        (files.iter().filter(|(n, _)| n == name))
            .map(|(_, f)| saf[usize::try_from(f.offset).unwrap()..][..f.size as usize].to_vec())
            .collect()
    };
    Pair {
        b: bytes(B),
        c: bytes(C).pop(),
    }
}

/// The entries of the copies of `B.dg` now.
fn entries(sah: &Path) -> Vec<usize> {
    let index = Sah::read(sah).unwrap();
    (index.files().iter().enumerate())
        .filter(|(_, (n, _))| n == B)
        .map(|(i, _)| i)
        .collect()
}

impl Act {
    fn make(self, o: &Opened, entry: usize) {
        let s = o.seen();
        match self {
            Act::Delete => delete(&o.state, o.id, &s, &[entry], &[]),
            Act::Replace => replace(&o.state, o.id, &s, entry, &o.file("B.dg", b"REPL")),
            Act::Rename => rename(&o.state, o.id, &s, Target::File(entry), "C.dg"),
        }
        .unwrap();
    }

    /// `pair` with this change saved onto its copy `k`.
    fn onto(self, mut pair: Pair, k: usize) -> Pair {
        match self {
            Act::Delete => {
                pair.b.remove(k);
            }
            Act::Replace => pair.b[k] = b"REPL".to_vec(),
            Act::Rename => pair.c = Some(pair.b.remove(k)),
        }
        pair
    }
}

/// Another program saves `edits` (numbered by the client's index now): answers the id the client is open under again.
pub(super) fn another_program(o: &Opened, edits: &[Edit]) -> u64 {
    crate::commands::archive::close(&o.state, o.id).unwrap();
    let pin = sha256(&std::fs::read(&o.sah).unwrap());
    studio_formats::sah::apply(&o.sah, None, &pin, "2026-12-11 10.00.00", edits).unwrap();
    open(&o.state, &o.sah).unwrap().id
}

/// `act` made on copy `k`, then `then`: what the change ends as, the editors on the copies, and what the client holds at
/// the end.
fn case(act: Act, k: usize, then: Then) {
    let label = format!("{act:?} on copy {k}, then {then:?}");
    let o = Opened::new(false);
    act.make(&o, COPIES[k]);
    let mut now = pair(&o.sah);
    let other = 1 - k;
    let remove = |x: usize| Edit::DeleteFile { entry: COPIES[x] };
    let change = |x: usize| Edit::Replace {
        entry: COPIES[x],
        bytes: b"OTHER".to_vec(),
    };
    let (id, ends) = match then {
        Then::Renumber => (
            another_program(&o, &[Edit::DeleteFile { entry: 0 }]),
            Ends::Kept(k),
        ),
        Then::Kill => {
            let kept = snapshot(&o);
            let out = save(&o.state, o.id, &o.seen(), AT).unwrap();
            assert!(out.saved, "{label}: {}", out.message);
            put_back(&kept);
            now = act.onto(now, k);
            (o.id, Ends::Went)
        }
        Then::RemoveSame => {
            now.b.remove(k);
            let ends = match act {
                Act::Delete => Ends::Went,
                _ => Ends::Lost,
            };
            (another_program(&o, &[remove(k)]), ends)
        }
        Then::RemoveOther => {
            now.b.remove(other);
            // The path is held once now, not twice as when the change was made, so it is lost on
            // either copy (on the later one, the first of its name now, not the place it was made on either).
            (another_program(&o, &[remove(other)]), Ends::Lost)
        }
        Then::ChangeSame => {
            now.b[k] = b"OTHER".to_vec();
            (another_program(&o, &[change(k)]), Ends::Lost)
        }
        Then::ChangeOther => {
            now.b[other] = b"OTHER".to_vec();
            (another_program(&o, &[change(other)]), Ends::Kept(k))
        }
    };
    assert_eq!(
        pair(&o.sah),
        now,
        "{label}: the client before the list is found again"
    );

    // The editor of each copy, asked before the list is found again: a staged replacement shows on its own copy alone.
    for (j, &entry) in entries(&o.sah).iter().enumerate() {
        assert_eq!(
            staged_copy(&o.state, id, entry).is_some(),
            act == Act::Replace && ends == Ends::Kept(j),
            "{label}: the editor of copy {j}"
        );
        // A search that found the file says it is in the change list whenever its editor shows the list's copy.
        if staged_copy(&o.state, id, entry).is_some() {
            let listed = super::changes::listed_entries(&o.state, id).unwrap();
            assert!(listed.entries.contains(&entry), "{label}: {listed:?}");
        }
    }

    let found = view(&o.state, id).unwrap();
    let end = match ends {
        Ends::Kept(j) => {
            assert_eq!(found.rows.len(), 1, "{label}: {:?}", found.rows);
            assert_eq!(found.rows[0].lost, None, "{label}");
            let out = save(&o.state, id, &found.index_sha256, AT2).unwrap();
            assert!(out.saved, "{label}: {}", out.message);
            act.onto(now, j)
        }
        Ends::Went => {
            assert!(found.rows.is_empty(), "{label}: {:?}", found.rows);
            let again = save(&o.state, id, &found.index_sha256, AT2).err();
            let again = again.expect("nothing to save").message;
            assert!(
                again.contains("There are no changes to save"),
                "{label}: {again}"
            );
            now
        }
        Ends::Lost => {
            assert_eq!(found.rows.len(), 1, "{label}: {:?}", found.rows);
            let why = found.rows[0].lost.clone().expect("the change is lost");
            assert!(
                why.contains("Data\\world\\dungeon\\B.dg")
                    && why.contains("Look it over, then undo the change"),
                "{label}: {why}"
            );
            let out = save(&o.state, id, &found.index_sha256, AT2).unwrap();
            assert!(
                !out.saved && out.message.contains("Undo them first"),
                "{label}: {}",
                out.message
            );
            let undone = undo(&o.state, id, found.rows[0].id).unwrap();
            assert!(undone.rows.is_empty(), "{label}: {:?}", undone.rows);
            now
        }
    };
    assert_eq!(pair(&o.sah), end, "{label}: the client at the end");
}

fn every_change(then: Then) {
    for act in [Act::Delete, Act::Replace, Act::Rename] {
        for k in [0, 1] {
            case(act, k, then);
        }
    }
}

/// Renumbered by another program, each change stays on the copy it was made on and is saved there; the editor
/// of the other copy shows nothing staged.
#[test]
fn c1dup_after_a_renumber_a_change_stays_on_its_own_copy() {
    every_change(Then::Renumber);
}

/// A save that took effect, then a kill before the emptied list was written: found again, no change lands on
/// the other copy, and a second save writes nothing.
#[test]
fn c1dup_after_a_kill_no_change_is_saved_twice() {
    every_change(Then::Kill);
}

/// Another program removed the copy the change was made on. A delete went; a Replace or rename is lost, never
/// saved onto the other copy.
#[test]
fn c1dup_after_another_program_removed_its_copy_nothing_lands_on_the_other() {
    every_change(Then::RemoveSame);
}

/// Another program removed the other copy. The path is held fewer times than when the change
/// was made, so the change is lost on either copy, never saved.
#[test]
fn c1dup_after_another_program_removed_the_other_copy_a_change_is_lost() {
    every_change(Then::RemoveOther);
}

/// Another program gave the copy the change was made on other bytes: the change is lost.
#[test]
fn c1dup_after_another_program_changed_its_copy_the_change_is_lost() {
    every_change(Then::ChangeSame);
}

/// Another program gave the other copy other bytes: the change stays on its own copy.
#[test]
fn c1dup_after_another_program_changed_the_other_copy_a_change_keeps_its_copy() {
    every_change(Then::ChangeOther);
}

/// Files and their bytes, as read.
type Files = Vec<(PathBuf, Vec<u8>)>;

/// Saves the list, then puts back what a studio ended right after `sah::apply` answered leaves: the list as the save
/// wrote it before applying (with where data.saf ended), and its copies.
pub(super) fn save_then_kill_at_apply(o: &Opened) {
    let kept: Rc<RefCell<Files>> = Rc::default();
    let into = Rc::clone(&kept);
    // The client is let go while the save applies: its place's folder is found first.
    let place = work(&o.state, o.id);
    AFTER_APPLY.with(|h| {
        *h.borrow_mut() = Some(Box::new(move |_, _| {
            let mut files = vec![place.join("changes.json")];
            let copies = std::fs::read_dir(place.join("changes")).unwrap();
            let copies = copies.map(|e| e.unwrap().path());
            files.extend(copies.filter(|p| p.extension().is_some_and(|x| x == "copy")));
            *into.borrow_mut() = (files.into_iter())
                .map(|p| {
                    let b = std::fs::read(&p).unwrap();
                    (p, b)
                })
                .collect();
            false
        }));
    });
    let out = save(&o.state, o.id, &o.seen(), AT).unwrap();
    AFTER_APPLY.with(|h| *h.borrow_mut() = None);
    assert!(out.saved, "{}", out.message);
    put_back(&kept.borrow());
}

/// The earlier copy replaced and renamed, then a kill right after the save took effect: the renamed file holds
/// bytes the save appended, so both changes went, and a second save writes nothing.
#[test]
fn c1dup_a_copy_replaced_and_renamed_then_a_kill_went_whole() {
    let o = Opened::new(false);
    Act::Replace.make(&o, COPIES[0]);
    Act::Rename.make(&o, COPIES[0]);
    save_then_kill_at_apply(&o);
    let saved = Pair {
        b: vec![b"LIVE".to_vec()],
        c: Some(b"REPL".to_vec()),
    };
    assert_eq!(pair(&o.sah), saved);
    let found = view(&o.state, o.id).unwrap();
    assert!(found.rows.is_empty(), "{:?}", found.rows);
    let again = save(&o.state, o.id, &found.index_sha256, AT2).err();
    assert!(
        again
            .expect("nothing to save")
            .message
            .contains("There are no changes to save")
    );
    assert_eq!(pair(&o.sah), saved);
}
