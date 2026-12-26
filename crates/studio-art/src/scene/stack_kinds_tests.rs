//! Every kind of modifier, and a curve, built by the stack ([`super`]): what it makes of an object in a scene, that
//! the view and the export build the same, that a bake is the export's bytes, and that it is all there again after
//! the project is saved and opened. The geometry of each kind is tested where it is written (`crate::edit`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use super::super::history::History;
use super::super::join;
use super::super::mesh::{Blobs, MeshStep};
use super::super::ops::{Axes, SceneOp, apply};
use super::super::prim::Prim;
use super::super::project::{self, Head};
use super::super::tests::{a_box, built as scene_of, moved, refused, scaled, step, turned};
use super::*;
use crate::edit::EditMesh;
use crate::edit::check::{self, FindingKind};
use crate::edit::curve::CurvePoint;
use crate::edit::ops::Op;

const GO: &dyn Fn() -> bool = &|| true;

fn add(object: ObjectId, shape: Shape) -> SceneOp {
    SceneOp::ModAdd {
        object,
        shape,
        at: None,
    }
}

fn prim(prim: Prim) -> SceneOp {
    SceneOp::AddPrimitive {
        prim,
        name: None,
        parent: None,
    }
}

fn sphere(radius: f32, around: u32, rings: u32) -> SceneOp {
    prim(Prim::Sphere {
        radius,
        around,
        rings,
    })
}

fn head() -> Head {
    Head {
        title: "Kinds".into(),
        studio: "test".into(),
        at: 1_700_000_000_000,
        kept_of: None,
        named_from: None,
    }
}

/// The lowest and highest of what is built of the object, along each axis.
fn bounds(mesh: &EditMesh) -> [[f32; 2]; 3] {
    let mut b = [[f32::INFINITY, f32::NEG_INFINITY]; 3];
    for p in mesh.points.values() {
        for (k, span) in b.iter_mut().enumerate() {
            span[0] = span[0].min(p.at[k]);
            span[1] = span[1].max(p.at[k]);
        }
    }
    b
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn spans(mesh: &EditMesh, want: [[f32; 2]; 3]) {
    let b = bounds(mesh);
    for k in 0..3 {
        assert!(
            near(b[k][0], want[k][0]) && near(b[k][1], want[k][1]),
            "{b:?} is not {want:?}"
        );
    }
}

/// What the mesh holds, counted in its triangles: negative for one that is inside out.
fn volume(mesh: &EditMesh) -> f64 {
    let at = |id| mesh.points[&id].at.map(f64::from);
    let mut six = 0.0;
    for f in mesh.faces.values() {
        let a = at(f.corners[0].point);
        for pair in f.corners[1..].windows(2) {
            let (b, c) = (at(pair[0].point), at(pair[1].point));
            six += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
    }
    six / 6.0
}

/// Whether the mesh is one closed, evenly wound surface: no open edge, none with more than two faces, none wound
/// against its neighbour.
fn closed(mesh: &EditMesh) -> bool {
    let report = check::report(mesh);
    !report.findings.iter().any(|f| {
        matches!(
            f.kind,
            FindingKind::OpenEdges | FindingKind::ForkedEdges | FindingKind::WoundAgainst
        )
    })
}

fn triangles(mesh: &EditMesh) -> usize {
    mesh.faces.values().map(|f| f.corners.len() - 2).sum()
}

/// The object as it is built, which must not have failed; and what every stack owes: the view and the export build
/// the same, the game's file is written, a bake makes the same bytes, twice over, and the project saved and opened
/// has the same scene and writes the same file.
fn sound(ops: Vec<SceneOp>, object: ObjectId) -> (Scene, Arc<EditMesh>) {
    let mut h = History::new();
    for op in ops {
        h.step(op).unwrap();
    }
    let scene = h.scene().clone();
    let view = built(&scene, object, For::View, GO).unwrap();
    assert_eq!(view.failed, None);
    let export = built(&scene, object, For::Export, GO).unwrap();
    assert_eq!(view.mesh, export.mesh, "the view and the export differ");
    assert_eq!(
        view.applied.len(),
        scene.objects[&object].modifiers.len(),
        "every modifier is applied"
    );

    // Only the object itself goes into the file here.
    let alone = scene
        .objects
        .keys()
        .filter(|id| **id != object)
        .fold(scene.clone(), |s, id| {
            step(
                &s,
                SceneOp::Export {
                    objects: vec![*id],
                    exported: false,
                },
            )
        });
    let look = join::look(&alone).unwrap();
    assert!(look.seen.stops.is_empty(), "{:?}", look.seen.stops);
    let file = look.bytes.expect("the game's file is written");

    let baked = step(&alone, SceneOp::ModBake { object });
    assert!(baked.objects[&object].modifiers.is_empty() && baked.objects[&object].curve.is_none());
    assert_eq!(
        baked
            .mesh(baked.objects[&object].mesh.unwrap())
            .unwrap()
            .bytes,
        file
    );
    let again = step(&alone, SceneOp::ModBake { object });
    assert_eq!(again, baked, "a second bake of the same scene differs");
    assert_eq!(join::look(&baked).unwrap().bytes, Some(Arc::clone(&file)));

    let bytes = project::whole(&head(), &h).unwrap();
    let read = project::read(&bytes).unwrap();
    assert!(read.unread.is_none());
    let opened = History::from_log(read.log, read.blobs).unwrap();
    assert_eq!(
        opened.scene(),
        &scene,
        "the scene opened is not the scene saved"
    );
    assert_eq!(
        key(opened.scene(), object, For::Export),
        key(&scene, object, For::Export)
    );
    assert_eq!(
        built(opened.scene(), object, For::Export, GO).unwrap().mesh,
        export.mesh
    );
    assert_eq!(project::whole(&head(), &opened).unwrap(), bytes);
    (scene, export.mesh)
}

fn failed(scene: &Scene, object: ObjectId) -> Line {
    built(scene, object, For::View, GO)
        .unwrap()
        .failed
        .expect("a modifier fails")
}

#[test]
fn an_array_lays_copies_in_a_row_and_joins_those_that_touch() {
    let array = |offset, weld| Shape::Array {
        count: 3,
        offset,
        weld,
    };
    // Apart: three boxes.
    let (_, apart) = sound(
        vec![a_box([1.0; 3]), add(0, array([2.0, 0.0, 0.0], 0.0))],
        0,
    );
    spans(&apart, [[-0.5, 4.5], [-0.5, 0.5], [-0.5, 0.5]]);
    assert_eq!((apart.points.len(), triangles(&apart)), (24, 36));
    // Side by side with nothing joined: every copy keeps its own points.
    let (_, loose) = sound(
        vec![a_box([1.0; 3]), add(0, array([1.0, 0.0, 0.0], 0.0))],
        0,
    );
    spans(&loose, [[-0.5, 2.5], [-0.5, 0.5], [-0.5, 0.5]]);
    assert_eq!(loose.points.len(), 24);
    // Joined: the points where two copies touch are one.
    let (_, joined) = sound(
        vec![a_box([1.0; 3]), add(0, array([1.0, 0.0, 0.0], 0.001))],
        0,
    );
    spans(&joined, [[-0.5, 2.5], [-0.5, 0.5], [-0.5, 0.5]]);
    assert_eq!(joined.points.len(), 16);
    // One copy is the mesh as it is.
    let (s, one) = sound(
        vec![
            a_box([1.0; 3]),
            add(
                0,
                Shape::Array {
                    count: 1,
                    offset: [0.0; 3],
                    weld: 0.0,
                },
            ),
        ],
        0,
    );
    assert_eq!(one.faces.len(), 6);

    // More than the studio builds is refused with the number, before a copy is made.
    let much = step(&s, sphere(1.0, 64, 32));
    let much = step(
        &much,
        add(
            1,
            Shape::Array {
                count: 1000,
                offset: [3.0, 0.0, 0.0],
                weld: 0.0,
            },
        ),
    );
    let no = failed(&much, 1);
    assert_eq!(no.modifier, Some(0));
    assert!(
        no.text.contains("faces") || no.text.contains("triangles"),
        "{}",
        no.text
    );
    assert!(no.text.chars().any(|c| c.is_ascii_digit()), "{}", no.text);
    for (count, offset, words) in [
        (0, [1.0, 0.0, 0.0], "1 to 1000 copies"),
        (1001, [1.0, 0.0, 0.0], "1 to 1000 copies"),
        (2, [0.0; 3], "would lie in each other"),
        (2, [f32::NAN, 0.0, 0.0], "three numbers"),
    ] {
        let said = refused(
            &s,
            add(
                0,
                Shape::Array {
                    count,
                    offset,
                    weld: 0.0,
                },
            ),
        );
        assert!(said.contains(words), "{said}");
    }
}

#[test]
fn the_order_of_two_modifiers_is_the_order_they_are_built_in() {
    let array = Shape::Array {
        count: 2,
        offset: [2.0, 0.0, 0.0],
        weld: 0.0,
    };
    let mirror = Shape::Mirror {
        axis: 0,
        at: 2.0,
        weld: 0.0,
    };
    let (s, first) = sound(
        vec![
            a_box([1.0; 3]),
            add(0, array.clone()),
            add(0, mirror.clone()),
        ],
        0,
    );
    // Two boxes to 2.5, mirrored at 2: to -0.5 on the one side, 4.5 on the other.
    spans(&first, [[-0.5, 4.5], [-0.5, 0.5], [-0.5, 0.5]]);
    assert_eq!(triangles(&first), 48);
    let (_, second) = sound(vec![a_box([1.0; 3]), add(0, mirror), add(0, array)], 0);
    // Mirrored first: a box at 4, then both again two further on.
    spans(&second, [[-0.5, 6.5], [-0.5, 0.5], [-0.5, 0.5]]);
    assert_ne!(first, second);
    // Moved in the stack, it is the other one.
    let other = step(
        &s,
        SceneOp::ModMove {
            object: 0,
            modifier: 1,
            to: 0,
        },
    );
    assert_eq!(built(&other, 0, For::Export, GO).unwrap().mesh, second);
}

#[test]
fn a_bevel_a_rounding_a_shell_and_triangles_keep_the_surface_closed() {
    // Every edge of a box is sharper than 30 degrees: all twelve are bevelled, and the box is as large as it was.
    let (s, bevelled) = sound(
        vec![
            a_box([1.0; 3]),
            add(
                0,
                Shape::Bevel {
                    angle: 30.0,
                    width: 0.1,
                    segments: 1,
                },
            ),
        ],
        0,
    );
    spans(&bevelled, [[-0.5, 0.5]; 3]);
    assert!(closed(&bevelled));
    assert_eq!(
        bevelled.faces.len(),
        6 + 12 + 8,
        "six faces, twelve edges, eight corners"
    );
    assert!(
        volume(&bevelled) < 1.0 && volume(&bevelled) > 0.9,
        "{}",
        volume(&bevelled)
    );
    // No edge is sharper than 100 degrees: nothing is bevelled, and the modifier says so or leaves the box.
    let flat = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: Shape::Bevel {
                angle: 100.0,
                width: 0.1,
                segments: 1,
            },
        },
    );
    assert_eq!(built(&flat, 0, For::View, GO).unwrap().mesh.faces.len(), 6);
    // Wider than the faces are: said where it is built, and the export stops.
    let wide = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: Shape::Bevel {
                angle: 30.0,
                width: 0.8,
                segments: 1,
            },
        },
    );
    let no = failed(&wide, 0);
    assert_eq!(no.modifier, Some(0));
    assert!(join::look(&wide).unwrap().bytes.is_none());

    // Rounded as it is cut. A box's edges are all hard and stay where they are: the modifier says so.
    let rounded = |levels| Shape::Subdivide {
        levels,
        smooth: true,
    };
    let (s, cut) = sound(vec![a_box([1.0; 3]), add(0, rounded(2))], 0);
    assert_eq!(cut.faces.len(), 96);
    spans(&cut, [[-0.5, 0.5]; 3]);
    let said = built(&s, 0, For::View, GO).unwrap().notes;
    assert!(
        (said.iter()).any(|n| n.modifier == Some(0) && n.text.starts_with("Every edge is hard")),
        "{said:?}"
    );
    // With its edges made soft, the same modifier rounds it: the corners come in, the surface stays closed.
    let plain = scene_of(vec![a_box([1.0; 3])]);
    let mesh = plain.mesh(0).unwrap().source().unwrap();
    let mut edges: Vec<[u32; 2]> = (mesh.faces.values())
        .flat_map(|f| {
            (0..f.corners.len()).map(|k| {
                let (a, b) = (
                    f.corners[k].point,
                    f.corners[(k + 1) % f.corners.len()].point,
                );
                [a.min(b), a.max(b)]
            })
        })
        .collect();
    edges.sort_unstable();
    edges.dedup();
    assert_eq!(edges.len(), 12);
    let soft = SceneOp::Mesh {
        object: 0,
        step: MeshStep::Edit {
            op: Op::Edges { edges, hard: false },
        },
    };
    let (_, round) = sound(vec![a_box([1.0; 3]), soft, add(0, rounded(2))], 0);
    assert_eq!(round.faces.len(), 96);
    assert!(closed(&round));
    let b = bounds(&round);
    assert!(b[0][1] < 0.5 && b[0][1] > 0.3, "{b:?}");
    assert!(
        volume(&round) < 0.6 && volume(&round) > 0.3,
        "{}",
        volume(&round)
    );

    // A plane given a thickness is a closed slab of that thickness.
    let (_, slab) = sound(
        vec![
            prim(Prim::Plane {
                size: [1.0, 1.0],
                squares: [2, 2],
            }),
            add(
                0,
                Shape::Solidify {
                    thickness: 0.2,
                    offset: 0.0,
                },
            ),
        ],
        0,
    );
    assert!(closed(&slab));
    spans(&slab, [[-0.5, 0.5], [-0.1, 0.1], [-0.5, 0.5]]);
    assert!(
        (volume(&slab).abs() - 0.2).abs() < 1e-5,
        "{}",
        volume(&slab)
    );
    assert!(volume(&slab) > 0.0, "the slab is inside out");

    // Triangles only, and as many as the file would hold of the faces.
    let (_, cut) = sound(vec![a_box([1.0; 3]), add(0, Shape::Triangulate)], 0);
    assert_eq!(cut.faces.len(), 12);
    assert!(cut.faces.values().all(|f| f.corners.len() == 3));
    assert!(closed(&cut));
    assert!((volume(&cut) - 1.0).abs() < 1e-6);
}

#[test]
fn a_decimation_keeps_the_share_asked_for_and_stays_within_its_distance() {
    let ball = sphere(1.0, 32, 16);
    let whole = {
        let s = scene_of(vec![ball.clone()]);
        triangles(&built(&s, 0, For::View, GO).unwrap().mesh)
    };
    let (s, half) = sound(
        vec![
            ball.clone(),
            add(
                0,
                Shape::Decimate {
                    keep: 0.5,
                    tolerance: 0.0,
                },
            ),
        ],
        0,
    );
    let left = triangles(&half);
    assert!(left < whole && left * 2 >= whole - 2, "{left} of {whole}");
    assert!(closed(&half));
    assert!(volume(&half) > 3.5, "{}", volume(&half));
    // A distance the surface may not leave: fewer triangles go, and no point strays farther from the ball.
    let held = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: Shape::Decimate {
                keep: 0.05,
                tolerance: 0.01,
            },
        },
    );
    let made = built(&held, 0, For::View, GO).unwrap();
    assert_eq!(made.failed, None);
    assert!(triangles(&made.mesh) < whole);
    for p in made.mesh.points.values() {
        let r = p.at.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((r - 1.0).abs() <= 0.011, "a point at {r}");
    }
    // Everything kept: the mesh as it is.
    let all = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: Shape::Decimate {
                keep: 1.0,
                tolerance: 0.0,
            },
        },
    );
    assert_eq!(
        triangles(&built(&all, 0, For::View, GO).unwrap().mesh),
        whole
    );
    for (keep, tolerance) in [(0.0, 0.0), (1.5, 0.0), (0.5, -1.0), (f32::NAN, 0.0)] {
        let said = refused(&s, add(0, Shape::Decimate { keep, tolerance }));
        assert!(said.contains("keep") || said.contains("distance"), "{said}");
    }
}

fn boolean(with: ObjectId, how: How) -> Shape {
    Shape::Boolean { with, how }
}

#[test]
fn a_boolean_is_built_where_the_two_objects_stand_and_follows_them() {
    let two = vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        moved(&[1], [0.5, 0.5, 0.5]),
    ];
    let with = |how| {
        let mut ops = two.clone();
        ops.push(add(0, boolean(1, how)));
        sound(ops, 0)
    };
    // The corner they share is an eighth of each.
    let (s, cut) = with(How::Difference);
    assert!(closed(&cut));
    assert!((volume(&cut) - 0.875).abs() < 1e-5, "{}", volume(&cut));
    spans(&cut, [[-0.5, 0.5]; 3]);
    let (_, both) = with(How::Union);
    assert!(
        closed(&both) && (volume(&both) - 1.875).abs() < 1e-5,
        "{}",
        volume(&both)
    );
    spans(&both, [[-0.5, 1.0]; 3]);
    let (_, shared) = with(How::Intersect);
    assert!(
        closed(&shared) && (volume(&shared) - 0.125).abs() < 1e-5,
        "{}",
        volume(&shared)
    );
    spans(&shared, [[0.0, 0.5]; 3]);

    // The other object moved: less is cut away. Both moved alike: the same as before, to the bit.
    let less = step(&s, moved(&[1], [0.25, 0.0, 0.0]));
    let made = built(&less, 0, For::Export, GO).unwrap();
    assert_eq!(made.failed, None);
    assert!(
        (volume(&made.mesh) - (1.0 - 0.0625)).abs() < 1e-5,
        "{}",
        volume(&made.mesh)
    );
    let alike = step(&s, moved(&[0, 1], [3.0, -2.0, 7.0]));
    assert_eq!(built(&alike, 0, For::Export, GO).unwrap().mesh, cut);
    assert_eq!(key(&alike, 0, For::Export), key(&s, 0, For::Export));

    // The object turned and the other with it; then the object alone scaled along one axis.
    let turned_both = step(&s, turned(&[0, 1], [0.0, 90.0, 0.0], Axes::World));
    let made = built(&turned_both, 0, For::Export, GO).unwrap();
    assert_eq!(made.failed, None);
    assert!(
        closed(&made.mesh) && (volume(&made.mesh) - 0.875).abs() < 1e-4,
        "{}",
        volume(&made.mesh)
    );

    // A mirrored other object (scaled by -1 on one axis) is still the same solid: the cut is the same size.
    let mirrored = step(&s, scaled(&[1], [-1.0, 1.0, 1.0], Axes::Local));
    let made = built(&mirrored, 0, For::Export, GO).unwrap();
    assert_eq!(made.failed, None, "a mirrored operand");
    assert!(
        closed(&made.mesh) && (volume(&made.mesh) - 0.875).abs() < 1e-4,
        "{}",
        volume(&made.mesh)
    );
    // The object itself mirrored: built in its own space, the same again.
    let self_mirrored = step(&s, scaled(&[0], [1.0, -1.0, 1.0], Axes::Local));
    let made = built(&self_mirrored, 0, For::Export, GO).unwrap();
    assert_eq!(made.failed, None, "a mirrored object");
    assert!(
        closed(&made.mesh) && (volume(&made.mesh).abs() - 0.875).abs() < 1e-4,
        "{}",
        volume(&made.mesh)
    );

    // The other object has modifiers of its own: it is taken as they build it for the same purpose.
    let stacked = step(
        &s,
        add(
            1,
            Shape::Array {
                count: 2,
                offset: [-1.25, 0.0, 0.0],
                weld: 0.0,
            },
        ),
    );
    let made = built(&stacked, 0, For::Export, GO).unwrap();
    assert_eq!(made.failed, None);
    // The copy cuts a quarter by a half by a half out of the other side.
    assert!(
        (volume(&made.mesh) - 0.8125).abs() < 1e-4,
        "{}",
        volume(&made.mesh)
    );
}

#[test]
fn a_boolean_that_cannot_be_says_why_and_leaves_the_rest_as_it_is() {
    let s = scene_of(vec![
        a_box([1.0; 3]),
        prim(Prim::Plane {
            size: [1.0, 1.0],
            squares: [1, 1],
        }),
        a_box([1.0; 3]),
        moved(&[2], [5.0, 0.0, 0.0]),
    ]);
    // With itself: refused as a step.
    let said = refused(&s, add(0, boolean(0, How::Union)));
    assert!(said.contains("another object, not its own"), "{said}");
    // With an object that is not there.
    let said = refused(&s, add(0, boolean(9, How::Union)));
    assert!(said.contains("9"), "{said}");

    // With a surface that is open: the step is made, and the modifier says what is wrong with which mesh.
    let open = step(&s, add(0, boolean(1, How::Difference)));
    let no = failed(&open, 0);
    assert_eq!(no.modifier, Some(0));
    assert!(no.text.contains("open"), "{}", no.text);
    assert_eq!(
        built(&open, 0, For::View, GO).unwrap().mesh.faces.len(),
        6,
        "the box as it is"
    );
    let look = join::look(&open).unwrap();
    assert!(look.bytes.is_none());
    assert!(
        look.seen
            .stops
            .iter()
            .any(|s| s.starts_with("Boolean of \"Box\" cannot be built")),
        "{:?}",
        look.seen.stops
    );
    assert!(refused(&open, SceneOp::ModBake { object: 0 }).contains("cannot be built"));

    // What both hold, of two that do not touch: nothing would be left.
    let apart = step(&s, add(0, boolean(2, How::Intersect)));
    let no = failed(&apart, 0);
    assert!(
        no.text.contains("Nothing") || no.text.contains("nothing"),
        "{}",
        no.text
    );
    // Moved onto it, the same modifier builds.
    let onto = step(&apart, moved(&[2], [-4.5, 0.0, 0.0]));
    let made = built(&onto, 0, For::View, GO).unwrap();
    assert_eq!(made.failed, None);
    assert!(
        (volume(&made.mesh) - 0.5).abs() < 1e-5,
        "{}",
        volume(&made.mesh)
    );
}

fn grid_box() -> Vec<SceneOp> {
    vec![
        a_box([1.0, 2.0, 1.0]),
        add(
            0,
            Shape::Subdivide {
                levels: 2,
                smooth: false,
            },
        ),
    ]
}

fn bend(how: Bend, amount: f32) -> Shape {
    Shape::Deform {
        how,
        axis: 1,
        amount,
        from: 0.0,
        to: 1.0,
    }
}

#[test]
fn a_deform_bends_the_whole_mesh_along_its_axis() {
    let with = |shape| {
        let mut ops = grid_box();
        ops.push(add(0, shape));
        sound(ops, 0)
    };
    // Half as wide at the far end, as wide as it was at the near one.
    let (s, taper) = with(bend(Bend::Taper, 0.5));
    let wide = |mesh: &EditMesh, y: f32| {
        (mesh.points.values())
            .filter(|p| near(p.at[1], y))
            .map(|p| p.at[0].abs())
            .fold(0.0, f32::max)
    };
    assert!(
        near(wide(&taper, -1.0), 0.5) && near(wide(&taper, 1.0), 0.25),
        "{:?}",
        bounds(&taper)
    );
    assert!(closed(&taper));
    // Turned about the axis by a quarter from end to end: as high as it was, and it holds as much.
    let (_, twist) = with(bend(Bend::Twist, 90.0));
    let b = bounds(&twist);
    assert!(near(b[1][0], -1.0) && near(b[1][1], 1.0), "{b:?}");
    assert!(closed(&twist));
    assert_ne!(twist, taper);
    // Twice as long, and thinner so that it holds as much.
    let (_, stretch) = with(bend(Bend::Stretch, 2.0));
    let b = bounds(&stretch);
    assert!(near(b[1][1] - b[1][0], 4.0), "{b:?}");
    assert!(
        (volume(&stretch) - 2.0).abs() < 0.02,
        "{}",
        volume(&stretch)
    );
    // Bent round by a half turn: no longer straight, and still closed.
    let (_, round) = with(bend(Bend::Bend, 180.0));
    assert!(closed(&round));
    let b = bounds(&round);
    assert!(b[1][1] - b[1][0] < 2.0 - 1e-3, "{b:?}");

    // By nothing, the mesh is as it was.
    let none = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 1,
            shape: bend(Bend::Twist, 0.0),
        },
    );
    let plain = scene_of(grid_box());
    let (a, b) = (
        built(&none, 0, For::View, GO).unwrap(),
        built(&plain, 0, For::View, GO).unwrap(),
    );
    assert_eq!(a.failed, None);
    for (id, p) in &a.mesh.points {
        let q = &b.mesh.points[id];
        assert!((0..3).all(|k| near(p.at[k], q.at[k])), "{p:?} {q:?}");
    }

    for (shape, words) in [
        (bend(Bend::Taper, 0.0), "above 0"),
        (bend(Bend::Stretch, -1.0), "above 0"),
        (bend(Bend::Bend, 400.0), "360 degrees"),
        (
            Shape::Deform {
                how: Bend::Twist,
                axis: 3,
                amount: 10.0,
                from: 0.0,
                to: 1.0,
            },
            "X, Y or Z",
        ),
        (
            Shape::Deform {
                how: Bend::Twist,
                axis: 1,
                amount: 10.0,
                from: 0.6,
                to: 0.4,
            },
            "the first below",
        ),
        (bend(Bend::Twist, f32::INFINITY), "must be a number"),
    ] {
        let said = refused(&s, add(0, shape));
        assert!(said.contains(words), "{said}");
    }
}

fn wrap(onto: ObjectId, offset: f32, reach: f32) -> Shape {
    Shape::Shrinkwrap {
        onto,
        offset,
        reach,
    }
}

#[test]
fn a_shrinkwrap_lays_the_points_onto_the_other_object_where_it_stands() {
    let radius = |mesh: &EditMesh, about: [f32; 3]| {
        let rs: Vec<f32> = (mesh.points.values())
            .map(|p| {
                (0..3)
                    .map(|k| (p.at[k] - about[k]).powi(2))
                    .sum::<f32>()
                    .sqrt()
            })
            .collect();
        [
            rs.iter().copied().fold(f32::INFINITY, f32::min),
            rs.iter().copied().fold(f32::NEG_INFINITY, f32::max),
        ]
    };
    let ops = vec![
        a_box([1.0; 3]),
        sphere(2.0, 48, 24),
        add(0, wrap(1, 0.0, 0.0)),
    ];
    let (s, on) = sound(ops, 0);
    // Every point of the box lies on the ball: between the middle of its flattest face and its points.
    let [lo, hi] = radius(&on, [0.0; 3]);
    assert!(lo > 1.97 && hi < 2.0 + 1e-4, "{lo} to {hi}");
    assert_eq!(on.faces.len(), 6);
    // Held off the surface by a distance.
    let off = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: wrap(1, 0.5, 0.0),
        },
    );
    let [lo, hi] = radius(&built(&off, 0, For::View, GO).unwrap().mesh, [0.0; 3]);
    assert!(lo > 2.45 && hi < 2.5 + 1e-3, "{lo} to {hi}");
    // Points farther from it than the reach stay where they are.
    let short = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: wrap(1, 0.0, 0.1),
        },
    );
    let made = built(&short, 0, For::View, GO).unwrap();
    assert_eq!(made.failed, None);
    spans(&made.mesh, [[-0.5, 0.5]; 3]);

    // The ball moved: the points follow it, in the box's own space.
    let far = step(&s, moved(&[1], [1.0, 0.0, 0.0]));
    let [lo, hi] = radius(
        &built(&far, 0, For::View, GO).unwrap().mesh,
        [1.0, 0.0, 0.0],
    );
    assert!(lo > 1.97 && hi < 2.0 + 1e-4, "{lo} to {hi}");
    // The box itself moved and mirrored: still on the ball, as seen from the box.
    let own = step(&s, moved(&[0], [0.0, 0.5, 0.0]));
    let own = step(&own, scaled(&[0], [-1.0, 1.0, 1.0], Axes::Local));
    let made = built(&own, 0, For::View, GO).unwrap();
    assert_eq!(made.failed, None);
    let [lo, hi] = radius(&made.mesh, [0.0, -0.5, 0.0]);
    assert!(lo > 1.97 && hi < 2.0 + 1e-4, "{lo} to {hi}");

    // Without the object it names: said by the modifier, the box as it is, the export stopped.
    let gone = step(&s, SceneOp::Remove { objects: vec![1] });
    let no = failed(&gone, 0);
    assert!(no.text.contains("no longer in the scene"), "{}", no.text);
    spans(
        &built(&gone, 0, For::View, GO).unwrap().mesh,
        [[-0.5, 0.5]; 3],
    );
    assert!(join::look(&gone).unwrap().bytes.is_none());
    let s = step(
        &s,
        SceneOp::AddGroup {
            name: "Parts".into(),
            parent: None,
        },
    );
    for (shape, words) in [
        (wrap(0, 0.0, 0.0), "another object, not its own"),
        // A group has nothing to lie on.
        (
            wrap(2, 0.0, 0.0),
            "has no mesh: it only holds other objects",
        ),
        (wrap(1, f32::NAN, 0.0), "is a number"),
        (wrap(1, 0.0, -1.0), "0 or more"),
    ] {
        let said = refused(&s, add(0, shape));
        assert!(said.contains(words), "{said}");
    }
}

fn line() -> Curve {
    let at = |x: f32, y: f32| CurvePoint {
        at: [x, y, 0.0],
        smooth: true,
        width: 1.0,
    };
    Curve {
        points: vec![at(-1.0, 0.0), at(0.0, 0.5), at(1.0, 0.0)],
        closed: false,
        steps: 6,
        radius: 0.1,
        sides: 8,
        caps: true,
    }
}

fn curve(curve: Curve) -> SceneOp {
    SceneOp::CurveAdd {
        curve,
        name: None,
        parent: None,
    }
}

#[test]
fn a_curve_is_an_object_of_its_own_that_stays_a_curve_until_it_is_turned_into_a_mesh() {
    let mut h = History::new();
    h.step(curve(line())).unwrap();
    assert_eq!(h.steps().0.last().unwrap(), "Added: Curve of 3 points");
    let s = h.scene().clone();
    let o = &s.objects[&0];
    assert_eq!(
        (o.name.as_str(), o.mesh, o.curve.as_ref()),
        ("Curve", None, Some(&line()))
    );
    assert!(is_built(&s, 0));
    s.check().unwrap();

    // Built as a tube round the line, closed at its ends; written to the game's file as it is.
    let (_, tube) = sound(vec![curve(line())], 0);
    assert!(closed(&tube));
    assert!(volume(&tube) > 0.0);
    let b = bounds(&tube);
    assert!(
        b[0][0] < -1.0 + 0.11 && b[0][1] > 1.0 - 0.11 && near(b[2][1], 0.1),
        "{b:?}"
    );

    // Its numbers are changed as a step, and the tube follows.
    let mut wider = line();
    wider.radius = 0.2;
    wider.points[1].at = [0.0, 1.0, 0.0];
    h.step(SceneOp::CurveSet {
        object: 0,
        curve: wider.clone(),
    })
    .unwrap();
    assert_eq!(h.steps().0.last().unwrap(), "Curve \"Curve\" changed");
    let after = built(h.scene(), 0, For::View, GO).unwrap();
    assert!(near(bounds(&after.mesh)[2][1], 0.2));
    assert_ne!(key(h.scene(), 0, For::View), key(&s, 0, For::View));

    // Saved and opened, it is a curve still, with the numbers it had: changed again, not a mesh to be mended.
    let bytes = project::whole(&head(), &h).unwrap();
    let read = project::read(&bytes).unwrap();
    let mut opened = History::from_log(read.log, read.blobs).unwrap();
    assert_eq!(opened.scene(), h.scene());
    assert_eq!(opened.scene().objects[&0].curve.as_ref(), Some(&wider));
    let mut closed_line = wider.clone();
    closed_line.closed = true;
    closed_line.caps = false;
    opened
        .step(SceneOp::CurveSet {
            object: 0,
            curve: closed_line.clone(),
        })
        .unwrap();
    let ring = built(opened.scene(), 0, For::View, GO).unwrap();
    assert_eq!(ring.failed, None);
    assert!(closed(&ring.mesh), "a closed line makes a closed ring");

    // Modifiers build on the tube like on a mesh.
    opened
        .step(add(
            0,
            Shape::Mirror {
                axis: 1,
                at: -1.0,
                weld: 0.0,
            },
        ))
        .unwrap();
    let both = built(opened.scene(), 0, For::Export, GO).unwrap();
    assert_eq!(both.failed, None);
    assert_eq!(both.mesh.faces.len(), ring.mesh.faces.len() * 2);
    let file = join::look(opened.scene()).unwrap();
    assert!(file.seen.stops.is_empty(), "{:?}", file.seen.stops);

    // Turned into a mesh: one step that says so, the file's bytes the same, and from then on edited as a mesh.
    let before = opened.scene().clone();
    let made = apply(&before, &SceneOp::ModBake { object: 0 }, &Blobs::new()).unwrap();
    assert!(
        (made.notes.iter()).any(|n| n.starts_with("The curve and 1 modifier are a mesh of ")),
        "{:?}",
        made.notes
    );
    opened.step(SceneOp::ModBake { object: 0 }).unwrap();
    assert_eq!(
        opened.steps().0.last().unwrap(),
        "\"Curve\" turned into a mesh"
    );
    let now = opened.scene();
    let o = &now.objects[&0];
    assert!(o.curve.is_none() && o.modifiers.is_empty());
    assert_eq!(
        Some(now.mesh(o.mesh.unwrap()).unwrap().bytes.clone()),
        file.bytes
    );
    now.check().unwrap();
    let said = refused(
        now,
        SceneOp::CurveSet {
            object: 0,
            curve: line(),
        },
    );
    assert!(
        said.contains("not a curve") || said.contains("no curve"),
        "{said}"
    );
    let mesh = now.mesh(o.mesh.unwrap()).unwrap().source().unwrap();
    let (first, faces) = (*mesh.faces.keys().next().unwrap(), mesh.faces.len());
    opened
        .step(SceneOp::Mesh {
            object: 0,
            step: MeshStep::Edit {
                op: Op::Delete { faces: vec![first] },
            },
        })
        .unwrap();
    let o = &opened.scene().objects[&0];
    let left = opened.scene().mesh(o.mesh.unwrap()).unwrap();
    assert_eq!(left.source().unwrap().faces.len(), faces - 1);
    // Undone twice: the curve is back, with its modifier.
    assert!(opened.undo().unwrap());
    assert!(opened.undo().unwrap());
    assert_eq!(opened.scene(), &before);
    assert_eq!(
        opened.scene().objects[&0].curve.as_ref(),
        Some(&closed_line)
    );
}

#[test]
fn a_curve_that_cannot_be_and_a_mesh_step_on_a_curve_are_refused_in_words() {
    let s = scene_of(vec![curve(line()), a_box([1.0; 3])]);
    let with = |change: &dyn Fn(&mut Curve)| {
        let mut c = line();
        change(&mut c);
        c
    };
    for (bad, words) in [
        (with(&|c| c.points.truncate(1)), "two"),
        (with(&|c| c.radius = 0.0), "radius"),
        (with(&|c| c.sides = 2), "sides"),
        (with(&|c| c.steps = 0), "64"),
        (with(&|c| c.points[0].at[0] = f32::NAN), "number"),
        (with(&|c| c.points[1].at = c.points[0].at), "same place"),
    ] {
        let said = refused(&s, curve(bad.clone()));
        assert!(said.contains(words), "{said}");
        let said = refused(
            &s,
            SceneOp::CurveSet {
                object: 0,
                curve: bad,
            },
        );
        assert!(said.contains(words), "{said}");
    }
    // The numbers it has already are no step.
    let said = refused(
        &s,
        SceneOp::CurveSet {
            object: 0,
            curve: line(),
        },
    );
    assert!(said.contains("already"), "{said}");
    // A mesh has no curve to set, and a curve no points to edit.
    let said = refused(
        &s,
        SceneOp::CurveSet {
            object: 1,
            curve: line(),
        },
    );
    assert!(said.contains("\"Box\" is no curve"), "{said}");
    let said = refused(
        &s,
        SceneOp::Mesh {
            object: 0,
            step: MeshStep::Edit {
                op: Op::Delete { faces: vec![0] },
            },
        },
    );
    assert!(
        said.contains("is a curve") && said.contains("turn it into a mesh first"),
        "{said}"
    );
    // A curve is an operand like a mesh: a box cut by the tube.
    let cut = step(
        &s,
        add(
            1,
            Shape::Boolean {
                with: 0,
                how: How::Difference,
            },
        ),
    );
    let made = built(&cut, 1, For::View, GO).unwrap();
    assert_eq!(made.failed, None);
    assert!(
        closed(&made.mesh) && volume(&made.mesh) < 1.0,
        "{}",
        volume(&made.mesh)
    );
}
