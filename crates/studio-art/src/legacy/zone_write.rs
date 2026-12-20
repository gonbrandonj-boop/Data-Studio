//! Edits of `TacticsZone.zon`: a zone's map, corners, heights and the other values
//! `ParseTacticsZones` reads, and its tail, which the client
//! reads and discards: shown and edited as the text it holds. Zones keep their count and order. The edits
//! themselves are [`super::world_write`]'s.

use super::world_write::{Column, Kind, List, Map, refuse};
use crate::error::Result;

const fn c(key: &'static str, label: &'static str, kind: Kind, at: usize) -> Column {
    Column {
        key,
        label,
        kind,
        at,
        known: true,
    }
}

use Kind::{F32, Tail, U8, U16};

/// A version 3 or later record: type, restricted, flag, four corners, low, high, map, tail.
const LATER: [Column; 19] = [
    c("type", "Type", U8, 0),
    c("restricted", "Restricted", U8, 1),
    c("flag", "Flag", U8, 2),
    c("x1", "Corner 1 X", F32, 3),
    c("y1", "Corner 1 Y", F32, 7),
    c("z1", "Corner 1 Z", F32, 11),
    c("x2", "Corner 2 X", F32, 15),
    c("y2", "Corner 2 Y", F32, 19),
    c("z2", "Corner 2 Z", F32, 23),
    c("x3", "Corner 3 X", F32, 27),
    c("y3", "Corner 3 Y", F32, 31),
    c("z3", "Corner 3 Z", F32, 35),
    c("x4", "Corner 4 X", F32, 39),
    c("y4", "Corner 4 Y", F32, 43),
    c("z4", "Corner 4 Z", F32, 47),
    c("low", "Low", F32, 51),
    c("high", "High", F32, 55),
    c("map", "Map", U16, 59),
    Column {
        known: false,
        ..c("text", "Text", Tail, 61)
    },
];

/// A version 2 or earlier record: type, restricted, two corners, map, tail.
const EARLIER: [Column; 10] = [
    c("type", "Type", U8, 0),
    c("restricted", "Restricted", U8, 1),
    c("x1", "Corner 1 X", F32, 2),
    c("y1", "Corner 1 Y", F32, 6),
    c("z1", "Corner 1 Z", F32, 10),
    c("x2", "Corner 2 X", F32, 14),
    c("y2", "Corner 2 Y", F32, 18),
    c("z2", "Corner 2 Z", F32, 22),
    c("map", "Map", U16, 26),
    Column {
        known: false,
        ..c("text", "Text", Tail, 28)
    },
];

fn u32_at(bytes: &[u8], at: usize) -> Result<usize> {
    let b = bytes
        .get(at..at + 4)
        .ok_or_else(|| refuse("Truncated TacticsZone.zon"))?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// Where each zone lies, as `ParseTacticsZones` reads them (which must read the file).
pub(super) fn walk(bytes: &[u8]) -> Result<Map> {
    let version = u32_at(bytes, 0)?;
    let count = i32::from_le_bytes(
        bytes
            .get(4..8)
            .and_then(|b| b.try_into().ok())
            .unwrap_or_default(),
    )
    .max(0);
    let columns: &'static [Column] = if version > 2 { &LATER } else { &EARLIER };
    let tail = columns[columns.len() - 1].at;
    let mut rows = Vec::new();
    let mut at = 8;
    for _ in 0..count {
        rows.push(at);
        at += tail + 4 + u32_at(bytes, at + tail)?;
    }
    Ok(Map {
        lists: vec![List {
            key: "zones",
            label: "Zones",
            columns,
            ends: (rows.iter().skip(1).copied())
                .chain(std::iter::once(at))
                .take(rows.len())
                .collect(),
            rows,
            count_at: 4,
            names: None,
            files: false,
        }],
        names: Vec::new(),
        heights: None,
        doors: Vec::new(),
    })
}

/// The game reads a zone's text into 256 bytes of its stack and never checks the length: ps0032 0x63D75E-0x63D779 (the
/// buffer's 256 bytes end at the stack guard), EP4 0x4375FB-0x43760B, EP5 0x4394FB-0x43950B, EP6 0x442151-0x442161.
/// All 256 fit: no loader writes a zero after the text (ps0032 0x6C2930 copies only the bytes asked for, the others call
/// the C library's `_read`) or uses the text again.
pub const MAXIMUM_TEXT: usize = 256;

/// A zone's tail at `at` (its u32 size, then its bytes) made `text`: only this record's length changes. A text the game
/// has no room for is refused, but one the file holds already may stay or get shorter.
pub(super) fn set_tail(bytes: &mut Vec<u8>, at: usize, text: &[u8]) -> Result<()> {
    let old = u32_at(bytes, at)?;
    if text.len() > MAXIMUM_TEXT.max(old) {
        return Err(refuse(format!(
            "A zone's text holds at most {MAXIMUM_TEXT} bytes; this one holds {}. The game has no room for more and \
             can crash. Make it shorter.",
            text.len()
        )));
    }
    let size = u32::try_from(text.len()).map_err(|_| refuse("This text is too long"))?;
    bytes.splice(at + 4..at + 4 + old, text.iter().copied());
    bytes[at..at + 4].copy_from_slice(&size.to_le_bytes());
    Ok(())
}
