//! One map (root `World`), checked by the game's own rules and the studio's stricter lints.

use serde::{Deserialize, Serialize};

use crate::world::codec::{Object as Placement, Vec3};

/// `TerrainLayer`: a detail texture slot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainLayer {
    /// The detail texture, loaded from `Terrain\detail` with its last three characters replaced by `dds`.
    /// Empty = unused slot.
    pub texture: Vec<u8>,
    /// World units per detail repeat (detail uv = local cell * 2 / tile_size).
    #[serde(with = "crate::exact::float")]
    pub tile_size: f32,
    /// A footstep sound name; no client reader was found.
    pub associated_reference: Vec<u8>,
}

/// `PlacementRow`: an index into its own list's names and a placement.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementRow {
    pub index: u32,
    pub placement: Placement,
}

/// `PlacementList`: names and the rows that place them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementList {
    pub names: Vec<Vec<u8>>,
    pub rows: Vec<PlacementRow>,
}

/// `ManiRow`: a moving building (`building` indexes placement list 0's names, `animation` the MANI assets).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManiRow {
    pub building: i32,
    pub animation: i32,
    pub placement: Placement,
}

/// `EffectRow`: a sequence of the map's EFT placed in the world (`EffectSystem::PlaceWorld`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectRow {
    pub position: Vec3,
    pub forward: Vec3,
    pub up: Vec3,
    pub sequence: i32,
}

/// `WorldObject`: an `Entity\Object` model (ladders), drawn after a sphere cull, never collided.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldObject {
    pub model: Vec<u8>,
    pub placement: Placement,
}

/// `MusicZone`: a box rotated by `angle` radians around its minimum corner; `asset` indexes the music names or is
/// `0xFFFFFFFF` (no music).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicZone {
    pub minimum: Vec3,
    pub maximum: Vec3,
    #[serde(with = "crate::exact::float")]
    pub angle: f32,
    pub asset: u32,
    pub original_value: i32,
}

/// `SoundZone`: an inclusive box and the sound-name indices picked at random.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundZone {
    pub minimum: Vec3,
    pub maximum: Vec3,
    pub sounds: Vec<i32>,
}

/// `AmbientSound`: audible while `radius * 20` exceeds the distance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AmbientSound {
    pub asset: u32,
    pub center: Vec3,
    #[serde(with = "crate::exact::float")]
    pub radius: f32,
}

/// `Portal`: a trigger box inclusive on every face; the row's position is the server's portal request index.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Portal {
    pub minimum: Vec3,
    pub maximum: Vec3,
    #[serde(with = "crate::exact::float")]
    pub radius: f32,
    pub destination_map: u8,
    pub faction: u16,
    pub destination: Vec3,
}

/// `NamedBox`: a hover label box (type 0) or another named box; `angle` rotates it around its minimum corner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedBox {
    pub minimum: Vec3,
    pub maximum: Vec3,
    #[serde(with = "crate::exact::float")]
    pub angle: f32,
    /// Code-page bytes (CP949 under `KOREAN_WORLD_LABELS`).
    pub name: Vec<u8>,
    /// `NamedBox.type`: only 0 is hover-picked and renamed by label files.
    #[serde(rename = "type")]
    pub kind: u32,
}

/// `NpcRow`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NpcRow {
    #[serde(rename = "type")]
    pub kind: u32,
    pub id: u32,
    pub position: Vec3,
    /// The row's bytes 20 to 23 as a float, as stored: where the studio's writer puts the NPC's facing angle. No
    /// reader of the game was found for them.
    #[serde(default)]
    pub angle: f32,
    /// The row's patrol points as stored, x/y/z each; no reader of the game was found for them either.
    #[serde(default)]
    pub patrol: Vec<Vec3>,
}

/// A map: every field of `World` as stored (absent vectors and texts read as empty, absent scalars as their
/// defaults). The client reads the terrain fields only when `field` is set and `layout` only when it is not;
/// both are kept here so the studio can see a cleared flag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub field: bool,
    pub extent: u32,
    pub heights: Vec<u16>,
    pub materials: Vec<u8>,
    pub layers: Vec<TerrainLayer>,
    pub water: Vec<u8>,
    pub layout: Vec<u8>,
    pub placements: Vec<PlacementList>,
    pub mani_assets: Vec<Vec<u8>>,
    pub mani_rows: Vec<ManiRow>,
    pub effect_file: Vec<u8>,
    pub effects: Vec<EffectRow>,
    pub objects: Vec<WorldObject>,
    /// The file rows of the objects list that the client passes over (a model index outside its names), in order:
    /// `objects` holds the others, so object `i` is file row `i` plus the passed-over rows at or before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped_objects: Vec<u32>,
    pub music_assets: Vec<Vec<u8>>,
    pub music_zones: Vec<MusicZone>,
    pub sound_assets: Vec<Vec<u8>>,
    pub sound_zones: Vec<SoundZone>,
    pub sounds: Vec<AmbientSound>,
    pub portals: Vec<Portal>,
    pub named_boxes: Vec<NamedBox>,
    pub npcs: Vec<NpcRow>,
    pub sky_clouds: Vec<Vec<u8>>,
    pub colors: Vec<Vec3>,
    #[serde(with = "crate::exact::float")]
    pub fog_start: f32,
    #[serde(with = "crate::exact::float")]
    pub fog_end: f32,
}

/// What a placement list holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlacementKind {
    Building,
    Shape,
    Tree,
    Grass,
    /// World `+0x13D70C`, type 3.
    VaniType3,
    /// World `+0x13D774`, type 0.
    VaniType0,
    Dungeon,
}

/// One of the seven placement lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementListInfo {
    pub index: usize,
    pub kind: PlacementKind,
    /// The folder `OriginalAssetPath` joins the names to.
    pub folder: &'static str,
    /// Whether the world view collides with the list's models (`category != 3`).
    pub collides: bool,
    /// Whether a `.VANI` name in the list is an animated model in the world view.
    pub animated: bool,
}

/// The seven placement lists in file order.
pub const PLACEMENT_LISTS: [PlacementListInfo; 7] = [
    PlacementListInfo {
        index: 0,
        kind: PlacementKind::Building,
        folder: "Entity\\Building",
        collides: true,
        animated: false,
    },
    PlacementListInfo {
        index: 1,
        kind: PlacementKind::Shape,
        folder: "Entity\\Shape",
        collides: true,
        animated: false,
    },
    PlacementListInfo {
        index: 2,
        kind: PlacementKind::Tree,
        folder: "Entity\\Tree",
        collides: true,
        animated: false,
    },
    PlacementListInfo {
        index: 3,
        kind: PlacementKind::Grass,
        folder: "Entity\\Grass",
        collides: false,
        animated: false,
    },
    PlacementListInfo {
        index: 4,
        kind: PlacementKind::VaniType3,
        folder: "Entity\\VAni",
        collides: true,
        animated: true,
    },
    PlacementListInfo {
        index: 5,
        kind: PlacementKind::VaniType0,
        folder: "Entity\\VAni",
        collides: true,
        animated: true,
    },
    PlacementListInfo {
        index: 6,
        kind: PlacementKind::Dungeon,
        folder: "World\\Dungeon",
        collides: true,
        animated: false,
    },
];

// ---- decode -------------------------------------------------------------------------------------------------------

// ---- ValidateWorldFile ----------------------------------------------------------------------------------------------

// ---- the scene loader --------------------------------------------------------------------------------------------

/// The placement basis the scene loader builds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementBasis {
    pub right: Vec3,
    pub up: Vec3,
    pub forward: Vec3,
    pub position: Vec3,
}

/// What the scene loader makes of a placement.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PlacementOutcome {
    Placed(PlacementBasis),
    /// `|forward|^2 < 1e-12` or `|cross(up, forward)|^2 < 1e-12`: not drawn, no collision, diagnostic "Degenerate
    /// original placement draws nothing".
    Degenerate,
    /// Passes that test but `Normalize(cross(up, normalize(forward)))` is shorter than 1e-6: the loader throws
    /// "Degenerate login object placement" and the map fails to load.
    Throws,
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    Vec3 {
        x: a.y * b.z - a.z * b.y,
        y: a.z * b.x - a.x * b.z,
        z: a.x * b.y - a.y * b.x,
    }
}

fn length_squared(v: Vec3) -> f32 {
    v.x * v.x + v.y * v.y + v.z * v.z
}

/// `Normalize`: `None` where the client throws.
fn normalize(v: Vec3) -> Option<Vec3> {
    let length = length_squared(v).sqrt();
    if length < 0.000_001 {
        return None;
    }
    Some(Vec3 {
        x: v.x / length,
        y: v.y / length,
        z: v.z / length,
    })
}

/// The placement basis with the client's float arithmetic: `f = normalize(forward)`,
/// `r = normalize(cross(up, f))`, `u = cross(f, r)`.
pub fn placement_basis(p: &Placement) -> PlacementOutcome {
    let side = cross(p.up, p.forward);
    let limit = 0.000_001f32 * 0.000_001f32;
    if length_squared(p.forward) < limit || length_squared(side) < limit {
        return PlacementOutcome::Degenerate;
    }
    let Some(forward) = normalize(p.forward) else {
        return PlacementOutcome::Throws;
    };
    let Some(right) = normalize(cross(p.up, forward)) else {
        return PlacementOutcome::Throws;
    };
    PlacementOutcome::Placed(PlacementBasis {
        right,
        up: cross(forward, right),
        forward,
        position: p.position,
    })
}

// ---- terrain ------------------------------------------------------------------------------------------------------

/// A field map's terrain as the client builds it: `side * side` samples, row-major, row along +z and column along +x, 2 world units per cell, height
/// `y = 0.02 * h - 200`.
#[derive(Debug, Clone, Copy)]
pub struct Terrain<'a> {
    pub extent: u32,
    /// `extent / 2 + 1` samples per axis.
    pub side: u32,
    pub heights: &'a [u16],
    pub materials: &'a [u8],
}

/// World units per terrain cell.
pub const TERRAIN_CELL: f32 = 2.0;

/// `0.02f * h - 200.0f`.
pub fn height_to_y(h: u16) -> f32 {
    0.02f32 * f32::from(h) - 200.0f32
}

impl World {
    /// The terrain, when the map is a field whose grid is complete (`side = extent / 2 + 1`, both vectors
    /// `side * side`); `None` for a dungeon or an incomplete grid.
    pub fn terrain(&self) -> Option<Terrain<'_>> {
        if !self.field || self.extent == 0 {
            return None;
        }
        let side = self.extent / 2 + 1;
        let samples = side as usize * side as usize;
        (self.heights.len() == samples && self.materials.len() == samples).then_some(Terrain {
            extent: self.extent,
            side,
            heights: &self.heights,
            materials: &self.materials,
        })
    }
}

impl Terrain<'_> {
    /// Every sample's world height, row-major.
    pub fn heights_y(&self) -> Vec<f32> {
        self.heights.iter().map(|&h| height_to_y(h)).collect()
    }

    /// The 1024-unit patches per axis the client draws (`extent / 1024`).
    pub fn patches(&self) -> u32 {
        self.extent / 1024
    }
}

#[cfg(test)]
mod tests {}
