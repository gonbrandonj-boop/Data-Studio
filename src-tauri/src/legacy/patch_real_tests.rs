//! A patch of a real EP4 sample (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for), on two mini clients of it: 50
//! files changed and saved in one, the patch made of them, opened, and applied to the other. The sample is only read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use studio_formats::crypto::sha256;
use studio_formats::file_name::fold;
use studio_formats::patch::Patch;
use studio_formats::sah::Sah;
use studio_formats::sah::testing::mini_client;

use super::changes_tests::file_of;
use super::import::replace;
use super::patch::{self, PatchFrom};
use super::patch_apply::{self, Shown};
use super::real_tests::{listing, samples};
use super::save::save;
use crate::commands::legacy_open::open;
use crate::state::AppState;

const AT: &str = "2026-12-11 14.05.33";
const CHANGED: usize = 50;

fn opened(sah: &Path, profile: &Path) -> (AppState, u64, String) {
    let mut state = AppState::default();
    state.profile = Some(profile.to_path_buf());
    let id = open(&state, sah).unwrap().id;
    let seen = hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    (state, id, seen)
}

/// 50 files of a mini EP4 client replaced and saved make `ps0056.patch` (its `Version.ini` says 55); opened, it holds
/// exactly those 50 with the bytes the client holds; applied to a second copy and saved, those 50 are the same there
/// and every other file keeps its place and bytes.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn fifty_ep4_files_patched_opened_and_applied_to_a_copy() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let ep4 = samples.join("EP4");
    let (a, b) = (
        mini_client(&ep4, 120).unwrap(),
        mini_client(&ep4, 120).unwrap(),
    );
    let ini = std::fs::read(ep4.join("Version.ini")).unwrap();
    std::fs::write(a.path().join("Version.ini"), ini).unwrap();
    let work = tempfile::tempdir().unwrap();
    let (sah_a, sah_b) = (a.path().join("data.sah"), b.path().join("data.sah"));

    // The 50 first files the game reads (the later of any twins), each replaced by new bytes.
    let index = Sah::read(&sah_a).unwrap();
    let files = index.files();
    let read: Vec<usize> = (0..files.len())
        .filter(|&i| {
            !files[i + 1..]
                .iter()
                .any(|(n, _)| fold(n) == fold(&files[i].0))
        })
        .take(CHANGED)
        .collect();
    assert_eq!(read.len(), CHANGED);
    let (state, id, seen) = opened(&sah_a, &work.path().join("profile-a"));
    for (k, &entry) in read.iter().enumerate() {
        let new = work.path().join("in").join(format!("{k}.bin"));
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, format!("patched file {k}").repeat(k + 1)).unwrap();
        replace(&state, id, &seen, entry, &new).unwrap();
    }
    let seen = hex::encode(sha256(&std::fs::read(&sah_a).unwrap()));
    assert!(save(&state, id, &seen, AT).unwrap().saved);
    let paths: Vec<Vec<u8>> = read.iter().map(|&i| files[i].0.clone()).collect();
    let saved: HashMap<Vec<u8>, Vec<u8>> = (paths.iter())
        .map(|p| (p.clone(), file_of(&sah_a, p).unwrap()))
        .collect();

    let plan = patch::plan(&state, id).unwrap();
    assert_eq!(
        (plan.number, plan.version_ini, plan.count),
        (56, Some(55), CHANGED),
        "{plan:?}"
    );
    let out = work.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let from = PatchFrom::Client {
        id,
        seen: plan.index_sha256.clone(),
    };
    let cancel = AtomicBool::new(false);
    let made = patch::making(&state, &from, &out, 56, &cancel)
        .unwrap()
        .unwrap();
    let written = patch::run(&made, AT, &cancel, |_, _, _| {}).unwrap();
    assert_eq!(written.files, CHANGED);
    let path = out.join("ps0056.patch");

    // Opened: the 50, as the client holds them.
    let patch = Patch::open(&path).unwrap();
    let held: HashMap<Vec<u8>, Vec<u8>> = (patch.index.files().into_iter())
        .map(|(name, file)| {
            let mut bytes = Vec::new();
            patch
                .pieces(file, &mut |p| {
                    bytes.extend_from_slice(p);
                    Ok(())
                })
                .unwrap();
            (name, bytes)
        })
        .collect();
    assert_eq!(held, saved);

    // Applied to the second copy, then saved.
    let old_b = Sah::read(&sah_b).unwrap();
    let old_saf = std::fs::read(sah_b.with_extension("saf")).unwrap();
    let (state_b, id_b, seen_b) = opened(&sah_b, &work.path().join("profile-b"));
    let view = patch_apply::open(&state_b, &path, Some(id_b)).unwrap();
    assert!(
        view.files.iter().all(|f| f.replaces == Some(true)),
        "{view:?}"
    );
    let shown = Shown {
        path,
        token: view.token,
    };
    patch_apply::apply(&state_b, id_b, &seen_b, &[shown]).unwrap();
    let seen_b = hex::encode(sha256(&std::fs::read(&sah_b).unwrap()));
    assert!(save(&state_b, id_b, &seen_b, AT).unwrap().saved);
    for (path, bytes) in &saved {
        assert_eq!(file_of(&sah_b, path).as_ref(), Some(bytes));
    }
    let patched: HashSet<Vec<u8>> = paths.iter().map(|p| fold(p)).collect();
    // A save keeps every entry in its place in the index: an untouched one keeps its offset and size too.
    let new_b = Sah::read(&sah_b).unwrap();
    let (old, now) = (old_b.files(), new_b.files());
    assert_eq!(old.len(), now.len());
    for ((name, file), (now_name, now_file)) in old.iter().zip(&now) {
        assert_eq!(name, now_name);
        if !patched.contains(&fold(name)) {
            assert_eq!(
                (now_file.offset, now_file.size),
                (file.offset, file.size),
                "untouched"
            );
        }
    }
    let saf = std::fs::read(sah_b.with_extension("saf")).unwrap();
    assert_eq!(
        &saf[..old_saf.len()],
        old_saf.as_slice(),
        "no byte of the copy was written over"
    );
    assert_eq!(listing(&samples), before, "the samples are only read");
}
