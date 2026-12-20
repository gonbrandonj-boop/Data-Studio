//! A row added after the last of a `.wld`'s effects, music zones or ambient sounds: the library's effect sequences,
//! music and sounds placed on the map. Nothing names these rows by their index (a sound zone names sound *names*, not
//! sound rows), and a new row only goes after the last, so no index moves. A music or sound name the list does not
//! hold yet goes after its last name, as [`super::add_place`] adds a model's. Every edit is read again by the client's
//! reader; a refused one changes nothing.

use super::{Form, check_name, edited, map, put_u32, refuse, row_of, slot, slot_text, word};
use crate::error::Result;

/// One effect row: a placement (36 bytes) and its sequence.
const EFFECT_ROW: usize = 40;

/// Takes effect `row` out of the world; the rows after it move up by one, and every other byte stays. The game keeps
/// no effect by its row: Episode 6's `Game.exe` reads each row (0x45b5d0 to 0x45b65f) and makes its sequence's
/// particle systems at once (0x459350), which it keeps in one list and in a grid by where they stand (0x4587b0), so
/// a row taken out takes its own systems with it and nothing else. The other episodes' games were not read.
pub fn remove_effect(episode8: bool, bytes: &mut Vec<u8>, row: usize) -> Result<()> {
    let form = Form::World { episode8 };
    let before = map(form, bytes)?;
    let rows = before.list("effects")?;
    let at = row_of(rows, row)?;
    let (count_at, n) = (rows.count_at, rows.rows.len());
    edited(form, bytes, |b| {
        put_u32(b, count_at, n - 1)?;
        b.drain(at..at + EFFECT_ROW);
        Ok(())
    })?;
    Ok(())
}

/// The lists a row is added to here.
pub const ADDED_LISTS: [&str; 3] = ["effects", "music", "sounds"];

/// A new sound's radius when no row is copied: shortcut: a plain value, typed or resized after; upgrade to a measured
/// typical radius once the shipped maps are counted.
const SOUND_RADIUS: f32 = 10.0;
/// A new music zone's half side and its height below and above the place, when no row is copied.
const MUSIC_HALF: f32 = 32.0;
const MUSIC_BELOW: f32 = 50.0;
const MUSIC_ABOVE: f32 = 200.0;

fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(word(bytes, at))
}

fn put_f32s(row: &mut [u8], at: usize, values: &[f32]) {
    for (k, v) in values.iter().enumerate() {
        row[at + k * 4..at + k * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
}

/// Adds a row after the last of `list` (`effects`, `music` or `sounds`) at `place` (position, forward, up; music and
/// sounds take its position only). `name`: an effect's sequence as a decimal number, or the music's or sound's name.
/// `like`: a row of the list whose other values (a sound's radius, a zone's size, height, angle and value) the new
/// one copies. The new row's index, and whether a name was added.
pub fn add_row(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    name: &[u8],
    place: [f32; 9],
    like: Option<usize>,
) -> Result<(usize, bool)> {
    let form = Form::World { episode8 };
    if place.iter().any(|v| !v.is_finite()) {
        return Err(refuse("A place is given as numbers only"));
    }
    let before = map(form, bytes)?;
    let rows = before.list(list)?;
    let width = match list {
        "effects" => EFFECT_ROW,
        "music" => 36,
        "sounds" => 20,
        _ => {
            return Err(refuse(format!(
                "{} takes no new row here: only effects, music zones and sounds do",
                rows.label
            )));
        }
    };
    let like = match like {
        Some(k) => Some(
            *(rows.rows.get(k))
                .ok_or_else(|| refuse(format!("{} has no row {}", rows.label, k + 1)))?,
        ),
        None => None,
    };
    let mut row = vec![0u8; width];
    if let Some(at) = like {
        row.copy_from_slice(&bytes[at..at + width]);
    }
    let [x, y, z, ..] = place;
    // The name's index, the name list's key, and whether it is new.
    let mut named: Option<(&'static str, usize, bool)> = None;
    match list {
        "effects" => {
            let text = std::str::from_utf8(name).unwrap_or_default().trim();
            let sequence: i32 = text.parse().ok().filter(|s: &i32| *s >= 0).ok_or_else(|| {
                refuse(format!(
                    "An effect is placed by its sequence's number, not {text:?}"
                ))
            })?;
            put_f32s(&mut row, 0, &place);
            row[36..40].copy_from_slice(&sequence.to_le_bytes());
        }
        _ => {
            check_name(name, false)?;
            if name.is_empty() {
                return Err(refuse("A music or sound row needs its file's name"));
            }
            let key = if list == "music" { "music" } else { "sounds" };
            let names = before.name_list(key)?;
            let found =
                (names.slots.iter()).position(|&s| slot_text(bytes, s).eq_ignore_ascii_case(name));
            named = Some((key, found.unwrap_or(names.slots.len()), found.is_none()));
            let index = u32::try_from(found.unwrap_or(names.slots.len()))
                .map_err(|_| refuse("too many"))?;
            if list == "sounds" {
                row[0..4].copy_from_slice(&index.to_le_bytes());
                put_f32s(&mut row, 4, &[x, y, z]);
                if like.is_none() {
                    put_f32s(&mut row, 16, &[SOUND_RADIUS]);
                }
            } else {
                // The copied box keeps its size and heights, centred on the place.
                let (half_x, half_z, low, high) = match like {
                    Some(at) => {
                        let f = |k: usize| f32_at(bytes, at + k * 4);
                        ((f(3) - f(0)) / 2.0, (f(5) - f(2)) / 2.0, f(1), f(4))
                    }
                    None => (MUSIC_HALF, MUSIC_HALF, y - MUSIC_BELOW, y + MUSIC_ABOVE),
                };
                put_f32s(
                    &mut row,
                    0,
                    &[x - half_x, low, z - half_z, x + half_x, high, z + half_z],
                );
                row[28..32].copy_from_slice(&index.to_le_bytes());
            }
        }
    }
    let (rows_at, rows_n) = (rows.count_at, rows.rows.len());
    let new_name = named.and_then(|(key, _, new)| new.then_some(key));
    let names_at = match new_name {
        Some(key) => {
            let n = before.name_list(key)?;
            Some((n.count_at, n.slots.len()))
        }
        None => None,
    };
    edited(form, bytes, |b| {
        // The row first: the names come before the rows, so their offsets stay.
        b.splice(
            rows_at + 4 + rows_n * width..rows_at + 4 + rows_n * width,
            row,
        );
        put_u32(b, rows_at, rows_n + 1)?;
        if let Some((at, n)) = names_at {
            b.splice(at + 4 + n * 256..at + 4 + n * 256, slot(name));
            put_u32(b, at, n + 1)?;
        }
        Ok(())
    })?;
    Ok((rows_n, new_name.is_some()))
}
