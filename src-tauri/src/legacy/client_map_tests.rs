//! An old client's `.svmap` opens in the Server maps editor from its Client folder, through
//! the bytes the folder's other viewers read, and its save is one Replace in the client's change list, with Undo
//! there. data.sah and data.saf stay as they were until the list's save; a refused save stages nothing and keeps the
//! edits; the map is never saved as a file. Real (`STUDIO_LEGACY_SAMPLES`): every `.svmap` of the EP6 and EP8 clients
//! opens and would be saved unchanged, byte for byte.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::tables::Session;
use studio_formats::world::svmap;
use tauri::async_runtime::block_on;

use super::changes::{self, Change, ChangeList};
use super::changes_more1_tests::work;
use super::changes_tests::{AT, copies, file_of, kept, seen};
use super::client_map::{stage_made, world_file};
use super::real_tests::{listing, samples};
use super::route::tests::{client_of, entry, state};
use super::save::save;
use crate::commands::legacy_open::open;
use crate::commands::table_files::save_file;
use crate::commands::tables::{TableInfo, close_table, open_table, stage, with_doc, with_edit};
use crate::server_maps::tests::{COUNT, map};
use crate::state::AppState;
use crate::test_support::steps;

const MAP: &str = r"world\0.svmap";

/// The client's data.sah and data.saf as they are on the disk now.
fn pair(sah: &Path) -> (Vec<u8>, Vec<u8>) {
    let saf = sah.with_file_name("data.saf");
    (std::fs::read(sah).unwrap(), std::fs::read(saf).unwrap())
}

fn opened(state: &AppState, id: u64, path: &str) -> TableInfo {
    block_on(open_table(state, id, entry(state, id, path))).unwrap()
}

fn set(state: &AppState, table: u64, path: &[&str], value: &str) {
    with_edit(state, table, |doc| {
        Ok(doc.session.set(&steps(path), value)?)
    })
    .unwrap();
}

/// `bytes`, the crafted map, with the first area's first monster `count` times.
fn with_count(bytes: &[u8], count: u32) -> Vec<u8> {
    let mut map = svmap::read(bytes).unwrap();
    map.areas[0].monsters[0].1 = count;
    svmap::write(&map)
}

/// The copy of the one Replace of entry `entry` in `list`.
fn replaced(state: &AppState, id: u64, list: &ChangeList, entry: usize) -> Vec<u8> {
    let copies: Vec<&changes::Imported> = (list.changes.iter())
        .filter_map(|s| match &s.change {
            Change::Replace { entry: e, copy, .. } if *e == entry => Some(copy),
            _ => None,
        })
        .collect();
    assert_eq!(copies.len(), 1, "{list:?}");
    std::fs::read(work(state, id).join("changes").join(&copies[0].file)).unwrap()
}

fn dirty(state: &AppState, table: u64) -> bool {
    with_doc(state, table, |doc| Ok(doc.session.dirty())).unwrap()
}

/// A client's map opens editable as a server map (not as a file of the disk), and once again as the same
/// table; an edit saved is one Replace whose copy is the map with that edit; a second save takes its place; a refused
/// one stages nothing and keeps the edit; it is never saved as a file; Undo, once the map is closed, gives back the
/// client's own bytes; the list's save writes the edit into the client.
#[test]
fn a_clients_map_saved_from_its_client_folder_stages_one_replace_until_the_list_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let original = map(8);
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("world", vec![("0.svmap", original.clone())])],
    );
    let before = pair(&sah);
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, MAP);
    let info = opened(&state, id, MAP);
    assert_eq!(info.schema_id, "vMAP", "{info:?}");
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    assert_eq!(info.file, None, "saved into the client, not as a file");
    assert_eq!((info.archive_id, info.entry), (id, at));
    assert_eq!(info.format, "Server map (.svmap)");
    let table = info.table_id;
    assert_eq!(opened(&state, id, MAP).table_id, table, "one table a map");

    // An edit saved is one Replace: the map with that edit, and nothing else changed.
    set(&state, table, &COUNT, "5");
    let staged = stage(&state, table).unwrap();
    assert!(!staged.state.dirty);
    assert_eq!(staged.size, original.len());
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    assert_eq!(replaced(&state, id, &list, at), with_count(&original, 5));
    assert_eq!(
        pair(&sah),
        before,
        "data.sah and data.saf wait for the list's save"
    );
    assert!(with_doc(&state, table, |doc| Ok(doc.from_staged)).unwrap());

    // A second save takes the first one's place: still one Replace.
    set(&state, table, &COUNT, "6");
    let again = stage(&state, table).unwrap();
    assert!(
        again
            .warnings
            .iter()
            .any(|w| w.message.contains("takes the place")),
        "{:?}",
        again.warnings
    );
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1);
    assert_eq!(replaced(&state, id, &list, at), with_count(&original, 6));

    // Refused: more monsters than the server makes stages nothing, and the edit stays in the map.
    let files = copies(&state, id).len();
    set(&state, table, &COUNT, "20000");
    let why = stage(&state, table).unwrap_err();
    assert!(why.message.contains("cannot be saved"), "{why:?}");
    assert_eq!(kept(&state, id), list);
    assert_eq!(copies(&state, id).len(), files);
    assert!(dirty(&state, table));

    // Never saved as a file: there is none to save over.
    let file = save_file(&state, table).unwrap_err();
    assert!(file.message.contains("change list"), "{file:?}");
    assert_eq!(kept(&state, id), list);
    assert_eq!(pair(&sah), before);

    // Undo of the change, once the map is closed, gives back the client's own bytes.
    let change = list.changes[0].id;
    let open_now = changes::undo(&state, id, change).unwrap_err();
    assert!(
        open_now.message.contains("open in the studio"),
        "{open_now:?}"
    );
    close_table(&state, table, false).unwrap();
    changes::undo(&state, id, change).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), original);

    // The list's save writes the edit into the client, which opens it again with it.
    let table = opened(&state, id, MAP).table_id;
    set(&state, table, &COUNT, "7");
    stage(&state, table).unwrap();
    close_table(&state, table, false).unwrap();
    assert!(save(&state, id, &seen(&state, id), AT).unwrap().saved);
    assert_eq!(
        file_of(&sah, MAP.as_bytes()).unwrap(),
        with_count(&original, 7)
    );
    let table = opened(&state, id, MAP).table_id;
    assert!(!dirty(&state, table));
    assert!(
        with_doc(&state, table, |doc| {
            Ok(svmap::read(&doc.file.as_ref().unwrap().data.opened)?.areas[0].monsters[0].1 == 7)
        })
        .unwrap()
    );
}

/// What is done to a file to save before it is offered.
type Damage = fn(&mut Vec<u8>);

/// What a save is given to save, damaged: the client's map as edited with `damage` done to it.
fn damaged(damage: Damage) -> impl Fn(&Session, &[u8]) -> crate::error::CommandResult<Vec<u8>> {
    move |session, opened| {
        let mut bytes = crate::server_maps::written(session, opened)?;
        damage(&mut bytes);
        Ok(bytes)
    }
}

/// A file to save that is cut short, that is longer, or that has a byte changed (one that makes it unreadable, and
/// one it still reads with) is refused before anything is written: the change list and its folder are as they were,
/// data.sah and data.saf are untouched, and the edit stays in the map, whose own file is then saved.
#[test]
fn a_cut_a_longer_and_a_damaged_file_to_save_are_refused_and_nothing_is_staged() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let original = map(8);
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("world", vec![("0.svmap", original.clone())])],
    );
    let before = pair(&sah);
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, MAP);
    let table = opened(&state, id, MAP).table_id;
    set(&state, table, &COUNT, "5");

    let cases: [(&str, Damage, &str); 5] = [
        ("cut", |b| b.truncate(b.len() - 3), "does not read"),
        ("cut to nothing", Vec::clear, "does not read"),
        ("longer", |b| b.extend([0; 4]), "does not read"),
        // The first list's count made huge: nothing reads after it.
        ("a count changed", |b| b[4 + 8 + 3] = 0x7f, "does not read"),
        // A monster's count is another number: the file still reads, as another map.
        (
            "a value changed",
            |b| *b = with_count(b, 9),
            "is not the map as it was edited",
        ),
    ];
    for (name, damage, said) in cases {
        let why = stage_made(&state, table, &damaged(damage)).unwrap_err();
        assert!(why.message.contains(said), "{name}: {why:?}");
        assert!(kept(&state, id).changes.is_empty(), "{name}");
        assert!(copies(&state, id).is_empty(), "{name}");
        assert!(dirty(&state, table), "{name}");
        assert_eq!(pair(&sah), before, "{name}");
        assert_eq!(super::route::bytes_now(&state, id, at).unwrap(), original);
    }

    // The map's own file goes through, with the edit and nothing else.
    stage(&state, table).unwrap();
    let list = kept(&state, id);
    assert_eq!(replaced(&state, id, &list, at), with_count(&original, 5));
    assert!(!dirty(&state, table));
}

/// A spawn put in and saved is looked at apart from the ones the map had: the staged file holds the new area as it
/// was typed, after the old ones, each of which, and every other list, is what the client's file held.
#[test]
fn a_new_spawn_saved_is_checked_apart_from_the_ones_the_map_had() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let original = map(8);
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("world", vec![("0.svmap", original.clone())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, MAP);
    let table = opened(&state, id, MAP).table_id;
    with_edit(&state, table, |doc| {
        let row = doc
            .session
            .insert_row(&steps(&["monster_areas"]), None, None)?;
        assert_eq!(row, 1, "after the last");
        Ok(())
    })
    .unwrap();
    for (key, value) in [
        ("x0", "2"),
        ("z0", "2"),
        ("x1", "6"),
        ("z1", "7"),
        ("y1", "3"),
    ] {
        set(&state, table, &["monster_areas", "1", key], value);
    }
    with_edit(&state, table, |doc| {
        let monsters = steps(&["monster_areas", "1", "monsters"]);
        Ok(doc.session.insert_row(&monsters, None, None).map(drop)?)
    })
    .unwrap();
    set(
        &state,
        table,
        &["monster_areas", "1", "monsters", "0", "mob_id"],
        "2",
    );
    set(
        &state,
        table,
        &["monster_areas", "1", "monsters", "0", "count"],
        "4",
    );
    stage(&state, table).unwrap();

    let saved = replaced(&state, id, &kept(&state, id), at);
    let (was, mut now) = (
        svmap::read(&original).unwrap(),
        svmap::read(&saved).unwrap(),
    );
    // The new one, by itself.
    let new = now.areas.pop().unwrap();
    assert_eq!(new.corners, [2.0, 0.0, 2.0, 6.0, 3.0, 7.0]);
    assert_eq!(new.monsters, [(2, 4)]);
    // The ones the map had and every other list: the client's own bytes once the new area is taken out.
    assert_eq!(now.areas.len(), was.areas.len());
    assert_eq!(svmap::write(&now), original);
}

/// A save of a map whose entry the change list replaced since it opened is refused: nothing is staged over the
/// list's replacement, and the edits stay in the map. A map put back as it was opened adds nothing to the list.
#[test]
fn a_save_over_a_replacement_made_since_the_map_opened_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("world", vec![("0.svmap", map(8))])],
    );
    let id = open(&state, &sah).unwrap().id;
    let table = opened(&state, id, MAP).table_id;

    // Edited and put back: the map holds the client's bytes, so nothing is added.
    set(&state, table, &COUNT, "5");
    set(&state, table, &COUNT, "3");
    let same = stage(&state, table).unwrap();
    assert!(
        same.warnings
            .iter()
            .any(|w| w.message.contains("nothing was added")),
        "{:?}",
        same.warnings
    );
    assert!(kept(&state, id).changes.is_empty());

    set(&state, table, &COUNT, "5");
    let other = dir.path().join("in").join("0.svmap");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, map(16)).unwrap();
    let at = entry(&state, id, MAP);
    super::import::replace(&state, id, &seen(&state, id), at, &other).unwrap();
    let list = kept(&state, id);
    let why = stage(&state, table).unwrap_err();
    assert!(
        why.message
            .contains("not the file this map was opened from"),
        "{why:?}"
    );
    assert_eq!(kept(&state, id), list);
    assert!(dirty(&state, table));
}

/// The ground under a client's map `n` is the client's own `world\<n>.wld` found by its
/// number in any case; a map without one has none. Of two spelled alike, the copy the game reads (the later one), never
/// the shadowed one (EP8's `data\` prefix is the real test's).
#[test]
fn a_maps_ground_is_the_wld_of_its_number_in_the_same_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP6"),
        &[(
            "World",
            vec![
                ("3.svmap", map(8)),
                ("3.WLD", vec![1, 2, 3]),
                ("4.svmap", map(8)),
                ("13.wld", vec![4]),
                ("30.wld", b"DEAD".to_vec()),
                ("30.wld", b"LIVE".to_vec()),
            ],
        )],
    );
    let id = open(&state, &sah).unwrap().id;
    let archive = state.archive(id).unwrap();
    assert_eq!(
        world_file(&archive.pack, 3),
        Some(entry(&state, id, r"World\3.WLD"))
    );
    assert_eq!(
        world_file(&archive.pack, 13),
        Some(entry(&state, id, r"World\13.wld"))
    );
    assert_eq!(world_file(&archive.pack, 4), None);
    assert_eq!(world_file(&archive.pack, 1), None);
    let live = world_file(&archive.pack, 30).unwrap();
    assert_eq!(super::route::bytes_now(&state, id, live).unwrap(), b"LIVE");
}

/// Real (`STUDIO_LEGACY_SAMPLES`): every `.svmap` of the EP6 (56) and EP8 (98) clients, read in place, opens as an
/// editable server map from its client, and the bytes its save would stage are the entry's own, byte for byte; a map
/// edited and put back adds nothing to the list. Nothing is written beside a client. Each map's ground, its client's
/// `world\<n>.wld` read by the world reader: a field as wide as the map for 30 and 45, a dungeon for 26 and 51, and two
/// of Episode 8's that the reader refuses (printed).
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_svmap_of_the_ep6_and_ep8_clients_opens_and_saves_unchanged() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let grounds_of = |field: usize, dungeon: usize, refused: usize| {
        let all = [("field", field), ("dungeon", dungeon), ("refused", refused)];
        all.into_iter()
            .filter(|(_, n)| *n > 0)
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    for (client, count, expected) in [
        ("EP6", 56, grounds_of(30, 26, 0)),
        ("EP8", 98, grounds_of(45, 51, 2)),
    ] {
        let id = open(&state, &samples.join(client).join("data.saf"))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let episode8 = client == "EP8";
        let maps: Vec<usize> = (0..archive.pack.entries().len())
            .filter(|&i| {
                archive
                    .pack
                    .display_name(i)
                    .to_ascii_lowercase()
                    .ends_with(".svmap")
            })
            .collect();
        assert_eq!(maps.len(), count, "{client}");
        let (mut edited, mut grounds) = (0, std::collections::BTreeMap::<&str, usize>::new());
        for at in maps {
            let name = archive.pack.display_name(at);
            let info = block_on(open_table(&state, id, at)).unwrap();
            assert!(info.editable && info.file.is_none(), "{name}: {info:?}");
            let was = super::route::bytes_now(&state, id, at).unwrap();
            let (now, size, monsters) = with_doc(&state, info.table_id, |doc| {
                let file = doc.file.as_ref().unwrap();
                let map = svmap::read(&file.data.opened)?;
                let monsters = map.areas.first().is_some_and(|a| !a.monsters.is_empty());
                let now = crate::server_maps::bytes_of(&doc.session, &file.data.opened)?;
                Ok((now, map.size, monsters))
            })
            .unwrap();
            assert!(now == was, "{name} is not saved as it was read");
            if monsters {
                let count = with_doc(&state, info.table_id, |doc| {
                    let map = svmap::read(&doc.file.as_ref().unwrap().data.opened)?;
                    Ok(map.areas[0].monsters[0].1)
                })
                .unwrap();
                let other = if count == 1 { "2" } else { "1" };
                set(&state, info.table_id, &COUNT, other);
                set(&state, info.table_id, &COUNT, &count.to_string());
                let same = stage(&state, info.table_id).unwrap();
                assert!(
                    same.warnings
                        .iter()
                        .any(|w| w.message.contains("nothing was added")),
                    "{name}: {:?}",
                    same.warnings
                );
                edited += 1;
            }
            let number: Option<u32> = name
                .rsplit('\\')
                .next()
                .and_then(|n| n.split('.').next())
                .and_then(|n| n.parse().ok());
            let ground = match number.and_then(|n| world_file(&archive.pack, n)) {
                None => "none",
                Some(wld) => {
                    let bytes = super::route::bytes_now(&state, id, wld).unwrap();
                    let title = archive.pack.display_name(wld);
                    match studio_formats::legacy::world::read(&title, &bytes, episode8) {
                        Err(e) => {
                            println!("{title}: {e}");
                            "refused"
                        }
                        Ok(opened) => match &opened.value {
                            studio_formats::world::scene::WorldModel::World(w) => {
                                match w.terrain() {
                                    Some(t) if t.extent == size => "field",
                                    Some(_) => "a field of another width",
                                    None => "dungeon",
                                }
                            }
                            _ => "not a world",
                        },
                    }
                }
            };
            *grounds.entry(ground).or_default() += 1;
            close_table(&state, info.table_id, false).unwrap();
        }
        assert!(kept(&state, id).changes.is_empty(), "{client}");
        println!("{client}: {count} maps, {edited} edited and put back; grounds: {grounds:?}");
        assert_eq!(grounds, expected, "{client}");
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing was written beside a client"
    );
}
