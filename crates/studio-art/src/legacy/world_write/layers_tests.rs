//! A field's ground slots edited on a synthetic field: each edit changes only its record, the client still reads the
//! file, and a refused edit changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::legacy::world::read_wld;
use crate::legacy::world_write::ground::{Area, set_slots_in};
use crate::legacy::world_write::tests::field;

/// Where the synthetic field's slot records begin: after the signature, the extent, and a side of 3.
const TABLE: usize = 8 + 3 * 3 * 3;

fn layers(bytes: &[u8]) -> Vec<(String, f32, String)> {
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    (read_wld(bytes, false).unwrap().layers.iter())
        .map(|l| (text(&l.texture), l.tile_size, text(&l.associated_reference)))
        .collect()
}

#[test]
fn a_slot_is_added_after_the_last_and_the_rest_of_the_file_moves_whole() {
    let before = field(false);
    let mut bytes = before.clone();
    let first = layers(&before);
    assert_eq!(first.len(), 1);
    assert!(set_layer(false, &mut bytes, 1, "sand01.dds", 8.0).unwrap());
    assert_eq!(bytes.len(), before.len() + RECORD);
    let now = layers(&bytes);
    assert_eq!(now[0], first[0]);
    assert_eq!(now[1], ("sand01.dds".to_owned(), 8.0, String::new()));
    // Everything before the new record, but the count, and everything after it is as it was.
    let at = TABLE + 4 + RECORD;
    assert_eq!(bytes[..TABLE], before[..TABLE]);
    assert_eq!(bytes[TABLE + 4..at], before[TABLE + 4..at]);
    assert_eq!(bytes[at + RECORD..], before[at..]);
    // The same again changes nothing.
    assert!(!set_layer(false, &mut bytes, 1, "sand01.dds", 8.0).unwrap());
}

#[test]
fn a_slot_is_replaced_in_place_and_keeps_its_reference() {
    let mut bytes = field(false);
    set_layer(false, &mut bytes, 1, "a_long_name_of_a_texture.tga", 8.0).unwrap();
    let reference = TABLE + 4 + RECORD + NAME + 4;
    bytes[reference..reference + 4].copy_from_slice(b"step");
    let before = bytes.clone();
    assert!(set_layer(false, &mut bytes, 1, "moss.dds", 16.0).unwrap());
    assert_eq!(
        layers(&bytes)[1],
        ("moss.dds".to_owned(), 16.0, "step".to_owned())
    );
    assert_eq!(bytes.len(), before.len());
    let changed: Vec<usize> = (0..bytes.len())
        .filter(|&i| bytes[i] != before[i])
        .collect();
    let record = TABLE + 4 + RECORD;
    assert!(
        changed
            .iter()
            .all(|&i| (record..record + NAME + 4).contains(&i)),
        "{changed:?}"
    );
    // The longer name's tail is not left behind the shorter one.
    assert!(bytes[record + 8..record + NAME].iter().all(|&b| b == 0));
}

#[test]
fn a_ninth_slot_a_gap_and_a_bad_name_or_tile_are_refused_and_change_nothing() {
    let mut bytes = field(false);
    let before = bytes.clone();
    let why = |r: Result<bool>| r.unwrap_err().to_string();
    assert_eq!(
        why(set_layer(false, &mut bytes, 8, "x.dds", 4.0)),
        "The client draws ground slots 1 to 8: there is no slot 9"
    );
    assert_eq!(
        why(set_layer(false, &mut bytes, 3, "x.dds", 4.0)),
        "This field has 1 ground slots: the next one to add is slot 2"
    );
    for name in ["a\0b.dds", "a\tb.dds", "a\u{7f}.dds", "é.dds"] {
        assert!(
            set_layer(false, &mut bytes, 1, name, 4.0).is_err(),
            "{name:?}"
        );
    }
    assert_eq!(
        why(set_layer(false, &mut bytes, 1, "", 4.0)),
        "A ground slot's texture is a file name of 1 to 255 plain characters"
    );
    assert!(set_layer(false, &mut bytes, 1, &"x".repeat(256), 4.0).is_err());
    for tile in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert_eq!(
            why(set_layer(false, &mut bytes, 1, "x.dds", tile)),
            "A ground slot's tile size is above 0: the game units one repeat of its texture covers"
        );
    }
    // A name the client's reader refuses is refused by it.
    assert!(
        why(set_layer(false, &mut bytes, 1, "..\\x.dds", 4.0))
            .starts_with("The client would not read the file after this edit")
    );
    assert_eq!(bytes, before);
    // Eight slots fill, and no ninth is made.
    for slot in 1..8 {
        set_layer(false, &mut bytes, slot, "x.dds", 4.0).unwrap();
    }
    assert_eq!(layers(&bytes).len(), 8);
    assert!(set_layer(false, &mut bytes, 8, "x.dds", 4.0).is_err());
}

#[test]
fn a_slot_is_taken_out_only_when_no_sample_names_it_and_it_is_not_the_last() {
    let mut bytes = field(false);
    let why = |r: Result<bool>| r.unwrap_err().to_string();
    assert_eq!(
        why(clear_layer(false, &mut bytes, 0)),
        "9 samples of the ground name slot 1: paint them with another slot first, then take it out"
    );
    assert_eq!(
        why(clear_layer(false, &mut bytes, 1)),
        "Ground slot 2 has no texture to take out"
    );
    set_layer(false, &mut bytes, 1, "sand.dds", 4.0).unwrap();
    set_layer(false, &mut bytes, 2, "moss.dds", 4.0).unwrap();
    let before = bytes.clone();
    // Slot 2 (the middle one) goes: its record is empty, and slot 3 keeps its number.
    assert!(clear_layer(false, &mut bytes, 1).unwrap());
    let now = layers(&bytes);
    assert_eq!(now[1], (String::new(), 0.0, String::new()));
    assert_eq!(now[2].0, "moss.dds");
    assert_eq!(bytes.len(), before.len());
    // Every sample painted to slot 3, slot 1 may go; then slot 3 is the only one, and stays.
    let all = Area::of(3, 0, 0, 3, 9).unwrap();
    set_slots_in(false, &mut bytes, all, &[2; 9]).unwrap();
    assert!(clear_layer(false, &mut bytes, 0).unwrap());
    let kept = bytes.clone();
    set_slots_in(false, &mut bytes, all, &[2; 9]).unwrap();
    assert_eq!(
        why(clear_layer(false, &mut bytes, 2)),
        "9 samples of the ground name slot 3: paint them with another slot first, then take it out"
    );
    assert_eq!(bytes, kept);
}
