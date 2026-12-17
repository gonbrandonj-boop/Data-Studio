//! What a database's catalog says of its tables: columns with their whole types, keys, indexes, and what a file does
//! not carry. Only base tables; a view is named as left out. Read only.

use super::super::{Session, Value, browse, quote};
use super::catalog_sql::{COLUMNS, INDEXES, sql_server_type};
pub(super) use super::catalog_sql::{followers, left_out};
use super::collation;
use super::facts;
use super::kind::Kind;
use super::{known_key, own};
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// What a new row gets in a column, as `engine` writes it: to read ([`super::ddl::plain`]), never to write as it is.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Default {
    pub engine: Engine,
    pub text: String,
}

/// A column of a table.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Column {
    pub name: String,
    pub kind: Kind,
    /// Its whole type as its engine or a file said it, to read and to show: a statement is written from `kind` alone.
    /// `None` when the kind is the studio's own choice.
    pub said: Option<(Engine, String)>,
    pub nullable: bool,
    /// The database numbers it: the first number and the step.
    pub identity: Option<(i64, i64)>,
    /// The number it gave last, so the next is a step on, whatever rows are there; `None`: the rows say it.
    pub last: Option<i64>,
    pub default: Option<Default>,
    /// The database works it out from the others.
    pub computed: bool,
    /// The rules its letters are compared by, SQL Server's.
    pub collation: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Index {
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
}

/// A table: its name in words and files, and the one its rows are read from.
#[derive(Debug, Clone)]
pub(super) struct Table {
    pub name: String,
    pub source: String,
    pub columns: Vec<Column>,
    /// The primary key, in its order.
    pub key: Vec<String>,
    pub indexes: Vec<Index>,
    /// Indexes a file does not make, in words.
    pub left: Vec<String>,
    /// PostgreSQL: rows of tables that inherit from it are theirs, not its own.
    pub only: bool,
    /// What its rows are read in the order of; none: as the database has them.
    pub order: Vec<String>,
    /// SQL Server: the key its pages follow.
    pub page_by: Vec<String>,
}

impl Table {
    pub(super) fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }

    /// Whether `name` is in a key or an index.
    pub(super) fn indexed(&self, name: &str) -> bool {
        (self.key.iter()).any(|k| k == name)
            || (self.indexes.iter()).any(|i| i.columns.iter().any(|c| c == name))
    }
}

/// A database as a file is made of it: its tables, the schema and engine their names follow, and, for a file the studio
/// made, where its rows came from first.
pub(super) struct Side {
    pub engine: Engine,
    pub schema: String,
    pub tables: Vec<Table>,
}

type Cells = Vec<Option<String>>;

/// The base tables of `session`, by name. A partition is part of its table.
pub(super) fn names(session: &mut Session) -> CommandResult<Vec<(String, bool)>> {
    let statement = match session.engine {
        Engine::SqlServer => {
            "SELECT CAST(t.name AS nvarchar(max)), N'0' FROM sys.tables t JOIN sys.schemas s ON s.schema_id = \
             t.schema_id WHERE s.name = @P1 AND t.is_ms_shipped = 0"
        }
        Engine::Postgres => {
            "SELECT c.relname::text, CASE c.relkind WHEN 'r' THEN '1' ELSE '0' END FROM pg_catalog.pg_class c JOIN \
             pg_catalog.pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname::text = $1::text AND c.relkind IN \
             ('r', 'p') AND NOT c.relispartition"
        }
        Engine::Sqlite => {
            "SELECT name, '0' FROM pragma_table_list WHERE schema = ?1 AND type = 'table' AND name NOT LIKE \
             'sqlite\\_%' ESCAPE '\\'"
        }
    };
    let own = own::own(session)?;
    let rows = session.read(statement, &[Value::Text(session.schema.clone())])?;
    let mut names: Vec<(String, bool)> = (rows.into_iter())
        .filter_map(|row| {
            let mut cells = row.into_iter();
            Some((cells.next()??, cells.next()?.as_deref() == Some("1")))
        })
        .filter(|(name, _)| !own.contains(name))
        .collect();
    names.sort_by_cached_key(|(name, _)| (name.to_lowercase(), name.clone()));
    Ok(names)
}

/// The tables of `session`, in a file the studio made as their source had them ([`facts`]).
pub(super) fn side(session: &mut Session) -> CommandResult<Side> {
    let mut tables = Vec::new();
    for (name, only) in names(session)? {
        tables.push(table(session, &name, only)?);
    }
    let mut side = Side {
        engine: session.engine,
        schema: session.schema.clone(),
        tables,
    };
    if let Some(facts) = facts::read(session)? {
        facts.onto(&mut side);
    }
    Ok(side)
}

/// The table `source` of `session`.
pub(super) fn table(session: &mut Session, source: &str, only: bool) -> CommandResult<Table> {
    let engine = session.engine;
    let params = [
        Value::Text(session.schema.clone()),
        Value::Text(source.to_owned()),
    ];
    let mut columns = Vec::new();
    let mut key: Vec<(u32, String)> = Vec::new();
    let mut left = Vec::new();
    for cells in session.read(COLUMNS[at(engine)], &params)? {
        let sequence = (cells.get(9).cloned().flatten()).zip(cells.get(10).cloned().flatten());
        // SQL Server numbers a `decimal(38, 0)` too.
        let large = |n: usize| {
            let text = cells.get(n).and_then(Option::as_ref);
            engine == Engine::SqlServer && text.is_some_and(|t| t.parse::<i64>().is_err())
        };
        let (numbering, last) = (large(3) || large(4), large(12));
        let Some((mut column, place)) = column(engine, source, cells) else {
            continue;
        };
        let of = format!("{source}.{}", column.name);
        if numbering {
            left.push(format!(
                "how {of} is numbered: its first number or its step is larger than the studio counts"
            ));
        } else if last {
            left.push(format!(
                "the next number of {of} (the last one is larger than the studio counts): the highest row's is followed"
            ));
        }
        if let (Engine::Postgres, Some((_, step))) = (engine, column.identity) {
            match sequence {
                Some(of) => column.last = given(session, &of, step)?,
                None => left.push(format!(
                    "the next number of {source}.{} (its sequence is not its own, or not this user's to read): the \
                     highest row's is followed",
                    column.name
                )),
            }
        }
        if let Some(place) = place {
            key.push((place, column.name.clone()));
        }
        match column.kind {
            Kind::RowVersion => left.push(format!(
                "{source}.{}: a number the server gives each row as it changes (rowversion)",
                column.name
            )),
            _ => columns.push(column),
        }
    }
    if columns.is_empty() {
        return Err(CommandError::new(
            "invalid_input",
            format!("{source}: the database shows none of its columns to this user"),
        ));
    }
    key.sort();
    let mut made = Table {
        name: source.to_owned(),
        source: source.to_owned(),
        columns,
        key: key.into_iter().map(|(_, name)| name).collect(),
        indexes: Vec::new(),
        left,
        only,
        order: Vec::new(),
        page_by: Vec::new(),
    };
    indexes(&mut made, session.read(INDEXES[at(engine)], &params)?);
    order(&mut made, engine, session, &params)?;
    if engine == Engine::Sqlite {
        numbered(&mut made);
        if let Some(column) = made.columns.iter_mut().find(|c| c.identity.is_some()) {
            column.last = autoincrement(session, source)?;
        }
    }
    Ok(made)
}

/// The number before the next one of PostgreSQL's sequence `of` (its schema and name).
fn given(session: &mut Session, of: &(String, String), step: i64) -> CommandResult<Option<i64>> {
    let name = browse::full_name(Engine::Postgres, &of.0, &of.1);
    let asked = format!("SELECT last_value::text, is_called::int::text FROM {name}");
    let rows = session.read(&asked, &[])?;
    let row = rows.first().map_or(&[][..], Vec::as_slice);
    let cell = |n: usize| row.get(n).and_then(|c| c.as_deref());
    let last = cell(0).and_then(|t| t.parse::<i64>().ok());
    Ok(match cell(1) {
        Some("1") => last,
        _ => last.and_then(|n| n.checked_sub(step)),
    })
}

/// The highest number a table `AUTOINCREMENT` numbers ever had; `None`: SQLite goes on after the highest row.
fn autoincrement(session: &mut Session, table: &str) -> CommandResult<Option<i64>> {
    let kept = "SELECT 1 FROM main.sqlite_master WHERE name = 'sqlite_sequence'";
    if session.read(kept, &[])?.is_empty() {
        return Ok(None);
    }
    let asked = "SELECT seq FROM main.sqlite_sequence WHERE name = ?1";
    let rows = session.read(asked, &[Value::Text(table.to_owned())])?;
    Ok((rows.first()).and_then(|r| r.first()?.as_ref()?.parse().ok()))
}

/// Where `engine`'s statement is in [`COLUMNS`] and [`INDEXES`].
fn at(engine: Engine) -> usize {
    match engine {
        Engine::SqlServer => 0,
        Engine::Postgres => 1,
        Engine::Sqlite => 2,
    }
}

/// The column of a row of [`COLUMNS`], and its place in the primary key where that row says it.
fn column(engine: Engine, table: &str, cells: Cells) -> Option<(Column, Option<u32>)> {
    let cell = |n: usize| cells.get(n).cloned().flatten();
    let name = cell(0)?;
    let declared = match engine {
        Engine::SqlServer => sql_server_type(&cell(1)?, cell(9), cell(10), cell(11)),
        Engine::Postgres | Engine::Sqlite => cell(1).unwrap_or_default(),
    };
    let kind = Kind::of(engine, &declared);
    let computed = cell(6).as_deref() == Some("1");
    let number = |n: usize| cell(n).and_then(|t| t.parse::<i64>().ok());
    let whole = matches!(kind, Kind::Int(_) | Kind::Decimal(Some((_, 0))));
    let identity = number(3).zip(number(4)).filter(|_| whole);
    let place = cell(8).and_then(|t| t.parse::<u32>().ok());
    let in_known_key = known_key(table)
        .iter()
        .any(|k| k.eq_ignore_ascii_case(&name));
    let column = Column {
        last: identity
            .filter(|_| engine == Engine::SqlServer)
            .and_then(|(seed, step)| match cell(12) {
                Some(_) => number(12),
                None => seed.checked_sub(step),
            }),
        // SQLite numbers its one `INTEGER PRIMARY KEY`; the old server's own numbers (`ItemID`) are the database's own.
        identity: identity.or_else(|| {
            let numbers = engine == Engine::Sqlite && declared.eq_ignore_ascii_case("integer");
            (numbers && place == Some(1) && !in_known_key).then_some((1, 1))
        }),
        name,
        kind,
        said: Some((engine, declared)),
        nullable: cell(2).as_deref() == Some("1"),
        default: cell(5)
            .filter(|_| !computed && identity.is_none())
            .map(|text| Default { engine, text }),
        computed,
        collation: cell(7),
    };
    Some((column, place))
}

/// The rows of [`INDEXES`] into `table`: its key where its columns did not say it, the others in their order.
fn indexes(table: &mut Table, rows: Vec<Cells>) {
    let mut found: Vec<(Index, bool, bool)> = Vec::new();
    for cells in rows {
        let cell = |n: usize| cells.get(n).cloned().flatten();
        let on = |n: usize| cell(n).as_deref() == Some("1");
        let Some(name) = cell(0) else { continue };
        if found.last().is_none_or(|(i, ..)| i.name != name) {
            let index = Index {
                name,
                columns: Vec::new(),
                unique: on(2),
            };
            found.push((index, on(3), false));
        }
        if let Some((index, _, left)) = found.last_mut() {
            *left |= on(4);
            match cell(1) {
                Some(column) if table.column(&column).is_some() => index.columns.push(column),
                _ => *left = true,
            }
        }
    }
    for (index, primary, left) in found {
        match (primary, left) {
            (true, _) if table.key.is_empty() => table.key = index.columns,
            (true, _) => {}
            (false, true) => table
                .left
                .push(format!("the index {} of {}", index.name, table.name)),
            (false, false) => table.indexes.push(index),
        }
    }
}

/// How the rows of `table` are read: SQLite's and a table's without a key as they were put in, others by their key.
fn order(
    table: &mut Table,
    engine: Engine,
    session: &mut Session,
    params: &[Value],
) -> CommandResult<()> {
    let by_key = |table: &Table| table.key.iter().map(|k| quote(engine, k)).collect();
    match engine {
        Engine::Postgres => table.order = by_key(table),
        Engine::Sqlite => {
            let listed = "SELECT wr FROM pragma_table_list WHERE schema = ?1 AND name = ?2";
            let listed = session.read(listed, params)?;
            let no_rowid = listed.first().and_then(|r| r.first()?.as_deref()) == Some("1");
            // A column may have one of these names itself (the old server's `RowID`).
            let free = ["_rowid_", "oid", "rowid"].into_iter().find(|id| {
                !table
                    .columns
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case(id))
            });
            table.order = match free {
                Some(id) if !no_rowid => vec![id.to_owned()],
                _ => by_key(table),
            };
        }
        Engine::SqlServer => {
            let pages = |columns: &[String]| {
                let sound = |name: &String| {
                    let column = table.column(name);
                    column.is_some_and(|c| {
                        let rules = c.collation.as_deref().and_then(collation::known);
                        let kind = match c.kind {
                            Kind::Int(_) => true,
                            // Asked by its own code page ([`super::read`]), so only where that is known.
                            Kind::Text { len, wide, .. } => {
                                len.is_some() && (wide || rules.is_some())
                            }
                            _ => false,
                        };
                        kind && !c.nullable
                    })
                };
                !columns.is_empty() && columns.iter().all(sound)
            };
            let unique = table
                .indexes
                .iter()
                .filter(|i| i.unique)
                .map(|i| &i.columns);
            let by = std::iter::once(&table.key).chain(unique).find(|c| pages(c));
            table.page_by = by.cloned().unwrap_or_default();
        }
    }
    Ok(())
}

/// SQLite numbers a row only where the `INTEGER` is the whole key.
fn numbered(table: &mut Table) {
    if table.key.len() != 1 {
        for column in &mut table.columns {
            column.identity = None;
        }
    }
}
