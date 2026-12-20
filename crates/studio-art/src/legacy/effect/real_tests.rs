//! Real (`STUDIO_LEGACY_SAMPLES`): every `.EFT`, `.3DE` and `.Seff` of four real clients (Episodes 4, 5, 6 and 8), read from its client's
//! `data.saf` into memory by the reader its extension gives. Each reads or is refused with one of the client's own
//! messages; the counts, the EFT signatures and Seff formats, and how many of the textures and meshes they name are
//! files of the same client are printed and pinned. Nothing is written. Ignored unless asked for
//! (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples, shape};
use super::{Kind, kind_of, read};
use crate::effect::EffectSummary;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// The client's messages.
const CLIENT_WORDS: &[&str] = &[
    "Truncated EFT field",
    "Invalid EFT count",
    "Unknown EFT signature",
    "Trailing EFT bytes",
    "Truncated 3DE field",
    "Invalid 3DE count",
    "3DE face index outside the vertex list",
    "Non-finite 3DE frame value",
    "Truncated .Seff file",
    "A .Seff group has more than 10 effects",
    "A .Seff texture name overruns its 128-character buffer",
];

/// What one client gives: per kind the files read and refused; per form (signature or format) the files read; the
/// refusals by message and by path; the textures and meshes named, and how many of them the client holds.
#[derive(Default)]
struct Outcome {
    counts: BTreeMap<&'static str, (usize, usize)>,
    forms: BTreeMap<String, usize>,
    reasons: BTreeMap<String, usize>,
    refused: Vec<String>,
    /// (named, found) for textures, then for meshes.
    refs: [(usize, usize); 2],
}

fn kind(k: Kind) -> &'static str {
    match k {
        Kind::Eft => "EFT",
        Kind::ThreeDe => "3DE",
        Kind::Seff => "Seff",
    }
}

/// A path as the client looks it up: lower case, without the `data\` root EP8 keeps.
fn key(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    lower.strip_prefix("data\\").unwrap_or(&lower).to_owned()
}

fn run(dir: &Path) -> Outcome {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let files = index.files();
    let held: HashSet<String> = files.iter().map(|(p, _)| key(&decode_ansi(p))).collect();
    let mut out = Outcome::default();
    for (path, entry) in &files {
        let path = decode_ansi(path);
        let Some(k) = kind_of(&path) else { continue };
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        let slot = out.counts.entry(kind(k)).or_default();
        let opened = match read(&path, &bytes) {
            Ok(opened) => opened,
            Err(e) => {
                slot.1 += 1;
                *out.reasons.entry(shape(&e.to_string())).or_default() += 1;
                out.refused.push(format!("{path}: {e}"));
                continue;
            }
        };
        slot.0 += 1;
        let form = match k {
            Kind::Seff => opened
                .layout
                .split(':')
                .next()
                .unwrap_or_default()
                .to_owned(),
            Kind::ThreeDe if opened.layout.contains("not wholly") => {
                "3DE, frames past its end".to_owned()
            }
            _ => opened.schema.clone(),
        };
        *out.forms.entry(form).or_default() += 1;
        let mut count = |at: usize, legacy: &str| {
            out.refs[at].0 += 1;
            out.refs[at].1 += usize::from(held.contains(&key(legacy)));
        };
        match &opened.summary {
            EffectSummary::Effect(e) => {
                e.textures.iter().for_each(|t| count(0, &t.lookup.path));
                e.meshes.iter().for_each(|m| count(1, &m.lookup.path));
            }
            EffectSummary::Seff(s) => {
                for t in &s.textures {
                    count(0, t.lookup.as_ref().map_or("", |l| &l.path));
                }
            }
            EffectSummary::ThreeDe(_) => {}
        }
    }
    out
}

/// The counts of the first run (2026-12-11), per client: kind, read, refused; forms read; refs.
type Expected = (
    &'static [(&'static str, usize, usize)],
    &'static [(&'static str, usize)],
    [(usize, usize); 2],
);
const EXPECTED: [Expected; 4] = [
    (
        &[("3DE", 619, 3), ("EFT", 440, 0), ("Seff", 4, 0)],
        &[
            ("3DE", 618),
            ("3DE, frames past its end", 1),
            ("EFT", 440),
            ("format 5", 1),
            ("format 7", 3),
        ],
        [(4585, 4585), (1735, 1707)],
    ),
    (
        &[("3DE", 748, 3), ("EFT", 535, 0), ("Seff", 5, 0)],
        &[
            ("3DE", 747),
            ("3DE, frames past its end", 1),
            ("EFT", 535),
            ("format 5", 1),
            ("format 7", 4),
        ],
        [(5927, 5924), (2237, 2200)],
    ),
    (
        &[("3DE", 1445, 7), ("EFT", 1057, 0), ("Seff", 5, 0)],
        &[
            ("3DE", 1415),
            ("3DE, frames past its end", 30),
            ("EF2", 5),
            ("EF3", 145),
            ("EFT", 907),
            ("format 5", 1),
            ("format 7", 4),
        ],
        [(12377, 12376), (4352, 4328)],
    ),
    (
        &[("3DE", 1337, 7), ("EFT", 969, 0), ("Seff", 5, 0)],
        &[
            ("3DE", 1335),
            ("3DE, frames past its end", 2),
            ("EF2", 5),
            ("EF3", 65),
            ("EFT", 899),
            ("format 5", 1),
            ("format 7", 4),
        ],
        [(11267, 11260), (4051, 4027)],
    ),
];

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_effect_of_the_four_clients_reads_or_is_refused_in_the_clients_words() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let outcomes: Vec<Outcome> = std::thread::scope(|s| {
        let runs: Vec<_> = CLIENTS
            .map(|name| samples.join(name))
            .into_iter()
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, outcome) in CLIENTS.iter().zip(&outcomes) {
        println!(
            "{name}: {:?} {:?} refs {:?}",
            outcome.counts, outcome.forms, outcome.refs
        );
        println!("{name} refusals: {:#?}", outcome.reasons);
        println!("{name} refused: {:#?}", outcome.refused);
    }
    for ((name, outcome), (counts, forms, refs)) in CLIENTS.iter().zip(&outcomes).zip(EXPECTED) {
        for reason in outcome.reasons.keys() {
            assert!(
                CLIENT_WORDS.iter().any(|w| shape(w) == *reason),
                "{name}: '{reason}' is not the client's"
            );
        }
        let got: Vec<(&str, usize, usize)> = outcome
            .counts
            .iter()
            .map(|(k, (r, f))| (*k, *r, *f))
            .collect();
        assert_eq!(got, counts, "{name}");
        let got: Vec<(&str, usize)> = outcome
            .forms
            .iter()
            .map(|(k, n)| (k.as_str(), *n))
            .collect();
        assert_eq!(got, forms, "{name} forms");
        assert_eq!(
            outcome.refs, refs,
            "{name} textures and meshes named, and found"
        );
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
