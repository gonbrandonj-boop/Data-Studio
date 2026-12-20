//! Real (`STUDIO_LEGACY_SAMPLES`): every `.ANI` of four real clients (Episodes 4, 5, 6 and 8), read from its client's `data.saf` into
//! memory as the client reads it. Every one reads but Episode 6's two `ANI_V8` files, which are flagged. The counts are
//! printed and pinned. Nothing is written. Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use super::{HEAD, V8, bones, read};
use crate::file_name::decode_ansi;
use crate::legacy::real_tests::{CLIENTS, listing, samples};
use crate::model::anim::sample_frame;
use crate::sah::{Saf, Sah};

/// One client's clips: read with no signature, read as `ANI_V2`, flagged `ANI_V8`, and the others refused.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    plain: usize,
    v2: usize,
    v8: Vec<String>,
    refused: BTreeMap<String, String>,
}

fn run(dir: &Path) -> Counts {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut out = Counts::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        if !path.to_ascii_lowercase().ends_with(".ani") {
            continue;
        }
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        match read(&bytes) {
            Ok(a) => {
                // Its last frame poses every bone, and its header alone gives the same bone count.
                assert_eq!(
                    sample_frame(&a, a.last_frame as f32).joints.len(),
                    a.tracks.len()
                );
                let head = &bytes[..HEAD.min(bytes.len())];
                assert_eq!(bones(head, bytes.len()).unwrap(), a.tracks.len());
                if a.key_offset == 1 {
                    out.v2 += 1;
                } else {
                    out.plain += 1;
                }
            }
            Err(e) if bytes.starts_with(V8) => {
                assert!(e.to_string().starts_with("ANI_V8: "), "{path}: {e}");
                out.v8.push(path);
            }
            Err(e) => {
                out.refused.insert(path, e.to_string());
            }
        }
    }
    out
}

/// Per client: clips read with no signature, read as `ANI_V2`, flagged `ANI_V8` (3,426 / 3,731 /
/// 5,659 / 5,951 files; `ANI_V2` x1,470 in EP6 and x350 in EP8; 2 `ANI_V8` in EP6).
const EXPECTED: [(usize, usize, usize); 4] =
    [(3426, 0, 0), (3731, 0, 0), (4187, 1470, 2), (5601, 350, 0)];

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_clip_of_the_four_clients_reads_but_the_two_ani_v8_files() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let counts: Vec<Counts> = std::thread::scope(|s| {
        let runs: Vec<_> = CLIENTS
            .map(|name| samples.join(name))
            .into_iter()
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for ((name, c), expected) in CLIENTS.iter().zip(&counts).zip(EXPECTED) {
        println!(
            "{name}: {} clips: {} with no signature, {} ANI_V2, {} ANI_V8 flagged {:?}, {} refused {:#?}",
            c.plain + c.v2 + c.v8.len() + c.refused.len(),
            c.plain,
            c.v2,
            c.v8.len(),
            c.v8,
            c.refused.len(),
            c.refused
        );
        assert!(c.refused.is_empty(), "{name}");
        assert_eq!((c.plain, c.v2, c.v8.len()), expected, "{name}");
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
