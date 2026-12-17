//! `TacticsZone.zon`, read as `ParseTacticsZones` reads it
//! into the [`TacticsZones`] the model holds.

use super::Cursor;
use crate::error::Result;
use crate::world::codec::Vec3;
use crate::world::scene::{TacticsZone, TacticsZones};

/// `ReadCorner`: three floats, not checked.
fn corner(r: &mut Cursor<'_>) -> Result<Vec3> {
    Ok(Vec3 {
        x: r.f32()?,
        y: r.f32()?,
        z: r.f32()?,
    })
}

/// Tactics zones as the game parses them; the version and the number of zones read.
pub(super) fn read(bytes: &[u8]) -> Result<(TacticsZones, u32)> {
    // `Reader::Skip`: every short read has the same words.
    let mut r = Cursor::new(bytes, |_| "Truncated TacticsZone.zon".into());
    let version = r.u32()?;
    let count = r.i32()?;
    let mut zones = Vec::new();
    // A count below 1 reads no zone; each zone takes bytes, so a large one ends at the file's end.
    for _ in 0..count.max(0) {
        // The defaults of `TacticsZone`: restricted 1, map 65000, the rest 0.
        let mut zone = TacticsZone {
            kind: r.take(1)?[0],
            restricted: r.take(1)?[0],
            flag: 0,
            corners: vec![Vec3::default(); 4],
            low: 0.0,
            high: 0.0,
            map: 65000,
        };
        // 0044202E / 004420A6: unsigned version > 2.
        if version > 2 {
            zone.flag = r.take(1)?[0];
        }
        zone.corners[0] = corner(&mut r)?;
        zone.corners[1] = corner(&mut r)?;
        if version > 2 {
            zone.corners[2] = corner(&mut r)?;
            zone.corners[3] = corner(&mut r)?;
            zone.low = r.f32()?;
            zone.high = r.f32()?;
        }
        zone.map = r.u16()?;
        // 00442142..00442161: a tail sized by the u32 before it, read and discarded.
        let tail = r.u32()?;
        r.take(tail as usize)?;
        // 00442169: type 0 takes the default heights; 00442183..004421A6 put them in order.
        if zone.kind == 0 {
            (zone.low, zone.high) = (-100.0, 500.0);
        }
        if zone.high < zone.low {
            (zone.low, zone.high) = (zone.high, zone.low);
        }
        zones.push(zone);
    }
    Ok((TacticsZones { zones }, version))
}
