//! The save journal `data.saf.reseal`: what is not a whole journal of this archive's own files, each verified, changes
//! nothing on the disk and refuses the open and the save; a stopped save finishes, and no original is lost.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{finish_reseal, put_in_place};
use crate::archive::ClientArchive;
use crate::crypto::sha256;
use crate::sah::edit::{self, Edit};
use crate::sah::edit_tests::{AT, add};
use crate::sah::saf_crypt_tests::{empty_client, entry, padded_whole, save};
use crate::sah::saf_store::RawSaf;
use crate::sah::{Saf, SahKey};

/// A journal as a save writes it, spelled out here apart from the code that writes it.
fn journal(files: &[(&str, &[u8])]) -> String {
    let mut text = String::from("studio-save-journal 2\n");
    for (name, bytes) in files {
        let sum = hex::encode(sha256(bytes));
        text += &format!("{sum} {} {name}\n", bytes.len());
    }
    text += &format!("files {}\n", files.len());
    let sum = hex::encode(sha256(text.as_bytes()));
    text += &format!("end {sum}\n");
    text
}

fn put(dir: &Path, name: &str, bytes: impl AsRef<[u8]>) {
    std::fs::write(dir.join(name), bytes).unwrap();
}

/// Every file of `dir` with its bytes.
fn state(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(e.path()).unwrap())
        })
        .collect()
}

/// A client stored plain that holds `a.txt`.
fn plain_client(dir: &Path) -> PathBuf {
    let (sah, _) = empty_client(dir, &[]);
    save(&sah, &[add(b"a.txt", b"the first")], &[]);
    sah
}

fn open(sah: &Path, keys: &[SahKey]) -> crate::Result<ClientArchive> {
    ClientArchive::from_sah_with_keys(sah, |_, _| Ok(true), keys)
}

/// The app's open, the saf's own, a split one's and a save are each refused in words that name the journal, and every
/// file stays as it was.
fn refused_and_untouched(sah: &Path, what: &str) {
    let dir = sah.parent().unwrap();
    let saf = dir.join("data.saf");
    let before = state(dir);
    let opened = sha256(&std::fs::read(sah).unwrap());
    let edits = [add(b"b.txt", b"new")];
    let whys = [
        open(sah, &[]).err().map(|e| e.to_string()),
        Saf::open(&saf).err().map(|e| e.to_string()),
        RawSaf::split(&saf, |p| std::fs::File::open(p))
            .err()
            .map(|e| e.to_string()),
        edit::apply_with_keys(sah, None, &opened, &format!("{AT}9"), &edits, &[])
            .err()
            .map(|e| e.to_string()),
    ];
    assert_eq!(state(dir), before, "{what}: a file changed");
    for why in whys {
        let why = why.unwrap_or_else(|| panic!("{what}: opened"));
        assert!(why.contains("data.saf.reseal"), "{what}: {why}");
        assert!(why.contains("Nothing was changed"), "{what}: {why}");
        assert!(why.contains("backup"), "{what}: {why}");
        for copy in ["<name>.new", "<name>.replaced", "<name>.old"] {
            assert!(why.contains(copy), "{what}: {why}");
        }
    }
}

/// The attack: a bare list of names in a client's folder (as builds before the journal's version 2 wrote) replaces no
/// file, data.saf or another, and deletes no `.old`.
#[test]
fn a_planted_list_of_names_replaces_and_deletes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let sah = plain_client(dir.path());
    put(dir.path(), "notes.txt", b"another's");
    put(dir.path(), "notes.txt.new", b"planted");
    put(dir.path(), "data.saf.new", b"planted");
    put(dir.path(), "data.saf.old", b"another's backup");
    put(dir.path(), "data.sah.old", b"another's backup");
    for names in [
        "notes.txt\n",
        "data.saf\n",
        "data.sah\n",
        "data.saf\ndata.sah\n",
        "",
    ] {
        put(dir.path(), "data.saf.reseal", names);
        refused_and_untouched(&sah, names);
    }
}

/// A whole journal whose hashes are right still names only data.saf (or its parts) and data.sah, each once.
#[test]
fn a_journal_names_only_this_archives_own_files() {
    let dir = tempfile::tempdir().unwrap();
    let sah = plain_client(dir.path());
    let files = state(dir.path());
    let (saf_now, sah_now) = (&files["data.saf"][..], &files["data.sah"][..]);
    put(dir.path(), "notes.txt", b"another's");
    put(dir.path(), "notes.txt.new", b"planted");
    let good = [("data.saf", saf_now), ("data.sah", sah_now)];
    for name in [
        "notes.txt",
        "",
        ".",
        "..\\data.saf",
        "../data.saf",
        "sub/data.saf",
        ".\\data.saf",
        "C:\\data.saf",
        "\\\\host\\share\\data.saf",
        "data.saf.",
        "data.saf ",
        " data.saf",
        "data.saf::$DATA",
        "data.saf.new",
        "data.saf.old",
        "data.saf.01",
        "data.saf.1000",
        "data.saf.00a",
        "data.00001.saf",
        "data.saf.reseal",
        "data.sah.before-2026-12-11 14.05.33",
        "other.saf",
        "other.sah",
        "data.sa\u{17f}",
    ] {
        for named in [
            vec![good[0], good[1], (name, b"planted")],
            vec![(name, b"planted"), good[1]],
        ] {
            put(dir.path(), "data.saf.reseal", journal(&named));
            refused_and_untouched(&sah, name);
        }
    }
    let part = |name| (name, b"x".as_slice());
    for (what, named) in [
        ("nothing", vec![]),
        ("no index", vec![good[0]]),
        ("no data.saf", vec![good[1]]),
        ("data.saf twice", vec![good[0], good[0], good[1]]),
        (
            "in two cases",
            vec![good[0], ("DATA.SAF", saf_now), good[1]],
        ),
        ("the index twice", vec![good[0], good[1], good[1]]),
        (
            "whole and split",
            vec![good[0], part("data.saf.001"), good[1]],
        ),
        (
            "a part missing",
            vec![part("data.saf.001"), part("data.saf.003"), good[1]],
        ),
        ("no first part", vec![part("data.saf.002"), good[1]]),
        (
            "two namings",
            vec![part("data.saf.001"), part("data.2.saf"), good[1]],
        ),
        (
            "one part twice",
            vec![part("data.1.saf"), part("data.01.saf"), good[1]],
        ),
    ] {
        put(dir.path(), "data.saf.reseal", journal(&named));
        refused_and_untouched(&sah, what);
    }
    // Parts in order, but the whole data.saf is there: the open would read that one.
    put(dir.path(), "data.saf.001.new", b"x");
    put(
        dir.path(),
        "data.saf.reseal",
        journal(&[part("data.saf.001"), good[1]]),
    );
    refused_and_untouched(&sah, "a whole data.saf beside parts");
    // The good names alone, both files already in place: finished, only the journal gone.
    put(dir.path(), "data.saf.reseal", journal(&good));
    let mut want = state(dir.path());
    want.remove("data.saf.reseal");
    drop(open(&sah, &[]).unwrap());
    assert_eq!(state(dir.path()), want);
}

/// A journal cut short anywhere, one with any byte changed or added, and one too long to be one, are refused.
#[test]
fn a_torn_or_changed_journal_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let sah = plain_client(dir.path());
    let saf = dir.path().join("data.saf");
    put(dir.path(), "data.saf.new", b"new saf");
    put(dir.path(), "data.sah.new", b"new sah");
    let whole = journal(&[("data.saf", b"new saf"), ("data.sah", b"new sah")]).into_bytes();
    let refused = |bytes: &[u8], what: &str| {
        put(dir.path(), "data.saf.reseal", bytes);
        let before = state(dir.path());
        let why = finish_reseal(&saf).expect_err(what).to_string();
        assert!(why.contains("Nothing was changed"), "{what}: {why}");
        assert_eq!(state(dir.path()), before, "{what}");
    };
    for n in 0..whole.len() {
        refused(&whole[..n], &format!("cut to {n}"));
        for flip in [1, 0x20, 0x80] {
            let mut bytes = whole.clone();
            bytes[n] ^= flip;
            refused(&bytes, &format!("byte {n} changed by {flip}"));
        }
    }
    refused(&[&whole[..], b"\n"].concat(), "a byte added");
    refused(&vec![b'a'; 3 << 20], "3 MiB");
    refused_and_untouched(&sah, "3 MiB");
}

/// A journal in order acts only when every file it names verifies, its new copy or itself in place; the first is not
/// moved when the second does not.
#[test]
fn a_file_that_does_not_verify_stops_the_whole_journal() {
    let dir = tempfile::tempdir().unwrap();
    let sah = plain_client(dir.path());
    let named: [(&str, &[u8]); 2] = [("data.saf", b"new saf"), ("data.sah", b"new sah")];
    put(dir.path(), "data.saf.reseal", journal(&named));
    refused_and_untouched(&sah, "no new copies");
    put(dir.path(), "data.saf.new", b"new saf");
    refused_and_untouched(&sah, "no new index");
    put(dir.path(), "data.sah.new", b"new sax");
    refused_and_untouched(&sah, "other bytes");
    put(dir.path(), "data.sah.new", b"new sah and more");
    refused_and_untouched(&sah, "another length");
    std::fs::remove_file(dir.path().join("data.sah.new")).unwrap();
    std::fs::create_dir(dir.path().join("data.sah.new")).unwrap();
    let why = finish_reseal(&dir.path().join("data.saf")).unwrap_err();
    assert!(why.to_string().contains("Nothing was changed"), "{why}");
    assert!(dir.path().join("data.saf.new").exists());
}

/// The journal, a new copy or a file in place that is a link is not followed.
#[cfg(windows)]
#[test]
fn links_in_a_journal_are_refused() {
    use std::os::windows::fs::symlink_file;
    let dir = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let sah = plain_client(dir.path());
    let named: [(&str, &[u8]); 2] = [("data.saf", b"new saf"), ("data.sah", b"new sah")];
    put(dir.path(), "data.saf.reseal", journal(&named));
    put(dir.path(), "data.saf.new", b"new saf");
    put(away.path(), "sah", b"new sah");
    put(away.path(), "journal", journal(&named));
    if symlink_file(away.path().join("sah"), dir.path().join("data.sah.new")).is_err() {
        eprintln!("skipped: symbolic links are not allowed here");
        return;
    }
    refused_and_untouched(&sah, "a new copy that is a link");
    std::fs::remove_file(dir.path().join("data.sah.new")).unwrap();
    put(dir.path(), "data.sah.new", b"new sah");
    std::fs::remove_file(dir.path().join("data.saf.reseal")).unwrap();
    let link = dir.path().join("data.saf.reseal");
    symlink_file(away.path().join("journal"), link).unwrap();
    refused_and_untouched(&sah, "a journal that is a link");
    std::fs::remove_file(dir.path().join("data.saf.reseal")).unwrap();
    put(dir.path(), "data.saf.reseal", journal(&named));
    std::fs::rename(dir.path().join("data.saf"), away.path().join("saf")).unwrap();
    symlink_file(away.path().join("saf"), dir.path().join("data.saf")).unwrap();
    refused_and_untouched(&sah, "a data.saf that is a link");
}

/// A forged journal can carry right hashes: the client it makes opens, and each original is kept under a name no file
/// had, the user's own files beside them untouched.
#[cfg(windows)]
#[test]
fn a_journal_with_right_hashes_keeps_the_originals() {
    let dir = tempfile::tempdir().unwrap();
    let sah = plain_client(dir.path());
    let before = state(dir.path());
    let other = tempfile::tempdir().unwrap();
    save(
        &plain_client(other.path()),
        &[add(b"z.txt", b"planted")],
        &[],
    );
    let new = state(other.path());
    put(dir.path(), "data.saf.new", &new["data.saf"]);
    put(dir.path(), "data.sah.new", &new["data.sah"]);
    put(dir.path(), "data.saf.old", b"another's");
    put(dir.path(), "data.saf.replaced", b"another's too");
    let named = [
        ("data.saf", &new["data.saf"][..]),
        ("data.sah", &new["data.sah"][..]),
    ];
    put(dir.path(), "data.saf.reseal", journal(&named));
    // Opened in other letter cases, it is the same archive.
    let pack = open(&sah.with_file_name("DATA.SAH"), &[]).unwrap();
    assert_eq!(entry(&pack, b"z.txt"), b"planted");
    drop(pack);
    // The files are named as the open names the client.
    let now: BTreeMap<_, _> = state(dir.path())
        .into_iter()
        .map(|(name, bytes)| (name.to_ascii_lowercase(), bytes))
        .collect();
    assert_eq!(now["data.saf.replaced-2"], before["data.saf"]);
    assert_eq!(now["data.sah.replaced"], before["data.sah"]);
    assert_eq!(now["data.saf.replaced"], b"another's too");
    assert_eq!(now["data.saf.old"], b"another's");
    let gone = |n: &str| !now.contains_key(n);
    assert!(gone("data.saf.reseal") && gone("data.saf.new") && gone("data.sah.new"));
}

/// A save that writes data.saf anew deletes no file it did not make: the `.old` a user's backup is kept under by the
/// old data tools, nor one under the name it moves the originals aside to. It leaves nothing of its own.
#[test]
fn a_save_leaves_the_owners_backups() {
    let keys = [padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, _) = empty_client(dir.path(), &keys);
    let owners = [
        "data.saf.old",
        "data.sah.old",
        "data.saf.replaced",
        "data.saf.reseal.new",
    ];
    for name in owners {
        put(dir.path(), name, name);
    }
    save(&sah, &[add(b"a.txt", b"hello")], &keys);
    let now = state(dir.path());
    for name in owners {
        assert_eq!(now[name], name.as_bytes(), "{name}");
    }
    // The client, the index from before and the four others.
    assert_eq!(now.len(), 7, "{:?}", now.keys());
    assert_eq!(entry(&open(&sah, &keys).unwrap(), b"a.txt"), b"hello");
}

/// An index of another name than data.saf's cannot be journaled: the save is taken back before anything is moved.
#[test]
fn a_save_that_cannot_write_its_journal_is_taken_back() {
    let keys = [padded_whole()];
    let dir = tempfile::tempdir().unwrap();
    let (sah, opened) = empty_client(dir.path(), &keys);
    let odd = dir.path().join("data.idx");
    std::fs::rename(&sah, &odd).unwrap();
    let before = state(dir.path());
    let edits = [Edit::Add {
        path: b"a.txt".to_vec(),
        bytes: b"hello".to_vec(),
    }];
    let why = edit::apply_with_keys(&odd, None, &opened, AT, &edits, &keys).unwrap_err();
    assert!(why.to_string().contains("Nothing was saved"), "{why}");
    assert_eq!(state(dir.path()), before);
}

/// A junction (it needs no privilege) where the journal, a new copy or a file in place should be is refused.
#[cfg(windows)]
#[test]
fn junctions_in_a_journal_are_refused() {
    let named: [(&str, &[u8]); 2] = [("data.saf", b"new saf"), ("data.sah", b"new sah")];
    for at in ["data.saf.reseal", "data.sah.new", "data.sah"] {
        let dir = tempfile::tempdir().unwrap();
        let away = tempfile::tempdir().unwrap();
        plain_client(dir.path());
        put(dir.path(), "data.saf.reseal", journal(&named));
        put(dir.path(), "data.saf.new", b"new saf");
        put(dir.path(), "data.sah.new", b"new sah");
        std::fs::remove_file(dir.path().join(at)).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&dir.path().join(at), away.path()])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let why = finish_reseal(&dir.path().join("data.saf")).unwrap_err();
        let why = why.to_string();
        assert!(why.contains("is a link"), "{at}: {why}");
        assert!(why.contains("Nothing was changed"), "{at}: {why}");
        let new = std::fs::read(dir.path().join("data.saf.new")).unwrap();
        assert_eq!(new, b"new saf", "{at}");
    }
}

thread_local! {
    /// The renames left before one fails, as a crash would stop it.
    static LEFT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn stopping(from: &Path, to: &Path) -> std::io::Result<()> {
    let left = LEFT.get();
    if left == 0 {
        return Err(std::io::Error::other("stopped here"));
    }
    LEFT.set(left - 1);
    std::fs::rename(from, to)
}

/// A save of a client (its data.saf in `parts`, or whole for 0) stopped at each of its renames, then the open that
/// finishes it stopped at each of its own: the next open gives the wholly new client, and every original is kept byte
/// for byte, once.
fn stopped_saves_lose_no_original(parts: usize) {
    let keys = [padded_whole()];
    let names: Vec<String> = match parts {
        0 => vec!["data.saf".into(), "data.sah".into()],
        _ => (1..=parts)
            .map(|n| format!("data.saf.{n:03}"))
            .chain(["data.sah".into()])
            .collect(),
    };
    let renames = 2 * names.len();
    for first in 0..renames {
        for second in 0..renames {
            let at = format!("{first}, {second}");
            let dir = tempfile::tempdir().unwrap();
            let (sah, _) = empty_client(dir.path(), &keys);
            save(&sah, &[add(b"a.txt", &[b'a'; 100])], &keys);
            if parts > 0 {
                let whole = std::fs::read(dir.path().join("data.saf")).unwrap();
                std::fs::remove_file(dir.path().join("data.saf")).unwrap();
                for (name, piece) in names.iter().zip(whole.chunks(whole.len().div_ceil(parts))) {
                    put(dir.path(), name, piece);
                }
            }
            let before = state(dir.path());
            LEFT.set(first);
            let io = edit::Io {
                read_at: crate::fileio::read_exact_at,
                rename: stopping,
            };
            let opened = sha256(&before["data.sah"]);
            let edits = [add(b"b.txt", b"new")];
            edit::save_keyed(&sah, None, &opened, &format!("{AT}9"), &edits, io, &keys)
                .unwrap_err();
            // The journal the save left is the one these tests write.
            let now = state(dir.path());
            let named: Vec<(&str, &[u8])> = names
                .iter()
                .map(|n| {
                    let new = now.get(&format!("{n}.new")).unwrap_or_else(|| &now[n]);
                    (n.as_str(), &new[..])
                })
                .collect();
            assert_eq!(now["data.saf.reseal"], journal(&named).as_bytes());
            LEFT.set(second);
            let recovered = put_in_place(&dir.path().join("data.saf"), stopping, false);
            assert_eq!(recovered.is_err(), second < renames - first, "{at}");
            let pack = open(&sah, &keys).unwrap();
            assert_eq!(entry(&pack, b"a.txt"), [b'a'; 100], "{at}");
            assert_eq!(entry(&pack, b"b.txt"), b"new", "{at}");
            drop(pack);
            let now = state(dir.path());
            for name in &names {
                assert_eq!(now[&format!("{name}.replaced")], before[name], "{at}");
            }
            let left = |n: &String| n.ends_with(".new") || n.ends_with("-2");
            assert!(!now.contains_key("data.saf.reseal") && !now.keys().any(left));
        }
    }
}

#[test]
fn a_save_and_its_recovery_stopped_at_any_rename_lose_no_original() {
    stopped_saves_lose_no_original(0);
}

#[test]
fn a_split_save_and_its_recovery_stopped_at_any_rename_lose_no_original() {
    stopped_saves_lose_no_original(3);
}

/// A part on the disk that the journal does not name (one left from an older split) would be read after the new ones:
/// refused, however it is numbered; without it the same journal finishes.
#[test]
fn a_stale_part_the_journal_does_not_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let saf = dir.path().join("data.saf");
    let named: [(&str, &[u8]); 3] = [
        ("data.saf.001", b"new 1"),
        ("data.saf.002", b"new 2"),
        ("data.sah", b"new sah"),
    ];
    for (name, bytes) in named {
        put(dir.path(), name, b"old");
        put(dir.path(), &format!("{name}.new"), bytes);
    }
    put(dir.path(), "data.saf.reseal", journal(&named));
    for stale in ["data.saf.003", "DATA.SAF.000", "data.2.saf"] {
        put(dir.path(), stale, b"stale");
        let before = state(dir.path());
        let why = finish_reseal(&saf).expect_err(stale).to_string();
        assert!(why.contains("Nothing was changed"), "{why}");
        assert!(why.contains(stale), "{why}");
        assert_eq!(state(dir.path()), before, "{stale}");
        std::fs::remove_file(dir.path().join(stale)).unwrap();
    }
    finish_reseal(&saf).unwrap();
    assert_eq!(state(dir.path())["data.saf.002"], b"new 2");
}

/// The files take this archive's names, not the letter case a journal wrote.
#[cfg(windows)]
#[test]
fn a_journal_gives_no_file_another_letter_case() {
    for (names, want) in [
        (["DATA.SAF", "Data.SAH"], "data.saf"),
        (["DATA.SAF.001", "Data.SAH"], "data.saf.001"),
        (["DATA.01.SAF", "Data.SAH"], "data.01.saf"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let named = names.map(|n| (n, n.as_bytes()));
        for (name, bytes) in named {
            put(dir.path(), &format!("{name}.new"), bytes);
        }
        put(dir.path(), "data.saf.reseal", journal(&named));
        finish_reseal(&dir.path().join("data.saf")).unwrap();
        let now: Vec<String> = state(dir.path()).into_keys().collect();
        assert_eq!(now, [want, "data.sah"]);
    }
}

/// A journal Windows does not let this account write is told as Windows says it: nobody is told to move it away.
#[cfg(windows)]
#[test]
fn a_journal_that_does_not_open_is_not_called_bad() {
    let dir = tempfile::tempdir().unwrap();
    plain_client(dir.path());
    put(dir.path(), "data.saf.reseal", "any");
    let path = dir.path().join("data.saf.reseal");
    let writable = std::fs::metadata(&path).unwrap().permissions();
    let mut locked = writable.clone();
    locked.set_readonly(true);
    std::fs::set_permissions(&path, locked).unwrap();
    let why = finish_reseal(&dir.path().join("data.saf")).unwrap_err();
    std::fs::set_permissions(&path, writable).unwrap();
    assert_eq!(why.raw_os_error(), Some(5), "{why}");
}

#[cfg(windows)]
thread_local! {
    static HELD: std::cell::RefCell<Vec<std::fs::File>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A rename after which another program (a virus scanner, say) holds each original moved aside against deletion.
#[cfg(windows)]
fn holding(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt as _;
    std::fs::rename(from, to)?;
    if to.extension().is_some_and(|e| e == "replaced") {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(to)?;
        HELD.with_borrow_mut(|held| held.push(file));
    }
    Ok(())
}

#[test]
#[cfg(windows)]
fn a_finished_save_does_not_fail_over_an_original_it_cannot_delete() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "data.saf", b"old saf");
    put(dir.path(), "data.sah", b"old sah");
    put(dir.path(), "data.saf.new", b"new saf");
    put(dir.path(), "data.sah.new", b"new sah");
    let files: [(&str, &[u8]); 2] = [("data.saf", b"new saf"), ("data.sah", b"new sah")];
    put(dir.path(), "data.saf.reseal", journal(&files));
    let saved = put_in_place(&dir.path().join("data.saf"), holding, true);
    HELD.with_borrow_mut(Vec::clear);
    saved.unwrap();
    let after = state(dir.path());
    assert_eq!(after["data.saf"], b"new saf");
    assert_eq!(after["data.sah"], b"new sah");
    assert_eq!(after["data.saf.replaced"], b"old saf");
    assert!(!after.contains_key("data.saf.reseal"));
}
