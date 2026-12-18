//! Rows added to and taken out of a `.wld`'s portals and NPCs. The server finds a portal or an NPC by its row, so a
//! new row goes after the last and only the last is taken out: no other row moves. The writers re-read every edit with
//! the client's reader, hold the NPC count to the reader's limit, and change nothing when they refuse.

use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::{self as ww, Form, PortalOwn, rows_npc};
use studio_formats::world::codec::Vec3;
use studio_formats::world::scene::Portal;

use super::bad;
use crate::error::CommandResult;
use crate::legacy::changes::refuse;

/// An NPC row's type, id, position and facing angle: the bytes before its patrol count.
const NPC_FIXED: usize = 24;

/// The only lists that take new rows here.
fn only_rows(label: &str) -> crate::error::CommandError {
    refuse(format!(
        "{label} takes no new rows or removed rows here: only Portals and NPCs do"
    ))
}

/// A new row after the last of `list`, with row `like`'s values, else zeros.
pub(super) fn append(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    like: Option<usize>,
) -> CommandResult<()> {
    let map = ww::map(Form::World { episode8 }, bytes).map_err(bad)?;
    let rows = map.list(list).map_err(bad)?;
    let at = match like {
        Some(k) => Some(
            *(rows.rows.get(k)).ok_or_else(|| refuse(format!("{} has no row {k}", rows.label)))?,
        ),
        None => None,
    };
    match list {
        "portals" => {
            let (portal, own) = match like {
                Some(k) => {
                    let read = read_wld(bytes, episode8).map_err(bad)?;
                    let portal = *read
                        .portals
                        .get(k)
                        .ok_or_else(|| refuse(format!("Portals has no row {k}")))?;
                    let own = (ww::portals_own(bytes, episode8))
                        .and_then(|o| o.get(k).map(|o| o.0))
                        .unwrap_or_default();
                    (portal, own)
                }
                None => (empty_portal(), PortalOwn::default()),
            };
            ww::append_portal(episode8, bytes, &portal, own).map_err(bad)?;
        }
        "npcs" => {
            let mut row = at.map_or_else(
                || vec![0u8; NPC_FIXED],
                |at| bytes[at..at + NPC_FIXED].to_vec(),
            );
            // No patrol points: the server map holds them.
            row.extend(0u32.to_le_bytes());
            rows_npc::append_npc_row(episode8, bytes, &row).map_err(bad)?;
        }
        _ => return Err(only_rows(rows.label)),
    }
    Ok(())
}

/// Row `row` of `list` taken out: a placement anywhere; a portal, NPC or object only when it is the last.
pub(super) fn remove(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    row: usize,
) -> CommandResult<()> {
    let map = ww::map(Form::World { episode8 }, bytes).map_err(bad)?;
    let rows = map.list(list).map_err(bad)?;
    let placement = list.starts_with("place") && rows.files;
    if placement {
        return ww::remove_place(episode8, bytes, list, row).map_err(bad);
    }
    if !matches!(list, "portals" | "npcs" | "objects") {
        return Err(only_rows(rows.label));
    }
    let count = rows.rows.len();
    if row + 1 != count {
        return Err(refuse(format!(
            "Only the last row of {} is taken out, so no other row moves: row {row} is not the last of its {count}",
            rows.label
        )));
    }
    match list {
        "portals" => drop(ww::remove_last_portal(episode8, bytes).map_err(bad)?),
        // Ladders pair with the server's rows by order: only the last goes, as with portals.
        "objects" => ww::remove_place(episode8, bytes, list, row).map_err(bad)?,
        _ => drop(rows_npc::remove_last_npc(episode8, bytes).map_err(bad)?),
    };
    Ok(())
}

/// A portal of no size at 0, to map 0: its values are typed after.
fn empty_portal() -> Portal {
    let zero = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    Portal {
        minimum: zero,
        maximum: zero,
        radius: 0.0,
        destination_map: 0,
        faction: 0,
        destination: zero,
    }
}
