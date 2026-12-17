//! What a database file the studio made says of where its rows came from, as rows of `studio_original`: each column's
//! type, number and default as its first database had them, so that a script back to that engine makes the same tables.
//! Such a file can come from anyone: a type is only read into a [`Kind`] and a default into a
//! [`super::ddl::Plain`], and a statement is written from those.

use std::collections::HashMap;

use super::super::Session;
use super::super::quote;
use super::catalog::{self, Column, Default, Side, Table};
use super::ddl::type_name;
use super::kind::Kind;
use super::own;
use super::scripted::Out;
use super::value::literal;
use crate::error::{CommandError, CommandResult};
use crate::legacy::setup::Engine;

/// The columns of `studio_original`, all of them text.
pub(super) const COLUMNS: [&str; 14] = [
    "engine",
    "schema",
    "table",
    "place",
    "name",
    "type",
    "nullable",
    "seed",
    "step",
    "default",
    "computed",
    "collation",
    "key",
    "last",
];

/// The source's tables as it had them: their columns and keys.
pub(super) struct Facts {
    engine: Engine,
    schema: String,
    tables: HashMap<String, Table>,
}

fn engine_name(engine: Engine) -> &'static str {
    match engine {
        Engine::SqlServer => "sqlServer",
        Engine::Postgres => "postgres",
        Engine::Sqlite => "sqlite",
    }
}

/// Writes the facts of `tables`, as `side`'s database has them, into the file `out`.
pub(super) fn write(out: &mut dyn Out, side: &Side, tables: &[Table]) -> CommandResult<()> {
    let names: Vec<String> = (COLUMNS.iter())
        .map(|c| format!("{} text", quote(Engine::Sqlite, c)))
        .collect();
    let mut sql = format!("CREATE TABLE studio_original ({});\n", names.join(", "));
    for table in tables {
        for (place, column) in table.columns.iter().enumerate() {
            let (engine, declared) =
                (column.said.clone()).unwrap_or((side.engine, column.kind.name(side.engine)));
            let key = table.key.iter().position(|k| *k == column.name);
            let values = [
                Some(engine_name(engine).to_owned()),
                Some(side.schema.clone()),
                Some(table.name.clone()),
                Some(place.to_string()),
                Some(column.name.clone()),
                Some(declared),
                Some(u8::from(column.nullable).to_string()),
                column.identity.map(|(seed, _)| seed.to_string()),
                column.identity.map(|(_, step)| step.to_string()),
                (column.default.as_ref()).map(|d| d.text.clone()),
                Some(u8::from(column.computed).to_string()),
                column.collation.clone(),
                key.map(|k| (k + 1).to_string()),
                column.last.map(|n| n.to_string()),
            ];
            let values = (values.into_iter())
                .map(|v| match v {
                    Some(text) => literal(Kind::Other, Engine::Sqlite, &text),
                    None => Ok("NULL".to_owned()),
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(|why| CommandError::new("invalid_input", why))?;
            sql.push_str(&format!(
                "INSERT INTO studio_original VALUES ({});\n",
                values.join(", ")
            ));
        }
    }
    out.put(&sql)
}

/// The facts the file of `session` holds; `None` when the studio did not make it.
pub(super) fn read(session: &mut Session) -> CommandResult<Option<Facts>> {
    if !own::has_original(session)? {
        return Ok(None);
    }
    let names: Vec<String> = COLUMNS.iter().map(|c| quote(Engine::Sqlite, c)).collect();
    let rows = session.read(
        &format!(
            "SELECT {} FROM main.studio_original ORDER BY \"table\", CAST(place AS INT)",
            names.join(", ")
        ),
        &[],
    )?;
    let mut facts: Option<Facts> = None;
    let mut keys: HashMap<String, Vec<(u32, String)>> = HashMap::new();
    for row in rows {
        let cell = |n: usize| row.get(n).cloned().flatten();
        let engine = match cell(0).as_deref() {
            Some("sqlServer") => Engine::SqlServer,
            Some("postgres") => Engine::Postgres,
            _ => Engine::Sqlite,
        };
        let (Some(schema), Some(table), Some(name), Some(declared)) =
            (cell(1), cell(2), cell(4), cell(5))
        else {
            continue;
        };
        let number = |n: usize| cell(n).and_then(|t| t.parse::<i64>().ok());
        let column = Column {
            kind: Kind::of(engine, &declared),
            said: Some((engine, declared)),
            nullable: number(6) == Some(1),
            identity: number(7).zip(number(8)).filter(|(_, step)| *step != 0),
            last: number(13),
            default: cell(9).map(|text| Default { engine, text }),
            computed: number(10) == Some(1),
            collation: cell(11),
            name: name.clone(),
        };
        if let Some(place) = number(12).and_then(|n| u32::try_from(n).ok()) {
            keys.entry(table.clone()).or_default().push((place, name));
        }
        let facts = facts.get_or_insert_with(|| Facts {
            engine,
            schema,
            tables: HashMap::new(),
        });
        let made = facts.tables.entry(table.clone()).or_insert_with(|| Table {
            source: own::original(&table),
            name: table,
            columns: Vec::new(),
            key: Vec::new(),
            indexes: Vec::new(),
            left: Vec::new(),
            only: false,
            order: Vec::new(),
            page_by: Vec::new(),
        });
        made.columns.push(column);
    }
    if let Some(facts) = &mut facts {
        for (table, mut key) in keys {
            key.sort();
            if let Some(table) = facts.tables.get_mut(&table) {
                table.key = key.into_iter().map(|(_, name)| name).collect();
            }
        }
    }
    Ok(facts)
}

impl Facts {
    pub(super) fn engine(&self) -> Engine {
        self.engine
    }

    /// Gives each table of `side`, the file's own, the types and key it had, where its columns still are the ones the
    /// studio made.
    pub(super) fn onto(&self, side: &mut Side) {
        side.engine = self.engine;
        // A SQLite file's schema is always its own, whatever the facts say.
        if self.engine != Engine::Sqlite {
            side.schema.clone_from(&self.schema);
        }
        for table in &mut side.tables {
            if let Some(known) = self.tables.get(&table.name) {
                restore(table, known);
            }
        }
    }

    /// The names of the tables the file was made with.
    pub(super) fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.tables.keys().cloned().collect();
        names.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
        names
    }
}

/// The file's rows as they were first saved, as a side of their own.
pub(super) fn original(session: &mut Session) -> CommandResult<Side> {
    let Some(facts) = read(session)? else {
        return Err(CommandError::new(
            "invalid_input",
            "This database is not a file the studio saved: it keeps no rows as they were first saved",
        ));
    };
    let mut tables = Vec::new();
    for name in facts.names() {
        let mut table = catalog::table(session, &own::original(&name), false)?;
        table.name.clone_from(&name);
        tables.push(table);
    }
    let mut side = Side {
        engine: session.engine,
        schema: session.schema.clone(),
        tables,
    };
    facts.onto(&mut side);
    Ok(side)
}

/// `table` with the types and key of `known`, when every column is the one the studio made from it.
fn restore(table: &mut Table, known: &Table) {
    let mut like = known.clone();
    like.indexes.clone_from(&table.indexes);
    let same = table.columns.len() == known.columns.len()
        && (table.columns.iter().zip(&like.columns)).all(|(now, then)| {
            let declared = now.said.as_ref().map_or("", |(_, t)| t.as_str());
            let made = type_name(&like, then, Engine::Sqlite);
            // Numbered by another column than the key, it is the file's key ([`super::ddl::for_sqlite`]).
            let numbered = then.identity.is_some() && declared == "INTEGER";
            // SQLite gives a type it knows in capitals, however it was written.
            now.name == then.name && (declared.eq_ignore_ascii_case(&made) || numbered)
        });
    if !same {
        return;
    }
    for (now, then) in table.columns.iter_mut().zip(&known.columns) {
        // The file went on numbering since.
        let last = now
            .last
            .filter(|_| then.identity.is_some_and(|(_, step)| step > 0));
        *now = then.clone();
        now.last = last.or(then.last);
    }
    if !known.key.is_empty() {
        table.key.clone_from(&known.key);
        (table.indexes).retain(|i| !(i.unique && i.columns == known.key));
    } else {
        // The key the file made of its numbers was none before.
        table.key.clear();
    }
}
