//! The modifier stack of an object: its steps, what it builds, what stops it, and a bake ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use super::super::history::History;
use super::super::join;
use super::super::mesh::{Blobs, MeshStep};
use super::super::ops::{SceneOp, apply};
use super::super::project::{self, Head};
use super::super::tests::{a_box, built as scene_of, moved, refused, step};
use super::*;
use crate::edit::ops::Op;

const GO: &dyn Fn() -> bool = &|| true;

fn mirror(at: f32) -> Shape {
    Shape::Mirror {
        axis: 0,
        at,
        weld: 0.0,
    }
}

fn cut(levels: u32) -> Shape {
    Shape::Subdivide {
        levels,
        smooth: false,
    }
}

fn add(object: ObjectId, shape: Shape) -> SceneOp {
    SceneOp::ModAdd {
        object,
        shape,
        at: None,
    }
}

fn ids(scene: &Scene, object: ObjectId) -> Vec<(ModifierId, &'static str)> {
    (scene.objects[&object].modifiers.iter())
        .map(|m| (m.id, m.shape.name()))
        .collect()
}

/// The lowest and highest X of what is built of the object.
fn span(scene: &Scene, object: ObjectId, what: For) -> [f32; 2] {
    let made = built(scene, object, what, GO).unwrap();
    assert_eq!(made.failed, None);
    let xs = made.mesh.points.values().map(|p| p.at[0]);
    [
        xs.clone().fold(f32::INFINITY, f32::min),
        xs.fold(f32::NEG_INFINITY, f32::max),
    ]
}

fn faces(scene: &Scene, object: ObjectId, what: For) -> usize {
    built(scene, object, what, GO).unwrap().mesh.faces.len()
}

fn export(scene: &Scene) -> (Option<Arc<Vec<u8>>>, Vec<String>) {
    let look = join::look(scene).unwrap();
    (look.bytes, look.seen.stops)
}

fn head() -> Head {
    Head {
        title: "Stack".into(),
        studio: "test".into(),
        at: 1_700_000_000_000,
        kept_of: None,
        named_from: None,
    }
}

#[test]
fn modifiers_are_added_changed_moved_switched_copied_and_removed_each_as_a_step() {
    let s = scene_of(vec![a_box([1.0; 3]), add(0, mirror(1.0)), add(0, cut(1))]);
    assert_eq!(ids(&s, 0), [(0, "Mirror"), (1, "Subdivision")]);
    assert!(s.objects[&0].modifiers.iter().all(|m| m.view && m.export));

    // At a place of the stack; a number is the highest there plus one.
    let s = step(
        &s,
        SceneOp::ModAdd {
            object: 0,
            shape: Shape::Triangulate,
            at: Some(0),
        },
    );
    assert_eq!(
        ids(&s, 0),
        [(2, "Triangulate"), (0, "Mirror"), (1, "Subdivision")]
    );

    let s = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: mirror(2.0),
        },
    );
    assert_eq!(s.objects[&0].modifiers[1].shape, mirror(2.0));

    let s = step(
        &s,
        SceneOp::ModMove {
            object: 0,
            modifier: 2,
            to: 2,
        },
    );
    assert_eq!(
        ids(&s, 0),
        [(0, "Mirror"), (1, "Subdivision"), (2, "Triangulate")]
    );

    let s = step(
        &s,
        SceneOp::ModSwitch {
            object: 0,
            modifier: 1,
            view: Some(false),
            export: None,
        },
    );
    let m = &s.objects[&0].modifiers[1];
    assert_eq!((m.view, m.export), (false, true));

    let s = step(
        &s,
        SceneOp::ModCopy {
            object: 0,
            modifier: 1,
        },
    );
    assert_eq!(
        ids(&s, 0),
        [
            (0, "Mirror"),
            (1, "Subdivision"),
            (3, "Subdivision"),
            (2, "Triangulate")
        ]
    );
    // The copy is switched as its original is.
    assert!(!s.objects[&0].modifiers[2].view);

    let s = step(
        &s,
        SceneOp::ModRemove {
            object: 0,
            modifier: 1,
        },
    );
    assert_eq!(
        ids(&s, 0),
        [(0, "Mirror"), (3, "Subdivision"), (2, "Triangulate")]
    );
    s.check().unwrap();
}

#[test]
fn a_step_of_the_stack_that_cannot_be_is_refused_in_words_and_changes_nothing() {
    let s = scene_of(vec![
        a_box([1.0; 3]),
        SceneOp::AddGroup {
            name: "Parts".into(),
            parent: None,
        },
        add(0, mirror(1.0)),
    ]);
    let no = |op: SceneOp| refused(&s, op);
    assert!(no(add(1, mirror(1.0))).contains("has no mesh to build on"));
    assert!(no(add(9, mirror(1.0))).contains("no longer in the scene"));
    assert!(
        no(add(
            0,
            Shape::Mirror {
                axis: 3,
                at: 0.0,
                weld: 0.0
            }
        ))
        .contains("axis is X, Y or Z")
    );
    assert!(
        no(add(
            0,
            Shape::Array {
                count: 0,
                offset: [1.0, 0.0, 0.0],
                weld: 0.0
            }
        ))
        .contains("1 to 1000 copies")
    );
    assert!(
        no(add(
            0,
            Shape::Array {
                count: 3,
                offset: [0.0; 3],
                weld: 0.0
            }
        ))
        .contains("lie in each other")
    );
    assert!(
        no(add(
            0,
            Shape::Bevel {
                angle: 30.0,
                width: 0.0,
                segments: 1
            }
        ))
        .contains("width is a number above 0")
    );
    assert!(no(add(0, cut(0))).contains("1 to 6 levels"));
    assert!(
        no(add(
            0,
            Shape::Solidify {
                thickness: f32::NAN,
                offset: 0.0
            }
        ))
        .contains("thickness is a number other than 0")
    );
    assert!(
        no(add(
            0,
            Shape::Decimate {
                keep: 0.0,
                tolerance: 0.0
            }
        ))
        .contains("above 0 and at most 1")
    );
    assert!(
        no(add(
            0,
            Shape::Deform {
                how: Bend::Twist,
                axis: 0,
                amount: 90.0,
                from: 0.5,
                to: 0.5
            }
        ))
        .contains("the first below the second")
    );
    assert!(
        no(add(
            0,
            Shape::Shrinkwrap {
                onto: 0,
                offset: 0.0,
                reach: 0.0
            }
        ))
        .contains("names another object, not its own")
    );
    assert!(
        no(add(
            0,
            Shape::Boolean {
                with: 1,
                how: How::Union
            }
        ))
        .contains("Name an object with a mesh")
    );
    assert!(
        no(SceneOp::ModAdd {
            object: 0,
            shape: cut(1),
            at: Some(2)
        })
        .contains("no such place")
    );
    assert!(
        no(SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: mirror(1.0)
        })
        .contains("already has these numbers")
    );
    assert!(
        no(SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: cut(1)
        })
        .contains("A Mirror stays a Mirror")
    );
    assert!(
        no(SceneOp::ModSet {
            object: 0,
            modifier: 7,
            shape: mirror(2.0)
        })
        .contains("no longer on the object")
    );
    assert!(
        no(SceneOp::ModMove {
            object: 0,
            modifier: 0,
            to: 0
        })
        .contains("at that place already")
    );
    assert!(
        no(SceneOp::ModMove {
            object: 0,
            modifier: 0,
            to: 1
        })
        .contains("no such place")
    );
    assert!(
        no(SceneOp::ModSwitch {
            object: 0,
            modifier: 0,
            view: Some(true),
            export: None
        })
        .contains("switched that way already")
    );
    assert!(
        no(SceneOp::ModRemove {
            object: 0,
            modifier: 4
        })
        .contains("no longer on the object")
    );
    assert!(no(SceneOp::ModBake { object: 1 }).contains("has no modifier to bake"));

    // A locked object's stack is not changed.
    let locked = step(
        &s,
        SceneOp::Lock {
            objects: vec![0],
            locked: true,
        },
    );
    assert!(refused(&locked, add(0, cut(1))).contains("is locked"));
    assert!(refused(&locked, SceneOp::ModBake { object: 0 }).contains("is locked"));

    // Thirty-two at most.
    let mut full = s.clone();
    for _ in 1..MOST_MODIFIERS {
        full = step(&full, add(0, Shape::Triangulate));
    }
    assert!(refused(&full, add(0, cut(1))).contains("32 modifiers at most"));
    assert!(
        refused(
            &full,
            SceneOp::ModCopy {
                object: 0,
                modifier: 0
            }
        )
        .contains("32 modifiers at most")
    );
}

#[test]
fn an_object_is_built_from_its_base_by_its_modifiers_in_order_and_the_base_stays() {
    let plain = scene_of(vec![a_box([1.0; 3])]);
    let base = plain.mesh(0).unwrap().source().unwrap();
    let made = built(&plain, 0, For::View, GO).unwrap();
    assert_eq!((&*made.mesh, made.applied.len()), (&*base, 0));
    assert!(!is_built(&plain, 0));

    let s = step(&plain, add(0, mirror(1.0)));
    assert!(is_built(&s, 0));
    let made = built(&s, 0, For::View, GO).unwrap();
    assert_eq!(
        (made.mesh.faces.len(), made.applied.as_slice()),
        (12, &[0][..])
    );
    assert_eq!(span(&s, 0, For::View), [-0.5, 2.5]);
    // The base is what it was: the mesh the editing view edits.
    assert_eq!(*s.mesh(0).unwrap().source().unwrap(), *base);
    assert_eq!(s.mesh(0).unwrap().bytes, plain.mesh(0).unwrap().bytes);

    // Two mirrors in the one order and in the other build two different meshes.
    let one = step(&s, add(0, mirror(3.0)));
    assert_eq!(span(&one, 0, For::View), [-0.5, 6.5]);
    let other = step(
        &one,
        SceneOp::ModMove {
            object: 0,
            modifier: 1,
            to: 0,
        },
    );
    assert_eq!(span(&other, 0, For::View), [-4.5, 6.5]);
    assert_eq!(faces(&one, 0, For::View), 24);
    assert_eq!(faces(&other, 0, For::View), 24);
    assert_ne!(
        built(&one, 0, For::View, GO).unwrap().mesh,
        built(&other, 0, For::View, GO).unwrap().mesh
    );

    // Built again, it is the same mesh to the bit.
    assert_eq!(
        built(&one, 0, For::Export, GO).unwrap(),
        built(&one, 0, For::Export, GO).unwrap()
    );
}

#[test]
fn the_view_and_the_export_build_the_same_and_each_has_its_own_switch() {
    let s = scene_of(vec![a_box([1.0; 3]), add(0, mirror(1.0)), add(0, cut(1))]);
    assert_eq!(
        built(&s, 0, For::View, GO).unwrap().mesh,
        built(&s, 0, For::Export, GO).unwrap().mesh
    );
    assert_eq!(faces(&s, 0, For::View), 48);

    // Off in the view only: the view shows the mirror alone, the export still cuts.
    let s = step(
        &s,
        SceneOp::ModSwitch {
            object: 0,
            modifier: 1,
            view: Some(false),
            export: None,
        },
    );
    assert_eq!(faces(&s, 0, For::View), 12);
    assert_eq!(faces(&s, 0, For::Export), 48);
    assert_ne!(key(&s, 0, For::View), key(&s, 0, For::Export));

    // What the export writes is what the stack builds for it: its triangles are those of the built mesh.
    let look = join::look(&s).unwrap();
    assert!(look.seen.stops.is_empty(), "{:?}", look.seen.stops);
    assert_eq!(look.seen.triangles, 96);
    assert_eq!(look.seen.parts[0].triangles, 96);
    let (mesh, _) = as_mesh(&s, 0, For::Export).unwrap();
    assert_eq!(look.bytes.unwrap(), mesh.bytes);

    // Everything off for the export: the file is the object's own, byte for byte.
    let off = step(
        &step(
            &s,
            SceneOp::ModSwitch {
                object: 0,
                modifier: 0,
                view: None,
                export: Some(false),
            },
        ),
        SceneOp::ModSwitch {
            object: 0,
            modifier: 1,
            view: None,
            export: Some(false),
        },
    );
    let look = join::look(&off).unwrap();
    assert!(look.seen.own);
    assert_eq!(look.bytes.unwrap(), off.mesh(0).unwrap().bytes);
}

#[test]
fn the_key_of_an_object_changes_with_all_it_is_built_from_and_with_nothing_else() {
    let s = scene_of(vec![
        a_box([1.0; 3]),
        a_box([2.0; 3]),
        add(
            0,
            Shape::Shrinkwrap {
                onto: 1,
                offset: 0.0,
                reach: 0.0,
            },
        ),
    ]);
    let k = key(&s, 0, For::View);
    assert_eq!(k.len(), 64);
    assert_eq!(k, key(&s.clone(), 0, For::View));

    // Not what it is built from: a name, a picture's absence, another object's being hidden.
    let named = step(
        &s,
        SceneOp::Rename {
            object: 0,
            name: "Blade".into(),
        },
    );
    assert_eq!(key(&named, 0, For::View), k);
    let hidden = step(
        &s,
        SceneOp::Hide {
            objects: vec![1],
            hidden: true,
        },
    );
    assert_eq!(key(&hidden, 0, For::View), k);

    // What it is built from: its numbers, its base, the object it names, and where the two stand.
    let set = step(
        &s,
        SceneOp::ModSet {
            object: 0,
            modifier: 0,
            shape: Shape::Shrinkwrap {
                onto: 1,
                offset: 0.1,
                reach: 0.0,
            },
        },
    );
    assert_ne!(key(&set, 0, For::View), k);
    let lift = |object| SceneOp::Mesh {
        object,
        step: MeshStep::Edit {
            op: Op::Extrude {
                faces: vec![0],
                by: [0.0, 0.0, 0.5],
            },
        },
    };
    assert_ne!(key(&step(&s, lift(0)), 0, For::View), k);
    assert_ne!(key(&step(&s, lift(1)), 0, For::View), k);
    assert_ne!(
        key(&step(&s, moved(&[1], [1.0, 0.0, 0.0])), 0, For::View),
        k
    );
    assert_ne!(
        key(&step(&s, moved(&[0], [1.0, 0.0, 0.0])), 0, For::View),
        k
    );
    // Both moved alike: the one stands to the other as before, and the same is built.
    assert_eq!(
        key(&step(&s, moved(&[0, 1], [1.0, 0.0, 0.0])), 0, For::View),
        k
    );
    // The object it names has a key of its own, which does not depend on who names it.
    assert_eq!(
        key(&s, 1, For::View),
        key(
            &scene_of(vec![a_box([1.0; 3]), a_box([2.0; 3])]),
            1,
            For::View
        )
    );
}

#[test]
fn a_modifier_that_cannot_be_built_says_why_and_stops_the_export_and_nothing_else() {
    let s = scene_of(vec![
        a_box([1.0; 3]),
        a_box([2.0; 3]),
        add(0, mirror(1.0)),
        add(
            0,
            Shape::Boolean {
                with: 1,
                how: How::Difference,
            },
        ),
        add(0, cut(1)),
    ]);
    // The object it names is removed: the step is made, and the modifier says what is wrong.
    let gone = step(&s, SceneOp::Remove { objects: vec![1] });
    let made = built(&gone, 0, For::View, GO).unwrap();
    let failed = made.failed.clone().unwrap();
    assert_eq!(failed.modifier, Some(1));
    assert!(
        failed.text.contains("no longer in the scene"),
        "{}",
        failed.text
    );
    // Built as far as it could be: the mirror is there, the cut after the failed one is not.
    assert_eq!(
        (made.applied.as_slice(), made.mesh.faces.len()),
        (&[0][..], 12)
    );

    // The export is refused in the same words and names the object; nothing is written.
    let (bytes, stops) = export(&gone);
    assert!(bytes.is_none());
    assert_eq!(stops.len(), 1);
    assert!(
        stops[0]
            .starts_with("Boolean of \"Box\" cannot be built: The object it names is no longer"),
        "{}",
        stops[0]
    );
    // A bake is refused as well, and the stack stays.
    let no = refused(&gone, SceneOp::ModBake { object: 0 });
    assert!(no.contains("Boolean of \"Box\" cannot be built"), "{no}");

    // Switched off for the export, the file is made of the rest; in the view it still says why.
    let off = step(
        &gone,
        SceneOp::ModSwitch {
            object: 0,
            modifier: 1,
            view: None,
            export: Some(false),
        },
    );
    let (bytes, stops) = export(&off);
    assert!(stops.is_empty(), "{stops:?}");
    assert!(bytes.is_some());
    assert_eq!(faces(&off, 0, For::Export), 48);
    assert!(built(&off, 0, For::View, GO).unwrap().failed.is_some());
}

#[test]
fn objects_built_from_each_other_in_a_ring_say_so_and_do_not_run_on() {
    let wrap = |object, onto| {
        add(
            object,
            Shape::Shrinkwrap {
                onto,
                offset: 0.0,
                reach: 0.0,
            },
        )
    };
    let s = scene_of(vec![
        a_box([1.0; 3]),
        a_box([2.0; 3]),
        a_box([3.0; 3]),
        wrap(0, 1),
        wrap(1, 2),
        wrap(2, 0),
    ]);
    for id in 0..3 {
        let failed = built(&s, id, For::View, GO).unwrap().failed.unwrap();
        assert!(
            failed.text.contains("It would need itself to be built"),
            "{}",
            failed.text
        );
        assert!(failed.text.contains("is built from"), "{}", failed.text);
        // The key is found without running round the ring.
        assert_eq!(key(&s, id, For::View).len(), 64);
    }
    let (bytes, stops) = export(&s);
    assert!(bytes.is_none());
    assert_eq!(stops.len(), 3);
}

#[test]
fn a_stack_that_would_build_too_much_is_refused_with_the_number_before_it_is_built() {
    // 6 faces, four times as many with every level: the second modifier would pass the most that is built.
    let s = scene_of(vec![a_box([1.0; 3]), add(0, cut(6)), add(0, cut(6))]);
    let started = std::time::Instant::now();
    let made = built(&s, 0, For::View, GO).unwrap();
    let failed = made.failed.unwrap();
    assert_eq!(failed.modifier, Some(1));
    // The cut itself says so before it cuts: more than the game's client reads is never built.
    assert!(
        failed
            .text
            .starts_with("The mesh would have 786432 triangles: the client reads 200000 at most"),
        "{}",
        failed.text
    );
    assert_eq!(made.mesh.faces.len(), 6 * 4usize.pow(6));
    assert!(started.elapsed().as_secs() < 60);
}

#[test]
fn building_ends_when_it_is_no_longer_wanted() {
    let s = scene_of(vec![a_box([1.0; 3]), add(0, mirror(1.0))]);
    let said = built(&s, 0, For::View, &|| false).unwrap_err().to_string();
    assert_eq!(said, STALE);
    // Asked once before each modifier, and not at all for an object without any.
    let asked = std::cell::Cell::new(0);
    let count = || {
        asked.set(asked.get() + 1);
        true
    };
    built(&step(&s, add(0, cut(1))), 0, For::View, &count).unwrap();
    assert_eq!(asked.get(), 2);
    built(&scene_of(vec![a_box([1.0; 3])]), 0, For::View, &|| false).unwrap();
}

#[test]
fn a_linked_copy_has_a_stack_of_its_own_on_the_mesh_both_show() {
    let s = scene_of(vec![
        a_box([1.0; 3]),
        add(0, mirror(1.0)),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
    ]);
    assert_eq!(s.objects[&0].mesh, s.objects[&1].mesh);
    assert_eq!(ids(&s, 1), [(0, "Mirror")]);
    // One's stack changed: the other builds what it built.
    let one = step(&s, add(1, cut(1)));
    assert_eq!(
        (faces(&one, 0, For::View), faces(&one, 1, For::View)),
        (12, 48)
    );
    // The mesh both show edited: both are built from it anew.
    let both = step(
        &one,
        SceneOp::Mesh {
            object: 0,
            step: MeshStep::Edit {
                op: Op::Extrude {
                    faces: vec![0],
                    by: [0.0, 0.0, 0.5],
                },
            },
        },
    );
    assert_eq!(
        (faces(&both, 0, For::View), faces(&both, 1, For::View)),
        (20, 80)
    );
    // An independent copy keeps its stack and no longer follows the mesh.
    let apart = step(&both, SceneOp::Independent { objects: vec![1] });
    assert_ne!(apart.objects[&0].mesh, apart.objects[&1].mesh);
    assert_eq!(ids(&apart, 1), [(0, "Mirror"), (1, "Subdivision")]);
    assert_eq!(faces(&apart, 1, For::View), 80);
}

#[test]
fn a_bake_makes_what_the_export_would_write_the_objects_mesh_and_empties_the_stack() {
    let s = scene_of(vec![a_box([1.0; 3]), add(0, mirror(1.0)), add(0, cut(1))]);
    let (before, stops) = export(&s);
    assert!(stops.is_empty());
    let made =
        super::super::ops::apply(&s, &SceneOp::ModBake { object: 0 }, &Blobs::new()).unwrap();
    let baked = made.scene;
    assert!(baked.objects[&0].modifiers.is_empty());
    assert!(!is_built(&baked, 0));
    assert!(
        made.notes
            .iter()
            .any(|n| n == "2 modifiers became the mesh: 96 triangles"),
        "{:?}",
        made.notes
    );
    // The mesh is the one the stack built, and the game's file is the one the export wrote before the bake.
    let now = baked.mesh(0).unwrap();
    assert_eq!(Some(Arc::clone(&now.bytes)), before);
    assert_eq!(export(&baked).0, before);
    assert_eq!(now.source().unwrap().faces.len(), 48);
    assert_eq!(now.era, s.mesh(0).unwrap().era + 1);
    baked.check().unwrap();

    // Baked again from the same scene: the same bytes.
    let again = step(&s, SceneOp::ModBake { object: 0 });
    assert_eq!(again.mesh(0).unwrap().bytes, now.bytes);
    assert_eq!(again, baked);

    // The baked mesh is edited like any other.
    let edited = step(
        &baked,
        SceneOp::Mesh {
            object: 0,
            step: MeshStep::Edit {
                op: Op::Delete { faces: vec![0] },
            },
        },
    );
    assert_eq!(edited.mesh(0).unwrap().source().unwrap().faces.len(), 47);
}

#[test]
fn a_bake_leaves_no_modifier_behind_unbuilt_and_gives_a_linked_object_a_mesh_of_its_own() {
    let s = scene_of(vec![
        a_box([1.0; 3]),
        add(0, mirror(1.0)),
        add(0, cut(1)),
        SceneOp::ModSwitch {
            object: 0,
            modifier: 1,
            view: None,
            export: Some(false),
        },
    ]);
    let no = refused(&s, SceneOp::ModBake { object: 0 });
    assert!(
        no.starts_with("Subdivision of \"Box\" is switched off for the export: a bake leaves no modifier behind"),
        "{no}"
    );

    let linked = scene_of(vec![
        a_box([1.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        add(1, mirror(1.0)),
    ]);
    let was = Arc::clone(linked.mesh(0).unwrap());
    let made =
        super::super::ops::apply(&linked, &SceneOp::ModBake { object: 1 }, &Blobs::new()).unwrap();
    let baked = made.scene;
    assert_ne!(baked.objects[&0].mesh, baked.objects[&1].mesh);
    assert_eq!(*baked.mesh(baked.objects[&0].mesh.unwrap()).unwrap(), was);
    assert_eq!(
        baked
            .mesh(baked.objects[&1].mesh.unwrap())
            .unwrap()
            .source()
            .unwrap()
            .faces
            .len(),
        12
    );
    assert!(
        made.notes
            .iter()
            .any(|n| n.starts_with("It was linked to 1 other object: it has a mesh of its own now")),
        "{:?}",
        made.notes
    );
}

#[test]
fn a_stack_is_undone_step_by_step_and_is_there_again_after_the_project_is_saved_and_opened() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(add(0, mirror(1.0))).unwrap();
    h.step(add(0, cut(1))).unwrap();
    h.step(SceneOp::ModSwitch {
        object: 0,
        modifier: 1,
        view: Some(false),
        export: None,
    })
    .unwrap();
    h.step(SceneOp::ModMove {
        object: 0,
        modifier: 1,
        to: 0,
    })
    .unwrap();
    assert_eq!(
        h.steps().0[1..],
        [
            "Mirror added to \"Box\"",
            "Subdivision added to \"Box\"",
            "Subdivision of \"Box\" switched off in the view",
            "Subdivision of \"Box\" moved to place 1",
        ]
    );
    let stacked = h.scene().clone();
    let (file, _) = export(&stacked);

    // Saved and opened: the same scene, the same key, the same file for the game.
    let bytes = project::whole(&head(), &h).unwrap();
    let read = project::read(&bytes).unwrap();
    assert!(read.unread.is_none());
    let opened = History::from_log(read.log, read.blobs).unwrap();
    assert_eq!(opened.scene(), &stacked);
    assert_eq!(
        key(opened.scene(), 0, For::Export),
        key(&stacked, 0, For::Export)
    );
    assert_eq!(export(opened.scene()).0, file);
    assert_eq!(project::whole(&head(), &opened).unwrap(), bytes);

    // The bake is one step; undone, the stack is back, and made again it is the same file.
    let mut opened = opened;
    opened.step(SceneOp::ModBake { object: 0 }).unwrap();
    assert_eq!(
        opened.steps().0.last().unwrap(),
        "\"Box\" baked: its modifiers became its mesh"
    );
    let baked = opened.scene().mesh(0).unwrap().bytes.clone();
    assert_eq!(Some(baked.clone()), file);
    assert!(opened.undo().unwrap());
    assert_eq!(opened.scene(), &stacked);
    assert!(opened.redo().unwrap());
    assert_eq!(opened.scene().mesh(0).unwrap().bytes, baked);

    // After the bake, saved and opened once more: the baked mesh's bytes are the same again.
    let bytes = project::whole(&head(), &opened).unwrap();
    let read = project::read(&bytes).unwrap();
    let again = History::from_log(read.log, read.blobs).unwrap();
    assert_eq!(again.scene().mesh(0).unwrap().bytes, baked);

    // Undone one by one, the stack goes as it came.
    for left in [
        vec![(0, "Mirror"), (1, "Subdivision")],
        vec![(0, "Mirror"), (1, "Subdivision")],
        vec![(0, "Mirror")],
        vec![],
    ] {
        assert!(h.undo().unwrap());
        assert_eq!(ids(h.scene(), 0), left);
    }
}

#[test]
fn a_join_is_refused_while_one_of_the_objects_has_modifiers() {
    let s = scene_of(vec![a_box([1.0; 3]), a_box([2.0; 3]), add(1, mirror(1.0))]);
    let no = refused(
        &s,
        SceneOp::Merge {
            objects: vec![0, 1],
        },
    );
    assert!(
        no.starts_with("\"Box 2\" has modifiers, and a join takes the meshes without them"),
        "{no}"
    );
}

/// The lowest and highest X, in the scene, of what is built of the object.
fn span_in_scene(scene: &Scene, object: ObjectId) -> [i64; 2] {
    let made = built(scene, object, For::Export, GO).unwrap();
    assert_eq!(made.failed, None);
    let pose = scene.world(object).unwrap();
    let xs = (made.mesh.points.values())
        .map(|p| super::super::place::point(&pose, p.at.map(f64::from))[0]);
    let round = |v: f64| (v * 1000.0).round() as i64;
    [
        round(xs.clone().fold(f64::INFINITY, f64::min)),
        round(xs.fold(f64::NEG_INFINITY, f64::max)),
    ]
}

#[test]
fn a_moved_origin_takes_a_mirrors_plane_along_and_what_is_built_stays_where_it_stands() {
    // A box from -1 to 1, mirrored in the plane at 1: built from -1 to 3. Its linked copy has a plane of its own.
    let s = scene_of(vec![
        a_box([2.0; 3]),
        add(0, mirror(1.0)),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        moved(&[1], [10.0, 0.0, 0.0]),
        SceneOp::ModSet {
            object: 1,
            modifier: 0,
            shape: mirror(-1.0),
        },
    ]);
    let stands = [[-1000, 3000], [7000, 11000]];
    assert_eq!([span_in_scene(&s, 0), span_in_scene(&s, 1)], stands);
    let to = [0.5, 0.25, 0.0];
    let stays = true;
    let origin = SceneOp::Origin {
        object: 0,
        to,
        stays,
    };
    let made = apply(&s, &origin, &Blobs::new()).unwrap();
    let after = made.scene;
    assert_eq!([span_in_scene(&after, 0), span_in_scene(&after, 1)], stands);
    assert_eq!(after.objects[&0].modifiers[0].shape, mirror(0.5));
    assert_eq!(after.objects[&1].modifiers[0].shape, mirror(-1.5));
    assert!(
        (made.notes.iter()).any(|n| n == "The plane of 2 Mirror modifiers moved with the origin."),
        "{:?}",
        made.notes
    );
    // The export is the same bytes: where a mesh's origin lies is no part of what the game's file holds.
    assert_eq!(export(&after), export(&s));
}

#[test]
fn an_origin_is_not_moved_under_a_modifier_that_bends_about_it() {
    let twist = Shape::Deform {
        how: Bend::Twist,
        axis: 1,
        amount: 90.0,
        from: 0.0,
        to: 1.0,
    };
    // The linked copy has the modifier: the origin is the mesh's, so it is refused from either object.
    let s = scene_of(vec![
        a_box([2.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        add(1, twist),
    ]);
    for object in [0, 1] {
        let to = [1.0, 0.0, 0.0];
        let stays = true;
        let no = refused(&s, SceneOp::Origin { object, to, stays });
        let words = "\"Box copy\" has a Deform modifier, which bends the mesh about its origin";
        assert!(no.starts_with(words), "{no}");
    }
}

/// An origin step as a studio before M7.3 wrote it has no `stays`. Such a project opens with the step made as it
/// was made then: what hangs on the object and a Mirror's plane are not taken along, and no later refusal stops
/// the log. The same step asked now takes them along, is refused under a Deform, and is written with `stays`.
#[test]
fn an_origin_step_an_earlier_studio_wrote_is_made_again_as_it_was_made_then() {
    use super::super::history::{Entry, Step};
    let old: SceneOp =
        serde_json::from_str(r#"{"op":"origin","object":0,"to":[1.0,0.0,0.0]}"#).unwrap();
    let to = [1.0, 0.0, 0.0];
    let (then, now) = (
        SceneOp::Origin {
            object: 0,
            to,
            stays: false,
        },
        SceneOp::Origin {
            object: 0,
            to,
            stays: true,
        },
    );
    assert_eq!(old, then);
    assert_eq!(old.clone().as_asked_now(), now);
    let twist = Shape::Deform {
        how: Bend::Twist,
        axis: 1,
        amount: 90.0,
        from: 0.0,
        to: 1.0,
    };
    let before = vec![
        a_box([2.0; 3]),
        a_box([1.0; 3]),
        SceneOp::Reparent {
            objects: vec![1],
            parent: Some(0),
            keep: true,
        },
        add(0, mirror(1.0)),
    ];
    let s = scene_of(before.clone());
    // As then: the box's own place makes up for the origin, the box that hangs on it and the plane are as they were.
    let made = apply(&s, &old, &Blobs::new()).unwrap();
    assert_eq!(span_in_scene(&made.scene, 1), {
        let [from, to] = span_in_scene(&s, 1);
        [from + 1000, to + 1000]
    });
    assert_eq!(made.scene.objects[&1].place, s.objects[&1].place);
    assert_eq!(made.scene.objects[&0].modifiers[0].shape, mirror(1.0));
    assert!(
        (made.notes.iter()).all(|n| !n.contains("hang") && !n.contains("Mirror")),
        "{:?}",
        made.notes
    );
    // As now: both stay where they stand.
    let kept = apply(&s, &now, &Blobs::new()).unwrap();
    assert_eq!(span_in_scene(&kept.scene, 1), span_in_scene(&s, 1));
    assert_eq!(kept.scene.objects[&0].modifiers[0].shape, mirror(0.0));
    // A log with the old step under a Deform is read to its end, and reads the same once written again.
    let mut log: Vec<Entry> = (before.iter().cloned())
        .chain([add(0, twist), old.clone(), a_box([3.0; 3])])
        .enumerate()
        .map(|(keep, op)| Entry::Step {
            keep,
            step: Step::Op { op },
        })
        .collect();
    let read = History::from_log(log.clone(), Blobs::new()).unwrap();
    assert_eq!(read.steps().1, 7);
    assert_eq!(read.log(), log);
    // Asked now of that scene it is refused, and nothing is added.
    let mut h = History::from_log(log[..5].to_vec(), Blobs::new()).unwrap();
    let said = h.step(old.clone()).unwrap_err().to_string();
    assert!(said.contains("has a Deform modifier"), "{said}");
    assert_eq!(h.log(), &log[..5]);
    // Asked now without the Deform, the step the project gets carries `stays`, whatever the page sent.
    log.truncate(4);
    let mut h = History::from_log(log, Blobs::new()).unwrap();
    h.step(old).unwrap();
    assert!(matches!(
        h.log().last(),
        Some(Entry::Step { step: Step::Op { op }, .. }) if *op == now
    ));
    assert_eq!(span_in_scene(h.scene(), 1), span_in_scene(&s, 1));
}

#[test]
fn an_origin_is_not_put_so_far_that_the_points_lose_their_places() {
    // Points at 0.35: told from 100,000 away, a file's numbers step by 0.008 there.
    let s = scene_of(vec![a_box([0.7; 3])]);
    for far in [1e5, 1e8, 1e30] {
        let no = refused(
            &s,
            SceneOp::Origin {
                object: 0,
                to: [far, 0.0, 0.0],
                stays: true,
            },
        );
        assert!(no.contains("so far from the mesh"), "{far}: {no}");
    }
    // An origin well outside the mesh is still an origin.
    let near = SceneOp::Origin {
        object: 0,
        to: [250.0, -40.0, 3.0],
        stays: true,
    };
    super::super::ops::asked(&s, &near).unwrap();
    apply(&s, &near, &Blobs::new()).unwrap();
}
