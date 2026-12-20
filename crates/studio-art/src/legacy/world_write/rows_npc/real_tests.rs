//! Real (`STUDIO_LEGACY_SAMPLES`): every `.wld` of four real clients that its client reads, from its
//! `data.saf` into memory, edited in memory only. On each map with NPCs:
//! - the last NPC taken out and brought back as whole bytes leaves the file as it was, patrol points and all;
//! - a new NPC appended, then taken out, leaves the file as it was;
//! - the middle NPC taken out leaves every other NPC as the reader reads it, the later ones one index up.
//!
//! Nothing is written beside a client. Ignored unless asked for (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use super::super::rule_for;
use super::*;
use crate::file_name::decode_ansi;
use crate::legacy::real_tests::{CLIENTS, listing, samples};
use crate::legacy::world::{kind_of, read_wld};
use crate::sah::{Saf, Sah};
use crate::world::scene::WorldKind;

/// Per client: maps edited, and NPC rows with patrol points among their last rows.
fn run(dir: &Path) -> (usize, usize) {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let episode8 = index.version == 1;
    let (mut maps, mut patrolled) = (0, 0);
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        if kind_of(&path) != Some(WorldKind::World) {
            continue;
        }
        let bytes = saf.read(entry.offset, entry.size).unwrap();
        // EP8's 146 and 147 are refused by their client: nothing to edit.
        let Ok(e8) = rule_for(&bytes, Some(episode8)) else {
            continue;
        };
        let npcs = read_wld(&bytes, e8).unwrap().npcs;
        if npcs.is_empty() {
            continue;
        }
        maps += 1;
        let mut copy = bytes.clone();
        let last = remove_last_npc(e8, &mut copy).unwrap();
        patrolled += usize::from(last.len() > 28);
        append_npc_row(e8, &mut copy, &last).unwrap();
        assert_eq!(copy, bytes, "{path}");
        append_npc(e8, &mut copy, 1, 2, [3.0, 4.0, 5.0], 0.5).unwrap();
        remove_last_npc(e8, &mut copy).unwrap();
        assert_eq!(copy, bytes, "{path}");
        let k = npcs.len() / 2;
        remove_npc_at(e8, &mut copy, k).unwrap();
        let mut want = npcs;
        want.remove(k);
        assert_eq!(read_wld(&copy, e8).unwrap().npcs, want, "{path}");
    }
    (maps, patrolled)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_clients_npcs_go_and_come_back_byte_for_byte() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let outcomes: Vec<(usize, usize)> = std::thread::scope(|s| {
        let runs: Vec<_> = (CLIENTS.map(|name| samples.join(name)).into_iter())
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    for (name, o) in CLIENTS.iter().zip(&outcomes) {
        println!("{name}: maps edited, last rows with patrol points: {o:?}");
        assert!(o.0 > 0, "{name}");
    }
    assert!(outcomes.iter().any(|o| o.1 > 0));
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}
