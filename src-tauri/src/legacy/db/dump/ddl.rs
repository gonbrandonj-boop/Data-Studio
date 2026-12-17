//! What makes a table: its `CREATE TABLE` and its indexes in any engine's words. A default another engine writes
//! otherwise, and an index that cannot be made, are named instead.

use std::collections::HashSet;

use super::super::quote;
use super::super::script::Target;
use super::affinity::again;
use super::catalog::{Column, Index, Table};
use super::collation;
use super::kind::Kind;
use super::value::{clean, literal};
use crate::legacy::setup::Engine;

/// The longest name PostgreSQL keeps, in bytes: it cuts a longer one without a word.
pub(super) const POSTGRES_NAME: usize = 63;

/// The kind `column` of `table` has in a table made for `to`.
pub(super) fn written(table: &Table, column: &Column, to: Engine) -> Kind {
    match &column.said {
        Some((engine, _)) if *engine == to => column.kind.within(to),
        // Only SQL Server numbers a decimal.
        _ if column.identity.is_some() && matches!(column.kind, Kind::Decimal(_)) => Kind::Int(8),
        _ if table.indexed(&column.name) => column.kind.within_key(to),
        _ => column.kind.within(to),
    }
}

/// Whether `text` has a letter no script may hold outside a value: one that ends a line or that no eye sees, or the
/// `$(` sqlcmd replaces anywhere.
pub(super) fn odd(text: &str) -> bool {
    text.contains(unseen) || text.contains("$(")
}

/// A control character, another way to end a line, or a letter no eye sees: one that turns the direction of those after
/// it, joins or parts them.
pub(super) fn unseen(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{AD}'
                | '\u{61C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Whether SQLite numbers `column`: the identity of `table`, as its `INTEGER PRIMARY KEY`.
pub(super) fn sqlite_numbers(table: &Table, column: &Column) -> bool {
    column.identity.is_some() && table.key.iter().all(|k| *k == column.name)
}

/// Whether `to` goes on numbering `column`: PostgreSQL any, SQL Server one of a table, SQLite its whole key.
pub(super) fn numbers(table: &Table, column: &Column, to: Engine) -> bool {
    match to {
        Engine::Postgres => column.identity.is_some(),
        Engine::SqlServer => {
            let first = table.columns.iter().find(|c| c.identity.is_some());
            first.is_some_and(|c| c.name == column.name)
        }
        Engine::Sqlite => sqlite_numbers(table, column),
    }
}

/// The type `column` of `table` gets in a table made for `to`, always in the studio's words for its kind.
pub(super) fn type_name(table: &Table, column: &Column, to: Engine) -> String {
    if to == Engine::Sqlite && sqlite_numbers(table, column) {
        return "INTEGER".to_owned();
    }
    match &column.said {
        Some((Engine::Sqlite, declared)) if to == Engine::Sqlite => again(declared),
        _ => written(table, column, to).name(to),
    }
}

/// `table` as SQLite keeps it best when the database numbers a column that is not its key: that column is the key, which
/// SQLite then numbers, and the key itself a unique index. `None` where nothing is to change.
pub(super) fn for_sqlite(table: &Table) -> Option<Table> {
    let numbered = table.columns.iter().find(|c| c.identity.is_some())?;
    if sqlite_numbers(table, numbered) && !table.key.is_empty() {
        return None;
    }
    let mut made = table.clone();
    let key = std::mem::replace(&mut made.key, vec![numbered.name.clone()]);
    if !key.is_empty() {
        let index = Index {
            name: "key".to_owned(),
            columns: key,
            unique: true,
        };
        made.indexes.insert(0, index);
    }
    Some(made)
}

/// The statement that makes `table`, and what of it is left out, in words.
pub(super) fn create(target: &Target, table: &Table) -> (String, Vec<String>) {
    let to = target.engine;
    let mut left = Vec::new();
    let mut lines = Vec::new();
    let mut key = !table.key.is_empty();
    for column in &table.columns {
        let mut line = format!(
            "  {} {}",
            target.name(&column.name),
            type_name(table, column, to)
        );
        if let (Engine::SqlServer, Kind::Text { .. }, Some(rules)) =
            (to, column.kind, &column.collation)
        {
            match collation::known(rules) {
                Some(rules) => line.push_str(&format!(" COLLATE {rules}")),
                None => left.push(format!(
                    "the rules the letters of {}.{} are compared by: {rules}",
                    table.name, column.name
                )),
            }
        }
        let step = column.identity.map_or(1, |(_, step)| step);
        if column.identity.is_some()
            && (!numbers(table, column, to) || (to == Engine::Sqlite && step != 1))
        {
            left.push(format!(
                "how {}.{} is numbered (steps of {step}): {}",
                table.name,
                column.name,
                match to {
                    Engine::Sqlite => "SQLite numbers only a whole key with no number twice, by 1",
                    _ => "SQL Server numbers one column of a table",
                }
            ));
        }
        match column.identity.filter(|_| numbers(table, column, to)) {
            Some(_) if to == Engine::Sqlite && key => {
                key = false;
                // Else SQLite gives the numbers of removed rows again.
                line.push_str(match column.last {
                    Some(_) => " PRIMARY KEY AUTOINCREMENT",
                    None => " PRIMARY KEY",
                });
                lines.push(line);
                continue;
            }
            Some((seed, step)) if to == Engine::SqlServer => {
                line.push_str(&format!(" IDENTITY({seed},{step})"));
            }
            Some((seed, step)) if to == Engine::Postgres => {
                let next = column.last.map_or(seed, |n| n.saturating_add(step));
                let low = seed.min(next);
                line.push_str(&identity(seed, step, low, written(table, column, to)));
            }
            _ => {}
        }
        match default(table, column, to) {
            Ok(Some(default)) => line.push_str(&format!(" DEFAULT {default}")),
            Ok(None) => {}
            Err(words) => left.push(format!(
                "the default of {}.{}: {words}",
                table.name, column.name
            )),
        }
        // A key of SQLite may hold NULL; the others' may not.
        let in_key = to != Engine::Sqlite && table.key.contains(&column.name);
        if !column.nullable || in_key {
            line.push_str(" NOT NULL");
        }
        lines.push(line);
    }
    if key {
        let names: Vec<String> = table.key.iter().map(|k| target.name(k)).collect();
        lines.push(format!("  PRIMARY KEY ({})", names.join(", ")));
    }
    let sql = format!(
        "CREATE TABLE {} (\n{}\n);\n",
        target.table(&table.name),
        lines.join(",\n")
    );
    (sql, left)
}

/// PostgreSQL's identity, which takes the numbers a row brings with it. Its sequence starts at 1 at the least, and goes
/// down from -1 at the most, unless told. `lowest`: the first or the next number, the lower one.
fn identity(seed: i64, step: i64, lowest: i64, kind: Kind) -> String {
    let (low, high) = match kind {
        Kind::Int(1 | 2) => (i16::MIN.into(), i16::MAX.into()),
        Kind::Int(4) => (i32::MIN.into(), i32::MAX.into()),
        _ => (i64::MIN, i64::MAX),
    };
    let bounds = match lowest < 1 || step < 0 {
        true => format!(" MINVALUE {low} MAXVALUE {high}"),
        false => String::new(),
    };
    format!(" GENERATED BY DEFAULT AS IDENTITY (START WITH {seed} INCREMENT BY {step}{bounds})")
}

/// The default of `column` in `to`'s words, written anew from what [`plain`] reads in it; the one it has, when it is left
/// out.
fn default(table: &Table, column: &Column, to: Engine) -> Result<Option<String>, String> {
    let Some(given) = &column.default else {
        return Ok(None);
    };
    let kind = written(table, column, to);
    let when = matches!(
        kind,
        Kind::Date | Kind::DateTime | Kind::DateTime2(_) | Kind::SmallDateTime | Kind::Offset(_)
    );
    let made = match plain(&given.text) {
        Some(Plain::Null) => return Ok(None),
        Some(Plain::Now) if when || (to == Engine::Sqlite && given.engine == to) => {
            Some("CURRENT_TIMESTAMP".to_owned())
        }
        Some(Plain::NewId) if kind == Kind::Uuid && to != Engine::Sqlite => Some(
            match to {
                Engine::SqlServer => "newid()",
                _ => "gen_random_uuid()",
            }
            .to_owned(),
        ),
        Some(Plain::Value(value)) => {
            (clean(kind, &value).ok()).and_then(|_| literal(kind, to, &value).ok())
        }
        _ => None,
    };
    // SQLite takes more than a plain value only in brackets.
    let made = made.map(|made| match to {
        Engine::Sqlite => format!("({made})"),
        _ => made,
    });
    made.map(Some).ok_or_else(|| given.text.clone())
}

/// A default every engine has.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Plain {
    Null,
    Now,
    /// A new uuid.
    NewId,
    Value(String),
}

/// `text`, a default as an engine writes it, when it is a number, a text, NULL, the time now or a new
/// uuid.
pub(super) fn plain(text: &str) -> Option<Plain> {
    let mut text = text.trim();
    while let Some(inner) = text.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
        text = inner.trim();
    }
    // PostgreSQL names the type after the value.
    if let Some((value, kind)) = text.rsplit_once("::")
        && Kind::of(Engine::Postgres, kind) != Kind::Other
    {
        text = value.trim();
    }
    match text.to_lowercase().as_str() {
        "null" => return Some(Plain::Null),
        "getdate()" | "sysdatetime()" | "current_timestamp" | "now()" => return Some(Plain::Now),
        "newid()" | "gen_random_uuid()" => return Some(Plain::NewId),
        "true" => return Some(Plain::Value("1".into())),
        "false" => return Some(Plain::Value("0".into())),
        _ => {}
    }
    let quoted = text.strip_prefix(['N', 'n']).unwrap_or(text);
    if let Some(inner) = quoted.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        let one = inner.replace("''", "");
        return (!one.contains('\'')).then(|| Plain::Value(inner.replace("''", "'")));
    }
    clean(Kind::Decimal(None), text).ok().map(Plain::Value)
}

/// The statements that make the indexes of `table`. `taken`: the names used so far, as an index's name is the whole
/// schema's in PostgreSQL and the whole file's in SQLite.
pub(super) fn create_indexes(
    target: &Target,
    table: &Table,
    taken: &mut HashSet<String>,
) -> Vec<String> {
    let to = target.engine;
    (table.indexes.iter())
        .map(|index| {
            let name = quote(to, &index_name(target, table, index, taken));
            let columns: Vec<String> = index.columns.iter().map(|c| target.name(c)).collect();
            // SQLite's index is in its table's schema: the schema goes with the index's name.
            let (name, on) = match to {
                Engine::Sqlite => (
                    format!("{}.{name}", quote(to, &target.schema)),
                    target.name(&table.name),
                ),
                _ => (name, target.table(&table.name)),
            };
            // SQL Server counts two NULLs as the same value, the others do not.
            let other = |c: &&Column| c.nullable && !matches!(c.said, Some((Engine::SqlServer, _)));
            let nulls: Vec<String> = (index.columns.iter())
                .filter_map(|c| table.column(c))
                .filter(|_| index.unique && to == Engine::SqlServer)
                .filter(other)
                .map(|c| format!("{} IS NOT NULL", target.name(&c.name)))
                .collect();
            let only = match nulls.is_empty() {
                true => String::new(),
                false => format!(" WHERE {}", nulls.join(" AND ")),
            };
            format!(
                "CREATE {}INDEX {name} ON {on} ({}){only};\n",
                if index.unique { "UNIQUE " } else { "" },
                columns.join(", ")
            )
        })
        .collect()
}

/// A name for `index` no other has: its own where that is free and a script can carry it, else with its table's before
/// it, else one made of the table's.
fn index_name(
    target: &Target,
    table: &Table,
    index: &Index,
    taken: &mut HashSet<String>,
) -> String {
    let own = target.raw(&index.name);
    let long = target.raw(&format!(
        "{}_{}",
        table.name,
        index.name.replace("sqlite_", "")
    ));
    let cut = |name: &str, most: usize| {
        let end = (0..=most.min(name.len()))
            .rev()
            .find(|&at| name.is_char_boundary(at));
        name[..end.unwrap_or(0)].to_owned()
    };
    let stem = match odd(&long) {
        true => target.raw(&format!("{}_index", table.name)),
        false => long.clone(),
    };
    let numbered = (1..).map(|n| format!("{}_{n}", cut(&stem, POSTGRES_NAME - 8)));
    let free = [own, long]
        .into_iter()
        .filter(|n| {
            let own = n.to_lowercase();
            let plain = !n.is_empty() && !odd(n) && n.len() <= POSTGRES_NAME;
            plain && !own.starts_with("sqlite_") && n != "key"
        })
        .chain(numbered)
        .find(|n| !taken.contains(&n.to_lowercase()));
    let name = free.unwrap_or(stem);
    taken.insert(name.to_lowercase());
    name
}
