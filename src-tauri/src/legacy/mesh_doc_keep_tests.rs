//! A model document's steps on disk: kept as they are made, offered after a stop, brought back by making them
//! again, and saved or read as a source project.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::edit::ops::{How, Op};
use studio_formats::edit::project;

use super::super::editing::edit;
use super::super::keep::{bring_back, dir, discard, load_project, save_project};
use super::*;
use crate::legacy::kept_names::LeftHow;

fn slide(points: Vec<u32>, x: f64) -> Op {
    Op::Transform {
        points,
        m: [
            [1.0, 0.0, 0.0, x],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ],
        how: How::Move,
    }
}

/// The kept projects in the profile's folder, by name.
fn kept_files(m: &Made) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(dir(&m.state).unwrap()) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    out.sort();
    out
}

fn now(m: &Made, doc: u64) -> Vec<u8> {
    m.state.mesh_docs().get(&doc).unwrap().now.to_vec()
}

/// Three steps, the last undone; what the document's file holds is left as a studio that stopped leaves it (under
/// another name, held by nobody), and the document is closed. Answers the mesh the two steps in effect gave.
fn stopped(m: &Made, cut: usize) -> Vec<u8> {
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert!(kept_files(m).is_empty(), "no step, no file");
    edit(
        &m.state,
        v.doc_id,
        v.ids,
        Op::Extrude {
            faces: vec![0],
            by: [0.0, 0.0, 1.0],
        },
    )
    .unwrap();
    apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    edit(&m.state, v.doc_id, v.ids, slide(vec![4], 0.5)).unwrap();
    let after = undo(&m.state, v.doc_id).unwrap();
    assert_eq!(after.unkept, None);
    let was = now(m, v.doc_id);
    let [own] = &kept_files(m)[..] else {
        panic!("one file")
    };
    let bytes = std::fs::read(own).unwrap();
    let name = own.file_name().unwrap().to_string_lossy().into_owned();
    let key = name.split('-').next().unwrap();
    let left = own.with_file_name(format!("{key}-1-1-0.shmodel"));
    std::fs::write(&left, &bytes[..bytes.len() - cut]).unwrap();
    release(&m.state, "tab");
    assert_eq!(
        kept_files(m),
        [left],
        "a document that closes takes its own file with it"
    );
    was
}

#[test]
fn every_step_is_on_disk_when_its_command_answers() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    edit(&m.state, v.doc_id, v.ids, slide(vec![0], 1.0)).unwrap();
    apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    let [own] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    let read = project::read(&std::fs::read(own).unwrap()).unwrap();
    assert!(!read.torn);
    assert_eq!((read.project.steps.len(), read.project.done), (2, 1));
    assert_eq!(read.project.base, bow());
    assert_eq!(read.project.head.title, BOW);
    // A step made after the undo drops the undone one, in the file as in the document.
    edit(&m.state, v.doc_id, v.ids, slide(vec![1], 1.0)).unwrap();
    let read = project::read(&std::fs::read(own).unwrap()).unwrap().project;
    assert_eq!((read.steps.len(), read.done), (2, 2));
    assert!(matches!(read.steps[1], project::SourceStep::Edit(_)));
    // Started over, the document has no step and no file.
    start_over(&m.state, v.doc_id).unwrap();
    assert!(kept_files(&m).is_empty());
}

#[test]
fn steps_left_by_a_studio_that_stopped_are_offered_and_brought_back_by_making_them_again() {
    let m = made();
    let was = stopped(&m, 0);
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offered] = &v.kept[..] else {
        panic!("one offer")
    };
    assert_eq!(
        (offered.steps, offered.done, offered.fits, offered.torn),
        (3, 2, true, false)
    );
    assert_eq!(
        (v.steps.len(), v.changed),
        (0, false),
        "nothing is brought back unasked"
    );
    assert_eq!(now(&m, v.doc_id), bow());
    // Only a name the document was told of is read or removed.
    for other in ["..\\elsewhere.shmodel", "none.shmodel", ""] {
        assert!(bring_back(&m.state, v.doc_id, other).is_err());
        assert!(discard(&m.state, v.doc_id, other).is_err());
    }

    let back = bring_back(&m.state, v.doc_id, &offered.file).unwrap();
    assert_eq!((back.steps.len(), back.done, back.changed), (3, 2, true));
    assert_ne!(back.ids, v.ids);
    assert!(
        back.notes[0].starts_with("3 steps of the kept steps were brought back, 2 in effect"),
        "{:?}",
        back.notes
    );
    assert_eq!(now(&m, v.doc_id), was);
    assert!(back.kept.is_empty());
    // The step undone before the stop is made again as it was, and the ids are those it named.
    redo(&m.state, v.doc_id).unwrap();
    edit(&m.state, v.doc_id, back.ids, slide(vec![5], 1.0)).unwrap();
    // The left file is gone; the document keeps the steps in its own.
    let [own] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    assert!(!own.to_string_lossy().ends_with("-1-1-0.shmodel"));
    assert_eq!(
        project::read(&std::fs::read(own).unwrap())
            .unwrap()
            .project
            .steps
            .len(),
        4
    );
}

#[test]
fn kept_steps_of_another_file_are_not_brought_back_and_a_torn_end_is_said() {
    let m = made();
    stopped(&m, 0);
    // The change list holds another bow by now: the steps began on the earlier one.
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    apply(&m.state, v.doc_id, moved(9.0)).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    release(&m.state, "tab");
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offered] = &v.kept[..] else {
        panic!("one offer")
    };
    assert!(!offered.fits);
    assert!(
        offered.why.as_deref().unwrap().contains("another file"),
        "{:?}",
        offered.why
    );
    let refused = bring_back(&m.state, v.doc_id, &offered.file).unwrap_err();
    assert!(
        refused.message.contains("nothing was brought back"),
        "{}",
        refused.message
    );
    assert_eq!(kept_files(&m).len(), 1, "refused, the kept steps stay");
    let gone = discard(&m.state, v.doc_id, &offered.file).unwrap();
    assert!(gone.kept.is_empty());
    assert!(kept_files(&m).is_empty());

    // A file whose last record is not whole: the steps before it are brought back, and the document says so.
    let m = made();
    stopped(&m, 5);
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert!(v.kept[0].torn);
    let back = bring_back(&m.state, v.doc_id, &v.kept[0].file).unwrap();
    assert_eq!(
        (back.steps.len(), back.done),
        (3, 3),
        "the undo was the record that was cut"
    );
    assert!(
        back.notes.iter().any(|n| n.contains("not whole")),
        "{:?}",
        back.notes
    );
}

/// Two steps, the document put into the change list, a third step; the document's file is then left as a studio that
/// stopped leaves it, or as one closed with "keep the steps" does, and the document is gone. Answers the mesh the
/// list holds and the mesh all three steps gave.
fn stopped_after_staging(m: &Made, closed: bool) -> (Vec<u8>, Vec<u8>) {
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let extrude = Op::Extrude {
        faces: vec![0],
        by: [0.0, 0.0, 1.0],
    };
    edit(&m.state, v.doc_id, v.ids, extrude).unwrap();
    apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    let staged = now(m, v.doc_id);
    let after = edit(&m.state, v.doc_id, v.ids, slide(vec![4], 0.5)).unwrap();
    assert_eq!(after.doc.unkept, None);
    assert!(after.doc.changed);
    let was = now(m, v.doc_id);
    assert_ne!(was, staged);
    if closed {
        crate::legacy::docs_close::close(&m.state);
        let [left] = &kept_files(m)[..] else {
            panic!("one file")
        };
        assert!(left.to_string_lossy().ends_with(".kept.shmodel"));
    } else {
        let [own] = &kept_files(m)[..] else {
            panic!("one file")
        };
        let bytes = std::fs::read(own).unwrap();
        std::fs::write(left_name(m, 1), bytes).unwrap();
    }
    release(&m.state, "tab");
    assert_eq!(kept_files(m).len(), 1);
    (staged, was)
}

/// The document opened anew on what the list holds is offered the steps, takes them, and is as it was before the stop.
fn back_as_before(m: &Made, at: usize, staged: &[u8], was: &[u8]) {
    let v = open(&m.state, m.id, at, "tab").unwrap();
    assert_eq!(now(m, v.doc_id), staged, "it opens on what the list holds");
    let [offered] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert!(offered.fits, "{:?}", offered.why);
    assert_eq!((offered.steps, offered.done), (3, 3));
    let back = bring_back(&m.state, v.doc_id, &offered.file).unwrap();
    assert_eq!((back.steps.len(), back.done, back.changed), (3, 3, true));
    assert_eq!(now(m, v.doc_id), was);
    assert!(
        back.notes[0].contains("as this document last put it there"),
        "{:?}",
        back.notes
    );
    // The steps stand on the file they began on: undone one by one they give the list's mesh, then the first file.
    let one = undo(&m.state, v.doc_id).unwrap();
    assert_eq!(now(m, v.doc_id), staged);
    assert!(!one.changed, "the list holds the mesh of the first two");
    undo(&m.state, v.doc_id).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    assert_eq!(now(m, v.doc_id), bow());
    for _ in 0..3 {
        redo(&m.state, v.doc_id).unwrap();
    }
    assert_eq!(now(m, v.doc_id), was);
    // And the third step goes into the list as it would have before the stop.
    let put = stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    assert!(!put.doc.unwrap().changed);
    release(&m.state, "tab");
}

#[test]
fn steps_made_after_the_document_went_into_the_change_list_are_brought_back_after_a_stop() {
    let m = made();
    let (staged, was) = stopped_after_staging(&m, false);
    back_as_before(&m, m.at, &staged, &was);
}

#[test]
fn steps_made_after_the_document_went_into_the_change_list_are_brought_back_after_a_close_that_keeps_them()
 {
    let m = made();
    let (staged, was) = stopped_after_staging(&m, true);
    back_as_before(&m, m.at, &staged, &was);
}

#[test]
fn steps_made_after_the_document_went_into_the_change_list_are_brought_back_after_the_client_was_saved()
 {
    use crate::legacy::changes_tests::AT;
    let m = made();
    let (staged, was) = stopped_after_staging(&m, false);
    let saved = crate::legacy::save::save(&m.state, m.id, &seen(&m.state, m.id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    // The client holds the mesh itself now, and its list is empty.
    let at = entry(&m.state, m.id, BOW);
    back_as_before(&m, at, &staged, &was);
}

#[test]
fn steps_made_after_staging_are_not_brought_back_onto_a_file_something_else_put_into_the_list() {
    let m = made();
    stopped_after_staging(&m, false);
    // Another change of the same file after the stop: the list holds neither the first file nor what was staged.
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    apply(&m.state, v.doc_id, moved(9.0)).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    release(&m.state, "tab");
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offered] = &v.kept[..] else {
        panic!("one offer")
    };
    assert!(!offered.fits);
    let refused = bring_back(&m.state, v.doc_id, &offered.file).unwrap_err();
    assert!(
        refused.message.contains("nothing was brought back"),
        "{}",
        refused.message
    );
    assert_eq!(v.steps.len(), 0);
    assert_eq!(kept_files(&m).len(), 1, "refused, the kept steps stay");
}

#[test]
fn a_document_is_saved_as_a_source_project_and_its_steps_are_read_from_one() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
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
    edit(&m.state, v.doc_id, v.ids, slide(vec![3], 0.25)).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    let was = now(&m, v.doc_id);
    let target = m.out.join("bow.shmodel");
    let said = save_project(&m.state, v.doc_id, &target).unwrap();
    assert!(said[0].contains("2 steps, 1 in effect"), "{said:?}");
    assert!(
        save_project(&m.state, v.doc_id, &target).is_err(),
        "a new file only"
    );
    let before = pair(&m.sah);

    // A document with steps of its own takes none.
    let own = load_project(&m.state, v.doc_id, &target).unwrap_err();
    assert!(own.message.contains("steps of its own"), "{}", own.message);
    start_over(&m.state, v.doc_id).unwrap();
    let back = load_project(&m.state, v.doc_id, &target).unwrap();
    assert_eq!((back.steps.len(), back.done), (2, 1));
    assert_eq!(now(&m, v.doc_id), was);
    assert!(target.exists(), "a project somebody keeps is only read");
    assert_eq!(pair(&m.sah), before, "nothing reaches the client");

    // What is no project, and a project of a later layout, are refused and change nothing.
    start_over(&m.state, v.doc_id).unwrap();
    let junk = m.out.join("junk.shmodel");
    std::fs::write(&junk, b"not a project").unwrap();
    assert!(load_project(&m.state, v.doc_id, &junk).is_err());
    let mut later = std::fs::read(&target).unwrap();
    later[8] = 9;
    std::fs::write(&junk, &later).unwrap();
    let refused = load_project(&m.state, v.doc_id, &junk).unwrap_err();
    assert!(
        refused.message.contains("written by a later studio"),
        "{}",
        refused.message
    );
    assert!(load_project(&m.state, v.doc_id, &m.out.join("none.shmodel")).is_err());
    assert_eq!(view(&m.state, v.doc_id).unwrap().steps.len(), 0);

    // A step that cannot be made on this file ends it there: those before it are taken, and it is said.
    let mut read = project::read(&std::fs::read(&target).unwrap())
        .unwrap()
        .project;
    read.steps[1] = project::SourceStep::Edit(slide(vec![99], 1.0));
    read.done = 2;
    std::fs::write(&junk, project::whole(&read).unwrap()).unwrap();
    let part = load_project(&m.state, v.doc_id, &junk).unwrap();
    assert_eq!((part.steps.len(), part.done), (1, 1));
    assert!(
        part.notes[1].contains("step 2 was refused"),
        "{:?}",
        part.notes
    );
}

/// One byte inside record `record` (counted from 1, the head first) of a kept project's `bytes` is changed.
fn damage(bytes: &mut [u8], record: usize) {
    let mut at = 12;
    for _ in 1..record {
        let mut len = [0u8; 8];
        len.copy_from_slice(&bytes[at..at + 8]);
        at += 12 + u64::from_le_bytes(len) as usize;
    }
    bytes[at + 14] ^= 0x20;
}

fn left_name(m: &Made, n: u32) -> PathBuf {
    let folder = dir(&m.state).unwrap();
    let key = super::super::keep::key(&m.state.archive(m.id).unwrap(), BOW);
    folder.join(format!("{key}-{n}-{n}-0.shmodel"))
}

#[test]
fn a_kept_project_damaged_in_its_middle_is_brought_back_as_far_as_it_is_whole_and_set_aside_as_it_is()
 {
    let m = made();
    // head, first file, the extrude, 1 in effect, the reshape, the slide, 2 in effect: the reshape's record goes bad.
    stopped(&m, 0);
    let left = left_name(&m, 1);
    let mut bytes = std::fs::read(&left).unwrap();
    damage(&mut bytes, 5);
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
        said.contains("Record 5") && said.contains("does not match its checksum"),
        "{said}"
    );
    assert_eq!(now(&m, v.doc_id), bow(), "nothing is brought back unasked");

    let back = bring_back(&m.state, v.doc_id, &offer.file).unwrap();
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
    let files = kept_files(&m);
    assert_eq!(files.len(), 2);
    let aside = (files.iter())
        .find(|f| f.to_string_lossy().ends_with(".aside.shmodel"))
        .unwrap()
        .clone();
    assert_eq!(std::fs::read(&aside).unwrap(), bytes);
    let [still] = &back.kept[..] else {
        panic!("still listed: {:?}", back.kept)
    };
    assert_eq!((still.how, still.damage.is_some()), (LeftHow::Aside, true));

    // The studio stops during the recovery, after the document wrote its own file: that file is left too. The next
    // studio offers both; the whole one is brought back and goes, the damaged one stays until it is discarded.
    let own = files.iter().find(|f| **f != aside).unwrap();
    let crashed = left_name(&m, 2);
    std::fs::copy(own, &crashed).unwrap();
    release(&m.state, "tab");
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let hows: Vec<(LeftHow, usize)> = v.kept.iter().map(|k| (k.how, k.steps)).collect();
    assert_eq!(hows, [(LeftHow::Aside, 1), (LeftHow::Stopped, 1)]);
    let back = bring_back(&m.state, v.doc_id, &v.kept[1].file).unwrap();
    assert_eq!((back.steps.len(), back.kept.len()), (1, 1));
    assert!(!crashed.exists());
    assert_eq!(std::fs::read(&aside).unwrap(), bytes);
    let gone = discard(&m.state, v.doc_id, &back.kept[0].file).unwrap();
    assert!(gone.kept.is_empty() && !aside.exists());
}

#[test]
fn a_kept_project_brought_back_in_part_is_set_aside_and_one_of_which_nothing_is_made_is_refused() {
    let m = made();
    let original = bow();
    let head = project::Head {
        kind: studio_formats::edit::Kind::Item,
        title: BOW.to_owned(),
        studio: "0.0.0".to_owned(),
        base: String::new(),
        at: 1_700_000_000_000,
    };
    let extrude = project::SourceStep::Edit(Op::Extrude {
        faces: vec![0],
        by: [0.0, 0.0, 1.0],
    });
    // A point that is in no mesh: the step that names it is refused when it is made again.
    let lost = project::SourceStep::Edit(slide(vec![9_999], 1.0));
    let last = project::SourceStep::Edit(slide(vec![4], 0.5));
    let whole = |steps: Vec<project::SourceStep>| {
        let done = steps.len();
        project::whole(&project::Project {
            head: head.clone(),
            base: original.clone(),
            steps,
            done,
            listed: None,
        })
        .unwrap()
    };
    let part = whole(vec![extrude, lost.clone(), last]);
    std::fs::create_dir_all(dir(&m.state).unwrap()).unwrap();
    std::fs::write(left_name(&m, 1), &part).unwrap();
    std::fs::write(left_name(&m, 2), whole(vec![lost])).unwrap();

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert_eq!(v.kept.len(), 2);
    // Nothing of the second can be made: it is refused, the document is as it was, and the file is not touched.
    let refused = bring_back(&m.state, v.doc_id, &v.kept[1].file).unwrap_err();
    assert!(
        refused.message.contains("None of the steps")
            && refused.message.contains("can be discarded"),
        "{}",
        refused.message
    );
    assert!(left_name(&m, 2).exists());
    assert_eq!(now(&m, v.doc_id), bow());
    // The first: its one step that can be made is brought back, and the file is set aside with all three.
    let back = bring_back(&m.state, v.doc_id, &v.kept[0].file).unwrap();
    assert_eq!((back.steps.len(), back.done), (1, 1));
    assert!(
        back.notes.iter().any(|n| n.contains("step 2 was refused")),
        "{:?}",
        back.notes
    );
    assert!(
        back.notes.iter().any(|n| n.contains("set aside as")),
        "{:?}",
        back.notes
    );
    let aside = (kept_files(&m).into_iter())
        .find(|f| f.to_string_lossy().ends_with(".aside.shmodel"))
        .unwrap();
    assert_eq!(std::fs::read(&aside).unwrap(), part);
    let listed = (back.kept.iter())
        .find(|k| k.how == LeftHow::Aside)
        .unwrap();
    assert_eq!(listed.steps, 3);
}

#[test]
fn a_models_kept_project_that_a_step_did_not_go_into_gets_no_step_after_it() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    edit(
        &m.state,
        v.doc_id,
        v.ids,
        Op::Extrude {
            faces: vec![0],
            by: [0.0, 0.0, 1.0],
        },
    )
    .unwrap();
    let [own] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    let folder = dir(&m.state).unwrap();
    let blocker = m.out.join("blocker");
    std::fs::write(&blocker, b"a file where a folder is asked for").unwrap();
    // The file takes nothing more, as on a full disk: its handle only reads. A whole new file fails as well.
    {
        let mut docs = m.state.mesh_docs();
        let d = docs.get_mut(&v.doc_id).unwrap();
        d.kept
            .as_mut()
            .unwrap()
            .swap(std::fs::File::open(own).unwrap());
        d.keep_in = Some(blocker.join("in"));
    }
    let after = apply(&m.state, v.doc_id, moved(2.0)).unwrap();
    assert!(
        after
            .unkept
            .as_deref()
            .unwrap()
            .contains("not kept on disk"),
        "the step is made, and said not to be kept: {:?}",
        after.unkept
    );
    assert_eq!(after.steps.len(), 2);
    let read = project::read(&std::fs::read(own).unwrap()).unwrap();
    assert_eq!(read.project.steps.len(), 1);
    // Writing works again. The third step is not put after the one the old file has: a new file has all three.
    {
        let mut docs = m.state.mesh_docs();
        let d = docs.get_mut(&v.doc_id).unwrap();
        let again = std::fs::OpenOptions::new().append(true).open(own).unwrap();
        d.kept.as_mut().unwrap().swap(again);
        d.keep_in = Some(folder);
    }
    let after = edit(&m.state, v.doc_id, v.ids, slide(vec![4], 0.5)).unwrap();
    assert_eq!(after.doc.unkept, None);
    let [new] = &kept_files(&m)[..] else {
        panic!("one file: the old one went when the new one was whole")
    };
    assert_ne!(new, own);
    let read = project::read(&std::fs::read(new).unwrap()).unwrap();
    assert_eq!(
        (read.project.steps.len(), read.project.done, read.unread),
        (3, 3, None)
    );
    assert!(matches!(
        read.project.steps[1],
        project::SourceStep::Reshape(_)
    ));
}

#[test]
fn a_models_kept_close_a_crash_and_a_discard_are_told_apart_and_a_discard_removes_no_file_of_another()
 {
    use crate::legacy::docs_close;
    let m = made();
    stopped(&m, 0);
    let left = left_name(&m, 1);
    let other = left.with_file_name("ffffffffffffffff-1-1-0.shmodel");
    std::fs::copy(&left, &other).unwrap();

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    edit(&m.state, v.doc_id, v.ids, slide(vec![0], 1.0)).unwrap();
    let [asked] = &docs_close::unsaved(&m.state)[..] else {
        panic!("one document with steps")
    };
    assert_eq!(
        (asked.what, asked.steps, asked.title.as_str()),
        ("model", 1, BOW)
    );
    assert_eq!(kept_files(&m).len(), 3, "asking changes nothing");

    assert_eq!(docs_close::discard_unsaved(&m.state), Vec::<String>::new());
    let mut both = vec![left.clone(), other.clone()];
    both.sort();
    assert_eq!(kept_files(&m), both);
    let now_view = view(&m.state, v.doc_id).unwrap();
    assert!(
        now_view
            .unkept
            .as_deref()
            .unwrap()
            .contains("discarded for closing"),
        "{:?}",
        now_view.unkept
    );
    // The studio stayed open after all: the next step keeps every step again.
    let next = edit(&m.state, v.doc_id, v.ids, slide(vec![1], 1.0)).unwrap();
    assert_eq!(next.doc.unkept, None);
    assert_eq!(kept_files(&m).len(), 3);

    docs_close::close(&m.state);
    assert!(
        (kept_files(&m).iter()).any(|f| f.to_string_lossy().ends_with(".kept.shmodel")),
        "{:?}",
        kept_files(&m)
    );
    release(&m.state, "tab");
    for _ in 0..3 {
        let v = open(&m.state, m.id, m.at, "tab").unwrap();
        let mut hows: Vec<(LeftHow, usize)> = v.kept.iter().map(|k| (k.how, k.steps)).collect();
        hows.sort_by_key(|h| h.1);
        assert_eq!(hows, [(LeftHow::Closed, 2), (LeftHow::Stopped, 3)]);
        assert_eq!(now(&m, v.doc_id), bow());
        assert_eq!(kept_files(&m).len(), 3);
        release(&m.state, "tab");
    }
    assert!(other.exists());
}

#[test]
fn a_folder_of_kept_projects_that_cannot_be_listed_is_said_and_is_not_nothing_left() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let blocker = m.out.join("blocker");
    std::fs::write(&blocker, b"a file where a folder is asked for").unwrap();
    {
        let mut docs = m.state.mesh_docs();
        let d = docs.get_mut(&v.doc_id).unwrap();
        d.keep_in = Some(blocker.clone());
        d.found = super::super::keep::found(d);
    }
    let shown = view(&m.state, v.doc_id).unwrap();
    let [line] = &shown.kept[..] else {
        panic!("one line for the folder: {:?}", shown.kept)
    };
    assert_eq!((line.file.as_str(), line.at, line.fits), ("", 0, false));
    let why = line.why.as_deref().unwrap();
    assert!(
        why.starts_with("the folder of kept steps could not be listed ("),
        "{why}"
    );
    // Nothing is brought back from it or removed through it.
    for refused in [
        bring_back(&m.state, v.doc_id, "").map(|_| ()),
        discard(&m.state, v.doc_id, "").map(|_| ()),
    ] {
        let said = refused.unwrap_err().to_string();
        assert!(said.contains("no kept file is named here"), "{said}");
    }
    assert_eq!(
        std::fs::read(&blocker).unwrap(),
        b"a file where a folder is asked for"
    );
    // A folder that is not there is nothing left, and nothing is said.
    let mut docs = m.state.mesh_docs();
    let d = docs.get_mut(&v.doc_id).unwrap();
    d.keep_in = Some(m.out.join("not-made"));
    assert!(super::super::keep::found(d).is_empty());
}
