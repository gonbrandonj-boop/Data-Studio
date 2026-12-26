//! With a fake connection (no database here): the password reaches only the driver, read only holds,
//! names are quoted for both engines, and a database without the old server's tables is refused before
//! any row, keeping nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use zeroize::Zeroizing;

use super::{Failed, Link, Security, Stage, Txn, Value, connect, disconnect, live, lock, quote};
use crate::commands::legacy_open::open;
use crate::legacy::setup::{Connection, ConnectionState, Engine, setup_of};
use crate::legacy::tests::{client, state};
use crate::state::AppState;

/// A made-up password: only ever looked for, never printed.
pub(super) const SECRET: &str = "Fake-pw-7Qz!t19";

/// What the fake was given and sent, and the catalog it shows.
#[derive(Default)]
pub(super) struct Seen {
    pub(super) passwords: Vec<Option<String>>,
    pub(super) statements: Vec<String>,
    pub(super) securities: Vec<Security>,
}

struct Fake {
    catalog: Vec<(String, String)>,
    seen: Arc<Mutex<Seen>>,
}

impl Link for Fake {
    fn tables(&mut self) -> Result<Vec<(String, String)>, String> {
        Ok(self.catalog.clone())
    }

    fn query(&mut self, statement: &str, _: &[Value]) -> Result<Vec<Vec<Option<String>>>, String> {
        self.seen.lock().unwrap().statements.push(statement.into());
        Ok(Vec::new())
    }

    fn execute(&mut self, statement: &str, _: &[Value]) -> Result<u64, String> {
        self.seen.lock().unwrap().statements.push(statement.into());
        Ok(1)
    }

    fn transaction(&mut self, step: Txn) -> Result<(), String> {
        self.seen
            .lock()
            .unwrap()
            .statements
            .push(format!("{step:?}"));
        Ok(())
    }
}

/// The fakes run in the attempt's own thread: each test hands its catalog and record over through these, one test at
/// a time ([`ONE`]).
pub(super) static ONE: Mutex<()> = Mutex::new(());
/// A test's catalog for the fake, and where the fake notes what it saw.
pub(super) type Handed = (Vec<(String, String)>, Arc<Mutex<Seen>>);
pub(super) static HANDED: Mutex<Option<Handed>> = Mutex::new(None);

pub(super) fn fake(
    _: &Connection,
    password: Option<&str>,
    security: Security,
) -> Result<Box<dyn Link>, Failed> {
    // Logged from the attempt's own thread: the log a test reads must hold it.
    tracing::info!("the fake driver signs in");
    let (catalog, seen) = HANDED.lock().unwrap().clone().unwrap();
    seen.lock()
        .unwrap()
        .passwords
        .push(password.map(str::to_owned));
    seen.lock().unwrap().securities.push(security);
    Ok(Box::new(Fake { catalog, seen }))
}

/// A driver whose refusal repeats the password it was given, as a careless one could.
fn echoing(_: &Connection, password: Option<&str>, _: Security) -> Result<Box<dyn Link>, Failed> {
    Err((
        Stage::SignIn,
        format!(
            "Login failed for user 'sa' (password '{}')",
            password.unwrap_or_default()
        ),
    ))
}

pub(super) fn catalog(schema: &str, names: &[&str]) -> Vec<(String, String)> {
    names
        .iter()
        .map(|n| (schema.to_owned(), (*n).to_owned()))
        .collect()
}

pub(super) fn old_server() -> Vec<(String, String)> {
    catalog(
        "dbo",
        &[
            "Items",
            "Mobs",
            "MobItems",
            "Skills",
            "ProductList",
            "StatusDefs",
            "ExpDefs",
            "BaseItemsDefs",
        ],
    )
}

pub(super) fn sql_user() -> Connection {
    Connection {
        engine: Engine::SqlServer,
        host: "127.0.0.1".into(),
        port: 1433,
        database: "PS_GameDefs_Test".into(),
        user: "sa".into(),
    }
}

pub(super) fn windows() -> Connection {
    Connection {
        user: String::new(),
        ..sql_user()
    }
}

pub(super) fn pg() -> Connection {
    Connection {
        engine: Engine::Postgres,
        host: "localhost".into(),
        port: 5432,
        database: "ps_gamedefs_test".into(),
        user: "postgres".into(),
    }
}

/// An old client open in a state whose profile is in `dir`.
pub(super) fn opened(dir: &Path) -> (AppState, u64) {
    let sah = client(&dir.join("EP5"), false);
    let state = state(&dir.join("profile"));
    let id = open(&state, &sah).unwrap().id;
    (state, id)
}

/// What [`run`] gives: the result, what the fake saw, and the log lines written meanwhile.
pub(super) type Ran = (
    crate::error::CommandResult<Option<String>>,
    Arc<Mutex<Seen>>,
    String,
);

/// Connects through `connector` showing `shown`, secured as Windows checks it.
pub(super) fn run(
    state: &AppState,
    id: u64,
    connection: Connection,
    password: Option<&str>,
    connector: super::Connector,
    shown: Vec<(String, String)>,
) -> Ran {
    run_with(
        state,
        id,
        connection,
        password,
        connector,
        shown,
        Security::Checked,
    )
}

/// Connects through `connector` showing `shown`, secured as `security` says.
pub(super) fn run_with(
    state: &AppState,
    id: u64,
    connection: Connection,
    password: Option<&str>,
    connector: super::Connector,
    shown: Vec<(String, String)>,
    security: Security,
) -> Ran {
    let seen = Arc::new(Mutex::new(Seen::default()));
    *HANDED.lock().unwrap() = Some((shown, seen.clone()));
    let log = Arc::new(Mutex::new(Vec::new()));
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || Writer(writer.clone()))
        .finish();
    let ended = tracing::subscriber::with_default(subscriber, || {
        connect(
            state,
            id,
            connection,
            password.map(|p| Zeroizing::new(p.to_owned())),
            connector,
            security,
            &AtomicBool::new(false),
            |_| {},
            || {},
        )
    });
    let log = String::from_utf8(log.lock().unwrap().clone()).unwrap();
    (ended, seen, log)
}

struct Writer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Every file below `dir`.
pub(super) fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.push(path);
        }
    }
    out
}

pub(super) fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

/// The password reaches the driver and nothing else: not a log line, not an error's words (a driver that repeats it
/// is cut), not the job's words, not the setup kept, not the view the front end gets, not a file.
#[test]
fn no_password_in_any_log_error_or_file() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());

    let (refused, _, log) = run(&state, id, sql_user(), Some(SECRET), echoing, vec![]);
    let words = refused.unwrap_err().message;
    assert_eq!(words, Stage::SignIn.hidden(), "dropped whole, no mark left");
    assert!(!log.contains("Login failed"), "{log}");
    assert!(!log.is_empty() && !log.contains(SECRET), "the log");

    let (connected, seen, log) = run(&state, id, sql_user(), Some(SECRET), fake, old_server());
    let words = connected.unwrap().unwrap();
    assert_eq!(
        seen.lock().unwrap().passwords,
        [Some(SECRET.to_owned())],
        "the driver got it"
    );
    assert!(!words.contains(SECRET) && log.contains("read only") && !log.contains(SECRET));
    assert!(
        log.contains("the fake driver signs in"),
        "the attempt's thread is heard: {log}"
    );
    let view = serde_json::to_string(&setup_of(&state, id).unwrap()).unwrap();
    assert!(
        view.contains("readOnly") && !view.contains(SECRET),
        "the view: {view}"
    );
    let written = files(dir.path());
    assert!(written.iter().any(|f| f.ends_with("setup.json")));
    for file in written {
        assert!(
            !holds(&std::fs::read(&file).unwrap(), SECRET),
            "{}",
            file.display()
        );
    }
    disconnect(&state, id).unwrap();
}

/// Windows sign-in sends no password: none reaches the driver, and one given is refused before anything is sent.
#[test]
fn windows_sign_in_sends_no_password() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());

    let (given, seen, _) = run(&state, id, windows(), Some(SECRET), fake, old_server());
    let words = given.unwrap_err().message;
    assert!(
        words.contains("Windows sign-in") && !words.contains(SECRET),
        "{words}"
    );
    assert!(
        seen.lock().unwrap().passwords.is_empty(),
        "nothing was sent"
    );

    let (connected, seen, _) = run(&state, id, windows(), None, fake, old_server());
    assert!(connected.unwrap().is_some());
    assert_eq!(seen.lock().unwrap().passwords, [None]);
    disconnect(&state, id).unwrap();
}

/// While read only (Writing off, as each Connect starts), a transaction or a statement that changes the database is
/// refused in words and never reaches it.
#[test]
fn a_write_is_refused_while_read_only() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let (connected, seen, _) = run(&state, id, sql_user(), Some(SECRET), fake, old_server());
    assert!(connected.unwrap().is_some());

    let refused = {
        let mut live = live();
        let open = live
            .iter_mut()
            .find(|l| l.connection == sql_user())
            .unwrap();
        let session = std::sync::Arc::clone(&open.session);
        drop(live);
        let mut session = lock(&session);
        let begun = session.transaction(Txn::Begin).map(|()| 0);
        assert!(begun.unwrap_err().message.contains("read only"));
        session.write(
            "UPDATE [dbo].[Items] SET [ReqLevel] = @P1",
            &[Value::Int(1)],
        )
    };
    assert!(refused.unwrap_err().message.contains("read only"));
    assert!(
        seen.lock().unwrap().statements.is_empty(),
        "nothing was sent"
    );
    disconnect(&state, id).unwrap();
}

/// SQL Server's names in brackets, PostgreSQL's in double quotes, the closing mark doubled; the letter case kept.
#[test]
fn both_engines_quote_names() {
    assert_eq!(quote(Engine::SqlServer, "MobItems"), "[MobItems]");
    assert_eq!(quote(Engine::SqlServer, "odd]name[x"), "[odd]]name[x]");
    assert_eq!(quote(Engine::SqlServer, "Drop Rate"), "[Drop Rate]");
    assert_eq!(quote(Engine::Postgres, "mobitems"), "\"mobitems\"");
    assert_eq!(quote(Engine::Postgres, "MobItems"), "\"MobItems\"");
    assert_eq!(quote(Engine::Postgres, "odd\"name"), "\"odd\"\"name\"");
}

/// A NUL and the closing marks' lookalikes (fullwidth `］` and `＂`, the curly quote) stay inside
/// the quotes as they are; only the engine's own closing mark is doubled, so no name ends its quote early.
#[test]
fn a_nul_or_a_lookalike_stays_inside_the_quotes() {
    for name in ["a\0b", "a\u{FF3D}b", "a\u{FF02}b", "a\u{201D}b", "\0"] {
        assert_eq!(
            quote(Engine::SqlServer, name),
            format!("[{name}]"),
            "{name:?}"
        );
        assert_eq!(
            quote(Engine::Postgres, name),
            format!("\"{name}\""),
            "{name:?}"
        );
    }
    assert_eq!(
        quote(Engine::SqlServer, "a\0]; DROP TABLE x"),
        "[a\0]]; DROP TABLE x]"
    );
    assert_eq!(
        quote(Engine::Postgres, "a\0\"; DROP TABLE x"),
        "\"a\0\"\"; DROP TABLE x\""
    );
}

/// What a refusal keeps: no connection in the setup, none open, no statement sent.
fn refused_keeping_nothing(
    state: &AppState,
    id: u64,
    connection: Connection,
    shown: Vec<(String, String)>,
) -> String {
    let (refused, seen, _) = run(state, id, connection, Some(SECRET), fake, shown);
    let words = refused.unwrap_err().message;
    let view = setup_of(state, id).unwrap();
    assert!(view.connections.is_empty(), "nothing recorded");
    assert!(seen.lock().unwrap().statements.is_empty());
    words
}

/// A database without the old server's four tables is refused, naming the missing ones; so is one holding them in two
/// schemas.
#[test]
fn a_database_missing_the_four_tables_is_refused() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());

    let words = refused_keeping_nothing(
        &state,
        id,
        sql_user(),
        catalog("dbo", &["Items", "Mobs", "Skills"]),
    );
    assert!(
        words.contains("MobItems") && words.contains("ProductList") && !words.contains("Skills"),
        "{words}"
    );
    assert!(words.contains("not the old server's"), "{words}");

    let twice = [
        old_server(),
        catalog("copy", &["items", "mobs", "mobitems", "productlist"]),
    ]
    .concat();
    let words = refused_keeping_nothing(&state, id, sql_user(), twice);
    assert!(
        words.contains("more than one schema") && words.contains("copy") && words.contains("dbo"),
        "{words}"
    );
}

/// PostgreSQL's folded names in a schema of their own are the old server's: found in any letter case, the schema read
/// from the catalog; the connection is recorded and shown Read only until Disconnect.
#[test]
fn lower_case_names_in_their_own_schema_connect_read_only() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let shown = [
        catalog("public", &["notes"]),
        catalog(
            "ps_gamedefs",
            &["items", "mobs", "mobitems", "productlist", "skills"],
        ),
        catalog("pg_catalog", &["pg_class"]),
    ]
    .concat();
    let (connected, _, _) = run(&state, id, pg(), Some(SECRET), fake, shown);
    let words = connected.unwrap().unwrap();
    assert!(
        words.contains("ps_gamedefs") && words.contains("5 tables"),
        "{words}"
    );
    let view = setup_of(&state, id).unwrap();
    assert_eq!(view.connections.len(), 1);
    assert_eq!(view.connections[0].connection, pg());
    assert_eq!(view.connections[0].state, ConnectionState::ReadOnly);
    {
        let live = live();
        let open = live.iter().find(|l| l.connection == pg()).unwrap();
        let session = lock(&open.session);
        assert_eq!(session.schema, "ps_gamedefs", "as the catalog spells it");
        assert_eq!(
            session.tables,
            ["items", "mobitems", "mobs", "productlist", "skills"]
        );
    }

    let after = disconnect(&state, id).unwrap();
    assert_eq!(
        after.connections[0].state,
        ConnectionState::Offline,
        "kept, closed"
    );
    assert!(live().iter().all(|l| l.connection != pg()));
}

/// A Cancel ends the wait at once and keeps nothing, even while the driver is still signing in.
#[test]
fn cancel_keeps_nothing() {
    fn slow(_: &Connection, _: Option<&str>, _: Security) -> Result<Box<dyn Link>, Failed> {
        std::thread::sleep(std::time::Duration::from_secs(2));
        Err((Stage::SignIn, "too late".into()))
    }
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let started = std::time::Instant::now();
    let ended = connect(
        &state,
        id,
        sql_user(),
        Some(Zeroizing::new(SECRET.into())),
        slow,
        Security::Checked,
        &AtomicBool::new(true),
        |_| {},
        || {},
    );
    assert!(ended.unwrap().is_none());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert!(setup_of(&state, id).unwrap().connections.is_empty());
}

/// What is wrong with a connection is said before anything is sent: an instance name asks for the port.
#[test]
fn a_connection_is_checked_before_anything_is_sent() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let cases = [
        (
            Connection {
                host: ".\\SQLEXPRESS".into(),
                ..windows()
            },
            None,
            "port",
        ),
        (
            Connection {
                host: String::new(),
                ..windows()
            },
            None,
            "host",
        ),
        (
            Connection {
                port: 0,
                ..windows()
            },
            None,
            "port",
        ),
        (
            Connection {
                database: " ".into(),
                ..windows()
            },
            None,
            "database",
        ),
        (sql_user(), None, "password"),
        (
            Connection {
                user: String::new(),
                ..pg()
            },
            Some(SECRET),
            "user",
        ),
    ];
    for (connection, password, word) in cases {
        let (refused, seen, _) = run(&state, id, connection, password, fake, old_server());
        let words = refused.unwrap_err().message;
        assert!(
            words.contains(word) && words.contains("Nothing was sent"),
            "{words}"
        );
        assert!(seen.lock().unwrap().passwords.is_empty());
    }
}

/// Nothing listening at the port is said in plain words for both engines (a free port on this PC: no database).
#[test]
fn nothing_listening_is_said_plainly() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let off = Connection { port, ..windows() };
    // Signing in with the Windows account is Windows' own.
    let password = (!cfg!(windows)).then_some(SECRET);
    let (stage, words) = super::mssql::connect(&off, password, Security::Checked)
        .err()
        .unwrap();
    assert_eq!(stage, Stage::Connect);
    assert_eq!(words, super::mssql::not_listening(&off));
    assert!(
        words.contains("isn't listening on TCP")
            && words.contains("SQL Server Configuration Manager")
    );
    let off = Connection {
        host: "127.0.0.1".into(),
        port,
        ..pg()
    };
    let (stage, words) = super::postgres::connect(&off, Some(SECRET), Security::Checked)
        .err()
        .unwrap();
    assert_eq!(stage, Stage::Connect);
    assert_eq!(words, super::postgres::not_listening(&off));
}

#[test]
fn a_lost_connection_is_told_from_a_refused_statement() {
    use tiberius::error::Error;
    let broken = Error::Io {
        kind: std::io::ErrorKind::ConnectionReset,
        message: String::new(),
    };
    assert!(super::mssql::lost(&broken));
    assert!(!super::mssql::lost(&Error::Conversion("a date".into())));
}
