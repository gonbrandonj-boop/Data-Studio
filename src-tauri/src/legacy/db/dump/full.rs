//! The full copy: every table made and filled, for a new, empty database. It drops and empties nothing, so on a
//! database that has the tables it fails, and leaves it as it was.

use std::collections::{BTreeMap, HashSet};

use super::super::Session;
use super::super::script::Target;
use super::catalog::{self, Side, Table};
use super::files::{Partial, ScriptFile, table_file};
use super::read;
use super::scripted::{Out, Script};
use super::write::{Inserts, Notes};
use super::{Dumped, Form, Job, check_names, facts, header, invalid, lite, own, twins};
use crate::error::CommandResult;
use crate::legacy::setup::Engine;

/// The names a note lists before it only counts.
const NAMED: usize = 30;

/// Saves every table of `session` as `job` says.
pub(super) fn save(session: &mut Session, job: &Job<'_>) -> CommandResult<Dumped> {
    read::at_one_moment(session, &job.stop, |session| {
        let mut notes = Notes {
            same_letters: session.engine == Engine::SqlServer,
            ..Notes::default()
        };
        let mut side = catalog::side(session)?;
        let to = job.request.target.engine();
        for table in &mut side.tables {
            if session.engine == Engine::Sqlite {
                lite::settle(session, table, to, &mut notes)?;
            }
            if to == Engine::SqlServer && session.engine != to {
                twins::keep_apart(session, table, &mut notes)?;
            }
        }
        let own = side.tables.clone();
        if to == Engine::Sqlite {
            lite::turned(session, &mut side)?;
        }
        let target = Target::of(side.engine, to, &side.schema);
        check_names(&target, side.tables.iter())?;
        if job.request.target == Form::Database {
            refuse_own_names(&side)?;
        }
        leave_out(session, &side, &mut notes)?;
        let rows = match (job.request.target, job.request.each) {
            (Form::Database, _) => database(session, job, &target, (&side, &own), &mut notes)?,
            (_, false) => {
                let part = Partial::beside(job.path)?;
                let mut file = ScriptFile::create(&part.path, to)?;
                let rows = all(session, job, &target, &side, &mut file, &mut notes)?;
                file.finish()?;
                part.finish()?;
                rows
            }
            (_, true) => folder(session, job, &target, &side, &mut notes)?,
        };
        Ok(Dumped {
            path: job.path.to_owned(),
            files: if job.request.each {
                side.tables.len()
            } else {
                1
            },
            tables: side.tables.len(),
            rows,
            notes: notes.words,
        })
    })
}

/// Every table into `out`, in one transaction.
fn all(
    session: &mut Session,
    job: &Job<'_>,
    target: &Target,
    side: &Side,
    out: &mut dyn Out,
    notes: &mut Notes,
) -> CommandResult<u64> {
    let what = format!("The whole database, {} tables", side.tables.len());
    let head = header(&what, &job.database, target, &notes.words);
    let told = notes.words.len();
    let mut script = Script::begin(out, target, &head)?;
    script.guard()?;
    script.schema()?;
    let mut taken = names(target, side);
    let mut rows = 0;
    for table in &side.tables {
        rows += one(session, table, &mut script, &mut taken, notes)?;
    }
    script.end(&notes.words[told..])?;
    Ok(rows)
}

/// A file a table, each in its own transaction, in a new folder.
fn folder(
    session: &mut Session,
    job: &Job<'_>,
    target: &Target,
    side: &Side,
    notes: &mut Notes,
) -> CommandResult<u64> {
    let part = Partial::beside(job.path)?;
    std::fs::create_dir(&part.path)?;
    let mut taken = names(target, side);
    let mut rows = 0;
    let before = notes.words.clone();
    for (n, table) in (1..).zip(&side.tables) {
        let path = (part.path).join(table_file(n, side.tables.len(), &table.name));
        let mut file = ScriptFile::create(&path, target.engine)?;
        let what = format!("The table {}", table.name);
        let head = header(&what, &job.database, target, &before);
        let told = notes.words.len();
        let mut script = Script::begin(&mut file, target, &head)?;
        script.guard()?;
        script.schema()?;
        rows += one(session, table, &mut script, &mut taken, notes)?;
        script.end(&notes.words[told..])?;
        file.finish()?;
    }
    part.finish()?;
    Ok(rows)
}

/// The tables of `side` and their rows as a SQLite file, with its rows as first saved and what the source's `own` were.
fn database(
    session: &mut Session,
    job: &Job<'_>,
    target: &Target,
    (side, own): (&Side, &[Table]),
    notes: &mut Notes,
) -> CommandResult<u64> {
    let part = Partial::beside(job.path)?;
    let mut file = lite::DbFile::create(&part.path, &job.stop)?;
    let rows = all(session, job, target, side, &mut file, notes)?;
    file.put("BEGIN;\n")?;
    facts::write(&mut file, side, own)?;
    file.keep_original(&side.tables)?;
    file.put("COMMIT;\n")?;
    file.finish(&part.path)?;
    part.finish()?;
    Ok(rows)
}

/// Refuses a table of the user's own with a name a database file needs for the rows as first saved.
fn refuse_own_names(side: &Side) -> CommandResult<()> {
    let own = |t: &&Table| (t.name.to_lowercase()).starts_with(own::OWN);
    match side.tables.iter().find(own) {
        Some(table) => Err(invalid(format!(
            "{}: names that start with {} are the studio's own in a database file. Rename the table, or save a script",
            table.name,
            own::OWN
        ))),
        None => Ok(()),
    }
}

/// The names an index may not have: in PostgreSQL and SQLite a table's.
fn names(target: &Target, side: &Side) -> HashSet<String> {
    (side.tables.iter())
        .map(|t| target.raw(&t.name).to_lowercase())
        .collect()
}

/// Makes `table`, fills it and makes its indexes; the rows written.
fn one(
    session: &mut Session,
    table: &Table,
    script: &mut Script<'_>,
    taken: &mut HashSet<String>,
    notes: &mut Notes,
) -> CommandResult<u64> {
    script.table(table, notes)?;
    let mut inserts = Inserts::new(script.target, table, |_| true);
    let mut n = 0;
    read::pages(session, table, |rows| {
        for row in rows {
            n += 1;
            inserts.push(script, &row, n, notes)?;
        }
        Ok(())
    })?;
    inserts.flush(script)?;
    for (column, last) in inserts.numbers() {
        script.next_number(table, column, (last, n > 0))?;
    }
    script.indexes(table, taken)?;
    Ok(n)
}

/// Names what the files do not carry.
fn leave_out(session: &mut Session, side: &Side, notes: &mut Notes) -> CommandResult<()> {
    let mut by_kind: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (what, name) in catalog::left_out(session)? {
        by_kind.entry(what).or_default().push(name);
    }
    for (what, names) in by_kind {
        let more = names.len().saturating_sub(NAMED);
        let mut shown = names[..names.len() - more].join(", ");
        if more > 0 {
            shown.push_str(&format!(" and {more} more"));
        }
        notes.add(format!("Left out: {what} ({shown})"));
    }
    notes.add("Left out: users and their rights".to_owned());
    for table in &side.tables {
        for words in &table.left {
            notes.add(format!("Left out: {words}"));
        }
        for column in table.columns.iter().filter(|c| c.computed) {
            notes.add(format!(
                "{}.{} is worked out by the database: it goes as an ordinary column with the values it has",
                table.name, column.name
            ));
        }
    }
    Ok(())
}
