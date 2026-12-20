//! A dungeon's floors: where a thing can stand, read from the file's own triangles.
//!
//! A node's collision is its own simpler mesh, with no normals; what a node draws has a normal at each corner. A
//! triangle faces the way `(b - a) x (c - a)` points. Measured on every `.DG` of the test clients ([`real_tests`]): a
//! drawn triangle's stored normals agree with that in more than 99 of 100, and a collision triangle that faces up so
//! lies on a drawn floor, one that faces down on a drawn ceiling. So the collision's winding is the floor's.
//!
//! A triangle can be stood on when its normal `n` has `n.y > 0` and `n.y * n.y >= 0.25 * |n|^2`: it rises no steeper
//! than 60 degrees. The floors are the collision's where the file has any that can be stood on, else what is drawn
//! (login scenes have no collision), and there only the triangles whose winding their own normals bear out. Nothing
//! here changes the file.

use serde::{Deserialize, Serialize};

use super::collision::{Tri, position};
use super::{Doc, Node};

/// Which of the file's triangles the floors are read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FloorSource {
    Collision,
    Drawn,
    /// The collision, and what is drawn in the nodes that have no collision of their own.
    Both,
}

/// What a triangle is to someone in the dungeon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Stood on, and level within [`FLAT_DEGREES`].
    Flat = 0,
    /// Stood on, and steeper: a ramp or a stair.
    Slope = 1,
    /// Too steep to stand on, or upright.
    Wall = 2,
    /// Facing down.
    Ceiling = 3,
}

/// A floor no steeper than this is level: its height is one of the dungeon's storeys.
pub const FLAT_DEGREES: f64 = 15.0;
/// Two storeys are at least this far apart in height; nearer level floors are one storey.
pub const STOREY: f32 = 4.0;
/// A storey holds at least this share of the level floor.
const LEAST_SHARE: f64 = 0.02;
/// At most this many storeys are told apart, the largest first.
pub const MOST_LEVELS: usize = 12;
/// The histogram of the level floor's heights has bins this high.
const BIN: f32 = 0.5;
/// A storey's band starts this far under its floor, so the floor itself is in it.
pub const UNDER: f32 = 1.0;
/// The most pixels a side a small map has.
pub const MOST_MINIMAP: u32 = 2048;

/// The way `t` faces: `(b - a) x (c - a)`, not made a unit.
pub fn normal(t: &Tri) -> [f64; 3] {
    let p = |i: usize, k: usize| f64::from(t[i][k]);
    let (u, v) = (
        [0, 1, 2].map(|k| p(1, k) - p(0, k)),
        [0, 1, 2].map(|k| p(2, k) - p(0, k)),
    );
    [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]
}

fn length2(n: [f64; 3]) -> f64 {
    n[0] * n[0] + n[1] * n[1] + n[2] * n[2]
}

/// Whether a triangle facing `n` can be stood on: it faces up and rises no steeper than 60 degrees.
pub fn walkable(n: [f64; 3]) -> bool {
    n[1] > 0.0 && n[1] * n[1] >= 0.25 * length2(n)
}

/// What a triangle facing `n` is; `None` for one of no area.
pub fn kind_of(n: [f64; 3]) -> Option<Kind> {
    let l2 = length2(n);
    // Not above zero, which a NaN is not either.
    if l2.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) || !l2.is_finite() {
        return None;
    }
    let flat = FLAT_DEGREES.to_radians().cos();
    Some(if walkable(n) {
        if n[1] * n[1] >= flat * flat * l2 {
            Kind::Flat
        } else {
            Kind::Slope
        }
    } else if n[1] < 0.0 && n[1] * n[1] >= 0.25 * l2 {
        Kind::Ceiling
    } else {
        Kind::Wall
    })
}

/// A storey: a height where much of the level floor lies, and the band of heights that goes with it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Level {
    /// The height of its floor.
    pub floor: f32,
    /// Its band: from [`UNDER`] below its floor (the lowest: from the dungeon's lowest point) to as far below the next
    /// storey's floor (the highest: to the dungeon's highest point).
    pub from: f32,
    pub to: f32,
    /// The floor in its band that can be stood on, in square steps.
    pub area: f32,
}

/// What the file holds, counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub nodes: usize,
    pub nodes_with_collision: usize,
    /// The collision's triangles, and those of them that can be stood on.
    pub collision: usize,
    pub collision_walkable: usize,
    /// The triangles drawn, and those whose winding their own normals do not bear out (never used as floor).
    pub drawn: usize,
    pub drawn_unverified: usize,
}

/// A dungeon's triangles of one source, each with what it is, and its storeys.
#[derive(Debug, Clone, PartialEq)]
pub struct Floors {
    pub source: FloorSource,
    pub triangles: Vec<Tri>,
    pub kinds: Vec<Kind>,
    pub levels: Vec<Level>,
    pub counts: Counts,
    /// The box of every triangle here; `None` without one.
    pub bounds: Option<([f32; 3], [f32; 3])>,
}

fn collision_tris(n: &Node) -> Vec<Tri> {
    let Some(c) = &n.collision else {
        return Vec::new();
    };
    let at = |i: u16| c.positions.get(usize::from(i)).copied();
    c.indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|t| Some([at(t[0])?, at(t[1])?, at(t[2])?]))
        .collect()
}

/// The triangles `n` draws, each with whether its three stored normals point the way it winds.
fn drawn_tris(n: &Node) -> Vec<(Tri, bool)> {
    let mut out = Vec::new();
    for m in n.objects.iter().flat_map(|o| &o.meshes) {
        for t in m.indices.as_chunks::<3>().0 {
            let corners = t.map(|i| m.vertices.get(usize::from(i)));
            let [Some(a), Some(b), Some(c)] = corners else {
                continue;
            };
            let tri = [position(a), position(b), position(c)];
            let stored = [3, 4, 5].map(|k| {
                [a, b, c]
                    .iter()
                    .map(|v| f64::from(f32::from_bits(v[k])))
                    .sum::<f64>()
            });
            let n = normal(&tri);
            let same = n[0] * stored[0] + n[1] * stored[1] + n[2] * stored[2] > 0.0;
            out.push((tri, same));
        }
    }
    out
}

fn area(n: [f64; 3]) -> f64 {
    length2(n).sqrt() / 2.0
}

fn mid_height(t: &Tri) -> f32 {
    (t[0][1] + t[1][1] + t[2][1]) / 3.0
}

/// The storeys of `triangles`: the heights where the level floor lies, the largest first, no two nearer than
/// [`STOREY`], then by height with their bands.
fn levels(triangles: &[Tri], kinds: &[Kind], bounds: Option<([f32; 3], [f32; 3])>) -> Vec<Level> {
    let Some((lo, hi)) = bounds else {
        return Vec::new();
    };
    let mut bins = std::collections::BTreeMap::<i64, f64>::new();
    let mut whole = 0.0;
    for (t, _) in triangles
        .iter()
        .zip(kinds)
        .filter(|(_, k)| **k == Kind::Flat)
    {
        let a = area(normal(t));
        *bins
            .entry((mid_height(t) / BIN).round() as i64)
            .or_default() += a;
        whole += a;
    }
    // A storey's share: its bin and the bins within a step of it.
    let near = (1.0 / BIN) as i64;
    let around = |bin: i64| {
        // Saturating: a height a file makes up is as far as a bin goes.
        bins.range(bin.saturating_sub(near)..=bin.saturating_add(near))
            .map(|(_, a)| a)
            .sum::<f64>()
    };
    let mut by_area: Vec<(i64, f64)> = bins.iter().map(|(&b, &a)| (b, a)).collect();
    by_area.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut floors: Vec<f32> = Vec::new();
    for (bin, _) in by_area {
        let height = bin as f32 * BIN;
        if floors.len() < MOST_LEVELS
            && around(bin) >= whole * LEAST_SHARE
            && floors.iter().all(|f| (f - height).abs() >= STOREY)
        {
            floors.push(height);
        }
    }
    floors.sort_by(f32::total_cmp);
    let mut out: Vec<Level> = floors
        .iter()
        .enumerate()
        .map(|(i, &floor)| Level {
            floor,
            from: if i == 0 {
                lo[1].min(floor - UNDER)
            } else {
                floor - UNDER
            },
            to: floors
                .get(i + 1)
                .map_or(hi[1].max(floor) + UNDER, |next| next - UNDER),
            area: 0.0,
        })
        .collect();
    for (t, _) in triangles
        .iter()
        .zip(kinds)
        .filter(|(_, k)| matches!(k, Kind::Flat | Kind::Slope))
    {
        let y = mid_height(t);
        if let Some(level) = out.iter_mut().find(|l| y >= l.from && y < l.to) {
            level.area += area(normal(t)) as f32;
        }
    }
    out
}

fn bounds_of(triangles: &[Tri]) -> Option<([f32; 3], [f32; 3])> {
    let mut points = triangles.iter().flatten();
    let first = *points.next()?;
    Some(points.fold((first, first), |(mut lo, mut hi), p| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
        (lo, hi)
    }))
}

impl Doc {
    /// The dungeon's triangles and storeys read from `source`; `None`: the collision where any of it can be stood on,
    /// else what is drawn. From what is drawn, only the triangles whose winding their normals bear out. `Both`: the
    /// collision, and what is drawn in the nodes that have none (a deck the game draws and nobody can reach).
    pub fn floors(&self, source: Option<FloorSource>) -> Floors {
        let nodes = self.nodes();
        let mut counts = Counts {
            nodes: nodes.len(),
            nodes_with_collision: nodes.iter().filter(|n| n.collision.is_some()).count(),
            ..Counts::default()
        };
        let collision: Vec<Tri> = nodes.iter().flat_map(|n| collision_tris(n)).collect();
        let drawn: Vec<(Tri, bool)> = nodes.iter().flat_map(|n| drawn_tris(n)).collect();
        counts.collision = collision.len();
        counts.collision_walkable = collision.iter().filter(|t| walkable(normal(t))).count();
        counts.drawn = drawn.len();
        counts.drawn_unverified = drawn.iter().filter(|(_, same)| !same).count();
        let source = source.unwrap_or(if counts.collision_walkable > 0 {
            FloorSource::Collision
        } else {
            FloorSource::Drawn
        });
        let of_source: Vec<Tri> = match source {
            FloorSource::Collision => collision,
            FloorSource::Drawn => drawn
                .into_iter()
                .filter_map(|(t, same)| same.then_some(t))
                .collect(),
            FloorSource::Both => {
                let bare = nodes.iter().filter(|n| n.collision.is_none());
                let theirs = bare
                    .flat_map(|n| drawn_tris(n))
                    .filter_map(|(t, same)| same.then_some(t));
                collision.into_iter().chain(theirs).collect()
            }
        };
        let (mut triangles, mut kinds) = (Vec::new(), Vec::new());
        for t in of_source {
            if let Some(kind) = kind_of(normal(&t)) {
                triangles.push(t);
                kinds.push(kind);
            }
        }
        let bounds = bounds_of(&triangles);
        Floors {
            source,
            levels: levels(&triangles, &kinds, bounds),
            triangles,
            kinds,
            counts,
            bounds,
        }
    }
}

/// A picture of a dungeon's floors from above: `side` by `side` RGBA, row by row, the first row the far edge (the
/// largest z), x to the right. It shows the square of the map from (`x`, `z`), `size` steps wide.
#[derive(Debug, Clone, PartialEq)]
pub struct Minimap {
    pub side: u32,
    pub rgba: Vec<u8>,
    pub x: f32,
    pub z: f32,
    pub size: f32,
}

/// The height of `t` over (`x`, `z`); `None` outside it.
pub fn height_at(t: &Tri, x: f64, z: f64) -> Option<f64> {
    let p = |i: usize, k: usize| f64::from(t[i][k]);
    let d = (p(1, 2) - p(2, 2)) * (p(0, 0) - p(2, 0)) + (p(2, 0) - p(1, 0)) * (p(0, 2) - p(2, 2));
    if d == 0.0 {
        return None;
    }
    let u = ((p(1, 2) - p(2, 2)) * (x - p(2, 0)) + (p(2, 0) - p(1, 0)) * (z - p(2, 2))) / d;
    let v = ((p(2, 2) - p(0, 2)) * (x - p(2, 0)) + (p(0, 0) - p(2, 0)) * (z - p(2, 2))) / d;
    let w = 1.0 - u - v;
    (u >= 0.0 && v >= 0.0 && w >= 0.0).then(|| u * p(0, 1) + v * p(1, 1) + w * p(2, 1))
}

/// A level floor's grey at the bottom of the band and at its top, a slope's tint, and the edge of the floor.
const LOW: f64 = 0.42;
const HIGH: f64 = 0.95;
const SLOPE_TINT: [f64; 3] = [1.0, 0.82, 0.5];
const EDGE: f64 = 0.45;
/// The picture keeps this share of its side clear around the floors.
const MARGIN: f32 = 0.03;

impl Floors {
    /// The square of the map every small map of this dungeon shows: around all the floor that can be stood on.
    fn square(&self) -> Option<(f32, f32, f32)> {
        let walk: Vec<Tri> = self
            .triangles
            .iter()
            .zip(&self.kinds)
            .filter(|(_, k)| matches!(k, Kind::Flat | Kind::Slope))
            .map(|(t, _)| *t)
            .collect();
        let (lo, hi) = bounds_of(&walk)?;
        let size = (hi[0] - lo[0]).max(hi[2] - lo[2]).max(1.0) * (1.0 + 2.0 * MARGIN);
        Some((
            (lo[0] + hi[0]) / 2.0 - size / 2.0,
            (lo[2] + hi[2]) / 2.0 - size / 2.0,
            size,
        ))
    }

    /// The floors with a height from `from` up to `to`, seen from above, the highest on top: a level floor grey (the
    /// higher the lighter), a slope amber, the floor's edge dark, the rest clear. `side` is held to 1 and
    /// [`MOST_MINIMAP`].
    pub fn minimap(&self, from: f32, to: f32, side: u32) -> Minimap {
        let side = side.clamp(1, MOST_MINIMAP);
        let n = side as usize;
        let (x0, z0, size) = self.square().unwrap_or((0.0, 0.0, 1.0));
        let mut top = vec![f64::NEG_INFINITY; n * n];
        let mut slope = vec![false; n * n];
        let per = f64::from(size) / f64::from(side);
        // The pixel a map coordinate falls in, held to the picture.
        let pixel =
            |v: f32, low: f32| ((f64::from(v - low) / per).floor().max(0.0) as usize).min(n - 1);
        for (t, kind) in self.triangles.iter().zip(&self.kinds) {
            if !matches!(kind, Kind::Flat | Kind::Slope) {
                continue;
            }
            let span = |k: usize| {
                let lo = t.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min);
                let hi = t.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max);
                (lo, hi)
            };
            let ((xa, xb), (za, zb), (ya, yb)) = (span(0), span(2), span(1));
            if yb < from || ya >= to {
                continue;
            }
            for row in pixel(za, z0)..=pixel(zb, z0) {
                for col in pixel(xa, x0)..=pixel(xb, x0) {
                    let (x, z) = (
                        f64::from(x0) + (col as f64 + 0.5) * per,
                        f64::from(z0) + (row as f64 + 0.5) * per,
                    );
                    let Some(h) = height_at(t, x, z) else {
                        continue;
                    };
                    // The far edge is the first row.
                    let at = (n - 1 - row) * n + col;
                    if h >= f64::from(from) && h < f64::from(to) && h > top[at] {
                        top[at] = h;
                        slope[at] = *kind == Kind::Slope;
                    }
                }
            }
        }
        let (lo, hi) = top
            .iter()
            .filter(|h| h.is_finite())
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &h| {
                (lo.min(h), hi.max(h))
            });
        let mut rgba = vec![0u8; n * n * 4];
        for at in 0..n * n {
            let h = top[at];
            if !h.is_finite() {
                continue;
            }
            let (row, col) = (at / n, at % n);
            let clear = |r: usize, c: usize| !top[r * n + c].is_finite();
            let edge = (row > 0 && clear(row - 1, col))
                || (row + 1 < n && clear(row + 1, col))
                || (col > 0 && clear(row, col - 1))
                || (col + 1 < n && clear(row, col + 1));
            let light = if hi > lo {
                LOW + (HIGH - LOW) * (h - lo) / (hi - lo)
            } else {
                HIGH
            } * if edge { EDGE } else { 1.0 };
            let tint = if slope[at] { SLOPE_TINT } else { [1.0; 3] };
            for k in 0..3 {
                rgba[at * 4 + k] = (light * tint[k] * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            rgba[at * 4 + 3] = 255;
        }
        Minimap {
            side,
            rgba,
            x: x0,
            z: z0,
            size,
        }
    }
}

#[cfg(test)]
#[path = "dungeon_floor_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "dungeon_floor_tests.rs"]
mod tests;
