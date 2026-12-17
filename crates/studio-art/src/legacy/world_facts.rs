//! Facts of an old client's `.wld` and the `.svmap` copies it ships, measured read only on real
//! samples (`real_tests`) and pinned on made-up maps (`tests`). Test code only: it decides nothing for the studio.
//!
//! - **Portals** pair by row (the client sends the row number): a row fits when the server's point
//!   lies within [`PORTAL_REACH`] of the client's box centre and both name the same map.
//! - **Ladders**: a server ladder and a client `objects` row pair one to one when that row is the only one within
//!   [`LADDER_EXACT`] of the ladder and lies on no other ladder; `certain` also asks its model to be named a ladder
//!   ([`ladder_model`]). Both are counted; the report weighs them.
//! - **NPCs** pair by type and id: same type and id within [`NPC_NEAR`] of the server's first point.

use super::world::read_wld;
use super::world_write::{Form, map, slot_text};
use crate::world::svmap::ServerMap;

/// The server checks a portal's row within 40 units.
pub(super) const PORTAL_REACH: f32 = 40.0;
/// Ladders fit "less than 0.01 apart" on the maps.
pub(super) const LADDER_EXACT: f32 = 0.01;
/// The NPC distance.
pub(super) const NPC_NEAR: f32 = 2.0;

/// EP4-6: the bytes the client passes over between a portal's radius and its map.
pub(super) const SKIPPED: std::ops::Range<usize> = 28..540;
/// EP8: the bytes before its faction: 504 of EP4-6's 512.
pub(super) const SKIPPED_8: std::ops::Range<usize> = 28..532;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn vec_at(b: &[u8], at: usize) -> [f32; 3] {
    [0, 4, 8].map(|k| f32::from_bits(u32_at(b, at + k)))
}

pub(super) fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// One portal row of a `.wld`, every byte the world does not model included.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PortalRow {
    pub centre: [f32; 3],
    /// The passed-over bytes (EP4-6 28..540, EP8 28..532).
    pub skipped: Vec<u8>,
    /// Byte 540.
    pub map_byte: u8,
    /// U16 at 541 (EP4-6's "faction").
    pub u16_541: u16,
    /// Byte 543.
    pub byte_543: u8,
    /// EP8 only: I32 faction at 532, U16 levels at 536 and 538, I32 map at 540.
    pub ep8: Option<(i32, u16, u16, i32)>,
}

impl PortalRow {
    /// The map the row names: EP4-6 the byte at 540, EP8 the I32 at 540.
    pub fn target(&self) -> i64 {
        match self.ep8 {
            Some((.., m)) => i64::from(m),
            None => i64::from(self.map_byte),
        }
    }

    /// The faction the row holds: EP4-6 the U16 at 541, EP8 the I32 at 532.
    pub fn faction(&self) -> i64 {
        match self.ep8 {
            Some((f, ..)) => i64::from(f),
            None => i64::from(self.u16_541),
        }
    }

    pub fn skipped_zero(&self) -> bool {
        self.skipped.iter().all(|&b| b == 0)
    }
}

/// One `.wld` as the facts need it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Wld {
    pub models: Vec<Vec<u8>>,
    /// Every `objects` row of the file: its model index and position.
    pub objects: Vec<(i32, [f32; 3])>,
    /// The `objects` rows `read_wld` keeps.
    pub objects_read: usize,
    pub portals: Vec<PortalRow>,
    pub npcs: Vec<NpcRow>,
}

/// An NPC row: type, id, position, bytes 20-23 (passed over by the client), patrol points.
pub(super) type NpcRow = (u32, u32, [f32; 3], [u8; 4], u32);

impl Wld {
    /// The file rows `read_wld` drops: a model index outside the name list.
    pub fn dropped(&self) -> Vec<usize> {
        (0..self.objects.len())
            .filter(|&i| self.model(i).is_none())
            .collect()
    }

    pub fn model(&self, row: usize) -> Option<&[u8]> {
        let m = usize::try_from(self.objects[row].0).ok()?;
        self.models.get(m).map(Vec::as_slice)
    }
}

/// Reads `bytes` by its client's rule, through the studio's walk (every row) and `read_wld` (the rows kept).
pub(super) fn wld(bytes: &[u8], episode8: bool) -> crate::error::Result<Wld> {
    let m = map(Form::World { episode8 }, bytes)?;
    let skipped = if episode8 { SKIPPED_8 } else { SKIPPED };
    let portals = (m.list("portals")?.rows.iter())
        .map(|&at| {
            let (lo, hi) = (vec_at(bytes, at), vec_at(bytes, at + 12));
            PortalRow {
                centre: [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0),
                skipped: bytes[at + skipped.start..at + skipped.end].to_vec(),
                map_byte: bytes[at + 540],
                u16_541: u16_at(bytes, at + 541),
                byte_543: bytes[at + 543],
                ep8: episode8.then(|| {
                    (
                        u32_at(bytes, at + 532) as i32,
                        u16_at(bytes, at + 536),
                        u16_at(bytes, at + 538),
                        u32_at(bytes, at + 540) as i32,
                    )
                }),
            }
        })
        .collect();
    let npcs = (m.list("npcs")?.rows.iter())
        .map(|&at| {
            (
                u32_at(bytes, at),
                u32_at(bytes, at + 4),
                vec_at(bytes, at + 8),
                u32_at(bytes, at + 20).to_le_bytes(),
                u32_at(bytes, at + 24),
            )
        })
        .collect();
    Ok(Wld {
        models: (m.name_list("objects")?.slots.iter())
            .map(|&at| slot_text(bytes, at).to_vec())
            .collect(),
        objects: (m.list("objects")?.rows.iter())
            .map(|&at| (u32_at(bytes, at) as i32, vec_at(bytes, at + 4)))
            .collect(),
        objects_read: read_wld(bytes, episode8)?.objects.len(),
        portals,
        npcs,
    })
}

/// Whether an `Entity\Object` model name names a ladder: "ladder" in it, any case.
pub(super) fn ladder_model(name: &[u8]) -> bool {
    name.to_ascii_lowercase().windows(6).any(|w| w == b"ladder")
}

/// How the portals of a client map and its server copy fit, row by row.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct PortalFit {
    pub client: usize,
    pub server: usize,
    /// Rows on both sides whose server point is within reach of the client box and whose target is the same.
    pub fit: usize,
    /// Rows on both sides that do not fit, by row.
    pub differ: Vec<usize>,
    /// Server rows past the client's count (a server-only portal).
    pub server_only: usize,
    /// Rows on both sides whose server faction equals the client's.
    pub faction_same: usize,
    /// EP8: rows on both sides whose levels equal the server's (536, 538).
    pub levels_same: usize,
}

pub(super) fn portals(c: &Wld, s: &ServerMap) -> PortalFit {
    let mut f = PortalFit {
        client: c.portals.len(),
        server: s.portals.len(),
        server_only: s.portals.len().saturating_sub(c.portals.len()),
        ..PortalFit::default()
    };
    for (i, (cp, sp)) in c.portals.iter().zip(&s.portals).enumerate() {
        if distance(cp.centre, sp.at) <= PORTAL_REACH && cp.target() == i64::from(sp.map) {
            f.fit += 1;
        } else {
            f.differ.push(i);
        }
        f.faction_same += usize::from(cp.faction() == i64::from(sp.faction));
        if let Some((_, lo, hi, _)) = cp.ep8 {
            f.levels_same += usize::from(lo == sp.min_level && hi == sp.max_level);
        }
    }
    f
}

/// How the client's `objects` rows fit the server's ladders.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct LadderFit {
    pub server: usize,
    /// Client `objects` rows (every row of the file).
    pub rows: usize,
    /// Client rows within [`LADDER_EXACT`] of some server ladder.
    pub on_ladder: usize,
    /// Client rows whose model is named a ladder.
    pub named: usize,
    /// Server ladders with exactly one client row within [`LADDER_EXACT`], that row near no other ladder.
    pub one_to_one: usize,
    /// Of those, the rows whose model is named a ladder: the certain pairs.
    pub certain: usize,
    /// Server ladders with no client row within [`LADDER_EXACT`].
    pub unmatched: usize,
    /// Rows named a ladder with no server ladder within [`LADDER_EXACT`].
    pub named_alone: usize,
    /// The models of the rows a server ladder lies on ("(dropped)" for a row `read_wld` drops).
    pub models: Vec<Vec<u8>>,
}

pub(super) fn ladders(c: &Wld, s: &ServerMap) -> LadderFit {
    let near = |a: [f32; 3], b: [f32; 3]| distance(a, b) <= LADDER_EXACT;
    let named: Vec<usize> = (0..c.objects.len())
        .filter(|&i| c.model(i).is_some_and(ladder_model))
        .collect();
    let mut f = LadderFit {
        server: s.ladders.len(),
        rows: c.objects.len(),
        on_ladder: (c.objects.iter())
            .filter(|o| s.ladders.iter().any(|&l| near(l, o.1)))
            .count(),
        named: named.len(),
        ..LadderFit::default()
    };
    for &l in &s.ladders {
        let rows: Vec<usize> = (0..c.objects.len())
            .filter(|&i| near(c.objects[i].1, l))
            .collect();
        match rows.as_slice() {
            [] => f.unmatched += 1,
            &[row]
                if s.ladders
                    .iter()
                    .filter(|&&o| near(o, c.objects[row].1))
                    .count()
                    == 1 =>
            {
                f.one_to_one += 1;
                f.certain += usize::from(c.model(row).is_some_and(ladder_model));
            }
            _ => {}
        }
        for row in rows {
            let model = c.model(row).map_or(b"(dropped)".to_vec(), <[u8]>::to_vec);
            if !f.models.contains(&model) {
                f.models.push(model);
            }
        }
    }
    f.named_alone = (named.iter())
        .filter(|&&i| !s.ladders.iter().any(|&l| near(l, c.objects[i].1)))
        .count();
    f
}

/// How the client's NPC rows fit the server's.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct NpcFit {
    pub client: usize,
    pub server: usize,
    /// Client rows with exactly one server NPC of their type and id within [`NPC_NEAR`].
    pub clear: usize,
    /// Client rows with none.
    pub client_only: usize,
    /// Client rows with several.
    pub unsure: usize,
    /// Of the clear pairs, those where the client row's index equals the server row's.
    pub same_index: usize,
    /// Both lists name the same (type, id) sequence.
    pub same_order: bool,
}

pub(super) fn npcs(c: &Wld, s: &ServerMap) -> NpcFit {
    let mut f = NpcFit {
        client: c.npcs.len(),
        server: s.npcs.len(),
        same_order: c.npcs.len() == s.npcs.len()
            && (c.npcs.iter().zip(&s.npcs)).all(|(a, b)| (a.0, a.1) == (b.kind, b.id)),
        ..NpcFit::default()
    };
    for (i, &(kind, id, at, ..)) in c.npcs.iter().enumerate() {
        let near: Vec<usize> = (0..s.npcs.len())
            .filter(|&j| (s.npcs[j].kind, s.npcs[j].id) == (kind, id))
            .filter(|&j| {
                (s.npcs[j].points.first())
                    .is_some_and(|p| distance([p[0], p[1], p[2]], at) <= NPC_NEAR)
            })
            .collect();
        match near.as_slice() {
            [] => f.client_only += 1,
            &[j] => {
                f.clear += 1;
                f.same_index += usize::from(i == j);
            }
            _ => f.unsure += 1,
        }
    }
    f
}

mod real_tests;
mod tests;
