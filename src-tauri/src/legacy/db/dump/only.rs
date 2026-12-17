//! Only what changed: the two sides read, each as it is at one moment, and the statements that make the one's rows the
//! other's, for the existing server.

use std::path::Path;
use std::sync::{Arc, Mutex};

use super::super::script::Target;
use super::super::{Session, Stop, lock, opened};
use super::apply;
use super::catalog::{self, Side};
use super::changes::{self, Called, Difference};
use super::files::{Partial, ScriptFile, short, table_file};
use super::read::at_one_moment;
use super::scripted::Script;
use super::write::Notes;
use super::{Against, Dumped, Job, check_names, facts, header, invalid, lite};
use crate::error::CommandResult;
use crate::legacy::setup::Engine;
use crate::state::AppState;

/// Gives `then` what makes `against`'s rows those of connection `index`, with the side the statements are for.
pub(super) fn compared<T>(
    state: &AppState,
    id: u64,
    index: usize,
    (against, stop): (Against, &Stop),
    then: impl FnOnce((&Side, &str), &[Difference], &mut Notes) -> CommandResult<T>,
) -> CommandResult<T> {
    let mut notes = Notes::default();
    let (there, called, found) = match against {
        Against::Original => {
            let (_, session) = opened(state, id, index)?;
            with_original(&mut lock(&session), stop, &mut notes)?
        }
        Against::Connection { index: other } => {
            with_connection(state, id, (index, other), stop, &mut notes)?
        }
    };
    then((&there, &called), &found, &mut notes)
}

/// The side the statements are for, its database in words, and what differs.
type Found = (Side, String, Vec<Difference>);

fn with_original(session: &mut Session, stop: &Stop, notes: &mut Notes) -> CommandResult<Found> {
    let called = Called {
        now: "the file now",
        there: "the file as it was first saved",
    };
    at_one_moment(session, stop, |s| {
        let there = facts::original(s)?;
        let now = settled(s, notes)?;
        let found = changes::find(s, &now, None, &there, &called, notes)?;
        Ok((
            there,
            "the database this file was first saved from".to_owned(),
            found,
        ))
    })
}

/// Both sessions are held the whole time, so that neither changes meanwhile; always the one at the lower address first,
/// so that two saves the other way round never wait for each other.
fn with_connection(
    state: &AppState,
    id: u64,
    (index, other): (usize, usize),
    stop: &Stop,
    notes: &mut Notes,
) -> CommandResult<Found> {
    let (connection, session) = opened(state, id, index)?;
    let (other, second) = opened(state, id, other)?;
    if Arc::ptr_eq(&session, &second) {
        return Err(invalid(
            "A database is compared with another, not with itself",
        ));
    }
    let now = short(connection.engine, &connection.database);
    let there = short(other.engine, &other.database);
    let place_there = match other.engine {
        Engine::Sqlite => there.clone(),
        _ => format!("{there} on {}:{}", other.host, other.port),
    };
    let called = match now == there {
        true => Called {
            now: "this database",
            there: "the other database",
        },
        false => Called {
            now: &now,
            there: &there,
        },
    };
    let place = |s: &Arc<Mutex<Session>>| Arc::as_ptr(s) as usize;
    let (mut a, mut b);
    if place(&session) < place(&second) {
        a = lock(&session);
        b = lock(&second);
    } else {
        b = lock(&second);
        a = lock(&session);
    }
    at_one_moment(&mut a, stop, |a| {
        at_one_moment(&mut b, stop, |b| {
            let there = settled(b, notes)?;
            let now = settled(a, notes)?;
            let found = changes::find(a, &now, Some(b), &there, &called, notes)?;
            for (table, follower) in catalog::followers(b)? {
                let loses = |d: &Difference| d.table.name == table && !d.removed.is_empty();
                if found.iter().any(loses) {
                    notes.add(format!(
                        "Rows removed from {table} take their rows of {follower} with them, or change them: that \
                         database does it itself"
                    ));
                }
            }
            Ok((there, place_there, found))
        })
    })
}

/// The tables of `session`, each column of a file without types known by what it holds. None is widened: the tables the
/// changes are for are there.
fn settled(session: &mut Session, notes: &mut Notes) -> CommandResult<Side> {
    let mut side = catalog::side(session)?;
    if session.engine == Engine::Sqlite {
        for table in &mut side.tables {
            lite::settle(session, table, Engine::Sqlite, notes)?;
        }
    }
    Ok(side)
}

/// Saves what changed as `job` says; no file when nothing did.
pub(super) fn save(
    state: &AppState,
    id: u64,
    index: usize,
    against: Against,
    job: &Job<'_>,
) -> CommandResult<Dumped> {
    let against = (against, &job.stop);
    compared(
        state,
        id,
        index,
        against,
        |(there, called), found, notes| {
            let target = Target::of(there.engine, job.request.target.engine(), &there.schema);
            check_names(&target, found.iter().map(|d| &d.table))?;
            let mut before = vec![format!(
                "ONLY FOR {called}, as it was when it was compared: run it on no other database."
            )];
            before.extend(notes.words.iter().cloned());
            let files = match (found.len(), job.request.each) {
                (0, _) => {
                    notes
                        .words
                        .insert(0, "Nothing differs: no file was written".to_owned());
                    0
                }
                (count, true) => {
                    let part = Partial::beside(job.path)?;
                    std::fs::create_dir(&part.path)?;
                    for (n, difference) in (1..).zip(found) {
                        let path = (part.path).join(table_file(n, count, &difference.table.name));
                        let one = std::slice::from_ref(difference);
                        file(&path, job, &target, one, &before, notes)?;
                    }
                    part.finish()?;
                    count
                }
                (_, false) => {
                    let part = Partial::beside(job.path)?;
                    file(&part.path, job, &target, found, &before, notes)?;
                    part.finish()?;
                    1
                }
            };
            Ok(Dumped {
                path: job.path.to_owned(),
                files,
                tables: found.len(),
                rows: found.iter().map(Difference::rows).sum(),
                notes: std::mem::take(&mut notes.words),
            })
        },
    )
}

/// The changes of `found` as the script `path`, one transaction.
fn file(
    path: &Path,
    job: &Job<'_>,
    target: &Target,
    found: &[Difference],
    before: &[String],
    notes: &mut Notes,
) -> CommandResult<()> {
    let what = match found {
        [one] => format!("What changed in {}", one.table.name),
        _ => format!("What changed, in {} tables", found.len()),
    };
    let mut head = header(&what, &job.database, target, before);
    for d in found {
        head.push(match d.whole() {
            true => format!(
                "{}: emptied and filled with {} rows",
                d.table.name,
                d.added.len()
            ),
            false => format!(
                "{}: {} changed, {} added, {} removed",
                d.table.name,
                d.changed.len(),
                d.added.len(),
                d.removed.len()
            ),
        });
    }
    let mut out = ScriptFile::create(path, target.engine)?;
    let told = notes.words.len();
    let mut script = Script::begin(&mut out, target, &head)?;
    script.guard()?;
    for difference in found {
        apply::write(&mut script, difference, notes)?;
    }
    script.end(&notes.words[told..])?;
    out.finish()
}
