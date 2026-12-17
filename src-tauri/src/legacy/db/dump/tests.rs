//! The whole database as files, through the studio's own commands on SQLite files: every value comes back, a file that
//! fails keeps nothing, and what cannot be kept is refused by name.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::MutexGuard;
use std::sync::atomic::AtomicBool;

use rusqlite::Connection as Db;
use zeroize::Zeroizing;

use super::super::tests::{ONE, opened};
use super::super::{
    Connector, Security, Value, browse, connect, disconnect, engine, lock, opened as open_one,
    script,
};
use super::{Against, Dumped, Form, Request, Whole, differences, dump, info};
use crate::error::CommandResult;
use crate::legacy::setup::{Connection, Engine, setup_of};
use crate::state::AppState;

/// The studio with a client open, one test at a time.
pub(super) struct Studio {
    pub state: AppState,
    pub id: u64,
    pub dir: tempfile::TempDir,
    _one: MutexGuard<'static, ()>,
}

impl Studio {
    pub(super) fn new() -> Self {
        let one = ONE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = tempfile::tempdir().unwrap();
        let (state, id) = opened(dir.path());
        Self {
            state,
            id,
            dir,
            _one: one,
        }
    }

    pub(super) fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Connects to `connection`; its index.
    pub(super) fn connect(
        &self,
        connection: &Connection,
        password: Option<&str>,
        by: Connector,
    ) -> usize {
        connect(
            &self.state,
            self.id,
            connection.clone(),
            password.map(|p| Zeroizing::new(p.to_owned())),
            by,
            Security::Checked,
            &AtomicBool::new(false),
            |_| {},
            || {},
        )
        .unwrap()
        .unwrap();
        let known = setup_of(&self.state, self.id).unwrap().connections;
        (known.iter().position(|c| &c.connection == connection)).unwrap()
    }

    pub(super) fn file(&self, path: &Path) -> usize {
        self.connect(&lite(path), None, engine)
    }

    fn save(
        &self,
        index: usize,
        against: Option<Against>,
        target: Form,
        each: bool,
        path: &Path,
    ) -> CommandResult<Dumped> {
        let request = Request {
            what: against.map_or(Whole::Full, |_| Whole::Changes),
            against,
            target,
            each,
        };
        dump(&self.state, self.id, index, request, path)
    }

    /// The whole database of connection `index` for `target`, as `name`.
    pub(super) fn full(&self, index: usize, target: Form, name: &str) -> CommandResult<Dumped> {
        self.save(index, None, target, false, &self.path(name))
    }

    pub(super) fn changes(
        &self,
        index: usize,
        against: Against,
        target: Form,
        name: &str,
    ) -> CommandResult<Dumped> {
        self.save(index, Some(against), target, false, &self.path(name))
    }

    /// A file a table, into a new folder of the test's.
    pub(super) fn each(
        &self,
        index: usize,
        against: Option<Against>,
        target: Form,
    ) -> CommandResult<Dumped> {
        self.save(index, against, target, true, self.dir.path())
    }

    pub(super) fn differences(&self, index: usize, against: Against) -> super::Changes {
        differences(&self.state, self.id, index, against).unwrap()
    }

    /// What an unfinished save left in the test's folder.
    pub(super) fn leftovers(&self) -> Vec<String> {
        let names = std::fs::read_dir(self.dir.path()).unwrap();
        (names.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()))
            .filter(|n| n.contains(".part"))
            .collect()
    }
}

impl Drop for Studio {
    fn drop(&mut self) {
        let _ = disconnect(&self.state, self.id);
    }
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

/// The least the studio takes for the old server's database.
pub(super) const OLD: &str = "
    CREATE TABLE Items (RowID INTEGER PRIMARY KEY, ItemID INT NOT NULL, ItemName VARCHAR(32), Grade INT);
    CREATE UNIQUE INDEX IX_Items ON Items (ItemID);
    CREATE TABLE Mobs (MobID INT NOT NULL PRIMARY KEY, MobName VARCHAR(32), HP INT DEFAULT 100);
    CREATE TABLE MobItems (MobID INT NOT NULL, ItemOrder INT NOT NULL, Grade INT, PRIMARY KEY (MobID, ItemOrder));
    CREATE TABLE ProductList (ProductCode VARCHAR(20) NOT NULL PRIMARY KEY, BuyCost INT);
    INSERT INTO Items VALUES (1, 1001, 'Sword', 5), (2, 1002, 'Axe', 6), (7, 1003, '칼 🗡', NULL);
    INSERT INTO Mobs VALUES (1, 'Wolf', 100), (2, 'Bear', 65536);
    INSERT INTO MobItems VALUES (1, 1, 5), (1, 2, 6), (2, 1, 5);
    INSERT INTO ProductList VALUES ('A1', 10), ('a1', 20);";

/// Every value a script could change without a word.
const ODD: &str = "
    CREATE TABLE Odd (id INT NOT NULL PRIMARY KEY, name VARCHAR(200), big BIGINT, score FLOAT, price DECIMAL(19,4),
      raw VARBINARY(8), made DATETIME, flag BIT, bare);
    INSERT INTO Odd VALUES
     (1, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
     (2, '', 0, 0.0, 0, X'', '2009-01-01 00:00:00.003', 0, 1),
     (3, 'it''s \"q\" \\ back', 65536, 0.1, 1.5, X'00FF0A', '2026-12-16 23:59:59', 1, 2),
     (4, 'a' || char(13,10) || 'GO' || char(13,10) || 'b' || char(10) || 'GO' || char(10), 4294967295, 1e300,
       -0.0001, X'0102030405060708', NULL, 1, 3),
     (5, '$(x) $$ $studio$ :r ?1 $1 @P1 -- /* ', 9223372036854775807, -2.2250738585072014e-308, 99999999.9999, X'FF',
       NULL, NULL, 4),
     (6, '한국어 텍스트 ' || char(9) || ' é 🗡', -9223372036854775808, 0.30000000000000004, 12, NULL, NULL, 0, 5),
     (7, ' spaces  ', 1, 123456789012345.67, 1, NULL, NULL, 0, 6),
     (8, 'a' || char(0) || 'b' || char(26) || 'c', 2, 5e-324, 1, NULL, NULL, 0, 7),
     (9, 'GO', 3, 16777217.0, 1, NULL, NULL, 0, 8);";

pub(super) fn made(path: &Path, sql: &str) {
    Db::open(path).unwrap().execute_batch(sql).unwrap();
}

fn texts(db: &Db, asked: &str) -> Vec<String> {
    let mut asked = db.prepare(asked).unwrap();
    let rows = asked.query_map((), |r| r.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

/// Every row of every table (the studio's own copies aside), each value with how SQLite holds it, floats by their bits.
pub(super) fn held(path: &Path) -> Vec<String> {
    let db = Db::open(path).unwrap();
    let mut out = Vec::new();
    let names = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'studio%' ORDER BY name";
    for name in texts(&db, names) {
        let mut rows = db
            .prepare(&format!("SELECT * FROM \"{name}\" ORDER BY _rowid_"))
            .unwrap();
        let width = rows.column_count();
        let mut rows = rows.query(()).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let values: Vec<String> = (0..width)
                .map(|i| match row.get_ref(i).unwrap() {
                    rusqlite::types::ValueRef::Real(r) => format!("{:016X}", r.to_bits()),
                    other => format!("{other:?}"),
                })
                .collect();
            out.push(format!("{name}: {}", values.join(" | ")));
        }
    }
    out
}

pub(super) fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_sqlite_script_gives_back_every_value() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(&source, ODD);
    let at = s.file(&source);
    let known = info(&s.state, s.id, at).unwrap();
    assert_eq!(
        known.tables,
        ["Items", "MobItems", "Mobs", "Odd", "ProductList"]
    );
    assert!(!known.has_original);

    let done = s.full(at, Form::Sqlite, "all.sql").unwrap();
    assert_eq!((done.files, done.tables, done.rows), (1, 5, 19));
    let script = text(&done.path);
    assert!(!script.contains(['\r', '\0', '\u{1A}']) && !script.lines().any(|l| l == "GO"));
    let copy = s.path("copy.db");
    made(&copy, &script);
    assert_eq!(held(&copy), held(&source));
    // The same tables too: types, keys, indexes, defaults.
    let shape = |path: &Path| {
        let asked = "SELECT m.name || ' ' || x.name || ' ' || x.type || ' ' || x.\"notnull\" || ' ' || x.pk || ' ' || \
                     coalesce(x.dflt_value, '-') FROM sqlite_master m JOIN pragma_table_info(m.name) x WHERE m.type = \
                     'table' UNION ALL SELECT m.name || ' ' || l.\"unique\" FROM sqlite_master m JOIN \
                     pragma_index_list(m.name) l WHERE m.type = 'table' ORDER BY 1";
        let found = texts(&Db::open(path).unwrap(), asked);
        // The studio's own words for a type: `numeric` is SQLite's `decimal`.
        let same = |t: &String| t.to_lowercase().replace("decimal", "numeric");
        found.iter().map(same).collect::<Vec<_>>()
    };
    assert_eq!(shape(&copy), shape(&source));

    // On a database that has the tables it fails, and nothing of it stays.
    let db = Db::open(&copy).unwrap();
    assert!(db.execute_batch(&script).is_err());
    drop(db);
    assert_eq!(held(&copy), held(&source));
}

#[test]
fn a_database_file_holds_every_value_and_the_studio_opens_it() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(&source, ODD);
    let at = s.file(&source);
    let done = s.full(at, Form::Database, "saved.db").unwrap();
    assert_eq!((done.files, done.tables, done.rows), (1, 5, 19));
    assert_eq!(held(&done.path), held(&source));
    assert!(s.leftovers().is_empty());

    let saved = s.file(&done.path);
    let known = info(&s.state, s.id, saved).unwrap();
    assert!(known.has_original);
    assert_eq!(known.tables.len(), 5);
    let (_, session) = open_one(&s.state, s.id, saved).unwrap();
    let mut session = lock(&session);
    assert!(!session.tables.iter().any(|t| t.starts_with("studio")));
    let page = browse::page(&mut session, "Items", None, 0, 10).unwrap();
    assert_eq!(page.total, 3);
    assert!(page.columns[0].identity && page.columns[1].is_int());
    drop(session);
    assert!(s.differences(saved, Against::Original).tables.is_empty());

    // Not over the file that is open, and not under a name the studio would refuse.
    let refused = |name: &str| s.full(at, Form::Database, name).unwrap_err().message;
    assert!(refused("saved.db").contains("is open as a database connection"));
    std::fs::write(s.path("busy.db-wal"), b"x").unwrap();
    assert!(refused("busy.db").contains("Another program"));
    assert!(refused("no/such/x.db").contains("not in a folder"));
}

#[test]
fn a_file_a_table_goes_into_a_new_folder() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(
        &source,
        "CREATE TABLE \"a/b:c\" (x INT); INSERT INTO \"a/b:c\" VALUES (1);",
    );
    let at = s.file(&source);
    let done = s.each(at, None, Form::Sqlite).unwrap();
    let folder = done.path.file_name().unwrap().to_string_lossy();
    assert!(folder.starts_with("old-sqlite-full-20"), "{folder}");
    let mut names: Vec<String> = std::fs::read_dir(&done.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let wanted = ["a_b_c", "Items", "MobItems", "Mobs", "ProductList"];
    let wanted: Vec<String> = (1..)
        .zip(wanted)
        .map(|(n, t)| format!("0{n}-{t}.sql"))
        .collect();
    assert_eq!(names, wanted);
    let copy = s.path("copy.db");
    for name in names {
        made(&copy, &text(&done.path.join(name)));
    }
    assert_eq!(held(&copy), held(&source));
    let again = s.each(at, None, Form::Sqlite).unwrap_err();
    assert!(again.message.contains("not empty"), "{}", again.message);
    assert!(s.leftovers().is_empty());
}

/// A table without a key keeps the order its rows were put in, more of them than a page holds, beside a column that is
/// itself named `RowID`.
#[test]
fn rows_without_a_key_keep_their_order() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(
        &source,
        "CREATE TABLE Log (RowID INT, what TEXT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 4500)
           INSERT INTO Log SELECT (i * 7919) % 100, 'r' || i FROM n;",
    );
    let at = s.file(&source);
    let done = s.full(at, Form::Database, "saved.db").unwrap();
    assert_eq!(done.rows, 10 + 4500);
    assert_eq!(held(&done.path), held(&source));
}

#[test]
fn what_cannot_be_kept_is_refused_by_table_row_and_column() {
    use Form::{Postgres, SqlServer, Sqlite};
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    let at = s.file(&source);
    let utf8 = "(1, 'a'), (2, CAST(X'B0A1' AS TEXT))";
    let cases = [
        (
            "INT",
            "(1, 5), (2, 'abc')",
            SqlServer,
            "row 2 (k 2), v: \"abc\"",
        ),
        (
            "TEXT",
            "(1, 'a' || char(0))",
            Postgres,
            "row 1 (k 1), v: it holds a NUL",
        ),
        (
            "TEXT",
            "(1, 'a'), (2, X'00')",
            Sqlite,
            "row 2, v: it holds bytes",
        ),
        (
            "BLOB",
            "(1, X'00'), (2, 'a')",
            Sqlite,
            "row 2, v: it holds a number or a text",
        ),
        ("TEXT", utf8, Sqlite, "row 2, v: its letters are not UTF-8"),
        (
            "",
            "(1, 1), (2, 'a')",
            Sqlite,
            "row 2, v: its column has no type",
        ),
        (
            "DECIMAL(10,2)",
            "(1, 1.234)",
            Postgres,
            "row 1 (k 1), v: 1.234 has more digits",
        ),
        (
            "FLOAT",
            "(1, 9e999)",
            SqlServer,
            "row 1 (k 1), v: inf is a number SQL Server cannot hold",
        ),
        (
            "INT",
            "(NULL, 1)",
            Postgres,
            "row 1 (k NULL), k: it is empty (NULL), which a key cannot be",
        ),
    ];
    for (column, rows, to, words) in cases {
        let table = format!(
            "CREATE TABLE Bad (k INT PRIMARY KEY, v {column}); INSERT INTO Bad VALUES {rows};"
        );
        made(&source, &table);
        let e = s.full(at, to, "out.sql").unwrap_err();
        assert!(
            e.message.contains(&format!("Bad, {words}")),
            "{}",
            e.message
        );
        made(&source, "DROP TABLE Bad;");
    }
    assert!(!s.path("out.sql").exists() && s.leftovers().is_empty());

    made(&source, "CREATE TABLE Bad (\"$(x)\" INT);");
    let e = s.full(at, SqlServer, "out.sql").unwrap_err();
    assert!(e.message.contains("cannot carry"), "{}", e.message);
    // Nothing was begun that the next read would find: the connection still answers.
    made(&source, "DROP TABLE Bad;");
    s.full(at, SqlServer, "out.sql").unwrap();
}

/// The file a save replaces stays until the new one is whole.
#[test]
fn a_save_that_fails_leaves_the_file_that_was_there() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(
        &source,
        "CREATE TABLE Z (v INT); INSERT INTO Z VALUES ('x');",
    );
    let at = s.file(&source);
    std::fs::write(s.path("out.sql"), "before").unwrap();
    assert!(s.full(at, Form::Postgres, "out.sql").is_err());
    assert_eq!(text(&s.path("out.sql")), "before");
    assert!(s.leftovers().is_empty());
    made(&source, "DROP TABLE Z;");
    s.full(at, Form::Postgres, "out.sql").unwrap();
    let script = text(&s.path("out.sql"));
    let first = "SET client_encoding = 'UTF8';\n-- The whole database, 4 tables, from old,";
    assert!(script.starts_with(first), "{script}");
}

/// Declared whole numbers as wide as their values need, and the notes say it.
#[test]
fn a_column_holds_what_its_values_need_in_another_engine() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(
        &source,
        "CREATE TABLE Wide (a TINYINT, b TINYINT, c INT, d VARCHAR(2), e DATETIME, f DATETIME);
         INSERT INTO Wide VALUES (255, 256, 4294967295, 'long', '2026-12-16', 'soon');",
    );
    let at = s.file(&source);
    let done = s.full(at, Form::SqlServer, "out.sql").unwrap();
    let script = text(&done.path);
    for line in [
        "  [a] tinyint,",
        "  [b] smallint,",
        "  [c] bigint,",
        "  [d] nvarchar(max),",
        "  [e] datetime,",
        "  [f] nvarchar(max)\n",
    ] {
        assert!(script.contains(line), "{line}");
    }
    let wider = done.notes.iter().filter(|n| n.contains("wider type"));
    assert_eq!(wider.count(), 4, "{:?}", done.notes);
}

#[test]
fn views_triggers_and_foreign_keys_are_named() {
    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(
        &source,
        "CREATE VIEW Seen AS SELECT 1 AS x;
         CREATE TABLE Child (MobID INT REFERENCES Mobs(MobID), twice INT AS (MobID * 2));
         CREATE TRIGGER Tick AFTER INSERT ON Child BEGIN SELECT 1; END;
         INSERT INTO Child VALUES (2);",
    );
    let at = s.file(&source);
    let done = s.full(at, Form::Sqlite, "out.sql").unwrap();
    let script = text(&done.path);
    for words in [
        "Left out: views (Seen)",
        "Left out: triggers (Tick)",
        "Left out: foreign keys (Child to Mobs)",
        "Child.twice is worked out by the database",
    ] {
        let told = done.notes.iter().any(|n| n.starts_with(words));
        assert!(told, "{words}: {:?}", done.notes);
        assert!(script.contains(&format!("-- {words}")), "{words}");
    }
    made(&s.path("copy.db"), &script);
    let copy = held(&s.path("copy.db"));
    let child = "Child: Integer(2) | Integer(4)".to_owned();
    assert!(copy.contains(&child), "{copy:?}");
}

/// The window's words, as the front end sends and reads them.
#[test]
fn the_window_and_the_studio_spell_the_same() {
    let request = |json: &str| serde_json::from_str::<Request>(json).unwrap();
    let r = request(
        r#"{"what":"changes","against":{"kind":"connection","index":2},"target":"sqlServer","each":true}"#,
    );
    assert_eq!(r.against, Some(Against::Connection { index: 2 }));
    assert_eq!(
        (r.what, r.target, r.each),
        (Whole::Changes, Form::SqlServer, true)
    );
    let r = request(r#"{"what":"full","against":null,"target":"database","each":false}"#);
    assert_eq!(
        (r.what, r.against, r.target),
        (Whole::Full, None, Form::Database)
    );
    let r = request(
        r#"{"what":"changes","against":{"kind":"original"},"target":"postgres","each":false}"#,
    );
    assert_eq!(
        (r.against, r.target),
        (Some(Against::Original), Form::Postgres)
    );
    let info = super::Info {
        database: "d".into(),
        engine: Engine::Postgres,
        tables: vec![],
        has_original: true,
    };
    assert_eq!(serde_json::to_value(info).unwrap()["hasOriginal"], true);

    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    let at = s.file(&source);
    let refused = |against: Against, target: Form| {
        let e = s.changes(at, against, target, "x.sql").unwrap_err();
        e.message
    };
    assert!(refused(Against::Original, Form::Database).contains("choose a SQL script"));
    assert!(refused(Against::Original, Form::Sqlite).contains("not a file the studio saved"));
    let itself = Against::Connection { index: at };
    assert!(refused(itself, Form::Sqlite).contains("not with itself"));
}

/// The pages, a save and the script of one table take a type with a length as an unknown one, as they did before whole
/// databases were saved; only the studio's own words for a type in its files are known with theirs.
#[test]
fn a_files_types_with_a_length_are_known_only_in_the_studios_own_words() {
    let of = |kind: &str| browse::DbColumn {
        name: "v".into(),
        kind: kind.into(),
        identity: false,
    };
    for kind in ["INT", "tinyint", "BIGINT"] {
        assert!(of(kind).is_int(), "{kind}");
    }
    for kind in [
        "BLOB",
        "VarBinary",
        "timestamp",
        "blob varbinary(8)",
        "blob binary(4)",
    ] {
        assert!(of(kind).is_binary(), "{kind}");
    }
    for kind in [
        "INT(11)",
        "TINYINT(1)",
        "VARBINARY(8)",
        "BLOB(16)",
        "varchar(32)",
        "timestamp(3) without time zone",
        "text money",
    ] {
        assert!(!of(kind).is_int() && !of(kind).is_binary(), "{kind}");
    }
    let value = |kind: &str, text: &str| script::value_of(&of(kind), Some(text));
    assert!(value("TINYINT", "300").is_err() && value("numeric", "x").is_err());
    assert!(value("text numeric(19,4)", "x").is_err());
    for (kind, text) in [
        ("TINYINT(1)", "300"),
        ("INT(11)", "x"),
        ("NUMERIC(9,2)", "x"),
    ] {
        assert_eq!(value(kind, text).unwrap(), Value::Text(text.into()));
    }
    let target = script::Target::of(Engine::Sqlite, Engine::Sqlite, "main");
    let exported = |kind: &str| {
        let rows = [vec![Some("a".to_owned())]];
        script::inserts(&target, "T", &[of(kind)], &rows).is_ok()
    };
    assert!(exported("VARBINARY(8)") && exported("BLOB(16)"));
    assert!(!exported("BLOB") && !exported("blob varbinary(8)"));

    let s = Studio::new();
    let source = s.path("old.db");
    made(&source, OLD);
    made(
        &source,
        "CREATE TABLE P (v text numeric(19,4)); CREATE TABLE W (v VARCHAR(9));
         INSERT INTO P VALUES ('10.5'), ('9'), ('-1'), ('100'); INSERT INTO W SELECT v FROM P;",
    );
    let at = s.file(&source);
    let (_, session) = open_one(&s.state, s.id, at).unwrap();
    let mut session = lock(&session);
    let mut sorted = |table: &str| {
        let page = browse::page(&mut session, table, None, 0, 10).unwrap();
        let cells = page.rows.iter().map(|r| r[0].clone().unwrap_or_default());
        cells.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(sorted("P"), "-1 9 10.5 100");
    assert_eq!(sorted("W"), "-1 10.5 100 9");
}

/// What a file holds beyond its declared types gets a column that keeps it, or is named with its table and column.
#[test]
fn values_a_column_would_change_get_a_wider_one_or_a_note() {
    let s = Studio::new();
    let path = s.path("old.db");
    made(&path, OLD);
    made(
        &path,
        "CREATE TABLE T (id INT NOT NULL PRIMARY KEY, a DATETIME, b DATETIME, c DATETIME, d TIMESTAMP, e NUMERIC(40,2),
           f CHAR(5), g BINARY(4), h FLOAT(24), i TIME(0), j DATETIMEOFFSET);
         INSERT INTO T VALUES (1, '2026-12-16 00:00:00.123456', '2026-12-16 00:00:00.124', '2026-12-16 00:00:00.123',
           '2026-12-16 00:00:00.1234567', '1.5', 'ab', X'0102', 0.1, '01:02:03.25', '2026-12-16 00:00:00+09:00');",
    );
    let at = s.file(&path);
    let wider = |c: &str| format!("T.{c} gets a wider type");
    let told = |notes: &[String], words: &str| notes.iter().any(|n| n.starts_with(words));

    let done = s.full(at, Form::SqlServer, "mssql.sql").unwrap();
    let script = text(&done.path);
    for line in [
        "  [a] datetime2(6),",
        "  [b] datetime2(3),",
        "  [c] datetime,",
        "  [d] datetime2(7),",
        "  [e] nvarchar(max),",
        "  [f] nvarchar(5),",
        "  [g] varbinary(4),",
        "  [h] float,",
        "  [i] time(2),",
        "  [j] datetimeoffset(7)",
        "N'2026-12-16T00:00:00.123456', N'2026-12-16T00:00:00.124', N'2026-12-16T00:00:00.123'",
    ] {
        assert!(script.contains(line), "{line}\n{script}");
    }
    for words in [&wider("a"), &wider("b"), &wider("d"), &wider("i")] {
        assert!(told(&done.notes, words), "{words}: {:?}", done.notes);
    }
    assert!(told(&done.notes, "T.e (NUMERIC(40,2)) goes as its digits"));
    assert!(!told(&done.notes, "T.c") && !told(&done.notes, "T.j"));

    let done = s.full(at, Form::Postgres, "pg.sql").unwrap();
    let script = text(&done.path);
    for line in [
        "\"a\" timestamp,",
        "\"b\" timestamp(3),",
        "\"d\" timestamp,",
        "\"f\" varchar(5),",
        "\"h\" double precision,",
    ] {
        assert!(script.contains(line), "{line}\n{script}");
    }
    assert!(told(&done.notes, "T.d: times are kept only"));
    assert!(told(
        &done.notes,
        "T.j keeps its moments, not the time zone"
    ));
    assert!(!told(&done.notes, "T.b"));
}

/// A digit of a second changed in a file is a change, and for a server that cannot hold it, it is named.
#[test]
fn a_time_changed_by_less_than_its_column_holds_is_not_passed_over() {
    let s = Studio::new();
    let path = s.path("old.db");
    let time = |t: &str| {
        format!(
            "CREATE TABLE T (id INT NOT NULL PRIMARY KEY, made DATETIME); INSERT INTO T VALUES (1, '2026-12-16 {t}');"
        )
    };
    made(&path, OLD);
    made(&path, &time("00:00:00.123"));
    let at = s.file(&path);
    let saved = s.full(at, Form::Database, "saved.db").unwrap().path;
    made(&saved, "UPDATE T SET made = '2026-12-16 00:00:00.1235'");
    let file = s.file(&saved);
    let found = s.differences(file, Against::Original).tables;
    assert_eq!((found.len(), found[0].changed), (1, 1));
    let diff = s.changes(file, Against::Original, Form::Sqlite, "lite.sql");
    assert!(text(&diff.unwrap().path).contains(".1235'"));
    let diff = s.changes(file, Against::Original, Form::SqlServer, "ms.sql");
    let notes = diff.unwrap().notes;
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("T.made: times are kept only")),
        "{notes:?}"
    );
}
