//! What a view draws holds every placement whose box meets the view, found the slow way: the view's own solid, made
//! from the camera and not from its matrix, against each placed box, by trying every axis that could part two
//! convex solids. And the stretches drawn are the list's own, in its order.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use super::*;
use crate::pick::grid_tests::{Lcg, Thing, any_way, field};
use crate::pick::{Shape, corners};
use crate::view::{FOV_Y, NEAR, axes, view_projection};

/// A made-up field's side.
const SIDE: f32 = 2048.0;

type P = [f64; 3];

fn wide(v: V3) -> P {
    v.map(f64::from)
}

fn minus(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn times(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn inner(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A convex solid for the slow test: its corners, the normals of its faces and the ways its edges run.
struct Solid {
    corners: Vec<P>,
    normals: Vec<P>,
    edges: Vec<P>,
}

/// Whether two convex solids meet: no axis parts them, of their faces' normals and of every pair of their edges.
/// Solids that touch meet, so a flat one (a triangle) can meet another.
fn meets(a: &Solid, b: &Solid) -> bool {
    let pairs = (a.edges.iter()).flat_map(|e| b.edges.iter().map(move |f| times(*e, *f)));
    let axes = a.normals.iter().chain(&b.normals).copied().chain(pairs);
    for axis in axes {
        let length = inner(axis, axis).sqrt();
        if length < 1e-12 {
            continue;
        }
        let span = |solid: &Solid| {
            (solid.corners.iter())
                .map(|c| inner(*c, axis) / length)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                })
        };
        let ((a0, a1), (b0, b1)) = (span(a), span(b));
        if a1.min(b1) - a0.max(b0) < 0.0 {
            return false;
        }
    }
    true
}

/// A box as `instance` places it.
fn placed_box(instance: &[f32; 12], shape: &Shape) -> Solid {
    let row = |k: usize| wide([instance[k], instance[k + 1], instance[k + 2]]);
    let (r, u, f) = (row(0), row(3), row(6));
    Solid {
        corners: corners(instance, shape).map(wide).to_vec(),
        normals: vec![times(u, f), times(f, r), times(r, u)],
        edges: vec![r, u, f],
    }
}

struct Camera {
    eye: V3,
    target: V3,
    aspect: f32,
    far: f32,
}

impl Camera {
    fn frustum(&self) -> Frustum {
        Frustum::of(&view_projection(
            self.eye,
            self.target,
            self.aspect,
            self.far,
        ))
    }

    /// The view's solid from the camera itself: its eye, its axes and its angle.
    fn solid(&self) -> Solid {
        let (right, up, forward) = axes(self.eye, self.target);
        let (right, up, forward, eye) = (wide(right), wide(up), wide(forward), wide(self.eye));
        let half = f64::from(FOV_Y / 2.0).tan();
        let way = |sx: f64, sy: f64| -> P {
            std::array::from_fn(|k| {
                forward[k] + right[k] * sx * half * f64::from(self.aspect) + up[k] * sy * half
            })
        };
        let ways = [
            way(-1.0, -1.0),
            way(1.0, -1.0),
            way(-1.0, 1.0),
            way(1.0, 1.0),
        ];
        let corners = [f64::from(NEAR), f64::from(self.far)]
            .into_iter()
            .flat_map(|depth| ways.map(|w| std::array::from_fn(|k| eye[k] + w[k] * depth)))
            .collect();
        Solid {
            corners,
            normals: vec![
                forward,
                times(ways[0], ways[2]),
                times(ways[1], ways[3]),
                times(ways[0], ways[1]),
                times(ways[2], ways[3]),
            ],
            edges: vec![ways[0], ways[1], ways[2], ways[3], right, up],
        }
    }
}

/// A camera as an editor's: over the field, looking at the ground some way off; every seventh from far above.
fn camera(lcg: &mut Lcg, k: usize) -> Camera {
    let eye = [
        lcg.between(-100.0, SIDE + 100.0),
        lcg.between(3.0, 300.0),
        lcg.between(-100.0, SIDE + 100.0),
    ];
    let reach = lcg.between(5.0, 600.0);
    let target = [
        eye[0] + lcg.between(-reach, reach),
        lcg.between(-20.0, 60.0),
        eye[2] + lcg.between(-reach, reach),
    ];
    let aspect = [16.0 / 9.0, 4.0 / 3.0, 0.6][k % 3];
    match k % 7 {
        6 => Camera {
            eye: [eye[0], lcg.between(800.0, 2500.0), eye[2]],
            target,
            aspect,
            far: 5000.0,
        },
        _ => Camera {
            eye,
            target,
            aspect,
            far: lcg.between(2000.0, 5000.0),
        },
    }
}

/// A camera that sees the whole field from above its middle.
fn from_above() -> Camera {
    Camera {
        eye: [SIDE / 2.0, 3200.0, SIDE / 2.0 - 1.0],
        target: [SIDE / 2.0, 0.0, SIDE / 2.0],
        aspect: 1.0,
        far: 6000.0,
    }
}

/// The things of each model, in the order the field gives them: as a scene keeps a model's placements.
fn by_model(things: &[Thing]) -> Vec<Vec<&Thing>> {
    let mut models: Vec<(*const Shape, Vec<&Thing>)> = Vec::new();
    for thing in things {
        let shape = Arc::as_ptr(&thing.shape);
        match models.iter_mut().find(|(of, _)| *of == shape) {
            Some((_, placed)) => placed.push(thing),
            None => models.push((shape, vec![thing])),
        }
    }
    models.into_iter().map(|(_, placed)| placed).collect()
}

fn spans_of(placed: &[&Thing]) -> Spans {
    let spheres: Vec<(V3, f32)> = (placed.iter())
        .map(|t| sphere(&t.instance, t.shape.lo, t.shape.hi))
        .collect();
    Spans::over(&spheres)
}

/// Whether the stretches are in rising order, apart, and within `count` placements.
fn in_order(runs: &[Run], count: u32) -> bool {
    runs.iter().all(|&(first, n)| n > 0 && first + n <= count)
        && runs.windows(2).all(|w| w[0].0 + w[0].1 < w[1].0)
}

fn drawn(runs: &[Run], at: usize) -> bool {
    (runs.iter()).any(|&(first, n)| (first as usize..(first + n) as usize).contains(&at))
}

/// A field as a map's rows often lie: laid down in strips, one after another.
fn laid_in_strips(count: usize, seed: u64) -> Vec<Thing> {
    let mut things = field(count, SIDE, seed);
    let strip = |t: &Thing| ((t.center[2] / 64.0) as i32, t.center[0] as i32);
    things.sort_by_key(strip);
    things
}

#[test]
fn every_placement_whose_box_meets_the_view_is_drawn() {
    let fields = [
        ("as thrown", field(3000, SIDE, 81), 120),
        ("in strips", laid_in_strips(30_000, 82), 30),
    ];
    let mut lcg = Lcg(83);
    let mut runs = Vec::new();
    for (name, things, cameras) in &fields {
        let models = by_model(things);
        let spans: Vec<Spans> = models.iter().map(|m| spans_of(m)).collect();
        let (mut met, mut sent, mut asked) = (0usize, 0usize, 0usize);
        for k in 0..*cameras {
            let camera = camera(&mut lcg, k);
            let (frustum, view) = (camera.frustum(), camera.solid());
            for (placed, spans) in models.iter().zip(&spans) {
                runs.clear();
                spans.seen(&frustum, None, &mut runs);
                assert!(
                    in_order(&runs, placed.len() as u32),
                    "{name}, camera {k}: {runs:?}"
                );
                assert!(runs.len() <= 8, "{name}, camera {k}: {runs:?}");
                for (at, thing) in placed.iter().enumerate() {
                    if meets(&placed_box(&thing.instance, &thing.shape), &view) {
                        met += 1;
                        assert!(
                            drawn(&runs, at),
                            "{name}, camera {k} at {:?} looking at {:?}: the box of placement {at} at {:?} meets \
                             the view and is not drawn ({runs:?})",
                            camera.eye,
                            camera.target,
                            thing.center
                        );
                    }
                }
                sent += runs.iter().map(|r| r.1 as usize).sum::<usize>();
                asked += placed.len();
            }
        }
        assert!(met > 10_000, "{name}: {met}");
        // Something is left out; laid in strips, most of what is out of view is.
        assert!(sent < asked, "{name}: {sent} of {asked}");
        if *name == "in strips" {
            assert!(sent * 10 < asked * 6, "{name}: {sent} of {asked} drawn");
        }
        eprintln!("{name}: {met} placements in view, {sent} of {asked} drawn");
    }
}

#[test]
fn a_view_of_everything_draws_each_model_as_one_stretch() {
    let things = field(3000, SIDE, 84);
    let camera = from_above();
    let (frustum, view) = (camera.frustum(), camera.solid());
    let mut runs = Vec::new();
    for placed in by_model(&things) {
        assert!((placed.iter()).all(|t| meets(&placed_box(&t.instance, &t.shape), &view)));
        runs.clear();
        spans_of(&placed).seen(&frustum, None, &mut runs);
        assert_eq!(runs, [(0, placed.len() as u32)]);
    }
    // And a view of nothing draws nothing: the same camera, turned to the sky.
    let away = Camera {
        target: [SIDE / 2.0, 6000.0, SIDE / 2.0],
        ..camera
    };
    for placed in by_model(&things) {
        runs.clear();
        spans_of(&placed).seen(&away.frustum(), None, &mut runs);
        assert_eq!(runs, []);
    }
    // No placements: no stretch.
    Spans::over(&[]).seen(&frustum, None, &mut runs);
    assert_eq!(runs, []);
}

#[test]
fn a_placements_sphere_holds_its_whole_box_however_it_is_placed() {
    let mut lcg = Lcg(85);
    for k in 0..2000 {
        let lo: V3 = std::array::from_fn(|_| lcg.between(-30.0, 5.0));
        let hi: V3 = std::array::from_fn(|i| lo[i] + lcg.between(0.0, 40.0));
        // Turned any way, each axis its own size, some mirrored, some skewed.
        let mut rows = [any_way(&mut lcg), any_way(&mut lcg), any_way(&mut lcg)];
        for row in &mut rows {
            let size = [0.01, 0.5, 1.0, 3.0, 40.0][lcg.below(5)] * lcg.between(0.5, 1.5);
            *row = scale(*row, if k % 5 == 0 { -size } else { size });
        }
        let position: V3 = std::array::from_fn(|_| lcg.between(-3000.0, 3000.0));
        let instance: [f32; 12] = std::array::from_fn(|i| match i / 3 {
            3 => position[i % 3],
            row => rows[row][i % 3],
        });
        let shape = Shape::new(lo, hi, Vec::new());
        let (center, radius) = sphere(&instance, lo, hi);
        for corner in corners(&instance, &shape) {
            let away = sub(corner, center);
            let distance = dot(away, away).sqrt();
            assert!(
                distance <= radius,
                "{k}: a corner {distance} from the middle, the sphere {radius}"
            );
        }
        // And it is no larger than the box needs, but for its margin.
        let reach = corners(&instance, &shape)
            .map(|c| dot(sub(c, center), sub(c, center)).sqrt())
            .into_iter()
            .fold(0.0f32, f32::max);
        assert!(radius <= reach * 1.001 + 0.5, "{k}: {radius} for {reach}");
    }
}

#[test]
fn a_thing_partly_in_view_is_drawn_and_one_just_outside_may_be() {
    // A hall 40 times its model's size, its middle far to the left of the view, one end reaching into it.
    let shape = crate::pick::grid_tests::block([1.0, 1.0, 1.0]);
    let camera = Camera {
        eye: [0.0, 10.0, -100.0],
        target: [0.0, 10.0, 0.0],
        aspect: 1.0,
        far: 2000.0,
    };
    let view = camera.solid();
    let at = |x: f32, size: f32| -> [f32; 12] {
        [size, 0.0, 0.0, 0.0, size, 0.0, 0.0, 0.0, size, x, 10.0, 0.0]
    };
    // At z 0 the view is 100 * tan 30 = 57.7 to each side, and at z 40, the hall's far end, 80.8.
    let cases = [
        (at(-90.0, 40.0), true),
        (at(-125.0, 40.0), false),
        (at(-58.5, 1.0), true),
        (at(-59.5, 1.0), false),
        (at(0.0, 0.001), true),
    ];
    for (instance, inside) in cases {
        assert_eq!(meets(&placed_box(&instance, &shape), &view), inside);
        let spans = Spans::over(&[sphere(&instance, shape.lo, shape.hi)]);
        let mut runs = Vec::new();
        spans.seen(&camera.frustum(), None, &mut runs);
        if inside {
            assert_eq!(runs, [(0, 1)], "{instance:?}");
        }
    }
    // Far outside: not drawn. Behind the camera: not drawn.
    let ahead =
        |z: f32| -> [f32; 12] { [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, z] };
    for instance in [at(-400.0, 1.0), at(400.0, 40.0), ahead(-140.0)] {
        let spans = Spans::over(&[sphere(&instance, shape.lo, shape.hi)]);
        let mut runs = Vec::new();
        spans.seen(&camera.frustum(), None, &mut runs);
        assert_eq!(runs, [], "{instance:?}");
    }
    // Past the view's far end (2000 from the eye) it is still drawn: where that end lies is the graphics card's to
    // say (cull.rs).
    for z in [1895.0, 1905.0, 1960.0, 9000.0] {
        let instance = ahead(z);
        let spans = Spans::over(&[sphere(&instance, shape.lo, shape.hi)]);
        let mut runs = Vec::new();
        spans.seen(&camera.frustum(), None, &mut runs);
        assert_eq!(runs, [(0, 1)], "{z}");
    }
}

#[test]
fn spheres_that_are_no_numbers_are_always_drawn() {
    let camera = from_above();
    let mut spheres = vec![([f32::NAN; 3], 1.0), ([0.0, 9000.0, 0.0], f32::INFINITY)];
    spheres.extend((0..40).map(|k| ([k as f32, 9000.0, 0.0], 1.0)));
    spheres.push(([5.0, 0.0, f32::INFINITY], 1.0));
    let mut runs = Vec::new();
    Spans::over(&spheres).seen(&camera.frustum(), None, &mut runs);
    // The 40 above the camera are out of view; the three that are no numbers are drawn.
    assert!(
        drawn(&runs, 0) && drawn(&runs, 1) && drawn(&runs, 42),
        "{runs:?}"
    );
    assert!(!drawn(&runs, 30), "{runs:?}");
    // A view that is no numbers draws everything.
    let broken = Frustum::of(&[[f32::NAN; 4]; 4]);
    runs.clear();
    Spans::over(&spheres).seen(&broken, None, &mut runs);
    assert_eq!(runs, [(0, 43)]);
}

/// How far `from` is from the box as `instance` places it (0 inside it).
fn distance_to_box(from: V3, instance: &[f32; 12], shape: &Shape) -> f64 {
    let row = |k: usize| wide([instance[k], instance[k + 1], instance[k + 2]]);
    let (r, u, f, at) = (row(0), row(3), row(6), row(9));
    let columns = [times(u, f), times(f, r), times(r, u)];
    let det = inner(r, columns[0]);
    let to = minus(wide(from), at);
    let local: P = std::array::from_fn(|k| inner(to, columns[k]) / det);
    let (lo, hi) = (wide(shape.lo), wide(shape.hi));
    let nearest: P = std::array::from_fn(|k| local[k].clamp(lo[k], hi[k]));
    let world: P =
        std::array::from_fn(|k| at[k] + nearest[0] * r[k] + nearest[1] * u[k] + nearest[2] * f[k]);
    let away = minus(world, wide(from));
    inner(away, away).sqrt()
}

#[test]
fn grass_past_the_distance_it_is_gone_at_is_left_out_and_nearer_grass_is_not() {
    let things = laid_in_strips(4000, 86);
    let models = by_model(&things);
    let mut lcg = Lcg(87);
    let mut runs = Vec::new();
    let (mut near, mut sent) = (0usize, 0usize);
    for k in 0..60 {
        let camera = camera(&mut lcg, k);
        let (frustum, view) = (camera.frustum(), camera.solid());
        // As players the distance is from the point looked at, else from the eye.
        let from = if k % 2 == 0 {
            camera.eye
        } else {
            camera.target
        };
        for placed in &models {
            runs.clear();
            spans_of(placed).seen(&frustum, Some((from, 160.0)), &mut runs);
            assert!(in_order(&runs, placed.len() as u32), "camera {k}: {runs:?}");
            for (at, thing) in placed.iter().enumerate() {
                let within = distance_to_box(from, &thing.instance, &thing.shape) < 160.0;
                if within && meets(&placed_box(&thing.instance, &thing.shape), &view) {
                    near += 1;
                    assert!(drawn(&runs, at), "camera {k}: placement {at}");
                }
            }
            sent += runs.iter().map(|r| r.1 as usize).sum::<usize>();
        }
    }
    assert!(near > 500, "{near}");
    // Of 4,000 things under each of 60 cameras, few are within 160 of the camera: far fewer are drawn.
    assert!(sent < 60 * 4000 / 8, "{sent}");
}

/// A made-up ground as the scene makes one: `side` samples a side, 2 apart, its squares' triangles row after row,
/// every third square left to a second part.
fn ground(side: usize) -> (Vec<[f32; 6]>, [Vec<u32>; 2]) {
    let vertices = (0..side * side)
        .map(|i| {
            let (r, c) = (i / side, i % side);
            let height = 30.0 * ((r as f32 * 0.05).sin() + (c as f32 * 0.07).cos());
            [c as f32 * 2.0, height, r as f32 * 2.0, 0.0, 1.0, 0.0]
        })
        .collect();
    let mut parts = [Vec::new(), Vec::new()];
    for r in 0..side - 1 {
        for c in 0..side - 1 {
            let corner = (r * side + c) as u32;
            let (a, b, d, e) = (
                corner,
                corner + 1,
                corner + side as u32,
                corner + side as u32 + 1,
            );
            parts[usize::from((r / 5 + c / 7) % 3 == 0)].extend_from_slice(&[a, d, b, b, d, e]);
        }
    }
    (vertices, parts)
}

#[test]
fn the_ground_is_drawn_in_stretches_that_hold_every_triangle_in_view() {
    let side = 129;
    let (vertices, parts) = ground(side);
    let mut lcg = Lcg(88);
    let mut first = 0;
    let (mut met, mut sent, mut asked) = (0usize, 0usize, 0usize);
    for indices in &parts {
        let cut = bands(&vertices, indices, first, 32.0);
        // The stretches follow one another and hold every index once, in the order given.
        assert_eq!(cut[0].first, first);
        assert!(
            cut.windows(2)
                .all(|w| w[0].first + w[0].count == w[1].first)
        );
        assert_eq!(
            cut.iter().map(|b| b.count as usize).sum::<usize>(),
            indices.len()
        );
        assert!(cut.len() >= 8 && cut.len() <= 9, "{}", cut.len());
        for band in &cut {
            let from = (band.first - first) as usize;
            for &i in &indices[from..from + band.count as usize] {
                let v = vertices[i as usize];
                assert!((0..3).all(|k| band.lo[k] <= v[k] && v[k] <= band.hi[k]));
            }
        }
        // Everything in view: one stretch, as before.
        let mut runs = Vec::new();
        let above = Camera {
            eye: [128.0, 900.0, 127.0],
            target: [128.0, 0.0, 128.0],
            aspect: 1.0,
            far: 3000.0,
        };
        bands_seen(&cut, &above.frustum(), &mut runs);
        assert_eq!(runs, [(first, indices.len() as u32)]);
        for k in 0..40 {
            let near = Camera {
                eye: [
                    lcg.between(0.0, 256.0),
                    lcg.between(35.0, 90.0),
                    lcg.between(0.0, 256.0),
                ],
                target: [lcg.between(0.0, 256.0), 0.0, lcg.between(0.0, 256.0)],
                aspect: [16.0 / 9.0, 0.7][k % 2],
                far: 2000.0,
            };
            let view = near.solid();
            runs.clear();
            bands_seen(&cut, &near.frustum(), &mut runs);
            for (at, triangle) in indices.chunks(3).enumerate() {
                let [a, b, c] = [0, 1, 2].map(|k| {
                    let v = vertices[triangle[k] as usize];
                    wide([v[0], v[1], v[2]])
                });
                let (ab, bc, ca) = (minus(b, a), minus(c, b), minus(a, c));
                let normal = times(ab, bc);
                let solid = Solid {
                    corners: vec![a, b, c],
                    normals: vec![
                        normal,
                        times(normal, ab),
                        times(normal, bc),
                        times(normal, ca),
                    ],
                    edges: vec![ab, bc, ca],
                };
                if meets(&solid, &view) {
                    met += 1;
                    let index = first + at as u32 * 3;
                    assert!(
                        (runs.iter()).any(|&(from, n)| (from..from + n).contains(&index)),
                        "camera {k}: triangle {at} meets the view and is not drawn"
                    );
                }
            }
            sent += runs.iter().map(|r| r.1 as usize / 3).sum::<usize>();
            asked += indices.len() / 3;
        }
        first += indices.len() as u32;
    }
    assert!(met > 50_000, "{met}");
    assert!(sent < asked, "{sent} of {asked}");
    eprintln!("ground: {met} triangles in view, {sent} of {asked} drawn");
}

#[test]
fn the_views_planes_are_the_ones_its_matrix_draws_with() {
    let mut lcg = Lcg(89);
    for k in 0..200 {
        let camera = camera(&mut lcg, k);
        let m = view_projection(camera.eye, camera.target, camera.aspect, camera.far);
        let frustum = camera.frustum();
        for _ in 0..200 {
            let p: V3 = [
                lcg.between(-500.0, SIDE + 500.0),
                lcg.between(-200.0, 600.0),
                lcg.between(-500.0, SIDE + 500.0),
            ];
            let clip: [f32; 4] =
                std::array::from_fn(|c| p[0] * m[0][c] + p[1] * m[1][c] + p[2] * m[2][c] + m[3][c]);
            let [x, y, z, w] = clip;
            let inside = -w <= x && x <= w && -w <= y && y <= w && 0.0 <= z && z <= w;
            // Outside a side or the near end by more than a thousandth of its depth and half a unit: not seen. Past
            // the far end alone it is seen: that end is left to the graphics card.
            let slack = 1e-3 * w.abs() + 0.5;
            let outside =
                x < -w - slack || x > w + slack || y < -w - slack || y > w + slack || z < -slack;
            let seen = frustum.sees(p, p);
            if inside {
                assert_ne!(seen, Seen::None, "camera {k}: {p:?} is drawn");
            }
            if outside {
                assert_eq!(seen, Seen::None, "camera {k}: {p:?} is not drawn");
            }
        }
    }
}

/// A measurement over real clients (`STUDIO_LEGACY_SAMPLES`, `STUDIO_NOTORIOUS_DATA`; skipped without them): how
/// well the placements of a real map, in the order its file gives them, are left out of a view. For a view of the
/// whole map and two close ones: the placements whose own sphere is in view, those drawn, and the stretches drawn;
/// then the same with the placements put in strips first, which would draw fewer but in another order. Run it
/// alone, with `--ignored --nocapture`.
#[test]
#[ignore = "a measurement over real clients: run it alone with --ignored --nocapture"]
fn real_placements_are_left_out_in_their_own_order() {
    let mut clients = Vec::new();
    if let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from) {
        for name in ["EP4", "EP5", "EP6", "EP8"] {
            clients.push((name.to_owned(), samples.join(name).join("data.sah")));
        }
    }
    if let Some(dir) = std::env::var_os("STUDIO_NOTORIOUS_DATA").map(std::path::PathBuf::from) {
        clients.push(("capture".to_owned(), dir.join("data.sah")));
    }
    for (name, sah) in clients.into_iter().filter(|(_, sah)| sah.is_file()) {
        let open = crate::protocol::Open {
            source: sah,
            map: 0,
            x: 1024.0,
            z: 1024.0,
            revision: 1,
            world: None,
        };
        let Ok((scene, _)) = crate::scene::load(&open) else {
            continue;
        };
        let side = scene.side.max(1024) as f32;
        let g = scene.ground(side / 2.0, side / 2.0);
        let views = [
            (
                "whole",
                [-250.0, 1400.0, -250.0],
                [side / 2.0, 0.0, side / 2.0],
            ),
            (
                "near",
                [side / 2.0 - 124.0, g + 160.0, side / 2.0 - 124.0],
                [side / 2.0 + 36.0, g + 40.0, side / 2.0 + 36.0],
            ),
            (
                "ground",
                [side / 2.0, g + 6.0, side / 2.0 - 60.0],
                [side / 2.0, g + 4.0, side / 2.0],
            ),
        ];
        for (view, eye, target) in views {
            let camera = Camera {
                eye,
                target,
                aspect: 16.0 / 9.0,
                far: 5120.0,
            };
            let frustum = camera.frustum();
            let (mut all, mut own, mut sent, mut stretches) = (0usize, 0usize, 0usize, 0usize);
            let (mut sorted_sent, mut sorted_stretches) = (0usize, 0usize);
            let mut runs = Vec::new();
            for model in &scene.models {
                let (lo, hi) = bounds(&model.meshes);
                let gone = model.grass.then_some((eye, 160.0));
                let mut spheres: Vec<(V3, f32)> = (model.instances.iter())
                    .map(|i| sphere(i, lo, hi))
                    .collect();
                all += spheres.len();
                for (center, radius) in &spheres {
                    let (lo, hi) = (center.map(|v| v - radius), center.map(|v| v + radius));
                    let seen = frustum.sees(lo, hi) != Seen::None
                        && gone.is_none_or(|(p, d)| within(p, d, lo, hi) != Seen::None);
                    own += usize::from(seen);
                }
                runs.clear();
                Spans::over(&spheres).seen(&frustum, gone, &mut runs);
                sent += runs.iter().map(|r| r.1 as usize).sum::<usize>();
                stretches += runs.len();
                spheres.sort_by_key(|(c, _)| ((c[2] / 64.0) as i32, (c[0] / 64.0) as i32));
                runs.clear();
                Spans::over(&spheres).seen(&frustum, gone, &mut runs);
                sorted_sent += runs.iter().map(|r| r.1 as usize).sum::<usize>();
                sorted_stretches += runs.len();
            }
            eprintln!(
                "{name} map 0, {view}: {} models, {all} placed, {own} with their own sphere in view; in the file's \
                 order {sent} drawn in {stretches} stretches; put in strips {sorted_sent} in {sorted_stretches}",
                scene.models.len()
            );
        }
    }
}
