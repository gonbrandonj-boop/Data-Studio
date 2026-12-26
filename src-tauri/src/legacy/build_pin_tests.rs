//! A build's folders held from their checks to its end: a link pointed elsewhere
//! after the checks is refused, and nothing is written or packed; and an extraction's own guards.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::build::{new_client, run};
use super::build_guard_tests::junction;
use super::build_tests::{folder_plan, never};
use super::tests::state;

/// The names in `dir`.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `link`, a junction, pointed at `target` instead.
fn repoint(link: &Path, target: &Path) {
    crate::legacy::build_guard_tests::remove_junction(link);
    junction(link, target);
}

/// The folder for the new client chosen through a junction that passed the checks, then
/// pointed at a dummy key folder or at a client's subfolder (both refused when chosen directly). The build is refused,
/// naming neither, and nothing is written anywhere. Meanwhile the folder checked can be neither moved nor removed.
#[test]
fn a_folder_for_the_new_client_pointed_elsewhere_after_its_checks_is_refused() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let ordinary = dir.path().join("Ordinary");
    let keys = dir.path().join("Store").join("Keys");
    let sub = dir.path().join("Client").join("Sub");
    for folder in [&ordinary, &keys, &sub] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(dir.path().join("Client").join("data.sah"), b"").unwrap();
    std::fs::write(dir.path().join("Client").join("data.saf"), b"").unwrap();
    let link = dir.path().join("J");
    for target in [&keys, &sub] {
        junction(&link, &ordinary);
        let plan = new_client(&state, 4, &link).unwrap();
        repoint(&link, target);
        let refused = run(&plan, &never(), |_, _, _| {})
            .map(|_| ())
            .unwrap_err()
            .message;
        assert!(refused.contains("leads to another folder now"), "{refused}");
        assert!(
            !refused.contains("Store") && !refused.contains("Client"),
            "{refused}"
        );
        assert!(names(target).is_empty(), "{:?}", names(target));
        assert!(names(&ordinary).is_empty(), "{:?}", names(&ordinary));
        assert!(!cfg!(windows) || std::fs::rename(&ordinary, dir.path().join("Moved")).is_err());
        assert!(!cfg!(windows) || std::fs::remove_dir(&ordinary).is_err());
        drop(plan);
        crate::legacy::build_guard_tests::remove_junction(&link);
    }
}

/// The folder built from, chosen through a junction and screened, then pointed at a
/// dummy key folder holding a file of the same name and size. The build is refused and no byte of it is packed.
#[test]
fn a_folder_built_from_pointed_elsewhere_after_its_checks_is_refused() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("In");
    let keys = dir.path().join("Store").join("Keys");
    std::fs::create_dir_all(&input).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(input.join("a.txt"), b"ORDINARY").unwrap();
    std::fs::write(keys.join("a.txt"), b"KEYDUMMY").unwrap();
    let link = dir.path().join("JI");
    junction(&link, &input);
    let out = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &link, 4, out.path()).unwrap();
    repoint(&link, &keys);
    let refused = run(&plan, &never(), |_, _, _| {})
        .map(|_| ())
        .unwrap_err()
        .message;
    assert!(refused.contains("leads to another folder now"), "{refused}");
    assert!(!refused.contains("Store"), "{refused}");
    assert!(names(out.path()).is_empty(), "{:?}", names(out.path()));
    drop(plan);
    crate::legacy::build_guard_tests::remove_junction(&link);
}

/// Every file a build from a folder reads is checked, as opened, to lie in the folder as it was checked. A
/// subfolder put back as a junction to a dummy key folder after the plan is refused at its file, by its name in the
/// folder, and no byte of it is packed.
#[test]
fn a_file_that_leads_out_of_the_folder_built_from_is_never_packed() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("In");
    let keys = dir.path().join("Store").join("Keys");
    std::fs::create_dir_all(input.join("Sub")).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    std::fs::write(input.join("Sub").join("b.txt"), b"ORDINARY").unwrap();
    std::fs::write(keys.join("b.txt"), b"KEYDUMMY").unwrap();
    let out = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &input, 4, out.path()).unwrap();
    std::fs::remove_dir_all(input.join("Sub")).unwrap();
    junction(&input.join("Sub"), &keys);
    let refused = run(&plan, &never(), |_, _, _| {})
        .map(|_| ())
        .unwrap_err()
        .message;
    assert!(
        refused.replace("Sub/", r"Sub\").contains(r"Sub\b.txt")
            && refused.contains("outside the folder"),
        "{refused}"
    );
    assert!(!refused.contains("Store"), "{refused}");
    assert!(names(out.path()).is_empty(), "{:?}", names(out.path()));
    drop(plan);
    crate::legacy::build_guard_tests::remove_junction(&input.join("Sub"));
}

/// An extraction counts as its own only the folders it made itself, one at a time; a folder that
/// another program made after the extraction looked (here `New`) is not its own, and stays when it is refused.
#[test]
fn a_refused_extraction_removes_only_the_folders_it_made_itself() {
    use crate::commands::extract_job::{make_dest, unmake};
    let dir = tempfile::tempdir().unwrap();
    let new = dir.path().join("New");
    let deeper = new.join("Deeper");
    let seen_missing = |d: &Path| d == new || d == deeper;
    std::fs::create_dir(&new).unwrap();
    let made = make_dest(&deeper, seen_missing).unwrap();
    assert_eq!(made, std::slice::from_ref(&deeper));
    unmake(&made);
    assert!(new.is_dir() && !deeper.exists());
    let made = make_dest(&deeper, |d| !d.exists()).unwrap();
    std::fs::write(deeper.join("kept.txt"), b"K").unwrap();
    unmake(&made);
    assert!(deeper.join("kept.txt").is_file());
}

/// `run` with `at` run at each step of the pins and the extraction's checks ([`super::build_pin::step`]).
fn with_steps<T>(at: impl FnMut(&str) + 'static, run: impl FnOnce() -> T) -> T {
    super::build_pin::AT_STEP.set(Some(Box::new(at)));
    let done = run();
    super::build_pin::AT_STEP.set(None);
    done
}

/// The words of a refused new client into `out`, with `at` run at each step of its pin.
fn refused_new_client(out: &Path, at: impl FnMut(&str) + 'static) -> String {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let plan = with_steps(at, || new_client(&state, 4, out));
    plan.map(|_| ()).unwrap_err().message
}

/// The folder for the new client swapped for a junction to another folder just before
/// the pin opens it, and put back just after: the folder held is not the one the build would write in, so it is
/// refused, and nothing is written in either.
#[test]
fn a_pin_that_holds_another_folder_than_the_one_it_names_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (out, away, other) = (
        dir.path().join("Out"),
        dir.path().join("Away"),
        dir.path().join("Other"),
    );
    for folder in [&out, &other] {
        std::fs::create_dir(folder).unwrap();
    }
    let (o, a, t) = (out.clone(), away.clone(), other.clone());
    let refused = refused_new_client(&out, move |step| match step {
        "resolved" => {
            std::fs::rename(&o, &a).unwrap();
            junction(&o, &t);
        }
        "opened" => {
            crate::legacy::build_guard_tests::remove_junction(&o);
            std::fs::rename(&a, &o).unwrap();
        }
        _ => {}
    });
    assert!(refused.contains("leads to another folder now"), "{refused}");
    assert!(!refused.contains("Other"), "{refused}");
    assert!(names(&out).is_empty() && names(&other).is_empty());
}

/// A file below the folder built from that a junction put there after the checks
/// leads into a dummy key folder is refused before it is opened to be read: here the dummy key is held by another
/// program with no sharing, and the refusal is still the studio's own words, naming the file in the folder only.
#[test]
fn a_file_through_a_link_into_key_material_is_refused_before_it_is_opened() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("In");
    let keys = dir.path().join("Store").join("Keys");
    std::fs::create_dir_all(input.join("Sub")).unwrap();
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    std::fs::write(input.join("Sub").join("b.txt"), b"ORDINARY").unwrap();
    std::fs::write(keys.join("b.txt"), b"KEYDUMMY").unwrap();
    let out = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &input, 4, out.path()).unwrap();
    std::fs::remove_dir_all(input.join("Sub")).unwrap();
    junction(&input.join("Sub"), &keys);
    let held = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &keys.join("b.txt"),
        studio_formats::share::Hold::Alone,
    )
    .unwrap();
    let refused = run(&plan, &never(), |_, _, _| {})
        .map(|_| ())
        .unwrap_err()
        .message;
    drop(held);
    assert!(
        refused.replace("Sub/", r"Sub\").contains(r"Sub\b.txt")
            && refused.contains("outside the folder"),
        "{refused}"
    );
    assert!(
        !refused.contains("Store") && !refused.contains("os error"),
        "{refused}"
    );
    assert!(names(out.path()).is_empty(), "{:?}", names(out.path()));
    drop(plan);
    crate::legacy::build_guard_tests::remove_junction(&input.join("Sub"));
}
