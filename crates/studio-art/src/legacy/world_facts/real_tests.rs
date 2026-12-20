//! Real (`STUDIO_LEGACY_SAMPLES`): the facts on four real clients (Episodes 4, 5, 6 and 8), each `world\<n>.wld` and
//! `world\<n>.svmap` read from its `data.saf` into memory by the client's own rule, nothing written. The counts are
//! printed and pinned. Ignored unless asked for
//! (`--ignored`); unset, it fails.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::Path;

use super::super::real_tests::{CLIENTS, listing, samples};
use super::*;
use crate::file_name::decode_ansi;
use crate::sah::{Saf, Sah};
use crate::world::svmap;

/// The message ids the client names maps 0..85 by (EP6.4 004EDC10, jump table 004EE5C8); 0 prints the number.
const MAP_NAME_IDS: [u32; 86] = [
    0x13cc, 0x13cd, 0x13ce, 0x13cf, 0x13cf, 0x13d0, 0x13d0, 0x13d1, 0x13d1, 0x13e8, 0x13e8, 0x13e8,
    0x13e9, 0x13e9, 0x13e9, 0x13ea, 0x13ea, 0x13ea, 0x13d2, 0x13eb, 0x13ec, 0x13ed, 0x13ed, 0x13ee,
    0x13ee, 0x13ef, 0x13f0, 0x13f0, 0x13f1, 0x13f2, 0x13f3, 0x13f4, 0x13f5, 0x13f6, 0x13f7, 0x13f8,
    0x13f9, 0x1534, 0x1535, 0x1536, 0x1536, 0x1537, 0x152b, 0x14ff, 0x1500, 0x1502, 0x1503, 0x1504,
    0x151d, 0x151d, 0x151e, 0x151f, 0x151f, 0x1520, 0x1520, 0x1521, 0x1521, 0x1522, 0x1523, 0x1524,
    0x1525, 0x1526, 0x1527, 0x1528, 0x1538, 0x1539, 0x1539, 0x153a, 0x1531, 0x1532, 0x1533, 0x153b,
    0x153c, 0x15ac, 0x15ad, 0x15a4, 0x15a5, 0x15a6, 0x15a7, 0x15a8, 0, 0x15a9, 0x13d0, 0x13d0,
    0x13d1, 0x13d1,
];

/// The tables a client names maps, monsters and NPCs by, as `<folder>\<file>` below `data`.
const NAME_TABLES: [&str; 5] = [
    "sysmsg-uni.txt",
    r"monster\monster.sdata",
    r"binarysdata\dbmonsterdata.sdata",
    r"npc\npcquest.sdata",
    r"binarysdata\npcquest.sdata",
];

/// One client's facts. Portal, ladder and NPC pairs are over the maps with both a `.wld` and a `.svmap`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Facts {
    /// Numbered `world\<n>.wld` read by the client's rule, and refused.
    wld: usize,
    refused: usize,
    /// `world\<n>.svmap` read, and of them with a `.wld` of the same number.
    svmap: usize,
    paired: usize,
    /// Every `objects` row, those `read_wld` drops, those whose model is named a ladder.
    objects: usize,
    dropped: usize,
    named: usize,
    /// Portal rows; with every passed-over byte 0; whose passed-over bytes start with a text; whose passed-over bytes
    /// after their first NUL are all 0; with bytes 541-542 not 0; with byte 543 not 0; EP8 with faction and levels
    /// (532-539) all 0xCD.
    portal_rows: usize,
    skipped_zero: usize,
    skipped_text: usize,
    tail_zero: usize,
    u16_541_set: usize,
    byte_543_set: usize,
    cd_fill: usize,
    /// NPC rows and those with patrol points.
    npcs: usize,
    patrolled: usize,
    /// Portals: rows on each side, rows that fit, rows past the client's count (and maps with any), rows whose faction
    /// is the server's, EP8 rows whose levels are the server's.
    client_portals: usize,
    server_portals: usize,
    portals_fit: usize,
    server_only_portals: usize,
    server_only_maps: usize,
    faction_same: usize,
    levels_same: usize,
    /// Ladders: client `objects` rows of the paired maps, server ladders, rows on one, one-to-one, certain, server ladders with no row, named rows on none.
    paired_objects: usize,
    server_ladders: usize,
    rows_on_ladders: usize,
    one_to_one: usize,
    certain: usize,
    unmatched_ladders: usize,
    named_alone: usize,
    /// NPCs: rows on each side, clear pairs, of them at the same index, client only, unsure, maps in the same order,
    /// maps whose server has NPCs and whose client has none.
    client_npcs: usize,
    server_npcs: usize,
    clear: usize,
    same_index: usize,
    client_only: usize,
    unsure: usize,
    same_order_maps: usize,
    server_npcs_only_maps: usize,
    /// Map names 0..85 whose message the client's `sysmsg-uni.txt` holds.
    map_names: usize,
}

/// What the report lists by name, value or map number, per client (M1 of `be2a-review.md`).
#[derive(Debug, Default, PartialEq, Eq)]
struct Lists {
    /// NPC bytes 20-23 read as an F32: rows 0; rows within -2pi..2pi (an angle in radians); the smallest and largest
    /// value. Of the clear pairs, rows whose value is the server's first point's angle to the bit, and within
    /// 0.001.
    npc_word_zero: usize,
    npc_word_angle: usize,
    npc_word_range: (String, String),
    npc_angle_same: usize,
    npc_angle_near: usize,
    /// Portal rows whose passed-over bytes start with a NUL and are not all 0.
    lead_nul: usize,
    /// The non-zero values of bytes 541-542.
    u16_541: Vec<u16>,
    /// EP8 faction values and (lowest, highest) level ranges outside the 0xCD fill, and rows with both levels 0.
    factions: Vec<i32>,
    lowest: (u16, u16),
    highest: (u16, u16),
    levels_zero: usize,
    /// Every model named a ladder.
    ladder_names: Vec<String>,
    /// Paired maps with the same portal count; rows on both sides that do not fit `(map, row)`; maps with server-only
    /// rows; maps with client-only rows `(map, rows)`.
    same_count_maps: usize,
    differ: Vec<(u32, usize)>,
    server_only_maps: Vec<u32>,
    client_only_maps: Vec<(u32, usize)>,
    /// EP8 paired rows whose faction or levels are not the server's: with the 0xCD fill, and otherwise.
    paired_cd: usize,
    paired_other: usize,
    /// The models a server ladder lies on; maps with a one-to-one row not named a ladder; maps with a named row on no
    /// ladder; maps with a server ladder on no row.
    ladder_models: Vec<String>,
    unnamed_maps: Vec<u32>,
    named_alone_maps: Vec<u32>,
    unmatched_maps: Vec<u32>,
    /// Maps whose server has NPCs and whose client has none.
    npc_server_only_maps: Vec<u32>,
}

fn push<T: Ord>(list: &mut Vec<T>, value: T) {
    if let Err(at) = list.binary_search(&value) {
        list.insert(at, value);
    }
}

fn text(name: &[u8]) -> String {
    String::from_utf8_lossy(name).into_owned()
}

fn list_wld(l: &mut Lists, w: &Wld) {
    for n in &w.npcs {
        let v = f32::from_le_bytes(n.3);
        l.npc_word_zero += usize::from(n.3 == [0; 4]);
        l.npc_word_angle += usize::from(v.abs() <= std::f32::consts::TAU);
        let (lo, hi) = &mut l.npc_word_range;
        if lo.is_empty() || v < lo.parse::<f32>().unwrap() {
            *lo = v.to_string();
        }
        if hi.is_empty() || v > hi.parse::<f32>().unwrap() {
            *hi = v.to_string();
        }
    }
    for p in &w.portals {
        l.lead_nul += usize::from(p.skipped[0] == 0 && !p.skipped_zero());
        if p.u16_541 != 0 {
            push(&mut l.u16_541, p.u16_541);
        }
        if let Some((faction, lo, hi, _)) = p.ep8.filter(|e| e.0 != -842_150_451) {
            push(&mut l.factions, faction);
            if l.factions.len() == 1 && l.lowest == (0, 0) && l.highest == (0, 0) {
                (l.lowest, l.highest) = ((lo, lo), (hi, hi));
            }
            l.lowest = (l.lowest.0.min(lo), l.lowest.1.max(lo));
            l.highest = (l.highest.0.min(hi), l.highest.1.max(hi));
            l.levels_zero += usize::from(lo == 0 && hi == 0);
        }
    }
    for i in 0..w.objects.len() {
        if let Some(m) = w.model(i).filter(|m| ladder_model(m)) {
            push(&mut l.ladder_names, text(m));
        }
    }
}

fn list_pair(l: &mut Lists, n: u32, w: &Wld, s: &svmap::ServerMap) {
    let p = portals(w, s);
    l.same_count_maps += usize::from(p.client == p.server);
    l.differ.extend(p.differ.iter().map(|&row| (n, row)));
    if p.server_only > 0 {
        l.server_only_maps.push(n);
    }
    if p.client > p.server {
        l.client_only_maps.push((n, p.client - p.server));
    }
    for (cp, sp) in w.portals.iter().zip(&s.portals) {
        if let Some((faction, lo, hi, _)) = cp.ep8 {
            let same = i64::from(faction) == i64::from(sp.faction)
                && (lo, hi) == (sp.min_level, sp.max_level);
            l.paired_cd += usize::from(!same && faction == -842_150_451);
            l.paired_other += usize::from(!same && faction != -842_150_451);
        }
    }
    for &(kind, id, at, word, _) in &w.npcs {
        let near: Vec<&svmap::Npc> = (s.npcs.iter())
            .filter(|n| (n.kind, n.id) == (kind, id))
            .filter(|n| {
                (n.points.first()).is_some_and(|p| distance([p[0], p[1], p[2]], at) <= NPC_NEAR)
            })
            .collect();
        if let [n] = near.as_slice() {
            let (mine, theirs) = (f32::from_le_bytes(word), n.points[0][3]);
            l.npc_angle_same += usize::from(mine.to_bits() == theirs.to_bits());
            l.npc_angle_near += usize::from((mine - theirs).abs() < 0.001);
        }
    }
    let f = ladders(w, s);
    f.models
        .iter()
        .for_each(|m| push(&mut l.ladder_models, text(m)));
    for (yes, list) in [
        (f.one_to_one > f.certain, &mut l.unnamed_maps),
        (f.named_alone > 0, &mut l.named_alone_maps),
        (f.unmatched > 0, &mut l.unmatched_maps),
        (
            w.npcs.is_empty() && !s.npcs.is_empty(),
            &mut l.npc_server_only_maps,
        ),
    ] {
        if yes {
            list.push(n);
        }
    }
}

/// `<n>` of `...world\<n>.<ext>`.
fn number(path: &str, ext: &str) -> Option<u32> {
    let stem = path.to_ascii_lowercase();
    let stem = stem.strip_suffix(ext)?;
    let (folder, name) = stem.rsplit_once('\\')?;
    (folder == "world" || folder.ends_with("\\world"))
        .then(|| name.parse().ok())
        .flatten()
}

/// The ids `sysmsg-uni.txt` numbers (UTF-16LE after two bytes,
/// a line's leading digits).
fn message_ids(bytes: &[u8]) -> Vec<u32> {
    let units: Vec<u16> = (bytes[2..].as_chunks::<2>().0.iter())
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    (String::from_utf16_lossy(&units).lines())
        .filter_map(|l| {
            let digits: String = (l.trim_start_matches([' ', '\t']).chars())
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse().ok()
        })
        .collect()
}

fn add_wld(f: &mut Facts, w: &Wld) {
    f.objects += w.objects.len();
    f.dropped += w.dropped().len();
    assert_eq!(w.objects.len() - w.dropped().len(), w.objects_read);
    f.named += (0..w.objects.len())
        .filter(|&i| w.model(i).is_some_and(ladder_model))
        .count();
    for p in &w.portals {
        f.portal_rows += 1;
        f.skipped_zero += usize::from(p.skipped_zero());
        f.skipped_text += usize::from(p.skipped[0] != 0);
        let nul = p
            .skipped
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(p.skipped.len());
        f.tail_zero += usize::from(p.skipped[nul..].iter().all(|&b| b == 0));
        f.u16_541_set += usize::from(p.u16_541 != 0);
        f.byte_543_set += usize::from(p.byte_543 != 0);
        f.cd_fill += usize::from(matches!(p.ep8, Some((-842_150_451, 0xCDCD, 0xCDCD, _))));
    }
    f.npcs += w.npcs.len();
    f.patrolled += w.npcs.iter().filter(|n| n.4 > 0).count();
}

fn add_pair(f: &mut Facts, w: &Wld, s: &svmap::ServerMap) {
    f.paired += 1;
    let p = portals(w, s);
    f.client_portals += p.client;
    f.server_portals += p.server;
    f.portals_fit += p.fit;
    f.server_only_portals += p.server_only;
    f.server_only_maps += usize::from(p.server_only > 0);
    f.faction_same += p.faction_same;
    f.levels_same += p.levels_same;
    let l = ladders(w, s);
    f.paired_objects += l.rows;
    f.server_ladders += l.server;
    f.rows_on_ladders += l.on_ladder;
    f.one_to_one += l.one_to_one;
    f.certain += l.certain;
    f.unmatched_ladders += l.unmatched;
    f.named_alone += l.named_alone;
    let n = npcs(w, s);
    f.client_npcs += n.client;
    f.server_npcs += n.server;
    f.clear += n.clear;
    f.same_index += n.same_index;
    f.client_only += n.client_only;
    f.unsure += n.unsure;
    f.same_order_maps += usize::from(n.same_order);
    f.server_npcs_only_maps += usize::from(n.client == 0 && n.server > 0);
}

/// One client's facts, and the name tables it holds.
fn run(dir: &Path) -> (Facts, Vec<&'static str>, Lists) {
    let index = Sah::read(&dir.join("data.sah")).unwrap();
    let saf = Saf::open(&dir.join("data.saf")).unwrap();
    let episode8 = index.version == 1;
    let (mut f, mut tables, mut l) = (Facts::default(), Vec::new(), Lists::default());
    let (mut wlds, mut svmaps) = (BTreeMap::new(), BTreeMap::new());
    for (path, entry) in index.files() {
        let path = decode_ansi(&path);
        let lower = path.to_ascii_lowercase();
        let bytes = || saf.read(entry.offset, entry.size).unwrap();
        if let Some(n) = number(&path, ".wld") {
            match wld(&bytes(), episode8) {
                Ok(w) => {
                    wlds.insert(n, w);
                }
                Err(_) => f.refused += 1,
            }
        } else if let Some(n) = number(&path, ".svmap") {
            svmaps.insert(n, svmap::read(&bytes()).unwrap());
        }
        let below = lower.strip_prefix(r"data\").unwrap_or(&lower);
        if let Some(t) = NAME_TABLES.iter().find(|t| **t == below) {
            tables.push(*t);
            if *t == "sysmsg-uni.txt" {
                let ids = message_ids(&bytes());
                f.map_names = (MAP_NAME_IDS.iter())
                    .filter(|&&id| id != 0 && ids.contains(&id))
                    .count();
            }
        }
    }
    (f.wld, f.svmap) = (wlds.len(), svmaps.len());
    for w in wlds.values() {
        add_wld(&mut f, w);
        list_wld(&mut l, w);
    }
    for (n, s) in &svmaps {
        if let Some(w) = wlds.get(n) {
            add_pair(&mut f, w, s);
            list_pair(&mut l, *n, w, s);
        }
    }
    tables.sort_unstable();
    (f, tables, l)
}

#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_four_clients_maps_and_their_server_copies_hold_the_measured_facts() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let got: Vec<(Facts, Vec<&str>, Lists)> = std::thread::scope(|s| {
        let runs: Vec<_> = (CLIENTS.map(|name| samples.join(name)).into_iter())
            .map(|dir| s.spawn(move || run(&dir)))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    for (name, (f, tables, l)) in CLIENTS.iter().zip(&got) {
        println!("{name}: {f:#?}\n{name}: name tables {tables:?}\n{name}: {l:?}");
    }
    let (expected, lists) = (expected(), lists());
    for (k, (f, tables, l)) in got.iter().enumerate() {
        assert_eq!(f, &expected[k].0, "{}", CLIENTS[k]);
        assert_eq!(tables, &expected[k].1, "{}", CLIENTS[k]);
        assert_eq!(l, &lists[k], "{}", CLIENTS[k]);
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing is written beside a client"
    );
}

/// The counts of the first run (2026-12-13), per client.
fn expected() -> [(Facts, Vec<&'static str>); 4] {
    let old = vec![
        "monster\\monster.sdata",
        "npc\\npcquest.sdata",
        "sysmsg-uni.txt",
    ];
    let ep4_5 = |wld, portal_rows, skipped_text, npcs, patrolled, map_names| Facts {
        wld,
        objects: 77,
        named: 52,
        portal_rows,
        skipped_text,
        npcs,
        patrolled,
        map_names,
        ..Facts::default()
    };
    [
        (ep4_5(74, 254, 196, 2022, 454, 63), old.clone()),
        (ep4_5(85, 303, 237, 2665, 518, 77), old.clone()),
        (
            Facts {
                wld: 96,
                svmap: 56,
                paired: 56,
                objects: 79,
                named: 54,
                portal_rows: 336,
                skipped_text: 272,
                npcs: 3229,
                patrolled: 541,
                client_portals: 210,
                server_portals: 204,
                portals_fit: 192,
                server_only_portals: 7,
                server_only_maps: 7,
                faction_same: 17,
                paired_objects: 59,
                server_ladders: 57,
                rows_on_ladders: 55,
                one_to_one: 55,
                certain: 30,
                unmatched_ladders: 2,
                named_alone: 4,
                client_npcs: 3203,
                server_npcs: 3146,
                clear: 3049,
                same_index: 2624,
                client_only: 115,
                unsure: 39,
                same_order_maps: 38,
                map_names: 85,
                ..Facts::default()
            },
            old,
        ),
        (
            Facts {
                wld: 138,
                refused: 2,
                svmap: 98,
                paired: 96,
                objects: 79,
                named: 54,
                portal_rows: 415,
                skipped_zero: 19,
                skipped_text: 340,
                tail_zero: 74,
                u16_541_set: 11,
                cd_fill: 113,
                npcs: 3820,
                patrolled: 509,
                client_portals: 272,
                server_portals: 280,
                portals_fit: 263,
                server_only_portals: 8,
                server_only_maps: 2,
                faction_same: 189,
                levels_same: 181,
                paired_objects: 59,
                server_ladders: 61,
                rows_on_ladders: 59,
                one_to_one: 59,
                certain: 34,
                unmatched_ladders: 2,
                client_npcs: 3803,
                server_npcs: 3696,
                clear: 3269,
                same_index: 2177,
                client_only: 500,
                unsure: 34,
                same_order_maps: 63,
                server_npcs_only_maps: 11,
                map_names: 85,
                ..Facts::default()
            },
            vec![
                "binarysdata\\dbmonsterdata.sdata",
                "binarysdata\\npcquest.sdata",
                "monster\\monster.sdata",
                "npc\\npcquest.sdata",
                "sysmsg-uni.txt",
            ],
        ),
    ]
}

/// The lists of the first run (2026-12-14), per client.
fn lists() -> [Lists; 4] {
    let names = || {
        [
            "A2_LightH_Ladder.SMOD",
            "F_V_Guardtower01_ladder.SMOD",
            "GuardTower_Ladder_New.SMOD",
            "L_A2_Dun1_ladder.SMOD",
            "L_H2_Ladder.SMOD",
            "b1_checkpoint_Ladder.SMOD",
        ]
        .map(String::from)
        .to_vec()
    };
    let on_ladders = || {
        [
            "A2_LightH_Ladder.SMOD",
            "GuardTower_Ladder_New.SMOD",
            "L_A1_Elfsentry00_Ivy.SMOD",
            "L_H2_Ladder.SMOD",
            "b1_checkpoint_Ladder.SMOD",
            "stone_boundary1f.smod",
            "stone_boundary2f.smod",
        ]
        .map(String::from)
        .to_vec()
    };
    let range = || ("0".to_owned(), "7.365287".to_owned());
    let old = |zero, angle, lead_nul| Lists {
        npc_word_zero: zero,
        npc_word_angle: angle,
        npc_word_range: range(),
        lead_nul,
        ladder_names: names(),
        ..Lists::default()
    };
    [
        old(306, 2020, 58),
        old(411, 2663, 66),
        Lists {
            npc_angle_same: 2832,
            npc_angle_near: 3049,
            same_count_maps: 44,
            differ: vec![(36, 3), (59, 0), (61, 0), (104, 0), (104, 1)],
            server_only_maps: vec![1, 2, 19, 20, 28, 29, 59],
            client_only_maps: vec![(35, 1), (42, 1), (46, 1), (75, 5), (76, 5)],
            ladder_models: on_ladders(),
            unnamed_maps: vec![1, 18, 19, 28, 102, 105, 108],
            named_alone_maps: vec![2, 42],
            unmatched_maps: vec![2],
            ..old(415, 3227, 64)
        },
        Lists {
            npc_angle_same: 3031,
            npc_angle_near: 3269,
            u16_541: vec![1, 2, 17],
            factions: vec![
                0, 1, 2, 1001, 1002, 1003, 1004, 1005, 1006, 1007, 1008, 1009, 1010, 1011, 1012,
                1060, 1061,
            ],
            lowest: (0, 71),
            highest: (0, 999),
            levels_zero: 2,
            same_count_maps: 94,
            differ: vec![
                (0, 11),
                (0, 12),
                (36, 4),
                (135, 0),
                (135, 1),
                (136, 0),
                (136, 1),
                (137, 0),
                (137, 1),
            ],
            server_only_maps: vec![1, 2],
            paired_cd: 81,
            paired_other: 10,
            ladder_models: on_ladders(),
            unnamed_maps: vec![1, 18, 19, 28, 102, 105, 108],
            unmatched_maps: vec![155],
            npc_server_only_maps: vec![9, 127, 128, 129, 130, 135, 136, 137, 138, 140, 141],
            ..old(426, 3818, 56)
        },
    ]
}
