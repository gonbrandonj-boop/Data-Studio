//! What a map, a zone file or an environment file holds that the game cannot load or has no room for (`check_world.rs`),
//! on small clients made here, and on four real old clients: no shipped map is flagged but one whose layout is missing for real.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::atomic::AtomicBool;

use studio_formats::legacy::world_write::portals_own;
use studio_formats::sah::{Folder, Sah};

use super::changes::{Target, rename};
use super::changes_tests::kept;
use super::check::{Flag, check, check_some};
use super::map_edit::{self, Op};
use super::map_edit_tests::field;
use super::real_tests::{listing, samples};
use super::route::tests::entry;
use super::tests::{Saf, folder, state};
use crate::commands::legacy_open::open;
use crate::state::AppState;

/// A client of `version` whose `world` folder holds `world`, with `models` in `entity\building` and `crate.smod` in
/// `entity\object`, open in a state.
fn opened(dir: &Path, version: u32, world: &[(&str, Vec<u8>)], models: &[&str]) -> (AppState, u64) {
    let mut saf = Saf::default();
    let mut file = |name: &str, bytes: &[u8]| saf.file(name.as_bytes(), bytes);
    let maps = world.iter().map(|(n, b)| file(n, b)).collect();
    let building = models.iter().map(|n| file(n, b"model")).collect();
    let object = vec![file("crate.smod", b"model")];
    let kind = |name: &[u8], files| -> Folder { folder(name, files, vec![]) };
    let entity = vec![kind(b"building", building), kind(b"object", object)];
    let top = vec![
        folder(b"world", maps, vec![]),
        folder(b"entity", vec![], entity),
    ];
    let index = Sah {
        version,
        reserved: [0; 40],
        root: folder(b"", vec![], top),
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let client = dir.join("client");
    std::fs::create_dir_all(&client).unwrap();
    std::fs::write(client.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(client.join("data.saf"), saf.0).unwrap();
    let state = state(&dir.join("profile"));
    let id = open(&state, &client.join("data.sah")).unwrap().id;
    (state, id)
}

/// The files Check client flags under [`Flag::World`], each with its words.
fn flagged(version: u32, world: &[(&str, Vec<u8>)], models: &[&str]) -> Vec<(String, String)> {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), version, world, models);
    let check = check(&state, id, &AtomicBool::new(false), &mut |_, _| {})
        .unwrap()
        .unwrap();
    (check.flagged.iter())
        .filter(|g| g.title == Flag::World.title())
        .flat_map(|g| &g.files)
        .map(|f| (f.path.clone(), f.why.clone().unwrap_or_default()))
        .collect()
}

/// A model the client does not have, in any case of its name, and an empty name.
#[test]
fn check_client_names_the_models_a_map_lacks() {
    for (version, episode8) in [(0, false), (1, true)] {
        let map = [("0.wld", field(episode8))];
        assert!(flagged(version, &map, &["HOUSE.SMOD"]).is_empty());
        let lacking = flagged(version, &map, &["tower.smod"]);
        assert_eq!(lacking.len(), 1, "{lacking:?}");
        assert_eq!(lacking[0].0, r"Data\world\0.wld");
        assert_eq!(
            lacking[0].1,
            "The game does not load this map, because the client does not have Entity\\Building\\house.smod. Add the \
             missing files, or correct the names in the map's Edit view."
        );
    }
    let mut nameless = field(false);
    let at = (nameless.windows(10))
        .position(|w| w == b"house.smod")
        .unwrap();
    nameless[at..at + 10].fill(0);
    let lacking = flagged(0, &[("0.wld", nameless)], &["house.smod"]);
    assert!(
        lacking[0].1.contains(r"Entity\Building\(an empty name)"),
        "{lacking:?}"
    );
}

/// [`field`] with a sound zone of `sounds` sounds, and with `spawns` as its spawn records.
fn field_of(episode8: bool, sounds: u32, spawns: &[u8]) -> Vec<u8> {
    let mut w = field(episode8);
    // Twelve empty counts, three sky names, nine colours and two fog numbers end the file; the fifth and the sixth
    // count are the sound files and their zones, the tenth the spawn records.
    let counts = w.len() - (12 * 4 + 3 * 256 + 11 * 4);
    w.splice(counts + 9 * 4..counts + 10 * 4, spawns.iter().copied());
    if sounds > 0 {
        let mut zone = 1u32.to_le_bytes().to_vec();
        zone.extend([b'a'; 1]);
        zone.extend([0; 255]);
        zone.extend(1u32.to_le_bytes());
        zone.extend([0; 24]);
        zone.extend(sounds.to_le_bytes());
        zone.extend(vec![0; sounds as usize * 4]);
        w.splice(counts + 4 * 4..counts + 6 * 4, zone);
    }
    w
}

/// A sound zone has room for four sounds in Episode 8's game; the others are not proven, so nothing is said.
#[test]
fn a_fifth_sound_of_a_zone_is_flagged_in_an_episode_8_client_only() {
    let map = |episode8, n| [("0.wld", field_of(episode8, n, &[0; 4]))];
    let house = ["house.smod"];
    assert!(flagged(1, &map(true, 4), &house).is_empty());
    let five = flagged(1, &map(true, 5), &house);
    assert_eq!(five.len(), 1, "{five:?}");
    assert!(
        five[0].1.starts_with("Sound zone 0 names 5 sounds."),
        "{five:?}"
    );
    assert!(flagged(0, &map(false, 5), &house).is_empty());
}

/// Spawn groups that do not fit their count are flagged; such a map still opens, with the reason, and is not edited.
#[test]
fn a_map_whose_spawn_groups_do_not_fit_is_flagged_opens_and_is_not_edited() {
    let broken = [&2u32.to_le_bytes()[..], &[0x7F; 80]].concat();
    let map = [("0.wld", field_of(false, 0, &broken))];
    let found = flagged(0, &map, &["house.smod"]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].1.contains("its spawn records do not fit"),
        "{found:?}"
    );

    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), 0, &map, &["house.smod"]);
    let at = entry(&state, id, r"world\0.wld");
    let read = crate::commands::legacy_maps::open_map(&state, id, at).unwrap();
    assert!(
        read.notes[0].starts_with("The game cannot load this map"),
        "{:?}",
        read.notes
    );
    assert!(read.notes[0].contains("can be damaged"));
    assert!(map_edit::edit_view(&state, id, at, None, Vec::new(), None).is_err());
}

/// A zone's text the game has no room for. The same for a sky name of an Episode 8 environment file.
#[test]
fn a_text_longer_than_the_games_room_is_flagged() {
    let zones = |n: u32| {
        let mut w = 5u32.to_le_bytes().to_vec();
        w.extend(1i32.to_le_bytes());
        w.extend([1, 0, 0]);
        w.extend([0; 14 * 4 + 2]);
        w.extend(n.to_le_bytes());
        w.extend(vec![b'x'; n as usize]);
        [("TacticsZone.zon", w)]
    };
    assert!(flagged(0, &zones(256), &[]).is_empty());
    let long = flagged(0, &zones(257), &[]);
    assert!(
        long[0].1.starts_with("The text of zone 0 is 257 bytes."),
        "{long:?}"
    );

    let sky = |n: u32| {
        let mut w = b"V2".to_vec();
        w.extend(1u32.to_le_bytes());
        w.extend([0; 4 + 4 + 9 * 4]);
        w.extend(n.to_le_bytes());
        w.extend(vec![b'x'; n as usize]);
        w.extend([0; 3 * 4 + 6 * 4 + 1 + 4]);
        [("1.env", w)]
    };
    assert!(flagged(1, &sky(260), &[]).is_empty());
    let long = flagged(1, &sky(261), &[]);
    assert_eq!(long.len(), 1, "{long:?}");
    assert!(
        long[0].1.starts_with("A sky name of phase 0 is 261 bytes."),
        "{long:?}"
    );
}

/// A map names a model the client does not have, and the game gives up the map: warned at the edit, by the client's
/// files as its change list leaves them. An empty name is refused.
#[test]
fn a_model_named_to_a_file_the_client_lacks_is_warned_of_and_an_empty_name_refused() {
    let dir = tempfile::tempdir().unwrap();
    let world = [("0.wld", field(false))];
    let (state, id) = opened(dir.path(), 0, &world, &["house.smod", "gate.smod"]);
    let at = entry(&state, id, r"world\0.wld");
    let read = map_edit::edit_view(&state, id, at, None, Vec::new(), None).unwrap();
    assert!(
        read.notes.is_empty(),
        "nothing is said of names nobody typed"
    );
    let notes = |ops: Vec<Op>| {
        map_edit::edit_view(&state, id, at, Some(&read.base), ops, None).map(|v| v.notes)
    };
    let named = |name: &str| Op::Rename {
        names: "place0".into(),
        at: 0,
        name: name.into(),
        held: None,
        was: None,
    };
    let add = Op::Add {
        list: "place2".into(),
        name: "pine.smod".into(),
        like: None,
        place: None,
        held: None,
    };
    assert!(notes(vec![named("Gate.SMOD")]).unwrap().is_empty());
    let said = notes(vec![named("tower.smod"), add]).unwrap();
    assert_eq!(
        said,
        [r"Entity\Building\tower.smod", r"Entity\Tree\pine.smod"].map(|path| format!(
            "{path} is not in this client. The game does not load a map when one of its models is missing: correct the \
             name, or add the file to the client."
        ))
    );
    // A name typed again: only the last is in the map.
    assert!(
        notes(vec![named("tower.smod"), named("gate.smod")])
            .unwrap()
            .is_empty()
    );
    let empty = notes(vec![named("")]).unwrap_err();
    assert!(
        empty.message.contains("needs a file name"),
        "{}",
        empty.message
    );

    // Renamed in the change list: the new name is there, the old one is not.
    let gate = entry(&state, id, r"entity\building\gate.smod");
    rename(&state, id, &read.seen, Target::File(gate), "tower.smod").unwrap();
    assert_eq!(kept(&state, id).changes.len(), 1);
    assert!(notes(vec![named("tower.smod")]).unwrap().is_empty());
    assert_eq!(notes(vec![named("gate.smod")]).unwrap().len(), 1);
}

/// No false alarm on the maps, zones and environment files the four old clients ship.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_world_files_hold_what_the_game_can_load_but_for_one() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let world = |path: &str| {
        let path = path.to_ascii_lowercase();
        [".wld", ".zon", ".env"].iter().any(|e| path.ends_with(e))
    };
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let id = open(&state, &samples.join(name).join("data.saf"))
            .unwrap()
            .id;
        let check = check_some(&state, id, &world, &AtomicBool::new(false), &mut |_, _| {})
            .unwrap()
            .unwrap();
        let found: Vec<_> = (check.flagged.iter())
            .filter(|g| g.title == Flag::World.title())
            .flat_map(|g| &g.files)
            .map(|f| (f.path.as_str(), f.why.as_deref().unwrap_or_default()))
            .collect();
        // Episode 8's client lacks one dungeon's layout for real: no file of it has that name.
        let lacks: &[(&str, &str)] = match name {
            "EP8" => &[(
                r"Data\world\113.wld",
                "The game does not load this map, because the client does not have World\\Dungeon\\ITEM_DUN1.dg. Add the \
                 missing files, or correct the names in the map's Edit view.",
            )],
            _ => &[],
        };
        assert!(check.files > 0, "{name}");
        assert_eq!(found, lacks, "{name}");
    }
    assert_eq!(listing(&samples), before, "nothing written in the samples");
}

/// Each portal of Episode 8's own maps is shown with the values its rule reads.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_portals_of_the_episode_8_samples_maps_are_those_of_its_rule() {
    let Some(samples) = samples() else { return };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP8").join("data.saf"))
        .unwrap()
        .id;
    let archive = state.archive(id).unwrap();
    let (mut maps, mut portals) = (0, 0);
    for at in 0..archive.pack.entries().len() {
        let path = archive.pack.display_name(at);
        if !path.to_ascii_lowercase().ends_with(".wld") {
            continue;
        }
        let bytes = archive.pack.read_entry(at).unwrap();
        let Ok(map) = crate::commands::legacy_maps::open_map(&state, id, at) else {
            continue;
        };
        let value = map.view.value.unwrap();
        let shown: Vec<_> = (value["portals"].as_array().unwrap().iter())
            .map(|p| ["faction", "minLevel", "maxLevel", "destinationMap"].map(|k| p[k].as_i64()))
            .collect();
        let own: Vec<_> = (portals_own(&bytes, true).expect(&path).iter())
            .map(|(p, to)| {
                let (low, high) = (p.min_level.into(), p.max_level.into());
                [p.faction, low, high, i64::from(*to)].map(Some)
            })
            .collect();
        assert_eq!(shown, own, "{path}");
        maps += 1;
        portals += own.len();
    }
    assert!(
        maps > 100 && portals > 100,
        "{maps} maps, {portals} portals"
    );
}
