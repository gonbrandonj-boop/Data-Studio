//! A log that stops being made, and numbers that are given once ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::prim::Prim;
use super::super::project;
use super::super::refs::Reference;
use super::super::tests::{a_box, moved};
use super::*;

fn op(keep: usize, op: SceneOp) -> Entry {
    Entry::Step {
        keep,
        step: Step::Op { op },
    }
}

fn check(id: u32, name: &str) -> Entry {
    Entry::Check {
        id,
        name: name.into(),
        at: 7,
    }
}

fn names(h: &History) -> Vec<(u32, String)> {
    h.checkpoints()
        .map(|(id, c)| (id, c.name.clone()))
        .collect()
}

fn sphere() -> SceneOp {
    SceneOp::AddPrimitive {
        prim: Prim::Sphere {
            radius: 1.0,
            around: 6,
            rings: 4,
        },
        name: None,
        parent: None,
    }
}

fn picture(name: &str) -> SceneOp {
    SceneOp::RefAdd {
        reference: Reference {
            path: format!("{name}.dds"),
            sha256: "ab".repeat(32),
            size: 12,
        },
    }
}

#[test]
fn a_log_is_made_up_to_the_step_that_can_no_longer_be_made_and_says_which() {
    let log = vec![
        op(0, a_box([1.0; 3])),
        op(1, moved(&[0], [1.0, 0.0, 0.0])),
        check(0, "Before"),
        // It reads, and names an object that is not there: it cannot be made.
        op(2, moved(&[5], [1.0, 0.0, 0.0])),
        // Good in itself, and after the stop: never made.
        op(3, a_box([2.0; 3])),
        check(1, "After"),
    ];
    // Refused whole by the strict reading, as before.
    let said = (History::from_log(log.clone(), Blobs::new()).unwrap_err()).to_string();
    assert!(
        said.starts_with("Step 3 of the project cannot be made again:"),
        "{said}"
    );
    let Replayed {
        history: mut h,
        stop,
    } = History::from_log_through(log.clone(), Blobs::new());
    let stop = stop.unwrap();
    assert_eq!((stop.entry, stop.step), (3, Some(3)));
    assert!(
        stop.why.contains("object 5 is no longer in the scene"),
        "{}",
        stop.why
    );
    assert!(
        stop.words()
            .starts_with("Step 3 of the project cannot be made again:")
    );
    // What came back is the log before the stop, made: two steps, the checkpoint made before it, not the later.
    assert_eq!(h.log(), &log[..3]);
    assert_eq!(h.steps().1, 2);
    assert_eq!(h.steps().0.len(), 2);
    assert_eq!(names(&h), [(0, "Before".to_owned())]);
    let strict = History::from_log(log[..3].to_vec(), Blobs::new()).unwrap();
    assert_eq!(h.scene(), strict.scene());
    assert_eq!(
        h.scene().objects.len(),
        1,
        "the box after the stop was not made"
    );
    // The same again: where a log stops does not depend on when it is asked.
    let again = History::from_log_through(log.clone(), Blobs::new());
    assert_eq!(again.stop, Some(stop));
    assert_eq!(again.history.log(), h.log());
    // It is a history like any other: steps, undo, the checkpoint.
    h.step(a_box([3.0; 3])).unwrap();
    assert!(h.undo().unwrap() && h.undo().unwrap());
    h.restore(0).unwrap();
    assert_eq!(h.scene().objects.len(), 1);
}

#[test]
fn a_step_that_cannot_be_made_stops_nothing_while_it_is_undone_or_dropped() {
    let bad = moved(&[5], [1.0, 0.0, 0.0]);
    // Undone at the end.
    let undone = vec![op(0, a_box([1.0; 3])), op(1, bad.clone()), Entry::Done(1)];
    let made = History::from_log_through(undone.clone(), Blobs::new());
    assert!(made.stop.is_none());
    assert_eq!(
        (made.history.steps().1, made.history.log()),
        (1, &undone[..])
    );
    // Dropped by the step made after an undo.
    let dropped = vec![
        op(0, a_box([1.0; 3])),
        op(1, bad),
        Entry::Done(1),
        op(1, moved(&[0], [1.0, 0.0, 0.0])),
    ];
    let made = History::from_log_through(dropped, Blobs::new());
    assert!(made.stop.is_none());
    assert_eq!(made.history.steps().1, 2);
}

#[test]
fn a_log_cut_at_a_stop_never_brings_back_a_dropped_step_that_cannot_be_made() {
    let bad = || moved(&[5], [1.0, 0.0, 0.0]);
    // The second step cannot be made; it was undone, and the entry after the undo says what cannot be. Cut there,
    // the log would end with the bad step in effect: it is cut before that step, and that is the stop said.
    let log = vec![
        op(0, a_box([1.0; 3])),
        op(1, bad()),
        Entry::Done(9),
        op(1, a_box([2.0; 3])),
    ];
    let made = History::from_log_through(log.clone(), Blobs::new());
    let stop = made.stop.unwrap();
    assert_eq!((stop.entry, stop.step), (1, Some(2)));
    assert_eq!(made.history.log(), &log[..1]);
    assert_eq!(made.history.steps().1, 1);
    assert_eq!(made.history.scene().objects.len(), 1);
}

#[test]
fn an_entry_that_says_what_cannot_be_stops_the_log_there_and_what_stood_before_opens() {
    let good = || vec![op(0, a_box([1.0; 3])), check(0, "A")];
    for (bad, why) in [
        (
            op(5, a_box([1.0; 3])),
            "a step follows 5 others where 1 stand",
        ),
        (Entry::Done(4), "4 steps are said to be in effect of 1"),
        (check(0, "Twice"), "checkpoint 0 is made twice"),
        (Entry::Drop(8), "lets go of a checkpoint never made"),
        (Entry::Blob("cd".repeat(32)), "is not in it"),
        (
            Entry::Step {
                keep: 1,
                step: Step::Restore { checkpoint: 3 },
            },
            "Checkpoint 3 is not in this project",
        ),
    ] {
        let mut log = good();
        log.push(bad);
        // Good in itself, and after the stop: never made.
        log.push(check(5, "Later"));
        let made = History::from_log_through(log.clone(), Blobs::new());
        let stop = made.stop.unwrap();
        assert_eq!(stop.entry, 2, "{why}");
        assert!(stop.why.contains(why), "{}", stop.why);
        assert_eq!(made.history.log(), &log[..2], "{why}");
        assert_eq!(names(&made.history), [(0, "A".to_owned())], "{why}");
        assert_eq!(made.history.scene().objects.len(), 1, "{why}");
    }
}

#[test]
fn a_number_an_undo_took_back_is_not_given_to_another_thing() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    h.step(SceneOp::CollectionAdd { name: "A".into() }).unwrap();
    h.step(picture("a")).unwrap();
    // All but the first box are taken back; what is made now takes none of their numbers.
    let before = h.log().len();
    h.go(1).unwrap();
    h.step(sphere()).unwrap();
    assert_eq!(
        h.scene().order,
        [0, 2],
        "the sphere is not object 1, which was the second box"
    );
    assert_eq!(
        h.scene().objects[&2].mesh,
        Some(2),
        "nor is its mesh the second box's"
    );
    // The log says the numbering when the steps are taken back, once, so the same numbers come out when it is made
    // again, also by a studio that opened the project between the undo and the step.
    assert_eq!(
        h.log()[before..],
        [
            Entry::Floor(Numbering {
                objects: 2,
                meshes: 2,
                collections: 1,
                refs: 1
            }),
            Entry::Done(1),
            op(1, sphere())
        ]
    );
    h.step(SceneOp::CollectionAdd { name: "B".into() }).unwrap();
    h.step(picture("b")).unwrap();
    assert_eq!(
        h.scene().collections.keys().copied().collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(h.scene().refs.keys().copied().collect::<Vec<_>>(), [1]);
    // A step that needs no raising says none.
    assert!(matches!(h.log().last(), Some(Entry::Step { .. })));
    assert_eq!(
        h.log()
            .iter()
            .filter(|e| matches!(e, Entry::Floor(_)))
            .count(),
        1
    );
    // Made again from the log, from a file, and after undo and redo: the same scene, the same numbers.
    let again = History::from_log(h.log().to_vec(), h.blobs().clone()).unwrap();
    assert_eq!(again.scene(), h.scene());
    assert_eq!(again.top(), h.top());
    let head = project::Head {
        title: "T".into(),
        studio: "test".into(),
        at: 1,
        kept_of: None,
        named_from: None,
    };
    let read = project::read(&project::whole(&head, &h).unwrap()).unwrap();
    assert_eq!(read.log, h.log());
    let mut opened = History::from_log(read.log, read.blobs).unwrap();
    assert_eq!(opened.scene(), h.scene());
    let scene = h.scene().clone();
    opened.go(0).unwrap();
    opened.go(4).unwrap();
    assert_eq!(opened.scene(), &scene);
    // And what is made after that undo goes on above everything given so far.
    opened.go(1).unwrap();
    opened.step(a_box([3.0; 3])).unwrap();
    assert_eq!(opened.scene().order, [0, 3]);
}

#[test]
fn a_checkpoint_gone_back_to_does_not_hand_out_a_number_given_since() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    let both = h.checkpoint("Both", 1).unwrap();
    h.undo().unwrap();
    h.step(sphere()).unwrap();
    assert_eq!(h.scene().order, [0, 2]);
    h.restore(both).unwrap();
    assert_eq!(
        h.scene().order,
        [0, 1],
        "the checkpoint's own objects, by their own numbers"
    );
    h.step(a_box([3.0; 3])).unwrap();
    assert_eq!(h.scene().order, [0, 1, 3], "not 2: that was the sphere");
    let again = History::from_log(h.log().to_vec(), Blobs::new()).unwrap();
    assert_eq!(again.scene(), h.scene());
}

#[test]
fn a_linked_copy_taken_back_leaves_neither_its_number_nor_its_meshs_to_the_next() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(SceneOp::Duplicate {
        objects: vec![0],
        linked: false,
    })
    .unwrap();
    assert_eq!(h.scene().objects[&1].mesh, Some(1));
    h.undo().unwrap();
    h.step(SceneOp::Duplicate {
        objects: vec![0],
        linked: true,
    })
    .unwrap();
    assert_eq!(h.scene().order, [0, 2]);
    assert_eq!(
        h.scene().objects[&2].mesh,
        Some(0),
        "linked: the first box's mesh"
    );
    h.step(SceneOp::Independent { objects: vec![2] }).unwrap();
    assert_eq!(
        h.scene().objects[&2].mesh,
        Some(2),
        "not mesh 1, which the undone copy had"
    );
    // Redo is gone with the branch; undo and redo of what is there give the same numbers again.
    let scene = h.scene().clone();
    h.go(1).unwrap();
    h.go(3).unwrap();
    assert_eq!(h.scene(), &scene);
}

#[test]
fn a_refused_step_after_an_undo_leaves_the_log_the_steps_and_redo_as_they_were() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    h.undo().unwrap();
    let (log, steps, scene, top) = (
        h.log().to_vec(),
        (h.steps().0.to_vec(), h.steps().1),
        h.scene().clone(),
        h.top(),
    );
    let said = (h.step(moved(&[9], [1.0, 0.0, 0.0])).unwrap_err()).to_string();
    assert!(said.contains("Nothing was changed"), "{said}");
    assert_eq!(
        h.log(),
        log,
        "no numbering is written for a step that was not made"
    );
    assert_eq!((h.steps().0.to_vec(), h.steps().1), steps);
    assert_eq!((h.scene(), h.top()), (&scene, top));
    assert!(h.can_redo());
    assert!(h.redo().unwrap());
    assert_eq!(
        h.scene().order,
        [0, 1],
        "the step made again has the number it had"
    );
}

#[test]
fn a_step_that_cannot_be_made_again_leaves_what_the_steps_are_said_as() {
    // A log whose third step cannot be made, undone: redo is refused and no step's words change.
    let log = vec![
        op(0, a_box([1.0; 3])),
        op(
            1,
            SceneOp::Rename {
                object: 0,
                name: "Blade".into(),
            },
        ),
        op(2, moved(&[5], [1.0, 0.0, 0.0])),
        Entry::Done(0),
    ];
    let mut h = History::from_log(log, Blobs::new()).unwrap();
    let words = h.steps().0.to_vec();
    let before = h.log().len();
    let said = h.go(3).unwrap_err().to_string();
    assert!(
        said.starts_with("Step 3 of the project cannot be made again:")
            && said.ends_with("Nothing was changed"),
        "{said}"
    );
    assert_eq!(h.steps().0, words);
    assert_eq!((h.steps().1, h.log().len()), (0, before));
}

#[test]
fn a_layout_2_log_goes_on_with_numbers_above_all_it_made_and_reads_back() {
    // As layout 2 wrote it: the plane after the undo has the second box's number.
    let log = vec![
        op(0, a_box([1.0; 3])),
        op(1, a_box([2.0; 3])),
        Entry::Done(1),
        op(1, sphere()),
    ];
    let mut h = History::from_log(log, Blobs::new()).unwrap();
    assert_eq!(h.scene().order, [0, 1]);
    h.undo().unwrap();
    h.step(a_box([3.0; 3])).unwrap();
    assert_eq!(h.scene().order, [0, 2]);
    let again = History::from_log(h.log().to_vec(), Blobs::new()).unwrap();
    assert_eq!(again.scene(), h.scene());
}

#[test]
fn a_numbering_no_step_follows_holds_for_the_step_made_next() {
    // A save that stopped between the numbering and its step.
    let floor = Entry::Floor(Numbering {
        objects: 9,
        meshes: 9,
        collections: 0,
        refs: 0,
    });
    let log = vec![op(0, a_box([1.0; 3])), floor];
    let mut h = History::from_log(log.clone(), Blobs::new()).unwrap();
    assert_eq!(h.scene().order, [0], "by itself it changes nothing");
    // It stays in the log, so it is read before whatever step is made next: that step is made above it now, as it
    // will be when the log is made again. (Made below it, the box was object 1 here and object 9 after a reopen,
    // and the step that names it could not be made again: a saved project that stopped opening in full.)
    h.step(a_box([2.0; 3])).unwrap();
    assert_eq!(h.scene().order, [0, 9]);
    h.step(moved(&[9], [3.0, 0.0, 0.0])).unwrap();
    let again = History::from_log(h.log().to_vec(), Blobs::new()).unwrap();
    assert_eq!(again.scene(), h.scene());
    let through = History::from_log_through(h.log().to_vec(), Blobs::new());
    assert!(through.stop.is_none());
    assert_eq!(through.history.scene(), h.scene());
    let through = History::from_log_through(log, Blobs::new());
    assert!(through.stop.is_none());
    assert_eq!(through.history.scene().order, [0]);
}

/// A log that stops at a step which cannot be made, with the numbering written just before that step: the recovered
/// copy keeps the numbering, so the box that an undo took back does not give its number to the next thing.
#[test]
fn a_recovered_log_keeps_the_numbering_written_before_the_step_it_stopped_at() {
    let floor = Entry::Floor(Numbering {
        objects: 2,
        meshes: 2,
        collections: 0,
        refs: 0,
    });
    let log = vec![
        op(0, a_box([1.0; 3])),
        op(1, a_box([2.0; 3])),
        Entry::Done(1),
        floor.clone(),
        op(1, moved(&[7], [1.0, 0.0, 0.0])),
    ];
    let through = History::from_log_through(log.clone(), Blobs::new());
    assert_eq!(through.stop.map(|s| s.entry), Some(4));
    let mut h = through.history;
    assert_eq!(h.log(), &log[..4]);
    assert_eq!(h.scene().order, [0]);
    h.step(sphere()).unwrap();
    assert_eq!(h.scene().order, [0, 2], "object 1 was the box taken back");
    let again = History::from_log(h.log().to_vec(), Blobs::new()).unwrap();
    assert_eq!(again.scene(), h.scene());
}

#[test]
fn a_number_an_undo_took_back_is_not_given_again_after_the_project_is_opened_anew() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    h.undo().unwrap();
    // Saved and opened here: the second box is not made, and its number is still not free.
    let mut opened = History::from_log(h.log().to_vec(), Blobs::new()).unwrap();
    assert_eq!(opened.scene().order, [0]);
    opened.step(sphere()).unwrap();
    h.step(sphere()).unwrap();
    assert_eq!(
        opened.scene().order,
        [0, 2],
        "not object 1, the box taken back"
    );
    assert_eq!(
        opened.scene(),
        h.scene(),
        "as in the studio that stayed open"
    );
    // The undone step made again instead: it is the box it was, with its number.
    let mut redone =
        History::from_log(h.log()[..h.log().len() - 1].to_vec(), Blobs::new()).unwrap();
    assert!(redone.redo().unwrap());
    assert_eq!(redone.scene().order, [0, 1]);
    // An undo and a redo over and over say the numbering once.
    let mut many = History::new();
    many.step(a_box([1.0; 3])).unwrap();
    for _ in 0..5 {
        many.undo().unwrap();
        many.redo().unwrap();
    }
    let floors = |h: &History| {
        h.log()
            .iter()
            .filter(|e| matches!(e, Entry::Floor(_)))
            .count()
    };
    assert_eq!(floors(&many), 1);
}

#[test]
fn steps_read_anew_keep_the_highest_numbers_given() {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(picture("a")).unwrap();
    h.step(a_box([2.0; 3])).unwrap();
    h.go(2).unwrap();
    let told = (h.retold(|op| match op {
        SceneOp::RefAdd { reference } => Some(SceneOp::RefAdd {
            reference: Reference {
                path: format!("textures/{}", reference.path),
                ..reference.clone()
            },
        }),
        _ => None,
    }))
    .unwrap();
    assert_eq!(told.top(), h.top());
    let mut told = told;
    told.step(sphere()).unwrap();
    assert_eq!(told.scene().order, [0, 2]);
}

#[test]
fn a_new_edit_that_changes_nothing_of_the_mesh_is_no_step_and_one_a_project_holds_is_made_again() {
    use crate::edit::ops::Op;
    use crate::scene::mesh::MeshStep;
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    // An edge of a box is hard as it is made: making it hard changes nothing.
    let source = h.scene().mesh(0).unwrap().source().unwrap();
    let face = source.faces.values().next().unwrap();
    let edge = [face.corners[0].point, face.corners[1].point];
    let hard = SceneOp::Mesh {
        object: 0,
        step: MeshStep::Edit {
            op: Op::Edges {
                edges: vec![edge],
                hard: true,
            },
        },
    };
    let (log, steps, scene) = (
        h.log().to_vec(),
        (h.steps().0.to_vec(), h.steps().1),
        h.scene().clone(),
    );
    let said = h.step(hard.clone()).unwrap_err().to_string();
    assert!(
        said.contains("changes nothing of the mesh: no step was added"),
        "{said}"
    );
    assert_eq!(h.log(), log);
    assert_eq!((h.steps().0.to_vec(), h.steps().1), steps);
    assert_eq!(h.scene(), &scene);
    // One that does change the mesh is made as before, and the same edit asked of it again is one more step.
    let soft = SceneOp::Mesh {
        object: 0,
        step: MeshStep::Edit {
            op: Op::Edges {
                edges: vec![edge],
                hard: false,
            },
        },
    };
    h.step(soft).unwrap();
    h.step(hard.clone()).unwrap();
    assert_eq!(h.steps().1, 3);
    // A project an earlier studio wrote with such a step in it opens, the step made again as it was made then.
    let old = vec![op(0, a_box([1.0; 3])), op(1, hard)];
    let read = History::from_log(old, Blobs::new()).unwrap();
    assert_eq!(read.steps().1, 2);
    assert_eq!(read.scene(), &scene);
}
