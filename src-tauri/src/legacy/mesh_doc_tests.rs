//! An item mesh's document on a small client made here: its steps, undo and redo, its preview, the change list and a
//! new file, and what the two kinds of view draw of it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::legacy::Reader;
use studio_formats::legacy::looks::Part;

use super::super::changes::{self, Change};
use super::super::changes_tests::{kept, seen};
use super::super::convert::tests::{client, mesh_333};
use super::super::own_format::replace_in_list;
use super::super::route::tests::{entry, state};
use super::*;
use crate::commands::legacy_models;
use crate::commands::legacy_open::open as open_client;
use crate::commands::legacy_stage::{open_parts, reshow_parts};
use crate::commands::models::Decoded;

#[path = "mesh_doc_edit_tests.rs"]
mod editing;
#[path = "mesh_doc_keep_tests.rs"]
mod keeping;
#[path = "mesh_doc_replace_tests.rs"]
mod replace_from;

const BOW: &str = r"Item\3DO\bow.3DO";
const NAME: &[u8] = b"bow\0";
/// A file that is no mesh.
const CLIP: &str = r"Character\Human\ANI\a.ANI";
/// Position, normal, UV: no two alike, none symmetric.
const VERTICES: [[f32; 8]; 3] = [
    [1.0, 2.0, 3.0, 1.0, 0.0, 0.0, 0.25, 0.75],
    [-4.0, 0.5, 6.0, 0.0, 1.0, 0.0, 0.1, 0.2],
    [0.0, -7.0, 0.125, 0.0, 0.0, 1.0, 0.9, 0.4],
];

/// An item mesh of one triangle and one vertex frame.
fn bow() -> Vec<u8> {
    let mut out = Vec::new();
    let floats = |out: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|f| out.extend(f.to_le_bytes()));
    out.extend((NAME.len() as u32).to_le_bytes());
    out.extend(NAME);
    out.extend(3u32.to_le_bytes());
    VERTICES.iter().for_each(|v| floats(&mut out, v));
    out.extend(1u32.to_le_bytes());
    [0u16, 1, 2]
        .iter()
        .for_each(|i| out.extend(i.to_le_bytes()));
    out.extend(30i32.to_le_bytes());
    out.extend(1u32.to_le_bytes());
    out.extend(0i32.to_le_bytes());
    VERTICES.iter().for_each(|v| floats(&mut out, &v[..6]));
    out
}

struct Made {
    _dir: tempfile::TempDir,
    out: PathBuf,
    sah: PathBuf,
    state: AppState,
    id: u64,
    at: usize,
}

fn made() -> Made {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(
        &dir.path().join("EP6"),
        &[
            (BOW, bow()),
            (r"Character\Human\3DC\a.3DC", mesh_333()),
            (CLIP, b"no mesh".to_vec()),
        ],
    );
    let id = open_client(&state, &sah).unwrap().id;
    let at = entry(&state, id, BOW);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    Made {
        _dir: dir,
        out,
        sah,
        state,
        id,
        at,
    }
}

fn pair(sah: &Path) -> (Vec<u8>, Vec<u8>) {
    (
        std::fs::read(sah).unwrap(),
        std::fs::read(sah.with_extension("saf")).unwrap(),
    )
}

fn moved(x: f32) -> Reshape {
    Reshape {
        moved: [x, 0.0, 0.0],
        ..Reshape::default()
    }
}

fn turned() -> Reshape {
    Reshape {
        turned: [0.0, 0.0, 90.0],
        ..Reshape::default()
    }
}

fn flipped() -> Reshape {
    Reshape {
        flip_v: true,
        uv_moved: [0.5, 0.0],
        ..Reshape::default()
    }
}

/// What the views of the bow draw: its document when that shows a step or a preview, else the file.
fn drawn(m: &Made) -> Vec<u8> {
    let archive = m.state.archive(m.id).unwrap();
    match shown(&m.state, &archive, m.id, m.at) {
        Some(bytes) => bytes.to_vec(),
        None => bytes_now(&m.state, m.id, m.at).unwrap(),
    }
}

/// Another route puts `bytes` into the change list as the bow.
fn replace(m: &Made, bytes: &[u8]) {
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let _held = changes::hold(&work).unwrap();
    replace_in_list(&work, &archive, m.id, m.at, bytes).unwrap();
}

fn reshaped(bytes: &[u8], edit: &Reshape) -> Vec<u8> {
    convert::reshape(bytes, edit).unwrap().bytes
}

#[test]
fn a_document_steps_undoes_and_redoes_to_the_same_bytes_and_a_preview_is_never_a_step() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert_eq!((v.vertices, v.triangles, v.frames), (3, 1, 1));
    assert_eq!(
        (v.steps.len(), v.done, v.changed, v.stale),
        (0, 0, false, false)
    );
    assert_eq!(
        (v.title.as_str(), v.views, v.most_steps),
        (BOW, 1, MOST_STEPS)
    );
    assert_eq!(drawn(&m), bow());

    // A preview is drawn and is no step: the file made of the document does not have it.
    let p = preview(&m.state, v.doc_id, Some(moved(1.0))).unwrap();
    assert!(p.revision > v.revision);
    assert_eq!(p.preview.as_deref(), Some("Moved 1, 0, 0"));
    assert_eq!((p.done, p.changed), (0, false));
    assert_eq!(drawn(&m), reshaped(&bow(), &moved(1.0)));
    let plain = m.out.join("plain.3DO");
    let notes = save_as(&m.state, v.doc_id, &plain).unwrap();
    assert_eq!(std::fs::read(&plain).unwrap(), bow());
    assert!(notes.iter().any(|n| n.contains("preview")), "{notes:?}");
    // The same preview again changes nothing; an edit of nothing takes it away.
    let again = preview(&m.state, v.doc_id, Some(moved(1.0))).unwrap();
    assert_eq!(again.revision, p.revision);
    let none = preview(&m.state, v.doc_id, Some(Reshape::default())).unwrap();
    assert_eq!(none.preview, None);
    assert_eq!(drawn(&m), bow());

    // Two steps, each on the one before.
    preview(&m.state, v.doc_id, Some(moved(9.0))).unwrap();
    let one = apply(&m.state, v.doc_id, turned()).unwrap();
    assert_eq!((one.steps.len(), one.done, one.changed), (1, 1, true));
    assert_eq!(one.preview, None, "a step takes the preview away");
    let first = reshaped(&bow(), &turned());
    assert_eq!(drawn(&m), first);
    let two = apply(&m.state, v.doc_id, flipped()).unwrap();
    assert_eq!(two.steps[1], "UVs: V flipped, moved 0.5, 0");
    let second = reshaped(&first, &flipped());
    assert_eq!(drawn(&m), second);
    assert_eq!(
        (two.vertices, two.triangles, two.frames),
        (3, 1, 1),
        "no step adds, removes or reorders a vertex or a triangle"
    );

    // Undo gives the bytes there were, down to the file itself; redo the bytes again. What is previewed stays shown
    // on the mesh each of them gives.
    preview(&m.state, v.doc_id, Some(moved(3.0))).unwrap();
    let back = undo(&m.state, v.doc_id).unwrap();
    assert_eq!((back.steps.len(), back.done), (2, 1));
    assert_eq!(back.preview.as_deref(), Some("Moved 3, 0, 0"));
    assert_eq!(drawn(&m), reshaped(&first, &moved(3.0)));
    let again = redo(&m.state, v.doc_id).unwrap();
    assert_eq!(again.preview.as_deref(), Some("Moved 3, 0, 0"));
    assert_eq!(drawn(&m), reshaped(&second, &moved(3.0)));
    preview(&m.state, v.doc_id, None).unwrap();
    assert_eq!(drawn(&m), second);
    undo(&m.state, v.doc_id).unwrap();
    assert_eq!(drawn(&m), first);
    let start = undo(&m.state, v.doc_id).unwrap();
    assert_eq!((start.done, start.changed), (0, false));
    assert_eq!(drawn(&m), bow());
    assert!(
        undo(&m.state, v.doc_id)
            .unwrap_err()
            .message
            .contains("no step to undo")
    );
    redo(&m.state, v.doc_id).unwrap();
    let both = redo(&m.state, v.doc_id).unwrap();
    assert_eq!((both.done, both.changed), (2, true));
    assert_eq!(drawn(&m), second);
    assert!(redo(&m.state, v.doc_id).is_err());

    // A new step after an undo: the undone one can no longer be made again.
    undo(&m.state, v.doc_id).unwrap();
    let other = apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    assert_eq!(
        other.steps,
        ["Turned 0, 0, 90 degrees about X, Y, Z", "Moved 2, 0, 0"]
    );
    assert!(redo(&m.state, v.doc_id).is_err());
    assert_eq!(drawn(&m), reshaped(&first, &moved(2.0)));

    // Refused, a step changes nothing: an edit of nothing, a number that is none.
    let before = view(&m.state, v.doc_id).unwrap();
    assert!(apply(&m.state, v.doc_id, Reshape::default()).is_err());
    assert!(apply(&m.state, v.doc_id, moved(f32::NAN)).is_err());
    assert!(preview(&m.state, v.doc_id, Some(moved(f32::INFINITY))).is_err());
    assert_eq!(view(&m.state, v.doc_id).unwrap(), before);
}

#[test]
fn its_steps_go_into_the_change_list_as_one_replace_and_only_onto_the_file_they_were_made_on() {
    let m = made();
    let before = pair(&m.sah);
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    // Nothing to add yet.
    assert!(stage(&m.state, v.doc_id, &seen).is_err());
    assert!(kept(&m.state, m.id).changes.is_empty());

    apply(&m.state, v.doc_id, turned()).unwrap();
    preview(&m.state, v.doc_id, Some(moved(5.0))).unwrap();
    let first = reshaped(&bow(), &turned());
    // A client's index is not the one the page saw: refused, nothing staged.
    assert!(stage(&m.state, v.doc_id, "00").is_err());
    assert!(kept(&m.state, m.id).changes.is_empty());
    let staged = stage(&m.state, v.doc_id, &seen).unwrap().doc.unwrap();
    assert!(!staged.changed && !staged.stale);
    assert!(
        staged.notes[0].contains("its one step"),
        "{:?}",
        staged.notes
    );
    assert!(staged.notes[0].contains("preview"), "{:?}", staged.notes);
    let list = kept(&m.state, m.id);
    assert_eq!(list.changes.len(), 1);
    assert!(matches!(&list.changes[0].change, Change::Replace { entry, .. } if *entry == m.at));
    // The list has the step and not the preview; the views still draw the preview.
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), first);
    assert_eq!(drawn(&m), reshaped(&first, &moved(5.0)));
    assert_eq!(
        pair(&m.sah),
        before,
        "the client's own files are as they were"
    );
    // The same again adds nothing.
    assert!(
        stage(&m.state, v.doc_id, &seen)
            .unwrap_err()
            .message
            .contains("nothing was added")
    );
    assert_eq!(kept(&m.state, m.id).changes.len(), 1);

    // Undone after it was added, the earlier mesh can be added in its turn.
    undo(&m.state, v.doc_id).unwrap();
    assert!(view(&m.state, v.doc_id).unwrap().changed);
    stage(&m.state, v.doc_id, &seen).unwrap();
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), bow());

    // Another file comes into the change list under the document: its next steps are not put over it.
    apply(&m.state, v.doc_id, moved(1.0)).unwrap();
    let other = reshaped(&bow(), &moved(-3.0));
    replace(&m, &other);
    let count = kept(&m.state, m.id).changes.len();
    let refused = stage(&m.state, v.doc_id, &seen).unwrap_err();
    assert!(
        refused
            .message
            .contains("not the file these steps were made on"),
        "{}",
        refused.message
    );
    assert_eq!(kept(&m.state, m.id).changes.len(), count);
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), other);
    let stale = view(&m.state, v.doc_id).unwrap();
    assert!(stale.stale && stale.changed && stale.done == 1);
    // Its steps are still there, and go into a new file; a file that is there is never written over.
    let target = m.out.join("bow_edited.3DO");
    save_as(&m.state, v.doc_id, &target).unwrap();
    let on_first = reshaped(&reshaped(&bow(), &turned()), &moved(1.0));
    assert_ne!(
        std::fs::read(&target).unwrap(),
        on_first,
        "the turn was undone"
    );
    assert_eq!(
        std::fs::read(&target).unwrap(),
        reshaped(&bow(), &moved(1.0))
    );
    assert!(save_as(&m.state, v.doc_id, &target).is_err());
    assert_eq!(
        std::fs::read(&target).unwrap(),
        reshaped(&bow(), &moved(1.0))
    );
    // A saved file reads as an item mesh with the same counts.
    let counts = convert::item_counts(&std::fs::read(&target).unwrap()).unwrap();
    assert_eq!(
        (counts.vertices, counts.triangles, counts.frames),
        (3, 1, 1)
    );

    // Started over, the document is of the file as the list has it now.
    let over = start_over(&m.state, v.doc_id).unwrap();
    assert_eq!(
        (over.steps.len(), over.done, over.changed, over.stale),
        (0, 0, false, false)
    );
    assert!(
        over.notes[0].contains("one step is gone"),
        "{:?}",
        over.notes
    );
    assert_eq!(drawn(&m), other);
    // With no step made, a file the list replaces is simply the one shown.
    let third = reshaped(&bow(), &moved(7.0));
    replace(&m, &third);
    let follows = view(&m.state, v.doc_id).unwrap();
    assert!(!follows.stale && !follows.changed);
    assert_eq!(drawn(&m), third);
    assert_eq!(pair(&m.sah), before);
}

#[test]
fn a_file_the_change_list_replaces_under_a_document_is_never_drawn_over_or_stepped_on_unseen() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    let file = legacy_models::open(&m.state, m.id, m.at, None)
        .unwrap()
        .info;

    // With no step made, the views draw the file the list has, at once and without asking the document.
    let other = reshaped(&bow(), &moved(-3.0));
    replace(&m, &other);
    assert_eq!(drawn(&m), other);
    legacy_models::reshow(&m.state, file.model_id).unwrap();
    assert_eq!(first_x(&m.state, file.model_id), -2.0);
    // What is typed is shown on that file, and the first step is made on it: it goes into the list.
    let p = preview(&m.state, v.doc_id, Some(moved(1.0))).unwrap();
    assert_eq!(p.preview.as_deref(), Some("Moved 1, 0, 0"));
    assert_eq!(drawn(&m), reshaped(&other, &moved(1.0)));
    let third = reshaped(&bow(), &moved(7.0));
    replace(&m, &third);
    let one = apply(&m.state, v.doc_id, moved(1.0)).unwrap();
    assert!(!one.stale && one.changed);
    assert_eq!(drawn(&m), reshaped(&third, &moved(1.0)));
    stage(&m.state, v.doc_id, &seen).unwrap();
    assert_eq!(
        bytes_now(&m.state, m.id, m.at).unwrap(),
        reshaped(&third, &moved(1.0))
    );

    // Its steps are in the list, and another route replaces the file there. The document has not looked yet and
    // says nothing would be lost; told that the list changed, it says so, to a tab that is not shown too.
    assert!(!m.state.mesh_docs().get(&v.doc_id).unwrap().changed());
    assert!(m.state.open_documents(m.id, Some(m.at)).len() == 1);
    replace(&m, &other);
    let told = look_all(&m.state, m.id);
    assert_eq!(told.len(), 1);
    assert!(told[0].stale && told[0].changed && told[0].holders == ["tab"]);
    assert!(look_all(&m.state, m.id).is_empty(), "told once");
    let open_now = m.state.open_documents(m.id, Some(m.at));
    assert!(
        open_now.iter().any(|t| t.contains("model steps not")),
        "{open_now:?}"
    );
    // Adding it says why it cannot go there, not that it is there already; nothing is added.
    let count = kept(&m.state, m.id).changes.len();
    let refused = stage(&m.state, v.doc_id, &seen).unwrap_err();
    assert!(
        refused.message.contains("not the file these steps"),
        "{}",
        refused.message
    );
    assert_eq!(kept(&m.state, m.id).changes.len(), count);
    // Its step is still drawn, and undone the document draws the file it began on.
    assert_eq!(drawn(&m), reshaped(&third, &moved(1.0)));
    let back = undo(&m.state, v.doc_id).unwrap();
    assert!(back.stale && back.changed, "the list has neither mesh");
    assert_eq!(drawn(&m), third);
    redo(&m.state, v.doc_id).unwrap();
    // The list gets the very mesh the steps give, by another way (the document's saved file put there, say): the
    // document is in the list, and says so once.
    replace(&m, &reshaped(&third, &moved(1.0)));
    let told = look_all(&m.state, m.id);
    assert_eq!(told.len(), 1);
    assert!(!told[0].stale && !told[0].changed && told[0].done == 1);
    assert!(look_all(&m.state, m.id).is_empty());
    assert!(
        stage(&m.state, v.doc_id, &seen)
            .unwrap_err()
            .message
            .contains("nothing was added")
    );

    // With every step undone, nothing in effect was made on the earlier file: a file the list replaces is the one
    // the document goes on with, the undone steps go, and what is typed stays shown on the new file.
    undo(&m.state, v.doc_id).unwrap();
    preview(&m.state, v.doc_id, Some(moved(2.0))).unwrap();
    replace(&m, &other);
    let told = look_all(&m.state, m.id);
    assert_eq!(told.len(), 1);
    assert!(!told[0].stale && !told[0].changed);
    assert_eq!((told[0].steps.len(), told[0].done), (0, 0));
    assert!(
        told[0].notes[0].contains("steps undone"),
        "{:?}",
        told[0].notes
    );
    assert_eq!(told[0].preview.as_deref(), Some("Moved 2, 0, 0"));
    assert_eq!(drawn(&m), reshaped(&other, &moved(2.0)));
    let one = apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    assert!(!one.stale && one.changed);
    stage(&m.state, v.doc_id, &seen).unwrap();
    assert_eq!(
        bytes_now(&m.state, m.id, m.at).unwrap(),
        reshaped(&other, &moved(2.0))
    );

    // A file that is no item mesh comes into the list under a document with nothing in effect: nothing is shown
    // or made on it, with the reason, and the document is as it was.
    start_over(&m.state, v.doc_id).unwrap();
    replace(&m, b"not a mesh");
    let as_it_is = |m: &Made| m.state.mesh_docs().get(&v.doc_id).unwrap().view(v.doc_id);
    let before = as_it_is(&m);
    for refused in [
        preview(&m.state, v.doc_id, Some(moved(1.0))).unwrap_err(),
        apply(&m.state, v.doc_id, moved(1.0)).unwrap_err(),
    ] {
        assert!(
            refused.message.contains("no item mesh any more"),
            "{}",
            refused.message
        );
    }
    // It is as it was but for saying, where its views show it, that it could not look and why.
    let after = as_it_is(&m);
    let said = after.unchecked.clone().unwrap();
    assert!(said.contains("no item mesh any more"), "{said}");
    assert_eq!(
        MeshDocView {
            unchecked: None,
            ..after
        },
        before
    );
    assert!(look_all(&m.state, m.id).is_empty());
}

/// The first vertex's X as the open view `model` holds it.
fn first_x(state: &AppState, model: u64) -> f32 {
    let docs = state.models();
    let Decoded::Model(m) = &docs.get(&model).unwrap().decoded else {
        panic!("no model");
    };
    m.meshes[0].positions[0]
}

#[test]
fn every_view_of_the_file_draws_the_document_and_is_drawn_anew_in_place() {
    let m = made();
    let parts = [Part {
        mesh: BOW.to_owned(),
        reader: Reader::Item,
        texture: None,
        alpha: 0,
        hold: None,
    }];
    // The file's own view and a row's view of it, opened before any step.
    let file = legacy_models::open(&m.state, m.id, m.at, None)
        .unwrap()
        .info;
    let row = open_parts(&m.state, m.id, &parts).unwrap();
    assert_eq!(first_x(&m.state, file.model_id), 1.0);
    assert_eq!(first_x(&m.state, row.model_id), 1.0);

    // One document for both, by the file's entry or by the path a row names.
    let v = open(&m.state, m.id, m.at, "file tab").unwrap();
    let by_path = open_path(&m.state, m.id, BOW, "row tab").unwrap();
    assert_eq!((by_path.doc_id, by_path.views), (v.doc_id, 2));

    apply(&m.state, v.doc_id, moved(10.0)).unwrap();
    let info = legacy_models::reshow(&m.state, file.model_id).unwrap();
    assert_eq!(info.model_id, file.model_id);
    assert_eq!(first_x(&m.state, file.model_id), 11.0);
    let (lo, hi) = (file.bounds.unwrap(), info.bounds.unwrap());
    assert_eq!(hi.0[0], lo.0[0] + 10.0, "the bounds are the moved mesh's");
    let info = reshow_parts(&m.state, row.model_id, m.id, &parts).unwrap();
    assert_eq!(info.model_id, row.model_id);
    assert_eq!(first_x(&m.state, row.model_id), 11.0);

    // A preview is drawn by both, a later revision never by an earlier one's kept mesh.
    preview(&m.state, v.doc_id, Some(moved(100.0))).unwrap();
    legacy_models::reshow(&m.state, file.model_id).unwrap();
    reshow_parts(&m.state, row.model_id, m.id, &parts).unwrap();
    assert_eq!(first_x(&m.state, file.model_id), 111.0);
    assert_eq!(first_x(&m.state, row.model_id), 111.0);
    // Undone, the preview stays shown on the mesh there is; taken away, the views draw the file again.
    undo(&m.state, v.doc_id).unwrap();
    reshow_parts(&m.state, row.model_id, m.id, &parts).unwrap();
    assert_eq!(first_x(&m.state, row.model_id), 101.0);
    preview(&m.state, v.doc_id, None).unwrap();
    reshow_parts(&m.state, row.model_id, m.id, &parts).unwrap();
    legacy_models::reshow(&m.state, file.model_id).unwrap();
    assert_eq!(first_x(&m.state, row.model_id), 1.0);
    assert_eq!(first_x(&m.state, file.model_id), 1.0);
    redo(&m.state, v.doc_id).unwrap();
    // A view opened now draws the document too.
    let late = legacy_models::open(&m.state, m.id, m.at, None)
        .unwrap()
        .info;
    assert_eq!(first_x(&m.state, late.model_id), 11.0);
    // What is not a view reads the file as the change list has it.
    let archive = m.state.archive(m.id).unwrap();
    let plain = legacy_models::read(&m.state, &archive, m.id, m.at, Reader::Item, 0).unwrap();
    assert_eq!(plain.model.meshes[0].positions[0], 1.0);

    // Steps not in the change list keep the client from being saved over them; a view that closes leaves the
    // document to the other, and the last one takes it and its steps away.
    let open_now = m.state.open_documents(m.id, Some(m.at));
    assert!(
        open_now
            .iter()
            .any(|t| t.contains("model steps not in the change list")),
        "{open_now:?}"
    );
    // The view that closes takes the preview with it: the one left draws the steps alone.
    preview(&m.state, v.doc_id, Some(moved(50.0))).unwrap();
    let left = release(&m.state, "file tab");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].holders, ["row tab"]);
    assert_eq!(left[0].preview, None);
    reshow_parts(&m.state, row.model_id, m.id, &parts).unwrap();
    assert_eq!(first_x(&m.state, row.model_id), 11.0);
    assert!(release(&m.state, "nobody").is_empty());
    assert_eq!(view(&m.state, v.doc_id).unwrap().views, 1);
    assert!(release(&m.state, "row tab").is_empty());
    assert!(view(&m.state, v.doc_id).is_err());
    assert!(shown(&m.state, &archive, m.id, m.at).is_none());
    legacy_models::reshow(&m.state, file.model_id).unwrap();
    reshow_parts(&m.state, row.model_id, m.id, &parts).unwrap();
    assert_eq!(first_x(&m.state, file.model_id), 1.0);
    assert_eq!(first_x(&m.state, row.model_id), 1.0);
    // A document opened again starts on the file, with none of the earlier one's steps.
    let fresh = open(&m.state, m.id, m.at, "file tab").unwrap();
    assert_ne!(fresh.doc_id, v.doc_id);
    assert_eq!((fresh.steps.len(), fresh.changed), (0, false));
    // Its client closing takes it away.
    m.state.drop_archive_documents(m.id);
    assert!(view(&m.state, fresh.doc_id).is_err());
}

#[test]
fn only_a_mesh_has_a_document_and_it_keeps_no_more_steps_than_it_says() {
    let m = made();
    let clip = entry(&m.state, m.id, CLIP);
    let refused = open(&m.state, m.id, clip, "tab").unwrap_err();
    assert!(
        refused
            .message
            .contains("no .3DO item mesh and no .3DC character mesh"),
        "{}",
        refused.message
    );
    let other = entry(&m.state, m.id, r"Character\Human\3DC\a.3DC");
    assert!(open(&m.state, m.id, usize::MAX, "tab").is_err());
    assert!(open(&m.state, m.id, m.at, "").is_err());
    assert!(open_path(&m.state, m.id, r"Item\3DO\none.3DO", "tab").is_err());
    assert!(m.state.mesh_docs().is_empty());
    assert!(view(&m.state, 77).is_err());
    assert!(apply(&m.state, 77, moved(1.0)).is_err());
    // A character mesh's view is drawn anew as an item mesh's is: with no document, from the file.
    let character = legacy_models::open(&m.state, m.id, other, None)
        .unwrap()
        .info;
    legacy_models::reshow(&m.state, character.model_id).unwrap();

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    for _ in 0..MOST_STEPS {
        apply(&m.state, v.doc_id, moved(1.0)).unwrap();
    }
    let full = apply(&m.state, v.doc_id, moved(1.0)).unwrap_err();
    assert!(
        full.message.contains("the most it keeps"),
        "{}",
        full.message
    );
    let now = view(&m.state, v.doc_id).unwrap();
    assert_eq!((now.steps.len(), now.done), (MOST_STEPS, MOST_STEPS));
    // Undone from the last step, the mesh is the one of the steps before it, made from the first.
    undo(&m.state, v.doc_id).unwrap();
    assert_eq!(drawn(&m), reshaped(&bow(), &moved((MOST_STEPS - 1) as f32)));
    assert_eq!(
        words(&Reshape {
            turned: [90.0, 0.0, 0.0],
            moved: [0.0, 1.5, 0.0],
            flip_u: true,
            flip_v: false,
            uv_scaled: [2.0, 1.0],
            uv_moved: [0.0, 0.0],
        }),
        "Turned 90, 0, 0 degrees about X, Y, Z; moved 0, 1.5, 0; UVs: U flipped, scaled 2 by 1"
    );
}

#[test]
fn a_change_list_that_cannot_be_read_is_said_in_the_document_and_nothing_goes_into_it_until_it_was()
{
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    apply(&m.state, v.doc_id, moved(1.0)).unwrap();
    stage(&m.state, v.doc_id, &seen).unwrap();
    apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    let before = view(&m.state, v.doc_id).unwrap();
    assert!(before.changed && before.unchecked.is_none());
    let shown = drawn(&m);
    // The file the list holds here goes missing under the studio: the list does not read for this entry.
    let staged = m.state.staged_replacement(m.id, m.at).unwrap();
    let held = std::fs::read(&staged).unwrap();
    std::fs::remove_file(&staged).unwrap();

    // Every document of the client looks. This one says that it could not, and is as it was with every step.
    let [told] = &look_all(&m.state, m.id)[..] else {
        panic!("the document is told")
    };
    let why = told.unchecked.as_deref().unwrap();
    assert!(
        why.contains("could not be checked for") && why.contains("Look again"),
        "{why}"
    );
    assert_eq!(
        (told.steps.len(), told.done, told.changed, told.stale),
        (
            before.steps.len(),
            before.done,
            before.changed,
            before.stale
        )
    );
    assert_eq!(drawn(&m), shown);
    // The same failure again is no news; a second view that opens is told as well.
    assert!(look_all(&m.state, m.id).is_empty());
    assert!(
        open(&m.state, m.id, m.at, "other")
            .unwrap()
            .unchecked
            .is_some()
    );

    // Nothing goes into a list nobody could look at, and no step is made on it; the list and the steps stay.
    let count = kept(&m.state, m.id).changes.len();
    let refused = stage(&m.state, v.doc_id, &seen).unwrap_err();
    assert!(
        refused.message.contains("was not added to the change list")
            && refused.message.contains("could not be checked"),
        "{}",
        refused.message
    );
    assert_eq!(kept(&m.state, m.id).changes.len(), count);
    assert!(apply(&m.state, v.doc_id, moved(3.0)).is_err());
    assert_eq!(drawn(&m), shown);
    assert!(
        open(&m.state, m.id, m.at, "tab")
            .unwrap()
            .unchecked
            .is_some()
    );

    // The file is there again. Looking again takes the warning away, and the steps go in.
    std::fs::write(&staged, &held).unwrap();
    let [told] = &look_all(&m.state, m.id)[..] else {
        panic!("the document is told")
    };
    assert_eq!(
        (told.unchecked.as_deref(), told.changed, told.stale),
        (None, true, false)
    );
    let in_list = stage(&m.state, v.doc_id, &seen).unwrap().doc.unwrap();
    assert!(!in_list.changed && in_list.unchecked.is_none());
    assert_eq!(kept(&m.state, m.id).changes.len(), count);
}
