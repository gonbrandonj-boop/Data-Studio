//! Rows added to and taken out of a `.wld`'s portals and NPCs. The server finds a portal or an NPC by its row, so a
//! new row goes after the last and only the last is taken out: no other row moves. An NPC alone leaves the middle of
//! its list, and only with the server map's NPC that goes in the same step (`ServerNpc`). The writers re-read every edit with
//! the client's reader, hold the NPC count to the reader's limit, and change nothing when they refuse.

use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::{self as ww, Form, PortalOwn, rows_npc};
use studio_formats::tables::text::{CodePage, parse_codepage};
use studio_formats::world::codec::Vec3;
use studio_formats::world::scene::Portal;

use super::{ServerNpc, bad};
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

/// Row `row` of `list` taken out: a placement, an effect, a sound zone or a named box anywhere (the save re-points the
/// label files, `map_edit_labels.rs`); a portal, NPC or object only when it is the last (an object: the last the client
/// shows, only passed-over rows after it). `with`: the server map's NPC that goes in the same step; an NPC then goes
/// from anywhere in its list, when it is of that type and id.
pub(super) fn remove(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    row: usize,
    with: Option<&ServerNpc>,
) -> CommandResult<()> {
    let map = ww::map(Form::World { episode8 }, bytes).map_err(bad)?;
    let rows = map.list(list).map_err(bad)?;
    if let Some(with) = with {
        if list != "npcs" {
            return Err(refuse(format!(
                "Only an NPC is taken out with a row of the server's map: row {row} of {} is not one. Nothing was changed.",
                rows.label
            )));
        }
        let at = *(rows.rows.get(row)).ok_or_else(|| {
            refuse(format!(
                "{} has no row {row}: it holds {}. Nothing was changed.",
                rows.label,
                rows.rows.len()
            ))
        })?;
        let word = |at: usize| {
            (bytes.get(at..at + 4))
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .map(u32::from_le_bytes)
        };
        // The row's type and id, its first eight bytes (`rows_npc.rs`).
        let (kind, id) = (word(at), word(at + 4));
        if (kind, id) != (Some(with.kind), Some(with.id)) {
            return Err(refuse(format!(
                "NPC {row} of the client's map is of type {}, id {}, and the server's NPC it was to go with of type {}, id {}: they are not one NPC. Nothing was changed.",
                kind.unwrap_or_default(),
                id.unwrap_or_default(),
                with.kind,
                with.id
            )));
        }
        drop(rows_npc::remove_npc_at(episode8, bytes, row).map_err(bad)?);
        return Ok(());
    }
    let placement = list.starts_with("place") && rows.files;
    if placement {
        return ww::remove_place(episode8, bytes, list, row).map_err(bad);
    }
    if ww::BOX_LISTS.contains(&list) {
        return ww::remove_box(episode8, bytes, list, row).map_err(bad);
    }
    // The game keeps no effect by its row (`remove_effect`).
    if list == "effects" {
        return ww::remove_effect(episode8, bytes, row).map_err(bad);
    }
    if !matches!(list, "portals" | "npcs" | "objects") {
        return Err(only_rows(rows.label));
    }
    let count = rows.rows.len();
    // An object followed only by rows the client passes over is the last it shows: taking it out moves no shown row.
    let shown_last = list == "objects"
        && row < count
        && (rows.rows[row + 1..].iter()).all(|&at| passed_over(&map, bytes, at));
    if row + 1 != count && !shown_last {
        return Err(refuse(format!(
            "Only the last row of {} is taken out, so no other row moves: row {row} is not the last of its {count}{}",
            rows.label,
            if list == "npcs" {
                ". An NPC that is not the last is taken out with its row of the server's map, on the server map's page"
            } else {
                ""
            }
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

/// Whether the object row at `at` names a model outside its list, so the client passes it over (world.rs `objects`).
fn passed_over(map: &ww::Map, bytes: &[u8], at: usize) -> bool {
    let models = map.name_list("objects").map_or(0, |n| n.slots.len());
    (bytes.get(at..at + 4))
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .map(i32::from_le_bytes)
        .is_some_and(|m| usize::try_from(m).map_or(true, |m| m >= models))
}

/// A sound zone (`names`: its sounds) or a named box (`names`: its one name, of type `kind`, else 0) after the last of
/// `list`, over `minimum` to `maximum`; each name in the client's code page.
#[allow(clippy::too_many_arguments)]
pub(super) fn add_box(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    minimum: [f32; 3],
    maximum: [f32; 3],
    names: &[String],
    kind: Option<u32>,
    page: CodePage,
) -> CommandResult<()> {
    let names = (names.iter())
        .map(|n| parse_codepage(n, page).map_err(bad))
        .collect::<CommandResult<Vec<Vec<u8>>>>()?;
    match (list, names.as_slice()) {
        ("soundZones", _) => {
            let sounds: Vec<&[u8]> = names.iter().map(Vec::as_slice).collect();
            ww::add_sound_zone(episode8, bytes, minimum, maximum, &sounds).map_err(bad)?;
        }
        ("areas", [name]) => {
            ww::add_named_box(episode8, bytes, minimum, maximum, name, kind.unwrap_or(0))
                .map_err(bad)?;
        }
        ("areas", _) => return Err(refuse("A named box takes one name")),
        _ => {
            return Err(refuse(format!(
                "{list} takes no new box here: only sound zones and named boxes do"
            )));
        }
    }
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
