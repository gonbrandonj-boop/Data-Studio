//! A gesture on a server map's 3D page that changes several rows (a move of many, a paste, a delete): one undo step of
//! its table, or nothing.

use studio_formats::tables::labels::{LabelSource as _, Target};
use studio_formats::tables::session::RowsEdit;
use tauri::AppHandle;

use crate::commands::table_files::FileFormat;
use crate::commands::tables::{
    EditResult, Seen, seen_or_refused, shown_at, state_of, with_doc, with_edit,
};
use crate::error::CommandResult;

/// Makes `parts` in table `table_id` as one undo step. `value`: the row the last `Add` part got (0 without one).
#[tauri::command]
pub async fn table_edit_rows(
    app: AppHandle,
    table_id: u64,
    parts: Vec<RowsEdit>,
    seen: Option<u64>,
) -> CommandResult<EditResult> {
    crate::state::on_state(&app, move |state| {
        // The map editor's own command: without what was seen it is taken for a map only.
        seen_or_refused(state, table_id, seen.map(Seen::Revision).as_ref())?;
        with_edit(state, table_id, |doc| {
            shown_at(doc, seen)?;
            let added = doc.session.edit_rows(&parts)?;
            Ok(EditResult {
                state: state_of(&doc.session),
                value: added.last().copied().unwrap_or(0),
                note: None,
            })
        })
    })
    .await
}

/// Which of `keys` the game's own names of server map `table_id` know as a `target` (a monster's id, an NPC's
/// `type << 16 | id`), for a paste from another map. `None` when they cannot tell: not a server map, the names not
/// readable, or not named there at all (an old server's monsters come from its database).
#[tauri::command]
pub async fn table_keys_named(
    app: AppHandle,
    table_id: u64,
    target: Target,
    keys: Vec<u64>,
) -> CommandResult<Option<Vec<bool>>> {
    crate::state::on_state(&app, move |state| {
        let own = with_doc(state, table_id, |doc| {
            let file = doc.file.as_ref();
            let map = file.filter(|f| matches!(f.format, FileFormat::ServerMap));
            Ok(map.and_then(|f| f.names.clone()))
        })?;
        // Read outside the documents' lock: a table of the names may be open.
        let Some(names) = own.map(|own| own.read(state)) else {
            return Ok(None);
        };
        if !names.covers(target) || names.failed().is_some() {
            return Ok(None);
        }
        Ok(Some(
            keys.iter()
                .map(|&k| names.label(target, k).is_some())
                .collect(),
        ))
    })
    .await
}
