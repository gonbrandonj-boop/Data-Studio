//! What of a map a view can see, so the rest is not sent to the graphics card: the planes of the view, and for
//! each model the boxes around stretches of its placements, in the order they are drawn in. Nothing is put in
//! another order: a view draws some stretches of the same list, each with the instance it starts at, so two things
//! at one depth are still drawn in the order they always were, and the picture is the one drawing every placement
//! gives. What is left out lies wholly outside the view (or, for grass, past the distance it is gone at), by a
//! margin far over what the sums here and the graphics card's own can be off by. The view's far end is not one of
//! the planes: the graphics card finds it from the difference of two nearly equal numbers, some units off either
//! way (near 0.5 and far 5120: about ten), so what lies just past it is left to the card to drop.

use crate::scene::Mesh;
use crate::view::{M4, V3, add, dot, scale, sub};

/// A leaf of a model's tree holds this many placements at most.
const LEAF: u32 = 4;
/// Two stretches with this many placements between them, or fewer, are drawn as one: a few placements out of view
/// cost less than another draw call. For a model whose weight is not known; [`Spans::of`] works it out.
const GAP: u32 = 16;
/// The most stretches of one model a view draws; with more, those with the fewest placements between them are
/// drawn as one.
const MOST_RUNS: usize = 8;
/// A draw call is taken to cost what this many triangles out of view cost: the placements left between two
/// stretches drawn as one are worth less than the calls drawing them apart would add.
const CALL: usize = 2048;
/// A view draws about this many stretches of a model's meshes at most, between them all.
const MOST_CALLS: usize = 32;
/// A box is outside a plane only when it is this far beyond it, and this part of its largest coordinate more.
const MARGIN: f32 = 0.01;
const MARGIN_PART: f32 = 1e-4;

/// How much of a box a view sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Seen {
    None,
    Some,
    All,
}

/// The planes of a view, its four sides and its near end: a point `p` is in view when `n . p + d >= 0` for each
/// (`n` of length 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Frustum {
    planes: [[f32; 4]; 5],
}

impl Frustum {
    /// The planes of the view `m` draws (`view_projection`: row vectors, depth 0 to 1). A plane that is not a number
    /// is left out, so nothing is outside it.
    pub fn of(m: &M4) -> Self {
        let column = |j: usize| [m[0][j], m[1][j], m[2][j], m[3][j]];
        let (x, y, z, w) = (column(0), column(1), column(2), column(3));
        let sum = |a: [f32; 4], b: [f32; 4], sign: f32| {
            std::array::from_fn::<f32, 4, _>(|k| a[k] + sign * b[k])
        };
        let planes = [
            sum(w, x, 1.0),
            sum(w, x, -1.0),
            sum(w, y, 1.0),
            sum(w, y, -1.0),
            z,
        ]
        .map(|p| {
            let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            match length > 0.0 && length.is_finite() && p[3].is_finite() {
                true => p.map(|v| v / length),
                // Nothing is outside this one.
                false => [0.0, 0.0, 0.0, f32::INFINITY],
            }
        });
        Self { planes }
    }

    /// How much of the box `lo`..`hi` is in view: `None` only when all of it is outside one plane by the margin,
    /// `All` only when all of it is inside every plane.
    pub fn sees(&self, lo: V3, hi: V3) -> Seen {
        let largest = (lo.iter().chain(&hi)).fold(0.0f32, |most, v| most.max(v.abs()));
        let margin = MARGIN + MARGIN_PART * largest;
        let mut seen = Seen::All;
        for [a, b, c, d] in self.planes {
            let n = [a, b, c];
            // The box's corner farthest along the plane's normal, and the one farthest against it.
            let far: V3 = std::array::from_fn(|k| if n[k] >= 0.0 { hi[k] } else { lo[k] });
            let near: V3 = std::array::from_fn(|k| if n[k] >= 0.0 { lo[k] } else { hi[k] });
            if dot(n, far) + d < -margin {
                return Seen::None;
            }
            // Not a number: not known to be inside.
            let inside = dot(n, near) + d;
            if inside.is_nan() || inside < 0.0 {
                seen = Seen::Some;
            }
        }
        seen
    }
}

/// How much of the box `lo`..`hi` is within `gone` of `from`: `None` only when all of it is farther, by the margin.
fn within(from: V3, gone: f32, lo: V3, hi: V3) -> Seen {
    let largest = (lo.iter().chain(&hi)).fold(0.0f32, |most, v| most.max(v.abs()));
    let margin = MARGIN + MARGIN_PART * largest.max(gone);
    let (mut nearest, mut farthest) = (0.0f32, 0.0f32);
    for k in 0..3 {
        let outside = (lo[k] - from[k]).max(from[k] - hi[k]).max(0.0);
        let across = (from[k] - lo[k]).abs().max((hi[k] - from[k]).abs());
        nearest += outside * outside;
        farthest += across * across;
    }
    let reach = gone + margin;
    if nearest > reach * reach {
        Seen::None
    } else if farthest <= gone * gone {
        Seen::All
    } else {
        Seen::Some
    }
}

/// The box around every vertex `meshes` draw: what a placement of the model can cover.
pub fn bounds(meshes: &[Mesh]) -> (V3, V3) {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let mut sound = true;
    for vertex in meshes.iter().flat_map(|m| &m.vertices) {
        for k in 0..3 {
            sound &= vertex[k].is_finite();
            lo[k] = lo[k].min(vertex[k]);
            hi[k] = hi[k].max(vertex[k]);
        }
    }
    match sound {
        true => (lo, hi),
        // A vertex that is no number can be anywhere.
        false => ([f32::NEG_INFINITY; 3], [f32::INFINITY; 3]),
    }
}

/// The sphere around the box `lo`..`hi` as `instance` (right, up, forward, position) places it, however it turns,
/// sizes or skews it: the box's middle as placed and the distance to its farthest corner, a little over.
pub fn sphere(instance: &[f32; 12], lo: V3, hi: V3) -> (V3, f32) {
    let row = |k: usize| [instance[k], instance[k + 1], instance[k + 2]];
    let (middle, half) = (scale(add(lo, hi), 0.5), scale(sub(hi, lo), 0.5));
    let center = add(
        row(9),
        add(
            scale(row(0), middle[0]),
            add(scale(row(3), middle[1]), scale(row(6), middle[2])),
        ),
    );
    let (r, u, f) = (
        scale(row(0), half[0]),
        scale(row(3), half[1]),
        scale(row(6), half[2]),
    );
    // A corner and the one opposite it are as far from the middle: four of the eight are tried.
    let radius = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
        .into_iter()
        .map(|(a, b)| {
            let corner = add(r, add(scale(u, a), scale(f, b)));
            dot(corner, corner).sqrt()
        })
        .fold(0.0f32, f32::max);
    let largest = center.iter().fold(0.0f32, |most, v| most.max(v.abs()));
    (center, radius * 1.0001 + 1e-4 * largest + 1e-3)
}

/// A stretch of a model's placements: the first, and how many.
pub type Run = (u32, u32);

/// One box of a model's tree: around the placements `first..first + count`. A branch's two halves are the nodes
/// `left` and `left + 1`; a leaf has `left` 0.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Node {
    lo: V3,
    hi: V3,
    first: u32,
    count: u32,
    left: u32,
}

/// A model's placements, in the order they are drawn in, in a tree of boxes: each box is around a stretch of
/// placements that follow one another in that order.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Spans {
    nodes: Vec<Node>,
    /// The largest of the placements' spheres' radii.
    widest: f32,
    /// Stretches with this many placements between them or fewer are drawn as one, and the most stretches drawn.
    gap: u32,
    most: usize,
}

impl Spans {
    /// The tree over `spheres` (centre, radius), one for each placement in the order they are drawn in.
    pub fn over(spheres: &[(V3, f32)]) -> Self {
        let mut spans = Self {
            nodes: Vec::with_capacity(spheres.len() / LEAF as usize * 2 + 1),
            widest: spheres.iter().fold(0.0, |most, s| s.1.max(most)),
            gap: GAP,
            most: MOST_RUNS,
        };
        if !spheres.is_empty() {
            spans.nodes.push(Node::around(spheres, 0));
            spans.split(0, spheres);
        }
        spans
    }

    /// The tree over the placements `instances` of a model that draws `meshes`.
    pub fn of(meshes: &[Mesh], instances: &[[f32; 12]]) -> Self {
        let (lo, hi) = bounds(meshes);
        let spheres: Vec<(V3, f32)> = instances.iter().map(|i| sphere(i, lo, hi)).collect();
        // Each stretch is a call for each mesh, and each placement out of view all the model's triangles.
        let triangles: usize = meshes.iter().map(|m| m.indices.len() / 3).sum();
        let gap = CALL * meshes.len().max(1) / triangles.max(1);
        Self {
            gap: gap.clamp(1, 64) as u32,
            most: (MOST_CALLS / meshes.len().max(1)).clamp(2, MOST_RUNS),
            ..Self::over(&spheres)
        }
    }

    fn split(&mut self, at: usize, spheres: &[(V3, f32)]) {
        let Node { first, count, .. } = self.nodes[at];
        if count <= LEAF {
            return;
        }
        let half = count / 2;
        let left = self.nodes.len();
        let part = |from: u32, to: u32| Node::around(&spheres[from as usize..to as usize], from);
        self.nodes.push(part(first, first + half));
        self.nodes.push(part(first + half, first + count));
        self.nodes[at].left = left as u32;
        self.split(left, spheres);
        self.split(left + 1, spheres);
    }

    /// Adds to `runs` the stretches of placements `frustum` can see, in rising order and apart: every placement
    /// whose sphere is in view is in one, and with all of them in view there is one stretch, of them all. With
    /// `gone` (a point and a distance, the grass's: a pixel that far from the point is not drawn), a placement whose
    /// sphere is all farther from the point than that is left out too; farther by the widest sphere's radius and
    /// more, as the place the graphics card works out for a pixel of a thin triangle can lie off the triangle, by
    /// less than the triangle's size.
    pub fn seen(&self, frustum: &Frustum, gone: Option<(V3, f32)>, runs: &mut Vec<Run>) {
        let gone = gone.map(|(point, distance)| (point, distance + self.widest));
        let from = runs.len();
        if !self.nodes.is_empty() {
            self.walk(0, frustum, gone, runs, from);
        }
        // Too many stretches: those nearest one another become one, until they are few.
        let mut gap = self.gap;
        while runs.len() - from > self.most {
            gap = gap.saturating_mul(4);
            let mut kept = from;
            for at in from + 1..runs.len() {
                let (first, count) = runs[at];
                let last = &mut runs[kept];
                if first - (last.0 + last.1) <= gap {
                    last.1 = first + count - last.0;
                } else {
                    kept += 1;
                    runs[kept] = (first, count);
                }
            }
            runs.truncate(kept + 1);
        }
    }

    fn walk(
        &self,
        at: usize,
        frustum: &Frustum,
        gone: Option<(V3, f32)>,
        runs: &mut Vec<Run>,
        from: usize,
    ) {
        let node = &self.nodes[at];
        let mut seen = frustum.sees(node.lo, node.hi);
        if let (Some((point, distance)), true) = (gone, seen != Seen::None) {
            seen = seen.min(within(point, distance, node.lo, node.hi));
        }
        match (seen, node.left) {
            (Seen::None, _) => {}
            (Seen::Some, left) if left != 0 => {
                self.walk(left as usize, frustum, gone, runs, from);
                self.walk(left as usize + 1, frustum, gone, runs, from);
            }
            _ => match runs[from..].last_mut() {
                Some(last) if node.first - (last.0 + last.1) <= self.gap => {
                    last.1 = node.first + node.count - last.0;
                }
                _ => runs.push((node.first, node.count)),
            },
        }
    }
}

impl Node {
    /// The leaf around `spheres`, the placements from `first` on. A sphere that is no number is anywhere.
    fn around(spheres: &[(V3, f32)], first: u32) -> Self {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        let mut sound = true;
        for (center, radius) in spheres {
            sound &= radius.is_finite() && center.iter().all(|v| v.is_finite());
            for k in 0..3 {
                lo[k] = lo[k].min(center[k] - radius);
                hi[k] = hi[k].max(center[k] + radius);
            }
        }
        if !sound {
            (lo, hi) = ([f32::NEG_INFINITY; 3], [f32::INFINITY; 3]);
        }
        Self {
            lo,
            hi,
            first,
            count: spheres.len() as u32,
            left: 0,
        }
    }
}

/// A stretch of the terrain's indices: the first, how many, and the box around the ground they draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    pub first: u32,
    pub count: u32,
    pub lo: V3,
    pub hi: V3,
}

/// `indices` (triangles of `vertices`: position first) cut into stretches that follow one another, a new one where
/// the ground's `z` passes into the next strip `deep` wide, the stretches' first indices counted from `first`. The
/// indices stay as they are: a view draws the stretches it can see, in their order.
pub fn bands(vertices: &[[f32; 6]], indices: &[u32], first: u32, deep: f32) -> Vec<Band> {
    let mut bands: Vec<Band> = Vec::new();
    let mut strip = None;
    for (at, triangle) in indices.chunks(3).enumerate() {
        let corners = triangle.iter().filter_map(|&i| vertices.get(i as usize));
        let z = corners.map(|v| v[2]).fold(f32::INFINITY, f32::min);
        let of = (z / deep).floor();
        if strip != Some(of.to_bits()) {
            strip = Some(of.to_bits());
            bands.push(Band {
                first: first + at as u32 * 3,
                count: 0,
                lo: [f32::INFINITY; 3],
                hi: [f32::NEG_INFINITY; 3],
            });
        }
        let Some(band) = bands.last_mut() else {
            continue;
        };
        band.count += triangle.len() as u32;
        // A triangle with a corner that is missing or no number can be anywhere.
        let mut sound = triangle.len() == 3;
        for &corner in triangle {
            let vertex = vertices.get(corner as usize);
            sound &= vertex.is_some_and(|v| v[..3].iter().all(|c| c.is_finite()));
            for (k, c) in vertex.iter().flat_map(|v| v[..3].iter().enumerate()) {
                band.lo[k] = band.lo[k].min(*c);
                band.hi[k] = band.hi[k].max(*c);
            }
        }
        if !sound {
            (band.lo, band.hi) = ([f32::NEG_INFINITY; 3], [f32::INFINITY; 3]);
        }
    }
    bands
}

/// Adds to `runs` the stretches of indices of `bands` (which follow one another) that `frustum` can see, those next
/// to one another as one.
pub fn bands_seen(bands: &[Band], frustum: &Frustum, runs: &mut Vec<Run>) {
    let from = runs.len();
    for band in bands {
        if frustum.sees(band.lo, band.hi) == Seen::None {
            continue;
        }
        match runs[from..].last_mut() {
            Some(last) if last.0 + last.1 == band.first => last.1 += band.count,
            _ => runs.push((band.first, band.count)),
        }
    }
}

#[cfg(test)]
#[path = "cull_tests.rs"]
mod tests;
