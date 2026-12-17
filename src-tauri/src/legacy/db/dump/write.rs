//! The rows of a table as statements of a script, a hundred at a time, and what is to say of them. The same statements
//! fill a database file ([`super::lite`]).

use std::collections::HashSet;

use super::super::script::Target;
use super::catalog::{Column, Table};
use super::ddl::{self, written};
use super::kind::Kind;
use super::moment::{cut, zoned};
use super::read::{Row, refused, row_name};
use super::scripted::Script;
use super::value::literal;
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// The rows one `INSERT` brings.
const ROWS: usize = 100;
/// The letters after which a statement ends whatever its rows.
pub(super) const LETTERS: usize = 256 * 1024;
/// The letters one statement may have: SQL Server takes 256 MB in a batch, two bytes a letter ([`super::read`]).
const MOST: usize = 100 * 1024 * 1024;

/// What a save says beside its count, each once, in the order found.
#[derive(Default)]
pub(super) struct Notes {
    pub words: Vec<String>,
    pub met: HashSet<String>,
    /// The rows come from SQL Server itself: a column of a code page goes into one of the same.
    pub same_letters: bool,
}

impl Notes {
    pub(super) fn add(&mut self, words: String) {
        if !self.met.contains(&words) {
            self.met.insert(words.clone());
            self.words.push(words);
        }
    }
}

/// What is to say of the type `column` gets in `to`, when it is not the one it had or holds its values as text only.
pub(super) fn other_type(table: &Table, column: &Column, to: Engine) -> Option<String> {
    let (engine, was) = column.said.as_ref()?;
    let made = ddl::type_name(table, column, to);
    if matches!(column.kind, Kind::Decimal(_))
        && matches!(written(table, column, to), Kind::Text { .. })
    {
        return Some(format!(
            "{}.{} ({was}) goes as its digits, into a column of {made}: no number there holds as many for certain",
            table.name, column.name
        ));
    }
    if *engine == to && same_type(to, was, &made) {
        return None;
    }
    let name = format!("{}.{} ({was})", table.name, column.name);
    if matches!(column.kind, Kind::Other | Kind::Own(..)) {
        return Some(format!("{name} goes as its text, into a column of {made}"));
    }
    (*engine == to).then(|| format!("{name} gets another type: {made}"))
}

/// Whether `made`, the studio's words for a type, is the type `engine`'s catalog calls `was`.
fn same_type(engine: Engine, was: &str, made: &str) -> bool {
    let was = was.to_lowercase();
    if was == made {
        return true;
    }
    match engine {
        // Any kind the studio knows is the same to SQLite, and no type stays none.
        Engine::Sqlite => was.is_empty() || Kind::of(engine, &was) != Kind::Other,
        Engine::SqlServer => was.replace("numeric", "decimal") == made,
        Engine::Postgres => {
            let short = (was.replace("character varying", "varchar"))
                .replace("character", "char")
                .replace(" without time zone", "")
                .replace("(6)", "");
            short == made.replace("(6)", "") || (short == "varchar" && made == "text")
        }
    }
}

/// Rows on their way into `table`, as many to a statement as fit.
pub(super) struct Inserts<'t> {
    table: &'t Table,
    /// The columns that go, each with its place in a row and the kind it is written as.
    columns: Vec<(usize, &'t Column, Kind)>,
    head: String,
    /// The rows bring the numbers the database would give them: those columns, each with the farthest so far.
    numbered: Vec<(usize, Option<i64>)>,
    /// SQL Server is told that they do.
    told: bool,
    lines: Vec<String>,
    letters: usize,
    pub rows: u64,
}

impl<'t> Inserts<'t> {
    /// Into `table`, the columns `goes` says yes to.
    pub(super) fn new(target: &Target, table: &'t Table, goes: impl Fn(&Column) -> bool) -> Self {
        let columns: Vec<_> = (table.columns.iter().enumerate())
            .filter(|(_, c)| goes(c))
            .map(|(at, c)| (at, c, written(table, c, target.engine)))
            .collect();
        let names: Vec<String> = columns
            .iter()
            .map(|(_, c, _)| target.name(&c.name))
            .collect();
        Self {
            table,
            head: format!(
                "INSERT INTO {} ({}) VALUES\n",
                target.table(&table.name),
                names.join(", ")
            ),
            numbered: (columns.iter())
                .filter(|(_, c, _)| c.identity.is_some())
                .map(|c| (c.0, None))
                .collect(),
            told: (columns.iter()).any(|(_, c, _)| {
                target.engine == Engine::SqlServer && ddl::numbers(table, c, target.engine)
            }),
            columns,
            lines: Vec::new(),
            letters: 0,
            rows: 0,
        }
    }

    /// `row`, the `n`th read, all its columns in the table's order.
    pub(super) fn push(
        &mut self,
        script: &mut Script<'_>,
        row: &Row,
        n: u64,
        notes: &mut Notes,
    ) -> CommandResult<()> {
        let mut values = Vec::with_capacity(self.columns.len());
        for (at, column, kind) in &self.columns {
            let value = row.get(*at).and_then(|v| v.as_deref());
            values.push(
                value_of(script.target, self.table, column, *kind, value, notes).map_err(
                    |why| {
                        refused(
                            self.table,
                            &row_name(self.table, Some(n), row),
                            &column.name,
                            &why,
                        )
                    },
                )?,
            );
        }
        for (at, last) in &mut self.numbered {
            let identity = self.table.columns[*at].identity;
            let down = identity.is_some_and(|(_, step)| step < 0);
            let number = row[*at].as_deref().and_then(|t| t.parse::<i64>().ok());
            *last = match (*last, number) {
                (Some(a), Some(b)) => Some(if down { a.min(b) } else { a.max(b) }),
                (a, b) => a.or(b),
            };
        }
        let line = format!("({})", values.join(", "));
        if is_too_wide(&line) {
            let row = row_name(self.table, Some(n), row);
            return Err(too_wide(self.table, &row));
        }
        self.letters += line.len();
        self.lines.push(line);
        self.rows += 1;
        if self.lines.len() >= ROWS || self.letters >= LETTERS {
            self.flush(script)?;
        }
        Ok(())
    }

    /// The columns whose numbers the rows brought, each with the farthest one.
    pub(super) fn numbers(&self) -> impl Iterator<Item = (&'t Column, Option<i64>)> {
        (self.numbered.iter()).map(|(at, last)| (&self.table.columns[*at], *last))
    }

    /// Writes the rows that wait.
    pub(super) fn flush(&mut self, script: &mut Script<'_>) -> CommandResult<()> {
        if self.lines.is_empty() {
            return Ok(());
        }
        let mut sql = format!("{}{};\n", self.head, self.lines.join(",\n"));
        if self.told {
            let name = script.target.table(&self.table.name);
            sql = format!("SET IDENTITY_INSERT {name} ON;\n{sql}SET IDENTITY_INSERT {name} OFF;\n");
        }
        let rows = self.lines.len() as u64;
        self.lines.clear();
        self.letters = 0;
        script.counted(&sql, rows, "put")
    }
}

/// Whether a statement is too long for a server ([`too_wide`]).
pub(super) fn is_too_wide(sql: &str) -> bool {
    sql.len() > MOST
}

/// Refuses `row` of `table`, whose values together are more than one statement may hold.
pub(super) fn too_wide(table: &Table, row: &str) -> CommandError {
    let most = MOST / 1024 / 1024;
    let what = format!(
        "{}, {row}: its values together make a statement of more than {most} million letters, too long for a server. \
         Nothing was saved.",
        table.name
    );
    CommandError::new("invalid_input", what)
}

/// The words for times of `column` of `table` that are not kept whole ([`cut`]).
pub(super) fn coarse(table: &Table, column: &Column) -> String {
    format!(
        "{}.{}: times are kept only as exactly as the column they go into takes them, less than they are here",
        table.name, column.name
    )
}

/// A value of `column` of `table` as a literal of the script, with what it may lose there noted; why not, when it cannot
/// go there.
pub(super) fn value_of(
    target: &Target,
    table: &Table,
    column: &Column,
    kind: Kind,
    value: Option<&str>,
    notes: &mut Notes,
) -> Result<String, String> {
    let to = target.engine;
    let Some(text) = value else {
        return match to != Engine::Sqlite && table.key.contains(&column.name) {
            true => Err("it is empty (NULL), which a key cannot be".into()),
            false => Ok("NULL".to_owned()),
        };
    };
    if cut(kind, to, text) {
        notes.add(coarse(table, column));
    }
    if to == Engine::Postgres && matches!(kind, Kind::Offset(_)) && zoned(text) {
        notes.add(format!(
            "{}.{} keeps its moments, not the time zone each was written in: PostgreSQL has no place for it",
            table.name, column.name
        ));
    }
    if to == Engine::Sqlite && text == "-0" && matches!(kind, Kind::Real | Kind::Float) {
        notes.add(format!(
            "{}.{}: a zero with a minus becomes a plain 0, the only one SQLite keeps",
            table.name, column.name
        ));
    }
    let narrow = matches!(kind, Kind::Text { wide: false, .. });
    if to == Engine::SqlServer && narrow && !notes.same_letters && !text.is_ascii() {
        notes.add(format!(
            "{}.{} holds only the letters of its database's code page: SQL Server writes any other as ?, without a word",
            table.name, column.name
        ));
    }
    literal(kind, to, text)
}
