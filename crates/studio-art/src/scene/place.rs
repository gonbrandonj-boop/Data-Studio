//! Where an object stands: moved, turned and scaled about its pivot, under the object it hangs on.
//!
//! A place is four things ([`Place`]): a move, a turn (a rotation of length 1), a scale along the object's own three
//! axes, and the pivot the turn and the scale go about, in the object's own space. A point `x` of the object's mesh
//! stands at `moved + pivot + turn(scale * (x - pivot))` in the space of the object it hangs on, and through that
//! one's place in the next, up to the scene itself ([`world`]).
//!
//! Not every pose is such a place. An object under a parent that is scaled unevenly and turned is sheared in the
//! scene, and its pose, taken out from under that parent, is no move, turn and scale any more. Nothing here guesses
//! a nearest one: [`placed`] says that the pose cannot be held and why, and the step that asked for it is refused.
//!
//! Numbers are worked in double precision and held as the single precision a file's numbers have.

use serde::{Deserialize, Serialize};

use crate::edit::refuse;
use crate::error::Result;

/// An object's place under the object it hangs on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub moved: [f32; 3],
    /// A rotation as x, y, z, w, of length 1.
    pub turned: [f32; 4],
    pub scaled: [f32; 3],
    /// The point the turn and the scale go about, in the object's own space.
    pub pivot: [f32; 3],
}

/// A pose as three rows of four: `x` goes to `rows * (x, 1)`.
pub type Pose = [[f64; 4]; 3];

pub const SAME: Pose = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// Two axes of a pose are at a right angle when their directions differ from one by less than this (about a
/// hundredth of a degree).
const SQUARE: f64 = 2e-4;
/// A scale nearer 0 than this has no axis left to turn.
const LEAST_SCALE: f64 = 1e-6;

impl Default for Place {
    fn default() -> Self {
        Self::START
    }
}

impl Place {
    /// Where the object's own space is the space it hangs in.
    pub const START: Place = Place {
        moved: [0.0; 3],
        turned: [0.0, 0.0, 0.0, 1.0],
        scaled: [1.0; 3],
        pivot: [0.0; 3],
    };

    /// The turn and the scale as three rows of three.
    fn linear(&self) -> [[f64; 3]; 3] {
        let r = rows_of(self.turned);
        let s = self.scaled.map(f64::from);
        [0, 1, 2].map(|i| [r[i][0] * s[0], r[i][1] * s[1], r[i][2] * s[2]])
    }

    /// The place as a pose.
    pub fn pose(&self) -> Pose {
        let a = self.linear();
        let (m, p) = (self.moved.map(f64::from), self.pivot.map(f64::from));
        [0, 1, 2].map(|i| {
            let turned = a[i][0] * p[0] + a[i][1] * p[1] + a[i][2] * p[2];
            [a[i][0], a[i][1], a[i][2], m[i] + p[i] - turned]
        })
    }

    /// Every number is one a file holds, the turn has length 1 and no scale is 0.
    pub fn check(&self) -> Result<()> {
        let all = (self.moved.iter())
            .chain(&self.turned)
            .chain(&self.scaled)
            .chain(&self.pivot);
        if all.into_iter().any(|v| !v.is_finite()) {
            return Err(refuse(
                "A place is made of numbers: one of these is none. Nothing was changed",
            ));
        }
        let length = (self.turned.iter())
            .map(|v| f64::from(*v).powi(2))
            .sum::<f64>()
            .sqrt();
        if (length - 1.0).abs() > 1e-3 {
            return Err(refuse(
                "A turn is a rotation of length 1: this one is not. Nothing was changed",
            ));
        }
        if self
            .scaled
            .iter()
            .any(|s| f64::from(*s).abs() < LEAST_SCALE)
        {
            return Err(refuse(
                "A scale of 0 would press the object flat, and nothing could turn or scale it back. Nothing was \
                 changed",
            ));
        }
        Ok(())
    }

    /// The same pose about another pivot: the object does not move.
    pub fn about(&self, pivot: [f32; 3]) -> Result<Place> {
        placed(&self.pose(), pivot, self)
    }
}

/// A rotation of length 1 as three rows of three, for column vectors.
fn rows_of(q: [f32; 4]) -> [[f64; 3]; 3] {
    let [x, y, z, w] = q.map(f64::from);
    let n = (x * x + y * y + z * z + w * w).sqrt();
    let [x, y, z, w] = if n > 0.0 {
        [x / n, y / n, z / n, w / n]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    };
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// Three rows of three that are a turn, as a rotation of length 1 (w not below 0).
fn turn_of(r: [[f64; 3]; 3]) -> [f64; 4] {
    let trace = r[0][0] + r[1][1] + r[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (r[2][1] - r[1][2]) / s,
            (r[0][2] - r[2][0]) / s,
            (r[1][0] - r[0][1]) / s,
            s / 4.0,
        ]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        let s = (1.0 + r[0][0] - r[1][1] - r[2][2]).sqrt() * 2.0;
        [
            s / 4.0,
            (r[0][1] + r[1][0]) / s,
            (r[0][2] + r[2][0]) / s,
            (r[2][1] - r[1][2]) / s,
        ]
    } else if r[1][1] > r[2][2] {
        let s = (1.0 + r[1][1] - r[0][0] - r[2][2]).sqrt() * 2.0;
        [
            (r[0][1] + r[1][0]) / s,
            s / 4.0,
            (r[1][2] + r[2][1]) / s,
            (r[0][2] - r[2][0]) / s,
        ]
    } else {
        let s = (1.0 + r[2][2] - r[0][0] - r[1][1]).sqrt() * 2.0;
        [
            (r[0][2] + r[2][0]) / s,
            (r[1][2] + r[2][1]) / s,
            s / 4.0,
            (r[1][0] - r[0][1]) / s,
        ]
    };
    let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    let side = if q[3] < 0.0 { -1.0 } else { 1.0 };
    q.map(|v| side * v / n)
}

/// `a`, then seen from outside it: the pose of what stands at `b` under something that stands at `a`.
pub fn under(a: &Pose, b: &Pose) -> Pose {
    [0, 1, 2].map(|i| {
        let row = |k: usize| a[i][0] * b[0][k] + a[i][1] * b[1][k] + a[i][2] * b[2][k];
        [row(0), row(1), row(2), row(3) + a[i][3]]
    })
}

/// How much larger a pose makes a volume; below 0 it mirrors.
pub fn volume(m: &Pose) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The pose that takes back what `m` does; `None` for one that presses space flat.
pub fn back(m: &Pose) -> Option<Pose> {
    let det = volume(m);
    let size = (m.iter().flat_map(|r| &r[..3]))
        .fold(0.0f64, |a, v| a.max(v.abs()))
        .powi(3);
    if !det.is_finite() || det.abs() <= size * 1e-12 || det == 0.0 {
        return None;
    }
    let c = |a: usize, b: usize, c: usize, d: usize| m[a][b] * m[c][d] - m[a][d] * m[c][b];
    let inv = [
        [
            c(1, 1, 2, 2) / det,
            -c(0, 1, 2, 2) / det,
            c(0, 1, 1, 2) / det,
        ],
        [
            -c(1, 0, 2, 2) / det,
            c(0, 0, 2, 2) / det,
            -c(0, 0, 1, 2) / det,
        ],
        [
            c(1, 0, 2, 1) / det,
            -c(0, 0, 2, 1) / det,
            c(0, 0, 1, 1) / det,
        ],
    ];
    Some([0, 1, 2].map(|i| {
        let t = -(inv[i][0] * m[0][3] + inv[i][1] * m[1][3] + inv[i][2] * m[2][3]);
        [inv[i][0], inv[i][1], inv[i][2], t]
    }))
}

/// Where `m` puts the point `p`.
pub fn point(m: &Pose, p: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
}

/// Where `m` turns the direction `d` (not moved, and scaled as `m` scales).
pub fn direction(m: &Pose, d: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|i| m[i][0] * d[0] + m[i][1] * d[1] + m[i][2] * d[2])
}

fn held(v: f64) -> Result<f32> {
    crate::edit::held(v)
}

/// The place about `pivot` that is the pose `m`. `like`: a place the object had, whose turn the new one stays on the
/// side of. Refused when the pose is no move, turn and scale: its axes are not at right angles (it is sheared), or
/// one of them has no length.
pub fn placed(m: &Pose, pivot: [f32; 3], like: &Place) -> Result<Place> {
    let column = |k: usize| [m[0][k], m[1][k], m[2][k]];
    let length = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let axes = [column(0), column(1), column(2)];
    let mut sizes = axes.map(length);
    if sizes.iter().any(|s| !s.is_finite() || *s < LEAST_SCALE) {
        return Err(refuse(
            "That pose presses the object flat along one of its axes: it is no move, turn and scale. Nothing was \
             changed",
        ));
    }
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        let dot: f64 = (0..3).map(|i| axes[a][i] * axes[b][i]).sum();
        if (dot / (sizes[a] * sizes[b])).abs() > SQUARE {
            return Err(refuse(
                "That pose is sheared: the object's own axes would no longer be at right angles to one another, \
                 which a move, a turn and a scale cannot hold. It comes from an object above it that is scaled \
                 unevenly and turned. Make that one's scale even, or keep the object where it hangs. Nothing was \
                 changed",
            ));
        }
    }
    let mut r = [0, 1, 2].map(|i| [0, 1, 2].map(|k| axes[k][i] / sizes[k]));
    // A mirrored pose is a turn and a scale below 0 along the first axis.
    if volume(m) < 0.0 {
        sizes[0] = -sizes[0];
        for row in &mut r {
            row[0] = -row[0];
        }
    }
    let mut q = turn_of(r);
    // A rotation and its negative are one turn: the one nearer the turn the object had is kept.
    let near: f64 = (q.iter().zip(like.turned))
        .map(|(a, b)| a * f64::from(b))
        .sum();
    if near < 0.0 {
        q = q.map(|v| -v);
    }
    let p = pivot.map(f64::from);
    let at = point(m, p);
    let place = Place {
        moved: [
            held(at[0] - p[0])?,
            held(at[1] - p[1])?,
            held(at[2] - p[2])?,
        ],
        turned: [held(q[0])?, held(q[1])?, held(q[2])?, held(q[3])?],
        scaled: [held(sizes[0])?, held(sizes[1])?, held(sizes[2])?],
        pivot,
    };
    place.check()?;
    Ok(place)
}

/// A turn by `degrees` about X, then about Y, then about Z of the space the object hangs in.
pub fn turned_by(degrees: [f32; 3]) -> [f32; 4] {
    let about = |axis: usize| {
        let half = f64::from(degrees[axis]).to_radians() / 2.0;
        let mut q = [0.0, 0.0, 0.0, half.cos()];
        q[axis] = half.sin();
        q
    };
    let q = then(then(about(0), about(1)), about(2));
    q.map(|v| v as f32)
}

/// The turn `first`, then the turn `second`, both about the axes of the space the object hangs in.
pub fn then(first: [f64; 4], second: [f64; 4]) -> [f64; 4] {
    let ([x1, y1, z1, w1], [x2, y2, z2, w2]) = (first, second);
    [
        w2 * x1 + x2 * w1 + y2 * z1 - z2 * y1,
        w2 * y1 + y2 * w1 + z2 * x1 - x2 * z1,
        w2 * z1 + z2 * w1 + x2 * y1 - y2 * x1,
        w2 * w1 - x2 * x1 - y2 * y1 - z2 * z1,
    ]
}

/// A turn as degrees about X, then Y, then Z ([`turned_by`] gives the same turn back). Where the turn about Y is a
/// quarter turn, X and Z are one axis and the whole of it is said as X.
pub fn degrees_of(q: [f32; 4]) -> [f32; 3] {
    let r = rows_of(q);
    let sin_y = (-r[2][0]).clamp(-1.0, 1.0);
    let (x, y, z) = if sin_y.abs() > 1.0 - 1e-9 {
        // r[2][0] = -+1: only the sum or the difference of X and Z is left.
        let x = if sin_y > 0.0 {
            r[0][1].atan2(r[1][1])
        } else {
            (-r[0][1]).atan2(r[1][1])
        };
        (x, sin_y.asin(), 0.0)
    } else {
        (r[2][1].atan2(r[2][2]), sin_y.asin(), r[1][0].atan2(r[0][0]))
    };
    [x, y, z].map(|v| {
        let d = v.to_degrees();
        // The nearest ten-thousandth: 90 is shown as 90.
        ((d * 1e4).round() / 1e4) as f32
    })
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
