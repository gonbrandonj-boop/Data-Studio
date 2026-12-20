//! An old client's `.EFT` written with other values: what nobody touched keeps its bytes, and what the game would not
//! take is refused. Real (`STUDIO_LEGACY_SAMPLES`): every `.EFT` of the four clients.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::super::effect::tests::eft_file;
use super::super::effect::{self, Kind, kind_of};
use super::super::real_tests::{CLIENTS, listing, samples};
use super::*;
use crate::effect::edit::{most_a_second, never_empties};
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

/// As the window sends it.
fn edits(json: Value) -> Edits {
    serde_json::from_value(json).unwrap()
}

fn one(record: Value) -> Edits {
    edits(json!({ "records": [record] }))
}

fn words(file: &[u8], edits: &Edits) -> String {
    edited(file, edits).unwrap_err().to_string()
}

fn files() -> [Vec<u8>; 3] {
    [
        eft_file(b"EFT", None),
        eft_file(b"EF2", None),
        eft_file(b"EF3", Some([7, 1])),
    ]
}

/// Where two files of one length are not the same.
fn changed(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

#[test]
fn no_edit_gives_the_same_bytes_and_one_value_changes_its_own_only() {
    for file in files() {
        assert_eq!(edited(&file, &Edits::default()).unwrap(), file);
        // The value it has: nothing changes.
        let same = one(json!({ "index": 0, "values": { "maximumRate": [10] } }));
        assert_eq!(edited(&file, &same).unwrap(), file);

        let rate = one(json!({ "index": 0, "values": { "maximumRate": [12.5] } }));
        let made = edited(&file, &rate).unwrap();
        // Behind the signature, the two names, the record's, three axes, seven numbers and the frame interval.
        let at = 3 + 4 + (4 + 9) + 4 + (4 + 8) + 4 + (4 + 6) + 12 + 28 + 4;
        assert!(
            changed(&file, &made)
                .iter()
                .all(|i| (at..at + 4).contains(i))
        );
        assert_eq!(made[at..at + 4], 12.5f32.to_le_bytes());

        let start = edits(json!({ "starts": [[0, 0, 0.75]] }));
        let made = edited(&file, &start).unwrap();
        assert!(changed(&file, &made).iter().all(|&i| i >= file.len() - 4));
        assert_eq!(
            effect::eft(&made).unwrap().sequences[0].entries[0].time,
            0.75
        );
    }
}

#[test]
fn keys_are_added_taken_out_and_kept_with_the_names_as_they_are_stored() {
    for file in files() {
        let more = one(json!({
            "index": 0,
            "colorKeys": [[1, 0.5, 0.25, 1, 0], [0, 0, 1, 0.5, 0.5], [0, 0, 1, 0, 1]],
            "sizeKeys": [],
            "textureIds": [1, 0],
        }));
        let made = edited(
            &file,
            &Edits {
                textures: vec!["new.dds".into()],
                ..more
            },
        )
        .unwrap();
        let read = effect::eft(&made).unwrap();
        assert_eq!(read.textures, [b"fog.dds".to_vec(), b"new.dds".to_vec()]);
        let r = &read.records[0];
        assert_eq!(r.color_keys.len(), 3);
        assert_eq!(
            (r.color_keys[1].rgba, r.color_keys[1].time),
            ([0.0, 0.0, 1.0, 0.5], 0.5)
        );
        assert!(r.size_keys.is_empty());
        assert_eq!(
            (r.texture_ids.clone(), r.velocity_keys.len()),
            (vec![1, 0], 1)
        );
        // The NUL of every name, the new one's too.
        for name in [
            &b"ring.3DE\0"[..],
            b"fog.dds\0",
            b"new.dds\0",
            b"spark\0",
            b"cast\0",
        ] {
            assert!(made.windows(name.len()).any(|w| w == name));
        }
        // And back, but for the added name.
        let back = one(json!({
            "index": 0,
            "colorKeys": [[1, 0.5, 0.25, 1, 0]],
            "sizeKeys": [[1, 2, 0]],
            "textureIds": [0],
        }));
        let back = edited(&made, &back).unwrap();
        assert_eq!(back.len(), file.len() + 4 + 8);
    }
}

#[test]
fn a_nan_and_a_minus_zero_nobody_touched_keep_their_bits() {
    let mut file = eft_file(b"EFT", None);
    let spot = |file: &[u8], value: [f32; 2]| {
        let wanted: Vec<u8> = value.iter().flat_map(|v| v.to_le_bytes()).collect();
        file.windows(8).position(|w| w == wanted).unwrap()
    };
    let key = spot(&file, [1.0, 0.5]); // the colour key's red and green
    file[key..key + 4].copy_from_slice(&0x7FC0_1234u32.to_le_bytes());
    file[key + 4..key + 8].copy_from_slice(&(-0.0f32).to_le_bytes());
    let read = effect::eft(&file).unwrap();
    assert!(read.records[0].color_keys[0].rgba[0].is_nan());
    // As the window has them: null and 0. The key itself stays first, then goes behind a new one.
    let row = json!([null, 0, 0.25, 1, 0]);
    let kept = one(json!({ "index": 0, "colorKeys": [row] }));
    assert_eq!(edited(&file, &kept).unwrap(), file);
    let moved = one(json!({ "index": 0, "colorKeys": [[0, 0, 0, 0, -1], row] }));
    let made = edited(&file, &moved).unwrap();
    assert!(made.windows(20).any(|w| w == &file[key..key + 20]));
    // Its blue changed alone.
    let blue = one(json!({ "index": 0, "colorKeys": [[null, 0, 0.5, 1, 0]] }));
    let made = edited(&file, &blue).unwrap();
    assert!(
        changed(&file, &made)
            .iter()
            .all(|i| (key + 8..key + 12).contains(i))
    );
    // A new key cannot hold what is no number.
    let new = one(json!({ "index": 0, "colorKeys": [row, [null, 0, 0, 0, 1]] }));
    assert!(words(&file, &new).contains("not a number"));
}

#[test]
fn what_the_game_would_not_take_is_refused_with_the_reason() {
    let file = eft_file(b"EFT", None);
    let value = |name: &str, v: Value| one(json!({ "index": 0, "values": { name: v } }));
    for (edits, says) in [
        (value("sourceBlend", json!([13])), "draws 0 to 12"),
        (value("destinationBlend", json!([-1])), "draws 0 to 12"),
        (value("meshIndex", json!([1])), "the file names 1"),
        (value("maximumRate", json!([3e9])), "the most in a client"),
        (
            value("maximumRate", json!([100_001])),
            "the most in a client",
        ),
        (value("minimumRate", json!([-3e9])), "the most in a client"),
        (value("maximumRate", json!([1e300])), "too large"),
        (value("maximumRate", json!([null])), "not a number"),
        (value("motionMode", json!([0.5])), "whole number"),
        (value("motionMode", json!([3e9])), "whole number"),
        (value("position", json!([1])), "number of values"),
        (value("nothing", json!([1])), "no value nothing"),
        (value("ef3RenderFields", json!([1, 0])), "only an EF3"),
        (one(json!({ "index": 4 })), "Emitter 4: there is none"),
        (one(json!({ "index": 0, "textureIds": [1] })), "texture 1"),
        (
            one(json!({ "index": 0, "colorKeys": [[0, 0, 0, 0, 1], [0, 0, 0, 0, 1]] })),
            "must go up",
        ),
        (edits(json!({ "starts": [[0, 1, 0]] })), "has no emitter 1"),
        (
            edits(json!({ "textures": ["..\\a.dds"] })),
            "without a folder",
        ),
        (edits(json!({ "textures": [""] })), "is empty"),
        (edits(json!({ "textures": ["불.dds"] })), "Windows-1252"),
    ] {
        let words = words(&file, &edits);
        assert!(words.contains(says), "{words}");
    }
    // Any of these in a texture list the file has already is no reason to refuse another edit.
    let mut odd = one(json!({ "index": 0, "textureIds": [0] }));
    odd.records[0].texture_ids = Some(vec![0, 0]);
    assert!(edited(&file, &odd).is_ok());
}

#[test]
fn a_loop_without_a_life_and_a_rate_past_any_are_refused_only_when_the_edit_brings_them() {
    let file = eft_file(b"EFT", None);
    let set = |file: &[u8], values: Value| {
        edited(file, &one(json!({ "index": 0, "values": values }))).map_err(|e| e.to_string())
    };
    let never = "its life must be more than 0";
    // No loop: a life of 0 is taken, and the loop is not switched on over it.
    let still = set(
        &file,
        json!({ "continueEmission": [0], "minimumLifetime": [0] }),
    )
    .unwrap();
    assert!(
        set(&still, json!({ "continueEmission": [1] }))
            .unwrap_err()
            .contains(never)
    );
    set(
        &still,
        json!({ "continueEmission": [1], "minimumLifetime": [0.5] }),
    )
    .unwrap();
    let on = set(
        &file,
        json!({ "continueEmission": [1], "minimumLifetime": [1], "maximumLifetime": [2] }),
    )
    .unwrap();
    for life in [json!([0]), json!([-1])] {
        assert!(
            set(&on, json!({ "minimumLifetime": life }))
                .unwrap_err()
                .contains(never)
        );
    }
    // No picture is made at a rate of 0, and the rate is not raised then.
    let none = json!({ "minimumLifetime": [0], "minimumRate": [0], "maximumRate": [0] });
    let none = set(&on, none).unwrap();
    assert!(
        set(&none, json!({ "maximumRate": [5] }))
            .unwrap_err()
            .contains(never)
    );
    set(&on, json!({ "maximumRate": [100_000] })).unwrap();

    // What the file itself holds so saves with another value changed.
    let (mut own, old) = (on.clone(), super::super::effect::eft(&on).unwrap());
    let r = &old.records[0];
    let held = [
        r.maximum_rate,
        r.maximum_lifetime,
        r.minimum_rate,
        r.minimum_lifetime,
    ];
    let bytes = |v: [f32; 4]| v.map(f32::to_le_bytes).concat();
    let at = own.windows(16).position(|w| w == bytes(held)).unwrap();
    own[at..at + 16].copy_from_slice(&bytes([4e9, 0.0, 4e9, 0.0]));
    let made = set(
        &own,
        json!({ "angularSpeed": [3], "continueEmission": [1] }),
    )
    .unwrap();
    assert_eq!(made[at..at + 16], bytes([4e9, 0.0, 4e9, 0.0]));
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_effect_of_the_four_clients_writes_back_the_same() {
    let Some(samples) = samples() else {
        eprintln!("skipped: set STUDIO_LEGACY_SAMPLES");
        return;
    };
    let before = listing(&samples);
    for name in CLIENTS {
        let dir = samples.join(name);
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        let (mut whole, mut one_changed, mut refused) = (0, 0, 0);
        let (mut rate, mut growing) = (0.0f64, 0);
        for (path, entry) in index.files() {
            let path = decode_ansi(&path);
            if kind_of(&path) != Some(Kind::Eft) {
                continue;
            }
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            let Ok(file) = effect::eft(&bytes) else {
                refused += 1;
                continue;
            };
            assert!(
                edited(&bytes, &Edits::default()).unwrap() == bytes,
                "{path}"
            );
            whole += 1;
            for r in &file.records {
                rate = rate.max(most_a_second(r));
                growing += usize::from(never_empties(r));
            }
            // And its first, middle and last record with one value changed: that value's four bytes are another, no more.
            let last = file.records.len().saturating_sub(1);
            let some: BTreeSet<usize> = [0, last / 2, last].into();
            for index in some.into_iter().filter(|i| *i < file.records.len()) {
                let edit = one(json!({ "index": index, "values": { "unknown44": [1234.5] } }));
                let made = edited(&bytes, &edit).unwrap();
                let at = changed(&bytes, &made);
                assert!(at.iter().all(|i| i - at[0] < 4), "{path} {index}");
                one_changed += 1;
            }
        }
        println!(
            "{name}: {whole} effects the same, {one_changed} emitters changed alone, {refused} no client reads; \
             {rate} pictures a second at most, {growing} emitters never empty"
        );
        assert!(whole > 0);
    }
    assert_eq!(listing(&samples), before);
}
