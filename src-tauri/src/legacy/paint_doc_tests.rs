//! A picture's document on a small client made here: strokes, undo and redo, the change list, a new file, and what
//! a viewer is given of it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;

use studio_formats::texture::region::read_level0;

use super::super::changes::Change;
use super::super::changes_tests::{kept, seen};
use super::super::convert::tests::client;
use super::super::own_format::replace_in_list;
use super::super::painted::tests::{dds, flat};
use super::super::route::tests::{entry, state};
use super::*;
use crate::commands::legacy_open::open as open_client;

const SKIN: &str = r"Item\bow.dds";
const RED: [u8; 4] = [255, 0, 0, 255];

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
            (SKIN, dds(Some(b"DXT1"), 32)),
            (r"Item\note.txt", b"no picture".to_vec()),
        ],
    );
    let id = open_client(&state, &sah).unwrap().id;
    let at = entry(&state, id, SKIN);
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

fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

/// A stroke of red over `at`.
fn red(m: &Made, doc: u64, at: Rect) -> CommandResult<PaintDocView> {
    stroke(&m.state, doc, at, &flat(at, RED))
}

fn shown_now(m: &Made) -> Option<(u32, u32, Vec<u8>)> {
    let archive = m.state.archive(m.id).unwrap();
    shown(&m.state, &archive, m.id, m.at)
}

#[test]
fn a_file_that_is_no_picture_opens_no_document() {
    let m = made();
    let note = entry(&m.state, m.id, r"Item\note.txt");
    let refused = open(&m.state, m.id, note, "tab").unwrap_err();
    assert!(
        refused.message.contains("Nothing was opened"),
        "{}",
        refused.message
    );
    assert!(m.state.paint_docs().is_empty());
    assert!(open(&m.state, m.id, m.at, "").is_err());
}

#[test]
fn views_of_one_picture_share_one_document_and_it_goes_with_the_last() {
    let m = made();
    let a = open(&m.state, m.id, m.at, "tab").unwrap();
    let b = open(&m.state, m.id, m.at, "row").unwrap();
    assert_eq!(a.doc_id, b.doc_id);
    assert_eq!((a.width, a.height), (32, 32));
    assert_eq!(b.holders, ["row", "tab"]);
    red(&m, a.doc_id, rect(0, 0, 4, 4)).unwrap();
    let left = release(&m.state, "tab");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].done, 1);
    assert!(release(&m.state, "row").is_empty());
    assert!(m.state.paint_docs().is_empty());
}

#[test]
fn strokes_are_steps_that_undo_and_redo_and_every_viewer_is_given_them() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert!(!v.changed);
    assert!(
        shown_now(&m).is_none(),
        "an unpainted picture is the file's"
    );
    let first = pixels(&m.state, v.doc_id).unwrap();
    assert_eq!(first.len(), 16 + 32 * 32 * 4);

    let one = red(&m, v.doc_id, rect(2, 2, 4, 4)).unwrap();
    assert_eq!((one.steps, one.done, one.revision), (1, 1, v.revision + 1));
    assert!(one.changed);
    let (w, h, rgba) = shown_now(&m).unwrap();
    assert_eq!((w, h), (32, 32));
    assert_eq!(&rgba[(2 * 32 + 2) * 4..][..4], &RED);
    assert_eq!(&pixels(&m.state, v.doc_id).unwrap()[16..], &rgba[..]);

    let back = undo(&m.state, v.doc_id).unwrap();
    assert_eq!((back.steps, back.done), (1, 0));
    assert!(!back.changed);
    assert_eq!(pixels(&m.state, v.doc_id).unwrap()[16..], first[16..]);
    assert!(undo(&m.state, v.doc_id).is_err());
    let again = redo(&m.state, v.doc_id).unwrap();
    assert!(again.changed);
    assert!(redo(&m.state, v.doc_id).is_err());

    // A refused stroke changes nothing, the revision included.
    let refused = red(&m, v.doc_id, rect(30, 30, 4, 4)).unwrap_err();
    assert!(
        refused.message.contains("nothing was painted"),
        "{}",
        refused.message
    );
    assert_eq!(view_of(&m, v.doc_id).revision, again.revision);
}

fn view_of(m: &Made, doc: u64) -> PaintDocView {
    answer(&m.state, doc).unwrap()
}

#[test]
fn its_strokes_go_into_the_change_list_as_one_replace_and_only_onto_the_file_they_were_made_on() {
    let m = made();
    let before = (
        std::fs::read(&m.sah).unwrap(),
        std::fs::read(m.sah.with_extension("saf")).unwrap(),
    );
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    // Nothing to add yet.
    assert!(
        stage(&m.state, v.doc_id, &seen)
            .unwrap_err()
            .message
            .contains("nothing was added")
    );
    assert!(kept(&m.state, m.id).changes.is_empty());

    red(&m, v.doc_id, rect(0, 0, 8, 8)).unwrap();
    assert!(stage(&m.state, v.doc_id, "00").is_err());
    assert!(kept(&m.state, m.id).changes.is_empty());
    let staged = stage(&m.state, v.doc_id, &seen).unwrap().doc.unwrap();
    assert!(!staged.changed && !staged.stale);
    assert!(
        staged.notes[0].contains("its one stroke"),
        "{:?}",
        staged.notes
    );
    let list = kept(&m.state, m.id);
    assert_eq!(list.changes.len(), 1);
    assert!(matches!(&list.changes[0].change, Change::Replace { entry, .. } if *entry == m.at));
    let in_list = bytes_now(&m.state, m.id, m.at).unwrap();
    assert_eq!(in_list.len(), dds(Some(b"DXT1"), 32).len());
    assert_eq!(&read_level0(&in_list).unwrap().2[..3], &RED[..3]);
    assert!(
        shown_now(&m).is_none(),
        "what is in the list is read from the list"
    );
    assert_eq!(
        (
            std::fs::read(&m.sah).unwrap(),
            std::fs::read(m.sah.with_extension("saf")).unwrap()
        ),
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

    // A second stroke goes in over the first, made on the file the strokes began on.
    red(&m, v.doc_id, rect(24, 24, 8, 8)).unwrap();
    assert!(view_of(&m, v.doc_id).changed);
    stage(&m.state, v.doc_id, &seen).unwrap();
    let both = read_level0(&bytes_now(&m.state, m.id, m.at).unwrap())
        .unwrap()
        .2;
    assert_eq!(&both[..3], &RED[..3]);
    assert_eq!(&both[(31 * 32 + 31) * 4..][..3], &RED[..3]);

    // Another file comes into the list under the document: its strokes are not put over it.
    red(&m, v.doc_id, rect(12, 12, 4, 4)).unwrap();
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let mut other = dds(Some(b"DXT1"), 32);
    other[128] = 0xFF;
    replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    let count = kept(&m.state, m.id).changes.len();
    let refused = stage(&m.state, v.doc_id, &seen).unwrap_err();
    assert!(
        refused
            .message
            .contains("not the file these strokes were made on"),
        "{}",
        refused.message
    );
    assert_eq!(kept(&m.state, m.id).changes.len(), count);
    assert_eq!(bytes_now(&m.state, m.id, m.at).unwrap(), other);
    assert!(view_of(&m, v.doc_id).stale);

    // Start over reads that file: the strokes are gone, and the document is in step with the list.
    let fresh = start_over(&m.state, v.doc_id).unwrap();
    assert_eq!((fresh.steps, fresh.done), (0, 0));
    assert!(!fresh.changed && !fresh.stale);
    assert!(
        fresh.notes[0].contains("3 strokes are gone"),
        "{:?}",
        fresh.notes
    );
}

#[test]
fn a_document_with_no_stroke_follows_the_change_list_and_one_with_strokes_says_it_cannot() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    let mut other = dds(Some(b"DXT1"), 32);
    other[128] = 0xFF;
    other[129] = 0xFF;
    replace_in_list(&work, &archive, m.id, m.at, &other).unwrap();
    assert!(look(&m.state, v.doc_id).unwrap());
    let now = view_of(&m, v.doc_id);
    assert!(!now.stale && !now.changed);
    assert!(now.notes[0].contains("another file"), "{:?}", now.notes);
    assert_eq!(
        pixels(&m.state, v.doc_id).unwrap()[16..],
        read_level0(&other).unwrap().2[..]
    );
    assert!(!look(&m.state, v.doc_id).unwrap());

    // With a stroke in effect the document keeps its picture and says the list moved on. The stroke that meets the
    // moved list is refused once, so that nothing is painted on a picture the view did not show.
    red(&m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    replace_in_list(&work, &archive, m.id, m.at, &dds(Some(b"DXT1"), 32)).unwrap();
    let refused = red(&m, v.doc_id, rect(8, 8, 4, 4)).unwrap_err();
    assert!(
        refused.message.contains("Nothing was painted"),
        "{}",
        refused.message
    );
    let stale = view_of(&m, v.doc_id);
    assert!(stale.stale);
    assert_eq!(stale.done, 1);
}

/// The files of kept strokes in the profile's folder.
fn kept_files(m: &Made) -> Vec<PathBuf> {
    let folder =
        crate::table_journal::Journals::dir(m.state.profile.as_deref().unwrap()).join("pictures");
    let Ok(files) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = files.flatten().map(|f| f.path()).collect();
    out.sort();
    out
}

#[test]
fn strokes_a_studio_that_stopped_left_are_offered_and_painted_again() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    assert!(
        v.kept.is_empty() && kept_files(&m).is_empty(),
        "no stroke, no file"
    );
    red(&m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    red(&m, v.doc_id, rect(8, 8, 8, 4)).unwrap();
    let after = undo(&m.state, v.doc_id).unwrap();
    assert_eq!(after.unkept, None);
    let was = shown_now(&m).unwrap();
    let [own] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    let name = own.file_name().unwrap().to_string_lossy().into_owned();
    let left = own.with_file_name(format!("{}-1-1-0.shsteps", name.split('-').next().unwrap()));
    std::fs::copy(own, &left).unwrap();
    release(&m.state, "tab");
    assert_eq!(
        kept_files(&m),
        std::slice::from_ref(&left),
        "a document that closes takes its own file with it"
    );

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert_eq!((offer.steps, offer.done, offer.fits), (2, 1, true));
    assert!(shown_now(&m).is_none(), "nothing is brought back unasked");
    assert!(keep::bring_back(&m.state, v.doc_id, "x-1-1-0.shsteps").is_err());
    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps, back.done), (2, 1));
    assert!(back.changed && back.kept.is_empty());
    assert_eq!(
        shown_now(&m).unwrap(),
        was,
        "the picture is pixel for pixel what it was"
    );
    assert!(!left.exists() && kept_files(&m).len() == 1);
    // The stroke undone before the stop is painted again, and taken back again.
    let again = redo(&m.state, v.doc_id).unwrap();
    assert_eq!(again.done, 2);
    undo(&m.state, v.doc_id).unwrap();
    assert_eq!(shown_now(&m).unwrap(), was);
    // A document with strokes of its own takes none; a kept file is discarded when asked.
    let left = {
        let own = &kept_files(&m)[0];
        let left = own.with_file_name(format!("{}-2-2-0.shsteps", name.split('-').next().unwrap()));
        std::fs::copy(own, &left).unwrap();
        left
    };
    release(&m.state, "tab");
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    red(&m, v.doc_id, rect(0, 0, 2, 2)).unwrap();
    let refused = keep::bring_back(&m.state, v.doc_id, &v.kept[0].file).unwrap_err();
    assert!(
        refused.message.contains("strokes of its own"),
        "{}",
        refused.message
    );
    let gone = keep::discard(&m.state, v.doc_id, &v.kept[0].file).unwrap();
    assert!(gone.kept.is_empty() && !left.exists());
    // Started over, the document's own file goes with its strokes.
    start_over(&m.state, v.doc_id).unwrap();
    assert!(kept_files(&m).is_empty());
}

#[test]
fn save_as_writes_a_new_file_only() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    red(&m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    let target = m.out.join("painted.dds");
    let notes = save_as(&m.state, v.doc_id, &target).unwrap();
    assert!(notes[0].contains("one stroke"), "{notes:?}");
    let written = std::fs::read(&target).unwrap();
    assert_eq!(&read_level0(&written).unwrap().2[..3], &RED[..3]);
    let refused = save_as(&m.state, v.doc_id, &target).unwrap_err();
    assert!(
        refused.message.contains("is there already"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read(&target).unwrap(), written);
    assert!(kept(&m.state, m.id).changes.is_empty());
    // Saving a file is not adding to the list: the strokes are still to add.
    assert!(view_of(&m, v.doc_id).changed);
}

#[test]
fn a_damaged_file_of_strokes_is_set_aside_as_it_is_and_a_close_a_crash_and_a_discard_are_told_apart()
 {
    use crate::legacy::docs_close;
    use crate::legacy::kept_names::LeftHow;
    let m = made();
    // head, a stroke, 1 in effect, a stroke, 1 in effect: the second stroke's record goes bad.
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    red(&m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    let one = shown_now(&m).unwrap();
    red(&m, v.doc_id, rect(8, 8, 8, 4)).unwrap();
    undo(&m.state, v.doc_id).unwrap();
    let [own] = &kept_files(&m)[..] else {
        panic!("one file")
    };
    let name = own.file_name().unwrap().to_string_lossy().into_owned();
    let left = own.with_file_name(format!("{}-1-1-0.shsteps", name.split('-').next().unwrap()));
    let mut bytes = std::fs::read(own).unwrap();
    crate::legacy::step_keep::damage(&mut bytes, 4);
    std::fs::write(&left, &bytes).unwrap();
    let other = left.with_file_name("ffffffffffffffff-1-1-0.shsteps");
    std::fs::write(&other, &bytes).unwrap();
    release(&m.state, "tab");

    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert_eq!(
        (offer.steps, offer.fits, offer.how),
        (1, true, LeftHow::Stopped)
    );
    assert!(
        offer.damage.as_deref().unwrap().contains("Record 4"),
        "{:?}",
        offer.damage
    );
    assert!(shown_now(&m).is_none(), "nothing is painted unasked");
    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps, back.done), (1, 1));
    assert_eq!(shown_now(&m).unwrap(), one);
    for part in ["does not match its checksum", "set aside as"] {
        assert!(
            back.notes.iter().any(|n| n.contains(part)),
            "{part}: {:?}",
            back.notes
        );
    }
    let aside = (kept_files(&m).into_iter())
        .find(|f| f.to_string_lossy().ends_with(".aside.shsteps"))
        .unwrap();
    assert_eq!(std::fs::read(&aside).unwrap(), bytes);
    assert_eq!(back.kept[0].how, LeftHow::Aside);

    // Asked before closing; discarded, only this document's own file goes.
    let [asked] = &docs_close::unsaved(&m.state)[..] else {
        panic!("one document with strokes")
    };
    assert_eq!(
        (asked.what, asked.steps, asked.title.as_str()),
        ("picture", 1, SKIN)
    );
    assert_eq!(kept_files(&m).len(), 3);
    assert_eq!(docs_close::discard_unsaved(&m.state), Vec::<String>::new());
    assert_eq!(kept_files(&m).len(), 2);
    assert!(aside.exists() && other.exists());
    // The studio stayed open: the next stroke keeps both again. Then it closes, and the file says it was kept.
    let next = red(&m, v.doc_id, rect(8, 8, 2, 2)).unwrap();
    assert_eq!(next.unkept, None);
    docs_close::close(&m.state);
    release(&m.state, "tab");
    for _ in 0..2 {
        let v = open(&m.state, m.id, m.at, "tab").unwrap();
        let mut hows: Vec<(LeftHow, usize)> = v.kept.iter().map(|k| (k.how, k.steps)).collect();
        hows.sort_by_key(|h| h.1);
        assert_eq!(hows, [(LeftHow::Aside, 1), (LeftHow::Closed, 2)]);
        assert!(shown_now(&m).is_none());
        release(&m.state, "tab");
    }
    assert_eq!(std::fs::read(&aside).unwrap(), bytes);
    assert!(other.exists());
}

#[test]
fn a_change_list_that_cannot_be_read_is_said_in_the_document_and_nothing_goes_into_it_until_it_was()
{
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    let seen = seen(&m.state, m.id);
    red(&m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    stage(&m.state, v.doc_id, &seen).unwrap();
    red(&m, v.doc_id, rect(8, 8, 8, 4)).unwrap();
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
        (told.steps, told.done, told.changed, told.stale),
        (before.steps, before.done, before.changed, before.stale)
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
    assert!(red(&m, v.doc_id, rect(2, 2, 2, 2)).is_err());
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

/// The picture the document `doc` would write now.
fn file_now(m: &Made, doc: u64, name: &str) -> Vec<u8> {
    let target = m.out.join(name);
    save_as(&m.state, doc, &target).unwrap();
    std::fs::read(target).unwrap()
}

/// One stroke, the picture put into the change list, a second stroke; the document's file is then left as a studio
/// that stopped leaves it, or as one closed with "keep the steps" does, and the document is gone. Answers the
/// picture the list holds and the picture both strokes gave.
fn stopped_after_staging(m: &Made, closed: bool) -> (Vec<u8>, Vec<u8>) {
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    red(m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    let put = stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    assert_eq!(put.doc.unwrap().unkept, None);
    let staged = bytes_now(&m.state, m.id, m.at).unwrap();
    let after = red(m, v.doc_id, rect(8, 8, 8, 4)).unwrap();
    assert_eq!(after.unkept, None);
    assert!(after.changed);
    let was = file_now(m, v.doc_id, "was.dds");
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

/// The document opened anew on what the list holds is offered the strokes, takes them, and is as it was before the
/// stop.
fn back_as_before(m: &Made, at: usize, staged: &[u8], was: &[u8]) {
    assert_eq!(bytes_now(&m.state, m.id, at).unwrap(), staged);
    let v = open(&m.state, m.id, at, "tab").unwrap();
    let [offer] = &v.kept[..] else {
        panic!("one offer: {:?}", v.kept)
    };
    assert!(offer.fits, "{:?}", offer.why);
    assert_eq!((offer.steps, offer.done), (2, 2));
    let back = keep::bring_back(&m.state, v.doc_id, &offer.file).unwrap();
    assert_eq!((back.steps, back.done, back.changed), (2, 2, true));
    assert_eq!(back.unkept, None);
    assert!(
        back.notes[0].contains("as this document last put it there"),
        "{:?}",
        back.notes
    );
    assert_eq!(file_now(m, v.doc_id, "back.dds"), was);
    // The strokes stand on the file they began on: undone one by one they give the list's picture, then the first
    // file.
    let one = undo(&m.state, v.doc_id).unwrap();
    assert!(
        !one.changed,
        "the list holds the picture of the first stroke"
    );
    assert_eq!(file_now(m, v.doc_id, "one.dds"), staged);
    let none = undo(&m.state, v.doc_id).unwrap();
    assert_eq!(none.done, 0);
    assert_eq!(
        *(m.state.paint_docs())[&v.doc_id]
            .painted
            .original()
            .as_ref(),
        dds(Some(b"DXT1"), 32),
        "the document stands on the file the strokes began on"
    );
    redo(&m.state, v.doc_id).unwrap();
    redo(&m.state, v.doc_id).unwrap();
    // And the second stroke goes into the list as it would have before the stop.
    let put = stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    assert!(!put.doc.unwrap().changed);
    assert_eq!(bytes_now(&m.state, m.id, at).unwrap(), was);
    release(&m.state, "tab");
}

#[test]
fn strokes_made_after_the_picture_went_into_the_change_list_are_brought_back_after_a_stop() {
    let m = made();
    let (staged, was) = stopped_after_staging(&m, false);
    back_as_before(&m, m.at, &staged, &was);
}

#[test]
fn strokes_made_after_the_picture_went_into_the_change_list_are_brought_back_after_a_close_that_keeps_them()
 {
    let m = made();
    let (staged, was) = stopped_after_staging(&m, true);
    back_as_before(&m, m.at, &staged, &was);
}

#[test]
fn strokes_made_after_the_picture_went_into_the_change_list_are_brought_back_after_the_client_was_saved()
 {
    use super::super::changes_tests::AT;
    let m = made();
    let (staged, was) = stopped_after_staging(&m, false);
    let saved = crate::legacy::save::save(&m.state, m.id, &seen(&m.state, m.id), AT).unwrap();
    assert!(saved.saved, "{}", saved.message);
    back_as_before(&m, entry(&m.state, m.id, SKIN), &staged, &was);
}

#[test]
fn strokes_made_after_staging_are_not_brought_back_onto_a_picture_something_else_put_into_the_list()
{
    let m = made();
    stopped_after_staging(&m, false);
    let archive = m.state.archive(m.id).unwrap();
    let work = changes::work_of(&m.state, &archive).unwrap();
    {
        let _held = changes::hold(&work).unwrap();
        replace_in_list(&work, &archive, m.id, m.at, &dds(Some(b"DXT1"), 16)).unwrap();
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
    assert_eq!(view_of(&m, v.doc_id).steps, 0);
    assert_eq!(kept_files(&m).len(), 1, "refused, the kept strokes stay");
}

#[test]
fn a_look_that_works_again_does_not_refuse_the_next_stroke() {
    let m = made();
    let v = open(&m.state, m.id, m.at, "tab").unwrap();
    red(&m, v.doc_id, rect(0, 0, 4, 4)).unwrap();
    stage(&m.state, v.doc_id, &seen(&m.state, m.id)).unwrap();
    // The file the list holds goes missing, the document is told so, and the file is there again unchanged.
    let staged = m.state.staged_replacement(m.id, m.at).unwrap();
    let held = std::fs::read(&staged).unwrap();
    std::fs::remove_file(&staged).unwrap();
    assert!(looked(&m.state, m.id)[0].unchecked.is_some());
    std::fs::write(&staged, &held).unwrap();
    // The list holds what the document knew: the stroke is made, and the warning is gone.
    let made = red(&m, v.doc_id, rect(8, 8, 8, 4)).unwrap();
    assert_eq!((made.steps, made.done), (2, 2));
    assert!(made.unchecked.is_none() && !made.stale);
}

const BIG: &str = r"Item\big.dds";
const BIG_SIDE: u32 = 2048;

/// A client with a large picture and a small one, both open in documents: (the client, the large one's document,
/// the small one's).
fn two_pictures() -> (Made, u64, u64) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(
        &dir.path().join("EP6"),
        &[(SKIN, dds(None, 32)), (BIG, dds(None, BIG_SIDE))],
    );
    let id = open_client(&state, &sah).unwrap().id;
    let (at, big_at) = (entry(&state, id, SKIN), entry(&state, id, BIG));
    let big = open(&state, id, big_at, "big").unwrap().doc_id;
    let small = open(&state, id, at, "small").unwrap().doc_id;
    let out = dir.path().join("out");
    let m = Made {
        _dir: dir,
        out,
        sah,
        state,
        id,
        at,
    };
    (m, big, small)
}

#[test]
fn another_picture_answers_while_a_strokes_pixels_go_to_disk_and_the_strokes_keep_their_order() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    const LONG: Duration = Duration::from_secs(20);
    let (m, big, small) = two_pictures();
    let writer = m.state.paint_docs().get(&big).unwrap().keeper.writer();
    let (began, has_begun) = channel();
    let (go_on, may_go_on) = channel();
    writer.pause(began, may_go_on);
    let first_at = rect(0, 0, 64, 64);
    let second_at = rect(8, 8, 4, 4);
    std::thread::scope(|s| {
        // The first stroke of the large picture is made, and its write to disk is held where it began.
        let first = s.spawn(|| stroke(&m.state, big, first_at, &flat(first_at, RED)));
        has_begun.recv_timeout(LONG).expect("the write began");

        // Another picture is painted, undone and looked at meanwhile: none of it waits for that write.
        let (said, hears) = channel();
        let other = &m;
        s.spawn(move || {
            let m = other;
            let painted = red(m, small, rect(0, 0, 2, 2)).map(|v| (v.steps, v.done));
            let undone = undo(&m.state, small).map(|v| (v.steps, v.done));
            let _ = said.send((painted, undone));
        });
        let (painted, undone) = hears
            .recv_timeout(LONG)
            .expect("the other picture answers while the large one's pixels are being written");
        assert_eq!((painted.unwrap(), undone.unwrap()), ((1, 1), (1, 0)));
        assert!(
            !first.is_finished(),
            "the large stroke has not answered: it is not on disk yet"
        );
        // The large picture itself is drawn with its stroke already, and looked at, without waiting either.
        let archive = m.state.archive(m.id).unwrap();
        let big_at = entry(&m.state, m.id, BIG);
        assert!(shown(&m.state, &archive, m.id, big_at).is_some());
        assert_eq!(view_of(&m, big).steps, 1);

        // A second stroke of the large picture is made behind the first, and waits for the disk in its turn.
        let second =
            s.spawn(|| stroke(&m.state, big, second_at, &flat(second_at, [0, 0, 255, 255])));
        let made = std::time::Instant::now();
        while view_of(&m, big).steps < 2 {
            assert!(made.elapsed() < LONG, "the second stroke was made");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!first.is_finished() && !second.is_finished());

        go_on.send(()).unwrap();
        let (first, second) = (
            first.join().unwrap().unwrap(),
            second.join().unwrap().unwrap(),
        );
        assert_eq!((first.unkept, second.unkept), (None, None));
        // Each answers with the document as it is by then, and never with an older one after a newer.
        assert!(first.revision >= 1 && second.revision >= 2);
    });

    // On disk the strokes are whole and in the order they were made in, whichever command wrote them.
    let big_file = (kept_files(&m).into_iter())
        .find(|f| std::fs::metadata(f).unwrap().len() > 8_000)
        .unwrap();
    let left = crate::legacy::step_keep::read(&std::fs::read(big_file).unwrap()).unwrap();
    assert_eq!((left.steps.len(), left.done, left.torn), (2, 2, false));
    assert_eq!(left.steps[0].len(), 16 + first_at.pixels() * 4);
    assert_eq!(left.steps[1].len(), 16 + second_at.pixels() * 4);
    // A stroke that is refused puts nothing into the line and writes nothing.
    let before = kept_files(&m).len();
    assert!(red(&m, big, rect(BIG_SIDE, 0, 4, 4)).is_err());
    assert_eq!(kept_files(&m).len(), before);
    assert_eq!(view_of(&m, big).steps, 2);
}

/// How long a stroke over the whole large picture takes, and how long a stroke of the small picture, begun while
/// that one is being made, waits for its answer. Numbers for docs/PERFORMANCE.md; nothing is asserted on them.
#[test]
#[ignore = "a measurement, run by hand with --ignored --nocapture"]
fn a_large_stroke_and_a_small_one_beside_it_measured() {
    use std::time::{Duration, Instant};
    let (m, big, small) = two_pictures();
    let all = rect(0, 0, BIG_SIDE, BIG_SIDE);
    let (mut alone, mut beside, mut waited) = (Vec::new(), Vec::new(), Vec::new());
    // A picture keeps 256 MiB of pixels, before and after: three such strokes, then it starts over.
    for round in 0..3u8 {
        let pixels = flat(all, [round, 0, 255, 255]);
        let t = Instant::now();
        stroke(&m.state, big, all, &pixels).unwrap();
        alone.push(t.elapsed());
    }
    start_over(&m.state, big).unwrap();
    for round in 0..3u8 {
        let pixels = flat(all, [round, 255, 0, 255]);
        std::thread::scope(|s| {
            let large = s.spawn(|| {
                let t = Instant::now();
                stroke(&m.state, big, all, &pixels).unwrap();
                t.elapsed()
            });
            // The large stroke is under way when the small one is asked for.
            std::thread::sleep(Duration::from_millis(15));
            let t = Instant::now();
            red(&m, small, rect(u32::from(round) * 2, 0, 2, 2)).unwrap();
            waited.push(t.elapsed());
            beside.push(large.join().unwrap());
        });
    }
    let ms = |all: &mut Vec<Duration>| {
        all.sort();
        format!(
            "median {:.1} ms, worst {:.1} ms",
            all[all.len() / 2].as_secs_f64() * 1e3,
            all[all.len() - 1].as_secs_f64() * 1e3
        )
    };
    println!(
        "a stroke of {BIG_SIDE}x{BIG_SIDE} ({} MiB of pixels), alone: {}",
        (all.pixels() * 4) >> 20,
        ms(&mut alone)
    );
    println!(
        "the same with a small stroke beside it: {}",
        ms(&mut beside)
    );
    println!(
        "a 2x2 stroke of another picture begun 15 ms into it: {}",
        ms(&mut waited)
    );
}
