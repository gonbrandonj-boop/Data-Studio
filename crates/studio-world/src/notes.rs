//! Short notes pinned to a place on a map, kept in `notes.json` beside the map's history. They change neither half.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use studio_formats::archive::extract::write_atomically;

use crate::Result;

const FILE: &str = "notes.json";
/// The longest note, in characters.
const LONGEST: usize = 500;
/// The most notes on one map.
const MOST: usize = 1_000;
/// The largest notes file read.
const MOST_BYTES: u64 = 4 << 20;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: u64,
    /// Milliseconds since 1970.
    pub at: u64,
    /// Where it is pinned on the map.
    pub x: f32,
    pub z: f32,
    pub text: String,
    pub done: bool,
}

/// The notes of one map, in its history folder.
pub struct Notes {
    dir: PathBuf,
}

impl Notes {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Every note, oldest first.
    pub fn list(&self) -> Result<Vec<Note>> {
        let _one = Self::lock();
        self.read()
    }

    fn read(&self) -> Result<Vec<Note>> {
        let path = self.dir.join(FILE);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size > MOST_BYTES {
            return Err(format!(
                "{} is larger than the studio reads",
                path.display()
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| format!("{} cannot be read: {e}", path.display()))
    }

    fn write(&self, notes: &[Note]) -> Result<Vec<Note>> {
        let text = serde_json::to_vec_pretty(notes).map_err(|e| e.to_string())?;
        write_atomically(&self.dir.join(FILE), &text).map_err(|e| e.to_string())?;
        Ok(notes.to_vec())
    }

    /// Pins a note at `x`, `z`; refused when it is empty, too long, or not on a place.
    pub fn add(&self, at: u64, x: f32, z: f32, text: &str) -> Result<Vec<Note>> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Type the note first".to_owned());
        }
        if text.chars().count() > LONGEST {
            return Err(format!("A note is at most {LONGEST} characters"));
        }
        if !x.is_finite() || !z.is_finite() {
            return Err("The note has no place on the map".to_owned());
        }
        let _one = Self::lock();
        let mut notes = self.read()?;
        if notes.len() >= MOST {
            return Err(format!("This map has {MOST} notes: take some out first"));
        }
        let id = (notes.iter().map(|n| n.id).max().unwrap_or(0))
            .checked_add(1)
            .ok_or("The map's notes cannot take another")?;
        notes.push(Note {
            id,
            at,
            x,
            z,
            text: text.to_owned(),
            done: false,
        });
        self.write(&notes)
    }

    /// Marks note `id` done or open, or takes it out.
    pub fn set(&self, id: u64, done: Option<bool>, remove: bool) -> Result<Vec<Note>> {
        let _one = Self::lock();
        let mut notes = self.read()?;
        let at = notes
            .iter()
            .position(|n| n.id == id)
            .ok_or("That note is not there any more")?;
        if remove {
            notes.remove(at);
        } else if let Some(done) = done {
            notes[at].done = done;
        }
        self.write(&notes)
    }
}
