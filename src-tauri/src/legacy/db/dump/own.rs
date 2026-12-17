//! The studio's own tables in a database file: the facts ([`super::facts`]) and each table's rows as first saved.

use std::collections::HashSet;

use super::super::{Link, Session};
use super::facts;
use super::read::Row;
use crate::error::CommandResult;
use crate::legacy::setup::Engine;

/// What the names of the studio's own tables start with; the first has it alone ([`super::facts`]).
pub(super) const OWN: &str = "studio_original";

/// The name of the copy of `table`'s rows as first saved.
pub(super) fn original(table: &str) -> String {
    format!("{OWN}_{table}")
}

/// Whether the file of `session` keeps its rows as they were first saved.
pub(super) fn has_original(session: &mut Session) -> CommandResult<bool> {
    Ok(!own(session)?.is_empty())
}

/// The tables of `session` that are the studio's own.
pub(super) fn own(session: &mut Session) -> CommandResult<HashSet<String>> {
    if session.engine != Engine::Sqlite {
        return Ok(HashSet::new());
    }
    let own = own_tables(session.link.as_mut());
    session.told(own)
}

/// The tables of a file that the studio made beside the user's: the facts, known by their columns, and the copies of the
/// tables those name. Any other table is the user's, whatever its name.
pub(in crate::legacy::db) fn own_tables(link: &mut dyn Link) -> Result<HashSet<String>, String> {
    let first = |rows: Vec<Row>| rows.into_iter().filter_map(|r| r.into_iter().next()?);
    let columns = link.query(
        "SELECT c.name FROM main.sqlite_master t JOIN pragma_table_info(t.name) c WHERE t.type = 'table' AND t.name = \
         'studio_original' ORDER BY c.cid",
        &[],
    )?;
    let columns: Vec<String> = first(columns).collect();
    if columns == facts::COLUMNS[..facts::COLUMNS.len() - 1] {
        return Err(
            "the file was saved by an earlier test build of the studio: save the database again"
                .to_owned(),
        );
    }
    if columns != facts::COLUMNS {
        return Ok(HashSet::new());
    }
    let copied = link.query("SELECT DISTINCT \"table\" FROM main.studio_original", &[])?;
    let copies = first(copied).map(|table| original(&table));
    Ok(copies.chain([OWN.to_owned()]).collect())
}
