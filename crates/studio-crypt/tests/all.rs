//! Every integration test of this crate in one program: each file beside this one is a module, so cargo links once.
//! One file's tests: `cargo test -p studio-crypt --test all <file>::`.
#![allow(clippy::unwrap_used, clippy::expect_used)]
// Several files have their own `mod common`, as when each was a program.
#![allow(clippy::duplicate_mod)]

#[path = "diff.rs"]
mod diff;
#[path = "fuzz.rs"]
mod fuzz;
#[path = "kat_aead.rs"]
mod kat_aead;
#[path = "kat_modes.rs"]
mod kat_modes;

/// A file that is not a module here would compile nowhere and its tests would never run.
#[test]
fn every_test_file_is_a_module_of_this_program() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    for entry in std::fs::read_dir(dir).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        if file.ends_with(".rs") && file != "all.rs" {
            let path = format!("#[path = \"{file}\"]");
            assert!(
                include_str!("all.rs").contains(&path),
                "{file} is not in all.rs"
            );
        }
    }
}
