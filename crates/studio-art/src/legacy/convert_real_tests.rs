//! Real (`STUDIO_LEGACY_SAMPLES`): every character mesh and cloak cloth of four real clients (Episodes 4, 5, 6 and 8), read from its client's `data.saf`
//! into memory, goes to the other layout and back; every `.3DC` and `.3DO` scaled by 1, 1, 1 is the same bytes. Nothing
//! is written. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::{Reader, reader_of};
use super::{layout, scale};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// Per client: 333 files leading with 0 exact both ways, with 333 (exact but the word, written 0) and after a header
/// (exact after it); 444 files exact both ways, 444 files with vertices whose weights 333 cannot keep (exact but for
/// them, and how many such vertices), 444 files the client would not read in 333; files scaled by 1, 1, 1.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    zero_333: usize,
    exact_333: usize,
    after_header: usize,
    exact_444: usize,
    named_444: usize,
    vertices_named: usize,
    refused_444: usize,
    scaled: usize,
}

/// Where the first vertex of a character mesh or a cloak is.
fn first_vertex(reader: Reader, bytes: &[u8]) -> usize {
    let lead = i32::from_le_bytes(bytes[..4].try_into().unwrap());
    let head = 4 + if lead < 333 { lead as usize } else { 0 };
    if reader == Reader::Cloth {
        return head + 4;
    }
    let bones = u32::from_le_bytes(bytes[head..head + 4].try_into().unwrap()) as usize;
    head + 4 + bones * 64 + 4
}

fn one(reader: Reader, bytes: &[u8], counts: &mut Counts, path: &str) {
    let lead = i32::from_le_bytes(bytes[..4].try_into().unwrap());
    if lead == 444 {
        let three = match layout(reader, bytes, 333) {
            Ok(three) => three,
            Err(e) => {
                assert!(
                    e.to_string().contains("would not be read by the client"),
                    "{path}: {e}"
                );
                counts.refused_444 += 1;
                return;
            }
        };
        let back = layout(reader, &three.bytes, 444).unwrap();
        assert_eq!(back.bytes.len(), bytes.len(), "{path}");
        if back.bytes == bytes {
            assert!(three.changed.is_empty(), "{path}");
            counts.exact_444 += 1;
            return;
        }
        let first = first_vertex(reader, bytes);
        // A weight a rounding step beside what the client reads is not named.
        let near = |i: usize| {
            let at = i - (i - first) % 4;
            let of = |b: &[u8]| f32::from_le_bytes(b[at..at + 4].try_into().unwrap());
            (of(bytes) - of(&back.bytes)).abs() < 1e-6
        };
        let named = |i: usize| {
            i >= first
                && (16..24).contains(&((i - first) % 48))
                && (three.changed.binary_search(&((i - first) / 48)).is_ok() || near(i))
        };
        assert!(
            (0..bytes.len()).all(|i| bytes[i] == back.bytes[i] || named(i)),
            "{path}"
        );
        counts.named_444 += 1;
        counts.vertices_named += three.changed.len();
        return;
    }
    let four = layout(reader, bytes, 444).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert!(four.changed.is_empty(), "{path}");
    let back = layout(reader, &four.bytes, 333).unwrap();
    assert!(back.changed.is_empty(), "{path}");
    if lead == 0 {
        assert_eq!(back.bytes, bytes, "{path}");
        counts.zero_333 += 1;
    } else if lead == 333 {
        assert_eq!(back.bytes[4..], bytes[4..], "{path}");
        counts.exact_333 += 1;
    } else {
        assert_eq!(back.bytes[4..], bytes[4 + lead as usize..], "{path}");
        counts.after_header += 1;
    }
}

/// The counts of the first run (2026-12-12), per client.
const EXPECTED: [Counts; 4] = [
    Counts {
        zero_333: 2282,
        exact_333: 0,
        after_header: 2,
        exact_444: 0,
        named_444: 0,
        vertices_named: 0,
        refused_444: 0,
        scaled: 2630,
    },
    Counts {
        zero_333: 3255,
        exact_333: 0,
        after_header: 2,
        exact_444: 0,
        named_444: 0,
        vertices_named: 0,
        refused_444: 0,
        scaled: 3719,
    },
    Counts {
        zero_333: 5199,
        exact_333: 0,
        after_header: 2,
        exact_444: 486,
        named_444: 1432,
        vertices_named: 339463,
        refused_444: 0,
        scaled: 7629,
    },
    Counts {
        zero_333: 4547,
        exact_333: 0,
        after_header: 2,
        exact_444: 743,
        named_444: 1194,
        vertices_named: 210736,
        refused_444: 0,
        scaled: 7048,
    },
];

/// The cloak cloths of each client (first run 2026-12-15): all 333 leading with 0. Their `scaled` is counted above.
const CLOAKS: [Counts; 4] = [const {
    Counts {
        zero_333: 48,
        exact_333: 0,
        after_header: 0,
        exact_444: 0,
        named_444: 0,
        vertices_named: 0,
        refused_444: 0,
        scaled: 0,
    }
}; 4];

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_character_mesh_and_cloak_goes_to_the_other_layout_and_back_and_scale_1_keeps_every_file() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let (mut all, mut all_cloaks) = (Vec::new(), Vec::new());
    for client in CLIENTS {
        let dir = samples.join(client);
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        let (mut counts, mut cloaks) = (Counts::default(), Counts::default());
        for (path, entry) in index.files() {
            let path = decode_ansi(&path);
            let Some(reader) = reader_of(&path)
                .filter(|r| matches!(r, Reader::Character | Reader::Cloth | Reader::Item))
            else {
                continue;
            };
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            // What the client refuses is refused here too.
            let Ok(scaled) = scale(reader, &bytes, [1.0; 3]) else {
                continue;
            };
            assert_eq!(scaled.bytes, bytes, "{path}");
            counts.scaled += 1;
            match reader {
                Reader::Character => one(reader, &bytes, &mut counts, &path),
                Reader::Cloth => one(reader, &bytes, &mut cloaks, &path),
                _ => {}
            }
        }
        println!("{client}: {counts:?}; cloaks {cloaks:?}");
        all.push(counts);
        all_cloaks.push(cloaks);
    }
    assert_eq!(listing(&samples), before, "the samples were written");
    assert_eq!(all, EXPECTED);
    assert_eq!(all_cloaks, CLOAKS);
}
