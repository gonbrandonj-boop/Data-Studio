//! The clip document on a client made here: steps, undo, every viewer of the clip, the change list, a new file.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use studio_formats::model::anim::{RotationKey, Track, TranslationKey};
use studio_formats::model::math::IDENTITY;

use super::super::changes::Change;
use super::super::changes_tests::{kept, seen};
use super::super::convert::tests::client;
use super::super::route::tests::{entry, state};
use super::*;
use crate::commands::legacy_open::open as open_client;
use crate::commands::legacy_stage::{open_clip, reshow_clip};
use crate::legacy::kept_names::LeftHow;

const WALK: &str = r"Character\Human\walk.ANI";

fn about_y(degrees: f32) -> [f32; 4] {
    let half = degrees.to_radians() / 2.0;
    [0.0, half.sin(), 0.0, half.cos()]
}

/// Two bones over 20 frames, a key on every fifth, as a clip without a signature.
fn walk() -> Vec<u8> {
    let track = |joint: usize| Track {
        joint,
        parent: joint.checked_sub(1),
        bind: IDENTITY,
        local_bind: IDENTITY,
        rotations: (0..=4)
            .map(|k| RotationKey {
                frame: k * 5,
                rotation: about_y((k * k) as f32 * (joint + 1) as f32 * 4.0),
            })
            .collect(),
        translations: (0..=4)
            .map(|k| TranslationKey {
                frame: k * 5,
                value: [k as f32, (k * k) as f32, 0.0],
            })
            .collect(),
    };
    let clip = Animation {
        fps: 30.0,
        duration_seconds: 20.0 / 30.0,
        first_frame: 0,
        last_frame: 20,
        key_offset: 2,
        tracks: vec![track(0), track(1)],
    };
    ani_write::write(&clip).unwrap()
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
        &[(WALK, walk()), (r"Character\note.txt", b"no clip".to_vec())],
    );
    let id = open_client(&state, &sah).unwrap().id;
    let at = entry(&state, id, WALK);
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

const TRIM: ClipOp = ClipOp::Trim { first: 5, last: 15 };

fn key(frame: u32) -> ClipOp {
    ClipOp::Key {
        bone: 1,
        frame,
        turned: [0.0, 25.0, 0.0],
        moved: [0.0, 0.5, 0.0],
    }
}

fn shown_now(m: &Made) -> Option<Animation> {
    let archive = m.state.archive(m.id).unwrap();
    shown(&m.state, &archive, m.id, m.at)
}

fn view_of(m: &Made, doc: u64) -> ClipDocView {
    look(&m.state, doc).unwrap();
    answer(&m.state, doc).unwrap()
}

#[test]
fn a_file_that_is_no_clip_opens_no_document() {
    let m = made();
    let note = entry(&m.state, m.id, r"Character\note.txt");
    let refused = open(&m.state, m.id, note, "tab").unwrap_err();
    assert!(
        refused.message.contains("Nothing was opened"),
        "{}",
        refused.message
    );
    assert!(m.state.clip_docs().is_empty());
    assert!(open(&m.state, m.id, m.at, "").is_err());
}

#[test]
fn views_of_one_clip_share_one_document_and_it_goes_with_the_last() {
    let m = made();
    let a = open(&m.state, m.id, m.at, "tab").unwrap();
    let b = open(&m.state, m.id, m.at, "other").unwrap();
    assert_eq!(a.doc_id, b.doc_id);
    assert_eq!(b.holders, ["other", "tab"]);
    assert_eq!(
        (
            b.last_frame,
            b.bones,
            b.rotation_keys,
            b.position_keys,
            b.signed
        ),
        (20, 2, 10, 10, false)
    );
    step(&m.state, a.doc_id, &TRIM).unwrap();
    assert_eq!(release(&m.state, "tab").len(), 1);
    assert_eq!(view_of(&m, a.doc_id).done, 1);
    assert!(release(&m.state, "other").is_empty());
    assert!(m.state.clip_docs().is_empty());
}

#[test]
fn steps_undo_and_redo_and_every_viewer_plays_the_clip_as_it_is() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert!(!v.changed && shown_now(&m).is_none());
    // A view of the clip that was open before the steps.
    let viewer = open_clip(&m.state, m.id, m.at).unwrap();
    assert_eq!(viewer.animation.as_ref().unwrap().last_frame, 20);

    let one = step(&m.state, v.doc_id, &TRIM).unwrap();
    assert_eq!((one.done, one.last_frame, one.changed), (1, 10, true));
    assert_eq!(one.steps, ["Trimmed to frames 5 to 15: 11 frames, 0.33 s"]);
    assert_eq!(shown_now(&m).unwrap().last_frame, 10);
    // Views opened now play it, and the one open before does once it asks again.
    assert_eq!(
        open_clip(&m.state, m.id, m.at)
            .unwrap()
            .animation
            .unwrap()
            .last_frame,
        10
    );
    assert_eq!(
        reshow_clip(&m.state, viewer.model_id)
            .unwrap()
            .animation
            .unwrap()
            .last_frame,
        10
    );

    let two = step(&m.state, v.doc_id, &key(2)).unwrap();
    assert_eq!((two.done, two.steps.len()), (2, 2));
    assert!(two.notes[0].starts_with("Its frame"), "{:?}", two.notes);
    let with_key = shown_now(&m).unwrap();

    // A refused step changes nothing.
    let before = view_of(&m, v.doc_id);
    let refused = step(&m.state, v.doc_id, &key(99)).unwrap_err();
    assert!(
        refused.message.contains("Nothing was changed")
            || refused.message.contains("nothing was changed")
    );
    assert_eq!(view_of(&m, v.doc_id), before);

    let back = undo(&m.state, v.doc_id).unwrap();
    assert_eq!((back.done, back.steps.len(), back.last_frame), (1, 2, 10));
    assert_ne!(shown_now(&m).unwrap(), with_key);
    let none = undo(&m.state, v.doc_id).unwrap();
    assert!(!none.changed && shown_now(&m).is_none());
    assert_eq!(
        reshow_clip(&m.state, viewer.model_id)
            .unwrap()
            .animation
            .unwrap()
            .last_frame,
        20
    );
    assert!(undo(&m.state, v.doc_id).is_err());
    redo(&m.state, v.doc_id).unwrap();
    let again = redo(&m.state, v.doc_id).unwrap();
    assert_eq!(again.done, 2);
    assert_eq!(
        shown_now(&m).unwrap(),
        with_key,
        "a step made again is the same step"
    );
    assert!(redo(&m.state, v.doc_id).is_err());

    // A new step after an undo drops the undone ones.
    undo(&m.state, v.doc_id).unwrap();
    let other = step(&m.state, v.doc_id, &ClipOp::Retime { last: 20 }).unwrap();
    assert_eq!(
        (other.done, other.steps.len(), other.last_frame),
        (2, 2, 20)
    );
}

#[test]
fn its_steps_go_into_the_change_list_as_one_replace_and_only_onto_the_file_they_were_made_on() {
    let m = made();
    let before = (
        std::fs::read(&m.sah).unwrap(),
        std::fs::read(m.sah.with_extension("saf")).unwrap(),
    );
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    assert!(
        stage(&m.state, v.doc_id, &seen)
            .unwrap_err()
            .message
            .contains("nothing was added")
    );
    assert!(kept(&m.state, m.id).changes.is_empty());

    step(&m.state, v.doc_id, &TRIM).unwrap();
    let asked = shown_now(&m).unwrap();
    assert!(stage(&m.state, v.doc_id, "00").is_err());
    assert!(kept(&m.state, m.id).changes.is_empty());
    let staged = stage(&m.state, v.doc_id, &seen).unwrap().doc.unwrap();
    assert!(!staged.changed && !staged.stale);
    assert!(
        staged.notes[0].contains("its one step"),
        "{:?}",
        staged.notes
    );
    let list = kept(&m.state, m.id);
    assert_eq!(list.changes.len(), 1);
    assert!(matches!(&list.changes[0].change, Change::Replace { entry, .. } if *entry == m.at));
    // What the game's reader reads from the list is the clip the document showed.
    let in_list = ani::read(&bytes_now(&m.state, m.id, m.at).unwrap()).unwrap();
    assert_eq!(in_list.last_frame, 10);
    assert_eq!(in_list.tracks[1].rotations, asked.tracks[1].rotations);
    assert_eq!(in_list.tracks[1].translations, asked.tracks[1].translations);
    assert!(
        shown_now(&m).is_none(),
        "what is in the list is read from the list"
    );
    assert_eq!(
        open_clip(&m.state, m.id, m.at)
            .unwrap()
            .animation
            .unwrap()
            .last_frame,
        10
    );
    assert_eq!(
        (
            std::fs::read(&m.sah).unwrap(),
            std::fs::read(m.sah.with_extension("saf")).unwrap()
        ),
        before,
        "the client's own files are as they were"
    );
    assert!(
        stage(&m.state, v.doc_id, &seen)
            .unwrap_err()
            .message
            .contains("nothing was added")
    );

    // A second step goes in over the first: still one Replace. Undone to no step, the first file goes back.
    step(&m.state, v.doc_id, &key(2)).unwrap();
    stage(&m.state, v.doc_id, &seen).unwrap();
    assert_eq!(kept(&m.state, m.id).changes.len(), 1);
    undo(&m.state, v.doc_id).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    assert!(view_of(&m, v.doc_id).changed);
    stage(&m.state, v.doc_id, &seen).unwrap();
    assert_eq!(
        bytes_now(&m.state, m.id, m.at).unwrap(),
        walk(),
        "byte for byte"
    );

    // Another file put there by someone else: the steps were not made on it.
    redo(&m.state, v.doc_id).unwrap();
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let other = {
        let mut clip = ani::read(&walk()).unwrap();
        clip.tracks.truncate(1);
        ani_write::write(&clip).unwrap()
    };
    {
        let _held = changes::hold(&work).unwrap();
        super::super::own_format::replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    }
    let stale = view_of(&m, v.doc_id);
    assert!(stale.stale && stale.changed);
    let refused = stage(&m.state, v.doc_id, &seen).unwrap_err();
    assert!(
        refused.message.contains("Nothing was added"),
        "{}",
        refused.message
    );
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), other);
    let refused = step(&m.state, v.doc_id, &key(2));
    assert!(
        refused.is_ok(),
        "a step is still made on the document: it says it cannot go into the list"
    );
    // Steps that were in the list, and the list holds another file now: closing would lose them, and it is said.
    let first = {
        let _held = changes::hold(&work).unwrap();
        super::super::own_format::replace_in_list(&work, &archive, m.id, m.at, &walk()).unwrap();
        start_over(&m.state, v.doc_id).unwrap()
    };
    assert!(!first.stale && !first.changed);
    step(&m.state, v.doc_id, &TRIM).unwrap();
    let listed = stage(&m.state, v.doc_id, &seen).unwrap().doc.unwrap();
    assert!(!listed.stale && !listed.changed);
    {
        let _held = changes::hold(&work).unwrap();
        super::super::own_format::replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    }
    // Nobody shows the clip: the client's documents look when its list changes, and the one that moved is answered.
    let told = looked(&m.state, m.id);
    assert_eq!(told.len(), 1);
    assert!(told[0].stale && told[0].changed);
    assert!(looked(&m.state, m.id).is_empty(), "nothing moved since");
    let lost = view_of(&m, v.doc_id);
    assert!(
        lost.stale && lost.changed,
        "steps the list no longer holds are steps closing would lose"
    );
    // Start over reads the file as the list has it now.
    let anew = start_over(&m.state, v.doc_id).unwrap();
    assert_eq!(
        (
            anew.done,
            anew.steps.len(),
            anew.bones,
            anew.stale,
            anew.changed
        ),
        (0, 0, 1, false, false)
    );
}

/// The files of kept clip steps in the profile's folder.
fn kept_files(m: &Made) -> Vec<PathBuf> {
    let folder =
        crate::table_journal::Journals::dir(m.state.profile.as_deref().unwrap()).join("clips");
    let Ok(files) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    out.sort();
    out
}

/// Two steps, the second undone; what the document's file holds is left as a studio that stopped leaves it (under
/// another name, held by nobody), and the document is closed.
fn stopped(m: &Made) -> PathBuf {
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert!(
        v.kept.is_empty() && kept_files(m).is_empty(),
        "no step, no file"
    );
    step(&m.state, v.doc_id, &TRIM).unwrap();
    step(&m.state, v.doc_id, &key(2)).unwrap();
    let after = undo(&m.state, v.doc_id).unwrap();
    assert_eq!(after.unkept, None);
    let [own] = &kept_files(m)[..] else {
        panic!("one file")
    };
    let name = own.file_name().unwrap().to_string_lossy().into_owned();
    let left = own.with_file_name(format!("{}-1-1-0.shsteps", name.split('-').next().unwrap()));
    std::fs::copy(own, &left).unwrap();
    release(&m.state, "tab");
    assert_eq!(
        kept_files(m),
        std::slice::from_ref(&left),
        "a document that closes takes its own file with it"
    );
    left
}

#[test]
fn steps_a_studio_that_stopped_left_are_offered_and_brought_back_by_making_them_again() {
    let m = made();
    assert_eq!(keep::waiting(&m.state, m.id, m.at).unwrap(), 0);
    let left = stopped(&m);
    // The clip's tab asks before any document is open, and opens one to make the offer.
    assert_eq!(keep::waiting(&m.state, m.id, m.at).unwrap(), 1);
    assert!(keep::waiting(&m.state, m.id, 9999).is_err());
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert_eq!(
        (offer.steps, offer.done, offer.fits, offer.torn),
        (2, 1, true, false)
    );
    assert!(
        v.steps.is_empty() && !v.changed,
        "nothing is brought back unasked"
    );
    // A name it was not told of is not read.
    assert!(keep::bring_back(&m.state, v.doc_id, "x-1-1-0.shsteps").is_err());
    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps.len(), back.done, back.last_frame), (2, 1, 10));
    assert!(back.changed && back.kept.is_empty());
    assert!(
        back.notes[0].contains("2 steps of the kept steps were brought back, 1 in effect"),
        "{:?}",
        back.notes
    );
    assert!(
        !left.exists(),
        "the document keeps them in its own file now"
    );
    assert_eq!(kept_files(&m).len(), 1);
    // The step undone before the stop is made again as it was.
    let again = redo(&m.state, v.doc_id).unwrap();
    assert_eq!((again.done, again.steps), (2, back.steps));
    // A document with steps of its own takes none.
    let left = {
        let own = &kept_files(&m)[0];
        let name = own.file_name().unwrap().to_string_lossy().into_owned();
        let left = own.with_file_name(format!("{}-2-2-0.shsteps", name.split('-').next().unwrap()));
        std::fs::copy(own, &left).unwrap();
        left
    };
    release(&m.state, "tab");
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    step(&m.state, v.doc_id, &TRIM).unwrap();
    let refused = keep::bring_back(&m.state, v.doc_id, &v.kept[0].file).unwrap_err();
    assert!(
        refused.message.contains("steps of its own"),
        "{}",
        refused.message
    );
    assert!(left.exists());
    // Discarded when asked, and only then.
    let gone = keep::discard(&m.state, v.doc_id, &v.kept[0].file).unwrap();
    assert!(gone.kept.is_empty() && !left.exists());
    assert_eq!(gone.steps.len(), 1, "its own step stays");
}

#[test]
fn kept_steps_of_another_file_than_the_list_holds_are_said_and_not_brought_back() {
    let m = made();
    let left = stopped(&m);
    // The change list holds another file for the clip by the time the studio is back.
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let other = {
        let mut clip = ani::read(&walk()).unwrap();
        clip.tracks.truncate(1);
        ani_write::write(&clip).unwrap()
    };
    {
        let _held = changes::hold(&work).unwrap();
        super::super::own_format::replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    }
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer")
    };
    assert!(!offer.fits);
    assert!(offer.why.as_deref().unwrap().contains("another file"));
    let refused = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap_err();
    assert!(
        refused.message.contains("nothing was brought back"),
        "{}",
        refused.message
    );
    assert!(left.exists() && view_of(&m, v.doc_id).steps.is_empty());
}

#[test]
fn a_document_with_no_step_follows_the_change_list() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    step(&m.state, v.doc_id, &TRIM).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let other = {
        let mut clip = ani::read(&walk()).unwrap();
        clip.tracks.truncate(1);
        ani_write::write(&clip).unwrap()
    };
    {
        let _held = changes::hold(&work).unwrap();
        super::super::own_format::replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    }
    let now = view_of(&m, v.doc_id);
    assert_eq!(
        (now.bones, now.steps.len(), now.stale, now.changed),
        (1, 0, false, false)
    );
    assert!(
        now.notes[0].contains("the steps undone before"),
        "{:?}",
        now.notes
    );
}

#[test]
fn save_as_writes_a_new_file_only_and_a_clip_with_no_step_is_its_file() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let same = m.out.join("same.ANI");
    let notes = save_as(&m.state, v.doc_id, &same).unwrap();
    assert!(notes[0].contains("no step made"), "{notes:?}");
    assert_eq!(std::fs::read(&same).unwrap(), walk(), "byte for byte");

    step(&m.state, v.doc_id, &TRIM).unwrap();
    let target = m.out.join("short.ANI");
    let notes = save_as(&m.state, v.doc_id, &target).unwrap();
    assert!(notes[0].contains("its one step"), "{notes:?}");
    let written = std::fs::read(&target).unwrap();
    assert_eq!(ani::read(&written).unwrap().last_frame, 10);
    let refused = save_as(&m.state, v.doc_id, &target).unwrap_err();
    assert!(
        refused.message.contains("is there already"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read(&target).unwrap(), written);
    assert!(kept(&m.state, m.id).changes.is_empty());
    assert!(view_of(&m, v.doc_id).changed);
    // The client's open documents are told of when it is closed.
    assert!(
        (m.state.open_documents(m.id, None).iter())
            .any(|d| d.contains("clip steps not in the change list")),
        "{:?}",
        m.state.open_documents(m.id, None)
    );
}

#[test]
fn kept_steps_brought_back_in_part_stay_on_disk_and_a_closing_studio_removes_what_nothing_needs() {
    use crate::legacy::step_keep::{Keeper, Whole};
    let m = made();
    let first = stopped(&m);
    let name = first.file_name().unwrap().to_string_lossy().into_owned();
    let (dir, key_of) = (
        first.parent().unwrap().to_path_buf(),
        name.split('-').next().unwrap().to_owned(),
    );
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let base = m.state.clip_docs().get(&v.doc_id).unwrap().base;
    keep::discard(&m.state, v.doc_id, &name).unwrap();
    release(&m.state, "tab");
    // A file a stopped studio left whose second step this studio does not read.
    let part = dir.join(format!("{key_of}-3-3-0.shsteps"));
    {
        let mut k = Keeper::at(dir.clone(), &key_of, "clip");
        let trim = serde_json::to_vec(&TRIM).unwrap();
        k.step(&trim, &base, || Whole {
            steps: vec![trim.clone()],
            done: 1,
        });
        k.step(b"no step", &base, || unreachable!("the file is there"));
        let third = serde_json::to_vec(&key(2)).unwrap();
        k.step(&third, &base, || unreachable!("the file is there"));
        let [own] = &kept_files(&m)[..] else {
            panic!("one file")
        };
        std::fs::copy(own, &part).unwrap();
    }
    assert_eq!(kept_files(&m), std::slice::from_ref(&part));
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert_eq!((offer.steps, offer.done, offer.fits), (3, 3, true));
    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps.len(), back.done), (1, 1));
    assert!(
        (back.notes.iter()).any(|n| n.contains("step 2 was refused")),
        "{:?}",
        back.notes
    );
    assert!(
        (back.notes.iter()).any(|n| n.contains("set aside as")),
        "{:?}",
        back.notes
    );
    // The steps that were not taken are in no other place: the file is set aside as it is, and still listed.
    let [aside] = &back.kept[..] else {
        panic!("one file set aside: {:?}", back.kept)
    };
    assert_eq!((aside.how, aside.steps), (LeftHow::Aside, 3));
    assert!(!part.exists() && dir.join(&aside.file).exists());
    // Discarded when asked, and only then.
    let gone = keep::discard(&m.state, v.doc_id, &aside.file).unwrap();
    assert!(gone.kept.is_empty() && !dir.join(&aside.file).exists());
    // The studio closes. A step that is not in the change list stays on disk, named as kept on purpose.
    assert_eq!(kept_files(&m).len(), 1);
    crate::legacy::docs_close::close(&m.state);
    let [kept] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    assert!(
        kept.to_string_lossy().ends_with(".kept.shsteps"),
        "{kept:?}"
    );
    assert!(m.state.clip_docs().contains_key(&v.doc_id));
    release(&m.state, "tab");
    assert_eq!(
        kept_files(&m).len(),
        1,
        "a file kept on purpose does not go with its document"
    );
    // The next studio offers it as steps the studio was closed with; brought back whole, the file goes.
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert_eq!(v.kept[0].how, LeftHow::Closed);
    let back = keep::bring_back(&m.state, v.doc_id, &v.kept[0].file).unwrap();
    assert!(back.kept.is_empty() && kept_files(&m).len() == 1);
    // With nothing the list lacks, the document goes and its file with it: nothing is offered that nobody lost.
    undo(&m.state, v.doc_id).unwrap();
    crate::legacy::docs_close::close(&m.state);
    assert!(kept_files(&m).is_empty() && m.state.clip_docs().is_empty());
    release(&m.state, "tab");
    assert_eq!(keep::waiting(&m.state, m.id, m.at).unwrap(), 0);
}

#[test]
fn a_kept_file_damaged_in_its_middle_is_brought_back_as_far_as_it_is_whole_and_set_aside_as_it_is()
{
    let m = made();
    // head, the trim, 1 in effect, the key, 1 in effect: the key's record goes bad.
    let left = stopped(&m);
    let mut bytes = std::fs::read(&left).unwrap();
    crate::legacy::step_keep::damage(&mut bytes, 4);
    std::fs::write(&left, &bytes).unwrap();

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert_eq!(
        (offer.steps, offer.done, offer.fits, offer.how),
        (1, 1, true, LeftHow::Stopped)
    );
    let said = offer.damage.as_deref().unwrap();
    assert!(
        said.contains("Record 4") && said.contains("does not match its checksum"),
        "{said}"
    );
    assert!(shown_now(&m).is_none(), "nothing is brought back unasked");

    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps.len(), back.done), (1, 1));
    for part in [
        "1 step of the kept steps was brought back",
        "does not match its checksum",
        "Only the steps before that record were brought back",
        "set aside as",
    ] {
        assert!(
            back.notes.iter().any(|n| n.contains(part)),
            "{part}: {:?}",
            back.notes
        );
    }
    // The damaged file is as it was, byte for byte, under a name that says it was set aside; the document keeps
    // what was brought back in a file of its own.
    let files = kept_files(&m);
    assert_eq!(files.len(), 2);
    let aside = (files.iter())
        .find(|f| f.to_string_lossy().ends_with(".aside.shsteps"))
        .unwrap()
        .clone();
    assert_eq!(std::fs::read(&aside).unwrap(), bytes);
    let [still] = &back.kept[..] else {
        panic!("still listed: {:?}", back.kept)
    };
    assert_eq!(still.how, LeftHow::Aside);
    assert!(still.damage.is_some());

    // The studio stops during the recovery, after the document wrote its own file: that file is left as well.
    let own = files.iter().find(|f| **f != aside).unwrap();
    let key_of = (own.file_name().unwrap().to_string_lossy())
        .split('-')
        .next()
        .unwrap()
        .to_owned();
    let crashed = own.with_file_name(format!("{key_of}-2-2-0.shsteps"));
    std::fs::copy(own, &crashed).unwrap();
    release(&m.state, "tab");
    // The next studio offers both and takes nothing: the recovered step from the whole file, which then goes; the
    // damaged one stays as it is until it is discarded.
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let hows: Vec<(LeftHow, usize, bool)> = (v.kept.iter())
        .map(|k| (k.how, k.steps, k.damage.is_some()))
        .collect();
    assert_eq!(
        hows,
        [(LeftHow::Aside, 1, true), (LeftHow::Stopped, 1, false)]
    );
    let back = keep::bring_back(&m.state, v.doc_id, &v.kept[1].file).unwrap();
    assert_eq!((back.steps.len(), back.kept.len()), (1, 1));
    assert!(!crashed.exists());
    assert_eq!(std::fs::read(&aside).unwrap(), bytes);
    let gone = keep::discard(&m.state, v.doc_id, &back.kept[0].file).unwrap();
    assert!(gone.kept.is_empty() && !aside.exists());
}

#[test]
fn a_kept_close_a_crash_and_a_discard_are_told_apart_and_a_discard_removes_no_file_of_another() {
    use crate::legacy::docs_close;
    let m = made();
    // What others left: a stopped studio's steps of this clip, and a file of another clip altogether.
    let left = stopped(&m);
    let other = left.with_file_name("ffffffffffffffff-1-1-0.shsteps");
    std::fs::copy(&left, &other).unwrap();

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    step(&m.state, v.doc_id, &TRIM).unwrap();
    // What the window asks about before it closes.
    let [asked] = &docs_close::unsaved(&m.state)[..] else {
        panic!("one document with steps")
    };
    assert_eq!((asked.what, asked.steps), ("clip", 1));
    assert!(asked.title.ends_with("walk.ANI"), "{}", asked.title);
    // Cancelled: nothing was called, so nothing changed.
    assert_eq!(kept_files(&m).len(), 3);

    // Discarded: this document's own file goes, and no other.
    assert_eq!(docs_close::discard_unsaved(&m.state), Vec::<String>::new());
    assert_eq!(kept_files(&m), [left.clone(), other.clone()]);
    let now = view_of(&m, v.doc_id);
    assert!(
        now.unkept
            .as_deref()
            .unwrap()
            .contains("discarded for closing"),
        "{:?}",
        now.unkept
    );
    // The studio stayed open after all: the next step keeps every step again.
    let next = step(&m.state, v.doc_id, &key(2)).unwrap();
    assert_eq!(next.unkept, None);
    assert_eq!(kept_files(&m).len(), 3);

    // Closed with the steps kept: the file stays under a name that says so.
    docs_close::close(&m.state);
    assert!(
        (kept_files(&m).iter()).any(|f| f.to_string_lossy().ends_with(".kept.shsteps")),
        "{:?}",
        kept_files(&m)
    );
    release(&m.state, "tab");
    // Start after start, the next studio is told which is which and takes nothing unasked.
    for _ in 0..3 {
        let v = open(&m.state, m.id, m.at, "tab").unwrap();
        let mut hows: Vec<(LeftHow, usize)> = v.kept.iter().map(|k| (k.how, k.steps)).collect();
        hows.sort_by_key(|h| h.1);
        assert_eq!(hows, [(LeftHow::Stopped, 2), (LeftHow::Closed, 2)]);
        assert!(shown_now(&m).is_none());
        assert_eq!(kept_files(&m).len(), 3);
        release(&m.state, "tab");
    }
    assert!(other.exists());
}

#[test]
fn a_change_list_that_cannot_be_read_is_said_in_the_document_and_nothing_goes_into_it_until_it_was()
{
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    step(&m.state, v.doc_id, &TRIM).unwrap();
    stage(&m.state, v.doc_id, &seen).unwrap();
    step(&m.state, v.doc_id, &key(2)).unwrap();
    let before = view_of(&m, v.doc_id);
    assert!(before.changed && before.unchecked.is_none());
    let shown = shown_now(&m);
    // The file the list holds here goes missing under the studio: the list does not read for this entry.
    let staged = m.state.staged_replacement(m.id, m.at).unwrap();
    let held = std::fs::read(&staged).unwrap();
    std::fs::remove_file(&staged).unwrap();

    // Every document of the client looks. This one says that it could not, and is as it was with every step.
    let [told] = &looked(&m.state, m.id)[..] else {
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
    assert_eq!(shown_now(&m), shown);
    // The same failure again is no news; a second view that opens is told as well.
    assert!(looked(&m.state, m.id).is_empty());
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
    assert!(step(&m.state, v.doc_id, &key(3)).is_err());
    assert_eq!(shown_now(&m), shown);
    assert!(
        open(&m.state, m.id, m.at, "tab")
            .unwrap()
            .unchecked
            .is_some()
    );

    // The file is there again. Looking again takes the warning away, and the steps go in.
    std::fs::write(&staged, &held).unwrap();
    let [told] = &looked(&m.state, m.id)[..] else {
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

#[test]
fn a_part_retimed_is_counted_first_made_as_counted_undone_and_brought_back_after_a_stop() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    // Frames 10 to 20 of the 21, made twenty apart: counted on the clip as it is, and nothing is made by counting.
    let seen = span_seen(&m.state, v.doc_id, 10, 20, 20).unwrap();
    assert_eq!((seen.last_frame, seen.end, seen.bones), (30, 30, 2));
    // Two bones, a key of both kinds on every fifth frame: 0 and 5 before the part, 10, 15 and 20 in it.
    assert_eq!(
        (seen.keys_before, seen.keys_inside, seen.keys_after),
        (8, 12, 0)
    );
    assert_eq!((seen.keyed_at_first, seen.keyed_at_last), (2, 2));
    assert_eq!((seen.ends_set, seen.rounded, seen.merged), (0, 0, 0));
    assert_eq!(view_of(&m, v.doc_id).steps.len(), 0);
    assert!(span_seen(&m.state, v.doc_id, 10, 25, 20).is_err());
    assert!(span_seen(&m.state, 9_999, 10, 20, 20).is_err());

    // Made without being asked to go ahead exactly when nothing is lost; the clip is then as long as counted.
    let op = |lossy: bool| ClipOp::Span {
        first: 10,
        last: 20,
        frames: 20,
        lossy,
    };
    let plain = step(&m.state, v.doc_id, &op(false));
    assert_eq!(plain.is_err(), seen.lossy.is_some());
    let after = match plain {
        Ok(after) => after,
        Err(refused) => {
            assert!(refused.message.contains("asked to go ahead"));
            assert_eq!(
                view_of(&m, v.doc_id).steps.len(),
                0,
                "refused, nothing made"
            );
            step(&m.state, v.doc_id, &op(true)).unwrap()
        }
    };
    assert_eq!((after.last_frame, after.done), (30, 1));
    assert!(
        after.steps[0].starts_with("Frames 10 to 20 made 20 frames apart instead of 10"),
        "{:?}",
        after.steps
    );
    assert_eq!(shown_now(&m).unwrap().last_frame, 30);
    // What is counted now is counted on the clip with the step made.
    assert!(span_seen(&m.state, v.doc_id, 10, 30, 10).is_ok());
    // Undone, the clip is its file again; made again, the same clip.
    let undone = undo(&m.state, v.doc_id).unwrap();
    assert_eq!((undone.last_frame, undone.done), (20, 0));
    let again = redo(&m.state, v.doc_id).unwrap();
    assert_eq!((again.last_frame, again.steps.clone()), (30, after.steps));

    // A studio that stopped leaves the step on disk: brought back, it is made again as it was written.
    let [own] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    let name = own.file_name().unwrap().to_string_lossy().into_owned();
    let left = own.with_file_name(format!("{}-1-1-0.shsteps", name.split('-').next().unwrap()));
    std::fs::copy(own, &left).unwrap();
    let was = shown_now(&m).unwrap();
    release(&m.state, "tab");
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let back = keep::bring_back(&m.state, v.doc_id, &v.kept[0].file).unwrap();
    assert_eq!(
        (back.steps, back.done, back.last_frame),
        (again.steps, 1, 30)
    );
    assert_eq!(shown_now(&m).unwrap(), was);
}

/// The clip the document `doc` would write now.
fn file_now(m: &Made, doc: u64, name: &str) -> Vec<u8> {
    let target = m.out.join(name);
    save_as(&m.state, doc, &target).unwrap();
    std::fs::read(target).unwrap()
}

/// One step, the clip put into the change list, a second step; the document's file is then left as a studio that
/// stopped leaves it, or as one closed with "keep the steps" does, and the document is gone. Answers the clip the
/// list holds and the clip both steps gave.
fn stopped_after_staging(m: &Made, closed: bool) -> (Vec<u8>, Vec<u8>) {
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    step(&m.state, v.doc_id, &TRIM).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    let staged = file_now(m, v.doc_id, "staged.ANI");
    let after = step(&m.state, v.doc_id, &key(2)).unwrap();
    assert_eq!(after.unkept, None);
    assert!(after.changed);
    let was = file_now(m, v.doc_id, "was.ANI");
    assert_ne!(was, staged);
    if closed {
        crate::legacy::docs_close::close(&m.state);
        assert!(
            kept_files(m)[0]
                .to_string_lossy()
                .ends_with(".kept.shsteps")
        );
    } else {
        let [own] = &kept_files(m)[..] else {
            panic!("one file")
        };
        let name = own.file_name().unwrap().to_string_lossy().into_owned();
        let left = own.with_file_name(format!("{}-1-1-0.shsteps", name.split('-').next().unwrap()));
        std::fs::copy(own, &left).unwrap();
    }
    release(&m.state, "tab");
    assert_eq!(kept_files(m).len(), 1);
    (staged, was)
}

/// The document opened anew on what the list holds is offered the steps, takes them, and is as it was before the stop.
fn back_as_before(m: &Made, at: usize, staged: &[u8], was: &[u8]) {
    let v = open(&m.state, m.id, at, "tab").unwrap();
    assert_eq!(
        file_now(m, v.doc_id, "opened.ANI"),
        staged,
        "it opens on what the list holds"
    );
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert!(offer.fits, "{:?}", offer.why);
    assert_eq!((offer.steps, offer.done), (2, 2));
    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps.len(), back.done, back.changed), (2, 2, true));
    assert_eq!(back.unkept, None);
    assert!(
        back.notes[0].contains("as this document last put it there"),
        "{:?}",
        back.notes
    );
    assert_eq!(file_now(m, v.doc_id, "back.ANI"), was);
    // The steps stand on the file they began on: undone one by one they give the list's clip, then the first file.
    let one = undo(&m.state, v.doc_id).unwrap();
    assert!(!one.changed, "the list holds the clip of the first step");
    assert_eq!(file_now(m, v.doc_id, "one.ANI"), staged);
    undo(&m.state, v.doc_id).unwrap();
    assert_eq!(file_now(m, v.doc_id, "none.ANI"), walk());
    redo(&m.state, v.doc_id).unwrap();
    redo(&m.state, v.doc_id).unwrap();
    // And the second step goes into the list as it would have before the stop.
    let put = stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    assert!(!put.doc.unwrap().changed);
    assert_eq!(bytes_now(&m.state, m.id, at).unwrap(), was);
    release(&m.state, "tab");
}

#[test]
fn steps_made_after_the_clip_went_into_the_change_list_are_brought_back_after_a_stop() {
    let m = made();
    let (staged, was) = stopped_after_staging(&m, false);
    back_as_before(&m, m.at, &staged, &was);
}

#[test]
fn steps_made_after_the_clip_went_into_the_change_list_are_brought_back_after_a_close_that_keeps_them()
 {
    let m = made();
    let (staged, was) = stopped_after_staging(&m, true);
    back_as_before(&m, m.at, &staged, &was);
}

#[test]
fn steps_made_after_the_clip_went_into_the_change_list_are_brought_back_after_the_client_was_saved()
{
    use super::super::changes_tests::AT;
    let m = made();
    let (staged, was) = stopped_after_staging(&m, false);
    let saved = crate::legacy::save::save(&m.state, m.id, &seen(&m.state, m.id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    back_as_before(&m, entry(&m.state, m.id, WALK), &staged, &was);
}

#[test]
fn steps_made_after_staging_are_not_brought_back_onto_a_clip_something_else_put_into_the_list() {
    let m = made();
    stopped_after_staging(&m, false);
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let other = {
        let mut clip = ani::read(&walk()).unwrap();
        clip.tracks.truncate(1);
        ani_write::write(&clip).unwrap()
    };
    {
        let _held = changes::hold(&work).unwrap();
        super::super::own_format::replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    }
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer")
    };
    assert!(!offer.fits);
    let refused = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap_err();
    assert!(
        refused.message.contains("nothing was brought back"),
        "{}",
        refused.message
    );
    assert!(view_of(&m, v.doc_id).steps.is_empty());
    assert_eq!(kept_files(&m).len(), 1, "refused, the kept steps stay");
}

#[test]
fn a_look_that_works_again_does_not_refuse_the_next_step() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    step(&m.state, v.doc_id, &TRIM).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    // The file the list holds goes missing, the document is told so, and the file is there again unchanged.
    let staged = m.state.staged_replacement(m.id, m.at).unwrap();
    let held = std::fs::read(&staged).unwrap();
    std::fs::remove_file(&staged).unwrap();
    assert!(looked(&m.state, m.id)[0].unchecked.is_some());
    std::fs::write(&staged, &held).unwrap();
    // The list holds what the document knew: the step is made, and the warning is gone.
    let made = step(&m.state, v.doc_id, &key(2)).unwrap();
    assert_eq!((made.steps.len(), made.done), (2, 2));
    assert!(made.unchecked.is_none() && !made.stale);
}
