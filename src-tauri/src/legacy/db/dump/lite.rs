//! SQLite, on both sides. A file any program made may hold in a column what its type does not say, so it is looked
//! through before its rows are read ([`settle`]). And the database file the studio makes: the tables with their rows,
//! a copy of those rows as they were first saved (`studio_original_<table>`), and what the source's catalog said of
//! them ([`super::facts`]), for a later save to say what changed and to bring the source's own types back.

use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection as Db, OpenFlags};

use super::super::sqlite::STEPS;
use super::super::{Session, Stop, browse, quote};
use super::catalog::{Column, Side, Table};
use super::ddl::type_name;
use super::kind::{Kind, TEXT};
use super::own::original;
use super::read::refused;
use super::scripted::Out;
use super::write::Notes;
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// The database file while it is made.
pub(super) struct DbFile(Db);

impl DbFile {
    /// A new file at `path`, which must not be there. Nothing of it is anyone's before it is renamed, so a stop in the
    /// middle needs no journal.
    pub(super) fn create(path: &Path, stop: &Stop) -> CommandResult<Self> {
        std::fs::File::create_new(path)?;
        let mut db = Db::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(told)?;
        db.execute_batch(
            "PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF; PRAGMA encoding = 'UTF-8'",
        )
        .map_err(told)?;
        // As the connection that reads: no function a schema names, nothing that corrupts the file, no other file.
        db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)
            .and_then(|_| db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true))
            .and_then(|_| db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0))
            .map_err(told)?;
        let stop = stop.clone();
        db.progress_handler(STEPS, Some(move || stop.asked()))
            .map_err(told)?;
        Ok(Self(db))
    }

    /// Keeps the rows of `tables` a second time, as they are now.
    pub(super) fn keep_original(&mut self, tables: &[Table]) -> CommandResult<()> {
        for table in tables {
            let columns: Vec<String> = (table.columns.iter())
                .map(|c| {
                    let kind = type_name(table, c, Engine::Sqlite);
                    format!("{} {kind}", quote(Engine::Sqlite, &c.name))
                })
                .collect();
            let copy = quote(Engine::Sqlite, &original(&table.name));
            let source = quote(Engine::Sqlite, &table.name);
            self.put(&format!(
                "CREATE TABLE {copy} ({});\nINSERT INTO {copy} SELECT * FROM {source};\n",
                columns.join(", ")
            ))?;
        }
        Ok(())
    }

    /// Closes the file, whole and on the disk.
    pub(super) fn finish(self, path: &Path) -> CommandResult<()> {
        let sound: String = (self.0)
            .query_row("PRAGMA quick_check", (), |r| r.get(0))
            .map_err(told)?;
        if sound != "ok" {
            return Err(CommandError::new(
                "database",
                format!("The database file was not written whole: {sound}"),
            ));
        }
        self.0.close().map_err(|(_, e)| told(e))?;
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)?
            .sync_all()?;
        Ok(())
    }
}

impl Out for DbFile {
    fn put(&mut self, sql: &str) -> CommandResult<()> {
        self.0.execute_batch(sql).map_err(told)
    }
}

fn told(e: rusqlite::Error) -> CommandError {
    CommandError::new(
        "database",
        format!("The database file could not be written: {e}"),
    )
}

/// What a column holds, whatever its type says.
struct Held {
    ints: bool,
    reals: bool,
    texts: bool,
    blobs: bool,
    /// The least and the greatest whole number.
    range: Option<(i64, i64)>,
    /// The letters of the longest text.
    longest: u32,
    /// A text that starts as no date does.
    no_date: bool,
    /// The most digits of a second a text has, its last zeros aside.
    digits: u8,
    /// A text with a thousandth of a second between those SQL Server's `datetime` has.
    off_grid: bool,
}

/// The columns looked through in one statement: SQLite gives at most 2,000 values a row.
const AT_ONCE: usize = 100;

/// Looks through `table` of a SQLite file and gives each column the kind its values have: one without a type by what it
/// holds and, for another engine (`to`), one too narrow for its values as wide as they need. Refused when bytes and
/// letters are mixed: as text they would come out as something else.
pub(super) fn settle(
    session: &mut Session,
    table: &mut Table,
    to: Engine,
    notes: &mut Notes,
) -> CommandResult<()> {
    let from = browse::full_name(Engine::Sqlite, &session.schema, &table.source);
    let mut held = Vec::new();
    for columns in table.columns.chunks(AT_ONCE) {
        held.extend(look(session, &from, columns, to)?);
    }
    for (at, held) in held.into_iter().enumerate() {
        let column = table.columns[at].clone();
        // A type of another engine alone (`xml`): its text, as it came.
        if matches!(column.kind, Kind::Other | Kind::Own(..))
            && !matches!(column.said, Some((Engine::Sqlite, _)))
        {
            continue;
        }
        let bytes = matches!(column.kind, Kind::Bytes { .. });
        let odd = match column.kind {
            Kind::Bytes { .. } => (held.ints || held.reals || held.texts).then_some("<> 'blob'"),
            Kind::Other if !(held.ints || held.reals || held.texts) => None,
            _ => held.blobs.then_some("= 'blob'"),
        };
        if let Some(odd) = odd {
            let why = match bytes {
                true => "it holds a number or a text in a column of bytes",
                false => "it holds bytes in a column of another type",
            };
            return Err(mixed(session, table, &from, &column, odd, why));
        }
        let kind = settled(&column, &held, to);
        let Some(kind) = kind else {
            let why = "its column has no type and holds both numbers and texts";
            return Err(mixed(session, table, &from, &column, "= 'text'", why));
        };
        if kind != column.kind {
            if column.kind != Kind::Other && to != Engine::Sqlite {
                notes.add(format!(
                    "{}.{} gets a wider type than the file declares ({}), as its values need it",
                    table.name,
                    column.name,
                    column.said.as_ref().map_or("none", |(_, t)| t.as_str())
                ));
            }
            let column = &mut table.columns[at];
            column.kind = kind;
            // Its own type stays in its own engine: SQLite holds the value in it as it is.
            if !matches!(column.said, Some((Engine::Sqlite, _))) {
                column.said = None;
            }
        }
    }
    Ok(())
}

/// The kind `column` has by what it holds; `None`: no one kind holds it all.
fn settled(column: &Column, held: &Held, to: Engine) -> Option<Kind> {
    let declared = column.said.as_ref().map_or("", |(_, t)| t.as_str());
    let numbers = held.ints || held.reals;
    let finer = |p: u8| held.digits > p && !numbers && !held.no_date;
    Some(match column.kind {
        // A time keeps the digits it has where its column takes fewer, in a file too: a later script has them again.
        Kind::DateTime
            if finer(3) || (to == Engine::SqlServer && held.off_grid && finer(0)) =>
        {
            Kind::DateTime2(held.digits.min(7))
        }
        Kind::DateTime2(p) if p < 7 && finer(p) => Kind::DateTime2(held.digits.min(7)),
        Kind::Time(p) if p < 7 && held.digits > p && !numbers => Kind::Time(held.digits.min(7)),
        Kind::Other if held.blobs => Kind::Bytes {
            len: None,
            fixed: false,
        },
        // SQLite makes the same numbers of a text again by the column's type; without a type it would not.
        Kind::Other if held.texts && numbers && declared.is_empty() => return None,
        Kind::Other if held.texts || !numbers => TEXT,
        Kind::Other if held.ints && held.reals => Kind::Decimal(None),
        Kind::Other if held.reals => Kind::Float,
        Kind::Other => Kind::Int(8),
        kind if to == Engine::Sqlite => kind,
        Kind::Int(bytes) => {
            let (low, high) = held.range.unwrap_or_default();
            let fits = |bytes: u8| match bytes {
                1 => low >= 0 && high <= 255,
                2 => low >= i64::from(i16::MIN) && high <= i64::from(i16::MAX),
                4 => low >= i64::from(i32::MIN) && high <= i64::from(i32::MAX),
                _ => true,
            };
            let wide = [1, 2, 4, 8].into_iter().find(|b| *b >= bytes && fits(*b));
            Kind::Int(wide.unwrap_or(8))
        }
        Kind::Text {
            len: Some(n), wide, ..
        } if held.longest > n => Kind::Text {
            len: None,
            wide,
            fixed: false,
        },
        Kind::Date
        | Kind::DateTime
        | Kind::DateTime2(_)
        | Kind::SmallDateTime
        | Kind::Offset(_)
            // PostgreSQL reads its own `infinity` and years before Christ; what it does not is refused by its row.
            if (numbers || held.no_date)
                && !matches!(column.said, Some((Engine::Postgres, _)) if to == Engine::Postgres) =>
        {
            TEXT
        }
        kind => kind,
    })
}

/// What each of `columns` of `from` holds, its texts as long as `to` counts them: SQL Server takes an emoji for two
/// letters, so a text with one may count as longer there than it is, never as shorter.
fn look(
    session: &mut Session,
    from: &str,
    columns: &[Column],
    to: Engine,
) -> CommandResult<Vec<Held>> {
    const ASKED: usize = 10;
    let asked: Vec<String> = (columns.iter())
        .map(|c| {
            let name = quote(Engine::Sqlite, &c.name);
            let long = match to {
                Engine::SqlServer => format!(
                    "length({name}) + CASE WHEN {name} GLOB '*[\u{10000}-\u{10FFFF}]*' THEN (length(CAST({name} AS \
                     BLOB)) - length({name})) / 3 ELSE 0 END"
                ),
                _ => format!("length({name})"),
            };
            let is = |kind: &str| format!("typeof({name}) = '{kind}'");
            // What follows the point: no other column is asked, as its texts may be long.
            let (digits, off) = match c.kind {
                Kind::DateTime | Kind::DateTime2(_) | Kind::Time(_) => {
                    let part = format!("rtrim(substr({name}, instr({name}, '.') + 1), '0')");
                    let timed = format!("instr({name}, '.') > 0");
                    (
                        format!("max(CASE WHEN {timed} THEN min(length({part}), 9) END)"),
                        format!("max({timed} AND length({part}) = 3 AND {part} NOT GLOB '*[37]')"),
                    )
                }
                _ => ("NULL".to_owned(), "NULL".to_owned()),
            };
            format!(
                "max({}), max({}), max({}), max({}), min(CASE WHEN {int} THEN {name} END), max(CASE WHEN {int} THEN \
                 {name} END), max(CASE WHEN {text} THEN {long} END), max(CASE WHEN {text} THEN {name} NOT \
                 GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]*' END), {digits}, {off}",
                is("integer"),
                is("real"),
                is("text"),
                is("blob"),
                int = is("integer"),
                text = is("text"),
            )
        })
        .collect();
    let rows = session.read(&format!("SELECT {} FROM {from}", asked.join(", ")), &[])?;
    let cells = rows.into_iter().next().unwrap_or_default();
    Ok((cells.chunks(ASKED))
        .map(|c| {
            let number = |at: usize| c[at].as_ref().and_then(|t| t.parse::<i64>().ok());
            let yes = |at: usize| number(at) == Some(1);
            Held {
                ints: yes(0),
                reals: yes(1),
                texts: yes(2),
                blobs: yes(3),
                range: number(4).zip(number(5)),
                longest: number(6)
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or_default(),
                no_date: yes(7),
                digits: number(8)
                    .and_then(|n| u8::try_from(n).ok())
                    .unwrap_or_default(),
                off_grid: yes(9),
            }
        })
        .collect())
}

/// The words for the first row of `column` whose value is stored as `odd` says.
fn mixed(
    session: &mut Session,
    table: &Table,
    from: &str,
    column: &Column,
    odd: &str,
    why: &str,
) -> CommandError {
    let order = match table.order.is_empty() {
        true => "1".to_owned(),
        false => table.order.join(", "),
    };
    let name = quote(Engine::Sqlite, &column.name);
    let found = session.read(
        &format!(
            "SELECT n FROM (SELECT row_number() OVER (ORDER BY {order}) AS n, typeof({name}) AS held FROM {from}) WHERE \
             held {odd} AND held <> 'null' ORDER BY n LIMIT 1"
        ),
        &[],
    );
    let n = (found.ok()).and_then(|rows| rows.first()?.first()?.clone());
    let row = n.map_or("a row".to_owned(), |n| format!("row {n}"));
    refused(table, &row, &column.name, why)
}

/// Whether the numbers a database gave a column of `table` are each there once: SQLite's own numbering takes no two.
pub(super) fn numbers_once(session: &mut Session, table: &Table) -> CommandResult<bool> {
    let Some(column) = table.columns.iter().find(|c| c.identity.is_some()) else {
        return Ok(false);
    };
    let name = quote(session.engine, &column.name);
    let same = format!("count(*) - count(DISTINCT {name})");
    let text = match session.engine {
        Engine::Postgres => format!("({same})::text"),
        Engine::SqlServer => format!("CAST({same} AS nvarchar(20))"),
        Engine::Sqlite => same,
    };
    let from = browse::full_name(session.engine, &session.schema, &table.source);
    let rows = session.read(&format!("SELECT {text} FROM {from}"), &[])?;
    Ok(rows.first().and_then(|r| r.first()?.as_deref()) == Some("0"))
}

/// `side` for a file: SQLite numbers a column only as the whole key, so a table numbered by another is turned round
/// ([`super::ddl::for_sqlite`]) where its numbers allow it.
pub(super) fn turned(session: &mut Session, side: &mut Side) -> CommandResult<()> {
    for table in &mut side.tables {
        if let Some(made) = super::ddl::for_sqlite(table)
            && numbers_once(session, table)?
        {
            *table = made;
        }
    }
    Ok(())
}
