//! A `.mani` motion written: a file made from a motion, and a copy of a read file with named fields changed.
//!
//! The layout is the reader's (`world_extras.rs:50`; FORMAT_SPEC.md, "`.mani` motion"): one 108-byte record, every
//! field little-endian, in the order of [`ManiMotion`]. The client reads no count, signature or length, and no byte
//! after the record. A copy of a read file differs from it in the bytes of the fields changed alone: every other
//! byte is the byte it was read as, the ones after the record too. What is made is read again as the client reads it
//! before it is given.

use super::world_extras;
use crate::error::{FormatError, Result};
use crate::world::codec::Vec3;
use crate::world::scene::ManiMotion;

/// The bytes of the record, which is all of a motion file the client reads (`world_extras.rs:54` to
/// `world_extras.rs:75`: 20 reads).
pub const RECORD_BYTES: usize = 108;

/// Where the four bytes no client code reads lie (`world_extras.rs:60`). What they are for is not known: a file made
/// from a motion holds the motion's own, and a copy of a read file keeps the file's.
const UNUSED_AT: usize = 28;

/// One field of a read file, and what it is set to. The four bytes at 28, which no client code reads, have no change:
/// a copy keeps them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    /// Milliseconds between steps.
    Interval(i32),
    /// The swing is on when this is not 0.
    Swing(i32),
    SwingAxis(Vec3),
    SwingLimit(f32),
    SwingStep(f32),
    SwingPause(i32),
    /// The orbit is on when this is not 0.
    Orbit(i32),
    OrbitAxis(Vec3),
    OrbitStep(f32),
    OrbitRadius(f32),
    /// The spin is on when this is not 0.
    Spin(i32),
    SpinAxis(Vec3),
    SpinStep(f32),
    /// The move is on when this is not 0.
    MoveEnabled(u16),
    MovePause(u16),
    MoveDirection(Vec3),
    MoveSpeed(f32),
    MoveAcceleration(f32),
    MoveDistance(f32),
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

fn axis(v: Vec3) -> Vec<u8> {
    [v.x, v.y, v.z]
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect()
}

impl Change {
    /// Where the field lies in the record, and the bytes it is set to. Each offset is the sum of the reads before the
    /// field's own, which is the line named.
    fn place(self) -> (usize, Vec<u8>) {
        match self {
            // world_extras.rs:55, world_extras.rs:56
            Self::Interval(v) => (0, v.to_le_bytes().to_vec()),
            Self::Swing(v) => (4, v.to_le_bytes().to_vec()),
            // world_extras.rs:57
            Self::SwingAxis(v) => (8, axis(v)),
            // world_extras.rs:58, world_extras.rs:59
            Self::SwingLimit(v) => (20, v.to_le_bytes().to_vec()),
            Self::SwingStep(v) => (24, v.to_le_bytes().to_vec()),
            // 28 is the field no client code reads (world_extras.rs:60). world_extras.rs:61, world_extras.rs:62
            Self::SwingPause(v) => (32, v.to_le_bytes().to_vec()),
            Self::Orbit(v) => (36, v.to_le_bytes().to_vec()),
            // world_extras.rs:63
            Self::OrbitAxis(v) => (40, axis(v)),
            // world_extras.rs:64, world_extras.rs:65
            Self::OrbitStep(v) => (52, v.to_le_bytes().to_vec()),
            Self::OrbitRadius(v) => (56, v.to_le_bytes().to_vec()),
            // world_extras.rs:66
            Self::Spin(v) => (60, v.to_le_bytes().to_vec()),
            // world_extras.rs:67
            Self::SpinAxis(v) => (64, axis(v)),
            // world_extras.rs:68
            Self::SpinStep(v) => (76, v.to_le_bytes().to_vec()),
            // world_extras.rs:69, world_extras.rs:70: two 16-bit numbers
            Self::MoveEnabled(v) => (80, v.to_le_bytes().to_vec()),
            Self::MovePause(v) => (82, v.to_le_bytes().to_vec()),
            // world_extras.rs:71
            Self::MoveDirection(v) => (84, axis(v)),
            // world_extras.rs:72, world_extras.rs:73, world_extras.rs:74
            Self::MoveSpeed(v) => (96, v.to_le_bytes().to_vec()),
            Self::MoveAcceleration(v) => (100, v.to_le_bytes().to_vec()),
            Self::MoveDistance(v) => (104, v.to_le_bytes().to_vec()),
        }
    }

    /// Whether every float of the change is a finite number. The client checks none; the rule is the studio's own
    /// (see [`with`]).
    fn finite(self) -> bool {
        match self {
            Self::SwingAxis(v)
            | Self::OrbitAxis(v)
            | Self::SpinAxis(v)
            | Self::MoveDirection(v) => [v.x, v.y, v.z].iter().all(|f| f.is_finite()),
            Self::SwingLimit(v)
            | Self::SwingStep(v)
            | Self::OrbitStep(v)
            | Self::OrbitRadius(v)
            | Self::SpinStep(v)
            | Self::MoveSpeed(v)
            | Self::MoveAcceleration(v)
            | Self::MoveDistance(v) => v.is_finite(),
            Self::Interval(_)
            | Self::Swing(_)
            | Self::SwingPause(_)
            | Self::Orbit(_)
            | Self::Spin(_)
            | Self::MoveEnabled(_)
            | Self::MovePause(_) => true,
        }
    }
}

/// The motion `bytes` hold, read as the client reads it.
pub fn read(bytes: &[u8]) -> Result<ManiMotion> {
    world_extras::mani(bytes)
}

/// The record of `motion`: its fields in the reader's order (`world_extras.rs:54` to `world_extras.rs:75`), each
/// number to the bit.
pub fn record(motion: &ManiMotion) -> [u8; RECORD_BYTES] {
    let m = motion;
    let fields = [
        Change::Interval(m.interval),
        Change::Swing(m.swing),
        Change::SwingAxis(m.swing_axis),
        Change::SwingLimit(m.swing_limit),
        Change::SwingStep(m.swing_step),
        Change::SwingPause(m.swing_pause),
        Change::Orbit(m.orbit),
        Change::OrbitAxis(m.orbit_axis),
        Change::OrbitStep(m.orbit_step),
        Change::OrbitRadius(m.orbit_radius),
        Change::Spin(m.spin),
        Change::SpinAxis(m.spin_axis),
        Change::SpinStep(m.spin_step),
        Change::MoveEnabled(m.move_enabled),
        Change::MovePause(m.move_pause),
        Change::MoveDirection(m.move_direction),
        Change::MoveSpeed(m.move_speed),
        Change::MoveAcceleration(m.move_acceleration),
        Change::MoveDistance(m.move_distance),
    ];
    let mut out = [0u8; RECORD_BYTES];
    for field in fields {
        let (at, value) = field.place();
        out[at..at + value.len()].copy_from_slice(&value);
    }
    out[UNUSED_AT..UNUSED_AT + 4].copy_from_slice(&m.unused_11c.to_le_bytes());
    out
}

/// `motion` as a `.mani`: its 108-byte record and nothing else, which is all the client reads. Every number is
/// written to the bit, so a file's own motion is written as the file's first 108 bytes. What is made is read again
/// as the client reads it, and must be `motion` to the bit.
pub fn write(motion: &ManiMotion) -> Result<Vec<u8>> {
    let out = record(motion).to_vec();
    if record(&read(&out)?) != out[..] {
        return Err(refuse(
            "The motion would not be read by the client as it is: nothing was made",
        ));
    }
    Ok(out)
}

/// A copy of the motion file `bytes` with each of `changes` made: the same bytes but those of the fields named.
/// A float that is no number or is an infinity is written only where the file holds those very bits already, so a
/// field read is written back as it was. Refused, with nothing made, when `bytes` do not read as a motion, a field is
/// named twice, or a change holds such a float the file does not. The copy is read again as the client reads it: it
/// must read each changed field as its new value, and differ from `bytes` in those fields' bytes alone.
pub fn with(bytes: &[u8], changes: &[Change]) -> Result<Vec<u8>> {
    read(bytes)?;
    let mut out = bytes.to_vec();
    let mut owned = [false; RECORD_BYTES];
    for change in changes {
        let (at, value) = change.place();
        let field = at..at + value.len();
        if !change.finite() && bytes[field.clone()] != value[..] {
            return Err(refuse(format!(
                "A motion's numbers are finite: {change:?} is not written"
            )));
        }
        if owned[field.clone()].contains(&true) {
            return Err(refuse(format!(
                "A field of the motion is changed twice ({change:?}): nothing was made"
            )));
        }
        owned[field.clone()].fill(true);
        out[field].copy_from_slice(&value);
    }
    // What the client reads of the copy, written as a record again, is the record wanted: the file's own bytes in
    // every field left alone, the new ones in each field changed.
    let after = record(&read(&out)?);
    let same = out.len() == bytes.len()
        && out[RECORD_BYTES..] == bytes[RECORD_BYTES..]
        && (0..RECORD_BYTES).all(|i| after[i] == out[i] && (owned[i] || out[i] == bytes[i]))
        && changes.iter().all(|change| {
            let (at, value) = change.place();
            after[at..at + value.len()] == value[..]
        });
    if !same {
        return Err(refuse(
            "The motion's copy does not read as the motion with its changes alone: nothing was made",
        ));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "mani_write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "mani_write_tests.rs"]
mod tests;
