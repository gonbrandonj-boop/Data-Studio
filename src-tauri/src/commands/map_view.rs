//! What the map page shows of one client map: its content, terrain, bounds and the names on it.

use serde::Serialize;
use serde_json::Value;
use studio_formats::tables::labels::LabelState;
use studio_formats::tables::text::{CodePage, show_codepage};
use studio_formats::world::codec::Vec3;
use studio_formats::world::scene::{PlacementListInfo, Scene, World, WorldIssue, WorldKind};

use crate::error::{CommandError, CommandResult};

/// The byte-string fields of each kind of map content, as patterns of [`text_fields`].
pub(crate) const WORLD_TEXT: &[&str] = &[
    "/layers/*/texture",
    "/layers/*/associatedReference",
    "/water",
    "/layout",
    "/placements/*/names/*",
    "/maniAssets/*",
    "/effectFile",
    "/objects/*/model",
    "/musicAssets/*",
    "/soundAssets/*",
    "/namedBoxes/*/name",
    "/skyClouds/*",
];
pub(crate) const WATER_TEXT: &[&str] = &["/textures/*"];
pub(crate) const ENV_TEXT: &[&str] = &["/records/*/skyNames/*"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapTerrainInfo {
    pub extent: u32,
    pub side: u32,
    pub cell: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub patches: u32,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MapBounds {
    pub min_x: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_z: f32,
}

/// A name shown beside an id in the map inspector, in the grid's label states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapLabel {
    pub name: String,
    pub state: LabelState,
    /// The tooltip: the key no row has, a lost name, the server's name, or the other copy of the name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    pub table_id: u64,
    pub kind: WorldKind,
    pub scene: Scene,
    pub value: Option<Value>,
    pub issues: Vec<WorldIssue>,
    pub terrain: Option<MapTerrainInfo>,
    pub placement_lists: Vec<PlacementListInfo>,
    pub bounds: Option<MapBounds>,
    pub code_page: String,
    /// One per NPC placement of a map (`value.npcs`, same order): the NPC's name, `null` when the NPC table was not
    /// found or the row is empty. Empty for other kinds.
    pub npc_names: Vec<Option<MapLabel>>,
    /// One per portal of a map (`value.portals`, same order): its destination map's client name, "no client name"
    /// for a map the game shows by number, `null` when the message table was not found. Empty for other kinds.
    pub portal_map_names: Vec<Option<MapLabel>>,
}

/// A field's 0..extent square; a dungeon's extent on x/z over its placement rows, objects, portal trigger boxes,
/// named boxes and NPCs (a portal's destination is a point on another map); `None` when nothing is placed.
pub(crate) fn bounds_of(w: &World) -> Option<MapBounds> {
    if w.field && w.extent > 0 {
        return Some(MapBounds {
            min_x: 0.0,
            min_z: 0.0,
            max_x: w.extent as f32,
            max_z: w.extent as f32,
        });
    }
    let mut b = None;
    let mut point = |v: &Vec3| include(&mut b, v.x, v.z);
    for list in &w.placements {
        for row in &list.rows {
            point(&row.placement.position);
        }
    }
    for o in &w.objects {
        point(&o.placement.position);
    }
    for p in &w.portals {
        point(&p.minimum);
        point(&p.maximum);
    }
    for n in &w.named_boxes {
        point(&n.minimum);
        point(&n.maximum);
    }
    for n in &w.npcs {
        point(&n.position);
    }
    b
}

fn include(b: &mut Option<MapBounds>, x: f32, z: f32) {
    if !x.is_finite() || !z.is_finite() {
        return;
    }
    let n = b.get_or_insert(MapBounds {
        min_x: x,
        min_z: z,
        max_x: x,
        max_z: z,
    });
    n.min_x = n.min_x.min(x);
    n.min_z = n.min_z.min(z);
    n.max_x = n.max_x.max(x);
    n.max_z = n.max_z.max(z);
}

/// Replaces every byte-string field the patterns name by its code-page text (`#` + hex when it does not round-trip).
pub(crate) fn text_fields(
    value: &mut Value,
    patterns: &[&str],
    page: CodePage,
) -> CommandResult<()> {
    for pattern in patterns {
        visit(
            value,
            &pattern_tokens(pattern),
            &mut String::new(),
            &mut |v, at| {
                let bytes = bytes_of_value(v).ok_or_else(|| {
                    CommandError::new("internal", format!("{at} is not a byte string"))
                })?;
                *v = Value::String(show_codepage(&bytes, page));
                Ok(())
            },
        )?;
    }
    Ok(())
}

/// Calls `f` with every value `pattern` reaches (`*` = every element of an array) and its pointer. A key the pattern
/// names must exist (the patterns are the types' own field names, so a missing one is a programming error); a null
/// on the way (an absent optional) reaches nothing.
fn visit(
    value: &mut Value,
    pattern: &[&str],
    at: &mut String,
    f: &mut dyn FnMut(&mut Value, &str) -> CommandResult<()>,
) -> CommandResult<()> {
    let Some((head, rest)) = pattern.split_first() else {
        return f(value, at);
    };
    match value {
        Value::Null => Ok(()),
        Value::Array(items) if *head == "*" => {
            for (i, item) in items.iter_mut().enumerate() {
                let len = at.len();
                at.push_str(&format!("/{i}"));
                visit(item, rest, at, f)?;
                at.truncate(len);
            }
            Ok(())
        }
        Value::Object(map) => {
            let item = map.get_mut(*head).ok_or_else(|| {
                CommandError::new(
                    "internal",
                    format!("{at}/{head}: no such field (the byte-string table is out of date)"),
                )
            })?;
            let len = at.len();
            at.push('/');
            at.push_str(head);
            visit(item, rest, at, f)?;
            at.truncate(len);
            Ok(())
        }
        _ => Err(CommandError::new(
            "internal",
            format!("{at}: expected {head} (the byte-string table is out of date)"),
        )),
    }
}

fn pattern_tokens(pattern: &str) -> Vec<&str> {
    pattern.split('/').skip(1).collect()
}

/// A byte string serialised as an array of numbers.
fn bytes_of_value(v: &Value) -> Option<Vec<u8>> {
    v.as_array()?
        .iter()
        .map(|n| n.as_u64().and_then(|b| u8::try_from(b).ok()))
        .collect()
}
