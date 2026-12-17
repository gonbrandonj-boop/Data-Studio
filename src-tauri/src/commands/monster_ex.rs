//! An old server's monsters (`monsterEx.SData`) as commands, each off the window's thread
//! ([`crate::legacy::monster_ex`]).

use std::path::PathBuf;

use studio_formats::sdata::monster_ex::script::Form;
use tauri::AppHandle;

use crate::commands::tables::TableState;
use crate::error::CommandResult;
use crate::legacy::monster_ex::{
    self, Compared, FromServer, Into, Made, Pick, Script, To, Unfit, With,
};
use crate::legacy::setup::MonsterSource;
use crate::state::on_state;

/// What the server's script would do, or with `to` the script written there; nothing is sent to a database. `database`: a
/// connected one, only read, to say what a script of everything would make smaller there.
#[tauri::command]
pub async fn monster_ex_script(
    app: AppHandle,
    table_id: u64,
    form: Form,
    earlier: Option<PathBuf>,
    to: Option<PathBuf>,
    database: Option<With>,
) -> CommandResult<Script> {
    on_state(&app, move |state| {
        let mut notes = monster_ex::lowered(state, table_id, form, database)?;
        let mut script =
            monster_ex::script(state, table_id, form, earlier.as_deref(), to.as_deref())?;
        // First: the window shows no more than five.
        notes.append(&mut script.notes);
        script.notes = notes;
        Ok(script)
    })
    .await
}

/// The table beside the client's monster list or a connected database, which is only read.
#[tauri::command]
pub async fn monster_ex_compare(
    app: AppHandle,
    table_id: u64,
    with: With,
) -> CommandResult<Compared> {
    on_state(&app, move |state| {
        monster_ex::compared(state, table_id, with)
    })
    .await
}

/// The ticked values into one of the two open tables, one Undo step; nothing is saved.
#[tauri::command]
pub async fn monster_ex_take(
    app: AppHandle,
    table_id: u64,
    with: With,
    into: Into,
    picks: Vec<Pick>,
) -> CommandResult<TableState> {
    on_state(&app, move |state| {
        monster_ex::take(state, table_id, with, into, &picks)
    })
    .await
}

/// A new monsterEx.SData from the database beside an old client's monster list. `agreed`: the numbers it has no room for, as
/// the window showed them.
#[tauri::command]
pub async fn monster_ex_make(
    app: AppHandle,
    table_id: u64,
    index: usize,
    to: To,
    agreed: Option<Vec<Unfit>>,
) -> CommandResult<Made> {
    on_state(&app, move |state| {
        monster_ex::make(state, table_id, index, &to, agreed.as_deref())
    })
    .await
}

/// Monster `row` of an old client's list with the values its own file lacks, from the source `from`, or the one the client
/// keeps, or the first there is; read only. `keep`: `from` was chosen just now, and the client keeps it.
#[tauri::command]
pub async fn monster_ex_from_server(
    app: AppHandle,
    table_id: u64,
    row: usize,
    from: Option<MonsterSource>,
    keep: bool,
) -> CommandResult<FromServer> {
    on_state(&app, move |state| {
        monster_ex::from_server(state, table_id, row, from, keep)
    })
    .await
}
