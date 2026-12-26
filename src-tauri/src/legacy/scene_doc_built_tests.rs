//! What the view draws of an object with modifiers ([`super`]): asked for again only when what is built changed,
//! the same after the project is saved and opened, looked at without a step, and exported as it is drawn.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::scene::stack::Shape;

use super::super::tests::{a_box, moved, step};
use super::super::{Go, export_seen, go, new, open, save_as, view};
use super::*;
use crate::legacy::tests::{refusal, state};

fn mirror(at: f32) -> Shape {
    Shape::Mirror {
        axis: 0,
        at,
        weld: 0.0,
    }
}

fn add(object: u32, shape: Shape) -> SceneOp {
    SceneOp::ModAdd {
        object,
        shape,
        at: None,
    }
}

/// What is said of a built object, and its mesh as the view takes one.
fn read(sent: &[u8]) -> (serde_json::Value, &[u8]) {
    let long = u32::from_le_bytes(sent[..4].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&sent[4..4 + long]).unwrap(),
        &sent[4 + long..],
    )
}

#[test]
fn a_built_object_is_asked_for_again_only_when_what_is_built_changed() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = new(&state).unwrap().doc_id;
    let plain = step(&state, id, a_box([1.0; 3])).unwrap().view;
    assert_eq!(plain.objects[0].built, None);
    assert!(refusal(built(&state, id, 0)).contains("drawn as its own mesh"));

    let stacked = step(&state, id, add(0, mirror(1.0))).unwrap().view;
    let o = &stacked.objects[0];
    assert_eq!(
        (o.modifiers.len(), o.modifiers[0].name, o.modifiers[0].view),
        (1, "Mirror", true)
    );
    let stamp = o.built.unwrap();
    let sent = built(&state, id, 0).unwrap();
    let (said, mesh) = read(&sent);
    assert_eq!(said["stamp"], stamp);
    assert_eq!(said["applied"], serde_json::json!([0]));
    assert_eq!(
        (said["faces"].as_u64(), said["triangles"].as_u64()),
        (Some(12), Some(24))
    );
    assert_eq!(said["failed"], serde_json::Value::Null);
    // The mesh follows as any mesh is sent: its stamp, a zero, the mesh.
    assert_eq!(mesh[..8], stamp.to_le_bytes());
    assert_eq!(mesh[8..16], 0u64.to_le_bytes());
    // The object's own mesh is still its box: what the editing view edits.
    assert_eq!(o.triangles, 12);

    // A move, a name, another object: nothing that is built changed, and the stamp stays.
    let after = step(&state, id, moved(0, [3.0, 0.0, 0.0])).unwrap().view;
    assert_eq!(after.objects[0].built, Some(stamp));
    let after = step(&state, id, a_box([2.0; 3])).unwrap().view;
    assert_eq!(after.objects[0].built, Some(stamp));
    assert_eq!(built(&state, id, 0).unwrap(), sent);

    // A number of the modifier, the mesh under it, a switch: each is built anew.
    let set = SceneOp::ModSet {
        object: 0,
        modifier: 0,
        shape: mirror(2.0),
    };
    let changed = step(&state, id, set).unwrap().view;
    let second = changed.objects[0].built.unwrap();
    assert_ne!(second, stamp);
    assert_ne!(built(&state, id, 0).unwrap()[..], sent[..]);
    // Undone, it is what it was, under a stamp the view has not been told before or the one it knew.
    go(&state, id, Go::Undo).unwrap();
    let (back, mesh_back) = {
        let sent_back = built(&state, id, 0).unwrap();
        let (said, mesh) = read(&sent_back);
        (said["faces"].clone(), mesh[16..].to_vec())
    };
    assert_eq!(back, 12);
    assert_eq!(mesh_back[..], mesh[16..]);

    // Switched off for the view, the view draws the object's own mesh again.
    let off = SceneOp::ModSwitch {
        object: 0,
        modifier: 0,
        view: Some(false),
        export: None,
    };
    let hidden = step(&state, id, off).unwrap().view;
    assert_eq!(hidden.objects[0].built, None);
    assert_eq!(hidden.objects[0].modifiers.len(), 1);
    // The export still builds it: 24 triangles of the mirrored box and 12 of the other.
    assert_eq!(export_seen(&state, id).unwrap().triangles, 36);
}

#[test]
fn a_change_of_a_stack_is_looked_at_without_a_step_and_shows_what_the_step_then_builds() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = new(&state).unwrap().doc_id;
    step(&state, id, a_box([1.0; 3])).unwrap();
    let before = view(&state, id).unwrap();

    let cut = add(
        0,
        Shape::Subdivide {
            levels: 2,
            smooth: false,
        },
    );
    let seen = would_build(&state, id, &cut, Some(before.revision)).unwrap();
    let (said, mesh) = read(&seen);
    assert_eq!(
        (said["stamp"].as_u64(), said["faces"].as_u64()),
        (Some(0), Some(96))
    );
    assert_eq!(view(&state, id).unwrap(), before, "looking changed nothing");

    // The step then builds the same mesh.
    step(&state, id, cut.clone()).unwrap();
    let made = built(&state, id, 0).unwrap();
    assert_eq!(read(&made).1[16..], mesh[16..]);

    // What the step would be refused for is said in the same words, and a failing modifier is shown as it fails.
    let no = add(
        0,
        Shape::Subdivide {
            levels: 9,
            smooth: false,
        },
    );
    assert!(refusal(would_build(&state, id, &no, None)).contains("1 to 6 levels"));
    assert!(
        refusal(would_build(&state, id, &moved(0, [1.0, 0.0, 0.0]), None))
            .contains("Only a change")
    );
    let stale = would_build(&state, id, &cut, Some(before.revision)).unwrap_err();
    assert_eq!(stale.code, "stale");
    let wrap = add(
        0,
        Shape::Shrinkwrap {
            onto: 0,
            offset: 0.0,
            reach: 0.0,
        },
    );
    assert!(refusal(would_build(&state, id, &wrap, None)).contains("another object, not its own"));
}

#[test]
fn a_stack_is_there_again_after_the_project_is_saved_and_opened_and_builds_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = new(&state).unwrap().doc_id;
    step(&state, id, a_box([1.0; 3])).unwrap();
    step(&state, id, add(0, mirror(1.0))).unwrap();
    step(
        &state,
        id,
        add(
            0,
            Shape::Subdivide {
                levels: 1,
                smooth: false,
            },
        ),
    )
    .unwrap();
    let was = view(&state, id).unwrap();
    let sent = built(&state, id, 0).unwrap();
    let file = dir.path().join("stack.shmodel");
    save_as(&state, id, &file).unwrap();
    super::super::close(&state, id, false, None).unwrap();

    let opened = open(&state, &file).unwrap();
    assert_eq!(opened.objects[0].modifiers, was.objects[0].modifiers);
    let again = built(&state, opened.doc_id, 0).unwrap();
    assert_eq!(read(&again).1[16..], read(&sent).1[16..]);

    // Baked there, the object's own mesh is what was drawn, and nothing is built of it any more.
    let baked = step(&state, opened.doc_id, SceneOp::ModBake { object: 0 }).unwrap();
    let o = &baked.view.objects[0];
    assert_eq!((o.built, o.modifiers.len(), o.triangles), (None, 0, 96));
    assert!(
        baked
            .view
            .notes
            .iter()
            .any(|n| n == "2 modifiers became the mesh: 96 triangles"),
        "{:?}",
        baked.view.notes
    );
}

#[test]
fn a_bake_and_a_curve_are_looked_at_before_they_are_made() {
    use studio_formats::edit::curve::{Curve, CurvePoint};
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = new(&state).unwrap().doc_id;
    step(&state, id, a_box([1.0; 3])).unwrap();
    step(&state, id, add(0, mirror(1.0))).unwrap();
    let before = view(&state, id).unwrap();

    // A bake: what the mesh would become, with what the step would say first, and no step made.
    let bake = SceneOp::ModBake { object: 0 };
    let seen = would_build(&state, id, &bake, Some(before.revision)).unwrap();
    let (said, mesh) = read(&seen);
    assert_eq!(
        (said["faces"].as_u64(), said["triangles"].as_u64()),
        (Some(12), Some(24))
    );
    assert_eq!(
        said["notes"][0],
        serde_json::json!({ "modifier": null, "text": "1 modifier became the mesh: 24 triangles" })
    );
    assert_eq!(said["applied"], serde_json::json!([]));
    assert_eq!(view(&state, id).unwrap(), before, "looking changed nothing");
    // It is the mesh the view draws of the stack now.
    assert_eq!(read(&built(&state, id, 0).unwrap()).1[16..], mesh[16..]);
    // Refused as the step would be: a modifier that is off for the export is left behind by no bake.
    let off = SceneOp::ModSwitch {
        object: 0,
        modifier: 0,
        view: None,
        export: Some(false),
    };
    step(&state, id, off).unwrap();
    assert!(
        refusal(would_build(&state, id, &bake, None))
            .contains("switched off for the export: a bake leaves no modifier behind")
    );

    // A curve that is not in the scene yet is shown as the tube it would be; one that cannot be says why.
    let at = |x: f32| CurvePoint {
        at: [x, 0.0, 0.0],
        smooth: true,
        width: 1.0,
    };
    let line = Curve {
        points: vec![at(0.0), at(1.0)],
        closed: false,
        steps: 1,
        radius: 0.1,
        sides: 4,
        caps: true,
    };
    let now = view(&state, id).unwrap();
    let new_curve = |curve: Curve| SceneOp::CurveAdd {
        curve,
        name: None,
        parent: None,
    };
    let seen = would_build(&state, id, &new_curve(line.clone()), Some(now.revision)).unwrap();
    let (said, _) = read(&seen);
    // Four sides along one piece, and an end of four corners at each end.
    assert_eq!(
        (said["faces"].as_u64(), said["triangles"].as_u64()),
        (Some(6), Some(12))
    );
    assert_eq!(view(&state, id).unwrap(), now, "looking changed nothing");
    let mut short = line;
    short.points.truncate(1);
    assert!(
        refusal(would_build(&state, id, &new_curve(short), None)).contains("two points or more")
    );
}
