//! Shapes a scene starts from: a plane, a box, a cylinder and a sphere, each made by a few numbers.
//!
//! A shape is made as a source mesh and written as an item mesh file at once ([`make`]), so it is a file the game's
//! reader takes like any other mesh of a scene. All are centred on the origin of their own space, in the file's
//! axes with Y up:
//!
//! | Shape | Points | Faces | Triangles in the file | Vertices in the file |
//! |---|---|---|---|---|
//! | Plane, `a` by `b` squares | (a+1)(b+1) | a*b of four corners | 2ab | (a+1)(b+1) |
//! | Box | 8 | 6 of four corners | 12 | 24 |
//! | Cylinder, `n` sides, with ends | 2n | n of four corners, 2 of n | 4n - 4 | 4n + 2 |
//! | Cylinder, `n` sides, open | 2n | n of four corners | 2n | 2n + 2 |
//! | Sphere, `a` around, `r` rings | a(r-1) + 2 | a(r-2) of four corners, 2a of three | 2a(r-1) | (a+1)(r-1) + 2a |
//!
//! A file holds more vertices than the shape has points wherever one point has two normals (a box's corner) or two
//! places in the picture (the seam of a cylinder and of a sphere).
//!
//! Winding and normals: a face's corners are in the order whose own normal ([`looks`]) is the normal stored at them,
//! pointing out of the shape. The real client's item meshes are wound that way (`prim_tests.rs` counts them in a
//! client when one is at hand); a face made here that came out the other way round is turned before it is kept.
//!
//! The picture: U runs to the right and V down, each from 0 to 1. A plane and each side of a box take the whole
//! picture; a cylinder's side and a sphere take it once around, with the seam at the back; a cylinder's ends take a
//! disc out of its middle.

use std::f64::consts::PI;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::mesh::MeshNow;
use crate::edit::{Corner, EditMesh, Face, Kind, NO_PLACE, Point, PointId, file, refuse};
use crate::error::Result;

/// The largest a shape is along one axis, and the smallest.
pub const MOST_SIZE: f32 = 100_000.0;
pub const LEAST_SIZE: f32 = 1e-4;
/// The most squares along one side of a plane, sides of a cylinder, and parts of a sphere around and from pole to
/// pole.
pub const MOST_SQUARES: u32 = 128;
pub const MOST_SIDES: u32 = 128;
pub const MOST_AROUND: u32 = 128;
pub const MOST_RINGS: u32 = 64;

/// A shape and the numbers that make it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "camelCase")]
pub enum Prim {
    /// Flat in X and Z, looking up along Y: `size` along X and Z, cut into `squares` along each.
    Plane { size: [f32; 2], squares: [u32; 2] },
    /// `size` along X, Y and Z.
    Box { size: [f32; 3] },
    /// Standing along Y. `ends`: closed at the top and the bottom.
    Cylinder {
        radius: f32,
        height: f32,
        sides: u32,
        ends: bool,
    },
    /// Its poles on Y: `around` parts around, `rings` from pole to pole.
    Sphere {
        radius: f32,
        around: u32,
        rings: u32,
    },
}

fn size_ok(what: &str, v: f32) -> Result<()> {
    if !v.is_finite() || !(LEAST_SIZE..=MOST_SIZE).contains(&v) {
        return Err(refuse(format!(
            "{what} is a number from {LEAST_SIZE} to {MOST_SIZE}. Nothing was made"
        )));
    }
    Ok(())
}

fn count_ok(what: &str, n: u32, least: u32, most: u32) -> Result<()> {
    if !(least..=most).contains(&n) {
        return Err(refuse(format!(
            "{what} is a whole number from {least} to {most}. Nothing was made"
        )));
    }
    Ok(())
}

impl Prim {
    /// The numbers are ones a shape can be made of.
    pub fn check(&self) -> Result<()> {
        match *self {
            Prim::Plane { size, squares } => {
                size_ok("A plane's width", size[0])?;
                size_ok("A plane's depth", size[1])?;
                count_ok("The squares across a plane", squares[0], 1, MOST_SQUARES)?;
                count_ok("The squares along a plane", squares[1], 1, MOST_SQUARES)
            }
            Prim::Box { size } => {
                size_ok("A box's width", size[0])?;
                size_ok("A box's height", size[1])?;
                size_ok("A box's depth", size[2])
            }
            Prim::Cylinder {
                radius,
                height,
                sides,
                ..
            } => {
                size_ok("A cylinder's radius", radius)?;
                size_ok("A cylinder's height", height)?;
                count_ok("The sides of a cylinder", sides, 3, MOST_SIDES)
            }
            Prim::Sphere {
                radius,
                around,
                rings,
            } => {
                size_ok("A sphere's radius", radius)?;
                count_ok("The parts around a sphere", around, 3, MOST_AROUND)?;
                count_ok("The rings of a sphere", rings, 2, MOST_RINGS)
            }
        }
    }

    /// The shape's kind, as an object made of it is first named.
    pub fn name(&self) -> &'static str {
        match self {
            Prim::Plane { .. } => "Plane",
            Prim::Box { .. } => "Box",
            Prim::Cylinder { .. } => "Cylinder",
            Prim::Sphere { .. } => "Sphere",
        }
    }

    /// The shape and its numbers in words.
    pub fn words(&self) -> String {
        match *self {
            Prim::Plane { size, squares } => format!(
                "Plane {} by {}, {} by {} squares",
                size[0], size[1], squares[0], squares[1]
            ),
            Prim::Box { size } => format!("Box {} by {} by {}", size[0], size[1], size[2]),
            Prim::Cylinder {
                radius,
                height,
                sides,
                ends,
            } => format!(
                "Cylinder of radius {radius} and height {height}, {sides} sides, {}",
                if ends { "closed" } else { "open" }
            ),
            Prim::Sphere {
                radius,
                around,
                rings,
            } => format!("Sphere of radius {radius}, {around} around, {rings} rings"),
        }
    }
}

type V3 = [f64; 3];

/// A face's own normal from its corners in their order (its area along each axis): the way it looks.
pub fn looks(at: &[V3]) -> V3 {
    let mut n = [0f64; 3];
    for (k, a) in at.iter().enumerate() {
        let b = at[(k + 1) % at.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

struct Builder {
    mesh: EditMesh,
    at: Vec<V3>,
}

impl Builder {
    fn new() -> Self {
        Self {
            mesh: EditMesh::new(Kind::Item),
            at: Vec::new(),
        }
    }

    fn point(&mut self, at: V3) -> Result<PointId> {
        self.at.push(at);
        self.mesh.add_point(Point {
            at: at.map(|v| v as f32),
            skin: None,
            frames: Vec::new(),
        })
    }

    /// A face of the corners (point, normal, uv), kept in the order that looks the way its normals point.
    fn face(&mut self, mut corners: Vec<(PointId, V3, [f64; 2])>) -> Result<()> {
        let at: Vec<V3> = corners.iter().map(|c| self.at[c.0 as usize]).collect();
        let n = looks(&at);
        let agree: f64 = (corners.iter())
            .map(|c| n[0] * c.1[0] + n[1] * c.1[1] + n[2] * c.1[2])
            .sum();
        if agree < 0.0 {
            corners.reverse();
        }
        let corners = (corners.into_iter())
            .map(|(point, normal, uv)| Corner {
                point,
                uv: uv.map(|v| v as f32),
                normal: normal.map(|v| v as f32),
                frame_normals: Vec::new(),
                vertex: NO_PLACE,
            })
            .collect();
        self.mesh.add_face(Face {
            corners,
            place: NO_PLACE,
        })?;
        Ok(())
    }
}

fn plane(b: &mut Builder, size: [f32; 2], squares: [u32; 2]) -> Result<()> {
    let (w, d) = (f64::from(size[0]), f64::from(size[1]));
    let (a, c) = (squares[0] as usize, squares[1] as usize);
    let mut ids = Vec::with_capacity((a + 1) * (c + 1));
    for j in 0..=c {
        for i in 0..=a {
            let (u, v) = (i as f64 / a as f64, j as f64 / c as f64);
            ids.push(b.point([(u - 0.5) * w, 0.0, (0.5 - v) * d])?);
        }
    }
    let up = [0.0, 1.0, 0.0];
    for j in 0..c {
        for i in 0..a {
            let corner = |i: usize, j: usize| {
                (
                    ids[j * (a + 1) + i],
                    up,
                    [i as f64 / a as f64, j as f64 / c as f64],
                )
            };
            b.face(vec![
                corner(i, j),
                corner(i + 1, j),
                corner(i + 1, j + 1),
                corner(i, j + 1),
            ])?;
        }
    }
    Ok(())
}

fn boxed(b: &mut Builder, size: [f32; 3]) -> Result<()> {
    let h = size.map(|s| f64::from(s) / 2.0);
    let mut ids = [0; 8];
    for (k, id) in ids.iter_mut().enumerate() {
        let sign = |bit: usize| if k >> bit & 1 == 1 { 1.0 } else { -1.0 };
        *id = b.point([sign(0) * h[0], sign(1) * h[1], sign(2) * h[2]])?;
    }
    // Each side: the axis it looks along, which way, and the two axes its picture runs along (right, then down).
    for (axis, out) in [
        (0, 1.0),
        (0, -1.0),
        (1, 1.0),
        (1, -1.0),
        (2, 1.0),
        (2, -1.0),
    ] {
        let (right, down) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut normal = [0.0; 3];
        normal[axis] = out;
        let mut corners = Vec::with_capacity(4);
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let mut k = 0;
            if out > 0.0 {
                k |= 1 << axis;
            }
            if u > 0.5 {
                k |= 1 << right;
            }
            if v < 0.5 {
                k |= 1 << down;
            }
            corners.push((ids[k], normal, [u, v]));
        }
        b.face(corners)?;
    }
    Ok(())
}

fn cylinder(b: &mut Builder, radius: f32, height: f32, sides: u32, ends: bool) -> Result<()> {
    let (r, h, n) = (f64::from(radius), f64::from(height) / 2.0, sides as usize);
    // The seam is at the back (-Z): the picture's middle is at the front.
    let angle = |i: usize| PI + 2.0 * PI * i as f64 / n as f64;
    let out = |i: usize| [angle(i).sin(), 0.0, angle(i).cos()];
    let (mut top, mut bottom) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let o = out(i);
        top.push(b.point([o[0] * r, h, o[2] * r])?);
        bottom.push(b.point([o[0] * r, -h, o[2] * r])?);
    }
    for i in 0..n {
        let next = (i + 1) % n;
        let (u0, u1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
        b.face(vec![
            (top[i], out(i), [u0, 0.0]),
            (top[next], out(next), [u1, 0.0]),
            (bottom[next], out(next), [u1, 1.0]),
            (bottom[i], out(i), [u0, 1.0]),
        ])?;
    }
    if ends {
        for (ring, y) in [(&top, 1.0), (&bottom, -1.0)] {
            let corners = (0..n)
                .map(|i| {
                    let o = out(i);
                    (
                        ring[i],
                        [0.0, y, 0.0],
                        [0.5 + o[0] * 0.5, 0.5 - o[2] * y * 0.5],
                    )
                })
                .collect();
            b.face(corners)?;
        }
    }
    Ok(())
}

fn sphere(b: &mut Builder, radius: f32, around: u32, rings: u32) -> Result<()> {
    let (r, a, n) = (f64::from(radius), around as usize, rings as usize);
    let out = |i: usize, j: usize| {
        let (turn, tilt) = (
            PI + 2.0 * PI * i as f64 / a as f64,
            PI * j as f64 / n as f64,
        );
        [tilt.sin() * turn.sin(), tilt.cos(), tilt.sin() * turn.cos()]
    };
    let top = b.point([0.0, r, 0.0])?;
    let mut ring = Vec::with_capacity(n.saturating_sub(1));
    for j in 1..n {
        let mut ids = Vec::with_capacity(a);
        for i in 0..a {
            let o = out(i, j);
            ids.push(b.point([o[0] * r, o[1] * r, o[2] * r])?);
        }
        ring.push(ids);
    }
    let bottom = b.point([0.0, -r, 0.0])?;
    let uv = |i: f64, j: usize| [i / a as f64, j as f64 / n as f64];
    for i in 0..a {
        let next = (i + 1) % a;
        let (u0, u1) = (i as f64, (i + 1) as f64);
        b.face(vec![
            (top, [0.0, 1.0, 0.0], uv(u0 + 0.5, 0)),
            (ring[0][next], out(next, 1), uv(u1, 1)),
            (ring[0][i], out(i, 1), uv(u0, 1)),
        ])?;
        for j in 1..n - 1 {
            b.face(vec![
                (ring[j - 1][i], out(i, j), uv(u0, j)),
                (ring[j - 1][next], out(next, j), uv(u1, j)),
                (ring[j][next], out(next, j + 1), uv(u1, j + 1)),
                (ring[j][i], out(i, j + 1), uv(u0, j + 1)),
            ])?;
        }
        b.face(vec![
            (bottom, [0.0, -1.0, 0.0], uv(u0 + 0.5, n)),
            (ring[n - 2][i], out(i, n - 1), uv(u0, n - 1)),
            (ring[n - 2][next], out(next, n - 1), uv(u1, n - 1)),
        ])?;
    }
    Ok(())
}

/// An item mesh file of one triangle: what a new mesh is written over. Nothing of it stays in the file made.
pub(crate) fn seed() -> Vec<u8> {
    let mut out = 0u32.to_le_bytes().to_vec();
    out.extend_from_slice(&3u32.to_le_bytes());
    for at in [[0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
        for v in at.iter().chain(&[0.0, 1.0, 0.0]).chain(&at[..2]) {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    out.extend_from_slice(&1u32.to_le_bytes());
    for i in [0u16, 1, 2] {
        out.extend_from_slice(&i.to_le_bytes());
    }
    // The span and the count of vertex frames: none.
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

/// `mesh`, made here and in no file yet, written as an item mesh file.
pub(crate) fn written(mut mesh: EditMesh, from: &str) -> Result<MeshNow> {
    let baked = file::bake(&mut mesh, &seed())?;
    Ok(MeshNow {
        kind: Kind::Item,
        bytes: Arc::new(baked.bytes),
        mesh: Some(Arc::new(mesh)),
        from: from.to_owned(),
        era: 0,
    })
}

/// The shape as a source mesh, written as an item mesh file.
pub fn make(prim: &Prim) -> Result<MeshNow> {
    prim.check()?;
    let mut b = Builder::new();
    match *prim {
        Prim::Plane { size, squares } => plane(&mut b, size, squares)?,
        Prim::Box { size } => boxed(&mut b, size)?,
        Prim::Cylinder {
            radius,
            height,
            sides,
            ends,
        } => cylinder(&mut b, radius, height, sides, ends)?,
        Prim::Sphere {
            radius,
            around,
            rings,
        } => sphere(&mut b, radius, around, rings)?,
    }
    written(b.mesh, &prim.words())
}

#[cfg(test)]
#[path = "prim_tests.rs"]
mod tests;
