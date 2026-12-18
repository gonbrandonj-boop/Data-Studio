//! Sound zones and named boxes added after the last are exactly the old file with the new row (and names) put in, and
//! taken out again give back the old file; what the format cannot hold is refused with nothing changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::added_boxes::{add_named_box, add_sound_zone, remove_box};
use super::tests::field;
use super::*;
use crate::legacy::world::read_wld;

const LOW: [f32; 3] = [1.0, -50.0, 2.0];
const HIGH: [f32; 3] = [9.0, 200.0, 8.0];

fn floats(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// `before` with `with` put in at `at`, and the u32 count at `count` raised by `by`.
fn put_in(before: &[u8], count: usize, by: u32, at: usize, with: &[u8]) -> Vec<u8> {
    let mut out = before.to_vec();
    out.splice(at..at, with.iter().copied());
    let n = u32::from_le_bytes(out[count..count + 4].try_into().unwrap());
    out[count..count + 4].copy_from_slice(&(n + by).to_le_bytes());
    out
}

#[test]
fn a_sound_zone_goes_after_the_last_with_its_new_names_after_the_last() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let m = map(Form::World { episode8 }, &before).unwrap();
        let (names, sounds) = (m.name_list("sounds").unwrap(), m.list("sounds").unwrap());
        let mut bytes = before.clone();
        // bird.wav is name 0; wind.wav is new, and named twice (any case) it is one name.
        let got = add_sound_zone(
            episode8,
            &mut bytes,
            LOW,
            HIGH,
            &[b"BIRD.wav", b"wind.wav", b"WIND.WAV"],
        );
        assert_eq!(got.unwrap(), (1, 1));
        let mut row = floats(&[1.0, -50.0, 2.0, 9.0, 200.0, 8.0]);
        row.extend(3u32.to_le_bytes());
        for i in [0i32, 1, 1] {
            row.extend(i.to_le_bytes());
        }
        let zones = m.list("soundZones").unwrap();
        let with_row = put_in(&before, zones.count_at, 1, sounds.count_at, &row);
        let mut slot = [0u8; 256];
        slot[..8].copy_from_slice(b"wind.wav");
        let names_end = names.count_at + 4 + names.slots.len() * 256;
        assert_eq!(
            bytes,
            put_in(&with_row, names.count_at, 1, names_end, &slot)
        );
        let (was, now) = (
            read_wld(&before, episode8).unwrap(),
            read_wld(&bytes, episode8).unwrap(),
        );
        assert_eq!(now.sound_zones[1].sounds, [0, 1, 1]);
        assert_eq!(now.sound_zones[0], was.sound_zones[0]);
        assert_eq!(
            (now.sounds, now.named_boxes, now.portals),
            (was.sounds, was.named_boxes, was.portals)
        );
        // Taken out, the row goes and its new name stays in its slot.
        remove_box(episode8, &mut bytes, "soundZones", 1).unwrap();
        assert_eq!(bytes, put_in(&before, names.count_at, 1, names_end, &slot));
        // A zone of names the list holds, added and taken out, gives back the same bytes.
        let mut again = before.clone();
        add_sound_zone(episode8, &mut again, LOW, HIGH, &[b"bird.wav"]).unwrap();
        remove_box(episode8, &mut again, "soundZones", 1).unwrap();
        assert_eq!(again, before);
    }
}

#[test]
fn a_sound_zone_is_taken_out_from_anywhere_and_the_later_ones_move_up() {
    let before = field(false);
    let mut bytes = before.clone();
    add_sound_zone(false, &mut bytes, LOW, HIGH, &[b"bird.wav"]).unwrap();
    let added = read_wld(&bytes, false).unwrap().sound_zones[1].clone();
    remove_box(false, &mut bytes, "soundZones", 0).unwrap();
    let now = read_wld(&bytes, false).unwrap();
    assert_eq!(now.sound_zones, [added]);
    assert_eq!(now.sounds, read_wld(&before, false).unwrap().sounds);
}

/// A zone's sounds and corners.
type Case<'a> = (&'a [&'a [u8]], [f32; 3], [f32; 3]);

#[test]
fn a_sound_zone_the_format_cannot_hold_changes_nothing() {
    let before = field(false);
    let mut bytes = before.clone();
    let nan = [f32::NAN, 0.0, 0.0];
    let cases: [Case<'_>; 6] = [
        (&[], LOW, HIGH),
        (
            &[b"a.wav", b"b.wav", b"c.wav", b"d.wav", b"e.wav"],
            LOW,
            HIGH,
        ),
        (&[b"a\x01.wav"], LOW, HIGH),
        (&[b""], LOW, HIGH),
        (&[b"a.wav"], nan, HIGH),
        (&[b"a.wav"], HIGH, LOW),
    ];
    for (sounds, low, high) in cases {
        assert!(add_sound_zone(false, &mut bytes, low, high, sounds).is_err());
    }
    assert!(add_sound_zone(false, &mut bytes, LOW, HIGH, &[&[b'a'; 256]]).is_err());
    assert!(remove_box(false, &mut bytes, "soundZones", 1).is_err());
    assert!(remove_box(false, &mut bytes, "portals", 0).is_err());
    assert_eq!(bytes, before);
}

#[test]
fn a_named_box_goes_after_the_last_and_any_one_is_taken_out() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let m = map(Form::World { episode8 }, &before).unwrap();
        let areas = m.list("areas").unwrap();
        let mut bytes = before.clone();
        assert_eq!(
            add_named_box(episode8, &mut bytes, LOW, HIGH, b"Harbour", 2).unwrap(),
            1
        );
        let mut row = floats(&[1.0, -50.0, 2.0, 9.0, 200.0, 8.0, 0.0]);
        let mut name = [0u8; 256];
        name[..7].copy_from_slice(b"Harbour");
        row.extend(name);
        row.extend([0u8; 256]);
        row.extend(2u32.to_le_bytes());
        row.extend([0u8; 4]);
        let end = areas.count_at + 4 + areas.rows.len() * 548;
        assert_eq!(bytes, put_in(&before, areas.count_at, 1, end, &row));
        let (was, now) = (
            read_wld(&before, episode8).unwrap(),
            read_wld(&bytes, episode8).unwrap(),
        );
        assert_eq!(
            (now.named_boxes[1].name.as_slice(), now.named_boxes[1].kind),
            (&b"Harbour"[..], 2)
        );
        assert_eq!(now.named_boxes[0], was.named_boxes[0]);
        assert_eq!(
            (now.npcs, now.portals, now.sound_zones),
            (was.npcs, was.portals, was.sound_zones)
        );
        let mut first_out = bytes.clone();
        remove_box(episode8, &mut bytes, "areas", 1).unwrap();
        assert_eq!(bytes, before);
        // Any row goes: row 0 out moves the new box up into its row.
        remove_box(episode8, &mut first_out, "areas", 0).unwrap();
        let left = read_wld(&first_out, episode8).unwrap().named_boxes;
        assert_eq!(left.len(), 1);
        assert_eq!(
            (left[0].name.as_slice(), left[0].kind),
            (&b"Harbour"[..], 2)
        );
        assert!(remove_box(episode8, &mut first_out, "areas", 1).is_err());
    }
}

#[test]
fn a_named_box_the_format_cannot_hold_changes_nothing() {
    let before = field(false);
    let mut bytes = before.clone();
    for name in [&b""[..], b"tab\there", b"nul\0", &[b'x'; 256]] {
        assert!(add_named_box(false, &mut bytes, LOW, HIGH, name, 0).is_err());
    }
    assert!(add_named_box(false, &mut bytes, HIGH, LOW, b"Town", 0).is_err());
    assert!(
        add_named_box(
            false,
            &mut bytes,
            [0.0, f32::INFINITY, 0.0],
            HIGH,
            b"Town",
            0
        )
        .is_err()
    );
    // 255 bytes is the most a name holds.
    assert!(add_named_box(false, &mut bytes, LOW, HIGH, &[b'x'; 255], 0).is_ok());
    remove_box(false, &mut bytes, "areas", 1).unwrap();
    assert_eq!(bytes, before);
}
