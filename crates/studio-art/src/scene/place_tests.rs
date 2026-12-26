//! An object's place and pose ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

fn near(a: [f64; 3], b: [f64; 3]) {
    assert!(
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5),
        "{a:?}, not {b:?}"
    );
}

fn same_pose(a: &Pose, b: &Pose) {
    for i in 0..3 {
        for k in 0..4 {
            assert!((a[i][k] - b[i][k]).abs() < 1e-5, "{a:?}\n not {b:?}");
        }
    }
}

fn place(moved: [f32; 3], degrees: [f32; 3], scaled: [f32; 3], pivot: [f32; 3]) -> Place {
    Place {
        moved,
        turned: turned_by(degrees),
        scaled,
        pivot,
    }
}

#[test]
fn a_place_moves_turns_and_scales_about_its_pivot() {
    // Where nothing was done, a point stays where it is.
    near(
        point(&Place::START.pose(), [1.0, 2.0, 3.0]),
        [1.0, 2.0, 3.0],
    );
    // A quarter turn about Y takes +X to -Z and +Z to +X.
    let quarter = place([0.0; 3], [0.0, 90.0, 0.0], [1.0; 3], [0.0; 3]);
    near(point(&quarter.pose(), [1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]);
    near(point(&quarter.pose(), [0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
    // About a pivot: the pivot itself only moves, and a point beside it turns about it.
    let about = place(
        [10.0, 0.0, 0.0],
        [0.0, 90.0, 0.0],
        [2.0, 2.0, 2.0],
        [1.0, 0.0, 0.0],
    );
    near(point(&about.pose(), [1.0, 0.0, 0.0]), [11.0, 0.0, 0.0]);
    near(point(&about.pose(), [2.0, 0.0, 0.0]), [11.0, 0.0, -2.0]);
    // Scaled first, then turned: a scale is along the object's own axes.
    let both = place([0.0; 3], [0.0, 0.0, 90.0], [3.0, 1.0, 1.0], [0.0; 3]);
    near(point(&both.pose(), [1.0, 0.0, 0.0]), [0.0, 3.0, 0.0]);
    // X, then Y, then Z, each about the axes of the space the object hangs in.
    let xyz = place([0.0; 3], [90.0, 90.0, 0.0], [1.0; 3], [0.0; 3]);
    near(point(&xyz.pose(), [0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]);
}

#[test]
fn degrees_and_a_turn_say_the_same_thing_both_ways() {
    for degrees in [
        [0.0, 0.0, 0.0],
        [30.0, 0.0, 0.0],
        [0.0, -45.0, 0.0],
        [0.0, 0.0, 170.0],
        [10.0, 20.0, 30.0],
        [-100.0, 60.0, -20.0],
        [179.0, -89.0, 1.0],
    ] {
        let q = turned_by(degrees);
        let back_again = turned_by(degrees_of(q));
        same_pose(
            &place([0.0; 3], degrees, [1.0; 3], [0.0; 3]).pose(),
            &Place {
                turned: back_again,
                ..Place::START
            }
            .pose(),
        );
        let said = degrees_of(q);
        assert!(
            (0..3).all(|k| (said[k] - degrees[k]).abs() < 1e-2),
            "{said:?}, not {degrees:?}"
        );
    }
    // A quarter turn about Y: X and Z are one axis there, and the turn is still the same turn.
    for degrees in [[20.0, 90.0, 50.0], [20.0, -90.0, 50.0]] {
        let q = turned_by(degrees);
        let said = degrees_of(q);
        assert_eq!((said[1], said[2]), (degrees[1], 0.0));
        same_pose(
            &Place {
                turned: q,
                ..Place::START
            }
            .pose(),
            &Place {
                turned: turned_by(said),
                ..Place::START
            }
            .pose(),
        );
    }
    assert_eq!(degrees_of(turned_by([0.0, 90.0, 0.0])), [0.0, 90.0, 0.0]);
}

#[test]
fn a_pose_is_taken_back_and_put_under_another() {
    let a = place(
        [1.0, 2.0, 3.0],
        [10.0, 20.0, 30.0],
        [2.0, 3.0, 4.0],
        [0.5, 0.0, -1.0],
    )
    .pose();
    let b = place(
        [-4.0, 0.0, 1.0],
        [0.0, 75.0, 0.0],
        [1.0, 1.0, 0.5],
        [0.0; 3],
    )
    .pose();
    same_pose(&under(&a, &back(&a).unwrap()), &SAME);
    same_pose(&under(&back(&a).unwrap(), &a), &SAME);
    // What stands at b under something at a: b first, then a.
    let p = [0.3, -2.0, 5.0];
    near(point(&under(&a, &b), p), point(&a, point(&b, p)));
    assert!((volume(&a) - 24.0).abs() < 1e-4);
    assert!(volume(&place([0.0; 3], [0.0; 3], [-1.0, 1.0, 1.0], [0.0; 3]).pose()) < 0.0);
    // Pressed flat, nothing takes it back.
    let flat = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    assert_eq!(back(&flat), None);
    near(direction(&a, [0.0; 3]), [0.0; 3]);
}

#[test]
fn a_pose_that_is_a_place_is_read_back_as_one_about_any_pivot() {
    let was = place(
        [1.0, 2.0, 3.0],
        [10.0, 20.0, 30.0],
        [2.0, 3.0, 4.0],
        [0.5, 0.0, -1.0],
    );
    let read = placed(&was.pose(), was.pivot, &was).unwrap();
    same_pose(&read.pose(), &was.pose());
    for k in 0..3 {
        assert!((read.moved[k] - was.moved[k]).abs() < 1e-5);
        assert!((read.scaled[k] - was.scaled[k]).abs() < 1e-5);
    }
    for k in 0..4 {
        assert!((read.turned[k] - was.turned[k]).abs() < 1e-6);
    }
    // Another pivot: other numbers, the same pose. The object does not move.
    let moved = was.about([7.0, -3.0, 2.0]).unwrap();
    assert_eq!(moved.pivot, [7.0, -3.0, 2.0]);
    assert!(moved.moved != was.moved);
    same_pose(&moved.pose(), &was.pose());
    // A mirror is a scale below 0 along the first axis, and is still the same pose.
    let mirrored = place([0.0; 3], [0.0, 40.0, 0.0], [1.0, 1.0, -2.0], [0.0; 3]);
    let read = placed(&mirrored.pose(), [0.0; 3], &Place::START).unwrap();
    assert!(read.scaled[0] < 0.0 && read.scaled[1] > 0.0 && read.scaled[2] > 0.0);
    same_pose(&read.pose(), &mirrored.pose());
    // The turn stays on the side of the turn the object had: no flip to its negative.
    let far = Place {
        turned: turned_by([0.0, 200.0, 0.0]),
        ..Place::START
    };
    let read = placed(&far.pose(), [0.0; 3], &far).unwrap();
    let dot: f32 = (0..4).map(|k| read.turned[k] * far.turned[k]).sum();
    assert!(dot > 0.999);
}

#[test]
fn a_sheared_or_flat_pose_is_refused_and_says_where_it_comes_from() {
    // Under a parent scaled unevenly, a turned child is sheared in the scene.
    let parent = place([0.0; 3], [0.0; 3], [1.0, 3.0, 1.0], [0.0; 3]).pose();
    let child = place([0.0; 3], [0.0, 0.0, 30.0], [1.0; 3], [0.0; 3]).pose();
    let world = under(&parent, &child);
    let said = placed(&world, [0.0; 3], &Place::START)
        .unwrap_err()
        .to_string();
    assert!(
        said.contains("sheared") && said.contains("scaled unevenly"),
        "{said}"
    );
    assert!(said.ends_with("Nothing was changed"));
    // The same child, not turned, is no shear: uneven scale along its own axes is a place.
    let straight = under(&parent, &SAME);
    assert_eq!(
        placed(&straight, [0.0; 3], &Place::START).unwrap().scaled,
        [1.0, 3.0, 1.0]
    );
    // An evenly scaled parent shears nothing, however the child is turned.
    let even = place([5.0, 0.0, 0.0], [20.0, 40.0, 60.0], [2.0; 3], [0.0; 3]).pose();
    assert!(placed(&under(&even, &child), [0.0; 3], &Place::START).is_ok());
    let flat = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let said = placed(&flat, [0.0; 3], &Place::START)
        .unwrap_err()
        .to_string();
    assert!(said.contains("presses the object flat"), "{said}");
}

#[test]
fn a_place_of_numbers_that_are_none_or_a_scale_of_nothing_is_refused() {
    let ok = Place::START;
    assert!(ok.check().is_ok());
    let said = |p: Place| p.check().unwrap_err().to_string();
    assert!(
        said(Place {
            moved: [f32::NAN, 0.0, 0.0],
            ..ok
        })
        .contains("made of numbers")
    );
    assert!(
        said(Place {
            pivot: [0.0, f32::INFINITY, 0.0],
            ..ok
        })
        .contains("made of numbers")
    );
    assert!(
        said(Place {
            turned: [0.0, 0.0, 0.0, 2.0],
            ..ok
        })
        .contains("length 1")
    );
    assert!(
        said(Place {
            turned: [0.0; 4],
            ..ok
        })
        .contains("length 1")
    );
    assert!(
        said(Place {
            scaled: [1.0, 0.0, 1.0],
            ..ok
        })
        .contains("scale of 0")
    );
    // Written down as its four parts.
    let kept = serde_json::to_string(&ok).unwrap();
    assert_eq!(
        kept,
        r#"{"moved":[0.0,0.0,0.0],"turned":[0.0,0.0,0.0,1.0],"scaled":[1.0,1.0,1.0],"pivot":[0.0,0.0,0.0]}"#
    );
    assert_eq!(serde_json::from_str::<Place>(&kept).unwrap(), ok);
}

/// The page turns typed degrees into a turn by the same rule (`src/features/legacy/scene/sceneRules.ts` `turnOf`,
/// pinned to these numbers in `tests/ui/sceneRules.test.ts`).
#[test]
fn degrees_give_the_turn_the_page_gives_for_them() {
    let pins: [([f32; 3], [f32; 4]); 2] = [
        (
            [30.0, 45.0, 60.0],
            [0.022_260_027, 0.439_679_74, 0.360_423_42, 0.822_363_2],
        ),
        (
            [-90.0, 0.0, 12.5],
            [-0.702_904, -0.076_980_51, 0.076_980_51, 0.702_904],
        ),
    ];
    for (degrees, turn) in pins {
        let q = turned_by(degrees);
        for k in 0..4 {
            assert!((q[k] - turn[k]).abs() < 1e-6, "{degrees:?}: {q:?}");
        }
    }
}
