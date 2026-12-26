//! A curve: points a line runs through, and the tube it is drawn and exported as.
//!
//! A curve object of a scene holds a [`Curve`] in the source project and no mesh: it stays a curve after the project
//! is saved and opened, and its mesh is built from it whenever it is looked at or exported ([`built`]), the same
//! mesh, to the bit, for the same curve. Turning it into a mesh for good is a step of the scene
//! ([`crate::scene::stack`]).

use serde::{Deserialize, Serialize};

use super::{Corner, EditMesh, Face, Kind, MOST_BUILT, NO_PLACE, Point, PointId, held, refuse};
use crate::error::Result;

/// The most points a curve holds.
pub const MOST_POINTS: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurvePoint {
    pub at: [f32; 3],
    /// The line bends through the point; not: it turns there sharply.
    pub smooth: bool,
    /// How wide the tube is here, times the curve's radius.
    pub width: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    /// Two or more.
    pub points: Vec<CurvePoint>,
    /// The line goes on from the last point to the first.
    pub closed: bool,
    /// How many pieces the line between two points is drawn in, 1 to 64.
    pub steps: u32,
    /// Half the tube's width.
    pub radius: f32,
    /// How many sides the tube has round, 3 to 64.
    pub sides: u32,
    /// The ends of an open tube are closed with a face each.
    pub caps: bool,
}

type V3 = [f64; 3];

/// The most a ring at a sharp point is drawn out along the turn, times its radius. A tube of even width needs more
/// only where the line turns back by more than 151 degrees; there it is cut in narrower, so that no spike grows.
const MOST_DRAWN_OUT: f64 = 4.0;

/// Two directions whose sum is shorter than this lie against each other: no plane halves the turn between them.
const TURNED_BACK: f64 = 1e-6;

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn times(a: V3, by: f64) -> V3 {
    a.map(|x| x * by)
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A vector's direction and its length; `None` for one with no length.
fn direction(v: V3) -> Option<(V3, f64)> {
    let length = dot(v, v).sqrt();
    (length.is_finite() && length > 0.0).then(|| (v.map(|x| x / length), length))
}

/// The sine and cosine of an angle in degrees, exact at every quarter turn. Made of sums and products only: the
/// system's own sine may differ in its last bit from one PC to the next, and a mesh built again must not.
pub(super) fn sin_cos(degrees: f64) -> (f64, f64) {
    let within = degrees % 360.0;
    let quarters = (within / 90.0).round();
    let x = (within - quarters * 90.0) * (std::f64::consts::PI / 180.0);
    let square = x * x;
    // The two series up to the 19th power of an angle of an eighth turn at most, from their last part inwards.
    let series = |first: u32| {
        (0..9).rev().fold(1.0, |sum, k| {
            let n = f64::from(2 * k + first);
            1.0 - square / (n * (n + 1.0)) * sum
        })
    };
    let (sin, cos) = (x * series(2), series(1));
    match (quarters as i32).rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// The angle in degrees, from -180 to 180, whose sine and cosine are in the ratio of these two. Made as [`sin_cos`]
/// is, with square roots besides.
fn angle(sin: f64, cos: f64) -> f64 {
    if cos < 0.0 {
        let rest = angle(sin, -cos);
        return if sin < 0.0 {
            -180.0 - rest
        } else {
            180.0 - rest
        };
    }
    let long = (sin * sin + cos * cos).sqrt();
    if long == 0.0 {
        return 0.0;
    }
    // The tangent of half the angle, then of a sixteenth of it: small enough for a short series.
    let mut x = sin / (long + cos);
    for _ in 0..3 {
        x /= 1.0 + (1.0 + x * x).sqrt();
    }
    let sum = (0..9)
        .rev()
        .fold(0.0, |sum, k| 1.0 / f64::from(2 * k + 1) - x * x * sum);
    16.0 * x * sum * (180.0 / std::f64::consts::PI)
}

/// Refuses a curve that cannot be: too few or too many points, a number that is none, steps or sides out of range.
pub fn check(curve: &Curve) -> Result<()> {
    let count = curve.points.len();
    if curve.closed && count < 3 {
        return Err(refuse(format!(
            "A closed curve needs three points or more: this one has {count}"
        )));
    }
    if count < 2 {
        return Err(refuse(format!(
            "A curve needs two points or more: this one has {count}"
        )));
    }
    if count > MOST_POINTS {
        return Err(refuse(format!(
            "A curve holds {MOST_POINTS} points at most: this one has {count}"
        )));
    }
    if !(1..=64).contains(&curve.steps) {
        return Err(refuse(format!(
            "The steps between two points of a curve are a whole number from 1 to 64, not {}",
            curve.steps
        )));
    }
    if !(3..=64).contains(&curve.sides) {
        return Err(refuse(format!(
            "The sides of a curve are a whole number from 3 to 64, not {}",
            curve.sides
        )));
    }
    if !(curve.radius.is_finite() && curve.radius > 0.0) {
        return Err(refuse(format!(
            "The radius of a curve is a number above 0, not {}",
            curve.radius
        )));
    }
    for (i, point) in curve.points.iter().enumerate() {
        if point.at.iter().any(|x| !x.is_finite()) {
            return Err(refuse(format!(
                "Point {} of the curve has a position that is not a number",
                i + 1
            )));
        }
        if !(point.width.is_finite() && point.width > 0.0) {
            return Err(refuse(format!(
                "The width at point {} of the curve is a number above 0, not {}",
                i + 1,
                point.width
            )));
        }
    }
    for piece in pieces(curve) {
        if piece.from.at == piece.to.at {
            return Err(refuse(format!(
                "Points {} and {} of the curve lie at the same place: move one of them or take it away",
                piece.first + 1,
                piece.second + 1
            )));
        }
    }
    Ok(())
}

/// The line between two neighbouring points.
struct Piece<'a> {
    first: usize,
    second: usize,
    from: &'a CurvePoint,
    to: &'a CurvePoint,
}

impl Piece<'_> {
    fn way(&self) -> V3 {
        sub(self.to.at.map(f64::from), self.from.at.map(f64::from))
    }

    /// How many parts it is drawn in: between two sharp points it is straight, and one is enough.
    fn parts(&self, curve: &Curve) -> u32 {
        if self.from.smooth || self.to.smooth {
            curve.steps
        } else {
            1
        }
    }
}

/// The pieces of the line in their order; a closed curve's last one leads from its last point to its first.
fn pieces(curve: &Curve) -> impl Iterator<Item = Piece<'_>> {
    let next = (curve.points.iter().enumerate().skip(1)).chain(
        curve
            .points
            .iter()
            .enumerate()
            .take(usize::from(curve.closed)),
    );
    (curve.points.iter().enumerate())
        .zip(next)
        .map(|((first, from), (second, to))| Piece {
            first,
            second,
            from,
            to,
        })
}

/// A place the line is drawn through.
struct Place {
    at: V3,
    /// Half the tube's width here.
    radius: f64,
    /// The line turns here sharply.
    sharp: bool,
    /// The point the piece it lies on begins at, and the one it ends at; `between`: it lies past the first of them.
    first: usize,
    second: usize,
    between: bool,
}

impl Place {
    fn words(&self) -> String {
        if self.between {
            format!("between points {} and {}", self.first + 1, self.second + 1)
        } else {
            format!("at point {}", self.first + 1)
        }
    }
}

/// How fast the line runs through the point two pieces share, for a spline whose time between two points is the
/// square root of their distance.
fn speed(before: V3, after: V3) -> Option<V3> {
    let (_, long0) = direction(before)?;
    let (_, long1) = direction(after)?;
    let (d0, d1) = (long0.sqrt(), long1.sqrt());
    let across = times(add(before, after), 1.0 / (d0 + d1));
    Some(sub(
        add(times(before, 1.0 / d0), times(after, 1.0 / d1)),
        across,
    ))
}

/// The line of a curve that was checked.
fn line(curve: &Curve) -> Vec<Place> {
    let all: Vec<Piece> = pieces(curve).collect();
    let ways: Vec<V3> = all.iter().map(Piece::way).collect();
    let radius = f64::from(curve.radius);
    let mut out = Vec::new();
    for (i, piece) in all.iter().enumerate() {
        let way = ways[i];
        // The pieces beside it, where the line runs on through a smooth point.
        let before = match i {
            0 if curve.closed => ways.last(),
            0 => None,
            _ => ways.get(i - 1),
        };
        let after = match ways.get(i + 1) {
            None if curve.closed => ways.first(),
            next => next,
        };
        let time = dot(way, way).sqrt().sqrt();
        let start = (before.filter(|_| piece.from.smooth))
            .and_then(|b| speed(*b, way))
            .map(|v| times(v, time));
        let end = (after.filter(|_| piece.to.smooth))
            .and_then(|a| speed(way, *a))
            .map(|v| times(v, time));
        // An end nothing runs on through is left unbent.
        let free = |other: V3| times(sub(times(way, 3.0), other), 0.5);
        let (start, end) = match (start, end) {
            (Some(a), Some(b)) => (a, b),
            (Some(a), None) => (a, free(a)),
            (None, Some(b)) => (free(b), b),
            (None, None) => (way, way),
        };
        let from = piece.from.at.map(f64::from);
        let (w0, w1) = (f64::from(piece.from.width), f64::from(piece.to.width));
        let parts = piece.parts(curve);
        for k in 0..parts {
            let t = f64::from(k) / f64::from(parts);
            let (t2, t3) = (t * t, t * t * t);
            let along = [0, 1, 2].map(|x| {
                (3.0 * t2 - 2.0 * t3) * way[x] + (t - 2.0 * t2 + t3) * start[x] + (t3 - t2) * end[x]
            });
            out.push(Place {
                at: add(from, along),
                radius: radius * (w0 + (w1 - w0) * t),
                sharp: k == 0 && !piece.from.smooth && before.is_some(),
                first: piece.first,
                second: piece.second,
                between: k > 0,
            });
        }
    }
    if !curve.closed
        && let Some(last) = curve.points.last()
    {
        let index = curve.points.len() - 1;
        out.push(Place {
            at: last.at.map(f64::from),
            radius: radius * f64::from(last.width),
            sharp: false,
            first: index,
            second: index,
            between: false,
        });
    }
    out
}

/// The line itself, as the places it is drawn through: every point and what lies between.
///
/// Between two neighbouring points the line is drawn in `steps` parts, or in one where both are sharp, since it is
/// straight there. Through a smooth point it runs as a centripetal Catmull-Rom spline: the points beside it say which
/// way, there are no handles, and it passes through every point exactly. At a sharp point, and at the ends of an open
/// curve, the pieces beside do not know of each other: each leaves the point without a bend of its own there. So a
/// curve of two points is a straight line, whatever its points are.
///
/// The first and last place of an open curve are its first and last point. A closed curve's first point is not
/// repeated at the end: its line goes on from the last place to the first.
pub fn path(curve: &Curve) -> Result<Vec<[f32; 3]>> {
    check(curve)?;
    line(curve).iter().map(|p| stored(p.at)).collect()
}

fn stored(at: V3) -> Result<[f32; 3]> {
    Ok([held(at[0])?, held(at[1])?, held(at[2])?])
}

/// `side`, which stands across the direction `a`, turned with it the shortest way to stand across `b`.
fn carried(side: V3, a: V3, b: V3) -> V3 {
    let sum = add(a, b);
    let turned = sub(side, times(sum, dot(b, side) / (1.0 + dot(a, b))));
    let across = sub(turned, times(b, dot(turned, b)));
    direction(across).map_or(side, |d| d.0)
}

/// The side the first ring begins at, where the tube's seam is: the back (-Z) where the line does not run along Z
/// more than along another axis, as with a cylinder.
fn first_side(along: V3) -> V3 {
    let mut axis = 2;
    for other in [0, 1] {
        if along[other].abs() < along[axis].abs() {
            axis = other;
        }
    }
    let mut back = [0.0; 3];
    back[axis] = -1.0;
    let across = sub(back, times(along, dot(back, along)));
    direction(across).map_or(back, |d| d.0)
}

/// The direction from the line to a ring's point, `degrees` round from `side`, for a line running `along`.
fn outward(side: V3, along: V3, degrees: f64) -> V3 {
    let (sin, cos) = sin_cos(degrees);
    add(times(side, cos), times(cross(side, along), sin))
}

/// A ring of the tube: its points, and at each the normal on the side the line comes from and on the side it goes on
/// to. The two are the same but at a sharp point.
struct Ring {
    ids: Vec<PointId>,
    before: Vec<[f32; 3]>,
    after: Vec<[f32; 3]>,
}

fn corner(point: PointId, normal: [f32; 3], uv: [f64; 2]) -> Corner {
    Corner {
        point,
        uv: uv.map(|x| x as f32),
        normal,
        frame_normals: Vec::new(),
        vertex: NO_PLACE,
    }
}

/// The tube round the line, as an item mesh without vertex frames.
///
/// Every place of the [`path`] has a ring of `sides` points, its radius the curve's times the width, which goes evenly
/// from one point's to the next. A ring stands across the line, halving the turn it makes there; at a sharp point it
/// is also drawn out along the turn, so that the tube is as wide before and after the corner as it says, but never by
/// more than [`MOST_DRAWN_OUT`]. The rings do not turn about the line from one to the next; what a closed curve is
/// turned by when it comes round is shared out along its whole length.
///
/// The normals follow the tube's narrowing and widening. U runs round the tube from its seam, V along the line by its
/// length, each from 0 to 1; an end takes a disc out of the picture's middle, as a cylinder's does.
///
/// Refused besides what [`check`] refuses: a line that turns straight back on itself, where no ring can stand, and
/// a tube of more than [`MOST_BUILT`] faces. A tube wider than its line bends runs through itself on the inside of the
/// bend; that is built as it is.
pub fn built(curve: &Curve) -> Result<EditMesh> {
    check(curve)?;
    let sides = curve.sides as usize;
    let parts: usize = pieces(curve).map(|p| p.parts(curve) as usize).sum();
    let capped = curve.caps && !curve.closed;
    let count = parts * sides + if capped { 2 } else { 0 };
    if count > MOST_BUILT {
        return Err(refuse(format!(
            "The curve would have {count} faces: {MOST_BUILT} at most are built. Give it fewer steps, sides or points"
        )));
    }

    let places = line(curve);
    let last = places.len() - 1;
    // The direction and length of the line from each place to the next.
    let mut runs: Vec<(V3, f64)> = Vec::with_capacity(parts);
    for (k, place) in places.iter().enumerate() {
        let next = match places.get(k + 1) {
            Some(next) => next,
            None if curve.closed => &places[0],
            None => break,
        };
        runs.push(direction(sub(next.at, place.at)).ok_or_else(|| {
            refuse(format!(
                "The curve has no length {}: move its points farther apart",
                place.words()
            ))
        })?);
    }
    let whole: f64 = runs.iter().map(|r| r.1).sum();
    // The runs that come to a place and go on from it; an end of an open curve has one of the two.
    let beside = |k: usize| {
        let before = match k {
            0 if curve.closed => runs.last(),
            0 => None,
            _ => runs.get(k - 1),
        };
        (before.copied(), runs.get(k).copied())
    };

    // The way the line runs at each place, and the side its ring begins at.
    let mut stands: Vec<(V3, V3)> = Vec::with_capacity(places.len());
    for (k, place) in places.iter().enumerate() {
        let (before, after) = beside(k);
        let along = match (before, after) {
            (Some((a, _)), Some((b, _))) => (direction(add(a, b)))
                .filter(|(_, long)| *long > TURNED_BACK)
                .map(|(d, _)| d)
                .ok_or_else(|| {
                    refuse(format!(
                        "The curve turns straight back on itself {}: no tube can be built round that. Move a point \
                         beside it",
                        place.words()
                    ))
                })?,
            (Some((d, _)), None) | (None, Some((d, _))) => d,
            (None, None) => return Err(refuse("A curve needs two points or more")),
        };
        let side = match (stands.last(), before) {
            (Some(&(was, side)), Some((run, _))) => carried(carried(side, was, run), run, along),
            _ => first_side(along),
        };
        stands.push((along, side));
    }
    // How far round the first ring's side has come when the line of a closed curve is back at it.
    let leftover = match (curve.closed, runs.last()) {
        (true, Some(&(run, _))) => {
            let ((was, side), (along, first)) = (stands[last], stands[0]);
            let back = carried(carried(side, was, run), run, along);
            angle(dot(back, cross(first, along)), dot(back, first))
        }
        _ => 0.0,
    };

    let mut mesh = EditMesh::new(Kind::Item);
    let mut rings: Vec<Ring> = Vec::with_capacity(places.len());
    let mut lengths: Vec<f64> = Vec::with_capacity(places.len() + 1);
    let mut length = 0.0;
    for (k, place) in places.iter().enumerate() {
        let (along, side) = stands[k];
        let (before, after) = beside(k);
        let radius_at = |k: usize| places[k].radius;
        let widens = [
            before.map_or(0.0, |_| {
                place.radius - radius_at(if k == 0 { last } else { k - 1 })
            }),
            after.map_or(0.0, |_| {
                radius_at(if k == last { 0 } else { k + 1 }) - place.radius
            }),
        ];
        let long = [before.map_or(0.0, |r| r.1), after.map_or(0.0, |r| r.1)];
        // The line's direction, the ring's side and how the tube widens, as the faces on either side see them.
        let even = (along, side, (widens[0] + widens[1]) / (long[0] + long[1]));
        let (seen, turn) = match (place.sharp, before, after) {
            (true, Some((a, _)), Some((b, _))) => (
                [
                    (a, carried(side, along, a), widens[0] / long[0]),
                    (b, carried(side, along, b), widens[1] / long[1]),
                ],
                direction(sub(b, a)).map(|(d, _)| (d, 1.0 / dot(along, a))),
            ),
            _ => ([even, even], None),
        };
        let mut ring = Ring {
            ids: Vec::with_capacity(sides),
            before: Vec::with_capacity(sides),
            after: Vec::with_capacity(sides),
        };
        let back = leftover * (length / whole);
        for j in 0..sides {
            let degrees = 360.0 * j as f64 / sides as f64 - back;
            let mut out = outward(side, along, degrees);
            if let Some((way, by)) = turn {
                let more = by.min(MOST_DRAWN_OUT) - 1.0;
                out = add(out, times(way, dot(out, way) * more));
            }
            ring.ids.push(mesh.add_point(Point {
                at: stored(add(place.at, times(out, place.radius)))?,
                skin: None,
                frames: Vec::new(),
            })?);
            let [n0, n1] = seen.map(|(along, side, widens)| {
                let out = outward(side, along, degrees);
                let n = sub(out, times(along, widens));
                direction(n).map_or(out, |d| d.0).map(|x| x as f32)
            });
            ring.before.push(n0);
            ring.after.push(n1);
        }
        rings.push(ring);
        lengths.push(length);
        length += after.map_or(0.0, |r| r.1);
    }
    if curve.closed {
        lengths.push(whole);
    }

    let next_rings = (rings.iter().skip(1)).chain(rings.iter().take(usize::from(curve.closed)));
    for ((ring, next), v) in rings.iter().zip(next_rings).zip(lengths.windows(2)) {
        let (v0, v1) = (v[0] / whole, v[1] / whole);
        for j in 0..sides {
            let on = (j + 1) % sides;
            let (u0, u1) = (j as f64 / sides as f64, (j + 1) as f64 / sides as f64);
            mesh.add_face(Face {
                corners: vec![
                    corner(ring.ids[j], ring.after[j], [u0, v0]),
                    corner(next.ids[j], next.before[j], [u0, v1]),
                    corner(next.ids[on], next.before[on], [u1, v1]),
                    corner(ring.ids[on], ring.after[on], [u1, v0]),
                ],
                place: NO_PLACE,
            })?;
        }
    }
    if capped {
        for (k, out) in [(0, -1.0), (last, 1.0)] {
            let normal = times(stands[k].0, out).map(|x| x as f32);
            let mut corners: Vec<Corner> = (rings[k].ids.iter().enumerate())
                .map(|(j, &id)| {
                    let (sin, cos) = sin_cos(360.0 * j as f64 / sides as f64);
                    corner(id, normal, [0.5 + 0.5 * cos, 0.5 + 0.5 * out * sin])
                })
                .collect();
            if out > 0.0 {
                corners.reverse();
            }
            mesh.add_face(Face {
                corners,
                place: NO_PLACE,
            })?;
        }
    }
    Ok(mesh)
}

#[cfg(test)]
#[path = "curve_tests.rs"]
mod tests;
