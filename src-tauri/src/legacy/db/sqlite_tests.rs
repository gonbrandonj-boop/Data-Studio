//! SQLite as a connection kind, on temporary files only: the fields are checked before anything is opened, a file is
//! never created, the catalog finds the old server's tables in `main`, a page reads every value as text, the session is
//! read only until a save's transaction, and a script in SQLite's dialect runs as it reads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rusqlite::Connection as Db;

use super::script::{self, Statement, Target};
use super::sqlite::inline;
use super::tests::{ONE, opened, run};
use super::{Failed, Security, Session, Stage, Txn, Value, browse, checked, engine, label};
use crate::legacy::setup::{Connection, Engine};

/// A copy of the old server's tables in a SQLite file in `dir`, three items in it.
fn old_copy(dir: &Path) -> PathBuf {
    let path = dir.join("ps_gamedefs_copy.db");
    let db = Db::open(&path).unwrap();
    db.execute_batch(
        "CREATE TABLE Items (ItemID INTEGER PRIMARY KEY, ItemName TEXT, Price INT, Icon BLOB);
         CREATE TABLE Mobs (MobID INT PRIMARY KEY, MobName VARCHAR(32));
         CREATE TABLE MobItems (MobID INT, Grade INT, PRIMARY KEY (MobID, Grade));
         CREATE TABLE ProductList (ProductCode TEXT PRIMARY KEY, ItemID INT);
         CREATE TABLE Counted (n INTEGER PRIMARY KEY AUTOINCREMENT);
         INSERT INTO Counted DEFAULT VALUES;
         INSERT INTO Items VALUES (1, 'Sword', 100, x'0A0B'), (2, 'Shield', NULL, NULL), (3, 'Bow''s', 300, NULL);",
    )
    .unwrap();
    path
}

pub(super) fn lite(path: &Path) -> Connection {
    Connection {
        engine: Engine::Sqlite,
        host: String::new(),
        port: 0,
        database: path.to_string_lossy().into_owned(),
        user: String::new(),
    }
}

fn refused(connection: &Connection) -> Failed {
    match engine(connection, None, Security::Checked) {
        Err(failed) => failed,
        Ok(_) => panic!("{} was opened", connection.database),
    }
}

/// A session on `path` as a Connect keeps it: read only, the old server's tables found in its catalog.
fn session(path: &Path) -> Session {
    let Ok(mut link) = engine(&lite(path), None, Security::Checked) else {
        panic!("{} was not opened", path.display());
    };
    let catalog = link.tables().unwrap();
    let (schema, tables) = super::old_server("the copy", &catalog).unwrap();
    Session {
        engine: Engine::Sqlite,
        schema,
        tables,
        link,
        writing: Arc::new(AtomicBool::new(false)),
        gone: Arc::default(),
        first: None,
        stop: None,
    }
}

fn price(path: &Path, id: i64) -> Option<i64> {
    Db::open(path)
        .unwrap()
        .query_row("SELECT Price FROM Items WHERE ItemID = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
}

#[test]
fn sqlite_fields_are_checked_before_anything_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    assert!(checked(&lite(&path), None).is_ok());
    let wrong = |connection: Connection, password: Option<&str>| {
        let e = checked(&connection, password).unwrap_err();
        assert_eq!(e.code, "invalid_input");
        e.message
    };
    assert!(wrong(lite(Path::new(" ")), None).starts_with("Choose the SQLite file"));
    assert!(wrong(lite(&path), Some("pw")).contains("takes no password"));
    let hosted = Connection {
        host: "127.0.0.1".into(),
        ..lite(&path)
    };
    assert!(wrong(hosted, None).contains("names only its file"));
    assert!(wrong(lite(Path::new("ps_gamedefs_copy.db")), None).contains("not a full path"));
    assert!(wrong(lite(&dir.path().join("gone.db")), None).contains("is not a file"));
    assert!(wrong(lite(dir.path()), None).contains("is not a file"));
    // A file on another PC: refused before the network is touched, in every spelling of it.
    for shared in [
        r"\\server\share\ps_gamedefs.db",
        "//server/share/ps_gamedefs.db",
        r"\\?\UNC\server\share\ps_gamedefs.db",
        r"\\?\GLOBALROOT\Device\Mup\server\share\ps_gamedefs.db",
        r"\\.\UNC\server\share\ps_gamedefs.db",
        r"\/server/share/ps_gamedefs.db",
        r"/\server\share\ps_gamedefs.db",
    ] {
        assert!(
            wrong(lite(Path::new(shared)), None).contains("on another PC"),
            "{shared}"
        );
    }
    if !cfg!(windows) {
        return;
    }
    // This PC's own long path is a path of this PC: it opens as its plain spelling does.
    let long = format!(r"\\?\{}", path.display());
    assert!(checked(&lite(Path::new(&long)), None).is_ok(), "{long}");
}

#[test]
fn sqlite_session_trusts_no_schema_and_is_read_only_from_the_first_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&old_copy(dir.path()));
    let one = |s: &mut Session, pragma: &str| s.link.query(pragma, &[]).unwrap()[0][0].clone();
    assert_eq!(one(&mut s, "PRAGMA query_only").as_deref(), Some("1"));
    assert_eq!(one(&mut s, "PRAGMA trusted_schema").as_deref(), Some("0"));
    let connect = include_str!("sqlite.rs");
    let connect = &connect[connect.find("pub(super) fn connect").unwrap()..];
    let first_read = connect.find("FROM sqlite_master").unwrap();
    assert!(connect.find("PRAGMA query_only = ON").unwrap() < first_read);
    assert!(connect.find("SQLITE_DBCONFIG_DEFENSIVE").unwrap() < first_read);
    assert!(connect.find("SQLITE_DBCONFIG_TRUSTED_SCHEMA").unwrap() < first_read);
}

#[test]
fn sqlite_never_creates_a_file_and_refuses_one_that_is_not_a_database() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone.db");
    assert_eq!(refused(&lite(&gone)).0, Stage::Connect);
    assert!(!gone.exists(), "opening made the file");
    let text = dir.path().join("words.db");
    std::fs::write(&text, b"not a database at all, only words written here").unwrap();
    assert_eq!(refused(&lite(&text)).0, Stage::Database);
    assert_eq!(
        std::fs::read(&text).unwrap(),
        b"not a database at all, only words written here"
    );
}

#[test]
fn sqlite_catalog_finds_the_old_server_tables_in_main() {
    let dir = tempfile::tempdir().unwrap();
    let s = session(&old_copy(dir.path()));
    assert_eq!(s.schema, "main");
    assert_eq!(
        s.tables,
        ["Counted", "Items", "MobItems", "Mobs", "ProductList"]
    );
    assert!(
        !s.tables.iter().any(|t| t.starts_with("sqlite_")),
        "SQLite's own tables"
    );
    let path = PathBuf::from("C:/copies/ps_gamedefs.db");
    assert_eq!(
        label(&lite(&path), None),
        format!("Connecting to {}", path.display())
    );
}

/// A first column that holds one value many times: the pages together hold each row once.
#[test]
fn sqlite_pages_hold_each_row_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    let db = Db::open(&path).unwrap();
    db.execute_batch(
        "DROP TABLE MobItems;
         CREATE TABLE MobItems (MobID INT, ItemOrder INT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 300)
           INSERT INTO MobItems SELECT 1 + i % 12, 301 - i FROM n;",
    )
    .unwrap();
    let mut s = session(&path);
    let rows: Vec<(i64, i64)> = (0..300)
        .step_by(7)
        .flat_map(|at| browse::page(&mut s, "MobItems", None, at, 7).unwrap().rows)
        .map(|r| {
            let n = |at: usize| r[at].as_deref().unwrap().parse().unwrap();
            (n(0), n(1))
        })
        .collect();
    assert_eq!(rows.len(), 300);
    assert!(rows.is_sorted_by(|a, b| a < b), "in order, none twice");
}

#[test]
fn sqlite_page_reads_every_value_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&old_copy(dir.path()));
    let page = browse::page(&mut s, "items", None, 0, 2).unwrap();
    assert_eq!(page.table, "Items");
    assert_eq!(page.total, 3);
    let names: Vec<&str> = page.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["ItemID", "ItemName", "Price", "Icon"]);
    let numbered: Vec<bool> = page.columns.iter().map(|c| c.identity).collect();
    assert_eq!(numbered, [true, false, false, false]);
    assert!(page.columns[3].is_binary());
    let some = |v: &str| Some(v.to_owned());
    assert_eq!(
        page.rows,
        [
            vec![some("1"), some("Sword"), some("100"), some("0A0B")],
            vec![some("2"), some("Shield"), None, None],
        ]
    );
    let found = browse::page(&mut s, "Items", Some(("itemname", " Bow's ")), 0, 10).unwrap();
    assert_eq!((found.total, found.rows[0][0].clone()), (1, some("3")));
    let last = browse::page(&mut s, "Items", None, 2, 10).unwrap();
    assert_eq!(last.rows.len(), 1);
    assert_eq!(last.rows[0][1], some("Bow's"));
    // A key of its own type, not the rowid: not numbered by the file.
    let mobs = browse::columns(&mut s, "Mobs").unwrap();
    assert!(mobs.iter().all(|c| !c.identity));
}

#[test]
fn sqlite_is_read_only_until_a_save_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    let mut s = session(&path);
    let target = Target::of(Engine::Sqlite, Engine::Sqlite, &s.schema);
    let columns = browse::columns(&mut s, "Items").unwrap();
    // The statement as a save builds it: the value shown is matched too, as text.
    let update = format!(
        "UPDATE {} SET {} = {} WHERE {} = {} AND {} = {}",
        target.table("Items"),
        target.name("Price"),
        browse::param(Engine::Sqlite, 1),
        target.name("ItemID"),
        browse::param(Engine::Sqlite, 2),
        super::script::text_of(&target, &columns[2]),
        super::script::text_param(Engine::Sqlite, 3),
    );
    let values = [Value::Int(150), Value::Int(1), Value::Text("100".into())];

    assert_eq!(s.write(&update, &values).unwrap_err().code, "read_only");
    assert!(
        s.link.execute(&update, &values).is_err(),
        "query_only refuses a write"
    );
    assert_eq!(price(&path, 1), Some(100));

    s.writing.store(true, std::sync::atomic::Ordering::SeqCst);
    s.transaction(Txn::Begin).unwrap();
    assert_eq!(s.write(&update, &values).unwrap(), 1);
    s.transaction(Txn::Rollback).unwrap();
    assert_eq!(price(&path, 1), Some(100), "rolled back");

    s.transaction(Txn::Begin).unwrap();
    assert_eq!(s.write(&update, &values).unwrap(), 1);
    // The value read before no longer matches: nothing is overwritten.
    assert_eq!(s.write(&update, &values).unwrap(), 0);
    s.transaction(Txn::Commit).unwrap();
    assert_eq!(price(&path, 1), Some(150));
    assert!(
        s.link.execute(&update, &values).is_err(),
        "read only again after the save"
    );
}

#[test]
fn sqlite_script_writes_values_in_outside_quotes_and_runs() {
    let params: Vec<Value> = (1..=10).map(Value::Int).collect();
    assert_eq!(
        inline(Engine::Sqlite, "?1, ?10, ?11", &params),
        "1, 10, ?11"
    );
    let text = "UPDATE \"main\".\"T?1\" SET \"a\" = ?1, b = '?2', [c?2] = ?3 WHERE d = ?2";
    let values = [Value::Text("it's".into()), Value::Int(7), Value::Null];
    assert_eq!(
        inline(Engine::Sqlite, text, &values),
        "UPDATE \"main\".\"T?1\" SET \"a\" = 'it''s', b = '?2', [c?2] = NULL WHERE d = 7"
    );

    // Every row of a table exported as a SQLite script, then run on an empty copy: the file numbers the rowid itself.
    let dir = tempfile::tempdir().unwrap();
    let mut s = session(&old_copy(dir.path()));
    let columns = browse::columns(&mut s, "Items").unwrap();
    let rows = browse::rows(&mut s, "Items", &columns[..3]).unwrap();
    let target = Target::of(Engine::Sqlite, Engine::Sqlite, &s.schema);
    let inserts = script::inserts(&target, "Items", &columns[..3], &rows).unwrap();
    let header = script::header("The rows of Items", "the copy", &target);
    assert!(header[1].contains("quoted literal"));
    let text = script::render(Engine::Sqlite, &header, &inserts).unwrap();
    assert!(text.contains(
        "BEGIN;\nINSERT INTO \"main\".\"Items\" (\"ItemName\", \"Price\") VALUES ('Sword', 100);\n"
    ));
    assert!(text.ends_with("COMMIT;\n"));
    let empty = Db::open_in_memory().unwrap();
    empty
        .execute_batch("CREATE TABLE Items (ItemID INTEGER PRIMARY KEY, ItemName TEXT, Price INT)")
        .unwrap();
    empty.execute_batch(&text).unwrap();
    let names: Vec<String> = empty
        .prepare("SELECT ItemName FROM Items ORDER BY ItemID")
        .unwrap()
        .query_map((), |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(names, ["Sword", "Shield", "Bow's"]);

    // A NUL in a text value is written by its number; PostgreSQL holds none.
    let nul = [Statement {
        text: "UPDATE t SET a = ?1".into(),
        params: vec![Value::Text("a\0b".into())],
    }];
    let db = Db::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE t (a TEXT); INSERT INTO t VALUES ('')")
        .unwrap();
    let text = script::render(Engine::Sqlite, &[], &nul).unwrap();
    assert!(!text.contains('\0'));
    db.execute_batch(&text).unwrap();
    let held: String = db.query_row("SELECT a FROM t", (), |r| r.get(0)).unwrap();
    assert_eq!(held, "a\0b");
    let refused = script::render(Engine::Postgres, &[], &nul).unwrap_err();
    assert_eq!(refused.code, "invalid_input");
    assert!(
        refused.message.contains("Row 1, \"a?b\""),
        "{}",
        refused.message
    );

    // A script for SQLite from another engine's database names the schema `main`.
    let other = Target::of(Engine::Postgres, Engine::Sqlite, "ps_gamedefs");
    assert_eq!(other.table("Items"), "\"main\".\"Items\"");
    let shown = Statement {
        text: "DELETE FROM t WHERE a = ?1".into(),
        params: vec![Value::Text("x".into())],
    }
    .shown(Engine::Sqlite);
    assert_eq!(shown, "DELETE FROM t WHERE a = ?1   -- ?1 = 'x'");
}

/// Connect as the Databases root runs it, with the app's own driver: the file is kept read only and browsed.
#[test]
fn sqlite_connects_through_the_studio_and_is_browsed() {
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    let (state, id) = opened(dir.path());
    let (ended, _, log) = run(&state, id, lite(&path), None, engine, vec![]);
    let words = ended.unwrap().unwrap();
    assert_eq!(
        words,
        format!(
            "Connected read only to {}: 5 tables in main, the old server's Items, Mobs, MobItems and ProductList \
             among them",
            path.display()
        )
    );
    assert!(
        log.contains(&format!("Connecting to {}", path.display())),
        "{log}"
    );
    let (kept, session) = super::opened(&state, id, 0).unwrap();
    assert_eq!(kept, lite(&path));
    let page = browse::page(&mut super::lock(&session), "Items", None, 0, 10).unwrap();
    assert_eq!(page.total, 3);
    drop(session);
    super::disconnect(&state, id).unwrap();
}

/// Who drops a grade, run by the database itself: the places that name it, by monster and place, with a monster
/// `Mobs` lacks, a place the game does not read left out, and a grade nobody drops.
#[test]
fn sqlite_finds_the_monsters_that_drop_a_grade() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    let db = Db::open(&path).unwrap();
    db.execute_batch(
        "DROP TABLE MobItems;
         CREATE TABLE MobItems (MobID INT, ItemOrder INT, Grade INT, DropRate INT);
         INSERT INTO Mobs VALUES (2, 'Wolf'), (10, 'Bear');
         INSERT INTO MobItems VALUES (10, 1, 55, 30), (2, 3, 55, 7), (2, 1, 55, 100), (2, 2, 5, 1), (9, 1, 55, 2),
           (2, 10, 55, 1), (2, 4, 0, 0);",
    )
    .unwrap();
    drop(db);
    let found: Vec<_> = (super::grades::droppers_in(&mut session(&path), 55).unwrap())
        .places
        .into_iter()
        .map(|d| (d.mob, d.name.unwrap_or_default(), d.place, d.rate))
        .collect();
    let row = |mob, name: &str, place, rate: &str| (mob, name.to_owned(), place, rate.to_owned());
    assert_eq!(
        found,
        [
            row(2, "Wolf", 1, "100"),
            row(2, "Wolf", 3, "7"),
            row(9, "", 1, "2"),
            row(10, "Bear", 1, "30"),
        ]
    );
    let none = super::grades::droppers_in(&mut session(&path), 7).unwrap();
    assert!(none.places.is_empty());
}

/// Of more drop places than the window shows the first 5,000 are read, by monster as a number, and told as not all;
/// every monster of them is named, however many questions that takes.
#[test]
fn sqlite_shows_the_first_5000_drop_places_of_a_grade() {
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    let db = Db::open(&path).unwrap();
    db.execute_batch(
        "DROP TABLE MobItems;
         CREATE TABLE MobItems (MobID INT, ItemOrder INT, Grade INT, DropRate INT);
         WITH RECURSIVE n(i) AS (SELECT 5001 UNION ALL SELECT i - 1 FROM n WHERE i > 1)
           INSERT INTO MobItems SELECT i, 1, 55, i FROM n;
         INSERT INTO Mobs SELECT MobID, 'M' || MobID FROM MobItems;",
    )
    .unwrap();
    let found = super::grades::droppers_in(&mut session(&path), 55).unwrap();
    assert!(found.more);
    assert!((found.places.iter().map(|d| d.mob)).eq(1..=5000));
    assert!((found.places.iter()).all(|d| d.name == Some(format!("M{}", d.mob))));

    db.execute_batch("DELETE FROM MobItems WHERE MobID = 7")
        .unwrap();
    let found = super::grades::droppers_in(&mut session(&path), 55).unwrap();
    assert_eq!((found.places.len(), found.more), (5000, false));
}

/// A skill level's damage and heal saved into a real database by the studio's own driver: the shown statement
/// runs, only the changed columns of the one level differ after it, and a row changed meanwhile is refused.
#[test]
fn sqlite_saves_a_skill_levels_damage_and_heal() {
    use super::skill::{self, Change};
    let _one = ONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().unwrap();
    let path = old_copy(dir.path());
    let sql = |text: &str| Db::open(&path).unwrap().execute_batch(text).unwrap();
    sql(
        "CREATE TABLE Skills (SkillID INT, SkillLevel INT, SkillName TEXT, SP INT, DamageHP INT, HealHP1 INT,
           PRIMARY KEY (SkillID, SkillLevel));
         INSERT INTO Skills VALUES (7, 1, 'Bite', 5, 10, 0), (7, 100, 'Wolf bite', 0, 300, NULL);",
    );
    let rows = || {
        let db = Db::open(&path).unwrap();
        let mut read = db
            .prepare("SELECT SkillLevel, SP, DamageHP, HealHP1 FROM Skills ORDER BY SkillLevel")
            .unwrap();
        read.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<(i64, i64, Option<i64>, Option<i64>)>>()
    };
    let (state, id) = opened(dir.path());
    (run(&state, id, lite(&path), None, engine, vec![]).0).unwrap();
    super::set_writing(&state, id, 0, true).unwrap();
    let changes = [("DamageHP", "350"), ("HealHP1", "25")].map(|(column, value)| Change {
        column: column.into(),
        value: value.into(),
    });
    let shown = || skill::plan(&state, id, 0, (7, 100), &changes, None).unwrap();
    let save = |token: &str| skill::save(&state, id, 0, (7, 100), &changes, token);

    let stale = shown();
    sql("UPDATE Skills SET DamageHP = 310 WHERE SkillLevel = 100");
    let refused = save(&stale.token).unwrap_err();
    assert!(
        refused.message.contains("changed since this save"),
        "{}",
        refused.message
    );
    assert_eq!(rows()[1], (100, 0, Some(310), None));

    let saved = save(&shown().token).unwrap();
    assert!(saved.script.unwrap().is_file());
    let after = [(1, 5, Some(10), Some(0)), (100, 0, Some(350), Some(25))];
    assert_eq!(rows(), after);
    super::disconnect(&state, id).unwrap();

    // The script kept beside it takes the save back, run by hand on the database itself.
    let undo = saved.undo.expect("a take-back script beside the save's");
    assert!(
        undo.file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with("-undo.sql")),
        "{undo:?}"
    );
    let back = std::fs::read_to_string(&undo).unwrap();
    assert!(!back.contains("NOT taken back"), "{back}");
    // A row changed since the save is left alone, all of it.
    sql("UPDATE Skills SET HealHP1 = 26 WHERE SkillLevel = 100");
    sql(&back);
    assert_eq!(rows()[1], (100, 0, Some(350), Some(26)));
    // As the save left it, it goes back to what the save replaced: 310, and the NULL a NULL again.
    sql("UPDATE Skills SET HealHP1 = 25 WHERE SkillLevel = 100");
    assert_eq!(rows(), after);
    sql(&back);
    let before = [(1, 5, Some(10), Some(0)), (100, 0, Some(310), None)];
    assert_eq!(rows(), before);
    // Run twice, it changes nothing more.
    sql(&back);
    assert_eq!(rows(), before);
}
