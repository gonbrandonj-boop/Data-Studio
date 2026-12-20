//! What is wrong with a map, across both halves: the server's own checks, portals to maps that are not there, places
//! off the map, rows the server and the client disagree on, and empty or doubled rows; and what is wrong with the
//! models placed on the client's map (`placed.rs`). Each names its half, list and row, so a click goes to it.

use std::collections::BTreeSet;

use serde::Serialize;
use studio_formats::tables::Step;
use studio_formats::world::scene::World;
use studio_formats::world::svmap::ServerMap;
use studio_formats::world::svmap_check;

use crate::Half;

/// The most problems listed.
const MOST: usize = 2_000;
/// A server portal this far from its client box's middle stands somewhere else.
const PORTAL_FAR: f32 = 50.0;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub half: Half,
    /// The table's list for the server, the client page's layer for the client.
    pub list: String,
    pub row: usize,
    pub rule: &'static str,
    pub words: String,
    /// The server refuses to run with it.
    pub error: bool,
}

pub(crate) struct Found(Vec<Problem>);

impl Found {
    pub(crate) fn add(
        &mut self,
        half: Half,
        list: &str,
        row: usize,
        rule: &'static str,
        words: String,
    ) {
        self.0.push(Problem {
            half,
            list: list.to_owned(),
            row,
            rule,
            words,
            error: false,
        });
    }
}

fn off(size: f32, x: f32, z: f32) -> bool {
    !(0.0..=size).contains(&x) || !(0.0..=size).contains(&z)
}

/// The rows of `rows` that are the same as an earlier row.
fn doubled<T: PartialEq>(rows: &[T]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if let Some(first) = rows[..i].iter().position(|r| r == row) {
            out.push((i, first));
        }
    }
    out
}

fn server(map: &ServerMap, maps: Option<&BTreeSet<u32>>, found: &mut Found) {
    let none = ServerMap {
        size: map.size,
        walls: Vec::new(),
        objects: Vec::new(),
        ladders: Vec::new(),
        areas: Vec::new(),
        npcs: Vec::new(),
        portals: Vec::new(),
        respawns: Vec::new(),
        named: Vec::new(),
    };
    for f in svmap_check::found(map, &none) {
        let (Some(Step::Field(list)), Some(Step::Index(row))) =
            (f.issue.path.first(), f.issue.path.get(1))
        else {
            continue;
        };
        let error = f.issue.severity == "error";
        found.0.push(Problem {
            half: Half::Server,
            list: list.clone(),
            row: *row,
            rule: f.rule,
            words: f.issue.message,
            error,
        });
    }
    let size = map.size as f32;
    for (i, p) in map.portals.iter().enumerate() {
        if maps.is_some_and(|m| !m.contains(&p.map)) {
            found.add(Half::Server, "portals", i, "portal-missing-map", format!("Portals row {i}: it leads to map {}, which neither the client nor the server has", p.map));
        }
        if off(size, p.at[0], p.at[2]) {
            found.add(
                Half::Server,
                "portals",
                i,
                "off-map",
                format!("Portals row {i}: it stands off the map"),
            );
        }
    }
    for (i, n) in map.npcs.iter().enumerate() {
        match n.points.first() {
            None => found.add(
                Half::Server,
                "npcs",
                i,
                "npc-no-points",
                format!("NPCs row {i}: it has no point, so it stands nowhere"),
            ),
            Some(p) if off(size, p[0], p[2]) => found.add(
                Half::Server,
                "npcs",
                i,
                "off-map",
                format!("NPCs row {i}: it stands off the map"),
            ),
            Some(_) => {}
        }
    }
    // An area off the map is the server check's "area-in-wall".
    for (i, a) in map.areas.iter().enumerate() {
        if a.monsters.iter().all(|m| m.1 == 0) {
            found.add(
                Half::Server,
                "monster_areas",
                i,
                "area-empty",
                format!("Monster areas row {i}: it has no monster"),
            );
        }
    }
    for (i, first) in doubled(&map.portals) {
        found.add(
            Half::Server,
            "portals",
            i,
            "doubled",
            format!("Portals row {i}: the same as row {first}"),
        );
    }
    for (i, first) in doubled(&map.npcs) {
        found.add(
            Half::Server,
            "npcs",
            i,
            "doubled",
            format!("NPCs row {i}: the same as row {first}"),
        );
    }
    for (i, first) in doubled(&map.areas) {
        found.add(
            Half::Server,
            "monster_areas",
            i,
            "doubled",
            format!("Monster areas row {i}: the same as row {first}"),
        );
    }
}

fn client(world: &World, size: Option<f32>, maps: Option<&BTreeSet<u32>>, found: &mut Found) {
    for (i, p) in world.portals.iter().enumerate() {
        if maps.is_some_and(|m| !m.contains(&u32::from(p.destination_map))) {
            found.add(Half::Client, "portals", i, "portal-missing-map", format!("Client portal {i}: it leads to map {}, which neither the client nor the server has", p.destination_map));
        }
        if p.minimum == p.maximum {
            found.add(
                Half::Client,
                "portals",
                i,
                "portal-empty-box",
                format!("Client portal {i}: its box has no size, so nobody walks into it"),
            );
        }
    }
    if let Some(size) = size {
        for (i, n) in world.npcs.iter().enumerate() {
            if off(size, n.position.x, n.position.z) {
                found.add(
                    Half::Client,
                    "npcs",
                    i,
                    "off-map",
                    format!("Client NPC {i}: it stands off the map"),
                );
            }
        }
    }
    for (i, first) in doubled(&world.portals) {
        found.add(
            Half::Client,
            "portals",
            i,
            "doubled",
            format!("Client portal {i}: the same as portal {first}"),
        );
    }
    for (i, first) in doubled(&world.npcs) {
        found.add(
            Half::Client,
            "npcs",
            i,
            "doubled",
            format!("Client NPC {i}: the same as NPC {first}"),
        );
    }
}

/// Rows the server and the client should agree on: portals pair by row, NPCs by type and id.
fn pairs(map: &ServerMap, world: &World, found: &mut Found) {
    let (s, c) = (map.portals.len(), world.portals.len());
    if s != c {
        let row = s.min(c);
        let (half, list) = if s > c {
            (Half::Server, "portals")
        } else {
            (Half::Client, "portals")
        };
        found.add(half, list, row, "pair-count", format!("The server has {s} portals and the client {c}: portals pair by row, so from row {row} on one half has no other"));
    }
    for (i, (sp, cp)) in map.portals.iter().zip(&world.portals).enumerate() {
        if sp.map != u32::from(cp.destination_map) {
            found.add(
                Half::Server,
                "portals",
                i,
                "pair-map",
                format!(
                    "Portals row {i}: it leads to map {} on the server and to map {} in the client",
                    sp.map, cp.destination_map
                ),
            );
        }
        let (mx, mz) = (
            (cp.minimum.x + cp.maximum.x) / 2.0,
            (cp.minimum.z + cp.maximum.z) / 2.0,
        );
        if (sp.at[0] - mx).hypot(sp.at[2] - mz) > PORTAL_FAR {
            found.add(Half::Server, "portals", i, "pair-place", format!("Portals row {i}: it stands more than {PORTAL_FAR} steps from the client's portal {i}"));
        }
    }
    for (i, n) in map.npcs.iter().enumerate() {
        if !world.npcs.iter().any(|c| c.kind == n.kind && c.id == n.id) {
            found.add(
                Half::Server,
                "npcs",
                i,
                "pair-npc",
                format!(
                    "NPCs row {i}: the client has no NPC of type {} and id {}",
                    n.kind, n.id
                ),
            );
        }
    }
    for (i, c) in world.npcs.iter().enumerate() {
        if !map.npcs.iter().any(|n| c.kind == n.kind && c.id == n.id) {
            found.add(
                Half::Client,
                "npcs",
                i,
                "pair-npc",
                format!(
                    "Client NPC {i}: the server has no NPC of type {} and id {}",
                    c.kind, c.id
                ),
            );
        }
    }
}

/// What is wrong with the halves given. `maps`: the numbers of every map the client and its server have; `None` skips
/// the check of where portals lead. Errors first, at most [`MOST`].
pub fn problems(
    server_map: Option<&ServerMap>,
    world: Option<&World>,
    maps: Option<&BTreeSet<u32>>,
) -> Vec<Problem> {
    let mut found = Found(Vec::new());
    if let Some(map) = server_map {
        server(map, maps, &mut found);
    }
    if let Some(world) = world {
        let size = server_map
            .map(|m| m.size as f32)
            .or((world.field && world.extent > 0).then_some(world.extent as f32));
        client(world, size, maps, &mut found);
        crate::placed::placed(world, &mut found);
    }
    if let (Some(map), Some(world)) = (server_map, world) {
        pairs(map, world, &mut found);
    }
    let mut out = found.0;
    out.sort_by_key(|p| !p.error);
    out.truncate(MOST);
    out
}
