//! A water layout (root `WaterLayout`).

use serde::{Deserialize, Serialize};

/// `WaterLayout`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaterLayout {
    /// World units per texture repeat: the quad's uv runs to `1024 / tile`.
    pub tile: f32,
    /// The quad's vertex colour, ARGB.
    pub color: u32,
    /// Milliseconds per frame; a frame advances every `interval / 2` real milliseconds.
    pub interval: i32,
    /// Frame textures from `Entity\Water` (names already ending in `dds`); an empty name is a frame without texture.
    pub textures: Vec<Vec<u8>>,
}
