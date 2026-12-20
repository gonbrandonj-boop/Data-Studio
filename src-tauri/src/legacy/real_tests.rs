//! Four real old clients opened as the app opens them, without a project, read in place and never written (the
//! work folder is a temporary profile). The clients are in `STUDIO_LEGACY_SAMPLES` (`EP4`, `EP5`, `EP6`, `EP8` below
//! it); the tests are ignored unless asked for (`--ignored`), and fail when it is unset.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::tree::ClientRow;
use crate::commands::legacy_open::{folder_rows, open, tree_of};
use crate::state::AppState;

/// Name, files, folders (from the audits).
const CLIENTS: [(&str, usize, usize); 4] = [
    ("EP4", 19_727, 165),
    ("EP5", 24_633, 177),
    ("EP6", 40_121, 197),
    ("EP8", 48_119, 451),
];

pub(crate) fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Each client folder's top level, with sizes and times: equal before and after, so nothing was written there.
pub(super) fn listing(samples: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
    let mut out = Vec::new();
    for (name, ..) in CLIENTS {
        for entry in std::fs::read_dir(samples.join(name)).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            out.push((
                format!("{name}/{}", entry.file_name().to_string_lossy()),
                meta.len(),
                meta.modified().ok(),
            ));
        }
    }
    out.sort();
    out
}

/// Every row of every folder of the open client `id`.
fn all_rows(state: &AppState, id: u64) -> Vec<ClientRow> {
    let nodes = tree_of(state, id).unwrap();
    (0..nodes.len())
        .flat_map(|at| folder_rows(state, id, at).unwrap())
        .collect()
}

/// Each sample opens from its `data.sah` and its `data.saf`, without a project: one `Data` root, every entry listed
/// once, the paths held twice and the colliding names marked, the odd name bytes shown as they are; nothing written
/// beside a client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn each_sample_opens_without_a_project_and_lists_every_entry_once() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    for (name, files, folders) in CLIENTS {
        let view = open(&state, &samples.join(name).join("data.saf")).unwrap();
        let facts = view.client.as_ref().unwrap();
        assert_eq!((facts.files, facts.folders), (files, folders), "{name}");
        assert_eq!(facts.version, u32::from(name == "EP8"), "{name}");
        let nodes = tree_of(&state, view.id).unwrap();
        assert_eq!(nodes.len(), folders);
        assert_eq!((nodes[0].name.as_str(), nodes[0].parent), ("Data", None));
        assert!(nodes.iter().skip(1).all(|n| n.parent.is_some()));
        let rows = all_rows(&state, view.id);
        let mut listed: Vec<_> = rows.iter().map(|r| r.index).collect();
        listed.sort_unstable();
        assert_eq!(listed, (0..files).collect::<Vec<_>>(), "{name}");

        let marked = |start: &str| {
            rows.iter()
                .filter(|r| r.mark.as_deref().is_some_and(|m| m.starts_with(start)))
                .count()
        };
        let collided: Vec<_> = rows
            .iter()
            .filter_map(|r| Some((r.name.as_str(), r.mark.as_deref()?)))
            .filter(|(_, m)| m.starts_with("the game reads"))
            .collect();
        match name {
            "EP4" | "EP5" => {
                assert_eq!(marked("Not read by the game"), 5, "{name}");
                assert!(collided.is_empty(), "{name}: {collided:?}");
                let odd: Vec<_> = rows
                    .iter()
                    .filter(|r| r.name_bytes.as_deref().is_some_and(|b| b.contains("BF F8")))
                    .collect();
                assert_eq!(odd.len(), 1, "{name}");
                assert_eq!(
                    odd[0].name_bytes.as_deref(),
                    Some("31 30 30 35 31 BF F8 2E 33 64 6F")
                );
            }
            "EP6" => {
                assert_eq!(marked("Not read by the game"), 0);
                assert_eq!(
                    collided,
                    [("fire_r2.dds", "the game reads FireA02.dds for this name")]
                );
            }
            _ => {
                assert_eq!(marked("Not read by the game"), 0);
                assert_eq!(
                    collided,
                    [("FireA02.dds", "the game reads fire_r2.dds for this name")]
                );
                let question = rows.iter().filter(|r| r.name.contains('?')).count();
                assert_eq!(question, 4, "EP8's names with ?");
                assert!(
                    rows.iter()
                        .filter(|r| r.name.contains('?'))
                        .all(|r| r.name_bytes.as_deref().is_some_and(|b| b.contains("3F")))
                );
                assert_eq!(nodes.iter().filter(|n| n.name == "????").count(), 2);
            }
        }
        crate::commands::archive::close(&state, view.id).unwrap();
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
