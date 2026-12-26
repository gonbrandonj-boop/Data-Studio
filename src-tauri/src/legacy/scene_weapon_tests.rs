//! The weapon of the M7.2 exercise: a sword that is not the same on both sides, built from a scene with nothing in
//! it, with the scene's own steps only (shapes, places, links, hierarchy, pivots, edits of points that are there).
//! Made up for the test: no file of a client is read.
//!
//! What it proves: a linked copy changes with its original until it is made independent; an object hung on another
//! stays where it stood; a pivot moved moves nothing; undo and redo give the same scene; a named checkpoint and the
//! whole history come back in another studio from the project file; the file the game gets is the same bytes each
//! time it is made, holds every object that is not marked as left out, each where it stands, and its faces are
//! wound as its normals point, a mirrored object's too.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::edit::file::{counts, take};
use studio_formats::edit::ops::{How, Op};
use studio_formats::scene::mesh::MeshStep;
use studio_formats::scene::ops::{Axes, Change};
use studio_formats::scene::prim::Prim;

use super::super::tests::state;
use super::*;

fn ask(state: &AppState, id: u64, op: SceneOp) -> SceneStepped {
    super::step(state, id, op, None).unwrap()
}

fn add(state: &AppState, id: u64, name: &str, prim: Prim, at: [f32; 3]) -> ObjectId {
    let made = ask(
        state,
        id,
        SceneOp::AddPrimitive {
            prim,
            name: Some(name.to_owned()),
            parent: None,
        },
    );
    let object = made.objects[0];
    transform(state, id, object, Change::Move { by: at });
    object
}

fn transform(state: &AppState, id: u64, object: ObjectId, change: Change) {
    ask(
        state,
        id,
        SceneOp::Transform {
            objects: vec![object],
            change,
            axes: Axes::World,
        },
    );
}

fn named(view: &SceneView, name: &str) -> ObjectView {
    let found = view.objects.iter().find(|o| o.name == name);
    found.unwrap_or_else(|| panic!("no {name}")).clone()
}

/// Where the object's origin stands in the scene.
fn stands(o: &ObjectView) -> [f32; 3] {
    [0, 1, 2].map(|k| o.world[k][3] as f32)
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
}

/// Every point of the object's mesh moved by `by`, as an edit of the mesh's points.
fn widen(state: &AppState, id: u64, object: &ObjectView, by: [f64; 3]) {
    let points = with(state, id, |d| {
        let now = d.history.scene().mesh(object.mesh.unwrap())?;
        Ok(now.source()?.points.keys().copied().collect::<Vec<_>>())
    })
    .unwrap();
    let m = [
        [1.0, 0.0, 0.0, by[0]],
        [0.0, 1.0, 0.0, by[1]],
        [0.0, 0.0, 1.0, by[2]],
    ];
    let op = Op::Transform {
        points,
        m,
        how: How::Move,
    };
    ask(
        state,
        id,
        SceneOp::Mesh {
            object: object.id,
            step: MeshStep::Edit { op },
        },
    );
}

/// The box around the points of a mesh file, and whether each face is wound as its corners' normals point (`true`),
/// against them (`false`), or some one way and some the other (`None`).
fn read(bytes: &[u8]) -> ([f32; 3], [f32; 3], Option<bool>) {
    let mesh = take(Kind::Item, bytes).unwrap();
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in mesh.points.values() {
        for k in 0..3 {
            low[k] = low[k].min(p.at[k]);
            high[k] = high[k].max(p.at[k]);
        }
    }
    let (mut with_normals, mut against) = (0, 0);
    for face in mesh.faces.values() {
        let at = |n: usize| mesh.points[&face.corners[n].point].at;
        let (a, b, c) = (at(0), at(1), at(2));
        let (u, v) = (
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
        );
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let normal = face.corners[0].normal;
        let dot: f32 = (0..3).map(|k| cross[k] * normal[k]).sum();
        if dot > 0.0 {
            with_normals += 1;
        } else {
            against += 1;
        }
    }
    let wound = match (with_normals, against) {
        (_, 0) => Some(true),
        (0, _) => Some(false),
        _ => None,
    };
    (low, high, wound)
}

/// The steps of the sword up to its checkpoint; the ids of the blade, the guard and the two spikes.
fn sword(state: &AppState) -> u64 {
    let id = new(state).unwrap().doc_id;
    assert!(view(state, id).unwrap().objects.is_empty());
    let size = |x, y, z| Prim::Box { size: [x, y, z] };
    let blade = add(state, id, "Blade", size(0.08, 1.2, 0.02), [0.0, 0.7, 0.0]);
    let guard = add(state, id, "Guard", size(0.4, 0.06, 0.06), [0.05, 0.07, 0.0]);
    let spike = add(state, id, "Spike", size(0.04, 0.1, 0.04), [0.23, 0.15, 0.0]);

    // A linked copy on the other end: it shows the same mesh.
    let copied = ask(
        state,
        id,
        SceneOp::Duplicate {
            objects: vec![spike],
            linked: true,
        },
    );
    let other = copied.objects[0];
    transform(
        state,
        id,
        other,
        Change::Move {
            by: [-0.36, 0.0, 0.0],
        },
    );
    ask(
        state,
        id,
        SceneOp::Rename {
            object: other,
            name: "Spike left".to_owned(),
        },
    );
    let now = view(state, id).unwrap();
    assert_eq!(named(&now, "Spike").linked, [other]);
    assert_eq!(named(&now, "Spike").mesh, named(&now, "Spike left").mesh);

    // The shared mesh edited: both are taller.
    widen(state, id, &named(&now, "Spike"), [0.0, 0.05, 0.0]);
    let now = view(state, id).unwrap();
    assert_eq!(named(&now, "Spike").mesh, named(&now, "Spike left").mesh);
    assert_ne!(named(&now, "Spike").stamp, 0);

    // The left one made independent, mirrored and edited by itself: the right one stays.
    ask(
        state,
        id,
        SceneOp::Independent {
            objects: vec![other],
        },
    );
    let before = named(&view(state, id).unwrap(), "Spike");
    transform(
        state,
        id,
        other,
        Change::Scale {
            by: [-1.0, 1.0, 1.0],
        },
    );
    widen(
        state,
        id,
        &named(&view(state, id).unwrap(), "Spike left"),
        [0.0, 0.0, 0.01],
    );
    let now = view(state, id).unwrap();
    assert!(named(&now, "Spike left").linked.is_empty() && named(&now, "Spike").linked.is_empty());
    assert_ne!(named(&now, "Spike").mesh, named(&now, "Spike left").mesh);
    assert_eq!(named(&now, "Spike").stamp, before.stamp);

    // The spikes hung on the guard stay where they stood; the guard moved takes them along.
    let stood = [
        stands(&named(&now, "Spike")),
        stands(&named(&now, "Spike left")),
    ];
    ask(
        state,
        id,
        SceneOp::Reparent {
            objects: vec![spike, other],
            parent: Some(guard),
            keep: true,
        },
    );
    let now = view(state, id).unwrap();
    assert_eq!(named(&now, "Spike").parent, Some(guard));
    assert!(near(stands(&named(&now, "Spike")), stood[0]));
    assert!(near(stands(&named(&now, "Spike left")), stood[1]));
    // A guard hung on its own spike would be a ring: refused, and nothing changes.
    let ring = SceneOp::Reparent {
        objects: vec![guard],
        parent: Some(spike),
        keep: true,
    };
    super::step(state, id, ring, None).unwrap_err();
    assert_eq!(view(state, id).unwrap().revision, now.revision);

    // The blade's pivot put at its foot: the blade does not move, and turns about that point from now on.
    let was = named(&now, "Blade").world;
    ask(
        state,
        id,
        SceneOp::Pivot {
            object: blade,
            pivot: [0.0, -0.6, 0.0],
        },
    );
    let now = view(state, id).unwrap();
    assert_eq!(named(&now, "Blade").world, was);
    assert_eq!(named(&now, "Blade").place.pivot, [0.0, -0.6, 0.0]);

    // Undo and redo of the last three steps give the same scene.
    let whole = told(&now);
    for _ in 0..3 {
        go(state, id, Go::Undo).unwrap();
    }
    assert_ne!(told(&view(state, id).unwrap()), whole);
    for _ in 0..3 {
        go(state, id, Go::Redo).unwrap();
    }
    assert_eq!(told(&view(state, id).unwrap()), whole);
    checkpoint(state, id, "Blade and guard").unwrap();
    id
}

/// The objects, the step names, how many steps are in effect, and the checkpoints of a view.
type Told = (Vec<ObjectView>, Vec<String>, usize, Vec<(String, usize)>);

/// What a view says of the scene itself, without what belongs to one opening of it.
fn told(v: &SceneView) -> Told {
    let objects = (v.objects.iter().cloned())
        .map(|o| ObjectView { stamp: 0, ..o })
        .collect();
    let checks = (v.checkpoints.iter())
        .map(|c| (c.name.clone(), c.steps))
        .collect();
    (objects, v.steps.clone(), v.done, checks)
}

#[test]
fn a_sword_built_from_nothing_comes_back_whole_in_another_studio_and_is_exported_the_same_each_time()
 {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("sword").join("sword.shmodel");
    std::fs::create_dir_all(project.parent().unwrap()).unwrap();
    let first = {
        let state = state(&dir.path().join("profile"));
        let id = sword(&state);
        save_as(&state, id, &project).unwrap();
        let saved = view(&state, id).unwrap();
        assert!(!saved.changed);
        let (kind, bytes, seen) = exported(&state, id).unwrap();
        assert_eq!(kind, Kind::Item);
        assert!(close(&state, id, false, None).unwrap().is_empty());
        (told(&saved), bytes, seen)
    };

    // Another studio: the hierarchy, the places, the history and the checkpoint are those that were saved.
    let state = state(&dir.path().join("profile-2"));
    let opened = open(&state, &project).unwrap();
    let id = opened.doc_id;
    assert_eq!(told(&opened), first.0);
    assert_eq!(opened.checkpoints[0].name, "Blade and guard");
    assert!(!opened.changed && opened.damage.is_none());
    let (_, again, seen) = exported(&state, id).unwrap();
    assert_eq!(*again, *first.1);
    assert_eq!(seen, first.2);
    // Its history works: a step back and forth again.
    go(&state, id, Go::Undo).unwrap();
    go(&state, id, Go::Redo).unwrap();
    assert_eq!(told(&view(&state, id).unwrap()), first.0);

    // One part changed again after the reopen, and the grip added: a cylinder under the guard.
    let grip = Prim::Cylinder {
        radius: 0.025,
        height: 0.3,
        sides: 8,
        ends: true,
    };
    add(&state, id, "Grip", grip, [0.0, -0.11, 0.0]);
    let now = view(&state, id).unwrap();
    transform(
        &state,
        id,
        named(&now, "Guard").id,
        Change::Move {
            by: [0.0, 0.0, 0.01],
        },
    );
    let now = view(&state, id).unwrap();
    // The spikes went with the guard they hang on.
    assert!((stands(&named(&now, "Spike"))[2] - 0.01).abs() < 1e-5);
    assert!(now.changed);

    // What the game gets: every object, none left out, in one item mesh; the same bytes each time.
    let (_, bytes, seen) = exported(&state, id).unwrap();
    assert_eq!(*exported(&state, id).unwrap().1, *bytes);
    assert!(seen.stops.is_empty());
    assert_eq!(seen.parts.len(), 5);
    assert!(seen.parts.iter().all(|p| p.fate == join::Fate::Joined));
    let mirrored: Vec<_> = (seen.parts.iter())
        .filter(|p| p.mirrored)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(mirrored, ["Spike left"]);
    // Four boxes of 12 triangles and a cylinder of 8 sides with both ends: 16 on its side, 6 on each end.
    let read_back = counts(Kind::Item, &bytes).unwrap();
    assert_eq!(read_back.triangles, 4 * 12 + 28);
    assert_eq!(seen.triangles, read_back.triangles);
    // Read by the reader the game's file is read with: each part where it stands, and no face inside out.
    let (low, high, wound) = read(&bytes);
    // X: the guard, 0.4 wide about 0.05, and a spike flush with each end. Y: the grip's foot (0.15 under -0.11) to
    // the blade's tip (0.6 over 0.7). Z: the grip's radius behind; in front the guard (0.03, moved 0.01), which the
    // left spike reaches too (0.02, its points moved 0.01, carried 0.01 by the guard).
    assert!(near(low, [-0.15, -0.26, -0.025]), "{low:?}");
    assert!(near(high, [0.25, 1.3, 0.04]), "{high:?}");
    let one_box = {
        let alone = new(&state).unwrap().doc_id;
        add(&state, alone, "Box", Prim::Box { size: [1.0; 3] }, [0.0; 3]);
        read(&exported(&state, alone).unwrap().1).2
    };
    assert!(one_box.is_some());
    assert_eq!(wound, one_box);

    // A part marked as left out is said, and is not in the file; the scene keeps it.
    let grip = named(&view(&state, id).unwrap(), "Grip").id;
    ask(
        &state,
        id,
        SceneOp::Export {
            objects: vec![grip],
            exported: false,
        },
    );
    let (_, without, seen) = exported(&state, id).unwrap();
    assert_eq!(counts(Kind::Item, &without).unwrap().triangles, 48);
    let left: Vec<_> = (seen.parts.iter())
        .filter(|p| p.fate == join::Fate::LeftOut)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(left, ["Grip"]);
    assert_eq!(view(&state, id).unwrap().objects.len(), 5);

    // Saved again, the project file only grew, and the first studio's file is its beginning.
    let before = std::fs::read(&project).unwrap();
    save(&state, id).unwrap();
    let after = std::fs::read(&project).unwrap();
    assert!(after.len() > before.len() && after.starts_with(&before));
}
