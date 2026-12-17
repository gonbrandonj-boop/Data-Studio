//! A save refused because a file changed elsewhere keeps every edit, "Set
//! both" ones too, listed by row and column; they are applied to the files as they are now (only where their row is
//! still that row) or dropped. A paired save's client change is marked paired in the change list; its Undo asks
//! first, then takes back both files (the server's kept bytes put back, only over the bytes this save wrote) or the
//! client's only. An edit that makes a row another row on one side is refused at the save.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::npc_quest::NpcQuestFile;
use studio_formats::tables::Step;

use super::changes;
use super::changes_tests::kept;
use super::pairs::{self, PairKind, Side};
use super::pairs_tests::{Fixture, QUEST_FILE, experience, experience_in, fixture, npc_quest};
use super::pairs_undo::PairedUndo;
use super::route::tests::entry;

fn field(s: &str) -> Step {
    Step::Field(s.to_owned())
}

/// The text of quest row `q`'s name in an Episode 6 NpcQuest.SData.
fn quest_name(file: &[u8], q: usize) -> Vec<u8> {
    NpcQuestFile::parse(file).unwrap().quests[q].texts[0].clone()
}

/// Another editor's change of the client's file: `file` replaces it in the change list, as Replace… does.
fn replace_client(f: &Fixture, file: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("NpcQuest.SData");
    std::fs::write(&path, file).unwrap();
    let seen = changes::view(&f.state, f.id).unwrap().index_sha256;
    let at = entry(&f.state, f.id, QUEST_FILE);
    super::import::replace(&f.state, f.id, &seen, at, &path).unwrap();
}

/// A pair of three quests with two edits, one typed into both sides and one into the client's, whose save was
/// refused because another program changed the server's file to `other` meanwhile.
fn refused(other: &[u8]) -> (Fixture, u64, Vec<u8>) {
    let file = npc_quest(3, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, Side::Both, &experience(0, 0), "42").unwrap();
    pairs::set(pair, Side::Client, &experience(2, 1), "7").unwrap();
    std::fs::write(f.data.join("NpcQuest.SData"), other).unwrap();
    let e = pairs::save(&f.state, pair).unwrap_err();
    assert!(e.message.contains("changed on disk"), "{e:?}");
    (f, pair, file)
}

#[test]
fn a_save_refused_for_a_file_changed_elsewhere_keeps_every_edit_listed() {
    let other = npc_quest(3, |q| q.quests[1].texts[0] = b"Changed".to_vec()).write();
    let (f, pair, file) = refused(&other);
    assert_eq!(f.server_file(), other);
    assert_eq!(f.client_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    // The tab finds them again: listed by row and column, the "Set both" one too, with the refusal's words.
    let opened = pairs::open(&f.state, f.id, PairKind::NpcQuest).unwrap();
    assert_eq!(opened.pair, pair, "the same pair, with its edits");
    let state = opened.state;
    assert!(
        state.stale.as_deref().unwrap().contains("changed on disk"),
        "{state:?}"
    );
    assert!(state.dirty);
    let listed: Vec<_> = (state.edits.iter())
        .map(|e| {
            (
                e.side,
                e.list.clone(),
                e.row,
                e.column.as_str(),
                e.value.as_str(),
            )
        })
        .collect();
    let results = |q: usize| vec![field("quests"), Step::Index(q), field("results")];
    assert_eq!(
        listed,
        [
            (Side::Both, results(0), Some(0), "experience", "42"),
            (Side::Client, results(2), Some(1), "experience", "7"),
        ]
    );
    assert_eq!(state.edits[0].at, "quests 0 › results 0 › experience");
    // Saving again is refused again; nothing is dropped.
    assert!(pairs::save(&f.state, pair).is_err());
    assert_eq!(pairs::renew(&f.state, pair, true).unwrap().edits.len(), 2);
    pairs::close(pair);
}

#[test]
fn the_edits_applied_to_the_files_as_they_are_now_save_into_both() {
    let other = npc_quest(3, |q| q.quests[1].texts[0] = b"Changed".to_vec()).write();
    let (f, pair, file) = refused(&other);
    let state = pairs::renew(&f.state, pair, true).unwrap();
    assert_eq!(
        (state.stale.as_deref(), state.edits.len(), state.left.len()),
        (None, 2, 0),
        "{state:?}"
    );
    assert!(state.dirty);
    pairs::save(&f.state, pair).unwrap();
    let (server, client) = (f.server_file(), f.client_file());
    assert_eq!(experience_in(&server, 0, 0), 42);
    assert_eq!(
        quest_name(&server, 1),
        b"Changed",
        "the other program's change stays"
    );
    assert_eq!(experience_in(&client, 0, 0), 42);
    assert_eq!(experience_in(&client, 2, 1), 7);
    assert_eq!(experience_in(&server, 2, 1), experience_in(&file, 2, 1));
    let state = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .state;
    assert!(state.edits.is_empty() && state.stale.is_none() && !state.dirty);
    pairs::close(pair);
}

#[test]
fn dropping_the_edits_reads_both_files_again() {
    let other = npc_quest(3, |q| q.quests[1].texts[0] = b"Changed".to_vec()).write();
    let (f, pair, file) = refused(&other);
    let state = pairs::renew(&f.state, pair, false).unwrap();
    assert!(
        state.edits.is_empty() && state.stale.is_none() && !state.dirty,
        "{state:?}"
    );
    assert_eq!(state.all, 1, "the server's changed name: {state:?}");
    let saved = pairs::save(&f.state, pair).unwrap();
    assert!(
        saved.message.contains("nothing was saved"),
        "{}",
        saved.message
    );
    assert_eq!((f.server_file(), f.client_file()), (other, file));
    pairs::close(pair);
}

/// Both files changed elsewhere so that quest row 1 is another quest: the edit in it is named and not applied; the
/// one in row 0 is.
#[test]
fn an_edit_whose_row_is_another_row_now_is_named_and_not_applied() {
    let file = npc_quest(3, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, Side::Both, &experience(0, 0), "42").unwrap();
    pairs::set(pair, Side::Both, &experience(1, 0), "43").unwrap();
    let other = npc_quest(3, |q| q.quests[1].id = 9).write();
    std::fs::write(f.data.join("NpcQuest.SData"), &other).unwrap();
    replace_client(&f, &other);
    assert!(pairs::save(&f.state, pair).is_err());
    let state = pairs::renew(&f.state, pair, true).unwrap();
    assert_eq!(state.edits.len(), 1, "{state:?}");
    assert_eq!(state.left.len(), 1, "{state:?}");
    assert!(
        state.left[0].contains("quests 1 › results 0 › experience") && state.left[0].contains("43"),
        "{:?}",
        state.left
    );
    pairs::save(&f.state, pair).unwrap();
    let (server, client) = (f.server_file(), f.client_file());
    assert_eq!(experience_in(&server, 0, 0), 42);
    assert_eq!(experience_in(&client, 0, 0), 42);
    assert_eq!(experience_in(&server, 1, 0), experience_in(&other, 1, 0));
    assert_eq!(experience_in(&client, 1, 0), experience_in(&other, 1, 0));
    pairs::close(pair);
}

/// One edit typed into both sides of two quests' pair, saved.
fn saved_once(value: &str) -> (Fixture, u64, Vec<u8>, pairs::PairSaved) {
    let file = npc_quest(2, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, Side::Both, &experience(0, 0), value).unwrap();
    let saved = pairs::save(&f.state, pair).unwrap();
    (f, pair, file, saved)
}

#[test]
fn the_undo_of_a_paired_save_asks_first_then_takes_back_both() {
    let (f, pair, file, _) = saved_once("42");
    let change = changes::view(&f.state, f.id).unwrap().rows[0].id;
    let asked = changes::undo(&f.state, f.id, change).unwrap_err();
    assert!(
        asked.message.contains("both files or the client's only"),
        "{asked:?}"
    );
    assert_eq!(kept(&f.state, f.id).changes.len(), 1);
    assert_eq!(experience_in(&f.server_file(), 0, 0), 42);
    let back = changes::undo_as(&f.state, f.id, change, Some(PairedUndo::Both)).unwrap();
    assert!(back.rows.is_empty());
    assert_eq!(f.server_file(), file);
    assert_eq!(f.client_file(), file);
    assert!(back.note.unwrap().contains("NpcQuest.SData"));
    pairs::close(pair);
}

#[test]
fn undo_both_is_refused_over_a_server_file_changed_since_and_the_client_only_is_not() {
    let (f, pair, file, _) = saved_once("42");
    let change = changes::view(&f.state, f.id).unwrap().rows[0].id;
    let other = npc_quest(2, |q| q.quests[0].texts[0] = b"Other".to_vec()).write();
    std::fs::write(f.data.join("NpcQuest.SData"), &other).unwrap();
    let e = changes::undo_as(&f.state, f.id, change, Some(PairedUndo::Both)).unwrap_err();
    assert!(e.message.contains("changed since"), "{e:?}");
    assert_eq!(kept(&f.state, f.id).changes.len(), 1);
    assert_eq!(f.server_file(), other);
    let back = changes::undo_as(&f.state, f.id, change, Some(PairedUndo::Client)).unwrap();
    assert!(back.rows.is_empty());
    assert_eq!(f.server_file(), other);
    assert_eq!(f.client_file(), file);
    assert!(back.note.unwrap().contains("stays"));
    pairs::close(pair);
}

#[test]
fn an_edit_that_makes_a_row_another_row_on_one_side_is_refused_at_the_save() {
    let file = npc_quest(3, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), false);
    let pair = pairs::open(&f.state, f.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    let id = [field("quests"), Step::Index(1), field("id")];
    pairs::set(pair, Side::Server, &id, "9").unwrap();
    let e = pairs::save(&f.state, pair).unwrap_err();
    assert!(e.message.contains("not paired"), "{e:?}");
    assert_eq!((f.server_file(), f.client_file()), (file.clone(), file));
    assert!(kept(&f.state, f.id).changes.is_empty());
    pairs::close(pair);
}
