//! Rows the library adds: a new model's name and place taken out again give back the same bytes, and an effect, a
//! music zone or a sound added after the last is exactly the old file with the new row (and name) put in.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::added::{add_row, remove_effect};
use super::tests::field;
use super::*;
use crate::legacy::world::read_wld;

const AT: [f32; 9] = [3.0, 1.0, 2.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];

/// `before` with `with` put in at `at`, and the u32 count at `count` raised by one.
fn put_in(before: &[u8], count: usize, at: usize, with: &[u8]) -> Vec<u8> {
    let mut out = before.to_vec();
    out.splice(at..at, with.iter().copied());
    let n = u32::from_le_bytes(out[count..count + 4].try_into().unwrap());
    out[count..count + 4].copy_from_slice(&(n + 1).to_le_bytes());
    out
}

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

#[test]
fn a_new_model_added_then_deleted_gives_back_the_same_bytes() {
    for episode8 in [false, true] {
        let before = field(episode8);
        for (list, name) in [
            ("place0", &b"castle.smod"[..]),
            ("place2", b"pine.smod"),
            ("objects", b"rope.smod"),
        ] {
            let mut bytes = before.clone();
            let (index, added) = add_place(episode8, &mut bytes, list, name, AT).unwrap();
            assert!(added, "{list}");
            assert_eq!(bytes.len(), before.len() + 256 + 40);
            // The new name is the list's last, so taking its file out takes the name and its one place.
            delete_file(episode8, &mut bytes, list, index).unwrap();
            assert_eq!(bytes, before, "{list} episode8 {episode8}");
        }
    }
}

#[test]
fn an_effect_goes_after_the_last_and_is_the_old_file_with_its_row() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let m = map(Form::World { episode8 }, &before).unwrap();
        let effects = m.list("effects").unwrap();
        let mut bytes = before.clone();
        assert_eq!(
            add_row(episode8, &mut bytes, "effects", b"5", AT, None).unwrap(),
            (1, false)
        );
        let mut row = floats(&AT);
        row.extend(5i32.to_le_bytes());
        let end = effects.count_at + 4 + effects.rows.len() * 40;
        assert_eq!(bytes, put_in(&before, effects.count_at, end, &row));
        let w = read_wld(&bytes, episode8).unwrap();
        assert_eq!(w.effects.len(), 2);
        assert_eq!(w.effects[1].sequence, 5);
        // Not a number, a negative sequence and a place that is no number change nothing.
        let mut other = before.clone();
        assert!(add_row(episode8, &mut other, "effects", b"fire", AT, None).is_err());
        assert!(add_row(episode8, &mut other, "effects", b"-1", AT, None).is_err());
        let mut nan = AT;
        nan[1] = f32::NAN;
        assert!(add_row(episode8, &mut other, "effects", b"1", nan, None).is_err());
        assert!(add_row(episode8, &mut other, "portals", b"1", AT, None).is_err());
        assert_eq!(other, before);
    }
}

#[test]
fn an_effect_taken_out_is_the_old_file_without_its_row() {
    for episode8 in [false, true] {
        let mut three = field(episode8);
        for sequence in [&b"5"[..], b"6", b"7"] {
            add_row(episode8, &mut three, "effects", sequence, AT, None).unwrap();
        }
        let sequences = |bytes: &[u8]| -> Vec<i32> {
            let w = read_wld(bytes, episode8).unwrap();
            w.effects.iter().map(|e| e.sequence).collect()
        };
        let first = sequences(&three)[0];
        assert_eq!(sequences(&three), [first, 5, 6, 7]);
        // One from the middle: the file is the one that never had it, byte for byte.
        let mut without = field(episode8);
        for sequence in [&b"5"[..], b"7"] {
            add_row(episode8, &mut without, "effects", sequence, AT, None).unwrap();
        }
        let mut bytes = three.clone();
        remove_effect(episode8, &mut bytes, 2).unwrap();
        assert_eq!(bytes, without, "episode8 {episode8}");
        // The first, which the file came with, and then the last: only their rows go.
        remove_effect(episode8, &mut bytes, 0).unwrap();
        assert_eq!(sequences(&bytes), [5, 7]);
        remove_effect(episode8, &mut bytes, 1).unwrap();
        assert_eq!(sequences(&bytes), [5]);
        assert_eq!(bytes.len(), three.len() - 3 * 40);
        // A row the list does not have changes nothing, and neither does the last one's taking out twice.
        let before = bytes.clone();
        assert!(remove_effect(episode8, &mut bytes, 1).is_err());
        assert_eq!(bytes, before);
        remove_effect(episode8, &mut bytes, 0).unwrap();
        assert!(sequences(&bytes).is_empty());
        assert!(remove_effect(episode8, &mut bytes, 0).is_err());
        // Every other list reads as it did.
        let (was, now) = (
            read_wld(&field(episode8), episode8).unwrap(),
            read_wld(&bytes, episode8).unwrap(),
        );
        assert_eq!(was.effect_file, now.effect_file);
        assert_eq!(was.npcs.len(), now.npcs.len());
        assert_eq!(was.portals.len(), now.portals.len());
        assert_eq!(was.sounds.len(), now.sounds.len());
    }
}

#[test]
fn a_sound_with_a_new_name_puts_in_the_name_and_the_row_and_nothing_else() {
    let before = field(false);
    let m = map(FIELD_FORM, &before).unwrap();
    let (names, sounds) = (m.name_list("sounds").unwrap(), m.list("sounds").unwrap());
    let mut bytes = before.clone();
    // Copies row 0's radius (3.0).
    assert_eq!(
        add_row(false, &mut bytes, "sounds", b"wind.wav", AT, Some(0)).unwrap(),
        (1, true)
    );
    let mut row = 1u32.to_le_bytes().to_vec();
    row.extend(floats(&[3.0, 1.0, 2.0, 3.0]));
    let rows_end = sounds.count_at + 4 + sounds.rows.len() * 20;
    let with_row = put_in(&before, sounds.count_at, rows_end, &row);
    let mut slot = [0u8; 256];
    slot[..8].copy_from_slice(b"wind.wav");
    let names_end = names.count_at + 4 + names.slots.len() * 256;
    assert_eq!(bytes, put_in(&with_row, names.count_at, names_end, &slot));
    let w = read_wld(&bytes, false).unwrap();
    assert_eq!(w.sound_assets.len(), 2);
    assert_eq!((w.sounds[1].asset, w.sounds[1].radius), (1, 3.0));
    // A name the list holds (any case) adds the row only.
    let mut again = before.clone();
    assert_eq!(
        add_row(false, &mut again, "sounds", b"BIRD.WAV", AT, None).unwrap(),
        (1, false)
    );
    assert_eq!(again.len(), before.len() + 20);
    assert_eq!(read_wld(&again, false).unwrap().sounds[1].radius, 10.0);
    let mut bad = before.clone();
    assert!(add_row(false, &mut bad, "sounds", b"", AT, None).is_err());
    assert!(add_row(false, &mut bad, "sounds", b"a\x01b", AT, None).is_err());
    assert!(add_row(false, &mut bad, "sounds", b"x.wav", AT, Some(9)).is_err());
    assert_eq!(bad, before);
}

#[test]
fn a_music_zone_is_centred_on_the_place_with_the_copied_size() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let m = map(Form::World { episode8 }, &before).unwrap();
        let music = m.list("music").unwrap();
        let mut bytes = before.clone();
        // Row 0 is a 10 x 10 box from y 0 to 10, angle 0.5, value 7.
        assert_eq!(
            add_row(episode8, &mut bytes, "music", b"FIELD.wav", AT, Some(0)).unwrap(),
            (1, false)
        );
        let mut row = floats(&[-2.0, 0.0, -3.0, 8.0, 10.0, 7.0, 0.5]);
        row.extend(0u32.to_le_bytes());
        row.extend(7i32.to_le_bytes());
        let end = music.count_at + 4 + music.rows.len() * 36;
        assert_eq!(bytes, put_in(&before, music.count_at, end, &row));
        let w = read_wld(&bytes, episode8).unwrap();
        assert_eq!(w.music_zones[1].asset, 0);
        // Without a row to copy: a 64 x 64 box around the place, a new name after the last.
        let mut fresh = before.clone();
        assert_eq!(
            add_row(episode8, &mut fresh, "music", b"town.mp3", AT, None).unwrap(),
            (1, true)
        );
        let z = read_wld(&fresh, episode8).unwrap().music_zones[1];
        assert_eq!(
            (z.minimum.x, z.maximum.z, z.minimum.y, z.maximum.y, z.asset),
            (-29.0, 34.0, -49.0, 201.0, 1)
        );
    }
}

const FIELD_FORM: Form = Form::World { episode8: false };
