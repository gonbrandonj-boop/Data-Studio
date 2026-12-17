//! A clip written from the one its reader gives, on the client test's own clip.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::ani::{read, tests::clip};
use super::*;
use crate::model::anim::RotationKey;

#[test]
fn a_clip_of_either_form_is_written_as_it_was() {
    let plain = clip();
    let v2 = [b"ANI_V2", &plain[..]].concat();
    for bytes in [plain, v2] {
        assert_eq!(write(&read(&bytes).unwrap()).unwrap(), bytes);
    }
}

/// A change to the clip, and words of the refusal it meets.
type Case<'a> = (&'a dyn Fn(&mut Animation), &'a str);

#[test]
fn what_the_file_cannot_hold_or_the_client_refuses_is_an_error() {
    let base = read(&clip()).unwrap();
    let key = |frame| RotationKey {
        frame,
        rotation: [0.0, 0.0, 0.0, 1.0],
    };
    let refused = |change: &dyn Fn(&mut Animation)| {
        let mut a = base.clone();
        change(&mut a);
        write(&a).unwrap_err().to_string()
    };
    let cases: [Case; 9] = [
        (&|a| a.key_offset = 3, "1 or 2, not 3"),
        (&|a| a.tracks.swap(0, 1), "numbers its bones by their place"),
        (&|a| a.tracks[0].parent = Some(1), "not an earlier bone"),
        (&|a| a.tracks.clear(), "skeleton size"),
        (
            &|a| a.tracks = vec![a.tracks[0].clone(); 70_000],
            "at most 256",
        ),
        (
            &|a| a.tracks = vec![a.tracks[0].clone(); 257],
            "at most 256",
        ),
        (&|a| a.last_frame = 1_000_001, "frame range"),
        (
            &|a| a.tracks[0].rotations = vec![key(4), key(4)],
            "must increase",
        ),
        // "ANI_" and then "V2": with no signature of its own, the file would be read as ANI_V2.
        (
            &|a| {
                a.first_frame = i32::from_le_bytes(*b"ANI_");
                a.last_frame = u32::from_le_bytes(*b"V2\x01\0");
            },
            "nothing was made",
        ),
    ];
    for (change, words) in cases {
        let why = refused(change);
        assert!(why.contains(words), "{why}");
    }
}

#[test]
fn a_file_read_as_another_clip_is_refused() {
    let bytes = clip();
    let base = read(&bytes).unwrap();
    assert_eq!(checked(bytes.clone(), &base).unwrap(), bytes);
    let changes: [fn(&mut Animation); 7] = [
        |a| drop(a.tracks.pop()),
        |a| a.last_frame += 1,
        |a| {
            a.tracks[0].rotations.push(RotationKey {
                frame: 0,
                rotation: [0.0, 0.0, 0.0, 1.0],
            });
        },
        |a| a.tracks[0].translations[1].frame -= 1,
        |a| a.tracks[0].translations[1].value[2] += 0.001,
        |a| a.tracks[1].bind[13] += 0.001,
        |a| a.tracks[1].bind[0] = f32::NAN,
    ];
    for change in changes {
        let mut other = base.clone();
        change(&mut other);
        let why = checked(bytes.clone(), &other).unwrap_err().to_string();
        assert!(why.contains("as it is"), "{why}");
    }
    let mut turned = base;
    turned.tracks[0].rotations.push(RotationKey {
        frame: 0,
        rotation: [0.6, 0.0, 0.0, 0.8],
    });
    let bytes = write(&turned).unwrap();
    turned.tracks[0].rotations[0].rotation[0] += 0.001;
    assert!(checked(bytes, &turned).is_err());
}
