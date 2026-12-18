//! A portal row added after the last, and the last one taken out . The
//! count rule of `world_write.rs` holds: the server finds a portal by its row, so no row before the last ever
//! moves, and there is no middle remove. Every edit is read again by the client's reader (`read_wld`).
//!
//! A new row (556 bytes, `layout.rs` `PORTAL`) holds the world's modelled columns (box, radius, target, destination), its
//! own client values once (the faction and levels, which every episode's game reads), and in every other byte
//! the fill measured on the shipped files. A range marked as varying refuses the append in words; nothing is guessed.

use std::ops::Range;

use super::{Form, edited, map, put_u32, refuse};
use crate::error::Result;
use crate::world::scene::Portal;

const WIDTH: usize = 556;

/// What fills a range of a new row's bytes that the world does not model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fill {
    Zeros,
    /// The shipped rows differ there and no rule is known: an append needing it waits for one.
    Varies,
}

/// The measured fill: the two texts at 28..532 (19 shipped Episode 8 rows hold only 0) and 543, the map's high byte (0 on
/// every shipped row of every episode).
const FILL: &[(Range<usize>, Fill)] = &[(28..532, Fill::Zeros), (543..544, Fill::Zeros)];

/// A new portal row's own client values, shown on the page as the row's, never part of its target: the I32
/// faction at 532 and the levels at 536 and 538. One layout in every episode (`layout.rs` `PORTAL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortalOwn {
    pub faction: i64,
    pub min_level: u16,
    pub max_level: u16,
}

impl Default for PortalOwn {
    /// What the shipped portals for both sides hold (66 of the 67 such rows of the Episode 4, 5 and 6 samples are
    /// faction 0, levels 0 to 999).
    fn default() -> Self {
        Self {
            faction: 0,
            min_level: 0,
            max_level: 999,
        }
    }
}

/// Adds `portal` after the last portal row of a `.wld` read by `episode8`'s rule, with its own values `own`: no other
/// row moves. The new row's index.
pub fn append_portal(
    episode8: bool,
    bytes: &mut Vec<u8>,
    portal: &Portal,
    own: PortalOwn,
) -> Result<usize> {
    append_with(episode8, bytes, portal, own, FILL)
}

fn append_with(
    episode8: bool,
    bytes: &mut Vec<u8>,
    portal: &Portal,
    own: PortalOwn,
    fill: &[(Range<usize>, Fill)],
) -> Result<usize> {
    let form = Form::World { episode8 };
    let row = new_row(portal, own, fill)?;
    let before = map(form, bytes)?;
    let list = before.list("portals")?;
    let (count_at, n) = (list.count_at, list.rows.len());
    let at = count_at + 4 + n * WIDTH;
    edited(form, bytes, |b| {
        b.splice(at..at, row);
        put_u32(b, count_at, n + 1)
    })?;
    Ok(n)
}

/// The 556 bytes of a new row, or why the client's row cannot hold it.
fn new_row(p: &Portal, own: PortalOwn, fill: &[(Range<usize>, Fill)]) -> Result<Vec<u8>> {
    if let Some((range, _)) = fill.iter().find(|(_, f)| *f == Fill::Varies) {
        return Err(refuse(format!(
            "A new portal's bytes {}..{} wait for that byte's measurement: they differ on the shipped files and no rule \
             says what a new row holds there. Nothing was changed.",
            range.start, range.end
        )));
    }
    let (min, max, to) = (p.minimum, p.maximum, p.destination);
    let floats = [
        min.x, min.y, min.z, max.x, max.y, max.z, p.radius, to.x, to.y, to.z,
    ];
    if floats.iter().any(|v| !v.is_finite()) {
        return Err(refuse(
            "A portal's box, radius and destination take numbers: one is not a number. Nothing was changed.",
        ));
    }
    let mut row = vec![0u8; WIDTH];
    let mut put = |at: usize, b: &[u8]| row[at..at + b.len()].copy_from_slice(b);
    for (k, v) in floats[..7].iter().enumerate() {
        put(k * 4, &v.to_le_bytes());
    }
    for (k, v) in floats[7..].iter().enumerate() {
        put(544 + k * 4, &v.to_le_bytes());
    }
    // The target: the I32 map split into the map byte at 540 and the faction at 541-542.
    put(540, &[p.destination_map]);
    put(541, &p.faction.to_le_bytes());
    let faction = i32::try_from(own.faction).map_err(|_| {
        refuse(format!(
            "{} is not a portal's faction: a whole number from {} to {}. Nothing was changed.",
            own.faction,
            i32::MIN,
            i32::MAX
        ))
    })?;
    if own.min_level > own.max_level {
        return Err(refuse(format!(
            "The lowest level {} is above the highest level {}. Nothing was changed.",
            own.min_level, own.max_level
        )));
    }
    put(532, &faction.to_le_bytes());
    put(536, &own.min_level.to_le_bytes());
    put(538, &own.max_level.to_le_bytes());
    Ok(row)
}

/// Takes the last portal row out of a `.wld` read by `episode8`'s rule: no other row moves. Its bytes, as they were.
pub fn remove_last_portal(episode8: bool, bytes: &mut Vec<u8>) -> Result<Vec<u8>> {
    let form = Form::World { episode8 };
    let before = map(form, bytes)?;
    let list = before.list("portals")?;
    let (count_at, n) = (list.count_at, list.rows.len());
    let &at = (list.rows.last())
        .ok_or_else(|| refuse("This map has no portal to take out. Nothing was changed."))?;
    let row = bytes[at..at + WIDTH].to_vec();
    edited(form, bytes, |b| {
        b.drain(at..at + WIDTH);
        put_u32(b, count_at, n - 1)
    })?;
    Ok(row)
}

#[cfg(test)]
mod tests;
