//! The tactics zones (root `TacticsZoneTable`), with the hit test's geometry rules as lints.

use serde::{Deserialize, Serialize};

use crate::world::codec::Vec3;

/// `TacticsZoneRecord`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TacticsZone {
    #[serde(rename = "type")]
    pub kind: u8,
    /// 1 refuses attacks, and skills unless their TypeEffect is 2, 4 or 6.
    pub restricted: u8,
    /// Returned with a hit; no client consumer was traced.
    pub flag: u8,
    /// Exactly four corners; only x and z take part in the hit test.
    pub corners: Vec<Vec3>,
    pub low: f32,
    pub high: f32,
    /// The zone applies only on this map.
    pub map: u16,
}

/// The whole table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TacticsZones {
    pub zones: Vec<TacticsZone>,
}

#[cfg(test)]
mod tests {}
