//! "Replace from a model file" in an item mesh's document: the file's mesh is one step of the document, which Undo
//! takes back with the steps before it kept, and which reaches the change list only when the document is added to
//! it. A unit test's exe is no jailed reader, so an `.fbx` is read in place here ([`super::super::model_source`]);
//! the jailed child has its own tests (`crates/studio-art/tests/fbx_jailed.rs`).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::legacy::read;

use super::super::super::glb_replace::tests::fbx::FBX;
use super::*;

/// One triangle, 1 wide and 3 tall, with its UVs and a normal.
const OBJ: &str =
    "v 0 0 0\nv 1 0 0\nv 0 3 0\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nf 1/1/1 2/2/1 3/3/1\n";
/// Two triangles, each of a material of its own colour.
const TWO: &str = "mtllib two.mtl\nv 0 0 0\nv 1 0 0\nv 0 3 0\nv 0 0 1\nvt 0 0\nvt 1 0\nvt 0 1\nvn 0 0 1\nusemtl red\n\
                   f 1/1/1 2/2/1 3/3/1\nusemtl green\nf 1/1/1 3/3/1 4/2/1\n";
const TWO_MTL: &str = "newmtl red\nKd 1 0 0\nnewmtl green\nKd 0 1 0\n";

/// The model files of a test, in a folder of their own beside nothing of the client's.
fn art(m: &Made) -> PathBuf {
    let art = m.out.join("art");
    std::fs::create_dir_all(&art).unwrap();
    std::fs::write(art.join("blade.fbx"), FBX).unwrap();
    std::fs::write(art.join("tall.obj"), OBJ).unwrap();
    std::fs::write(art.join("two.obj"), TWO).unwrap();
    std::fs::write(art.join("two.mtl"), TWO_MTL).unwrap();
    std::fs::write(art.join("broken.fbx"), b"no model at all").unwrap();
    art
}

/// The corners of an item mesh, in thousandths, in order.
fn corners(bytes: &[u8]) -> Vec<[i32; 3]> {
    let read = read(Reader::Item, bytes, false, 0).unwrap();
    let mut points: Vec<[i32; 3]> = read.model.meshes[0]
        .positions
        .chunks(3)
        .map(|p| [p[0], p[1], p[2]].map(|x| (x * 1000.0).round() as i32))
        .collect();
    points.sort_unstable();
    points
}

#[test]
fn a_model_file_is_one_step_of_the_document_that_undo_takes_back_and_redo_makes_again() {
    let m = made();
    let art = art(&m);
    let before = pair(&m.sah);
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert_eq!((v.vertices, v.triangles, v.frames), (3, 1, 1));
    apply(&m.state, v.doc_id, moved(1.0)).unwrap();
    let first = reshaped(&bow(), &moved(1.0));

    // The .fbx, in metres as the game holds them: 1 wide, 2 tall. It is the document's second step.
    let taken = replace_from(&m.state, v.doc_id, &art.join("blade.fbx")).unwrap();
    assert_eq!((taken.done, taken.steps.len()), (2, 2));
    assert!(
        taken.steps[1] == "Replaced from blade.fbx: 3 vertices, 1 triangle",
        "{:?}",
        taken.steps
    );
    assert_eq!((taken.vertices, taken.triangles, taken.frames), (3, 1, 0));
    assert!(taken.changed && !taken.stale);
    let said = taken.notes.join("\n");
    assert!(
        said.contains("not in the change list until you add it"),
        "{said}"
    );
    assert!(said.contains("FBX 7400 (text)"), "{said}");
    // What the mesh before had and a model file does not hold is said, not dropped unseen.
    assert!(
        said.contains("had 1 vertex frame that moved it") && said.contains("Undo gives it back"),
        "{said}"
    );
    let fbx_mesh = drawn(&m);
    assert_eq!(corners(&fbx_mesh), [[0, 0, 0], [0, 2000, 0], [1000, 0, 0]]);
    // Nothing went anywhere: the list is empty and the client's files are as they were.
    assert!(kept(&m.state, m.id).changes.is_empty());
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), bow());
    assert_eq!(pair(&m.sah), before);

    // A step made on the mesh taken, then both undone: the mesh before, byte for byte, with its own counts.
    apply(&m.state, v.doc_id, turned()).unwrap();
    let turned_fbx = reshaped(&fbx_mesh, &turned());
    assert_eq!(drawn(&m), turned_fbx);
    undo(&m.state, v.doc_id).unwrap();
    let back = undo(&m.state, v.doc_id).unwrap();
    assert!(
        back.notes[0].starts_with("Undone: Replaced from blade.fbx"),
        "{:?}",
        back.notes
    );
    assert_eq!((back.done, back.steps.len(), back.frames), (1, 3, 1));
    assert_eq!(drawn(&m), first);
    // Made again, both: the same bytes as before.
    let again = redo(&m.state, v.doc_id).unwrap();
    assert_eq!((again.done, again.frames), (2, 0));
    assert_eq!(drawn(&m), fbx_mesh);
    redo(&m.state, v.doc_id).unwrap();
    assert_eq!(drawn(&m), turned_fbx);
    // All of it undone: the file as it was.
    for _ in 0..3 {
        undo(&m.state, v.doc_id).unwrap();
    }
    assert!(!view(&m.state, v.doc_id).unwrap().changed);
    assert_eq!(drawn(&m), bow());
    assert_eq!(pair(&m.sah), before);
}

#[test]
fn a_mesh_taken_from_a_model_file_reaches_the_change_list_only_when_the_document_is_added() {
    let m = made();
    let art = art(&m);
    let before = pair(&m.sah);
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    // Another view of the same file is the same document: it shows the step the first one made.
    let row = open(&m.state, m.id, m.at, "row").unwrap();
    assert_eq!(row.doc_id, v.doc_id);
    replace_from(&m.state, v.doc_id, &art.join("tall.obj")).unwrap();
    let both = view(&m.state, row.doc_id).unwrap();
    assert_eq!((both.views, both.done), (2, 1));
    assert!(
        both.steps[0].starts_with("Replaced from tall.obj"),
        "{:?}",
        both.steps
    );
    let obj_mesh = drawn(&m);
    assert_eq!(corners(&obj_mesh), [[0, 0, 0], [0, 3000, 0], [1000, 0, 0]]);
    assert!(kept(&m.state, m.id).changes.is_empty());

    let seen = seen(&m.state, m.id);
    let staged = stage(&m.state, v.doc_id, &seen).unwrap().doc.unwrap();
    assert!(!staged.changed);
    let list = kept(&m.state, m.id);
    assert_eq!(list.changes.len(), 1);
    assert!(matches!(&list.changes[0].change, Change::Replace { entry, .. } if *entry == m.at));
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), obj_mesh);
    assert_eq!(pair(&m.sah), before, "staging writes no file of the client");

    // The list's own Undo takes the Replace back. The document keeps its step and shows it, and says that the list
    // holds another file than the one it last put there: as for any step, it is not put over that one unseen.
    changes::undo(&m.state, m.id, list.changes[0].id).unwrap();
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), bow());
    let after = view(&m.state, v.doc_id).unwrap();
    assert!(after.stale && after.changed && after.done == 1);
    assert_eq!(drawn(&m), obj_mesh);
    let seen_now = super::seen(&m.state, m.id);
    let refused = stage(&m.state, v.doc_id, &seen_now).unwrap_err();
    assert!(
        refused
            .message
            .contains("not the file these steps were made on"),
        "{}",
        refused.message
    );
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), bow());
}

#[test]
fn a_model_file_that_does_not_read_or_changes_nothing_adds_no_step() {
    let m = made();
    let art = art(&m);
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    preview(&m.state, v.doc_id, Some(turned())).unwrap();
    let was = view(&m.state, v.doc_id).unwrap();
    let shown = drawn(&m);

    // What is named .fbx and is none; a file that is not there.
    for source in ["broken.fbx", "missing.glb"] {
        let why = replace_from(&m.state, v.doc_id, &art.join(source)).unwrap_err();
        // Which file, of which mesh, and that nothing changed.
        assert!(
            why.message
                .starts_with(&format!("{source} was not taken as the mesh of {BOW}: "))
                && why.message.ends_with("The model is as it was."),
            "{}",
            why.message
        );
        let now = view(&m.state, v.doc_id).unwrap();
        assert_eq!(
            (now.revision, now.done, &now.steps),
            (was.revision, was.done, &was.steps)
        );
        assert_eq!(
            drawn(&m),
            shown,
            "{source}: the preview and the step stay as they were"
        );
    }
    // A model of two pictures: as one .3DO its UVs would be places in a packed picture this step does not take.
    let why = replace_from(&m.state, v.doc_id, &art.join("two.obj")).unwrap_err();
    assert!(
        why.message.contains("several pictures") && why.message.contains("in the row that draws"),
        "{}",
        why.message
    );
    let now = view(&m.state, v.doc_id).unwrap();
    assert_eq!((now.revision, now.done), (was.revision, was.done));
    assert_eq!(drawn(&m), shown);
    // A document that is not open.
    assert!(replace_from(&m.state, v.doc_id + 99, &art.join("blade.fbx")).is_err());

    // Made after an undo, the step takes the one undone before it away, and the preview, which was of the mesh
    // before. The same file once more gives the mesh the document has, and is no step.
    undo(&m.state, v.doc_id).unwrap();
    let first = replace_from(&m.state, v.doc_id, &art.join("blade.fbx")).unwrap();
    assert_eq!(
        (first.done, first.steps.len(), &first.preview),
        (1, 1, &None)
    );
    let twice = replace_from(&m.state, v.doc_id, &art.join("blade.fbx")).unwrap_err();
    assert!(
        twice.message.contains("as the document has it"),
        "{}",
        twice.message
    );
    assert_eq!(view(&m.state, v.doc_id).unwrap().done, 1);
    assert!(kept(&m.state, m.id).changes.is_empty());
}
