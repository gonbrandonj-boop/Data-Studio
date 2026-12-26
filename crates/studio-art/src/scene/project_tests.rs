//! A scene's project file, and layout 1 projects opened as scenes ([`super`]).
//!
//! The layout 1 files under `tests/fixtures/shmodel-v1` were written by the layout 1 writer before layout 2 existed
//! (their `README.md` says how); each `.out` is the game file the layout 1 document made of it. The meshes in them
//! are made up for the tests: no file there comes from a game client.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_base::crypto::sha256;

use super::super::history::History;
use super::super::join::look;
use super::super::place::Place;
use super::super::tests::{a_box, moved};
use super::*;
use crate::edit::Kind;

const V1: [(&str, &[u8], &[u8]); 4] = [
    (
        "item-edits",
        include_bytes!("../../tests/fixtures/shmodel-v1/item-edits.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v1/item-edits.out"),
    ),
    (
        "item-replaced-undone",
        include_bytes!("../../tests/fixtures/shmodel-v1/item-replaced-undone.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v1/item-replaced-undone.out"),
    ),
    (
        "character-weights",
        include_bytes!("../../tests/fixtures/shmodel-v1/character-weights.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v1/character-weights.out"),
    ),
    (
        "item-journal-torn",
        include_bytes!("../../tests/fixtures/shmodel-v1/item-journal-torn.shmodel"),
        include_bytes!("../../tests/fixtures/shmodel-v1/item-journal-torn.out"),
    ),
];

fn head() -> Head {
    Head {
        title: "Sword".into(),
        studio: "test".into(),
        at: 1_700_000_000_000,
        kept_of: None,
        named_from: None,
    }
}

/// A history with a file brought in, steps, an undo, checkpoints and one let go.
fn worked() -> History {
    let mut h = History::new();
    h.step(a_box([1.0; 3])).unwrap();
    let blob = h.keep_blob(V1[0].2.to_vec());
    let file = SceneOp::AddFile {
        kind: Kind::Item,
        name: "Square".into(),
        from: "square.3DO".into(),
        blob,
    };
    h.step(file).unwrap();
    h.checkpoint("Both in", 5).unwrap();
    h.step(moved(&[0, 1], [1.0, 2.0, 3.0])).unwrap();
    h.step(moved(&[1], [0.0, 0.0, 4.0])).unwrap();
    h.undo().unwrap();
    h.checkpoint("Moved", 6).unwrap();
    h.drop_checkpoint(0).unwrap();
    h.restore(1).unwrap();
    h
}

fn same(a: &History, b: &History) {
    assert_eq!(a.scene(), b.scene());
    assert_eq!(a.steps(), b.steps());
    assert_eq!(a.log(), b.log());
    let list = |h: &History| -> Vec<(u32, String, u64)> {
        h.checkpoints()
            .map(|(id, c)| (id, c.name.clone(), c.at))
            .collect()
    };
    assert_eq!(list(a), list(b));
}

#[test]
fn a_project_written_whole_reads_as_the_history_it_was() {
    let h = worked();
    let bytes = whole(&head(), &h).unwrap();
    assert_eq!(&bytes[..8], b"SHMODEL\0");
    assert_eq!(bytes[8..12], 3u32.to_le_bytes());
    let read = read(&bytes).unwrap();
    assert_eq!(
        (read.head.clone(), read.layout, read.good),
        (head(), 3, bytes.len())
    );
    assert!(read.unread.is_none());
    assert_eq!(read.log, h.log());
    same(&History::from_log(read.log, read.blobs).unwrap(), &h);
    // Written again it is the same bytes.
    assert_eq!(whole(&head(), &h).unwrap(), bytes);
}

#[test]
fn a_save_adds_the_records_made_since_the_last_one_and_the_file_is_the_same_as_written_whole() {
    let mut h = History::new();
    let mut file = start(&head()).unwrap();
    let mut saved = 0;
    let mut save = |h: &History, file: &mut Vec<u8>| {
        file.extend_from_slice(&added(h, saved).unwrap());
        saved = h.log().len();
    };
    h.step(a_box([1.0; 3])).unwrap();
    save(&h, &mut file);
    let first = file.len();
    h.step(moved(&[0], [1.0, 0.0, 0.0])).unwrap();
    h.checkpoint("Moved", 9).unwrap();
    save(&h, &mut file);
    h.undo().unwrap();
    save(&h, &mut file);
    save(&h, &mut file);
    assert_eq!(file, whole(&head(), &h).unwrap());
    // What an earlier save wrote is untouched by a later one.
    assert_eq!(read(&file[..first]).unwrap().log.len(), 1);
    same(
        &History::from_log(read(&file).unwrap().log, Blobs::new()).unwrap(),
        &h,
    );
}

#[test]
fn a_save_that_stopped_halfway_leaves_every_earlier_record_whole() {
    let h = worked();
    let bytes = whole(&head(), &h).unwrap();
    let first = start(&head()).unwrap().len();
    let mut last_log = 0;
    // Cut anywhere: what reads is the log up to the last whole record, and it is a history.
    for cut in (first..bytes.len()).step_by(7).chain([bytes.len() - 1]) {
        let read = read(&bytes[..cut]).unwrap();
        assert!(read.good <= cut);
        assert_eq!(read.log[..], h.log()[..read.log.len()], "cut at {cut}");
        assert_eq!(read.unread.is_some(), read.good < cut);
        if let Some(unread) = &read.unread {
            assert!(unread.cut && unread.at as usize == read.good);
            assert!(unread.words().contains("is cut off"));
        }
        assert!(read.log.len() >= last_log);
        last_log = read.log.len();
        History::from_log(read.log, read.blobs).unwrap();
        // Saving goes on from where the whole records end.
        let mut mended = bytes[..read.good].to_vec();
        mended.extend_from_slice(&added(&h, last_log).unwrap());
        assert_eq!(mended, bytes);
    }
    // Before its head is whole, it is no project yet.
    for cut in [0, 5, 11, first - 1] {
        let said = read(&bytes[..cut]).unwrap_err().to_string();
        assert!(
            said.starts_with("The source project does not read"),
            "{said}"
        );
    }
    // A byte changed after it was written: named as damage, and nothing from there on is read.
    let mut damaged = bytes.clone();
    let at = bytes.len() - 20;
    damaged[at] ^= 0x40;
    let read = read(&damaged).unwrap();
    let unread = read.unread.unwrap();
    assert!(!unread.cut && unread.words().contains("does not match its checksum"));
    assert!(read.log.len() < h.log().len());
}

#[test]
fn what_is_no_project_or_of_a_later_layout_is_refused_in_words() {
    let refused = |bytes: &[u8]| read(bytes).unwrap_err().to_string();
    assert!(refused(b"").ends_with("the file is no source project of the studio"));
    assert!(refused(b"SHMODEL\0").ends_with("it ends before its layout is named"));
    assert!(refused(b"PK\x03\x04 a zip").ends_with("no source project of the studio"));
    let mut later = whole(&head(), &worked()).unwrap();
    for newer in [4u32, 5, u32::MAX] {
        later[8..12].copy_from_slice(&newer.to_le_bytes());
        assert_eq!(
            refused(&later),
            format!(
                "The source project does not read: it is in layout {newer}, written by a later studio; this one \
                 reads up to layout 3. Nothing of it was changed"
            )
        );
    }
    later[8..12].copy_from_slice(&0u32.to_le_bytes());
    assert!(refused(&later).ends_with("layout 0 was never written by a studio"));
}

/// The four ways a project stops reading are told apart, each opens up to the stop, and none is taken for
/// another. (The fourth, a step that reads and can no longer be made, is the history's: `history_tests.rs`.)
#[test]
fn a_whole_record_that_does_not_read_ends_the_reading_there_and_says_which_kind_of_wrong_it_is() {
    let h = worked();
    let good = whole(&head(), &h).unwrap();
    let after = |tail: &[u8]| {
        let mut bytes = good.clone();
        bytes.extend_from_slice(tail);
        // A good record after the bad one: it must not be read either.
        bytes.extend_from_slice(&record(b'D', &[&1u32.to_le_bytes()]));
        bytes
    };
    let stopped = |bytes: &[u8]| {
        let read = read(bytes).unwrap();
        // Everything before the stop is there, entry for entry; the stop is where the good records end.
        assert_eq!(read.log, h.log());
        assert_eq!(read.good, good.len());
        let unread = read.unread.unwrap();
        assert_eq!(unread.at as usize, good.len());
        assert_eq!(unread.bytes as usize, bytes.len() - good.len());
        assert_eq!(unread.record, h.log().len() + 2);
        History::from_log(read.log, read.blobs).unwrap();
        unread
    };
    // A record of a kind this studio does not know.
    let odd = stopped(&after(&record(b'Z', &[b"what"])));
    assert_eq!(
        odd.why,
        Some(Wrong::Unknown("a record of the kind \"Z\"".into()))
    );
    assert!(
        !odd.cut
            && odd
                .words()
                .contains("which this studio does not know: a later studio wrote it")
    );
    // A step of a kind this studio does not know, at each depth a step names its kind.
    for (text, name) in [
        (r#"{"kind":"dance"}"#, "dance"),
        (r#"{"kind":"op","op":{"op":"sculpt","object":0}}"#, "sculpt"),
        (
            r#"{"kind":"op","op":{"op":"mesh","object":0,"step":{"step":"remesh"}}}"#,
            "remesh",
        ),
        (
            r#"{"kind":"op","op":{"op":"mesh","object":0,"step":{"step":"edit","op":{"op":"crease","edges":[]}}}}"#,
            "crease",
        ),
    ] {
        let unread = stopped(&after(&record(
            b'O',
            &[&0u32.to_le_bytes(), text.as_bytes()],
        )));
        assert_eq!(
            unread.why,
            Some(Wrong::Unknown(format!("a step of the kind \"{name}\""))),
            "{text}"
        );
    }
    // A step that is whole and is no step: text that does not read, a number where none fits, a field missing.
    for text in [
        "{not json",
        r#"{"kind":"op","op":{"op":"hide","objects":[4294967296],"hidden":true}}"#,
        r#"{"kind":"op","op":{"op":"hide","objects":[-1],"hidden":true}}"#,
        r#"{"kind":"op","op":{"op":"hide","hidden":true}}"#,
        r#"{"kind":"op","op":{"op":"pivot","object":0,"pivot":[1e999,0,0]}}"#,
    ] {
        let unread = stopped(&after(&record(
            b'O',
            &[&0u32.to_le_bytes(), text.as_bytes()],
        )));
        assert!(
            matches!(&unread.why, Some(Wrong::Content(said)) if said.starts_with("a step: ")),
            "{text}: {:?}",
            unread.why
        );
        assert!(unread.words().contains("is whole and does not read"));
    }
    // A record too short for the number it begins with.
    let short = stopped(&after(&record(b'D', &[b"ab"])));
    assert_eq!(
        short.why,
        Some(Wrong::Content("it ends before its number".into()))
    );
    // The numbering record is layout 3's: a layout 2 file has none, and one in it is not guessed at.
    let floor = record(
        b'F',
        &[br#"{"objects":9,"meshes":9,"collections":0,"refs":0}"#],
    );
    let mut as_2 = after(&floor);
    as_2[8..12].copy_from_slice(&2u32.to_le_bytes());
    let read_2 = read(&as_2).unwrap();
    assert_eq!(
        read_2.unread.unwrap().why,
        Some(Wrong::Unknown("a record of the kind \"F\"".into()))
    );
    let as_3 = read(&after(&floor)).unwrap();
    assert!(as_3.unread.is_none());
    assert_eq!(as_3.log.len(), h.log().len() + 2);
    // An end cut off and a record that does not match its sum are neither of these.
    let cut = read(&good[..good.len() - 3]).unwrap().unread.unwrap();
    assert!(cut.cut && cut.why.is_none());
    let mut damaged = good.clone();
    let at = good.len() - 20;
    damaged[at] ^= 0x40;
    let sum = read(&damaged).unwrap().unread.unwrap();
    assert!(!sum.cut && sum.why.is_none());
}

#[test]
fn a_layout_1_project_opens_as_a_scene_of_one_object_that_makes_the_same_game_file() {
    for (name, file, out) in V1 {
        let before = sha256(file);
        let old = crate::edit::project::read(file).unwrap().project;
        let read = read(file).unwrap();
        assert_eq!(read.layout, 1, "{name}");
        assert_eq!(read.head.title, old.head.title);
        assert_eq!(read.unread.is_some(), name == "item-journal-torn");
        let mut h = History::from_log(read.log, read.blobs).unwrap();
        // One object, where its mesh was made, marked for export, with no picture: layout 1 named none.
        let scene = h.scene().clone();
        assert_eq!(scene.tree(), [(0, 0)], "{name}");
        let object = &scene.objects[&0];
        assert_eq!(object.place, Place::START);
        assert!(object.exported && !object.hidden && !object.locked);
        assert_eq!((object.picture, scene.refs.len()), (None, 0));
        assert_eq!(scene.meshes[&0].kind, old.head.kind);
        // The game file is the one layout 1 made, byte for byte, and the export is that file.
        assert_eq!(&**scene.meshes[&0].bytes, out, "{name}");
        let exported = look(&scene).unwrap();
        assert!(exported.seen.own && exported.seen.stops.is_empty());
        assert_eq!(&**exported.bytes.unwrap(), out, "{name}");
        // Its history: the first file, then every step it had, as many in effect as it had.
        assert_eq!(h.steps().0.len(), old.steps.len() + 1);
        assert_eq!(h.steps().1, old.done + 1);
        // Undone back to the first file, the mesh is the file the project began on; made again, the same end.
        h.go(1).unwrap();
        assert_eq!(&**h.scene().meshes[&0].bytes, &old.base, "{name}");
        h.go(old.done + 1).unwrap();
        assert_eq!(&**h.scene().meshes[&0].bytes, out);
        // Every step the old project kept can be made, the undone ones too.
        while h.redo().unwrap() {}
        assert_eq!(h.steps().1, old.steps.len() + 1);
        h.go(old.done + 1).unwrap();
        // Saved, it is a new file in layout 3 that opens to the same; the old file's bytes were never touched.
        let saved = whole(&read.head, &h).unwrap();
        let reopened = super::read(&saved).unwrap();
        assert_eq!(reopened.layout, 3);
        assert!(reopened.unread.is_none());
        let again = History::from_log(reopened.log, reopened.blobs).unwrap();
        assert_eq!(again.scene(), h.scene(), "{name}");
        assert_eq!(&**again.scene().meshes[&0].bytes, out);
        assert_eq!(again.steps().0.len(), old.steps.len() + 1);
        assert_eq!(sha256(file), before);
    }
}

#[test]
fn a_migrated_project_takes_the_scenes_steps_and_keeps_what_it_had() {
    let (_, file, out) = V1[0];
    let read = read(file).unwrap();
    let mut h = History::from_log(read.log, read.blobs).unwrap();
    let old_steps = h.steps().0.len();
    h.step(a_box([1.0; 3])).unwrap();
    h.step(moved(&[1], [9.0, 0.0, 0.0])).unwrap();
    h.step(SceneOp::Export {
        objects: vec![1],
        exported: false,
    })
    .unwrap();
    h.checkpoint("With a box", 3).unwrap();
    // The old mesh is still exported as it was.
    assert_eq!(&**look(h.scene()).unwrap().bytes.unwrap(), out);
    let saved = whole(&read.head, &h).unwrap();
    let reopened = super::read(&saved).unwrap();
    let again = History::from_log(reopened.log, reopened.blobs).unwrap();
    same(&again, &h);
    assert_eq!(again.steps().0.len(), old_steps + 3);
}

#[test]
fn a_damaged_or_cut_layout_1_project_is_refused_or_read_as_far_as_it_is_whole_and_never_guessed() {
    for (name, file, _) in V1 {
        // Cut anywhere: refused in words, or read up to its last whole record as a history that can be made.
        for cut in (0..file.len()).step_by(11) {
            match read(&file[..cut]) {
                Err(e) => assert!(
                    e.to_string()
                        .starts_with("The source project does not read"),
                    "{name} {cut}"
                ),
                Ok(read) => {
                    History::from_log(read.log, read.blobs).unwrap();
                }
            }
        }
        // A byte changed anywhere: refused, or what follows the damage is left out and said. Nothing panics, and
        // a step that no longer makes sense is refused when it is made.
        for at in (0..file.len()).step_by(13) {
            let mut damaged = file.to_vec();
            damaged[at] ^= 0x55;
            let Ok(read) = read(&damaged) else { continue };
            if at >= 12 && read.unread.is_none() && name != "item-journal-torn" {
                panic!("{name}: a changed byte at {at} went unnoticed");
            }
            let _ = History::from_log(read.log, read.blobs);
        }
    }
}
