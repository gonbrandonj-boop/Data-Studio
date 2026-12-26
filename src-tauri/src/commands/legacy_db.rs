//! A client's database connections as commands: Connect runs as a job with progress and Cancel
//! ([`crate::legacy::db::connect`]); Disconnect closes them. The password arrives once, is zeroed when the attempt
//! ends, and is never sent back. Writing, browse, a client table beside its database table ("Use this value",
//! a confirmed save) and `.sql` scripts ([`crate::legacy::db::sync`]), each off the window's thread. A monster's
//! values and drops ([`crate::legacy::db::edit`]), and grades ([`crate::legacy::db::grades`]). A skill level's damage
//! and heal ([`crate::legacy::db::skill`]). The whole database as files ([`crate::legacy::db::dump`]).

use serde::Serialize;
use studio_formats::server_link::Held;
use studio_formats::tables::Step;
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use std::path::PathBuf;

use crate::commands::tables::TableState;
use crate::error::CommandResult;
use crate::jobs::{JobFinished, JobProgress};
use crate::legacy::db;
use crate::legacy::db::browse::{self, DbPage};
use crate::legacy::db::dump::{self, Against, Changes, Dumped, Info, Request};
use crate::legacy::db::edit::{self, Edit, Monster};
use crate::legacy::db::grades::{self, Droppers, Grades};
use crate::legacy::db::marks::{self, Marks};
use crate::legacy::db::review;
use crate::legacy::db::rows::{More, RowAdd};
use crate::legacy::db::save::{self, Saved};
use crate::legacy::db::skill::{self, Change, Skill};
use crate::legacy::db::sync::{self, Beside, Compared, Pick, Plan};
use crate::legacy::setup::{Connection, Engine, SetupView};
use crate::state::AppState;
use crate::state::on_state;

/// A connection that started: its job, whose last words say what it found.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Connecting {
    pub job_id: u64,
}

/// Connects the client open as `id` to `connection`, read only; `password` for a SQL user or PostgreSQL, none for
/// Windows sign-in; `security` for this Connect only, as the user ticked it after a refusal, never kept. What is
/// wrong with the connection is said before the job starts.
#[tauri::command]
pub async fn legacy_db_connect(
    app: AppHandle,
    id: u64,
    connection: Connection,
    password: Option<String>,
    security: Option<db::Security>,
) -> CommandResult<Connecting> {
    let security = security.unwrap_or_default();
    let password = password.map(Zeroizing::new);
    db::checked(&connection, password.as_ref().map(|p| p.as_str()))?;
    let (job_id, cancel) = app.state::<AppState>().register_job();
    let label = db::label(&connection, password.as_ref().map(|p| p.as_str()));
    tauri::async_runtime::spawn_blocking(move || {
        let tell = |done| {
            let progress = JobProgress {
                job_id,
                label: label.clone(),
                done,
                total: db::STEPS,
            };
            let _ = app.emit("job-progress", progress);
        };
        let ended = db::connect(
            &app.state::<AppState>(),
            id,
            connection,
            password,
            db::engine,
            security,
            &cancel,
            tell,
            // From here no Cancel is taken: one that came first closes what the attempt kept.
            || app.state::<AppState>().finish_job(job_id),
        );
        let (ok, cancelled, message) = match ended {
            Ok(Some(message)) => (true, false, message),
            Ok(None) => (true, true, "Cancelled: nothing was kept".to_owned()),
            Err(e) => (false, false, e.message),
        };
        let finished = JobFinished {
            job_id,
            label,
            ok,
            cancelled,
            message,
            extracted: None,
            exit_code: None,
            log_path: None,
        };
        let _ = app.emit("job-finished", finished);
    });
    Ok(Connecting { job_id })
}

/// Disconnect: closes every open connection of the client open as `id`; they stay in its setup, Offline.
#[tauri::command]
pub async fn legacy_db_disconnect(app: AppHandle, id: u64) -> CommandResult<SetupView> {
    on_state(&app, move |state| db::disconnect(state, id)).await
}

/// Writing on or off for the open connection `index` of the client open as `id`: never kept, so each Connect starts
/// read only.
#[tauri::command]
pub async fn legacy_db_writing(
    app: AppHandle,
    id: u64,
    index: usize,
    on: bool,
) -> CommandResult<SetupView> {
    // It reads the setup, so off the window's thread.
    on_state(&app, move |state| db::set_writing(state, id, index, on)).await
}

/// The old server's tables of the open connection `index`, as its catalog spells them.
#[tauri::command]
pub async fn legacy_db_tables(app: AppHandle, id: u64, index: usize) -> CommandResult<Vec<String>> {
    on_state(&app, move |state| {
        let (_, session) = db::opened(state, id, index)?;
        let tables = db::lock(&session).tables.clone();
        Ok(tables)
    })
    .await
}

/// A page of `table`, read only: `limit` rows from `offset`; with `column` and `value`, the rows whose `column` reads as
/// `value` (a monster's drops, a grade's items).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_db_browse(
    app: AppHandle,
    id: u64,
    index: usize,
    table: String,
    column: Option<String>,
    value: Option<String>,
    offset: u64,
    limit: u64,
) -> CommandResult<DbPage> {
    on_state(&app, move |state| {
        let (_, session) = db::opened(state, id, index)?;
        let filter = column.as_deref().zip(value.as_deref());
        browse::page(&mut db::lock(&session), &table, filter, offset, limit)
    })
    .await
}

/// The client table `table_id` beside its table in connection `index`'s database.
#[tauri::command]
pub async fn legacy_db_compare(
    app: AppHandle,
    table_id: u64,
    index: usize,
    keep: Option<Vec<String>>,
) -> CommandResult<Compared> {
    on_state(&app, move |state| {
        sync::compared_keeping(state, table_id, index, &keep.unwrap_or_default())
    })
    .await
}

/// Rows `rows` of the client table `table_id` beside their rows in connection `index`'s database.
#[tauri::command]
pub async fn legacy_db_beside(
    app: AppHandle,
    table_id: u64,
    index: usize,
    rows: Vec<usize>,
) -> CommandResult<Beside> {
    on_state(&app, move |state| {
        sync::beside(state, table_id, index, &rows)
    })
    .await
}

/// Marks the client table `table_id` beside connection `index`'s database, or takes its marks away (`None`).
#[tauri::command]
pub async fn legacy_db_marks(
    app: AppHandle,
    table_id: u64,
    index: Option<usize>,
    stamp: u64,
) -> CommandResult<Option<Marks>> {
    on_state(&app, move |state| {
        marks::read(state, table_id, index, stamp)
    })
    .await
}

/// What the database, as last read for the marks, has for row `row` of `list` in the client table, or for each row.
#[tauri::command]
pub async fn legacy_db_values(
    app: AppHandle,
    table_id: u64,
    list: Vec<Step>,
    row: Option<usize>,
) -> CommandResult<Vec<Vec<Held>>> {
    on_state(&app, move |state| {
        marks::values(state, table_id, &list, row)
    })
    .await
}

/// "Use this value": the database's values of `picks` into the client table, one Undo step; nothing is saved.
#[tauri::command]
pub async fn legacy_db_import(
    app: AppHandle,
    table_id: u64,
    index: usize,
    picks: Vec<Pick>,
) -> CommandResult<TableState> {
    on_state(&app, move |state| {
        sync::import(state, table_id, index, &picks)
    })
    .await
}

/// What a save of `picks` would send, every statement, and its script in `dialect`; nothing is sent.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_db_plan(
    app: AppHandle,
    table_id: u64,
    index: usize,
    picks: Vec<Pick>,
    dialect: Option<Engine>,
    new_bag: Option<i64>,
    extra: Option<Vec<edit::MobEdits>>,
    adds: Option<Vec<RowAdd>>,
) -> CommandResult<Plan> {
    on_state(&app, move |state| {
        let (mobs, adds) = (extra.unwrap_or_default(), adds.unwrap_or_default());
        let more = More {
            mobs: &mobs,
            adds: &adds,
        };
        sync::plan_review(state, table_id, index, &picks, dialect, new_bag, more)
    })
    .await
}

/// The save the user confirmed: the plan `token` names, with Writing on, as one transaction read back.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_db_save(
    app: AppHandle,
    table_id: u64,
    index: usize,
    picks: Vec<Pick>,
    token: String,
    new_bag: Option<i64>,
    client: Option<save::ClientSide>,
    extra: Option<Vec<edit::MobEdits>>,
    adds: Option<Vec<RowAdd>>,
) -> CommandResult<Saved> {
    on_state(&app, move |state| {
        let (client, mobs) = (client.unwrap_or_default(), extra.unwrap_or_default());
        let adds = adds.unwrap_or_default();
        let more = More {
            mobs: &mobs,
            adds: &adds,
        };
        save::save_review(
            state, table_id, index, &picks, &token, new_bag, &client, more,
        )
    })
    .await
}

/// The plan of a review's save of the client table `table_id`: what `asked` would write, where, on what. Nothing is
/// written.
#[tauri::command]
pub async fn legacy_review_plan(
    app: AppHandle,
    table_id: u64,
    asked: review::Asked,
) -> CommandResult<review::ReviewPlan> {
    on_state(&app, move |state| review::build(state, table_id, &asked)).await
}

/// The save of the plan `id`, read again at every place it wrote to. Refused, with nothing sent, when the plan of
/// `asked` is another one by now.
#[tauri::command]
pub async fn legacy_review_apply(
    app: AppHandle,
    table_id: u64,
    asked: review::Asked,
    id: String,
) -> CommandResult<review::Applied> {
    on_state(&app, move |state| {
        review::apply(state, table_id, &asked, &id)
    })
    .await
}

/// Every place of `plan` read again: what a save wrote there is still there, or which value is not.
#[tauri::command]
pub async fn legacy_review_verify(
    app: AppHandle,
    table_id: u64,
    plan: review::ReviewPlan,
) -> CommandResult<Vec<review::Check>> {
    on_state(&app, move |state| {
        Ok(review::verify(state, table_id, &plan))
    })
    .await
}

/// Keeps the values typed for the server of the client `archive_id` and not sent yet, as the window lists them, on
/// the disk; none: none waits any more. Nothing is sent anywhere.
#[tauri::command]
pub async fn legacy_server_typed_keep(
    app: AppHandle,
    archive_id: u64,
    kept: Option<String>,
) -> CommandResult<()> {
    on_state(&app, move |state| {
        crate::legacy::db::typed_kept::keep(state, archive_id, kept.as_deref())
    })
    .await
}

/// What a studio that stopped left of them for the client `archive_id`; none: nothing.
#[tauri::command]
pub async fn legacy_server_typed_found(
    app: AppHandle,
    archive_id: u64,
) -> CommandResult<Option<String>> {
    on_state(&app, move |state| {
        crate::legacy::db::typed_kept::found(state, archive_id)
    })
    .await
}

/// A save's script, as [`legacy_db_plan`] makes it in `dialect`, written to `path`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn legacy_db_plan_script(
    app: AppHandle,
    table_id: u64,
    index: usize,
    picks: Vec<Pick>,
    dialect: Engine,
    path: PathBuf,
    extra: Option<Vec<edit::MobEdits>>,
    adds: Option<Vec<RowAdd>>,
) -> CommandResult<()> {
    on_state(&app, move |state| {
        let (mobs, adds) = (extra.unwrap_or_default(), adds.unwrap_or_default());
        let more = More {
            mobs: &mobs,
            adds: &adds,
        };
        sync::write_plan(state, table_id, index, &picks, dialect, &path, more)
    })
    .await
}

/// Every row of `table` as a `.sql` script in `dialect`, written to `path`: the rows it holds.
#[tauri::command]
pub async fn legacy_db_export(
    app: AppHandle,
    id: u64,
    index: usize,
    table: String,
    dialect: Engine,
    path: PathBuf,
) -> CommandResult<usize> {
    on_state(&app, move |state| {
        db::script::export(state, id, index, &table, dialect, &path)
    })
    .await
}

/// The tables of the whole database of connection `index`, and whether it is a file the studio saved, which keeps its
/// rows as first saved.
#[tauri::command]
pub async fn legacy_db_dump_info(app: AppHandle, id: u64, index: usize) -> CommandResult<Info> {
    on_state(&app, move |state| dump::info(state, id, index)).await
}

/// How the database of connection `index` differs from `against`, table by table; nothing is written.
#[tauri::command]
pub async fn legacy_db_dump_changes(
    app: AppHandle,
    id: u64,
    index: usize,
    against: Against,
) -> CommandResult<Changes> {
    on_state(&app, move |state| {
        dump::differences(state, id, index, against)
    })
    .await
}

/// The whole database of connection `index`, or only what changed, as `request` says: to the file `path`, or a file a
/// table into a new folder in `path`. The databases are only read.
#[tauri::command]
pub async fn legacy_db_dump(
    app: AppHandle,
    id: u64,
    index: usize,
    request: Request,
    path: PathBuf,
) -> CommandResult<Dumped> {
    on_state(&app, move |state| {
        dump::dump(state, id, index, request, &path)
    })
    .await
}

/// Ends the save or comparison that runs on connection `index`: it stops at its next page and leaves no file.
#[tauri::command]
pub async fn legacy_db_dump_stop(app: AppHandle, id: u64, index: usize) -> CommandResult<()> {
    on_state(&app, move |state| db::stop(state, id, index)).await
}

/// Monster `mob` of connection `index`: its row of Mobs and its drop places, read only.
#[tauri::command]
pub async fn legacy_db_monster(
    app: AppHandle,
    id: u64,
    index: usize,
    mob: i64,
) -> CommandResult<Monster> {
    on_state(&app, move |state| edit::monster(state, id, index, mob)).await
}

/// The MobID monster `row` of the open client's list `table_id` has in the database of connection `index`; refused when
/// the list cannot be matched with it.
#[tauri::command]
pub async fn legacy_db_mob_of(
    app: AppHandle,
    table_id: u64,
    index: usize,
    row: usize,
) -> CommandResult<usize> {
    on_state(&app, move |state| {
        crate::legacy::monster_ex::number_in(state, table_id, index, row)
    })
    .await
}

/// What a save of `edits` to monster `mob` would send, every statement, and its script in `dialect`; nothing is sent.
#[tauri::command]
pub async fn legacy_db_monster_plan(
    app: AppHandle,
    id: u64,
    index: usize,
    mob: i64,
    edits: Vec<Edit>,
    dialect: Option<Engine>,
) -> CommandResult<Plan> {
    on_state(&app, move |state| {
        edit::plan(state, id, index, mob, &edits, dialect)
    })
    .await
}

/// The monster's save the user confirmed: the plan `token` names, with Writing on, as one transaction read back.
#[tauri::command]
pub async fn legacy_db_monster_save(
    app: AppHandle,
    id: u64,
    index: usize,
    mob: i64,
    edits: Vec<Edit>,
    token: String,
) -> CommandResult<Saved> {
    on_state(&app, move |state| {
        edit::save(state, id, index, mob, &edits, &token)
    })
    .await
}

/// The damage and heal of skill `skill` at `level` in connection `index`, read only.
#[tauri::command]
pub async fn legacy_db_skill(
    app: AppHandle,
    id: u64,
    index: usize,
    skill: i64,
    level: i64,
) -> CommandResult<Skill> {
    on_state(&app, move |state| {
        skill::skill(state, id, index, skill, level)
    })
    .await
}

/// What a save of `changes` to that skill level would send, every statement; nothing is sent.
#[tauri::command]
pub async fn legacy_db_skill_plan(
    app: AppHandle,
    id: u64,
    index: usize,
    skill: i64,
    level: i64,
    changes: Vec<Change>,
) -> CommandResult<Plan> {
    on_state(&app, move |state| {
        skill::plan(state, id, index, (skill, level), &changes, None)
    })
    .await
}

/// The skill level's save the user confirmed, as a monster's.
#[tauri::command]
pub async fn legacy_db_skill_save(
    app: AppHandle,
    id: u64,
    index: usize,
    skill: i64,
    level: i64,
    changes: Vec<Change>,
    token: String,
) -> CommandResult<Saved> {
    on_state(&app, move |state| {
        skill::save(state, id, index, (skill, level), &changes, &token)
    })
    .await
}

/// The client item table's grades as bags, and the grades the drops of connection `index` name.
#[tauri::command]
pub async fn legacy_db_grades(
    app: AppHandle,
    table_id: u64,
    index: usize,
) -> CommandResult<Grades> {
    on_state(&app, move |state| grades::grades(state, table_id, index)).await
}

/// The monsters whose drop places name `grade` in the database of connection `index`, with their rates; read only.
#[tauri::command]
pub async fn legacy_db_droppers(
    app: AppHandle,
    table_id: u64,
    index: usize,
    grade: i64,
) -> CommandResult<Droppers> {
    on_state(&app, move |state| {
        grades::droppers(state, table_id, index, grade)
    })
    .await
}

/// Grade `grade` for `items`, each with the grade shown for it, one Undo step in the client's table; nothing is saved.
#[tauri::command]
pub async fn legacy_db_set_grade(
    app: AppHandle,
    table_id: u64,
    items: Vec<(String, i64)>,
    grade: String,
) -> CommandResult<TableState> {
    on_state(&app, move |state| {
        grades::set_grade(state, table_id, &items, &grade)
    })
    .await
}
