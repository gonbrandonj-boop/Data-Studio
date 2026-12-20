//! Item formats on the sample clients (`STUDIO_LEGACY_SAMPLES`; ignored unless asked for with
//! `--ignored`; unset, they fail), read only from their data.sah/data.saf into memory: the envelope table, and
//! every client's Item.SData in the other episodes' forms.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use super::{Episode, change, sealed};
use crate::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile};
use crate::sdata::tests::real_files;
use crate::sdata::{Kind, envelope};

/// Every `.SData` entry of each old client with whether it is enveloped, read from its archive.
fn sdata_of_clients() -> Option<Vec<(&'static str, String, bool)>> {
    let samples = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from);
    let Some(samples) = samples else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    let mut out = Vec::new();
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let dir = samples.join(client);
        let index = crate::sah::Sah::read(&dir.join("data.sah")).unwrap();
        let saf = crate::sah::Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let path = String::from_utf8_lossy(&path).into_owned();
            if !path.to_ascii_lowercase().ends_with(".sdata") {
                continue;
            }
            let head = saf.read(entry.offset, entry.size.min(64)).unwrap();
            out.push((client, path, envelope::is_enveloped(&head)));
        }
    }
    Some(out)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn step_0_the_envelope_table_is_the_samples() {
    let Some(files) = sdata_of_clients() else {
        return;
    };
    let episode = |c: &str| match c {
        "EP4" => Episode::Ep4,
        "EP5" => Episode::Ep5,
        "EP6" => Episode::Ep6,
        _ => Episode::Ep8,
    };
    let mut other = Vec::new();
    for (client, path, enveloped) in &files {
        let name = path.rsplit(['\\', '/']).next().unwrap();
        eprintln!(
            "{client} {path}: {}",
            if *enveloped { "enveloped" } else { "plain" }
        );
        // Episode 8's BinarySData texts and tables have their own rules (`file::own_envelope`); the legacy files only.
        if *client == "EP8" && path.to_ascii_lowercase().contains("binarysdata") {
            continue;
        }
        if sealed(episode(client), name) != *enveloped {
            other.push(format!("{client} {path}"));
        }
    }
    assert!(other.is_empty(), "the table says otherwise for {other:?}");
    let count = |c: &str| files.iter().filter(|f| f.0 == c && f.2).count();
    let counts: Vec<usize> = ["EP4", "EP5", "EP6", "EP8"].map(count).to_vec();
    eprintln!("enveloped: {counts:?}");
    assert_eq!(counts, [0, 6, 10, 14]);
}

fn items_of(client: &str) -> Option<Vec<u8>> {
    let files = real_files(b"\\item\\item.sdata")?;
    Some(files.into_iter().find(|(c, _)| *c == client).unwrap().1)
}

fn to(source: &[u8], target: &str) -> super::Change {
    let source = [("Item.SData".to_owned(), source.to_vec())];
    change(Kind::Item, &source, target, None, &[]).unwrap()
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_old_item_becomes_134_and_back_byte_for_byte() {
    for (client, count) in [("EP4", 16_045), ("EP5", 17_081)] {
        let Some(file) = items_of(client) else {
            return;
        };
        let target = if client == "EP4" { "ep4" } else { "ep5" };
        let wide = to(&file, "ep6");
        assert!(wide.lost.is_empty());
        let body = envelope::open(&wide.outputs[0].bytes).unwrap();
        let parsed = ItemFile::parse(&body).unwrap();
        assert_eq!(parsed.record, EP64_RECORD);
        let records: usize = parsed.groups.iter().map(Vec::len).sum();
        assert_eq!(records, count, "{client}");
        let back = to(&wide.outputs[0].bytes, target);
        assert!(back.lost.is_empty(), "{client}: {:?}", back.lost);
        assert_eq!(back.outputs[0].bytes, file, "{client} byte for byte");
        eprintln!(
            "{client}: {count} records ({} items the client reads) -> 134 -> 81, byte for byte",
            parsed.keyed().count()
        );
    }
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_5_in_134_is_episode_6s_record_where_the_items_agree() {
    let (Some(ep5), Some(ep6)) = (items_of("EP5"), items_of("EP6")) else {
        return;
    };
    let wide = envelope::open(&to(&ep5, "ep6").outputs[0].bytes).unwrap();
    let wide = ItemFile::parse(&wide).unwrap();
    let ep6 = ItemFile::parse(&envelope::open(&ep6).unwrap()).unwrap();
    let ep6: HashMap<u16, _> = ep6.keyed().collect();
    let ep5 = ItemFile::parse(&envelope::open(&ep5).unwrap()).unwrap();
    assert_eq!(ep5.record, EP54_RECORD);
    let places: Vec<usize> = (0..EP54_RECORD).map(crate::sdata::item_ep5::wide).collect();
    let (mut shared, mut named, mut agree) = (0, 0, 0);
    let mut alone: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    for (key, item) in wide.keyed() {
        let Some(other) = ep6.get(&key) else {
            continue;
        };
        shared += 1;
        if other.texts[0] != item.texts[0] {
            continue;
        }
        named += 1;
        let off: Vec<usize> = (0..EP54_RECORD)
            .filter(|&k| other.fixed[places[k]] != item.fixed[places[k]])
            .collect();
        if let [k] = off[..] {
            *alone.entry(k).or_insert(0) += 1;
        }
        agree += usize::from(places.iter().all(|&at| other.fixed[at] == item.fixed[at]));
    }
    eprintln!("items differing at one place only, by 81-byte place: {alone:?}");
    eprintln!(
        "EP5 -> 134 against EP6: {shared} keys shared, {named} same name, {agree} agree at every place"
    );
    // An earlier count was 14,069; read here, 13,616 agree on all 81 places, and 951 items differ
    // only at byte 80 (Episode 6's 83, the stack maximum): values Episode 6 changed, not places.
    assert_eq!((shared, named, agree), (16_949, 15_407, 13_616));
    assert_eq!(alone.get(&80), Some(&951));
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6_into_81_lists_exactly_the_items_with_bytes_it_has_no_place_for() {
    let Some(ep6) = items_of("EP6") else {
        return;
    };
    let file = ItemFile::parse(&envelope::open(&ep6).unwrap()).unwrap();
    let no_place = |at: usize| [28, 29, 35].contains(&at) || at >= 84;
    let mut expected: Vec<String> = Vec::new();
    for (g, group) in file.groups.iter().enumerate() {
        for (i, item) in group.iter().enumerate() {
            if item
                .fixed
                .iter()
                .enumerate()
                .any(|(at, &b)| b != 0 && no_place(at))
            {
                expected.push(format!("{}:{}", g + 1, i + 1));
            }
        }
    }
    let old = to(&ep6, "ep5");
    let mut listed: Vec<String> = old.lost.iter().flat_map(|l| l.rows.clone()).collect();
    listed.sort();
    listed.dedup();
    expected.sort();
    eprintln!(
        "EP6 -> 81: {} items have values Episode 5's record has no place for",
        expected.len()
    );
    for lost in &old.lost {
        eprintln!("  {}", lost.line());
    }
    assert_eq!(listed, expected);
    assert!(!listed.is_empty());
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn episode_6_and_episode_8s_legacy_file_keep_their_bodies() {
    let (Some(ep6), Some(ep8)) = (items_of("EP6"), items_of("EP8")) else {
        return;
    };
    for (file, target) in [(&ep6, "ep8"), (&ep8, "ep6")] {
        let made = to(file, target);
        assert!(made.same && made.lost.is_empty() && made.filled.is_empty());
        let body = envelope::open(&made.outputs[0].bytes).unwrap();
        assert_eq!(body, envelope::open(file).unwrap());
    }
    eprintln!("EP6 <-> EP8 legacy: identical bodies");
}
