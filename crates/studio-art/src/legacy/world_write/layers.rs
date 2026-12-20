//! A field's ground slots (its terrain layers) edited in place: a slot given a detail texture and a tile size, one
//! replaced, and one taken out. The records lie after the heights and the slot grid: a count, then 516 bytes a slot
//! (FORMAT_SPEC.md section 3). The client draws slots 0 to 7 (`sub_5DAB30` 0x5dab96 of an Episode 6 `Game.exe`), so no
//! ninth is made here.

use super::ground::ground;
use super::{Form, edited, map, refuse};
use crate::error::Result;
use crate::legacy::coverage::SLOTS;

/// A slot's record: its texture's name, its tile size, its associated reference.
const RECORD: usize = 516;
const NAME: usize = 256;

/// Where the count of the slots' records lies.
fn table_of(episode8: bool, bytes: &[u8]) -> Result<usize> {
    let h = map(Form::World { episode8 }, bytes)?
        .heights
        .ok_or_else(|| refuse("A dungeon has no ground slots: only a field (FLD) has"))?;
    Ok(h.at + h.side * h.side * 3)
}

fn count_at(bytes: &[u8], table: usize) -> usize {
    let mut four = [0u8; 4];
    four.copy_from_slice(&bytes[table..table + 4]);
    u32::from_le_bytes(four) as usize
}

/// Gives slot `slot` of the field the detail texture `texture` (a file name, as the map's other slots name theirs),
/// repeated every `tile` game units. A slot the field has is changed in place, its associated reference kept; the slot
/// after its last is added, while the field has fewer than eight. Refused: a ninth slot, a slot further on, an empty
/// or over-long name, a tile size that is not above 0.
pub fn set_layer(
    episode8: bool,
    bytes: &mut Vec<u8>,
    slot: usize,
    texture: &str,
    tile: f32,
) -> Result<bool> {
    let table = table_of(episode8, bytes)?;
    let count = count_at(bytes, table);
    if slot >= SLOTS {
        return Err(refuse(format!(
            "The client draws ground slots 1 to {SLOTS}: there is no slot {}",
            slot + 1
        )));
    }
    if slot > count {
        return Err(refuse(format!(
            "This field has {count} ground slots: the next one to add is slot {}",
            count + 1
        )));
    }
    if texture.is_empty()
        || texture.len() >= NAME
        || !texture.bytes().all(|b| (0x20..0x7f).contains(&b))
    {
        return Err(refuse(format!(
            "A ground slot's texture is a file name of 1 to {} plain characters",
            NAME - 1
        )));
    }
    if !(tile.is_finite() && tile > 0.0) {
        return Err(refuse(
            "A ground slot's tile size is above 0: the game units one repeat of its texture covers",
        ));
    }
    edited(Form::World { episode8 }, bytes, |b| {
        let at = table + 4 + slot * RECORD;
        if slot == count {
            b.splice(at..at, std::iter::repeat_n(0u8, RECORD));
            b[table..table + 4].copy_from_slice(&((count + 1) as u32).to_le_bytes());
        }
        b[at..at + NAME].fill(0);
        b[at..at + texture.len()].copy_from_slice(texture.as_bytes());
        b[at + NAME..at + NAME + 4].copy_from_slice(&tile.to_le_bytes());
        Ok(())
    })
}

/// Takes the texture out of slot `slot` of the field: its record stays, empty, so the slots after it keep their
/// numbers. Refused while a sample of the ground names the slot (how many is said), and for the field's only textured
/// slot.
pub fn clear_layer(episode8: bool, bytes: &mut Vec<u8>, slot: usize) -> Result<bool> {
    let table = table_of(episode8, bytes)?;
    let g = ground(episode8, bytes)?;
    if !g.textured.get(slot).copied().unwrap_or(false) {
        return Err(refuse(format!(
            "Ground slot {} has no texture to take out",
            slot + 1
        )));
    }
    let named = g.slots.iter().filter(|&&s| usize::from(s) == slot).count();
    if named > 0 {
        return Err(refuse(format!(
            "{named} samples of the ground name slot {}: paint them with another slot first, then take it out",
            slot + 1
        )));
    }
    if g.textured.iter().filter(|&&t| t).count() == 1 {
        return Err(refuse(
            "This is the field's only ground slot with a texture: the client reads no field without one",
        ));
    }
    edited(Form::World { episode8 }, bytes, |b| {
        let at = table + 4 + slot * RECORD;
        b[at..at + RECORD].fill(0);
        Ok(())
    })
}

#[cfg(test)]
#[path = "layers_tests.rs"]
mod tests;
