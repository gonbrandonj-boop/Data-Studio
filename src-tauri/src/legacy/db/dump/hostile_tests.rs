//! A database file from somebody else: whatever its names, types, defaults and facts hold, a script made from it only
//! makes its tables. The reader runs that script on a server of their own.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection as Db;

use super::affinity::again;
use super::catalog::{Column, Default, Table};
use super::ddl::create;
use super::kind::Kind;
use super::pg_tests::Server;
use super::tests::{OLD, Studio, made, text};
use super::{Against, Form, scripted::remark};
use crate::legacy::db::script::Target;
use crate::legacy::setup::Engine;

/// A name every dialect can quote, full of what ends a name, a text or a comment.
const NAME: &str = "x\"]';DROP TABLE victim;--*/";
/// What no name in a script may hold, for the places that can do without the name.
const BROKEN: &str = "i\"]'\r\nGO\r\nDROP TABLE victim;\nGO\n$(x)*/--";
/// Ends a name in brackets that a type before it opened.
const OUT: &str = "] int); DROP TABLE victim; CREATE TABLE got (a int, [b";
const SCHEMA: &str = "ev]il\"';DROP TABLE victim;--";

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn said(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// A file the studio saved, with a table, an index, a view and facts of `engine` that try to get out.
fn hostile(s: &Studio, engine: &str, schema: &str) -> usize {
    let source = s.path("old.db");
    made(&source, OLD);
    let at = s.file(&source);
    // Windows takes no `"`, `*` or line end in a file's name; the rest it does.
    let path = s.full(at, Form::Database, "o'ld]--$(x).db").unwrap().path;
    // What the studio makes of a type it does not know, so that the facts are taken for the file's.
    let open = if engine == "sqlite" { "any" } else { "text" };
    let columns = [
        ("id", "INT NOT NULL PRIMARY KEY", "int", None, Some("1")),
        (
            NAME,
            "INT",
            "int(1); DROP TABLE victim;--",
            Some("0); DROP TABLE victim;--"),
            None,
        ),
        (
            "a",
            "INT",
            "int(1)\nGO\nDROP TABLE victim;\nGO\n",
            Some("(1)\nGO\nDROP TABLE victim;\nGO\n"),
            None,
        ),
        (
            "b",
            "TEXT",
            "text",
            Some("'q''\r\nGO\r\nDROP TABLE victim;\r\nGO\r\n$(x)*/--'"),
            None,
        ),
        (
            "c",
            "TEXT",
            "text(1) DEFAULT (1)); DROP TABLE victim;--",
            Some("f('$(x)')"),
            None,
        ),
        ("d", "INT", "int", Some("((7))"), None),
        ("e", open, "x[", None, None),
        (OUT, open, "x[", None, None),
    ];
    let mut sql = String::new();
    let listed: Vec<String> = (columns.iter())
        .map(|(name, made, ..)| format!("{} {made}", quoted(name)))
        .collect();
    for table in [NAME.to_owned(), super::own::original(NAME)] {
        sql.push_str(&format!(
            "CREATE TABLE {} ({});\n",
            quoted(&table),
            listed.join(", ")
        ));
        let row = format!("(1, 2, 3, {}, NULL, 4, 5, 6)", said(BROKEN));
        sql.push_str(&format!("INSERT INTO {} VALUES {row};\n", quoted(&table)));
    }
    sql.push_str(&format!(
        "CREATE INDEX {} ON {} (a);\n",
        quoted(BROKEN),
        quoted(NAME)
    ));
    // The same without facts: the file's own words for the type.
    sql.push_str(&format!(
        "CREATE TABLE Raw (e \"x[\", {} \"x[\"); INSERT INTO Raw VALUES (5, 6);\n",
        quoted(OUT)
    ));
    sql.push_str(&format!(
        "CREATE VIEW {} AS SELECT 1;\n",
        quoted(&format!("v{BROKEN}"))
    ));
    sql.push_str("DELETE FROM studio_original;\n");
    // Copies no fact names would be tables of the user's own.
    for table in ["Items", "MobItems", "Mobs", "ProductList"] {
        sql.push_str(&format!("DROP TABLE studio_original_{table};\n"));
    }
    for (place, (name, _, kind, default, key)) in columns.iter().enumerate() {
        let or_null = |t: &Option<&str>| t.map_or("NULL".to_owned(), said);
        sql.push_str(&format!(
            "INSERT INTO studio_original VALUES ({}, {}, {}, '{place}', {}, {}, '1', NULL, NULL, {}, '0', {}, {}, '7); DROP TABLE victim;--');\n",
            said(engine),
            said(schema),
            said(NAME),
            said(name),
            said(kind),
            or_null(default),
            said("C]\" DROP TABLE victim;--"),
            or_null(key),
        ));
    }
    made(&path, &sql);
    s.file(&path)
}

/// `script` without its texts, quoted names and comments: what a database takes for statements.
fn bare(script: &str) -> String {
    let mut out = String::new();
    let mut rest = script;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        let end = match c {
            '\'' | '"' => c,
            '[' => ']',
            '-' if rest.starts_with('-') => {
                rest = rest.split_once('\n').map_or("", |(_, rest)| rest);
                continue;
            }
            _ => {
                out.push(c);
                continue;
            }
        };
        // PostgreSQL's `E'…'` alone has another way to write a quote mark; the studio writes it twice there too.
        loop {
            let at = rest.find(end).expect("every name and text ends");
            rest = &rest[at + end.len_utf8()..];
            match rest.strip_prefix(end) {
                Some(after) => rest = after,
                None => break,
            }
        }
        out.push('?');
    }
    out
}

fn harmless(script: &str) {
    assert!(!script.contains('\r'));
    // What the studio itself writes for SQLite.
    let bare = (bare(script).replace("DROP TABLE temp.studio_found;", ""))
        .replace(" UNION ALL SELECT 1;", "");
    for word in ["DROP", "victim", "SELECT 1", "*/"] {
        assert!(!bare.contains(word), "{word}: {bare}");
    }
}

/// What changed in the hostile file, as a script of `form`: harmless, and the one row it finds is the table's.
fn changed(s: &Studio, at: usize, form: Form) -> std::path::PathBuf {
    let sql = format!(
        "UPDATE {} SET a = 5, b = {}",
        quoted(NAME),
        said("$studio$';%d--")
    );
    made(&s.path("o'ld]--$(x).db"), &sql);
    let done = s.changes(at, Against::Original, form, "diff.sql").unwrap();
    assert_eq!((done.tables, done.rows), (1, 1));
    harmless(&text(&done.path));
    done.path
}

/// The names the notes must hold: what was left out is said.
fn told(notes: &[String]) {
    for words in ["DROP TABLE victim;--", "f('"] {
        let left = |n: &&String| n.starts_with("Left out: the default of") && n.contains(words);
        assert!(notes.iter().any(|n| left(&n)), "{words}: {notes:?}");
    }
}

#[test]
fn a_hostile_file_makes_only_its_tables_in_sqlite() {
    for engine in ["sqlite", "sqlServer", "postgres"] {
        let s = Studio::new();
        let at = hostile(&s, engine, SCHEMA);
        let done = s.full(at, Form::Sqlite, "out.sql").unwrap();
        told(&done.notes);
        let script = text(&done.path);
        harmless(&script);
        let copy = s.path("copy.db");
        made(&copy, "CREATE TABLE victim (x INT);");
        made(&copy, &script);
        let db = Db::open(&copy).unwrap();
        let ask = |sql: &str| db.query_row(sql, (), |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(ask("SELECT count(*) || '' FROM victim"), "0");
        let table = quoted(NAME);
        assert_eq!(ask(&format!("SELECT b FROM {table}")), BROKEN, "{engine}");
        db.execute(&format!("INSERT INTO {table} (id) VALUES (9)"), ())
            .unwrap();
        assert_eq!(
            ask(&format!("SELECT d || '' FROM {table} WHERE id = 9")),
            "7"
        );
    }
}

#[test]
fn a_hostile_file_is_only_text_in_a_script_for_sql_server() {
    for engine in ["sqlite", "sqlServer", "postgres"] {
        let s = Studio::new();
        let at = hostile(&s, engine, SCHEMA);
        let done = s.full(at, Form::SqlServer, "out.sql").unwrap();
        told(&done.notes);
        let script = text(&done.path);
        harmless(&script);
        assert!(
            !script.contains("$("),
            "sqlcmd replaces it anywhere: {script}"
        );
        // Every batch ends where the studio ends one: a mark, then the look at it.
        let lines: Vec<&str> = script.lines().collect();
        for (n, _) in lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.trim().eq_ignore_ascii_case("go"))
        {
            let before = lines[n - 1];
            let own = [
                "SET CONTEXT_INFO ",
                "IF @@TRANCOUNT = 0 ",
                "SET IMPLICIT_",
                "BEGIN TRAN",
                "COMMIT ",
                "SET NOEXEC ",
            ];
            assert!(own.iter().any(|o| before.starts_with(o)), "{before}");
        }
        assert!(script.contains("[x\"]]';DROP TABLE victim;--*/]"));
        assert!(
            script.contains("  [d] int DEFAULT 7") || script.contains("  [d] int DEFAULT 7,"),
            "{script}"
        );
    }
}

#[test]
fn a_hostile_file_makes_only_its_tables_in_postgres() {
    let Some(pg) = Server::start() else { return };
    for engine in ["sqlite", "sqlServer", "postgres"] {
        let s = Studio::new();
        let at = hostile(&s, engine, SCHEMA);
        let done = s.full(at, Form::Postgres, "out.sql").unwrap();
        told(&done.notes);
        harmless(&text(&done.path));
        let name = format!("h_{}", engine.to_lowercase());
        pg.create(&name);
        pg.ask(&name, "CREATE TABLE public.victim (x int)").unwrap();
        pg.run(&name, &done.path).unwrap();
        assert_eq!(
            pg.ask(&name, "SELECT count(*) FROM public.victim").unwrap(),
            "0"
        );
        let own = engine == "postgres";
        let (schema, table) = match own {
            true => (SCHEMA.to_owned(), NAME.to_owned()),
            false => ("ps_gamedefs".to_owned(), NAME.to_lowercase()),
        };
        let table = format!("{}.{}", quoted(&schema), quoted(&table));
        let same = format!(
            "SELECT b = E'{}' FROM {table}",
            BROKEN
                .replace('\'', "''")
                .replace('\r', "\\r")
                .replace('\n', "\\n")
        );
        assert_eq!(pg.ask(&name, &same).unwrap(), "t", "{engine}");
        let next = format!("INSERT INTO {table} (id) VALUES (9) RETURNING d");
        assert_eq!(pg.ask(&name, &next).unwrap(), "7");
        pg.run(&name, &changed(&s, at, Form::Postgres)).unwrap();
        let now = format!("SELECT a || b FROM {table} WHERE id = 1");
        assert_eq!(pg.ask(&name, &now).unwrap(), "5$studio$';%d--");
        assert_eq!(
            pg.ask(&name, "SELECT count(*) FROM public.victim").unwrap(),
            "0"
        );
        eprintln!("{engine}: the hostile file made its tables in PostgreSQL and nothing else");
    }
}

/// What has no harmless spelling and cannot be left out is refused, before a file is there.
#[test]
fn a_name_no_script_can_carry_is_refused() {
    let s = Studio::new();
    let at = hostile(&s, "sqlServer", BROKEN);
    let e = s.full(at, Form::SqlServer, "out.sql").unwrap_err();
    assert!(
        e.message.contains("The schema") && e.message.contains("cannot carry"),
        "{}",
        e.message
    );
    let e = s.full(at, Form::SqlServer, "out.sql").unwrap_err();
    assert!(!e.message.contains('\n') && !s.path("out.sql").exists());
    // Another engine's script takes its own schema, not the file's.
    s.full(at, Form::Postgres, "out.sql").unwrap();
    for name in [BROKEN, "$(x)", "a\u{2028}b", "a\u{202E}b", ""] {
        let path = s.path("bad.db");
        let _ = std::fs::remove_file(&path);
        made(&path, OLD);
        made(&path, &format!("CREATE TABLE T ({} INT);", quoted(name)));
        let bad = s.file(&path);
        for target in [Form::SqlServer, Form::Postgres, Form::Sqlite] {
            let e = s.full(bad, target, "no.sql").unwrap_err();
            assert!(
                e.message.contains("cannot carry"),
                "{name:?}: {}",
                e.message
            );
        }
        super::super::disconnect(&s.state, s.id).unwrap();
    }
}

#[test]
fn a_remark_is_one_line_no_tool_reads_anything_in() {
    let line = remark("a\r\nGO\n$(x) $\n(y) \u{2028}b\u{202E}c\0d \u{85}e");
    assert_eq!(line.matches('\n').count(), 1);
    assert!(line.starts_with("-- a") && line.ends_with("e\n") && !line.contains("$("));
    assert!(!line.contains(['\u{2028}', '\u{202E}', '\0', '\u{85}', '\r']));
}

/// As the scripts: the file the studio makes of a hostile one holds its tables, their copies and the facts, no more.
#[test]
fn a_hostile_file_makes_only_its_tables_in_a_database_file() {
    for engine in ["sqlite", "sqlServer", "postgres"] {
        let s = Studio::new();
        let at = hostile(&s, engine, SCHEMA);
        let done = s.full(at, Form::Database, "copy.db").unwrap();
        let db = Db::open(&done.path).unwrap();
        let mut asked = db
            .prepare("SELECT name FROM sqlite_master WHERE type <> 'index' ORDER BY name")
            .unwrap();
        let names = asked.query_map((), |r| r.get::<_, String>(0)).unwrap();
        let names: Vec<String> = names.map(Result::unwrap).collect();
        let mut own: Vec<String> = ["Items", "MobItems", "Mobs", "ProductList", "Raw", NAME]
            .iter()
            .flat_map(|t| [(*t).to_owned(), super::own::original(t)])
            .collect();
        own.push("studio_original".to_owned());
        own.sort();
        assert_eq!(names, own, "{engine}");
        let row = format!("SELECT b || e || {} FROM {}", quoted(OUT), quoted(NAME));
        let row: String = db.query_row(&row, (), |r| r.get(0)).unwrap();
        assert_eq!(row, format!("{BROKEN}56"), "{engine}");
        let raw = format!("SELECT e || {} FROM Raw", quoted(OUT));
        let raw: String = db.query_row(&raw, (), |r| r.get(0)).unwrap();
        assert_eq!(raw, "56", "{engine}");
    }
}

/// The second wall: the connection that fills a database file opens no other file, and neither does the one that reads.
#[test]
fn no_connection_of_the_studio_opens_another_file() {
    let s = Studio::new();
    let other = s.path("other.db");
    let attach = format!("ATTACH {} AS o", said(other.to_str().unwrap()));
    let mut out = super::lite::DbFile::create(&s.path("new.db"), &super::Stop::never()).unwrap();
    let e = super::scripted::Out::put(&mut out, &attach).unwrap_err();
    let words = "too many attached databases";
    assert!(e.message.contains(words), "{}", e.message);
    made(&s.path("old.db"), OLD);
    let at = s.file(&s.path("old.db"));
    let (_, session) = super::opened(&s.state, s.id, at).unwrap();
    let e = super::lock(&session).read(&attach, &[]).unwrap_err();
    assert!(e.message.contains(words), "{}", e.message);
    assert!(!other.exists());
}

/// Columns `c` and [`OUT`] of type `said` and default `default` of `engine`, as the statement that makes their table.
fn one(
    target: &Target,
    engine: Engine,
    said: &str,
    default: Option<&str>,
) -> (String, Vec<String>) {
    let column = |name: &str| Column {
        name: name.into(),
        kind: Kind::of(engine, said),
        said: Some((engine, said.into())),
        nullable: true,
        identity: None,
        last: None,
        default: default.map(|text| Default {
            engine,
            text: text.into(),
        }),
        computed: false,
        collation: Some("Korean_Wansung_CI_AS); DROP TABLE victim;--".into()),
    };
    let table = Table {
        name: "t".into(),
        source: "t".into(),
        columns: vec![column("c"), column(OUT)],
        key: Vec::new(),
        indexes: Vec::new(),
        left: Vec::new(),
        only: false,
        order: Vec::new(),
        page_by: Vec::new(),
    };
    create(target, &table)
}

const ENGINES: [Engine; 3] = [Engine::SqlServer, Engine::Postgres, Engine::Sqlite];

/// A default is only ever written from the value read in it, a server's own too.
#[test]
fn a_default_is_written_from_its_value_alone() {
    let made = |from: Engine, to: Engine, said: &str, default: &str| {
        one(&Target::of(from, to, "s"), from, said, Some(default))
    };
    for engine in ENGINES {
        for other in [
            "(upper('x'))",
            "(upper('a\nGO\nDROP TABLE victim'))",
            "('a'); DROP TABLE victim;--')",
            "1) DROP TABLE victim",
        ] {
            let (sql, left) = made(engine, engine, "text", other);
            assert!(!sql.contains("DEFAULT"), "{sql}");
            assert!(left.iter().any(|l| l.contains(other)), "{left:?}");
        }
        let (sql, _) = made(engine, engine, "text", "('a\nGO\nb')");
        assert!(sql.contains(" DEFAULT ") && !sql.contains("\nGO"), "{sql}");
    }
    let (server, pg) = (Engine::SqlServer, Engine::Postgres);
    let sql = made(server, pg, "uniqueidentifier", "(newid())").0;
    assert!(sql.contains("uuid DEFAULT gen_random_uuid()"), "{sql}");
    let sql = made(server, server, "uniqueidentifier", "(newid())").0;
    assert!(sql.contains("uniqueidentifier DEFAULT newid()"), "{sql}");
}

/// Whatever a server or a file says of a type, no letter of it is in a statement.
#[test]
fn a_type_is_written_from_its_kind_alone() {
    let bad = [
        "x[",
        "x[]",
        "[",
        "int] x[",
        "int(1); DROP TABLE victim;--",
        "varchar(9)\nGO\n(5)",
        "jsonb; DROP TABLE victim",
        "int PRIMARY KEY",
        "\"x\"",
        "numeric(5,--2)",
    ];
    for from in ENGINES {
        for to in ENGINES {
            let target = Target::of(from, to, "s");
            for said in bad {
                let (sql, _) = one(&target, from, said, None);
                let rest = sql
                    .replace(&target.name(OUT), "")
                    .replace(&target.name("c"), "");
                let rest = rest.replace(&target.table("t"), "");
                for word in ["victim", "x", "[", "]", "GO", "KEY", "--", "COLLATE", "\""] {
                    let own =
                        word == "x" && !rest.replace("text", "").replace("max", "").contains('x');
                    assert!(own || !rest.contains(word), "{said}: {word}: {sql}");
                }
            }
        }
    }
    let named = |engine, said: &str| Kind::of(engine, said).within(engine).name(engine);
    assert_eq!(named(Engine::Postgres, "integer[]"), "integer[]");
    assert_eq!(named(Engine::Postgres, "jsonb"), "jsonb");
    assert_eq!(named(Engine::Postgres, "old.mood"), "text");
    assert_eq!(named(Engine::SqlServer, "xml"), "xml");
    assert_eq!(named(Engine::SqlServer, "hierarchyid"), "nvarchar(max)");
}

/// SQLite to SQLite: the type a copy gets makes the same of every value as the one the file declares.
#[test]
fn sqlite_makes_the_same_of_a_value_in_the_copys_type() {
    let db = Db::open_in_memory().unwrap();
    for declared in [
        "INTEGER",
        "INT",
        "TINYINT(1)",
        "BIGINT UNSIGNED",
        "VARCHAR(32)",
        "NATIVE CHARACTER(70)",
        "TEXT",
        "BLOB",
        "",
        "REAL",
        "DOUBLE PRECISION",
        "FLOAT",
        "NUMERIC",
        "DECIMAL(10,2)",
        "BOOLEAN",
        "DATE",
        "DATETIME",
        "TIMESTAMP",
        "JSON",
        "STRING",
        "FLOATING POINT",
        "varbinary(8)",
        "blob varbinary(8)",
        "text numeric(19,4)",
        "uuid",
        "money",
    ] {
        let made = again(declared);
        db.execute_batch(&format!(
            "CREATE TABLE a (v {declared}); CREATE TABLE b (v {made});"
        ))
        .unwrap();
        for value in [
            "1", "'1'", "1.5", "'1.50'", "'x'", "X'00'", "9e99", "'1e3'", "2.0",
        ] {
            let put = |t: &str| format!("DELETE FROM {t}; INSERT INTO {t} VALUES ({value});");
            db.execute_batch(&format!("{}{}", put("a"), put("b")))
                .unwrap();
            let same = "SELECT typeof(a.v) = typeof(b.v) AND quote(a.v) = quote(b.v) FROM a, b";
            let same: bool = db.query_row(same, (), |r| r.get(0)).unwrap();
            assert!(same, "{declared} -> {made}: {value}");
        }
        assert_eq!(again(&made), made, "{declared}");
        db.execute_batch("DROP TABLE a; DROP TABLE b;").unwrap();
    }
}
