//! A review's plan (review.rs) on real engines, opt-in as the other real checks of this folder: SQL Server named by
//! `STUDIO_DUMP_MSSQL` (`host:port`, Windows sign-in) and a PostgreSQL server of the test's own (`STUDIO_PG_BIN`).
//! Everything happens in a database the test makes and drops; no other is opened. Unset: skipped, and a skip is not a
//! pass.
//!
//! What the stand-in database of `review_tests.rs` cannot show: that the statements the plan sends are ones a real
//! engine takes, that the value is in the row afterwards when the engine's own tool reads it, that a value changed
//! behind the plan refuses the save with nothing sent, and that reading again names a value changed afterwards.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::AtomicBool;

use studio_formats::tables::Step;
use studio_formats::tables::session::ChangeKind;
use tauri::async_runtime::block_on;
use zeroize::Zeroizing;

use super::super::fake_db::{ep5_items, items, one, pick_of};
use super::super::review::{Asked, DbAsked, apply, build, verify};
use super::super::{Security, connect, disconnect, engine, set_writing, sync};
use super::mssql_tests::{Own, own_name, sqlcmd};
use super::pg_tests::Server;
use crate::commands::legacy_open::open;
use crate::commands::tables::{changes, open_table, with_edit};
use crate::legacy::route::tests::{client_of, entry, state};
use crate::legacy::setup::{Connection, Engine};
use crate::state::AppState;

/// The old server's other tables: the studio takes a database for the old server's only when it holds them all.
const OTHERS: [&str; 7] = [
    "Mobs",
    "MobItems",
    "Skills",
    "ProductList",
    "StatusDefs",
    "ExpDefs",
    "BaseItemsDefs",
];

/// `Items` as the stand-in holds it (fake_db.rs `items`), and the other tables empty, in the words of one engine.
fn script(schema: &str, number: &str, tiny: &str) -> String {
    let table = items();
    let columns: Vec<String> = (table.columns.iter())
        .map(|(name, kind)| match (*name, *kind) {
            ("RowID", _) => format!("RowID {number}"),
            ("ItemID", _) => "ItemID int NOT NULL PRIMARY KEY".to_owned(),
            (name, "varchar") => format!("{name} varchar(64)"),
            (name, "tinyint") => format!("{name} {tiny}"),
            (name, kind) => format!("{name} {kind}"),
        })
        .collect();
    let names: Vec<&str> = table.columns[1..].iter().map(|c| c.0).collect();
    let rows: Vec<String> = (table.rows.iter())
        .map(|row| {
            let values: Vec<String> = (row[1..].iter().zip(&table.columns[1..]))
                .map(|(value, (_, kind))| match (value, *kind) {
                    (Some(text), "varchar") => format!("'{text}'"),
                    (Some(number), _) => number.clone(),
                    (None, _) => "NULL".to_owned(),
                })
                .collect();
            format!("({})", values.join(", "))
        })
        .collect();
    let mut out = format!(
        "CREATE TABLE {schema}.Items ({});\nINSERT INTO {schema}.Items ({}) VALUES {};\n",
        columns.join(", "),
        names.join(", "),
        rows.join(", ")
    );
    for other in OTHERS {
        out.push_str(&format!("CREATE TABLE {schema}.{other} (ID int);\n"));
    }
    out
}

fn level(row: usize) -> (ChangeKind, Vec<Step>) {
    let path = vec![
        Step::Field("items".into()),
        Step::Index(row),
        Step::Field("required_level".into()),
    ];
    (ChangeKind::Cell, path)
}

/// One item's level to the client and to the database, as Review changes asks it.
fn asked(state: &AppState, table: u64, row: usize, item: &str) -> Asked {
    let shown = sync::compared(state, table, 0).unwrap().differences;
    let found = (shown.iter())
        .find(|d| d.key == item && d.column.eq_ignore_ascii_case("Reqlevel"))
        .unwrap_or_else(|| panic!("no difference of {item}'s Reqlevel among {}", shown.len()));
    Asked {
        seen: changes(state, table, 0, 100).unwrap().revision,
        client: vec![level(row)],
        file: None,
        database: Some(DbAsked {
            index: 0,
            picks: vec![pick_of(found)],
            extra: Vec::new(),
            adds: Vec::new(),
        }),
    }
}

/// The plan, its save and its reading on the database `connection` names. `read` asks the engine's own tool for one
/// item's level; `write` changes it behind the studio's back.
fn reviewed(
    connection: Connection,
    password: Option<&str>,
    read: &dyn Fn(&str) -> String,
    write: &dyn Fn(&str, u16),
) {
    let _one = one();
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5"),
        &[("Item", vec![("Item.SData", ep5_items())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Item\Item.SData"),
    ))
    .unwrap()
    .table_id;
    let connected = connect(
        &state,
        id,
        connection,
        password.map(|p| Zeroizing::new(p.to_owned())),
        engine,
        Security::Checked,
        &AtomicBool::new(false),
        |_| {},
        || {},
    );
    assert!(connected.unwrap().is_some());
    set_writing(&state, id, 0, true).unwrap();
    let set = |row: usize, value: &str| {
        let path = level(row).1;
        with_edit(&state, table, |doc| Ok(doc.session.set(&path, value)?)).unwrap();
    };
    set(0, "70");
    set(1, "40");
    assert_eq!((read("1001"), read("1002")), ("11".into(), "30".into()));

    // The save goes where the plan says: item 1001 alone, and both places hold it when read again.
    let first = asked(&state, table, 0, "1001");
    let plan = build(&state, table, &first).unwrap();
    assert_eq!(
        (read("1001"), read("1002")),
        ("11".into(), "30".into()),
        "a plan writes nothing"
    );
    let done = apply(&state, table, &first, &plan.id).unwrap();
    let said: Vec<_> = (done.checks.iter())
        .map(|c| (c.destination.as_str(), c.ok))
        .collect();
    assert_eq!(
        said,
        [("client", true), ("database", true)],
        "{:?}",
        done.checks
    );
    assert_eq!(done.database.as_ref().map(|d| d.rows), Some(1));
    assert_eq!(
        (read("1001"), read("1002")),
        ("70".into(), "30".into()),
        "the engine's own tool reads it"
    );
    assert!(
        done.record.is_some_and(|r| r.is_file()),
        "the record is kept"
    );
    let left = changes(&state, table, 0, 100).unwrap();
    assert_eq!(
        left.changes.len(),
        1,
        "what was not picked is still unsaved"
    );

    // The same plan is not saved twice.
    let again = apply(&state, table, &first, &plan.id).unwrap_err();
    assert!(
        again.message.ends_with("Nothing was sent."),
        "{}",
        again.message
    );

    // A value changed in the database afterwards: reading again names it.
    write("1001", 55);
    let checks = verify(&state, table, &plan);
    assert!(checks[0].ok, "{:?}", checks[0]);
    assert!(
        !checks[1].ok && checks[1].wrong[0].contains("55"),
        "{:?}",
        checks[1]
    );

    // A value changed in the database between a plan and its save: refused, and nothing is sent.
    let second = asked(&state, table, 1, "1002");
    let plan = build(&state, table, &second).unwrap();
    write("1002", 31);
    let refused = apply(&state, table, &second, &plan.id).unwrap_err();
    assert!(
        refused.message.contains("changed meanwhile")
            && refused.message.contains("Nothing was sent"),
        "{}",
        refused.message
    );
    assert_eq!(read("1002"), "31", "the row is as the other hand left it");
    assert_eq!(
        changes(&state, table, 0, 100).unwrap().changes.len(),
        1,
        "and the edit is still the table's"
    );
    let _ = disconnect(&state, id);
}

/// Opt-in: `STUDIO_DUMP_MSSQL` = `host:port`, Windows sign-in. One database of the test's own, dropped at the end.
#[test]
fn a_review_plan_on_a_real_sql_server() {
    let Ok(named) = std::env::var("STUDIO_DUMP_MSSQL") else {
        eprintln!("STUDIO_DUMP_MSSQL is not set: the review plan on a real SQL Server is skipped");
        return;
    };
    let (host, port) = named.rsplit_once(':').expect("host:port");
    let place = format!("{host},{port}");
    let name = own_name("review");
    let own = Own {
        place: place.clone(),
        names: vec![name.clone()],
    };
    sqlcmd(
        &place,
        "master",
        &["-Q", &format!("CREATE DATABASE [{name}]")],
    )
    .unwrap();
    for batch in script("dbo", "int IDENTITY(1,1)", "tinyint").lines() {
        sqlcmd(&place, &name, &["-Q", batch]).unwrap();
    }
    let level = "SET NOCOUNT ON; SELECT Reqlevel FROM dbo.Items WHERE ItemID = ";
    let read = |item: &str| {
        let said = sqlcmd(&place, &name, &["-Q", &format!("{level}{item}")]).unwrap();
        said.trim().to_owned()
    };
    let write = |item: &str, to: u16| {
        let sql = format!("UPDATE dbo.Items SET Reqlevel = {to} WHERE ItemID = {item}");
        sqlcmd(&place, &name, &["-Q", &sql]).unwrap();
    };
    let connection = Connection {
        engine: Engine::SqlServer,
        host: host.into(),
        port: port.parse().expect("a port"),
        database: name.clone(),
        user: String::new(),
    };
    reviewed(connection, None, &read, &write);
    drop(own);
}

/// Opt-in: `STUDIO_PG_BIN` = the folder of `initdb` and `pg_ctl`. A server of the test's own in a temporary folder,
/// stopped at the end.
#[test]
fn a_review_plan_on_a_real_postgresql() {
    let Some(server) = Server::start() else {
        return;
    };
    let name = "studio_review_test";
    server.create(name);
    let made = format!(
        "CREATE SCHEMA old;\n{}",
        script(
            "old",
            "integer GENERATED BY DEFAULT AS IDENTITY",
            "smallint"
        )
    );
    server
        .ask(name, made.trim_end().trim_end_matches(';'))
        .unwrap();
    let read = |item: &str| {
        let sql = format!("SELECT reqlevel FROM old.items WHERE itemid = {item}");
        let said = server.ask(name, &sql).unwrap();
        said.lines()
            .find(|l| l.trim().parse::<i64>().is_ok())
            .unwrap_or(&said)
            .trim()
            .to_owned()
    };
    let write = |item: &str, to: u16| {
        let sql = format!("UPDATE old.items SET reqlevel = {to} WHERE itemid = {item}");
        server.ask(name, &sql).unwrap();
    };
    reviewed(server.connection(name), Some("not asked"), &read, &write);
}
