//! A `.wtr` water layout written: a copy of one with another tile size, colour, frame time or frame name, with a
//! frame added after its last or its last frame taken away.
//!
//! The layout is the reader's (`world_extras.rs:21`; FORMAT_SPEC.md, "`.wtr` water layout"): the tile size, the
//! colour, the frame time and the frame count, four little-endian bytes each, then one 256-byte name for each frame.
//! A copy differs from what it was made from in the bytes of what was changed alone: every other byte is the byte it
//! was read as, the ones after the last name too, which the client does not read. The file a copy is made from is
//! never written, and each copy is read again as the client reads it before it is given.

use std::ops::Range;

use super::world_extras;
use crate::error::{FormatError, Result};
use crate::world::scene::WaterLayout;

/// The smallest and largest tile size written: world units a texture covers before it repeats. The client divides
/// 1024 by it for the water's texture coordinates, so it is never 0; a field is at most 2048 across.
pub const TILE_LEAST: f32 = 0.01;
pub const TILE_MOST: f32 = 100_000.0;

/// The most frames a layout holds: the reader refuses a count past it (`world_extras.rs:24`).
pub const FRAMES_MOST: usize = 0x10000;
/// The bytes of a frame's name: the client reads 256 into `char name[257]` and takes them to the first NUL, so a
/// name fills its place or ends before it (`world_extras.rs:29`, `world_extras.rs:31`).
pub const NAME_BYTES: usize = 256;

/// Where the tile size lies in the file, and its length (`world_extras.rs:23`, the first of the four).
const TILE_AT: usize = 0;
const TILE_BYTES: usize = 4;
/// Where the colour (`0xAARRGGBB`), the frame time and the frame count lie, four bytes each
/// (`world_extras.rs:23`, the second, third and fourth).
const COLOR_AT: usize = 4;
const INTERVAL_AT: usize = 8;
const COUNT_AT: usize = 12;
/// Where the first name lies; each next one is [`NAME_BYTES`] on (`world_extras.rs:28`, `world_extras.rs:31`).
const NAMES_AT: usize = 16;

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

/// The layout `bytes` hold, read as the client reads it.
pub fn read(bytes: &[u8]) -> Result<WaterLayout> {
    world_extras::water(bytes)
}

/// How many bytes of `bytes` the client reads: the header and the names. A layout holds no more than these in the
/// clients seen, and a copy keeps any that follow.
pub fn read_length(bytes: &[u8]) -> Result<usize> {
    Ok(NAMES_AT + read(bytes)?.textures.len() * NAME_BYTES)
}

/// Refuses a tile size the studio does not write.
pub fn check_tile(tile: f32) -> Result<()> {
    if !tile.is_finite() || !(TILE_LEAST..=TILE_MOST).contains(&tile) {
        return Err(refuse(format!(
            "A water texture covers {TILE_LEAST} to {TILE_MOST} world units; {tile} is not written"
        )));
    }
    Ok(())
}

/// Refuses a frame's name its place cannot hold as it is: one longer than [`NAME_BYTES`], or with a NUL in it, which
/// would be read as the bytes before the NUL. The reader checks a name for nothing else (`world_extras.rs:31`), so
/// nothing else is refused: an empty name keeps its place in the frame count.
pub fn check_name(name: &[u8]) -> Result<()> {
    if name.len() > NAME_BYTES || name.contains(&0) {
        return Err(refuse(format!(
            "A water frame's name holds at most {NAME_BYTES} bytes and no NUL"
        )));
    }
    Ok(())
}

/// `name` as the client reads it once it is in a layout: a name of three or more bytes has `dds` for its last three,
/// whatever they were written as (`world_extras.rs:33`).
pub fn name_as_read(name: &[u8]) -> Vec<u8> {
    let mut read = name.to_vec();
    if read.len() >= 3 {
        read.truncate(read.len() - 3);
        read.extend_from_slice(b"dds");
    }
    read
}

/// A copy of the layout `bytes` with the tile size `tile`: the same bytes but the first four. Refused, with nothing
/// made, when `bytes` do not read as a layout or `tile` is not one the studio writes; what is made is read again as
/// the client reads it, and must differ from `bytes` in the tile size alone.
pub fn with_tile(bytes: &[u8], tile: f32) -> Result<Vec<u8>> {
    let before = read(bytes)?;
    check_tile(tile)?;
    let mut out = bytes.to_vec();
    out[TILE_AT..TILE_AT + TILE_BYTES].copy_from_slice(&tile.to_le_bytes());
    let after = read(&out)?;
    let same = after.color == before.color
        && after.interval == before.interval
        && after.textures == before.textures
        && out[TILE_BYTES..] == bytes[TILE_BYTES..];
    if !same || after.tile.to_bits() != tile.to_bits() {
        return Err(refuse(
            "The water layout's copy does not read as the layout with the new tile size alone",
        ));
    }
    Ok(out)
}

/// A copy of the layout `bytes` with the colour `color` (`0xAARRGGBB`): the same bytes but bytes 4 to 8. The reader
/// checks a colour for nothing (`world_extras.rs:23`), so every value is written. Refused, with nothing made, when
/// `bytes` do not read as a layout.
pub fn with_color(bytes: &[u8], color: u32) -> Result<Vec<u8>> {
    let mut wanted = read(bytes)?;
    wanted.color = color;
    let mut out = bytes.to_vec();
    out[COLOR_AT..COLOR_AT + 4].copy_from_slice(&color.to_le_bytes());
    checked(bytes, out, &wanted, &[(COLOR_AT..COLOR_AT + 4, 4)])
}

/// A copy of the layout `bytes` with the frame time `interval`: the same bytes but bytes 8 to 12. The reader checks it
/// for nothing (`world_extras.rs:23`), so every value is written; what the game does with one of 0 or less is not
/// known. Refused, with nothing made, when `bytes` do not read as a layout.
pub fn with_interval(bytes: &[u8], interval: i32) -> Result<Vec<u8>> {
    let mut wanted = read(bytes)?;
    wanted.interval = interval;
    let mut out = bytes.to_vec();
    out[INTERVAL_AT..INTERVAL_AT + 4].copy_from_slice(&interval.to_le_bytes());
    checked(bytes, out, &wanted, &[(INTERVAL_AT..INTERVAL_AT + 4, 4)])
}

/// A copy of the layout `bytes` with `name` for its frame `frame` (0 the first): the same bytes but that name's 256,
/// which are `name` and then zeros. A frame that has the name already keeps its 256 bytes as they are, with whatever
/// lies after its NUL. Refused, with nothing made, when `bytes` do not read as a layout, it has no such frame or
/// [`check_name`] refuses `name`. The copy reads `name` as [`name_as_read`] gives it.
pub fn with_name(bytes: &[u8], frame: usize, name: &[u8]) -> Result<Vec<u8>> {
    let mut wanted = read(bytes)?;
    let frames = wanted.textures.len();
    if frame >= frames {
        return Err(refuse(format!(
            "The water layout has {frames} frames: it has no frame {}",
            frame + 1
        )));
    }
    check_name(name)?;
    let at = NAMES_AT + frame * NAME_BYTES;
    let mut out = bytes.to_vec();
    if stored(&bytes[at..at + NAME_BYTES]) != name {
        out[at..at + NAME_BYTES].copy_from_slice(&slot(name));
    }
    wanted.textures[frame] = name_as_read(name);
    checked(bytes, out, &wanted, &[(at..at + NAME_BYTES, NAME_BYTES)])
}

/// A copy of the layout `bytes` with one more frame after its last, named `name`: the frame count one more, and the
/// name's 256 bytes (`name`, then zeros) put after the last name, before any byte that followed it. Refused, with
/// nothing made, when `bytes` do not read as a layout, it holds [`FRAMES_MOST`] frames already or [`check_name`]
/// refuses `name`.
pub fn with_frame_added(bytes: &[u8], name: &[u8]) -> Result<Vec<u8>> {
    let mut wanted = read(bytes)?;
    let frames = wanted.textures.len();
    if frames >= FRAMES_MOST {
        return Err(refuse(format!(
            "A water layout holds at most {FRAMES_MOST} frames"
        )));
    }
    check_name(name)?;
    let end = NAMES_AT + frames * NAME_BYTES;
    let mut out = bytes.to_vec();
    out.splice(end..end, slot(name));
    out[COUNT_AT..COUNT_AT + 4].copy_from_slice(&count_bytes(frames + 1)?);
    wanted.textures.push(name_as_read(name));
    let changed = [(COUNT_AT..COUNT_AT + 4, 4), (end..end, NAME_BYTES)];
    checked(bytes, out, &wanted, &changed)
}

/// A copy of the layout `bytes` without its last frame: the frame count one less, and the last name's 256 bytes taken
/// out, any byte that followed them kept after the name before. Refused, with nothing made, when `bytes` do not read
/// as a layout or it has no frame.
pub fn without_last_frame(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut wanted = read(bytes)?;
    if wanted.textures.pop().is_none() {
        return Err(refuse("The water layout has no frame to take away"));
    }
    let frames = wanted.textures.len();
    let last = NAMES_AT + frames * NAME_BYTES;
    let mut out = bytes.to_vec();
    out.drain(last..last + NAME_BYTES);
    out[COUNT_AT..COUNT_AT + 4].copy_from_slice(&count_bytes(frames)?);
    let changed = [(COUNT_AT..COUNT_AT + 4, 4), (last..last + NAME_BYTES, 0)];
    checked(bytes, out, &wanted, &changed)
}

/// The frame count as the file holds it: a signed 32-bit number (`world_extras.rs:23`).
fn count_bytes(frames: usize) -> Result<[u8; 4]> {
    let count = i32::try_from(frames)
        .map_err(|_| refuse(format!("A water layout holds at most {FRAMES_MOST} frames")))?;
    Ok(count.to_le_bytes())
}

/// The name a 256-byte place holds: its bytes to the first NUL (`world_extras.rs:32`), before the client's `dds`.
fn stored(place: &[u8]) -> &[u8] {
    &place[..place.iter().position(|&b| b == 0).unwrap_or(place.len())]
}

/// A 256-byte place holding `name`: its bytes, then zeros. `name` has passed [`check_name`].
fn slot(name: &[u8]) -> [u8; NAME_BYTES] {
    let mut out = [0u8; NAME_BYTES];
    out[..name.len()].copy_from_slice(name);
    out
}

/// Whether `out` is `bytes` everywhere but in `changed`: each a stretch of `bytes`, in file order, and how many bytes
/// of `out` stand in its place.
pub(super) fn kept(bytes: &[u8], out: &[u8], changed: &[(Range<usize>, usize)]) -> bool {
    let (mut old, mut new) = (0, 0);
    for (stretch, made) in changed {
        let Some(same) = stretch.start.checked_sub(old) else {
            return false;
        };
        if bytes.get(old..stretch.start) != out.get(new..new + same) || stretch.end > bytes.len() {
            return false;
        }
        old = stretch.end;
        new += same + made;
    }
    out.get(new..).is_some_and(|rest| rest == &bytes[old..])
}

/// `out`, when the client reads it as `wanted` to the bit and it is `bytes` everywhere but in `changed`.
fn checked(
    bytes: &[u8],
    out: Vec<u8>,
    wanted: &WaterLayout,
    changed: &[(Range<usize>, usize)],
) -> Result<Vec<u8>> {
    let after = read(&out)?;
    let same = after.tile.to_bits() == wanted.tile.to_bits()
        && after.color == wanted.color
        && after.interval == wanted.interval
        && after.textures == wanted.textures
        && kept(bytes, &out, changed);
    if !same {
        return Err(refuse(
            "The water layout's copy does not read as the layout with the one change alone: nothing was made",
        ));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "water_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "water_write_tests.rs"]
mod tests;
