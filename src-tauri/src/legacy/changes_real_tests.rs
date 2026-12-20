//! Proofs through the change list's commands: ten changes on a mini client of each of four real
//! clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for), saved; the samples are only read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;
use std::path::Path;

use studio_formats::crypto::sha256;
use studio_formats::sah::testing::mini_client;
use studio_formats::sah::{Sah, name_text};

use super::changes::{Target, create_folder, delete, rename, view};
use super::import::{import, replace};
use super::real_tests::{listing, samples};
use super::save::{leftovers, save};
use crate::commands::legacy_open::{open, tree_of};
use crate::state::AppState;

const AT: &str = "2026-12-11 14.05.33";

/// So many first files that the last folder holds one.
const MINIS: [(&str, usize); 4] = [("EP4", 45), ("EP5", 46), ("EP6", 56), ("EP8", 72)];

fn folder_part(name: &[u8]) -> &[u8] {
    &name[..name.iter().rposition(|&b| b == b'\\').unwrap_or(0)]
}

fn in_folder(folder: &[u8], name: &[u8]) -> Vec<u8> {
    if folder.is_empty() {
        name.to_vec()
    } else {
        [folder, b"\\", name].concat()
    }
}

/// The folder node of the open client `id` that holds entry `entry`.
fn node_of(state: &AppState, id: u64, entry: usize) -> usize {
    let nodes = tree_of(state, id).unwrap();
    nodes
        .iter()
        .position(|n| (n.first..n.first + n.files).contains(&entry))
        .unwrap()
}

fn write(path: &Path, bytes: &[u8]) -> std::path::PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    path.to_path_buf()
}

/// Ten changes made with the list's commands on each sample's mini client, given the sample's own tail, then saved:
/// every untouched entry keeps its place and bytes, the old part of data.saf its SHA-256, the tail its bytes, and the
/// index kept beside data.sah is the one before; the list is empty and the sample unchanged.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn ten_changes_through_the_commands_on_each_mini_client() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    for (client, n) in MINIS {
        let dir = samples.join(client);
        let sample = Sah::read(&dir.join("data.sah")).unwrap();
        let mini = mini_client(&dir, n).unwrap();
        let sah = mini.path().join("data.sah");
        let index = Sah {
            tail: sample.tail.clone(),
            ..Sah::read(&sah).unwrap()
        };
        let old_bytes = index.to_bytes().unwrap();
        std::fs::write(&sah, &old_bytes).unwrap();
        let old_saf = std::fs::read(sah.with_extension("saf")).unwrap();
        let work = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.profile = Some(work.path().join("profile"));
        let id = open(&state, &sah).unwrap().id;
        let seen = hex::encode(sha256(&old_bytes));
        let pack_bytes: Vec<Vec<u8>> = {
            let archive = state.archive(id).unwrap();
            (0..n)
                .map(|i| archive.pack.read_entry(i).unwrap())
                .collect()
        };
        let old: Vec<(Vec<u8>, u64, u32, u32)> = index
            .files()
            .into_iter()
            .map(|(name, f)| (name, f.offset, f.size, f.kept))
            .collect();

        let root = name_text(&index.root.name).to_vec();
        let under = |folder: &[u8], name: &[u8]| {
            name.len() > folder.len() && name.starts_with(folder) && name[folder.len()] == b'\\'
        };
        let deleted = folder_part(&old[n - 1].0).to_vec();
        let renamed_at = (5..n - 1)
            .find(|&i| {
                let f = folder_part(&old[i].0);
                f != root.as_slice() && f != deleted.as_slice() && !under(&deleted, f)
            })
            .unwrap_or_else(|| panic!("{client}: no folder to rename"));
        let renamed = folder_part(&old[renamed_at].0).to_vec();
        let renamed_to = in_folder(folder_part(&renamed), b"Renamed folder");
        let moved = |name: &[u8]| -> Vec<u8> {
            if under(&renamed, name) {
                [&renamed_to[..], &name[renamed.len()..]].concat()
            } else {
                name.to_vec()
            }
        };

        let input = work.path().join("in");
        let bigger = [&pack_bytes[0][..], &[0xab; 1000]].concat();
        let smaller = pack_bytes[1][..pack_bytes[1].len() / 2].to_vec();
        let (renamed_node, deleted_node) =
            (node_of(&state, id, renamed_at), node_of(&state, id, n - 1));
        replace(
            &state,
            id,
            &seen,
            0,
            &write(&input.join("0").join("bigger"), &bigger),
        )
        .unwrap();
        replace(
            &state,
            id,
            &seen,
            1,
            &write(&input.join("1").join("smaller"), &smaller),
        )
        .unwrap();
        rename(
            &state,
            id,
            &seen,
            Target::File(2),
            "renamed \u{bf}\u{f8}.bin",
        )
        .unwrap();
        delete(&state, id, &seen, &[3], &[]).unwrap();
        let folder = input.join("new").join("New \u{e9} folder");
        write(&folder.join("new.txt"), b"a new file");
        import(&state, id, &seen, 0, &[folder], &[], None).unwrap();
        let added = write(&input.join("added.bin"), b"added to a folder");
        import(&state, id, &seen, renamed_node, &[added], &[], None).unwrap();
        create_folder(&state, id, &seen, 0, "Empty kept").unwrap();
        replace(
            &state,
            id,
            &seen,
            4,
            &write(&input.join("4").join("empty"), b""),
        )
        .unwrap();
        delete(&state, id, &seen, &[], &[deleted_node]).unwrap();
        rename(
            &state,
            id,
            &seen,
            Target::Folder(renamed_node),
            "Renamed folder",
        )
        .unwrap();
        assert_eq!(view(&state, id).unwrap().rows.len(), 10, "{client}");

        let saved = save(&state, id, &seen, AT).unwrap();
        assert!(saved.saved, "{client}: {}", saved.message);
        assert!(view(&state, id).unwrap().rows.is_empty(), "{client}");
        let kept = sah.with_file_name(format!("data.sah.before-{AT}"));
        assert_eq!(std::fs::read(kept).unwrap(), old_bytes, "{client}");
        let saf = std::fs::read(sah.with_extension("saf")).unwrap();
        let appended = bigger.len() + smaller.len() + 10 + 17;
        assert_eq!(saf.len(), old_saf.len() + appended, "{client}");
        assert_eq!(sha256(&saf[..old_saf.len()]), sha256(&old_saf), "{client}");
        let new = Sah::read(&sah).unwrap();
        assert_eq!(new.tail, sample.tail, "{client}");
        assert_eq!(
            (new.version, new.reserved),
            (index.version, index.reserved),
            "{client}"
        );

        let now: HashMap<Vec<u8>, (u64, u32, u32)> = new
            .files()
            .into_iter()
            .map(|(name, f)| (name, (f.offset, f.size, f.kept)))
            .collect();
        let read = |offset: u64, size: u32| {
            let at = usize::try_from(offset).unwrap();
            saf[at..at + size as usize].to_vec()
        };
        let old_len = old_saf.len() as u64;
        for (i, (name, offset, size, kept)) in old.iter().enumerate() {
            let shown = studio_formats::file_name::decode_ansi(name);
            if i == 3 || under(&deleted, name) {
                assert!(!now.contains_key(&moved(name)), "{client}: {shown}");
                continue;
            }
            let name = match i {
                2 => in_folder(folder_part(name), b"renamed \xbf\xf8.bin"),
                _ => name.clone(),
            };
            let &(o, s, k) = now
                .get(&moved(&name))
                .unwrap_or_else(|| panic!("{client}: {shown} is gone"));
            let expected: Option<&[u8]> = match i {
                0 => Some(&bigger),
                1 => Some(&smaller),
                4 => Some(&[]),
                _ => None,
            };
            match expected {
                Some(bytes) => {
                    assert!(o >= old_len, "{client}: {shown}");
                    assert_eq!(read(o, s), bytes, "{client}: {shown}");
                }
                None => {
                    assert_eq!((o, s, k), (*offset, *size, *kept), "{client}: {shown}");
                    assert_eq!(read(o, s), pack_bytes[i], "{client}: {shown}");
                }
            }
        }
        let new_file = in_folder(&root, b"New \xe9 folder\\new.txt");
        let added = in_folder(&renamed_to, b"added.bin");
        for (path, bytes) in [
            (new_file, &b"a new file"[..]),
            (added, &b"added to a folder"[..]),
        ] {
            let &(o, s, _) = &now[&path];
            assert!(o >= old_len, "{client}");
            assert_eq!(read(o, s), bytes, "{client}");
        }
        drop(state);
        println!("{client}: 10 changes through the commands, {appended} bytes appended");
    }
    assert_eq!(listing(&samples), before, "a sample was written");
}

/// On the samples as they are: nothing an ended save leaves is named for an original client (the
/// samples are opened read only, in place; three of them have a byte of data.saf no record names, which is not one).
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_show_no_leftovers() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    for (client, _) in MINIS {
        let sah = samples.join(client).join("data.sah");
        let id = open(&state, &sah).unwrap().id;
        let archive = state.archive(id).unwrap();
        let named = leftovers(&sah, archive.pack.client(), None);
        assert!(named.is_empty(), "{client}: {named:?}");
    }
    drop(state);
    assert_eq!(listing(&samples), before, "a sample was written");
}
