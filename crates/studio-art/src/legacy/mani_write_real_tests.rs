//! Real (`STUDIO_LEGACY_SAMPLES`): every `.mani` of four real clients (Episodes 4, 5, 6 and 8), read from its
//! client's `data.saf` into memory. Each one the client reads is made again from its motion and must be the file's
//! first 108 bytes; a copy with nothing changed is the file; a copy with every field changed reads as changed and
//! keeps every byte no field holds. Nothing is written to disk. Ignored unless asked for
//! (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::real_tests::{CLIENTS, listing, samples};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};

#[derive(Debug, Default)]
struct Seen {
    motions: usize,
    /// Files the reader refuses: shorter than the record.
    refused: usize,
    /// Files with bytes after the record.
    longer: usize,
    /// Motions whose four unread bytes are not all 0.
    unread_set: usize,
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_motion_of_the_four_clients_is_written_as_it_was_and_changed_in_its_fields_alone() {
    let Some(samples) = samples() else {
        eprintln!("STUDIO_LEGACY_SAMPLES is not set: skipped");
        return;
    };
    let before = listing(&samples);
    let mut seen = Seen::default();
    for name in CLIENTS {
        let dir = samples.join(name);
        let index = Sah::read(&dir.join("data.sah")).unwrap();
        let saf = Saf::open(&dir.join("data.saf")).unwrap();
        for (path, entry) in index.files() {
            let path = decode_ansi(&path).to_ascii_lowercase();
            if !path.ends_with(".mani") {
                continue;
            }
            let bytes = saf.read(entry.offset, entry.size).unwrap();
            let Ok(motion) = read(&bytes) else {
                seen.refused += 1;
                assert!(with(&bytes, &[]).is_err(), "{name}:{path}");
                continue;
            };
            seen.motions += 1;
            seen.longer += usize::from(bytes.len() != RECORD_BYTES);
            seen.unread_set += usize::from(bytes[28..32] != [0; 4]);
            assert_eq!(
                write(&motion).unwrap(),
                bytes[..RECORD_BYTES],
                "{name}:{path}"
            );
            assert_eq!(with(&bytes, &[]).unwrap(), bytes, "{name}:{path}");
            // Every field set to a value of its own: the copy reads as that motion, with the file's unread bytes.
            let wanted = ManiMotion {
                interval: 41,
                swing: 2,
                swing_axis: Vec3 {
                    x: 0.5,
                    y: 1.5,
                    z: 2.5,
                },
                swing_limit: 3.5,
                swing_step: 4.5,
                unused_11c: motion.unused_11c,
                swing_pause: 5,
                orbit: 6,
                orbit_axis: Vec3 {
                    x: 6.5,
                    y: 7.5,
                    z: 8.5,
                },
                orbit_step: 9.5,
                orbit_radius: 10.5,
                spin: 11,
                spin_axis: Vec3 {
                    x: 11.5,
                    y: 12.5,
                    z: 13.5,
                },
                spin_step: 14.5,
                move_enabled: 15,
                move_pause: 16,
                move_direction: Vec3 {
                    x: 16.5,
                    y: 17.5,
                    z: 18.5,
                },
                move_speed: 19.5,
                move_acceleration: 20.5,
                move_distance: 21.5,
            };
            let changes = [
                Change::Interval(wanted.interval),
                Change::Swing(wanted.swing),
                Change::SwingAxis(wanted.swing_axis),
                Change::SwingLimit(wanted.swing_limit),
                Change::SwingStep(wanted.swing_step),
                Change::SwingPause(wanted.swing_pause),
                Change::Orbit(wanted.orbit),
                Change::OrbitAxis(wanted.orbit_axis),
                Change::OrbitStep(wanted.orbit_step),
                Change::OrbitRadius(wanted.orbit_radius),
                Change::Spin(wanted.spin),
                Change::SpinAxis(wanted.spin_axis),
                Change::SpinStep(wanted.spin_step),
                Change::MoveEnabled(wanted.move_enabled),
                Change::MovePause(wanted.move_pause),
                Change::MoveDirection(wanted.move_direction),
                Change::MoveSpeed(wanted.move_speed),
                Change::MoveAcceleration(wanted.move_acceleration),
                Change::MoveDistance(wanted.move_distance),
            ];
            let copy = with(&bytes, &changes).unwrap();
            assert_eq!(
                record(&read(&copy).unwrap()),
                record(&wanted),
                "{name}:{path}"
            );
            assert_eq!(copy[28..32], bytes[28..32], "{name}:{path}");
            assert_eq!(copy[RECORD_BYTES..], bytes[RECORD_BYTES..], "{name}:{path}");
            // One field alone: the interval's four bytes and no other.
            let one = with(&bytes, &[Change::Interval(motion.interval.wrapping_add(1))]).unwrap();
            assert_eq!(one[4..], bytes[4..], "{name}:{path}");
            assert_ne!(one[..4], bytes[..4], "{name}:{path}");
        }
    }
    eprintln!("{seen:?}");
    assert_eq!(listing(&samples), before, "a client's folder changed");
    assert!(seen.motions > 0, "{seen:?}");
}
