//! A field's ground edited in place: a box of its heights, a box of its ground slots, the places standing on changed
//! ground lifted with it, and many places of one file added at once. Only the bytes of what changes are written, and
//! the client's reader reads every result again.

use super::{Form, MAX_PLACES, edited, map, put_u32, refuse, too_many_places};
use crate::error::Result;
use crate::legacy::world::read_wld;
use crate::world::codec::{Object, Vec3};
use crate::world::scene::{PlacementOutcome, placement_basis};

/// A slot value that leaves the sample's slot as it is.
pub const KEEP: u8 = 255;
/// Game units between two samples of a field.
pub const CELL: f32 = 2.0;
/// A stored height of `h` stands at `h * STEP - 200` in the game.
pub const STEP: f32 = 0.02;

/// The lists whose rows stand somewhere on the ground: the seven placement lists, the moving buildings, the effects
/// and the objects.
pub const STANDING: [&str; 10] = [
    "place0", "place1", "place2", "place3", "place4", "place5", "place6", "mani", "effects",
    "objects",
];

/// A box of a field's samples: from sample `x` across and `z` along, `w` across and `h` along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub z: usize,
    pub w: usize,
    pub h: usize,
}

impl Area {
    /// The area of `values` from (`x`, `z`), `w` across, refused when it does not fit a field of side `side`.
    pub fn of(side: usize, x: usize, z: usize, w: usize, values: usize) -> Result<Self> {
        if w == 0 || values == 0 || !values.is_multiple_of(w) {
            return Err(refuse(format!(
                "A box of the ground {w} samples wide cannot hold {values} values"
            )));
        }
        let h = values / w;
        if x.checked_add(w).is_none_or(|e| e > side) || z.checked_add(h).is_none_or(|e| e > side) {
            return Err(refuse(format!(
                "A box of {w} by {h} samples from ({x}, {z}) is outside this field of {side} by {side}"
            )));
        }
        Ok(Self { x, z, w, h })
    }

    /// The index in the field of each value of the box, row by row.
    fn samples(self, side: usize) -> impl Iterator<Item = usize> {
        (self.z..self.z + self.h)
            .flat_map(move |r| (r * side + self.x)..(r * side + self.x + self.w))
    }
}

/// A field's heights and slots as stored, with the side of their square and whether each slot has a texture.
#[derive(Debug, Clone, PartialEq)]
pub struct Ground {
    pub side: usize,
    pub heights: Vec<u16>,
    pub slots: Vec<u8>,
    pub textured: Vec<bool>,
}

/// Where a field's heights lie, and its side.
fn place_of(episode8: bool, bytes: &[u8]) -> Result<(usize, usize)> {
    let h = map(Form::World { episode8 }, bytes)?
        .heights
        .ok_or_else(|| refuse("A dungeon has no ground to shape: only a field (FLD) has"))?;
    Ok((h.at, h.side))
}

/// The field's ground as it stores it.
pub fn ground(episode8: bool, bytes: &[u8]) -> Result<Ground> {
    let (at, side) = place_of(episode8, bytes)?;
    let n = side * side;
    let world = read_wld(bytes, episode8)?;
    Ok(Ground {
        side,
        heights: (bytes[at..at + n * 2].as_chunks::<2>().0.iter())
            .map(|&b| u16::from_le_bytes(b))
            .collect(),
        slots: bytes[at + n * 2..at + n * 3].to_vec(),
        textured: world.layers.iter().map(|l| !l.texture.is_empty()).collect(),
    })
}

/// Puts `heights` in box `area` of the field, row by row: only the heights that differ change.
pub fn set_heights_in(
    episode8: bool,
    bytes: &mut Vec<u8>,
    area: Area,
    heights: &[u16],
) -> Result<bool> {
    let (at, side) = place_of(episode8, bytes)?;
    if heights.len() != area.w * area.h {
        return Err(refuse("The heights do not fill their box"));
    }
    Area::of(side, area.x, area.z, area.w, heights.len())?;
    edited(Form::World { episode8 }, bytes, |b| {
        for (k, v) in area.samples(side).zip(heights) {
            b[at + k * 2..at + k * 2 + 2].copy_from_slice(&v.to_le_bytes());
        }
        Ok(())
    })
}

/// The slots the game draws: a patch marks a slot only for a value below 8 (`FORMAT_SPEC.md`, the ground's
/// drawing: Episode 6 `Game.exe` `sub_5DB590` 0x5db5d0), so a higher value leaves a hole in the ground.
pub const DRAWN_SLOTS: u8 = 8;

/// The lowest and the highest level a stored height stands at: 0 and 65,535 of [`STEP`] above -200.
pub const LOWEST: f32 = -200.0;
pub const HIGHEST: f32 = 1110.7;

/// The stored height of level `y`: `round((y + 200) / 0.02)`. A level that is no number, or one a stored height
/// cannot hold, is refused: it is never rounded into the range.
pub fn raw_height(y: f32) -> Result<u16> {
    if !y.is_finite() {
        return Err(refuse("A height of the ground must be a number"));
    }
    // Held to the range before it is rounded: a level half a step outside is outside.
    let raw = (f64::from(y) + 200.0) / 0.02;
    if !(0.0..=f64::from(u16::MAX)).contains(&raw) {
        return Err(refuse(format!(
            "The ground cannot stand at {y}: its heights go from {LOWEST} to {HIGHEST}"
        )));
    }
    Ok(raw.round() as u16)
}

/// Puts `slots` in box `area` of the field, row by row; [`KEEP`] leaves a sample as it is. A slot the field has no
/// texture in is refused: the game would draw nothing there. So is one past the eighth ([`DRAWN_SLOTS`]).
pub fn set_slots_in(episode8: bool, bytes: &mut Vec<u8>, area: Area, slots: &[u8]) -> Result<bool> {
    let g = ground(episode8, bytes)?;
    if slots.len() != area.w * area.h {
        return Err(refuse("The slots do not fill their box"));
    }
    Area::of(g.side, area.x, area.z, area.w, slots.len())?;
    // A sample that already holds such a slot keeps it: only a change to one is refused.
    let past = |&(k, &s): &(usize, &u8)| s != KEEP && s >= DRAWN_SLOTS && g.slots[k] != s;
    if let Some((_, &bad)) = area.samples(g.side).zip(slots).find(past) {
        return Err(refuse(format!(
            "The game draws only a field's first {DRAWN_SLOTS} ground slots: slot {} would leave a hole in the ground",
            usize::from(bad) + 1
        )));
    }
    if let Some(&bad) = (slots.iter())
        .find(|&&s| s != KEEP && !g.textured.get(usize::from(s)).copied().unwrap_or(false))
    {
        return Err(refuse(format!(
            "This field has no ground slot {} with a texture: it has {} slots",
            usize::from(bad) + 1,
            g.textured.len()
        )));
    }
    let (at, side) = place_of(episode8, bytes)?;
    let first = at + side * side * 2;
    edited(Form::World { episode8 }, bytes, |b| {
        for (k, &s) in area.samples(side).zip(slots) {
            if s != KEEP {
                b[first + k] = s;
            }
        }
        Ok(())
    })
}

/// The game's height of the ground at (`x`, `z`) on the triangles it draws, from stored heights; `None` outside.
pub fn height_at(side: usize, heights: &[u16], x: f32, z: f32) -> Option<f32> {
    let last = side.checked_sub(1)? as f32;
    let (across, along) = (x / CELL, z / CELL);
    if !(across >= 0.0 && along >= 0.0 && across <= last && along <= last) || side < 2 {
        return None;
    }
    let c = (across.floor() as usize).min(side - 2);
    let r = (along.floor() as usize).min(side - 2);
    let (u, v) = (across - c as f32, along - r as f32);
    let h = |k: usize| f32::from(*heights.get(k).unwrap_or(&0)) * STEP - 200.0;
    let at = r * side + c;
    let (a, b, d, e) = (h(at), h(at + 1), h(at + side), h(at + side + 1));
    Some(match u + v <= 1.0 {
        true => a + u * (b - a) + v * (d - a),
        false => e + (1.0 - u) * (d - e) + (1.0 - v) * (b - e),
    })
}

/// Lifts every place standing over box `area` by the change of the ground under it from `before` to `after`, so it
/// keeps its height above the ground. The number of places moved.
pub fn lift_places(
    episode8: bool,
    bytes: &mut Vec<u8>,
    area: Area,
    before: &[u16],
    after: &[u16],
) -> Result<usize> {
    let form = Form::World { episode8 };
    let m = map(form, bytes)?;
    let side = m
        .heights
        .ok_or_else(|| refuse("A dungeon has no ground"))?
        .side;
    // A place in a cell beside the box stands on a triangle with a changed corner too.
    let (x0, z0) = (
        area.x.saturating_sub(1) as f32 * CELL,
        area.z.saturating_sub(1) as f32 * CELL,
    );
    let (x1, z1) = (
        (area.x + area.w) as f32 * CELL,
        (area.z + area.h) as f32 * CELL,
    );
    let mut lifts = Vec::new();
    for l in m.lists.iter().filter(|l| STANDING.contains(&l.key)) {
        let col = |k: &str| l.columns.iter().find(|c| c.key == k).map(|c| c.at);
        let (Some(cx), Some(cy), Some(cz)) = (col("x"), col("y"), col("z")) else {
            continue;
        };
        for &row in &l.rows {
            let f = |at: usize| f32::from_le_bytes(super::word(bytes, row + at));
            let (x, y, z) = (f(cx), f(cy), f(cz));
            if !(x >= x0 && x <= x1 && z >= z0 && z <= z1) {
                continue;
            }
            let (Some(was), Some(now)) =
                (height_at(side, before, x, z), height_at(side, after, x, z))
            else {
                continue;
            };
            if now != was {
                lifts.push((row + cy, y + (now - was)));
            }
        }
    }
    let moved = lifts.len();
    edited(form, bytes, |b| {
        for (at, y) in lifts {
            b[at..at + 4].copy_from_slice(&y.to_le_bytes());
        }
        Ok(())
    })?;
    Ok(moved)
}

/// Adds a place of file `name` to list `list` at each of `places` (position, forward, up), as one edit: the first by
/// [`super::add_place`], which adds the name when the list does not hold it, then the others after it. The number of
/// places added.
pub fn add_places(
    episode8: bool,
    bytes: &mut Vec<u8>,
    list: &str,
    name: &[u8],
    places: &[[f32; 9]],
) -> Result<usize> {
    let Some((first, rest)) = places.split_first() else {
        return Ok(0);
    };
    for p in places {
        let v = |k: usize| Vec3 {
            x: p[k],
            y: p[k + 1],
            z: p[k + 2],
        };
        let placed = Object {
            position: v(0),
            forward: v(3),
            up: v(6),
        };
        if p.iter().any(|f| !f.is_finite())
            || !matches!(placement_basis(&placed), PlacementOutcome::Placed(_))
        {
            return Err(refuse(
                "A place has no way it faces: the game would not load the map",
            ));
        }
    }
    let form = Form::World { episode8 };
    let mut copy = bytes.clone();
    let (index, _) = super::add_place(episode8, &mut copy, list, name, *first)?;
    let m = map(form, &copy)?;
    let rows = m.list(list)?;
    let places_now: usize = (m.lists.iter())
        .filter(|l| l.key.starts_with("place"))
        .map(|l| l.rows.len())
        .sum();
    if list.starts_with("place") && places_now + rest.len() > MAX_PLACES {
        return Err(too_many_places(places_now + rest.len()));
    }
    let index = u32::try_from(index).map_err(|_| refuse("too many"))?;
    let mut added = Vec::with_capacity(rest.len() * 40);
    for p in rest {
        added.extend_from_slice(&index.to_le_bytes());
        p.iter()
            .for_each(|f| added.extend_from_slice(&f.to_le_bytes()));
    }
    let (count_at, n) = (rows.count_at, rows.rows.len());
    edited(form, &mut copy, |b| {
        b.splice(count_at + 4 + n * 40..count_at + 4 + n * 40, added);
        put_u32(b, count_at, n + rest.len())
    })?;
    *bytes = copy;
    Ok(places.len())
}

#[cfg(test)]
#[path = "ground_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "ground_tests.rs"]
mod tests;
