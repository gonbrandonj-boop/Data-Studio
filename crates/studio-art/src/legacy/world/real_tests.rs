//! Real (`STUDIO_LEGACY_SAMPLES`): every `.wld`, `.zon`, `.wtr`, `.mani` and `.env` of four real clients (Episodes 4, 5, 6 and 8), read
//! from its client's `data.saf` into memory by the reader its extension gives, a `.wld` by its client's environment
//! rule first (Episode 8 for a version-1 index). Each reads or is refused with the client's own words (or,
//! for what the studio does not read, the studio's). Each `.wld` is also read by each rule alone, and which rules read
//! it to the end is printed per client and pinned. Nothing is written. Ignored unless asked for
//! (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples, shape};
use super::{kind_of, read, read_wld};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::{WorldKind, WorldModel};

/// The client's messages, digits as `#`.
const CLIENT_WORDS: &[&str] = &[
    "Login asset exceeds 64 MiB",
    "Truncated login asset at 0",
    "Invalid asset count at 0",
    "Invalid asset scalar at 0",
    "Control character in login reference",
    "Scene requires an original DUN or FLD world",
    "Unsupported field terrain extent (even, 2..2048 required)",
    "Selection terrain has no material layers",
    "Field terrain material tiling does not match its active slot",
    "Empty field material slot has an associated reference",
    "Field terrain has no active materials",
    "Asset name must be a relative path without streams",
    "Invalid asset path component",
    "World music reference is outside its asset list",
    "World ambient sound reference is outside its asset list",
    "World NPC patrol count exceeds its aggregate header",
    "Unsupported trailing world environment data",
    "Episode 8 world data: ",
    "Truncated TacticsZone.zon",
    "Original water file has an invalid header",
    "Original water file is truncated",
    "Truncated animated model at 0",
    "Environment timeline ",
];

/// The studio's own words, for what it does not read.
const STUDIO_WORDS: &[&str] = &["The studio does not read FL2"];

/// What one client gives: per kind the files read and refused; per form the files read; for each `.wld`, which rules
/// read it to the end; the refusals by message and by path.
#[derive(Default)]
struct Outcome {
    episode8: bool,
    counts: BTreeMap<&'static str, (usize, usize)>,
    forms: BTreeMap<String, usize>,
    rules: BTreeMap<String, usize>,
    reasons: BTreeMap<String, usize>,
    refused: Vec<String>,
    /// The `.wld` files only one rule reads, by name, with the rule.
    one_rule: Vec<String>,
    /// Each `Login2.wld` of the client: its length and what its first four bytes and its reading say.
    login2: Vec<(usize, Option<bool>, String)>,
}

fn kind(k: WorldKind) -> &'static str {
    match k {
        WorldKind::World => "wld",
        WorldKind::TacticsZones => "zon",
        WorldKind::WaterLayout => "wtr",
        WorldKind::ManiMotion => "mani",
        WorldKind::EnvironmentPhases => "env",
    }
}

/// Which rules read a `.wld` to the end, by its signature.
fn rules(bytes: &[u8]) -> String {
    let signature = String::from_utf8_lossy(&bytes[..bytes.len().min(3)]).into_owned();
    let which = match (
        read_wld(bytes, false).is_ok(),
        read_wld(bytes, true).is_ok(),
    ) {
        (true, true) => "both rules",
        (true, false) => "Episodes 4 to 6 only",
        (false, true) => "Episode 8 only",
        (false, false) => "neither rule",
    };
    format!("{signature}: {which}")
}

fn run(dir: &Path) -> Outcome {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut out = Outcome {
        episode8: index.version == 1,
        ..Outcome::default()
    };
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let Some(k) = kind_of(&path) else { continue };
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        if k == WorldKind::World {
            let rule = rules(&bytes);
            if rule.ends_with("only") {
                out.one_rule.push(format!("{path}: {rule}"));
            }
            *out.rules.entry(rule).or_default() += 1;
        }
        if path.to_ascii_lowercase().ends_with("login2.wld") {
            let layout = read_wld(&bytes, out.episode8)
                .map(|w| String::from_utf8_lossy(&w.layout).into_owned())
                .unwrap_or_else(|e| e.to_string());
            (out.login2).push((bytes.len(), super::signature(&bytes), layout));
        }
        let slot = out.counts.entry(kind(k)).or_default();
        let opened = match read(&path, &bytes, out.episode8) {
            Ok(opened) => opened,
            Err(e) => {
                slot.1 += 1;
                *out.reasons.entry(shape(&e.to_string())).or_default() += 1;
                out.refused.push(format!("{path}: {e}"));
                continue;
            }
        };
        slot.0 += 1;
        let form = match &opened.value {
            WorldModel::World(_) => opened.layout.clone(),
            WorldModel::TacticsZones(_) => shape(&opened.layout),
            other => kind(other.kind()).to_owned(),
        };
        *out.forms.entry(form).or_default() += 1;
    }
    out
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_world_file_of_the_four_clients_reads_or_is_refused_in_the_clients_words() {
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
    for (name, o) in CLIENTS.iter().zip(&outcomes) {
        println!(
            "{name} (Episode 8 rule first: {}): {:?}",
            o.episode8, o.counts
        );
        println!("{name} forms: {:#?}", o.forms);
        println!(
            "{name} environment rules that read each .wld to the end: {:#?}",
            o.rules
        );
        println!("{name} .wld files only one rule reads: {:#?}", o.one_rule);
        println!("{name} refusals: {:#?}", o.reasons);
        println!("{name} refused: {:#?}", o.refused);
    }
    // The regression case: `Login2.wld` is a dungeon with no placement, 688 bytes, naming `DUN_LOGIN_N.dg`.
    let logins: usize = outcomes.iter().map(|o| o.login2.len()).sum();
    println!("Login2.wld in {logins} places of the four clients");
    assert!(logins > 0, "no client of the samples holds a Login2.wld");
    for (name, o) in CLIENTS.iter().zip(&outcomes) {
        for found in &o.login2 {
            assert_eq!(
                *found,
                (688, Some(false), "DUN_LOGIN_N.dg".to_owned()),
                "{name}"
            );
        }
    }
    for (name, o) in CLIENTS.iter().zip(&outcomes) {
        for reason in o.reasons.keys() {
            let ours = |w: &&str| reason.starts_with(&shape(w));
            assert!(
                CLIENT_WORDS.iter().any(ours) || STUDIO_WORDS.iter().any(ours),
                "{name}: '{reason}' is neither the client's nor the studio's"
            );
        }
    }
    let got: Vec<Vec<(&str, usize, usize)>> = outcomes
        .iter()
        .map(|o| o.counts.iter().map(|(k, (r, f))| (*k, *r, *f)).collect())
        .collect();
    let rules: Vec<Vec<(&str, usize)>> = outcomes
        .iter()
        .map(|o| o.rules.iter().map(|(k, n)| (k.as_str(), *n)).collect())
        .collect();
    assert_eq!(got, EXPECTED_COUNTS, "read and refused per kind");
    assert_eq!(rules, EXPECTED_RULES, "which rules read each .wld");
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}

/// The counts of the first run (2026-12-11), per client: kind, read, refused.
const EXPECTED_COUNTS: [&[(&str, usize, usize)]; 4] = [
    &[
        ("mani", 35, 0),
        ("wld", 80, 0),
        ("wtr", 2, 0),
        ("zon", 1, 0),
    ],
    &[
        ("mani", 47, 0),
        ("wld", 91, 0),
        ("wtr", 3, 0),
        ("zon", 1, 0),
    ],
    &[
        ("mani", 61, 0),
        ("wld", 103, 0),
        ("wtr", 6, 0),
        ("zon", 1, 0),
    ],
    &[
        ("env", 138, 1),
        ("mani", 64, 0),
        ("wld", 145, 2),
        ("wtr", 8, 0),
        ("zon", 1, 0),
    ],
];
/// Per client: a `.wld`'s signature and which rules read it to the end, and how many.
const EXPECTED_RULES: [&[(&str, usize)]; 4] = [
    &[("DUN: both rules", 51), ("FLD: both rules", 29)],
    &[("DUN: both rules", 58), ("FLD: both rules", 33)],
    &[("DUN: both rules", 69), ("FLD: both rules", 34)],
    &[
        ("DUN: both rules", 97),
        ("DUN: neither rule", 2),
        ("FLD: both rules", 48),
    ],
];
