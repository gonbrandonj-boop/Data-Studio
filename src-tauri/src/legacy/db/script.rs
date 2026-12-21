//! Statements and `.sql` scripts, in either dialect, SQL Server or PostgreSQL. A value
//! is never pasted into a statement the studio sends: it goes as a parameter. A script has each value as a quoted
//! literal: for SQL Server as a parameter of `sp_executesql`, else in its place. No `PREPARE`: it outlives a script
//! that stops, and the next run in that session then fails.

use studio_formats::archive::extract::write_atomically;

use super::browse::{self, DbColumn};
use crate::error::{CommandError, CommandResult};
use crate::file_io::today;
use crate::legacy::setup::Engine;
use crate::state::AppState;

/// A value sent as a parameter, never pasted into a statement's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Int(i64),
    Text(String),
    Null,
}

/// A step of a save's transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Txn {
    Begin,
    /// Begins one that only reads, all of it as the database was at one moment; a rollback ends it. SQL Server has none
    /// that holds up no other program: there it does nothing.
    Read,
    Commit,
    Rollback,
}

/// A statement and its values, sent apart from its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Statement {
    pub text: String,
    pub params: Vec<Value>,
}

impl Statement {
    /// The statement as a save shows it before it asks: its text, then each value by its mark.
    pub(crate) fn shown(&self, engine: Engine) -> String {
        let values: Vec<String> = (self.params.iter().enumerate())
            .map(|(i, v)| format!("{} = {}", browse::param(engine, i + 1), literal(engine, v)))
            .collect();
        match values.is_empty() {
            true => self.text.clone(),
            false => format!("{}   -- {}", self.text, values.join(", ")),
        }
    }
}

/// The names a script in `to` gives what the database `from` spells `schema`, `table` and its columns: the same in the
/// same dialect. PostgreSQL's copy of the old server's tables is `ps_gamedefs` in lower case (`server_tables.rs`
/// `ServerTable::table`), and SQL Server's keeps them in `dbo`.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub engine: Engine,
    pub schema: String,
    lower: bool,
    /// The names are the database's own: the same dialect.
    own: bool,
}

impl Target {
    pub(crate) fn of(from: Engine, to: Engine, schema: &str) -> Self {
        let (schema, lower) = match (from, to) {
            (a, b) if a == b => (schema.to_owned(), false),
            (_, Engine::Postgres) => ("ps_gamedefs".to_owned(), true),
            (_, Engine::SqlServer) => ("dbo".to_owned(), false),
            (_, Engine::Sqlite) => (super::sqlite::SCHEMA.to_owned(), false),
        };
        Self {
            engine: to,
            schema,
            lower,
            own: from == to,
        }
    }

    /// `name` as the target spells it.
    pub(crate) fn raw(&self, name: &str) -> String {
        match self.lower {
            true => name.to_lowercase(),
            false => name.to_owned(),
        }
    }

    /// `name` quoted for the target.
    pub(crate) fn name(&self, name: &str) -> String {
        super::quote(self.engine, &self.raw(name))
    }

    /// The table, with its schema, quoted for the target.
    pub(crate) fn table(&self, table: &str) -> String {
        format!(
            "{}.{}",
            super::quote(self.engine, &self.schema),
            self.name(table)
        )
    }
}

/// Parameter `n` compared as text: PostgreSQL is told its type.
pub(super) fn text_param(engine: Engine, n: usize) -> String {
    match engine {
        Engine::Postgres => format!("{}::text", browse::param(engine, n)),
        Engine::SqlServer | Engine::Sqlite => browse::param(engine, n),
    }
}

/// [`browse::text_of`] with the target's names.
pub(super) fn text_of(target: &Target, column: &DbColumn) -> String {
    let named = DbColumn {
        name: target.raw(&column.name),
        ..column.clone()
    };
    browse::text_of(target.engine, &named)
}

/// `value` written in a script: a number as itself, text quoted with its quote marks doubled, a NUL in it by its number
/// (PostgreSQL holds none: [`refuse_nul`]).
pub(crate) fn literal(engine: Engine, value: &Value) -> String {
    match (value, engine) {
        (Value::Int(n), _) => n.to_string(),
        (Value::Null, _) => "NULL".to_owned(),
        (Value::Text(t), Engine::Postgres) => studio_formats::server_tables::literal(t),
        (Value::Text(t), Engine::SqlServer) => {
            let t = t.replace('\'', "''");
            match t.split_once('\0') {
                // The cast keeps a long text whole: two short ones joined are cut at 4,000 letters.
                Some((first, rest)) => format!(
                    "CAST(N'{first}' AS nvarchar(max)) + NCHAR(0) + N'{}'",
                    rest.replace('\0', "' + NCHAR(0) + N'")
                ),
                None => format!("N'{t}'"),
            }
        }
        (Value::Text(t), Engine::Sqlite) => {
            let t = t.replace('\'', "''");
            match t.contains('\0') {
                true => format!("('{}')", t.replace('\0', "' || char(0) || '")),
                false => format!("'{t}'"),
            }
        }
    }
}

/// Refuses `statements` for PostgreSQL when a text in them holds a NUL, which it cannot hold.
pub(crate) fn refuse_nul(engine: Engine, statements: &[Statement]) -> CommandResult<()> {
    if engine != Engine::Postgres {
        return Ok(());
    }
    let nul = |v: &&Value| matches!(v, Value::Text(t) if t.contains('\0'));
    for (i, s) in statements.iter().enumerate() {
        if let Some(Value::Text(text)) = s.params.iter().find(nul) {
            return Err(CommandError::new(
                "invalid_input",
                format!(
                    "Row {}, \"{}\": the value holds a NUL character, which PostgreSQL cannot hold: change that value first",
                    i + 1,
                    text.replace('\0', "?")
                ),
            ));
        }
    }
    Ok(())
}

/// A line of a script's comment: one line, whatever the words hold.
pub(crate) fn comment(words: &str) -> String {
    format!("-- {}\n", words.replace(['\r', '\n'], " "))
}

/// `statements` as a script in `engine`'s dialect, run as one transaction, `header` first as comments. Refused for
/// PostgreSQL when a text value holds a NUL ([`refuse_nul`]).
pub(crate) fn render(
    engine: Engine,
    header: &[String],
    statements: &[Statement],
) -> CommandResult<String> {
    refuse_nul(engine, statements)?;
    let mut out: String = header.iter().map(|h| comment(h)).collect();
    match engine {
        Engine::SqlServer => {
            out.push_str("SET XACT_ABORT ON;\nBEGIN TRANSACTION;\n");
            let mut variables = 0;
            for s in statements {
                let marks: Vec<String> = (s.params.iter().enumerate())
                    .map(|(i, v)| {
                        let kind = match v {
                            Value::Int(_) => "bigint",
                            _ => "nvarchar(max)",
                        };
                        format!("@P{} {kind}", i + 1)
                    })
                    .collect();
                let values: Vec<String> = (s.params.iter().enumerate())
                    .map(|(i, v)| {
                        let mut value = literal(engine, v);
                        // `EXEC` takes a literal or a variable, no sum.
                        if matches!(v, Value::Text(t) if t.contains('\0')) {
                            variables += 1;
                            out.push_str(&format!(
                                "DECLARE @studio_{variables} nvarchar(max) = {value};\n"
                            ));
                            value = format!("@studio_{variables}");
                        }
                        format!(", @P{} = {value}", i + 1)
                    })
                    .collect();
                let text = s.text.replace('\'', "''");
                match marks.is_empty() {
                    true => out.push_str(&format!("EXEC sp_executesql N'{text}';\n")),
                    false => out.push_str(&format!(
                        "EXEC sp_executesql N'{text}', N'{}'{};\n",
                        marks.join(", "),
                        values.concat()
                    )),
                }
            }
            out.push_str("COMMIT TRANSACTION;\n");
        }
        Engine::Postgres | Engine::Sqlite => {
            out.push_str("BEGIN;\n");
            for s in statements {
                out.push_str(&format!(
                    "{};\n",
                    super::sqlite::inline(engine, &s.text, &s.params)
                ));
            }
            out.push_str("COMMIT;\n");
        }
    }
    Ok(out)
}

/// Whether `column` holds numbers: whole, or with a fraction ([`DECIMAL`]).
pub(crate) fn is_number(column: &DbColumn) -> bool {
    column.is_int() || DECIMAL.contains(&browse::known(&column.kind).as_str())
}

/// The value of `text`, a value of `column`, as it goes: a whole number for a number column, else text. A value of the
/// wrong type, or outside the range of the type the catalog reports, is refused before anything is sent.
pub(crate) fn value_of(column: &DbColumn, text: Option<&str>) -> CommandResult<Value> {
    let refused =
        |why: String| CommandError::new("invalid_input", format!("{}: {why}", column.name));
    let Some(t) = text else {
        return Ok(Value::Null);
    };
    if column.is_int() {
        let n: i64 =
            (t.trim().parse()).map_err(|_| refused(format!("{t} is not a whole number")))?;
        let (low, high) = range_of(&column.kind);
        if !(low..=high).contains(&n) {
            return Err(refused(format!(
                "{n} is outside {low} to {high}, the range of {}",
                column.kind
            )));
        }
        return Ok(Value::Int(n));
    }
    let decimal = DECIMAL.contains(&browse::known(&column.kind).as_str());
    if decimal && t.trim().parse::<f64>().is_err() {
        return Err(refused(format!("{t} is not a number")));
    }
    Ok(Value::Text(t.to_owned()))
}

/// The number types that are not whole, in either engine's words: their values go as text, checked as numbers.
const DECIMAL: &[&str] = &[
    "real",
    "float",
    "decimal",
    "numeric",
    "money",
    "smallmoney",
    "double precision",
];

/// The range of a whole-number column of type `kind`.
fn range_of(kind: &str) -> (i64, i64) {
    match browse::known(kind).as_str() {
        "tinyint" => (0, 255),
        "bit" => (0, 1),
        "smallint" | "int2" => (i16::MIN.into(), i16::MAX.into()),
        "int" | "integer" | "int4" => (i32::MIN.into(), i32::MAX.into()),
        _ => (i64::MIN, i64::MAX),
    }
}

/// An `INSERT` of every row of `table` (`rows`, `columns` of it as text) for a script in `target`'s dialect. Columns the
/// database numbers itself are left out: the database that runs the script numbers them.
pub(crate) fn inserts(
    target: &Target,
    table: &str,
    columns: &[DbColumn],
    rows: &[Vec<Option<String>>],
) -> CommandResult<Vec<Statement>> {
    if let Some(c) = columns.iter().find(|c| c.is_binary()) {
        return Err(CommandError::new(
            "invalid_input",
            format!(
                "{table} holds bytes ({}, {}), which a script does not carry: it is not exported",
                c.name, c.kind
            ),
        ));
    }
    let kept: Vec<usize> = (0..columns.len())
        .filter(|&i| !columns[i].identity)
        .collect();
    let names: Vec<String> = kept
        .iter()
        .map(|&i| target.name(&columns[i].name))
        .collect();
    let marks: Vec<String> = (1..=kept.len())
        .map(|n| browse::param(target.engine, n))
        .collect();
    let text = format!(
        "INSERT INTO {} ({}) VALUES ({})",
        target.table(table),
        names.join(", "),
        marks.join(", ")
    );
    rows.iter()
        .map(|row| {
            let params = kept
                .iter()
                .map(|&i| value_of(&columns[i], row.get(i).cloned().flatten().as_deref()))
                .collect::<CommandResult<Vec<_>>>()?;
            Ok(Statement {
                text: text.clone(),
                params,
            })
        })
        .collect()
}

/// A script's first lines: what it is, from where, and when.
pub(crate) fn header(what: &str, database: &str, target: &Target) -> Vec<String> {
    let mut out = vec![
        format!(
            "{what}, from {database}, by {} on {}.",
            crate::edition::NAME,
            today()
        ),
        match target.engine {
            Engine::Sqlite | Engine::Postgres => {
                "Every value is written in its statement as a quoted literal; the whole script is one transaction."
            }
            _ => "Every value goes as a parameter of its statement; the whole script is one transaction.",
        }
        .to_owned(),
    ];
    if !target.own {
        out.push(format!(
            "Names for {}: schema {}{}.",
            match target.engine {
                Engine::Postgres => "PostgreSQL",
                Engine::SqlServer => "SQL Server",
                Engine::Sqlite => "SQLite",
            },
            target.schema,
            if target.lower {
                ", tables and columns in lower case"
            } else {
                ", tables and columns as the database spells them"
            }
        ));
    }
    out
}

/// A `.sql` script of every row of `table` of connection `index` of the client open as `id`, in `dialect`, written to
/// `path`: the rows it holds.
pub(crate) fn export(
    state: &AppState,
    id: u64,
    index: usize,
    table: &str,
    dialect: Engine,
    path: &std::path::Path,
) -> CommandResult<usize> {
    crate::project::refuse_export_into(state, path, "The script")?;
    let (connection, session) = super::opened(state, id, index)?;
    let text = {
        let mut s = super::lock(&session);
        let table = browse::table_of(&s, table)?;
        let columns = browse::columns(&mut s, &table)?;
        let rows = browse::rows(&mut s, &table, &columns)?;
        let target = Target::of(s.engine, dialect, &s.schema);
        let statements = inserts(&target, &table, &columns, &rows)?;
        let mut header = header(
            &format!("The {} rows of {table}", rows.len()),
            &connection.database,
            &target,
        );
        if columns.iter().any(|c| c.identity) {
            header.push("Columns the database numbers itself are left out: the database that runs this numbers them.".to_owned());
        }
        (render(dialect, &header, &statements)?, rows.len())
    };
    write_atomically(path, text.0.as_bytes())?;
    tracing::info!("a database table exported as a script of {} rows", text.1);
    Ok(text.1)
}
