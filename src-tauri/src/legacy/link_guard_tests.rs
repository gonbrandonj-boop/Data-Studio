//! An extraction writes nothing
//! through a link inside its folder that leads outside it or into key material, and a file that is the same
//! file on disk as key material the studio knows is packed by no build, patch or import; nor is any
//! file with other names on disk (hard links). Dummy keys and junk files in temporary folders only.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::archive::extract::{ExtractOptions, ExtractReport};

use super::build::run;
use super::build_guard_tests::junction;
use super::build_tests::{files, folder_plan, listing, never};
use super::changes_tests::{Opened, copies, write};
use super::import::{import, import_plan, replace};
use super::patch::{self, PatchFrom};
use super::tests::{client, refusal, state};
use crate::commands::extract_job::extract_locked;
use crate::commands::legacy_open::open;

/// Every entry of a test client extracted into `out` as the app's jobs extract (no Overwrite); the report, and the
/// names of the entries under `Effect`.
fn extract_all(out: &Path) -> (ExtractReport, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = open(&state, &client(&dir.path().join("Client"), false))
        .unwrap()
        .id;
    let opened = state.archive(id).unwrap();
    let pack = &opened.pack;
    let all: Vec<usize> = (0..pack.entries().len()).collect();
    let effect = (all.iter().map(|&i| pack.display_name(i)))
        .filter(|name| name.starts_with("Effect"))
        .collect();
    let options = ExtractOptions::overwrite(false);
    let (report, _) = extract_locked(pack, &all, out, &options, &never(), |_, _| {}).unwrap();
    (report, effect)
}

/// The entries `effect` failed, in words that name no path; the rest went on (`readme.txt` is in `out`).
fn failed_by_name(report: &ExtractReport, effect: &[String], out: &Path, temp: &Path) {
    assert_eq!(effect.len(), 3, "{effect:?}");
    for name in effect {
        assert!(report.failed_names.contains(name), "{name}: {report:?}");
    }
    let words = report.first_failure.clone().unwrap();
    assert!(
        words.contains("Effect") && words.contains("nothing was written for it"),
        "{words}"
    );
    let temp = temp.display().to_string();
    assert!(
        !words.contains(&temp) && !words.contains("Keys") && !words.contains(":\\"),
        "the words name no path: {words}"
    );
    assert_eq!(std::fs::read(out.join("readme.txt")).unwrap(), b"hello");
}

/// `Out` is an ordinary folder and `Out\Effect` a junction to a dummy `Keys` folder. Nothing is written
/// there, and each entry below `Effect` fails by name.
#[test]
fn an_extraction_writes_nothing_through_a_junction_into_a_key_folder() {
    let dir = tempfile::tempdir().unwrap();
    let keys = dir.path().join("Store").join("Keys");
    write(&keys.join("dummy.key"), b"KEYDUMMY");
    let out = dir.path().join("Out");
    std::fs::create_dir(&out).unwrap();
    junction(&out.join("Effect"), &keys);
    let (report, effect) = extract_all(&out);
    let only_its_own = BTreeMap::from([("dummy.key".to_owned(), b"KEYDUMMY".to_vec())]);
    assert_eq!(
        files(&keys),
        only_its_own,
        "nothing was written in the key folder"
    );
    failed_by_name(&report, &effect, &out, dir.path());
}

/// A junction inside the extraction folder to an ordinary folder outside it is refused the same way: it leads outside.
#[test]
fn an_extraction_writes_nothing_through_a_junction_to_a_folder_outside_it() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = dir.path().join("Elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    let out = dir.path().join("Out");
    std::fs::create_dir(&out).unwrap();
    junction(&out.join("Effect"), &elsewhere);
    let (report, effect) = extract_all(&out);
    assert!(listing(&elsewhere).is_empty(), "{:?}", listing(&elsewhere));
    failed_by_name(&report, &effect, &out, dir.path());
}

/// An ordinary extraction is unchanged: into a folder already there, and through a junction that stays inside the
/// extraction folder, every file below `Effect` is written.
#[test]
fn an_ordinary_extraction_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("Plain");
    std::fs::create_dir_all(plain.join("Effect")).unwrap();
    let inner = dir.path().join("Inner");
    std::fs::create_dir_all(inner.join("Real")).unwrap();
    junction(&inner.join("Effect"), &inner.join("Real"));
    for (out, effect_in) in [(&plain, plain.join("Effect")), (&inner, inner.join("Real"))] {
        let (report, effect) = extract_all(out);
        assert!(
            effect.iter().all(|n| !report.failed_names.contains(n)),
            "{report:?}"
        );
        let written = files(&effect_in.join("DDS"));
        assert_eq!(written["FireA02.dds"], b"FIREA02");
        assert_eq!(written["fire_r2.dds"], b"FIRE-R2");
        assert_eq!(written["b.dds"], b"B");
    }
}

/// Probe H4hard: `<input>\a.txt` is a hard link to `key`, beside an ordinary `b.txt`.
fn linked_input(input: &Path, key: &Path) -> PathBuf {
    write(&input.join("b.txt"), b"B");
    let a = input.join("a.txt");
    std::fs::hard_link(key, &a).unwrap();
    a
}

/// `<input>\a.txt` is a second name on disk (a hard link) of `<dir>\plain.txt`, a junk file that is no key, beside
/// an ordinary `b.txt`.
fn second_name(dir: &Path, input: &Path) -> PathBuf {
    let plain = dir.join("plain.txt");
    if !plain.exists() {
        write(&plain, b"JUNK");
    }
    linked_input(input, &plain)
}

/// The words for a file with other names on disk name it and say how to go on.
fn says_other_names(words: &str) {
    assert!(
        words.contains("a.txt")
            && words.contains(
                "it has other names on disk (hard links); copy it to a file of its own first"
            ),
        "{words}"
    );
}

/// A build from a folder, and a patch of it, refuse a file with other names on disk, with nothing written.
#[test]
fn a_file_with_other_names_on_disk_is_packed_by_no_build_or_patch() {
    let o = Opened::new(false);
    let d = o.dir.path();
    let input = d.join("In");
    second_name(d, &input);
    let out = d.join("Out");
    std::fs::create_dir(&out).unwrap();
    let plan = folder_plan(&o.state, &input, 4, &out).unwrap();
    let built = run(&plan, &never(), |_, _, _| {}).map(|_| ());
    says_other_names(&built.unwrap_err().message);
    assert!(listing(&out).is_empty(), "{:?}", listing(&out));
    let from = PatchFrom::Folder { folder: input };
    let cancel = AtomicBool::new(false);
    let making = patch::making(&o.state, &from, &out, 7, &cancel)
        .unwrap()
        .unwrap();
    let patched = patch::run(&making, "2026-12-12 10.05.33", &cancel, |_, _, _| {}).map(|_| ());
    says_other_names(&patched.unwrap_err().message);
    assert!(listing(&out).is_empty(), "{:?}", listing(&out));
}

/// Import (of the file, and of its folder), its plan, and Replace refuse a file with other names on disk, before
/// anything is copied or kept.
#[test]
fn a_file_with_other_names_on_disk_is_imported_by_no_import_or_replace() {
    let o = Opened::new(false);
    let d = o.dir.path();
    let s = o.seen();
    let input = d.join("In");
    let a = second_name(d, &input);
    for paths in [vec![a.clone()], vec![input.clone()]] {
        says_other_names(&refusal(import_plan(&o.state, o.id, &s, 0, &paths)));
        says_other_names(&refusal(import(&o.state, o.id, &s, 0, &paths, &[], None)));
    }
    says_other_names(&refusal(replace(&o.state, o.id, &s, 0, &a)));
    assert!(
        copies(&o.state, o.id).is_empty(),
        "{:?}",
        copies(&o.state, o.id)
    );
    assert!(o.texts().is_empty(), "{:?}", o.texts());
}

/// A second name made after the plan's check, as the copy starts, is refused on the handle the copy reads; nothing
/// is kept.
#[test]
fn a_second_name_made_as_the_copy_starts_is_refused_on_the_handle_read() {
    let o = Opened::new(false);
    let d = o.dir.path();
    let a = write(&d.join("In").join("a.txt"), b"JUNK");
    let (from, to) = (a.clone(), d.join("second.txt"));
    let link = move || drop(std::fs::hard_link(&from, &to));
    super::import::COPY_HOOK.with(|hook| *hook.borrow_mut() = Some(Box::new(link)));
    let imported = import(&o.state, o.id, &o.seen(), 0, &[a], &[], None);
    super::import::COPY_HOOK.with(|hook| *hook.borrow_mut() = None);
    says_other_names(&refusal(imported));
    assert!(
        copies(&o.state, o.id).is_empty(),
        "{:?}",
        copies(&o.state, o.id)
    );
    assert!(o.texts().is_empty(), "{:?}", o.texts());
}
