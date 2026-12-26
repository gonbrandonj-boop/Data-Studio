//! A model document's edits of points and faces: each is one step that Undo takes back to the bytes before, the
//! same steps made again give the same file, and a character mesh has a document too.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::edit::Kind;
use studio_formats::edit::ops::{How, Op};

use super::super::editing::{checked, edit, mesh, would_edit};
use super::*;

const BODY: &str = r"Character\Human\3DC\a.3DC";

fn slide(points: Vec<u32>, by: [f64; 3]) -> Op {
    Op::Transform {
        points,
        m: [
            [1.0, 0.0, 0.0, by[0]],
            [0.0, 1.0, 0.0, by[1]],
            [0.0, 0.0, 1.0, by[2]],
        ],
        how: How::Move,
    }
}

/// The document's mesh with its steps in effect.
fn now(m: &Made, doc: u64) -> Vec<u8> {
    m.state.mesh_docs().get(&doc).unwrap().now.to_vec()
}

/// The words of the buffer the editing view is sent, from `at`.
fn word(sent: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(sent[at..at + 4].try_into().unwrap())
}

#[test]
fn a_moved_point_is_one_step_that_changes_its_own_bytes_and_undo_gives_the_file_back() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert_eq!((v.kind, v.bones, v.ids), (Kind::Item, 0, 0));
    let made = edit(&m.state, v.doc_id, v.ids, slide(vec![1], [0.0, 0.0, 2.0])).unwrap();
    assert_eq!(made.points, [1]);
    assert_eq!(made.doc.steps, ["Moved 1 point by 0, 0, 2"]);
    assert_eq!(
        (made.doc.done, made.doc.changed, made.doc.vertices),
        (1, true, 3)
    );
    // The second vertex's Z, in the mesh and in its one frame: nothing else.
    let (was, is) = (bow(), now(&m, v.doc_id));
    let differ: Vec<usize> = (0..was.len()).filter(|&i| was[i] != is[i]).collect();
    let vertex = 4 + NAME.len() + 4 + 32 + 8;
    let frame = 4 + NAME.len() + 4 + 3 * 32 + 4 + 6 + 4 + 4 + 4 + 24 + 8;
    assert!(
        differ
            .iter()
            .all(|i| (vertex..vertex + 4).contains(i) || (frame..frame + 4).contains(i))
    );
    assert!(!differ.is_empty());
    assert_eq!(drawn(&m), is, "every view draws the step");

    assert_eq!(
        undo(&m.state, v.doc_id).unwrap().notes,
        ["Undone: Moved 1 point by 0, 0, 2."]
    );
    assert_eq!(now(&m, v.doc_id), bow());
    redo(&m.state, v.doc_id).unwrap();
    assert_eq!(now(&m, v.doc_id), is);

    // It goes into the change list as the file, and the list holds those bytes.
    let staged = stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    assert!(!staged.doc.unwrap().changed);
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), is);
}

#[test]
fn steps_that_add_points_are_made_again_from_the_first_file_to_the_same_bytes_and_ids() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    // The triangle lifted: three new points under ids 3, 4 and 5, three sides, and the file written whole.
    let lifted = edit(
        &m.state,
        v.doc_id,
        v.ids,
        Op::Extrude {
            faces: vec![0],
            by: [0.0, 0.0, 1.0],
        },
    )
    .unwrap();
    assert_eq!(
        (lifted.points.clone(), lifted.faces.clone()),
        (vec![3, 4, 5], vec![0])
    );
    assert_eq!(
        (lifted.doc.triangles, lifted.doc.frames, lifted.doc.ids),
        (7, 1, 0)
    );
    let after_one = now(&m, v.doc_id);
    // A whole-mesh step between: the points keep their ids, and the next edit names one made by the first.
    apply(&m.state, v.doc_id, moved(1.0)).unwrap();
    edit(&m.state, v.doc_id, v.ids, slide(vec![4], [0.0, 0.5, 0.0])).unwrap();
    let after_three = now(&m, v.doc_id);
    let sent = mesh(&m.state, v.doc_id).unwrap();
    // The revision and the ids number, then the mesh: version 1, an item mesh, 6 points, 4 faces, 15 corners.
    assert_eq!(
        [word(&sent, 8), word(&sent, 16), word(&sent, 20)],
        [0, 1, 0]
    );
    assert_eq!(
        [word(&sent, 24), word(&sent, 28), word(&sent, 32)],
        [6, 4, 15]
    );

    for _ in 0..3 {
        undo(&m.state, v.doc_id).unwrap();
    }
    assert_eq!(now(&m, v.doc_id), bow());
    redo(&m.state, v.doc_id).unwrap();
    assert_eq!(now(&m, v.doc_id), after_one);
    redo(&m.state, v.doc_id).unwrap();
    redo(&m.state, v.doc_id).unwrap();
    assert_eq!(now(&m, v.doc_id), after_three);
    assert_eq!(mesh(&m.state, v.doc_id).unwrap()[16..], sent[16..]);
    // Two steps back, one of them is made anew: the step undone after it is gone, and its ids with it.
    undo(&m.state, v.doc_id).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    let again = edit(&m.state, v.doc_id, v.ids, slide(vec![4], [0.0, 0.5, 0.0])).unwrap();
    assert_eq!((again.doc.steps.len(), again.doc.done), (2, 2));
}

#[test]
fn a_refused_edit_changes_nothing_and_a_selection_made_before_a_replaced_mesh_is_refused() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let before = view(&m.state, v.doc_id).unwrap();
    let gone = edit(&m.state, v.doc_id, v.ids, slide(vec![9], [1.0, 0.0, 0.0])).unwrap_err();
    assert!(gone.message.contains("Select again"), "{}", gone.message);
    let nothing = edit(&m.state, v.doc_id, v.ids, slide(vec![0], [0.0; 3])).unwrap_err();
    assert!(
        nothing.message.contains("changes nothing"),
        "{}",
        nothing.message
    );
    let last = edit(&m.state, v.doc_id, v.ids, Op::Delete { faces: vec![0] }).unwrap_err();
    assert!(
        last.message.contains("at least one face"),
        "{}",
        last.message
    );
    assert_eq!(view(&m.state, v.doc_id).unwrap(), before);
    assert_eq!(now(&m, v.doc_id), bow());

    // Started over, the ids start anew: what was selected before names nothing a step may be made on.
    edit(&m.state, v.doc_id, v.ids, slide(vec![0], [1.0, 0.0, 0.0])).unwrap();
    let over = start_over(&m.state, v.doc_id).unwrap();
    assert_eq!(over.ids, v.ids + 1);
    let stale = edit(&m.state, v.doc_id, v.ids, slide(vec![0], [1.0, 0.0, 0.0])).unwrap_err();
    assert!(
        stale
            .message
            .contains("started over since this was selected"),
        "{}",
        stale.message
    );
    assert_eq!(view(&m.state, v.doc_id).unwrap().done, 0);
    assert!(mesh(&m.state, 77).is_err());
    assert!(edit(&m.state, 77, 0, slide(vec![0], [1.0, 0.0, 0.0])).is_err());
}

#[test]
fn a_character_mesh_has_a_document_of_point_and_face_steps_that_its_views_draw() {
    let m = made();
    let body = entry(&m.state, m.id, BODY);
    let shown = legacy_models::open(&m.state, m.id, body, None)
        .unwrap()
        .info;
    let v = open(&m.state, m.id, body, "tab").unwrap();
    assert_eq!((v.kind, v.bones), (Kind::Character, 2));
    assert_eq!((v.vertices, v.triangles, v.frames), (3, 1, 0));
    // The steps on a whole mesh at once are an item mesh's.
    let whole = apply(&m.state, v.doc_id, moved(1.0)).unwrap_err();
    assert!(
        whole.message.contains("is a character mesh"),
        "{}",
        whole.message
    );
    assert!(preview(&m.state, v.doc_id, Some(moved(1.0))).is_err());
    let from = replace_from(&m.state, v.doc_id, &m.out.join("none.obj")).unwrap_err();
    assert!(
        from.message.contains("is a character mesh"),
        "{}",
        from.message
    );
    assert_eq!(view(&m.state, v.doc_id).unwrap().done, 0);

    // One weight and one minus it is what layout 333 holds: written in place, the file as long as it was.
    let set = Op::Weights {
        points: vec![0],
        bones: [0, 1, 0],
        weights: [0.5, 0.5, 0.0],
    };
    let weighed = edit(&m.state, v.doc_id, v.ids, set).unwrap();
    assert_eq!(
        weighed.doc.steps,
        ["Weights of 1 point set: bone 0 by 0.5, bone 1 by 0.5"]
    );
    let is = now(&m, v.doc_id);
    assert_eq!(is.len(), mesh_333().len());
    edit(&m.state, v.doc_id, v.ids, slide(vec![0], [3.0, 0.0, 0.0])).unwrap();
    // Its view is drawn anew from the document, in place.
    legacy_models::reshow(&m.state, shown.model_id).unwrap();
    assert_eq!(first_x(&m.state, shown.model_id), 3.0);
    let sent = mesh(&m.state, v.doc_id).unwrap();
    // A character mesh of 3 points, 1 face, 3 corners and 2 bones; the first point's bones and weights follow.
    assert_eq!(
        [
            word(&sent, 20),
            word(&sent, 24),
            word(&sent, 28),
            word(&sent, 32),
            word(&sent, 36)
        ],
        [1, 3, 1, 3, 2]
    );
    let skin = 16 + 28 + 3 * 16;
    assert_eq!(&sent[skin..skin + 4], &[0, 1, 0, 0]);
    undo(&m.state, v.doc_id).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    assert_eq!(now(&m, v.doc_id), mesh_333());

    redo(&m.state, v.doc_id).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    assert_eq!(bytes_now(&m.state, m.id, body).unwrap(), is);
}

/// What is said of an edit that was only looked at, and the mesh after it as the editing view takes one.
fn seen_edit(sent: &[u8]) -> (serde_json::Value, &[u8]) {
    let long = word(sent, 0) as usize;
    (
        serde_json::from_slice(&sent[4..4 + long]).unwrap(),
        &sent[4 + long..],
    )
}

#[test]
fn an_edit_that_is_only_looked_at_makes_no_step_and_shows_the_mesh_the_step_then_makes() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let before = view(&m.state, v.doc_id).unwrap();
    let lift = Op::Extrude {
        faces: vec![0],
        by: [0.0, 1.0, 0.0],
    };
    let looked = would_edit(&m.state, v.doc_id, v.ids, &lift).unwrap();
    // Nothing of the document changed: no step, no revision, the same bytes, and Undo has nothing to take back.
    assert_eq!(view(&m.state, v.doc_id).unwrap(), before);
    assert_eq!(now(&m, v.doc_id), bow());
    // Looked at again it is the same answer, to the byte.
    assert_eq!(
        would_edit(&m.state, v.doc_id, v.ids, &lift).unwrap(),
        looked
    );

    // Made, the step is what was shown: the same mesh, the same points and faces to select.
    let (said, shown) = seen_edit(&looked);
    let made = edit(&m.state, v.doc_id, v.ids, lift).unwrap();
    let sent = mesh(&m.state, v.doc_id).unwrap();
    assert_eq!(shown, &sent[16..], "after the revision and the ids number");
    assert_eq!(said["points"], serde_json::json!(made.points));
    assert_eq!(said["faces"], serde_json::json!(made.faces));
    assert_eq!(said["review"], serde_json::json!(made.review));
    assert!(!made.review.is_empty(), "an edit that adds faces is said");
    // What the written file says is said of the look too.
    let notes: Vec<String> = serde_json::from_value(said["notes"].clone()).unwrap();
    for note in &made.doc.notes {
        assert!(notes.contains(note), "{note}: {notes:?}");
    }

    // What the step would be refused for is said of the look in the same words, and nothing changes.
    let at = view(&m.state, v.doc_id).unwrap();
    for op in [
        slide(vec![99], [1.0, 0.0, 0.0]),
        Op::Delete { faces: vec![9_999] },
        Op::Delete { faces: Vec::new() },
    ] {
        let looked = would_edit(&m.state, v.doc_id, v.ids, &op).unwrap_err();
        let asked = edit(&m.state, v.doc_id, v.ids, op).unwrap_err();
        assert_eq!(looked.message, asked.message);
        assert_eq!(view(&m.state, v.doc_id).unwrap(), at);
    }
    let nothing = would_edit(&m.state, v.doc_id, v.ids, &slide(vec![0], [0.0; 3])).unwrap_err();
    assert!(
        nothing.message.contains("change nothing"),
        "{}",
        nothing.message
    );
    // A selection made before the ids started anew is refused, and a document that is not open.
    let stale = would_edit(
        &m.state,
        v.doc_id,
        v.ids + 1,
        &slide(vec![0], [1.0, 0.0, 0.0]),
    )
    .unwrap_err();
    assert!(stale.message.contains("Select again"), "{}", stale.message);
    assert!(would_edit(&m.state, 77, 0, &slide(vec![0], [1.0, 0.0, 0.0])).is_err());
    assert_eq!(view(&m.state, v.doc_id).unwrap(), at);
}

#[test]
fn a_documents_mesh_is_checked_as_it_is_with_its_steps_and_the_check_changes_nothing() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let before = view(&m.state, v.doc_id).unwrap();
    // One triangle: three open edges in one border, nothing that stops the file.
    let report = checked(&m.state, v.doc_id).unwrap();
    assert_eq!(
        (report.points, report.faces, report.triangles.count),
        (3, 1, 1)
    );
    assert!(!report.stops());
    assert_eq!(view(&m.state, v.doc_id).unwrap(), before);
    // With a step in effect it is the mesh after the step that is checked.
    edit(
        &m.state,
        v.doc_id,
        v.ids,
        Op::Extrude {
            faces: vec![0],
            by: [0.0, 1.0, 0.0],
        },
    )
    .unwrap();
    let lifted = checked(&m.state, v.doc_id).unwrap();
    assert!(lifted.faces > 1 && lifted.triangles.count > 1);
    assert!(checked(&m.state, 77).is_err());
}
