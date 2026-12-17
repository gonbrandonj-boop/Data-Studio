//! Every row of a table, each value as text that holds all of it. [`browse::text_of`] is for the eye: SQL Server's
//! `CAST` cuts a float to 6 digits and money to 2 decimals, and SQLite's a float to 15 digits. Rows come a page at a
//! time, so that no statement runs into its 30 seconds and no table is in memory whole.

use super::super::browse;
use super::super::{Cell, Session, Stop, Txn, Value, quote};
use super::catalog::{Column, Table};
use super::collation;
use super::ddl::type_name;
use super::kind::Kind;
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// The rows read at a time.
const PAGE: usize = 2000;
/// The bytes of a SQLite file's rows after which a page ends whatever their number.
const BYTES: usize = 16 * 1024 * 1024;
/// The bytes one value may have. SQL Server takes a batch of 256 MB (65,536 packets of sqlcmd's 4,096 bytes), in which a
/// letter written as hex takes eight.
const MOST: usize = 16 * 1024 * 1024;
/// PostgreSQL's cursor over the table being read.
const CURSOR: &str = "studio_rows";

pub(super) type Row = Vec<Option<String>>;

/// Runs `work` while the database shows `session` one moment of itself, whatever other programs change meanwhile (SQL
/// Server has no such moment without holding them up: [`pages`] counts the rows there), or until `stop`. Nothing is
/// changed.
pub(super) fn at_one_moment<T>(
    session: &mut Session,
    stop: &Stop,
    work: impl FnOnce(&mut Session) -> CommandResult<T>,
) -> CommandResult<T> {
    session.transaction(Txn::Read)?;
    session.stop_by(Some(stop.clone()));
    let done = match session.engine {
        // Until the transaction ends: values spelled the same whatever the server's settings, rows a policy hides an
        // error and no silence, and a table read from its start.
        Engine::Postgres => session
            .read(
                "SELECT set_config('datestyle', 'ISO, YMD', true), set_config('timezone', 'UTC', true), \
                 set_config('intervalstyle', 'postgres', true), set_config('bytea_output', 'hex', true), \
                 set_config('extra_float_digits', '3', true), set_config('row_security', 'off', true), \
                 set_config('synchronize_seqscans', 'off', true)",
                &[],
            )
            .and_then(|_| work(session)),
        Engine::SqlServer | Engine::Sqlite => work(session),
    };
    session.stop_by(None);
    let ended = match session.engine {
        Engine::SqlServer => Ok(()),
        Engine::Postgres | Engine::Sqlite => session.transaction(Txn::Rollback),
    };
    // Nothing was changed, and what the work made is in its place: a failed end takes none of it back.
    if let Err(e) = ended {
        tracing::warn!("the end of reading a database failed: {}", e.message);
    }
    done
}

/// `column` read as text with nothing of it lost.
fn exact(engine: Engine, column: &Column) -> String {
    let name = quote(engine, &column.name);
    match (engine, column.kind) {
        // The driver gives each value as the file holds it.
        (Engine::Sqlite, _) => name,
        (Engine::Postgres, Kind::Money) => format!("{name}::numeric::text"),
        (Engine::Postgres, _) => format!("{name}::text"),
        // The float's own bytes: no style before SQL Server 2016 writes all its digits.
        (_, Kind::Real) => format!("CONVERT(nvarchar(18), CONVERT(binary(4), {name}), 1)"),
        (_, Kind::Float) => format!("CONVERT(nvarchar(18), CONVERT(binary(8), {name}), 1)"),
        (_, Kind::Money) => format!("CONVERT(nvarchar(40), {name}, 2)"),
        (_, Kind::Bytes { .. }) => {
            format!("CONVERT(nvarchar(max), CONVERT(varbinary(max), {name}), 1)")
        }
        (
            _,
            Kind::Date
            | Kind::DateTime
            | Kind::DateTime2(_)
            | Kind::SmallDateTime
            | Kind::Offset(_),
        ) => format!("CONVERT(nvarchar(40), {name}, 126)"),
        (_, Kind::Time(_)) => format!("CONVERT(nvarchar(40), {name}, 121)"),
        _ => format!("CAST({name} AS nvarchar(max))"),
    }
}

/// A value [`exact`] read, as [`super::value`] takes it: bytes as plain hex, a float from its bytes.
fn tidy(engine: Engine, column: &Column, text: String) -> Result<String, String> {
    let bits = || {
        let hex = text.strip_prefix("0x")?;
        u64::from_str_radix(hex, 16).ok()
    };
    let unread = || "its float could not be read".to_owned();
    Ok(match (engine, column.kind) {
        (Engine::SqlServer, Kind::Real) => {
            let bits = bits().and_then(|b| u32::try_from(b).ok());
            f32::from_bits(bits.ok_or_else(unread)?).to_string()
        }
        (Engine::SqlServer, Kind::Float) => f64::from_bits(bits().ok_or_else(unread)?).to_string(),
        (Engine::SqlServer, Kind::Bytes { .. }) => text.trim_start_matches("0x").to_owned(),
        (Engine::Postgres, Kind::Bytes { .. }) => {
            text.trim_start_matches("\\x").to_ascii_uppercase()
        }
        (Engine::Postgres, Kind::Bool) => if text == "true" { "1" } else { "0" }.to_owned(),
        _ => text,
    })
}

/// Gives `each` every row of `table`, its columns in their order, a page at a time, and says how many there were.
pub(super) fn pages(
    session: &mut Session,
    table: &Table,
    mut each: impl FnMut(Vec<Row>) -> CommandResult<()>,
) -> CommandResult<u64> {
    let engine = session.engine;
    let named =
        |e: CommandError| CommandError::new(e.code, format!("{}: {}", table.name, e.message));
    let mut read = 0u64;
    let mut take = |rows: Vec<Row>| -> CommandResult<()> {
        let mut tidied = Vec::with_capacity(rows.len());
        for row in rows {
            read += 1;
            let row = (row.into_iter().zip(&table.columns))
                .map(|(value, column)| {
                    let value = value.map(|text| tidy(engine, column, text)).transpose();
                    let value = value.and_then(|value| sized(column, value));
                    value.map_err(|why| refused(table, &format!("row {read}"), &column.name, &why))
                })
                .collect::<CommandResult<Row>>()?;
            tidied.push(row);
        }
        each(tidied)
    };
    let columns: Vec<String> = table.columns.iter().map(|c| exact(engine, c)).collect();
    let select = format!(
        "{} FROM {}{}",
        columns.join(", "),
        if table.only { "ONLY " } else { "" },
        browse::full_name(engine, &session.schema, &table.source)
    );
    match engine {
        Engine::Postgres => {
            let order = order_by(&table.order);
            let open = format!("DECLARE {CURSOR} NO SCROLL CURSOR FOR SELECT {select}{order}");
            session.read(&open, &[]).map_err(named)?;
            loop {
                let rows = session
                    .read(&format!("FETCH FORWARD {PAGE} FROM {CURSOR}"), &[])
                    .map_err(named)?;
                if rows.is_empty() {
                    break;
                }
                take(rows)?;
            }
            session
                .read(&format!("CLOSE {CURSOR}"), &[])
                .map_err(named)?;
        }
        Engine::Sqlite => {
            // One statement from the first row to the last, so no page counts its way to where it starts.
            let all = format!("SELECT {select}{}", order_by(&table.order));
            let (mut page, mut bytes, mut n) = (Vec::new(), 0, 0u64);
            let mut ended = Ok(());
            let mut one = |cells: Vec<Cell>| -> CommandResult<()> {
                n += 1;
                let row = (cells.into_iter().zip(&table.columns))
                    .map(|(cell, column)| {
                        cell.map_err(|why| refused(table, &format!("row {n}"), &column.name, &why))
                    })
                    .collect::<CommandResult<Row>>()?;
                bytes += row.iter().flatten().map(String::len).sum::<usize>();
                page.push(row);
                if page.len() < PAGE && bytes < BYTES {
                    return Ok(());
                }
                bytes = 0;
                take(std::mem::take(&mut page))
            };
            session
                .rows(&all, MOST, &mut |cells| {
                    ended = one(cells);
                    ended.is_ok()
                })
                .map_err(named)?;
            ended?;
            take(page)?;
        }
        Engine::SqlServer => {
            by_key(session, table, &select, &mut take).map_err(named)?;
            let name = browse::full_name(engine, &session.schema, &table.source);
            let count = format!("SELECT CAST(COUNT_BIG(*) AS nvarchar(20)) FROM {name}");
            let held = session.read(&count, &[]).map_err(named)?;
            let held = held.first().and_then(|r| r.first()?.as_ref()?.parse().ok());
            if held != Some(read) {
                return Err(CommandError::new(
                    "database",
                    format!(
                        "{}: its rows changed while they were read. Stop the program that changes them (the game \
                         server), then save again",
                        table.name
                    ),
                ));
            }
        }
    }
    Ok(read)
}

/// `value` of `column`, when it is not too large for a file.
fn sized(column: &Column, value: Option<String>) -> Cell {
    let bytes = value.as_ref().map_or(0, |t| match column.kind {
        Kind::Bytes { .. } => t.len() / 2,
        _ => t.len(),
    });
    match bytes > MOST {
        true => Err(too_big(bytes)),
        false => Ok(value),
    }
}

/// Why a value of so many `bytes` is in no file.
pub(in crate::legacy::db) fn too_big(bytes: usize) -> String {
    format!(
        "it has {bytes} bytes, and one value in a file may have {} MB",
        MOST / 1024 / 1024
    )
}

fn order_by(keys: &[String]) -> String {
    match keys.is_empty() {
        true => String::new(),
        false => format!(" ORDER BY {}", keys.join(", ")),
    }
}

/// SQL Server's pages: each starts after the last key of the one before, so rows added meanwhile move no page. A table
/// with no key to page by is read in one statement.
fn by_key(
    session: &mut Session,
    table: &Table,
    select: &str,
    take: &mut impl FnMut(Vec<Row>) -> CommandResult<()>,
) -> CommandResult<()> {
    let keys: Vec<usize> = (table.page_by.iter())
        .filter_map(|k| table.columns.iter().position(|c| &c.name == k))
        .collect();
    if keys.is_empty() {
        let rows = session.read(&format!("SELECT {select}"), &[])?;
        return take(rows);
    }
    let name = |k: usize| quote(Engine::SqlServer, &table.columns[k].name);
    // As the column's own type and in its own code page: another's could lose a letter, and with it rows.
    let mark = |n: usize| {
        let column = &table.columns[keys[n]];
        let kind = type_name(table, column, Engine::SqlServer);
        let rules = (column.collation.as_deref()).and_then(collation::known);
        let rules = rules.map_or(String::new(), |r| format!(" COLLATE {r}"));
        let param = browse::param(Engine::SqlServer, n + 1);
        format!("CAST({param}{rules} AS {kind})")
    };
    let after: Vec<String> = (0..keys.len())
        .map(|n| {
            let same: String = (0..n)
                .map(|m| format!("{} = {} AND ", name(keys[m]), mark(m)))
                .collect();
            format!("({same}{} > {})", name(keys[n]), mark(n))
        })
        .collect();
    let order = order_by(&keys.iter().map(|&k| name(k)).collect::<Vec<_>>());
    let mut last: Vec<Value> = Vec::new();
    loop {
        let from = match last.is_empty() {
            true => String::new(),
            false => format!(" WHERE {}", after.join(" OR ")),
        };
        let rows = session.read(&format!("SELECT TOP ({PAGE}) {select}{from}{order}"), &last)?;
        let full = rows.len() == PAGE;
        if let Some(row) = rows.last() {
            last = (keys.iter())
                .map(|&k| match (&row[k], table.columns[k].kind) {
                    (Some(t), Kind::Int(_)) => t.parse().map_or(Value::Null, Value::Int),
                    (Some(t), _) => Value::Text(t.clone()),
                    (None, _) => Value::Null,
                })
                .collect();
        }
        take(rows)?;
        if !full {
            return Ok(());
        }
    }
}

/// Every row of `table` at once, for a comparison.
pub(super) fn all(session: &mut Session, table: &Table) -> CommandResult<Vec<Row>> {
    let mut out = Vec::new();
    pages(session, table, |mut rows| {
        out.append(&mut rows);
        Ok(())
    })?;
    Ok(out)
}

/// Row `n` of `table` (from 1, in the order it is read) as words say it, with its key's values; only those without `n`.
pub(super) fn row_name(table: &Table, n: Option<u64>, row: &Row) -> String {
    let key: Vec<String> = (table.columns.iter().zip(row))
        .filter(|(c, _)| table.key.contains(&c.name))
        .map(|(c, v)| format!("{} {}", c.name, v.as_deref().unwrap_or("NULL")))
        .collect();
    let row = n.map_or("row".to_owned(), |n| format!("row {n}"));
    match key.is_empty() {
        true => row,
        false => format!("{row} ({})", key.join(", ")),
    }
}

/// The words for a value that cannot be written: its table, its row ([`row_name`]), its column.
pub(super) fn refused(table: &Table, row: &str, column: &str, why: &str) -> CommandError {
    let what = format!("{}, {row}, {column}: {why}. Nothing was saved.", table.name);
    CommandError::new("invalid_input", what)
}
