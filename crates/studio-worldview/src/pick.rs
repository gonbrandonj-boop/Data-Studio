//! What a pixel's ray meets: a placement's bounding sphere first, as a quick cull, then its box and its triangles in
//! the model's own space, so a small thing in front of a large one's sphere is the one named.

use std::sync::Arc;

use crate::scene::Mesh;
use crate::view::{V3, add, cross, dot, scale, sub};

/// A model as a pick tests it, in its own space: its box and its triangles.
#[derive(Debug, Default, PartialEq)]
pub struct Shape {
    pub lo: V3,
    pub hi: V3,
    pub triangles: Vec<[V3; 3]>,
}

impl Shape {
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
        Arc::new(Self { lo, hi, triangles })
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

/// How far along the ray (`direction` of length 1) it meets the model `shape` placed by `instance`: the nearest of
/// its triangles, or its box when it has none; `None` when it misses, or when the placement squashes the model flat.
pub fn hit_shape(origin: V3, direction: V3, instance: &[f32; 12], shape: &Shape) -> Option<f32> {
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
    let (o, d) = (local(sub(origin, row(9))), local(direction));
    let near = through_box(o, d, shape.lo, shape.hi)?;
    if shape.triangles.is_empty() {
        return Some(near);
    }
    (shape.triangles.iter())
        .filter_map(|t| hit_triangle(o, d, t))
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
        if let Some(t) = hit_shape(origin, direction, instance, shape)
            && best.as_ref().is_none_or(|(b, _)| t < *b)
        {
            best = Some((t, item));
        }
    }
    best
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

/// Where the ray meets the triangle, from either side, in front of its origin (Moeller and Trumbore).
fn hit_triangle(o: V3, d: V3, [a, b, c]: &[V3; 3]) -> Option<f32> {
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
    (t >= 0.0 && t.is_finite()).then_some(t)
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
        let shape = Shape {
            lo: [-1.0, 0.0, -2.0],
            hi: [1.0, 3.0, 2.0],
            triangles: Vec::new(),
        };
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
