//! The whole old server's database as files: a full copy, or only what changed, as a script for any
//! of the three engines or a SQLite database the studio opens itself; in one file, or one a table. The studio runs none
//! of it, and the databases are only read ([`read::at_one_moment`]). What a file does not carry is named in it and in
//! the result.

mod affinity;
mod apply;
mod catalog;
mod catalog_sql;
mod changes;
#[cfg(test)]
mod changes_tests;
mod collation;
mod ddl;
mod facts;
mod files;
mod full;
#[cfg(test)]
mod hostile_tests;
mod kind;
mod lite;
mod moment;
#[cfg(test)]
pub(super) mod mssql_tests;
mod only;
mod order;
mod own;
#[cfg(test)]
mod pg_tests;
mod read;
#[cfg(test)]
mod review_real_tests;
#[cfg(test)]
mod safety_tests;
mod scripted;
#[cfg(test)]
mod tests;
mod twins;
mod value;
#[cfg(test)]
mod value_tests;
mod write;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use studio_formats::server_tables as known;

use super::script::Target;
use super::{Stop, lock, opened, stoppable};
use crate::error::{CommandError, CommandResult};
use crate::file_io::today;
use crate::legacy::setup::Engine;
use crate::state::AppState;

pub(crate) use changes::Count;
pub(super) use own::own_tables;
pub(super) use read::too_big;

/// What the window shows before it asks anything.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Info {
    pub database: String,
    /// The engine its tables came from: for a file the studio saved, that of the database it was saved from.
    pub engine: Engine,
    pub tables: Vec<String>,
    /// The database is a file the studio saved: it can be compared with itself as it was then.
    pub has_original: bool,
}

/// The whole database, or what changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Whole {
    Full,
    Changes,
}

/// What the changes are counted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub(crate) enum Against {
    /// The file's own rows as it was first saved.
    Original,
    /// Another open connection of the client.
    Connection { index: usize },
}

/// What the file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Form {
    SqlServer,
    Postgres,
    Sqlite,
    /// A SQLite file, not a script.
    Database,
}

impl Form {
    fn engine(self) -> Engine {
        match self {
            Form::SqlServer => Engine::SqlServer,
            Form::Postgres => Engine::Postgres,
            Form::Sqlite | Form::Database => Engine::Sqlite,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Request {
    pub what: Whole,
    pub against: Option<Against>,
    pub target: Form,
    /// One file a table.
    pub each: bool,
}

/// What differs, table by table, and what the files will not say.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Changes {
    pub tables: Vec<Count>,
    pub notes: Vec<String>,
}

/// What a save wrote: no file when nothing differs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Dumped {
    pub path: PathBuf,
    pub files: usize,
    pub tables: usize,
    pub rows: u64,
    pub notes: Vec<String>,
}

/// Where a save goes and what its files say first.
struct Job<'a> {
    request: Request,
    /// The file, or the folder of files.
    path: &'a Path,
    /// The database in words.
    database: String,
    /// The user's Cancel.
    stop: Stop,
}

/// The columns the old server finds a row of `table` by; none when the table is not one of its known ones.
fn known_key(table: &str) -> &'static [&'static str] {
    let tables = [
        &known::ITEMS,
        &known::PRODUCTS,
        &known::MOBS,
        &known::SKILLS,
        &known::EXP,
        &known::STATUS,
        &known::BASE_ITEMS,
        &known::DROPS,
    ];
    let found = tables
        .into_iter()
        .find(|t| t.table.eq_ignore_ascii_case(table));
    found.map_or(&[], |t| t.keys)
}

fn invalid(words: impl Into<String>) -> CommandError {
    CommandError::new("invalid_input", words)
}

/// The database of connection `index` of the client open as `id`, and whether it keeps its rows as first saved.
pub(crate) fn info(state: &AppState, id: u64, index: usize) -> CommandResult<Info> {
    let (connection, session) = opened(state, id, index)?;
    let mut s = lock(&session);
    let tables = catalog::names(&mut s)?;
    Ok(Info {
        database: connection.database,
        engine: facts::read(&mut s)?.map_or(connection.engine, |f| f.engine()),
        tables: tables.into_iter().map(|(name, _)| name).collect(),
        has_original: own::has_original(&mut s)?,
    })
}

/// How connection `index` differs from `against`. Nothing is written.
pub(crate) fn differences(
    state: &AppState,
    id: u64,
    index: usize,
    against: Against,
) -> CommandResult<Changes> {
    let stop = stoppable(state, id, index)?;
    let done = only::compared(state, id, index, (against, &stop), |_, found, notes| {
        Ok(Changes {
            tables: found.iter().map(Count::of).collect(),
            notes: std::mem::take(&mut notes.words),
        })
    });
    done.map_err(|e| told(&stop, e))
}

/// `e`, or only that the user stopped it: whatever failed then, failed for that.
fn told(stop: &Stop, e: CommandError) -> CommandError {
    match stop.asked() {
        true => CommandError::new("cancelled", "Cancelled: nothing was saved"),
        false => e,
    }
}

/// Saves connection `index` as `request` says: to the file `path`, or into a new folder in it.
pub(crate) fn dump(
    state: &AppState,
    id: u64,
    index: usize,
    request: Request,
    path: &Path,
) -> CommandResult<Dumped> {
    if request.target == Form::Database && (request.what == Whole::Changes || request.each) {
        return Err(invalid(
            "A database file holds the whole database, in one file: choose a SQL script for the changes or for a file a \
             table",
        ));
    }
    let stop = stoppable(state, id, index)?;
    let (connection, session) = opened(state, id, index)?;
    let database = files::short(connection.engine, &connection.database);
    let full = request.what == Whole::Full;
    let path = match request.each {
        true => path.join(files::folder(&database, request.target.engine(), full)),
        false => path.to_owned(),
    };
    crate::project::refuse_export_into(state, &path, "The database's file")?;
    match request.each {
        true => files::refuse_folder(&path)?,
        false => files::refuse_file(&path, request.target == Form::Database)?,
    }
    let job = Job {
        request,
        path: &path,
        database,
        stop,
    };
    let done = match (request.what, request.against) {
        (Whole::Full, _) => full::save(&mut lock(&session), &job),
        (Whole::Changes, Some(against)) => only::save(state, id, index, against, &job),
        (Whole::Changes, None) => {
            return Err(invalid("Choose what the changes are compared with"));
        }
    };
    let done = done.map_err(|e| told(&job.stop, e))?;
    tracing::info!(
        "a database saved as {} file(s): {} tables, {} rows",
        done.files,
        done.tables,
        done.rows
    );
    Ok(done)
}

/// The first lines of a file: what it is, from where and when, how to run it, and what it leaves out.
fn header(what: &str, database: &str, target: &Target, notes: &[String]) -> Vec<String> {
    let name = match target.engine {
        Engine::SqlServer => "SQL Server",
        Engine::Postgres => "PostgreSQL",
        Engine::Sqlite => "SQLite",
    };
    let run = match target.engine {
        Engine::SqlServer => "sqlcmd -S <server> -d <database> -b -f 65001 -i <this file>",
        Engine::Postgres => "psql -v ON_ERROR_STOP=1 -d <database> -f <this file>",
        Engine::Sqlite => "sqlite3 -bail <database file> \".read '<this file>'\"",
    };
    let mut out = vec![
        format!(
            "{what}, from {database}, for {name}, by {} on {}.",
            crate::edition::NAME,
            today()
        ),
        format!("To run it: {run}"),
        "This file is one transaction: after an error nothing of it stays.".to_owned(),
    ];
    out.extend(notes.iter().cloned());
    out
}

/// Refuses names the target would take for one another, cut, or read as something else.
fn check_names<'t>(
    target: &Target,
    tables: impl Iterator<Item = &'t catalog::Table>,
) -> CommandResult<()> {
    check(target, "The schema ", &[&target.schema])?;
    let tables: Vec<_> = tables.collect();
    let names: Vec<&str> = tables.iter().map(|t| t.name.as_str()).collect();
    check(target, "", &names)?;
    for table in tables {
        let names: Vec<&str> = table.columns.iter().map(|c| c.name.as_str()).collect();
        check(target, &format!("{}.", table.name), &names)?;
    }
    Ok(())
}

/// [`check_names`] of `names`, those of one place (`of`).
fn check(target: &Target, of: &str, names: &[&str]) -> CommandResult<()> {
    let most = match target.engine {
        Engine::SqlServer => 128,
        Engine::Postgres => ddl::POSTGRES_NAME,
        Engine::Sqlite => usize::MAX,
    };
    let mut met: HashMap<String, &str> = HashMap::new();
    for name in names {
        if name.is_empty() || ddl::odd(name) {
            let shown = name.replace(ddl::unseen, "?");
            return Err(invalid(format!(
                "{of}\"{shown}\" is empty, or has a line break, a letter no eye sees or $( in it, which a script cannot \
                 carry"
            )));
        }
        let raw = target.raw(name);
        let long = match target.engine {
            Engine::SqlServer => raw.encode_utf16().count(),
            Engine::Postgres | Engine::Sqlite => raw.len(),
        };
        if long > most {
            return Err(invalid(format!(
                "{of}{name}: the name is longer than the {most} letters that database takes"
            )));
        }
        // PostgreSQL alone tells `Items` from `items`.
        let same = match target.engine {
            Engine::Postgres => raw,
            Engine::SqlServer | Engine::Sqlite => raw.to_lowercase(),
        };
        if let Some(other) = met.insert(same, name) {
            return Err(invalid(format!(
                "{of}{other} and {of}{name} differ in letter case only: in that database they are one name"
            )));
        }
    }
    Ok(())
}
