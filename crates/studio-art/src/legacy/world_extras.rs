//! The small world files: a `.wtr` water layout, a `.mani` motion and an EP8 `.env` timeline, read
//! as the game client reads them into the [`WaterLayout`], [`ManiMotion`] and [`EnvironmentPhases`] values.
//! Each count is held to its limit or to the bytes left before anything is made for it.

use super::Cursor;
use crate::error::{FormatError, Result};
use crate::world::codec::Vec3;
use crate::world::scene::{EnvironmentPhase, EnvironmentPhases, ManiMotion, WaterLayout};

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

fn vec3(r: &mut Cursor<'_>) -> Result<Vec3> {
    let [x, y, z] = r.vec3()?;
    Ok(Vec3 { x, y, z })
}

/// A water layout read as the game reads it. Bytes after the
/// last name are not read, as the client does not read them.
pub(super) fn water(bytes: &[u8]) -> Result<WaterLayout> {
    let mut r = Cursor::new(bytes, |_| "Original water file is truncated".into());
    let (tile, color, interval, count) = (r.f32()?, r.u32()?, r.i32()?, r.i32()?);
    if !tile.is_finite() || tile == 0.0 || !(0..=0x10000).contains(&count) {
        return Err(refuse("Original water file has an invalid header"));
    }
    let mut textures = Vec::new();
    for _ in 0..count {
        // `char name[257]{}` read 256 bytes, taken to the first NUL; a name of three or more bytes ends in
        // "dds"; an empty one keeps its place in the frame count.
        let raw = r.take(256)?;
        let mut name = raw[..raw.iter().position(|&b| b == 0).unwrap_or(256)].to_vec();
        if name.len() >= 3 {
            let keep = name.len() - 3;
            name.truncate(keep);
            name.extend_from_slice(b"dds");
        }
        textures.push(name);
    }
    Ok(WaterLayout {
        tile,
        color,
        interval,
        textures,
    })
}

/// A mani motion: one
/// 108-byte record in file order. Bytes after it are not read, as the client does not read them.
pub(super) fn mani(bytes: &[u8]) -> Result<ManiMotion> {
    // `AnimationReader::Get`: the words name where the short field starts.
    let mut r = Cursor::new(bytes, |at| format!("Truncated animated model at {at}"));
    let r = &mut r;
    Ok(ManiMotion {
        interval: r.i32()?,
        swing: r.i32()?,
        swing_axis: vec3(r)?,
        swing_limit: r.f32()?,
        swing_step: r.f32()?,
        unused_11c: r.f32()?,
        swing_pause: r.i32()?,
        orbit: r.i32()?,
        orbit_axis: vec3(r)?,
        orbit_step: r.f32()?,
        orbit_radius: r.f32()?,
        spin: r.i32()?,
        spin_axis: vec3(r)?,
        spin_step: r.f32()?,
        move_enabled: r.u16()?,
        move_pause: r.u16()?,
        move_direction: vec3(r)?,
        move_speed: r.f32()?,
        move_acceleration: r.f32()?,
        move_distance: r.f32()?,
    })
}

/// `EnvironmentMaximumRecords` and `EnvironmentMaximumSkyNameBytes`.
const MAXIMUM_RECORDS: u32 = 64;
const MAXIMUM_SKY_NAME: u32 = 4096;

/// `DecodeTime`: HHMM to minutes of the day.
fn time(value: i32) -> Result<u16> {
    if value < 0 || value / 100 > 23 || value % 100 > 59 {
        return Err(refuse(format!(
            "Environment timeline has an invalid time {value}"
        )));
    }
    Ok((value / 100 * 60 + value % 100) as u16)
}

/// One record of `DecodeEnvironmentTimeline`.
fn phase(r: &mut Cursor<'_>) -> Result<EnvironmentPhase> {
    let start_minute = time(r.i32()?)?;
    let end_minute = time(r.i32()?)?;
    let mut colors = Vec::with_capacity(9);
    for _ in 0..9 {
        // EnvColor.ReadChannel: 0..255.
        let value = r.i32()?;
        let channel = u8::try_from(value)
            .map_err(|_| refuse("Environment timeline has an invalid colour channel"))?;
        colors.push(channel);
    }
    let mut sky_names = Vec::with_capacity(4);
    for _ in 0..4 {
        // EnvRecord.ReadSkyName: at most 4096 bytes, and no more than remain.
        let length = r.u32()?;
        if length > MAXIMUM_SKY_NAME {
            return Err(refuse("Environment timeline sky name exceeds 4096 bytes"));
        }
        sky_names.push(r.take(length as usize)?.to_vec());
    }
    let mut lighting = Vec::with_capacity(6);
    for _ in 0..6 {
        // EnvRecord.ValidateLighting: finite, 0..100.
        let value = r.f32()?;
        if !value.is_finite() || !(0.0..=100.0).contains(&value) {
            return Err(refuse("Environment timeline has an invalid lighting value"));
        }
        lighting.push(value);
    }
    let weather = r.take(1)?[0] != 0;
    let transition = u32::try_from(r.i32()?)
        .map_err(|_| refuse("Environment timeline has a negative transition"))?;
    Ok(EnvironmentPhase {
        start_minute,
        end_minute,
        colors,
        sky_names,
        lighting,
        weather,
        transition_milliseconds: transition,
    })
}

/// An environment timeline.
pub(super) fn env(bytes: &[u8]) -> Result<EnvironmentPhases> {
    // Env.Read: at least 6 bytes, then 'V', '2'.
    if bytes.len() < 6 || !bytes.starts_with(b"V2") {
        return Err(refuse("Environment timeline lacks the V2 header"));
    }
    let mut r = Cursor::new(bytes, |_| "Environment timeline is truncated".into());
    r.at = 2;
    let count = r.u32()?;
    if count == 0 || count > MAXIMUM_RECORDS {
        return Err(refuse(format!(
            "Environment timeline has an invalid record count {count}"
        )));
    }
    let records = (0..count).map(|_| phase(&mut r)).collect::<Result<_>>()?;
    if r.at != bytes.len() {
        return Err(refuse(format!(
            "Environment timeline has {} trailing bytes",
            bytes.len() - r.at
        )));
    }
    Ok(EnvironmentPhases { records })
}
