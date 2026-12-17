//! Types and values by themselves: each catalog's words to one kind and back, the same value of two engines as one text,
//! and literals no tool or database reads as something else.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::Connection as Db;

use super::ddl::{Plain, plain};
use super::kind::{Kind, TEXT};
use super::moment::cut;
use super::value::{clean, compared, literal};
use crate::legacy::setup::Engine::{self, Postgres, SqlServer, Sqlite};

const BYTES: Kind = Kind::Bytes {
    len: None,
    fixed: false,
};

#[test]
fn a_type_is_the_same_kind_in_every_catalog() {
    let to = |from: Engine, declared: &str| {
        let kind = Kind::of(from, declared);
        [SqlServer, Postgres, Sqlite]
            .map(|to| kind.within(to).name(to))
            .join(" | ")
    };
    for (from, declared, names) in [
        (SqlServer, "tinyint", "tinyint | smallint | tinyint"),
        (SqlServer, "bit", "bit | boolean | bit"),
        (SqlServer, "money", "money | numeric(19,4) | text money"),
        (
            SqlServer,
            "decimal(10,2)",
            "decimal(10,2) | numeric(10,2) | text numeric(10,2)",
        ),
        (
            SqlServer,
            "datetime",
            "datetime | timestamp(3) | text datetime",
        ),
        (
            SqlServer,
            "datetime2(7)",
            "datetime2(7) | timestamp | text datetime2(7)",
        ),
        (
            SqlServer,
            "varchar(32)",
            "varchar(32) | varchar(32) | varchar(32)",
        ),
        (SqlServer, "nvarchar(max)", "nvarchar(max) | text | text"),
        (
            SqlServer,
            "varbinary(8)",
            "varbinary(8) | bytea | blob varbinary(8)",
        ),
        (SqlServer, "real", "real | real | float(24)"),
        (
            Postgres,
            "character varying(9000)",
            "nvarchar(max) | varchar(9000) | varchar(9000)",
        ),
        (
            Postgres,
            "numeric",
            "nvarchar(max) | numeric | text numeric",
        ),
        (
            Postgres,
            "timestamp(3) without time zone",
            "datetime2(3) | timestamp(3) | text datetime2(3)",
        ),
        (Postgres, "integer[]", "nvarchar(max) | integer[] | text"),
        // SQLite's `REAL` is as wide as the others' widest.
        (Sqlite, "REAL", "float | double precision | float"),
        (Sqlite, "FLOAT(24)", "float | double precision | float"),
        // SQLite fills no text and no bytes up to the length; the others would.
        (Sqlite, "CHAR(5)", "nvarchar(5) | varchar(5) | varchar(5)"),
        (
            Sqlite,
            "BINARY(4)",
            "varbinary(4) | bytea | blob varbinary(4)",
        ),
        (
            Postgres,
            "numeric(1001,2)",
            "nvarchar(max) | numeric | text numeric(1001,2)",
        ),
    ] {
        assert_eq!(to(from, declared), names, "{declared}");
    }
    // The name SQLite gets says the kind again.
    for declared in [
        "tinyint",
        "smallint",
        "int",
        "bigint",
        "bit",
        "money",
        "decimal(38,10)",
        "float",
        "nvarchar(50)",
        "date",
        "datetime",
        "datetime2(3)",
        "smalldatetime",
        "time(7)",
        "datetimeoffset(7)",
        "uniqueidentifier",
        "varbinary(8)",
        "varbinary(max)",
    ] {
        let kind = Kind::of(SqlServer, declared);
        let name = kind.within(Sqlite).name(Sqlite);
        assert_eq!(Kind::of(Sqlite, &name), kind, "{declared}");
    }
}

#[test]
fn the_same_value_of_two_engines_is_one_text() {
    let decimal = Kind::Decimal(None);
    for (text, same) in [
        ("1.5000", "1.5"),
        ("-0.00", "0"),
        ("007", "7"),
        ("1e3", "1000"),
        ("1.25E-3", "0.00125"),
        ("+3.", "3"),
        (".5", "0.5"),
        (
            "123456789012345678901234567890.12",
            "123456789012345678901234567890.12",
        ),
    ] {
        assert_eq!(clean(decimal, text).unwrap(), same, "{text}");
    }
    for text in ["", "-", "1.2.3", "abc", "1e", "1e999999", "0x1"] {
        assert!(clean(decimal, text).is_err(), "{text}");
    }
    let stamp = Kind::DateTime2(6);
    let same = "2026-12-16T01:02:03.5";
    assert_eq!(clean(stamp, "2026-12-16 01:02:03.500").unwrap(), same);
    assert_eq!(clean(stamp, "2026-12-16T01:02:03.5000000").unwrap(), same);
    assert_eq!(clean(stamp, "2026-12-16").unwrap(), "2026-12-16T00:00:00");
    for text in [
        "16/12/2026",
        "2026-12-16 1:2",
        "soon",
        "2026-12-16x",
        "é026-12-16",
    ] {
        assert!(clean(stamp, text).is_err(), "{text}");
    }
    // A time of day, or a second, the column has no place for.
    assert!(clean(Kind::Date, "2026-12-16 01:00:00").is_err());
    assert!(clean(Kind::SmallDateTime, "2026-12-16 01:00:30").is_err());
    assert!(clean(Kind::Int(1), "256").is_err() && clean(Kind::Int(1), "-1").is_err());
    assert!(clean(Kind::Real, "1e39").is_err(), "past the widest real");
    let fixed = Kind::Text {
        len: Some(5),
        wide: true,
        fixed: true,
    };
    assert_eq!(compared(fixed, "ab   "), compared(fixed, "ab"));
    assert_ne!(compared(TEXT, "ab "), compared(TEXT, "ab"));
    assert_eq!(compared(BYTES, "0x0aff"), "0AFF");
    assert_eq!(compared(Kind::Float, "-0"), compared(Kind::Float, "0"));
}

#[test]
fn literals_hold_nothing_a_tool_would_read() {
    let text = |to, t: &str| literal(TEXT, to, t).unwrap();
    let go = "a\r\nGO\r\nb";
    for to in [SqlServer, Postgres, Sqlite] {
        assert!(!text(to, go).contains(['\r', '\n']), "{to:?}");
    }
    assert_eq!(text(SqlServer, "a\n"), "CAST(0x61000A00 AS nvarchar(max))");
    assert_eq!(
        text(SqlServer, "$(x)"),
        "CAST(0x2400280078002900 AS nvarchar(max))"
    );
    assert_eq!(text(SqlServer, "한'"), "N'한'''");
    assert_eq!(text(Postgres, go), "E'a\\r\\nGO\\r\\nb'");
    assert_eq!(text(Postgres, "a\\'"), "E'a\\\\'''");
    assert!(literal(TEXT, Postgres, "a\0").is_err());
    // A column of a code page gets a plain text, which an index of it finds at once.
    let narrow = Kind::Text {
        len: Some(9),
        wide: false,
        fixed: false,
    };
    assert_eq!(literal(narrow, SqlServer, "it's").unwrap(), "'it''s'");
    assert_eq!(literal(narrow, SqlServer, "한").unwrap(), "N'한'");
    assert!(literal(narrow, SqlServer, "ten letters").is_err());
}

#[test]
fn literals_of_numbers_dates_and_bytes() {
    let (nine, stamp) = (Kind::Decimal(Some((9, 2))), Kind::DateTime2(6));
    for (kind, to, text, wanted) in [
        (Kind::Float, SqlServer, "0.1", "1.0000000000000001e-1"),
        (
            Kind::Real,
            SqlServer,
            "0.1",
            "CAST(1.0000000149011612e-1 AS real)",
        ),
        (Kind::Money, SqlServer, "1.2345", "1.2345"),
        (nine, SqlServer, "5", "5.0"),
        (
            Kind::DateTime,
            SqlServer,
            "2009-01-01 00:00:00.03",
            "N'2009-01-01T00:00:00.030'",
        ),
        (Kind::Bool, Postgres, "1", "true"),
        (Kind::Float, Postgres, "inf", "'Infinity'"),
        (Kind::Float, Sqlite, "-inf", "-9e999"),
        (stamp, Postgres, "infinity", "'infinity'"),
        (BYTES, Postgres, "00FF", "'\\x00FF'::bytea"),
        (BYTES, SqlServer, "00FF", "0x00FF"),
    ] {
        assert_eq!(literal(kind, to, text).unwrap(), wanted);
    }
    for (kind, to, text) in [
        (nine, SqlServer, "1.234"),
        (nine, Postgres, "12345678.9"),
        (Kind::Float, Sqlite, "NaN"),
        (Kind::Float, SqlServer, "NaN"),
        (Kind::Float, SqlServer, "5e-324"),
        (Kind::Real, SqlServer, "1e-45"),
        (stamp, SqlServer, "infinity"),
        (stamp, Postgres, "soon"),
    ] {
        assert!(literal(kind, to, text).is_err(), "{text}");
    }
}

/// Floats of every size go through SQLite's own reading of the script and come back to the last bit.
#[test]
fn sqlite_reads_every_float_back() {
    let db = Db::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE t (n INTEGER PRIMARY KEY, v FLOAT)")
        .unwrap();
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut wrong = Vec::new();
    for _ in 0..200 {
        let mut all = Vec::new();
        while all.len() < 500 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let n = f64::from_bits(seed);
            if n.is_finite() {
                all.push(n);
            }
        }
        let lines: Vec<String> = (all.iter().enumerate())
            .map(|(i, n)| (i, literal(Kind::Float, Sqlite, &n.to_string()).unwrap()))
            .map(|(i, n)| format!("({i}, {n})"))
            .collect();
        let sql = format!("DELETE FROM t; INSERT INTO t VALUES {};", lines.join(","));
        db.execute_batch(&sql).unwrap();
        let mut back = db.prepare_cached("SELECT v FROM t ORDER BY n").unwrap();
        let back = back.query_map((), |r| r.get::<_, f64>(0)).unwrap();
        for (n, b) in all.iter().zip(back) {
            let b = b.unwrap();
            if n.to_bits() != b.to_bits() {
                wrong.push((*n, b));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of 100,000: {:?}",
        wrong.len(),
        &wrong[..1]
    );
}

#[test]
fn a_default_is_read_only_when_it_is_a_value() {
    let value = |t: &str| Some(Plain::Value(t.into()));
    assert_eq!(plain("((0))"), value("0"));
    assert_eq!(plain("(N'it''s')"), value("it's"));
    assert_eq!(plain("'-1'::integer"), value("-1"));
    assert_eq!(plain("'abc'::character varying"), value("abc"));
    assert_eq!(plain("(getdate())"), Some(Plain::Now));
    assert_eq!(plain("(newid())"), Some(Plain::NewId));
    assert_eq!(plain("NULL::character varying"), Some(Plain::Null));
    for other in [
        "'a' + 'b'",
        "f('x')",
        "'a'); DROP TABLE x; --'",
        "1; DROP TABLE x",
    ] {
        assert_eq!(plain(other), None, "{other}");
    }
}

/// A time a column changes is known before it is written: digits cut, and the thousandths SQL Server's `datetime` has no
/// place for.
#[test]
fn a_time_that_would_change_is_known() {
    let at = |part: &str| format!("2026-12-16 01:02:03{part}");
    for (kind, to, part, changed) in [
        (Kind::DateTime, SqlServer, ".123456", true),
        (Kind::DateTime, SqlServer, ".124", true),
        (Kind::DateTime, SqlServer, ".999", true),
        (Kind::DateTime, SqlServer, ".123", false),
        (Kind::DateTime, SqlServer, ".007", false),
        (Kind::DateTime, SqlServer, ".120000", false),
        (Kind::DateTime, SqlServer, "", false),
        (Kind::DateTime, Postgres, ".124", false),
        (Kind::DateTime, Postgres, ".1234", true),
        (Kind::DateTime2(6), Postgres, ".1234567", true),
        (Kind::DateTime2(7), SqlServer, ".1234567", false),
        (Kind::DateTime2(7), SqlServer, ".12345678", true),
        (Kind::Offset(6), Postgres, ".1234567+09:00", true),
        (Kind::DateTime, Sqlite, ".1234567", false),
        (TEXT, SqlServer, ".1234567", false),
    ] {
        assert_eq!(cut(kind, to, &at(part)), changed, "{kind:?} {part}");
    }
}

/// SQL Server counts the letters of a text by their UTF-16 units.
#[test]
fn an_emoji_is_two_letters_to_sql_server() {
    let five = Kind::Text {
        len: Some(5),
        wide: true,
        fixed: false,
    };
    assert!(literal(five, SqlServer, "abc🗡").is_ok());
    let why = literal(five, SqlServer, "abcd🗡").unwrap_err();
    assert!(why.contains("has 6 letters"), "{why}");
    assert!(literal(five, Postgres, "abcd🗡").is_ok());
}
