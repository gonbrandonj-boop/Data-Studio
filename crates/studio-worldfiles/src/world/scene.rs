//! The world tables, typed and validated: a map (root `World`), tactics zones (`TacticsZoneTable`), a moving building's
//! motion (`ManiMotion`), a water layout (`WaterLayout`) and an environment timeline (`EnvironmentPhases`).
//!
//! Each file is a 16-byte prefix and a FlatBuffer decoded through the
//! kept layout schema ([`crate::tables::TableDocument`]; field ids are shuffled per build, so nothing here
//! uses a fixed vtable slot). The typed decoders keep the game's checks statement by statement, so the
//! first refusal is the message the game prints. Editing goes through the table editor
//! ([`crate::tables::Session`]), whose rules for these roots run [`session_issues`] before every save.
//!
//! Every finding carries a [`Severity`] that says what happens in the client:
//! - `refused`: the game's decoder refuses the file (prefix, verifier, `DecodeX`, `ValidateWorldFile`);
//! - `load`: the decoder accepts it but the scene loader throws when the map loads (`DecodeLegacyWorld`,
//!   `AssembleLoginAssets`, `OriginalAssetPath`);
//! - `lint`: the client accepts it but the value does nothing or something unintended (the studio is stricter);
//! - `info`: how the client treats a value, for the editor.

pub mod env;
pub mod mani;
pub mod water;
pub mod world;
pub mod zone;

mod checks;
mod view;

use serde::{Deserialize, Serialize};

pub use checks::validate_asset_name;
pub use env::{EnvironmentPhase, EnvironmentPhases};
pub use mani::ManiMotion;
pub use water::WaterLayout;
pub use world::{
    AmbientSound, EffectRow, ManiRow, MusicZone, NamedBox, NpcRow, PLACEMENT_LISTS, PlacementBasis,
    PlacementKind, PlacementList, PlacementListInfo, PlacementOutcome, PlacementRow, Portal,
    SoundZone, TERRAIN_CELL, Terrain, TerrainLayer, World, WorldObject, height_to_y,
    placement_basis,
};
pub use zone::{TacticsZone, TacticsZones};

use crate::tables::Path;

/// The five world kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WorldKind {
    World,
    TacticsZones,
    ManiMotion,
    WaterLayout,
    EnvironmentPhases,
}

/// What a finding means in the client (see the module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Refused,
    Load,
    Lint,
    Info,
}

/// One finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldIssue {
    pub severity: Severity,
    /// The client's own message where it has one (exactly as it throws it), otherwise the studio's.
    pub message: String,
    /// What happens in the client.
    pub outcome: String,
    /// Where in the document (field names and indices of the value tree, as the table editor addresses it).
    pub path: Path,
}

/// The scene a map is loaded in: the rules differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scene {
    /// The game world (numbered maps): animated models, MANI buildings, water and sky.
    #[default]
    WorldView,
    /// Character selection (`select_A`): a field must be exactly 1024 units, no animated world.
    CharacterSelection,
}

/// The scene a map is loaded in, from its pack entry name. Maps are asked for as
/// `world\<name>.wld` and the loader is told whether it is a world view:
/// - `select_A` / `select_B`, the character-selection halls, load with the default `worldView = false`;
/// - `login3`, the login background, loads with the default too;
/// - numbered maps load with `worldView = true`, and so does `strip`.
///
/// [`Scene::CharacterSelection`] is the checks' name for the `worldView = false` loader, so those three maps get it (folder `world`, any case); every other name gets
/// [`Scene::WorldView`].
pub fn scene_of_entry(entry_name: &str) -> Scene {
    let parts: Vec<&str> = entry_name
        .split(['\\', '/'])
        .filter(|p| !p.is_empty())
        .collect();
    let [.., folder, file] = parts.as_slice() else {
        return Scene::WorldView;
    };
    let stem = file.rsplit_once('.').map_or(*file, |(s, _)| s);
    if folder.eq_ignore_ascii_case("world")
        && ["select_a", "select_b", "login3"]
            .iter()
            .any(|n| stem.eq_ignore_ascii_case(n))
    {
        Scene::CharacterSelection
    } else {
        Scene::WorldView
    }
}

/// A decoded file of one of the five kinds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "value")]
#[allow(clippy::large_enum_variant)] // one value per inspection; a map is moved, not copied in bulk
pub enum WorldModel {
    World(World),
    TacticsZones(TacticsZones),
    ManiMotion(ManiMotion),
    WaterLayout(WaterLayout),
    EnvironmentPhases(EnvironmentPhases),
}

impl WorldModel {
    pub fn kind(&self) -> WorldKind {
        match self {
            WorldModel::World(_) => WorldKind::World,
            WorldModel::TacticsZones(_) => WorldKind::TacticsZones,
            WorldModel::ManiMotion(_) => WorldKind::ManiMotion,
            WorldModel::WaterLayout(_) => WorldKind::WaterLayout,
            WorldModel::EnvironmentPhases(_) => WorldKind::EnvironmentPhases,
        }
    }
}
