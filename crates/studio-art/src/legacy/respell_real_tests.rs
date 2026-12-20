//! Real (`STUDIO_LEGACY_SAMPLES`): every `.ANI`, `.EFT` and `.Seff` of four real clients (Episodes 4, 5, 6 and 8), read from its client's
//! `data.saf` into memory, goes to each of its other forms and back. What comes back is the same bytes, but for the
//! words the lists name. The counts are printed and pinned. Nothing is written. Ignored unless asked for
//! (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::ani::{self, V8};
use super::super::effect::{self, Kind, kind_of};
use super::super::real_tests::{CLIENTS, listing, samples};
use super::{clip, eft, seff};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// Per client. Clips: exact both ways, those of them with a note, those no client reads. Effects: exact both ways in
/// both other forms, EF3 ones that lose a word, and how many records lose the first and the second. Seffs: exact both
/// ways, those that lose last words and how many, those refused for a skipped record.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    clips: usize,
    clips_noted: usize,
    clips_v8: usize,
    effects: usize,
    effects_losing: usize,
    first_words: usize,
    second_words: usize,
    seffs: usize,
    seffs_losing: usize,
    last_words: usize,
    seffs_refused: usize,
}

/// `back` is `file` but for the `width` bytes at each of `spots`, which are 0.
fn zeroed(file: &[u8], back: &[u8], spots: &[usize], width: usize, path: &str) {
    let mut expected = file.to_vec();
    for &spot in spots {
        expected[spot..spot + width].fill(0);
    }
    assert!(back == expected, "{path}");
}

fn one_effect(bytes: &[u8], out: &mut Counts, path: &str) {
    let (file, spots) = effect::eft_spots(bytes).unwrap();
    let own = std::str::from_utf8(&file.signature).unwrap();
    let lost = |word: usize| {
        let records = file.records.iter();
        records.filter(|r| r.ef3_render_fields[word] != 0).count()
    };
    let (first, second) = (lost(0), lost(1));
    for to in ["EFT", "EF2", "EF3"].into_iter().filter(|to| *to != own) {
        let made = eft(bytes, to).unwrap_or_else(|e| panic!("{path} to {to}: {e}"));
        assert_eq!(
            made.lost.len(),
            usize::from(first > 0) + usize::from(second > 0),
            "{path} to {to}"
        );
        let filled = to == "EF3" && !spots.is_empty();
        assert_eq!(made.filled.len(), usize::from(filled), "{path} to {to}");
        let back = eft(&made.bytes, own).unwrap();
        let words: &[usize] = if own == "EF3" { &spots } else { &[] };
        zeroed(bytes, &back.bytes, words, 8, path);
    }
    if first + second == 0 {
        out.effects += 1;
    } else {
        out.effects_losing += 1;
        out.first_words += first;
        out.second_words += second;
    }
}

fn one_seff(bytes: &[u8], out: &mut Counts, path: &str) {
    let (file, spots) = effect::seff_spots(bytes).unwrap();
    let other = if file.format == 5 { 7 } else { 5 };
    let made = match seff(bytes, other) {
        Ok(made) => made,
        Err(e) => {
            println!("{path}: {e}");
            out.seffs_refused += 1;
            return;
        }
    };
    let back = seff(&made.bytes, file.format).unwrap();
    let words: &[usize] = if file.format == 7 { &spots } else { &[] };
    zeroed(bytes, &back.bytes, words, 4, path);
    let emitters = file.groups.iter().flat_map(|g| &g.emitters);
    let lost = emitters.filter(|e| e.trailing != 0).count();
    assert_eq!(made.lost.len(), usize::from(lost > 0), "{path}");
    if lost == 0 {
        out.seffs += 1;
    } else {
        out.seffs_losing += 1;
        out.last_words += lost;
    }
}

fn run(dir: &Path) -> Counts {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut out = Counts::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let is_clip = path.to_ascii_lowercase().ends_with(".ani");
        let kind = kind_of(&path).filter(|k| *k != Kind::ThreeDe);
        if !is_clip && kind.is_none() {
            continue;
        }
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        match kind {
            Some(Kind::Eft) => one_effect(&bytes, &mut out, &path),
            Some(_) => one_seff(&bytes, &mut out, &path),
            None if bytes.starts_with(V8) => {
                assert!(clip(&bytes, true).is_err() && clip(&bytes, false).is_err());
                out.clips_v8 += 1;
            }
            None => {
                let v2 = ani::read(&bytes).unwrap().key_offset == 1;
                let made = clip(&bytes, !v2).unwrap_or_else(|e| panic!("{path}: {e}"));
                let back = clip(&made.bytes, v2).unwrap();
                assert!(back.bytes == bytes, "{path}");
                // Only ANI_V2 clips have keys one frame apart.
                assert!(v2 || made.notes.is_empty(), "{path}");
                out.clips += 1;
                out.clips_noted += made.notes.len();
            }
        }
    }
    out
}

/// The counts of the first run (2026-12-15), per client.
const EXPECTED: [Counts; 4] = [
    Counts {
        clips: 3426,
        clips_noted: 0,
        clips_v8: 0,
        effects: 440,
        effects_losing: 0,
        first_words: 0,
        second_words: 0,
        seffs: 1,
        seffs_losing: 3,
        last_words: 206,
        seffs_refused: 0,
    },
    Counts {
        clips: 3731,
        clips_noted: 0,
        clips_v8: 0,
        effects: 535,
        effects_losing: 0,
        first_words: 0,
        second_words: 0,
        seffs: 1,
        seffs_losing: 4,
        last_words: 537,
        seffs_refused: 0,
    },
    Counts {
        clips: 5657,
        clips_noted: 1468,
        clips_v8: 2,
        effects: 1020,
        effects_losing: 37,
        first_words: 45,
        second_words: 50,
        seffs: 1,
        seffs_losing: 4,
        last_words: 1026,
        seffs_refused: 0,
    },
    Counts {
        clips: 5951,
        clips_noted: 348,
        clips_v8: 0,
        effects: 941,
        effects_losing: 28,
        first_words: 39,
        second_words: 39,
        seffs: 1,
        seffs_losing: 4,
        last_words: 537,
        seffs_refused: 0,
    },
];

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_clip_effect_and_seff_goes_to_its_other_forms_and_back() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let all: Vec<Counts> = std::thread::scope(|s| {
        let runs: Vec<_> = CLIENTS
            .map(|name| samples.join(name))
            .into_iter()
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, counts) in CLIENTS.iter().zip(&all) {
        println!("{name}: {counts:?}");
    }
    assert_eq!(listing(&samples), before, "the samples were written");
    assert_eq!(all, EXPECTED);
}
