//! A save of a client table's values into the old server's database: with Writing on, and only the
//! plan the user saw ([`super::sync::plan`], its token). The client's file is staged first, then one transaction updates
//! the rows: each statement must change one row, and every row is read back. Any difference, or any refusal, rolls the
//! transaction back and puts the client's change list back as it was; the typed values stay in the table. A commit whose
//! answer is lost leaves the outcome unknown: the client's file stays staged and the words say what to check.
//! One save at a time.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, TryLockError};

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::tables::session::SavedMark;

use super::browse::DbColumn;
use super::script::{self, Target};
use super::sync::{Pick, Planned, client_of, refuse, sides, token_of};
use super::{Session, Txn, lock};
use crate::commands::tables::{Only, with_doc};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes::{self, ChangeList};
use crate::legacy::setup::Connection;
use crate::state::AppState;

/// The folder of the place where each save's script is kept.
const SCRIPTS: &str = "database";

/// The end of a save's script whose commit was not confirmed.
const UNCONFIRMED: &str = "-unconfirmed";

/// One save at a time, of any table to any database.
static SAVING: Mutex<()> = Mutex::new(());

/// A save that committed: rows written, and where its script is kept, or why it is not (the save stands either way).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Saved {
    pub rows: usize,
    pub script: Option<PathBuf>,
    pub script_problem: Option<String>,
    /// The script that takes the save back ([`super::undo`]), when one was kept beside `script`.
    pub undo: Option<PathBuf>,
    pub staged: bool,
}

/// What a save into the database does with the client's own file.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum ClientSide {
    /// Every unsaved edit of the table is staged first.
    #[default]
    Whole,
    /// Only the picked changes are; the others stay unsaved.
    Picked { only: Only },
    /// Nothing is staged: the table's edits stay unsaved.
    Left,
}

/// [`save_bag`] of no new bag.
#[cfg(test)]
pub(crate) fn save(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    token: &str,
) -> CommandResult<Saved> {
    save_bag(
        state,
        table_id,
        index,
        picks,
        token,
        None,
        &ClientSide::Whole,
    )
}

/// Saves `picks` of the client table `table_id` into connection `index`, as the plan `token` names: refused, sending
/// nothing, unless Writing is on and the plan is the one the user saw, and, when `bag` is a new bag the Grades view gave,
/// unless it is still new ([`super::sync::bag_is_new`]). The client's file is staged first (when the table has edits, and
/// as `client` says); then one transaction. Refused or rolled back, the database and the client's change list are as they were and the
/// table keeps its values.
#[cfg(test)]
pub(crate) fn save_bag(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    token: &str,
    bag: Option<i64>,
    client: &ClientSide,
) -> CommandResult<Saved> {
    save_review(
        state,
        table_id,
        index,
        picks,
        token,
        bag,
        client,
        super::rows::More::default(),
    )
}

/// [`save_bag`] with `extra`, as [`super::sync::plan_review`] planned it: the same one transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) fn save_review(
    state: &AppState,
    table_id: u64,
    index: usize,
    picks: &[Pick],
    token: &str,
    bag: Option<i64>,
    client: &ClientSide,
    extra: super::rows::More<'_>,
) -> CommandResult<Saved> {
    let _one = one_save()?;
    let (id, _) = client_of(state, table_id)?;
    let work = super::setup::work_of(state, id)?;
    let (connection, session) = super::opened(state, id, index)?;
    let mut s = lock(&session);
    if !s.writing() {
        return Err(CommandError::new("read_only", super::READ_ONLY));
    }
    let sides = sides(state, table_id, &mut s)?;
    super::sync::bag_is_new(&sides, bag)?;
    let picked = super::sync::picked_or_extra(&sides, picks, extra)?;
    let own = Target::of(s.engine, s.engine, &s.schema);
    let planned = super::sync::with_extra(&mut s, &sides, &picked, extra, &own)?;
    let revision = with_doc(state, table_id, |doc| Ok(doc.session.revision()))?;
    if token != token_of(revision, &planned) {
        return Err(refuse(
            "The table or the database changed since this save was shown: look at it again. Nothing was sent",
        ));
    }
    let staged = stage_client(state, table_id, client)?;
    let was_staged = staged.is_some();
    let place = Place {
        state,
        work,
        connection,
        table: sides.pair.table.clone(),
        keeper: "the table",
    };
    // The put-back comes first, and nothing that can fail stands before it.
    let put_back = staged.map(|st| {
        move || match put_back(state, table_id, st) {
            Ok(()) => String::new(),
            Err(b) => format!(" {}", b.message),
        }
    });
    let kept = transact(&place, s, &planned, put_back)?;
    Ok(Saved {
        rows: planned.writes.len(),
        script: kept.script,
        script_problem: kept.problem,
        undo: kept.undo,
        staged: was_staged,
    })
}

/// The one save running, of any table to any database; refused while another runs.
pub(super) fn one_save() -> CommandResult<MutexGuard<'static, ()>> {
    match SAVING.try_lock() {
        Ok(one) => Ok(one),
        Err(TryLockError::Poisoned(p)) => Ok(p.into_inner()),
        Err(TryLockError::WouldBlock) => Err(refuse(
            "Another save to a database is running: nothing was sent",
        )),
    }
}

/// Where a save goes: the client's place `work` and the connection, the table its script is named after, and what keeps
/// the typed values when it does not commit.
pub(super) struct Place<'a> {
    pub(super) state: &'a AppState,
    pub(super) work: PathBuf,
    pub(super) connection: Connection,
    pub(super) table: String,
    pub(super) keeper: &'static str,
}

/// A committed save's script, or why it was not kept (the save stands either way).
pub(super) struct Kept {
    pub(super) script: Option<PathBuf>,
    pub(super) problem: Option<String>,
    /// The script that takes the save back, kept beside `script`; `None` when there is none or it was not kept.
    pub(super) undo: Option<PathBuf>,
}

/// Runs `planned` as the save's one transaction on `s`, then keeps its script. When nothing of it reached the database,
/// `put_back` (given when a client's file was staged for it) puts the change list back, before anything else, and its
/// words end the refusal. A commit whose answer is lost puts nothing back.
pub(super) fn transact<F: FnOnce() -> String>(
    place: &Place<'_>,
    mut s: MutexGuard<'_, Session>,
    planned: &Planned,
    put_back: Option<F>,
) -> CommandResult<Kept> {
    let staged = put_back.is_some();
    s.first = None;
    let ran = run(&mut s, planned);
    drop(s);
    match ran {
        Ok(()) => {}
        Err(Ended::Back { error, closed }) => {
            let back = put_back.map(|f| f()).unwrap_or_default();
            if closed {
                super::close(&place.work, &place.connection);
            }
            tracing::warn!("a save to a database was rolled back: {}", error.message);
            return Err(CommandError::new(
                error.code,
                format!(
                    "{} The database was left as it was, and {} keeps your values.{back}",
                    sentence(&error.message),
                    place.keeper
                ),
            ));
        }
        Err(Ended::Unknown(error)) => {
            super::close(&place.work, &place.connection);
            tracing::warn!(
                "the commit of a save to a database was not confirmed: {}",
                error.message
            );
            let script = keep_script(place, planned, UNCONFIRMED);
            let undo = (script.as_ref().ok()).and_then(|path| keep_undo(place, planned, path));
            return Err(unconfirmed(&error, staged, script, undo));
        }
    }
    tracing::info!(
        "a save to a database: {} statements on {}",
        planned.writes.len(),
        place.table
    );
    // Committed: nothing after this may say the save failed.
    let script = keep_script(place, planned, "");
    if let Err(e) = &script {
        tracing::warn!(
            "the script of a save to a database was not kept: {}",
            e.message
        );
    }
    Ok(Kept {
        undo: (script.as_ref().ok()).and_then(|path| keep_undo(place, planned, path)),
        problem: script.as_ref().err().map(|e| e.message.clone()),
        script: script.ok(),
    })
}

/// A closed connection writes no more: a save that holds its session ([`run`]) stops before its commit.
impl Drop for super::Live {
    fn drop(&mut self) {
        self.writing
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// How a save's transaction ended when it did not commit.
enum Ended {
    /// Nothing of it is in the database: rolled back, or never committed on a connection the studio then closed.
    Back { error: CommandError, closed: bool },
    /// COMMIT was sent and its answer lost: the database may hold the values or not.
    Unknown(CommandError),
}

/// The words of a commit whose answer was lost, and where the save's script is kept.
fn unconfirmed(
    error: &CommandError,
    staged: bool,
    script: CommandResult<PathBuf>,
    undo: Option<PathBuf>,
) -> CommandError {
    let mut kept = match script {
        Ok(path) => format!("The save's script is kept at {}.", path.display()),
        Err(e) => format!("The save's script could not be kept ({}).", e.message),
    };
    if let Some(path) = undo {
        kept.push_str(&format!(
            " What takes the save back, if the database took it, is kept at {}.",
            path.display()
        ));
    }
    let (stays, undo) = match staged {
        true => (
            " The client's file stays staged with them.",
            ", or undo the staged change in the client's change list",
        ),
        false => ("", ""),
    };
    CommandError::new(
        "unconfirmed",
        format!(
            "The commit was sent but its answer was lost ({}), so the studio cannot tell whether the database took \
             these values. The studio closed the connection.{stays} {kept} Connect again and look: if the values are \
             not in the database, save them again{undo}.",
            error.message
        ),
    )
}

/// `text` ending in a full stop.
fn sentence(text: &str) -> String {
    let text = text.trim_end();
    match text.ends_with(['.', '!', '?']) {
        true => text.to_owned(),
        false => format!("{text}."),
    }
}

/// The save's one transaction: each statement must change one row, then every row reads back as written; else it rolls
/// back. A rollback that fails closes the connection, so the database rolls it back itself. A COMMIT that fails leaves
/// the outcome unknown: the connection is closed and nothing more is sent.
fn run(s: &mut Session, planned: &Planned) -> Result<(), Ended> {
    script::refuse_nul(s.engine, &planned.writes).map_err(|error| Ended::Back {
        error,
        closed: false,
    })?;
    if let Err(error) = s.transaction(Txn::Begin) {
        return Err(Ended::Back {
            error,
            closed: false,
        });
    }
    let ran = (|| {
        for (i, w) in planned.writes.iter().enumerate() {
            let n = s.write(&w.text, &w.params)?;
            if n != 1 {
                return Err(refuse(format!(
                    "Statement {} changed {n} rows, not 1: the row is gone, or a value it replaces changed since it \
                     was read. The save was rolled back.",
                    i + 1
                )));
            }
        }
        for check in &planned.checks {
            let (read, sets) = (&check.read, &check.wanted);
            let rows = s.read(&read.text, &read.params)?;
            let [row] = rows.as_slice() else {
                return Err(refuse(format!(
                    "Reading back found {} rows, not 1: the save was rolled back.",
                    rows.len()
                )));
            };
            for ((column, wanted), got) in sets.iter().zip(row) {
                if !same(column, wanted, got.as_deref()) {
                    return Err(refuse(format!(
                        "Reading back, {} holds {} where {wanted} was written: the save was rolled back.",
                        column.name,
                        got.as_deref().unwrap_or("NULL")
                    )));
                }
            }
        }
        // A Disconnect, or Writing switched off, while it ran stops it here, never committed.
        if !s.writing() {
            return Err(refuse(
                "Writing was switched off, or the connection disconnected, while the save ran: it was rolled back."
                    .to_owned(),
            ));
        }
        Ok(())
    })();
    let error = match ran {
        Ok(()) => return s.transaction(Txn::Commit).map_err(Ended::Unknown),
        Err(e) => e,
    };
    match s.transaction(Txn::Rollback) {
        Ok(()) => Err(Ended::Back {
            error,
            closed: false,
        }),
        Err(r) => Err(Ended::Back {
            error: CommandError::new(
                error.code,
                format!(
                    "{} The rollback failed too ({}), so the studio closed the connection: the database rolls the \
                     transaction back itself.",
                    sentence(&error.message),
                    r.message
                ),
            ),
            closed: true,
        }),
    }
}

/// Whether `got`, read back, is `wanted`: the same number for a number column, the same text for any other.
fn same(column: &DbColumn, wanted: &str, got: Option<&str>) -> bool {
    match (column.is_int(), got) {
        (_, None) => false,
        (true, Some(got)) => got.trim().parse::<i64>().ok() == wanted.trim().parse::<i64>().ok(),
        (false, Some(got)) => got == wanted,
    }
}

/// Writes the script of a save that committed, or whose commit is unknown (`end`), into the client's place `work`,
/// `database\`: one per save, through the export guard.
fn keep_script(place: &Place<'_>, planned: &Planned, end: &str) -> CommandResult<PathBuf> {
    let connection = &place.connection;
    let target = Target::of(connection.engine, connection.engine, "");
    let mut header = script::header(
        &format!(
            "Values of {} saved into {}",
            place.table, connection.database
        ),
        &connection.database,
        &target,
    );
    if (planned.writes.iter()).any(|w| w.text.starts_with("INSERT")) {
        header.push("Each INSERT adds a row every time it runs: run this by hand only where its rows are still missing.".to_owned());
    }
    let text = script::render(connection.engine, &header, &planned.writes)?;
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let safe: String = (place.table.chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let path = place.work.join(SCRIPTS).join(format!(
        "{}-{millis}-{safe}{end}.sql",
        crate::file_io::today()
    ));
    crate::project::refuse_export_into(place.state, &path, "The save's script")?;
    write_atomically(&path, text.as_bytes())?;
    Ok(path)
}

/// Writes the script that takes a save back ([`super::undo`]) beside the save's own script `beside`, through the same
/// guard. `None`: the save has nothing to take back, or the script was not kept (logged: the save stands either way).
fn keep_undo(place: &Place<'_>, planned: &Planned, beside: &std::path::Path) -> Option<PathBuf> {
    let connection = &place.connection;
    let target = Target::of(connection.engine, connection.engine, "");
    let header = script::header(
        &format!(
            "What takes back the values of {} saved into {}",
            place.table, connection.database
        ),
        &connection.database,
        &target,
    );
    let stem = beside.file_stem()?.to_string_lossy();
    let path = beside.with_file_name(format!("{stem}{}.sql", super::undo::END));
    let kept = super::undo::script_of(&target, header, &planned.undo).and_then(|text| {
        let Some(text) = text else { return Ok(None) };
        crate::project::refuse_export_into(place.state, &path, "The save's take-back script")?;
        write_atomically(&path, text.as_bytes())?;
        Ok(Some(path))
    });
    match kept {
        Ok(path) => path,
        Err(e) => {
            tracing::warn!(
                "the take-back script of a save to a database was not kept: {}",
                e.message
            );
            None
        }
    }
}

/// The client's change list and table before a save staged the table: what [`put_back`] gives back.
struct Before {
    /// The client the table is of: a put-back needs no open table to find it.
    id: u64,
    work: PathBuf,
    entry: usize,
    /// The changes the stage added to the list, by id: a put-back takes back these and no other.
    staged: Vec<u64>,
    list: ChangeList,
    /// The copies of the list's replacements of the table's entry, which the stage takes the place of.
    copies: Vec<(String, Vec<u8>)>,
    on_disk: Option<[u8; 32]>,
    from_staged: bool,
    /// What counted as saved in the table, at its revision then; and the revision the stage left.
    saved: (SavedMark, u64),
    left: u64,
}

/// The revisions [`crate::commands::tables::stage_only`] counts: the unpicked changes taken back, and given back.
const TAKEN_AND_GIVEN: u64 = 2;

/// Stages the client table `table_id` into its change list, as its own Save does, after noting what
/// [`put_back`] needs; `None` when the table has no edits, or its file is left alone.
fn stage_client(
    state: &AppState,
    table_id: u64,
    client: &ClientSide,
) -> CommandResult<Option<Before>> {
    if matches!(client, ClientSide::Left) {
        return Ok(None);
    }
    let Some((id, entry, on_disk, from_staged, saved)) = with_doc(state, table_id, |doc| {
        let at = crate::legacy::changes_table::client_table(state, doc);
        Ok(at.filter(|_| doc.session.dirty()).map(|(id, entry)| {
            let saved = (doc.session.saved_mark(), doc.session.revision());
            (id, entry, doc.on_disk, doc.from_staged, saved)
        }))
    })?
    else {
        return Ok(None);
    };
    let archive = state.archive(id)?;
    let work = changes::work_of(state, &archive)?;
    let (list, copies) = {
        let _held = changes::hold(&work)?;
        let list = changes::current(&archive, &work)?;
        let copies = (list.changes.iter())
            .filter(|s| matches!(s.change, changes::Change::Replace { entry: e, .. } if e == entry))
            .filter_map(|s| s.change.copy())
            .map(|c| {
                let path = work.join(changes::COPIES).join(&c.file);
                std::fs::read(&path)
                    .map(|bytes| (c.file.clone(), bytes))
                    .map_err(|e| CommandError::new("io", format!("{}: {e}", path.display())))
            })
            .collect::<CommandResult<Vec<_>>>()?;
        (list, copies)
    };
    let (staged, left) = match client {
        ClientSide::Picked { only } => {
            crate::commands::tables::stage_picked(state, table_id, only)?
        }
        ClientSide::Whole | ClientSide::Left => {
            (crate::commands::tables::stage(state, table_id)?, None)
        }
    };
    // Read at once, while the list still holds what the stage just wrote; a change a person imported is never it.
    let staged_now = changes::hold(&work).and_then(|_held| changes::current(&archive, &work));
    let staged_ids = staged_now.map_or_else(
        |_| Vec::new(),
        |now| {
            let new = (now.changes.iter()).filter(|s| !list.changes.iter().any(|b| b.id == s.id));
            let own = new.filter(|s| s.change.copy().is_some_and(|c| c.from.is_none()));
            own.map(|s| s.id).collect()
        },
    );
    let before = Before {
        id,
        work,
        entry,
        staged: staged_ids,
        list,
        copies,
        on_disk,
        from_staged,
        saved,
        left: staged.state.revision,
    };
    // The client's file is staged, and the table was edited meanwhile: the save stops here, before the database is
    // sent anything, and the stage is taken back, so no place holds half of it. What could not be taken back is said.
    if let Some(why) = left {
        let back = match put_back(state, table_id, before) {
            Ok(()) => "The client's change list was put back as it was.".to_owned(),
            Err(kept) => kept.message,
        };
        return Err(CommandError::new(
            why.code,
            format!("{}. Nothing was sent to the database. {back}", why.message),
        ));
    }
    Ok(Some(before))
}

/// Puts the client's change list back as it was before the save staged the table, and the table as unsaved; refused in
/// words, leaving the staged change, when the list changed otherwise meanwhile.
fn put_back(state: &AppState, table_id: u64, before: Before) -> CommandResult<()> {
    // Whatever stops the list from being put back, the staged change is still in it: said, never left to be found.
    let stays = |e: CommandError| {
        CommandError::new(
            e.code,
            format!(
                "The client's staged change could not be taken back and stays in its change list ({}): undo it there \
                 if it should not be saved.",
                e.message
            ),
        )
    };
    let archive = state.archive(before.id).map_err(stays)?;
    let _held = changes::hold(&before.work).map_err(stays)?;
    let now = changes::current(&archive, &before.work).map_err(stays)?;
    let mine = |s: &changes::Staged| matches!(s.change, changes::Change::Replace { entry, .. } if entry == before.entry);
    let new: Vec<&changes::Staged> = (now.changes.iter())
        .filter(|s| !before.list.changes.iter().any(|b| b.id == s.id))
        .collect();
    // The stage takes the place of the table's earlier replacement only; anything else gone was changed by another.
    let others_kept =
        (before.list.changes.iter()).all(|b| mine(b) || now.changes.iter().any(|s| s.id == b.id));
    // A table staged as several files together (an Episode 8 table with its texts) is not taken back from here: the
    // files it took the place of were not all kept.
    if before.staged.len() > 1 {
        return Err(refuse(format!(
            "This table is staged as {} files together, which this save does not take back by itself: its staged \
             change stays in the client's change list. Undo it there if it should not be saved.",
            before.staged.len()
        )));
    }
    // Another change of the same file made meanwhile (an import over it) is not this save's to take back; and a
    // staged change undone in the list meanwhile leaves nothing of this save's to take back.
    let staged_there = (before.staged.iter()).all(|id| now.changes.iter().any(|s| s.id == *id));
    if new.len() > 1
        || !staged_there
        || !new.iter().all(|s| mine(s) && before.staged.contains(&s.id))
        || !others_kept
        || now.index_sha256 != before.list.index_sha256
    {
        return Err(refuse(
            "The client's change list changed meanwhile, so the table's staged change stays in it: undo it there if it \
             should not be saved.",
        ));
    }
    for (file, bytes) in &before.copies {
        let path = before.work.join(changes::COPIES).join(file);
        if !path.exists() {
            write_atomically(&path, bytes).map_err(|e| stays(e.into()))?;
        }
    }
    let list = ChangeList {
        next: now.next.max(before.list.next),
        ..before.list
    };
    changes::write(&before.work, &list).map_err(stays)?;
    let gone: Vec<String> = (new.iter())
        .filter_map(|s| s.change.copy().map(|c| c.file.clone()))
        .collect();
    changes::remove_copies(&before.work, &gone);
    // A table closed meanwhile has nothing left to mark: the list is as it was, which is all there is to put back.
    let marked = with_doc(state, table_id, |doc| {
        doc.on_disk = before.on_disk;
        doc.from_staged = before.from_staged;
        // Where the table was edited meanwhile, what was saved is not known from the mark any more.
        let (mark, then) = before.saved;
        let own = before.left == then || before.left == then + TAKEN_AND_GIVEN;
        // Edited at all since the stage, and the mark is not trusted: an equal depth of undo steps can be other steps.
        if own && doc.session.revision() == before.left {
            doc.session.saved_again(mark);
        } else {
            doc.session.mark_unsaved();
        }
        Ok(())
    });
    match marked {
        Err(e) if e.code != "not_found" => Err(e),
        _ => Ok(()),
    }
}
