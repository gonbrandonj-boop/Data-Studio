//! A moving building's motion (root `ManiMotion`).

use serde::{Deserialize, Serialize};

use crate::world::codec::Vec3;

/// `ManiMotion` (the legacy 108-byte record offsets in comments).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManiMotion {
    /// +0: milliseconds between steps.
    pub interval: i32,
    /// +4: swing enabled when non-zero.
    pub swing: i32,
    pub swing_axis: Vec3,
    pub swing_limit: f32,
    pub swing_step: f32,
    /// +28: read by no client code.
    pub unused_11c: f32,
    pub swing_pause: i32,
    /// +36: orbit enabled when non-zero.
    pub orbit: i32,
    pub orbit_axis: Vec3,
    pub orbit_step: f32,
    pub orbit_radius: f32,
    /// +60: spin enabled when non-zero.
    pub spin: i32,
    pub spin_axis: Vec3,
    pub spin_step: f32,
    /// +80: move enabled when non-zero.
    #[serde(rename = "move")]
    pub move_enabled: u16,
    pub move_pause: u16,
    pub move_direction: Vec3,
    pub move_speed: f32,
    pub move_acceleration: f32,
    pub move_distance: f32,
}
