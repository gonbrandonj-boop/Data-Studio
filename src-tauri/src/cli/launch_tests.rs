//! A start with one `.sah` or `.patch` opens it in the GUI; anything else alone is refused in
//! words; every command runs as before. Key material is refused by its name before any file call,
//! on crafted temporary folders only: no real key folder is named or touched.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsString;
use std::path::PathBuf;

use super::*;

#[test]
fn a_lone_path_that_is_missing_or_of_another_kind_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, b"x").unwrap();
    std::fs::create_dir(dir.path().join("folder.sah")).unwrap();
    let missing = dir.path().join("gone").join("data.sah");
    let cases = [
        (missing.clone(), "does not exist"),
        (
            text.clone(),
            "is not a client archive (.sah) or a patch (.patch)",
        ),
        (dir.path().join("folder.sah"), "is a folder, not a file"),
        (
            PathBuf::from("/?"),
            "is not a client archive (.sah) or a patch (.patch)",
        ),
    ];
    for (path, words) in cases {
        let args = [OsString::from("studio.exe"), path.clone().into_os_string()];
        assert_eq!(
            main_from_args(args.clone()),
            Some(EXIT_USAGE),
            "{}",
            path.display()
        );
        let e = launch_file(&args[1..]).unwrap().unwrap_err();
        assert!(e.contains(words), "{}: {e}", path.display());
    }
    assert!(!missing.parent().unwrap().exists());
}

#[test]
fn key_material_is_refused_by_its_name_in_words_that_name_no_path() {
    // A key file and folders named Keys, made here; the files in them are never read.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let made = [
        root.join("Keys").join("data.sah"),
        root.join("a").join("KEYS").join("b").join("ps0001.patch"),
        root.join("archive.key"),
    ];
    for file in &made {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, b"x").unwrap();
    }
    // Refused before any file call: one that is not there is refused as key material, not as missing.
    let not_there = root.join("Keys").join("gone").join("data.sah");
    for path in made.iter().chain([&not_there]) {
        let args = [OsString::from("studio.exe"), path.clone().into_os_string()];
        assert_eq!(
            main_from_args(args.clone()),
            Some(EXIT_USAGE),
            "{}",
            path.display()
        );
        let e = launch_file(&args[1..]).unwrap().unwrap_err();
        assert_eq!(e, KEY_FILE_REFUSED, "{}", path.display());
    }
    assert!(KEY_FILE_REFUSED.contains("Nothing was read"));
    // A folder whose name only holds the word is not one of them.
    let near = root.join("Keystone").join("monkeys").join("data.sah");
    std::fs::create_dir_all(near.parent().unwrap()).unwrap();
    std::fs::write(&near, b"x").unwrap();
    let args = [OsString::from("studio.exe"), near.clone().into_os_string()];
    assert_eq!(main_from_args(args), None);
}

#[test]
fn the_ui_open_refuses_key_material_in_the_same_words_and_opens_a_normal_client() {
    // `legacy_open`'s entry, which a dropped or picked file and the launched one reach: crafted clients only.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut state = crate::state::AppState::default();
    state.profile = Some(root.join("profile"));
    for folder in ["Keys", "keys."] {
        let sah = crate::legacy::tests::client(&root.join(folder).join("client"), false);
        let e = crate::commands::legacy_open::open(&state, &sah).unwrap_err();
        assert_eq!(e.message, KEY_FILE_REFUSED, "{folder}");
    }
    assert!(!root.join("profile").exists(), "nothing was kept for them");
    // A normal client, and one in a folder whose name only holds the word, open as before.
    for folder in ["client", "Keystone"] {
        let sah = crate::legacy::tests::client(&root.join(folder), false);
        crate::commands::legacy_open::open(&state, &sah).unwrap();
    }
}
