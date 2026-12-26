//! Steps kept on disk: written as they are made, read back as far as they are whole, and offered only when no
//! studio holds them.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::File;
use std::path::{Path, PathBuf};

use super::*;

const BASE: [u8; 32] = [7; 32];

fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = read.flatten().map(|f| f.path()).collect();
    out.sort();
    out
}

fn whole(steps: &[&[u8]], done: usize) -> Whole {
    Whole {
        steps: steps.iter().map(|s| s.to_vec()).collect(),
        done,
    }
}

/// Three steps, the second undone and another made in its place, then one undone: the file a studio would leave.
fn kept(dir: &Path) -> (Keeper, PathBuf) {
    let mut k = Keeper::at(dir.to_path_buf(), "abc", "clip");
    assert!(files(dir).is_empty(), "no step, no file");
    k.step(b"one", &BASE, || whole(&[b"one"], 1));
    k.step(b"two", &BASE, || unreachable!("the file is there"));
    k.done(1, &BASE, || unreachable!("the file is there"));
    k.step(b"three", &BASE, || unreachable!("the file is there"));
    k.done(1, &BASE, || unreachable!("the file is there"));
    assert_eq!(k.unkept(), None);
    let [own] = &files(dir)[..] else {
        panic!("one file")
    };
    (k, own.clone())
}

/// What a studio that stopped leaves: the file's bytes less `cut`, under another name, held by nobody.
fn left_of(own: &Path, cut: usize) -> PathBuf {
    let bytes = std::fs::read(own).unwrap();
    let left = own.with_file_name("abc-1-1-0.shsteps");
    std::fs::write(&left, &bytes[..bytes.len() - cut]).unwrap();
    left
}

#[test]
fn steps_are_written_as_they_are_made_and_read_back_with_how_many_are_in_effect() {
    let dir = tempfile::tempdir().unwrap();
    let (k, own) = kept(dir.path());
    let read = read(&std::fs::read(&own).unwrap()).unwrap();
    assert_eq!(read.steps, [b"one".to_vec(), b"three".to_vec()]);
    assert_eq!((read.done, read.torn), (1, false));
    assert_eq!(read.head.what, "clip");
    assert_eq!(read.head.base, hex::encode(BASE));
    // Its own file, held, is not offered; the one a stopped studio left is, and only for the file it began on.
    assert!(found(&k, &BASE).is_empty());
    let left = left_of(&own, 0);
    let offered = found(&k, &BASE);
    assert_eq!(offered.len(), 1);
    assert_eq!(
        (
            offered[0].steps,
            offered[0].done,
            offered[0].fits,
            offered[0].torn
        ),
        (2, 1, true, false)
    );
    let other = found(&k, &[8; 32]);
    assert!(!other[0].fits);
    assert!(other[0].why.as_deref().unwrap().contains("another file"));
    let picture = Keeper::at(dir.path().to_path_buf(), "abc", "picture");
    assert!(
        found(&picture, &BASE)[0]
            .why
            .as_deref()
            .unwrap()
            .contains("of a clip")
    );
    // Taken only by a name that was told, and only for the file it began on.
    let name = offered[0].file.clone();
    assert!(take(&k, &offered, "abc-9-9-9.shsteps", &BASE).is_err());
    assert!(take(&k, &[], &name, &BASE).is_err());
    assert!(take(&k, &offered, &name, &[8; 32]).is_err());
    let (path, taken) = take(&k, &offered, &name, &BASE).unwrap();
    assert_eq!((path, taken.steps.len(), taken.done), (left.clone(), 2, 1));
    assert!(left.exists(), "taking removes nothing");
    discard(&k, &offered, &name).unwrap();
    assert!(!left.exists());
    discard(&k, &offered, &name).unwrap();
    // A keeper that goes takes its own file with it.
    drop(k);
    assert!(files(dir.path()).is_empty());
}

#[test]
fn a_file_that_is_not_whole_is_read_as_far_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let (k, own) = kept(dir.path());
    let whole_file = std::fs::read(&own).unwrap();
    // The last record, how many are in effect, lost its end: the steps stand, all in effect as when they were made.
    left_of(&own, 3);
    let offered = found(&k, &BASE);
    assert_eq!(
        (
            offered[0].steps,
            offered[0].done,
            offered[0].torn,
            offered[0].fits
        ),
        (2, 2, true, true)
    );
    // A byte of a record changed: the reading ends before it.
    let mut bent = whole_file.clone();
    let at = bent.windows(3).position(|w| w == b"two").unwrap();
    bent[at] ^= 1;
    let read_bent = read(&bent).unwrap();
    assert_eq!(
        (read_bent.steps, read_bent.torn),
        (vec![b"one".to_vec()], true)
    );
    // No head, no steps; and what is no such file is said.
    assert!(read(&whole_file[..8]).unwrap_err().contains("no head"));
    assert!(
        read(b"not steps at all")
            .unwrap_err()
            .contains("no file of kept steps")
    );
    let later = {
        let head =
            serde_json::json!({ "layout": 2, "what": "clip", "base": "", "at": 0, "studio": "" });
        let mut all = MAGIC.to_vec();
        all.extend(record(HEAD, head.to_string().as_bytes()));
        all
    };
    assert!(read(&later).unwrap_err().contains("later studio"));
}

#[test]
fn a_keeper_with_no_folder_keeps_nothing_and_one_that_cannot_write_says_so() {
    let mut none = Keeper::none("clip");
    none.step(b"one", &BASE, || unreachable!("nothing is written"));
    assert_eq!(none.unkept(), None);
    assert!(found(&none, &BASE).is_empty());
    // A folder that is a file: the step is made all the same, and the document says its steps are not kept.
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, b"a file where the folder would be").unwrap();
    let mut k = Keeper::at(blocked, "abc", "clip");
    k.step(b"one", &BASE, || whole(&[b"one"], 1));
    assert!(k.unkept().as_deref().unwrap().contains("not kept on disk"));
    // A folder that cannot be listed is not "nothing was left": it is said, as a kept file that cannot be read is,
    // and it counts among what waits, so the document that would show it is opened.
    let [unread] = &found(&k, &BASE)[..] else {
        panic!("one line for the folder")
    };
    assert_eq!(
        (unread.file.as_str(), unread.at, unread.fits),
        ("", 0, false)
    );
    let why = unread.why.as_deref().unwrap();
    assert!(
        why.starts_with("the folder of kept steps could not be listed ("),
        "{why}"
    );
    assert!(
        why.ends_with("what a studio left of this file there, if it left anything, is not shown"),
        "{why}"
    );
    assert_eq!(waiting(&k), 1);
    // Nothing can be brought back from it or removed through it, and the file in the folder's place is untouched.
    let known = found(&k, &BASE);
    assert!(take(&k, &known, "", &BASE).is_err());
    assert!(discard(&k, &known, "").is_err());
    assert_eq!(
        std::fs::read(dir.path().join("blocked")).unwrap(),
        b"a file where the folder would be"
    );
    // A folder that is not there yet is nothing left, and nothing is said.
    let none_yet = Keeper::at(dir.path().join("not-made"), "abc", "clip");
    assert!(found(&none_yet, &BASE).is_empty());
    assert_eq!(waiting(&none_yet), 0);
    // The next step tries again with all of them, here into a folder that can be made.
    let mut k = Keeper::at(dir.path().join("made"), "abc", "clip");
    k.step(b"two", &BASE, || whole(&[b"one", b"two"], 2));
    assert_eq!(k.unkept(), None);
    let [own] = &files(&dir.path().join("made"))[..] else {
        panic!("one file")
    };
    assert_eq!(read(&std::fs::read(own).unwrap()).unwrap().steps.len(), 2);
    // Anew: everything again in a new file, the old one gone; nothing: no file.
    k.anew(&BASE, whole(&[b"one"], 1));
    let after = files(&dir.path().join("made"));
    assert_eq!(after.len(), 1);
    assert_ne!(&after[0], own);
    k.nothing();
    assert!(files(&dir.path().join("made")).is_empty());
}

#[test]
fn a_file_that_a_step_did_not_go_into_gets_no_step_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let (keep, blocker) = (dir.path().join("keep"), dir.path().join("blocker"));
    std::fs::write(&blocker, b"a file where a folder is asked for").unwrap();
    let mut k = Keeper::at(keep.clone(), "abc", "clip");
    k.step(b"one", &BASE, || whole(&[b"one"], 1));
    k.step(b"two", &BASE, || unreachable!("the file is there"));
    let [own] = &files(&keep)[..] else {
        panic!("one file")
    };
    // The file takes nothing more, as on a full disk: its handle only reads. A whole new file fails as well.
    k.writer().swap(Some(File::open(own).unwrap()));
    k.dir = Some(blocker.join("in"));
    k.step(b"three", &BASE, || whole(&[b"one", b"two", b"three"], 3));
    assert!(
        k.unkept().is_some(),
        "the step is made, and said not to be kept"
    );
    assert_eq!(read(&std::fs::read(own).unwrap()).unwrap().steps.len(), 2);
    // Writing works again. The fourth step is not put after the two the old file has: a new file has all four.
    k.writer().swap(Some(
        std::fs::OpenOptions::new().append(true).open(own).unwrap(),
    ));
    k.dir = Some(keep.clone());
    let all: [&[u8]; 4] = [b"one", b"two", b"three", b"four"];
    k.step(b"four", &BASE, || whole(&all, 4));
    assert_eq!(k.unkept(), None);
    let [now] = &files(&keep)[..] else {
        panic!("one file: the old one went when the new one was whole")
    };
    assert_ne!(now, own);
    let read = read(&std::fs::read(now).unwrap()).unwrap();
    assert_eq!((read.steps.len(), read.done, read.torn), (4, 4, false));
    assert_eq!(read.steps[2], b"three");
    // And the one after it is appended to the new file again.
    k.done(3, &BASE, || unreachable!("the new file is there"));
    assert_eq!(read_file(now).done, 3);
}

fn read_file(path: &Path) -> Left {
    read(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn what_went_into_the_change_list_is_kept_with_the_file_the_steps_began_on_and_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let first = b"the file the steps began on".to_vec();
    let base = sha256(&first);
    let (listed, later) = ([3u8; 32], [4u8; 32]);
    let mut k = Keeper::at(dir.path().to_path_buf(), "abc", "clip");
    k.step(b"one", &base, || whole(&[b"one"], 1));
    let [own] = &files(dir.path())[..] else {
        panic!("one file")
    };
    // Steps alone: the file fits a document that shows the file they began on, and no other.
    let plain = read_file(own);
    assert!(plain.staged.is_none() && plain.fits(&base) && !plain.fits(&listed));
    // The document went into the list, got another step, and went in again: the first file is written once.
    k.listed(&first, (listed, Some(1)), &base, || {
        unreachable!("the file is there")
    });
    k.step(b"two", &base, || unreachable!("the file is there"));
    let once = std::fs::metadata(own).unwrap().len();
    k.listed(&first, (later, None), &base, || {
        unreachable!("the file is there")
    });
    assert_eq!(k.unkept(), None);
    assert_eq!(
        std::fs::metadata(own).unwrap().len(),
        // One record more: its length and check, its kind, the SHA-256 and the count.
        once + 8 + 1 + 32 + 4,
        "the file the steps began on is not written twice"
    );
    let both = read_file(own);
    assert_eq!(both.steps, [b"one".to_vec(), b"two".to_vec()]);
    let staged = both.staged.clone().unwrap();
    assert_eq!(
        (&*staged.base, staged.listed, staged.done),
        (&first, later, None)
    );
    // It fits a document that shows the file the steps began on, or the one last put into the list; no other.
    assert!(both.fits(&base) && !both.on_listed(&base));
    assert!(both.fits(&later) && both.on_listed(&later));
    assert!(
        !both.fits(&listed),
        "an earlier one is not what the list holds"
    );

    // A file written anew and whole says the same.
    k.anew(&base, whole(&[b"one", b"two"], 2));
    let [anew] = &files(dir.path())[..] else {
        panic!("one file")
    };
    assert_eq!(read_file(anew).staged, Some(staged));
    // A document that starts over forgets it.
    k.nothing();
    k.step(b"new", &base, || whole(&[b"new"], 1));
    assert!(read_file(&files(dir.path())[0]).staged.is_none());

    // A file that says its steps began on another file than its head names is refused, and one that says what
    // went into the list without the file the steps began on fits only that file.
    let head = serde_json::to_vec(&Keeper::none("clip").head(&base)).unwrap();
    let mut bytes = MAGIC.to_vec();
    bytes.extend(record(HEAD, &head));
    bytes.extend(record(STEP, b"s"));
    let mut wrong = bytes.clone();
    wrong.extend(record(super::BASE, b"another file"));
    assert!(
        read(&wrong)
            .unwrap_err()
            .contains("is not the one its head names")
    );
    bytes.extend(record(LISTED, &[&listed[..], &1u32.to_le_bytes()].concat()));
    let alone = read(&bytes).unwrap();
    assert!(alone.staged.is_none() && alone.fits(&base) && !alone.fits(&listed));
}

#[test]
fn a_file_of_more_steps_than_any_document_keeps_is_refused() {
    let head = serde_json::to_vec(&Keeper::none("clip").head(&BASE)).unwrap();
    let mut bytes = MAGIC.to_vec();
    bytes.extend(record(HEAD, &head));
    let one = record(STEP, b"s");
    for _ in 0..MOST_READ_STEPS {
        bytes.extend_from_slice(&one);
    }
    assert_eq!(read(&bytes).unwrap().steps.len(), MOST_READ_STEPS);
    bytes.extend_from_slice(&one);
    let refused = read(&bytes).unwrap_err();
    assert!(refused.contains("more than 100000 steps"), "{refused}");
}

/// Where each record of a kept file begins, after its eight first bytes.
fn records(bytes: &[u8]) -> Vec<usize> {
    let (mut at, mut out) = (MAGIC.len(), Vec::new());
    while at + 8 <= bytes.len() {
        out.push(at);
        let len = u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        at += 8 + len as usize;
    }
    out
}

#[test]
fn a_record_damaged_in_the_middle_is_told_from_a_cut_end_and_both_say_where() {
    let dir = tempfile::tempdir().unwrap();
    let (k, own) = kept(dir.path());
    let whole_file = std::fs::read(&own).unwrap();
    // head, one, 1 in effect, two, 1 in effect, three, 1 in effect
    let at = records(&whole_file);
    assert_eq!(at.len(), 7);

    // A byte of the fourth record (the step "two") changed. The records after it are whole, and none is read:
    // "three" took the place of "two", and without "two" nobody knows what it stood on.
    let mut damaged = whole_file.clone();
    damaged[at[3] + 9] ^= 0x20;
    let left = read(&damaged).unwrap();
    let unread = left.unread.clone().unwrap();
    assert_eq!(
        (unread.record, unread.at, unread.cut),
        (4, at[3] as u64, false)
    );
    assert_eq!(unread.bytes, (whole_file.len() - at[3]) as u64);
    assert_eq!((left.steps.clone(), left.done), (vec![b"one".to_vec()], 1));
    let words = unread.words();
    assert!(words.contains("Record 4, at byte"), "{words}");
    assert!(words.contains("does not match its checksum"), "{words}");

    // The same file with its end cut off inside the last record says that instead.
    let cut = read(&whole_file[..whole_file.len() - 2]).unwrap();
    let unread = cut.unread.clone().unwrap();
    assert_eq!(
        (unread.record, unread.at, unread.cut),
        (7, at[6] as u64, true)
    );
    assert!(unread.words().contains("is cut off"), "{}", unread.words());
    assert_eq!(cut.steps.len(), 2);

    // Offered, each says what is wrong with it and how it came to be left.
    let left_file = own.with_file_name("abc-1-1-0.shsteps");
    std::fs::write(&left_file, &damaged).unwrap();
    let [offer] = &found(&k, &BASE)[..] else {
        panic!("one offer")
    };
    assert_eq!((offer.steps, offer.fits, offer.torn), (1, true, true));
    assert_eq!(offer.how, LeftHow::Stopped);
    assert!(
        offer.damage.as_deref().unwrap().contains("Record 4"),
        "{:?}",
        offer.damage
    );
    // A head that is damaged leaves nothing to bring back, and says where as well.
    let mut headless = whole_file.clone();
    headless[at[0] + 9] ^= 1;
    let refused = read(&headless).unwrap_err();
    assert!(
        refused.contains("its head was not read") && refused.contains("Record 1"),
        "{refused}"
    );
}

#[test]
fn a_left_file_goes_only_when_all_of_it_was_brought_back_and_is_set_aside_unchanged_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let (k, own) = kept(dir.path());
    let whole_file = std::fs::read(&own).unwrap();
    let left = |name: &str, bytes: &[u8]| {
        let path = own.with_file_name(name);
        std::fs::write(&path, bytes).unwrap();
        path
    };

    // All of it brought back: it goes, and nothing is said of it.
    let all = left("abc-1-1-0.shsteps", &whole_file);
    let mut notes = Vec::new();
    let offers = settled(&k, &all, true, &BASE, &mut notes);
    assert!(!all.exists() && notes.is_empty() && offers.is_empty());

    // Not all of it: set aside under a name that says so, byte for byte, still listed, and never brought back
    // unasked or removed unasked.
    let mut damaged = whole_file.clone();
    let at = records(&whole_file);
    damaged[at[3] + 9] ^= 0x20;
    let part = left("abc-2-2-0.shsteps", &damaged);
    let mut notes = Vec::new();
    let offers = settled(&k, &part, false, &BASE, &mut notes);
    let aside = own.with_file_name("abc-2-2-0.aside.shsteps");
    assert!(!part.exists());
    assert_eq!(std::fs::read(&aside).unwrap(), damaged);
    assert!(
        notes[0].contains("set aside as abc-2-2-0.aside.shsteps"),
        "{notes:?}"
    );
    let [offer] = &offers[..] else {
        panic!("one offer: {offers:?}")
    };
    assert_eq!(
        (offer.how, offer.steps, offer.fits),
        (LeftHow::Aside, 1, true)
    );
    // Settled again (its steps brought back once more): it stays where it is.
    let mut notes = Vec::new();
    settled(&k, &aside, false, &BASE, &mut notes);
    assert_eq!(std::fs::read(&aside).unwrap(), damaged);
    // Discarded when asked, and only then.
    discard(&k, &offers, "abc-2-2-0.aside.shsteps").unwrap();
    assert!(!aside.exists());

    // A document whose own steps are not on disk leaves the left file alone: it is the one copy.
    let one = left("abc-3-3-0.shsteps", &whole_file);
    let unkept = Keeper::at(dir.path().to_path_buf(), "abc", "clip");
    unkept.say_unkept("the disk is full");
    let mut notes = Vec::new();
    settled(&unkept, &one, true, &BASE, &mut notes);
    assert!(one.exists());
    assert!(
        notes[0].contains("stays where it is, unchanged"),
        "{notes:?}"
    );
}

#[test]
fn a_closing_studio_names_what_it_keeps_and_a_discard_removes_its_own_file_and_no_other() {
    let dir = tempfile::tempdir().unwrap();
    let (mut k, own) = kept(dir.path());
    // Files of others: a stopped studio's of the same clip, and one of another file altogether.
    let same = own.with_file_name("abc-1-1-0.shsteps");
    let other = own.with_file_name("xyz-1-1-0.shsteps");
    std::fs::copy(&own, &same).unwrap();
    std::fs::copy(&own, &other).unwrap();

    // Closed with steps the list lacks: the file stays, and its name says it was kept on purpose.
    k.close_kept().unwrap();
    let kept_name = own.with_file_name(
        own.file_name()
            .unwrap()
            .to_string_lossy()
            .replace(".shsteps", ".kept.shsteps"),
    );
    assert!(!own.exists() && kept_name.exists() && same.exists() && other.exists());
    drop(k);
    assert!(
        kept_name.exists(),
        "a file kept on purpose does not go with its keeper"
    );
    // The next studio is told which is which.
    let next = Keeper::at(dir.path().to_path_buf(), "abc", "clip");
    let offers = found(&next, &BASE);
    let hows: Vec<LeftHow> = offers.iter().map(|o| o.how).collect();
    assert_eq!(hows.len(), 2);
    assert!(hows.contains(&LeftHow::Closed) && hows.contains(&LeftHow::Stopped));

    // Discarded on purpose: the document's own file goes at once; the files of others stay.
    let mut d = Keeper::at(dir.path().to_path_buf(), "abc", "clip");
    d.step(b"one", &BASE, || whole(&[b"one"], 1));
    let before = files(dir.path()).len();
    d.discard_own().unwrap();
    assert_eq!(files(dir.path()).len(), before - 1);
    assert!(kept_name.exists() && same.exists() && other.exists());
    // With no file of its own there is nothing to do, and nothing fails.
    d.discard_own().unwrap();
    d.close_kept().unwrap();
}

#[cfg(windows)]
#[test]
fn a_discard_that_cannot_remove_the_file_says_so_and_the_file_stays() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut k = Keeper::at(dir.path().to_path_buf(), "abc", "clip");
    k.step(b"one", &BASE, || whole(&[b"one"], 1));
    let [own] = &files(dir.path())[..] else {
        panic!("one file")
    };
    // Another program holds the file and shares it with nobody.
    k.writer().swap(None);
    let holder = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(own)
        .unwrap();
    let refused = k.discard_own().unwrap_err();
    assert!(refused.contains("abc-"), "{refused}");
    assert!(own.exists());
    drop(holder);
}
