//! The values a map's rows take from other tables, drawn on its 3D page: each monster's level and HP from its old
//! client's monster table, and its exp, chase range, respawn time and drops from an open `monsterEx.SData` (the old
//! server's `Mobs` and `MobItems` as shStudio keeps them); each portal's levels and where it leads. Every value is read
//! from the table the studio has open or reads, never from a copy of its own.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use studio_formats::sdata::fields::{int_of, tables_of};
use studio_formats::sdata::monster_ex::{self as ex, PLACES};
use studio_formats::tables::TableDocument;
use studio_formats::tables::labels::Target;
use studio_formats::tables::server_map::map_of;
use studio_formats::world::svmap;

use crate::commands::legacy_models::entry_at;
use crate::commands::legacy_stage::table_at;
use crate::commands::table_files::FileFormat;
use crate::commands::tables::with_doc;
use crate::error::{CommandError, CommandResult};
use crate::legacy::map_names::naming;
use crate::state::AppState;

/// The respawn time in ms of a monster by its `AttackOk2` byte, as the server reads it (16 kinds; a byte above 15 is
/// the first).
const RESPAWN_MS: [u32; 16] = [
    5_000,
    30_000,
    60_000,
    180_000,
    300_000,
    600_000,
    900_000,
    1_800_000,
    3_600_000,
    14_400_000,
    43_200_000,
    86_400_000,
    259_200_000,
    7_200_000,
    0,
    604_800_000,
];
/// The schema of an open `monsterEx.SData`.
const EX: [u8; 4] = *b"MONX";

/// What the tables say of one monster; each value none when no table read gives it.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Monster {
    pub level: Option<i64>,
    pub hp: Option<i64>,
    pub exp: Option<i64>,
    /// In steps.
    pub chase: Option<i64>,
    pub respawn_ms: Option<u32>,
    /// Grade and rate of each drop place that has one.
    pub drops: Vec<(i64, i64)>,
}

/// A portal's row as stored and as the server reads it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortalValues {
    pub min_level: u16,
    /// As the server reads it: a stored 60 is 70.
    pub max_level: u16,
    pub stored_max: u16,
    pub map: u32,
    pub to: [f32; 3],
    pub faction: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowValues {
    /// By mob id: the monsters of the map's areas only.
    pub monsters: BTreeMap<i32, Monster>,
    pub portals: Vec<PortalValues>,
    /// Where the values came from, or why some are missing, in words.
    pub from: Vec<String>,
}

fn number(doc: &TableDocument, row: &studio_formats::fb::Table, column: &str) -> Option<i64> {
    int_of(&doc.schema, row, column).ok().map(|v| v as i64)
}

/// The level and HP of each monster in `wanted` from the client `archive_id`'s monster table, by row.
fn client_values(
    state: &AppState,
    archive_id: u64,
    wanted: &mut BTreeMap<i32, Monster>,
) -> Result<String, String> {
    let archive = state.archive(archive_id).map_err(|e| e.message)?;
    let (_, files) = naming(Target::Monster).ok_or("no monster table")?;
    let (path, entry) = files
        .iter()
        .find_map(|p| entry_at(&archive, p).map(|e| (*p, e)))
        .ok_or("the client has no monster table")?;
    let doc = table_at(state, &archive, archive_id, entry)?;
    let rows = tables_of(&doc.schema, &doc.root, "monsters").map_err(|e| e.to_string())?;
    for (&id, monster) in wanted.iter_mut() {
        let Some(row) = usize::try_from(id).ok().and_then(|i| rows.get(i)) else {
            continue;
        };
        monster.level = number(&doc, row, "level");
        monster.hp = number(&doc, row, "hp");
    }
    Ok(format!("Levels and HP from the client's {path}"))
}

/// The server's values of each monster in `wanted` from the first open `monsterEx.SData`; `None` without one.
fn server_values(state: &AppState, wanted: &mut BTreeMap<i32, Monster>) -> Option<String> {
    // Read under the lock: a copy of the whole table per read costs more than the few rows read.
    let tables = state.tables();
    let (title, doc) = tables
        .values()
        .find(|d| d.session.doc.schema_id == EX)
        .map(|d| (&d.title, &d.session.doc))?;
    let rows = tables_of(&doc.schema, &doc.root, ex::LIST).ok()?;
    for row in rows {
        let Some(monster) = number(doc, row, "mobid").and_then(|id| wanted.get_mut(&(id as i32)))
        else {
            continue;
        };
        let value = |column: &str| number(doc, row, column);
        monster.level = value("level").or(monster.level);
        monster.hp = value("hp").or(monster.hp);
        monster.exp = value("exp");
        monster.chase = value("chaserange");
        monster.respawn_ms = value("attackok2")
            .map(|b| RESPAWN_MS[usize::try_from(b).ok().filter(|&b| b < 16).unwrap_or(0)]);
        monster.drops = (1..=PLACES)
            .filter_map(|p| Some((value(&format!("grade{p}"))?, value(&format!("rate{p}"))?)))
            .filter(|&(grade, _)| grade != 0)
            .collect();
    }
    Some(format!(
        "Exp, chase range, respawn time and drops from the open {title}"
    ))
}

/// The values of the open map `id`'s monsters and portals; `archive_id`, its old client, gives the monsters' levels.
pub fn values(state: &AppState, id: u64, archive_id: Option<u64>) -> CommandResult<RowValues> {
    let map = with_doc(state, id, |doc| {
        let file = doc
            .file
            .as_ref()
            .filter(|f| matches!(f.format, FileFormat::ServerMap));
        let file = file
            .ok_or_else(|| CommandError::new("invalid_input", "this table is not a server map"))?;
        Ok(map_of(&doc.session.doc, file.map_base(&doc.session))?)
    })?;
    let ids: BTreeSet<i32> = map
        .areas
        .iter()
        .flat_map(|a| a.monsters.iter().map(|m| m.0))
        .collect();
    let mut monsters: BTreeMap<i32, Monster> =
        ids.into_iter().map(|id| (id, Monster::default())).collect();
    let mut from = Vec::new();
    if let Some(archive_id) = archive_id {
        from.push(
            client_values(state, archive_id, &mut monsters)
                .unwrap_or_else(|why| format!("No levels: {why}")),
        );
    }
    from.push(server_values(state, &mut monsters).unwrap_or_else(|| {
        "No exp, chase range, respawn time or drops: open the server's monsterEx.SData to see them".to_owned()
    }));
    let portals = map.portals.iter().map(|p| PortalValues {
        min_level: p.min_level,
        max_level: svmap::read_max_level(p.max_level),
        stored_max: p.max_level,
        map: p.map,
        to: p.to,
        faction: p.faction,
    });
    Ok(RowValues {
        monsters,
        portals: portals.collect(),
        from,
    })
}
