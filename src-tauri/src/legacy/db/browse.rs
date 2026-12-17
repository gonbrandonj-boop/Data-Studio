//! Browse: any table of the old server's database, read only, a page at a time. Every value
//! is read as text, cast by the database itself, so a page shows what the database holds whatever the column's type.
//! Table and column names are the catalog's own, checked against it before they are quoted into a statement; values
//! go as parameters.

use serde::Serialize;

use super::{Session, Value, quote};
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// The rows a page holds at most.
pub(crate) const MOST: u64 = 1000;

/// A column of a table of the database: its name as the catalog spells it, its type, and whether the database numbers
/// it itself (an identity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DbColumn {
    pub name: String,
    pub kind: String,
    pub identity: bool,
}

/// The type in the studio's own words for a column of its database files (`text numeric(19,4)`, `blob varbinary(8)`):
/// `text` or `blob` first, for SQLite to keep the value as it is written.
fn own_words(kind: &str) -> Option<&str> {
    (kind.strip_prefix("text ")).or_else(|| kind.strip_prefix("blob "))
}

/// A type's name alone, in lower case: without the length or digits a SQLite file declares with it (`VARCHAR(32)`), and
/// without what the studio's own database files put first.
pub(crate) fn base(kind: &str) -> String {
    let kind = kind.to_lowercase();
    let name = own_words(&kind).unwrap_or(&kind);
    let name = name.split('(').next().unwrap_or_default();
    name.trim().to_owned()
}

/// The name the pages, a save and the script of one table know a type by: as it is declared, in lower case. A length
/// (`INT(11)`, `VARBINARY(8)`) makes it another, unknown one, but not in the studio's own words.
pub(crate) fn known(kind: &str) -> String {
    let lower = kind.to_lowercase();
    match own_words(&lower) {
        Some(_) => base(kind),
        None => lower,
    }
}

impl DbColumn {
    /// A whole number: the value goes as one.
    pub(crate) fn is_int(&self) -> bool {
        matches!(
            known(&self.kind).as_str(),
            "tinyint"
                | "smallint"
                | "int"
                | "bigint"
                | "bit"
                | "integer"
                | "int2"
                | "int4"
                | "int8"
        )
    }

    /// Bytes, which no page or script shows as text.
    pub(crate) fn is_binary(&self) -> bool {
        matches!(
            known(&self.kind).as_str(),
            "binary" | "varbinary" | "image" | "timestamp" | "rowversion" | "bytea" | "blob"
        )
    }
}

/// One page of a table: its columns, the rows from `offset`, and how many rows match.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DbPage {
    pub table: String,
    pub columns: Vec<DbColumn>,
    pub rows: Vec<Vec<Option<String>>>,
    pub total: u64,
    pub offset: u64,
}

/// The `n`th parameter's mark (from 1) in `engine`'s statements.
pub(crate) fn param(engine: Engine, n: usize) -> String {
    match engine {
        Engine::SqlServer => format!("@P{n}"),
        Engine::Postgres => format!("${n}"),
        Engine::Sqlite => format!("?{n}"),
    }
}

/// `table` as the catalog spells it, in any letter case; refused when the old server's schema has no such table.
pub(crate) fn table_of(session: &Session, table: &str) -> CommandResult<String> {
    (session.tables.iter())
        .find(|t| t.eq_ignore_ascii_case(table))
        .cloned()
        .ok_or_else(|| {
            CommandError::new(
                "invalid_input",
                format!("{} has no table {table}", session.schema),
            )
        })
}

/// The schema and table, quoted for `engine`.
pub(crate) fn full_name(engine: Engine, schema: &str, table: &str) -> String {
    format!("{}.{}", quote(engine, schema), quote(engine, table))
}

/// `column` read as text by the database.
pub(crate) fn text_of(engine: Engine, column: &DbColumn) -> String {
    let name = quote(engine, &column.name);
    match engine {
        Engine::Postgres => format!("{name}::text"),
        Engine::SqlServer if column.is_binary() => {
            format!("CONVERT(nvarchar(max), CONVERT(varbinary(max), {name}), 1)")
        }
        // ISO 8601, which reads back the same whatever the server's language.
        Engine::SqlServer if column.kind.to_lowercase().contains("date") => {
            format!("CONVERT(nvarchar(max), {name}, 126)")
        }
        Engine::SqlServer => format!("CAST({name} AS nvarchar(max))"),
        // Bytes as hex, as SQL Server's CONVERT style 1 shows them less its 0x.
        Engine::Sqlite if column.is_binary() => {
            format!("CASE WHEN {name} IS NULL THEN NULL ELSE hex({name}) END")
        }
        Engine::Sqlite => format!("CAST({name} AS TEXT)"),
    }
}

/// The columns of `table` (the catalog's spelling), in their order.
pub(crate) fn columns(session: &mut Session, table: &str) -> CommandResult<Vec<DbColumn>> {
    let statement = match session.engine {
        Engine::SqlServer => {
            "SELECT CAST(COLUMN_NAME AS nvarchar(max)), CAST(DATA_TYPE AS nvarchar(max)), \
             CAST(COLUMNPROPERTY(OBJECT_ID(QUOTENAME(TABLE_SCHEMA) + '.' + QUOTENAME(TABLE_NAME)), COLUMN_NAME, \
             'IsIdentity') AS nvarchar(1)) FROM INFORMATION_SCHEMA.COLUMNS WHERE TABLE_SCHEMA = @P1 AND \
             TABLE_NAME = @P2 ORDER BY ORDINAL_POSITION"
        }
        Engine::Postgres => {
            "SELECT column_name::text, data_type::text, CASE WHEN is_identity = 'YES' OR column_default LIKE \
             'nextval(%' THEN '1' ELSE '0' END FROM information_schema.columns WHERE table_schema::text = $1::text \
             AND table_name::text = $2::text ORDER BY ordinal_position"
        }
        // A column the file numbers itself: the one INTEGER PRIMARY KEY, which names the row (its rowid).
        Engine::Sqlite => {
            "SELECT name, type, CASE WHEN pk = 1 AND upper(type) = 'INTEGER' AND (SELECT count(*) FROM \
             pragma_table_info(?2, ?1) WHERE pk > 0) = 1 THEN '1' ELSE '0' END FROM pragma_table_info(?2, ?1) \
             ORDER BY cid"
        }
    };
    let params = [
        Value::Text(session.schema.clone()),
        Value::Text(table.to_owned()),
    ];
    let rows = session.read(statement, &params)?;
    let columns: Vec<DbColumn> = rows
        .into_iter()
        .filter_map(|row| match row.as_slice() {
            [Some(name), Some(kind), identity] => Some(DbColumn {
                name: name.clone(),
                kind: kind.clone(),
                identity: identity.as_deref() == Some("1"),
            }),
            _ => None,
        })
        .collect();
    if columns.is_empty() {
        return Err(CommandError::new(
            "invalid_input",
            format!("{table}: the database shows none of its columns to this user"),
        ));
    }
    Ok(columns)
}

/// The column of `columns` named `name` in any letter case.
pub(crate) fn column<'a>(columns: &'a [DbColumn], name: &str) -> Option<&'a DbColumn> {
    columns.iter().find(|c| c.name.eq_ignore_ascii_case(name))
}

/// `column` of `table` as a sort takes it: with its table's name, because PostgreSQL takes a bare one for the text a
/// statement selects under that name, and sorts 10 before 2. A type no database sorts goes as its text.
pub(crate) fn sort_key(engine: Engine, table: &str, column: &DbColumn) -> String {
    let unsorted = [
        "text",
        "ntext",
        "image",
        "xml",
        "json",
        "geometry",
        "geography",
        "point",
        "line",
        "lseg",
        "box",
        "path",
        "polygon",
        "circle",
    ];
    let name = full_name(engine, table, &column.name);
    let kind = column.kind.to_lowercase();
    // A number the studio's own file keeps as text, every digit of it, sorts as the number it is.
    let number = matches!(base(&kind).as_str(), "numeric" | "decimal" | "money");
    if engine == Engine::Sqlite && number && own_words(&kind).is_some() {
        return format!("CAST({name} AS NUMERIC)");
    }
    match unsorted.contains(&kind.as_str()) {
        true => text_of(engine, column),
        false => name,
    }
}

/// The order pages of `table` follow: its first column, then every other, as rows that tie could show on two pages or on
/// none. One the database numbers itself needs no other.
pub(crate) fn page_order(engine: Engine, table: &str, columns: &[DbColumn]) -> String {
    let most = match columns.first() {
        Some(first) if first.identity => 1,
        _ => columns.len(),
    };
    let keys: Vec<String> = (columns[..most].iter())
        .map(|c| sort_key(engine, table, c))
        .collect();
    keys.join(", ")
}

/// A page of `table`: `limit` rows (at most [`MOST`]) from `offset`, in [`page_order`]; with `filter`
/// (a column and a value), only the rows whose value of that column reads as the value.
pub(crate) fn page(
    session: &mut Session,
    table: &str,
    filter: Option<(&str, &str)>,
    offset: u64,
    limit: u64,
) -> CommandResult<DbPage> {
    let engine = session.engine;
    let table = table_of(session, table)?;
    let columns = columns(session, &table)?;
    let name = full_name(engine, &session.schema, &table);
    let (filtered, mut params) = match filter {
        None => (String::new(), Vec::new()),
        Some((by, value)) => {
            let by = column(&columns, by).ok_or_else(|| {
                CommandError::new("invalid_input", format!("{table} has no column {by}"))
            })?;
            let value = Value::Text(value.trim().to_owned());
            let mark = match engine {
                Engine::SqlServer | Engine::Sqlite => param(engine, 1),
                Engine::Postgres => format!("{}::text", param(engine, 1)),
            };
            (
                format!(" WHERE {} = {mark}", text_of(engine, by)),
                vec![value],
            )
        }
    };
    let count = match engine {
        Engine::SqlServer => {
            format!("SELECT CAST(COUNT_BIG(*) AS nvarchar(20)) FROM {name}{filtered}")
        }
        Engine::Postgres => format!("SELECT count(*)::text FROM {name}{filtered}"),
        Engine::Sqlite => format!("SELECT CAST(count(*) AS TEXT) FROM {name}{filtered}"),
    };
    let total = session.read(&count, &params)?;
    let total = (total.first().and_then(|r| r.first()).cloned().flatten())
        .and_then(|t| t.parse().ok())
        .unwrap_or_default();
    let texts: Vec<String> = columns.iter().map(|c| text_of(engine, c)).collect();
    let order = page_order(engine, &table, &columns);
    let (at, most) = (
        param(engine, params.len() + 1),
        param(engine, params.len() + 2),
    );
    let paged = match engine {
        Engine::SqlServer => {
            format!("ORDER BY {order} OFFSET {at} ROWS FETCH NEXT {most} ROWS ONLY")
        }
        Engine::Postgres => format!("ORDER BY {order} LIMIT {most}::bigint OFFSET {at}::bigint"),
        Engine::Sqlite => format!("ORDER BY {order} LIMIT {most} OFFSET {at}"),
    };
    let statement = format!("SELECT {} FROM {name}{filtered} {paged}", texts.join(", "));
    params.push(Value::Int(i64::try_from(offset).unwrap_or(i64::MAX)));
    params.push(Value::Int(
        i64::try_from(limit.min(MOST)).unwrap_or_default(),
    ));
    let rows = session.read(&statement, &params)?;
    Ok(DbPage {
        table,
        columns,
        rows,
        total,
        offset,
    })
}

/// Every row of `table` (the catalog's spelling), `columns` of it as text, in the order of its first column.
pub(crate) fn rows(
    session: &mut Session,
    table: &str,
    columns: &[DbColumn],
) -> CommandResult<Vec<Vec<Option<String>>>> {
    let engine = session.engine;
    let texts: Vec<String> = columns.iter().map(|c| text_of(engine, c)).collect();
    let statement = format!(
        "SELECT {} FROM {} ORDER BY {}",
        texts.join(", "),
        full_name(engine, &session.schema, table),
        sort_key(engine, table, &columns[0])
    );
    session.read(&statement, &[])
}
