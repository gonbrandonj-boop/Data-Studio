//! With the fake starter: at close only the copy's own file goes, and only while
//! it holds what the studio wrote or put back, never through a link, and its folder only when nothing else is in it;
//! Cancel never lets a changed copy go; only documents open with their own program; a changed copy
//! waits through a reload and a restart; the bytes put back are the bytes offered, read once; a copy of a
//! shadowed name goes back to its own file; Windows' other device names are refused. A
//! copy put back goes at close only while its Replace is still staged; `.xml` opens only with Open with; a
//! copy missing at close keeps its note.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::changes::{delete, undo};
use super::changes_tests::{AT, Opened, kept};
use super::import::{COPY_HOOK, replace};
use super::outside::{How, Outside, clear, decline, disk_name, offers, open, take};
use super::outside_tests::{Starts, copy_of, copy_with, offered, opened, refusal, replaced};
use super::route::bytes_now;
use super::route::tests::{client_of, entry, state};
use super::save::save;
use crate::commands::legacy_open::open as open_client;
use crate::state::AppState;

fn seen(state: &AppState, id: u64) -> String {
    let archive = state.archive(id).unwrap();
    hex::encode(archive.pack.client().index_sha256())
}

/// A file saved beside the copy (a Save as, an editor's own format) stays at close, and so does the folder; the
/// copy's own file, as the studio wrote it, goes.
#[test]
fn clearing_keeps_every_other_file_in_a_copys_folder() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    let beside = file.with_file_name("readme (fixed).txt");
    std::fs::write(&beside, b"saved as, beside the copy").unwrap();
    clear(&o.state, &outside);
    assert_eq!(
        std::fs::read(&beside).unwrap(),
        b"saved as, beside the copy"
    );
    assert!(!file.exists(), "the copy as the studio wrote it goes");
    assert!(beside.parent().unwrap().is_dir());
}

/// A copy's folder that became a junction to another folder is never followed: the file there stays, though it
/// has the copy's name and bytes, and so does the junction.
#[cfg(windows)]
#[test]
fn clearing_never_follows_a_junction() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    let folder = file.parent().unwrap().to_path_buf();
    std::fs::remove_file(&file).unwrap();
    std::fs::remove_dir(&folder).unwrap();
    let elsewhere = o.dir.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("readme.txt"), b"hello").unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&folder)
        .arg(&elsewhere)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
    clear(&o.state, &outside);
    assert_eq!(
        std::fs::read(elsewhere.join("readme.txt")).unwrap(),
        b"hello"
    );
    assert!(std::fs::symlink_metadata(&folder).is_ok());
}

/// Cancel (Escape, the backdrop and ✕ answer the same) changes nothing: the changed copy stays at close.
#[test]
fn a_cancelled_copy_is_kept_at_close() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    std::fs::write(&file, b"typed outside, then Escape").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    decline(&outside, offer.n, &offer.sha256, false).unwrap();
    clear(&o.state, &outside);
    assert_eq!(std::fs::read(&file).unwrap(), b"typed outside, then Escape");
}

/// Only text, pictures and sounds open with Windows' own program. Every other kind, and a name with no kind, opens
/// only with Open with, where the user picks the program; refused, nothing is made or started.
#[test]
fn only_documents_open_with_their_own_program() {
    let runs = [
        "x.py",
        "x.pyw",
        "x.chm",
        "x.msu",
        "x.application",
        "x.xll",
        "x.theme",
        "x.exe",
        "x.bat",
        "x.lnk",
        "x.ps1",
        "noext",
        "x.txt.exe",
        "x.xml",
    ];
    let documents = ["x.txt", "x.INI", "x.dds", "x.png", "x.wav"];
    let files: Vec<(&str, Vec<u8>)> = (runs.iter().chain(&documents))
        .map(|n| (*n, b"bytes".to_vec()))
        .collect();
    let dir = tempfile::tempdir().unwrap();
    let sah = client_of(&dir.path().join("EP"), &[("t", files)]);
    let state = state(&dir.path().join("profile"));
    let id = open_client(&state, &sah).unwrap().id;
    let seen = seen(&state, id);
    let root = dir.path().join("temp").join("open");
    let outside = Outside::at(root.clone());
    let at = |name: &str| entry(&state, id, &format!(r"t\{name}"));
    let starts = Starts::default();
    for name in runs {
        let why = refusal(open(
            &state,
            &outside,
            id,
            &seen,
            at(name),
            How::Own,
            &starts.start(),
        ));
        assert!(why.contains("Open with"), "{name}: {why}");
        assert!(why.contains("Nothing was opened"), "{name}: {why}");
    }
    assert!(starts.asked().is_empty(), "never the default verb");
    assert!(!root.exists() || std::fs::read_dir(&root).unwrap().next().is_none());
    for name in runs {
        let file = open(
            &state,
            &outside,
            id,
            &seen,
            at(name),
            How::OpenWith,
            &starts.start(),
        )
        .unwrap();
        assert_eq!(starts.asked().last(), Some(&(file, How::OpenWith)));
    }
    for name in documents {
        let file = open(
            &state,
            &outside,
            id,
            &seen,
            at(name),
            How::Own,
            &starts.start(),
        )
        .unwrap();
        assert_eq!(starts.asked().last(), Some(&(file, How::Own)));
    }
}

/// After a reload, the page's first look asks again about every changed copy: one whose question the reload took
/// away, and one cancelled before it. Never two offers for one copy.
#[test]
fn a_reload_asks_again_about_every_waiting_copy() {
    let (o, outside) = opened();
    let asked = copy_of(&o, &outside, 0);
    let cancelled = copy_of(&o, &outside, 1);
    std::fs::write(&asked, b"asked, then the page reloaded").unwrap();
    std::fs::write(&cancelled, b"cancelled").unwrap();
    let first = offered(&o.state, &outside);
    assert_eq!(first.len(), 2);
    decline(&outside, first[1].n, &first[1].sha256, false).unwrap();
    assert!(offered(&o.state, &outside).is_empty());

    let fresh = offers(&o.state, &outside, true).unwrap();
    let files: Vec<_> = fresh.offers.iter().map(|x| x.file.clone()).collect();
    assert_eq!(files, vec![asked, cancelled]);
    assert!(fresh.waiting.is_empty());
    assert!(
        offered(&o.state, &outside).is_empty(),
        "never two offers for one copy"
    );
    assert!(o.texts().is_empty(), "nothing changed meanwhile");
}

/// A changed copy kept at close, or left by a studio that ended without closing, waits for the next start: named
/// there while its client is not open, offered once it is, and put back into it. A studio still running keeps its own
/// copies: another one started meanwhile does not take them.
#[test]
fn a_changed_copy_waits_through_a_restart() {
    let o = Opened::new(false);
    let root = o.dir.path().join("temp").join("open");
    let outside = Outside::at(root.clone());
    let typed = copy_of(&o, &outside, 0);
    let untouched = copy_of(&o, &outside, 1);
    std::fs::write(&typed, b"typed, then the studio closed").unwrap();
    if cfg!(windows) {
        let other = Outside::at(root.clone());
        let theirs = offers(&o.state, &other, true).unwrap();
        assert!(theirs.offers.is_empty() && theirs.waiting.is_empty());
        clear(&o.state, &other);
    }
    clear(&o.state, &outside);
    assert_eq!(
        std::fs::read(&typed).unwrap(),
        b"typed, then the studio closed"
    );
    assert!(!untouched.exists());

    // The next start: no client open yet.
    let Opened {
        dir, sah, state, ..
    } = o;
    drop(state);
    let state = state_at(dir.path());
    let outside = Outside::at(root.clone());
    let first = offers(&state, &outside, true).unwrap();
    assert!(first.offers.is_empty());
    assert_eq!(first.waiting.len(), 1);
    assert_eq!(first.waiting[0].file, typed);
    assert_eq!(first.waiting[0].name, r"Data\readme.txt");
    assert_eq!(first.waiting[0].client, sah.parent().unwrap());

    let id = open_client(&state, &sah).unwrap().id;
    let offer = offered(&state, &outside).remove(0);
    assert_eq!((offer.archive_id, offer.file.clone()), (id, typed.clone()));
    take(&state, &outside, offer.n, &offer.sha256).unwrap();
    assert_eq!(
        replaced(&state, id, 0),
        vec![b"typed, then the studio closed".to_vec()]
    );

    // Typed again, then the studio ended without closing.
    std::fs::write(&typed, b"typed again, then a crash").unwrap();
    drop(outside);
    let outside = Outside::at(root.clone());
    let again = offers(&state, &outside, true).unwrap().offers;
    assert_eq!(again.len(), 1);
    take(&state, &outside, again[0].n, &again[0].sha256).unwrap();
    assert_eq!(
        replaced(&state, id, 0),
        vec![b"typed again, then a crash".to_vec()]
    );
    clear(&state, &outside);
    assert!(!typed.exists(), "put back, the copy goes at close");
}

fn state_at(dir: &Path) -> AppState {
    state(&dir.join("profile"))
}

/// What is staged is the bytes offered and checked, read once: a save outside while they are being staged is not
/// staged with them, and is offered in its turn.
#[test]
fn the_bytes_put_back_are_the_bytes_offered() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    std::fs::write(&file, b"offered").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    let late = file.clone();
    COPY_HOOK.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::write(&late, b"saved while it was staged").unwrap();
        }));
    });
    let taken = take(&o.state, &outside, offer.n, &offer.sha256);
    COPY_HOOK.with(|hook| *hook.borrow_mut() = None);
    taken.unwrap();
    assert_eq!(replaced(&o.state, o.id, 0), vec![b"offered".to_vec()]);
    let next = offered(&o.state, &outside);
    assert_eq!(next.len(), 1, "the later save is offered in its turn");
    assert_eq!(next[0].size, b"saved while it was staged".len() as u64);
}

/// A copy of a name the game reads another file for (A.dg, shadowed by a.dg after it) goes back to its own file
/// after a save numbers the files anew, never onto its twin.
#[test]
fn a_shadowed_copy_goes_back_to_its_own_file() {
    let (o, outside) = opened();
    let file = copy_with(&o, &outside, 5, How::OpenWith);
    assert_eq!(std::fs::read(&file).unwrap(), b"OLD");
    delete(&o.state, o.id, &o.seen(), &[2], &[]).unwrap();
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    std::fs::write(&file, b"OLD, edited outside").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    take(&o.state, &outside, offer.n, &offer.sha256).unwrap();
    assert_eq!(
        replaced(&o.state, o.id, 4),
        vec![b"OLD, edited outside".to_vec()]
    );
    assert_eq!(bytes_now(&o.state, o.id, 5).unwrap(), b"NEW");
}

/// Windows' other device names (CONIN$, CONOUT$, COM¹-³ and LPT¹-³, whatever the case or kind) are refused in words.
#[test]
fn every_device_name_is_refused() {
    for raw in [
        b"t\\CONIN$.txt".as_slice(),
        b"t\\conout$",
        b"t\\COM\xb9.txt",
        b"t\\lpt\xb3.dds",
    ] {
        let why = refusal(disk_name(raw, "the file"));
        assert!(why.contains("Nothing was opened"), "{why}");
    }
    assert_eq!(disk_name(b"t\\COM10.txt", "the file").unwrap(), "COM10.txt");
}

/// Put back, then undone in the studio, the copy holds the user's edit alone: it stays at close, and the
/// next start offers it again, as a change from what the studio shows now, so it goes back.
#[test]
fn a_copy_whose_put_back_was_undone_is_kept_and_offered_again() {
    let (o, outside) = opened();
    let file = put_back(&o, &outside);
    let change = kept(&o.state, o.id).changes.last().unwrap().id;
    undo(&o.state, o.id, change).unwrap();
    clear(&o.state, &outside);
    assert_eq!(std::fs::read(&file).unwrap(), b"edited outside");

    let again = Outside::at(o.dir.path().join("temp").join("open"));
    let offer = offers(&o.state, &again, true).unwrap().offers.remove(0);
    assert_eq!(offer.file, file);
    take(&o.state, &again, offer.n, &offer.sha256).unwrap();
    assert_eq!(bytes_now(&o.state, o.id, 0).unwrap(), b"edited outside");
}

/// Put back, then replaced again in the studio from another file, the copy stays at close and is offered
/// again at the next start.
#[test]
fn a_copy_whose_put_back_was_replaced_is_kept() {
    let (o, outside) = opened();
    let file = put_back(&o, &outside);
    let other = o.file("other.txt", b"another file");
    replace(&o.state, o.id, &o.seen(), 0, &other).unwrap();
    clear(&o.state, &outside);
    assert_eq!(std::fs::read(&file).unwrap(), b"edited outside");

    let again = Outside::at(o.dir.path().join("temp").join("open"));
    let offer = offers(&o.state, &again, true).unwrap().offers.remove(0);
    assert_eq!(offer.file, file);
}

/// Put back and still staged, the copy goes at close: the change list holds its bytes.
#[test]
fn a_copy_put_back_and_still_staged_goes_at_close() {
    let (o, outside) = opened();
    let file = put_back(&o, &outside);
    clear(&o.state, &outside);
    assert!(!file.exists());
    assert!(
        !o.dir
            .path()
            .join("temp")
            .join("open")
            .join("1.json")
            .exists()
    );
}

/// Put back, then saved into the client, the copy stays that close (its Replace is no longer staged), is not
/// asked about (it holds what the client has), and goes at the next close.
#[test]
fn a_copy_put_back_then_saved_goes_at_the_next_close() {
    let (o, outside) = opened();
    let file = put_back(&o, &outside);
    assert!(save(&o.state, o.id, &o.seen(), AT).unwrap().saved);
    clear(&o.state, &outside);
    assert_eq!(std::fs::read(&file).unwrap(), b"edited outside");

    let again = Outside::at(o.dir.path().join("temp").join("open"));
    let next = offers(&o.state, &again, true).unwrap();
    assert!(next.offers.is_empty() && next.waiting.is_empty());
    clear(&o.state, &again);
    assert!(!file.exists());
}

/// Entry 0's copy, edited outside and put back.
fn put_back(o: &Opened, outside: &Outside) -> std::path::PathBuf {
    let file = copy_of(o, outside, 0);
    std::fs::write(&file, b"edited outside").unwrap();
    let offer = offered(&o.state, outside).remove(0);
    take(&o.state, outside, offer.n, &offer.sha256).unwrap();
    assert_eq!(
        replaced(&o.state, o.id, 0),
        vec![b"edited outside".to_vec()]
    );
    file
}

/// A copy missing at close (an editor saving through a file of its own beside it) keeps its note: back and
/// changed, the next start offers it.
#[test]
fn a_copy_missing_at_close_keeps_its_note() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    let saving = file.with_file_name("readme.txt.saving");
    std::fs::rename(&file, &saving).unwrap();
    clear(&o.state, &outside);
    std::fs::write(&saving, b"saved by the editor").unwrap();
    std::fs::rename(&saving, &file).unwrap();

    let again = Outside::at(o.dir.path().join("temp").join("open"));
    let offer = offers(&o.state, &again, true).unwrap().offers;
    assert_eq!(offer.len(), 1);
    assert_eq!(offer[0].file, file);
}

/// A refusal names the copy and says it may be deleted there by hand.
#[test]
fn a_refusal_says_the_copy_may_be_deleted_by_hand() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    std::fs::write(&file, b"edited outside").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    let other = o.file("other.txt", b"another file");
    replace(&o.state, o.id, &o.seen(), 0, &other).unwrap();
    let why = refusal(take(&o.state, &outside, offer.n, &offer.sha256));
    assert!(why.contains(&file.display().to_string()), "{why}");
    assert!(
        why.contains("delete it there if you no longer want it"),
        "{why}"
    );
}

/// `<dir>\made-up\Keys\readme.txt`, a made-up file in key material by its folder's name,
/// holding `bytes`; its folder.
#[cfg(windows)]
fn made_up_key_folder(dir: &Path, bytes: &[u8]) -> std::path::PathBuf {
    let keys = dir.join("made-up").join("Keys");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(keys.join("readme.txt"), bytes).unwrap();
    keys
}

/// `file`'s folder swapped for a junction to `to` (the copy's own file and folder gone first).
#[cfg(windows)]
fn swap_folder(file: &Path, to: &Path) {
    let folder = file.parent().unwrap();
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(folder).unwrap();
    super::build_guard_tests::junction(folder, to);
}

/// A copy whose folder became a junction into key material, or whose file became a hard link to a key, is never
/// read: nothing is offered (so nothing can be staged), and the made-up key stays as it was. A link to a file needs a
/// right this PC does not give; it is refused by the same check of the file itself.
#[cfg(windows)]
#[test]
fn a_copy_swapped_for_a_link_to_key_material_is_never_offered() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    let keys = made_up_key_folder(o.dir.path(), b"made-up key bytes");
    swap_folder(&file, &keys);
    let now = offers(&o.state, &outside, false).unwrap();
    assert!(now.offers.is_empty() && now.waiting.is_empty());

    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    let key = o.dir.path().join("made-up").join("archive.key");
    std::fs::create_dir_all(key.parent().unwrap()).unwrap();
    std::fs::write(&key, b"made-up key bytes").unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::hard_link(&key, &file).unwrap();
    let now = offers(&o.state, &outside, false).unwrap();
    assert!(now.offers.is_empty() && now.waiting.is_empty());
    assert_eq!(std::fs::read(&key).unwrap(), b"made-up key bytes");
}

/// A copy offered, then swapped for a junction into key material holding the very bytes offered, is refused at the
/// yes in words that name the copy, never where it leads: nothing is staged.
#[cfg(windows)]
#[test]
fn a_copy_swapped_for_a_link_after_its_offer_is_never_staged() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    std::fs::write(&file, b"edited outside").unwrap();
    let offer = offered(&o.state, &outside).remove(0);
    let keys = made_up_key_folder(o.dir.path(), b"edited outside");
    swap_folder(&file, &keys);
    let why = refusal(take(&o.state, &outside, offer.n, &offer.sha256));
    assert!(why.contains("nothing was staged"), "{why}");
    assert!(why.contains(&file.display().to_string()), "{why}");
    assert!(!why.contains("Keys") && !why.contains("made-up"), "{why}");
    assert!(replaced(&o.state, o.id, 0).is_empty());
}

/// A copy swapped for a hard link to key material that holds the very bytes the studio
/// wrote is not read at close, so not taken for the studio's own copy: it is kept, and the made-up key stays as it was.
#[cfg(windows)]
#[test]
fn a_copy_swapped_for_a_hard_link_to_key_material_is_kept_at_close() {
    let (o, outside) = opened();
    let file = copy_of(&o, &outside, 0);
    let written = std::fs::read(&file).unwrap();
    let key = o.dir.path().join("made-up").join("archive.key");
    std::fs::create_dir_all(key.parent().unwrap()).unwrap();
    std::fs::write(&key, &written).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::hard_link(&key, &file).unwrap();
    clear(&o.state, &outside);
    assert!(
        file.exists(),
        "a link to a key was taken for the studio's copy"
    );
    assert_eq!(std::fs::read(&key).unwrap(), written);
}
