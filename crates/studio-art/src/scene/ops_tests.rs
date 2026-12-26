//! The steps of a scene ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::mesh::MeshStep;
use super::super::place::{Place, point, turned_by};
use super::super::prim::Prim;
use super::super::refs::Reference;
use super::super::tests::*;
use super::*;
use crate::edit::ops::{How, Op};

fn near(a: [f64; 3], b: [f64; 3]) {
    assert!(
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-4),
        "{a:?}, not {b:?}"
    );
}

fn origin_of(scene: &Scene, id: ObjectId) -> [f64; 3] {
    point(&scene.world(id).unwrap(), [0.0; 3])
}

#[test]
fn a_shape_becomes_an_object_with_a_mesh_and_a_free_name() {
    let scene = built(vec![a_box([1.0; 3]), a_box([2.0; 3])]);
    assert_eq!(scene.order, [0, 1]);
    assert_eq!(scene.objects[&0].name, "Box");
    assert_eq!(scene.objects[&1].name, "Box 2");
    assert_eq!(scene.meshes.len(), 2);
    let object = &scene.objects[&0];
    assert!(object.exported && !object.hidden && !object.locked);
    assert_eq!(object.place, Place::START);
    assert_eq!(triangles(&scene, 0), 12);
    // A name given is the name; one of nothing is refused.
    let named = step(
        &scene,
        SceneOp::AddPrimitive {
            prim: Prim::Sphere {
                radius: 1.0,
                around: 8,
                rings: 4,
            },
            name: Some("  Pommel ".into()),
            parent: Some(0),
        },
    );
    assert_eq!(named.objects[&2].name, "Pommel");
    assert_eq!(named.objects[&2].parent, Some(0));
    let no_name = SceneOp::Rename {
        object: 0,
        name: "   ".into(),
    };
    assert!(refused(&scene, no_name).contains("at least one letter"));
    let bad = SceneOp::AddPrimitive {
        prim: Prim::Box { size: [0.0; 3] },
        name: None,
        parent: None,
    };
    assert!(refused(&scene, bad).starts_with("A box's width"));
    let nowhere = SceneOp::AddGroup {
        name: "G".into(),
        parent: Some(7),
    };
    assert!(refused(&scene, nowhere).contains("object 7 is no longer"));
}

#[test]
fn an_object_moves_turns_and_scales_about_its_pivot_along_the_scenes_axes_or_its_own() {
    let scene = built(vec![
        a_box([2.0, 2.0, 2.0]),
        turned(&[0], [0.0, 90.0, 0.0], Axes::Local),
    ]);
    // Turned a quarter about Y, its own +X is the scene's -Z.
    let own = step(
        &scene,
        SceneOp::Transform {
            objects: vec![0],
            change: Change::Move {
                by: [3.0, 0.0, 0.0],
            },
            axes: Axes::Local,
        },
    );
    near(origin_of(&own, 0), [0.0, 0.0, -3.0]);
    near(
        origin_of(&step(&scene, moved(&[0], [3.0, 0.0, 0.0])), 0),
        [3.0, 0.0, 0.0],
    );
    // A scale along its own X makes it longer along the scene's Z.
    let long = step(&scene, scaled(&[0], [3.0, 1.0, 1.0], Axes::Local));
    let far = in_scene(&long, 0).iter().map(|p| p[2]).max().unwrap();
    assert_eq!(far, 3000);
    // The same scale along the scene's X makes it longer along the scene's X: another scale of its own axes.
    let wide = step(&scene, scaled(&[0], [3.0, 1.0, 1.0], Axes::World));
    assert_eq!(in_scene(&wide, 0).iter().map(|p| p[0]).max().unwrap(), 3000);
    assert_eq!(in_scene(&wide, 0).iter().map(|p| p[2]).max().unwrap(), 1000);
    // About the pivot: a pivot at a corner stays where it is while the object turns about it.
    let pivoted = step(
        &scene,
        SceneOp::Pivot {
            object: 0,
            pivot: [1.0, 1.0, 1.0],
        },
    );
    assert_eq!(
        in_scene(&pivoted, 0),
        in_scene(&scene, 0),
        "a pivot moves without the object"
    );
    let at = |s: &Scene| point(&s.world(0).unwrap(), [1.0, 1.0, 1.0]);
    let spun = step(&pivoted, turned(&[0], [0.0, 0.0, 45.0], Axes::World));
    near(at(&spun), at(&pivoted));
    assert!(in_scene(&spun, 0) != in_scene(&pivoted, 0));
    let grown = step(&pivoted, scaled(&[0], [2.0; 3], Axes::World));
    near(at(&grown), at(&pivoted));
    // A mirror is a scale below 0, and is a place.
    let mirrored = step(&scene, scaled(&[0], [-1.0, 1.0, 1.0], Axes::Local));
    assert!(mirrored.objects[&0].place.scaled[0] < 0.0);
    // Numbers that are none, and a scale of nothing.
    assert!(refused(&scene, moved(&[0], [f32::NAN, 0.0, 0.0])).contains("made of numbers"));
    assert!(refused(&scene, scaled(&[0], [1.0, 0.0, 1.0], Axes::Local)).contains("scale of 0"));
    assert!(refused(&scene, moved(&[], [1.0, 0.0, 0.0])).starts_with("No object is selected"));
    // Typed numbers are the place.
    let typed = Place {
        moved: [1.0, 2.0, 3.0],
        turned: turned_by([0.0, 0.0, 90.0]),
        scaled: [1.0, 2.0, 1.0],
        pivot: [0.0; 3],
    };
    let placed = step(
        &scene,
        SceneOp::Place {
            object: 0,
            place: typed,
        },
    );
    assert_eq!(placed.objects[&0].place, typed);
    let none = Place {
        scaled: [0.0; 3],
        ..typed
    };
    assert!(
        refused(
            &scene,
            SceneOp::Place {
                object: 0,
                place: none
            }
        )
        .contains("scale of 0")
    );
}

#[test]
fn an_object_and_what_hangs_on_it_move_as_one_and_only_once() {
    let scene = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        moved(&[1], [5.0, 0.0, 0.0]),
        SceneOp::Reparent {
            objects: vec![1],
            parent: Some(0),
            keep: true,
        },
    ]);
    // Both selected: the child goes along with its parent, not twice as far.
    let both = step(&scene, moved(&[0, 1], [0.0, 2.0, 0.0]));
    near(origin_of(&both, 0), [0.0, 2.0, 0.0]);
    near(origin_of(&both, 1), [5.0, 2.0, 0.0]);
    // A turn of the parent swings the child around it.
    let swung = step(&scene, turned(&[0], [0.0, 90.0, 0.0], Axes::World));
    near(origin_of(&swung, 1), [0.0, 0.0, -5.0]);
}

#[test]
fn hanging_an_object_elsewhere_keeps_it_where_it_is_and_a_ring_is_refused() {
    let scene = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        moved(&[0], [4.0, 0.0, 0.0]),
        turned(&[0], [0.0, 30.0, 0.0], Axes::Local),
        scaled(&[0], [2.0; 3], Axes::Local),
        moved(&[1], [0.0, 3.0, 1.0]),
        turned(&[1], [20.0, 0.0, 70.0], Axes::Local),
    ]);
    let hung = step(
        &scene,
        SceneOp::Reparent {
            objects: vec![1],
            parent: Some(0),
            keep: true,
        },
    );
    assert_eq!(hung.objects[&1].parent, Some(0));
    assert_eq!(
        in_scene(&hung, 1),
        in_scene(&scene, 1),
        "it stays where it is in the scene"
    );
    assert!(hung.objects[&1].place != scene.objects[&1].place);
    // And back out again.
    let out = step(
        &hung,
        SceneOp::Reparent {
            objects: vec![1],
            parent: None,
            keep: true,
        },
    );
    assert_eq!(in_scene(&out, 1), in_scene(&scene, 1));
    // Not kept: its numbers stay and it moves with the space it now hangs in.
    let jumped = step(
        &scene,
        SceneOp::Reparent {
            objects: vec![1],
            parent: Some(0),
            keep: false,
        },
    );
    assert_eq!(jumped.objects[&1].place, scene.objects[&1].place);
    assert!(in_scene(&jumped, 1) != in_scene(&scene, 1));
    // A ring: 0 on 1 while 1 hangs on 0, at any depth, and an object on itself.
    let deep = step(
        &hung,
        SceneOp::Reparent {
            objects: vec![2],
            parent: Some(1),
            keep: true,
        },
    );
    for (object, parent) in [(0, 1), (0, 2), (0, 0)] {
        let ring = SceneOp::Reparent {
            objects: vec![object],
            parent: Some(parent),
            keep: true,
        };
        let said = refused(&deep, ring);
        assert!(said.contains("cannot hang on"), "{said}");
    }
    assert_eq!(deep.tree(), [(0, 0), (1, 1), (2, 2)]);
}

#[test]
fn a_pose_no_place_can_hold_is_refused_and_says_what_it_comes_from() {
    let scene = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        scaled(&[0], [1.0, 3.0, 1.0], Axes::Local),
        turned(&[1], [0.0, 0.0, 30.0], Axes::Local),
    ]);
    // Turned, and hung on an object scaled unevenly: to stay where it is, it would have to be sheared.
    let hang = SceneOp::Reparent {
        objects: vec![1],
        parent: Some(0),
        keep: true,
    };
    let said = refused(&scene, hang);
    assert!(
        said.starts_with("\"Box 2\" cannot stay where it is under that object"),
        "{said}"
    );
    assert!(said.contains("sheared") && said.contains("scaled unevenly"));
    // Hung without keeping its place it is a place; a turn about the scene's axes is then the same shear.
    let hung = step(
        &scene,
        SceneOp::Reparent {
            objects: vec![1],
            parent: Some(0),
            keep: false,
        },
    );
    let said = refused(&hung, turned(&[1], [0.0, 0.0, 20.0], Axes::World));
    assert!(
        said.starts_with("\"Box 2\" cannot be turned or scaled that way"),
        "{said}"
    );
    // About its own axes it turns: that is a place under any parent.
    step(&hung, turned(&[1], [0.0, 0.0, 20.0], Axes::Local));
    // An uneven scale along the scene's axes of a turned object is a shear too; an even one is not.
    let said = refused(&scene, scaled(&[1], [2.0, 1.0, 1.0], Axes::World));
    assert!(said.contains("sheared"));
    step(&scene, scaled(&[1], [2.0; 3], Axes::World));
}

#[test]
fn a_linked_copy_changes_with_its_original_until_it_is_made_independent() {
    let scene = built(vec![
        a_box([2.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        moved(&[1], [5.0, 0.0, 0.0]),
    ]);
    assert_eq!(scene.objects[&1].name, "Box copy");
    assert_eq!(scene.objects[&1].mesh, scene.objects[&0].mesh);
    assert_eq!(scene.meshes.len(), 1);
    let lift = |object| SceneOp::Mesh {
        object,
        step: MeshStep::Edit {
            op: Op::Extrude {
                faces: vec![0],
                by: [0.0, 0.0, 1.0],
            },
        },
    };
    // An edit of the shared mesh, made through either, shows in both.
    let edited = apply(&scene, &lift(1), &Blobs::new()).unwrap();
    assert_eq!(edited.notes, ["Linked to it and changed with it: \"Box\"."]);
    assert!(edited.outcome.is_some());
    assert_eq!(triangles(&edited.scene, 0), triangles(&edited.scene, 1));
    assert!(triangles(&edited.scene, 0) > 12);
    // Independent: a mesh of its own, the same shape until one of them changes.
    let own = step(&scene, SceneOp::Independent { objects: vec![1] });
    assert!(own.objects[&1].mesh != own.objects[&0].mesh);
    assert_eq!(own.meshes.len(), 2);
    assert_eq!(in_scene(&own, 1), in_scene(&scene, 1));
    let after = apply(&own, &lift(0), &Blobs::new()).unwrap();
    assert!(after.notes.is_empty());
    assert_eq!(triangles(&after.scene, 1), 12);
    assert!(triangles(&after.scene, 0) > 12);
    let said = refused(
        &own,
        SceneOp::Independent {
            objects: vec![0, 1],
        },
    );
    assert!(said.starts_with("None of these is linked"));
    // A copy that is not linked has a mesh of its own from the start.
    let apart = step(
        &scene,
        SceneOp::Duplicate {
            objects: vec![0],
            linked: false,
        },
    );
    assert_eq!(apart.objects[&2].name, "Box copy 2");
    assert!(apart.objects[&2].mesh != apart.objects[&0].mesh);
    assert_eq!(apart.users(apart.objects[&0].mesh.unwrap()), [0, 1]);
}

#[test]
fn a_locked_object_is_not_reshaped_through_an_object_linked_to_it() {
    let scene = built(vec![
        a_box([2.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        SceneOp::Lock {
            objects: vec![0],
            locked: true,
        },
    ]);
    assert_eq!(scene.objects[&1].mesh, scene.objects[&0].mesh);
    // The copy is not locked, and its mesh is the locked box's: what would change the one changes the other.
    let lift = SceneOp::Mesh {
        object: 1,
        step: MeshStep::Edit {
            op: Op::Extrude {
                faces: vec![0],
                by: [0.0, 0.0, 1.0],
            },
        },
    };
    let split = SceneOp::Split {
        object: 1,
        faces: vec![0],
    };
    for op in [lift.clone(), split] {
        let said = refused(&scene, op);
        assert!(
            said.starts_with("\"Box\" is locked: unlock it first"),
            "{said}"
        );
    }
    assert_eq!(triangles(&scene, 0), 12);
    // The copy is still moved, and reshaped once its mesh is its own or the box is unlocked.
    step(&scene, moved(&[1], [1.0, 0.0, 0.0]));
    let own = step(&scene, SceneOp::Independent { objects: vec![1] });
    let after = step(&own, lift.clone());
    assert!(triangles(&after, 1) > 12 && triangles(&after, 0) == 12);
    let unlocked = step(
        &scene,
        SceneOp::Lock {
            objects: vec![0],
            locked: false,
        },
    );
    assert!(triangles(&step(&unlocked, lift), 0) > 12);
}

#[test]
fn a_copy_takes_what_hangs_on_the_object_and_copies_stay_linked_to_one_another() {
    let scene = built(vec![
        a_box([1.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        SceneOp::Reparent {
            objects: vec![1],
            parent: Some(0),
            keep: true,
        },
        SceneOp::CollectionAdd {
            name: "Blades".into(),
        },
        SceneOp::CollectionPut {
            collection: 0,
            objects: vec![1],
            inside: true,
        },
    ]);
    let made = apply(
        &scene,
        &SceneOp::Duplicate {
            objects: vec![0, 1],
            linked: false,
        },
        &Blobs::new(),
    )
    .unwrap();
    // The child was selected too, and is copied once, under the copy of its parent.
    assert_eq!(made.objects, [2]);
    let copy = made.scene;
    assert_eq!(copy.objects.len(), 4);
    assert_eq!(copy.objects[&3].parent, Some(2));
    assert_eq!(copy.objects[&2].parent, None);
    // The two copies showed one mesh and show one mesh again: their own, not the originals'.
    assert_eq!(copy.objects[&2].mesh, copy.objects[&3].mesh);
    assert!(copy.objects[&2].mesh != copy.objects[&0].mesh);
    assert_eq!(copy.meshes.len(), 2);
    assert_eq!(in_scene(&copy, 3), in_scene(&copy, 1));
    assert!(copy.collections[&0].objects.contains(&3));
}

#[test]
fn hidden_locked_and_left_out_of_the_export_are_three_separate_things() {
    let scene = built(vec![a_box([1.0; 3]), a_box([1.0; 3])]);
    let hidden = step(
        &scene,
        SceneOp::Hide {
            objects: vec![0],
            hidden: true,
        },
    );
    assert!(hidden.objects[&0].hidden && hidden.objects[&0].exported && !hidden.objects[&0].locked);
    let left_out = step(
        &scene,
        SceneOp::Export {
            objects: vec![0],
            exported: false,
        },
    );
    assert!(!left_out.objects[&0].exported && !left_out.objects[&0].hidden);
    let locked = step(
        &scene,
        SceneOp::Lock {
            objects: vec![0],
            locked: true,
        },
    );
    assert!(locked.objects[&0].locked && locked.objects[&0].exported && !locked.objects[&0].hidden);
    // Locked: not moved, reshaped, joined, split or removed, alone or among others.
    let lift = SceneOp::Mesh {
        object: 0,
        step: MeshStep::Edit {
            op: Op::Flip { faces: vec![0] },
        },
    };
    for op in [
        moved(&[1, 0], [1.0, 0.0, 0.0]),
        lift,
        SceneOp::Remove { objects: vec![0] },
        SceneOp::Merge {
            objects: vec![1, 0],
        },
        SceneOp::Split {
            object: 0,
            faces: vec![0],
        },
        SceneOp::Pivot {
            object: 0,
            pivot: [1.0; 3],
        },
        SceneOp::Origin {
            object: 0,
            to: [1.0; 3],
            stays: true,
        },
        SceneOp::Reparent {
            objects: vec![0],
            parent: Some(1),
            keep: true,
        },
        SceneOp::Group {
            objects: vec![0],
            name: "G".into(),
        },
    ] {
        let said = refused(&locked, op);
        assert!(
            said.starts_with("\"Box\" is locked: unlock it first"),
            "{said}"
        );
    }
    // It is still named, hidden, copied and unlocked.
    let renamed = step(
        &locked,
        SceneOp::Rename {
            object: 0,
            name: "Blade".into(),
        },
    );
    assert_eq!(renamed.objects[&0].name, "Blade");
    step(
        &locked,
        SceneOp::Hide {
            objects: vec![0],
            hidden: true,
        },
    );
    step(
        &locked,
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
    );
    let unlocked = step(
        &locked,
        SceneOp::Lock {
            objects: vec![0],
            locked: false,
        },
    );
    step(&unlocked, moved(&[0], [1.0, 0.0, 0.0]));
}

#[test]
fn grouping_keeps_places_ordering_lists_and_removing_takes_what_hangs_on_an_object() {
    let scene = built(vec![
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        a_box([1.0; 3]),
        moved(&[1], [3.0, 0.0, 0.0]),
        moved(&[2], [0.0, 3.0, 0.0]),
        SceneOp::CollectionAdd {
            name: "Parts".into(),
        },
        SceneOp::CollectionPut {
            collection: 0,
            objects: vec![1, 2],
            inside: true,
        },
    ]);
    let made_group = apply(
        &scene,
        &SceneOp::Group {
            objects: vec![1, 2],
            name: "Guard".into(),
        },
        &Blobs::new(),
    )
    .unwrap();
    assert_eq!(made_group.objects, [3]);
    let grouped = made_group.scene;
    assert_eq!(grouped.objects[&3].mesh, None);
    assert_eq!(grouped.tree(), [(0, 0), (3, 0), (1, 1), (2, 1)]);
    assert_eq!(in_scene(&grouped, 1), in_scene(&scene, 1));
    assert_eq!(in_scene(&grouped, 2), in_scene(&scene, 2));
    // Listed elsewhere: 2 before 1 under the group, the first object last.
    let ordered = step(
        &grouped,
        SceneOp::Order {
            object: 2,
            before: Some(1),
        },
    );
    let ordered = step(
        &ordered,
        SceneOp::Order {
            object: 0,
            before: None,
        },
    );
    assert_eq!(ordered.tree(), [(3, 0), (2, 1), (1, 1), (0, 0)]);
    assert!(
        refused(
            &grouped,
            SceneOp::Order {
                object: 1,
                before: Some(1)
            }
        )
        .contains("before itself")
    );
    // Removed with what hangs on it; its meshes go, and so do its places in collections.
    let gone = apply(
        &grouped,
        &SceneOp::Remove { objects: vec![3] },
        &Blobs::new(),
    )
    .unwrap();
    assert_eq!(gone.notes, ["2 objects that hung on them went with them."]);
    assert_eq!(gone.scene.tree(), [(0, 0)]);
    assert_eq!(gone.scene.meshes.len(), 1);
    assert!(gone.scene.collections[&0].objects.is_empty());
    // A number is never given twice: the next object is 4, not one of those that are gone.
    let next = apply(&gone.scene, &a_box([1.0; 3]), &Blobs::new()).unwrap();
    assert_eq!(next.objects, [4]);
    assert!(next.scene.meshes.keys().all(|id| *id == 0 || *id > 2));
    let said = refused(
        &gone.scene,
        SceneOp::Rename {
            object: 1,
            name: "x".into(),
        },
    );
    assert!(said.contains("object 1 is no longer in the scene"));
}

#[test]
fn meshes_are_joined_where_they_stand_and_faces_are_split_off_in_place() {
    let scene = built(vec![
        a_box([2.0; 3]),
        a_box([1.0; 3]),
        moved(&[0], [1.0, 0.0, 0.0]),
        turned(&[0], [0.0, 45.0, 0.0], Axes::Local),
        moved(&[1], [0.0, 4.0, 0.0]),
        turned(&[1], [30.0, 0.0, 0.0], Axes::Local),
        scaled(&[1], [1.0, 2.0, 1.0], Axes::Local),
    ]);
    let mut both = in_scene(&scene, 0);
    both.extend(in_scene(&scene, 1));
    both.sort_unstable();
    let joined = apply(
        &scene,
        &SceneOp::Merge {
            objects: vec![0, 1],
        },
        &Blobs::new(),
    )
    .unwrap();
    assert_eq!(joined.objects, [0]);
    let joined = joined.scene;
    assert_eq!(joined.tree(), [(0, 0)]);
    assert_eq!(joined.meshes.len(), 1);
    assert_eq!(
        in_scene(&joined, 0),
        both,
        "every point stays where it was in the scene"
    );
    assert_eq!(triangles(&joined, 0), 24);
    assert_eq!(joined.objects[&0].place, scene.objects[&0].place);
    // Split: six of the twelve faces leave for a new object in the same place.
    let source = joined
        .mesh(joined.objects[&0].mesh.unwrap())
        .unwrap()
        .source()
        .unwrap();
    let faces: Vec<u32> = source.faces.keys().copied().skip(6).collect();
    let split = apply(
        &joined,
        &SceneOp::Split {
            object: 0,
            faces: faces.clone(),
        },
        &Blobs::new(),
    )
    .unwrap();
    assert_eq!(split.objects, [2]);
    let split = split.scene;
    assert_eq!(split.objects[&2].name, "Box part");
    assert_eq!(split.tree(), [(0, 0), (2, 0)]);
    assert_eq!((triangles(&split, 0), triangles(&split, 2)), (12, 12));
    assert_eq!(in_scene(&split, 0), in_scene(&scene, 0));
    assert_eq!(in_scene(&split, 2), in_scene(&scene, 1));
    // Refused: one object, an object that others hang on, a group, all faces, none, a face that is gone.
    assert!(refused(&scene, SceneOp::Merge { objects: vec![0] }).contains("two objects or more"));
    let hung = step(&scene, a_box([1.0; 3]));
    let hung = step(
        &hung,
        SceneOp::Reparent {
            objects: vec![2],
            parent: Some(1),
            keep: false,
        },
    );
    assert!(
        refused(
            &hung,
            SceneOp::Merge {
                objects: vec![0, 1]
            }
        )
        .starts_with("Objects hang on \"Box 2\"")
    );
    let group = step(
        &scene,
        SceneOp::AddGroup {
            name: "G".into(),
            parent: None,
        },
    );
    assert!(
        refused(
            &group,
            SceneOp::Merge {
                objects: vec![0, 2]
            }
        )
        .starts_with("\"G\" has no mesh")
    );
    let all: Vec<u32> = source.faces.keys().copied().collect();
    assert!(
        refused(
            &joined,
            SceneOp::Split {
                object: 0,
                faces: all
            }
        )
        .contains("all the faces")
    );
    assert!(
        refused(
            &joined,
            SceneOp::Split {
                object: 0,
                faces: vec![]
            }
        )
        .starts_with("No face")
    );
    assert!(
        refused(
            &joined,
            SceneOp::Split {
                object: 0,
                faces: vec![999]
            }
        )
        .starts_with("Face 999")
    );
}

#[test]
fn a_meshs_origin_moves_and_what_hangs_on_its_objects_stays_where_it_stands() {
    // A sphere hangs on the box, another on the box's linked copy, which stands turned and scaled; a linked copy
    // of the box hangs on the box itself.
    let ball = |parent| SceneOp::AddPrimitive {
        prim: Prim::Sphere {
            radius: 0.5,
            around: 6,
            rings: 4,
        },
        name: None,
        parent: Some(parent),
    };
    let scene = built(vec![
        a_box([2.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        moved(&[1], [5.0, 0.0, 0.0]),
        turned(&[1], [0.0, 90.0, 0.0], Axes::Local),
        scaled(&[1], [2.0, 1.0, 1.0], Axes::Local),
        ball(0),
        moved(&[2], [5.0, 1.0, 0.0]),
        ball(1),
        moved(&[3], [0.0, 3.0, 0.0]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        SceneOp::Reparent {
            objects: vec![4],
            parent: Some(0),
            keep: true,
        },
        moved(&[4], [0.0, 0.0, 4.0]),
    ]);
    assert_eq!(scene.objects[&4].parent, Some(0));
    let made = apply(
        &scene,
        &SceneOp::Origin {
            object: 0,
            to: [1.0, -1.0, 1.0],
            stays: true,
        },
        &Blobs::new(),
    )
    .unwrap();
    // The copy of the box took a copy of the sphere that hangs on it along: six objects, four of them hung.
    assert_eq!(scene.order.len(), 6);
    assert_eq!(scene.objects[&5].parent, Some(4));
    for &id in &scene.order {
        assert_eq!(
            in_scene(&made.scene, id),
            in_scene(&scene, id),
            "object {id}"
        );
    }
    assert!(
        (made.notes.iter()).any(|n| n == "4 objects that hang on them stay where they stand."),
        "{:?}",
        made.notes
    );
}

#[test]
fn a_meshs_origin_moves_and_no_object_that_shows_it_does() {
    let scene = built(vec![
        a_box([2.0; 3]),
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
        moved(&[1], [5.0, 0.0, 0.0]),
        turned(&[1], [0.0, 90.0, 0.0], Axes::Local),
        scaled(&[1], [2.0, 1.0, 1.0], Axes::Local),
        SceneOp::Pivot {
            object: 1,
            pivot: [1.0, 0.0, 0.0],
        },
    ]);
    let made_origin = apply(
        &scene,
        &SceneOp::Origin {
            object: 0,
            to: [1.0, -1.0, 1.0],
            stays: true,
        },
        &Blobs::new(),
    )
    .unwrap();
    assert_eq!(
        made_origin.notes,
        ["Linked to it and changed with it: \"Box copy\"."]
    );
    let after = made_origin.scene;
    assert_eq!(in_scene(&after, 0), in_scene(&scene, 0));
    assert_eq!(in_scene(&after, 1), in_scene(&scene, 1));
    // The mesh itself moved: its corner at 1, -1, 1 is its origin now.
    let source = after
        .mesh(after.objects[&0].mesh.unwrap())
        .unwrap()
        .source()
        .unwrap();
    assert!(source.points.values().any(|p| p.at == [0.0, 0.0, 0.0]));
    assert!(
        source
            .points
            .values()
            .all(|p| p.at.iter().all(|v| (-2.0..=2.0).contains(v)))
    );
    // Each pivot is the same point of the scene as before.
    let pivot = |s: &Scene| {
        point(
            &s.world(1).unwrap(),
            s.objects[&1].place.pivot.map(f64::from),
        )
    };
    near(pivot(&after), pivot(&scene));
    assert!(
        refused(
            &scene,
            SceneOp::Origin {
                object: 0,
                to: [0.0; 3],
                stays: true,
            }
        )
        .contains("there already")
    );
    assert!(
        refused(
            &scene,
            SceneOp::Origin {
                object: 0,
                to: [f32::NAN; 3],
                stays: true,
            }
        )
        .contains("numbers")
    );
}

#[test]
fn collections_and_pictures_are_named_and_let_go() {
    let picture = Reference {
        path: "pictures/blade.dds".into(),
        sha256: "ab".repeat(32),
        size: 10,
    };
    let scene = built(vec![
        a_box([1.0; 3]),
        SceneOp::CollectionAdd {
            name: "Blade".into(),
        },
        SceneOp::CollectionPut {
            collection: 0,
            objects: vec![0],
            inside: true,
        },
        SceneOp::RefAdd {
            reference: picture.clone(),
        },
        SceneOp::Picture {
            objects: vec![0],
            picture: Some(0),
        },
    ]);
    assert_eq!(scene.objects[&0].picture, Some(0));
    assert_eq!(scene.refs[&0], picture);
    assert!(scene.collections[&0].objects.contains(&0));
    let renamed = step(
        &scene,
        SceneOp::CollectionRename {
            collection: 0,
            name: "Edge".into(),
        },
    );
    assert_eq!(renamed.collections[&0].name, "Edge");
    let out = step(
        &scene,
        SceneOp::CollectionPut {
            collection: 0,
            objects: vec![0],
            inside: false,
        },
    );
    assert!(out.collections[&0].objects.is_empty());
    // A collection removed takes no object with it.
    let without = step(&scene, SceneOp::CollectionRemove { collection: 0 });
    assert!(without.collections.is_empty() && without.objects.len() == 1);
    assert!(
        refused(&without, SceneOp::CollectionRemove { collection: 0 }).contains("collection 0")
    );
    // A picture in use is not let go; found again elsewhere, the objects still name it.
    assert!(
        refused(&scene, SceneOp::RefRemove { id: 0 })
            .starts_with("\"Box\" is drawn with that picture")
    );
    let moved_file = Reference {
        path: "art/blade.dds".into(),
        ..picture.clone()
    };
    let relinked = step(
        &scene,
        SceneOp::RefRelink {
            id: 0,
            reference: moved_file.clone(),
        },
    );
    assert_eq!(relinked.refs[&0], moved_file);
    assert_eq!(relinked.objects[&0].picture, Some(0));
    let bare = step(
        &scene,
        SceneOp::Picture {
            objects: vec![0],
            picture: None,
        },
    );
    step(&bare, SceneOp::RefRemove { id: 0 });
    assert!(
        refused(
            &scene,
            SceneOp::Picture {
                objects: vec![0],
                picture: Some(4)
            }
        )
        .contains("picture 4")
    );
    let no_sum = Reference {
        sha256: "xyz".into(),
        ..picture
    };
    assert!(refused(&scene, SceneOp::RefAdd { reference: no_sum }).contains("SHA-256"));
}

#[test]
fn a_refused_step_changes_nothing_and_steps_are_written_down_and_made_again_the_same() {
    let ops = vec![
        a_box([1.0, 2.0, 3.0]),
        SceneOp::AddPrimitive {
            prim: Prim::Cylinder {
                radius: 0.5,
                height: 2.0,
                sides: 8,
                ends: true,
            },
            name: Some("Grip".into()),
            parent: Some(0),
        },
        turned(&[1], [10.0, 20.0, 30.0], Axes::World),
        SceneOp::Duplicate {
            objects: vec![1],
            linked: true,
        },
        SceneOp::Mesh {
            object: 2,
            step: MeshStep::Edit {
                op: Op::Transform {
                    points: vec![0, 1],
                    m: [
                        [1.0, 0.0, 0.0, 0.25],
                        [0.0, 1.0, 0.0, 0.0],
                        [0.0, 0.0, 1.0, 0.0],
                    ],
                    how: How::Move,
                },
            },
        },
        SceneOp::Split {
            object: 0,
            faces: vec![0],
        },
        SceneOp::Merge {
            objects: vec![0, 3],
        },
        SceneOp::Group {
            objects: vec![1, 2],
            name: "Hilt".into(),
        },
    ];
    let scene = built(ops.clone());
    let before = scene.clone();
    refused(
        &scene,
        SceneOp::Reparent {
            objects: vec![4],
            parent: Some(1),
            keep: true,
        },
    );
    refused(
        &scene,
        SceneOp::Merge {
            objects: vec![0, 4],
        },
    );
    assert_eq!(scene, before);
    // Written down and read back, the steps are the same steps and make the same scene, to the bit.
    let written = serde_json::to_string(&ops).unwrap();
    let read: Vec<SceneOp> = serde_json::from_str(&written).unwrap();
    assert_eq!(read, ops);
    let again = built(read);
    assert_eq!(again, scene);
    for (id, mesh) in &scene.meshes {
        assert_eq!(mesh.bytes, again.meshes[id].bytes);
    }
    assert!(written.starts_with(r#"[{"op":"addPrimitive","prim":{"shape":"box","size":[1.0,2.0,3.0]},"name":null,"parent":null}"#));
    // In words, on the scene a step is made on.
    assert_eq!(
        turned(&[1], [0.0, 90.0, 0.0], Axes::World).words(&scene),
        "Turned \"Grip\" by 0, 90, 0 degrees about the scene's axes"
    );
    assert_eq!(
        moved(&[0, 1], [1.0, 0.0, 0.0]).words(&scene),
        "Moved 2 objects by 1, 0, 0 along the scene's axes"
    );
    assert_eq!(
        SceneOp::Remove { objects: vec![77] }.words(&scene),
        "object 77 removed"
    );
}
