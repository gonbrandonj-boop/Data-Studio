//! Real (`STUDIO_LEGACY_SAMPLES`): every `.3DC`, `.3DO`, `.SMOD`, `.VANI` and `.DG` of four real clients (Episodes 4, 5, 6 and 8), read
//! from its client's `data.saf` into memory by the reader its path gives, with the client's episode rule for an SMOD
//! (Episode 8 for a version-1 index). Each file reads or is refused with one of the client's own messages; the counts
//! are printed and pinned. Nothing is written. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::{Reader, read, reader_of};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

pub(crate) const CLIENTS: [&str; 4] = ["EP4", "EP5", "EP6", "EP8"];

/// The messages a refusal may carry: the client's own (digits stand for `#`), and the studio's one cloth rule.
const CLIENT_WORDS: &[&str] = &[
    "Invalid 3DC prefix length",
    "Unsupported 3DC vertex layout",
    "Character mesh has no skeleton",
    "Character mesh has no vertices",
    "Character mesh has no triangles",
    "Invalid character vertex bone index",
    "Character triangle references a missing vertex",
    "Truncated character asset",
    "Invalid character asset count/extent at byte #: count=#, limit=#, width=#, remaining=#",
    "Item attachment has no vertices",
    "Item attachment has no triangles",
    "Item triangle references a missing vertex",
    "Invalid character asset reference encoding/termination",
    "Character reference must be a safe basename",
    "Truncated login asset at #",
    "Invalid asset count at #",
    "Unknown trailing login geometry bytes",
    "Login geometry vertex budget exceeded",
    "Login geometry triangle budget exceeded",
    "Login triangle index outside vertex array",
    "Invalid DG texture index",
    "Unsupported login DG collision flag",
    "Invalid VANI vertex count",
    "VANI mesh has no faces",
    "VANI index outside its vertex buffer",
    "Truncated animated model at #",
    "Episode # world data: truncated SMOD collision flag",
    "Episode # world data: truncated SMOD collision vertex count",
    "Episode # world data: truncated SMOD collision face count",
    "Episode # world data: invalid SMOD collision vertex count",
    "Episode # world data: invalid SMOD collision face count",
    "The client does not load this cloak cloth: the file ends early",
    "The client does not load this cloak cloth: its vertex count does not fit the file",
    "The client does not load this cloak cloth: its triangle count does not fit the file",
];

pub(crate) fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Each client folder's top level, with sizes and times: equal before and after, so nothing was written there.
pub(crate) fn listing(samples: &Path) -> Vec<(String, u64, Option<SystemTime>)> {
    let mut out = Vec::new();
    for name in CLIENTS {
        for entry in std::fs::read_dir(samples.join(name)).unwrap() {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            let file = entry.file_name().to_string_lossy().into_owned();
            out.push((format!("{name}/{file}"), meta.len(), meta.modified().ok()));
        }
    }
    out.sort();
    out
}

/// A message with each run of digits as `#`, so refusals at different offsets group together.
pub(super) fn shape(message: &str) -> String {
    let mut out = String::new();
    for c in message.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

/// Whether a shaped refusal is the client's: one of [`CLIENT_WORDS`], or a position refused by vertex ("Render vertex
/// # of #: Invalid asset scalar at #: <value>").
fn clients(reason: &str) -> bool {
    let inner = ["Render vertex # of #: ", "Collision vertex # of #: "]
        .iter()
        .find_map(|p| reason.strip_prefix(p))
        .unwrap_or(reason);
    CLIENT_WORDS.contains(&inner) || inner.starts_with("Invalid asset scalar at #: ")
}

/// What one client gives: per kind, the files read and refused; the refusals by shaped message, and by path; the SMODs
/// read only by the other episodes' collision rule.
#[derive(Default)]
struct Outcome {
    counts: BTreeMap<&'static str, (usize, usize)>,
    reasons: BTreeMap<String, usize>,
    refused: Vec<String>,
    other_rule: Vec<String>,
    /// Refused 3DCs that the cloak cloth reader reads (the manual choice, X7).
    as_cloth: usize,
}

/// The counts of the first run (2026-12-11), per client: kind, read, refused.
const EXPECTED: [&[(&str, usize, usize)]; 4] = [
    &[
        ("3DC", 2284, 0),
        ("3DC cloth", 48, 0),
        ("3DO", 298, 0),
        ("DG", 49, 0),
        ("SMOD", 1423, 0),
        ("VANI", 74, 0),
    ],
    &[
        ("3DC", 3257, 0),
        ("3DC cloth", 48, 0),
        ("3DO", 414, 0),
        ("DG", 56, 0),
        ("SMOD", 2162, 2),
        ("VANI", 123, 0),
    ],
    &[
        ("3DC", 7119, 17),
        ("3DC cloth", 48, 0),
        ("3DO", 462, 0),
        ("DG", 60, 0),
        ("SMOD", 2686, 1),
        ("VANI", 133, 0),
    ],
    &[
        ("3DC", 6486, 0),
        ("3DC cloth", 48, 0),
        ("3DO", 514, 0),
        ("DG", 69, 0),
        ("SMOD", 3005, 2),
        ("VANI", 141, 0),
    ],
];

fn kind(reader: Reader) -> &'static str {
    match reader {
        Reader::Character => "3DC",
        Reader::Cloth => "3DC cloth",
        Reader::Item => "3DO",
        Reader::Static => "SMOD",
        Reader::Morph => "VANI",
        Reader::Dungeon => "DG",
    }
}

fn run(dir: &Path) -> Outcome {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let episode8 = index.version == 1;
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut out = Outcome::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let Some(reader) = reader_of(&path) else {
            continue;
        };
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        let slot = out.counts.entry(kind(reader)).or_default();
        match read(reader, &bytes, episode8, 0) {
            Ok(opened) => {
                slot.0 += 1;
                if opened.model.notes.iter().any(|n| n.contains(" refuse")) {
                    out.other_rule.push(path.clone());
                }
                // The last frame reads as the first does.
                if let Some(morph) = opened.model.morph.filter(|m| m.frame_count > 1) {
                    read(reader, &bytes, episode8, morph.frame_count - 1).unwrap();
                }
            }
            Err(e) => {
                slot.1 += 1;
                if reader == Reader::Character {
                    match read(Reader::Cloth, &bytes, episode8, 0) {
                        Ok(_) => out.as_cloth += 1,
                        Err(cloth) => out.refused.push(format!("{path} as cloak cloth: {cloth}")),
                    }
                }
                *out.reasons.entry(shape(&e.to_string())).or_default() += 1;
                out.refused.push(format!("{path}: {e}"));
            }
        }
    }
    out
}

/// About 9 seconds in a debug build.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_mesh_of_the_four_clients_reads_or_is_refused_in_the_clients_words() {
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
    for ((name, outcome), expected) in CLIENTS.iter().zip(&outcomes).zip(EXPECTED) {
        println!("{name}: {:?}", outcome.counts);
        println!("{name} refusals: {:#?}", outcome.reasons);
        println!("{name} refused: {:#?}", outcome.refused);
        println!(
            "{name} read by the other collision rule: {:#?}",
            outcome.other_rule
        );
        for reason in outcome.reasons.keys() {
            assert!(clients(reason), "{name}: '{reason}' is not the client's");
        }
        let counts: Vec<(&str, usize, usize)> = outcome
            .counts
            .iter()
            .map(|(k, (r, f))| (*k, *r, *f))
            .collect();
        assert_eq!(counts, expected, "{name}");
        // EP6's Character\wing\3dc files but wings.3dc have the cloth's layout, which the character reader refuses.
        // wings.3dc has 48-byte vertices after a 0 word: no reader of the client's reads it.
        let wings = if *name == "EP6" { 16 } else { 0 };
        assert_eq!(outcome.as_cloth, wings, "{name}");
        // t23-review m-7 (row 35): which ones, not only how many: every refused 3DC is one of those wings, and the one the
        // cloth reader refuses too is wings.3dc.
        let refused_3dc = |end: &str| -> Vec<String> {
            let lower = outcome.refused.iter().map(|r| r.to_ascii_lowercase());
            lower
                .filter_map(|r| r.split_once(end).map(|(path, _)| path.to_owned()))
                .filter(|p| p.ends_with(".3dc"))
                .collect()
        };
        let (refused, not_cloth) = (refused_3dc(": "), refused_3dc(" as cloak cloth: "));
        assert_eq!(
            refused.len(),
            if *name == "EP6" { 17 } else { 0 },
            "{name}: {refused:?}"
        );
        assert!(
            refused
                .iter()
                .all(|p| p.starts_with(r"character\wing\3dc\")),
            "{name}: {refused:?}"
        );
        let expected: &[&str] = if *name == "EP6" {
            &[r"character\wing\3dc\wings.3dc"]
        } else {
            &[]
        };
        assert_eq!(not_cloth, expected, "{name}");
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
