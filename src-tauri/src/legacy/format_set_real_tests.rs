//! Four real clients (`STUDIO_LEGACY_SAMPLES`): Episode 6's and Episode 8's items, monsters,
//! skills, quests and small tables, each changed into Episode 8's format of several files inside a mini client made
//! from Episode 8's sample ([`mini_client`]: its first files, which are its whole `BinarySData` folder, its root
//! `Cash.SData` and `Character\Skill.SData`), with the other sources and Episode 8's `Npc\` quest pair added to it. Each
//! goes in as one change over the client's own files, every staged file byte for byte the file the new-file path
//! writes over a folder of the same files, and Undo gives every file back; one the new-file path refuses stages nothing,
//! for the same reason. The samples are only read: their tables into memory, the mini client in a temporary folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::crypto::sha256;
use studio_formats::file_name::decode_ansi;
use studio_formats::sah::testing::mini_client;
use studio_formats::sah::{self, Edit, Saf, Sah, name_text};
use tauri::async_runtime::block_on;

use super::changes::{self, Change};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::real_tests::{listing, samples};
use super::route::bytes_now;
use crate::commands::legacy_open::open;
use crate::commands::table_format::{FormatTo, change_format, format_targets};
use crate::commands::tables::{close_table, open_table};
use crate::state::AppState;

/// Episode 8's first files in its tree's order: `BinarySData` whole (files 16 to 71), then `Character\Skill.SData`.
pub(super) const FIRST: usize = 73;
const AT: &str = "2026-12-12 10.00.00";
const QUEST_LANGUAGES: [&str; 6] = ["BRAZIL", "FRANCE", "GERMANY", "ITALY", "SPAIN", "USA"];

/// A sample's table (its client and its path there), and the format it is changed into in the mini client.
type Case = (&'static str, &'static str, &'static str);

/// Where a sample's table is in the mini client: Episode 8's at its own path, Episode 6's in a folder of its own.
fn in_mini(sample: &str, path: &str) -> String {
    let name = path.rsplit('\\').next().unwrap();
    match sample {
        "EP8" => format!(r"data\{path}"),
        _ => format!(r"data\Ep6\{name}"),
    }
}

/// The file `path` (below the root) of the sample client `dir`, read into memory.
pub(super) fn read(dir: &Path, path: &str) -> Vec<u8> {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let root = decode_ansi(name_text(&index.root.name));
    let files = index.files();
    let (_, file) = (files.iter().rev())
        .find(|(name, _)| {
            let name = decode_ansi(name);
            let below = name.strip_prefix(&format!(r"{root}\")).unwrap_or(&name);
            below.eq_ignore_ascii_case(path)
        })
        .unwrap_or_else(|| panic!("{} has no {path}", dir.display()));
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    saf.read(file.offset, file.size).unwrap()
}

/// The entry of the open client `id` at `path`, the root's name first.
pub(super) fn at(state: &AppState, id: u64, path: &str) -> usize {
    let archive = state.archive(id).unwrap();
    (0..archive.pack.entries().len())
        .rev()
        .find(|&i| {
            let name = archive.pack.display_name(i);
            name.eq_ignore_ascii_case(path) || format!(r"data\{name}").eq_ignore_ascii_case(path)
        })
        .unwrap_or_else(|| panic!("no {path}"))
}

/// A mini client of Episode 8's sample in `dir`, holding the tables of `cases` and Episode 8's `Npc\` quest pair,
/// open in a new state.
fn mini(samples: &Path, dir: &Path, cases: &[Case]) -> (AppState, u64, tempfile::TempDir) {
    let mini = mini_client(&samples.join("EP8"), FIRST).unwrap();
    let sah = mini.path().join("data.sah");
    let index = Sah::read(&sah).unwrap();
    let held: Vec<String> = (index.files().iter())
        .map(|(name, _)| decode_ansi(name))
        .collect();
    let mut wanted: Vec<(String, String)> = (cases.iter())
        .map(|(sample, path, _)| ((*sample).to_owned(), (*path).to_owned()))
        .collect();
    if cases.iter().any(|(.., target)| *target == "ep8") {
        wanted.push(("EP8".to_owned(), r"Npc\NpcQuest.SData".to_owned()));
        for l in QUEST_LANGUAGES {
            wanted.push(("EP8".to_owned(), format!(r"Npc\NpcQuestTrans_{l}.SData")));
        }
    }
    let mut edits = Vec::new();
    for (sample, path) in wanted {
        let name = in_mini(&sample, &path);
        if !held.iter().any(|h| h.eq_ignore_ascii_case(&name)) {
            let bytes = read(&samples.join(&sample), &path);
            edits.push(Edit::Add {
                path: name.into_bytes(),
                bytes,
            });
        }
    }
    let opened = sha256(&std::fs::read(&sah).unwrap());
    sah::apply(&sah, super::save::episode_of(&index), &opened, AT, &edits).unwrap();
    let state = super::route::tests::state(&dir.join("profile"));
    let id = open(&state, &sah).unwrap().id;
    (state, id, mini)
}

/// One case in the mini client `id`: the new-file path over a folder of the client's own files, then the same into the
/// client, then Undo.
fn one(state: &AppState, id: u64, (sample, path, target): Case) {
    let shown = format!("{sample} {path} -> {target}");
    let table = block_on(open_table(state, id, at(state, id, &in_mini(sample, path))))
        .unwrap()
        .table_id;
    let targets = format_targets(state, table).unwrap();
    let found = targets.targets.iter().find(|t| t.id == target).unwrap();
    let folder = if target == "ep8" {
        "Npc"
    } else {
        "BinarySData"
    };
    let set: Vec<(String, usize, Vec<u8>)> = (found.base.iter())
        .map(|name| {
            let entry = at(state, id, &format!(r"data\{folder}\{name}"));
            (name.clone(), entry, bytes_now(state, id, entry).unwrap())
        })
        .collect();
    let files = tempfile::tempdir().unwrap();
    let (base, out) = (files.path().join("base"), files.path().join("new"));
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    for (name, _, bytes) in &set {
        std::fs::write(base.join(name), bytes).unwrap();
    }
    let to = FormatTo::NewFile {
        dir: Some(out),
        base: Some(base),
    };
    let started = std::time::Instant::now();
    let new = change_format(state, table, target, &to, false);
    let into = change_format(state, table, target, &FormatTo::Client, false);
    let list = kept(state, id);
    match (new, into) {
        (Err(new), Err(into)) => {
            // The earlier words first, then where it was going.
            let words = format!(
                "{} (into this client over its Data\\{folder}\\",
                new.message
            );
            assert!(
                into.message.starts_with(&words),
                "{shown}: {}",
                into.message
            );
            assert!(into.message.ends_with("Nothing was staged"), "{shown}");
            assert!(list.changes.is_empty(), "{shown}: nothing staged");
            eprintln!(
                "{shown}: refused as a new file and into the client: {}",
                into.message
            );
        }
        (Ok(new), Ok(into)) => {
            let staged: Vec<(usize, Option<u64>, String)> = (list.changes.iter())
                .filter_map(|s| match &s.change {
                    Change::Replace { entry, copy, .. } => {
                        Some((*entry, s.with, copy.file.clone()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(staged.len(), list.changes.len(), "{shown}: Replaces only");
            assert_eq!(into.added, !staged.is_empty(), "{shown}");
            if staged.len() > 1 {
                let group = staged[0].1;
                assert!(
                    group.is_some() && staged.iter().all(|s| s.1 == group),
                    "{shown}: one change"
                );
            }
            for (name, entry, was) in &set {
                let written = (new.written.iter()).find(|w| w.path.ends_with(name));
                let made = std::fs::read(&written.unwrap().path).unwrap();
                let now = match staged.iter().find(|s| s.0 == *entry) {
                    Some((.., copy)) => {
                        std::fs::read(work(state, id).join("changes").join(copy)).unwrap()
                    }
                    None => was.clone(),
                };
                assert!(
                    now == made,
                    "{shown}: {name} as the new-file path writes it"
                );
            }
            eprintln!(
                "{shown}: {} of {} files staged as one change, byte for byte the new files ({} not kept, {} filled \
                 in) in {:?}",
                staged.len(),
                set.len(),
                into.lost.len(),
                into.filled.len(),
                started.elapsed()
            );
            if let Some(first) = list.changes.first() {
                changes::undo(state, id, first.id).unwrap();
            }
            assert!(kept(state, id).changes.is_empty());
            for (name, entry, was) in &set {
                assert!(
                    bytes_now(state, id, *entry).unwrap() == *was,
                    "{shown}: Undo gives {name} back"
                );
            }
        }
        (new, into) => panic!("{shown}: as a new file {new:?}, into the client {into:?}"),
    }
    close_table(state, table, false).unwrap();
}

fn run(cases: &[Case]) {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let dir = tempfile::tempdir().unwrap();
    let (state, id, _mini) = mini(&samples, dir.path(), cases);
    for &case in cases {
        one(&state, id, case);
    }
    assert_eq!(listing(&samples), before, "the samples are only read");
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_items_go_into_episode_8s_binarysdata_in_a_mini_client() {
    run(&[
        ("EP8", r"Item\Item.SData", "ep8-db"),
        ("EP6", r"Item\Item.SData", "ep8-db"),
    ]);
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_monsters_and_skills_go_into_episode_8s_binarysdata_in_a_mini_client() {
    run(&[
        ("EP8", r"Monster\Monster.SData", "ep8-db"),
        ("EP6", r"Monster\Monster.SData", "ep8-db"),
        ("EP8", r"Character\Skill.SData", "ep8-db"),
        ("EP8", r"Monster\NpcSkill.SData", "ep8-db"),
    ]);
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_quests_and_small_tables_go_into_a_mini_episode_8_client() {
    run(&[
        ("EP6", r"Npc\NpcQuest.SData", "ep8"),
        ("EP8", "Cash.SData", "ep8-db"),
        ("EP6", "Cash.SData", "ep8-db"),
        ("EP8", r"Item\SetItem.SData", "ep8-db"),
        ("EP6", r"Item\SetItem.SData", "ep8-db"),
        ("EP8", r"Item\DualLayerClothes.SData", "ep8-db"),
        ("EP6", r"Item\DualLayerClothes.SData", "ep8-db"),
    ]);
}
