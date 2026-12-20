//! A map's atmosphere, found where the client reads it so the edits of [`super`] write it: a `.wld`'s sky names and fog
//! distances (the bytes after its NPCs, `DecodeWorldEnvironment`), and an Episode 8 `.env` timeline's hours, light and
//! fog colours, light divisors, weather and blend time (`DecodeEnvironmentTimeline`, [`super::super::world_extras`]).
//!
//! Only values whose meaning is known are listed, so only they are written. The rest is shown read only:
//! - a `.wld`'s first two colours: the Episode 6 game reads them and nothing it draws uses them (see [`FOG_COLOUR`];
//!   Episode 8 takes its colours from the `.env`);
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

/// A `.wld`'s fog: where it starts and where it hides everything, in world units. The Episode 6 game reads both into
/// one scratch value and uses neither (`Game.exe` sha256 59837bdf...3d3f, 0x45ba29 and 0x45ba39): its fog distances
/// are the player's own setting (150 to 200, 200 to 300 or 200 to 400, 0x40600b).
const FOG: [Column; 2] = [c("start", "Fog start", F32, 0), c("end", "Fog end", F32, 4)];

/// The third of a `.wld`'s three colours: red, green and blue, each 0 to 255 as a float. The Episode 6 game makes it
/// the fog's colour (the same `Game.exe`: read at 0x45b9cc into the sky's colours, set as FOGCOLOR at 0x57f894). The
/// first colour is turned into 0 or 1 a channel and the second packed into a colour, and nothing reads either
/// (0x45b7a4, 0x45b91d).
const FOG_COLOUR: [Column; 3] = [
    c("red", "Fog red", F32, 0),
    c("green", "Fog green", F32, 4),
    c("blue", "Fog blue", F32, 8),
];
/// Where the third colour starts in the 36 bytes of the three.
const THIRD_COLOUR: usize = 24;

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
    // A row here is its columns and no more: what lies between two rows belongs to neither.
    let span = (columns.iter())
        .map(|c| c.at + super::proof::width(c.kind))
        .max()
        .unwrap_or(0);
    List {
        key,
        label,
        columns,
        count_at: 0,
        ends: rows.iter().map(|r| r + span).collect(),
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
    let colours = r.at;
    r.take(36)?;
    map.lists.push(list(
        "fogColour",
        "Fog colour",
        &FOG_COLOUR,
        vec![colours + THIRD_COLOUR],
    ));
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
