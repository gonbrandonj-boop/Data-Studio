//! The tree over a model's triangles names the same nearest distance as trying every triangle, bit for bit, and as
//! the pick did before it had a tree: over made-up models (round, flat, a soup of slivers and triangles without
//! area, far from their origin, tiny, huge), each placed turned, stretched, mirrored and flattened, and over a real
//! client's models when one is named.
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use super::grid_tests::{Lcg, any_way, block};
use super::*;
use crate::view::unit;

/// `hit_triangle` as it was before the tree: the point found is not checked against the triangle's box.
fn hit_triangle_as_before(o: V3, d: V3, [a, b, c]: &[V3; 3]) -> Option<f32> {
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

/// `hit_shape` as it was before the tree: every triangle tried, with `hit_triangle_as_before`.
fn hit_shape_as_before(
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
    (shape.triangles.iter())
        .filter_map(|t| hit_triangle_as_before(o, d, t))
        .min_by(f32::total_cmp)
}

/// The shape of `triangles`, in the box around them.
fn shape_of(triangles: Vec<[V3; 3]>) -> Arc<Shape> {
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for point in triangles.iter().flatten() {
        for k in 0..3 {
            lo[k] = lo[k].min(point[k]);
            hi[k] = hi[k].max(point[k]);
        }
    }
    Arc::new(Shape::new(lo, hi, triangles))
}

/// A bumpy ball `half` wide along each axis, of nearly `4 * rings * rings` triangles: a model with as many triangles
/// as a real map's building, every one of them sound.
pub(crate) fn blob(half: V3, rings: usize) -> Arc<Shape> {
    let around = rings * 2;
    let point = |ring: usize, turn: usize| -> V3 {
        // A pole is one point, whatever the turn.
        if ring == 0 || ring == rings {
            return [0.0, if ring == 0 { half[1] } else { -half[1] }, 0.0];
        }
        let across = std::f32::consts::PI * ring as f32 / rings as f32;
        let about = std::f32::consts::TAU * (turn % around) as f32 / around as f32;
        // Bumps, so the triangles are not all alike.
        let bump = 1.0 + 0.15 * (across * 5.0).sin() * (about * 3.0).cos();
        [
            half[0] * bump * across.sin() * about.cos(),
            half[1] * bump * across.cos(),
            half[2] * bump * across.sin() * about.sin(),
        ]
    };
    let mut triangles = Vec::with_capacity(rings * around * 2);
    for ring in 0..rings {
        for turn in 0..around {
            let (a, b) = (point(ring, turn), point(ring, turn + 1));
            let (c, d) = (point(ring + 1, turn), point(ring + 1, turn + 1));
            // At a pole one of the two would have two corners at one point.
            if ring > 0 {
                triangles.push([a, c, b]);
            }
            if ring + 1 < rings {
                triangles.push([b, c, d]);
            }
        }
    }
    shape_of(triangles)
}

/// A flat sheet in the plane y = 0, `cells` by `cells` squares: a model without height, as a plane of grass.
fn sheet(side: f32, cells: usize) -> Arc<Shape> {
    let at = |k: usize| side * (k as f32 / cells as f32 - 0.5);
    let mut triangles = Vec::with_capacity(cells * cells * 2);
    for x in 0..cells {
        for z in 0..cells {
            let (a, b) = ([at(x), 0.0, at(z)], [at(x + 1), 0.0, at(z)]);
            let (c, d) = ([at(x), 0.0, at(z + 1)], [at(x + 1), 0.0, at(z + 1)]);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    shape_of(triangles)
}

/// `count` triangles thrown into a box `side` wide: every kind a model file can hold. Most are sound; one in eight is
/// a sliver, and one in eight each has two corners at one point, three corners in a line, no size at all, or is
/// larger than the box.
fn soup(lcg: &mut Lcg, count: usize, side: f32) -> Arc<Shape> {
    let inside = |lcg: &mut Lcg| -> V3 { std::array::from_fn(|_| lcg.between(-0.5, 0.5) * side) };
    let triangles = (0..count)
        .map(|k| {
            let a = inside(lcg);
            let size = side * lcg.between(0.01, 0.2);
            let (b, c) = (
                add(a, scale(any_way(lcg), size)),
                add(a, scale(any_way(lcg), size)),
            );
            match k % 8 {
                // A sliver: its third corner a hair beside the line of the other two.
                0 => {
                    let along = add(a, scale(sub(b, a), lcg.next()));
                    [a, b, add(along, scale(any_way(lcg), size * 1e-5))]
                }
                1 => [a, a, b],
                2 => [a, add(a, scale(sub(b, a), 0.5)), b],
                3 => [a, a, a],
                4 => [
                    a,
                    add(a, scale(any_way(lcg), side * 3.0)),
                    add(a, scale(any_way(lcg), side * 3.0)),
                ],
                _ => [a, b, c],
            }
        })
        .collect();
    shape_of(triangles)
}

/// `shape` moved by `by` and made `size` times as large, as a model drawn far from its own origin, tiny or huge.
fn moved(shape: &Shape, by: V3, size: f32) -> Arc<Shape> {
    let triangles = (shape.triangles.iter())
        .map(|t| t.map(|p| add(scale(p, size), by)))
        .collect();
    shape_of(triangles)
}

/// The placements a model is tried in: as it is, turned and larger, stretched, mirrored, tiny, far out, and flat
/// (which nothing hits).
fn placements(lcg: &mut Lcg) -> Vec<[f32; 12]> {
    let turned = |lcg: &mut Lcg, sizes: V3, position: V3| -> [f32; 12] {
        let forward = any_way(lcg);
        let right = unit(cross([0.0, 1.0, 0.0], forward)).unwrap_or([1.0, 0.0, 0.0]);
        let up = cross(forward, right);
        let (r, u, f) = (
            scale(right, sizes[0]),
            scale(up, sizes[1]),
            scale(forward, sizes[2]),
        );
        [
            r[0],
            r[1],
            r[2],
            u[0],
            u[1],
            u[2],
            f[0],
            f[1],
            f[2],
            position[0],
            position[1],
            position[2],
        ]
    };
    vec![
        [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        turned(lcg, [2.5; 3], [300.0, 20.0, 700.0]),
        turned(lcg, [0.3, 4.0, 1.5], [1500.0, -40.0, 90.0]),
        turned(lcg, [-1.0, 1.0, 1.0], [10.0, 0.0, -10.0]),
        turned(lcg, [0.01; 3], [5.0, 5.0, 5.0]),
        turned(lcg, [40.0; 3], [20_000.0, 300.0, -15_000.0]),
        [0.0; 12],
    ]
}

/// The kinds of ray `ray_at` makes.
const KINDS: usize = 8;

/// A ray of the `kind` at `shape` placed by `instance`: 0 and 1 from around it at a point of its box; 2 from far
/// away; 3 from inside its box, any way; 4 along one of the model's own axes; 5 in the plane of one of its
/// triangles; 6 at a corner or the middle of an edge of one of its triangles; 7 past it.
fn ray_at(kind: usize, instance: &[f32; 12], shape: &Shape, lcg: &mut Lcg) -> (V3, V3) {
    let span = sub(shape.hi, shape.lo);
    let size = dot(span, span).sqrt().max(1e-6);
    let within =
        |lcg: &mut Lcg| -> V3 { std::array::from_fn(|k| shape.lo[k] + span[k] * lcg.next()) };
    let toward = |from: V3, to: V3| unit(sub(to, from)).unwrap_or([0.0, -1.0, 0.0]);
    let some_triangle = |lcg: &mut Lcg| -> [V3; 3] {
        match shape.triangles.len() {
            0 => [shape.lo, shape.hi, shape.lo],
            n => shape.triangles[lcg.below(n)],
        }
    };
    // The model's own space first, then placed: the ray's direction is of length 1 in the world.
    let (from, to) = match kind {
        0 | 1 => {
            let to = within(lcg);
            (
                add(to, scale(any_way(lcg), size * lcg.between(0.6, 4.0))),
                to,
            )
        }
        2 => {
            let to = within(lcg);
            (
                add(to, scale(any_way(lcg), size * lcg.between(100.0, 3000.0))),
                to,
            )
        }
        3 => {
            let from = within(lcg);
            (from, add(from, any_way(lcg)))
        }
        4 => {
            let to = within(lcg);
            let axis = lcg.below(3);
            let mut from = to;
            from[axis] += size * if lcg.next() < 0.5 { -2.0 } else { 2.0 };
            (from, to)
        }
        5 => {
            let [a, b, c] = some_triangle(lcg);
            let to = add(
                a,
                add(scale(sub(b, a), lcg.next()), scale(sub(c, a), lcg.next())),
            );
            let way = unit(add(scale(sub(b, a), lcg.between(-1.0, 1.0)), sub(c, a)));
            (add(to, scale(way.unwrap_or([1.0, 0.0, 0.0]), -size)), to)
        }
        6 => {
            let [a, b, c] = some_triangle(lcg);
            let to = match lcg.below(4) {
                0 => a,
                1 => b,
                2 => scale(add(a, b), 0.5),
                _ => scale(add(b, c), 0.5),
            };
            (
                add(to, scale(any_way(lcg), size * lcg.between(0.6, 4.0))),
                to,
            )
        }
        _ => {
            let from = add(within(lcg), scale(any_way(lcg), size * 2.0));
            (from, add(from, any_way(lcg)))
        }
    };
    let (from, to) = (placed(instance, from), placed(instance, to));
    (from, toward(from, to))
}

/// The rays in the plane of one of the model's triangles (kind 5): the pick as it was before the tree answered
/// those with distances its sums made up, as it did for slivers and triangles without area.
const IN_A_PLANE: usize = 5;

/// What the three ways of testing a model say of `rays` rays of each kind at `shape` in each placement: how many
/// hit, and of each kind how many the pick as it was before answers otherwise. The tree and trying every triangle
/// must agree on every one, bit for bit.
fn agree(name: &str, shape: &Shape, rays: usize, lcg: &mut Lcg) -> (usize, [usize; KINDS]) {
    let (mut hits, mut otherwise) = (0, [0; KINDS]);
    for instance in placements(lcg) {
        for k in 0..rays * KINDS {
            let (o, d) = ray_at(k % KINDS, &instance, shape, lcg);
            let tree = hit_shape(o, d, &instance, shape);
            let every = hit_shape_trying_every(o, d, &instance, shape);
            assert_eq!(
                tree.map(f32::to_bits),
                every.map(f32::to_bits),
                "{name}: ray {k} from {o:?} toward {d:?} placed by {instance:?}: the tree says {tree:?}, every \
                 triangle {every:?}"
            );
            let before = hit_shape_as_before(o, d, &instance, shape);
            hits += usize::from(every.is_some());
            otherwise[k % KINDS] +=
                usize::from(before.map(f32::to_bits) != every.map(f32::to_bits));
        }
    }
    (hits, otherwise)
}

/// The made-up models, with whether every one of their triangles is sound (has area, and is not a sliver) and they
/// are not flat (a ray along a flat model's side is in the plane of all its triangles).
fn made_up(lcg: &mut Lcg) -> Vec<(&'static str, Arc<Shape>, bool)> {
    let ball = blob([6.0, 9.0, 4.0], 12);
    let one = shape_of(vec![[[0.0, 0.0, 0.0], [3.0, 0.0, 0.0], [0.0, 2.0, 1.0]]]);
    let five = shape_of(blob([1.0; 3], 12).triangles[..5].to_vec());
    vec![
        ("block", block([3.0, 5.0, 2.0]), true),
        ("ball", ball.clone(), true),
        ("large ball", blob([30.0, 20.0, 50.0], 20), true),
        ("sheet", sheet(20.0, 16), false),
        ("one triangle", one, false),
        ("five triangles", five, true),
        (
            "far from its origin",
            moved(&ball, [5000.0, -3000.0, 8000.0], 1.0),
            true,
        ),
        ("tiny", moved(&ball, [0.0; 3], 1e-3), true),
        ("huge", moved(&ball, [0.0; 3], 1e3), true),
        ("soup", soup(lcg, 600, 10.0), false),
    ]
}

#[test]
fn the_tree_names_the_same_distance_as_trying_every_triangle() {
    let mut lcg = Lcg(101);
    let mut all = 0;
    for (name, shape, sound) in made_up(&mut lcg) {
        // Fewer rays at the models of many triangles: every ray tries each of them twice here.
        let rays = (40_000 / shape.triangles.len().max(100)).clamp(12, 200);
        let (hits, otherwise) = agree(name, &shape, rays, &mut lcg);
        let asked = rays * KINDS * 7;
        assert!(hits * 8 > asked, "{name}: {hits} of {asked} rays hit");
        // The check of the point found changes no answer at a model of sound triangles that is not flat, but for a
        // ray in the plane of one of them.
        if sound {
            let others: usize = (0..KINDS)
                .filter(|&k| k != IN_A_PLANE)
                .map(|k| otherwise[k])
                .sum();
            assert_eq!(others, 0, "{name}: {otherwise:?}");
        }
        all += hits;
    }
    assert!(all > 10_000, "{all}");
}

#[test]
fn a_tree_is_as_deep_as_halving_makes_it_and_holds_every_triangle_once() {
    let mut lcg = Lcg(102);
    for (name, shape, _) in made_up(&mut lcg) {
        let n = shape.triangles.len();
        let deepest = n.div_ceil(2).next_power_of_two().trailing_zeros() as usize + 1;
        assert!(
            shape.tree.depth() <= deepest,
            "{name}: {}",
            shape.tree.depth()
        );
        assert_eq!(shape.tree.depth() >= 1, n > crate::pick_tree::FEW, "{name}");
    }
    // The tree puts the triangles in its own order and loses none: the same ones as given, each as often.
    let given: Vec<[V3; 3]> = soup(&mut Lcg(5), 500, 10.0).triangles.clone();
    let bits = |t: &[V3; 3]| t.map(|p| p.map(f32::to_bits));
    let (mut before, mut after): (Vec<_>, Vec<_>) = (
        soup(&mut Lcg(5), 500, 10.0)
            .triangles
            .iter()
            .map(bits)
            .collect(),
        Shape::new([0.0; 3], [0.0; 3], given)
            .triangles
            .iter()
            .map(bits)
            .collect(),
    );
    before.sort_unstable();
    after.sort_unstable();
    assert_eq!(before, after);
    // No triangles: no tree, and the box alone is hit, as before.
    let empty = Shape::new([-1.0; 3], [1.0; 3], Vec::new());
    assert_eq!(empty.tree.depth(), 0);
    let none = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    let t = hit_shape([0.0, 0.0, -5.0], [0.0, 0.0, 1.0], &none, &empty).unwrap();
    assert!((t - 4.0).abs() < 1e-2, "{t}");
}

#[test]
fn rays_that_are_no_rays_are_answered_as_trying_every_triangle() {
    let shape = blob([6.0, 9.0, 4.0], 8);
    let none = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    let rays = [
        ([0.0, 0.0, -20.0], [0.0, 0.0, 0.0]),
        ([0.0, 0.0, -20.0], [0.0, 0.0, 2.0]),
        ([0.0, 0.0, -20.0], [0.0, 0.0, 1e-30]),
        ([0.0, 0.0, -20.0], [nan, 0.0, 1.0]),
        ([0.0, 0.0, -20.0], [0.0, inf, 1.0]),
        ([nan, 0.0, -20.0], [0.0, 0.0, 1.0]),
        ([inf, 0.0, -20.0], [-1.0, 0.0, 0.0]),
        ([0.0, 0.0, -1e30], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, -3.0e38], [0.0, 0.0, 1.0]),
        ([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ([0.0, 0.0, 0.0], [0.0, -0.0, -1.0]),
    ];
    for (o, d) in rays {
        let tree = hit_shape(o, d, &none, &shape);
        let every = hit_shape_trying_every(o, d, &none, &shape);
        assert_eq!(
            tree.map(f32::to_bits),
            every.map(f32::to_bits),
            "from {o:?} toward {d:?}"
        );
    }
}

/// The sample clients (`STUDIO_LEGACY_SAMPLES`: `EP4`, `EP5`, `EP6`, `EP8`, each a `data.sah`) and the one of
/// `STUDIO_NOTORIOUS_DATA`, those that are there.
fn real_clients() -> Vec<(String, std::path::PathBuf)> {
    let mut clients = Vec::new();
    if let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from) {
        for name in ["EP4", "EP5", "EP6", "EP8"] {
            clients.push((name.to_owned(), samples.join(name).join("data.sah")));
        }
    }
    if let Some(dir) = std::env::var_os("STUDIO_NOTORIOUS_DATA").map(std::path::PathBuf::from) {
        clients.push(("capture".to_owned(), dir.join("data.sah")));
    }
    clients.retain(|(_, sah)| sah.is_file());
    clients
}

/// Real (`STUDIO_LEGACY_SAMPLES`, `STUDIO_NOTORIOUS_DATA`; ignored unless asked for): every model the first map of each
/// client places, each in one of its own placements, under rays of every kind: the tree, trying every triangle and
/// the pick as it was before the tree name the same distance. Prints what was tried.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES or STUDIO_NOTORIOUS_DATA, a folder of real clients"]
fn real_models_are_hit_at_the_same_distance_with_the_tree() {
    let clients = real_clients();
    assert!(
        !clients.is_empty(),
        "neither STUDIO_LEGACY_SAMPLES nor STUDIO_NOTORIOUS_DATA names a client that is there"
    );
    for (name, sah) in clients {
        let open = crate::protocol::Open {
            source: sah,
            map: 0,
            x: 1024.0,
            z: 1024.0,
            revision: 1,
            world: None,
        };
        let scene = match crate::scene::load(&open) {
            Ok((scene, _)) => scene,
            Err(why) => {
                eprintln!("{name}: map 0 not read: {why}");
                continue;
            }
        };
        let mut lcg = Lcg(103);
        let mut seen = HashSet::new();
        let (mut models, mut triangles, mut rays, mut hits) = (0, 0, 0, 0);
        let mut otherwise = [0usize; KINDS];
        for pick in &scene.picks {
            if !seen.insert(Arc::as_ptr(&pick.shape)) {
                continue;
            }
            let shape = &pick.shape;
            // Every ray tries each triangle twice here: fewer rays at the largest models.
            let each = (60_000 / shape.triangles.len().max(100)).clamp(3, 60);
            for k in 0..each * KINDS {
                let (o, d) = ray_at(k % KINDS, &pick.instance, shape, &mut lcg);
                let tree = hit_shape(o, d, &pick.instance, shape).map(f32::to_bits);
                let every = hit_shape_trying_every(o, d, &pick.instance, shape).map(f32::to_bits);
                assert_eq!(
                    tree, every,
                    "{name}: {} row {}: ray {k} from {o:?} toward {d:?}",
                    pick.model, pick.row
                );
                let before = hit_shape_as_before(o, d, &pick.instance, shape).map(f32::to_bits);
                hits += usize::from(every.is_some());
                otherwise[k % KINDS] += usize::from(before != every);
            }
            models += 1;
            triangles += shape.triangles.len();
            rays += each * KINDS;
        }
        eprintln!(
            "{name} map 0: {models} models of {triangles} triangles, {rays} rays, {hits} hits: the tree and trying \
             every triangle agree on all; the pick as it was before the tree answers otherwise for {} rays in a \
             triangle's plane and {} others",
            otherwise[IN_A_PLANE],
            otherwise.iter().sum::<usize>() - otherwise[IN_A_PLANE]
        );
        assert!(models == 0 || hits > 0, "{name}");
    }
}

/// A measurement over the made-up models: many more rays than the check above, and the time a model's test takes
/// trying every triangle and with the tree. Run it alone, with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: run it alone with --release -- --ignored --nocapture"]
fn many_rays_at_made_up_models_agree_and_are_timed() {
    let mut lcg = Lcg(104);
    for (name, shape, _) in made_up(&mut lcg) {
        let (hits, otherwise) = agree(name, &shape, 4000, &mut lcg);
        let instance = [
            2.5, 0.0, 0.0, 0.0, 2.5, 0.0, 0.0, 0.0, 2.5, 300.0, 20.0, 700.0,
        ];
        let rays: Vec<(V3, V3)> = (0..20_000)
            .map(|k| ray_at(k % 2, &instance, &shape, &mut lcg))
            .collect();
        let time = |hit: &dyn Fn(V3, V3) -> Option<f32>| {
            let started = std::time::Instant::now();
            let hits = (rays.iter())
                .filter(|&&(o, d)| std::hint::black_box(hit(o, d)).is_some())
                .count();
            (
                started.elapsed().as_secs_f64() * 1e6 / rays.len() as f64,
                hits,
            )
        };
        let (every, a) = time(&|o, d| hit_shape_trying_every(o, d, &instance, &shape));
        let (tree, b) = time(&|o, d| hit_shape(o, d, &instance, &shape));
        assert_eq!(a, b);
        eprintln!(
            "{name}: {} triangles, {} rays, {hits} hits, {otherwise:?} of each kind answered otherwise by the pick as \
             it was: \
             {every:.3} microseconds a model trying every triangle, {tree:.3} with the tree",
            shape.triangles.len(),
            4000 * KINDS * 7,
        );
    }
}
