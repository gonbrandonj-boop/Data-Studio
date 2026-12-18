//! A sound zone or a named box added after the last of its list, and taken out again. A sound zone names its sounds by
//! their index in the sound names (a new name goes after the last, so no index moves); nothing names a sound zone by
//! its row, so one is taken out from anywhere. Label files rename a named box of type 0 by its row (`rules.rs`
//! `Locked`): a new box only goes after the last, and only the last is taken out, so no other box's row moves. Every
//! edit is read again by the client's reader; a refused one changes nothing.

use super::{Form, check_name, edited, map, put_u32, refuse, slot, slot_text};
use crate::error::Result;

/// The lists a box is added to here.
pub const BOX_LISTS: [&str; 2] = ["soundZones", "areas"];
/// The sounds a zone holds: Episode 8's game has room for 4 and can crash on more (`check_world.rs`); the others are
/// held to the same, as no shipped map needs more.
pub const ZONE_SOUNDS: usize = 4;
/// A named box: box, angle, name, 256 bytes passed over, type, 4 bytes (`world.rs` `named_boxes`).
const AREA_WIDTH: usize = 548;

/// `minimum` and `maximum` as the six floats of a box, refused when one is no number or a minimum lies above its maximum.
fn corners(minimum: [f32; 3], maximum: [f32; 3]) -> Result<Vec<u8>> {
    if minimum.iter().chain(&maximum).any(|v| !v.is_finite()) {
        return Err(refuse("A box's corners are numbers only"));
    }
    if minimum.iter().zip(&maximum).any(|(a, b)| a > b) {
        return Err(refuse("A box's minimum corner lies above its maximum"));
    }
    Ok(minimum
        .iter()
        .chain(&maximum)
        .flat_map(|v| v.to_le_bytes())
        .collect())
}

/// Adds a sound zone after the last over `minimum` to `maximum`, playing `sounds` (1 to [`ZONE_SOUNDS`] names); a name
/// the sound names do not hold yet goes after the last. The new row's index, and how many names were added.
pub fn add_sound_zone(
    episode8: bool,
    bytes: &mut Vec<u8>,
    minimum: [f32; 3],
    maximum: [f32; 3],
    sounds: &[&[u8]],
) -> Result<(usize, usize)> {
    let form = Form::World { episode8 };
    let mut row = corners(minimum, maximum)?;
    if sounds.is_empty() || sounds.len() > ZONE_SOUNDS {
        return Err(refuse(format!(
            "A sound zone plays 1 to {ZONE_SOUNDS} sounds; this one names {}",
            sounds.len()
        )));
    }
    let before = map(form, bytes)?;
    let (zones, names) = (before.list("soundZones")?, before.name_list("sounds")?);
    // The index of each sound, and the names put after the last.
    let mut added: Vec<&[u8]> = Vec::new();
    row.extend(
        u32::try_from(sounds.len())
            .map_err(|_| refuse("too many"))?
            .to_le_bytes(),
    );
    for &name in sounds {
        check_name(name, false)?;
        if name.is_empty() {
            return Err(refuse("A sound zone's sound needs its file's name"));
        }
        let index = (names.slots.iter())
            .position(|&s| slot_text(bytes, s).eq_ignore_ascii_case(name))
            .or_else(|| {
                (added.iter().position(|a| a.eq_ignore_ascii_case(name)))
                    .map(|k| names.slots.len() + k)
            })
            .unwrap_or_else(|| {
                added.push(name);
                names.slots.len() + added.len() - 1
            });
        row.extend(
            i32::try_from(index)
                .map_err(|_| refuse("too many"))?
                .to_le_bytes(),
        );
    }
    // The zones end where the ambient sounds' count lies.
    let end = before.list("sounds")?.count_at;
    let (zones_at, zones_n) = (zones.count_at, zones.rows.len());
    let (names_at, names_n) = (names.count_at, names.slots.len());
    edited(form, bytes, |b| {
        // The row first: the names come before the rows, so their offsets stay.
        b.splice(end..end, row);
        put_u32(b, zones_at, zones_n + 1)?;
        if !added.is_empty() {
            let at = names_at + 4 + names_n * 256;
            b.splice(at..at, added.iter().flat_map(|n| slot(n)));
            put_u32(b, names_at, names_n + added.len())?;
        }
        Ok(())
    })?;
    Ok((zones_n, added.len()))
}

/// Adds a named box of type `kind` after the last over `minimum` to `maximum`, unturned, named `name` (1 to 255 bytes,
/// no control character). The new row's index.
pub fn add_named_box(
    episode8: bool,
    bytes: &mut Vec<u8>,
    minimum: [f32; 3],
    maximum: [f32; 3],
    name: &[u8],
    kind: u32,
) -> Result<usize> {
    let form = Form::World { episode8 };
    let mut row = corners(minimum, maximum)?;
    check_name(name, false)?;
    if name.is_empty() {
        return Err(refuse("A named box needs a name"));
    }
    row.extend(0f32.to_le_bytes());
    row.extend(slot(name));
    row.extend([0u8; 256]);
    row.extend(kind.to_le_bytes());
    row.extend([0u8; 4]);
    let before = map(form, bytes)?;
    let areas = before.list("areas")?;
    let (count_at, n) = (areas.count_at, areas.rows.len());
    let at = count_at + 4 + n * AREA_WIDTH;
    edited(form, bytes, |b| {
        b.splice(at..at, row);
        put_u32(b, count_at, n + 1)
    })?;
    Ok(n)
}

/// Takes sound zone `row` out (the zones after it move up by one; nothing names a zone by its row) or named box `row`
/// out (only the last: label files name a box by its row). The sound names stay.
pub fn remove_box(episode8: bool, bytes: &mut Vec<u8>, list: &str, row: usize) -> Result<()> {
    let form = Form::World { episode8 };
    let before = map(form, bytes)?;
    let rows = before.list(list)?;
    let at = *(rows.rows.get(row))
        .ok_or_else(|| refuse(format!("{} has no row {}", rows.label, row + 1)))?;
    let end = match list {
        "soundZones" => (rows.rows.get(row + 1).copied())
            .map_or_else(|| before.list("sounds").map(|l| l.count_at), Ok)?,
        "areas" if row + 1 == rows.rows.len() => at + AREA_WIDTH,
        "areas" => {
            return Err(refuse(format!(
                "Only the last named box is taken out, so no other box's row moves (label files name a box by its row): \
                 row {row} is not the last of its {}",
                rows.rows.len()
            )));
        }
        _ => return Err(refuse(format!("{} takes no box out here", rows.label))),
    };
    let (count_at, n) = (rows.count_at, rows.rows.len());
    edited(form, bytes, |b| {
        put_u32(b, count_at, n - 1)?;
        b.drain(at..end);
        Ok(())
    })?;
    Ok(())
}
