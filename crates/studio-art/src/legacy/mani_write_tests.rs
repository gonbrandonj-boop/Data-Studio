//! A motion written: made from the one its reader gives, and a read file's copy with named fields changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;

/// A motion file whose every byte differs from its neighbours, with `after` following the record.
fn file(after: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = (0..RECORD_BYTES).map(|i| i as u8 + 1).collect();
    out.extend_from_slice(after);
    out
}

/// Where two files of one length differ.
fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

fn bits(v: Vec3) -> [u32; 3] {
    [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]
}

/// A change, where its bytes lie, how many they are, and whether a motion read has the change's value in the field
/// of the reader's own name.
type Case = (Change, usize, usize, fn(&ManiMotion) -> bool);

fn cases() -> Vec<Case> {
    vec![
        (Change::Interval(-33), 0, 4, |m| m.interval == -33),
        (Change::Swing(7), 4, 4, |m| m.swing == 7),
        (Change::SwingAxis(v(1.5, -2.5, 3.25)), 8, 12, |m| {
            bits(m.swing_axis) == bits(v(1.5, -2.5, 3.25))
        }),
        (Change::SwingLimit(0.75), 20, 4, |m| m.swing_limit == 0.75),
        (Change::SwingStep(-0.125), 24, 4, |m| m.swing_step == -0.125),
        (Change::SwingPause(900), 32, 4, |m| m.swing_pause == 900),
        (Change::Orbit(1), 36, 4, |m| m.orbit == 1),
        (Change::OrbitAxis(v(0.0, 1.0, 0.0)), 40, 12, |m| {
            bits(m.orbit_axis) == bits(v(0.0, 1.0, 0.0))
        }),
        (Change::OrbitStep(0.5), 52, 4, |m| m.orbit_step == 0.5),
        (Change::OrbitRadius(12.0), 56, 4, |m| m.orbit_radius == 12.0),
        (Change::Spin(-1), 60, 4, |m| m.spin == -1),
        (Change::SpinAxis(v(-0.0, 0.5, 9.0)), 64, 12, |m| {
            bits(m.spin_axis) == bits(v(-0.0, 0.5, 9.0))
        }),
        (Change::SpinStep(2.0), 76, 4, |m| m.spin_step == 2.0),
        (Change::MoveEnabled(0xfffe), 80, 2, |m| {
            m.move_enabled == 0xfffe
        }),
        (Change::MovePause(1234), 82, 2, |m| m.move_pause == 1234),
        (Change::MoveDirection(v(3.0, 4.0, -5.0)), 84, 12, |m| {
            bits(m.move_direction) == bits(v(3.0, 4.0, -5.0))
        }),
        (Change::MoveSpeed(0.25), 96, 4, |m| m.move_speed == 0.25),
        (Change::MoveAcceleration(1.0625), 100, 4, |m| {
            m.move_acceleration == 1.0625
        }),
        (Change::MoveDistance(640.0), 104, 4, |m| {
            m.move_distance == 640.0
        }),
    ]
}

#[test]
fn a_read_file_written_with_nothing_changed_is_the_same_bytes() {
    for after in [b"".as_slice(), b"what the client does not read"] {
        let bytes = file(after);
        assert_eq!(with(&bytes, &[]).unwrap(), bytes);
        // Made from the motion read, it is the record alone: the client reads no more.
        let motion = read(&bytes).unwrap();
        assert_eq!(write(&motion).unwrap(), bytes[..RECORD_BYTES]);
        assert_eq!(record(&motion), bytes[..RECORD_BYTES]);
    }
}

#[test]
fn the_record_is_the_readers_fields_in_its_order() {
    // The reader's own names, each at the offset FORMAT_SPEC.md gives the record.
    let m = read(&file(b"")).unwrap();
    let word = |at: usize| -> [u8; 4] { std::array::from_fn(|i| (at + i) as u8 + 1) };
    assert_eq!(m.interval, i32::from_le_bytes(word(0)));
    assert_eq!(m.swing_axis.z, f32::from_le_bytes(word(16)));
    assert_eq!(m.unused_11c.to_bits(), u32::from_le_bytes(word(28)));
    assert_eq!(m.orbit, i32::from_le_bytes(word(36)));
    assert_eq!(m.spin, i32::from_le_bytes(word(60)));
    assert_eq!(m.move_enabled, u16::from_le_bytes([81, 82]));
    assert_eq!(m.move_pause, u16::from_le_bytes([83, 84]));
    assert_eq!(m.move_distance, f32::from_le_bytes(word(104)));
}

#[test]
fn each_field_changed_reads_back_and_no_other_byte_differs() {
    let before = file(b"left over");
    let all = cases();
    // The 19 fields and the four bytes nothing reads fill the record, and no two share a byte.
    let mut covered = [false; RECORD_BYTES];
    for &(change, at, length, reads) in &all {
        assert!(!covered[at..at + length].contains(&true), "{change:?}");
        covered[at..at + length].fill(true);
        let after = with(&before, &[change]).unwrap();
        assert!(reads(&read(&after).unwrap()), "{change:?}");
        assert!(!reads(&read(&before).unwrap()), "{change:?}");
        let changed = diff(&before, &after);
        assert!(!changed.is_empty(), "{change:?}");
        assert!(
            changed.iter().all(|i| (at..at + length).contains(i)),
            "{change:?}: {changed:?}"
        );
        // The same change again changes nothing more.
        assert_eq!(with(&after, &[change]).unwrap(), after, "{change:?}");
    }
    let unread: Vec<usize> = (0..RECORD_BYTES).filter(|&i| !covered[i]).collect();
    assert_eq!(unread, [28, 29, 30, 31]);
    // What it was made from is as it was.
    assert_eq!(before, file(b"left over"));
}

#[test]
fn every_field_changed_at_once_keeps_the_unread_bytes_and_what_follows_the_record() {
    let before = file(b"left over");
    let all = cases();
    let changes: Vec<Change> = all.iter().map(|c| c.0).collect();
    let after = with(&before, &changes).unwrap();
    let motion = read(&after).unwrap();
    for (change, _, _, reads) in &all {
        assert!(reads(&motion), "{change:?}");
    }
    assert_eq!(after[28..32], before[28..32]);
    assert_eq!(after[RECORD_BYTES..], before[RECORD_BYTES..]);
    assert_eq!(
        motion.unused_11c.to_bits(),
        read(&before).unwrap().unused_11c.to_bits()
    );
    // The motion read, made into a file, is the copy's record.
    assert_eq!(write(&motion).unwrap(), after[..RECORD_BYTES]);
}

#[test]
fn a_file_made_from_a_motion_reads_as_that_motion() {
    let motion = ManiMotion {
        interval: 33,
        swing: 1,
        swing_axis: v(0.0, 0.0, 1.0),
        swing_limit: 0.5,
        swing_step: 0.01,
        unused_11c: 7.5,
        swing_pause: 250,
        orbit: 0,
        orbit_axis: v(0.0, 1.0, 0.0),
        orbit_step: 0.0,
        orbit_radius: 0.0,
        spin: 1,
        spin_axis: v(1.0, 0.0, 0.0),
        spin_step: 0.02,
        move_enabled: 1,
        move_pause: 500,
        move_direction: v(0.0, 1.0, 0.0),
        move_speed: 0.1,
        move_acceleration: 1.0,
        move_distance: 30.0,
    };
    let made = write(&motion).unwrap();
    assert_eq!(made.len(), RECORD_BYTES);
    assert_eq!(read(&made).unwrap(), motion);
    assert_eq!(made[28..32], 7.5f32.to_le_bytes());
}

#[test]
fn a_files_own_numbers_that_are_none_are_kept_to_the_bit() {
    // A swing limit and a move speed that are not numbers, each with its own bits.
    let mut before = file(b"");
    before[20..24].copy_from_slice(&0x7fc0_1234u32.to_le_bytes());
    before[96..100].copy_from_slice(&0xffa0_0001u32.to_le_bytes());
    let motion = read(&before).unwrap();
    assert!(motion.swing_limit.is_nan() && motion.move_speed.is_nan());
    assert_eq!(write(&motion).unwrap(), before);
    let after = with(&before, &[Change::Interval(40)]).unwrap();
    assert_eq!(diff(&before, &after), [0, 1, 2, 3]);
    assert_eq!(after[..4], 40i32.to_le_bytes());
    // Written back as read, each is the file's; with other bits, it is a new one and refused.
    let back = [
        Change::SwingLimit(motion.swing_limit),
        Change::MoveSpeed(motion.move_speed),
    ];
    assert_eq!(with(&before, &back).unwrap(), before);
    let other = Change::SwingLimit(f32::from_bits(0x7fc0_1235));
    assert!(with(&before, &[other]).is_err());
}

#[test]
fn a_refused_change_makes_nothing() {
    let before = file(b"left over");
    let refused = |bytes: &[u8], changes: &[Change]| with(bytes, changes).unwrap_err().to_string();
    // No number, or an infinity, alone or after a change that would have been made.
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for change in [
            Change::SwingLimit(bad),
            Change::SpinStep(bad),
            Change::MoveDistance(bad),
            Change::SwingAxis(v(0.0, bad, 0.0)),
            Change::MoveDirection(v(0.0, 0.0, bad)),
        ] {
            let why = refused(&before, &[Change::Interval(1), change]);
            assert!(why.contains("finite"), "{why}");
        }
    }
    // One field twice, with the same value or another.
    let why = refused(&before, &[Change::Spin(1), Change::Spin(1)]);
    assert!(why.contains("twice"), "{why}");
    let twice = [
        Change::MovePause(1),
        Change::Interval(3),
        Change::MovePause(2),
    ];
    assert!(refused(&before, &twice).contains("twice"));
    // A file the reader refuses: one byte short of the record, and none at all.
    let short = &before[..RECORD_BYTES - 1];
    assert!(refused(short, &[]).contains("Truncated animated model at 104"));
    assert!(with(b"", &[Change::Interval(1)]).is_err());
    assert_eq!(before, file(b"left over"));
}
