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
