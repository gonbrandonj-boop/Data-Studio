//! The copies of stamps put down on one map that stay linked to their stamp, kept in `linked.json` beside the map's
//! history. A copy names the stamp and version it was put down from, where and how far turned, and the rows it made of
//! each half, in the stamp's order; the window works out its own changes from those. A copy cut from its stamp stays
//! listed with the reason, until it is taken out of the list. Nothing here changes either half.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Result, kept};

const FILE: &str = "linked.json";
/// The most linked copies on one map.
const MOST: usize = 2_000;
/// The most a copy's rows take, written out.
const MOST_ROWS_BYTES: usize = 256 << 10;
/// The largest file read.
const MOST_BYTES: u64 = 32 << 20;
/// The longest reason a copy was cut, in characters.
const LONGEST_REASON: usize = 400;

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedCopy {
    /// 0 when it is put on the list: it gets the next number.
    pub id: u64,
    pub stamp: u64,
    pub version: u32,
    /// Where its middle was put: the game's x, y, z.
    pub at: [f32; 3],
    /// Quarter turns, 0 to 3.
    pub turn: u8,
    /// The rows it made: `{ "server": [...], "client": [...] }`, in the stamp's order.
    pub rows: Value,
    /// Why it no longer follows its stamp, once cut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
}

/// The linked copies of one map, in its history folder.
pub struct Linked {
    dir: PathBuf,
}

fn checked(copy: &LinkedCopy) -> Result<()> {
    if copy.turn > 3 {
        return Err("A copy is turned by 0 to 3 quarter turns".to_owned());
    }
    if copy.at.iter().any(|v| !v.is_finite()) {
        return Err("The copy has no place on the map".to_owned());
    }
    if copy
        .cut
        .as_ref()
        .is_some_and(|c| c.chars().count() > LONGEST_REASON)
    {
        return Err("The reason the copy was cut is too long".to_owned());
    }
    let size = serde_json::to_vec(&copy.rows)
        .map_err(|e| e.to_string())?
        .len();
    if size > MOST_ROWS_BYTES {
        return Err("The copy names too many rows to keep linked".to_owned());
    }
    Ok(())
}

impl Linked {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn lock() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn read(&self) -> Result<Vec<LinkedCopy>> {
        kept::read(&self.dir.join(FILE), MOST_BYTES)
    }

    fn write(&self, copies: Vec<LinkedCopy>) -> Result<Vec<LinkedCopy>> {
        // Never larger than `read` takes, or the list could not be read again.
        let size = serde_json::to_vec(&copies)
            .map_err(|e| e.to_string())?
            .len();
        if size as u64 > MOST_BYTES {
            return Err(
                "The map's linked copies are too many to keep: take some off the list first"
                    .to_owned(),
            );
        }
        kept::write(&self.dir.join(FILE), &copies)?;
        Ok(copies)
    }

    /// Every linked copy, oldest first.
    pub fn list(&self) -> Result<Vec<LinkedCopy>> {
        let _one = Self::lock();
        self.read()
    }

    /// Puts `copy` on the list: a new one with id 0, else in the place of the one of its id.
    pub fn put(&self, mut copy: LinkedCopy) -> Result<Vec<LinkedCopy>> {
        checked(&copy)?;
        let _one = Self::lock();
        let mut copies = self.read()?;
        if copy.id == 0 {
            if copies.len() >= MOST {
                return Err(format!(
                    "This map has {MOST} linked copies: take some off the list first"
                ));
            }
            copy.id = (copies.iter().map(|c| c.id).max().unwrap_or(0))
                .checked_add(1)
                .ok_or("The map's linked copies cannot take another")?;
            copies.push(copy);
        } else {
            let at = copies
                .iter()
                .position(|c| c.id == copy.id)
                .ok_or("That copy is not on the list any more")?;
            copies[at] = copy;
        }
        self.write(copies)
    }

    /// Takes copy `id` off the list; its rows stay on the map.
    pub fn remove(&self, id: u64) -> Result<Vec<LinkedCopy>> {
        let _one = Self::lock();
        let mut copies = self.read()?;
        copies.retain(|c| c.id != id);
        self.write(copies)
    }
}
