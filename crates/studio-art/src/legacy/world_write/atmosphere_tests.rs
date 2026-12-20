//! Synthetic atmosphere edits: a `.wld`'s fog and sky names and a `.env`'s records change only their own bytes, the
//! client still reads the file, and a value it refuses is refused with nothing changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::tests::field;
use super::super::*;
use crate::legacy::world::read_wld;
use crate::legacy::world_extras::env as read_env;

const FIELD: Form = Form::World { episode8: false };

fn diff(a: &[u8], b: &[u8]) -> Vec<usize> {
    assert_eq!(a.len(), b.len());
    (0..a.len()).filter(|&i| a[i] != b[i]).collect()
}

fn n(text: &str) -> Value<'_> {
    Value::Number(text)
}

#[test]
fn a_fields_fog_and_sky_lie_after_its_npcs() {
    let bytes = field(false);
    let m = map(FIELD, &bytes).unwrap();
    let fog = m.list("fog").unwrap();
    assert_eq!(fog.rows, [bytes.len() - 8]);
    let sky = m.name_list("sky").unwrap();
    let first = bytes.len() - 44 - 3 * 256;
    assert_eq!(sky.slots, [first, first + 256, first + 512]);
    assert_eq!(slot_text(&bytes, sky.slots[1]), b"cloud");
}

#[test]
fn fog_set_changes_only_its_four_bytes_and_back_gives_the_file() {
    let before = field(false);
    let mut bytes = before.clone();
    assert!(set(FIELD, &mut bytes, "fog", 0, "end", n("350.5")).unwrap());
    let changed = diff(&before, &bytes);
    let at = before.len() - 4;
    assert!(
        changed.iter().all(|i| (at..at + 4).contains(i)),
        "{changed:?}"
    );
    assert_eq!(read_wld(&bytes, false).unwrap().fog_end, 350.5);
    assert!(set(FIELD, &mut bytes, "fog", 0, "end", n("200")).unwrap());
    assert_eq!(bytes, before);
    assert!(!set(FIELD, &mut bytes, "fog", 0, "start", n("10")).unwrap());
    assert!(set(FIELD, &mut bytes, "fog", 0, "start", n("not a number")).is_err());
    assert_eq!(bytes, before);
}

#[test]
fn the_fog_colour_is_the_third_colour_and_a_set_changes_only_its_channel() {
    let before = field(false);
    let m = map(FIELD, &before).unwrap();
    // The three colours are the 36 bytes before the fog distances: the third starts 24 in.
    assert_eq!(m.list("fogColour").unwrap().rows, [before.len() - 8 - 12]);
    let mut bytes = before.clone();
    assert!(set(FIELD, &mut bytes, "fogColour", 0, "green", n("128")).unwrap());
    let at = before.len() - 8 - 12 + 4;
    let changed = diff(&before, &bytes);
    assert!(
        !changed.is_empty() && changed.iter().all(|i| (at..at + 4).contains(i)),
        "{changed:?}"
    );
    let w = read_wld(&bytes, false).unwrap();
    let was = read_wld(&before, false).unwrap();
    assert_eq!(w.colors[2].y, 128.0);
    assert_eq!((w.colors[0], w.colors[1]), (was.colors[0], was.colors[1]));
    assert!(set(FIELD, &mut bytes, "fogColour", 0, "red", n("x")).is_err());
}

#[test]
fn a_sky_name_is_renamed_in_its_slot() {
    let before = field(true);
    let mut bytes = before.clone();
    assert!(rename(true, &mut bytes, "sky", 2, b"stars").unwrap());
    let w = read_wld(&bytes, true).unwrap();
    assert_eq!(w.sky_clouds[2], b"stars");
    let slot = map(Form::World { episode8: true }, &before)
        .unwrap()
        .name_list("sky")
        .unwrap()
        .slots[2];
    assert!(
        diff(&before, &bytes)
            .iter()
            .all(|i| (slot..slot + 256).contains(i))
    );
    // Empty is the client's "no sky"; a control byte it refuses.
    assert!(rename(true, &mut bytes, "sky", 2, b"").unwrap());
    assert_eq!(bytes, before);
    assert!(rename(true, &mut bytes, "sky", 0, b"a\x02").is_err());
    assert!(rename(true, &mut bytes, "sky", 3, b"x").is_err());
    assert_eq!(bytes, before);
}

/// A `.env` record: its window, nine colour channels, four sky names, six lighting values, weather and blend time.
fn record(out: &mut Vec<u8>, start: i32, end: i32, skies: [&[u8]; 4], weather: u8) {
    for v in [start, end, 10, 20, 30, 40, 50, 60, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    for s in skies {
        out.extend((s.len() as u32).to_le_bytes());
        out.extend(s);
    }
    for v in [0.0f32, 0.0, 0.0, 50.0, 25.0, 0.0] {
        out.extend(v.to_le_bytes());
    }
    out.push(weather);
    out.extend(3000i32.to_le_bytes());
}

fn timeline() -> Vec<u8> {
    let mut out = b"V2".to_vec();
    out.extend(2u32.to_le_bytes());
    record(&mut out, 600, 1759, [b"day", b"low", b"", b"up"], 0);
    record(&mut out, 1800, 559, [b"night", b"", b"", b"stars"], 1);
    out
}

#[test]
fn a_timeline_lists_each_record_twice_around_its_sky_names() {
    let bytes = timeline();
    let m = map(Form::Env, &bytes).unwrap();
    assert_eq!(m.list("hours").unwrap().rows, [6, 6 + 44 + 16 + 8 + 29]);
    let light = &m.list("light").unwrap().rows;
    assert_eq!(light[0], 6 + 44 + 16 + 8);
    for l in &m.lists {
        for (r, &at) in l.rows.iter().enumerate() {
            for c in l.columns {
                let Cell::Number(t) = cell(&bytes, at, c) else {
                    panic!()
                };
                let mut copy = bytes.clone();
                assert!(
                    !set(Form::Env, &mut copy, l.key, r, c.key, n(&t)).unwrap(),
                    "{} {}",
                    l.key,
                    c.key
                );
            }
        }
    }
}

#[test]
fn a_timeline_value_set_is_read_back_and_a_refused_one_changes_nothing() {
    let before = timeline();
    let mut bytes = before.clone();
    assert!(set(Form::Env, &mut bytes, "hours", 1, "fogG", n("200")).unwrap());
    assert!(set(Form::Env, &mut bytes, "light", 1, "character", n("75.5")).unwrap());
    assert!(set(Form::Env, &mut bytes, "hours", 0, "end", n("1700")).unwrap());
    let read = read_env(&bytes).unwrap();
    assert_eq!(read.records[1].colors[4], 200);
    assert_eq!(read.records[1].lighting[4], 75.5);
    assert_eq!(read.records[0].end_minute, 17 * 60);
    assert_eq!(read.records[1].sky_names[3], b"stars");
    let kept = bytes.clone();
    for (list, column, value) in [
        ("hours", "start", "2460"),
        ("hours", "lightR", "256"),
        ("light", "world", "100.5"),
        ("light", "blend", "-1"),
    ] {
        assert!(
            set(Form::Env, &mut bytes, list, 0, column, n(value)).is_err(),
            "{column} {value}"
        );
    }
    assert_eq!(bytes, kept);
}
