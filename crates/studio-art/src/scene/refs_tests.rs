//! Pictures a scene names by where they are kept ([`super`]).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A folder of this test's own under the system's temporary one, empty.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scene-refs-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_file_near_the_project_is_named_beside_it_and_one_elsewhere_by_its_whole_path() {
    let root = folder("named");
    let project = root.join("sword");
    assert_eq!(named(&project, &project.join("blade.dds")), "blade.dds");
    assert_eq!(
        named(&project, &project.join("pictures").join("blade.dds")),
        "pictures/blade.dds"
    );
    assert_eq!(
        named(&project, &root.join("shared").join("steel.dds")),
        "../shared/steel.dds"
    );
    // Far up the tree, or on another root, the whole path is the name.
    let deep = project.join("a").join("b").join("c").join("d");
    let whole = named(&deep, &root.join("steel.dds"));
    assert!(Path::new(&whole).is_absolute(), "{whole}");
    assert!(!whole.contains('\\'));
    assert_eq!(
        resolved(&project, "pictures/blade.dds"),
        project.join("pictures/blade.dds")
    );
    assert_eq!(resolved(&project, &whole), PathBuf::from(&whole));
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_project_folder_moved_still_finds_its_pictures_and_a_broken_one_is_told_apart_and_found_again()
{
    let root = folder("moved");
    let project = root.join("sword");
    std::fs::create_dir_all(project.join("pictures")).unwrap();
    let (blade, guard) = (
        project.join("pictures").join("blade.dds"),
        project.join("guard.dds"),
    );
    std::fs::write(&blade, b"blade picture").unwrap();
    std::fs::write(&guard, b"guard picture").unwrap();
    let blade_ref = reference(&project, &blade, b"blade picture");
    let guard_ref = reference(&project, &guard, b"guard picture");
    assert_eq!(blade_ref.path, "pictures/blade.dds");
    assert_eq!(blade_ref.size, 13);
    assert_eq!(found(&project, &blade_ref), Found::Same);
    // The whole folder is moved: both are still found, by the same names.
    let elsewhere = root.join("moved-sword");
    std::fs::rename(&project, &elsewhere).unwrap();
    assert_eq!(found(&elsewhere, &blade_ref), Found::Same);
    assert_eq!(found(&elsewhere, &guard_ref), Found::Same);
    assert_eq!(
        found(&project, &blade_ref),
        Found::Missing {
            why: "No file is there.".into()
        }
    );
    // One is changed outside the studio, the other taken away: two different things, each said.
    std::fs::write(elsewhere.join("guard.dds"), b"another picture!").unwrap();
    match found(&elsewhere, &guard_ref) {
        Found::Changed { sha256, size } => {
            assert_eq!(size, 16);
            assert!(sha256 != guard_ref.sha256 && sha256.len() == 64);
        }
        other => panic!("{other:?}"),
    }
    std::fs::rename(
        elsewhere.join("pictures").join("blade.dds"),
        elsewhere.join("blade-v2.dds"),
    )
    .unwrap();
    assert_eq!(
        found(&elsewhere, &blade_ref),
        Found::Missing {
            why: "No file is there.".into()
        }
    );
    // Found again where it now is: the same picture under another name.
    let again = reference(
        &elsewhere,
        &elsewhere.join("blade-v2.dds"),
        b"blade picture",
    );
    assert_eq!(again.sha256, blade_ref.sha256);
    assert_eq!(again.path, "blade-v2.dds");
    assert_eq!(found(&elsewhere, &again), Found::Same);
    std::fs::remove_dir_all(&root).unwrap();
}
