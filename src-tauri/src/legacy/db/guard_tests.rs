//! With a fake connection: words that hold the password are dropped whole, and a Cancel or a Disconnect never loses
//! to an attempt that is ending. (PostgreSQL elsewhere connects: `remote_tests.rs`.)
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use zeroize::Zeroizing;

use super::tests::{
    HANDED, ONE, SECRET, Seen, fake, files, holds, old_server, opened, pg, run, sql_user,
};
use super::{Connector, Failed, Link, Security, Stage, connect, disconnect, label, live, shown};
use crate::legacy::setup::{self, Connection, setup_of};

/// A driver refusing the sign-in in SQL Server's words, which name the user.
fn login_failed(
    connection: &Connection,
    _: Option<&str>,
    _: Security,
) -> Result<Box<dyn Link>, Failed> {
    tracing::info!("the fake driver signs in");
    Err((
        Stage::SignIn,
        format!(
            "Token error: 'Login failed for user '{}'.' code=18456",
            connection.user
        ),
    ))
}

/// A driver that finds no such database, in PostgreSQL's words, which name it.
fn no_database(
    connection: &Connection,
    _: Option<&str>,
    _: Security,
) -> Result<Box<dyn Link>, Failed> {
    Err((
        Stage::Database,
        format!(
            "db error: FATAL: database \"{}\" does not exist",
            connection.database
        ),
    ))
}

/// A driver's words, a log line or a label that hold the password, in any letter case, are dropped whole: only the
/// stage is said, and no mark shows where the password was. Checked across the attempt's thread too.
#[test]
fn words_holding_the_password_are_dropped_whole() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());

    // The password is the user's name, which the driver's words give.
    let user = "kq7reader";
    let same = Connection {
        user: user.into(),
        ..sql_user()
    };
    let (ended, _, log) = run(&state, id, same, Some(user), login_failed, vec![]);
    let words = ended.unwrap_err().message;
    assert_eq!(words, Stage::SignIn.hidden());
    assert!(
        log.contains("the fake driver signs in"),
        "the attempt's thread is heard: {log}"
    );
    for text in [&words, &log] {
        assert!(
            !text.contains(user)
                && !text.contains("Login failed")
                && !text.contains("(the password"),
            "{text}"
        );
    }

    // Inside the database's name, in another letter case: the driver's words and the job's label give it.
    let inside = Connection {
        database: "PS_GameDefs_Xv3".into(),
        ..pg()
    };
    assert_eq!(label(&inside, Some("xV3")), "Connecting to a database");
    let (ended, _, log) = run(&state, id, inside, Some("xV3"), no_database, vec![]);
    let words = ended.unwrap_err().message;
    assert_eq!(words, Stage::Database.hidden());
    for text in [&words, &log] {
        assert!(
            !text.to_lowercase().contains("xv3") && !text.contains("does not exist"),
            "{text}"
        );
    }

    // A word the driver prints anyway.
    let common: [(&str, Connector, Stage); 2] = [
        ("LOGIN", login_failed, Stage::SignIn),
        ("database", no_database, Stage::Database),
    ];
    for (password, connector, stage) in common {
        let (ended, _, log) = run(&state, id, sql_user(), Some(password), connector, vec![]);
        assert_eq!(ended.unwrap_err().message, stage.hidden());
        assert!(
            !log.contains("Login failed")
                && !log.contains("does not exist")
                && !log.contains("(the password"),
            "{log}"
        );
    }

    assert!(setup_of(&state, id).unwrap().connections.is_empty());
    for file in files(dir.path()) {
        let bytes = std::fs::read(&file).unwrap();
        assert!(
            !holds(&bytes, user) && !holds(&bytes, "xV3"),
            "{}",
            file.display()
        );
    }
    // No password, or an empty one, holds nothing: the words stay.
    let words = "Login failed for user 'reader'.";
    assert_eq!(shown(words.into(), Some(""), "hidden"), words);
    assert_eq!(shown(words.into(), None, "hidden"), words);
    assert_eq!(shown(words.into(), Some("READER"), "hidden"), "hidden");
}

/// A Cancel taken just before the job ends closes what the attempt kept: nothing open, nothing recorded.
#[test]
fn a_cancel_at_the_very_end_keeps_nothing() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    *HANDED.lock().unwrap() = Some((old_server(), Arc::new(Mutex::new(Seen::default()))));
    let cancel = AtomicBool::new(false);
    let ended = connect(
        &state,
        id,
        sql_user(),
        Some(Zeroizing::new(SECRET.into())),
        fake,
        Security::Checked,
        &cancel,
        |_| {},
        || cancel.store(true, Ordering::SeqCst),
    );
    assert!(ended.unwrap().is_none(), "cancelled");
    let work = setup::work_of(&state, id).unwrap();
    assert!(live().iter().all(|l| l.work != work), "nothing open");
    assert!(
        setup_of(&state, id).unwrap().connections.is_empty(),
        "nothing recorded"
    );
}

/// A Disconnect made while a connection is being made wins: the attempt keeps nothing open and records nothing.
#[test]
fn a_disconnect_during_the_attempt_wins() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    *HANDED.lock().unwrap() = Some((old_server(), Arc::new(Mutex::new(Seen::default()))));
    let ended = connect(
        &state,
        id,
        sql_user(),
        Some(Zeroizing::new(SECRET.into())),
        fake,
        Security::Checked,
        &AtomicBool::new(false),
        |step| {
            if step == 1 {
                disconnect(&state, id).unwrap();
            }
        },
        || {},
    );
    let refused = ended.unwrap_err();
    assert!(
        refused.code == "disconnected" && refused.message.contains("Disconnect"),
        "{}",
        refused.message
    );
    let work = setup::work_of(&state, id).unwrap();
    assert!(live().iter().all(|l| l.work != work), "nothing open");
    assert!(setup_of(&state, id).unwrap().connections.is_empty());
}
