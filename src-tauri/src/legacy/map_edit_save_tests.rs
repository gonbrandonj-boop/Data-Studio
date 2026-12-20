//! A map save's steps, on both ways of saving: what was there is kept as `.orig` (once) and `.bak` (each time); a
//! file another program holds, a staged copy that fails its check (before the list names it, or read through the
//! list) and a save the program did not end each leave the file as it was and nothing beside it; and the edits of a
//! save that did not end are offered at the next start.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use studio_formats::crypto::sha256;
use studio_formats::error::FormatError;
use studio_formats::legacy::world_write::Form;

use super::left::{self, Running};
use super::{Op, Saving, edit_view, save};
use crate::legacy::changes::work_of;
use crate::legacy::changes_tests::kept;
use crate::legacy::map_edit_tests::{opened, set};
use crate::legacy::route::bytes_now;
use crate::legacy::route::tests::entry;
use crate::legacy::tables::{Part, stage_files_checked};
use crate::state::AppState;

const WLD: &str = r"world\0.wld";
const THERE: &[u8] = b"what was there";

/// The names in `dir`, in order; none when it is not there.
fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<_> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

fn work(state: &AppState, id: u64) -> PathBuf {
    work_of(state, &state.archive(id).unwrap()).unwrap()
}

fn moved(x: &str) -> Vec<Op> {
    vec![set("place0", 0, "x", x)]
}

/// A folder outside the client with a file `0.wld` that is no map.
fn out(dir: &Path) -> (PathBuf, PathBuf) {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let file = out.join("0.wld");
    std::fs::write(&file, THERE).unwrap();
    (out, file)
}

#[test]
fn a_save_as_over_a_file_keeps_the_orig_once_and_the_bak_each_time() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let (out, file) = out(dir.path());
    let go = |x: &str| {
        save(
            &state,
            id,
            at,
            &view.seen,
            &view.base,
            moved(x),
            Some(&file),
        )
        .unwrap()
    };
    let read = |name: &str| std::fs::read(out.join(name)).unwrap();

    let saved = go("5.5");
    assert_eq!(names(&out), ["0.wld", "0.wld.bak", "0.wld.orig"]);
    assert_eq!(read("0.wld.orig"), THERE);
    assert_eq!(read("0.wld.bak"), THERE);
    for words in ["0.wld.bak", "0.wld.orig", "made now", "opened once more"] {
        assert!(saved.message.contains(words), "{words}: {}", saved.message);
    }
    let first = read("0.wld");
    assert_ne!(first, THERE);

    let saved = go("6.5");
    assert_eq!(names(&out), ["0.wld", "0.wld.bak", "0.wld.orig"]);
    assert_eq!(read("0.wld.orig"), THERE, "made once, never written over");
    assert_eq!(read("0.wld.bak"), first, "the save before");
    assert!(
        saved.message.contains("made by an earlier save"),
        "{}",
        saved.message
    );
    assert_ne!(read("0.wld"), first);

    // The same save again writes nothing, so the .bak is not lost to it.
    let saved = go("6.5");
    assert!(
        saved.message.contains("not written again"),
        "{}",
        saved.message
    );
    assert_eq!(read("0.wld.bak"), first);
    // No save is left running, and the client's list was not touched.
    assert!(names(&work(&state, id).join("map-saves")).is_empty());
    assert!(kept(&state, id).changes.is_empty());
}

#[test]
fn a_save_into_the_change_list_keeps_the_orig_and_the_bak_in_the_work_folder() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let own = bytes_now(&state, id, at).unwrap();
    let backups = work(&state, id).join("map-backups");
    let go = |x: &str| {
        let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
        save(&state, id, at, &view.seen, &view.base, moved(x), None).unwrap()
    };

    let saved = go("5.5");
    let kept_as = names(&backups);
    assert_eq!(kept_as.len(), 2, "{kept_as:?}");
    assert!(kept_as[0].ends_with("-0.wld.bak") && kept_as[1].ends_with("-0.wld.orig"));
    let read = |n: usize| std::fs::read(backups.join(&kept_as[n])).unwrap();
    assert_eq!(read(0), own);
    assert_eq!(read(1), own);
    for words in [
        &kept_as[0][..],
        &kept_as[1][..],
        "made now",
        "once more through the list",
    ] {
        assert!(saved.message.contains(words), "{words}: {}", saved.message);
    }
    let first = bytes_now(&state, id, at).unwrap();
    assert_ne!(first, own);

    let saved = go("6.5");
    assert_eq!(names(&backups), kept_as);
    assert_eq!(read(1), own, "the client's own file, made once");
    assert_eq!(read(0), first, "the save before");
    assert!(
        saved.message.contains("made by an earlier save"),
        "{}",
        saved.message
    );
    assert!(names(&work(&state, id).join("map-saves")).is_empty());
}

#[test]
fn a_kept_version_put_back_keeps_the_orig_and_the_bak_and_one_that_is_no_map_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let own = bytes_now(&state, id, at).unwrap();
    let backups = work(&state, id).join("map-backups");
    // A save of the map: the list gives the saved map now, and that save made the .orig.
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    save(&state, id, at, &view.seen, &view.base, moved("5.5"), None).unwrap();
    let saved = bytes_now(&state, id, at).unwrap();
    let kept_as = names(&backups);
    let read = |n: usize| std::fs::read(backups.join(&kept_as[n])).unwrap();
    assert_eq!((read(0), read(1)), (own.clone(), own.clone()));
    let part = |bytes: &[u8]| Part {
        entry: at,
        was: sha256(&saved),
        bytes: bytes.to_vec(),
    };

    // A kept version that does not read as a map: refused before anything is kept or staged.
    let why = super::stage_kept(&state, id, part(b"FLD"), &saved).unwrap_err();
    assert!(
        why.message.contains("does not read as the map it is")
            && why.message.contains("Nothing was changed"),
        "{}",
        why.message
    );
    assert_eq!(bytes_now(&state, id, at).unwrap(), saved);
    assert_eq!(read(0), own, "the .bak is the one the save made");

    // The map as the client has it, put back over the saved one: the .bak is what the list held, the .orig stays.
    let (changes, words) = super::stage_kept(&state, id, part(&own), &saved).unwrap();
    assert!(changes.is_some());
    assert_eq!(bytes_now(&state, id, at).unwrap(), own);
    assert_eq!(names(&backups), kept_as);
    assert_eq!(read(0), saved, "what the list held before it was put back");
    assert_eq!(read(1), own, "made once, never written over");
    for wanted in [&kept_as[0][..], &kept_as[1][..], "made by an earlier save"] {
        assert!(words.contains(wanted), "{wanted}: {words}");
    }

    // The list moved on since the version was read: nothing is staged, and the .bak goes back to what it held.
    let stale = Part {
        entry: at,
        was: sha256(&saved),
        bytes: saved.clone(),
    };
    assert!(super::stage_kept(&state, id, stale, &own).is_err());
    assert_eq!(bytes_now(&state, id, at).unwrap(), own);
    assert_eq!(read(0), saved, "the backup made for it was taken back");
}

#[test]
fn a_staged_copy_that_fails_its_check_stages_nothing_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let before = bytes_now(&state, id, at).unwrap();
    let part = || Part {
        entry: at,
        was: sha256(&before),
        bytes: b"FLD".to_vec(),
    };
    let form = Form::World { episode8: false };
    let seen = std::cell::Cell::new(0);
    let first = |entry: usize, back: &[u8]| {
        assert_eq!((entry, back), (at, &b"FLD"[..]), "the copy as read again");
        seen.set(seen.get() + 1);
        super::reads(form, back)
    };
    let why = stage_files_checked(&state, id, vec![part()], Some(&first)).unwrap_err();
    assert_eq!(seen.get(), 1, "{}", why.message);
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(bytes_now(&state, id, at).unwrap(), before);
    assert!(names(&work(&state, id).join("changes")).is_empty());
    // One that passes under its temporary name and fails once it has its name goes too.
    let second = |_: usize, _: &[u8]| {
        seen.set(seen.get() + 1);
        match seen.get() {
            2 => Ok(()),
            _ => Err(FormatError::invalid("not a map")),
        }
    };
    let why = stage_files_checked(&state, id, vec![part()], Some(&second)).unwrap_err();
    assert!(why.message.contains("not a map"), "{}", why.message);
    assert!(kept(&state, id).changes.is_empty());
    assert!(names(&work(&state, id).join("changes")).is_empty());
}

#[test]
fn a_staged_copy_that_fails_read_through_the_list_leaves_the_list_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    // A save of the map is in the list already: the next one would take its place.
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    save(&state, id, at, &view.seen, &view.base, moved("5.5"), None).unwrap();
    let earlier = bytes_now(&state, id, at).unwrap();
    let copies = work(&state, id).join("changes");
    let (list, files) = (kept(&state, id).changes.len(), names(&copies));
    assert_eq!((list, files.len()), (1, 1));
    // The new copy passes under its temporary name and under its own, and fails once the list names it.
    let seen = std::cell::Cell::new(0);
    let third = |_: usize, _: &[u8]| {
        seen.set(seen.get() + 1);
        match seen.get() {
            3 => Err(FormatError::invalid("not a map")),
            _ => Ok(()),
        }
    };
    let part = Part {
        entry: at,
        was: sha256(&earlier),
        bytes: b"FLD".to_vec(),
    };
    let why = stage_files_checked(&state, id, vec![part], Some(&third)).unwrap_err();
    for words in [
        "read again through the change list: not a map",
        "The change list is as it was before: nothing was staged.",
    ] {
        assert!(why.message.contains(words), "{words}: {}", why.message);
    }
    assert_eq!(seen.get(), 3);
    // The earlier save is the list's still, with its copy, and the new copy is gone.
    assert_eq!(kept(&state, id).changes.len(), 1);
    assert_eq!(names(&copies), files);
    assert_eq!(bytes_now(&state, id, at).unwrap(), earlier);
}

#[test]
fn a_save_into_the_change_list_that_stages_nothing_takes_its_backups_back() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let work = work(&state, id);
    // The list's next copy cannot take its name: a folder has it.
    std::fs::create_dir_all(work.join("changes").join("0.copy")).unwrap();
    let why = save(&state, id, at, &view.seen, &view.base, moved("5.5"), None).unwrap_err();
    assert!(
        why.message.ends_with("The edits are still here."),
        "{}",
        why.message
    );
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(names(&work.join("changes")), ["0.copy"]);
    assert!(names(&work.join("map-backups")).is_empty());
    assert!(names(&work.join("map-saves")).is_empty());
}

/// Windows refuses a rename over a file another program has open.
#[cfg(windows)]
#[test]
fn a_save_as_over_a_file_another_program_holds_changes_nothing_and_says_so() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let view = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let (out, file) = out(dir.path());
    let go = || {
        save(
            &state,
            id,
            at,
            &view.seen,
            &view.base,
            moved("5.5"),
            Some(&file),
        )
    };
    let held = (std::fs::OpenOptions::new().read(true).share_mode(1))
        .open(&file)
        .unwrap();
    let why = go().unwrap_err();
    for words in [
        "was not saved to",
        "5 tries were made",
        "is as it was, and the edits are still here",
    ] {
        assert!(why.message.contains(words), "{words}: {}", why.message);
    }
    assert_eq!(std::fs::read(&file).unwrap(), THERE);
    assert_eq!(names(&out), ["0.wld"]);
    assert!(names(&work(&state, id).join("map-saves")).is_empty());
    // Let go, the same save goes through.
    drop(held);
    go().unwrap();
    assert_eq!(names(&out), ["0.wld", "0.wld.bak", "0.wld.orig"]);
}

#[test]
fn a_save_the_program_did_not_end_leaves_its_edits_and_the_next_start_offers_them() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path());
    let at = entry(&state, id, WLD);
    let title = state.archive(id).unwrap().pack.display_name(at);
    // An edit is read on the file it was made on: that reading fills what its row held.
    let read = edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    let view = edit_view(&state, id, at, Some(&read.base), moved("5.5"), None).unwrap();
    assert_eq!(view.ops.len(), 1);
    let (out, file) = out(dir.path());
    let work = work(&state, id);
    let saves = work.join("map-saves");
    let asked = |forget| left::left_of(&state, id, (at, None), forget).unwrap();
    assert!(asked(false).is_none());

    // As a program that stopped between the temporary file and the rename leaves a Save as: the edits kept, half a
    // file under the temporary name, the file itself as it was.
    let stop = |target: Option<&Path>, bytes: &[u8]| {
        let running =
            Running::start(&work, (&title, &view.base), &view.ops, target, bytes).unwrap();
        std::mem::forget(running);
    };
    stop(Some(&file), b"the new map");
    std::fs::write(out.join("0.wld.Ab3xZ9.saving"), b"the n").unwrap();
    assert_eq!(names(&saves).len(), 1);
    // While a save runs for the client, what is kept is that save's: nothing is said of it, nothing removed.
    {
        let _runs = Saving::start(&state.archive(id).unwrap().canonical).unwrap();
        assert!(asked(false).is_none());
        let why = left::left_of(&state, id, (at, None), true).unwrap_err();
        assert!(why.message.contains("A save is running"), "{}", why.message);
        assert_eq!(names(&saves).len(), 1);
        assert_eq!(names(&out).len(), 2, "the temporary file is that save's");
    }
    // A save meanwhile does not write over the kept edits, and writes nothing.
    let go = |target| save(&state, id, at, &view.seen, &view.base, moved("7.5"), target);
    for target in [Some(&*file), None] {
        let why = go(target).unwrap_err();
        assert!(
            why.message.contains("bring them back or drop them"),
            "{}",
            why.message
        );
    }
    assert_eq!(std::fs::read(&file).unwrap(), THERE);
    assert!(kept(&state, id).changes.is_empty());

    // The next start: the file is whole and as it was, what the save left beside it goes, the edits are offered.
    let left = asked(false).unwrap();
    assert_eq!(
        (left.ops.clone(), &left.base, &left.title),
        (view.ops.clone(), &view.base, &title)
    );
    for words in [
        "does not hold the saved map",
        "was removed",
        "The 1 edit of that save was kept",
    ] {
        assert!(left.words.contains(words), "{words}: {}", left.words);
    }
    assert_eq!(std::fs::read(&file).unwrap(), THERE);
    assert_eq!(names(&out), ["0.wld"]);
    // Brought back, they are the tab's edits again.
    let back = edit_view(&state, id, at, Some(&left.base), left.ops, None).unwrap();
    assert!(back.changed && back.ops == view.ops);
    // Asked again they are still offered; dropped, they are gone and a save runs again.
    assert!(asked(false).is_some());
    assert!(asked(true).is_none() && asked(false).is_none());
    assert!(names(&saves).is_empty());
    go(Some(&file)).unwrap();
    assert!(names(&saves).is_empty());

    // One that stopped after the rename: the file holds the saved map, and the words say so.
    let saved = std::fs::read(&file).unwrap();
    stop(Some(&file), &saved);
    assert!(
        asked(false)
            .unwrap()
            .words
            .contains("holds the saved map whole")
    );
    asked(true);
    // A save into the change list that stopped before the list named its copy.
    stop(None, b"the new map");
    let left = asked(false).unwrap();
    assert!(
        left.words.contains("that save staged nothing"),
        "{}",
        left.words
    );
    assert_eq!(left.ops, view.ops);
    asked(true);
    // Kept edits that do not read are said, never brought back as something else.
    std::fs::create_dir_all(&saves).unwrap();
    stop(None, b"the new map");
    let kept_file = saves.join(&names(&saves)[0]);
    std::fs::write(&kept_file, b"{ half").unwrap();
    let left = asked(false).unwrap();
    assert!(
        left.ops.is_empty() && left.words.contains("does not read"),
        "{}",
        left.words
    );
    asked(true);
    assert!(names(&saves).is_empty());
    // The very edits that are kept, saved again, are that save's: it runs, and they are kept no longer.
    stop(Some(&file), b"the new map");
    let again = save(
        &state,
        id,
        at,
        &view.seen,
        &view.base,
        view.ops.clone(),
        Some(&file),
    );
    again.unwrap();
    assert!(names(&saves).is_empty());
}

#[test]
fn a_copy_into_a_chosen_folder_never_takes_a_files_place() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("18.wld");
    assert!(super::refuse_taken(&target).is_ok());
    std::fs::write(&target, b"kept").unwrap();
    let why = super::refuse_taken(&target).unwrap_err();
    assert!(why.message.contains("is there already"), "{}", why.message);
    assert_eq!(std::fs::read(&target).unwrap(), b"kept");
}
