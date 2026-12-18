//! A map's atmosphere, found where the client reads it so the edits of [`super`] write it: a `.wld`'s sky names and fog
//! distances (the bytes after its NPCs, `DecodeWorldEnvironment`), and an Episode 8 `.env` timeline's hours, light and
//! fog colours, light divisors, weather and blend time (`DecodeEnvironmentTimeline`, [`super::super::world_extras`]).
//!
//! Only values whose meaning the readers name are listed, so only they are written. The rest is shown read only:
//! - a `.wld`'s three colours: no reader says what the game does with them (and Episode 8 takes its colours from the
//!   `.env`);
//! - a `.env` record's third colour and its lighting values f0, f1, f2 and f5: the reader names them unused;
//! - a `.env` record's four sky names: each is stored after its length, so a new one would move every byte after it.
//!
//! Neither file holds seasons, and no reader of an old client's files reads any: there are none to edit.

use super::layout::{Column, Kind, List, Map, NameList};
use crate::error::Result;
use crate::legacy::Cursor;

const fn c(key: &'static str, label: &'static str, kind: Kind, at: usize) -> Column {
    Column {
        key,
        label,
        kind,
        at,
        known: true,
    }
}

use Kind::{F32, I32, U8};

/// A `.wld`'s fog: where it starts and where it hides everything, in world units.
const FOG: [Column; 2] = [c("start", "Fog start", F32, 0), c("end", "Fog end", F32, 4)];

/// A `.env` record's first part: its minute window as HHMM, the light colour and the fog colour (0..255 each).
const HOURS: [Column; 8] = [
    c("start", "From (HHMM)", I32, 0),
    c("end", "To (HHMM)", I32, 4),
    c("lightR", "Light red", I32, 8),
    c("lightG", "Light green", I32, 12),
    c("lightB", "Light blue", I32, 16),
    c("fogR", "Fog red", I32, 20),
    c("fogG", "Fog green", I32, 24),
    c("fogB", "Fog blue", I32, 28),
];

/// A `.env` record's part after its sky names: the light divisors (0..100), the weather state it is chosen in, the blend time.
const LIGHT: [Column; 4] = [
    c("world", "World light divisor", F32, 12),
    c("character", "Character light divisor", F32, 16),
    c("weather", "Weather (0 or 1)", U8, 24),
    c("blend", "Blend (ms)", I32, 25),
];

fn list(
    key: &'static str,
    label: &'static str,
    columns: &'static [Column],
    rows: Vec<usize>,
) -> List {
    List {
        key,
        label,
        columns,
        count_at: 0,
        rows,
        names: None,
        files: false,
    }
}

/// The three sky names at `r`: no count before them, so none is ever added.
fn sky(r: &mut Cursor<'_>) -> Result<NameList> {
    let first = r.at;
    r.take(3 * 256)?;
    Ok(NameList {
        key: "sky",
        label: "Sky (dome, lower cloud, upper cloud)",
        folder: None,
        count_at: first,
        slots: (0..3).map(|i| first + i * 256).collect(),
    })
}

/// A `.wld`'s bytes after its NPCs, as `DecodeWorldEnvironment` reads them: a field's sky names, the colours and fog,
/// and a dungeon's sky names only when bytes follow.
pub(super) fn world_tail(map: &mut Map, r: &mut Cursor<'_>, field: bool) -> Result<()> {
    if field {
        map.names.push(sky(r)?);
    }
    r.take(36)?;
    let fog = r.at;
    r.take(8)?;
    map.lists.push(list("fog", "Fog", &FOG, vec![fog]));
    if !field && r.left() > 0 {
        map.names.push(sky(r)?);
    }
    Ok(())
}

/// Where each record of a `.env` the reader read lies: its hours and colours, and its light after the sky names.
pub(super) fn env(bytes: &[u8]) -> Result<Map> {
    let mut r = Cursor::new(bytes, |_| "Environment timeline is truncated".into());
    r.at = 2;
    let count = r.u32()?;
    let (mut hours, mut light) = (Vec::new(), Vec::new());
    for _ in 0..count {
        hours.push(r.at);
        r.take(44)?;
        for _ in 0..4 {
            let length = r.u32()? as usize;
            r.take(length)?;
        }
        light.push(r.at);
        r.take(29)?;
    }
    let mut map = Map::default();
    map.lists.push(list("hours", "Time of day", &HOURS, hours));
    map.lists
        .push(list("light", "Light and weather", &LIGHT, light));
    Ok(map)
}

#[cfg(test)]
#[path = "atmosphere_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "atmosphere_tests.rs"]
mod tests;
