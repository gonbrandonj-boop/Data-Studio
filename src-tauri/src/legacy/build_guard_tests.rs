//! A build's guards: the `.part` files it removes, key folders however they are
//! reached, the folder's lock, case-sensitive folders, and a log that names no path.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::build::{FOLDER_LABEL, message, new_client, rebuild, records_of, run};
use super::build_record_tests::stopped as stopped_build;
use super::build_tests::{files, folder_plan, listing, never, ran, refusal};
use super::tests::{client, state};
use crate::commands::legacy_open::open;

/// The files of `dir` by name, with their bytes.
fn named(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    files(dir)
}

/// `path` opened for its attributes alone, as a virus scanner looks at a file; Linux has no such right.
#[cfg(windows)]
fn attributes_only(path: &std::path::Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new()
        .access_mode(0x80)
        .open(path)
        .unwrap()
}

#[cfg(not(windows))]
fn attributes_only(path: &std::path::Path) -> std::fs::File {
    std::fs::File::open(path).unwrap()
}

/// A build records its token before it writes its `.part` files; the next build into
/// the folder removes only the two files of a recorded token that no build holds, says so, and names every other file
/// named like one, which it keeps: look-alikes, a token recorded for another folder, a part held open.
#[test]
fn only_the_part_files_of_a_recorded_stopped_build_are_removed() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    let out = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let names = [
        "data.saf.backup.part",
        "Data.Saf.My Old Copy.part",
        "data.saf..part",
        "data.sah.Attr12.part",
        "data.saf.part",
        "data.sah.part",
        "data.safe.x.part",
        "data.saf.x.part.txt",
        "data.saf.studio-00000000000000aa.part",
    ];
    for name in names {
        std::fs::write(out.path().join(name), b"MINE").unwrap();
    }
    // Killed while they wrote: one into this folder, one into another; a third still runs here (its part is held).
    let stopped = stopped_build(&records, out.path(), out.path());
    let other = stopped_build(&records, elsewhere.path(), out.path());
    let running = stopped_build(&records, out.path(), out.path());
    let before = named(out.path());
    let [held_part, _] = studio_formats::sah::build::parts_of(out.path(), &running);
    let held = studio_formats::share::open(
        std::fs::OpenOptions::new().read(true),
        &held_part,
        studio_formats::share::Hold::Alone,
    )
    .unwrap();
    let attributes = attributes_only(&out.path().join("data.sah.Attr12.part"));

    let plan = new_client(&state, 4, out.path()).unwrap();
    let ran = run(&plan, &never(), |_, _, _| {}).unwrap();
    drop((held, attributes));

    assert_eq!(ran.cleared.len(), 2);
    let mut after = before.clone();
    for part in studio_formats::sah::build::parts_of(out.path(), &stopped) {
        after.remove(&part.file_name().unwrap().to_string_lossy().into_owned());
    }
    after.insert(
        "data.sah".to_owned(),
        std::fs::read(out.path().join("data.sah")).unwrap(),
    );
    after.insert("data.saf".to_owned(), Vec::new());
    assert_eq!(named(out.path()), after);
    let words = message(&plan, &ran);
    assert!(
        words.contains("2 .part files a stopped build had left there were removed first"),
        "{words}"
    );
    assert!(
        words.contains("left as they are") && words.contains("data.saf.backup.part"),
        "{words}"
    );
    assert!(!words.contains("data.saf.part,"), "{words}");
    // The record of the build that was cleared is gone, and so is this build's own; the other two stay.
    let mut left: Vec<String> = std::fs::read_dir(&records)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    let mut kept = vec![other.clone(), running.clone()];
    kept.sort();
    assert_eq!(left, kept);
}

/// A Cancel and a failure say what was removed first too; neither leaves a record.
#[test]
fn a_cancel_or_a_failure_says_what_was_removed_first() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let records = records_of(&state).unwrap();
    for cancel in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("Data");
        std::fs::create_dir(&input).unwrap();
        std::fs::write(input.join("a.txt"), b"A").unwrap();
        let out = tempfile::tempdir().unwrap();
        stopped_build(&records, out.path(), out.path());
        let plan = folder_plan(&state, &input, 4, out.path()).unwrap();
        if !cancel {
            std::fs::remove_file(input.join("a.txt")).unwrap();
        }
        let words = match run(&plan, &AtomicBool::new(cancel), |_, _, _| {}) {
            Ok(ran) => message(&plan, &ran),
            Err(e) => e.message,
        };
        assert!(words.contains("removed first"), "{words}");
        assert!(listing(out.path()).is_empty(), "{words}");
        assert_eq!(std::fs::read_dir(&records).unwrap().count(), 0);
    }
}

/// Makes `link` a junction to `target`.
#[cfg(windows)]
pub(crate) fn junction(link: &Path, target: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([link, target])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(not(windows))]
pub(crate) fn junction(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// Removes the link [`junction`] made, and nothing it leads to.
pub(crate) fn remove_junction(link: &Path) {
    if cfg!(windows) {
        std::fs::remove_dir(link).unwrap();
    } else {
        std::fs::remove_file(link).unwrap();
    }
}

/// A build from a folder is called by no path, so its log names none.
#[test]
fn a_build_from_a_folder_is_called_by_no_path() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    let out = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &input, 4, out.path()).unwrap();
    assert_eq!(plan.label, FOLDER_LABEL);
    assert!(!FOLDER_LABEL.contains(':'));
}

/// A folder another build (or a studio saving it) writes is refused before the job and in it.
#[test]
fn a_folder_another_build_writes_is_refused() {
    use studio_formats::archive::folder_write::FolderLock;
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let out = tempfile::tempdir().unwrap();
    let plan = new_client(&state, 4, out.path()).unwrap();
    let lock = FolderLock::take(out.path()).unwrap().unwrap();
    let refused = refusal(new_client(&state, 6, out.path()));
    let holder = "being written by a save of a folder project in this studio";
    assert!(refused.contains(holder), "{refused}");
    let failed = run(&plan, &never(), |_, _, _| {})
        .map(|_| ())
        .unwrap_err()
        .message;
    assert!(failed.contains(holder), "{failed}");
    drop(lock);
    assert!(listing(out.path()).is_empty());
    ran(&plan);
    assert!(out.path().join("data.sah").is_file());
}

/// Makes `folder`, with Windows' case-sensitive setting on (fsutil; no administrator needed on this PC).
#[cfg(windows)]
fn case_sensitive(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
    let made = std::process::Command::new("fsutil")
        .args(["file", "setCaseSensitiveInfo"])
        .arg(folder)
        .arg("enable")
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    // fsutil answers 0 even when Windows refuses the setting, so ask it back
    let asked = std::process::Command::new("fsutil")
        .args(["file", "queryCaseSensitiveInfo"])
        .arg(folder)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&asked.stdout);
    assert!(said.contains("enabled"), "not made case-sensitive: {said}");
}

/// Every folder here tells letter case apart.
#[cfg(not(windows))]
fn case_sensitive(folder: &Path) {
    std::fs::create_dir_all(folder).unwrap();
}

/// A user may turn the case-sensitive setting on only where they may delete what a folder holds: their own temp
/// folder, not the D: work folder the checks' temp folders now live in ("Access is denied" there).
fn user_temp() -> tempfile::TempDir {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Temp"))
        .unwrap_or_else(std::env::temp_dir);
    tempfile::tempdir_in(base).unwrap()
}

/// A folder that tells apart names differing only in letter case is refused in words: the game reads names in
/// any letter case. Made with fsutil (no administrator needed on this PC), at the top and below it.
#[test]
fn a_case_sensitive_folder_is_refused() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = user_temp();
    let out = tempfile::tempdir().unwrap();
    let top = dir.path().join("Top");
    case_sensitive(&top);
    std::fs::write(top.join("a.txt"), b"A").unwrap();
    if !cfg!(windows) {
        // There a folder is refused for the two names themselves, not for a setting.
        std::fs::write(top.join("A.TXT"), b"B").unwrap();
    }
    let below = dir.path().join("Below");
    case_sensitive(&below.join("Item"));
    std::fs::write(below.join("x.txt"), b"X").unwrap();
    std::fs::write(below.join("Item").join("Item.txt"), b"1").unwrap();
    std::fs::write(below.join("Item").join("ITEM.TXT"), b"2").unwrap();
    for (input, folder) in [(&top, top.clone()), (&below, below.join("Item"))] {
        let refused = refusal(folder_plan(&state, input, 6, out.path()));
        assert!(refused.contains("letter case"), "{refused}");
        assert!(refused.contains(&folder.display().to_string()), "{refused}");
    }
    assert!(listing(out.path()).is_empty());
}

/// One order: while an extraction writes a folder (its job holds the folder's lock), a build into it is refused
/// before its job and in it; the extraction ends well.
#[test]
fn a_build_refuses_a_folder_an_extraction_writes() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let id = open(&state, &client(&dir.path().join("Client"), false))
        .unwrap()
        .id;
    let opened = state.archive(id).unwrap();
    let out = tempfile::tempdir().unwrap();
    let late = new_client(&state, 4, out.path()).unwrap();
    let mut refused = Vec::new();
    let (report, _) = crate::commands::extract_job::extract_locked(
        &opened.pack,
        &[0],
        out.path(),
        &studio_formats::archive::extract::ExtractOptions::overwrite(false),
        &never(),
        |_, _| {
            refused.push(refusal(new_client(&state, 6, out.path())));
            refused.push(
                run(&late, &never(), |_, _, _| {})
                    .map(|_| ())
                    .unwrap_err()
                    .message,
            );
        },
    )
    .unwrap();
    assert_eq!((report.written, report.failed), (1, 0));
    assert!(!refused.is_empty());
    for words in refused {
        assert!(words.contains("an extraction in this studio"), "{words}");
    }
    assert!(!out.path().join("data.sah").exists());
}

/// The other order: while a build writes a folder, an extraction into it is refused before it writes a file.
#[test]
fn an_extraction_refuses_a_folder_a_build_writes() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let id = open(&state, &client(&dir.path().join("Client"), false))
        .unwrap()
        .id;
    let opened = state.archive(id).unwrap();
    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    let out = tempfile::tempdir().unwrap();
    let plan = folder_plan(&state, &input, 4, out.path()).unwrap();
    let mut refused = Vec::new();
    run(&plan, &never(), |_, _, _| {
        let tried = crate::commands::extract_job::extract_locked(
            &opened.pack,
            &[0],
            out.path(),
            &studio_formats::archive::extract::ExtractOptions::overwrite(false),
            &never(),
            |_, _| {},
        );
        refused.push(tried.unwrap_err().to_string());
    })
    .unwrap();
    assert!(!refused.is_empty());
    for words in refused {
        assert!(
            words.contains("being written by a build in this studio")
                && words.contains("nothing was extracted"),
            "{words}"
        );
    }
    let mut names: Vec<String> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["data.saf", "data.sah"]);
}

/// A writing job also refuses a folder above or below one another job writes: a build into a subfolder of a
/// folder an extraction writes, and an extraction into the parent of a folder a build writes.
#[test]
fn a_folder_above_or_below_one_a_job_writes_is_refused() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let id = open(&state, &client(&dir.path().join("Client"), false))
        .unwrap()
        .id;
    let opened = state.archive(id).unwrap();
    let options = studio_formats::archive::extract::ExtractOptions::overwrite(false);
    let extract = |dest: &Path, during: &mut dyn FnMut()| {
        crate::commands::extract_job::extract_locked(
            &opened.pack,
            &[0],
            dest,
            &options,
            &never(),
            |_, _| during(),
        )
    };
    let top = tempfile::tempdir().unwrap();
    let sub = top.path().join("Sub");
    std::fs::create_dir(&sub).unwrap();

    let mut refused = None;
    extract(top.path(), &mut || {
        refused = Some(refusal(new_client(&state, 4, &sub)))
    })
    .unwrap();
    let refused = refused.unwrap();
    assert!(refused.contains("being written"), "{refused}");
    assert!(!sub.join("data.sah").exists());

    let input = dir.path().join("Data");
    std::fs::create_dir(&input).unwrap();
    std::fs::write(input.join("a.txt"), b"A").unwrap();
    let parent = tempfile::tempdir().unwrap();
    let below = parent.path().join("Out");
    std::fs::create_dir(&below).unwrap();
    let plan = folder_plan(&state, &input, 4, &below).unwrap();
    let mut tried = None;
    run(&plan, &never(), |_, _, _| {
        tried = Some(extract(parent.path(), &mut || {}))
    })
    .unwrap();
    let tried = tried.unwrap().unwrap_err().to_string();
    assert!(tried.contains("nothing was extracted"), "{tried}");
    let names: Vec<_> = std::fs::read_dir(parent.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["Out"]);
}

/// A rebuild reads the client through the handle the open client holds. Opened
/// through a junction that is then pointed at another client of the same size, every byte of whose data.saf differs,
/// the rebuild still packs the opened client's bytes.
#[test]
fn a_rebuild_reads_the_client_it_opened_when_its_junction_is_pointed_elsewhere() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let first = client(&dir.path().join("C1"), false);
    let other = dir.path().join("C2");
    std::fs::create_dir(&other).unwrap();
    std::fs::copy(&first, other.join("data.sah")).unwrap();
    let bytes = std::fs::read(first.with_extension("saf")).unwrap();
    let flipped: Vec<u8> = bytes.iter().map(|b| b ^ 0x20).collect();
    std::fs::write(other.join("data.saf"), &flipped).unwrap();
    let link = dir.path().join("J");
    junction(&link, first.parent().unwrap());
    let id = open(&state, &link.join("data.sah")).unwrap().id;
    let out = tempfile::tempdir().unwrap();
    let plan = rebuild(&state, id, out.path()).unwrap();
    remove_junction(&link);
    junction(&link, &other);

    ran(&plan);

    let opened = state.archive(id).unwrap();
    let files = opened.pack.client().index().files();
    let of = |saf: &[u8]| -> Vec<u8> {
        files
            .iter()
            .flat_map(|(_, f)| saf[f.offset as usize..][..f.size as usize].to_vec())
            .collect()
    };
    let built = std::fs::read(out.path().join("data.saf")).unwrap();
    assert!(
        built != of(&flipped),
        "the rebuild packed the other client's bytes"
    );
    assert!(
        built == of(&bytes),
        "the rebuild did not pack the opened client's bytes"
    );
    drop(opened);
    crate::commands::archive::close(&state, id).unwrap();
    remove_junction(&link);
}

/// An ordinary folder whose first lettered name ends in a dot or a space
/// is not taken for a case-sensitive one (Windows' own spelling of the other letter case drops that dot or space).
#[test]
fn a_name_ending_in_a_dot_or_a_space_is_no_sign_of_a_case_sensitive_folder() {
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    for (folder, odd, beside) in [("F1", "abc.", None), ("F2", "Abc ", Some("b.txt"))] {
        let input = dir.path().join(folder);
        std::fs::create_dir(&input).unwrap();
        let odd = match cfg!(windows) {
            true => format!(r"\\?\{}\{odd}", input.display()),
            false => format!("{}/{odd}", input.display()),
        };
        std::fs::write(&odd, b"X").unwrap();
        if let Some(beside) = beside {
            std::fs::write(input.join(beside), b"B").unwrap();
        }
        let planned = folder_plan(&state, &input, 4, out.path());
        std::fs::remove_file(&odd).unwrap();
        if let Err(e) = planned {
            assert!(!e.message.contains("letter case"), "{odd}: {}", e.message);
        }
    }
}

/// A build waits for its folder as a save does (2 s): it goes on once a brief hold ends, and after its
/// wait it names what still holds the folder.
#[test]
fn a_build_waits_for_its_folder_and_names_what_holds_it() {
    use std::time::{Duration, Instant};
    use studio_formats::archive::folder_write::FolderLock;
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let out = tempfile::tempdir().unwrap();
    let plan = new_client(&state, 4, out.path()).unwrap();
    std::thread::scope(|s| {
        let brief = FolderLock::take(out.path()).unwrap().unwrap();
        s.spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(brief);
        });
        ran(&plan);
    });
    assert!(out.path().join("data.sah").is_file());
    let other = tempfile::tempdir().unwrap();
    let _long = FolderLock::take_for(other.path(), "an extraction")
        .unwrap()
        .unwrap();
    let started = Instant::now();
    let refused = refusal(new_client(&state, 4, other.path()));
    assert!(
        started.elapsed() >= Duration::from_millis(1900),
        "{refused}"
    );
    assert!(
        refused.contains("is being written by an extraction in this studio"),
        "{refused}"
    );
}

/// An extraction waits for its folder as a build does; refused, it names what holds the folder
/// and removes the empty folders it made for itself, and nothing else.
#[test]
fn a_refused_extraction_names_the_holder_and_leaves_no_folder_it_made() {
    use std::time::Duration;
    use studio_formats::archive::folder_write::FolderLock;
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let dir = tempfile::tempdir().unwrap();
    let id = open(&state, &client(&dir.path().join("Client"), false))
        .unwrap()
        .id;
    let opened = state.archive(id).unwrap();
    let options = studio_formats::archive::extract::ExtractOptions::overwrite(false);
    let extract = |dest: &Path| {
        crate::commands::extract_job::extract_locked(
            &opened.pack,
            &[0],
            dest,
            &options,
            &never(),
            |_, _| {},
        )
    };
    let held = tempfile::tempdir().unwrap();
    std::thread::scope(|s| {
        let brief = FolderLock::take(held.path()).unwrap().unwrap();
        s.spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(brief);
        });
        assert_eq!(extract(&held.path().join("Brief")).unwrap().0.written, 1);
    });
    let _long = FolderLock::take_for(held.path(), "a build")
        .unwrap()
        .unwrap();
    let words = extract(&held.path().join("New").join("Deeper"))
        .unwrap_err()
        .to_string();
    assert!(
        words.contains("is being written by a build in this studio")
            && words.contains("nothing was extracted"),
        "{words}"
    );
    assert!(!held.path().join("New").exists());
    let there = held.path().join("There");
    std::fs::create_dir(&there).unwrap();
    assert!(extract(&there).is_err());
    assert!(there.is_dir());
}
