//! Real (`STUDIO_LEGACY_SAMPLES`): every `.3DC` character mesh and `.3DO` of four real clients (Episodes 4, 5, 6 and 8), read from its
//! client's `data.saf` into memory, written again. What is written is the file byte for byte, but for what the client
//! never reads: that is taken out of the file first, and counted. Nothing is written to disk. Ignored unless asked
//! for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::convert;
use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::{Reader, read, reader_of};
use super::{character, item};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// One client's files written: byte-identical ones, and for the others each reason (a file can have several).
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    meshes: usize,
    same: usize,
    /// A header after the leading word.
    header: usize,
    /// Bone bytes the client does not read: of a weight of 0, and the fourth.
    bones: usize,
    /// Bytes after what the client reads.
    trailing: usize,
    /// `.3DO` files: every one is byte-identical.
    items: usize,
}

fn word(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn one_character(bytes: &[u8], path: &str, counts: &mut Counts) {
    let Ok(opened) = read(Reader::Character, bytes, false, 0) else {
        return;
    };
    counts.meshes += 1;
    let mut wanted = bytes.to_vec();
    let lead = word(bytes, 0);
    if (1..=333).contains(&lead) {
        counts.header += 1;
        wanted.drain(4..4 + if lead < 333 { lead } else { 0 });
        wanted[..4].fill(0);
    }
    let width = if lead == 444 { 48 } else { 40 };
    let at = 8 + word(&wanted, 4) * 64;
    let vertices = word(&wanted, at);
    let weights = &opened.model.meshes[0].skin.as_ref().unwrap().weights;
    let mut masked = false;
    for v in 0..vertices {
        let bones = &mut wanted[at + 4 + v * width + width - 24..][..4];
        for slot in 1..4 {
            if weights[v * 4 + slot] == 0.0 && bones[slot] != 0 {
                (bones[slot], masked) = (0, true);
            }
        }
    }
    counts.bones += usize::from(masked);
    let faces = at + 4 + vertices * width;
    let end = faces + 4 + word(&wanted, faces) * 6;
    counts.trailing += usize::from(end < wanted.len());
    wanted.truncate(end);

    let made = character(&opened.model).unwrap_or_else(|e| panic!("{path}: {e}"));
    let made = if lead == 444 {
        made
    } else {
        let three = convert::layout(Reader::Character, &made, 333).unwrap();
        assert!(three.changed.is_empty(), "{path}");
        three.bytes
    };
    assert!(made == wanted, "{path}");
    counts.same += usize::from(made == bytes);
}

fn one_item(bytes: &[u8], path: &str, counts: &mut Counts) {
    let Ok(opened) = read(Reader::Item, bytes, false, 0) else {
        return;
    };
    counts.items += 1;
    let name = &bytes[4..4 + word(bytes, 0)];
    let made = item(&opened.model, name).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert!(made == bytes, "{path}");
}

/// Per client: character meshes, byte-identical ones, then the reasons of the others, and item meshes.
const EXPECTED: [Counts; 4] = [
    counts(2284, 2105, 2, 178, 1, 298),
    counts(3257, 2865, 2, 391, 1, 414),
    counts(7119, 5971, 2, 1142, 8, 462),
    counts(6486, 5657, 2, 827, 2, 514),
];

const fn counts(
    meshes: usize,
    same: usize,
    header: usize,
    bones: usize,
    trailing: usize,
    items: usize,
) -> Counts {
    Counts {
        meshes,
        same,
        header,
        bones,
        trailing,
        items,
    }
}

fn run(dir: &Path) -> Counts {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut counts = Counts::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let one = match reader_of(&path) {
            Some(Reader::Character) => one_character,
            Some(Reader::Item) => one_item,
            _ => continue,
        };
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        one(&bytes, &path, &mut counts);
    }
    counts
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_character_and_item_mesh_is_written_as_it_was_but_for_what_the_client_never_reads() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let counts: Vec<Counts> = std::thread::scope(|s| {
        let runs = CLIENTS
            .map(|name| samples.join(name))
            .map(|dir| s.spawn(move || run(&dir)));
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, counts) in CLIENTS.iter().zip(&counts) {
        println!("{name}: {counts:?}");
    }
    assert_eq!(listing(&samples), before, "the samples were written");
    assert_eq!(counts, EXPECTED);
}
