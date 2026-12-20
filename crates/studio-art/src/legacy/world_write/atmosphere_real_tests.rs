//! Real (`STUDIO_LEGACY_SAMPLES`): every `.wld` and `.env` of four real clients (Episodes 4, 5, 6 and 8), read from its
//! `data.saf` into memory, edited in memory only:
//! - a `.wld`'s fog end moved one unit changes only its four bytes and moved back gives the file; each sky name renamed
//!   to itself changes nothing;
//! - a `.env` lists every record the reader reads, and every value of every record set to itself changes nothing; a
//!   light colour changed and changed back gives the file.
//!
//! It also counts where the client keeps the music and sounds a map names (`sound\back\` or `sound\`), the folders the
//! studio's "Hear the map" looks in. Nothing is written beside a client.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;
use std::path::Path;

use super::super::super::real_tests::{CLIENTS, listing, samples};
use super::super::super::world::{kind_of, read_wld};
use super::super::super::world_extras::env as read_env;
use super::super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::WorldKind;

#[derive(Default, Debug, PartialEq)]
struct Outcome {
    wld: usize,
    env: usize,
    env_records: usize,
    /// Map names found as `sound\back\<name>`, as `sound\<name>`, and in neither.
    music: [usize; 3],
    sounds: [usize; 3],
}

fn world(o: &mut Outcome, bytes: &[u8], episode8: bool, files: &HashSet<String>) {
    let Ok(episode8) = rule_for(bytes, Some(episode8)) else {
        return;
    };
    o.wld += 1;
    let form = Form::World { episode8 };
    let m = map(form, bytes).unwrap();
    let at = m.list("fog").unwrap().rows[0] + 4;
    let end = f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let mut copy = bytes.to_vec();
    if end.is_finite() {
        set(
            form,
            &mut copy,
            "fog",
            0,
            "end",
            Value::Number(&(end + 1.0).to_string()),
        )
        .unwrap();
        assert!((0..bytes.len()).all(|i| copy[i] == bytes[i] || (at..at + 4).contains(&i)));
        set(
            form,
            &mut copy,
            "fog",
            0,
            "end",
            Value::Number(&end.to_string()),
        )
        .unwrap();
    }
    if let Ok(sky) = m.name_list("sky") {
        for (k, &slot) in sky.slots.iter().enumerate() {
            let name = slot_text(bytes, slot).to_vec();
            assert!(!rename(episode8, &mut copy, "sky", k, &name).unwrap());
        }
    }
    assert_eq!(copy, bytes);
    let w = read_wld(bytes, episode8).unwrap();
    let found = |names: &[Vec<u8>], into: &mut [usize; 3]| {
        for name in names.iter().filter(|n| !n.is_empty()) {
            let name = String::from_utf8_lossy(name).to_lowercase();
            let k = [
                format!("data\\sound\\back\\{name}"),
                format!("data\\sound\\{name}"),
            ]
            .iter()
            .position(|p| files.contains(p))
            .unwrap_or(2);
            into[k] += 1;
        }
    };
    found(&w.music_assets, &mut o.music);
    found(&w.sound_assets, &mut o.sounds);
}

fn timeline(o: &mut Outcome, bytes: &[u8]) {
    let Ok(read) = read_env(bytes) else { return };
    o.env += 1;
    o.env_records += read.records.len();
    let m = map(Form::Env, bytes).unwrap();
    assert!(m.lists.iter().all(|l| l.rows.len() == read.records.len()));
    let mut copy = bytes.to_vec();
    for l in &m.lists {
        for (r, &at) in l.rows.iter().enumerate() {
            for c in l.columns {
                let Cell::Number(t) = cell(bytes, at, c) else {
                    panic!()
                };
                assert!(!set(Form::Env, &mut copy, l.key, r, c.key, Value::Number(&t)).unwrap());
            }
        }
    }
    let red = read.records[0].colors[0];
    set(
        Form::Env,
        &mut copy,
        "hours",
        0,
        "lightR",
        Value::Number(&(255 - red).to_string()),
    )
    .unwrap();
    set(
        Form::Env,
        &mut copy,
        "hours",
        0,
        "lightR",
        Value::Number(&red.to_string()),
    )
    .unwrap();
    assert_eq!(copy, bytes);
}

fn run(dir: &Path) -> Outcome {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let episode8 = index.version == 1;
    let files: HashSet<String> = (index.files().iter())
        .map(|(p, _)| decode_ansi(p).to_lowercase())
        .collect();
    let mut o = Outcome::default();
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let bytes = || saf.read(entry.offset, entry.size).unwrap();
        match kind_of(&path) {
            Some(WorldKind::World) => world(&mut o, &bytes(), episode8, &files),
            Some(WorldKind::EnvironmentPhases) => timeline(&mut o, &bytes()),
            _ => {}
        }
    }
    o
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_maps_fog_sky_and_timeline_of_the_four_clients_writes_back_byte_for_byte() {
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
    assert!(outcomes.iter().all(|o| o.wld > 0));
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
