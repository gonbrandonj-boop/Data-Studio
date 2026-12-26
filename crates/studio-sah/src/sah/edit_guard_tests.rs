#![allow(clippy::unwrap_used, clippy::expect_used)]
//! A save's guards: names the game would read as another file or skip, the game's bounds, a client that
//! may not pass 4 GiB, a read-only index, a stale `data.sah.new`, and what a failure after the rename leaves.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use super::edit::{self, Edit, Saved};
use super::edit_tests::{AT, add, client, file, folder, refusal, sparse, state};
use super::{Sah, SahFile, name_hash};
use crate::archive::ClientArchive;
use crate::crypto::sha256;
use crate::file_name::{basename, fold, folder_of};

const LATER: &str = "2026-12-11 14.05.34";

/// A save into a test client whose episode is not known; none of them nears 4 GiB unless it is already past it.
pub(super) fn apply(
    sah: &Path,
    opened: &[u8; 32],
    at: &str,
    edits: &[Edit],
) -> crate::error::Result<Saved> {
    edit::apply(sah, None, opened, at, edits)
}

#[test]
fn the_name_hash_is_the_games() {
    // 0x1505 * 33 + 'a'; a byte above 127 counts as negative; `A` to `Z` count as `a` to `z`.
    assert_eq!(name_hash(b"a"), 177_670);
    assert_eq!(name_hash(b"\xe9"), 177_550);
    assert_eq!(name_hash(b"A"), name_hash(b"a"));
    // `_r` and `a0` add up alike: EP6's Effect\DDS holds both of these names.
    assert_eq!(name_hash(b"fire_r2.dds"), name_hash(b"FireA02.dds"));
}

#[test]
fn a_name_whose_hash_another_file_in_its_folder_has_is_refused_naming_both() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, first) = client(dir.path(), b"", 0);
    apply(&sah, &first, AT, &[add(b"Item\\FireA02.dds", b"AAAA")]).unwrap();
    let opened = sha256(&std::fs::read(&sah).unwrap());
    let rename = Edit::RenameFile {
        entry: 3,
        name: b"fire_r2.dds".to_vec(),
    };
    for edits in [vec![add(b"Item\\fire_r2.dds", b"NEW!")], vec![rename]] {
        let words = refusal(&sah, &opened, &edits);
        assert!(
            words.contains("Item\\fire_r2.dds and Item\\FireA02.dds would be one file to the game"),
            "{words}"
        );
    }
    let words = refusal(
        &sah,
        &opened,
        &[add(b"x\\fire_r2.dds", b"1"), add(b"x\\FireA02.dds", b"2")],
    );
    assert!(
        words.contains("x\\fire_r2.dds and x\\FireA02.dds"),
        "{words}"
    );
    // Entry numbers mean files of the index they were made against only: the old ones are refused after a save.
    let words = refusal(&sah, &first, &[Edit::DeleteFile { entry: 3 }]);
    assert!(words.contains("changed by another program"), "{words}");
    // In another folder the name is free.
    apply(&sah, &opened, LATER, &[add(b"fire_r2.dds", b"NEW!")]).unwrap();
}

#[test]
fn names_the_game_would_skip_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let devices =
        "CON, PRN, AUX, NUL, COM1 to COM9 and LPT1 to LPT9 are names Windows keeps for devices";
    let rename_folder = |name: &[u8]| Edit::RenameFolder {
        path: b"Item".to_vec(),
        name: name.to_vec(),
    };
    let long = [&b"Item\\"[..], &[b'n'; 236]].concat();
    let cases: Vec<(Vec<Edit>, String)> = vec![
        (vec![add(b"con.dds", b"x")], format!("con.dds: {devices}")),
        (
            vec![Edit::CreateFolder {
                path: b"Item\\LPT1".to_vec(),
            }],
            format!("Item\\LPT1: {devices}"),
        ),
        (vec![rename_folder(b"aux")], format!("aux: {devices}")),
        (
            vec![add(b"a\x7fb.txt", b"x")],
            "a name cannot hold the byte 0x7f".to_owned(),
        ),
        (
            vec![add(&long, b"x")],
            "is 241 bytes long: the game reads paths of at most 240 bytes".to_owned(),
        ),
        // A folder's new name makes a path below it too long.
        (
            vec![rename_folder(&[b'f'; 230])],
            "\\Item.SData is 241 bytes long".to_owned(),
        ),
    ];
    for (edits, words) in cases {
        let refused = refusal(&sah, &opened, &edits);
        assert!(refused.contains(&words), "{edits:?}: {refused}");
    }
    apply(&sah, &opened, AT, &[add(&long[..240], b"x")]).unwrap();
}

#[test]
fn the_games_100000_files_and_folders_are_the_most_a_save_writes() {
    let dir = tempfile::tempdir().unwrap();
    let files = (0..100_000).map(|i| file(format!("f{i}").as_bytes(), 0, 0));
    let folders = (1..100_000).map(|i| folder(format!("d{i}").as_bytes(), vec![], vec![]));
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", files.collect(), folders.collect()),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let bytes = index.to_bytes().unwrap();
    std::fs::write(dir.path().join("data.saf"), b"").unwrap();
    let sah = dir.path().join("data.sah");
    std::fs::write(&sah, &bytes).unwrap();
    let opened = sha256(&bytes);
    let words = refusal(&sah, &opened, &[add(b"one more", b"")]);
    assert!(
        words.contains("100001 files in 100000 folders: the game reads at most 100000 of each"),
        "{words}"
    );
    let more = Edit::CreateFolder {
        path: b"one more".to_vec(),
    };
    let words = refusal(&sah, &opened, &[more]);
    assert!(words.contains("100000 files in 100001 folders"), "{words}");
    // A delete in the same save makes room.
    let edits = [Edit::DeleteFile { entry: 0 }, add(b"one more", b"x")];
    apply(&sah, &opened, AT, &edits).unwrap();
}

/// The names in `dir`.
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// The length of the file at `path`.
fn len(path: &Path) -> u64 {
    std::fs::metadata(path).unwrap().len()
}

/// An index of `far.dds`, at 4 GiB less 3, and `stamped.dds`, whose last dword is `kept`, over a sparse `data.saf` of
/// 4 GiB less 2.
fn near_4_gib(dir: &Path, kept: u32) -> (std::path::PathBuf, [u8; 32]) {
    let gib4 = 1u64 << 32;
    sparse(&dir.join("data.saf"), gib4 - 2);
    let far = SahFile {
        kept: 0,
        ..file(b"far.dds", gib4 - 3, 1)
    };
    let stamped = SahFile {
        kept,
        ..file(b"stamped.dds", 0, 1)
    };
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(b"", vec![far, stamped], vec![]),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let bytes = index.to_bytes().unwrap();
    std::fs::write(dir.join("data.sah"), &bytes).unwrap();
    (dir.join("data.sah"), sha256(&bytes))
}

#[test]
fn the_4_gib_rule_follows_the_episode_the_caller_gives() {
    let gib4 = 1u64 << 32;
    let time = 1_240_989_510;
    // The episode, the last dword of one file, and whether data.saf may then pass 4 GiB.
    let cases = [
        // EP6-like with one file a tool stamped, and EP4 with no times: the caller's episode wins.
        (Some(6), time, true),
        (Some(8), 0, true),
        (Some(4), 0, false),
        (Some(5), time, false),
        // Not known: never newly past 4 GiB.
        (None, 0, false),
        (None, time, false),
    ];
    for (episode, kept, past) in cases {
        let dir = tempfile::tempdir().unwrap();
        let (sah, opened) = near_4_gib(dir.path(), kept);
        let saf = dir.path().join("data.saf");
        // To 4 GiB exactly: every byte lies below 2^32.
        edit::apply(&sah, episode, &opened, AT, &[add(b"to 4 GiB", b"xy")]).unwrap();
        assert_eq!(len(&saf), gib4);
        let index = std::fs::read(&sah).unwrap();
        let listed = names(dir.path());
        let edits = [add(b"past", b"z")];
        let result = edit::apply(&sah, episode, &sha256(&index), LATER, &edits);
        if past {
            result.unwrap();
            assert_eq!(len(&saf), gib4 + 1);
            // Once past it, a client whose episode is not known may grow on.
            let opened = sha256(&std::fs::read(&sah).unwrap());
            let edits = [add(b"on", b"o")];
            edit::apply(&sah, None, &opened, "2026-12-11 14.05.35", &edits).unwrap();
            assert_eq!(len(&saf), gib4 + 2);
        } else {
            let words = result.unwrap_err().to_string();
            assert!(
                words.contains("This save would make data.saf 4294967297 bytes, past 4 GiB"),
                "{episode:?}: {words}"
            );
            assert_eq!(std::fs::read(&sah).unwrap(), index);
            assert_eq!(len(&saf), gib4);
            assert_eq!(names(dir.path()), listed);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = near_4_gib(dir.path(), 0);
    let words = edit::apply(&sah, Some(7), &opened, AT, &[add(b"x", b"x")]).unwrap_err();
    assert!(
        words
            .to_string()
            .contains("Episode 7 is not one the studio knows"),
        "{words}"
    );
}

#[test]
fn a_name_with_a_control_byte_or_over_255_bytes_is_refused_for_every_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let nul_tail = [&b"b.txt\0"[..], &[b'z'; 300]].concat();
    let rename = |entry, name: &[u8]| Edit::RenameFile {
        entry,
        name: name.to_vec(),
    };
    let rename_folder = |path: &[u8], name: &[u8]| Edit::RenameFolder {
        path: path.to_vec(),
        name: name.to_vec(),
    };
    let cases = [
        // The game reads a name up to its NUL: Empty would be a second Item, and the game drops the first's files.
        (
            rename_folder(b"Empty", b"Item\0"),
            "a name cannot hold the control byte 0x00",
        ),
        // Stored as 307 bytes, past the 256 EP8's game reads a name into.
        (
            rename(0, &nul_tail),
            "a name cannot hold the control byte 0x00",
        ),
        (
            rename(0, b"b\x1f.txt"),
            "a name cannot hold the control byte 0x1f",
        ),
        (
            rename(0, &[b'z'; 256]),
            "is 256 bytes long: a name may have at most 255 bytes",
        ),
        (
            rename_folder(b"Item", &[b'f'; 256]),
            "a name may have at most 255 bytes",
        ),
        (
            add(b"Item\\a\x01b", b"x"),
            "a name cannot hold the control byte 0x01",
        ),
        (
            Edit::CreateFolder {
                path: b"New\x1f".to_vec(),
            },
            "a name cannot hold the control byte 0x1f",
        ),
    ];
    for (edit, words) in cases {
        let refused = refusal(&sah, &opened, std::slice::from_ref(&edit));
        assert!(refused.contains(words), "{edit:?}: {refused}");
        // The name is shown with the byte written out, never the raw byte (nothing or a box on screen).
        assert!(
            !refused.chars().any(char::is_control),
            "{edit:?}: {refused:?}"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"data", 1);
    let words = refusal(&sah, &opened, &[rename(0, &nul_tail)]);
    assert!(words.contains("the control byte 0x00"), "{words}");
}

/// An index as another tool may have left it: `Item` holding a twin pair, `Twice` holding `x` and `X`.
#[test]
fn an_index_another_tool_left_keeps_its_twins_and_names_a_doubled_folder() {
    let dir = tempfile::tempdir().unwrap();
    let twins = vec![file(b"FireA02.dds", 0, 1), file(b"fire_r2.dds", 1, 1)];
    let doubled = vec![folder(b"x", vec![], vec![]), folder(b"X", vec![], vec![])];
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: folder(
            b"",
            vec![],
            vec![
                folder(b"Item", twins, vec![]),
                folder(b"Twice", vec![], doubled),
            ],
        ),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let bytes = index.to_bytes().unwrap();
    std::fs::write(dir.path().join("data.saf"), b"ab").unwrap();
    let sah = dir.path().join("data.sah");
    std::fs::write(&sah, &bytes).unwrap();
    let opened = sha256(&bytes);
    let words = refusal(&sah, &opened, &[add(b"Twice\\x\\new.dds", b"n")]);
    assert!(
        words.contains("data.sah holds two folders named x on the way to Twice\\x\\new.dds"),
        "{words}"
    );
    // A rename that keeps a twin's hash (case only) leaves the pair as the game already reads it: saved, and the game
    // reads the very same bytes by every name.
    let read = game_reads(&sah);
    let edits = [Edit::RenameFile {
        entry: 0,
        name: b"FIREA02.dds".to_vec(),
    }];
    apply(&sah, &opened, AT, &edits).unwrap();
    assert_eq!(game_reads(&sah), read);
    let item = Sah::parse(&std::fs::read(&sah).unwrap())
        .unwrap()
        .root
        .folders[0]
        .clone();
    assert_eq!(item.files[0].name, b"FIREA02.dds\0");
}

/// What the game reads in the client `sah`: by each name's folder and `NameHash`, folded as the game folds them, the
/// bytes of the later file that has them.
fn game_reads(sah: &Path) -> BTreeMap<(Vec<u8>, u32), Vec<u8>> {
    let index = Sah::parse(&std::fs::read(sah).unwrap()).unwrap();
    let saf = std::fs::read(sah.with_extension("saf")).unwrap();
    let read = |file: &SahFile| {
        let at = usize::try_from(file.offset).unwrap();
        saf[at..at + file.size as usize].to_vec()
    };
    let files = index.files().into_iter();
    files
        .map(|(name, file)| {
            (
                (fold(folder_of(&name)), name_hash(basename(&name))),
                read(file),
            )
        })
        .collect()
}

std::thread_local! {
    /// What a test does once a failed save's put-back holds `data.sah`, before it removes what the save made.
    pub(super) static PUT_BACK_HELD: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Runs the test's [`PUT_BACK_HELD`].
pub(super) fn put_back_held() {
    PUT_BACK_HELD.with_borrow_mut(|held| {
        if let Some(run) = held {
            run();
        }
    });
}

/// The put-back's own hold: from its check of `data.sah` to its removals no other program renames
/// over `data.sah`, writes it or deletes it, so no late rename lands between them; then everything is put back.
#[cfg(windows)]
#[test]
fn the_put_back_holds_data_sah_from_its_check_to_its_removals() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let before = state(dir.path());
    let late = dir.path().join("late.sah");
    std::fs::write(&late, b"a late index").unwrap();
    let tried = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (s, l, t) = (sah.clone(), late.clone(), tried.clone());
    PUT_BACK_HELD.set(Some(Box::new(move || {
        let writer = std::fs::OpenOptions::new().write(true).open(&s);
        t.borrow_mut().extend([
            std::fs::rename(&l, &s).is_err(),
            writer.is_err(),
            std::fs::remove_file(&s).is_err(),
        ]);
    })));
    let io = edit::Io {
        rename: refused,
        ..edit::DISK
    };
    let saved = edit::save(&sah, None, &opened, AT, &[add(b"new.txt", b"new")], io);
    PUT_BACK_HELD.set(None);
    let words = saved.unwrap_err().to_string();
    assert_eq!(*tried.borrow(), [true, true, true], "refused while held");
    assert!(words.contains("data.sah is as it was"), "{words}");
    std::fs::remove_file(&late).unwrap();
    assert_eq!(state(dir.path()), before);
}

#[test]
fn a_read_only_index_is_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let writable = std::fs::metadata(&sah).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    std::fs::set_permissions(&sah, read_only).unwrap();
    let words = refusal(&sah, &opened, &[add(b"new.txt", b"new")]);
    assert!(
        words.contains("data.sah cannot be changed: it is read-only"),
        "{words}"
    );
    assert!(!words.contains("os error"), "{words}");
    std::fs::set_permissions(&sah, writable).unwrap();
    apply(&sah, &opened, AT, &[add(b"new.txt", b"new")]).unwrap();
}

#[test]
fn a_stale_data_sah_new_is_replaced_never_written_through() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let other = dir.path().join("other.txt");
    std::fs::write(&other, b"not the client's").unwrap();
    std::fs::hard_link(&other, dir.path().join("data.sah.new")).unwrap();
    apply(&sah, &opened, AT, &[add(b"new.txt", b"new")]).unwrap();
    assert_eq!(std::fs::read(&other).unwrap(), b"not the client's");
    assert!(!dir.path().join("data.sah.new").exists());
}

type Rename = fn(&Path, &Path) -> io::Result<()>;

/// Refused, and nothing changed: another program holds `data.sah` (Windows' sharing violation).
fn refused(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(studio_base::error::IN_USE[0]))
}

/// Takes effect, then reports an error, as a network share may.
fn renamed_but_errs(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)?;
    Err(io::Error::other("the share did not answer"))
}

/// Another program writes `data.sah` while the save has let go of it; the rename then fails.
fn overwritten(_: &Path, to: &Path) -> io::Result<()> {
    std::fs::write(to, b"another program's index")?;
    Err(io::Error::other("in use"))
}

#[test]
fn a_failed_rename_puts_back_only_when_data_sah_is_the_index_it_opened() {
    let save = |rename: Rename| {
        let dir = tempfile::tempdir().unwrap();
        let (sah, opened) = client(dir.path(), b"", 0);
        let old = std::fs::read(&sah).unwrap();
        let before = state(dir.path());
        let io = edit::Io {
            rename,
            ..edit::DISK
        };
        let edits = [add(b"new.txt", b"new")];
        let words = edit::save(&sah, None, &opened, AT, &edits, io).unwrap_err();
        (dir, old, before, words.to_string())
    };
    let kept = "data.sah.before-2026-12-11 14.05.33";

    let (dir, _, before, words) = save(refused);
    assert!(
        words.contains(
            "data.sah is open in another program: close it there, then save again. Nothing was saved: data.saf is \
             back to 20 bytes and data.sah is as it was"
        ),
        "{words}"
    );
    assert!(!words.contains("os error"), "{words}");
    assert_eq!(state(dir.path()), before);

    // data.sah is the new index, naming the appended bytes: they and the kept index stay.
    let (dir, old, _, words) = save(renamed_but_errs);
    for said in [
        "the share did not answer",
        "data.sah is already this save's index",
        "data.saf is 23 bytes (20 before the save)",
        "data.sah.before-2026-12-11 14.05.33 holds the index from before the save",
    ] {
        assert!(words.contains(said), "{said}: {words}");
    }
    assert!(!words.contains("as it was"), "{words}");
    assert_eq!(std::fs::read(dir.path().join(kept)).unwrap(), old);
    let pack =
        ClientArchive::from_sah_with_keys(&dir.path().join("data.sah"), |_, _| Ok(true), &[])
            .unwrap();
    assert_eq!(pack.read_entry(2).unwrap(), b"new");
    drop(pack);

    // Another program's data.sah: nothing is put back and every file the save made stays.
    let (dir, old, _, words) = save(overwritten);
    for said in [
        "data.sah was changed by another program during the save",
        "data.saf is 23 bytes (20 before the save)",
        "data.sah.new holds this save's index",
    ] {
        assert!(words.contains(said), "{said}: {words}");
    }
    let sah = std::fs::read(dir.path().join("data.sah")).unwrap();
    assert_eq!(sah, b"another program's index");
    assert_eq!(std::fs::read(dir.path().join(kept)).unwrap(), old);
}

/// Windows' error 5 at the rename is another program's hold: the save refused a read-only index before it wrote. An
/// error with no plain words names data.sah, not its whole path.
#[cfg(windows)]
#[test]
fn a_rename_refused_with_error_5_says_another_program_holds_data_sah() {
    let words = |rename: Rename| {
        let dir = tempfile::tempdir().unwrap();
        let (sah, opened) = client(dir.path(), b"", 0);
        let io = edit::Io {
            rename,
            ..edit::DISK
        };
        let edits = [add(b"new.txt", b"new")];
        let said = edit::save(&sah, None, &opened, AT, &edits, io).unwrap_err();
        (said.to_string(), dir.path().display().to_string())
    };
    let (said, _) = words(denied);
    assert!(
        said.starts_with(
            "data.sah is open in another program: close it there, then save again. Nothing was saved"
        ),
        "{said}"
    );
    assert!(
        !said.contains("read-only") && !said.contains("os error"),
        "{said}"
    );
    let (said, folder) = words(unknown);
    assert!(said.starts_with("data.sah could not be replaced"), "{said}");
    assert!(!said.contains(&folder), "{said}");
}

#[cfg(windows)]
fn denied(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(5))
}

#[cfg(windows)]
fn unknown(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(1))
}

thread_local! {
    /// The handle another program keeps open on `data.sah` in [`held_open`].
    static HELD: std::cell::RefCell<Option<std::fs::File>> = const { std::cell::RefCell::new(None) };
}

/// Another program opens `data.sah` with every sharing (as a viewer does) and keeps it open: the rename is refused, and
/// the save cannot hold `data.sah` alone afterwards.
fn held_open(_: &Path, to: &Path) -> io::Result<()> {
    let file = std::fs::File::open(to)?;
    HELD.with(|h| *h.borrow_mut() = Some(file));
    Err(io::Error::from_raw_os_error(studio_base::error::IN_USE[0]))
}

/// Another program keeps data.sah open past the refused rename. data.sah is read through
/// its sharing, and, as it is the index the save opened, data.saf is cut back and neither `.new` nor the kept index is
/// left: the client's folder is as it was.
#[test]
fn a_refused_rename_with_data_sah_held_open_still_puts_everything_back() {
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = client(dir.path(), b"", 0);
    let before = state(dir.path());
    let io = edit::Io {
        rename: held_open,
        ..edit::DISK
    };
    let edits = [add(b"new.txt", b"new")];
    let words = edit::save(&sah, None, &opened, AT, &edits, io)
        .unwrap_err()
        .to_string();
    let after = state(dir.path());
    HELD.with(|h| h.borrow_mut().take());
    assert!(
        words.contains("data.saf is back to 20 bytes and data.sah is as it was"),
        "{words}"
    );
    assert_eq!(after, before, "{words}");
}
