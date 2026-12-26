//! A scene's history ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::ops::Axes;
use super::super::tests::{a_box, moved, turned};
use super::*;

fn stepped(h: &mut History, op: SceneOp) {
    h.step(op).unwrap();
}

/// A history of a box and `n` moves of it.
fn moves(n: usize) -> (History, Vec<Scene>) {
    let mut h = History::new();
    let mut scenes = vec![h.scene().clone()];
    stepped(&mut h, a_box([1.0; 3]));
    scenes.push(h.scene().clone());
    for k in 0..n {
        stepped(&mut h, moved(&[0], [1.0, k as f32, 0.0]));
        scenes.push(h.scene().clone());
    }
    (h, scenes)
}

#[test]
fn every_step_is_taken_back_and_made_again_to_the_same_scene() {
    // More steps than are all kept: going back makes the scene again from an older one.
    let (mut h, scenes) = moves(70);
    assert_eq!(h.steps().1, 71);
    assert!(h.can_undo() && !h.can_redo());
    for n in (0..71).rev() {
        assert!(h.undo().unwrap());
        assert_eq!(h.scene(), &scenes[n], "after {n} steps");
    }
    assert!(!h.undo().unwrap(), "nothing left to take back");
    assert_eq!(h.scene(), &Scene::default());
    for scene in &scenes[1..=71] {
        assert!(h.redo().unwrap());
        assert_eq!(h.scene(), scene);
    }
    assert!(!h.redo().unwrap());
    // Straight to any step, in any order.
    for n in [3, 68, 17, 40, 0, 71, 33] {
        h.go(n).unwrap();
        assert_eq!(h.scene(), &scenes[n]);
        assert_eq!(h.steps().1, n);
    }
    assert!(
        h.go(72)
            .unwrap_err()
            .to_string()
            .starts_with("There is no such step")
    );
    let (words, _) = h.steps();
    assert_eq!(words[0], "Added: Box 1 by 1 by 1");
    assert_eq!(words[2], "Moved \"Box\" by 1, 1, 0 along the scene's axes");
}

#[test]
fn a_step_after_an_undo_drops_the_undone_ones_and_a_refused_step_changes_nothing() {
    let (mut h, scenes) = moves(5);
    h.go(3).unwrap();
    stepped(&mut h, turned(&[0], [0.0, 90.0, 0.0], Axes::Local));
    assert_eq!(h.steps().0.len(), 4);
    assert_eq!(h.steps().1, 4);
    assert!(!h.can_redo());
    assert!(h.undo().unwrap());
    assert_eq!(h.scene(), &scenes[3]);
    // Refused: the scene, the steps and the log stand as they were.
    let (log, scene, steps) = (h.log().len(), h.scene().clone(), h.steps().0.to_vec());
    let said = h
        .step(moved(&[9], [1.0, 0.0, 0.0]))
        .unwrap_err()
        .to_string();
    assert!(said.contains("object 9 is no longer in the scene"));
    assert_eq!(
        (h.log().len(), h.scene(), h.steps().0),
        (log, &scene, steps.as_slice())
    );
    assert!(
        h.can_redo(),
        "a refused step drops nothing that could be made again"
    );
    // The log says all of it, in order: steps with how many they keep, and where the count of steps went.
    let kinds: Vec<String> = (h.log().iter())
        .map(|e| match e {
            Entry::Step { keep, .. } => format!("step after {keep}"),
            Entry::Done(n) => format!("{n} in effect"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "step after 0",
            "step after 1",
            "step after 2",
            "step after 3",
            "step after 4",
            "step after 5",
            "3 in effect",
            "step after 3",
            "3 in effect"
        ]
    );
}

#[test]
fn a_checkpoint_holds_its_scene_whatever_is_done_after_and_going_back_is_a_step() {
    let (mut h, scenes) = moves(4);
    let first = h.checkpoint("  Blade roughed out ", 1_000).unwrap();
    assert_eq!(first, 0);
    let listed: Vec<(u32, String, usize)> = (h.checkpoints())
        .map(|(id, c)| (id, c.name.clone(), c.steps))
        .collect();
    assert_eq!(listed, [(0, "Blade roughed out".to_owned(), 5)]);
    // Undo past it and build something else: the steps it stood on are dropped, the checkpoint is not.
    h.go(2).unwrap();
    stepped(&mut h, a_box([2.0; 3]));
    stepped(&mut h, moved(&[1], [0.0, 0.0, 9.0]));
    let second = h.checkpoint("Two boxes", 2_000).unwrap();
    let before = h.scene().clone();
    assert_eq!(before.objects.len(), 2);
    // Going back is a step.
    h.restore(first).unwrap();
    assert_eq!(h.scene().objects, scenes[5].objects);
    assert_eq!(h.scene().order, scenes[5].order);
    assert_eq!(
        h.steps().0.last().unwrap(),
        "Went back to the checkpoint \"Blade roughed out\""
    );
    // A number that named the second box is not given to another object.
    stepped(&mut h, a_box([3.0; 3]));
    assert!(h.scene().objects.contains_key(&2) && !h.scene().objects.contains_key(&1));
    // Undone, what stood before going back is there again.
    assert!(h.undo().unwrap() && h.undo().unwrap());
    assert_eq!(h.scene(), &before);
    h.restore(second).unwrap();
    assert_eq!(h.scene().objects, before.objects);
    // Let go, it is no longer listed and no longer gone back to; a step that went back to it is still made again.
    h.drop_checkpoint(first).unwrap();
    assert_eq!(h.checkpoints().map(|(id, _)| id).collect::<Vec<_>>(), [1]);
    let said = h.restore(first).unwrap_err().to_string();
    assert_eq!(
        said,
        "Checkpoint 0 is not in this project. Nothing was changed"
    );
    assert!(h.drop_checkpoint(first).is_err() && h.drop_checkpoint(7).is_err());
    assert!(h.checkpoint(" ", 3).is_err());
    h.go(h.steps().0.len() - 1).unwrap();
    // The log alone gives all of it back.
    let again = History::from_log(h.log().to_vec(), h.blobs().clone()).unwrap();
    assert_eq!(again.scene(), h.scene());
    assert_eq!(again.steps(), h.steps());
    assert_eq!(again.log(), h.log());
    let names = |h: &History| -> Vec<(u32, String, u64, usize)> {
        h.checkpoints()
            .map(|(id, c)| (id, c.name.clone(), c.at, c.steps))
            .collect()
    };
    assert_eq!(names(&again), names(&h));
    assert_eq!(names(&again), [(1, "Two boxes".to_owned(), 2_000, 4)]);
}

#[test]
fn a_log_made_again_is_the_same_history_also_where_steps_are_undone() {
    let (mut h, scenes) = moves(40);
    h.go(30).unwrap();
    let mut again = History::from_log(h.log().to_vec(), h.blobs().clone()).unwrap();
    assert_eq!(again.scene(), &scenes[30]);
    assert_eq!(again.steps().1, 30);
    assert_eq!(again.steps().0.len(), 41);
    // The undone steps are still there to make again, and say what they are.
    assert_eq!(
        again.steps().0[40],
        "Moved \"Box\" by 1, 39, 0 along the scene's axes"
    );
    for scene in &scenes[31..=41] {
        assert!(again.redo().unwrap());
        assert_eq!(again.scene(), scene);
    }
    let empty = History::from_log(Vec::new(), Blobs::new()).unwrap();
    assert_eq!(empty.scene(), &Scene::default());
    assert!(!empty.can_undo() && !empty.can_redo());
}

#[test]
fn steps_read_anew_are_no_step_and_every_state_of_the_history_reads_the_new_way() {
    use super::super::refs::Reference;
    let picture = |path: &str| Reference {
        path: path.to_owned(),
        sha256: "00".repeat(32),
        size: 3,
    };
    let named =
        |h: &History| -> Vec<String> { h.scene().refs.values().map(|r| r.path.clone()).collect() };
    let mut h = History::new();
    stepped(&mut h, a_box([1.0; 3]));
    stepped(
        &mut h,
        SceneOp::RefAdd {
            reference: picture("C:/old/blade.dds"),
        },
    );
    stepped(&mut h, moved(&[0], [1.0, 0.0, 0.0]));
    stepped(
        &mut h,
        SceneOp::RefAdd {
            reference: picture("C:/old/guard.dds"),
        },
    );
    let whole = h.scene().clone();
    // A checkpoint with both pictures, then the second picture's step undone.
    let mark = h.checkpoint("Both pictures", 1).unwrap();
    h.go(3).unwrap();
    let (steps, done, entries) = (h.steps().0.len(), h.steps().1, h.log().len());
    let later = |op: &SceneOp| match op {
        SceneOp::RefAdd { reference } => Some(SceneOp::RefAdd {
            reference: picture(reference.path.trim_start_matches("C:/old/")),
        }),
        _ => None,
    };
    let told = h.retold(later).unwrap();
    // The history it was made of is as it was.
    assert_eq!(named(&h), ["C:/old/blade.dds"]);
    // No step more, none less, and the log is as long: the naming is no step.
    assert_eq!((told.steps().0.len(), told.steps().1), (steps, done));
    assert_eq!(told.log().len(), entries);
    assert_eq!(named(&told), ["blade.dds"]);
    // A studio that reads the log has the same history.
    let mut again = History::from_log(told.log().to_vec(), told.blobs().clone()).unwrap();
    let mut told = told;
    for h in [&mut told, &mut again] {
        // The undone step is made again as it reads now.
        assert!(h.redo().unwrap() && !h.redo().unwrap());
        assert_eq!(named(h), ["blade.dds", "guard.dds"]);
        assert_eq!(h.scene().objects, whole.objects, "the move was made again");
        // Taken back, a picture never has the name it had before: Undo does not take the naming back.
        h.go(2).unwrap();
        assert_eq!(named(h), ["blade.dds"]);
        h.go(1).unwrap();
        assert!(named(h).is_empty());
        // The checkpoint made before reads the new way too.
        h.restore(mark).unwrap();
        assert_eq!(named(h), ["blade.dds", "guard.dds"]);
    }
    // Nothing to read anew: the same history, with the same log.
    let same = h.retold(|_| None).unwrap();
    assert_eq!((same.log(), same.steps()), (h.log(), h.steps()));
    // A step that cannot be made as it would read is refused, and the history is as it was.
    let log = h.log().to_vec();
    let no_such = |op: &SceneOp| match op {
        SceneOp::RefAdd { .. } => Some(SceneOp::RefRelink {
            id: 99,
            reference: picture("x.dds"),
        }),
        _ => None,
    };
    assert!(h.retold(no_such).is_err());
    assert_eq!(h.log(), &log[..]);
}

#[test]
fn a_project_with_a_step_a_later_rule_refuses_still_opens_and_the_rule_holds_for_new_steps() {
    use crate::edit::ops::Op;
    use crate::scene::mesh::MeshStep;
    // A linked copy of a locked box, reshaped: an earlier studio made such a step, this one refuses it when asked.
    let lift = SceneOp::Mesh {
        object: 1,
        step: MeshStep::Edit {
            op: Op::Extrude {
                faces: vec![0],
                by: [0.0, 0.0, 1.0],
            },
        },
    };
    let mut h = History::new();
    stepped(&mut h, a_box([2.0; 3]));
    stepped(
        &mut h,
        SceneOp::Duplicate {
            objects: vec![0],
            linked: true,
        },
    );
    stepped(
        &mut h,
        SceneOp::Lock {
            objects: vec![0],
            locked: true,
        },
    );
    let said = h.step(lift.clone()).unwrap_err().to_string();
    assert!(
        said.starts_with("\"Box\" is locked: unlock it first"),
        "{said}"
    );
    assert_eq!(h.steps().0.len(), 3, "a refused step changes nothing");
    // The log an earlier studio wrote: the same three steps and the reshaping after them.
    let mut log = h.log().to_vec();
    log.push(Entry::Step {
        keep: 3,
        step: Step::Op { op: lift },
    });
    let old = History::from_log(log, h.blobs().clone()).unwrap();
    assert_eq!((old.steps().0.len(), old.steps().1), (4, 4));
    assert_ne!(
        old.scene(),
        h.scene(),
        "the step is made again as it was made then"
    );
}

#[test]
fn a_log_that_says_what_cannot_be_is_refused_in_words() {
    let op = |op| Entry::Step {
        keep: 0,
        step: Step::Op { op },
    };
    let refused = |log: Vec<Entry>| {
        History::from_log(log, Blobs::new())
            .unwrap_err()
            .to_string()
    };
    let far = Entry::Step {
        keep: 3,
        step: Step::Op {
            op: a_box([1.0; 3]),
        },
    };
    assert_eq!(
        refused(vec![far]),
        "The source project does not read: a step follows 3 others where 0 stand"
    );
    assert_eq!(
        refused(vec![op(a_box([1.0; 3])), Entry::Done(2)]),
        "The source project does not read: 2 steps are said to be in effect of 1"
    );
    let check = || Entry::Check {
        id: 0,
        name: "A".into(),
        at: 1,
    };
    assert!(refused(vec![check(), check()]).ends_with("checkpoint 0 is made twice"));
    assert!(refused(vec![Entry::Drop(4)]).ends_with("lets go of a checkpoint never made"));
    assert!(refused(vec![Entry::Blob("ab".repeat(32))]).contains("is not in it"));
    // A step that cannot be made again names itself.
    let said = refused(vec![
        op(a_box([1.0; 3])),
        Entry::Step {
            keep: 1,
            step: Step::Op {
                op: moved(&[5], [1.0, 0.0, 0.0]),
            },
        },
    ]);
    assert!(
        said.starts_with("Step 2 of the project cannot be made again: The object 5 is no longer"),
        "{said}"
    );
    let back = Entry::Step {
        keep: 0,
        step: Step::Restore { checkpoint: 3 },
    };
    assert!(refused(vec![back]).contains("Checkpoint 3 is not in this project"));
    // A step that is undone and cannot be made again stops nothing: it is not made.
    let undone = vec![
        op(a_box([1.0; 3])),
        Entry::Step {
            keep: 1,
            step: Step::Op {
                op: moved(&[5], [1.0, 0.0, 0.0]),
            },
        },
        Entry::Done(1),
    ];
    assert_eq!(
        History::from_log(undone, Blobs::new()).unwrap().steps().1,
        1
    );
}
