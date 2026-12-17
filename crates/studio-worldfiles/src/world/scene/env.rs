//! A day/night timeline (root `EnvironmentPhases`).

use serde::{Deserialize, Serialize};

/// `EnvironmentPhase`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentPhase {
    pub start_minute: u16,
    /// Inclusive; a start after the end wraps past midnight.
    pub end_minute: u16,
    /// Nine bytes, three RGB colours: light, fog, unused.
    pub colors: Vec<u8>,
    /// Four names: dome, lower cloud, upper cloud, star layer.
    pub sky_names: Vec<Vec<u8>>,
    /// Six values 0..100: f3 divides the static-world light, f4 the character light; f0, f1, f2, f5 are unused.
    pub lighting: Vec<f32>,
    /// The record is chosen only when this matches the weather state.
    pub weather: bool,
    pub transition_milliseconds: u32,
}

/// The whole timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentPhases {
    pub records: Vec<EnvironmentPhase>,
}
