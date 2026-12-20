//! On four real old clients (`STUDIO_LEGACY_SAMPLES`): every row of each client's item and
//! monster tables draws from that client's own archive, each mesh read by the studio's reader, or says why it is not
//! drawn. No project; the clients are read in place and never written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use studio_formats::file_name::encode_ansi;
use studio_formats::legacy::looks::{EP8_MONSTERS, MONSTERS, Part, Wanted};
use studio_formats::tables::looks::{FIRST_PET, ItemLook, monster_model};
use studio_formats::tables::{Step, TableDocument};
use tauri::async_runtime::block_on;

use super::real_tests::{listing, samples};
use crate::commands::legacy_models::{find, read};
use crate::commands::legacy_open::open;
use crate::commands::legacy_stage::{
    ClientTarget, client_table, open_parts, pose_parts, resolve, wanted,
};
use crate::commands::tables::{open_table, with_doc};
use crate::state::{AppState, OpenArchive};

/// The item and monster tables of Episodes 4 to 6, then Episode 8's, by
/// their file names: the first entry of each name, in whatever folder.
const LISTS: [(&str, &str); 4] = [
    ("Item.SData", "items"),
    ("Monster.SData", "monsters"),
    ("DBItemData.SData", "items"),
    ("DBMonsterData.SData", "monsters"),
];

/// A reason with its numbers and file names taken out, so rows refused alike count together.
fn kind_of(reason: &str) -> String {
    let word = |w: &str| {
        if w.contains('\\') {
            "<file>".to_owned()
        } else if w.chars().any(|c| c.is_ascii_digit()) {
            "#".to_owned()
        } else {
            w.to_owned()
        }
    };
    reason.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// The tables read so far, by path.
type Tables = HashMap<String, Result<Option<Arc<TableDocument>>, String>>;

/// `wanted` resolved in the client `id`; with `old_order`, as an earlier round did: Episode 8's DBMonsterData
/// hidden, so pets and wings read `Monster.SData`.
fn resolved(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    id: u64,
    wanted: &Wanted,
    tables: &mut Tables,
    old_order: bool,
) -> Result<ClientTarget, String> {
    let mut read_table = |p: &str| {
        if old_order && p == EP8_MONSTERS {
            return Ok(None);
        }
        let load = || client_table(state, archive, id, p);
        tables.entry(p.to_owned()).or_insert_with(load).clone()
    };
    resolve(state, archive, id, wanted, &mut read_table).map_err(|e| e.message)
}

/// A pet's or wing's template id and its (record, level) in `path` of `tables`, for the examples of changed rows.
fn template_in(wanted: &Wanted, tables: &Tables, path: &str) -> String {
    let id = match wanted {
        Wanted::Look {
            look: ItemLook::Pet { model },
            ..
        } => FIRST_PET + model,
        Wanted::Look {
            look: ItemLook::Wing { monster, .. },
            ..
        } => *monster,
        _ => return String::new(),
    };
    let Some(Ok(Some(doc))) = tables.get(path) else {
        return format!("template {id}: no {path}");
    };
    format!(
        "template {id} in {path}: {:?}",
        monster_model(&doc.schema, &doc.root, id).map_err(|e| e.to_string())
    )
}

/// How many rows a list has, the parts of those that draw, and per reason how many do not and one of them.
type Rows = (usize, Vec<Vec<Part>>, BTreeMap<String, (usize, String)>);

/// Every row of the list `list` of the table `path` of the open client `id`: how many there are, how many draw (each
/// mesh read by its reader), and the reasons of the others with how many rows each and one of them. `Err`: the client
/// has no such table. Rows that Episode 8's DBMonsterData, read first, draws otherwise than `Monster.SData` are printed by
/// kind, with a few examples.
fn rows_of(
    state: &AppState,
    archive: &Arc<OpenArchive>,
    id: u64,
    path: &str,
    list: &str,
) -> Result<Rows, String> {
    let entry = (0..archive.pack.entries().len())
        .find(|&i| {
            let name = archive.pack.display_name(i);
            name.rsplit('\\')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(path))
        })
        .ok_or_else(|| format!("no {path}"))?;
    eprintln!("{}:", archive.pack.display_name(entry));
    let table = block_on(open_table(state, id, entry)).unwrap().table_id;
    let list = vec![Step::Field(list.to_owned())];
    let count = with_doc(state, table, |d| {
        Ok((0..)
            .take_while(|&i| d.session.row(&list, i).is_some())
            .count())
    })
    .unwrap();
    let mut tables = Tables::new();
    let mut meshes: HashMap<String, Result<(), String>> = HashMap::new();
    let (mut drawn, mut refused, mut changed) = (Vec::new(), BTreeMap::new(), BTreeMap::new());
    for row in 0..count {
        let (_, asked, _) = wanted(state, table, &list, row, &[]).unwrap();
        let asked = asked.map_err(|why| format!("Not drawn: {why}."));
        let target = asked
            .clone()
            .and_then(|w| resolved(state, archive, id, &w, &mut tables, false));
        // Only a pet's or a wing's template comes from the monster table.
        let templated = |w: &Wanted| {
            matches!(
                w,
                Wanted::Look {
                    look: ItemLook::Pet { .. } | ItemLook::Wing { .. },
                    ..
                }
            )
        };
        if let Some(w) = asked.as_ref().ok().filter(|w| templated(w)) {
            let old = resolved(state, archive, id, w, &mut tables, true).map(|t| t.parts);
            let now = target
                .as_ref()
                .map(|t| t.parts.clone())
                .map_err(Clone::clone);
            if old != now {
                let kind = match (&old, &now) {
                    (Ok(_), Ok(_)) => "another model",
                    (Err(_), Ok(_)) => "drawn now, refused before",
                    (Ok(_), Err(_)) => "refused now, drawn before",
                    _ => "refused for another reason",
                };
                let seen = changed.entry(kind).or_insert(0);
                *seen += 1;
                if *seen <= 3 {
                    let meshes = |r: &Result<Vec<Part>, String>| match r {
                        Ok(parts) => {
                            format!("{:?}", parts.iter().map(|p| &p.mesh).collect::<Vec<_>>())
                        }
                        Err(why) => why.clone(),
                    };
                    eprintln!(
                        "    row {row} {w:?}\n      now {}; {}\n      before {}; {}",
                        meshes(&now),
                        template_in(w, &tables, EP8_MONSTERS),
                        meshes(&old),
                        template_in(w, &tables, MONSTERS)
                    );
                }
            }
        }
        let result = target.and_then(|t| {
            for part in &t.parts {
                let mesh = || {
                    let at = find(&archive.pack, &encode_ansi(&part.mesh).unwrap()).unwrap();
                    let opened = read(state, archive, id, at, part.reader, 0);
                    opened.map(drop).map_err(|e| e.message)
                };
                let done = meshes.entry(part.mesh.clone()).or_insert_with(mesh);
                done.clone()
                    .map_err(|e| format!("Not drawn: {} does not read: {e}", part.mesh))?;
            }
            Ok(t.parts)
        });
        match result {
            Ok(parts) => drawn.push(parts),
            Err(why) => {
                let seen = refused
                    .entry(kind_of(&why))
                    .or_insert_with(|| (0, format!("row {row}: {why}")));
                seen.0 += 1;
            }
        }
    }
    for (kind, n) in &changed {
        eprintln!("  {n} x changed by reading DBMonsterData first: {kind}");
    }
    Ok((count, drawn, refused))
}

/// Each sample's item and monster rows: drawn from its archive (a mesh that exists and reads with the studio's reader),
/// or listed with the reason; the counts are printed for the report. The first drawn row of each list opens as one
/// model viewer document. Nothing is written beside a client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_item_and_monster_row_of_each_sample_draws_from_its_own_archive_or_says_why() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let id = open(&state, &samples.join(name).join("data.sah"))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let mut found = std::collections::BTreeSet::new();
        for (path, list) in LISTS {
            let (count, drawn, refused) = match rows_of(&state, &archive, id, path, list) {
                Ok(rows) => rows,
                Err(why) => {
                    eprintln!("{name} {path}: {why}");
                    continue;
                }
            };
            eprintln!(
                "{name} {path}: {count} rows, {} drawn, {} not drawn",
                drawn.len(),
                count - drawn.len()
            );
            for (kind, (n, example)) in &refused {
                eprintln!("  {n} x {kind}\n      e.g. {example}");
            }
            assert!(!drawn.is_empty(), "{name} {path}: no row draws");
            found.insert(list);
            let info = open_parts(&state, id, &drawn[0]).unwrap();
            assert!(!info.meshes.is_empty(), "{name} {path}");
            state.models().remove(&info.model_id);
        }
        assert_eq!(found.len(), 2, "{name}: an item table and a monster table");
    }
    assert_eq!(listing(&samples), before);
}

/// What one client's armour, costume and cloak rows gave: per table and kind, how many rows, how many drew, and per
/// reason how many were refused with one of them.
type Worn = BTreeMap<(String, &'static str), (usize, usize, BTreeMap<String, (usize, String)>)>;

/// Every armour, costume and cloak row of each sample's item tables, drawn on a whole character, its
/// first body (`Body::for_item`), as the game draws one: every part read by its reader, or refused naming the part
/// it misses. Counts per client and kind are printed and pinned. The first row of each kind that draws opens, and is
/// posed by its body's idle clip. Nothing is written beside a client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_armour_costume_and_cloak_row_draws_on_its_first_body_or_names_its_missing_part() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let profile = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.profile = Some(profile.path().to_path_buf());
    let mut counts = BTreeMap::new();
    for name in ["EP4", "EP5", "EP6", "EP8"] {
        let id = open(&state, &samples.join(name).join("data.sah"))
            .unwrap()
            .id;
        let archive = state.archive(id).unwrap();
        let worn = worn_rows(&state, &archive, id);
        for ((table, kind), (rows, drawn, refused)) in &worn {
            eprintln!("{name} {table} {kind}: {rows} rows, {drawn} drawn");
            for (why, (n, example)) in refused {
                eprintln!("  {n} x {why}\n      e.g. {example}");
                // Each refusal names the part it misses.
                assert!(
                    [
                        ".MLT has no mesh for",
                        "is not in this client",
                        "has no record"
                    ]
                    .iter()
                    .any(|w| why.contains(w)),
                    "{name} {table} {kind}: {example}"
                );
            }
            counts.insert((name, table.clone(), *kind), (*rows, *drawn));
        }
        // Costume and cloak rows draw on each client that has them.
        for kind in ["armour", "costume", "cloak"] {
            let of_kind = worn.iter().filter(|((_, k), _)| *k == kind);
            let (rows, drawn) = of_kind.fold((0, 0), |(r, d), (_, (rows, drawn, _))| {
                (r + rows, d + drawn)
            });
            assert!(
                rows == 0 || drawn > 0,
                "{name}: no {kind} row draws of {rows}"
            );
        }
    }
    // The first run's counts (2026-12-12), per client, table and kind: rows, then those drawn. Episodes 4 and 5 have no
    // costume rows. Every refusal named above is the row's own part, or a costume without its record, for which the
    // game draws no body.
    let pinned = [
        ("EP4", "Item.SData", "armour", 2982, 2961),
        ("EP4", "Item.SData", "cloak", 510, 510),
        ("EP5", "Item.SData", "armour", 2982, 2982),
        ("EP5", "Item.SData", "cloak", 510, 510),
        ("EP6", "Item.SData", "armour", 6993, 6993),
        ("EP6", "Item.SData", "cloak", 510, 510),
        ("EP6", "Item.SData", "costume", 255, 249),
        ("EP8", "DBItemData.SData", "armour", 7395, 7307),
        ("EP8", "DBItemData.SData", "cloak", 510, 510),
        ("EP8", "DBItemData.SData", "costume", 510, 255),
        ("EP8", "Item.SData", "armour", 7395, 7395),
        ("EP8", "Item.SData", "cloak", 510, 510),
        ("EP8", "Item.SData", "costume", 255, 39),
    ];
    let seen: Vec<_> = counts
        .iter()
        .map(|((name, table, kind), (rows, drawn))| (*name, table.as_str(), *kind, *rows, *drawn))
        .collect();
    assert_eq!(seen, pinned);
    assert_eq!(listing(&samples), before);
}

/// [`every_armour_costume_and_cloak_row_draws_on_its_first_body_or_names_its_missing_part`] on the open client `id`.
fn worn_rows(state: &AppState, archive: &Arc<OpenArchive>, id: u64) -> Worn {
    let mut out = Worn::new();
    let mut tables = Tables::new();
    let mut meshes: HashMap<String, Result<(), String>> = HashMap::new();
    for (path, list) in [LISTS[0], LISTS[2]] {
        let Some(entry) = (0..archive.pack.entries().len()).find(|&i| {
            let name = archive.pack.display_name(i);
            name.rsplit('\\')
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case(path))
        }) else {
            continue;
        };
        let table = block_on(open_table(state, id, entry)).unwrap().table_id;
        let list = vec![Step::Field(list.to_owned())];
        let count = with_doc(state, table, |d| {
            Ok((0..)
                .take_while(|&i| d.session.row(&list, i).is_some())
                .count())
        })
        .unwrap();
        let mut first: BTreeMap<&str, ClientTarget> = BTreeMap::new();
        for row in 0..count {
            let Ok(asked) = wanted(state, table, &list, row, &[]).unwrap().1 else {
                continue;
            };
            let kind = match &asked {
                Wanted::Look {
                    look: ItemLook::Armour { .. },
                    ..
                } => "armour",
                Wanted::Look {
                    look: ItemLook::Costume { .. },
                    ..
                } => "costume",
                Wanted::Look {
                    look: ItemLook::Cloak { .. },
                    ..
                } => "cloak",
                _ => continue,
            };
            let result = resolved(state, archive, id, &asked, &mut tables, false).and_then(|t| {
                for part in &t.parts {
                    let mesh = || {
                        let at = find(&archive.pack, &encode_ansi(&part.mesh).unwrap()).unwrap();
                        read(state, archive, id, at, part.reader, 0)
                            .map(drop)
                            .map_err(|e| e.message)
                    };
                    let done = meshes.entry(part.mesh.clone()).or_insert_with(mesh);
                    done.clone()
                        .map_err(|e| format!("Not drawn: {} does not read: {e}", part.mesh))?;
                }
                Ok(t)
            });
            let seen = out.entry((path.to_owned(), kind)).or_default();
            seen.0 += 1;
            match result {
                Ok(t) => {
                    seen.1 += 1;
                    first.entry(kind).or_insert(t);
                }
                Err(why) => {
                    let n = seen
                        .2
                        .entry(kind_of(&why))
                        .or_insert_with(|| (0, format!("row {row}: {why}")));
                    n.0 += 1;
                }
            }
        }
        // The first of each kind opens; posed by its body's idle clip (a cloak stands as stored).
        for t in first.values() {
            let info = open_parts(state, id, &t.parts).unwrap();
            assert!(!info.meshes.is_empty(), "{}", t.title);
            if let Some(idle) = t.clips.first() {
                pose_parts(state, info.model_id, id, &t.parts, idle, 0.0, t.worn).unwrap();
            }
            state.models().remove(&info.model_id);
        }
    }
    out
}
