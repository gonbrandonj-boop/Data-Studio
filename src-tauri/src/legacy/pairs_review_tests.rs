//! Review changes into the server's own file: the picked value goes into both files and the other stays unsaved; the
//! server's file alone; a review of the file as it was writes nothing; a refused change list puts the server's file
//! back and keeps every edit; a row added is refused; a live-game PC refuses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;
use studio_formats::tables::session::{ChangeKind, RECORD_SAVING, journal_read, journal_record};
use tauri::async_runtime::block_on;

use super::changes::Change;
use super::changes_tests::kept;
use super::pairs::FAIL_LIST;
use super::pairs_review::{beside, save};
use super::pairs_tests::{Fixture, QUEST_FILE, experience, experience_in, fixture, npc_quest};
use super::route::tests::entry;
use crate::commands::tables::{Only, changes, open_table, with_edit};

/// The client's NpcQuest.SData open as a table, with the experience of quest rows 1 and 0 typed anew.
fn edited(live: bool) -> (Fixture, u64, Vec<u8>) {
    let file = npc_quest(2, |_| ()).write();
    let f = fixture(file.clone(), file.clone(), live);
    let at = entry(&f.state, f.id, QUEST_FILE);
    let table = block_on(open_table(&f.state, f.id, at)).unwrap().table_id;
    for (row, text) in [(1, "12345"), (0, "777")] {
        with_edit(&f.state, table, |doc| {
            Ok(doc.session.set(&experience(row, 0), text)?)
        })
        .unwrap();
    }
    (f, table, file)
}

fn only(f: &Fixture, table: u64, paths: &[Vec<Step>]) -> Only {
    Only {
        seen: changes(&f.state, table, 0, 100).unwrap().revision,
        keep: paths
            .iter()
            .map(|p| (ChangeKind::Cell, p.clone()))
            .collect(),
    }
}

/// The table's unsaved changes, as "row now".
fn unsaved(f: &Fixture, table: u64) -> Vec<String> {
    let list = changes(&f.state, table, 0, 100).unwrap();
    (list.changes.iter())
        .map(|c| format!("{:?} {}", c.path[1], c.now))
        .collect()
}

#[test]
fn the_picked_value_goes_into_both_files_and_the_other_stays_unsaved() {
    let (f, table, file) = edited(false);
    let read = beside(&f.state, table).unwrap();
    assert_eq!(read.name, "NpcQuest.SData");
    assert!(read.refused.is_none());
    let was = experience_in(&file, 1, 0).to_string();
    let shown: Vec<_> = (read.values.iter())
        .map(|v| (v.path.clone(), v.server.clone(), v.same))
        .collect();
    assert!(
        shown.contains(&(experience(1, 0), was, false)),
        "the server's value as its file holds it: {shown:?}"
    );
    assert_eq!(read.values.len(), 2);

    let picked = only(&f, table, &[experience(1, 0)]);
    let saved = save(&f.state, table, &picked, true, &read.seen).unwrap();
    // The server's file in place, its old bytes kept; the client's one Replace; the other quest as it was on both.
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    assert_eq!(experience_in(&f.client_file(), 1, 0), 12345);
    for now in [f.server_file(), f.client_file()] {
        assert_eq!(experience_in(&now, 0, 0), experience_in(&file, 0, 0));
    }
    assert_eq!(std::fs::read(saved.kept.unwrap()).unwrap(), file);
    let list = kept(&f.state, f.id);
    assert!(
        matches!(&list.changes[..], [one] if matches!(&one.change, Change::Replace { path, .. } if path.ends_with(b"NpcQuest.SData")))
    );
    // The edit not picked is still the table's, unsaved, and it alone.
    assert!(saved.state.dirty);
    assert_eq!(unsaved(&f, table), ["Index(0) 777"]);

    // The server's file holds the picked value now, and the rest goes the same way.
    let read = beside(&f.state, table).unwrap();
    assert_eq!(read.values.len(), 1);
    let rest = only(&f, table, &[experience(0, 0)]);
    let saved = save(&f.state, table, &rest, true, &read.seen).unwrap();
    assert!(!saved.state.dirty);
    assert_eq!(experience_in(&f.server_file(), 0, 0), 777);
    assert_eq!(experience_in(&f.client_file(), 0, 0), 777);
    assert_eq!(experience_in(&f.client_file(), 1, 0), 12345);
    assert!(unsaved(&f, table).is_empty());
}

#[test]
fn the_servers_file_alone_leaves_the_client_and_the_edits() {
    let (f, table, file) = edited(false);
    let read = beside(&f.state, table).unwrap();
    let picked = only(&f, table, &[experience(1, 0)]);
    let saved = save(&f.state, table, &picked, false, &read.seen).unwrap();
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    assert_eq!(
        experience_in(&f.server_file(), 0, 0),
        experience_in(&file, 0, 0)
    );
    assert_eq!(f.client_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    assert!(saved.state.dirty);
    assert_eq!(unsaved(&f, table).len(), 2);
    // It says so the next time: the server's file has the new value already.
    let read = beside(&f.state, table).unwrap();
    let same: Vec<_> = read
        .values
        .iter()
        .filter(|v| v.same)
        .map(|v| v.path.clone())
        .collect();
    assert_eq!(same, [experience(1, 0)]);
}

#[test]
fn a_review_of_the_file_as_it_was_writes_nothing() {
    let (f, table, file) = edited(false);
    let read = beside(&f.state, table).unwrap();
    // The server's file changes elsewhere after the review read it.
    let other = npc_quest(2, |q| q.quests[0].results[0].fixed[14] ^= 1).write();
    std::fs::write(f.data.join("NpcQuest.SData"), &other).unwrap();
    let picked = only(&f, table, &[experience(1, 0)]);
    let e = save(&f.state, table, &picked, true, &read.seen).unwrap_err();
    assert_eq!(e.code, "conflict", "{}", e.message);
    assert_eq!(f.server_file(), other);
    assert_eq!(f.client_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    assert_eq!(unsaved(&f, table).len(), 2);
}

#[test]
fn a_refused_change_list_puts_the_server_back_and_keeps_every_edit() {
    let (f, table, file) = edited(false);
    let read = beside(&f.state, table).unwrap();
    let picked = only(&f, table, &[experience(1, 0)]);
    FAIL_LIST.with(|fail| fail.set(true));
    let refused = save(&f.state, table, &picked, true, &read.seen);
    FAIL_LIST.with(|fail| fail.set(false));
    let e = refused.unwrap_err();
    assert!(e.message.contains("put back"), "{}", e.message);
    assert_eq!(f.server_file(), file);
    assert_eq!(f.client_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    assert_eq!(unsaved(&f, table), ["Index(0) 777", "Index(1) 12345"]);
    // The same review saves once the list takes it.
    save(
        &f.state,
        table,
        &only(&f, table, &[experience(1, 0)]),
        true,
        &read.seen,
    )
    .unwrap();
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    assert_eq!(unsaved(&f, table), ["Index(0) 777"]);
}

#[test]
fn a_row_added_is_refused_for_the_servers_file() {
    let (f, table, file) = edited(false);
    let read = beside(&f.state, table).unwrap();
    let mut picked = only(&f, table, &[experience(1, 0)]);
    picked.keep.push((
        ChangeKind::Added,
        vec![Step::Field("quests".into()), Step::Index(2)],
    ));
    let e = save(&f.state, table, &picked, true, &read.seen).unwrap_err();
    assert!(e.message.contains("added or removed"), "{}", e.message);
    assert_eq!(f.server_file(), file);
    assert_eq!(unsaved(&f, table).len(), 2);
}

/// A row added that the review never named (it lists the first changes only): the two files no longer stand row by
/// row, so no value is written into the server's, with the client or alone.
#[test]
fn a_row_added_that_was_not_picked_refuses_the_servers_file_alone() {
    let (f, table, file) = edited(false);
    with_edit(&f.state, table, |doc| {
        Ok(doc
            .session
            .insert_row(&[Step::Field("quests".into())], None, None)?)
    })
    .unwrap();
    let read = beside(&f.state, table).unwrap();
    assert!(read.refused.is_some() && read.values.is_empty());
    let picked = only(&f, table, &[experience(1, 0)]);
    for client in [false, true] {
        let e = save(&f.state, table, &picked, client, &read.seen).unwrap_err();
        assert!(e.message.contains("added or removed"), "{}", e.message);
        assert_eq!(f.server_file(), file);
        assert_eq!(unsaved(&f, table).len(), 3);
    }
}

#[test]
fn a_live_game_pc_refuses_and_keeps_every_edit() {
    let (f, table, file) = edited(true);
    let read = beside(&f.state, table).unwrap();
    let picked = only(&f, table, &[experience(1, 0)]);
    let e = save(&f.state, table, &picked, true, &read.seen).unwrap_err();
    assert!(e.message.contains("live game"), "{}", e.message);
    assert_eq!(f.server_file(), file);
    assert_eq!(f.client_file(), file);
    assert!(kept(&f.state, f.id).changes.is_empty());
    assert_eq!(unsaved(&f, table).len(), 2);
}

#[test]
fn a_stop_after_the_picked_value_was_saved_brings_the_value_that_was_not_picked_back() {
    let (f, table, _) = edited(false);
    let read = beside(&f.state, table).unwrap();
    let picked = only(&f, table, &[experience(1, 0)]);
    save(&f.state, table, &picked, true, &read.seen).unwrap();
    assert_eq!(unsaved(&f, table), ["Index(0) 777"]);
    // The save said what it was about to write before it wrote it: its journal holds that, so that a stop between
    // the bytes and the Undo that gives the other value back would lose neither.
    let dir = crate::table_journal::Journals::dir(f.state.profile.as_ref().unwrap());
    let journals: Vec<_> = (std::fs::read_dir(dir).unwrap().flatten())
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|e| e == "wal"))
        .collect();
    assert_eq!(journals.len(), 1, "{journals:?}");
    let bytes = std::fs::read(&journals[0]).unwrap();
    let read_back = journal_read(&bytes).unwrap();
    let kinds: Vec<_> = (read_back.records.iter())
        .filter_map(|r| journal_record(r).map(|r| r.0))
        .collect();
    assert!(kinds.contains(&RECORD_SAVING), "{kinds:?}");

    // The studio stops there. Started again, the table is as its saved file: the picked value in it, the other not.
    let f = f.started_again();
    let at = entry(&f.state, f.id, QUEST_FILE);
    let table = block_on(open_table(&f.state, f.id, at)).unwrap().table_id;
    assert!(unsaved(&f, table).is_empty());
    assert_eq!(experience_in(&f.client_file(), 1, 0), 12345);
    // The journal is of the saved bytes, and holds the edit that was not picked: it comes back, unsaved, alone.
    let left = crate::table_journal::found(&f.state, table).unwrap();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].fits, "{left:?}");
    let back = crate::table_journal::recover(&f.state, table, &left[0].file).unwrap();
    assert_eq!(
        (back.stopped.clone(), back.taken_back),
        (None, false),
        "{back:?}"
    );
    assert_eq!(unsaved(&f, table), ["Index(0) 777"]);
    assert_eq!(experience_in(&f.client_file(), 1, 0), 12345);
}
