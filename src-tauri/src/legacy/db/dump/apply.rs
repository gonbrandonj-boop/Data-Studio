//! The statements of a [`Difference`]: rows removed first, then changed, then added, so that a value one row gives up
//! is free for the next. Each finds its one row or the whole script fails and takes everything back: a server changed
//! since it was compared is never half changed.

use super::changes::{Changed, Difference};
use super::ddl::written;
use super::read::{Row, refused, row_name};
use super::scripted::Script;
use super::value::literal;
use super::write::{Inserts, LETTERS, Notes, is_too_wide, too_wide, value_of};
use crate::error::CommandResult;
use crate::legacy::setup::Engine;

/// The statements that go together.
const TOGETHER: usize = 100;

/// Writes every statement of `difference` into `script`.
pub(super) fn write(
    script: &mut Script<'_>,
    difference: &Difference,
    notes: &mut Notes,
) -> CommandResult<()> {
    let table = &difference.table;
    let name = script.target.table(&table.name);
    if difference.whole() {
        let rows = difference.removed.len() as u64;
        let sql = format!("DELETE FROM {name};");
        let why = "of this file finds other rows than were compared: nothing is changed";
        each_one(script, &table.name, &[sql], (rows, "same", why))?;
    } else {
        let mut found = Vec::new();
        for row in &difference.removed {
            let by = place(script, difference, row)?;
            found.push(format!("DELETE FROM {name} WHERE {by};"));
        }
        for change in &difference.changed {
            found.push(update(script, difference, change, &name, notes)?);
        }
        let why = "of this file finds no row, or more than one: nothing is changed";
        each_one(script, &table.name, &found, (1, "found", why))?;
    }
    let goes = |at: usize| {
        difference.shared.contains(&at)
            && (table.columns[at].identity.is_none() || difference.numbered(at))
    };
    let mut inserts = Inserts::new(script.target, table, |c| {
        table
            .columns
            .iter()
            .position(|x| x.name == c.name)
            .is_some_and(goes)
    });
    for (n, row) in (1..).zip(&difference.added) {
        inserts.push(script, row, n, notes)?;
    }
    inserts.flush(script)?;
    for (column, last) in inserts.numbers() {
        script.sequence(table, column, last)?;
    }
    Ok(())
}

/// What finds `row` as the other side has it, value for value.
fn place(script: &Script<'_>, difference: &Difference, row: &Row) -> CommandResult<String> {
    let table = &difference.table;
    let to = script.target.engine;
    let parts = (difference.key.iter())
        .map(|&c| {
            let column = &table.columns[c];
            let kind = written(table, column, to);
            let value = literal(kind, to, row[c].as_deref().unwrap_or_default());
            let value = value
                .map_err(|why| refused(table, &row_name(table, None, row), &column.name, &why))?;
            Ok(format!("{} = {value}", script.target.name(&column.name)))
        })
        .collect::<CommandResult<Vec<_>>>()?;
    Ok(parts.join(" AND "))
}

fn update(
    script: &Script<'_>,
    difference: &Difference,
    change: &Changed,
    name: &str,
    notes: &mut Notes,
) -> CommandResult<String> {
    let table = &difference.table;
    let sets = (change.columns.iter())
        .map(|&c| {
            let column = &table.columns[c];
            let kind = written(table, column, script.target.engine);
            let value = change.new[c].as_deref();
            let value = value_of(script.target, table, column, kind, value, notes);
            let value = value.map_err(|why| {
                refused(
                    table,
                    &row_name(table, None, &change.new),
                    &column.name,
                    &why,
                )
            })?;
            Ok(format!("{} = {value}", script.target.name(&column.name)))
        })
        .collect::<CommandResult<Vec<_>>>()?;
    let by = place(script, difference, &change.old)?;
    let sql = format!("UPDATE {name} SET {} WHERE {by};", sets.join(", "));
    match is_too_wide(&sql) {
        true => Err(too_wide(table, &row_name(table, None, &change.new))),
        false => Ok(sql),
    }
}

/// `statements` in lots that go together: so many, or so many letters.
fn lots(statements: &[String]) -> Vec<&[String]> {
    let mut out = Vec::new();
    let (mut from, mut letters) = (0, 0);
    for (to, sql) in (1..).zip(statements) {
        letters += sql.len();
        if to - from >= TOGETHER || letters >= LETTERS || to == statements.len() {
            out.push(&statements[from..to]);
            (from, letters) = (to, 0);
        }
    }
    out
}

/// `statements`, each of which must find `rows` rows of `table`, or the script fails with `why`; `what`: SQLite's name for
/// that ([`Script::counted`]).
fn each_one(
    script: &mut Script<'_>,
    table: &str,
    statements: &[String],
    (rows, what, why): (u64, &str, &str),
) -> CommandResult<()> {
    let words = format!("{}: change", table.replace('\'', "''").replace('%', "%%"));
    let mut before = 0;
    for some in lots(statements) {
        let numbered = (before + 1..).zip(some);
        before += some.len();
        let sql = match script.target.engine {
            Engine::SqlServer => {
                let checked: String = numbered
                    .map(|(n, s)| {
                        format!(
                            "{s}\nIF @@ROWCOUNT <> {rows} AND @studio_change IS NULL SET @studio_change = {n};\n"
                        )
                    })
                    .collect();
                format!(
                    "DECLARE @studio_change int;\n{checked}IF @studio_change IS NOT NULL\nBEGIN\nROLLBACK \
                     TRANSACTION;\nRAISERROR(N'{words} %d {why}', 16, 1, @studio_change);\nRETURN;\nEND;\n"
                )
            }
            Engine::Postgres => {
                let checked: String = numbered
                    .map(|(n, s)| {
                        format!(
                            "{s}\nGET DIAGNOSTICS studio_found = ROW_COUNT;\nIF studio_found <> {rows} THEN RAISE EXCEPTION \
                             '{words} {n} {why}'; END IF;\n"
                        )
                    })
                    .collect();
                // A text may hold the mark that ends the block: then another is taken.
                let mut mark = "$studio$".to_owned();
                while checked.contains(&mark) {
                    mark.insert(1, 'x');
                }
                format!("DO {mark}\nDECLARE studio_found bigint;\nBEGIN\n{checked}END {mark};\n")
            }
            Engine::Sqlite => {
                for s in some {
                    script.counted(&format!("{s}\n"), rows, what)?;
                }
                continue;
            }
        };
        script.put(&sql)?;
    }
    Ok(())
}
