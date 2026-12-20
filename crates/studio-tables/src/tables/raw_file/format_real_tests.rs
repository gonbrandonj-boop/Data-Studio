//! Real (`STUDIO_LEGACY_SAMPLES`): every Episode 6 `.ITM` made IT2 over Episode 8's file of its
//! name, and back to ITM byte for byte; every Episode 8 IT2 made ITM and IT2 again over itself, byte for byte; the four
//! clients' 66 `.MON` files made MO2 or MO4 and back; the 470 `.MLT` and 67 `.ALT` files, which have one format, save
//! as they are and become no other. Every file is read from its client's data.saf into memory; nothing is written.
//! Ignored unless asked for (`--ignored`); unset, they fail.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use super::format_tests::{changed, doc, places};
use super::{MappingFile, write};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Every file of the client `client` whose name ends in `extension`, by its path in the archive, read from data.saf.
fn files(samples: &Path, client: &str, extension: &str) -> Vec<(String, Vec<u8>)> {
    let dir = samples.join(client);
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut out = Vec::new();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        if path.to_ascii_lowercase().ends_with(extension) {
            out.push((path, saf.read(entry.offset, entry.size).unwrap()));
        }
    }
    out
}

fn leaf(path: &str) -> String {
    path.rsplit('\\')
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase()
}

fn rows(itm: &[u8]) -> usize {
    MappingFile::parse(itm, false).unwrap().entries.len()
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_episode_6_weapon_list_becomes_it2_over_episode_8s_and_back() {
    let Some(samples) = samples() else {
        return;
    };
    let ep8 = files(&samples, "EP8", ".itm");
    let (mut lists, mut held) = (0, 0);
    for (path, itm) in files(&samples, "EP6", ".itm") {
        let base = &ep8.iter().find(|(p, _)| leaf(p) == leaf(&path)).unwrap().1;
        let made = changed(*b"ITM_", &itm, b"IT2", Some(base));
        let (it2, notes) = made.unwrap_or_else(|e| panic!("{path}: {e}"));
        assert!(notes.is_empty(), "{path}: {notes:?}");
        // Each row holds the places of Episode 8's row of its place, and the file without them is Episode 6's.
        assert_eq!(places(&it2), places(base)[..rows(&itm)], "{path}");
        assert!(
            changed(*b"ITM_", &it2, b"ITM", None).unwrap().0 == itm,
            "{path}"
        );
        (lists, held) = (lists + 1, held + rows(&itm));
    }
    println!(
        "{lists} Episode 6 weapon lists made IT2 over Episode 8's and back, {held} rows held as Episode 8's"
    );
    assert_eq!((lists, held), (17, 1_731));
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_episode_8_weapon_list_becomes_itm_and_it2_again_over_itself() {
    let Some(samples) = samples() else {
        return;
    };
    let mut lists = 0;
    for (path, it2) in files(&samples, "EP8", ".itm") {
        assert!(it2.starts_with(b"IT2"), "{path}");
        let (itm, notes) = changed(*b"ITM_", &it2, b"ITM", None).unwrap();
        assert_eq!(
            notes.len(),
            1,
            "{path}: the places are left out, in one line"
        );
        let again = changed(*b"ITM_", &itm, b"IT2", Some(&it2)).unwrap().0;
        assert!(again == it2, "{path}");
        lists += 1;
    }
    println!("{lists} Episode 8 weapon lists made ITM and IT2 again, byte for byte");
    assert_eq!(lists, 17);
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_model_list_becomes_mo2_or_mo4_and_back() {
    let Some(samples) = samples() else {
        return;
    };
    let (mut mo2, mut mo4, mut named) = (0, 0, 0);
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        for (path, file) in files(&samples, client, ".mon") {
            let (own, other) = match &file[..3] {
                b"MO2" => (&b"MO2"[..], &b"MO4"[..]),
                _ => (&file[..3], &b"MO2"[..]),
            };
            let (made, notes) = changed(*b"MON_", &file, other, None).unwrap();
            let (back, again) = changed(*b"MON_", &made, own, None).unwrap();
            assert!(again.is_empty(), "{client} {path}: {again:?}");
            match own {
                // MO2 to MO4 fills effect file 5 in empty: nothing is left out, and back is the file.
                b"MO2" => {
                    assert!(notes.is_empty() && back == file, "{client} {path}");
                    mo2 += 1;
                }
                // MO4 to MO2 says where effect file 5 had something; back is the file when it had nothing.
                _ => {
                    assert_eq!(notes.is_empty(), back == file, "{client} {path}: {notes:?}");
                    let twice = changed(*b"MON_", &back, b"MO2", None).unwrap().0;
                    assert!(twice == made, "{client} {path}");
                    (mo4, named) = (mo4 + 1, named + usize::from(!notes.is_empty()));
                }
            }
        }
    }
    println!(
        "{mo2} MO2 model lists made MO4 and back; {mo4} MO4 made MO2 and back, {named} of them listing effect file 5"
    );
    assert_eq!(mo2 + mo4, 66);
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_body_part_and_action_list_has_one_format() {
    let Some(samples) = samples() else {
        return;
    };
    let mut counts = [0; 2];
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        for (count, (schema_id, extension)) in counts
            .iter_mut()
            .zip([(*b"MLT_", ".mlt"), (*b"ALT_", ".alt")])
        {
            for (path, file) in files(&samples, client, extension) {
                assert!(
                    write(&doc(schema_id, &file), &file).unwrap() == file,
                    "{client} {path}"
                );
                for to in [&b"ITM"[..], b"IT2", b"MO2", b"MO4", b"ML2", b"AL3"] {
                    assert!(
                        changed(schema_id, &file, to, Some(&file)).is_err(),
                        "{client} {path}"
                    );
                }
                *count += 1;
            }
        }
    }
    println!(
        "{} .MLT and {} .ALT files the same, in no other format",
        counts[0], counts[1]
    );
    assert_eq!(counts, [470, 67]);
}
