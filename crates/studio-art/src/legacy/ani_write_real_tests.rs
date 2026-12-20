//! Real (`STUDIO_LEGACY_SAMPLES`): every clip of four real clients (Episodes 4, 5, 6 and 8) the client reads, taken from its client's
//! `data.saf` into memory and written again. Every word is the file's but for rotations the reader normalised: those are
//! counted, and each is the file's, normalised.
//! Nothing is written to disk. Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::ani::read;
use super::super::real_tests::{CLIENTS, listing, samples};
use super::write;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// One client's clips written: byte-identical ones, and the others, whose rotations were not of length 1.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    clips: usize,
    same: usize,
    /// Clips with a rotation key whose bytes change, and how many keys change.
    normalised: usize,
    keys: usize,
    /// Clips in which a rotation read again is not the same to the last bit (normalised twice).
    rounded: usize,
}

fn word(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn float(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn one(bytes: &[u8], path: &str, counts: &mut Counts) {
    let Ok(clip) = read(bytes) else { return };
    counts.clips += 1;
    let made = write(&clip).unwrap_or_else(|e| panic!("{path}: {e}"));
    counts.same += usize::from(made == bytes);
    // Bone by bone: each stretch of the two files is the same bytes, but for the rotations.
    let mut at = if clip.key_offset == 1 { 6 } else { 0 } + 10;
    assert!(made[..at] == bytes[..at], "{path}");
    let mut keys = 0;
    for track in &clip.tracks {
        assert!(made[at..at + 72] == bytes[at..at + 72], "{path}");
        at += 72;
        for _ in &track.rotations {
            assert_eq!(word(&made, at), word(bytes, at), "{path}");
            if made[at + 4..at + 20] != bytes[at + 4..at + 20] {
                keys += 1;
                let q = [0, 1, 2, 3].map(|i| float(bytes, at + 4 + i * 4));
                let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
                for (i, v) in q.iter().enumerate() {
                    let wanted = match length < 1e-6 {
                        true => f32::from(i == 3),
                        false => v / length,
                    };
                    let got = float(&made, at + 4 + i * 4);
                    assert!(
                        (got - wanted).abs() < 1e-6 || (got.is_nan() && wanted.is_nan()),
                        "{path}: {got} for {wanted}"
                    );
                }
            }
            at += 20;
        }
        let rest = 4 + track.translations.len() * 16;
        assert!(made[at..at + rest] == bytes[at..at + rest], "{path}");
        at += rest;
    }
    assert_eq!((at, at), (made.len(), bytes.len()), "{path}");
    assert_eq!(made == bytes, keys == 0, "{path}");
    counts.normalised += usize::from(keys > 0);
    counts.keys += keys;

    let again = read(&made).unwrap();
    let mut rounded = false;
    for (a, b) in again.tracks.iter().zip(&clip.tracks) {
        for (a, b) in a.rotations.iter().zip(&b.rotations) {
            for (a, b) in a.rotation.iter().zip(&b.rotation) {
                rounded |= a.to_bits() != b.to_bits();
                assert!((a - b).abs() < 1e-6 || a.to_bits() == b.to_bits(), "{path}");
            }
        }
    }
    counts.rounded += usize::from(rounded);
}

/// Per client: clips, byte-identical ones, those with normalised rotations, their keys, and those normalised twice.
const EXPECTED: [(usize, usize, usize, usize, usize); 4] = [
    (3426, 37, 3389, 704_225, 3240),
    (3731, 63, 3668, 785_168, 3498),
    (5657, 77, 5580, 1_418_266, 5312),
    (5951, 149, 5802, 1_206_950, 5461),
];

fn run(dir: &Path) -> Counts {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut counts = Counts::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        if path.to_ascii_lowercase().ends_with(".ani") {
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            one(&bytes, &path, &mut counts);
        }
    }
    counts
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_clip_is_written_as_it_was_but_for_normalised_rotations() {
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
    let counts: Vec<_> = (counts.iter())
        .map(|c| (c.clips, c.same, c.normalised, c.keys, c.rounded))
        .collect();
    assert_eq!(counts, EXPECTED);
}
