//! Made-up maps: a portal appended after the last row and the last one taken out, on Episodes 4 to 6's rule and
//! Episode 8's; every other byte stays, and what the row cannot hold is
//! refused in words with nothing written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::tests::field;
use super::super::{Cell, Form, Kind, cell, map};
use super::*;
use crate::legacy::world::read_wld;
use crate::world::codec::Vec3;

const WIDTH: usize = 556;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3 { x, y, z }
}

/// A portal to the I32 map 303, which the world holds as 47 with the faction 1.
fn portal() -> Portal {
    Portal {
        minimum: v(10.0, -2.0, 30.0),
        maximum: v(14.5, 6.0, 33.25),
        radius: 2.5,
        destination_map: 47,
        faction: 1,
        destination: v(-100.0, 5.5, 250.0),
    }
}

fn own() -> PortalOwn {
    PortalOwn {
        faction: 1001,
        min_level: 30,
        max_level: 60,
    }
}

/// Where the portals' count lies and each row's offset.
fn portals(episode8: bool, bytes: &[u8]) -> (usize, Vec<usize>) {
    let m = map(Form::World { episode8 }, bytes).unwrap();
    let l = m.list("portals").unwrap();
    (l.count_at, l.rows.clone())
}

fn shown(episode8: bool, bytes: &[u8], row: usize, key: &str) -> String {
    let m = map(Form::World { episode8 }, bytes).unwrap();
    let l = m.list("portals").unwrap();
    let c = l.columns.iter().find(|c| c.key == key).unwrap();
    match cell(bytes, l.rows[row], c) {
        Cell::Number(t) => t,
        Cell::Text(_) => panic!("{key} is a text"),
    }
}

#[test]
fn an_appended_portal_is_a_new_last_row_with_its_values_and_every_other_byte_stays() {
    for episode8 in [false, true] {
        let before = field(episode8);
        let (count_at, rows) = portals(episode8, &before);
        assert_eq!(rows.len(), 1);
        let at = rows[0] + WIDTH;
        let mut after = before.clone();
        assert_eq!(
            append_portal(episode8, &mut after, &portal(), own()).unwrap(),
            1
        );
        // Every byte before the new row but the count, and every byte after it, as it was.
        assert_eq!(after.len(), before.len() + WIDTH);
        assert!((0..at).all(|i| after[i] == before[i] || (count_at..count_at + 4).contains(&i)));
        assert_eq!(after[count_at..count_at + 4], 2u32.to_le_bytes());
        assert_eq!(after[at + WIDTH..], before[at..]);
        assert_eq!(portals(episode8, &after).1, [rows[0], at]);
        // The new row's columns as given.
        let want = [
            ("map", "303"),
            ("faction", "1001"),
            ("minLevel", "30"),
            ("maxLevel", "60"),
        ];
        let boxed = [
            ("minX", "10"),
            ("minY", "-2"),
            ("minZ", "30"),
            ("maxX", "14.5"),
            ("maxY", "6"),
            ("maxZ", "33.25"),
            ("radius", "2.5"),
            ("toX", "-100"),
            ("toY", "5.5"),
            ("toZ", "250"),
        ];
        for (key, value) in want.iter().chain(&boxed) {
            assert_eq!(shown(episode8, &after, 1, key), *value, "{episode8} {key}");
        }
        // The measured fill: zeros in every range the world does not model.
        let row = &after[at..at + WIDTH];
        assert!(row[28..532].iter().all(|&b| b == 0), "{episode8}");
        assert_eq!(row[543], 0);
        // The client's reader reads it.
        let w = read_wld(&after, episode8).unwrap();
        assert_eq!(w.portals.len(), 2);
        let p = w.portals[1];
        let given = portal();
        assert_eq!(
            (p.minimum, p.maximum, p.radius, p.destination),
            (
                given.minimum,
                given.maximum,
                given.radius,
                given.destination
            )
        );
        assert_eq!(p.destination_map, 47);
        assert_eq!(p.faction, 1);
        assert_eq!(read_wld(&after, episode8).unwrap().portals[0], {
            read_wld(&before, episode8).unwrap().portals[0]
        });
        // A second one goes after it: the first two rows' bytes stay.
        let mut again = after.clone();
        assert_eq!(
            append_portal(episode8, &mut again, &portal(), own()).unwrap(),
            2
        );
        assert_eq!(again[..count_at], after[..count_at]);
        assert_eq!(
            again[count_at + 4..at + WIDTH],
            after[count_at + 4..at + WIDTH]
        );
        assert_eq!(again[at + 2 * WIDTH..], after[at + WIDTH..]);
    }
}

#[test]
fn only_the_last_portal_is_taken_out_and_the_rest_stays_byte_for_byte() {
    for episode8 in [false, true] {
        let start = field(episode8);
        let mut one = start.clone();
        append_portal(episode8, &mut one, &portal(), own()).unwrap();
        let mut two = one.clone();
        append_portal(episode8, &mut two, &portal(), own()).unwrap();
        // There is no middle remove: the writer takes no row, only the last goes.
        let mut bytes = two.clone();
        let (_, rows) = portals(episode8, &two);
        let last = two[rows[2]..rows[2] + WIDTH].to_vec();
        assert_eq!(remove_last_portal(episode8, &mut bytes).unwrap(), last);
        assert_eq!(bytes, one);
        remove_last_portal(episode8, &mut bytes).unwrap();
        assert_eq!(bytes, start);
        // The made-up map's own portal goes the same way.
        let shipped = start[rows[0]..rows[0] + WIDTH].to_vec();
        assert_eq!(remove_last_portal(episode8, &mut bytes).unwrap(), shipped);
        assert_eq!(bytes.len(), start.len() - WIDTH);
        let (count_at, none) = portals(episode8, &bytes);
        assert!(none.is_empty());
        assert_eq!(bytes[..count_at], start[..count_at]);
        assert_eq!(bytes[count_at..count_at + 4], 0u32.to_le_bytes());
        assert_eq!(bytes[count_at + 4..rows[0]], start[count_at + 4..rows[0]]);
        assert_eq!(bytes[rows[0]..], start[rows[0] + WIDTH..]);
        assert!(read_wld(&bytes, episode8).unwrap().portals.is_empty());
        // None left: refused in words, nothing changed.
        let empty = bytes.clone();
        let words = remove_last_portal(episode8, &mut bytes)
            .unwrap_err()
            .to_string();
        assert!(words.contains("no portal"), "{words}");
        assert_eq!(bytes, empty);
    }
}

fn refused(episode8: bool, p: &Portal, o: PortalOwn) -> String {
    let mut bytes = field(episode8);
    let words = append_portal(episode8, &mut bytes, p, o)
        .unwrap_err()
        .to_string();
    assert_eq!(bytes, field(episode8), "nothing written: {words}");
    words
}

#[test]
fn an_append_the_client_row_cannot_hold_is_refused_in_words_and_writes_nothing() {
    let of = |faction| PortalOwn { faction, ..own() };
    for episode8 in [false, true] {
        // A faction outside its I32, or the lowest level above the highest.
        for f in [i64::from(i32::MAX) + 1, i64::from(i32::MIN) - 1] {
            assert!(refused(episode8, &portal(), of(f)).contains("faction"));
        }
        let levels = PortalOwn {
            min_level: 61,
            ..own()
        };
        assert!(refused(episode8, &portal(), levels).contains("lowest level"));
        // The ends of the I32 and equal levels are written.
        let equal = PortalOwn {
            min_level: 60,
            ..own()
        };
        for o in [of(i32::MIN.into()), of(i32::MAX.into()), equal] {
            append_portal(episode8, &mut field(episode8), &portal(), o).unwrap();
        }
        // A value that is not a number.
        let mut p = portal();
        p.maximum.y = f32::NAN;
        assert!(refused(episode8, &p, own()).contains("not a number"));
        let mut p = portal();
        p.radius = f32::INFINITY;
        assert!(refused(episode8, &p, own()).contains("not a number"));
    }
}

/// B2: a new portal without values of its own lets every level of both sides through, as the shipped ones do.
#[test]
fn a_new_portals_default_levels_let_everyone_through() {
    let mut bytes = field(false);
    let n = append_portal(false, &mut bytes, &portal(), PortalOwn::default()).unwrap();
    for (key, value) in [("faction", "0"), ("minLevel", "0"), ("maxLevel", "999")] {
        assert_eq!(shown(false, &bytes, n, key), value, "{key}");
    }
}

#[test]
fn an_append_needing_a_range_that_varies_is_refused_in_words_and_writes_nothing() {
    // Every range a new portal needs is measured: none varies.
    assert!(FILL.iter().all(|(_, f)| *f == Fill::Zeros));
    // Were one to vary, the append would wait for its measurement.
    let table = [(28..532, Fill::Zeros), (532..540, Fill::Varies)];
    let mut bytes = field(false);
    let words = append_with(false, &mut bytes, &portal(), own(), &table)
        .unwrap_err()
        .to_string();
    assert!(
        words.contains("532") && words.contains("measure"),
        "{words}"
    );
    assert_eq!(bytes, field(false));
}

#[test]
fn every_byte_of_a_new_row_is_a_column_or_in_be2as_fill() {
    for episode8 in [false, true] {
        let bytes = field(episode8);
        let m = map(Form::World { episode8 }, &bytes).unwrap();
        let mut ruled = [false; WIDTH];
        for c in m.list("portals").unwrap().columns {
            let width = match c.kind {
                Kind::U8 => 1,
                Kind::U16 => 2,
                _ => 4,
            };
            ruled[c.at..c.at + width].iter_mut().for_each(|b| *b = true);
        }
        for (range, _) in FILL {
            ruled[range.clone()].iter_mut().for_each(|b| *b = true);
        }
        let open: Vec<usize> = (0..WIDTH).filter(|&i| !ruled[i]).collect();
        assert!(open.is_empty(), "{episode8}: {open:?}");
    }
}

#[test]
fn a_portal_to_map_47_reads_back_as_map_47() {
    // The world's target is `faction << 8 | destination_map`: bytes 541-542
    // hold its `faction` and the row's own faction lies at 532, so nothing typed there can turn map 47 into another map.
    for episode8 in [false, true] {
        let mut bytes = field(episode8);
        let p = Portal {
            faction: 0,
            ..portal()
        };
        let n = append_portal(episode8, &mut bytes, &p, own()).unwrap();
        let read = read_wld(&bytes, episode8).unwrap().portals[n];
        assert_eq!(
            u32::from(read.faction) << 8 | u32::from(read.destination_map),
            47
        );
        assert_eq!(shown(episode8, &bytes, n, "map"), "47");
        let at = portals(episode8, &bytes).1[n];
        assert_eq!(bytes[at + 541..at + 544], [0, 0, 0]);
    }
}
