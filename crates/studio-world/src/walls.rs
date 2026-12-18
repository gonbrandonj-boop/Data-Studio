//! Problems the walls show, for the Problems list: a monster area closed in by walls, away from the map's main
//! ground, and a portal whose arrival is a wall. "No open cell at all" is the server check's `area-in-wall`
//! ([`studio_formats::world::svmap_check`]), so it is not said twice.

use std::collections::HashMap;

use studio_formats::world::svmap::{self, ServerMap};
use studio_formats::world::walk::{Grid, Ground};

use crate::{Half, Problem};

/// The most spawn cells of one area looked at: an area as large as a whole 2048 map.
const MOST_CELLS: i64 = 1 << 22;

/// The walls of another map: its side and bitmap.
pub type Walls = (u32, Vec<u8>);

fn problem(list: &str, row: usize, rule: &'static str, words: String) -> Problem {
    Problem {
        half: Half::Server,
        list: list.to_owned(),
        row,
        rule,
        words,
        error: false,
    }
}

/// The cells a monster of an area may be put on: `x0 + i`, `z0 + j`, cut to the map.
fn spawn_cells(grid: &Grid, corners: &[f32; 6]) -> impl Iterator<Item = (i32, i32)> {
    let (width, depth) = svmap::spawn_size(corners);
    let (x0, z0) = (f64::from(corners[0]), f64::from(corners[2]));
    let size = f64::from(grid.size());
    let span = |from: f64, len: i32| {
        let first = (-from).ceil().max(0.0) as i64;
        let end = (size - from).min(f64::from(len)).max(0.0) as i64;
        first..end.max(first)
    };
    let (xs, zs) = (span(x0, width), span(z0, depth));
    let cells = (xs.end - xs.start).saturating_mul(zs.end - zs.start);
    let zs = if cells > MOST_CELLS { 0..0 } else { zs };
    zs.flat_map(move |j| {
        let xs = xs.clone();
        xs.map(move |i| ((x0 + i as f64) as i32, (z0 + j as f64) as i32))
    })
}

/// What the walls say is wrong with `map`, map `number`. `other` gives another map's walls, for where its portals land;
/// `None` when that map is not known, which is then not checked.
pub fn wall_problems(
    map: &ServerMap,
    number: Option<u32>,
    other: &mut dyn FnMut(u32) -> Option<Walls>,
) -> Vec<Problem> {
    let mut found = Vec::new();
    let Ok(grid) = Grid::new(map.size, &map.walls) else {
        return found;
    };
    let ground = Ground::of(&grid);
    if let Some(main) = ground.main() {
        for (i, area) in map.areas.iter().enumerate() {
            let mut open = spawn_cells(&grid, &area.corners)
                .filter_map(|c| ground.piece(c))
                .peekable();
            if open.peek().is_some() && open.all(|piece| piece != main) {
                found.push(problem("monster_areas", i, "area-closed-in", format!(
                    "Monster areas row {i}: walls close it in, away from the map's main ground, so players may never reach its monsters"
                )));
            }
        }
    }
    let mut kept: HashMap<u32, Option<Walls>> = HashMap::new();
    for (i, p) in map.portals.iter().enumerate() {
        let (x, z) = (p.to[0], p.to[2]);
        let open = match Some(p.map) == number {
            true => Some(map.walkable(x, z)),
            false => kept
                .entry(p.map)
                .or_insert_with(|| other(p.map))
                .as_ref()
                .map(|(size, walls)| {
                    let there = ServerMap {
                        size: *size,
                        walls: walls.clone(),
                        ..empty(*size)
                    };
                    there.walkable(x, z)
                }),
        };
        if open == Some(false) {
            found.push(problem("portals", i, "portal-arrival-in-wall", format!(
                "Portals row {i}: it lands at {}, {} on map {}, which is a wall or off that map, so whoever takes it stands in a wall",
                x.trunc(), z.trunc(), p.map
            )));
        }
    }
    found
}

fn empty(size: u32) -> ServerMap {
    ServerMap {
        size,
        walls: Vec::new(),
        objects: Vec::new(),
        ladders: Vec::new(),
        areas: Vec::new(),
        npcs: Vec::new(),
        portals: Vec::new(),
        respawns: Vec::new(),
        named: Vec::new(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use studio_formats::world::svmap::{MonsterArea, Portal};

    use super::*;

    /// 16 wide, a closed ring of walls around (2..=4, 2..=4) with (3, 3) open inside it.
    fn ringed() -> ServerMap {
        let mut map = empty(16);
        map.walls = vec![0; 32];
        let ring: Vec<u32> = (2..=4)
            .flat_map(|z| (2..=4).map(move |x| (x, z)))
            .filter(|&c| c != (3, 3))
            .map(|(x, z)| x + z * 16)
            .collect();
        studio_formats::world::walk::paint(&mut map.walls, 16, &ring, true).unwrap();
        map
    }

    fn area(x: f32, z: f32) -> MonsterArea {
        MonsterArea {
            corners: [x, 0.0, z, x + 1.0, 0.0, z + 1.0],
            monsters: vec![(1, 1)],
        }
    }

    fn portal(map: u32, x: f32, z: f32) -> Portal {
        Portal {
            at: [8.0, 0.0, 8.0],
            faction: 0,
            min_level: 1,
            max_level: 80,
            map,
            to: [x, 0.0, z],
        }
    }

    #[test]
    fn an_area_closed_in_and_a_portal_into_a_wall_are_found() {
        let mut map = ringed();
        map.areas = vec![area(3.0, 3.0), area(10.0, 10.0), area(2.0, 2.0)];
        map.portals = vec![
            portal(5, 2.5, 2.0),
            portal(5, 9.0, 9.0),
            portal(6, 0.0, 0.0),
            portal(7, 0.0, 0.0),
        ];
        let mut asked = Vec::new();
        let mut other = |n: u32| {
            asked.push(n);
            (n == 6).then(|| (4, vec![0xff, 0xff]))
        };
        let found = wall_problems(&map, Some(5), &mut other);
        let rules: Vec<(&str, usize)> = found.iter().map(|p| (p.rule, p.row)).collect();
        // Row 2 is all wall: that is the server check's.
        assert_eq!(
            rules,
            [
                ("area-closed-in", 0),
                ("portal-arrival-in-wall", 0),
                ("portal-arrival-in-wall", 2)
            ]
        );
        assert_eq!(asked, [6, 7]);
    }

    #[test]
    fn a_map_too_wide_is_not_walked() {
        let map = empty(studio_formats::world::walk::MAX_SIDE + 1);
        assert!(wall_problems(&map, None, &mut |_| None).is_empty());
    }
}
