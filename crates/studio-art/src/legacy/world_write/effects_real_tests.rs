//! Real (`STUDIO_LEGACY_SAMPLES`): the effect rows of every `.wld` of four real clients (Episodes 4, 5, 6 and 8), read
//! from each `data.saf` into memory and edited in memory only. On every map that places effects the first, the middle
//! and the last row are each taken out: what is left is the file without that row's 40 bytes and with a count one
//! lower, and the client's reader reads it with every other effect in its order. The counts are printed: how many maps
//! place effects, how many rows, which effect file each names and whether the client holds it, and how many rows name
//! a sequence their file does not have (the game takes the file's last one for those, Episode 6 `Game.exe` 0x459350).
//!
//! Nothing is written beside a client. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use super::super::effect::eft;
use super::super::real_tests::{CLIENTS, listing, samples};
use super::super::world::{kind_of, read_wld};
use super::added::remove_effect;
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::scene::WorldKind;

/// One effect row: a placement and its sequence.
const ROW: usize = 40;

/// Per client: maps read, maps that place effects, their rows, rows taken out, maps naming an effect file the client
/// does not hold, and rows whose sequence their file does not have.
#[derive(Default, Debug)]
struct Outcome {
    maps: usize,
    with_effects: usize,
    rows: usize,
    taken: usize,
    files: BTreeMap<String, usize>,
    file_missing: usize,
    past_last: usize,
    negative: usize,
}

/// Row `row` of `bytes` taken out: the bytes are the file's without the row and with the count lowered, and the reader
/// reads every other effect as it was.
fn take(path: &str, bytes: &[u8], episode8: bool, row: usize) {
    let m = map(Form::World { episode8 }, bytes).unwrap();
    let effects = m.list("effects").unwrap();
    let (at, n) = (effects.rows[row], effects.rows.len());
    let mut want = bytes.to_vec();
    want.drain(at..at + ROW);
    let count = u32::try_from(n - 1).unwrap().to_le_bytes();
    want[effects.count_at..effects.count_at + 4].copy_from_slice(&count);
    let mut got = bytes.to_vec();
    remove_effect(episode8, &mut got, row).unwrap();
    assert_eq!(got, want, "{path} row {row}");
    let (was, now) = (
        read_wld(bytes, episode8).unwrap(),
        read_wld(&got, episode8).unwrap(),
    );
    let mut left = was.effects.clone();
    left.remove(row);
    assert_eq!(now.effects, left, "{path} row {row}");
    assert_eq!(now.npcs.len(), was.npcs.len(), "{path}");
    assert_eq!(now.portals.len(), was.portals.len(), "{path}");
}

fn run(dir: &Path) -> Outcome {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let rule = index.version == 1;
    let files: Vec<(String, _)> = (index.files().into_iter())
        .map(|(path, entry)| (decode_ansi(&path), entry))
        .collect();
    let find =
        |wanted: &str| (files.iter()).find(|(path, _)| path.to_ascii_lowercase().ends_with(wanted));
    let mut o = Outcome::default();
    for (path, entry) in &files {
        if kind_of(path) != Some(WorldKind::World) {
            continue;
        }
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        let Ok(episode8) = rule_for(&bytes, Some(rule)) else {
            continue;
        };
        let world = read_wld(&bytes, episode8).unwrap();
        o.maps += 1;
        if world.effects.is_empty() {
            continue;
        }
        o.with_effects += 1;
        o.rows += world.effects.len();
        let name = decode_ansi(&world.effect_file).to_ascii_lowercase();
        *o.files.entry(name.clone()).or_default() += 1;
        let held = find(&format!("effect\\{name}"))
            .and_then(|(_, e)| eft(&saf.read(e.offset, e.size).unwrap()).ok());
        match &held {
            Some(file) => {
                let has = i32::try_from(file.sequences.len()).unwrap();
                o.past_last += (world.effects.iter()).filter(|e| e.sequence >= has).count();
            }
            None => o.file_missing += 1,
        }
        o.negative += world.effects.iter().filter(|e| e.sequence < 0).count();
        let n = world.effects.len();
        let mut rows = vec![0, n / 2, n - 1];
        rows.dedup();
        for row in rows {
            take(path, &bytes, episode8, row);
            o.taken += 1;
        }
    }
    o
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn an_effect_row_of_every_real_map_is_taken_out_and_nothing_else_changes() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let outcomes: Vec<Outcome> = std::thread::scope(|s| {
        let runs: Vec<_> = (CLIENTS.map(|name| samples.join(name)).into_iter())
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, o) in CLIENTS.iter().zip(&outcomes) {
        println!(
            "{name}: {} maps, {} place effects ({} rows, {} taken out), {} effect files named, {} maps name one the \
             client does not hold, {} rows name a sequence past their file's last, {} a negative one",
            o.maps,
            o.with_effects,
            o.rows,
            o.taken,
            o.files.len(),
            o.file_missing,
            o.past_last,
            o.negative
        );
        assert!(o.with_effects > 0 && o.taken >= o.with_effects, "{name}");
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
