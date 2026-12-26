//! The records of a build's `.part` files: only the two files a
//! stopped build of the studio's made are removed, found by the folder as Windows finally opens it, and the words say
//! what was removed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::build::{message, new_client, note, record, records_of, run};
use super::build_tests::{folder_plan, listing, never};
use super::tests::state;

/// A build recorded in `records` for the folder `recorded_for`, stopped after it made both its `.part` files in
/// `parts_in` (each noted with its file id as it was made): its token.
pub(super) fn stopped(records: &Path, recorded_for: &Path, parts_in: &Path) -> String {
    let (token, at) = record(records, recorded_for).unwrap();
    for part in studio_formats::sah::build::parts_of(parts_in, &token) {
        std::fs::write(&part, b"PART").unwrap();
        note(&at, &part, &std::fs::File::open(&part).unwrap()).unwrap();
    }
    token
}

/// The names in `dir`.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// A record the studio did not write removes nothing: one named by no token of
/// the studio's form (`backup`), one with no file id for its parts, and one whose part was replaced since it was made.
#[test]
fn a_record_the_studio_did_not_write_removes_nothing() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    let out = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(&records).unwrap();
    let real = std::fs::canonicalize(out.path()).unwrap();
    for (name, folder) in [("backup", out.path()), ("backup2", real.as_path())] {
        std::fs::write(records.join(name), folder.to_string_lossy().as_bytes()).unwrap();
        for pair in ["data.saf", "data.sah"] {
            std::fs::write(out.path().join(format!("{pair}.{name}.part")), b"MINE").unwrap();
        }
    }
    let (no_ids, _) = record(&records, out.path()).unwrap();
    for part in studio_formats::sah::build::parts_of(out.path(), &no_ids) {
        std::fs::write(part, b"MINE").unwrap();
    }
    let replaced = stopped(&records, out.path(), out.path());
    let [saf_part, _] = studio_formats::sah::build::parts_of(out.path(), &replaced);
    std::fs::remove_file(&saf_part).unwrap();
    std::fs::write(&saf_part, b"MINE").unwrap();
    let before = names(out.path());

    let plan = new_client(&state, 4, out.path()).unwrap();
    let ran = run(&plan, &never(), |_, _, _| {}).unwrap();

    assert!(ran.cleared.is_empty(), "{:?}", ran.cleared);
    let mut after = before.clone();
    after.extend(["data.saf".to_owned(), "data.sah".to_owned()]);
    after.sort();
    assert_eq!(names(out.path()), after);
    for name in &before {
        let bytes = std::fs::read(out.path().join(name)).unwrap();
        assert!(bytes == b"MINE" || bytes == b"PART", "{name}");
    }
    assert!(!message(&plan, &ran).contains("removed"));
}

/// A record that cannot be removed once its parts are gone is a warning, not a
/// refusal: the build goes on, and its words say what was removed.
#[test]
fn a_record_that_cannot_be_removed_is_only_a_warning() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    let out = tempfile::tempdir().unwrap();
    let token = stopped(&records, out.path(), out.path());
    let held = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &records.join(&token),
        studio_formats::share::Hold::Reader,
    )
    .unwrap();

    let plan = new_client(&state, 4, out.path()).unwrap();
    let ran = run(&plan, &never(), |_, _, _| {});
    drop(held);

    let ran = ran.unwrap();
    let parts = studio_formats::sah::build::parts_of(out.path(), &token)
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned());
    assert_eq!(ran.cleared, parts);
    let words = message(&plan, &ran);
    assert!(
        words.contains("removed first") && words.contains(&parts[0]),
        "{words}"
    );
    assert_eq!(names(out.path()), ["data.saf", "data.sah"]);
}

/// When the folder of the records cannot be used (a file has its name), a build
/// is refused in plain words that say what to do, and writes nothing.
#[test]
fn a_records_folder_that_cannot_be_used_is_refused_in_plain_words() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    std::fs::create_dir_all(records.parent().unwrap()).unwrap();
    std::fs::write(&records, b"").unwrap();
    let out = tempfile::tempdir().unwrap();
    let plan = new_client(&state, 4, out.path()).unwrap();
    let refused = run(&plan, &never(), |_, _, _| {})
        .map(|_| ())
        .unwrap_err()
        .message;
    assert!(
        refused.contains("keeps a note of each build")
            && refused.contains("a folder you can write to"),
        "{refused}"
    );
    assert!(listing(out.path()).is_empty());
}

/// A stopped build recorded through a junction is cleared by a build into the
/// same folder by its plain spelling, or in other letter case: records name the folder as Windows finally opens it.
#[test]
fn a_stopped_build_recorded_by_another_spelling_is_cleared() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("Out");
    std::fs::create_dir(&out).unwrap();
    let link = dir.path().join("Link");
    super::build_guard_tests::junction(&link, &out);
    let upper = match cfg!(windows) {
        true => PathBuf::from(out.to_string_lossy().to_uppercase()),
        false => out.clone(),
    };
    for spelling in [&link, &upper] {
        let token = stopped(&records, spelling, spelling);
        let plan = new_client(&state, 4, &out).unwrap();
        let ran = run(&plan, &never(), |_, _, _| {}).unwrap();
        assert_eq!(ran.cleared.len(), 2, "{token}: {:?}", ran.cleared);
        assert_eq!(names(&out), ["data.saf", "data.sah"]);
        assert_eq!(std::fs::read_dir(&records).unwrap().count(), 0);
        for name in ["data.saf", "data.sah"] {
            std::fs::remove_file(out.join(name)).unwrap();
        }
    }
    crate::legacy::build_guard_tests::remove_junction(&link);
}

/// A build run in full, its folder held and its record kept while it writes, leaves nothing in the
/// studio's folders of the real profile (`%LOCALAPPDATA%\Data Studio\held` and `builds`): a test's state has a
/// profile of its own, and only the studio gives the folder of the holds' notes.
#[test]
fn a_full_build_leaves_nothing_in_the_real_profile() {
    let real = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Data Studio"));
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    let (input, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(input.path().join("a.txt"), b"A").unwrap();
    let named = std::fs::canonicalize(out.path()).unwrap();
    let named = named.to_string_lossy();
    let ours = || -> Vec<PathBuf> {
        let Some(real) = &real else {
            return Vec::new();
        };
        ["held", "builds"]
            .iter()
            .filter_map(|dir| std::fs::read_dir(real.join(dir)).ok())
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(&*named)))
            .collect()
    };
    let (mut seen, mut kept) = (Vec::new(), false);
    let plan = folder_plan(&state, input.path(), 4, out.path()).unwrap();
    run(&plan, &never(), |_, _, _| {
        seen.extend(ours());
        kept |= names(&records).len() == 1;
    })
    .unwrap();
    assert!(kept, "the record was not kept in the test's own profile");
    assert!(seen.is_empty() && ours().is_empty(), "{seen:?}");
}
