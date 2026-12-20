//! What a pixel's ray meets: a placement's bounding sphere first, as a quick cull, then its box and its triangles in
//! the model's own space, so a small thing in front of a large one's sphere is the one named. The placements are kept
//! in cells over x and z (`Picks`), so a ray is asked only about those it passes over, and a model's triangles in a
//! tree of boxes (`pick_tree.rs`), so it is tested against the few it passes near.

use std::sync::Arc;

use crate::pick_tree::Tree;
use crate::scene::Mesh;
use crate::view::{V3, add, cross, dot, scale, sub};

/// A model as a pick tests it, in its own space: its box and its triangles.
#[derive(Debug, Default, PartialEq)]
pub struct Shape {
    pub lo: V3,
    pub hi: V3,
    /// In the order their tree put them, which is not the meshes'.
    pub triangles: Vec<[V3; 3]>,
    /// The tree of boxes over `triangles`: made with them, so a shape is made by `new` or `of` only.
    tree: Tree,
}

impl Shape {
    /// The box `lo`..`hi` and `triangles`, in a tree a pick walks.
    pub fn new(lo: V3, hi: V3, mut triangles: Vec<[V3; 3]>) -> Self {
        let tree = Tree::over(&mut triangles);
        Self {
            lo,
            hi,
            triangles,
            tree,
        }
    }

    /// The box `lo`..`hi` and the triangles of `meshes` (whose indices are checked by the caller).
    pub fn of(meshes: &[Mesh], lo: V3, hi: V3) -> Arc<Self> {
        let point = |m: &Mesh, i: u32| {
            m.vertices
                .get(i as usize)
                .map_or([0.0; 3], |v| [v[0], v[1], v[2]])
        };
        let triangles = meshes
            .iter()
            .flat_map(|m| {
                (m.indices.as_chunks::<3>().0.iter())
                    .map(move |[a, b, c]| [point(m, *a), point(m, *b), point(m, *c)])
            })
            .collect();
        Arc::new(Self::new(lo, hi, triangles))
    }
}

/// A model-space point placed by `instance` (right, up, forward, position).
pub fn placed(instance: &[f32; 12], p: V3) -> V3 {
    let row = |k: usize| [instance[k], instance[k + 1], instance[k + 2]];
    add(
        row(9),
        add(
            scale(row(0), p[0]),
            add(scale(row(3), p[1]), scale(row(6), p[2])),
        ),
    )
}

/// The eight world-space corners of `shape`'s box as `instance` places it: bit 0 of the index takes the high x, bit 1
/// the high y, bit 2 the high z.
pub fn corners(instance: &[f32; 12], shape: &Shape) -> [V3; 8] {
    std::array::from_fn(|i| {
        let pick = |bit: usize, k: usize| {
            if i & bit == 0 {
                shape.lo[k]
            } else {
                shape.hi[k]
            }
        };
        placed(instance, [pick(1, 0), pick(2, 1), pick(4, 2)])
    })
}

/// The ray as the model placed by `instance` sees it, in its own space: origin and direction. `None` when the
/// placement squashes the model flat.
fn local_ray(origin: V3, direction: V3, instance: &[f32; 12]) -> Option<(V3, V3)> {
    let row = |k: usize| [instance[k], instance[k + 1], instance[k + 2]];
    let (r, u, f) = (row(0), row(3), row(6));
    // world = model * [r; u; f] + position, so model = (world - position) * the inverse, whose columns are these.
    let columns = [cross(u, f), cross(f, r), cross(r, u)];
    let det = dot(r, columns[0]);
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let local = |w: V3| {
        [
            dot(w, columns[0]) / det,
            dot(w, columns[1]) / det,
            dot(w, columns[2]) / det,
        ]
    };
    // A linear map keeps the ray's parameter, so a t found here is the distance in the world.
    Some((local(sub(origin, row(9))), local(direction)))
}

/// How far along the ray (`direction` of length 1) it meets the model `shape` placed by `instance`: the nearest of
/// its triangles, or its box when it has none; `None` when it misses, or when the placement squashes the model flat.
/// Only the triangles in the boxes of the shape's tree the ray passes are tried; the answer is the one trying every
/// triangle gives (`hit_shape_trying_every`).
pub fn hit_shape(origin: V3, direction: V3, instance: &[f32; 12], shape: &Shape) -> Option<f32> {
    let (o, d) = local_ray(origin, direction, instance)?;
    let near = through_box(o, d, shape.lo, shape.hi)?;
    if shape.triangles.is_empty() {
        return Some(near);
    }
    let (slack, pad) = shape.tree.margins(o);
    let hit = |t: &[V3; 3]| hit_triangle(o, d, t, slack);
    if shape.tree.is_empty() {
        return shape
            .triangles
            .iter()
            .filter_map(hit)
            .min_by(f32::total_cmp);
    }
    shape.tree.nearest(&shape.triangles, o, d, pad, hit)
}

/// `hit_shape` without the tree: every triangle of the shape tried. What the tree's answer is checked against, and
/// the pick's time before it had one.
#[cfg(test)]
pub fn hit_shape_trying_every(
    origin: V3,
    direction: V3,
    instance: &[f32; 12],
    shape: &Shape,
) -> Option<f32> {
    let (o, d) = local_ray(origin, direction, instance)?;
    let near = through_box(o, d, shape.lo, shape.hi)?;
    if shape.triangles.is_empty() {
        return Some(near);
    }
    let (slack, _) = shape.tree.margins(o);
    (shape.triangles.iter())
        .filter_map(|t| hit_triangle(o, d, t, slack))
        .min_by(f32::total_cmp)
}

/// The nearest of `items` the ray (`direction` of length 1) meets, and how far: each one's sphere (`center`, `radius`)
/// culls first; the rest are tried nearest sphere first and the search stops once a sphere begins past the nearest hit,
/// so only the few in front have their triangles tested.
pub fn nearest<T>(
    origin: V3,
    direction: V3,
    items: impl IntoIterator<Item = T>,
    of: impl Fn(&T) -> (V3, f32, &[f32; 12], &Shape),
) -> Option<(f32, T)> {
    nearest_by(origin, direction, items, of, hit_shape)
}

/// `nearest`, with the way a model is tested given (`hit_shape`, or in a test the one that tries every triangle).
pub fn nearest_by<T>(
    origin: V3,
    direction: V3,
    items: impl IntoIterator<Item = T>,
    of: impl Fn(&T) -> (V3, f32, &[f32; 12], &Shape),
    hit: impl Fn(V3, V3, &[f32; 12], &Shape) -> Option<f32>,
) -> Option<(f32, T)> {
    let mut near: Vec<(f32, T)> = (items.into_iter())
        .filter_map(|item| {
            let (center, radius, _, _) = of(&item);
            crate::view::hit_sphere(origin, direction, center, radius)?;
            // No point of the sphere is nearer than this.
            let enter = (dot(sub(center, origin), direction) - radius).max(0.0);
            Some((enter, item))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f32, T)> = None;
    for (enter, item) in near {
        if best.as_ref().is_some_and(|(t, _)| enter > *t) {
            break;
        }
        let (_, _, instance, shape) = of(&item);
        if let Some(t) = hit(origin, direction, instance, shape)
            && best.as_ref().is_none_or(|(b, _)| t < *b)
        {
            best = Some((t, item));
        }
    }
    best
}

/// A cell is never smaller than this, in game units.
const LEAST_CELL: f64 = 1.0;
/// About the most cells along x, and along z: a wider map has larger cells.
const MOST_ACROSS: f64 = 512.0;
/// A sphere wider than this many cells is kept out of them, and so is one whose middle or radius is past `REACH`, or
/// is not a number: every ray is given those.
const MOST_WIDE: f64 = 15.0;
const REACH: f64 = 65_536.0;
/// How far beside a sphere `hit_sphere` can still find a ray meeting it, as a part of the distance gone. Its f32 sums
/// put the squared miss off by under 4e-6 of the squared distance from the ray's origin to the sphere's middle (for a
/// direction within `UNIT` of length 1), so the sphere's edge by under 0.002 of that distance; this is that and half
/// again. The cells allow for it, so no sphere `hit_sphere` lets through is left out: each sphere is put in this part
/// of its radius larger, and a ray is walked this part of its length wider.
const EDGE: f64 = 0.003;
/// And this much more, for the rounding of the cells' own sums (made in f64).
const SLACK: f64 = 1e-3;
/// A direction's squared length is 1 to within this; a ray whose is not, or whose origin is past `REACH`, is given
/// every thing.
const UNIT: f64 = 2e-6;

/// The things a pick chooses among, and the cells that name the few a ray can meet. The things are given whole, at
/// `new`, and never changed after: moved, added or taken away, they are given again, so the cells are always theirs.
#[derive(Debug)]
pub struct Picks<T> {
    things: Vec<T>,
    cells: Cells,
}

impl<T> Default for Picks<T> {
    fn default() -> Self {
        Self {
            things: Vec::new(),
            cells: Cells::default(),
        }
    }
}

impl<T> Picks<T> {
    /// `things`, each in the cells under its sphere (`sphere`: centre and radius, the ones `nearest` is given).
    pub fn new(things: Vec<T>, sphere: impl Fn(&T) -> (V3, f32)) -> Self {
        let spheres: Vec<(V3, f32)> = things.iter().map(sphere).collect();
        Self {
            cells: Cells::over(&spheres),
            things,
        }
    }

    /// The things under the ray (`direction` of length 1), in the order they were given: every one whose sphere
    /// `hit_sphere` finds the ray meeting, and some more. `nearest` names the same thing from these as from all.
    pub fn along(&self, origin: V3, direction: V3) -> impl Iterator<Item = &T> {
        let found = self.cells.along(origin, direction);
        found.into_iter().filter_map(|k| self.things.get(k))
    }
}

/// A box in f64: its least and its greatest corner.
type Box3 = ([f64; 3], [f64; 3]);
/// The cells a box is over: the first and last along x, and along z.
type Span = [(usize, usize); 2];

/// A uniform grid over x and z of spheres, by their place in the list: a ray is given the spheres of the cells it
/// passes over, not every one.
#[derive(Debug, Default)]
struct Cells {
    /// How many spheres there are, in the cells or not.
    count: usize,
    /// The box around every sphere in the cells; the cells start at its least x and z.
    lo: [f64; 3],
    hi: [f64; 3],
    /// A cell's side.
    side: f64,
    /// The cells along x, and along z: none when no sphere is in them.
    across: [usize; 2],
    /// The cell at column `x` and row `z` is cell `x * across[1] + z`, and its spheres are
    /// `members[starts[cell]..starts[cell + 1]]`.
    starts: Vec<usize>,
    members: Vec<usize>,
    /// The spheres kept out of the cells.
    everywhere: Vec<usize>,
}

impl Cells {
    /// The cells over `spheres` (centre, radius).
    fn over(spheres: &[(V3, f32)]) -> Self {
        let boxes: Vec<Option<Box3>> = spheres.iter().map(|&(c, r)| boxed(c, r)).collect();
        let side = side_for(&boxes);
        let fits = |(lo, hi): &Box3| hi[0] - lo[0] <= MOST_WIDE * side;
        let boxes: Vec<Option<Box3>> = boxes.into_iter().map(|b| b.filter(fits)).collect();
        let mut cells = Self::around(&boxes, side);
        let spans: Vec<Option<Span>> = (boxes.iter())
            .map(|b| b.as_ref().map(|b| cells.span(b)))
            .collect();
        cells.fill(&spans);
        cells
    }

    /// Empty cells of `side` over the box around `boxes`.
    fn around(boxes: &[Option<Box3>], side: f64) -> Self {
        let mut cells = Self {
            count: boxes.len(),
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
            side,
            ..Self::default()
        };
        for (lo, hi) in boxes.iter().flatten() {
            for k in 0..3 {
                cells.lo[k] = cells.lo[k].min(lo[k]);
                cells.hi[k] = cells.hi[k].max(hi[k]);
            }
        }
        if cells.lo[0] <= cells.hi[0] {
            cells.across =
                [0, 2].map(|k| ((cells.hi[k] - cells.lo[k]) / side).ceil().max(1.0) as usize);
        }
        cells
    }

    /// The cell `v` is in along x (`axis` 0) or z (`axis` 1); the outermost cells take all that is beyond them.
    fn cell(&self, v: f64, axis: usize) -> usize {
        let from = self.lo[axis * 2];
        // A float as usize stops at 0 and at the greatest usize.
        (((v - from) / self.side).floor() as usize).min(self.across[axis].saturating_sub(1))
    }

    /// The first and last cell between `a` and `b`, in either order, and `margin` beyond them.
    fn cells(&self, a: f64, b: f64, margin: f64, axis: usize) -> (usize, usize) {
        (
            self.cell(a.min(b) - margin, axis),
            self.cell(a.max(b) + margin, axis),
        )
    }

    /// The cells the box is over.
    fn span(&self, (lo, hi): &Box3) -> Span {
        [
            self.cells(lo[0], hi[0], 0.0, 0),
            self.cells(lo[2], hi[2], 0.0, 1),
        ]
    }

    /// The number of each cell of `span`.
    fn each(&self, span: &Span) -> impl Iterator<Item = usize> + use<> {
        let [(x0, x1), (z0, z1)] = *span;
        let deep = self.across[1];
        (x0..=x1).flat_map(move |x| (z0..=z1).map(move |z| x * deep + z))
    }

    /// Puts sphere `k` in each cell of `spans[k]`, and those without a span in `everywhere`.
    fn fill(&mut self, spans: &[Option<Span>]) {
        let mut starts = vec![0usize; self.across[0] * self.across[1] + 1];
        for span in spans.iter().flatten() {
            for cell in self.each(span) {
                starts[cell + 1] += 1;
            }
        }
        for cell in 1..starts.len() {
            starts[cell] += starts[cell - 1];
        }
        let mut next = starts.clone();
        let mut members = vec![0usize; starts[starts.len() - 1]];
        for (k, span) in spans.iter().enumerate() {
            let Some(span) = span else {
                self.everywhere.push(k);
                continue;
            };
            for cell in self.each(span) {
                members[next[cell]] = k;
                next[cell] += 1;
            }
        }
        (self.starts, self.members) = (starts, members);
    }

    /// The spheres the ray can meet and some more, each once, in the list's order.
    fn along(&self, origin: V3, direction: V3) -> Vec<usize> {
        let (o, d) = (origin.map(f64::from), direction.map(f64::from));
        if !sound(o, d) {
            return (0..self.count).collect();
        }
        let mut found = self.everywhere.clone();
        if let Some(part) = self.inside(o, d) {
            self.walk(o, d, part, &mut found);
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The part of the ray (from, to) inside the box around the cells' spheres, the box grown by what `hit_sphere` can
    /// be off by at its corner farthest from the ray's origin. `None` when the ray passes it by.
    fn inside(&self, o: [f64; 3], d: [f64; 3]) -> Option<(f64, f64)> {
        if self.across[0] == 0 {
            return None;
        }
        let farthest = (0..3)
            .map(|k| (o[k] - self.lo[k]).abs().max((self.hi[k] - o[k]).abs()))
            .fold(0.0, f64::hypot);
        let grown = EDGE * farthest + SLACK;
        let (mut from, mut to) = (0.0f64, f64::INFINITY);
        for k in 0..3 {
            let (lo, hi) = (self.lo[k] - grown, self.hi[k] + grown);
            if d[k] == 0.0 {
                if o[k] < lo || o[k] > hi {
                    return None;
                }
                continue;
            }
            let (a, b) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
            from = from.max(a.min(b));
            to = to.min(a.max(b));
        }
        (from <= to).then_some((from, to))
    }

    /// Adds to `found` the spheres of every cell under the ray between `from` and `to`, or within a margin of it: column
    /// by column along x, each with the cells along z the ray is over while it is over that column.
    fn walk(&self, o: [f64; 3], d: [f64; 3], (from, to): (f64, f64), found: &mut Vec<usize>) {
        let margin = EDGE * to + SLACK;
        let at = |t: f64, k: usize| o[k] + d[k] * t;
        let (first, last) = self.cells(at(from, 0), at(to, 0), margin, 0);
        for column in first..=last {
            let Some((a, b)) = self.over_column(column, (o[0], d[0]), (from, to), margin) else {
                continue;
            };
            let (near, far) = self.cells(at(a, 2), at(b, 2), margin, 1);
            for row in near..=far {
                let cell = column * self.across[1] + row;
                found.extend_from_slice(&self.members[self.starts[cell]..self.starts[cell + 1]]);
            }
        }
    }

    /// The part of the ray between `from` and `to` whose x (origin `o`, direction `d`) is over `column` or within
    /// `margin` of it. The outermost columns have no outer side.
    fn over_column(
        &self,
        column: usize,
        (o, d): (f64, f64),
        (from, to): (f64, f64),
        margin: f64,
    ) -> Option<(f64, f64)> {
        if d == 0.0 {
            return Some((from, to));
        }
        let left = match column {
            0 => f64::NEG_INFINITY,
            _ => self.lo[0] + column as f64 * self.side - margin,
        };
        let right = if column + 1 == self.across[0] {
            f64::INFINITY
        } else {
            self.lo[0] + (column + 1) as f64 * self.side + margin
        };
        let (a, b) = ((left - o) / d, (right - o) / d);
        let (a, b) = (a.min(b).max(from), a.max(b).min(to));
        (a <= b).then_some((a, b))
    }
}

/// A cell's side for `boxes`, from the box around their middles and from their widths: as wide as they are on
/// average, and wider on a sparse map, where it leaves about one middle to a cell.
fn side_for(boxes: &[Option<Box3>]) -> f64 {
    let (mut held, mut widths) = (0.0f64, 0.0f64);
    let (mut least, mut most) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (lo, hi) in boxes.iter().flatten() {
        held += 1.0;
        widths += hi[0] - lo[0];
        for (axis, k) in [0, 2].into_iter().enumerate() {
            let middle = (lo[k] + hi[k]) * 0.5;
            least[axis] = least[axis].min(middle);
            most[axis] = most[axis].max(middle);
        }
    }
    if held == 0.0 {
        return LEAST_CELL;
    }
    let longer = (most[0] - least[0]).max(most[1] - least[1]);
    (widths / held)
        .max(longer / held.sqrt())
        .max(longer / MOST_ACROSS)
        .max(LEAST_CELL)
}

/// The box around a sphere, larger by `EDGE` of its radius; `None` for one kept out of the cells.
fn boxed(center: V3, radius: f32) -> Option<Box3> {
    let c = center.map(f64::from);
    let r = f64::from(radius).abs();
    let reach = r * (1.0 + EDGE) + SLACK;
    (r <= REACH && c.iter().all(|v| v.abs() <= REACH))
        .then(|| (c.map(|v| v - reach), c.map(|v| v + reach)))
}

/// Whether the cells can answer for the ray: its origin is within `REACH` and its direction's length is 1.
fn sound(o: [f64; 3], d: [f64; 3]) -> bool {
    let length = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    o.iter().all(|v| v.abs() <= REACH) && (length - 1.0).abs() <= UNIT
}

/// Where the ray first meets the box `lo`..`hi` in front of its origin (0 when it starts inside).
fn through_box(o: V3, d: V3, lo: V3, hi: V3) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for k in 0..3 {
        // A flat model (a plane of grass) still has a thin box to meet.
        let pad = 1e-3 * (hi[k] - lo[k]).abs().max(1.0);
        let (lo, hi) = (lo[k].min(hi[k]) - pad, lo[k].max(hi[k]) + pad);
        if d[k] == 0.0 {
            if o[k] < lo || o[k] > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
        if near > far || near.is_nan() {
            return None;
        }
    }
    Some(near)
}

/// Where the ray meets the triangle, from either side, in front of its origin (Moeller and Trumbore). The point
/// found (`o + t * d`) must lie in the triangle's own box, `slack` beyond it at most: every point of a triangle is in
/// its box, so this leaves out only a hit the sums made up, and it is what lets the shape's tree pass a box by
/// (`pick_tree.rs`).
fn hit_triangle(o: V3, d: V3, [a, b, c]: &[V3; 3], slack: f32) -> Option<f32> {
    let (e1, e2) = (sub(*b, *a), sub(*c, *a));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = sub(o, *a);
    let u = dot(s, p) / det;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) / det;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = dot(e2, q) / det;
    if !(t >= 0.0 && t.is_finite()) {
        return None;
    }
    let within = |k: usize| {
        let at = o[k] + t * d[k];
        let (lo, hi) = (a[k].min(b[k]).min(c[k]), a[k].max(b[k]).max(c[k]));
        lo - slack <= at && at <= hi + slack
    };
    (within(0) && within(1) && within(2)).then_some(t)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A cube of side 2 about the origin: 12 triangles.
    fn cube() -> Arc<Shape> {
        let v = |x: f32, y: f32, z: f32| [x, y, z, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
        let vertices = (0..8)
            .map(|i| {
                let s = |bit: usize| if i & bit == 0 { -1.0 } else { 1.0 };
                v(s(1), s(2), s(4))
            })
            .collect();
        let indices = vec![
            0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 2, 6, 0, 6,
            4, 1, 3, 7, 1, 7, 5,
        ];
        let mesh = Mesh {
            vertices,
            indices,
            texture: None,
        };
        Shape::of(&[mesh], [-1.0; 3], [1.0; 3])
    }

    fn at(scale_by: f32, position: V3) -> [f32; 12] {
        let s = scale_by;
        [
            s,
            0.0,
            0.0,
            0.0,
            s,
            0.0,
            0.0,
            0.0,
            s,
            position[0],
            position[1],
            position[2],
        ]
    }

    #[test]
    fn a_small_thing_in_front_of_a_big_ones_sphere_is_the_nearest_hit() {
        let shape = cube();
        // A big building (side 40) at z 30: its sphere (radius about 35) reaches back past z 0.
        let big = at(20.0, [0.0, 0.0, 30.0]);
        // A small crate (side 2) at z 5, off to the side of the building's middle but inside its sphere.
        let small = at(1.0, [12.0, 0.0, 5.0]);
        let (eye, toward) = ([12.0, 0.0, -10.0], [0.0, 0.0, 1.0]);
        let radius = 20.0 * 3f32.sqrt();
        assert!(crate::view::hit_sphere(eye, toward, [0.0, 0.0, 30.0], radius).unwrap() < 15.0);
        let t_small = hit_shape(eye, toward, &small, &shape).unwrap();
        let t_big = hit_shape(eye, toward, &big, &shape).unwrap();
        assert!((t_small - 14.0).abs() < 1e-4, "{t_small}");
        assert!((t_big - 20.0).abs() < 1e-4, "{t_big}");
        // Beside the crate the ray meets only the building's wall; beside the building, nothing.
        assert!(hit_shape([15.0, 0.0, -10.0], toward, &small, &shape).is_none());
        assert!(hit_shape([25.0, 0.0, -10.0], toward, &big, &shape).is_none());
    }

    #[test]
    fn a_ray_through_the_box_but_past_the_triangles_misses() {
        // One triangle in the box's corner: the box is met, the triangle not.
        let mesh = Mesh {
            vertices: vec![
                [-1.0, -1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
                [-1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
            ],
            indices: vec![0, 1, 2],
            texture: None,
        };
        let shape = Shape::of(&[mesh], [-1.0; 3], [1.0; 3]);
        let none = at(1.0, [0.0; 3]);
        assert!(hit_shape([0.5, 0.5, -5.0], [0.0, 0.0, 1.0], &none, &shape).is_none());
        let t = hit_shape([-0.8, -0.8, -5.0], [0.0, 0.0, 1.0], &none, &shape).unwrap();
        assert!((t - 5.0).abs() < 1e-5, "{t}");
    }

    #[test]
    fn the_oriented_box_turns_and_scales_with_its_placement() {
        let shape = Shape::new([-1.0, 0.0, -2.0], [1.0, 3.0, 2.0], Vec::new());
        // Turned 90 degrees about y (right toward -z, forward toward +x), twice as large, at (10, 5, 20).
        let instance = [
            0.0, 0.0, -2.0, 0.0, 2.0, 0.0, 2.0, 0.0, 0.0, 10.0, 5.0, 20.0,
        ];
        let c = corners(&instance, &shape);
        assert_eq!(c[0], [6.0, 5.0, 22.0]);
        assert_eq!(c[7], [14.0, 11.0, 18.0]);
        // Each edge (corners one bit apart) is a model edge scaled by 2.
        for i in 0..8 {
            for bit in [1, 2, 4] {
                let d = sub(c[i | bit], c[i & !bit]);
                let length = dot(d, d).sqrt();
                let model = [2.0, 3.0, 4.0][bit.trailing_zeros() as usize] * 2.0;
                assert!((length - model).abs() < 1e-4, "{i} {bit}: {length}");
            }
        }
        // The turned box is what is hit: a ray down the world's x axis meets it at the world's x 6, through the
        // model's forward axis.
        let t = hit_shape([0.0, 8.0, 20.0], [1.0, 0.0, 0.0], &instance, &shape).unwrap();
        assert!((t - 6.0).abs() < 1e-2, "{t}"); // the box is padded a little, for flat models
        // Flattened: never picked.
        let flat = [0.0; 12];
        assert!(hit_shape([0.0, 8.0, 20.0], [1.0, 0.0, 0.0], &flat, &shape).is_none());
    }
}

#[cfg(test)]
#[path = "pick_grid_tests.rs"]
pub(crate) mod grid_tests;

#[cfg(test)]
#[path = "pick_tree_tests.rs"]
mod tree_tests;
