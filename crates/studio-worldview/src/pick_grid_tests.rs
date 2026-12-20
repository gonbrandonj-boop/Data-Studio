#![allow(clippy::unwrap_used)]

use std::hint::black_box;
use std::time::{Duration, Instant};

use super::*;
use crate::view::unit;

/// A made-up field's side, as the game's larger fields.
const SIDE: f32 = 2048.0;

/// A tiny linear congruential generator (Knuth's MMIX numbers): the same made-up maps and rays every run.
pub(crate) struct Lcg(pub(crate) u64);

impl Lcg {
    /// The next number, 0 or more and under 1.
    pub(crate) fn next(&mut self) -> f32 {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005))
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub(crate) fn between(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    pub(crate) fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n - 1)
    }
}

/// A placed thing as the session keeps one: its sphere, its placement and its model's shape.
#[derive(Debug, Clone)]
pub(crate) struct Thing {
    pub(crate) center: V3,
    pub(crate) radius: f32,
    pub(crate) instance: [f32; 12],
    pub(crate) shape: Arc<Shape>,
}

fn parts(thing: &Thing) -> (V3, f32, &[f32; 12], &Shape) {
    (thing.center, thing.radius, &thing.instance, &thing.shape)
}

/// A block from `-half` to `half`: 12 triangles.
pub(crate) fn block(half: V3) -> Arc<Shape> {
    let corner = |i: usize| -> V3 {
        std::array::from_fn(|k| if i & (1 << k) == 0 { -half[k] } else { half[k] })
    };
    let faces = [
        [0, 1, 3, 2],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 3, 7, 5],
    ];
    let triangles = (faces.iter())
        .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
        .map(|t| t.map(corner))
        .collect();
    Arc::new(Shape::new(scale(half, -1.0), half, triangles))
}

/// `shape` turned by `turn` about y, `size` times as large, at `position`. As the scene's, its sphere is the model's:
/// the box's middle as placed, and half the box's diagonal whatever the size.
pub(crate) fn thing(shape: &Arc<Shape>, position: V3, turn: f32, size: f32) -> Thing {
    let (sin, cos) = turn.sin_cos();
    let [x, y, z] = position;
    let instance = [
        cos * size,
        0.0,
        -sin * size,
        0.0,
        size,
        0.0,
        sin * size,
        0.0,
        cos * size,
        x,
        y,
        z,
    ];
    let diagonal = sub(shape.hi, shape.lo);
    Thing {
        center: placed(&instance, scale(add(shape.lo, shape.hi), 0.5)),
        radius: dot(diagonal, diagonal).sqrt() * 0.5,
        instance,
        shape: shape.clone(),
    }
}

/// A made-up map of `count` things on the ground of a field `side` wide: most are small (a tree, a crate), one in ten
/// a house, one in a hundred a hall. Each is a block of 12 triangles.
pub(crate) fn field(count: usize, side: f32, seed: u64) -> Vec<Thing> {
    field_of(count, side, seed, block)
}

/// `field`, its 32 models made by `model` from half their size along each axis.
pub(crate) fn field_of(
    count: usize,
    side: f32,
    seed: u64,
    model: impl Fn(V3) -> Arc<Shape>,
) -> Vec<Thing> {
    let mut lcg = Lcg(seed);
    let models: Vec<(Arc<Shape>, f32)> = (0..32)
        .map(|k| {
            let half = match k {
                0 => lcg.between(20.0, 60.0),
                1..=3 => lcg.between(6.0, 20.0),
                _ => lcg.between(1.0, 6.0),
            };
            let height = lcg.between(0.5, 2.0) * half;
            (model([half, height, lcg.between(0.5, 1.0) * half]), height)
        })
        .collect();
    (0..count)
        .map(|_| {
            let (shape, height) = &models[match lcg.below(100) {
                0 => 0,
                1..=10 => 1 + lcg.below(3),
                _ => 4 + lcg.below(28),
            }];
            let position = [
                lcg.between(0.0, side),
                lcg.between(0.0, 40.0) + height,
                lcg.between(0.0, side),
            ];
            thing(
                shape,
                position,
                lcg.between(0.0, std::f32::consts::TAU),
                1.0,
            )
        })
        .collect()
}

/// `field` with spheres that are not the models' own: every fifth thing is three times its model's size inside its
/// sphere, and every eleventh has a sphere twenty times too large.
fn odd_field(count: usize, side: f32, seed: u64) -> Vec<Thing> {
    let mut things = field(count, side, seed);
    for (k, thing) in things.iter_mut().enumerate() {
        if k % 5 == 0 {
            for v in &mut thing.instance[..9] {
                *v *= 3.0;
            }
        }
        if k % 11 == 0 {
            thing.radius *= 20.0;
        }
    }
    things
}

/// A direction of length 1, any way.
pub(crate) fn any_way(lcg: &mut Lcg) -> V3 {
    let way = [
        lcg.between(-1.0, 1.0),
        lcg.between(-1.0, 1.0),
        lcg.between(-1.0, 1.0),
    ];
    unit(way).unwrap_or([0.0, -1.0, 0.0])
}

/// A point within `by` of `p` along each axis.
pub(crate) fn about(lcg: &mut Lcg, p: V3, by: f32) -> V3 {
    p.map(|v| v + lcg.between(-by, by))
}

/// A ray as an editor's camera gives one: from above the field down toward a point of the ground a few hundred units
/// away, or (`skims`) to a point far across the field.
fn camera_ray(lcg: &mut Lcg, side: f32, skims: bool) -> (V3, V3) {
    let eye = [
        lcg.between(0.0, side),
        lcg.between(30.0, 150.0),
        lcg.between(0.0, side),
    ];
    let reach = if skims { 1500.0 } else { 250.0 };
    let target = [
        eye[0] + lcg.between(-reach, reach),
        lcg.between(0.0, 10.0),
        eye[2] + lcg.between(-reach, reach),
    ];
    (eye, unit(sub(target, eye)).unwrap_or([0.0, -1.0, 0.0]))
}

/// `count` camera rays, every eighth one skimming the field.
pub(crate) fn camera_rays(count: usize, side: f32, seed: u64) -> Vec<(V3, V3)> {
    let mut lcg = Lcg(seed);
    (0..count)
        .map(|k| camera_ray(&mut lcg, side, k % 8 == 7))
        .collect()
}

/// The kinds of ray `ray_of` makes.
const KINDS: usize = 10;

/// A ray of the `kind`: 0 to 2 a camera's; 3 from anywhere, any way; 4 straight down onto a thing; 5 straight up or
/// down anywhere; 6 along x and 7 along z, at a thing; 8 from inside a thing's box; 9 at a thing from far away.
fn ray_of(kind: usize, things: &[Thing], side: f32, lcg: &mut Lcg) -> (V3, V3) {
    let aimed = &things[lcg.below(things.len())];
    let at = about(lcg, aimed.center, 1.0);
    let sign = if lcg.next() < 0.5 { -1.0 } else { 1.0 };
    match kind {
        0..=2 => camera_ray(lcg, side, kind == 2),
        3 => {
            let from = [
                lcg.between(-500.0, side + 500.0),
                lcg.between(-100.0, 300.0),
                lcg.between(-500.0, side + 500.0),
            ];
            (from, any_way(lcg))
        }
        4 => ([at[0], 400.0, at[2]], [0.0, -1.0, 0.0]),
        5 => {
            let from = [
                lcg.between(0.0, side),
                -200.0 * sign,
                lcg.between(0.0, side),
            ];
            (from, [0.0, sign, 0.0])
        }
        6 => ([side * 0.5 - sign * side, at[1], at[2]], [sign, 0.0, 0.0]),
        7 => ([at[0], at[1], side * 0.5 - sign * side], [0.0, 0.0, sign]),
        8 => (about(lcg, aimed.center, 0.3), any_way(lcg)),
        _ => {
            let from = add(at, scale(any_way(lcg), lcg.between(3000.0, 30_000.0)));
            (from, unit(sub(at, from)).unwrap_or([0.0, -1.0, 0.0]))
        }
    }
}

/// A ray past the edge of a thing's sphere, from `far` away: within a five-hundredth of its radius inside or outside.
fn grazing(things: &[Thing], far: f32, lcg: &mut Lcg) -> (V3, V3) {
    let aimed = &things[lcg.below(things.len())];
    let from = add(aimed.center, scale(any_way(lcg), far));
    let toward = unit(sub(aimed.center, from)).unwrap_or([0.0, -1.0, 0.0]);
    let beside = unit(cross(toward, any_way(lcg))).unwrap_or([0.0, 1.0, 0.0]);
    let edge = aimed.radius * lcg.between(0.998, 1.002);
    let target = add(aimed.center, scale(beside, edge));
    (from, unit(sub(target, from)).unwrap_or(toward))
}

/// The reference: every thing tried, as the picker did before it had cells. The distance and which thing.
fn linear(things: &[Thing], origin: V3, direction: V3) -> Option<(f32, usize)> {
    nearest(origin, direction, things.iter().enumerate(), |(_, t)| {
        parts(t)
    })
    .map(|(t, (k, _))| (t, k))
}

/// `things` in cells, each with its place in the list.
fn in_cells(things: &[Thing]) -> Picks<(usize, Thing)> {
    let numbered = things.iter().cloned().enumerate().collect();
    Picks::new(numbered, |(_, t)| (t.center, t.radius))
}

/// The pick as the session makes it: only the things of the cells under the ray tried.
fn celled(picks: &Picks<(usize, Thing)>, origin: V3, direction: V3) -> Option<(f32, usize)> {
    nearest(origin, direction, picks.along(origin, direction), |p| {
        parts(&p.1)
    })
    .map(|(t, p)| (t, p.0))
}

#[test]
fn the_cells_name_the_same_thing_at_the_same_distance_as_trying_every_one() {
    let fields = [
        (field(300, SIDE, 11), SIDE),
        (field(3000, SIDE, 12), SIDE),
        // Crowded: most things are larger than a cell, and many are inside one another.
        (field(2000, 300.0, 13), 300.0),
        (odd_field(2000, 600.0, 14), 600.0),
    ];
    let mut lcg = Lcg(21);
    let mut hits = [0usize; KINDS];
    let mut misses = 0;
    for (things, side) in &fields {
        let picks = in_cells(things);
        for k in 0..2000 {
            let (o, d) = ray_of(k % KINDS, things, *side, &mut lcg);
            let every = linear(things, o, d);
            assert_eq!(
                celled(&picks, o, d),
                every,
                "ray {k} from {o:?} toward {d:?}"
            );
            match every {
                Some(_) => hits[k % KINDS] += 1,
                None => misses += 1,
            }
        }
    }
    // Every kind of ray hit something at least sometimes, and many rays missed.
    assert!(hits.iter().all(|&n| n > 20), "{hits:?}");
    assert!(misses > 500, "{misses}");
}

#[test]
fn no_thing_whose_sphere_a_ray_meets_is_left_out_and_most_others_are() {
    let fields = [
        (field(3000, SIDE, 31), SIDE),
        (odd_field(1500, 600.0, 32), 600.0),
    ];
    let mut lcg = Lcg(41);
    let mut met = 0usize;
    for (things, side) in &fields {
        let picks = in_cells(things);
        for k in 0..3000 {
            // Half the rays pass the very edge of a sphere, from near and from as far as the cells reach.
            let (o, d) = match k % 2 {
                0 => ray_of(k / 2 % KINDS, things, *side, &mut lcg),
                _ => grazing(things, [50.0, 2000.0, 60_000.0][k / 2 % 3], &mut lcg),
            };
            let found = picks.cells.along(o, d);
            assert!(found.windows(2).all(|w| w[0] < w[1]), "ray {k}: {found:?}");
            for (n, thing) in things.iter().enumerate() {
                if crate::view::hit_sphere(o, d, thing.center, thing.radius).is_some() {
                    met += 1;
                    assert!(
                        found.binary_search(&n).is_ok(),
                        "ray {k} from {o:?} toward {d:?} meets the sphere of thing {n}, which the cells leave out"
                    );
                }
            }
        }
    }
    assert!(met > 10_000, "{met}");
    // The cells are worth having: a camera's ray over a field is given under a twentieth of its things.
    let things = &fields[0].0;
    let picks = in_cells(things);
    let given: usize = (camera_rays(500, SIDE, 42).iter())
        .map(|&(o, d)| picks.along(o, d).count())
        .sum();
    assert!(given * 20 < 500 * things.len(), "{given}");
}

#[test]
fn a_thing_larger_than_a_cell_is_in_each_cell_it_is_over() {
    let mut things = field(2000, SIDE, 51);
    // A hall 300 by 300 in the middle, above everything else, and a plate wider than the field above that.
    let (hall, plate) = (things.len(), things.len() + 1);
    let middle = SIDE * 0.5;
    things.push(thing(
        &block([150.0, 5.0, 150.0]),
        [middle, 200.0, middle],
        0.0,
        1.0,
    ));
    things.push(thing(
        &block([2000.0, 1.0, 2000.0]),
        [middle, 300.0, middle],
        0.0,
        1.0,
    ));
    let picks = in_cells(&things);
    let cells = &picks.cells;
    assert!(cells.side < 60.0, "{}", cells.side);
    let cells_of = |k: usize| cells.members.iter().filter(|&&m| m == k).count();
    assert!(cells_of(hall) > 50, "{}", cells_of(hall));
    // The plate is wider than `MOST_WIDE` cells: it is in none, and every ray is given it.
    assert_eq!(
        (cells_of(plate), cells.everywhere.as_slice()),
        (0, &[plate][..])
    );
    for (x, z) in [
        (-145.0, -145.0),
        (145.0, -145.0),
        (-145.0, 145.0),
        (145.0, 145.0),
        (0.0, 0.0),
    ] {
        let from_below = [middle + x, 150.0, middle + z];
        assert_eq!(
            celled(&picks, from_below, [0.0, 1.0, 0.0]),
            Some((45.0, hall))
        );
        let from_above = [middle + x, 250.0, middle + z];
        assert_eq!(
            celled(&picks, from_above, [0.0, 1.0, 0.0]),
            Some((49.0, plate))
        );
    }
    // Past the hall's edge only the plate is overhead.
    let beside = [middle + 155.0, 150.0, middle];
    assert_eq!(
        celled(&picks, beside, [0.0, 1.0, 0.0]),
        Some((149.0, plate))
    );
}

#[test]
fn a_moved_thing_is_picked_at_its_new_place_and_not_at_its_old_one() {
    let mut things = field(500, SIDE, 61);
    let moved = things.len();
    let crate_shape = block([1.0; 3]);
    // Above everything else, so a ray straight down meets it first.
    let (old, new) = ([400.0, 150.0, 400.0], [1700.0, 150.0, 900.0]);
    things.push(thing(&crate_shape, old, 0.0, 1.0));
    let down = [0.0, -1.0, 0.0];
    let above = |p: V3| [p[0], 300.0, p[2]];
    let before = in_cells(&things);
    assert_eq!(celled(&before, above(old), down), Some((149.0, moved)));
    assert_eq!(
        celled(&before, above(new), down),
        linear(&things[..moved], above(new), down)
    );

    // The session keeps no thing it can move: the list is given again, and its cells are made with it.
    things[moved] = thing(&crate_shape, new, 0.0, 1.0);
    let after = in_cells(&things);
    assert_eq!(celled(&after, above(new), down), Some((149.0, moved)));
    let at_old = celled(&after, above(old), down);
    assert_eq!(at_old, linear(&things[..moved], above(old), down));
    assert!(at_old.is_none_or(|(_, k)| k != moved), "{at_old:?}");
    // And the cells it was in no longer name it.
    assert!(!after.cells.along(above(old), down).contains(&moved));
    assert!(before.cells.along(above(old), down).contains(&moved));
}

#[test]
fn things_and_rays_the_cells_cannot_hold_are_answered_as_before() {
    let shape = block([2.0; 3]);
    let mut things = field(200, SIDE, 71);
    let first = things.len();
    // A sphere without end, one that is not a number, and things a million units out.
    things.push(Thing {
        radius: f32::INFINITY,
        ..thing(&shape, [100.0, 500.0, 100.0], 0.0, 1.0)
    });
    things.push(Thing {
        radius: f32::NAN,
        ..thing(&shape, [200.0, 500.0, 100.0], 0.0, 1.0)
    });
    things.push(Thing {
        center: [f32::NAN; 3],
        ..thing(&shape, [300.0, 500.0, 100.0], 0.0, 1.0)
    });
    things.push(thing(&shape, [1.0e6, 500.0, 100.0], 0.0, 1.0));
    things.push(thing(&shape, [100.0, 500.0, -1.0e6], 0.0, 1.0));
    let picks = in_cells(&things);
    assert_eq!(
        picks.cells.everywhere,
        (first..things.len()).collect::<Vec<_>>()
    );
    let down = [0.0, -1.0, 0.0];
    let rays = [
        ([100.0, 600.0, 100.0], down),
        ([200.0, 600.0, 100.0], down),
        ([300.0, 600.0, 100.0], down),
        ([1.0e6, 600.0, 100.0], down),
        ([100.0, 600.0, -1.0e6], down),
        ([0.0, 500.0, 100.0], [1.0, 0.0, 0.0]),
        // Not of length 1, without length, not a number, and from farther than the cells reach.
        ([100.0, 600.0, 100.0], [0.0, -2.0, 0.0]),
        ([100.0, 600.0, 100.0], [0.0, -0.5, 0.0]),
        ([100.0, 600.0, 100.0], [0.0; 3]),
        ([100.0, 600.0, 100.0], [f32::NAN, -1.0, 0.0]),
        ([f32::NAN, 600.0, 100.0], down),
        ([f32::INFINITY, 600.0, 100.0], down),
        ([100.0, 1.0e7, 100.0], down),
    ];
    let mut hits = 0;
    for (o, d) in rays {
        let every = linear(&things, o, d);
        assert_eq!(celled(&picks, o, d), every, "from {o:?} toward {d:?}");
        hits += usize::from(every.is_some());
    }
    assert!(hits >= 5, "{hits}");
    let mut lcg = Lcg(72);
    for k in 0..500 {
        let (o, d) = ray_of(k % KINDS, &things, SIDE, &mut lcg);
        assert_eq!(celled(&picks, o, d), linear(&things, o, d), "ray {k}");
    }
}

#[test]
fn no_things_are_no_cells_and_one_thing_is_one_cell() {
    let none: Picks<(usize, Thing)> = Picks::default();
    assert_eq!(none.along([0.0; 3], [0.0, -1.0, 0.0]).count(), 0);
    assert_eq!(in_cells(&[]).along([0.0; 3], [0.0, -1.0, 0.0]).count(), 0);
    let one = [thing(&block([1.0; 3]), [5.0, 0.0, 5.0], 0.0, 1.0)];
    let picks = in_cells(&one);
    assert_eq!(picks.cells.across, [1, 1]);
    assert_eq!(
        celled(&picks, [5.0, 10.0, 5.0], [0.0, -1.0, 0.0]),
        Some((9.0, 0))
    );
    assert_eq!(celled(&picks, [9.0, 10.0, 5.0], [0.0, -1.0, 0.0]), None);
    assert_eq!(celled(&picks, [5.0, 10.0, 5.0], [0.0, 1.0, 0.0]), None);
}

/// The time one of `rays` takes with `pick`, and how many of them hit.
fn timed(rays: &[(V3, V3)], pick: impl Fn(V3, V3) -> Option<(f32, usize)>) -> (Duration, usize) {
    let started = Instant::now();
    let hits = (rays.iter())
        .filter(|&&(o, d)| black_box(pick(black_box(o), black_box(d))).is_some())
        .count();
    (started.elapsed() / rays.len() as u32, hits)
}

/// The pick as the session made it before a model had a tree: the things of the cells under the ray, and of each
/// tried every triangle.
fn celled_trying_every(
    picks: &Picks<(usize, Thing)>,
    origin: V3,
    direction: V3,
) -> Option<(f32, usize)> {
    let under = picks.along(origin, direction);
    nearest_by(
        origin,
        direction,
        under,
        |p| parts(&p.1),
        hit_shape_trying_every,
    )
    .map(|(t, p)| (t, p.0))
}

fn microseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1e6
}

/// Prints the time a pick over `things` takes trying every one and with the cells, the time the cells take to make,
/// and how many things a ray is given; then the time with the cells before each model had a tree (every triangle of
/// a model tried) and after (`hit_shape`), in microseconds a pick.
fn compare(label: &str, things: &[Thing], rays: &[(V3, V3)]) {
    let started = Instant::now();
    let picks = in_cells(things);
    let made = started.elapsed();
    // Each way three times, the quickest kept.
    let quickest = |pick: &dyn Fn(V3, V3) -> Option<(f32, usize)>| {
        (0..3).map(|_| timed(rays, pick)).min().unwrap_or_default()
    };
    let (every, hits) = quickest(&|o, d| linear(things, o, d));
    let (cells, same) = quickest(&|o, d| celled(&picks, o, d));
    assert_eq!(hits, same);
    let (before, as_before) = quickest(&|o, d| celled_trying_every(&picks, o, d));
    assert_eq!(hits, as_before);
    let given: usize = rays.iter().map(|&(o, d)| picks.along(o, d).count()).sum();
    let triangles = things.iter().map(|t| t.shape.triangles.len()).max();
    eprintln!(
        "{label}: {} things, {} picks, {hits} hits: {every:?} a pick trying every thing, {cells:?} with the cells \
         ({} things a ray, cells of {:.1} made in {made:?})",
        things.len(),
        rays.len(),
        given / rays.len(),
        picks.cells.side,
    );
    eprintln!(
        "{label}: {} things of up to {} triangles: {:.2} microseconds a pick before the tree (every triangle of a \
         model tried), {:.2} after",
        things.len(),
        triangles.unwrap_or(0),
        microseconds(before),
        microseconds(cells),
    );
}

/// A measurement, not a check: the time a pick takes over made-up fields of 1,000 to 100,000 things (and 9,000, as
/// the largest real maps), of blocks of 12 triangles and then of models of some thousand triangles, as a real map's.
/// Run it alone, with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: run it alone with --ignored --nocapture"]
fn picks_over_made_up_fields_are_timed() {
    let rays = camera_rays(2000, SIDE, 7);
    for count in [1_000, 9_000, 10_000, 50_000, 100_000] {
        compare("made up", &field(count, SIDE, 1), &rays);
    }
    for count in [10_000, 100_000] {
        let detailed = field_of(count, SIDE, 1, |half| super::tree_tests::blob(half, 24));
        compare("made up, detailed", &detailed, &rays);
    }
}

/// A measurement over a real client (`STUDIO_NOTORIOUS_DATA`: the folder of its `data.sah`; skipped without it): the
/// time a pick takes on each map of `STUDIO_PICK_MAPS` (numbers with commas between; map 0 without it), from a camera
/// looking across the map's middle and from one looking down on it. Run it alone, with `--ignored --nocapture`.
#[test]
#[ignore = "a measurement over a real client: run it alone with --ignored --nocapture"]
fn picks_over_real_maps_are_timed() {
    let Some(dir) = std::env::var_os("STUDIO_NOTORIOUS_DATA") else {
        return;
    };
    let maps = std::env::var("STUDIO_PICK_MAPS").unwrap_or_default();
    let maps: Vec<u16> = maps
        .split(',')
        .filter_map(|m| m.trim().parse().ok())
        .collect();
    for map in if maps.is_empty() { vec![0] } else { maps } {
        let open = crate::protocol::Open {
            source: std::path::Path::new(&dir).join("data.sah"),
            map,
            x: 0.0,
            z: 0.0,
            revision: 1,
            world: None,
        };
        let scene = match crate::scene::load(&open) {
            Ok((scene, _)) => scene,
            Err(why) => {
                eprintln!("map {map}: {why}");
                continue;
            }
        };
        let middle = scene.side.max(1024) as f32 * 0.5;
        let ground = scene.ground(middle, middle);
        let things: Vec<Thing> = (scene.picks.iter())
            .map(|p| Thing {
                center: p.center,
                radius: p.radius,
                instance: p.instance,
                shape: p.shape.clone(),
            })
            .collect();
        let across = (
            [middle, ground + 6.0, middle - 324.0],
            [middle, ground + 4.0, middle],
        );
        let down = (
            [middle, ground + 400.0, middle - 300.0],
            [middle, ground, middle],
        );
        for (label, (eye, target)) in [("across", across), ("down", down)] {
            let (w, h) = (96, 60);
            let rays: Vec<_> = (0..w * h)
                .map(|k| crate::view::ray(eye, target, w, h, k % w, k / w))
                .collect();
            let picks = in_cells(&things);
            assert!(
                rays.iter()
                    .all(|&(o, d)| celled(&picks, o, d) == linear(&things, o, d))
            );
            compare(&format!("map {map} looking {label}"), &things, &rays);
        }
    }
}
