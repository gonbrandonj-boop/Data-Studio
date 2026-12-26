//! A scene document ([`super`]): built from nothing, saved, reopened, exported; layout 1 projects opened; a file
//! changed outside; pictures by where they lie; the steps a studio keeps and what the next one finds.
//!
//! The layout 1 projects are the fixtures of `crates/studio-art/tests/fixtures/shmodel-v1`: meshes made up for the
//! tests, written by the layout 1 writer before layout 2 existed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::scene::ops::{Axes, Change};
use studio_formats::scene::prim::Prim;
use studio_formats::scene::refs::Found;

use super::super::kept_names::LeftHow;
use super::super::tests::{refusal, state};
use super::*;

/// A step asked of the scene as it is.
pub(super) fn step(state: &AppState, id: u64, op: SceneOp) -> CommandResult<SceneStepped> {
    super::step(state, id, op, None)
}

/// A scene closed as it is.
pub(super) fn close(state: &AppState, id: u64, discard: bool) -> CommandResult<Vec<String>> {
    super::close(state, id, discard, None)
}

/// How many entries the log of the scene `id` has.
fn log_len(state: &AppState, id: u64) -> usize {
    with(state, id, |d| Ok(d.history.log().len())).unwrap()
}

const V1: &[u8] =
    include_bytes!("../../../crates/studio-art/tests/fixtures/shmodel-v1/item-edits.shmodel");
const V1_OUT: &[u8] =
    include_bytes!("../../../crates/studio-art/tests/fixtures/shmodel-v1/item-edits.out");

pub(super) fn a_box(size: [f32; 3]) -> SceneOp {
    SceneOp::AddPrimitive {
        prim: Prim::Box { size },
        name: None,
        parent: None,
    }
}

pub(super) fn moved(object: u32, by: [f32; 3]) -> SceneOp {
    SceneOp::Transform {
        objects: vec![object],
        change: Change::Move { by },
        axes: Axes::World,
    }
}

pub(super) fn kept_files(profile: &Path) -> Vec<String> {
    let dir = crate::table_journal::Journals::dir(profile).join(keep::FOLDER);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|files| {
            files
                .flatten()
                .map(|f| f.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The objects, the step names, how many steps are in effect, and the checkpoints of a view.
pub(super) type Told = (Vec<ObjectView>, Vec<String>, usize, Vec<(String, usize)>);

/// What a view says of the scene itself, without what belongs to one opening of it.
pub(super) fn told(v: &SceneView) -> Told {
    let objects = v
        .objects
        .iter()
        .cloned()
        .map(|o| ObjectView {
            stamp: 0,
            built: o.built.map(|_| 0),
            ..o
        })
        .collect();
    let checks = v
        .checkpoints
        .iter()
        .map(|c| (c.name.clone(), c.steps))
        .collect();
    (objects, v.steps.clone(), v.done, checks)
}

/// A scene of two boxes, the second moved and hung on the first, with a checkpoint and one step undone.
fn worked(state: &AppState) -> u64 {
    let id = new(state).unwrap().doc_id;
    step(state, id, a_box([1.0, 2.0, 3.0])).unwrap();
    step(state, id, a_box([1.0; 3])).unwrap();
    step(state, id, moved(1, [4.0, 0.0, 0.0])).unwrap();
    checkpoint(state, id, "Two boxes").unwrap();
    let hang = SceneOp::Reparent {
        objects: vec![1],
        parent: Some(0),
        keep: true,
    };
    step(state, id, hang).unwrap();
    step(state, id, moved(0, [0.0, 1.0, 0.0])).unwrap();
    go(state, id, Go::Undo).unwrap();
    id
}

#[test]
fn a_scene_built_from_nothing_is_saved_added_to_and_reopened_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let state = state(&profile);
    let empty = new(&state).unwrap();
    assert!(empty.objects.is_empty() && empty.steps.is_empty() && !empty.changed);
    assert_eq!((empty.file.clone(), empty.layout), (None, 3));
    assert!(
        kept_files(&profile).is_empty(),
        "nothing is kept of a scene that holds nothing"
    );
    close(&state, empty.doc_id, false).unwrap();

    let id = worked(&state);
    let before = view(&state, id).unwrap();
    assert!(before.changed && before.unkept.is_none());
    assert_eq!(before.objects.len(), 2);
    assert_eq!(
        (before.objects[1].parent, before.objects[1].depth),
        (Some(0), 1)
    );
    assert_eq!((before.steps.len(), before.done), (5, 4));
    assert_eq!(
        kept_files(&profile).len(),
        1,
        "its steps are on disk while no project file has them"
    );
    // No file yet: a save says so and writes nothing; closing without giving the steps up is refused.
    let needs = save(&state, id).unwrap_err();
    assert_eq!(needs.code, "needs_file");
    assert_eq!(close(&state, id, false).unwrap_err().code, "unsaved");
    assert!(refusal(save_as(&state, id, &dir.path().join("sword.txt"))).contains(".shmodel file"));
    // Saved as a new file: nothing unsaved, nothing kept.
    let file = dir.path().join("work").join("sword.shmodel");
    let saved = save_as(&state, id, &file).unwrap();
    assert!(!saved.changed);
    assert_eq!(saved.title, "sword");
    assert_eq!(
        saved.file.as_deref(),
        Some(crate::file_io::shown(&file).as_str())
    );
    assert!(kept_files(&profile).is_empty());
    assert!(refusal(save_as(&state, id, &file)).contains("is there already"));
    let first = std::fs::read(&file).unwrap();
    // More steps, then a save: the file grows at its end and what it held is untouched.
    step(&state, id, moved(1, [0.0, 0.0, 2.0])).unwrap();
    checkpoint(&state, id, "Moved again").unwrap();
    assert_eq!(kept_files(&profile).len(), 1);
    let again = save(&state, id).unwrap();
    assert!(!again.changed && again.notes == ["Saved."]);
    let second = std::fs::read(&file).unwrap();
    assert!(second.len() > first.len() && second[..first.len()] == first[..]);
    assert!(kept_files(&profile).is_empty());
    // A save with nothing new writes nothing.
    save(&state, id).unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), second);
    let was = told(&view(&state, id).unwrap());
    close(&state, id, false).unwrap();
    // Reopened: the same objects, places, steps (the undone ones too) and checkpoints.
    let reopened = open(&state, &file).unwrap();
    assert_eq!(told(&reopened), was);
    assert!(!reopened.changed && reopened.damage.is_none() && reopened.came_from.is_none());
    assert_eq!(reopened.checkpoints.len(), 2);
    // Opened again while it is open, it is the same document.
    assert_eq!(open(&state, &file).unwrap().doc_id, reopened.doc_id);
    assert_eq!(state.scene_docs().len(), 1);
}

#[test]
fn a_project_file_changed_or_gone_outside_the_studio_is_not_written_to() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = worked(&state);
    let file = dir.path().join("sword.shmodel");
    save_as(&state, id, &file).unwrap();
    // Somebody else writes to it.
    let mut other = std::fs::read(&file).unwrap();
    other.extend_from_slice(b"written by another program");
    std::fs::write(&file, &other).unwrap();
    step(&state, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    let refused = save(&state, id).unwrap_err();
    assert_eq!(refused.code, "changed_outside");
    assert!(refused.message.contains("was changed outside the studio"));
    assert_eq!(
        std::fs::read(&file).unwrap(),
        other,
        "not a byte of it was written"
    );
    assert!(
        view(&state, id).unwrap().changed,
        "the steps are still the document's"
    );
    // Gone.
    std::fs::remove_file(&file).unwrap();
    let refused = save(&state, id).unwrap_err();
    assert!(refused.message.contains("is no longer there"));
    assert!(!file.exists());
    // Saved as a new file, it is whole there.
    let copy = dir.path().join("sword-2.shmodel");
    assert!(!save_as(&state, id, &copy).unwrap().changed);
    let was = told(&view(&state, id).unwrap());
    close(&state, id, false).unwrap();
    assert_eq!(told(&open(&state, &copy).unwrap()), was);
}

#[test]
fn a_layout_1_project_opens_as_a_scene_exports_the_same_file_and_is_never_written_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let old = dir.path().join("old.shmodel");
    std::fs::write(&old, V1).unwrap();
    let opened = open(&state, &old).unwrap();
    let id = opened.doc_id;
    assert_eq!(opened.layout, 1);
    assert_eq!(
        (opened.file.clone(), opened.came_from.is_some()),
        (None, true)
    );
    assert!(opened.notes[0].starts_with("This project is in layout 1"));
    assert_eq!(opened.objects.len(), 1);
    let object = &opened.objects[0];
    assert!(object.exported && object.picture.is_none() && object.linked.is_empty());
    assert_eq!(object.place, studio_formats::scene::place::Place::START);
    // Its history: the first file and then the steps it had.
    assert_eq!((opened.steps.len(), opened.done), (5, 5));
    assert!(opened.steps[0].starts_with("Added "));
    // What the game gets is the file the layout 1 document made, byte for byte.
    let seen = export_seen(&state, id).unwrap();
    assert!(seen.own && seen.stops.is_empty());
    let out = dir.path().join("out").join("square.3DO");
    assert!(
        refusal(export(&state, id, &dir.path().join("square.3DC")))
            .contains("exports as a .3DO file")
    );
    export(&state, id, &out).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), V1_OUT);
    assert!(refusal(export(&state, id, &out)).contains("is there already"));
    // A save never goes back into the old file.
    assert_eq!(save(&state, id).unwrap_err().code, "needs_file");
    step(&state, id, a_box([1.0; 3])).unwrap();
    step(
        &state,
        id,
        SceneOp::Export {
            objects: vec![1],
            exported: false,
        },
    )
    .unwrap();
    let new_file = dir.path().join("new.shmodel");
    let saved = save_as(&state, id, &new_file).unwrap();
    assert_eq!(
        (saved.layout, saved.came_from.clone(), saved.changed),
        (3, None, false)
    );
    assert_eq!(
        std::fs::read(&old).unwrap(),
        V1,
        "the layout 1 file is as it was"
    );
    let was = told(&saved);
    close(&state, id, false).unwrap();
    // The new file opens to the same scene, and still exports the same game file.
    let reopened = open(&state, &new_file).unwrap();
    assert_eq!(told(&reopened), was);
    let again = dir.path().join("out").join("square-2.3DO");
    export(&state, reopened.doc_id, &again).unwrap();
    assert_eq!(std::fs::read(&again).unwrap(), V1_OUT);
    // What is no project, or one of a later layout, is refused and opens nothing.
    let later = dir.path().join("later.shmodel");
    let mut bytes = std::fs::read(&new_file).unwrap();
    bytes[8..12].copy_from_slice(&7u32.to_le_bytes());
    std::fs::write(&later, &bytes).unwrap();
    assert!(refusal(open(&state, &later)).contains("layout 7, written by a later studio"));
    std::fs::write(&later, b"not a project").unwrap();
    assert!(refusal(open(&state, &later)).contains("no source project of the studio"));
    assert_eq!(state.scene_docs().len(), 1);
}

#[test]
fn a_project_whose_end_is_not_whole_opens_as_far_as_it_reads_and_stays_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = worked(&state);
    let file = dir.path().join("sword.shmodel");
    save_as(&state, id, &file).unwrap();
    close(&state, id, false).unwrap();
    let whole = std::fs::read(&file).unwrap();
    let cut = &whole[..whole.len() - 9];
    std::fs::write(&file, cut).unwrap();
    let opened = open(&state, &file).unwrap();
    assert!(opened.damage.as_deref().unwrap().contains("is cut off"));
    assert!(opened.notes[0].starts_with("This file does not read to its end"));
    assert_eq!(
        (
            opened.file.clone(),
            opened.came_from.is_some(),
            opened.changed
        ),
        (None, true, true)
    );
    assert_eq!(opened.objects.len(), 2, "what was whole is read");
    assert_eq!(save(&state, opened.doc_id).unwrap_err().code, "needs_file");
    assert_eq!(
        std::fs::read(&file).unwrap(),
        cut,
        "the damaged file is not touched"
    );
    let mended = dir.path().join("mended.shmodel");
    let saved = save_as(&state, opened.doc_id, &mended).unwrap();
    assert!(saved.damage.is_none() && !saved.changed);
    assert_eq!(std::fs::read(&file).unwrap(), cut);
}

/// A project of `worked` saved to `file`, with `tail` after its last record; the bytes written.
fn with_tail(state: &AppState, file: &Path, tail: &[u8]) -> Vec<u8> {
    let id = worked(state);
    save_as(state, id, file).unwrap();
    close(state, id, false).unwrap();
    let mut bytes = std::fs::read(file).unwrap();
    bytes.extend_from_slice(tail);
    std::fs::write(file, &bytes).unwrap();
    bytes
}

fn step_record(keep: u32, json: &str) -> Vec<u8> {
    studio_formats::edit::project::record(b'O', &[&keep.to_le_bytes(), json.as_bytes()])
}

/// The three ways a whole file stops being a project the studio can go on with, each opened up to the stop as a
/// recovered copy: a step this studio does not know, a record that does not read, and a step that reads and can
/// no longer be made. The cut-off end is the test above.
#[test]
fn a_project_that_stops_reading_or_being_made_opens_up_to_the_stop_as_a_recovered_copy() {
    // `worked` has four steps in effect of five. A good step follows each bad one: it must not be made.
    let good_after = step_record(5, r#"{"kind":"op","op":{"op":"addGroup","name":"Later"}}"#);
    let cases: [(&str, Vec<u8>, &[&str]); 3] = [
        (
            "unknown",
            step_record(
                4,
                r#"{"kind":"op","op":{"op":"sculpt","object":0,"strength":0.5}}"#,
            ),
            &[
                "is a step of the kind \"sculpt\", which this studio does not know: a later studio wrote it",
                "The file itself is as it was",
            ],
        ),
        (
            "no-step",
            step_record(
                4,
                r#"{"kind":"op","op":{"op":"hide","objects":[-1],"hidden":true}}"#,
            ),
            &[
                "is whole and does not read: a step:",
                "The file itself is as it was",
            ],
        ),
        (
            "not-made",
            step_record(
                4,
                r#"{"kind":"op","op":{"op":"rename","object":99,"name":"Nobody"}}"#,
            ),
            &[
                "Step 5 of the project cannot be made again: The object 99 is no longer in the scene",
                "The steps before it are opened; it and everything after it were not made",
                "The file itself is as it was",
            ],
        ),
    ];
    for (name, bad, says) in cases {
        let dir = tempfile::tempdir().unwrap();
        let state = state(&dir.path().join("profile"));
        let file = dir.path().join(format!("{name}.shmodel"));
        let mut tail = bad;
        tail.extend_from_slice(&good_after);
        let bytes = with_tail(&state, &file, &tail);
        let opened = open(&state, &file).unwrap();
        let damage = opened.damage.clone().unwrap();
        for said in says {
            assert!(damage.contains(said), "{name}: {damage}");
        }
        assert!(
            opened.notes[0].starts_with("This file does not read to its end"),
            "{name}"
        );
        // What stood before the stop: both boxes, the steps, the checkpoint. Nothing after it.
        assert_eq!((opened.objects.len(), opened.done), (2, 4), "{name}");
        assert_eq!(
            opened.steps.len(),
            5,
            "{name}: the undone step before the stop is still there"
        );
        assert!(opened.objects.iter().all(|o| o.name != "Later"), "{name}");
        assert_eq!(opened.checkpoints.len(), 1, "{name}");
        assert_eq!(opened.checkpoints[0].name, "Two boxes", "{name}");
        // A copy: it saves to no file yet, and the file it came from is not written.
        assert_eq!(
            (
                opened.file.clone(),
                opened.came_from.is_some(),
                opened.changed
            ),
            (None, true, true)
        );
        assert_eq!(
            save(&state, opened.doc_id).unwrap_err().code,
            "needs_file",
            "{name}"
        );
        assert_eq!(
            std::fs::read(&file).unwrap(),
            bytes,
            "{name}: every byte, the unread end too"
        );
        // A save that fails halfway through the recovery changes nothing: over the original it is refused.
        let refused = refusal(save_as(&state, opened.doc_id, &file));
        assert!(!refused.is_empty(), "{name}");
        assert_eq!(std::fs::read(&file).unwrap(), bytes, "{name}");
        let still = view(&state, opened.doc_id).unwrap();
        assert_eq!(
            (still.damage.clone(), still.file.clone()),
            (Some(damage.clone()), None),
            "{name}"
        );
        // The studio stops and starts in the middle of it: the file opens to the same again.
        close(&state, opened.doc_id, true).unwrap();
        let again = open(&state, &file).unwrap();
        assert_eq!(again.damage.as_deref(), Some(damage.as_str()), "{name}");
        assert_eq!(told(&again), told(&opened), "{name}");
        // Saved as a new file, the copy is a whole project of what was recovered, and goes on from there.
        let mended = dir.path().join("mended.shmodel");
        let saved = save_as(&state, again.doc_id, &mended).unwrap();
        assert!(saved.damage.is_none() && !saved.changed, "{name}");
        step(&state, again.doc_id, a_box([0.5; 3])).unwrap();
        save(&state, again.doc_id).unwrap();
        close(&state, again.doc_id, false).unwrap();
        let reopened = open(&state, &mended).unwrap();
        assert!(reopened.damage.is_none(), "{name}");
        assert_eq!((reopened.objects.len(), reopened.done), (3, 5), "{name}");
        assert_eq!(reopened.checkpoints[0].name, "Two boxes", "{name}");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            bytes,
            "{name}: still every byte"
        );
    }
}

#[test]
fn a_layout_2_project_opens_with_all_it_had_and_is_never_written_back() {
    const V2: &[u8] =
        include_bytes!("../../../crates/studio-art/tests/fixtures/shmodel-v2/scene-linked.shmodel");
    const V2_OUT: &[u8] =
        include_bytes!("../../../crates/studio-art/tests/fixtures/shmodel-v2/scene-linked.out");
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let file = dir.path().join("linked.shmodel");
    std::fs::write(&file, V2).unwrap();
    let opened = open(&state, &file).unwrap();
    assert_eq!((opened.layout, opened.file.clone()), (2, None));
    assert!(opened.damage.is_none());
    assert!(opened.notes[0].starts_with("This project is in layout 2, an earlier studio's"));
    // The numbers its studio gave: the plane has the undone box's.
    let names: Vec<(u32, &str)> = opened
        .objects
        .iter()
        .map(|o| (o.id, o.name.as_str()))
        .collect();
    assert_eq!(names, [(0, "Box"), (1, "Flat"), (2, "Tip")]);
    assert_eq!(&**exported(&state, opened.doc_id).unwrap().1, V2_OUT);
    assert_eq!(save(&state, opened.doc_id).unwrap_err().code, "needs_file");
    // A step, a save as a new file: layout 3, the same scene and one more; the old file as it was.
    step(&state, opened.doc_id, a_box([1.0; 3])).unwrap();
    let new_file = dir.path().join("linked-3.shmodel");
    let saved = save_as(&state, opened.doc_id, &new_file).unwrap();
    assert_eq!((saved.layout, saved.changed), (3, false));
    assert_eq!(
        saved.objects.last().unwrap().id,
        3,
        "a number of its own, above every one given"
    );
    assert_eq!(std::fs::read(&file).unwrap(), V2);
    close(&state, opened.doc_id, false).unwrap();
    let reopened = open(&state, &new_file).unwrap();
    assert_eq!(told(&reopened), told(&saved));
}

#[test]
fn pictures_are_found_beside_a_project_that_moved_and_a_broken_one_is_found_again() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let project = dir.path().join("sword");
    std::fs::create_dir_all(project.join("pictures")).unwrap();
    let (blade, guard) = (
        project.join("pictures").join("blade.dds"),
        project.join("guard.dds"),
    );
    std::fs::write(&blade, b"blade picture").unwrap();
    std::fs::write(&guard, b"guard picture").unwrap();
    let id = worked(&state);
    // Named before the scene has a file: by their whole paths.
    ref_add(&state, id, &blade, None).unwrap();
    ref_add(&state, id, &guard, None).unwrap();
    step(
        &state,
        id,
        SceneOp::Picture {
            objects: vec![0],
            picture: Some(0),
        },
    )
    .unwrap();
    assert!(Path::new(&view(&state, id).unwrap().refs[0].path).is_absolute());
    // Saved into the folder: named beside the project from now on.
    let saved = save_as(&state, id, &project.join("sword.shmodel")).unwrap();
    let paths: Vec<&str> = saved.refs.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(paths, ["pictures/blade.dds", "guard.dds"]);
    assert_eq!(saved.refs[0].users, 1);
    assert!(
        refs_found(&state, id)
            .unwrap()
            .iter()
            .all(|r| r.found == Found::Same)
    );
    close(&state, id, false).unwrap();
    // The whole folder is moved, then one picture is taken away.
    let moved_to = dir.path().join("moved").join("sword");
    std::fs::create_dir_all(moved_to.parent().unwrap()).unwrap();
    std::fs::rename(&project, &moved_to).unwrap();
    let opened = open(&state, &moved_to.join("sword.shmodel")).unwrap();
    let id = opened.doc_id;
    assert!(
        refs_found(&state, id)
            .unwrap()
            .iter()
            .all(|r| r.found == Found::Same)
    );
    assert_eq!(
        ref_bytes(&state, id, 0).unwrap(),
        ("blade.dds".to_owned(), b"blade picture".to_vec())
    );
    std::fs::rename(moved_to.join("guard.dds"), moved_to.join("guard-new.dds")).unwrap();
    std::fs::write(moved_to.join("pictures").join("blade.dds"), b"painted over").unwrap();
    let found = refs_found(&state, id).unwrap();
    assert!(matches!(found[0].found, Found::Changed { size: 12, .. }));
    assert_eq!(
        found[1].found,
        Found::Missing {
            why: "No file is there.".into()
        }
    );
    assert!(found[1].at.ends_with("guard.dds"));
    // Found again: the same picture number, another file; the objects still name it.
    let relinked = ref_add(&state, id, &moved_to.join("guard-new.dds"), Some(1)).unwrap();
    assert_eq!(relinked.view.refs[1].path, "guard-new.dds");
    assert_eq!(refs_found(&state, id).unwrap()[1].found, Found::Same);
    assert_eq!(relinked.view.objects[0].picture, Some(0));
    // A place holding key material is never read.
    let key = dir.path().join("server.key");
    std::fs::write(&key, b"k").unwrap();
    assert!(ref_add(&state, id, &key, None).is_err());
}

#[test]
fn a_mesh_is_asked_for_again_only_when_it_changed() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = worked(&state);
    let stamp_of = |v: &SceneView, object: usize| v.objects[object].stamp;
    let first = view(&state, id).unwrap();
    let wire = mesh(&state, id, 0).unwrap();
    assert_eq!(wire[..8], stamp_of(&first, 0).to_le_bytes());
    assert_eq!(
        wire[8..16],
        0u64.to_le_bytes(),
        "the ids of a new mesh have not started anew"
    );
    // Moving an object changes no mesh.
    let after_move = step(&state, id, moved(0, [1.0, 0.0, 0.0])).unwrap().view;
    assert_eq!(stamp_of(&after_move, 0), stamp_of(&first, 0));
    assert!(after_move.revision > first.revision);
    // An edit of the mesh does, and only of that mesh.
    let flip = SceneOp::Mesh {
        object: 0,
        step: studio_formats::scene::mesh::MeshStep::Edit {
            op: studio_formats::edit::ops::Op::Flip { faces: vec![0] },
        },
    };
    let edited = step(&state, id, flip).unwrap();
    assert!(stamp_of(&edited.view, 0) != stamp_of(&first, 0));
    assert_eq!(stamp_of(&edited.view, 1), stamp_of(&first, 1));
    assert_eq!(edited.faces, [0]);
    assert!(mesh(&state, id, 0).unwrap()[16..] != wire[16..]);
    assert!(mesh(&state, id, 9).is_err());
    // What a drag would do is asked without doing it: only what would stand elsewhere is answered.
    let before = view(&state, id).unwrap();
    let would = would_stand(&state, id, &moved(0, [0.0, 0.0, 5.0])).unwrap();
    let ids: Vec<u32> = would.iter().map(|s| s.id).collect();
    assert_eq!(ids, [0, 1], "the object and the one that hangs on it");
    assert_eq!(would[0].world[2][3], before.objects[0].world[2][3] + 5.0);
    assert_eq!(view(&state, id).unwrap(), before, "asking changed nothing");
    assert!(
        refusal(would_stand(&state, id, &moved(9, [1.0, 0.0, 0.0])))
            .contains("object 9 is no longer")
    );
    // A step asked of the scene as it was before another step is refused whole.
    let stale = super::step(
        &state,
        id,
        moved(0, [1.0, 0.0, 0.0]),
        Some(before.revision - 1),
    )
    .unwrap_err();
    assert_eq!(stale.code, "stale");
    assert_eq!(view(&state, id).unwrap(), before);
    super::step(&state, id, moved(0, [0.0, 0.0, 0.0]), Some(before.revision)).unwrap();
    go(&state, id, Go::Undo).unwrap();
    // A refused step changes nothing that is shown.
    let was = view(&state, id).unwrap();
    assert!(refusal(step(&state, id, moved(9, [1.0, 0.0, 0.0]))).contains("object 9 is no longer"));
    assert_eq!(view(&state, id).unwrap(), was);
}

fn project_and_more(state: &AppState, dir: &Path) -> (u64, PathBuf) {
    let id = worked(state);
    let file = dir.join("sword.shmodel");
    save_as(state, id, &file).unwrap();
    step(state, id, moved(1, [0.0, 0.0, 7.0])).unwrap();
    step(state, id, a_box([2.0; 3])).unwrap();
    (id, file)
}

#[test]
fn a_studio_that_stopped_leaves_its_unsaved_steps_and_the_next_one_brings_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let stopped = state(&profile);
    let (id, file) = project_and_more(&stopped, dir.path());
    let was = told(&view(&stopped, id).unwrap());
    let on_disk = std::fs::read(&file).unwrap();
    let next = state(&profile);
    // While the first studio runs, its steps are its own: another studio is offered nothing.
    assert!(keep::found(&next).unwrap().is_empty());
    // It stops: nothing is closed, nothing is cleaned up.
    stopped.scene_docs().clear();
    let left = keep::found(&next).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].how, LeftHow::Stopped);
    assert_eq!((left[0].steps, left[0].done, left[0].objects), (6, 6, 3));
    assert_eq!(
        left[0].project.as_deref(),
        Some(file.to_string_lossy().as_ref())
    );
    assert!(left[0].why.is_none() && left[0].damage.is_none());
    let left_bytes = std::fs::read(
        crate::table_journal::Journals::dir(&profile)
            .join(keep::FOLDER)
            .join(&left[0].file),
    )
    .unwrap();
    // Listing it changed nothing.
    assert_eq!(keep::found(&next).unwrap(), left);
    // Brought back: the scene as it was, saving to the project file it came from, which still holds its start.
    let back = keep::bring_back(&next, &left[0].file).unwrap();
    assert_eq!(told(&back), was);
    assert!(back.changed);
    assert_eq!(
        back.file.as_deref(),
        Some(crate::file_io::shown(&file).as_str())
    );
    assert!(back.notes.is_empty(), "{:?}", back.notes);
    // The left file is gone and the scene keeps its own; nothing is offered twice.
    let now = kept_files(&profile);
    assert_eq!(now.len(), 1);
    assert!(now[0] != left[0].file);
    assert!(keep::found(&state(&profile)).unwrap().is_empty());
    assert!(refusal(keep::bring_back(&next, &left[0].file)).contains("no longer there"));
    // Saved: the project file grows by what was unsaved, and reopens to the same scene.
    assert_eq!(std::fs::read(&file).unwrap(), on_disk);
    save(&next, back.doc_id).unwrap();
    let grown = std::fs::read(&file).unwrap();
    assert!(grown.len() > on_disk.len() && grown[..on_disk.len()] == on_disk[..]);
    assert!(kept_files(&profile).is_empty());
    close(&next, back.doc_id, false).unwrap();
    assert_eq!(told(&open(&next, &file).unwrap()), was);
    assert!(left_bytes.starts_with(b"SHMODEL\0"));
}

#[test]
fn a_close_that_keeps_a_close_that_gives_up_and_a_close_with_nothing_unsaved_are_told_apart() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    // Closed with unsaved steps kept: the file says it was kept on purpose.
    let kept = state(&profile);
    project_and_more(&kept, &dir.path().join("a"));
    let unsaved = crate::legacy::docs_close::unsaved(&kept);
    assert_eq!(unsaved.len(), 1);
    assert_eq!(
        (unsaved[0].what, unsaved[0].title.as_str(), unsaved[0].steps),
        ("scene", "sword", 2)
    );
    crate::legacy::docs_close::close(&kept);
    let names = kept_files(&profile);
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with(".kept.shmodel"), "{names:?}");
    let next = state(&profile);
    let left = keep::found(&next).unwrap();
    assert_eq!(left[0].how, LeftHow::Closed);
    // Given up on purpose after a yes: nothing is offered as recovery, and the kept file is removed for good.
    keep::discard(&next, &left[0].file).unwrap();
    assert!(kept_files(&profile).is_empty() && keep::found(&next).unwrap().is_empty());
    assert!(refusal(keep::discard(&next, &left[0].file)).contains("no longer there"));
    // A discard at close: the document's own file is removed before the window closes.
    let gives_up = state(&profile);
    project_and_more(&gives_up, &dir.path().join("b"));
    assert_eq!(kept_files(&profile).len(), 1);
    assert_eq!(
        crate::legacy::docs_close::discard_unsaved(&gives_up),
        Vec::<String>::new()
    );
    assert!(kept_files(&profile).is_empty());
    crate::legacy::docs_close::close(&gives_up);
    assert!(
        keep::found(&state(&profile)).unwrap().is_empty(),
        "a discard is not offered as a crash"
    );
    // Nothing unsaved: nothing is left.
    let clean = state(&profile);
    let (id, _) = project_and_more(&clean, &dir.path().join("c"));
    save(&clean, id).unwrap();
    assert!(crate::legacy::docs_close::unsaved(&clean).is_empty());
    crate::legacy::docs_close::close(&clean);
    assert!(kept_files(&profile).is_empty());
    // Closing one scene and giving its steps up removes its file too.
    let one = state(&profile);
    let (id, _) = project_and_more(&one, &dir.path().join("d"));
    assert_eq!(close(&one, id, true).unwrap(), Vec::<String>::new());
    assert!(kept_files(&profile).is_empty());
}

#[test]
fn kept_steps_that_do_not_read_whole_or_whose_project_moved_on_are_brought_back_without_losing_a_byte()
 {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let stopped = state(&profile);
    let (_, file) = project_and_more(&stopped, dir.path());
    stopped.scene_docs().clear();
    let folder = crate::table_journal::Journals::dir(&profile).join(keep::FOLDER);
    let name = kept_files(&profile).remove(0);
    // Its end is cut, as a studio that stopped while it wrote leaves it; and the project file was saved over since.
    let whole = std::fs::read(folder.join(&name)).unwrap();
    let cut = whole[..whole.len() - 6].to_vec();
    std::fs::write(folder.join(&name), &cut).unwrap();
    std::fs::write(&file, b"SHMODEL\0 something else now").unwrap();
    let next = state(&profile);
    let left = keep::found(&next).unwrap();
    assert!(left[0].damage.as_deref().unwrap().contains("is cut off"));
    assert_eq!(
        left[0].steps, 5,
        "the step whose record is cut is not counted"
    );
    let back = keep::bring_back(&next, &left[0].file).unwrap();
    assert_eq!(back.objects.len(), 2);
    assert!(back.file.is_none() && back.changed);
    assert!(
        back.notes[0].contains("no longer holds the start of these steps"),
        "{:?}",
        back.notes
    );
    assert!(back.damage.as_deref().unwrap().contains("is cut off"));
    // The left file could not be read whole: it is set aside, byte for byte, and the scene keeps its own steps.
    let names = kept_files(&profile);
    let aside: Vec<&String> = names
        .iter()
        .filter(|n| n.ends_with(".aside.shmodel"))
        .collect();
    assert_eq!((names.len(), aside.len()), (2, 1));
    assert_eq!(std::fs::read(folder.join(aside[0])).unwrap(), cut);
    assert_eq!(
        std::fs::read(&file).unwrap(),
        b"SHMODEL\0 something else now"
    );
    // What does not read at all is listed with the reason and is not brought back.
    std::fs::write(folder.join("scene-1-1-1.shmodel"), b"junk").unwrap();
    let listed = keep::found(&state(&profile)).unwrap();
    let junk = listed
        .iter()
        .find(|k| k.file == "scene-1-1-1.shmodel")
        .unwrap();
    assert!(
        junk.why
            .as_deref()
            .unwrap()
            .contains("no source project of the studio")
    );
    assert!(keep::bring_back(&next, "scene-1-1-1.shmodel").is_err());
    assert_eq!(
        std::fs::read(folder.join("scene-1-1-1.shmodel")).unwrap(),
        b"junk"
    );
    // A name that was not listed is never touched.
    assert!(keep::discard(&next, "..\\..\\preferences.json").is_err());
}

#[test]
fn a_studio_without_a_folder_of_its_own_says_that_the_steps_are_in_memory_only() {
    let state = AppState::default();
    let id = worked(&state);
    let v = view(&state, id).unwrap();
    assert!(v.unkept.as_deref().unwrap().contains("in memory only"));
    assert!(keep::found(&state).unwrap().is_empty());
}

#[test]
fn a_scene_too_large_to_read_back_says_its_steps_are_not_kept_and_a_file_too_large_is_discarded() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let folder = crate::table_journal::Journals::dir(&profile).join(keep::FOLDER);
    let s = state(&profile);
    let id = new(&s).unwrap().doc_id;
    let first = step(&s, id, a_box([1.0; 3])).unwrap().view;
    assert_eq!(first.unkept, None);
    let own = kept_files(&profile).remove(0);
    let len = std::fs::metadata(folder.join(&own)).unwrap().len();
    // The most a kept file has is a little more than this one: the next step's mesh does not fit.
    with(&s, id, |d| {
        d.keeper.most(len + 16);
        Ok(())
    })
    .unwrap();
    let second = step(&s, id, a_box([2.0; 3])).unwrap().view;
    let why = second.unkept.as_deref().unwrap();
    assert!(
        why.contains("larger than the studio reads back") && why.contains("Save the scene"),
        "{why}"
    );
    // Nothing larger than is read back was written: the file as far as it went is set aside, whole.
    let names = kept_files(&profile);
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].ends_with(".aside.shmodel"), "{names:?}");
    assert_eq!(
        std::fs::metadata(folder.join(&names[0])).unwrap().len(),
        len
    );
    // Step after step says the same and leaves no further file.
    let third = step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap().view;
    assert!(third.unkept.is_some());
    assert_eq!(kept_files(&profile), names);
    // Saved, the scene needs none of it: the file set aside goes too.
    let saved = save_as(&s, id, &dir.path().join("large.shmodel")).unwrap();
    assert_eq!(saved.unkept, None);
    assert_eq!(kept_files(&profile), Vec::<String>::new());

    // A file larger than any the studio reads back is listed with that reason, never read, and can be discarded.
    let large = "scene-1-1-1.shmodel";
    let file = std::fs::File::create(folder.join(large)).unwrap();
    file.set_len(crate::legacy::mesh_doc::keep::MOST_FILE + 1)
        .unwrap();
    drop(file);
    let next = state(&profile);
    let [listed] = &keep::found(&next).unwrap()[..] else {
        panic!("one file")
    };
    assert!(
        listed.why.as_deref().unwrap().contains("larger than"),
        "{:?}",
        listed.why
    );
    assert!(keep::bring_back(&next, large).is_err());
    assert!(folder.join(large).exists());
    keep::discard(&next, large).unwrap();
    assert!(!folder.join(large).exists() && keep::found(&next).unwrap().is_empty());
}

/// A file that takes some bytes and then fails, as a full disk does.
struct Half {
    file: std::fs::File,
    left: usize,
}

impl std::io::Write for Half {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.left == 0 {
            return Err(std::io::Error::other("the disk is full"));
        }
        let n = buf.len().min(self.left);
        self.file.write_all(&buf[..n])?;
        self.left -= n;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

impl std::io::Seek for Half {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

impl Appended for Half {
    fn whole(&mut self) -> std::io::Result<Vec<u8>> {
        self.file.whole()
    }
    fn synced(&mut self) -> std::io::Result<()> {
        self.file.sync_all()
    }
    fn cut_to(&mut self, len: u64) -> std::io::Result<()> {
        self.file.set_len(len)
    }
}

#[test]
fn a_save_that_fails_half_way_takes_the_project_file_back_to_what_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sword.shmodel");
    std::fs::write(&path, b"what it was").unwrap();
    // The file is opened as a save opens it, and takes five bytes of the save before the disk is full.
    let mut half = Half {
        file: opened_for_save(&path).unwrap(),
        left: 5,
    };
    let (failed, back) = append_to(&mut half, 11, b"more than five bytes").unwrap_err();
    assert!(failed.to_string().contains("the disk is full"));
    assert!(back.is_ok(), "the file is cut back: {back:?}");
    drop(half);
    assert_eq!(std::fs::read(&path).unwrap(), b"what it was");
    // A save that works adds after what the file had.
    let mut file = opened_for_save(&path).unwrap();
    append_to(&mut file, 11, b" and more").unwrap();
    drop(file);
    assert_eq!(std::fs::read(&path).unwrap(), b"what it was and more");
}

#[test]
fn a_close_never_passes_for_one_that_kept_steps_that_are_on_no_disk() {
    use crate::legacy::docs_close;
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let folder = crate::table_journal::Journals::dir(&profile).join(keep::FOLDER);
    // A file stands where the studio's folder of kept steps would be: nothing can be kept.
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    std::fs::write(&folder, b"in the way").unwrap();
    let s = state(&profile);
    let id = worked(&s);
    assert!(view(&s, id).unwrap().unkept.is_some());
    // The question the window asks says so, after it tried once more.
    let asked = docs_close::unsaved(&s);
    assert_eq!((asked[0].what, asked.len()), ("scene", 1));
    assert!(
        (asked[0].unkept.as_deref().unwrap()).contains("not kept on disk"),
        "{:?}",
        asked[0].unkept
    );
    // The way is free again: the question puts the steps on disk before it answers.
    std::fs::remove_file(&folder).unwrap();
    assert_eq!(docs_close::unsaved(&s)[0].unkept, None);
    assert_eq!(kept_files(&profile).len(), 1);
    assert_eq!(view(&s, id).unwrap().unkept, None);

    // Discarded for closing, and the studio stays open after all: the scene says that its steps are on no disk.
    assert_eq!(docs_close::discard_unsaved(&s), Vec::<String>::new());
    assert!(kept_files(&profile).is_empty());
    let now = view(&s, id).unwrap();
    assert!(
        (now.unkept.as_deref().unwrap()).contains("discarded for closing"),
        "{:?}",
        now.unkept
    );
    // The next step keeps every step again.
    assert_eq!(
        step(&s, id, moved(0, [0.0, 0.0, 1.0])).unwrap().view.unkept,
        None
    );
    assert_eq!(kept_files(&profile).len(), 1);
    // Discarded once more and the studio stays open again. The window is closed anew, and its question finds the
    // steps on no disk: it writes them again before it answers, and the close that keeps them leaves them, named
    // as kept on purpose. Nothing is lost.
    docs_close::discard_unsaved(&s);
    assert!(kept_files(&profile).is_empty());
    let steps = view(&s, id).unwrap().steps.len();
    assert_eq!(docs_close::unsaved(&s)[0].unkept, None);
    assert_eq!(docs_close::close(&s), Vec::<String>::new());
    let names = kept_files(&profile);
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with(".kept.shmodel"), "{names:?}");
    assert_eq!(keep::found(&state(&profile)).unwrap()[0].steps, steps);

    // A studio that cannot keep them says what is lost when it closes.
    let other = dir.path().join("other");
    let folder = crate::table_journal::Journals::dir(&other).join(keep::FOLDER);
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    std::fs::write(&folder, b"in the way").unwrap();
    let s = state(&other);
    worked(&s);
    let lost = docs_close::close(&s);
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!(lost[0].contains("not kept on disk"), "{lost:?}");
}

#[test]
fn a_mesh_file_whose_step_is_refused_leaves_nothing_of_itself_in_the_scene() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let s = state(&profile);
    let id = worked(&s);
    save_as(&s, id, &dir.path().join("sword.shmodel")).unwrap();
    let entries = log_len(&s, id);
    // The file is one the game reads; the name it is to have in the scene is none.
    let refused = add_bytes(&s, id, Kind::Item, V1_OUT.to_vec(), " ", "blade.3DO");
    assert!(refusal(refused).contains("A name is one line"));
    let now = view(&s, id).unwrap();
    assert!(!now.changed, "nothing is there to save");
    assert_eq!(log_len(&s, id), entries);
    assert!(kept_files(&profile).is_empty());
    // Named, it goes in, and its file with it.
    add_bytes(&s, id, Kind::Item, V1_OUT.to_vec(), "Blade", "blade.3DO").unwrap();
    assert_eq!(log_len(&s, id), entries + 2);
}

#[test]
fn a_save_as_that_names_the_pictures_anew_keeps_the_steps_that_were_undone() {
    let dir = tempfile::tempdir().unwrap();
    let s = state(&dir.path().join("profile"));
    let project = dir.path().join("sword");
    std::fs::create_dir_all(&project).unwrap();
    let picture = project.join("blade.dds");
    std::fs::write(&picture, b"blade picture").unwrap();
    let id = new(&s).unwrap().doc_id;
    step(&s, id, a_box([1.0; 3])).unwrap();
    // Named before the scene has a file: by its whole path.
    ref_add(&s, id, &picture, None).unwrap();
    step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    step(&s, id, moved(0, [0.0, 2.0, 0.0])).unwrap();
    let whole = told(&view(&s, id).unwrap()).0;
    go(&s, id, Go::Undo).unwrap();
    go(&s, id, Go::Undo).unwrap();

    // The save names the picture beside the project in the step that named it, and is no step itself; the two
    // undone moves stay.
    let file = project.join("sword.shmodel");
    let saved = save_as(&s, id, &file).unwrap();
    assert_eq!(saved.refs[0].path, "blade.dds");
    assert_eq!((saved.steps.len(), saved.done), (4, 2));
    go(&s, id, Go::Redo).unwrap();
    let again = go(&s, id, Go::Redo).unwrap();
    assert_eq!((again.steps.len(), again.done), (4, 4));
    assert_eq!(told(&again).0, whole, "both moves were made again");
    assert_eq!(refs_found(&s, id).unwrap()[0].found, Found::Same);
    // The file says the same to the next studio.
    save(&s, id).unwrap();
    close(&s, id, false).unwrap();
    let opened = open(&s, &file).unwrap();
    assert_eq!((opened.steps.len(), opened.done), (4, 4));
    assert_eq!(told(&opened).0, whole);
}

/// A project saved in one folder and saved as a file in another: the pictures are named from the new folder in every
/// step, so Undo takes back the user's last step and never the naming, and a checkpoint made before the save still
/// finds its picture, in this studio and in the next.
#[test]
fn a_save_as_into_another_folder_is_no_step_and_a_checkpoint_before_it_still_finds_its_picture() {
    let dir = tempfile::tempdir().unwrap();
    let s = state(&dir.path().join("profile"));
    let (first, second) = (dir.path().join("first"), dir.path().join("second"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    let picture = first.join("blade.dds");
    std::fs::write(&picture, b"blade picture").unwrap();
    let id = new(&s).unwrap().doc_id;
    step(&s, id, a_box([1.0; 3])).unwrap();
    ref_add(&s, id, &picture, None).unwrap();
    assert_eq!(
        save_as(&s, id, &first.join("sword.shmodel")).unwrap().refs[0].path,
        "blade.dds"
    );
    let marked = checkpoint(&s, id, "Before the move").unwrap();
    let mark = marked.checkpoints[0].id;
    step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    let before = view(&s, id).unwrap();
    let found = |s: &AppState| -> Vec<Found> {
        (refs_found(s, id).unwrap().into_iter())
            .map(|r| r.found)
            .collect()
    };

    let file = second.join("sword.shmodel");
    let saved = save_as(&s, id, &file).unwrap();
    assert_eq!(saved.refs[0].path, "../first/blade.dds");
    assert_eq!(
        (saved.steps.len(), saved.done),
        (before.steps.len(), before.done),
        "the save made no step: {:?}",
        saved.steps
    );
    assert!(!saved.changed);
    // Undo takes back the move, and the picture is where the scene says.
    let undone = go(&s, id, Go::Undo).unwrap();
    assert_eq!(undone.objects[0].place.moved, [0.0; 3]);
    assert_eq!(undone.refs[0].path, "../first/blade.dds");
    assert_eq!(found(&s), [Found::Same]);
    go(&s, id, Go::Redo).unwrap();
    // The checkpoint was made while the project lay in the first folder: gone back to, it finds its picture.
    let back = restore(&s, id, mark).unwrap();
    assert_eq!(back.refs[0].path, "../first/blade.dds");
    assert_eq!(found(&s), [Found::Same]);
    // The next studio reads the same from the file.
    save(&s, id).unwrap();
    close(&s, id, false).unwrap();
    let opened = open(&s, &file).unwrap();
    assert_eq!(opened.refs[0].path, "../first/blade.dds");
    let id = opened.doc_id;
    assert_eq!(
        refs_found(&s, id).unwrap()[0].found,
        Found::Same,
        "{:?}",
        opened.steps
    );
    go(&s, id, Go::Undo).unwrap();
    let again = restore(&s, id, mark).unwrap();
    assert_eq!(again.refs[0].path, "../first/blade.dds");
    assert_eq!(refs_found(&s, id).unwrap()[0].found, Found::Same);
}

#[test]
fn pictures_named_beside_a_project_are_found_by_a_scene_that_has_that_file_no_longer() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let s = state(&profile);
    let project = dir.path().join("sword");
    std::fs::create_dir_all(&project).unwrap();
    let picture = project.join("blade.dds");
    std::fs::write(&picture, b"blade picture").unwrap();
    let file = project.join("sword.shmodel");
    let id = worked(&s);
    save_as(&s, id, &file).unwrap();
    let named = ref_add(&s, id, &picture, None).unwrap().view;
    assert_eq!(named.refs[0].path, "blade.dds");
    step(&s, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    save(&s, id).unwrap();
    close(&s, id, false).unwrap();
    let same = |state: &AppState, id: u64| {
        let found = refs_found(state, id).unwrap();
        assert_eq!(found[0].found, Found::Same, "{}", found[0].at);
        assert_eq!(ref_bytes(state, id, 0).unwrap().1, b"blade picture");
    };

    // A copy whose end is cut opens as far as it reads, as a scene with no file it saves to: its picture is still
    // the one beside the file it came from.
    let whole = std::fs::read(&file).unwrap();
    let cut = project.join("cut.shmodel");
    std::fs::write(&cut, &whole[..whole.len() - 6]).unwrap();
    let opened = open(&s, &cut).unwrap();
    assert!(opened.file.is_none() && opened.damage.is_some());
    same(&s, opened.doc_id);
    // The studio stops, and the next one brings the scene back from the studio's own folder: the same picture.
    s.scene_docs().clear();
    let next = state(&profile);
    let left = keep::found(&next).unwrap();
    assert_eq!(left.len(), 1);
    let back = keep::bring_back(&next, &left[0].file).unwrap();
    assert!(back.file.is_none());
    same(&next, back.doc_id);
    // Saved as a new file elsewhere, the picture is named from there and is still that file.
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let saved = save_as(&next, back.doc_id, &elsewhere.join("new.shmodel")).unwrap();
    assert_ne!(saved.refs[0].path, "blade.dds");
    same(&next, back.doc_id);
    close(&next, back.doc_id, false).unwrap();

    // A scene with steps its project file lacks, a stop, and the project file is another by the time the studio is
    // back: the scene has no file then, and its picture is still found beside where the file was.
    let opened = open(&next, &file).unwrap();
    step(&next, opened.doc_id, moved(0, [0.0, 2.0, 0.0])).unwrap();
    next.scene_docs().clear();
    std::fs::write(&file, b"SHMODEL\0 something else now").unwrap();
    let last = state(&profile);
    let left = keep::found(&last).unwrap();
    assert_eq!(left.len(), 1);
    let back = keep::bring_back(&last, &left[0].file).unwrap();
    assert!(back.file.is_none(), "{:?}", back.notes);
    same(&last, back.doc_id);
}

/// What is said of an edit that was only looked at, and the mesh after it as the editing view takes one.
fn looked(sent: &[u8]) -> (serde_json::Value, &[u8]) {
    let long = u32::from_le_bytes(sent[..4].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&sent[4..4 + long]).unwrap(),
        &sent[4 + long..],
    )
}

#[test]
fn an_edit_of_a_scenes_mesh_that_is_only_looked_at_makes_no_step_and_shows_what_the_step_then_makes()
 {
    use studio_formats::edit::ops::Op;
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = new(&state).unwrap().doc_id;
    step(&state, id, a_box([1.0; 3])).unwrap();
    let before = view(&state, id).unwrap();
    let log = log_len(&state, id);
    let wire = mesh(&state, id, 0).unwrap();
    let lift = Op::Extrude {
        faces: vec![0],
        by: [0.0, 0.0, 0.5],
    };

    // Looked at: what the step would select, what it does to the mesh, and the mesh after it. Nothing is made.
    let sent = would_edit(&state, id, 0, lift.clone(), Some(before.revision)).unwrap();
    let (said, after) = looked(&sent);
    assert!(!said["faces"].as_array().unwrap().is_empty(), "{said}");
    let review: Vec<&str> = said["review"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap())
        .collect();
    assert!(
        review.iter().any(|l| l.starts_with("Faces: ")),
        "{review:?}"
    );
    assert!(after != &wire[16..], "the mesh shown is the one after");
    assert_eq!(view(&state, id).unwrap(), before, "looking changed nothing");
    assert_eq!(log_len(&state, id), log);
    assert_eq!(mesh(&state, id, 0).unwrap(), wire);

    // Made: the same selection, the same lines, the same mesh.
    let made = step(
        &state,
        id,
        SceneOp::Mesh {
            object: 0,
            step: studio_formats::scene::mesh::MeshStep::Edit { op: lift.clone() },
        },
    )
    .unwrap();
    assert_eq!(serde_json::json!(made.faces), said["faces"]);
    assert_eq!(serde_json::json!(made.points), said["points"]);
    assert_eq!(serde_json::json!(made.review), said["review"]);
    assert_eq!(serde_json::json!(made.notes), said["notes"]);
    assert_eq!(&mesh(&state, id, 0).unwrap()[16..], after);
    assert_eq!(view(&state, id).unwrap().done, before.done + 1);

    // A step that is no edit of a mesh says nothing of one.
    let plain = step(&state, id, moved(0, [1.0, 0.0, 0.0])).unwrap();
    assert!(plain.notes.is_empty() && plain.review.is_empty());

    // What the step would be refused for is said, in the step's own words, and nothing is made.
    let now = view(&state, id).unwrap();
    let gone = Op::Extrude {
        faces: vec![9_999],
        by: [0.0, 0.0, 0.5],
    };
    let why = refusal(would_edit(&state, id, 0, gone.clone(), None));
    let asked = SceneOp::Mesh {
        object: 0,
        step: studio_formats::scene::mesh::MeshStep::Edit { op: gone },
    };
    assert_eq!(why, refusal(step(&state, id, asked)));
    assert!(refusal(would_edit(&state, id, 9, lift.clone(), None)).contains("object 9"));
    // An edit that would leave the mesh as it is: the look says so with the edit's own reason, the step is refused
    // and adds nothing. (Making this edge of the lifted box hard changes no normal of it.)
    let source = with(&state, id, |d| Ok(d.history.scene().mesh(0)?.source()?)).unwrap();
    let face = source.faces.values().next().unwrap();
    let hard = Op::Edges {
        edges: vec![[face.corners[0].point, face.corners[1].point]],
        hard: true,
    };
    let why = refusal(would_edit(&state, id, 0, hard.clone(), None));
    assert!(
        why.starts_with("This edit would change nothing of the mesh: 1 edge "),
        "{why}"
    );
    let asked = SceneOp::Mesh {
        object: 0,
        step: studio_formats::scene::mesh::MeshStep::Edit { op: hard },
    };
    let why = refusal(step(&state, id, asked));
    assert!(why.contains("no step was added"), "{why}");
    assert_eq!(view(&state, id).unwrap(), now);
    // Asked of the scene as it was before another step: refused as the step would be.
    let stale = would_edit(&state, id, 0, lift, Some(now.revision - 1)).unwrap_err();
    assert_eq!(stale.code, "stale");
    assert_eq!(view(&state, id).unwrap(), now);
}

#[test]
fn a_scenes_mesh_is_checked_as_it_is_and_the_check_changes_nothing() {
    use studio_formats::edit::check::FindingKind;
    use studio_formats::edit::ops::Op;
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = new(&state).unwrap().doc_id;
    step(&state, id, a_box([1.0; 3])).unwrap();
    let before = view(&state, id).unwrap();
    let whole = checked(&state, id, 0).unwrap();
    assert!(!whole.stops(), "{:?}", whole.findings);
    assert_eq!((whole.faces, whole.triangles.count), (6, 12));
    assert!(
        whole
            .findings
            .iter()
            .all(|f| f.kind != FindingKind::OpenEdges)
    );
    // A face deleted leaves a hole, and the check names its edges.
    step(
        &state,
        id,
        SceneOp::Mesh {
            object: 0,
            step: studio_formats::scene::mesh::MeshStep::Edit {
                op: Op::Delete { faces: vec![0] },
            },
        },
    )
    .unwrap();
    let now = view(&state, id).unwrap();
    let holed = checked(&state, id, 0).unwrap();
    let open = holed
        .findings
        .iter()
        .find(|f| f.kind == FindingKind::OpenEdges)
        .expect("the hole is found");
    assert_eq!(
        (open.count, open.edges.len(), open.borders),
        (4, 4, Some(1))
    );
    assert_eq!(view(&state, id).unwrap(), now, "checking changed nothing");
    assert!(now.revision > before.revision);
    assert!(checked(&state, id, 9).is_err());
}
