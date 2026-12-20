//! Four real clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for), only read: each original
//! index rebuilt in memory; small clients of their first files rebuilt and built as the app does it, in temporary
//! folders; EP5 rebuilt whole (heavy, `--ignored`), in `work\legacy-proofs`, removed at the end.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::crypto::sha256;
use studio_formats::file_name::fold;
use studio_formats::sah::testing::mini_client;
use studio_formats::sah::{Sah, build};

use super::build::{from_folder, rebuild, run};
use super::build_tests::extracted;
use super::real_tests::{listing as clients, samples};
use super::tests::state;
use crate::commands::legacy_open::open;
use crate::state::AppState;

const SAMPLES: [&str; 4] = ["EP4", "EP5", "EP6", "EP8"];

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

/// The SHA-256 of each file below `root`, by its path below it.
fn sums(root: &Path) -> BTreeMap<PathBuf, [u8; 32]> {
    let mut out = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let below = path.strip_prefix(root).unwrap().to_path_buf();
                out.insert(below, sha256(&std::fs::read(&path).unwrap()));
            }
        }
    }
    out
}

/// Each entry of the client open as `id`: its name bytes and the SHA-256 of its bytes, in the index's order, read one
/// at a time.
fn entry_sums(state: &AppState, id: u64) -> Vec<(Vec<u8>, [u8; 32])> {
    let opened = state.archive(id).unwrap();
    let pack = &opened.pack;
    (0..pack.entries().len())
        .map(|i| {
            (
                pack.entry_name_bytes(i).unwrap().to_vec(),
                sha256(&pack.read_entry(i).unwrap()),
            )
        })
        .collect()
}

/// Each original index rebuilt: every folder, name, size and last dword kept in the tree's order, the files laid out
/// from 0, the free list emptied (count 0, last 0: EP4's, EP5's and EP8's; EP6's compact one the same), and the new
/// index reads back as it was made.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn each_original_index_rebuilds_with_its_names_and_an_empty_free_list() {
    let Some(samples) = samples() else { return };
    let before = clients(&samples);
    for name in SAMPLES {
        let sah = Sah::read(&samples.join(name).join("data.sah")).unwrap();
        let new = build::rebuilt(&sah).unwrap();
        assert_eq!(new.tail, [0; 8], "{name}");
        assert_eq!(
            (
                new.version,
                new.reserved,
                &new.root.name,
                new.folder_count()
            ),
            (
                sah.version,
                sah.reserved,
                &sah.root.name,
                sah.folder_count()
            ),
            "{name}"
        );
        let (old, now) = (sah.files(), new.files());
        assert_eq!(old.len(), now.len(), "{name}");
        let mut at = 0;
        for ((old_name, old_file), (new_name, new_file)) in old.iter().zip(&now) {
            assert_eq!(
                (old_name, &old_file.name, old_file.size, old_file.kept),
                (new_name, &new_file.name, new_file.size, new_file.kept),
                "{name}"
            );
            assert_eq!(new_file.offset, at, "{name}");
            at += u64::from(new_file.size);
        }
        assert_eq!(Sah::parse(&new.to_bytes().unwrap()).unwrap(), new);
        let saf = std::fs::metadata(samples.join(name).join("data.saf"))
            .unwrap()
            .len();
        println!(
            "{name}: {} files rebuilt into {at} bytes of data.saf (now {saf}); free list {} bytes, now 8",
            now.len(),
            sah.tail.len()
        );
    }
    assert_eq!(clients(&samples), before);
}

/// A small client of each sample's first 500 files, rebuilt as the app rebuilds it: the new pair opens with every
/// entry identical by name bytes and SHA-256, in the index's order, and the small client is as it was.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn each_mini_client_rebuilds_identical_by_sha256_and_name_bytes() {
    let Some(samples) = samples() else { return };
    let before = clients(&samples);
    for name in SAMPLES {
        let mini = mini_client(&samples.join(name), 500).unwrap();
        let sah = mini.path().join("data.sah");
        let read = |p: &Path| sha256(&std::fs::read(p).unwrap());
        let pair = (read(&sah), read(&mini.path().join("data.saf")));
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let id = open(&state, &sah).unwrap().id;
        let out = tempfile::tempdir().unwrap();

        let written = run(
            &rebuild(&state, id, out.path()).unwrap(),
            &never(),
            |_, _, _| {},
        )
        .unwrap()
        .written;

        let new = open(&state, &out.path().join("data.sah")).unwrap().id;
        let old = entry_sums(&state, id);
        assert_eq!(old.len(), 500, "{name}");
        assert_eq!(entry_sums(&state, new), old, "{name}");
        assert_eq!((written.files, written.cancelled), (500, false), "{name}");
        drop(state);
        assert_eq!(
            (read(&sah), read(&mini.path().join("data.saf"))),
            pair,
            "{name}: the small client is as it was"
        );
        println!("{name}: 500 files, {} bytes rebuilt", written.bytes);
    }
    assert_eq!(clients(&samples), before);
}

/// 2,000 files of EP4 and of EP8, extracted as the app extracts them, built into a client in their own layout, opened
/// and extracted again: the same files with the same bytes; the built index names each file with the small client's
/// name bytes.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn two_thousand_extracted_files_build_and_extract_back_identical() {
    let Some(samples) = samples() else { return };
    let before = clients(&samples);
    for (name, episode) in [("EP4", 4), ("EP8", 8)] {
        let mini = mini_client(&samples.join(name), 2_000).unwrap();
        let profile = tempfile::tempdir().unwrap();
        let state = state(profile.path());
        let id = open(&state, &mini.path().join("data.sah")).unwrap().id;
        let first = tempfile::tempdir().unwrap();
        let data = extracted(&state, id, first.path());
        let out = tempfile::tempdir().unwrap();

        let plan = from_folder(&state, &data, episode, out.path(), &never())
            .unwrap()
            .unwrap();
        assert_eq!(plan.left_out_count, 0, "{name}: {:?}", plan.left_out);
        let written = run(&plan, &never(), |_, _, _| {}).unwrap().written;

        let built = out.path().join("data.sah");
        let names = |sah: &Path| -> Vec<Vec<u8>> {
            Sah::read(sah)
                .unwrap()
                .files()
                .into_iter()
                .map(|(n, _)| n)
                .collect()
        };
        let small: BTreeSet<Vec<u8>> = names(&mini.path().join("data.sah")).into_iter().collect();
        let new = names(&built);
        assert!(
            new.iter().all(|n| small.contains(n)),
            "{name}: a name changed"
        );
        let folded = |all: &mut dyn Iterator<Item = &Vec<u8>>| -> BTreeSet<Vec<u8>> {
            all.map(|n| fold(n)).collect()
        };
        assert_eq!(
            folded(&mut new.iter()),
            folded(&mut small.iter()),
            "{name}: every path"
        );
        let again = tempfile::tempdir().unwrap();
        let back = extracted(&state, open(&state, &built).unwrap().id, again.path());
        let (first_sums, back_sums) = (sums(&data), sums(&back));
        assert_eq!(back_sums, first_sums, "{name}");
        println!(
            "{name}: {} files ({} bytes) built and extracted back identical",
            written.files, written.bytes
        );
    }
    assert_eq!(clients(&samples), before);
}

/// Heavy, once: EP5 rebuilt whole as the app rebuilds it, into a folder in `work\legacy-proofs` that is
/// removed at the end: every entry identical by name bytes and SHA-256, in order; the sample as it was.
#[test]
#[ignore]
fn ep5_rebuilt_whole_is_identical_by_sha256_and_name_bytes() {
    let Some(samples) = samples() else { return };
    let before = clients(&samples);
    let proofs = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("legacy-proofs");
    std::fs::create_dir_all(&proofs).unwrap();
    let out = tempfile::Builder::new()
        .prefix("ep5-rebuilt-")
        .tempdir_in(&proofs)
        .unwrap();
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP5").join("data.sah"))
        .unwrap()
        .id;
    let started = std::time::Instant::now();

    let written = run(
        &rebuild(&state, id, out.path()).unwrap(),
        &never(),
        |_, _, _| {},
    )
    .unwrap()
    .written;

    let took = started.elapsed();
    let new = open(&state, &out.path().join("data.sah")).unwrap().id;
    let (old, now) = (entry_sums(&state, id), entry_sums(&state, new));
    assert_eq!(old.len(), 24_633);
    let differ = old.iter().zip(&now).filter(|(a, b)| a != b).count();
    assert_eq!((now.len(), differ), (old.len(), 0));
    let saf = std::fs::metadata(out.path().join("data.saf"))
        .unwrap()
        .len();
    assert_eq!(saf, written.bytes);
    println!(
        "EP5: {} files, {} bytes rebuilt and read back in {took:?}; every entry identical by name bytes and SHA-256",
        written.files, written.bytes
    );
    drop(state);
    drop(out);
    let _ = std::fs::remove_dir(&proofs);
    assert_eq!(clients(&samples), before);
}
