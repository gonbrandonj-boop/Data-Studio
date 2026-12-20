//! Made-up `.wld` NPC edits, by Episodes 4 to 6's rule and Episode 8's: every other NPC keeps its bytes, the
//! header counts right, the client still reads the file, and what is refused changes nothing.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::tests::field;
use super::super::{Form, map};
use super::*;
use crate::legacy::world::read_wld;

const EPISODES: [bool; 2] = [false, true];

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// NPC `k`'s whole row with `points` patrol points: type 10 + k, id 20 + k, its own position and angle, and points
/// whose every value differs.
fn npc(k: usize, points: usize) -> Vec<u8> {
    let (k32, kf) = (k as u32, k as f32);
    let mut row = Vec::new();
    row.extend((10 + k32).to_le_bytes());
    row.extend((20 + k32).to_le_bytes());
    for v in [kf * 10.0 + 1.0, 0.5, kf * 10.0 + 2.0, (kf + 1.0) / 4.0] {
        row.extend(v.to_le_bytes());
    }
    row.extend((points as u32).to_le_bytes());
    for j in 0..points * 3 {
        row.extend((1000.0 * kf + j as f32).to_le_bytes());
    }
    row
}

/// The NPC list of `bytes`: its header's offset, and the byte after its last point.
fn npc_list(episode8: bool, bytes: &[u8]) -> (usize, usize) {
    let m = map(Form::World { episode8 }, bytes).unwrap();
    let l = m.list("npcs").unwrap();
    let end = (l.rows.last())
        .map(|&at| at + 28 + 12 * word(bytes, at + 24) as usize)
        .unwrap_or(l.count_at + 4);
    (l.count_at, end)
}

/// `field(episode8)` with these NPC rows in place of its own; the client reads it.
fn with_rows(episode8: bool, rows: &[Vec<u8>]) -> Vec<u8> {
    let mut b = field(episode8);
    let (count_at, end) = npc_list(episode8, &b);
    let header: usize = rows.iter().map(|r| 1 + word(r, 24) as usize).sum();
    let mut list = (header as u32).to_le_bytes().to_vec();
    rows.iter().for_each(|r| list.extend(r));
    b.splice(count_at..end, list);
    assert_eq!(read_wld(&b, episode8).unwrap().npcs.len(), rows.len());
    b
}

/// `field(episode8)` with one NPC per entry of `points`, holding that many patrol points.
fn with_npcs(episode8: bool, points: &[usize]) -> Vec<u8> {
    let rows: Vec<Vec<u8>> = points.iter().enumerate().map(|(k, &p)| npc(k, p)).collect();
    with_rows(episode8, &rows)
}

/// A new NPC's row as `append_npc` must write it: count 0, no points.
fn new_row(kind: u32, id: u32, at: [f32; 3], angle: f32) -> Vec<u8> {
    let mut row = Vec::new();
    row.extend(kind.to_le_bytes());
    row.extend(id.to_le_bytes());
    for v in at.into_iter().chain([angle]) {
        row.extend(v.to_le_bytes());
    }
    row.extend(0u32.to_le_bytes());
    row
}

#[test]
fn an_appended_npc_keeps_every_other_byte_and_holds_its_angle() {
    let angle = f32::from_bits(0x3fa0_0001);
    for e8 in EPISODES {
        for shape in [&[][..], &[0], &[1], &[3], &[0, 1, 3]] {
            let before = with_npcs(e8, shape);
            let (count_at, end) = npc_list(e8, &before);
            let header = word(&before, count_at);
            let mut bytes = before.clone();
            let at = append_npc(e8, &mut bytes, 7, 8, [1.0, 2.0, 3.0], angle).unwrap();
            assert_eq!(at, shape.len());
            let mut want = before.clone();
            want.splice(end..end, new_row(7, 8, [1.0, 2.0, 3.0], angle));
            want[count_at..count_at + 4].copy_from_slice(&(header + 1).to_le_bytes());
            assert_eq!(bytes, want, "{e8} {shape:?}");
            assert_eq!(bytes[end + 20..end + 24], angle.to_bits().to_le_bytes());
            let (old, new) = (
                read_wld(&before, e8).unwrap().npcs,
                read_wld(&bytes, e8).unwrap().npcs,
            );
            assert_eq!(new[..shape.len()], old[..]);
            let last = &new[shape.len()];
            assert_eq!((last.kind, last.id), (7, 8));
            let p = last.position;
            assert_eq!([p.x, p.y, p.z], [1.0, 2.0, 3.0]);
        }
    }
}

#[test]
fn a_non_finite_angle_is_refused_with_nothing_written() {
    for e8 in EPISODES {
        let before = with_npcs(e8, &[0, 1, 3]);
        for angle in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut bytes = before.clone();
            let e = append_npc(e8, &mut bytes, 7, 8, [1.0, 2.0, 3.0], angle).unwrap_err();
            assert!(e.to_string().contains("angle"), "{e}");
            assert_eq!(bytes, before);
        }
    }
}

#[test]
fn a_whole_row_comes_back_byte_for_byte() {
    for e8 in EPISODES {
        // Taken back and brought back: the file is as it was, patrol points and all.
        let before = with_npcs(e8, &[0, 1, 3]);
        let mut bytes = before.clone();
        let row = remove_last_npc(e8, &mut bytes).unwrap();
        assert_eq!(row, npc(2, 3));
        assert_eq!(append_npc_row(e8, &mut bytes, &row).unwrap(), 2);
        assert_eq!(bytes, before);
        // A 3-point row onto another map: it lands after the last, the header up by 4.
        let other = with_npcs(e8, &[1]);
        let mut bytes = other.clone();
        assert_eq!(append_npc_row(e8, &mut bytes, &npc(5, 3)).unwrap(), 1);
        assert_eq!(bytes, with_rows(e8, &[npc(0, 1), npc(5, 3)]));
        assert_eq!(read_wld(&bytes, e8).unwrap().npcs.len(), 2);
    }
}

#[test]
fn a_short_or_long_row_is_refused_with_nothing_written() {
    let row = npc(5, 3);
    let mut lying = npc(5, 0);
    lying[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    let too_many = {
        let mut r = npc(5, 0);
        r[24..28].copy_from_slice(&100_000u32.to_le_bytes());
        r.resize(28 + 12 * 100_000, 0);
        r
    };
    let mut long = row.clone();
    long.push(0);
    let mut point_more = row.clone();
    point_more.extend([0; 12]);
    let bad: [&[u8]; 7] = [
        &row[..row.len() - 1],
        &long,
        &point_more,
        &row[..27],
        &[],
        &lying,
        &too_many,
    ];
    for e8 in EPISODES {
        let before = with_npcs(e8, &[0, 1]);
        for r in bad {
            let mut bytes = before.clone();
            assert!(append_npc_row(e8, &mut bytes, r).is_err(), "{}", r.len());
            assert_eq!(bytes, before);
        }
    }
}

#[test]
fn the_last_npc_goes_with_its_points_and_the_header_drops_by_them() {
    for e8 in EPISODES {
        let before = with_npcs(e8, &[0, 1, 3]);
        let (count_at, _) = npc_list(e8, &before);
        assert_eq!(word(&before, count_at), 7);
        let mut bytes = before.clone();
        assert_eq!(remove_last_npc(e8, &mut bytes).unwrap(), npc(2, 3));
        // An NPC with 3 points lowers the header by 4.
        assert_eq!(word(&bytes, count_at), 3);
        assert_eq!(bytes, with_npcs(e8, &[0, 1]));
        assert_eq!(remove_last_npc(e8, &mut bytes).unwrap(), npc(1, 1));
        assert_eq!(bytes, with_npcs(e8, &[0]));
    }
}

#[test]
fn removing_the_only_npc_leaves_a_header_of_0() {
    for e8 in EPISODES {
        for (points, middle) in [(0, false), (3, false), (0, true), (3, true)] {
            let mut bytes = with_npcs(e8, &[points]);
            let row = match middle {
                true => remove_npc_at(e8, &mut bytes, 0),
                false => remove_last_npc(e8, &mut bytes),
            };
            assert_eq!(row.unwrap(), npc(0, points));
            let (count_at, end) = npc_list(e8, &bytes);
            assert_eq!((word(&bytes, count_at), end), (0, count_at + 4));
            assert!(read_wld(&bytes, e8).unwrap().npcs.is_empty());
            // Nothing left to take out: refused, nothing changed.
            let empty = bytes.clone();
            assert!(remove_last_npc(e8, &mut bytes).is_err());
            assert!(remove_npc_at(e8, &mut bytes, 0).is_err());
            assert_eq!(bytes, empty);
        }
    }
}

#[test]
fn a_middle_remove_shifts_only_the_later_npcs() {
    let rows = [npc(0, 0), npc(1, 1), npc(2, 3), npc(3, 0)];
    for e8 in EPISODES {
        let before = with_rows(e8, &rows);
        for k in 0..rows.len() {
            let mut bytes = before.clone();
            assert_eq!(remove_npc_at(e8, &mut bytes, k).unwrap(), rows[k]);
            let mut rest = rows.to_vec();
            rest.remove(k);
            assert_eq!(bytes, with_rows(e8, &rest), "{e8} {k}");
            let mut old = read_wld(&before, e8).unwrap().npcs;
            old.remove(k);
            assert_eq!(read_wld(&bytes, e8).unwrap().npcs, old);
        }
        // The last by the middle remove is remove-last.
        let (mut a, mut b) = (before.clone(), before.clone());
        remove_npc_at(e8, &mut a, 3).unwrap();
        remove_last_npc(e8, &mut b).unwrap();
        assert_eq!(a, b);
        // No row k = 4: refused in k's count (from 0), nothing changed.
        let mut bytes = before.clone();
        let e = remove_npc_at(e8, &mut bytes, 4).unwrap_err();
        assert!(e.to_string().contains("no row k = 4"), "{e}");
        assert_eq!(bytes, before);
    }
}

#[test]
fn an_append_past_the_readers_100000_is_refused_before_writing() {
    for e8 in EPISODES {
        // One NPC with 99,998 points: a header of 99,999. One more NPC reaches the limit, which the reader takes.
        let mut bytes = with_npcs(e8, &[99_998]);
        let (count_at, _) = npc_list(e8, &bytes);
        append_npc(e8, &mut bytes, 1, 2, [0.0; 3], 0.0).unwrap();
        assert_eq!(word(&bytes, count_at) as usize, MAX_NPC_HEADER);
        let full = bytes.clone();
        let e = append_npc(e8, &mut bytes, 1, 2, [0.0; 3], 0.0).unwrap_err();
        assert!(e.to_string().contains("100000"), "{e}");
        assert!(append_npc_row(e8, &mut bytes, &npc(4, 0)).is_err());
        assert_eq!(bytes, full);
        // 99,999 with a row of 1 point would make 100,001.
        let mut bytes = with_npcs(e8, &[99_998]);
        let before = bytes.clone();
        assert!(append_npc_row(e8, &mut bytes, &npc(4, 1)).is_err());
        assert_eq!(bytes, before);
    }
}
