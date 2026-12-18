//! Camera spots: named views of one map, kept in `spots.json` beside its history. They change neither half.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::{Result, kept};

const FILE: &str = "spots.json";
/// The longest name, in characters.
const LONGEST: usize = 60;
/// The most spots on one map.
const MOST: usize = 200;
/// The largest spots file read.
const MOST_BYTES: u64 = 1 << 20;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A view: where the camera stands (the game's x, y, z) and how it is turned (three.js's quaternion x, y, z, w).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub id: u64,
    pub name: String,
    pub at: [f32; 3],
    pub turn: [f32; 4],
}

/// The camera spots of one map, in its history folder.
pub struct Spots {
    dir: PathBuf,
}

impl Spots {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Every spot, in the order they were added.
    pub fn list(&self) -> Result<Vec<Spot>> {
        let _one = Self::lock();
        kept::read(&self.dir.join(FILE), MOST_BYTES)
    }

    /// Adds a spot; refused without a name, with a long one, or with a view that is no place.
    pub fn add(&self, name: &str, at: [f32; 3], turn: [f32; 4]) -> Result<Vec<Spot>> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Name the spot first".to_owned());
        }
        if name.chars().count() > LONGEST {
            return Err(format!("A spot's name is at most {LONGEST} characters"));
        }
        if !at.iter().chain(&turn).all(|v| v.is_finite()) {
            return Err("The camera is at no place".to_owned());
        }
        let _one = Self::lock();
        let mut spots: Vec<Spot> = kept::read(&self.dir.join(FILE), MOST_BYTES)?;
        if spots.len() >= MOST {
            return Err(format!("This map has {MOST} spots: take some out first"));
        }
        let id = (spots.iter().map(|s| s.id).max().unwrap_or(0))
            .checked_add(1)
            .ok_or("The map's spots cannot take another")?;
        spots.push(Spot {
            id,
            name: name.to_owned(),
            at,
            turn,
        });
        kept::write(&self.dir.join(FILE), &spots)?;
        Ok(spots)
    }

    /// Takes spot `id` out.
    pub fn remove(&self, id: u64) -> Result<Vec<Spot>> {
        let _one = Self::lock();
        let mut spots: Vec<Spot> = kept::read(&self.dir.join(FILE), MOST_BYTES)?;
        let at = spots
            .iter()
            .position(|s| s.id == id)
            .ok_or("That spot is not there any more")?;
        spots.remove(at);
        kept::write(&self.dir.join(FILE), &spots)?;
        Ok(spots)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn spots_are_added_checked_and_taken_out() {
        let dir = tempfile::tempdir().unwrap();
        let spots = Spots::new(dir.path().join("map-1"));
        assert!(spots.list().unwrap().is_empty());
        assert!(spots.add("  ", [0.0; 3], [0.0, 0.0, 0.0, 1.0]).is_err());
        assert!(spots.add("x", [f32::NAN, 0.0, 0.0], [0.0; 4]).is_err());
        assert!(spots.add(&"a".repeat(61), [0.0; 3], [0.0; 4]).is_err());
        spots
            .add(" Gate ", [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0])
            .unwrap();
        let two = spots.add("Camp", [4.0, 5.0, 6.0], [0.0; 4]).unwrap();
        assert_eq!(two.len(), 2);
        assert_eq!(two[0].name, "Gate");
        assert_eq!(two[1].id, 2);
        let one = spots.remove(1).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(spots.list().unwrap(), one);
        assert!(spots.remove(1).is_err());
    }
}
