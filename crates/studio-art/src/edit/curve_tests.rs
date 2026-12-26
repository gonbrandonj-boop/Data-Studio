//! Curves and their tubes ([`super`]).
//!
//! Every tube goes through [`tube`], which builds it twice and once more from the curve's written form, checks the
//! mesh, and bakes it to a file that reads back with the same triangles.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::edit::check::{FindingKind, report};
use crate::edit::file::{bake, take};
use crate::scene::prim::seed;

fn point(at: [f32; 3], smooth: bool) -> CurvePoint {
    CurvePoint {
        at,
        smooth,
        width: 1.0,
    }
}

fn curve(at: &[[f32; 3]], smooth: bool) -> Curve {
    Curve {
        points: at.iter().map(|p| point(*p, smooth)).collect(),
        closed: false,
        steps: 8,
        radius: 0.25,
        sides: 8,
        caps: true,
    }
}

fn wide(p: [f32; 3]) -> V3 {
    p.map(f64::from)
}

fn far(a: V3, b: V3) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    far(wide(a), wide(b)) < 1e-6
}

/// The kinds found in the mesh besides the seams, which every tube has.
fn found(mesh: &EditMesh) -> Vec<FindingKind> {
    (report(mesh).findings.iter().map(|f| f.kind))
        .filter(|k| !matches!(k, FindingKind::UvSeams | FindingKind::NormalSeams))
        .collect()
}

fn tube(curve: &Curve) -> EditMesh {
    let mesh = built(curve).unwrap();
    assert_eq!(built(curve).unwrap(), mesh, "the same curve, the same mesh");
    let words = serde_json::to_string(curve).unwrap();
    let read: Curve = serde_json::from_str(&words).unwrap();
    assert_eq!(&read, curve);
    assert_eq!(built(&read).unwrap(), mesh, "and so from its written form");

    mesh.check().unwrap();
    assert_eq!((mesh.kind, mesh.frame_keys.len()), (Kind::Item, 0));
    for c in mesh.faces.values().flat_map(|f| &f.corners) {
        assert!((far(wide(c.normal), [0.0; 3]) - 1.0).abs() < 1e-6);
        assert!(c.uv.iter().all(|x| (0.0..=1.0).contains(x)), "{:?}", c.uv);
    }
    let (mut one, mut two) = (mesh.clone(), mesh.clone());
    let baked = bake(&mut one, &seed()).unwrap();
    assert_eq!(bake(&mut two, &seed()).unwrap().bytes, baked.bytes);
    let read = take(Kind::Item, &baked.bytes).unwrap();
    assert_eq!(read.triangles(), mesh.triangles());
    assert_eq!(read.points.len(), mesh.points.len());
    mesh
}

/// The points of ring `k`.
fn ring(mesh: &EditMesh, sides: u32, k: u32) -> Vec<V3> {
    (0..sides)
        .map(|j| wide(mesh.points[&(k * sides + j)].at))
        .collect()
}

fn middle(ring: &[V3]) -> V3 {
    times(
        ring.iter().fold([0.0; 3], |sum, p| add(sum, *p)),
        1.0 / ring.len() as f64,
    )
}

/// The most degrees the tube turns about its line from one ring to the next: the way from the ring's middle to its
/// first point, carried along the line and compared with the next ring's.
fn most_twist(curve: &Curve, mesh: &EditMesh) -> f64 {
    let at: Vec<V3> = path(curve).unwrap().into_iter().map(wide).collect();
    let n = at.len();
    let count = if curve.closed { n } else { n - 1 };
    let way = |k: usize| direction(sub(at[(k + 1) % n], at[k % n])).unwrap().0;
    let side = |k: usize| {
        let r = ring(mesh, curve.sides, (k % n) as u32);
        direction(sub(r[0], at[k % n])).unwrap().0
    };
    (0..count)
        .map(|k| {
            // Seen along the run between the two rings, each side is pressed onto the plane across it.
            let run = way(k);
            let across = |s: V3| direction(sub(s, times(run, dot(s, run)))).unwrap().0;
            let (a, b) = (across(side(k)), across(side(k + 1)));
            dot(a, b).clamp(-1.0, 1.0).acos().to_degrees()
        })
        .fold(0.0, f64::max)
}

#[test]
fn sines_and_angles_are_right_and_exact_at_the_quarters() {
    for k in -8000..8000 {
        let degrees = f64::from(k) * 0.137;
        let (sin, cos) = sin_cos(degrees);
        let (s, c) = degrees.to_radians().sin_cos();
        assert!((sin - s).abs() < 1e-14 && (cos - c).abs() < 1e-14);
        let back = angle(sin, cos);
        let turns = (back - degrees) / 360.0;
        assert!((turns - turns.round()).abs() < 1e-13, "{degrees} {back}");
    }
    let quarters = [0.0, 90.0, 180.0, 270.0, -90.0, 720.0].map(sin_cos);
    let exact = [
        (0.0, 1.0),
        (1.0, 0.0),
        (0.0, -1.0),
        (-1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
    ];
    assert_eq!(quarters, exact);
    assert_eq!(angle(0.0, 0.0), 0.0);
}

#[test]
fn a_straight_curve_of_two_points_is_a_tube_with_its_seam_at_the_back() {
    let mut c = curve(&[[0.0, 0.0, 0.0], [0.0, 2.0, 0.0]], false);
    c.sides = 4;
    c.radius = 1.0;
    let mesh = tube(&c);
    // Both ends are sharp and the piece is straight: one part, whatever the steps are.
    assert_eq!((mesh.points.len(), mesh.faces.len()), (8, 6));
    let at: Vec<[f32; 3]> = mesh.points.values().map(|p| p.at).collect();
    let round = [[0.0, -1.0], [1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]];
    for (j, [x, z]) in round.into_iter().enumerate() {
        assert_eq!(at[j], [x, 0.0, z]);
        assert_eq!(at[4 + j], [x, 2.0, z]);
    }
    let side = &mesh.faces[&0].corners;
    assert_eq!(
        side.iter().map(|c| c.point).collect::<Vec<_>>(),
        [0, 4, 5, 1]
    );
    assert_eq!(side[0].normal, [0.0, 0.0, -1.0]);
    assert_eq!(side[2].normal, [1.0, 0.0, 0.0]);
    assert_eq!(side[0].uv, [0.0, 0.0]);
    assert_eq!(side[2].uv, [0.25, 1.0]);
    assert_eq!(mesh.faces[&4].corners[0].normal, [0.0, -1.0, 0.0]);
    assert_eq!(mesh.faces[&5].corners[0].normal, [0.0, 1.0, 0.0]);
    assert_eq!(found(&mesh), []);

    // Smooth points bend nothing on a straight line, but the line is then drawn in its steps.
    c.points.iter_mut().for_each(|p| p.smooth = true);
    let mesh = tube(&c);
    assert_eq!((mesh.points.len(), mesh.faces.len()), (9 * 4, 8 * 4 + 2));
    for (k, p) in path(&c).unwrap().iter().enumerate() {
        assert!(near(*p, [0.0, k as f32 / 4.0, 0.0]), "{p:?}");
    }
}

const S: [[f32; 3]; 5] = [
    [0.0, 0.0, 0.0],
    [2.0, 1.0, 0.0],
    [0.0, 3.0, 0.5],
    [-2.0, 5.0, 0.0],
    [0.0, 7.0, 0.0],
];

#[test]
fn the_line_passes_through_every_point_and_bends_only_at_smooth_ones() {
    let mut c = curve(&S, true);
    let places = path(&c).unwrap();
    assert_eq!(places.len(), 4 * 8 + 1);
    for (i, p) in S.iter().enumerate() {
        assert_eq!(places[i * 8], *p, "exactly");
    }
    // Finely drawn, the line does not turn at a smooth point: the way in is the way out.
    let turn = |c: &Curve, i: usize| {
        let n = c.steps as usize;
        let at: Vec<V3> = path(c).unwrap().into_iter().map(wide).collect();
        let a = direction(sub(at[i * n], at[i * n - 1])).unwrap().0;
        let b = direction(sub(at[i * n + 1], at[i * n])).unwrap().0;
        dot(a, b)
    };
    c.steps = 64;
    assert!((1..4).all(|i| turn(&c, i) > 0.995));
    c.points[2].smooth = false;
    assert!(turn(&c, 2) < 0.98 && turn(&c, 1) > 0.995);

    // Between two sharp points it is one straight part; beside a smooth one it is drawn in its steps.
    c.steps = 5;
    c.points[3].smooth = false;
    c.points[4].smooth = false;
    let places = path(&c).unwrap();
    assert_eq!(places.len(), 5 + 5 + 1 + 1 + 1);
    assert_eq!(places[10..], [S[2], S[3], S[4]]);

    // A closed line does not repeat its first point.
    let mut c = curve(&S, true);
    c.closed = true;
    let places = path(&c).unwrap();
    assert_eq!(places.len(), 5 * 8);
    assert!((0..5).all(|i| places[i * 8] == S[i]));
}

#[test]
fn an_open_tube_has_ends_or_two_borders_and_a_closed_one_neither() {
    let mut c = curve(&S, true);
    let mesh = tube(&c);
    assert_eq!((mesh.points.len(), mesh.faces.len()), (33 * 8, 32 * 8 + 2));
    assert_eq!(found(&mesh), []);

    c.caps = false;
    let mesh = tube(&c);
    assert_eq!(mesh.faces.len(), 32 * 8);
    assert_eq!(found(&mesh), [FindingKind::OpenEdges]);
    let open = &report(&mesh).findings[0];
    assert_eq!((open.count, open.borders), (16, Some(2)));

    // Ends are not made for a closed one, whatever it says.
    for caps in [false, true] {
        (c.closed, c.caps) = (true, caps);
        let mesh = tube(&c);
        assert_eq!((mesh.points.len(), mesh.faces.len()), (40 * 8, 40 * 8));
        assert_eq!(found(&mesh), []);
    }
}

#[test]
fn a_sharp_corner_has_its_ring_in_the_plane_that_halves_the_turn() {
    let mut c = curve(&[[0.0; 3], [4.0, 0.0, 0.0], [4.0, 4.0, 0.0]], false);
    let mesh = tube(&c);
    assert_eq!(mesh.faces.len(), 2 * 8 + 2);
    for p in ring(&mesh, 8, 1) {
        let d = sub(p, [4.0, 0.0, 0.0]);
        assert!((d[0] + d[1]).abs() < 1e-6, "{p:?}");
        // As far from the line of either piece as the tube is wide.
        assert!((d[1].hypot(d[2]) - 0.25).abs() < 1e-6);
        assert!((d[0].hypot(d[2]) - 0.25).abs() < 1e-6);
    }
    // Hard across the ring: before it the normals stand across x, after it across y.
    for (id, face) in mesh.faces.range(..16) {
        let axis = usize::from(*id >= 8);
        assert!(face.corners.iter().all(|c| c.normal[axis].abs() < 1e-6));
    }
    assert_eq!(found(&mesh), []);

    // The same corner smooth is a bend, with one normal at every point but at the ends.
    c.points[1].smooth = true;
    c.caps = false;
    let mesh = tube(&c);
    let seams = report(&mesh).findings;
    assert!(seams.iter().all(|f| f.kind != FindingKind::NormalSeams));

    // A turn back by 170 degrees would need a spike of 11 times the radius: it is held to 4.
    let (sin, cos) = 170f32.to_radians().sin_cos();
    let c = curve(
        &[[-4.0, 0.0, 0.0], [0.0; 3], [4.0 * cos, 4.0 * sin, 0.0]],
        false,
    );
    let most = (ring(&built(&c).unwrap(), 8, 1).iter())
        .map(|p| far(*p, [0.0; 3]))
        .fold(0.0, f64::max);
    assert!(most > 0.9 && most <= 1.0 + 1e-6, "{most}");
}

#[test]
fn the_width_goes_evenly_from_point_to_point_and_the_normals_follow_it() {
    let mut c = curve(&[[0.0; 3], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]], true);
    (c.steps, c.radius) = (4, 1.0);
    c.points[1].width = 0.5;
    c.points[2].width = 2.0;
    let mesh = tube(&c);
    let widths: Vec<f64> = (0..9)
        .map(|k| {
            let r = ring(&mesh, 8, k);
            far(r[3], middle(&r))
        })
        .collect();
    let right = [1.0, 0.875, 0.75, 0.625, 0.5, 0.875, 1.25, 1.625, 2.0];
    for (w, r) in widths.iter().zip(right) {
        assert!((w - r).abs() < 1e-6, "{widths:?}");
    }
    // Half as wide after a length of 1: the normal leans on by a half for one across.
    let n = mesh.faces[&0].corners[0].normal;
    assert!((n[1] / -n[2] - 0.5).abs() < 1e-6, "{n:?}");
    assert_eq!(found(&mesh), []);
}

fn helix() -> Curve {
    let at: Vec<[f32; 3]> = (0..24)
        .map(|k| {
            let a = k as f32 * 0.7;
            [2.0 * a.cos(), k as f32 * 0.3, 2.0 * a.sin()]
        })
        .collect();
    curve(&at, true)
}

#[test]
fn the_tube_does_not_twist_about_its_line() {
    // Through the vertical and back, where a tube held upright would flip. It bends round less than 0.25 at its top,
    // so a tube as wide as the others would run through itself there.
    let mut loops = curve(
        &[[0.0; 3], [1.0, 3.0, 0.0], [0.0, 6.0, 0.1], [-1.0, 3.0, 0.2]],
        true,
    );
    loops.radius = 0.1;
    for c in [curve(&S, true), helix(), loops] {
        // Rings stand a little askew to the run between them, which this way of measuring reads as a part of a
        // degree. In parts a fourth as long that falls to a sixteenth; a true twist would only fall to a fourth.
        for (steps, most) in [(8, 1.0), (32, 0.0625)] {
            let c = Curve { steps, ..c.clone() };
            let mesh = tube(&c);
            let twist = most_twist(&c, &mesh);
            assert!(twist < most, "{steps}: {twist}");
            assert_eq!(found(&mesh), []);
        }
    }
}

#[test]
fn a_closed_curve_meets_itself_with_its_twist_shared_out() {
    // Round a saddle, which brings a side back turned.
    let at: Vec<[f32; 3]> = (0..7)
        .map(|k| {
            let a = k as f32 * std::f32::consts::TAU / 7.0;
            [
                3.0 * a.cos(),
                1.5 * (2.0 * a + 0.4).sin(),
                2.0 * a.sin() + 0.5 * (3.0 * a).cos(),
            ]
        })
        .collect();
    let mut c = curve(&at, true);
    c.closed = true;
    let mesh = tube(&c);
    assert_eq!(found(&mesh), []);
    // The last ring joins the first as evenly as any two: no jump at the seam between them.
    let twist = most_twist(&c, &mesh);
    assert!(twist < 180.0 / 56.0 * 2.0, "{twist}");
    let last = mesh.faces.range(55 * 8..).next().unwrap().1;
    assert_eq!(last.corners[1].point, 0);
    assert_eq!(last.corners[1].uv[1], 1.0);

    // Sharp all round: a frame of three straight pieces.
    let mut c = curve(&[[0.0; 3], [4.0, 0.0, 0.0], [0.0, 3.0, 0.0]], false);
    c.closed = true;
    let mesh = tube(&c);
    assert_eq!((mesh.points.len(), mesh.faces.len()), (24, 24));
    assert_eq!(found(&mesh), []);
    assert!(most_twist(&c, &mesh) < 1e-3);
}

#[test]
fn the_seam_is_two_uvs_at_one_point() {
    let mesh = tube(&curve(&S, true));
    let seams = report(&mesh).findings;
    let uv = seams.iter().find(|f| f.kind == FindingKind::UvSeams);
    let on: Vec<u32> = uv.unwrap().points.clone();
    // Along the side the seam runs through the first point of every ring; the two ends have a picture of their own.
    let inner: Vec<u32> = (1..32).map(|k| k * 8).collect();
    let ends = (0..8).chain(32 * 8..33 * 8);
    let mut right: Vec<u32> = inner.iter().copied().chain(ends).collect();
    right.sort_unstable();
    assert_eq!(on, right);
    for id in inner {
        let us: std::collections::BTreeSet<u32> = (mesh.faces.values().flat_map(|f| &f.corners))
            .filter(|c| c.point == id)
            .map(|c| c.uv[0].to_bits())
            .collect();
        assert_eq!(us, [0f32.to_bits(), 1f32.to_bits()].into());
    }
    // V goes by length: the first ring at 0 and the last at 1, never back.
    let v: Vec<f32> = (0..32)
        .map(|k| mesh.faces[&(k * 8)].corners[0].uv[1])
        .collect();
    assert!(v[0] == 0.0 && v.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(mesh.faces[&(31 * 8)].corners[1].uv[1], 1.0);
}

#[test]
fn a_curve_is_written_in_camel_case_and_read_back_to_the_bit() {
    let mut c = curve(&[[0.1, 0.2, 0.3], [1.0 / 3.0, 7.7, -1e-7]], true);
    c.points[1].width = 0.7;
    let words = serde_json::to_string(&c).unwrap();
    for name in [
        "points", "at", "smooth", "width", "closed", "steps", "radius", "sides", "caps",
    ] {
        assert!(words.contains(&format!("\"{name}\":")), "{words}");
    }
    tube(&c);
}

#[test]
fn what_cannot_be_a_curve_is_refused_by_its_number() {
    let refused = |c: &Curve, words: &[&str]| {
        let said = built(c).unwrap_err().to_string();
        for word in words {
            assert!(said.contains(word), "{word:?} is not in: {said}");
        }
        said
    };
    let good = curve(&S, true);
    let with = |change: &dyn Fn(&mut Curve)| {
        let mut c = good.clone();
        change(&mut c);
        c
    };
    let checked = |c: Curve, words: &[&str]| {
        let said = refused(&c, words);
        assert_eq!(check(&c).unwrap_err().to_string(), said);
        assert_eq!(path(&c).unwrap_err().to_string(), said);
    };
    checked(with(&|c| c.points.clear()), &["two points", "0"]);
    checked(with(&|c| c.points.truncate(1)), &["two points", "1"]);
    let two = with(&|c| {
        c.points.truncate(2);
        c.closed = true;
    });
    checked(two, &["closed", "three points", "2"]);
    let many = |n: usize| {
        with(&|c| c.points = (0..n).map(|k| point([k as f32, 0.0, 0.0], false)).collect())
    };
    checked(many(1025), &["1024", "1025"]);
    check(&many(1024)).unwrap();
    for steps in [0, 65] {
        checked(
            with(&|c| c.steps = steps),
            &["steps", "1 to 64", &steps.to_string()],
        );
    }
    for sides in [2, 65] {
        checked(
            with(&|c| c.sides = sides),
            &["sides", "3 to 64", &sides.to_string()],
        );
    }
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        checked(with(&|c| c.radius = bad), &["radius", "above 0"]);
        checked(
            with(&|c| c.points[2].width = bad),
            &["width at point 3", "above 0"],
        );
    }
    for bad in [f32::NAN, f32::NEG_INFINITY] {
        checked(
            with(&|c| c.points[1].at[2] = bad),
            &["Point 2", "not a number"],
        );
    }
    let same = with(&|c| c.points[3].at = c.points[2].at);
    checked(same, &["Points 3 and 4", "same place"]);
    let round = |closed| {
        with(&|c| {
            c.points[4].at = c.points[0].at;
            c.closed = closed;
        })
    };
    checked(round(true), &["Points 5 and 1", "same place"]);
    check(&round(false)).unwrap();

    // Refused only when the tube is built: its line can be drawn.
    for smooth in [false, true] {
        let back = curve(&[[0.0; 3], [2.0, 0.0, 0.0], [1.0, 0.0, 0.0]], smooth);
        path(&back).unwrap();
        refused(&back, &["straight back on itself", "point 2"]);
    }
    let mut big = many(1024);
    big.points.iter_mut().for_each(|p| p.smooth = true);
    (big.steps, big.sides) = (64, 64);
    refused(&big, &["4190210 faces", "400000"]);
    let huge = with(&|c| {
        c.radius = f32::MAX;
        c.points[1].width = 3.0;
    });
    refused(&huge, &["too large"]);
}

#[test]
fn the_largest_tube_that_may_be_built_is_built_in_good_time() {
    let mut c = curve(&[], true);
    c.points = (0..1024)
        .map(|k| {
            let a = k as f32 * 0.3;
            point([9.0 * a.cos(), k as f32 * 0.2, 9.0 * a.sin()], true)
        })
        .collect();
    // 1023 pieces of 6 steps by 64 sides and the two ends: 392,834 faces.
    (c.steps, c.sides) = (6, 64);
    let start = std::time::Instant::now();
    let mesh = built(&c).unwrap();
    let took = start.elapsed();
    println!("{} faces built in {took:?}", mesh.faces.len());
    assert_eq!(mesh.faces.len(), 392_834);
    assert!(took.as_secs() < 20, "{took:?}");
}
