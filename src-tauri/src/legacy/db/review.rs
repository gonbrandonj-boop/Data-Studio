//! One plan of a review's save. The window says which of a table's unsaved changes go where; the plan says, before
//! anything is written, exactly what would be: each change with its row and its old and new value, each destination
//! with what it is of now, the statements a database gets and how many rows they must write. Its id is the SHA-256
//! of all of that. Applying asks for the plan again and compares: whatever changed in between (the table, the
//! client's change list, the server's file, the database) gives another id, and nothing is sent.
//!
//! The plan writes nothing by itself. It composes the three saves there are, each with its own guards: the client's
//! change list ([`stage_only`]), the server's own file with it ([`pairs_review::save`]) and the database's one
//! transaction ([`save_review`]). After a save every destination is read again ([`verify`]) and what was planned,
//! written and read is kept as one file in the client's place ([`keep_record`]).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;
use studio_formats::crypto::sha256;
use studio_formats::tables::Step;
use studio_formats::tables::session::{Change, ChangeKind, MAX_PAGE, SAVED_NOWHERE};

use super::edit::{self, Edit, MobEdits};
use super::rows::{More, RowAdd};
use super::save::{ClientSide, Saved, save_review};
use super::sync::{self, Pick, refuse};
use crate::commands::tables::{
    Only, StageResult, TableState, changes, doc_state, stage_picked, with_doc,
};
use crate::error::{CommandError, CommandResult};
use crate::legacy::changes_table::client_table;
use crate::legacy::pairs_review::{self, Written};
use crate::legacy::setup::{Connection, Engine};
use crate::legacy::{changes as lists, route};
use crate::state::AppState;

/// The folder of a client's place where each review's record is kept.
const RECORDS: &str = "reviews";
/// How much of a plan's id names its record's file.
const ID_SHOWN: usize = 12;

/// What must be started again for a destination to be read, as far as this project has shown it. Nothing here was
/// tried in the game: `docs/GAME_CHECKS.md` is the owner's list for that.
const CLIENT_AGAIN: &str =
    "Start the game client again. Whether a running client reads the file sooner is not known.";
const FILE_AGAIN: &str =
    "Not known whether ps_game reads this file again while it runs: restart ps_game to be sure.";
const DATABASE_AGAIN: &str =
    "Not known when ps_dbAgent and ps_game read this table again: restart both to be sure.";

const NOTHING_SENT: &str = "Nothing was sent.";

type Named = (ChangeKind, Vec<Step>);

/// What a review asks to be saved, and where.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Asked {
    /// The state of the table the review showed.
    pub seen: u64,
    /// The changes that go into the client's change list.
    #[serde(default)]
    pub client: Vec<Named>,
    /// The changes that go into the server's own file of the table.
    #[serde(default)]
    pub file: Option<FileAsked>,
    /// The values that go into the server's database.
    #[serde(default)]
    pub database: Option<DbAsked>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FileAsked {
    pub keep: Vec<Named>,
    /// The server's file as the review read it ([`pairs_review::FileBeside::seen`]).
    pub seen: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DbAsked {
    pub index: usize,
    pub picks: Vec<Pick>,
    #[serde(default)]
    pub extra: Vec<MobEdits>,
    #[serde(default)]
    pub adds: Vec<RowAdd>,
}

impl DbAsked {
    fn more(&self) -> More<'_> {
        More {
            mobs: &self.extra,
            adds: &self.adds,
        }
    }
}

/// One change of the table a plan saves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PlanChange {
    pub kind: ChangeKind,
    pub path: Vec<Step>,
    /// The row it is in, by what the row is found by, and the row's own name.
    pub row: Option<String>,
    pub name: Option<String>,
    pub field: String,
    /// What the table held before the edit, as its list of changes shows it (a long text cut short).
    pub was: String,
    /// What it holds now: of a value the whole of it, which is what each place is read again for.
    pub now: String,
    pub client: bool,
    pub file: bool,
    /// Where it goes into the server's file: what that file holds there now. With `was` and `now`, the three values
    /// of a conflict.
    pub server: Option<String>,
}

/// One place a plan writes to, and what that place is of now (`of`): another `of` at the save is another plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Destination {
    #[serde(rename_all = "camelCase")]
    Client {
        changes: usize,
        of: String,
        start_again: String,
    },
    #[serde(rename_all = "camelCase")]
    File {
        name: String,
        /// Where the file is on the disk: a folder linked later, with a file of the same bytes, is another plan.
        path: String,
        changes: usize,
        of: String,
        start_again: String,
    },
    #[serde(rename_all = "camelCase")]
    Database {
        /// Which of the client's connections, and the server it is to: two servers can hold a database of one name.
        index: usize,
        server: String,
        database: String,
        user: String,
        /// Each value sent, with what the client and the database held for it when the plan was made.
        picks: Vec<Pick>,
        /// The values only the server has, and the rows added: what is read again is what the plan says, whole.
        extra: Vec<MobEdits>,
        adds: Vec<RowAdd>,
        statements: Vec<String>,
        /// The rows the statements must write: a statement that writes another number rolls the save back.
        rows: usize,
        values: usize,
        added: usize,
        of: String,
        writing: bool,
        start_again: String,
    },
}

impl Destination {
    fn word(&self) -> &'static str {
        match self {
            Destination::Client { .. } => "client",
            Destination::File { .. } => "file",
            Destination::Database { .. } => "database",
        }
    }
}

/// A plan: what a save would write, where, on what. Nothing in it is taken from the window but the selection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReviewPlan {
    /// The SHA-256 of everything below, and of which open table of which open client it is of.
    pub id: String,
    pub table: String,
    pub revision: u64,
    pub changes: Vec<PlanChange>,
    /// The table's unsaved changes this plan does not put into the client's file.
    pub left: usize,
    pub destinations: Vec<Destination>,
}

/// One destination read again after a save. A check that could not be made is not `ok`, and `how` says why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Check {
    pub destination: String,
    pub ok: bool,
    pub how: String,
    pub wrong: Vec<String>,
}

/// What a plan's save did.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Applied {
    pub plan: ReviewPlan,
    pub staged: Option<StageResult>,
    pub file: Option<Written>,
    pub database: Option<Saved>,
    /// The table after the save; `None` when it was closed meanwhile (the save stands).
    pub state: Option<TableState>,
    pub checks: Vec<Check>,
    /// What the save did not do as planned though it wrote, in words.
    pub notes: Vec<String>,
    /// Where the record of this save is kept, or why it is not (the save stands either way).
    pub record: Option<PathBuf>,
    pub record_problem: Option<String>,
}

/// A plan, and where its client is: found before anything is written, so nothing after the save has to find it.
struct Built {
    plan: ReviewPlan,
    /// The folder of the client's place, where the record goes.
    work: PathBuf,
}

/// A place in the table, in words: its list, the row's number as the window counts it, the column.
fn place(path: &[Step]) -> String {
    let word = |step: &Step| match step {
        Step::Field(name) => name.clone(),
        Step::Index(row) => row.saturating_add(1).to_string(),
    };
    path.iter().map(word).collect::<Vec<_>>().join(" / ")
}

fn conflict(what: &str) -> CommandError {
    CommandError::new("conflict", format!("{what} {NOTHING_SENT}"))
}

fn twice<T: PartialEq>(all: &[T]) -> bool {
    (all.iter().enumerate()).any(|(i, one)| all[..i].contains(one))
}

/// A connection's server in words: what tells two databases of one name apart.
fn server_of(c: &Connection) -> String {
    match c.engine {
        Engine::Sqlite => "a SQLite file on this PC".to_owned(),
        Engine::SqlServer => format!("SQL Server {}:{}", c.host, c.port),
        Engine::Postgres => format!("PostgreSQL {}:{}", c.host, c.port),
    }
}

/// What is asked, checked before anything is read: refused where one change is named twice, where the server's file
/// and the client would take different changes (one save writes both, with the same ones), and for two servers.
fn well_asked(asked: &Asked) -> CommandResult<()> {
    let file_keep = asked.file.as_ref().map_or(&[][..], |f| &f.keep[..]);
    let picks = asked.database.as_ref().map_or(&[][..], |d| &d.picks[..]);
    let same_value =
        |a: &Pick, b: &Pick| a.key == b.key && a.column.eq_ignore_ascii_case(&b.column);
    let pick_twice =
        (picks.iter().enumerate()).any(|(i, p)| picks[..i].iter().any(|q| same_value(p, q)));
    let why = if asked.file.is_some() && asked.database.is_some() {
        "A review saves a table into the server's own file or into its database, not into both at once."
    } else if twice(&asked.client) || twice(file_keep) || pick_twice {
        "A change is named twice."
    } else if asked.file.is_some() && file_keep.is_empty() {
        "No change was picked for the server's file."
    } else if asked.file.is_some()
        && !asked.client.is_empty()
        && !(asked.client.len() == file_keep.len()
            && asked.client.iter().all(|c| file_keep.contains(c)))
    {
        "The changes for the server's file and for the client are not the same ones: save them in two steps."
    } else {
        return Ok(());
    };
    Err(refuse(format!("{why} {NOTHING_SENT}")))
}

/// The plan of `asked` for the client's table `table_id`. Reading only.
pub(crate) fn build(state: &AppState, table_id: u64, asked: &Asked) -> CommandResult<ReviewPlan> {
    built(state, table_id, asked).map(|b| b.plan)
}

fn built(state: &AppState, table_id: u64, asked: &Asked) -> CommandResult<Built> {
    well_asked(asked)?;
    let file_keep = asked.file.as_ref().map_or(&[][..], |f| &f.keep[..]);
    let (table, client, on_disk) = with_doc(state, table_id, |doc| {
        Ok((doc.title.clone(), client_table(state, doc), doc.on_disk))
    })?;
    let (id, entry) = client.ok_or_else(|| {
        refuse("Only a client's own table is saved by a review. Nothing was sent.")
    })?;
    let work = super::super::setup::work_of(state, id)?;
    let list = changes(state, table_id, 0, MAX_PAGE)?;
    if list.revision != asked.seen {
        return Err(conflict(
            "The table changed since this review was shown: look at it again.",
        ));
    }
    // The client's file would take every difference from what it holds, and this list no longer names them all.
    if list.gone && !asked.client.is_empty() {
        let mut why = SAVED_NOWHERE.to_owned();
        if let Some(first) = why.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        return Err(refuse(format!("{why}. {NOTHING_SENT}")));
    }
    let server = match &asked.file {
        Some(file) => Some((file, pairs_review::beside(state, table_id)?)),
        None => None,
    };
    if let Some((file, beside)) = &server {
        if let Some(why) = &beside.refused {
            return Err(refuse(format!("{why} {NOTHING_SENT}")));
        }
        if beside.seen != file.seen {
            return Err(conflict(&format!(
                "The server's {} changed since this review read it: look at it again.",
                beside.name
            )));
        }
    }
    let picked =
        |c: &Change, named: &[Named]| named.iter().any(|(k, p)| *k == c.kind && *p == c.path);
    let mut named = asked.client.iter().chain(file_keep);
    if let Some((_, path)) = named.find(|n| {
        !list
            .changes
            .iter()
            .any(|c| picked(c, std::slice::from_ref(n)))
    }) {
        let among = match list.total > list.changes.len() {
            true => format!(
                "the first {} unsaved changes a review lists",
                list.changes.len()
            ),
            false => "the table's unsaved changes any more".to_owned(),
        };
        return Err(conflict(&format!(
            "A picked change ({}) is not among {among}: look at the review again.",
            place(path)
        )));
    }
    let of_plan = list
        .changes
        .iter()
        .filter(|c| picked(c, &asked.client) || picked(c, file_keep));
    let mut planned: Vec<PlanChange> = of_plan
        .map(|c| PlanChange {
            kind: c.kind,
            path: c.path.clone(),
            row: c.id.clone(),
            name: c.name.clone(),
            field: c.field.clone(),
            was: c.was.clone(),
            now: c.now.clone(),
            client: picked(c, &asked.client),
            file: picked(c, file_keep),
            server: (server.as_ref())
                .filter(|_| picked(c, file_keep))
                .and_then(|(_, beside)| beside.values.iter().find(|v| v.path == c.path))
                .map(|v| v.server.clone()),
        })
        .collect();
    // The whole of each value: a list of changes cuts a long text short, and a place is read again for all of it.
    with_doc(state, table_id, |doc| {
        if doc.session.revision() != list.revision {
            return Err(conflict(
                "The table changed while its plan was made: look at it again.",
            ));
        }
        for change in planned.iter_mut().filter(|c| c.kind == ChangeKind::Cell) {
            change.now = doc.session.full_text(&change.path);
        }
        Ok(())
    })?;
    let mut destinations = Vec::new();
    if !asked.client.is_empty() {
        let list_now = serde_json::to_vec(&lists::read(&work)?)?;
        let of = [&sha256(&list_now)[..], &on_disk.unwrap_or_default()[..]].concat();
        destinations.push(Destination::Client {
            changes: planned.iter().filter(|c| c.client).count(),
            of: hex::encode(sha256(&of)),
            start_again: CLIENT_AGAIN.to_owned(),
        });
    }
    if let Some((_, beside)) = &server {
        destinations.push(Destination::File {
            name: beside.name.clone(),
            path: beside.file.clone(),
            changes: planned.iter().filter(|c| c.file).count(),
            of: beside.seen.clone(),
            start_again: FILE_AGAIN.to_owned(),
        });
    }
    if let Some(db) = &asked.database {
        let (connection, _) = super::opened(state, id, db.index)?;
        let plan = sync::plan_review(state, table_id, db.index, &db.picks, None, None, db.more())?;
        destinations.push(Destination::Database {
            index: db.index,
            server: server_of(&connection),
            database: connection.database,
            user: connection.user,
            picks: db.picks.clone(),
            extra: db.extra.clone(),
            adds: db.adds.clone(),
            statements: plan.statements,
            rows: plan.rows,
            values: plan.values,
            added: plan.added,
            of: plan.token,
            writing: plan.writing,
            start_again: DATABASE_AGAIN.to_owned(),
        });
    }
    if destinations.is_empty() {
        return Err(refuse(
            "No change was picked for any place: nothing was sent.",
        ));
    }
    let left = list
        .total
        .saturating_sub(planned.iter().filter(|c| c.client).count());
    let of = (
        table_id,
        id,
        entry,
        &table,
        list.revision,
        &planned,
        left,
        &destinations,
    );
    let plan = ReviewPlan {
        id: id_of(&of)?,
        table,
        revision: list.revision,
        changes: planned,
        left,
        destinations,
    };
    Ok(Built { plan, work })
}

/// A plan's id: the SHA-256 of all it says, as JSON.
fn id_of(all: &impl Serialize) -> CommandResult<String> {
    Ok(hex::encode(sha256(&serde_json::to_vec(all)?)))
}

/// Saves what the plan `id` says, and reads every destination again. Refused, with nothing sent, unless the plan of
/// `asked` is still that one. Each of the three saves it uses then checks its own part once more, under its own lock.
///
/// Once a save has written what it was asked to, this answers `Ok`: what went otherwise than planned is in `notes`,
/// and a table closed meanwhile only leaves `state` empty. Two errors can follow a write, and both say so in their
/// words: a commit whose answer was lost, which no one can call saved or not (its record is kept first), and a save
/// that failed half way and could not put back what it had written (the saves' own words name what stayed).
pub(crate) fn apply(
    state: &AppState,
    table_id: u64,
    asked: &Asked,
    id: &str,
) -> CommandResult<Applied> {
    let Built { plan, work } = built(state, table_id, asked)?;
    if plan.id != id {
        return Err(conflict(
            "The table, the client's change list, the server's file or the database is not as this plan was shown: \
             look at it again.",
        ));
    }
    let only = |keep: &[Named]| Only {
        seen: asked.seen,
        keep: keep.to_vec(),
    };
    let (mut staged, mut file, mut database, mut notes) = (None, None, None, Vec::new());
    if let Some(to) = &asked.file {
        let client = !asked.client.is_empty();
        let mut written =
            pairs_review::save_written(state, table_id, &only(&to.keep), client, &to.seen)?;
        // What went otherwise than planned is in the record too: a table closed, or edited, while the files were
        // written.
        notes.extend(written.left.take().map(|why| match why.code {
            "not_found" => "The files were written. The table was closed meanwhile, so nothing more was done in it."
                .to_owned(),
            _ => format!(
                "The files were written, but the table could not be brought to what it held before: {}.",
                why.message
            ),
        }));
        notes.extend(written.edited.clone());
        file = Some(written);
    } else if let Some(db) = &asked.database {
        let token = plan.destinations.iter().find_map(|d| match d {
            Destination::Database { of, .. } => Some(of.as_str()),
            _ => None,
        });
        let client = match asked.client.is_empty() {
            true => ClientSide::Left,
            false => ClientSide::Picked {
                only: only(&asked.client),
            },
        };
        let token = token.unwrap_or_default();
        let saved = save_review(
            state,
            table_id,
            db.index,
            &db.picks,
            token,
            None,
            &client,
            db.more(),
        );
        database = Some(saved.map_err(|mut e| {
            if e.code == "unconfirmed" {
                let unknown = Outcome::Unknown(e.message.clone());
                if let Err(lost) = keep_record(&work, &plan, &unknown, &[], &[]) {
                    e.message =
                        format!("{} No record of this was kept: {}", e.message, lost.message);
                }
            }
            e
        })?);
    } else {
        let (made, left) = stage_picked(state, table_id, &only(&asked.client))?;
        staged = Some(made);
        notes.extend(left.map(|why| {
            format!(
                "The picked changes are in the client's change list, but {}.",
                why.message
            )
        }));
    }
    let checks = verify(state, table_id, &plan);
    let (record, record_problem) = match keep_record(&work, &plan, &Outcome::Saved, &checks, &notes)
    {
        Ok(path) => (Some(path), None),
        Err(e) => (None, Some(e.message)),
    };
    Ok(Applied {
        state: with_doc(state, table_id, |doc| Ok(doc_state(doc))).ok(),
        plan,
        staged,
        file,
        database,
        checks,
        notes,
        record,
        record_problem,
    })
}

/// Every destination of `plan` read again, after its save: one [`Check`] each. Reading only; a destination that
/// cannot be read is a check that did not pass, never one left out.
pub(crate) fn verify(state: &AppState, table_id: u64, plan: &ReviewPlan) -> Vec<Check> {
    let check = |d: &Destination| {
        let read = match d {
            Destination::Client { .. } => client_again(state, table_id, plan),
            Destination::File { name, path, .. } => file_again(state, table_id, plan, name, path),
            Destination::Database { .. } => database_again(state, table_id, d),
        };
        let (how, wrong) = match read {
            Ok(read) => read,
            Err(e) => (
                format!("It could not be read again: {}", e.message),
                vec![e.message],
            ),
        };
        Check {
            destination: d.word().to_owned(),
            ok: wrong.is_empty(),
            how,
            wrong,
        }
    };
    plan.destinations.iter().map(check).collect()
}

fn of_change(c: &PlanChange) -> String {
    let row = c
        .name
        .as_deref()
        .or(c.row.as_deref())
        .unwrap_or("the table");
    format!("{} of {row}", c.field)
}

/// How much of a value a message shows.
const SHOWN: usize = 80;

fn short(text: &str) -> String {
    match text.char_indices().nth(SHOWN) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// The client's file read again from its change list: it must hold each of the plan's values at its place, and be
/// the table exactly as the table says it is saved.
fn client_again(
    state: &AppState,
    table_id: u64,
    plan: &ReviewPlan,
) -> CommandResult<(String, Vec<String>)> {
    let (client, page, rows_moved) = with_doc(state, table_id, |doc| {
        let moved = doc.session.rows_changed()?;
        Ok((client_table(state, doc), doc.session.code_page, moved))
    })?;
    let (id, entry) = client.ok_or_else(|| refuse("the table is no client's table any more"))?;
    // A place is a row's number: with rows added or removed in the table since, the file's rows are not the table's.
    if rows_moved {
        return Err(refuse(
            "rows were added or removed in the table since the save, so the places of its values in the file are not \
             the table's any more",
        ));
    }
    let (read, _) = route::read_again(state, id, entry, page)?;
    let values = plan
        .changes
        .iter()
        .filter(|c| c.client && matches!(c.kind, ChangeKind::Cell | ChangeKind::Added));
    let mut wrong: Vec<String> = values
        .filter_map(|c| {
            // A later save can have moved the rows: the row at the place must still be the plan's row.
            let row = read.row_id_at(&c.path);
            if c.row.is_some() && row != c.row {
                let there = row.unwrap_or_else(|| "no row".to_owned());
                return Some(format!(
                    "{}: the row at its place in the file is {there} now, so it was not compared.",
                    of_change(c)
                ));
            }
            // A row added is there when the row at its place is that row; its values are the whole-file check's.
            if c.kind == ChangeKind::Added {
                return None;
            }
            let held = read.full_text(&c.path);
            (held != c.now).then(|| {
                format!(
                    "{}: the file holds {}, not {}.",
                    of_change(c),
                    short(&held),
                    short(&c.now)
                )
            })
        })
        .collect();
    if !with_doc(state, table_id, |doc| Ok(doc.session.saved_is(&read)?))? {
        wrong.push("The file in the change list is not the table as it was saved.".to_owned());
    }
    let how = "The client's file was read again from the change list: each saved value at its place, and the whole \
               file against the table as saved."
        .to_owned();
    Ok((how, wrong))
}

/// The server's file read again from the disk: each change must be in it.
fn file_again(
    state: &AppState,
    table_id: u64,
    plan: &ReviewPlan,
    name: &str,
    planned: &str,
) -> CommandResult<(String, Vec<String>)> {
    let mine: Vec<&PlanChange> = plan.changes.iter().filter(|c| c.file).collect();
    let paths: Vec<Vec<Step>> = mine.iter().map(|c| c.path.clone()).collect();
    let (at, now) = pairs_review::server_now(state, table_id, &paths)?;
    // The folder linked to the client is another one now: its file is not the one the plan wrote.
    if at != planned {
        return Err(refuse(format!(
            "the server folder linked now holds {at}, and the plan wrote {planned}"
        )));
    }
    let of_one = |(c, (row, held)): (&&PlanChange, &(Option<String>, String))| {
        // A value is at a row's place: with the rows moved in the file, the row there must still be the plan's.
        if c.row.is_some() && *row != c.row {
            let there = row.as_deref().unwrap_or("no row");
            return Some(format!(
                "{}: the row at its place in the file is {there} now, so it was not compared.",
                of_change(c)
            ));
        }
        (c.now != *held).then(|| {
            format!(
                "{}: the file holds {}, not {}.",
                of_change(c),
                short(held),
                short(&c.now)
            )
        })
    };
    Ok((
        format!("The server's {name} was read again from the disk ({at})."),
        mine.iter().zip(&now).filter_map(of_one).collect(),
    ))
}

/// Whether `held`, read back, is the `typed` value: the same number where both are whole numbers (7 and 07), the same
/// text otherwise. Never by a rounding that could take two values for one.
fn says_the_same(whole_number: bool, typed: &str, held: &str) -> bool {
    let number = |t: &str| t.trim().parse::<i64>().ok();
    match (whole_number, number(typed), number(held)) {
        (true, Some(a), Some(b)) => a == b,
        _ => typed == held,
    }
}

/// A monster's values read again: each one sent must be what its row, or its drop place, holds.
fn extra_again(
    state: &AppState,
    id: u64,
    index: usize,
    one: &MobEdits,
) -> CommandResult<Vec<String>> {
    let read = edit::monster(state, id, index, one.mob)?;
    let mob = one.mob;
    let place_holds = |place: u8, grade: &str, rate: &str| {
        let found = read.drops.iter().find(|d| d.place == place);
        match found.map(|d| (d.grade.as_deref(), d.rate.as_deref())) {
            Some((Some(g), Some(r)))
                if says_the_same(true, grade, g) && says_the_same(true, rate, r) =>
            {
                None
            }
            Some((g, r)) => Some(format!(
                "Monster {mob}, drop place {place}: the database holds grade {} and rate {}, not {grade} and {rate}.",
                g.unwrap_or("NULL"),
                r.unwrap_or("NULL")
            )),
            None => Some(format!(
                "Monster {mob}, drop place {place}: the database has no row for it."
            )),
        }
    };
    let of_edit = |e: &Edit| match e {
        Edit::Value { column, value } => {
            let at = (read.columns.iter()).position(|c| c.name.eq_ignore_ascii_case(column));
            let Some(at) = at else {
                return Some(format!(
                    "Monster {mob}: the database has no column {column}."
                ));
            };
            let whole = read.columns[at].is_int();
            match read.values.get(at).and_then(|v| v.as_deref()) {
                Some(held) if says_the_same(whole, value, held) => None,
                Some(held) => Some(format!(
                    "Monster {mob}, {column}: the database holds {}, not {}.",
                    short(held),
                    short(value)
                )),
                None => Some(format!(
                    "Monster {mob}, {column}: the database holds NULL, not {}.",
                    short(value)
                )),
            }
        }
        Edit::Drop { place, grade, rate } => place_holds(*place, grade, rate),
        Edit::Clear { place } => place_holds(*place, "0", "0"),
    };
    Ok(one.edits.iter().filter_map(of_edit).collect())
}

/// The database read again, on the connection the save used, for what the plan says was sent and nothing a later ask
/// names: each value must be what its row holds, each row added must be there (its values are not compared), each
/// monster's value must be in its row. Nothing is taken as held without being read.
fn database_again(
    state: &AppState,
    table_id: u64,
    destination: &Destination,
) -> CommandResult<(String, Vec<String>)> {
    let Destination::Database {
        index,
        server,
        database,
        user,
        picks,
        extra,
        adds,
        ..
    } = destination
    else {
        return Err(refuse("the plan names no database"));
    };
    if picks.is_empty() && extra.is_empty() && adds.is_empty() {
        return Err(refuse("the plan says nothing of what was sent"));
    }
    let (id, _) = with_doc(state, table_id, |doc| Ok(client_table(state, doc)))?
        .ok_or_else(|| refuse("the table is no client's table any more"))?;
    // The client's list of connections can have changed since: the one at this place must still be the plan's.
    let (now, _) = super::opened(state, id, *index)?;
    if server_of(&now) != *server || now.database != *database || now.user != *user {
        return Err(refuse(format!(
            "the connection there now is to {} on {}, and the plan wrote {database} on {server}",
            now.database,
            server_of(&now)
        )));
    }
    let mut wrong = Vec::new();
    if !picks.is_empty() || !adds.is_empty() {
        let added: Vec<&str> = adds.iter().map(|a| a.key.as_str()).collect();
        let held = sync::held(state, table_id, *index, picks, &added)?;
        wrong.extend(held.into_iter().flatten().map(|why| format!("{why}.")));
    }
    for one in extra {
        wrong.extend(extra_again(state, id, *index, one)?);
    }
    Ok((
        format!(
            "{database} was read again on the connection the save used: each value sent, and that each row added is \
             there. A new connection would need the password again."
        ),
        wrong,
    ))
}

/// How a save ended, as its record says it.
#[derive(Serialize)]
#[serde(tag = "kind", content = "why", rename_all = "camelCase")]
enum Outcome {
    Saved,
    /// The database did not answer the commit: it is not known whether it took the save.
    Unknown(String),
}

/// What is kept of a save: the plan and what reading each destination again found. In the client's place, never in
/// a game's or a server's folder; it leaves the PC with nothing.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Record<'a> {
    studio: String,
    at_ms: u64,
    outcome: &'a Outcome,
    plan: &'a ReviewPlan,
    checks: &'a [Check],
    notes: &'a [String],
}

fn keep_record(
    work: &std::path::Path,
    plan: &ReviewPlan,
    outcome: &Outcome,
    checks: &[Check],
    notes: &[String],
) -> CommandResult<PathBuf> {
    let at_ms = crate::project::now_ms();
    let record = Record {
        studio: crate::edition::build().words(),
        at_ms,
        outcome,
        plan,
        checks,
        notes,
    };
    let folder = work.join(RECORDS);
    std::fs::create_dir_all(&folder)
        .map_err(|e| CommandError::new("io", format!("{}: {e}", folder.display())))?;
    let name: String = plan.id.chars().take(ID_SHOWN).collect();
    let path = folder.join(format!("{at_ms}-{name}.json"));
    write_atomically(&path, &serde_json::to_vec_pretty(&record)?)?;
    Ok(path)
}
