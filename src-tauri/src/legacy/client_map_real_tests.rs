//! Real (`STUDIO_LEGACY_SAMPLES`): the server maps the Episode 6 and Episode 8 clients hold, each given a new spawn
//! and each offered to the save damaged. What is measured on them is printed: how many areas, NPCs and portals they
//! hold, and how many of the monsters and NPCs they name the client's own tables know.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;

use studio_formats::tables::Session;
use studio_formats::world::svmap;
use tauri::async_runtime::block_on;

use super::real_tests::{listing, samples};
use super::route::tests::state;
use crate::commands::legacy_map_draw::creature_looks;
use crate::commands::legacy_open::open;
use crate::commands::tables::{close_table, open_table, with_doc, with_edit};
use crate::error::CommandResult;
use crate::server_maps::{bytes_of, candidate, written};
use crate::state::AppState;
use crate::test_support::steps;

/// The corners a new spawn is given, and its monsters' count.
const CORNERS: [(&str, &str, f32); 6] = [
    ("x0", "3", 3.0),
    ("y0", "1.5", 1.5),
    ("z0", "4", 4.0),
    ("x1", "9", 9.0),
    ("y1", "6", 6.0),
    ("z1", "11", 11.0),
];
const COUNT: u32 = 3;

fn set(state: &AppState, table: u64, path: &[&str], value: &str) {
    with_edit(state, table, |doc| {
        Ok(doc.session.set(&steps(path), value)?)
    })
    .unwrap();
}

/// Puts a new area after the last of the map open as `table`, with [`CORNERS`] and [`COUNT`] of monster `mob`.
fn add_spawn(state: &AppState, table: u64, mob: i32) -> usize {
    let row = with_edit(state, table, |doc| {
        Ok(doc
            .session
            .insert_row(&steps(&["monster_areas"]), None, None)?)
    })
    .unwrap();
    let at = row.to_string();
    for (key, text, _) in CORNERS {
        set(state, table, &["monster_areas", &at, key], text);
    }
    with_edit(state, table, |doc| {
        let monsters = steps(&["monster_areas", &at, "monsters"]);
        Ok(doc.session.insert_row(&monsters, None, None).map(drop)?)
    })
    .unwrap();
    let entry = ["monster_areas", &at, "monsters", "0"];
    set(
        state,
        table,
        &[&entry[..], &["mob_id"]].concat(),
        &mob.to_string(),
    );
    set(
        state,
        table,
        &[&entry[..], &["count"]].concat(),
        &COUNT.to_string(),
    );
    row
}

/// What is done to a file to save before it is offered.
type Damage = fn(&mut Vec<u8>);

/// The save's file with `damage` done to it, offered to the save's last look.
fn offered(state: &AppState, table: u64, damage: Damage) -> CommandResult<Vec<u8>> {
    let make = move |session: &Session, opened: &[u8]| {
        let mut bytes = written(session, opened)?;
        damage(&mut bytes);
        Ok(bytes)
    };
    with_doc(state, table, |doc| {
        let file = doc.file.as_ref().unwrap();
        candidate(&doc.session, file.map_base(&doc.session), &make)
    })
}

/// What was counted on one client's maps.
#[derive(Default, Debug)]
struct Counted {
    maps: usize,
    areas: usize,
    entries: usize,
    npcs: usize,
    portals: usize,
    respawns: usize,
    ladders: usize,
    named: usize,
    objects: usize,
    monsters: BTreeSet<u32>,
    npc_keys: BTreeSet<u32>,
    /// How high the areas are (the second height less the first, as bits), and how many of each.
    heights: std::collections::BTreeMap<u32, usize>,
    /// Areas whose second corner is not the greater along x or z.
    turned: usize,
}

/// Every server map of the two clients that hold them: a new spawn saved is the area as typed, after the ones the
/// map had, and with it taken out the file is the client's own, byte for byte; the same file cut short, made longer
/// or with a value changed is refused by the save's last look. Nothing is written beside a client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_real_server_map_takes_a_new_spawn_and_refuses_a_damaged_file() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    for (client, count) in [("EP6", 56), ("EP8", 98)] {
        let id = open(&state, &samples.join(client).join("data.saf"))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let is_map = |i: &usize| {
            let name = archive.pack.display_name(*i).to_ascii_lowercase();
            name.ends_with(".svmap")
        };
        let maps: Vec<usize> = (0..archive.pack.entries().len()).filter(is_map).collect();
        assert_eq!(maps.len(), count, "{client}");
        let mut c = Counted::default();
        for at in maps {
            let name = archive.pack.display_name(at);
            let original = super::route::bytes_now(&state, id, at).unwrap();
            let was = svmap::read(&original).unwrap();
            c.maps += 1;
            c.areas += was.areas.len();
            c.entries += was.areas.iter().map(|a| a.monsters.len()).sum::<usize>();
            c.npcs += was.npcs.len();
            c.portals += was.portals.len();
            c.respawns += was.respawns.len();
            c.ladders += was.ladders.len();
            c.named += was.named.len();
            c.objects += was.objects.len();
            for a in &was.areas {
                let [x0, y0, z0, x1, y1, z1] = a.corners;
                *c.heights.entry((y1 - y0).to_bits()).or_default() += 1;
                c.turned += usize::from(x0 > x1 || z0 > z1);
            }
            let ids = was.areas.iter().flat_map(|a| &a.monsters);
            c.monsters
                .extend(ids.filter_map(|&(mob, _)| u32::try_from(mob).ok()));
            c.npc_keys
                .extend(was.npcs.iter().map(|n| (n.kind << 16) | n.id));

            let table = block_on(open_table(&state, id, at)).unwrap().table_id;
            let mob = was.areas.iter().flat_map(|a| &a.monsters).next();
            let mob = mob.map_or(1, |&(mob, _)| mob);
            let row = add_spawn(&state, table, mob);
            assert_eq!(row, was.areas.len(), "{name}: after the last");
            let saved = with_doc(&state, table, |doc| {
                let file = doc.file.as_ref().unwrap();
                bytes_of(&doc.session, file.map_base(&doc.session))
            })
            .unwrap();
            let mut now = svmap::read(&saved).unwrap();
            // The new one, by itself.
            let new = now.areas.pop().unwrap();
            assert_eq!(new.corners, CORNERS.map(|(.., n)| n), "{name}");
            assert_eq!(new.monsters, [(mob, COUNT)], "{name}");
            // The ones the map had, and every other list: the client's own bytes.
            assert!(svmap::write(&now) == original, "{name}: the rest changed");

            let cases: [(&str, Damage); 4] = [
                ("cut by a byte", |b| b.truncate(b.len() - 1)),
                ("cut in half", |b| b.truncate(b.len() / 2)),
                ("a byte longer", |b| b.push(0)),
                // The first cell's wall: the file reads, as another map.
                ("a wall changed", |b| b[4] ^= 1),
            ];
            for (what, damage) in cases {
                let why = offered(&state, table, damage).expect_err(what);
                let said = why.message.contains("does not read as a server map")
                    || why.message.contains("is not the map as it was edited");
                assert!(said, "{name}, {what}: {why:?}");
            }
            close_table(&state, table, false).unwrap();
        }
        let (monsters, npcs): (Vec<u32>, Vec<u32>) = (
            c.monsters.iter().copied().collect(),
            c.npc_keys.iter().copied().collect(),
        );
        let looks = creature_looks(&state, id, &monsters, &npcs).unwrap();
        let known = |found: &[Option<_>]| found.iter().filter(|l| l.is_some()).count();
        println!(
            "{client}: {} maps, {} monster areas with {} entries, {} NPCs, {} portals, {} respawn areas, {} ladders, \
             {} named areas, {} cell objects; {} of {} monster ids and {} of {} NPC type-and-ids have a look in the \
             client's tables",
            c.maps,
            c.areas,
            c.entries,
            c.npcs,
            c.portals,
            c.respawns,
            c.ladders,
            c.named,
            c.objects,
            known(&looks.monsters),
            monsters.len(),
            known(&looks.npcs),
            npcs.len(),
        );
        let mut heights: Vec<(f32, usize)> = (c.heights.iter())
            .map(|(&bits, &n)| (f32::from_bits(bits), n))
            .collect();
        heights.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        heights.truncate(6);
        println!(
            "{client}: the areas' heights and how many hold each: {heights:?} ({} kinds); {} areas have a second \
             corner that is not the greater",
            c.heights.len(),
            c.turned
        );
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing was written beside a client"
    );
}
