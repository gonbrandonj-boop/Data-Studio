//! Real (`STUDIO_LEGACY_SAMPLES`): every field of four real clients, read from its `data.saf` into memory and edited in
//! memory only. Its whole ground set to itself changes no byte; one height raised changes only its two bytes; places
//! lifted by no change move none; places added many at once, then their file taken out, leave the file as it was.
//! Nothing is written beside a client. Ignored unless asked for (`--ignored`); unset, it fails.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::super::real_tests::{CLIENTS, listing, samples};
use super::super::super::world::kind_of;
use super::super::{Form, delete_file, rule_for};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::WorldKind;

/// Per client: fields edited, and the highest slot any sample names with the most slots any field has.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    fields: usize,
    highest_slot: u8,
    most_slots: usize,
    untextured: usize,
}

fn field(seen: &mut Seen, path: &str, bytes: &[u8], episode8: bool) {
    let Ok(episode8) = rule_for(bytes, Some(episode8)) else {
        return;
    };
    let Ok(g) = ground(episode8, bytes) else {
        return;
    };
    seen.fields += 1;
    seen.highest_slot = seen
        .highest_slot
        .max(g.slots.iter().copied().max().unwrap_or(0));
    seen.most_slots = seen.most_slots.max(g.textured.len());
    seen.untextured += usize::from(
        g.slots
            .iter()
            .any(|&s| !g.textured.get(usize::from(s)).copied().unwrap_or(false)),
    );
    let all = Area::of(g.side, 0, 0, g.side, g.side * g.side).unwrap();
    let mut copy = bytes.to_vec();
    assert!(
        !set_heights_in(episode8, &mut copy, all, &g.heights).unwrap(),
        "{path}"
    );
    let textured = g
        .slots
        .iter()
        .all(|&s| g.textured.get(usize::from(s)).copied().unwrap_or(false));
    if textured {
        assert!(
            !set_slots_in(episode8, &mut copy, all, &g.slots).unwrap(),
            "{path}"
        );
    }
    assert!(!set_slots_in(episode8, &mut copy, all, &vec![KEEP; g.slots.len()]).unwrap());
    assert_eq!(
        lift_places(episode8, &mut copy, all, &g.heights, &g.heights).unwrap(),
        0
    );
    assert_eq!(copy, bytes, "{path}");
    let middle = g.side / 2;
    let one = Area::of(g.side, middle, middle, 1, 1).unwrap();
    let k = middle * g.side + middle;
    set_heights_in(episode8, &mut copy, one, &[g.heights[k].wrapping_add(1)]).unwrap();
    let changed = (0..bytes.len()).filter(|&i| copy[i] != bytes[i]).count();
    assert!((1..=2).contains(&changed), "{path}");
    let mut copy = bytes.to_vec();
    let p = |x: f32| [x, 0.0, x, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    add_places(
        episode8,
        &mut copy,
        "place2",
        b"studio-test.smod",
        &[p(1.0), p(2.0)],
    )
    .unwrap();
    let names = map(Form::World { episode8 }, &copy)
        .unwrap()
        .name_list("place2")
        .unwrap()
        .slots
        .len();
    delete_file(episode8, &mut copy, "place2", names - 1).unwrap();
    assert_eq!(copy, bytes, "{path}");
}

fn run(dir: &Path) -> Seen {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let mut seen = Seen::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        if kind_of(&path) == Some(WorldKind::World) {
            field(
                &mut seen,
                &path,
                &saf.read(entry.offset, entry.size).unwrap(),
                index.version == 1,
            );
        }
    }
    seen
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_field_of_the_four_clients_takes_its_ground_back_byte_for_byte() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let seen: Vec<Seen> = std::thread::scope(|s| {
        let runs: Vec<_> = (CLIENTS.map(|name| samples.join(name)).into_iter())
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (name, s) in CLIENTS.iter().zip(&seen) {
        println!("{name}: {s:?}");
    }
    // The fields per client match the heights the writer test takes out and in.
    assert_eq!(
        seen.iter().map(|s| s.fields).collect::<Vec<_>>(),
        [29, 33, 34, 48]
    );
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
