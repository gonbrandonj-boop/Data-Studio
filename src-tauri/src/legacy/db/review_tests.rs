//! A review's plan (review.rs): it writes nothing; another selection is another plan; anything changed between the
//! plan and its save refuses with nothing sent; a save goes where the plan says and nowhere else, leaves what was
//! not picked unsaved, is read again at every destination and leaves its record in the client's place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;
use studio_formats::tables::session::ChangeKind;
use tauri::async_runtime::block_on;

use super::Txn;
use super::fake_db::{Fixture, ep5_items_of, fixture, fixture_of, items, one, pick};
use super::review::{Asked, DbAsked, Destination, FileAsked, ReviewPlan, apply, build, verify};
use super::rows::RowAdd;
use crate::commands::tables::{AFTER_STAGE, changes, close_table, open_table, with_edit};
use crate::legacy::changes as lists;
use crate::legacy::pairs_review::beside;
use crate::legacy::pairs_tests::{self, QUEST_FILE, experience, experience_in, npc_quest};
use crate::legacy::route::tests::entry;
use crate::legacy::server_tests::put;
use crate::legacy::setup::choose_server;
use crate::state::AppState;

fn level(row: usize) -> (ChangeKind, Vec<Step>) {
    let path = vec![
        Step::Field("items".into()),
        Step::Index(row),
        Step::Field("required_level".into()),
    ];
    (ChangeKind::Cell, path)
}

fn seen(state: &AppState, table: u64) -> u64 {
    changes(state, table, 0, 100).unwrap().revision
}

/// The table's unsaved changes, as "row now".
fn unsaved(state: &AppState, table: u64) -> Vec<String> {
    let list = changes(state, table, 0, 100).unwrap();
    (list.changes.iter())
        .map(|c| format!("{:?} {}", c.path[1], c.now))
        .collect()
}

/// Item 1001's level to the client and the database; item 1002's is edited too and not picked.
fn both(f: &Fixture) -> Asked {
    Asked {
        seen: seen(&f.state, f.table),
        client: vec![level(0)],
        file: None,
        database: Some(DbAsked {
            index: 0,
            picks: vec![pick(f, "1001", "Reqlevel")],
            extra: Vec::new(),
            adds: Vec::new(),
        }),
    }
}

fn edited() -> Fixture {
    let f = fixture();
    f.set(0, "required_level", "70");
    f.set(1, "required_level", "40");
    f.writing(true);
    f
}

#[test]
fn a_plan_writes_nothing_and_another_selection_is_another_plan() {
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    assert_eq!(plan.id.len(), 64);
    assert_eq!(
        (plan.changes.len(), plan.left, plan.revision),
        (1, 1, asked.seen)
    );
    let change = &plan.changes[0];
    assert_eq!((change.was.as_str(), change.now.as_str()), ("11", "70"));
    assert!(change.client && !change.file && change.server.is_none());
    match &plan.destinations[..] {
        [
            Destination::Client {
                changes: 1,
                start_again,
                ..
            },
            Destination::Database {
                statements,
                rows: 1,
                writing: true,
                start_again: db_again,
                ..
            },
        ] => {
            assert_eq!(statements.len(), 1, "{statements:?}");
            // What must start again is said for each place, and "not known" where nothing has shown it.
            assert!(start_again.contains("game client") && db_again.contains("Not known"));
        }
        other => panic!("{other:?}"),
    }
    // Reading only: no statement that writes, no transaction, no change list, no record.
    assert!(f.writes().1.is_empty(), "{:?}", f.writes().1);
    assert!(f.list().changes.is_empty());
    assert!(!f.work().join("reviews").exists());
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));

    // The same selection is the same plan; another one is another.
    assert_eq!(build(&f.state, f.table, &asked).unwrap().id, plan.id);
    let mut other = both(&f);
    other.client = vec![level(1)];
    assert_ne!(build(&f.state, f.table, &other).unwrap().id, plan.id);
    let mut client_only = both(&f);
    client_only.database = None;
    assert_ne!(build(&f.state, f.table, &client_only).unwrap().id, plan.id);
    // Nothing picked for any place is no plan.
    let none = Asked {
        seen: asked.seen,
        ..Asked::default()
    };
    assert!(build(&f.state, f.table, &none).is_err());
}

#[test]
fn anything_changed_between_the_plan_and_its_save_refuses_and_sends_nothing() {
    let _one = one();
    let nothing_sent = |f: &Fixture| {
        assert!(f.writes().1.is_empty(), "{:?}", f.writes().1);
        assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));
    };
    // The table: an edit after the plan. With the old "seen", and with the new one and the old id.
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    f.set(1, "required_level", "50");
    let why = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert_eq!(why.code, "conflict");
    assert!(
        why.message.ends_with("Nothing was sent."),
        "{}",
        why.message
    );
    let why = apply(&f.state, f.table, &both(&f), &plan.id).unwrap_err();
    assert!(
        why.message.ends_with("Nothing was sent."),
        "{}",
        why.message
    );
    nothing_sent(&f);
    assert!(f.list().changes.is_empty());

    // The client's change list: another change in it since the plan.
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let mut list = f.list();
    list.next += 7;
    lists::write(&f.work(), &list).unwrap();
    let why = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert_eq!(why.code, "conflict", "{}", why.message);
    nothing_sent(&f);
    assert_eq!(
        unsaved(&f.state, f.table).len(),
        2,
        "both edits still typed"
    );

    // The database: the value changed there behind the plan.
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    {
        let mut db = f.db.lock().unwrap();
        let at = db.table("Items").at("Reqlevel");
        db.tables[0].rows[0][at] = Some("55".to_owned());
    }
    let why = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert!(why.message.contains("Nothing was sent"), "{}", why.message);
    assert!(f.writes().1.is_empty());
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("55"));
    assert!(f.list().changes.is_empty());
    assert_eq!(unsaved(&f.state, f.table).len(), 2);
}

#[test]
fn a_plans_save_goes_where_it_says_is_read_again_and_leaves_its_record() {
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert_eq!(done.plan, plan);
    assert_eq!(
        done.database.as_ref().map(|d| (d.rows, d.staged)),
        Some((1, true))
    );
    assert!(done.staged.is_none() && done.file.is_none());
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Commit]);
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("70"));
    assert_eq!(f.db_value("1002", "Reqlevel").as_deref(), Some("30"));
    assert_eq!(f.list().changes.len(), 1, "the client's file, once");
    // What was not picked is still the table's, unsaved, and it alone.
    assert!(done.state.as_ref().is_some_and(|s| s.dirty) && done.notes.is_empty());
    assert_eq!(unsaved(&f.state, f.table), ["Index(1) 40"]);

    // Both places were read again, and both hold it.
    let said: Vec<_> = (done.checks.iter())
        .map(|c| (c.destination.as_str(), c.ok))
        .collect();
    assert_eq!(
        said,
        [("client", true), ("database", true)],
        "{:?}",
        done.checks
    );
    // The record: in the client's place, never in the client's folder, and it names the plan.
    let record = done.record.expect("a record is kept");
    assert!(record.starts_with(f.work().join("reviews")) && !record.starts_with(&f.client));
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
    assert_eq!(kept["plan"]["id"], plan.id.as_str());
    assert_eq!(kept["checks"].as_array().map(Vec::len), Some(2));

    // The same plan is not saved twice: the table is another by now.
    let again = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert!(
        again.message.ends_with("Nothing was sent."),
        "{}",
        again.message
    );
    assert_eq!(f.writes().1, [Txn::Begin, Txn::Commit]);

    // A value changed in the database afterwards: reading again says so, and names it.
    {
        let mut db = f.db.lock().unwrap();
        let at = db.table("Items").at("Reqlevel");
        db.tables[0].rows[0][at] = Some("55".to_owned());
    }
    let checks = verify(&f.state, f.table, &plan);
    assert!(checks[0].ok, "{:?}", checks[0]);
    assert!(
        !checks[1].ok && checks[1].wrong[0].contains("55"),
        "{:?}",
        checks[1]
    );
    // A plan that says nothing of what was sent is a check that did not pass, never one that read nothing and passed.
    let mut silent = plan.clone();
    if let Destination::Database { picks, .. } = &mut silent.destinations[1] {
        picks.clear();
    }
    let checks = verify(&f.state, f.table, &silent);
    assert!(
        !checks[1].ok && checks[1].how.contains("could not be read again"),
        "{:?}",
        checks[1]
    );
}

/// The database is read for the value the save wrote, by the row's key: a row that is gone, a NULL and another value
/// are each named, and none of them passes because the client moved on or because the column was spelled otherwise.
#[test]
fn the_database_is_read_for_what_was_sent_and_a_row_gone_or_a_null_never_passes() {
    let _one = one();
    let f = edited();
    let mut asked = both(&f);
    asked.database.as_mut().unwrap().picks[0].column = "reqlevel".into();
    let plan = build(&f.state, f.table, &asked).unwrap();
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert!(done.checks.iter().all(|c| c.ok), "{:?}", done.checks);
    let database = |f: &Fixture| verify(&f.state, f.table, &plan).remove(1);

    // The client goes on to 75: the database still holds the 70 that was sent, and that is what is asked.
    f.set(0, "required_level", "75");
    assert!(database(&f).ok, "{:?}", database(&f));
    // The database follows the client to 75: it holds no 70 any more, whatever the client says now.
    let put = |f: &Fixture, value: Option<&str>| {
        let mut db = f.db.lock().unwrap();
        let at = db.table("Items").at("Reqlevel");
        db.tables[0].rows[0][at] = value.map(str::to_owned);
    };
    put(&f, Some("75"));
    let check = database(&f);
    assert!(
        !check.ok && check.wrong[0].contains("holds 75, not 70"),
        "{check:?}"
    );
    put(&f, None);
    let check = database(&f);
    assert!(
        !check.ok && check.wrong[0].contains("holds NULL, not 70"),
        "{check:?}"
    );
    // The row is gone from the database.
    f.db.lock().unwrap().tables[0].rows.remove(0);
    let check = database(&f);
    assert!(
        !check.ok && check.wrong[0].contains("has no row 1001"),
        "{check:?}"
    );
}

/// Two servers hold a database of one name and the same rows: a plan is of one of them, says which, and its id is
/// not taken for the other.
#[test]
fn a_plan_is_of_one_server_and_is_not_taken_for_another_that_holds_the_same() {
    let _one = one();
    let f = edited();
    let (second, other_db) = f.also("other-server");
    assert_ne!(second, 0);
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let mut there = asked.clone();
    there.database.as_mut().unwrap().index = second;
    let other = build(&f.state, f.table, &there).unwrap();
    assert_ne!(other.id, plan.id);
    let server = |p: &super::review::ReviewPlan| match &p.destinations[1] {
        Destination::Database { server, index, .. } => (server.clone(), *index),
        d => panic!("{d:?}"),
    };
    assert_ne!(server(&plan).0, server(&other).0);
    assert!(server(&other).0.contains("other-server") && server(&other).1 == second);

    f.also_writing(second);
    let why = apply(&f.state, f.table, &there, &plan.id).unwrap_err();
    assert!(
        why.message.ends_with("Nothing was sent."),
        "{}",
        why.message
    );
    assert!(f.writes().1.is_empty() && other_db.lock().unwrap().steps.is_empty());
    assert!(f.list().changes.is_empty());
    // Writing was switched on there since its plan was made: that plan is no longer the one that would be saved.
    let stale = apply(&f.state, f.table, &there, &other.id).unwrap_err();
    assert!(
        stale.message.ends_with("Nothing was sent."),
        "{}",
        stale.message
    );
    // Its own plan goes to it, and to it alone.
    let other = build(&f.state, f.table, &there).unwrap();
    apply(&f.state, f.table, &there, &other.id).unwrap();
    assert!(f.writes().1.is_empty());
    assert_eq!(other_db.lock().unwrap().steps, [Txn::Begin, Txn::Commit]);
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));
}

/// What is asked is checked before anything is read: a change named twice could put one into a place the plan says
/// it does not go to.
#[test]
fn a_change_named_twice_or_two_servers_at_once_is_no_plan() {
    let _one = one();
    let f = edited();
    let seen = seen(&f.state, f.table);
    let file = |keep: Vec<_>| {
        Some(FileAsked {
            keep,
            seen: String::new(),
        })
    };
    let refused = [
        Asked {
            seen,
            client: vec![level(0), level(0)],
            ..Asked::default()
        },
        Asked {
            seen,
            client: vec![level(0), level(0)],
            file: file(vec![level(0), level(1)]),
            database: None,
        },
        Asked {
            seen,
            client: vec![level(0), level(1)],
            file: file(vec![level(0), level(0)]),
            database: None,
        },
        Asked {
            seen,
            client: vec![level(0)],
            file: file(vec![level(0), level(1)]),
            database: None,
        },
        Asked {
            seen,
            client: Vec::new(),
            file: file(Vec::new()),
            database: None,
        },
        Asked {
            file: file(vec![level(0)]),
            ..both(&f)
        },
        {
            let mut twice = both(&f);
            let again = twice.database.as_ref().unwrap().picks[0].clone();
            twice.database.as_mut().unwrap().picks.push(again);
            twice
        },
    ];
    for asked in refused {
        let why = build(&f.state, f.table, &asked).unwrap_err();
        assert!(
            why.message.ends_with("Nothing was sent."),
            "{asked:?}: {}",
            why.message
        );
    }
    // A place past every row is said in words, and nothing breaks.
    let far = Asked {
        seen,
        client: vec![level(usize::MAX)],
        ..Asked::default()
    };
    assert_eq!(build(&f.state, f.table, &far).unwrap_err().code, "conflict");
    assert!(f.writes().1.is_empty() && f.list().changes.is_empty());
}

/// The table is edited while its picked changes are staged, before the database is sent anything: the save stops
/// there, says so, and the client's change list is as it was. No place holds half of the save.
#[test]
fn a_table_edited_while_the_client_was_staged_sends_the_database_nothing_and_puts_the_client_back()
{
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let path = level(1).1;
    AFTER_STAGE.with(|a| {
        *a.borrow_mut() = Some(Box::new(move |state, table| {
            with_edit(state, table, |doc| Ok(doc.session.set(&path, "41")?)).unwrap();
        }));
    });
    let why = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert!(
        why.message.contains("Nothing was sent to the database"),
        "{}",
        why.message
    );
    assert!(
        why.message.contains("put back as it was"),
        "{}",
        why.message
    );
    assert!(f.writes().1.is_empty(), "{:?}", f.writes().1);
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));
    assert!(f.list().changes.is_empty(), "the stage was taken back");
    assert!(f.dirty());
    assert!(
        !f.work().join("reviews").exists(),
        "nothing was saved, so nothing is recorded"
    );
}

/// The table is closed while the client's file is staged: the save was made, so the answer says so, with its checks
/// and its record, instead of an error that would read as "nothing happened".
#[test]
fn a_table_closed_during_the_save_still_gets_the_saves_answer_and_its_record() {
    let _one = one();
    let f = edited();
    let asked = Asked {
        seen: seen(&f.state, f.table),
        client: vec![level(0)],
        ..Asked::default()
    };
    let plan = build(&f.state, f.table, &asked).unwrap();
    AFTER_STAGE.with(|a| {
        *a.borrow_mut() = Some(Box::new(|state, table| {
            close_table(state, table, false).unwrap()
        }));
    });
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert_eq!(f.list().changes.len(), 1, "the stage was made");
    assert!(done.staged.is_some() && done.state.is_none());
    assert_eq!(done.notes.len(), 1, "{:?}", done.notes);
    assert!(
        done.notes[0].contains("are in the client's change list"),
        "{}",
        done.notes[0]
    );
    // Nothing could be read again through a table that is closed: the check says so, and does not pass.
    assert!(!done.checks[0].ok && done.checks[0].how.contains("could not be read again"));
    let record = done.record.expect("the record is kept without the table");
    let kept: serde_json::Value = serde_json::from_slice(&std::fs::read(record).unwrap()).unwrap();
    assert_eq!(kept["outcome"]["kind"], "saved");
    assert_eq!(kept["notes"].as_array().map(Vec::len), Some(1));
}

/// A commit whose answer was lost is the one error after a write: it stays an error nobody calls saved, and its
/// record says the outcome is unknown. A record that cannot be written never undoes a save.
#[test]
fn an_unknown_outcome_is_recorded_as_unknown_and_a_record_that_cannot_be_kept_fails_no_save() {
    let _one = one();
    let f = edited();
    f.db.lock().unwrap().drop_at_commit = true;
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let lost = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert_eq!(lost.code, "unconfirmed", "{}", lost.message);
    let records: Vec<_> = (std::fs::read_dir(f.work().join("reviews")).unwrap())
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(records.len(), 1);
    let kept: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&records[0]).unwrap()).unwrap();
    assert_eq!(kept["outcome"]["kind"], "unknown");
    assert_eq!(kept["plan"]["id"], plan.id.as_str());
    assert_eq!(
        f.writes().1,
        [Txn::Begin, Txn::Commit],
        "sent once, never again"
    );

    // The records' folder is a file: the save stands, and the answer says the record was not kept.
    let f = edited();
    std::fs::write(f.work().join("reviews"), b"in the way").unwrap();
    let asked = Asked {
        seen: seen(&f.state, f.table),
        client: vec![level(0)],
        ..Asked::default()
    };
    let plan = build(&f.state, f.table, &asked).unwrap();
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert!(done.record.is_none() && done.record_problem.is_some());
    assert_eq!(f.list().changes.len(), 1);
    assert!(done.checks[0].ok, "{:?}", done.checks[0]);
}

/// The client's file is read for the plan's own values at their places: a value that is not there is named, and
/// rows added or removed since are said to make the places unknown instead of passing.
#[test]
fn the_clients_file_is_read_for_the_plans_values_and_moved_rows_never_pass() {
    let _one = one();
    let f = edited();
    let asked = Asked {
        seen: seen(&f.state, f.table),
        client: vec![level(0)],
        ..Asked::default()
    };
    let plan = build(&f.state, f.table, &asked).unwrap();
    apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert!(verify(&f.state, f.table, &plan)[0].ok);
    // A plan that says another value was saved: the file does not hold it.
    let mut other = plan.clone();
    other.changes[0].now = "71".into();
    let check = verify(&f.state, f.table, &other).remove(0);
    assert!(
        !check.ok && check.wrong[0].contains("holds 70, not 71"),
        "{check:?}"
    );
    // A row removed in the table since: its rows are not the file's.
    with_edit(&f.state, f.table, |doc| {
        Ok(doc
            .session
            .remove_rows(&[Step::Field("items".into())], &[1])?)
    })
    .unwrap();
    let check = verify(&f.state, f.table, &plan).remove(0);
    assert!(
        !check.ok && check.how.contains("rows were added or removed"),
        "{check:?}"
    );
}

/// The database alone: the client's file is left, every edit stays unsaved, and a row the save adds is read again
/// by its key.
#[test]
fn the_database_alone_leaves_the_client_and_a_row_added_is_read_again() {
    let _one = one();
    let names: [&[u8]; 4] = [b"Sword", b"Axe", b"Bow", b"Staff"];
    let f = fixture_of(
        "Item",
        "Item.SData",
        ep5_items_of(&names),
        "items",
        vec![items()],
    );
    f.set(0, "required_level", "70");
    f.writing(true);
    let asked = Asked {
        seen: seen(&f.state, f.table),
        client: Vec::new(),
        file: None,
        database: Some(DbAsked {
            index: 0,
            picks: vec![pick(&f, "1001", "Reqlevel")],
            extra: Vec::new(),
            adds: vec![RowAdd {
                key: "1004".into(),
                like: Some("1003".into()),
            }],
        }),
    };
    let plan = build(&f.state, f.table, &asked).unwrap();
    match &plan.destinations[..] {
        [
            Destination::Database {
                rows: 2,
                added: 1,
                picks,
                ..
            },
        ] => assert_eq!(picks.len(), 1),
        other => panic!("{other:?}"),
    }
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert_eq!(
        done.database.as_ref().map(|d| (d.rows, d.staged)),
        Some((2, false))
    );
    assert!(f.list().changes.is_empty(), "the client's file is left");
    assert_eq!(unsaved(&f.state, f.table), ["Index(0) 70"]);
    assert!(
        done.checks.len() == 1 && done.checks[0].ok,
        "{:?}",
        done.checks
    );
    // The added row taken away again behind the save: reading again names it.
    f.db.lock().unwrap().tables[0]
        .rows
        .retain(|r| r[1].as_deref() != Some("1004"));
    let check = verify(&f.state, f.table, &plan).remove(0);
    assert!(
        !check.ok && check.wrong.iter().any(|w| w.contains("has no row 1004")),
        "{check:?}"
    );
}

#[test]
fn the_client_alone_is_one_place_and_one_save() {
    let _one = one();
    let f = edited();
    let asked = Asked {
        seen: seen(&f.state, f.table),
        client: vec![level(0)],
        ..Asked::default()
    };
    let plan = build(&f.state, f.table, &asked).unwrap();
    assert!(matches!(
        &plan.destinations[..],
        [Destination::Client { changes: 1, .. }]
    ));
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert!(done.staged.is_some() && done.database.is_none() && done.file.is_none());
    assert!(
        f.writes().1.is_empty(),
        "the database was not asked to write"
    );
    assert_eq!(f.db_value("1001", "Reqlevel").as_deref(), Some("11"));
    assert_eq!(f.list().changes.len(), 1);
    assert_eq!(unsaved(&f.state, f.table), ["Index(1) 40"]);
    assert_eq!(done.checks.len(), 1);
    assert!(done.checks[0].ok, "{:?}", done.checks[0]);
}

#[test]
fn the_servers_own_file_is_planned_with_its_three_values_saved_and_read_again() {
    let file = npc_quest(2, |_| ()).write();
    let f = pairs_tests::fixture(file.clone(), file.clone(), false);
    let at = entry(&f.state, f.id, QUEST_FILE);
    let table = block_on(open_table(&f.state, f.id, at)).unwrap().table_id;
    for (row, text) in [(1, "12345"), (0, "777")] {
        crate::commands::tables::with_edit(&f.state, table, |doc| {
            Ok(doc.session.set(&experience(row, 0), text)?)
        })
        .unwrap();
    }
    let read = beside(&f.state, table).unwrap();
    let picked = vec![(ChangeKind::Cell, experience(1, 0))];
    let asked = Asked {
        seen: seen(&f.state, table),
        client: picked.clone(),
        file: Some(FileAsked {
            keep: picked.clone(),
            seen: read.seen.clone(),
        }),
        database: None,
    };
    let plan = build(&f.state, table, &asked).unwrap();
    let was = experience_in(&file, 1, 0).to_string();
    let change = &plan.changes[0];
    // The three values of a conflict: what the table had, what it has, what the server's file holds now.
    assert_eq!(
        (
            change.was.clone(),
            change.now.as_str(),
            change.server.clone()
        ),
        (was.clone(), "12345", Some(was))
    );
    assert!(matches!(
        &plan.destinations[..],
        [
            Destination::Client { .. },
            Destination::File { changes: 1, .. }
        ]
    ));
    assert_eq!(f.server_file(), file, "a plan writes nothing");

    // Other changes for the client than for the server's file: refused, not half done.
    let mut apart = asked.clone();
    apart.client = vec![(ChangeKind::Cell, experience(0, 0))];
    assert!(build(&f.state, table, &apart).is_err());

    // The server's file changed behind the plan: refused, and the file is as it was put.
    let other = npc_quest(2, |q| q.quests[0].results[0].fixed[14] ^= 1).write();
    put(&f.data, "NpcQuest.SData", &other);
    let why = apply(&f.state, table, &asked, &plan.id).unwrap_err();
    assert!(
        why.message.ends_with("Nothing was sent."),
        "{}",
        why.message
    );
    assert_eq!(f.server_file(), other);
    put(&f.data, "NpcQuest.SData", &file);

    let done = apply(&f.state, table, &asked, &plan.id).unwrap();
    assert!(done.file.is_some() && done.staged.is_none() && done.database.is_none());
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    assert_eq!(experience_in(&f.client_file(), 1, 0), 12345);
    assert_eq!(
        experience_in(&f.server_file(), 0, 0),
        experience_in(&file, 0, 0)
    );
    assert_eq!(unsaved(&f.state, table), ["Index(0) 777"]);
    let said: Vec<_> = (done.checks.iter())
        .map(|c| (c.destination.as_str(), c.ok))
        .collect();
    assert_eq!(
        said,
        [("client", true), ("file", true)],
        "{:?}",
        done.checks
    );

    // The server's file put back to what it was, behind the save: reading again says which value is not there.
    put(&f.data, "NpcQuest.SData", &file);
    let checks = verify(&f.state, table, &plan);
    assert!(
        !checks[1].ok && checks[1].wrong[0].contains("12345"),
        "{:?}",
        checks[1]
    );
}

/// After a save was stopped and put back while the table was edited, what the table counts as saved is saved
/// nowhere: a save of "these changes only" would write every other difference too, so none is planned or made.
#[test]
fn a_table_whose_saved_state_is_saved_nowhere_takes_no_save_of_some_changes() {
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let path = level(1).1;
    AFTER_STAGE.with(|a| {
        *a.borrow_mut() = Some(Box::new(move |state, table| {
            with_edit(state, table, |doc| Ok(doc.session.set(&path, "41")?)).unwrap();
        }));
    });
    apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert!(changes(&f.state, f.table, 0, 100).unwrap().gone);

    let next = Asked {
        seen: seen(&f.state, f.table),
        client: vec![level(1)],
        ..Asked::default()
    };
    let why = build(&f.state, f.table, &next).unwrap_err();
    assert!(
        why.message.contains("saved nowhere any more"),
        "{}",
        why.message
    );
    assert!(
        why.message.ends_with("Nothing was sent."),
        "{}",
        why.message
    );
    // The save underneath refuses by itself too, whoever asks it.
    let only = crate::commands::tables::Only {
        seen: next.seen,
        keep: next.client.clone(),
    };
    let refused = crate::commands::tables::stage_only(&f.state, f.table, &only).unwrap_err();
    assert!(
        refused.message.contains("saved nowhere any more"),
        "{}",
        refused.message
    );
    assert!(f.list().changes.is_empty());
    // The database alone can still be saved: the client's file is not written by it.
    let mut alone = both(&f);
    alone.client.clear();
    build(&f.state, f.table, &alone).unwrap();
}

/// The table is closed while the client is staged for a save that also goes to the database: nothing is sent, and
/// the client's change list is put back without the table.
#[test]
fn a_table_closed_while_the_client_was_staged_for_the_database_leaves_no_half() {
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    AFTER_STAGE.with(|a| {
        *a.borrow_mut() = Some(Box::new(|state, table| {
            close_table(state, table, false).unwrap()
        }));
    });
    let why = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert!(
        why.message.contains("Nothing was sent to the database"),
        "{}",
        why.message
    );
    assert!(
        why.message.contains("put back as it was"),
        "{}",
        why.message
    );
    assert!(f.writes().1.is_empty());
    assert!(
        f.list().changes.is_empty(),
        "the stage was taken back with the table closed"
    );
}

/// The database refuses after the client was staged, and meanwhile another change took the place of the staged one
/// in the client's change list: the put-back leaves that change alone and says the list changed.
#[test]
fn a_put_back_never_takes_back_a_change_that_is_not_the_saves_own() {
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let work = f.work();
    let other = move || {
        // Another change of the same file, in the place of the one the save staged: as an import over it leaves.
        let mut list = lists::read(&work).unwrap();
        let staged = list.changes.last_mut().unwrap();
        staged.id += 100;
        list.next = staged.id + 1;
        lists::write(&work, &list).unwrap();
        super::close(&work, &super::tests::windows());
    };
    f.db.lock().unwrap().at_write = Some(Box::new(other));
    let why = apply(&f.state, f.table, &asked, &plan.id).unwrap_err();
    assert!(why.message.contains("changed meanwhile"), "{}", why.message);
    let list = f.list();
    assert_eq!(list.changes.len(), 1, "the other change is still there");
    assert!(list.changes[0].id >= 100);
}

/// The server's own file alone, and a table closed while its files were written: both answer as saves that were
/// made, with their checks and their record.
#[test]
fn the_servers_file_alone_and_a_table_closed_while_it_was_written_answer_as_saves() {
    let file = npc_quest(2, |_| ()).write();
    let f = pairs_tests::fixture(file.clone(), file.clone(), false);
    let at = entry(&f.state, f.id, QUEST_FILE);
    let table = block_on(open_table(&f.state, f.id, at)).unwrap().table_id;
    for (row, text) in [(1, "12345"), (0, "777")] {
        with_edit(&f.state, table, |doc| {
            Ok(doc.session.set(&experience(row, 0), text)?)
        })
        .unwrap();
    }
    let ask = |row: usize, client: bool| {
        let keep = vec![(ChangeKind::Cell, experience(row, 0))];
        Asked {
            seen: seen(&f.state, table),
            client: if client { keep.clone() } else { Vec::new() },
            file: Some(FileAsked {
                keep,
                seen: beside(&f.state, table).unwrap().seen,
            }),
            database: None,
        }
    };
    // The server's file alone: the client's file and both edits are left.
    let alone = ask(1, false);
    let plan = build(&f.state, table, &alone).unwrap();
    assert!(matches!(
        &plan.destinations[..],
        [Destination::File { changes: 1, .. }]
    ));
    let done = apply(&f.state, table, &alone, &plan.id).unwrap();
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    assert_eq!(
        experience_in(&f.client_file(), 1, 0),
        experience_in(&file, 1, 0)
    );
    assert_eq!(unsaved(&f.state, table).len(), 2);
    assert!(
        done.checks.len() == 1 && done.checks[0].ok && done.notes.is_empty(),
        "{:?}",
        done.checks
    );

    // With the client, and the table closed while the files are written.
    let both = ask(0, true);
    let plan = build(&f.state, table, &both).unwrap();
    AFTER_STAGE.with(|a| {
        *a.borrow_mut() = Some(Box::new(|state, table| {
            close_table(state, table, false).unwrap()
        }));
    });
    let done = apply(&f.state, table, &both, &plan.id).unwrap();
    assert_eq!(experience_in(&f.server_file(), 0, 0), 777);
    assert_eq!(experience_in(&f.client_file(), 0, 0), 777);
    assert!(done.state.is_none() && done.file.is_some());
    assert!(
        done.notes.len() == 1 && done.notes[0].contains("files were written"),
        "{:?}",
        done.notes
    );
    assert!(done.record.is_some(), "{:?}", done.record_problem);
    assert!(
        done.checks.iter().all(|c| !c.ok),
        "nothing is read through a closed table: {:?}",
        done.checks
    );
}

/// A monster's values only the server has are in the plan, and are read again from the monster's own row and drop
/// place: by the column's kind, never by a rounding that takes two values for one.
#[test]
fn a_monsters_server_only_values_are_in_the_plan_and_read_again() {
    use super::edit::{Edit, MobEdits};
    use super::fake_db::{drops, mobs};
    let _one = one();
    let client = ep5_items_of(&[b"Sword", b"Axe"]);
    let f = fixture_of(
        "Item",
        "Item.SData",
        client,
        "items",
        vec![items(), mobs(), drops()],
    );
    f.set(0, "required_level", "70");
    f.writing(true);
    let extra = vec![MobEdits {
        mob: 1,
        edits: vec![
            Edit::Value {
                column: "Exp".into(),
                value: "150".into(),
            },
            Edit::Drop {
                place: 3,
                grade: "6".into(),
                rate: "25".into(),
            },
        ],
    }];
    let asked = Asked {
        seen: seen(&f.state, f.table),
        client: Vec::new(),
        file: None,
        database: Some(DbAsked {
            index: 0,
            picks: Vec::new(),
            extra: extra.clone(),
            adds: Vec::new(),
        }),
    };
    let plan = build(&f.state, f.table, &asked).unwrap();
    match &plan.destinations[..] {
        [Destination::Database { extra: planned, .. }] => assert_eq!(planned, &extra),
        other => panic!("{other:?}"),
    }
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert!(
        done.checks.len() == 1 && done.checks[0].ok,
        "{:?}",
        done.checks
    );
    // The value changed behind the save: reading again names the monster and what its row holds.
    {
        let mut db = f.db.lock().unwrap();
        let (table, at) = (
            db.tables.iter().position(|t| t.name == "Mobs").unwrap(),
            db.table("Mobs").at("Exp"),
        );
        let id = db.table("Mobs").at("MobID");
        let row = db.tables[table]
            .rows
            .iter()
            .position(|r| r[id].as_deref() == Some("1"))
            .unwrap();
        db.tables[table].rows[row][at] = Some("151".to_owned());
    }
    let check = verify(&f.state, f.table, &plan).remove(0);
    assert!(
        !check.ok && check.wrong[0].contains("Monster 1, Exp: the database holds 151, not 150"),
        "{check:?}"
    );
}

/// The server folder linked to the client becomes another one that holds the same file byte for byte (a test copy
/// beside the live one): that is another plan, and the plan made for the first folder writes into neither.
#[test]
fn a_plan_of_the_servers_file_is_of_its_folder_and_writes_into_no_other() {
    let file = npc_quest(2, |_| ()).write();
    let mut f = pairs_tests::fixture(file.clone(), file.clone(), false);
    let at = entry(&f.state, f.id, QUEST_FILE);
    let table = block_on(open_table(&f.state, f.id, at)).unwrap().table_id;
    with_edit(&f.state, table, |doc| {
        Ok(doc.session.set(&experience(1, 0), "12345")?)
    })
    .unwrap();
    let ask = |f: &pairs_tests::Fixture| {
        let keep = vec![(ChangeKind::Cell, experience(1, 0))];
        Asked {
            seen: seen(&f.state, table),
            client: keep.clone(),
            file: Some(FileAsked {
                keep,
                seen: beside(&f.state, table).unwrap().seen,
            }),
            database: None,
        }
    };
    let place = |plan: &ReviewPlan| match &plan.destinations[1] {
        Destination::File { path, .. } => path.clone(),
        other => panic!("{other:?}"),
    };
    let asked = ask(&f);
    let plan = build(&f.state, table, &asked).unwrap();

    let first = f.another_server();
    let why = apply(&f.state, table, &asked, &plan.id).unwrap_err();
    assert!(
        why.message.contains("Nothing was sent") || why.message.contains("nothing was written"),
        "{}",
        why.message
    );
    assert_eq!(std::fs::read(first.join("NpcQuest.SData")).unwrap(), file);
    assert_eq!(
        f.server_file(),
        file,
        "the folder linked now took nothing either"
    );
    assert_eq!(unsaved(&f.state, table).len(), 1);

    // Asked again, it is a plan of the second folder, named in it; its save goes there and is read again there.
    let again = ask(&f);
    let second = build(&f.state, table, &again).unwrap();
    assert_ne!(second.id, plan.id);
    assert_ne!(place(&second), place(&plan));
    let done = apply(&f.state, table, &again, &second.id).unwrap();
    assert!(done.checks.iter().all(|c| c.ok), "{:?}", done.checks);
    assert_eq!(std::fs::read(first.join("NpcQuest.SData")).unwrap(), file);
    assert_eq!(experience_in(&f.server_file(), 1, 0), 12345);
    // The first folder linked again: reading the plan's places again does not take its file for the one written.
    choose_server(&f.state, f.id, &first).unwrap();
    let check = verify(&f.state, table, &second).remove(1);
    assert!(
        !check.ok && check.how.contains("could not be read again"),
        "{check:?}"
    );
}

/// Reading a plan's database again is of the server, database and user the plan names: a connection that stands at
/// its place in the list and is another one is not read in its stead.
#[test]
fn the_database_read_again_is_the_plans_and_no_other_at_its_place() {
    let _one = one();
    let f = edited();
    let asked = both(&f);
    let plan = build(&f.state, f.table, &asked).unwrap();
    let done = apply(&f.state, f.table, &asked, &plan.id).unwrap();
    assert!(done.checks.iter().all(|c| c.ok), "{:?}", done.checks);
    for change in 0..3 {
        let mut other = done.plan.clone();
        let Destination::Database {
            server,
            database,
            user,
            ..
        } = &mut other.destinations[1]
        else {
            panic!("the second place of the plan is the database");
        };
        let name = [server, database, user].into_iter().nth(change).unwrap();
        name.push_str(" (another)");
        let check = verify(&f.state, f.table, &other).remove(1);
        assert!(
            !check.ok && check.wrong[0].contains("the connection there now is to"),
            "{check:?}"
        );
    }
}
