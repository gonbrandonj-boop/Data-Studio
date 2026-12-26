//! The files on a real PostgreSQL, one of the test's own: with `STUDIO_PG_BIN` set it makes a cluster in a folder of
//! its own, on a free port of this PC only, and takes both away again. Unset: skipped.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::super::engine;
use super::tests::{Studio, text};
use super::{Against, Form};
use crate::legacy::setup::{Connection, Engine};

pub(super) struct Server {
    bin: PathBuf,
    dir: tempfile::TempDir,
    port: u16,
}

impl Server {
    pub(super) fn start() -> Option<Self> {
        let Some(bin) = std::env::var_os("STUDIO_PG_BIN") else {
            eprintln!("STUDIO_PG_BIN is not set: the real PostgreSQL check is skipped");
            return None;
        };
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        let server = Self {
            bin: bin.into(),
            dir: tempfile::tempdir().unwrap(),
            port,
        };
        let mut made = Command::new(server.bin.join("initdb"));
        made.args("-U test -A trust -E UTF8 --no-locale -N -D".split(' '));
        let made = made.arg(server.dir.path().join("data")).output().unwrap();
        assert!(made.status.success());
        drop(free);
        let options = format!("-p {port} -c listen_addresses=127.0.0.1");
        assert!(server.control(&["-w", "-o", &options, "start"]));
        let version = server.ask("postgres", "SHOW server_version").unwrap();
        eprintln!("PostgreSQL {version} of the test's own, port {port}");
        Some(server)
    }

    /// The server keeps the handles of what starts it: none is a pipe to wait for.
    fn control(&self, args: &[&str]) -> bool {
        let mut control = Command::new(self.bin.join("pg_ctl"));
        control.arg("-D").arg(self.dir.path().join("data"));
        control.arg("-l").arg(self.dir.path().join("log"));
        control.args(args).stdin(Stdio::null());
        control.stdout(Stdio::null()).stderr(Stdio::null());
        control.status().unwrap().success()
    }

    /// psql as a script's header says to run it, on a PC whose console is not UTF-8.
    fn psql(&self, database: &str, args: &[&str]) -> Result<String, String> {
        let port = self.port.to_string();
        let mut psql = Command::new(self.bin.join("psql"));
        psql.args(["-X", "-q", "-At", "-h", "127.0.0.1", "-U", "test"]);
        psql.args(["-p", &port, "-d", database]).args(args);
        let done = psql.env("PGCLIENTENCODING", "WIN1252").output().unwrap();
        match done.status.success() {
            true => Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned()),
            false => Err(String::from_utf8_lossy(&done.stderr).into_owned()),
        }
    }

    pub(super) fn run(&self, database: &str, file: &Path) -> Result<String, String> {
        let file = file.to_str().unwrap();
        self.psql(database, &["-v", "ON_ERROR_STOP=1", "-f", file])
    }

    pub(super) fn ask(&self, database: &str, sql: &str) -> Result<String, String> {
        let file = self.dir.path().join("ask.sql");
        std::fs::write(&file, format!("SET client_encoding = 'UTF8';\n{sql};")).unwrap();
        self.run(database, &file)
    }

    pub(super) fn create(&self, database: &str) {
        self.ask("postgres", &format!("CREATE DATABASE {database}"))
            .unwrap();
    }

    /// Every value of every table of `schema`, as PostgreSQL itself writes them.
    fn rows(&self, database: &str, schema: &str) -> String {
        let tables = format!(
            "SELECT relname FROM pg_class WHERE relnamespace = '{schema}'::regnamespace AND relkind IN ('r', 'p') AND \
             NOT relispartition ORDER BY relname COLLATE \"C\""
        );
        let mut out = String::new();
        for table in self.ask(database, &tables).unwrap().lines() {
            let rows = format!(
                "SELECT t::text FROM {schema}.\"{table}\" t ORDER BY t::text COLLATE \"C\""
            );
            let rows = self.ask(database, &rows).unwrap();
            out.push_str(&format!("== {table}\n{rows}\n"));
        }
        out
    }

    /// The columns, keys and indexes of `schema`.
    fn shape(&self, database: &str, schema: &str) -> String {
        let columns = format!(
            "SELECT c.relname, row_number() OVER (PARTITION BY c.relname ORDER BY a.attnum), a.attname, format_type(a.atttypid, a.atttypmod), a.attnotnull, a.attidentity, \
             pg_get_expr(d.adbin, d.adrelid) FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid LEFT JOIN \
             pg_attrdef d ON d.adrelid = c.oid AND d.adnum = a.attnum WHERE c.relnamespace = '{schema}'::regnamespace \
             AND c.relkind = 'r' AND a.attnum > 0 AND NOT a.attisdropped ORDER BY 1, 2"
        );
        let indexes =
            format!("SELECT indexdef FROM pg_indexes WHERE schemaname = '{schema}' ORDER BY 1");
        [columns, indexes]
            .map(|sql| self.ask(database, &sql).unwrap())
            .join("\n")
    }

    pub(super) fn connection(&self, database: &str) -> Connection {
        Connection {
            engine: Engine::Postgres,
            host: "127.0.0.1".into(),
            port: self.port,
            database: database.into(),
            user: "test".into(),
        }
    }

    /// Connects the studio to `database`; the cluster asks for no password, the studio always for one.
    fn open(&self, s: &Studio, database: &str) -> usize {
        s.connect(&self.connection(database), Some("not asked"), engine)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let stopped = self.control(&["-m", "immediate", "-w", "stop"]);
        eprintln!("stopped: {stopped}");
    }
}

/// An old server on PostgreSQL, with every value a file could change without a word.
const OLD: &str = r#"
CREATE SCHEMA old;
SET search_path = old;
CREATE TABLE items (rowid integer GENERATED BY DEFAULT AS IDENTITY, itemid integer NOT NULL PRIMARY KEY,
  itemname varchar(32), grade smallint NOT NULL DEFAULT 0);
CREATE INDEX items_grade ON items (grade, itemname);
CREATE TABLE mobs (mobid integer PRIMARY KEY, mobname varchar(32) UNIQUE, hp bigint DEFAULT 100);
CREATE TABLE mobitems (mobid integer, itemorder smallint, grade integer, PRIMARY KEY (mobid, itemorder));
CREATE TABLE productlist (productcode varchar(20) PRIMARY KEY, buycost integer);
INSERT INTO items (rowid, itemid, itemname, grade) VALUES (1, 1001, 'Sword', 5), (2, 1002, 'Axe', 6),
  (40, 1003, '칼 🗡', 0);
SELECT setval('items_rowid_seq', 56);
CREATE SCHEMA elsewhere;
CREATE TABLE elsewhere.kept (x integer);
INSERT INTO mobs VALUES (1, 'Wolf', 100), (2, 'Bear', 9223372036854775807), (3, NULL, NULL);
INSERT INTO mobitems VALUES (1, 1, 65536), (1, 2, -2147483648), (2, 1, NULL);
INSERT INTO productlist VALUES ('A1', 10), ('a1', 20);
CREATE TABLE "Odd" (id integer PRIMARY KEY, "Text" text, big bigint, score double precision, small real,
  price numeric(19,4), any_number numeric, raw bytea, made timestamp(3), far timestamp, day date, at time,
  zoned timestamptz, flag boolean, code uuid, fixed char(5), list integer[], doc jsonb, gone boolean DEFAULT true,
  twice bigint GENERATED ALWAYS AS (big / 2) STORED);
ALTER TABLE "Odd" DROP COLUMN gone;
INSERT INTO "Odd" VALUES (1);
INSERT INTO "Odd" VALUES
 (2, '', 0, 0, 0, 0, 0, '', '2009-01-01', '2009-01-01 00:00:00.000001', '0001-01-01', '00:00', '2026-12-16 23:00+09',
  false, '00000000-0000-0000-0000-000000000000', '', '{}', '{}'),
 (3, E'it''s "q" \\ back', 65536, 0.1, 0.1, 1.5, 123456789012345678901234567890.12345, '\x00ff0a',
  '2026-12-16 23:59:59.997', '2026-12-16 23:59:59.999999', '9999-12-31', '23:59:59.999999', '2026-12-16 00:00+00',
  true, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', 'ab', '{1,NULL,3}', '{"a": "b\nc"}'),
 (4, E'a\r\nGO\r\nb\nGO\n', 4294967295, 1e300, 3.4e38, -0.0001, -1e-20, '\x1a', NULL, 'infinity', '-infinity', NULL,
  'infinity', NULL, NULL, 'a b  ', NULL, NULL),
 (5, '$(x) $$ $studio$ :r ?1 $1 @P1 :name -- /* \q', -9223372036854775808, 'NaN', '-Infinity', 99999999.9999, 'NaN',
  NULL, NULL, '0044-03-15 12:00:00 BC', NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
 (6, E'한국어 텍스트 \t é 🗡 \x01\x1a', 9223372036854775807, 0.30000000000000004, 16777216, 1, 1, NULL, NULL, NULL,
  NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL),
 (7, ' spaces  ', 1, 5e-324, 1.4e-45, 1, 1, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL);
CREATE TABLE nokey (a integer, b text);
INSERT INTO nokey SELECT n % 100, 'r' || n FROM generate_series(1, 4500) n;
INSERT INTO nokey VALUES (1, NULL), (1, NULL);
CREATE VIEW "한 view" AS SELECT 1 AS one;
"#;

/// The one value of [`OLD`] a file cannot hold, taken out.
const NO_NAN: &str = "UPDATE old.\"Odd\" SET score = '-Infinity' WHERE score = 'NaN'";

const THERE: Against = Against::Connection { index: 1 };

/// The whole way, straight and through a database file: the same values, types, keys, indexes and numbers; a second run
/// fails and changes nothing.
#[test]
fn postgres_comes_back_the_same_straight_and_through_a_file() {
    let Some(pg) = Server::start() else { return };
    let s = Studio::new();
    pg.create("old");
    pg.ask("old", OLD).unwrap();
    let at = pg.open(&s, "old");
    let shape = pg.shape("old", "old");

    let straight = s.full(at, Form::Postgres, "straight.sql").unwrap();
    assert_eq!(
        (straight.tables, straight.rows),
        (6, 3 + 3 + 3 + 2 + 7 + 4502)
    );
    let script = text(&straight.path);
    assert!(script.contains("-- Left out: views (한 view)"));
    assert!(script.contains("-- Left out: tables of other schemas (elsewhere.kept)"));
    assert!(!script.contains('\r') && !script.contains('\u{1A}'));
    // SQLite holds no NaN: refused by its row, never a NULL without a word.
    let e = s.full(at, Form::Database, "saved.db").unwrap_err();
    assert!(
        e.message.starts_with("Odd, row 5 (id 5), score: NaN"),
        "{}",
        e.message
    );
    pg.ask("old", NO_NAN).unwrap();
    let (rows, straight) = (
        pg.rows("old", "old"),
        s.full(at, Form::Postgres, "straight.sql").unwrap(),
    );
    let saved = s.full(at, Form::Database, "saved.db").unwrap();
    assert_eq!(saved.rows, straight.rows);
    let file = s.file(&saved.path);
    assert!(s.differences(file, Against::Original).tables.is_empty());
    let through = s.full(file, Form::Postgres, "through.sql").unwrap();

    for (name, path) in [("straight", straight.path), ("through", through.path)] {
        pg.create(name);
        pg.run(name, &path).unwrap();
        assert_eq!(pg.rows(name, "old"), rows, "{name}");
        // What the database works out goes as a plain column, and a file keeps no index's name apart from it.
        let plain = shape.replace("|(big / 2)", "|");
        assert_eq!(pg.shape(name, "old"), plain, "{name}");
        let next = "INSERT INTO old.items (itemid) VALUES (5000) RETURNING rowid";
        assert_eq!(pg.ask(name, next).unwrap(), "57", "{name}");
        let before = pg.rows(name, "old");
        let again = pg.run(name, &path).unwrap_err();
        assert!(again.contains("already exists"), "{again}");
        assert_eq!(pg.rows(name, "old"), before, "{name}");
        eprintln!(
            "{name}: {} bytes of values the same, next number 57, second run: nothing changed",
            rows.len()
        );
    }

    // The studio finds no difference either, between the server and what its file made.
    let copy = pg.open(&s, "through");
    pg.ask("through", "DELETE FROM old.items WHERE itemid = 5000")
        .unwrap();
    let found = s.differences(at, Against::Connection { index: copy });
    assert!(found.tables.is_empty(), "{found:?}");
}

/// Every numbered column of a table goes on where its source would: after rows that are gone, downwards, and from a
/// number set but not given yet.
#[test]
fn every_numbered_column_goes_on_counting() {
    let Some(pg) = Server::start() else { return };
    let s = Studio::new();
    pg.create("old");
    pg.ask("old", OLD).unwrap();
    let more = "SET search_path = old;
        CREATE TABLE counted (id serial PRIMARY KEY, n integer NOT NULL DEFAULT nextval('old.items_rowid_seq'),
          down integer GENERATED ALWAYS AS IDENTITY (START WITH 100 INCREMENT BY -10 MINVALUE -1000 MAXVALUE 100));
        INSERT INTO counted (n) VALUES (1), (2), (3);
        DELETE FROM counted WHERE id > 1;
        CREATE TABLE unused (id serial PRIMARY KEY, x integer);
        SELECT setval('unused_id_seq', 9, false)";
    pg.ask("old", more).unwrap();
    pg.ask("old", NO_NAN).unwrap();
    let at = pg.open(&s, "old");
    let straight = s.full(at, Form::Postgres, "straight.sql").unwrap();
    let words = "Left out: the next number of counted.n (its sequence is not its own";
    let told = straight.notes.iter().any(|n| n.starts_with(words));
    assert!(told, "{:?}", straight.notes);
    let saved = s.full(at, Form::Database, "saved.db").unwrap();
    let file = s.file(&saved.path);
    let through = s.full(file, Form::Postgres, "through.sql").unwrap();
    for (name, path) in [("straight", straight.path), ("through", through.path)] {
        pg.create(name);
        pg.run(name, &path).unwrap();
        let next = "INSERT INTO old.counted (n) VALUES (9) RETURNING id, down; INSERT INTO old.unused (x) VALUES (1) \
                    RETURNING id";
        let said = pg.ask(name, next).unwrap();
        assert_eq!(said.lines().collect::<Vec<_>>(), ["4|70", "9"], "{name}");
    }
}

/// The last table is there already: nothing of those before it stays, whether psql stops at the error or goes on.
#[test]
fn a_script_that_fails_in_the_middle_leaves_nothing() {
    let Some(pg) = Server::start() else { return };
    let s = Studio::new();
    pg.create("old");
    pg.ask("old", OLD).unwrap();
    let at = pg.open(&s, "old");
    let path = s.full(at, Form::Postgres, "all.sql").unwrap().path;
    pg.create("half");
    pg.ask(
        "half",
        "CREATE SCHEMA old; CREATE TABLE old.productlist (x int)",
    )
    .unwrap();
    let e = pg.run("half", &path).unwrap_err();
    assert!(e.contains("\"productlist\" already exists"), "{e}");
    assert_eq!(pg.rows("half", "old"), "== productlist\n\n");
    pg.psql("half", &["-f", path.to_str().unwrap()]).unwrap();
    assert_eq!(pg.rows("half", "old"), "== productlist\n\n");
}

/// Only the changes, for the server as it is: after them both sides are the same, and on another server they fail whole.
#[test]
fn the_changes_make_two_postgres_databases_equal() {
    let Some(pg) = Server::start() else { return };
    let s = Studio::new();
    for name in ["now", "there"] {
        pg.create(name);
        pg.ask(name, OLD).unwrap();
    }
    pg.ask(
        "now",
        r#"SET search_path = old;
        UPDATE items SET itemname = E'new\r\nGO\r\n$studio$ ''x'' \\', grade = -1 WHERE itemid = 1001;
        DELETE FROM items WHERE itemid = 1002;
        INSERT INTO items (rowid, itemid) VALUES (2, 1002), (77, 4242);
        UPDATE mobs SET mobname = NULL WHERE mobid = 2;
        UPDATE mobs SET mobname = 'Bear' WHERE mobid = 1;
        INSERT INTO mobs VALUES (9, 'Wolf', 4294967295);
        UPDATE productlist SET productcode = 'B' WHERE productcode = 'a1';
        UPDATE "Odd" SET score = 0.2, small = 'NaN', raw = '\x00', zoned = now(), list = '{4}', far = '-infinity',
          any_number = any_number + 1 WHERE id = 3;
        UPDATE "Odd" SET "Text" = '' WHERE id = 1;
        UPDATE "Odd" SET "Text" = NULL WHERE id = 2;
        DELETE FROM nokey WHERE a = 7"#,
    )
    .unwrap();
    let (now, there) = (pg.open(&s, "now"), pg.open(&s, "there"));
    assert_eq!((now, there), (0, 1));
    let done = s.changes(now, THERE, Form::Postgres, "diff.sql").unwrap();
    assert_eq!(done.tables, 5, "{done:?}");

    // PostgreSQL's `postgres` may be where the user has the tables.
    pg.ask("postgres", OLD).unwrap();
    pg.run("postgres", &done.path).unwrap();

    // Another server than the one compared: a row is gone, so the file fails and all of it is taken back.
    pg.create("other");
    pg.ask("other", OLD).unwrap();
    pg.ask(
        "other",
        "DELETE FROM old.productlist WHERE productcode = 'a1'",
    )
    .unwrap();
    let before = pg.rows("other", "old");
    let e = pg.run("other", &done.path).unwrap_err();
    assert!(
        e.contains("productlist: change 1 of this file finds no row"),
        "{e}"
    );
    assert_eq!(pg.rows("other", "old"), before);

    pg.run("there", &done.path).unwrap();
    // The number the database gives a row is its own in every copy.
    let free = |name: &str| {
        pg.ask(name, "UPDATE old.items SET rowid = itemid").unwrap();
        pg.rows(name, "old")
    };
    assert_eq!(free("there"), free("now"));
    assert_eq!(free("postgres"), free("now"));
    assert!(s.differences(now, THERE).tables.is_empty());
    eprintln!(
        "changes: {} rows in {} tables, both sides the same after them",
        done.rows, done.tables
    );
}

/// A file saved from PostgreSQL, worked on, and its changes brought back: to the server it came from.
#[test]
fn a_files_changes_go_back_to_the_server() {
    let Some(pg) = Server::start() else { return };
    let s = Studio::new();
    pg.create("old");
    pg.ask("old", OLD).unwrap();
    pg.ask("old", NO_NAN).unwrap();
    let at = pg.open(&s, "old");
    let saved = s.full(at, Form::Database, "saved.db").unwrap().path;
    let file = s.file(&saved);
    super::tests::made(
        &saved,
        "UPDATE items SET itemname = '도끼', grade = 7 WHERE itemid = 1002;
         INSERT INTO items (itemid, itemname, grade) VALUES (1500, 'Spear', 1);
         UPDATE Odd SET price = '2.5', score = 0.1 + 0.2, raw = x'01' WHERE id = 2;
         DELETE FROM mobs WHERE mobid = 3;",
    );
    for (n, against) in [Against::Original, Against::Connection { index: at }]
        .into_iter()
        .enumerate()
    {
        let copy = format!("copy{n}");
        pg.ask(
            "postgres",
            &format!("CREATE DATABASE {copy} TEMPLATE template0"),
        )
        .unwrap();
        pg.ask(&copy, OLD).unwrap();
        pg.ask(&copy, NO_NAN).unwrap();
        let done = s
            .changes(file, against, Form::Postgres, &format!("{copy}.sql"))
            .unwrap();
        assert_eq!((done.tables, done.rows), (3, 4), "{done:?}");
        pg.run(&copy, &done.path).unwrap();
        let asked =
            "SELECT string_agg(itemid || itemname || grade, ',' ORDER BY itemid) FROM old.items";
        assert_eq!(
            pg.ask(&copy, asked).unwrap(),
            "1001Sword5,1002도끼7,1003칼 🗡0,1500Spear1"
        );
        let asked = "SELECT price, score, raw, (SELECT count(*) FROM old.mobs) FROM old.\"Odd\" WHERE id = 2";
        assert_eq!(
            pg.ask(&copy, asked).unwrap(),
            "2.5000|0.30000000000000004|\\x01|2"
        );
        let copied = pg.open(&s, &copy);
        let left = s.differences(file, Against::Connection { index: copied });
        assert!(left.tables.is_empty(), "{left:?}");
    }
}

/// PostgreSQL alone tells `Twin` from `twin`: there both come back, and for the others the save is refused.
#[test]
fn names_that_differ_in_letter_case_only_stay_two_or_are_refused() {
    let Some(pg) = Server::start() else { return };
    let s = Studio::new();
    pg.create("twins");
    pg.ask("twins", OLD).unwrap();
    pg.ask(
        "twins",
        "CREATE TABLE old.\"Twin\" (a int PRIMARY KEY, \"A\" int);
         CREATE TABLE old.twin (a int PRIMARY KEY);
         INSERT INTO old.\"Twin\" VALUES (1, 2); INSERT INTO old.twin VALUES (3)",
    )
    .unwrap();
    let at = pg.open(&s, "twins");
    let path = s.full(at, Form::Postgres, "twins.sql").unwrap().path;
    pg.create("copy");
    pg.run("copy", &path).unwrap();
    assert_eq!(pg.rows("copy", "old"), pg.rows("twins", "old"));
    for (to, file) in [
        (Form::SqlServer, "no.sql"),
        (Form::Sqlite, "no.sql"),
        (Form::Database, "no.db"),
    ] {
        let e = s.full(at, to, file).unwrap_err();
        assert!(e.message.contains("in letter case only"), "{}", e.message);
        assert!(!s.path(file).exists());
    }
}
