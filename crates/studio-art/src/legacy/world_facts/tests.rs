//! Made-up maps pinning each rule `real_tests` measures on the samples: where a portal's unmodelled bytes lie per
//! episode, which `objects` rows `read_wld` drops, how portals pair by row (a server-only row past the client's count),
//! when a ladder pairs with certainty, and how NPC rows pair and keep their index.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::world::svmap::{Npc, Portal, ServerMap};

/// A made-up EP4-6 or EP8 dungeon: object models and rows `(model, position)`, portal rows (556 bytes each) and NPCs
/// `(type, id, position, patrol points)`.
fn dungeon(
    episode8: bool,
    models: &[&[u8]],
    objects: &[(i32, [f32; 3])],
    portals: &[Vec<u8>],
    npcs: &[(u32, u32, [f32; 3], u32)],
) -> Vec<u8> {
    let mut b = b"DUN\0".to_vec();
    let u = |b: &mut Vec<u8>, v: u32| b.extend(v.to_le_bytes());
    let f = |b: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|x| b.extend(x.to_le_bytes()));
    b.extend([0; 256]);
    for _ in 0..7 {
        u(&mut b, 0);
        u(&mut b, 0);
    }
    u(&mut b, 0); // MANI names
    u(&mut b, 0); // MANI rows
    b.extend([0; 256]); // effect file
    u(&mut b, 0); // effects
    match episode8 {
        true => (0..3).for_each(|_| u(&mut b, 0)),
        false => b.extend([0; 12]),
    }
    u(&mut b, models.len() as u32);
    for m in models {
        let mut slot = [0u8; 256];
        slot[..m.len()].copy_from_slice(m);
        b.extend(slot);
    }
    u(&mut b, objects.len() as u32);
    for &(model, p) in objects {
        b.extend(model.to_le_bytes());
        f(&mut b, &p);
        f(&mut b, &[0.0, 0.0, 1.0, 0.0, 1.0, 0.0]);
    }
    (0..5).for_each(|_| u(&mut b, 0)); // music names and zones, sound names and zones, sounds
    u(&mut b, 0); // 28-byte records
    u(&mut b, portals.len() as u32);
    portals.iter().for_each(|p| b.extend(p));
    u(&mut b, 0); // spawn records (EP8: the total)
    u(&mut b, 0); // named areas
    u(&mut b, npcs.iter().map(|n| n.3 + 1).sum());
    for &(kind, id, p, patrol) in npcs {
        u(&mut b, kind);
        u(&mut b, id);
        f(&mut b, &p);
        // Bytes 20-23, which the client passes over: a made-up angle, so the reader is seen to take them.
        f(&mut b, &[0.25]);
        u(&mut b, patrol);
        (0..patrol).for_each(|k| f(&mut b, &[k as f32; 3]));
    }
    f(&mut b, &[0.5; 9]);
    f(&mut b, &[10.0, 200.0]);
    b
}

/// A portal row centred on `c` (a box of 2 a side) whose bytes 28..544 are `fill`, then `tail` at 540..544 and the
/// arrival point; `ep8` writes faction and levels at 532-539 over the fill.
fn portal(c: [f32; 3], fill: u8, tail: [u8; 4], ep8: Option<(i32, u16, u16)>) -> Vec<u8> {
    let mut row = Vec::new();
    for v in [c.map(|x| x - 1.0), c.map(|x| x + 1.0)] {
        v.iter().for_each(|x| row.extend(x.to_le_bytes()));
    }
    row.extend(1.5f32.to_le_bytes());
    row.extend(vec![fill; 512]);
    row.extend(tail);
    [7.0f32, 8.0, 9.0]
        .iter()
        .for_each(|x| row.extend(x.to_le_bytes()));
    if let Some((faction, lo, hi)) = ep8 {
        row[532..536].copy_from_slice(&faction.to_le_bytes());
        row[536..538].copy_from_slice(&lo.to_le_bytes());
        row[538..540].copy_from_slice(&hi.to_le_bytes());
    }
    row
}

fn server(
    ladders: &[[f32; 3]],
    portals: &[([f32; 3], u32, u32)],
    npcs: &[(u32, u32, [f32; 3])],
) -> ServerMap {
    ServerMap {
        size: 8,
        walls: vec![0; 8],
        objects: Vec::new(),
        ladders: ladders.to_vec(),
        areas: Vec::new(),
        npcs: (npcs.iter())
            .map(|&(kind, id, p)| Npc {
                kind,
                id,
                points: vec![[p[0], p[1], p[2], 0.0]],
            })
            .collect(),
        portals: (portals.iter())
            .map(|&(at, map, faction)| Portal {
                at,
                faction,
                min_level: 1,
                max_level: 999,
                map,
                to: [7.0, 8.0, 9.0],
            })
            .collect(),
        respawns: Vec::new(),
        named: Vec::new(),
    }
}

#[test]
fn a_portals_unmodelled_bytes_are_read_where_each_episode_keeps_them() {
    // EP4-6: 512 passed-over bytes at 28..540, the map byte at 540, the client's "faction" U16 at 541, byte 543.
    let row = portal([0.0; 3], 0xCD, [92, 17, 0, 0], None);
    let w = wld(&dungeon(false, &[], &[], &[row], &[]), false).unwrap();
    let p = &w.portals[0];
    assert_eq!((p.skipped.len(), p.skipped_zero()), (512, false));
    assert_eq!((p.map_byte, p.u16_541, p.byte_543), (92, 17, 0));
    assert_eq!((p.target(), p.faction(), p.ep8), (92, 17, None));
    // EP8: 504 bytes at 28..532, then the I32 faction, the levels and the I32 map, whose bytes 541-542 are the
    // high part (17 x 256 + 92 = 4444).
    let row = portal(
        [0.0; 3],
        0,
        [92, 17, 0, 0],
        Some((-842_150_451, 52_685, 52_685)),
    );
    let w = wld(&dungeon(true, &[], &[], &[row], &[]), true).unwrap();
    let p = &w.portals[0];
    assert_eq!((p.skipped.len(), p.skipped_zero()), (504, true));
    assert_eq!(p.ep8, Some((-842_150_451, 52_685, 52_685, 4444)));
    assert_eq!(
        (p.target(), p.faction(), p.u16_541),
        (4444, -842_150_451, 17)
    );
}

#[test]
fn only_an_objects_row_whose_model_is_outside_its_list_is_dropped() {
    let objects = [(0, [1.0; 3]), (5, [2.0; 3]), (-1, [3.0; 3]), (1, [4.0; 3])];
    let bytes = dungeon(false, &[b"a.smod", b"b.smod"], &objects, &[], &[]);
    let w = wld(&bytes, false).unwrap();
    assert_eq!(w.objects.len(), 4);
    assert_eq!(w.dropped(), [1, 2]);
    assert_eq!(w.objects_read, 2);
    assert_eq!(read_wld(&bytes, false).unwrap().objects.len(), 2);
}

#[test]
fn portals_pair_by_row_and_a_server_row_past_the_clients_count_is_server_only() {
    let rows = [
        portal([10.0, 0.0, 10.0], 0, [3, 0, 0, 0], None),
        portal([100.0, 0.0, 100.0], 0, [4, 0, 0, 0], None),
        portal([500.0, 0.0, 500.0], 0, [5, 0, 0, 0], None),
    ];
    let w = wld(&dungeon(false, &[], &[], &rows, &[]), false).unwrap();
    let s = server(
        &[],
        &[
            // Row 0 fits: 3 units away (the server's point sits lower than the box centre), same map, faction 2.
            ([10.0, -3.0, 10.0], 3, 2),
            // Row 1 names another map.
            ([100.0, 0.0, 100.0], 9, 0),
            // Row 2 lies 41 units away, past the server's 40.
            ([541.0, 0.0, 500.0], 5, 0),
            // Row 3 exists on the server only.
            ([900.0, 0.0, 900.0], 6, 1),
        ],
        &[],
    );
    let f = portals(&w, &s);
    assert_eq!((f.client, f.server, f.fit, f.server_only), (3, 4, 1, 1));
    assert_eq!(f.differ, [1, 2]);
    // EP4-6's client faction (U16 541) is 0 on every row: only the server rows with faction 0 match it.
    assert_eq!((f.faction_same, f.levels_same), (2, 0));
}

#[test]
fn an_ep8_portal_pairs_by_its_32_bit_map_and_its_faction_and_levels_are_compared() {
    let rows = [
        portal([0.0; 3], 0, 47u32.to_le_bytes(), Some((1, 1, 999))),
        portal(
            [50.0; 3],
            0,
            303u32.to_le_bytes(),
            Some((-842_150_451, 52_685, 52_685)),
        ),
    ];
    let w = wld(&dungeon(true, &[], &[], &rows, &[]), true).unwrap();
    let s = server(&[], &[([0.0; 3], 47, 1), ([50.0; 3], 47, 1)], &[]);
    let f = portals(&w, &s);
    // Row 1's I32 map is 303 (1 x 256 + 47): the split, not the server's 47; its faction and levels are 0xCD fill.
    assert_eq!((f.fit, f.differ.as_slice()), (1, &[1][..]));
    assert_eq!((f.faction_same, f.levels_same), (1, 1));
}

#[test]
fn a_ladder_pairs_with_certainty_only_when_named_a_ladder_and_alone_at_the_servers_point() {
    let models: [&[u8]; 3] = [
        b"L_H2_Ladder.SMOD",
        b"L_A1_Elfsentry00_Ivy.SMOD",
        b"house.smod",
    ];
    let objects = [
        (0, [1.0, 0.0, 1.0]),   // named a ladder, alone on server ladder 0: certain
        (1, [2.0, 0.0, 2.0]),   // ivy, alone on server ladder 1: one to one, not certain
        (0, [3.0, 0.0, 3.0]),   // named a ladder, two rows on server ladder 2: neither
        (0, [3.0, 0.0, 3.005]), // (the second row there)
        (0, [4.0, 0.0, 4.0]),   // named a ladder, no server ladder: named alone
        (2, [5.0, 0.0, 5.0]),   // a house on no ladder
        (9, [6.0, 0.0, 6.0]),   // dropped by read_wld, on server ladder 4
    ];
    let w = wld(&dungeon(false, &models, &objects, &[], &[]), false).unwrap();
    let s = server(
        &[
            [1.0, 0.0, 1.0],
            [2.0, 0.0, 2.0],
            [3.0, 0.0, 3.0],
            [7.0, 0.0, 7.0],
            [6.0, 0.0, 6.0],
        ],
        &[],
        &[],
    );
    let f = ladders(&w, &s);
    assert_eq!((f.server, f.named, f.rows), (5, 4, 7));
    assert_eq!(
        (f.one_to_one, f.certain, f.unmatched, f.named_alone),
        (3, 1, 1, 1)
    );
    // Rows on a server ladder: 0, 1, 2, 3, 6; the house and the lone named row lie on none.
    assert_eq!(f.on_ladder, 5);
    assert_eq!(
        f.models,
        [
            &b"L_H2_Ladder.SMOD"[..],
            b"L_A1_Elfsentry00_Ivy.SMOD",
            b"(dropped)"
        ]
    );
    assert!(
        ladder_model(b"GuardTower_Ladder_New.SMOD")
            && ladder_model(b"f_v_guardtower01_LADDER.smod")
    );
    assert!(!ladder_model(b"stone_boundary1f.smod"));
}

#[test]
fn a_row_within_reach_of_two_server_ladders_pairs_with_neither() {
    // One ladder-named row with two server ladders 0.008 apart, both within 0.01 of it: each ladder has exactly one row
    // near, but that row also lies on the other ladder, so neither pair is one to one, nor certain.
    let w = wld(
        &dungeon(
            false,
            &[b"L_H2_Ladder.SMOD"],
            &[(0, [1.0, 0.0, 1.0])],
            &[],
            &[],
        ),
        false,
    )
    .unwrap();
    let s = server(&[[1.0, 0.0, 1.004], [1.0, 0.0, 0.996]], &[], &[]);
    let f = ladders(&w, &s);
    assert_eq!((f.server, f.on_ladder, f.unmatched), (2, 1, 0));
    assert_eq!((f.one_to_one, f.certain), (0, 0));
}

#[test]
fn npc_rows_pair_by_type_id_and_place_and_their_index_is_counted() {
    let client = [
        (1, 10, [0.0; 3], 2),         // clear, index 0 = server 0
        (1, 11, [10.0, 0.0, 0.0], 0), // clear with server 2: another index
        (2, 5, [20.0, 0.0, 0.0], 0),  // two server rows near: unsure
        (3, 7, [30.0, 0.0, 0.0], 0),  // none: client only
    ];
    let w = wld(&dungeon(true, &[], &[], &[], &client), true).unwrap();
    assert_eq!(w.npcs[0].3, 0.25f32.to_le_bytes(), "bytes 20-23 read");
    assert_eq!(w.npcs[0].4, 2, "patrol points counted");
    let s = server(
        &[],
        &[],
        &[
            (1, 10, [0.5, 0.0, 0.0]),
            (2, 5, [20.0, 0.0, 1.0]),
            (1, 11, [10.0, 0.0, 1.9]),
            (2, 5, [20.0, 0.0, -1.0]),
            (4, 4, [0.0; 3]),
        ],
    );
    let f = npcs(&w, &s);
    assert_eq!(
        (f.client, f.server, f.clear, f.unsure, f.client_only),
        (4, 5, 2, 1, 1)
    );
    assert_eq!((f.same_index, f.same_order), (1, false));
    let same = server(
        &[],
        &[],
        &[
            (1, 10, [0.0; 3]),
            (1, 11, [10.0, 0.0, 0.0]),
            (2, 5, [20.0, 0.0, 0.0]),
            (3, 7, [30.0, 0.0, 0.0]),
        ],
    );
    assert!(npcs(&w, &same).same_order);
}
