//! What the 3D page shows of an open server map ([`crate::server_maps`]), which opens as a table file.

use tauri::AppHandle;
use tauri::ipc::Response;

use crate::error::CommandResult;
use crate::server_maps::view::{self, ServerMapView};
use crate::state::on_state;

/// An open map's rows and problems, for its 3D page.
#[tauri::command]
pub async fn server_map_view(app: AppHandle, table_id: u64) -> CommandResult<ServerMapView> {
    on_state(&app, move |state| view::view(state, table_id)).await
}

/// An open map's walls: bytes with a bit for each cell. They never change while it is open.
#[tauri::command]
pub async fn server_map_walls(app: AppHandle, table_id: u64) -> CommandResult<Response> {
    on_state(&app, move |state| {
        Ok(Response::new(view::walls(state, table_id)?))
    })
    .await
}

/// One stroke of the walls' brush on the open map `table_id`: the cells to make walls and the cells to open, each
/// `x + z * size`. Kept with the table until its Save ([`crate::server_maps::walls::paint`]).
#[tauri::command]
pub async fn server_map_paint(
    app: AppHandle,
    table_id: u64,
    wall: Vec<u32>,
    open: Vec<u32>,
) -> CommandResult<crate::commands::tables::TableState> {
    on_state(&app, move |state| {
        crate::server_maps::walls::paint(state, table_id, &wall, &open)
    })
    .await
}

/// The players' walls of the open map `table_id`, from its linked server's `PlayerWalls` folder; empty without one.
#[tauri::command]
pub async fn server_map_player_walls(app: AppHandle, table_id: u64) -> CommandResult<Response> {
    on_state(&app, move |state| {
        let walls = crate::server_maps::walls::player_walls(state, table_id)?;
        Ok(Response::new(walls.unwrap_or_default()))
    })
    .await
}

/// Whether one at `from` sees, chases or walks to `to` on the open map `table_id` (cells).
#[tauri::command]
pub async fn server_map_reach(
    app: AppHandle,
    table_id: u64,
    from: (i32, i32),
    to: (i32, i32),
) -> CommandResult<crate::server_maps::walls::Reach> {
    on_state(&app, move |state| {
        crate::server_maps::walls::reach(state, table_id, from, to)
    })
    .await
}

/// The pieces of open ground of the open map `table_id` that its main ground does not join.
#[tauri::command]
pub async fn server_map_pockets(
    app: AppHandle,
    table_id: u64,
) -> CommandResult<crate::server_maps::walls::Pockets> {
    on_state(&app, move |state| {
        crate::server_maps::walls::pockets(state, table_id)
    })
    .await
}

/// What other tables say of the open map `table_id`'s monsters and portals; `archive_id`: its old client.
#[tauri::command]
pub async fn server_map_values(
    app: AppHandle,
    table_id: u64,
    archive_id: Option<u64>,
) -> CommandResult<crate::server_maps::values::RowValues> {
    on_state(&app, move |state| {
        crate::server_maps::values::values(state, table_id, archive_id)
    })
    .await
}
