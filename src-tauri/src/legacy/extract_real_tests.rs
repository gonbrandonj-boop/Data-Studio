//! Four real clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for), only read: EP5 extracted whole into a
//! temporary folder beside the studio's source, compared by SHA-256 and removed at the
//! end; and every folder the samples were extracted to, opened without a project.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use studio_formats::archive::extract::{extract_entries_with, output_relative_path};
use studio_formats::crypto::sha256;
use studio_formats::file_name::fold;
use studio_formats::sdata::envelope;

use super::extract::{open_folder, plan};
use super::real_tests::{listing as clients, samples};
use super::tests::{listing, state};
use crate::commands::legacy_open::open;
use crate::state::AppState;

/// The files below `dir`.
fn file_count(dir: &Path) -> usize {
    listing(dir)
        .iter()
        .filter(|(path, ..)| path.is_file())
        .count()
}

/// The extracted folder open as `id`: its files and those it leaves out.
fn opened_files(state: &AppState, id: u64) -> usize {
    let archive = state.archive(id).unwrap();
    archive.rows.len() + archive.pack.client().left_out().0
}

/// EP5 extracted whole: every file identical by SHA-256 to its entry, the later copy for the five paths held twice,
/// nothing else written; its tables extracted again with "Decrypt SData"; the extracted folder opens. The temporary
/// folder is removed. Heavy (1-2 GB written and read back): run with `--ignored`.
#[test]
#[ignore]
fn ep5_extracted_whole_is_identical_by_sha256_and_opens() {
    let Some(samples) = samples() else { return };
    let before = clients(&samples);
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP5").join("data.sah"))
        .unwrap()
        .id;
    // The folder that holds the studio's source: `work\` on Z: here, with room for EP5's 1-2 GB.
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let out = tempfile::Builder::new()
        .prefix("extract-ep5-")
        .tempdir_in(&beside)
        .unwrap();
    let (archive, plan) = plan(
        &state,
        id,
        &[],
        &[],
        out.path(),
        false,
        "2026-12-11 14.05.33",
    )
    .unwrap();
    let report = extract_entries_with(
        &archive.pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(
        (
            report.written,
            report.shadowed,
            report.failed,
            report.skipped_existing
        ),
        (24_628, 5, 0, 0),
        "{:?}",
        report.first_failure
    );
    assert_eq!(plan.left_out.len(), 5);

    let pack = &archive.pack;
    let name = |i: usize| fold(pack.entry_name_bytes(i).unwrap());
    let last: HashMap<Vec<u8>, usize> = (0..pack.entries().len()).map(|i| (name(i), i)).collect();
    for i in 0..pack.entries().len() {
        let file = plan.data.join(output_relative_path(pack, i).unwrap());
        let read = last[&name(i)];
        assert_eq!(i == read, !pack.is_shadowed(i));
        assert!(
            sha256(&std::fs::read(&file).unwrap()) == sha256(&pack.read_entry(read).unwrap()),
            "{}",
            pack.display_name(i)
        );
    }
    assert_eq!(file_count(&plan.data), report.written);

    // "Decrypt SData" on EP5's own tables (6 of 9 enveloped, the tools audit): those decrypted, their CRC32 checked;
    // the plain ones as stored.
    let tables: Vec<usize> = (0..pack.entries().len())
        .filter(|&i| {
            pack.display_name(i)
                .to_ascii_lowercase()
                .ends_with(".sdata")
        })
        .collect();
    let later = "2026-12-11 14.05.35";
    let (_, decrypted) =
        super::extract::plan(&state, id, &tables, &[], out.path(), true, later).unwrap();
    let tables_report = extract_entries_with(
        pack,
        &decrypted.indices,
        &decrypted.data,
        &decrypted.options,
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(
        (tables_report.written, tables_report.failed),
        (9, 0),
        "{:?}",
        tables_report.first_failure
    );
    let mut enveloped = 0;
    for &i in &tables {
        let stored = pack.read_entry(i).unwrap();
        let path = decrypted.data.join(output_relative_path(pack, i).unwrap());
        let written = std::fs::read(path).unwrap();
        if envelope::is_enveloped(&stored) {
            enveloped += 1;
            assert_eq!(written, envelope::open(&stored).unwrap());
        } else {
            assert_eq!(written, stored);
        }
    }
    assert_eq!(enveloped, 6);

    let opened = open_folder(&state, &plan.data, Some(false)).unwrap();
    assert_eq!(opened_files(&state, opened.id), report.written);
    crate::commands::archive::close(&state, opened.id).unwrap();
    let made = out.path().to_path_buf();
    out.close().unwrap();
    assert!(!made.exists());
    assert_eq!(
        clients(&samples),
        before,
        "nothing is written beside a client"
    );
}

/// Every folder the samples were extracted to (`Extracted at …\Data` beside EP4 to EP6, EP8's `out\data`) opens as a
/// folder of extracted files without a project: every file listed, nothing written there.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn each_extracted_folder_of_the_samples_opens() {
    let Some(samples) = samples() else { return };
    // A folder's own time is left out: NTFS updates it in its parent's listing lazily; its path stays.
    let files_in = |dir: &Path| super::build_tests::listing(dir);
    let beside = || -> Vec<_> {
        let all = clients(&samples).into_iter();
        all.map(|(name, len, time)| {
            let time = time.filter(|_| samples.join(&name).is_file());
            (name, len, time)
        })
        .collect()
    };
    let before = beside();
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let mut opened = Vec::new();
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        for entry in std::fs::read_dir(samples.join(client)).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let data = match name.as_str() {
                "out" if client == "EP8" => entry.path().join("data"),
                _ if name.starts_with("Extracted at ") => entry.path().join("Data"),
                _ => continue,
            };
            let files = files_in(&data);
            let view = open_folder(&state, &data, Some(false)).unwrap();
            let note = view.client.unwrap().note;
            assert!(
                note.as_deref()
                    .is_some_and(|n| n.contains(&format!("inside the client {client}:"))),
                "{note:?}"
            );
            assert_eq!(
                opened_files(&state, view.id),
                files.iter().filter(|(path, ..)| path.is_file()).count(),
                "{}",
                data.display()
            );
            assert_eq!(
                files_in(&data),
                files,
                "nothing is written into {}",
                data.display()
            );
            opened.push(client);
        }
    }
    assert_eq!(opened, ["EP4", "EP5", "EP6", "EP8"]);
    assert_eq!(beside(), before, "nothing is written beside a client");
}

/// EP8's tables with "Decrypt SData": its 14 enveloped tables decrypted, among them the five `DB*` main
/// tables, which the legacy reader refuses and which open by their own envelope (CRC32 checked); none written as
/// stored, none failed; the plain ones as stored. The temporary folder is removed.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn ep8_tables_decrypt_with_the_box() {
    let Some(samples) = samples() else { return };
    let before = clients(&samples);
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP8").join("data.sah"))
        .unwrap()
        .id;
    let beside = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let out = tempfile::Builder::new()
        .prefix("extract-ep8-")
        .tempdir_in(&beside)
        .unwrap();
    let archive = state.archive(id).unwrap();
    let pack = &archive.pack;
    let tables: Vec<usize> = (0..pack.entries().len())
        .filter(|&i| {
            pack.display_name(i)
                .to_ascii_lowercase()
                .ends_with(".sdata")
        })
        .collect();
    let (_, plan) = plan(
        &state,
        id,
        &tables,
        &[],
        out.path(),
        true,
        "2026-12-11 14.05.33",
    )
    .unwrap();
    let report = extract_entries_with(
        pack,
        &plan.indices,
        &plan.data,
        &plan.options,
        &AtomicBool::new(false),
        |_, _| {},
    )
    .unwrap();
    assert_eq!(
        (report.written, report.failed, report.as_stored.len()),
        (tables.len(), 0, 0),
        "{:?} {:?}",
        report.failed_names,
        report.as_stored
    );
    let (mut enveloped, mut main) = (0, Vec::new());
    for &i in &tables {
        let stored = pack.read_entry(i).unwrap();
        let path = output_relative_path(pack, i).unwrap();
        let written = std::fs::read(plan.data.join(path.strip_prefix("data").unwrap())).unwrap();
        if !envelope::is_enveloped(&stored) {
            assert!(written == stored, "{}", pack.display_name(i));
            continue;
        }
        enveloped += 1;
        assert!(
            !envelope::is_enveloped(&written),
            "{}",
            pack.display_name(i)
        );
        assert!(
            written.len() <= stored.len() - 64,
            "{}",
            pack.display_name(i)
        );
        if envelope::open(&stored).is_err() {
            main.push(pack.display_name(i));
        }
    }
    assert_eq!(enveloped, 14);
    let mut names: Vec<&str> = main.iter().filter_map(|n| n.rsplit('\\').next()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "DBItemData.SData",
            "DBMonsterData.SData",
            "DBMonsterData_.SData",
            "DBNpcSkillData.SData",
            "DBSkillData.SData"
        ]
    );
    drop(archive);
    out.close().unwrap();
    assert_eq!(
        clients(&samples),
        before,
        "nothing is written beside a client"
    );
}
