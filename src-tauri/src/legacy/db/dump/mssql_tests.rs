//! Files from and for SQL Server: their text, from a stand-in that answers the studio's own questions as a server's
//! catalog does (no server here); and, opt-in, on a real one, in databases of the test's own
//! ([`a_real_sql_server_runs_the_files`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::process::Command;

use super::super::{Failed, Link, Security, Txn, Value, engine};
use super::tests::{Studio, held, text};
use super::{Against, Form};
use crate::legacy::setup::{Connection, Engine};

/// The stand-in: the database `there`, or `now`, the same one changed since.
struct Stand {
    now: bool,
    /// The cell of `Items.RowID` in [`columns`] that says a number no `i64` holds.
    large: Option<usize>,
}

type Cells = Vec<Option<String>>;

/// Cells parted by `|`; `~` is NULL.
fn cells(rows: &str) -> Vec<Cells> {
    (rows.lines().map(str::trim).filter(|l| !l.is_empty()))
        .map(|l| {
            l.split('|')
                .map(|c| (c != "~").then(|| c.to_owned()))
                .collect()
        })
        .collect()
}

/// name | type | nullable | seed | step | default | computed | collation | key | bytes | precision | scale | the number given last
fn columns(table: &str) -> Vec<Cells> {
    cells(match table {
        "Items" => {
            "RowID|int|0|1|1|~|0|~|~|4|10|0|40
             ItemID|int|0|~|~|~|0|~|~|4|10|0
             ItemName|varchar|1|~|~|~|0|Korean_Wansung_CI_AS|~|32|0|0
             Wide|nvarchar|1|~|~|(N'none')|0|Korean_Wansung_CI_AS|~|100|0|0
             Grade|tinyint|0|~|~|((0))|0|~|~|1|3|0
             Rate|float|1|~|~|~|0|~|~|8|53|0
             Small|real|1|~|~|~|0|~|~|4|24|0
             Cost|money|1|~|~|~|0|~|~|8|19|4
             Made|datetime|1|~|~|(getdate())|0|~|~|8|23|3
             Raw|varbinary|1|~|~|(CONVERT([varbinary](8),(0)))|0|~|~|8|0|0
             Twice|int|1|~|~|~|1|~|~|4|10|0
             Stamp|timestamp|0|~|~|~|0|~|~|8|0|0"
        }
        "Mobs" => "MobID|smallint|0|~|~|~|0|~|~|2|5|0\nHP|int|1|~|~|~|0|~|~|4|10|0",
        "MobItems" => {
            "MobID|smallint|0|~|~|~|0|~|~|2|5|0
             ItemOrder|tinyint|0|~|~|~|0|~|~|1|3|0
             Grade|int|1|~|~|~|0|~|~|4|10|0"
        }
        _ => {
            "ProductCode|varchar|0|~|~|~|0|Korean_Wansung_CI_AS|~|20|0|0
             BuyCost|int|1|~|~|~|0|~|~|4|10|0"
        }
    })
}

impl Stand {
    /// The rows of `table`, its floats as the bytes they are.
    fn held(&self, table: &str) -> Vec<Cells> {
        let double = |n: f64| Some(format!("0x{:016X}", n.to_bits()));
        let single = |n: f32| Some(format!("0x{:08X}", n.to_bits()));
        let some = |t: &str| Some(t.to_owned());
        match table {
            "Items" => {
                let mut rows = vec![vec![None; 11]; 3];
                rows[0] = vec![
                    some("1"),
                    some("1001"),
                    some("it's 칼"),
                    some("a\r\nGO\r\n$(x)\0"),
                    some("255"),
                    double(0.1),
                    single(0.1),
                    some("1234.5678"),
                    some("2009-01-01T00:00:00.003"),
                    some("0x00FF"),
                    some("2002"),
                ];
                for (n, row) in rows.iter_mut().enumerate().skip(1) {
                    row[0] = Some((n * 10).to_string());
                    row[1] = Some((1001 + n).to_string());
                    row[2] = some("");
                    row[4] = some("0");
                }
                if self.now {
                    rows[0][2] = some("Axe");
                    rows[0][5] = double(-1e300);
                    rows.remove(1);
                    rows[1][1] = some("4000");
                }
                rows
            }
            // More than a page.
            "Mobs" => (1..=4500)
                .map(|n| {
                    vec![
                        Some(n.to_string()),
                        (n % 2 == 0).then(|| (n * 100_000).to_string()),
                    ]
                })
                .collect(),
            "MobItems" => cells("1|1|5\n1|2|2147483647"),
            _ => cells("A1|10\nB2|~"),
        }
    }
}

/// What stands between the last `[` and `]` of `text`.
fn bracketed(text: &str) -> &str {
    let name = text.rsplit_once('[').map_or("", |(_, name)| name);
    name.trim_end_matches(']')
}

impl Link for Stand {
    fn tables(&mut self) -> Result<Vec<(String, String)>, String> {
        let names = ["Items", "MobItems", "Mobs", "ProductList", "Seen"];
        Ok(names.map(|n| ("dbo".to_owned(), n.to_owned())).to_vec())
    }

    fn query(&mut self, statement: &str, params: &[Value]) -> Result<Vec<Cells>, String> {
        let table = match params.get(1) {
            Some(Value::Text(table)) => table.as_str(),
            _ => "",
        };
        if statement.contains("FROM sys.tables t") {
            return Ok(cells("Items|0\nMobItems|0\nMobs|0\nProductList|0"));
        }
        if statement.contains("FROM sys.columns c") {
            let mut columns = columns(table);
            if let (Some(cell), "Items") = (self.large, table) {
                columns[0][cell] = Some("99999999999999999999".to_owned());
            }
            return Ok(columns);
        }
        if statement.contains("FROM sys.indexes i") {
            return Ok(cells(match table {
                "Items" => "PK_Items|ItemID|1|1|0\nIX_Name|ItemName|0|0|0\nIX_Some|Grade|0|0|1",
                "Mobs" => "PK_Mobs|MobID|1|1|0",
                "MobItems" => "PK_MobItems|MobID|1|1|0\nPK_MobItems|ItemOrder|1|1|0",
                _ => "PK_ProductList|ProductCode|1|1|0",
            }));
        }
        if statement.contains("FROM sys.objects o") {
            return Ok(cells("views|Seen\nprocedures|usp_Read"));
        }
        if statement.contains("FROM sys.foreign_keys") {
            return Ok(Vec::new());
        }
        let (asked, from) = statement.split_once(" FROM ").unwrap();
        let name = from
            .split(" WHERE ")
            .next()
            .unwrap()
            .split(" ORDER ")
            .next()
            .unwrap();
        let rows = self.held(bracketed(name.trim()));
        if asked.contains("COUNT_BIG") {
            return Ok(vec![vec![Some(rows.len().to_string())]]);
        }
        if asked.contains("count(DISTINCT") {
            return Ok(cells("0"));
        }
        // The pages of `Mobs`; the other tables are shorter than one.
        assert!(asked.starts_with("SELECT TOP (2000) "), "{statement}");
        let after = match params.first() {
            Some(Value::Int(n)) if from.contains(" WHERE ([MobID] > CAST(@P1 AS smallint))") => *n,
            None => 0,
            _ => panic!("{statement}"),
        };
        let rows = rows.into_iter().skip(usize::try_from(after).unwrap());
        Ok(rows.take(2000).collect())
    }

    fn execute(&mut self, statement: &str, _: &[Value]) -> Result<u64, String> {
        panic!("a save changes nothing: {statement}")
    }

    fn transaction(&mut self, step: Txn) -> Result<(), String> {
        assert_eq!(step, Txn::Read);
        Ok(())
    }
}

#[allow(clippy::unnecessary_wraps)]
fn stand(connection: &Connection, _: Option<&str>, _: Security) -> Result<Box<dyn Link>, Failed> {
    let now = connection.database == "now";
    let large = match connection.database.as_str() {
        "large seed" => Some(3),
        "large last" => Some(12),
        _ => None,
    };
    Ok(Box::new(Stand { now, large }))
}

fn server(host: &str, port: u16, database: &str) -> Connection {
    Connection {
        engine: Engine::SqlServer,
        host: host.into(),
        port,
        database: database.into(),
        user: String::new(),
    }
}

/// The batches of a script for SQL Server, without its header.
fn batches(script: &str) -> Vec<String> {
    let lines = script.trim_start_matches('\u{FEFF}').lines();
    let mut out = vec![String::new()];
    for line in lines.filter(|l| !l.starts_with("--")) {
        match line {
            "GO" => out.push(String::new()),
            _ => {
                let last = out.last_mut().unwrap();
                last.push_str(line);
                last.push('\n');
            }
        }
    }
    out
}

#[test]
fn a_script_for_sql_server_says_every_type_and_value() {
    let s = Studio::new();
    let at = s.connect(&server("127.0.0.1", 1433, "there"), None, stand);
    let done = s.full(at, Form::SqlServer, "all.sql").unwrap();
    assert_eq!((done.tables, done.rows), (4, 3 + 4500 + 2 + 2));
    let script = text(&done.path);
    assert!(
        script.starts_with("\u{FEFF}-- The whole database, 4 tables, from there, for SQL Server")
    );
    let items = "CREATE TABLE [dbo].[Items] (
  [RowID] int IDENTITY(1,1) NOT NULL,
  [ItemID] int NOT NULL,
  [ItemName] varchar(32) COLLATE Korean_Wansung_CI_AS,
  [Wide] nvarchar(50) COLLATE Korean_Wansung_CI_AS DEFAULT N'none',
  [Grade] tinyint DEFAULT 0 NOT NULL,
  [Rate] float,
  [Small] real,
  [Cost] money,
  [Made] datetime DEFAULT CURRENT_TIMESTAMP,
  [Raw] varbinary(8),
  [Twice] int,
  PRIMARY KEY ([ItemID])
);";
    assert!(script.contains(items), "{script:.3000}");
    let hex: String = "a\r\nGO\r\n$(x)\0"
        .encode_utf16()
        .map(|u| format!("{:04X}", u.swap_bytes()))
        .collect();
    let rows = format!(
        "SET IDENTITY_INSERT [dbo].[Items] ON;
INSERT INTO [dbo].[Items] ([RowID], [ItemID], [ItemName], [Wide], [Grade], [Rate], [Small], [Cost], [Made], [Raw], \
         [Twice]) VALUES
(1, 1001, N'it''s 칼', CAST(0x{hex} AS nvarchar(max)), 255, 1.0000000000000001e-1, CAST(1.0000000149011612e-1 AS \
         real), 1234.5678, N'2009-01-01T00:00:00.003', 0x00FF, 2002),
(10, 1002, '', NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL),
(20, 1003, '', NULL, 0, NULL, NULL, NULL, NULL, NULL, NULL);
SET IDENTITY_INSERT [dbo].[Items] OFF;
"
    );
    assert!(script.contains(&rows), "{script:.4000}");
    // Rows with higher numbers were there and are gone.
    let next = "DBCC CHECKIDENT (N'[dbo].[Items]', RESEED, 40) WITH NO_INFOMSGS;\n";
    assert!(script.contains(next));
    assert!(script.contains("CREATE INDEX [IX_Name] ON [dbo].[Items] ([ItemName]);"));
    assert!(script.contains("\n(4500, 450000000);"));
    for words in [
        "Left out: views (Seen)",
        "Left out: procedures (usp_Read)",
        "Left out: Items.Stamp",
        "Left out: the default of Items.Raw: (CONVERT([varbinary](8),(0)))",
        "Left out: the index IX_Some of Items",
        "Items.Twice is worked out by the database",
    ] {
        let told = done.notes.iter().any(|n| n.starts_with(words));
        assert!(told, "{words}: {:?}", done.notes);
    }
}

/// One transaction over many batches: each says at its end that it ran, and the one after it looks. Nothing runs after
/// one that did not.
#[test]
fn a_batch_that_did_not_run_stops_the_script() {
    let s = Studio::new();
    let at = s.connect(&server("127.0.0.1", 1433, "there"), None, stand);
    let path = s.full(at, Form::SqlServer, "all.sql").unwrap().path;
    let batches = batches(&text(&path));
    let count = batches.len();
    assert!(batches[0].contains("SET XACT_ABORT ON;") && !batches[0].contains("BEGIN"));
    assert_eq!(
        batches[1],
        "SET CONTEXT_INFO 0x00000000;\nBEGIN TRANSACTION;\n"
    );
    let end = ["COMMIT TRANSACTION;\n", "SET NOEXEC OFF;\n", ""];
    assert_eq!(batches[count - 3..], end);
    let work = &batches[2..count - 3];
    assert!(work.len() > 100 && work.len().is_multiple_of(2));
    for (n, pair) in (1..).zip(work.chunks(2)) {
        let mark = format!("0x{n:08X}");
        assert!(pair[0].ends_with(&format!("SET CONTEXT_INFO {mark};\n")));
        let look = format!(
            "IF @@TRANCOUNT > 0 AND ISNULL(SUBSTRING(CONTEXT_INFO(), 1, 4), 0x00) <> {mark} ROLLBACK TRANSACTION;\nIF \
             @@TRANCOUNT = 0 SET NOEXEC ON;\n"
        );
        assert_eq!(pair[1], look);
    }
}

/// A number SQL Server counts to and the studio does not is named, and not taken for one that was never given.
#[test]
fn a_number_too_large_to_count_on_from_is_named() {
    let s = Studio::new();
    for (database, left) in [
        ("large last", "Left out: the next number of Items.RowID ("),
        ("large seed", "Left out: how Items.RowID is numbered: "),
    ] {
        let at = s.connect(&server("127.0.0.1", 1433, database), None, stand);
        let name = format!("{database}.sql");
        let done = s.full(at, Form::SqlServer, &name).unwrap();
        assert!(done.notes.iter().any(|n| n.starts_with(left)), "{done:?}");
        assert!(!text(&done.path).contains("CHECKIDENT"));
    }
}

/// Straight or by way of a database file, the script back to SQL Server is the same to the letter, but for what a file
/// cannot say.
#[test]
fn a_database_file_gives_sql_server_its_own_tables_back() {
    let s = Studio::new();
    let at = s.connect(&server("127.0.0.1", 1433, "there"), None, stand);
    let straight = s.full(at, Form::SqlServer, "straight.sql").unwrap();
    let saved = s.full(at, Form::Database, "saved.db").unwrap();
    let first = "Items: Integer(1) | Integer(1001) | Text(";
    assert!(held(&saved.path)[0].starts_with(first));
    let file = s.file(&saved.path);
    {
        // Its bytes are shown as bytes, as the server's own are.
        let (_, session) = super::super::opened(&s.state, s.id, file).unwrap();
        let mut session = super::super::lock(&session);
        let page = super::super::browse::page(&mut session, "Items", None, 0, 1).unwrap();
        let raw = (page.columns.iter().position(|c| c.name == "Raw")).unwrap();
        assert!(page.columns[raw].is_binary());
        assert_eq!(page.rows[0][raw].as_deref(), Some("00FF"));
    }
    let source = super::info(&s.state, s.id, file).unwrap().engine;
    assert_eq!(source, Engine::SqlServer);
    assert!(s.differences(file, Against::Original).tables.is_empty());
    assert!(
        s.differences(file, Against::Connection { index: at })
            .tables
            .is_empty()
    );
    let through = s.full(file, Form::SqlServer, "through.sql").unwrap();
    let same = |path: &Path| batches(&text(path));
    let (straight, through) = (same(&straight.path), same(&through.path));
    for (a, b) in straight.iter().zip(&through) {
        assert_eq!(a, b);
    }
    assert_eq!(straight.len(), through.len());
}

#[test]
fn the_changes_for_sql_server_find_one_row_each_or_none_is_made() {
    let s = Studio::new();
    let now = s.connect(&server("127.0.0.1", 1433, "now"), None, stand);
    let there = s.connect(&server("127.0.0.1", 1433, "there"), None, stand);
    let against = Against::Connection { index: there };
    let done = s
        .changes(now, against, Form::SqlServer, "diff.sql")
        .unwrap();
    assert_eq!((done.tables, done.rows), (1, 4));
    let script = text(&done.path);
    let change = "DECLARE @studio_change int;
DELETE FROM [dbo].[Items] WHERE [ItemID] = 1002;
IF @@ROWCOUNT <> 1 AND @studio_change IS NULL SET @studio_change = 1;
DELETE FROM [dbo].[Items] WHERE [ItemID] = 1003;
IF @@ROWCOUNT <> 1 AND @studio_change IS NULL SET @studio_change = 2;
UPDATE [dbo].[Items] SET [ItemName] = 'Axe', [Rate] = -1.0000000000000001e300 WHERE [ItemID] = 1001;
IF @@ROWCOUNT <> 1 AND @studio_change IS NULL SET @studio_change = 3;
IF @studio_change IS NOT NULL
BEGIN
ROLLBACK TRANSACTION;
RAISERROR(N'Items: change %d of this file finds no row, or more than one: nothing is changed', 16, 1, @studio_change);
RETURN;
END;
";
    assert!(script.contains(change), "{script}");
    // The number and the sum are the database's own; the old server finds an item by its `ItemID`.
    let add = "INSERT INTO [dbo].[Items] ([ItemID], [ItemName], [Wide], [Grade], [Rate], [Small], [Cost], [Made], \
               [Raw]) VALUES\n(4000, '', NULL, 0, NULL, NULL, NULL, NULL, NULL);\n";
    assert!(
        script.contains(add) && !script.contains("IDENTITY_INSERT"),
        "{script}"
    );
}

/// sqlcmd with Windows sign-in, as a script's header says to run it.
pub(in crate::legacy::db) fn sqlcmd(
    place: &str,
    database: &str,
    args: &[&str],
) -> Result<String, String> {
    let mut sqlcmd = Command::new("sqlcmd");
    sqlcmd.args(["-S", place, "-d", database, "-E", "-b", "-h", "-1", "-W"]);
    let done = sqlcmd.args(["-f", "65001"]).args(args).output().unwrap();
    let said = String::from_utf8_lossy(&done.stdout).into_owned();
    match done.status.success() {
        true => Ok(said),
        false => Err(format!("{said}{}", String::from_utf8_lossy(&done.stderr))),
    }
}

/// What every database of a test's own on the PC's SQL Server is named with: the owner's leave to make and drop
/// databases there covers these names and no other.
pub(in crate::legacy::db) const OWN: &str = "data_studio_test_";

/// A name for a database of a test's own: [`OWN`], eight hex digits of this run (its process and the clock), and what
/// it is for.
pub(in crate::legacy::db) fn own_name(what: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let run = std::process::id().rotate_left(16) ^ now;
    format!("{OWN}{run:08x}_{what}")
}

/// Databases of the test's own, dropped when it ends. One not named as [`own_name`] names them is never dropped.
pub(in crate::legacy::db) struct Own {
    pub place: String,
    pub names: Vec<String>,
}

impl Drop for Own {
    fn drop(&mut self) {
        for name in &self.names {
            if !name.starts_with(OWN) {
                eprintln!("{name} is not a database of a test's own: left alone");
                continue;
            }
            let sql = format!(
                "ALTER DATABASE [{name}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{name}];"
            );
            eprintln!(
                "{name} dropped: {}",
                sqlcmd(&self.place, "master", &["-Q", &sql]).is_ok()
            );
        }
    }
}

/// The tables of the real test; its rows hold what `CAST` and sqlcmd would change.
const REAL: &str = "CREATE TABLE dbo.Items (RowID int IDENTITY(1,1), ItemID int NOT NULL PRIMARY KEY, ItemName varchar(32),
  Wide nvarchar(50) DEFAULT N'none', Grade tinyint NOT NULL DEFAULT 0, Rate float, Small real, Cost money, Made datetime,
  Exact datetime2(7), Raw varbinary(8), Price decimal(19,4), Stamp rowversion);
CREATE UNIQUE INDEX IX_Wide ON dbo.Items (Wide);
CREATE TABLE dbo.Mobs (MobID int PRIMARY KEY, MobName varchar(32));
CREATE TABLE dbo.MobItems (MobID int, ItemOrder tinyint, Grade int, PRIMARY KEY (MobID, ItemOrder));
CREATE TABLE dbo.ProductList (ProductCode varchar(20) PRIMARY KEY, BuyCost int);
CREATE TABLE dbo.NoKey (a int, b nvarchar(max));
CREATE TABLE dbo.Emptied (id int IDENTITY(5,5) PRIMARY KEY, x int);
CREATE TABLE dbo.Unused (id int IDENTITY(7,1) PRIMARY KEY, x int);
CREATE TABLE dbo.Names (Name varchar(20) COLLATE Korean_Wansung_CI_AS PRIMARY KEY, Fixed char(6), Zero float);
CREATE TABLE dbo.Large (id int PRIMARY KEY, t nvarchar(max), b varbinary(max));
GO
CREATE SCHEMA other;
GO
CREATE TABLE other.Elsewhere (x int);
GO
INSERT INTO dbo.Items (ItemID, ItemName, Wide, Grade, Rate, Small, Cost, Made, Exact, Raw, Price) VALUES
 (1001, 'it''s', N'a' + NCHAR(13) + NCHAR(10) + N'GO' + NCHAR(13) + NCHAR(10) + NCHAR(36) + N'(x)' + NCHAR(0), 255,
  0.1E0, 0.1E0, 1234.5678, '2009-01-01T00:00:00.003', '9999-12-31T23:59:59.9999999', 0x00FF, -0.0001),
 (1002, '', NCHAR(54620) + NCHAR(44397), 0, 1.7976931348623157E308, 3.4E38, -922337203685477.5808,
  '1753-01-01', '0001-01-01', 0x, 999999999999999.9999),
 (1003, NULL, NULL, 1, -2.2250738585072014E-308, 1.18E-38, 0, NULL, NULL, NULL, 0);
DELETE FROM dbo.Items WHERE ItemID = 1003;
INSERT INTO dbo.Emptied (x) VALUES (1), (2), (3);
DELETE FROM dbo.Emptied;
INSERT INTO dbo.Mobs SELECT TOP (4500) ROW_NUMBER() OVER (ORDER BY (SELECT 1)), 'm' FROM sys.all_columns a, sys.all_columns b;
INSERT INTO dbo.NoKey VALUES (1, REPLICATE(CAST(N'long ' AS nvarchar(max)), 3000)), (1, N''), (1, NULL);
INSERT INTO dbo.Names SELECT TOP (4500) CASE n % 3 WHEN 0 THEN NCHAR(44032 + n % 100 * 28) WHEN 1 THEN N'a' ELSE N'Z-' END
  + CAST(n AS nvarchar(10)), 'ab', CAST(-0E0 AS float) FROM (SELECT ROW_NUMBER() OVER (ORDER BY (SELECT 1)) AS n FROM
  sys.all_columns a, sys.all_columns b) r;
INSERT INTO dbo.Large VALUES (1, REPLICATE(CAST(NCHAR(44032) AS nvarchar(max)), 1700000),
  CAST(REPLICATE(CAST('xyz12' AS varchar(max)), 1000000) AS varbinary(max))), (2, REPLICATE(CAST(N'q' AS nvarchar(max)), 9000), 0x);
GO
";

/// A file's own values on the server: a time between two of `datetime`'s, letters that count twice, a key in two cases,
/// a short `CHAR`, a zero with a minus, 5 MB in one value, and the numbers of deleted rows.
fn from_a_sqlite_file(s: &Studio, place: &str, database: &str, open: &dyn Fn(&str) -> usize) {
    let path = s.path("lite.db");
    super::tests::made(&path, super::tests::OLD);
    super::tests::made(
        &path,
        "CREATE TABLE T (id INT NOT NULL PRIMARY KEY, made DATETIME, grid DATETIME, emoji VARCHAR(4), fixed CHAR(5),
           zero FLOAT, large TEXT, raw BLOB);
         INSERT INTO T VALUES (1, '2026-12-16 00:00:00.124', '2026-12-16 00:00:00.123', '\u{1F5E1}\u{1F5E1}', 'ab', -0.0,
           printf('%05000000d', 7), zeroblob(5000000)), (2, NULL, NULL, 'four', 'abcde', 0.5, printf('%09000d', 7), x'');
         CREATE TABLE Log (id INTEGER PRIMARY KEY AUTOINCREMENT, t TEXT);
         INSERT INTO Log (t) VALUES ('a'), ('b'), ('c'); DELETE FROM Log WHERE id > 1;",
    );
    let at = s.file(&path);
    let done = s.full(at, Form::SqlServer, "lite.sql").unwrap();
    sqlcmd(place, database, &["-i", done.path.to_str().unwrap()]).unwrap();
    let copied = Against::Connection {
        index: open(database),
    };
    let found = s.differences(at, copied);
    assert!(found.tables.is_empty(), "{found:?}");
    let asked = "SET NOCOUNT ON; SELECT CONVERT(varchar(30), made, 121), CONVERT(varchar(30), grid, 121), \
                 DATALENGTH(emoji), DATALENGTH(fixed), LEN(large), DATALENGTH(raw) FROM dbo.T WHERE id = 1; INSERT INTO \
                 dbo.Log (t) VALUES (N'n'); SELECT MAX(id) FROM dbo.Log; SELECT COUNT(*) FROM dbo.ProductList;";
    let said = sqlcmd(place, database, &["-Q", asked]).unwrap();
    eprintln!("{said}");
    let lines: Vec<&str> = said
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let first = "2026-12-16 00:00:00.124 2026-12-16 00:00:00.123 8 4 5000000 5000000";
    assert_eq!(lines, [first, "4", "2"]);
    // One letter too many as SQL Server counts them: the column gets wider.
    super::tests::made(
        &path,
        "UPDATE T SET emoji = '\u{1F5E1}\u{1F5E1}x' WHERE id = 1;",
    );
    let done = s.full(at, Form::SqlServer, "lite.sql").unwrap();
    assert!(text(&done.path).contains("[emoji] nvarchar(max)"));
}

/// Opt-in, on a server named for the run only: `STUDIO_DUMP_MSSQL` = `host:port`, Windows sign-in. Everything
/// happens in databases it makes (`data_studio_test_…`) and drops; no other is opened. Unset: skipped.
#[test]
fn a_real_sql_server_runs_the_files() {
    let Ok(named) = std::env::var("STUDIO_DUMP_MSSQL") else {
        eprintln!("STUDIO_DUMP_MSSQL is not set: the real SQL Server check is skipped");
        return;
    };
    let (host, port) = named.rsplit_once(':').expect("host:port");
    let place = format!("{host},{port}");
    let s = Studio::new();
    let mut own = Own {
        place: place.clone(),
        names: Vec::new(),
    };
    let [old, copy, half, lite] = ["old", "copy", "half", "lite"].map(|what| {
        let name = own_name(what);
        sqlcmd(
            &place,
            "master",
            &["-Q", &format!("CREATE DATABASE [{name}]")],
        )
        .unwrap();
        own.names.push(name.clone());
        name
    });
    let run =
        |database: &str, path: &Path| sqlcmd(&place, database, &["-i", path.to_str().unwrap()]);
    std::fs::write(s.path("real.sql"), REAL).unwrap();
    run(&old, &s.path("real.sql")).unwrap();
    let open =
        |database: &str| s.connect(&server(host, port.parse().unwrap(), database), None, engine);

    // Straight, and through a database file: the copy gives the same script.
    let at = open(&old);
    let first = s.full(at, Form::SqlServer, "first.sql").unwrap();
    run(&copy, &first.path).unwrap();
    let copied = open(&copy);
    let second = s.full(copied, Form::SqlServer, "second.sql").unwrap();
    assert_eq!(batches(&text(&first.path)), batches(&text(&second.path)));
    let saved = s.full(at, Form::Database, "saved.db").unwrap();
    let file = s.file(&saved.path);
    let through = s.full(file, Form::SqlServer, "through.sql").unwrap();
    run(&half, &through.path).unwrap();
    let halved = open(&half);
    assert!(
        s.differences(at, Against::Connection { index: halved })
            .tables
            .is_empty()
    );

    let words = "Left out: tables of other schemas (other.Elsewhere)";
    assert!(first.notes.iter().any(|n| n == words), "{:?}", first.notes);
    // Every byte as the server has it, and the number each table gives next.
    let asked = "SET NOCOUNT ON; SELECT CHECKSUM_AGG(CHECKSUM(CAST(Name AS varbinary(20)), CAST(Fixed AS varbinary(6)), \
                 CAST(Zero AS varbinary(8)))), COUNT(*) FROM dbo.Names; SELECT id, HASHBYTES('SHA2_256', CAST(t AS \
                 varbinary(max))), HASHBYTES('SHA2_256', b) FROM dbo.Large ORDER BY id; SELECT CAST(Zero AS \
                 varbinary(8)) FROM dbo.Names WHERE Name = 'a1'; BEGIN TRANSACTION; INSERT INTO dbo.Items (ItemID) \
                 VALUES (9); INSERT INTO dbo.Emptied (x) VALUES (9); INSERT INTO dbo.Unused (x) VALUES (9); SELECT \
                 (SELECT RowID FROM dbo.Items WHERE ItemID = 9), (SELECT id FROM dbo.Emptied), (SELECT id FROM \
                 dbo.Unused); ROLLBACK TRANSACTION;";
    let there = [&old, &copy, &half].map(|name| sqlcmd(&place, name, &["-Q", asked]).unwrap());
    eprintln!("{}", there[0]);
    assert_eq!(there[0], there[1]);
    assert_eq!(there[0], there[2]);
    assert!(there[0].trim_end().ends_with("4 20 7"), "{}", there[0]);
    from_a_sqlite_file(&s, &place, &lite, &open);

    // A second run fails and leaves the copy as it is; with -b sqlcmd says so too.
    assert!(run(&copy, &first.path).is_err());
    assert!(
        s.differences(at, Against::Connection { index: copied })
            .tables
            .is_empty()
    );

    // Only the changes, then again: the rows are not there any more, so nothing happens.
    let change = "UPDATE dbo.Items SET Wide = N'x', Rate = 0.3E0 WHERE ItemID = 1001; DELETE FROM dbo.Mobs WHERE MobID = 7; \
                  INSERT INTO dbo.MobItems VALUES (1, 200, 4); UPDATE dbo.NoKey SET a = 2 WHERE b IS NULL;";
    sqlcmd(&place, &old, &["-Q", change]).unwrap();
    let against = Against::Connection { index: copied };
    let diff = s.changes(at, against, Form::SqlServer, "diff.sql").unwrap();
    run(&copy, &diff.path).unwrap();
    assert!(s.differences(at, against).tables.is_empty());
    assert!(run(&copy, &diff.path).is_err());
    assert!(s.differences(at, against).tables.is_empty());
}
