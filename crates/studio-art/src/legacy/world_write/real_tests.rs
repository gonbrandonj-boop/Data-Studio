//! Real (`STUDIO_LEGACY_SAMPLES`): every `.wld` and `.zon` of four real clients (Episodes 4, 5, 6 and 8), read from its `data.saf` into
//! memory, edited in memory only. Each file the client reads:
//! - is walked, and the walk finds every row the reader reads;
//! - holds every value in the form an edit writes it (each value written again is the same bytes), and the first row
//!   of each list set value by value to itself changes no byte;
//! - a field's heights go out and come back in as `.raw` and as `.bmp` without changing a byte;
//! - a place moved changes only its own bytes; a file added to the first placement list with one place, then taken
//!   out, leaves the file as it was.
//!
//! Nothing is written beside a client. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::world::{kind_of, read_wld};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::{World, WorldKind};

/// Per client: files read and refused per kind, fields whose heights went out and in, places moved, files added and
/// taken out, values checked.
#[derive(Default, Debug)]
struct Outcome {
    counts: BTreeMap<&'static str, (usize, usize)>,
    heights: usize,
    moved: usize,
    added: usize,
    values: usize,
    refused: Vec<String>,
}

/// The rows the reader reads, list by list, as the walk names them (an object row whose model is outside its list is
/// read and passed over, so the objects are left out).
fn read_counts(w: &World) -> Vec<(&'static str, usize)> {
    let keys = [
        "place0", "place1", "place2", "place3", "place4", "place5", "place6",
    ];
    let mut out: Vec<(&str, usize)> = keys
        .iter()
        .zip(&w.placements)
        .map(|(k, l)| (*k, l.rows.len()))
        .collect();
    out.extend([
        ("mani", w.mani_rows.len()),
        ("effects", w.effects.len()),
        ("music", w.music_zones.len()),
        ("soundZones", w.sound_zones.len()),
        ("sounds", w.sounds.len()),
        ("portals", w.portals.len()),
        ("areas", w.named_boxes.len()),
        ("npcs", w.npcs.len()),
    ]);
    out
}

/// Every value of `m` is the bytes an edit writes for it. The first row of the first list that has one, set value by
/// value to itself, changes nothing; nor do the first value and every text (a named area's name) of each list's first
/// row, and the first name of every name list renamed to itself (m-7: each `set` walks the file, so not every value).
fn values(form: Form, bytes: &[u8], m: &Map) -> usize {
    let mut n = 0;
    for l in &m.lists {
        for (r, &at) in l.rows.iter().enumerate() {
            for c in l.columns {
                n += 1;
                if let Cell::Number(t) = cell(bytes, at, c) {
                    let stored = number(c.kind, &t).unwrap();
                    assert_eq!(
                        bytes[at + c.at..at + c.at + stored.len()],
                        stored,
                        "{} {r} {}",
                        l.key,
                        c.key
                    );
                }
            }
        }
    }
    let mut copy = bytes.to_vec();
    for (k, l) in m.lists.iter().filter(|l| !l.rows.is_empty()).enumerate() {
        let texts = |c: &&Column| matches!(c.kind, Kind::Text | Kind::Tail);
        let columns: Vec<&Column> = match k {
            0 => l.columns.iter().collect(),
            _ => (l.columns.iter().take(1))
                .chain(l.columns.iter().skip(1).filter(texts))
                .collect(),
        };
        for c in columns {
            let changed = match cell(bytes, l.rows[0], c) {
                Cell::Number(t) => set(form, &mut copy, l.key, 0, c.key, Value::Number(&t)),
                Cell::Text(t) => set(form, &mut copy, l.key, 0, c.key, Value::Text(&t)),
            };
            assert!(!changed.unwrap(), "{} {}", l.key, c.key);
        }
    }
    if let Form::World { episode8 } = form {
        for names in m.names.iter().filter(|n| !n.slots.is_empty()) {
            let name = slot_text(bytes, names.slots[0]).to_vec();
            assert!(
                !rename(episode8, &mut copy, names.key, 0, &name).unwrap(),
                "{}",
                names.key
            );
        }
    }
    assert_eq!(copy, bytes);
    n
}

fn world(o: &mut Outcome, path: &str, bytes: &[u8], episode8: bool) {
    let episode8 = match rule_for(bytes, Some(episode8)) {
        Ok(rule) => rule,
        Err(e) => {
            o.counts.entry("wld").or_default().1 += 1;
            o.refused.push(format!("{path}: {e}"));
            return;
        }
    };
    o.counts.entry("wld").or_default().0 += 1;
    let form = Form::World { episode8 };
    let m = map(form, bytes).unwrap();
    let walked: Vec<(&str, usize)> = (m.lists.iter())
        // The lists the reader has no count of: the dungeon's two, and the fog's colour and distances.
        .filter(|l| !["objects", "spawns", "fog", "fogColour"].contains(&l.key))
        .map(|l| (l.key, l.rows.len()))
        .collect();
    let read = read_counts(&read_wld(bytes, episode8).unwrap());
    assert_eq!(walked, read, "{path}");
    o.values += values(form, bytes, &m);
    if let Ok((side, h)) = heights(episode8, bytes) {
        let mut copy = bytes.to_vec();
        assert!(!set_heights(episode8, &mut copy, &from_raw(side, &raw_of(&h)).unwrap()).unwrap());
        assert!(
            !set_heights(
                episode8,
                &mut copy,
                &from_bmp(side, &h, &bmp_of(side, &h).unwrap()).unwrap()
            )
            .unwrap()
        );
        assert_eq!(copy, bytes, "{path}");
        o.heights += 1;
    }
    // The first place of the first placement list that has one, moved one unit east.
    if let Some(l) = m
        .lists
        .iter()
        .find(|l| l.key.starts_with("place") && !l.rows.is_empty())
    {
        let mut copy = bytes.to_vec();
        let Cell::Number(x) = cell(bytes, l.rows[0], &l.columns[1]) else {
            panic!()
        };
        let x: f32 = x.parse().unwrap();
        set(
            form,
            &mut copy,
            l.key,
            0,
            "x",
            Value::Number(&(x + 1.0).to_string()),
        )
        .unwrap();
        let at = l.rows[0] + 4;
        assert!(
            (0..bytes.len()).all(|i| copy[i] == bytes[i] || (at..at + 4).contains(&i)),
            "{path}"
        );
        o.moved += 1;
    }
    // A new file in the buildings with one place, then taken out: the file is as it was.
    let mut copy = bytes.to_vec();
    let (index, added) = add_place(
        episode8,
        &mut copy,
        "place0",
        b"studio-test.smod",
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0],
    )
    .unwrap();
    assert!(added, "{path}");
    delete_file(episode8, &mut copy, "place0", index).unwrap();
    assert_eq!(copy, bytes, "{path}");
    o.added += 1;
    portal_rows(path, bytes, episode8, &m);
}

/// A portal appended after the last, read by the client's reader, then taken out: the file is as it was. The
/// shipped last portal taken out: only its row goes and the count drops by one.
fn portal_rows(path: &str, bytes: &[u8], episode8: bool, m: &Map) {
    let v = |x| Vec3 { x, y: 0.0, z: x };
    let new = crate::world::scene::Portal {
        minimum: v(1.0),
        maximum: v(2.0),
        radius: 1.0,
        destination_map: 1,
        faction: 0,
        destination: v(3.0),
    };
    let mut copy = bytes.to_vec();
    let n = append_portal(episode8, &mut copy, &new, PortalOwn::default()).unwrap();
    assert_eq!(read_wld(&copy, episode8).unwrap().portals[n], new, "{path}");
    remove_last_portal(episode8, &mut copy).unwrap();
    assert_eq!(copy, bytes, "{path}");
    let l = m.list("portals").unwrap();
    if let Some(&at) = l.rows.last() {
        let row = remove_last_portal(episode8, &mut copy).unwrap();
        assert_eq!(row, bytes[at..at + 556], "{path}");
        let count = (l.rows.len() as u32 - 1).to_le_bytes();
        let c = l.count_at;
        assert_eq!(
            [&bytes[..c], &count, &bytes[c + 4..at], &bytes[at + 556..]].concat(),
            copy,
            "{path}"
        );
    }
}

fn zones(o: &mut Outcome, path: &str, bytes: &[u8]) {
    if map(Form::Zones, bytes).is_err() {
        o.counts.entry("zon").or_default().1 += 1;
        o.refused.push(path.to_owned());
        return;
    }
    o.counts.entry("zon").or_default().0 += 1;
    let m = map(Form::Zones, bytes).unwrap();
    assert_eq!(
        m.lists[0].rows.len(),
        super::super::zone::read(bytes).unwrap().0.zones.len()
    );
    let mut copy = bytes.to_vec();
    for (r, &at) in m.lists[0].rows.iter().enumerate() {
        for c in m.lists[0].columns {
            o.values += 1;
            let changed = match cell(bytes, at, c) {
                Cell::Number(t) => {
                    set(Form::Zones, &mut copy, "zones", r, c.key, Value::Number(&t))
                }
                Cell::Text(t) => set(Form::Zones, &mut copy, "zones", r, c.key, Value::Text(&t)),
            };
            assert!(!changed.unwrap(), "{path} {r} {}", c.key);
        }
    }
    assert_eq!(copy, bytes);
}

fn run(dir: &Path) -> Outcome {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let episode8 = index.version == 1;
    let mut o = Outcome::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let bytes = || saf.read(entry.offset, entry.size).unwrap();
        match kind_of(&path) {
            Some(WorldKind::World) => world(&mut o, &path, &bytes(), episode8),
            Some(WorldKind::TacticsZones) => zones(&mut o, &path, &bytes()),
            _ => {}
        }
    }
    o
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_world_and_zone_file_of_the_four_clients_writes_back_byte_for_byte() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let outcomes: Vec<Outcome> = std::thread::scope(|s| {
        let runs: Vec<_> = (CLIENTS.map(|name| samples.join(name)).into_iter())
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, o) in CLIENTS.iter().zip(&outcomes) {
        println!("{name}: {o:?}");
    }
    let got: Vec<Summary> = (outcomes.iter())
        .map(|o| {
            (
                o.counts.iter().map(|(k, (r, f))| (*k, *r, *f)).collect(),
                o.heights,
                o.moved,
                o.added,
            )
        })
        .collect();
    // EP8's maps 146 and 147 (each 88,452 bytes) hold, as their music list's one name, the single byte 0x01.
    // The client refuses a control byte in every name it reads;
    // nothing in its source reads that name otherwise, so the refusal stays.
    let words = "The client reads this file by Episode 8's rule, which refuses it: Control character in login reference: \
                 name 1 of the music list holds a control byte";
    for (n, o) in outcomes.iter().enumerate() {
        let refused: Vec<&str> = o
            .refused
            .iter()
            .map(|r| r.split(": ").next().unwrap_or(""))
            .collect();
        match n {
            3 => {
                assert_eq!(refused, [r"data\world\146.wld", r"data\world\147.wld"]);
                assert!(
                    o.refused.iter().all(|r| r.contains(words)),
                    "{:?}",
                    o.refused
                );
            }
            _ => assert!(refused.is_empty(), "{:?}", o.refused),
        }
    }
    let expected: Vec<_> = EXPECTED
        .iter()
        .map(|(c, h, m, a)| (c.to_vec(), *h, *m, *a))
        .collect();
    assert_eq!(got, expected);
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}

/// A kind of file: (kind, written back, refused by the client's reader).
type Kinds = (&'static str, usize, usize);
/// Per client: its kinds, fields whose heights went out and in, places moved, files added and taken out.
type Summary = (Vec<Kinds>, usize, usize, usize);

/// Per client: (kind, written back, refused by the client's reader), fields whose heights went out and in, places
/// moved (one per file that has a place), files added and taken out.
const EXPECTED: [(&[Kinds], usize, usize, usize); 4] = [
    (&[("wld", 80, 0), ("zon", 1, 0)], 29, 69, 80),
    (&[("wld", 91, 0), ("zon", 1, 0)], 33, 81, 91),
    (&[("wld", 103, 0), ("zon", 1, 0)], 34, 89, 103),
    (&[("wld", 145, 2), ("zon", 1, 0)], 48, 123, 145),
];
