//! Real (`STUDIO_LEGACY_SAMPLES`): how the clients' own `Item\Item.SData` store a text. Counts only; each file is
//! read from its client's `data.saf` into memory and nothing is written. A client whose `data.saf` is not there is
//! said as skipped, and the three old episodes must be read. Ignored unless asked for (`--ignored --nocapture`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::envelope;
use crate::sdata::item::ItemFile;

/// What the texts of one file are like: `[name, description]` of the records the client reads and of the slots it
/// skips, each as (no bytes at all, one NUL alone, more and NUL-ended, not NUL-ended).
#[derive(Debug, Default, PartialEq, Eq)]
struct Shapes {
    kept: [[usize; 4]; 2],
    skipped: [[usize; 4]; 2],
}

fn shapes(file: &ItemFile) -> Shapes {
    let mut out = Shapes::default();
    for record in file.groups.iter().flatten() {
        let skipped = record.fixed[0] == 0 && record.fixed[1] == 0;
        for (text, counts) in record.texts.iter().zip(match skipped {
            true => &mut out.skipped,
            false => &mut out.kept,
        }) {
            let shape = match text.as_slice() {
                [] => 0,
                [0] => 1,
                [.., 0] => 2,
                _ => 3,
            };
            counts[shape] += 1;
        }
    }
    out
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_item_files_store_no_text_of_no_bytes() {
    let samples = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from);
    let samples = samples.expect("STUDIO_LEGACY_SAMPLES is not set");
    let mut read = Vec::new();
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let dir = samples.join(client);
        if !dir.join("data.saf").is_file() {
            println!("{client}: SKIPPED, its data.saf is not there");
            continue;
        }
        let index = crate::sah::Sah::read(&dir.join("data.sah")).unwrap();
        let saf = crate::sah::Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            if !path.to_ascii_lowercase().ends_with(b"item\\item.sdata") {
                continue;
            }
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            let plain = match envelope::is_enveloped(&bytes) {
                true => envelope::open(&bytes).unwrap(),
                false => bytes,
            };
            let file = ItemFile::parse(&plain).unwrap();
            let found = shapes(&file);
            println!("{client}: {} bytes a record, {found:?}", file.record);
            // No text of no bytes, and none without its NUL: an empty one is the NUL alone.
            for counts in found.kept.iter().chain(&found.skipped) {
                assert_eq!((counts[0], counts[3]), (0, 0), "{client}: {found:?}");
            }
            read.push(client);
        }
    }
    for client in ["EP4", "EP5", "EP6"] {
        assert!(read.contains(&client), "{client} was not read: {read:?}");
    }
}
