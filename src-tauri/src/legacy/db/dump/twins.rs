//! Texts of a key that another engine tells apart and SQL Server takes for one: its usual rules read `A1` and `a1` as the
//! same, and no rules of its see a blank at the end.

use super::super::{Session, browse, quote};
use super::catalog::Table;
use super::ddl::written;
use super::invalid;
use super::kind::Kind;
use super::write::Notes;
use crate::error::CommandResult;
use crate::legacy::setup::Engine;

/// The rules that tell any two letters apart.
const LETTER_FOR_LETTER: &str = "Latin1_General_BIN2";

/// Gives the texts of a key or unique index of `table`, read from `session` for SQL Server, rules that tell its rows
/// apart where the usual ones would not. Refused where none do. shortcut: the source's `lower()` says which letters are
/// the same, in SQLite the English ones alone; others (é, É) stop the script when it is run.
pub(super) fn keep_apart(
    session: &mut Session,
    table: &mut Table,
    notes: &mut Notes,
) -> CommandResult<()> {
    let unique = table.indexes.iter().filter(|i| i.unique);
    let keys: Vec<Vec<String>> = std::iter::once(table.key.clone())
        .chain(unique.map(|i| i.columns.clone()))
        .collect();
    for key in keys {
        let texts: Vec<usize> = (table.columns.iter().enumerate())
            .filter(|(_, c)| key.contains(&c.name))
            .filter(|(_, c)| matches!(written(table, c, Engine::SqlServer), Kind::Text { .. }))
            .map(|(at, _)| at)
            .collect();
        if texts.is_empty() {
            continue;
        }
        let called: Vec<String> = (texts.iter())
            .map(|&at| format!("{}.{}", table.name, table.columns[at].name))
            .collect();
        let called = called.join(", ");
        if same(session, table, (&key, &texts), |t| t)? {
            return Err(invalid(format!(
                "{called}: two rows of this key differ only in blanks at the end, which SQL Server takes for the same \
                 text, so its script could not run. Change one of them first. Nothing was saved."
            )));
        }
        if same(session, table, (&key, &texts), |t| format!("lower({t})"))? {
            notes.add(format!(
                "{called}: compared letter for letter ({LETTER_FOR_LETTER}), as two rows of this key differ only in large \
                 and small letters, which SQL Server's usual rules take for the same"
            ));
            for at in texts {
                let column = &mut table.columns[at];
                column.collation = Some(LETTER_FOR_LETTER.to_owned());
                // Those rules have a code page of their own: the letters of another go into a type without one.
                if let Kind::Text { wide, .. } = &mut column.kind
                    && !*wide
                {
                    *wide = true;
                    column.said = None;
                }
            }
        }
    }
    Ok(())
}

/// Whether two rows of `table` have the same `key` when its `texts` are read as `like` has them, without the blanks at
/// their end. Rows with an empty part are in no such index.
fn same(
    session: &mut Session,
    table: &Table,
    (key, texts): (&[String], &[usize]),
    like: impl Fn(String) -> String,
) -> CommandResult<bool> {
    let engine = session.engine;
    let parts: Vec<String> = (key.iter())
        .map(|name| {
            let text = texts.iter().any(|&at| table.columns[at].name == *name);
            let name = quote(engine, name);
            match (text, engine) {
                (false, _) => name,
                (true, Engine::Postgres) => like(format!("rtrim({name}::text, ' ')")),
                (true, _) => like(format!("rtrim({name}, ' ')")),
            }
        })
        .collect();
    let there: Vec<String> = (key.iter())
        .map(|name| format!("{} IS NOT NULL", quote(engine, name)))
        .collect();
    let asked = format!(
        "SELECT '1' FROM {}{} WHERE {} GROUP BY {} HAVING count(*) > 1 LIMIT 1",
        if table.only { "ONLY " } else { "" },
        browse::full_name(engine, &session.schema, &table.source),
        there.join(" AND "),
        parts.join(", ")
    );
    Ok(!session.read(&asked, &[])?.is_empty())
}
