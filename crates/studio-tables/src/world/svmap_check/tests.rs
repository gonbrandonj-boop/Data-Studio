use super::*;
use crate::world::svmap::{CellObject, MonsterArea, NamedArea, Npc, Portal, RespawnArea};

/// 16 x 16 with one row in every list and nothing to complain about. Cells (2, 0) and (3, 0) are walls.
fn map() -> ServerMap {
    let mut walls = vec![0u8; 32];
    walls[0] = 0b0000_1100;
    ServerMap {
        size: 16,
        walls,
        objects: vec![CellObject {
            at: [1.0; 3],
            c: 0,
            d: 0,
        }],
        ladders: vec![[1.0; 3]],
        areas: vec![MonsterArea {
            corners: [1.0, 0.0, 1.0, 5.5, 0.0, 4.0],
            monsters: vec![(12, 50)],
        }],
        npcs: vec![Npc {
            kind: 8,
            id: 21,
            points: vec![[1.0, 0.0, 0.0, 1.5], [2.0, 0.0, 0.0, 0.0]],
        }],
        portals: vec![Portal {
            at: [2.0; 3],
            faction: 0,
            min_level: 1,
            max_level: 60,
            map: 5,
            to: [1.0, 0.0, 1.0],
        }],
        respawns: vec![RespawnArea {
            faction: 2,
            unread: 0,
            boxes: vec![[0.0, 0.0, 0.0, 1.0, 0.0, 15.5]],
        }],
        named: vec![NamedArea {
            corners: [0.0; 6],
            name: 77,
            b1: 0,
            b2: 0,
            w: 0,
        }],
    }
}

/// The issues of `now` against a clean opened map, as `severity path: message`.
fn lines(now: &ServerMap, opened: &ServerMap) -> Vec<String> {
    let line = |i: Issue| {
        let step = |s: &Step| match s {
            Step::Field(f) => f.clone(),
            Step::Index(i) => i.to_string(),
        };
        let path: Vec<String> = i.path.iter().map(step).collect();
        format!("{} {}: {}", i.severity, path.join("/"), i.message)
    };
    let (found, _) = issues(now, opened);
    found.into_iter().map(line).collect()
}

/// The one issue a change makes; `None` when it makes none.
fn one(change: impl Fn(&mut ServerMap)) -> Option<String> {
    let mut now = map();
    change(&mut now);
    let mut found = lines(&now, &map());
    assert!(found.len() < 2, "{found:#?}");
    found.pop()
}

/// The change makes one issue, which starts with `wanted` and has `says` in it.
#[track_caller]
fn makes(change: impl Fn(&mut ServerMap), wanted: &str, says: &str) {
    let found = one(change).expect("an issue");
    assert!(found.starts_with(wanted) && found.contains(says), "{found}");
}

#[track_caller]
fn fine(change: impl Fn(&mut ServerMap)) {
    assert_eq!(one(change), None);
}

#[test]
fn a_coordinate_that_is_no_number_is_refused_in_every_list() {
    fine(|_| ());
    type Put = fn(&mut ServerMap, f32);
    let places: [(Put, &str); 9] = [
        (
            |m, v| m.areas[0].corners[4] = v,
            "monster_areas/0: Monster areas row 0: y1",
        ),
        (
            |m, v| m.npcs[0].points[1][0] = v,
            "npcs/0/points/1: NPCs row 0, Points row 1: x",
        ),
        (
            |m, v| m.npcs[0].points[1][3] = v,
            "npcs/0/points/1: NPCs row 0, Points row 1: angle",
        ),
        (|m, v| m.portals[0].at[1] = v, "portals/0: Portals row 0: y"),
        (
            |m, v| m.portals[0].to[1] = v,
            "portals/0: Portals row 0: to_y",
        ),
        (
            |m, v| m.respawns[0].boxes[0][1] = v,
            "respawn_areas/0/boxes/0: Respawn areas row 0, Boxes row 0: y0",
        ),
        (|m, v| m.ladders[0][2] = v, "ladders/0: Ladders row 0: z"),
        (
            |m, v| m.named[0].corners[5] = v,
            "named_areas/0: Named areas row 0: z1",
        ),
        (
            |m, v| m.objects[0].at[0] = v,
            "objects/0: Other objects row 0: x",
        ),
    ];
    for (put, at) in places {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let error = format!("error {at} ");
            makes(|m| put(m, value), &error, "is no number");
        }
        // Finite, and no server can use it.
        let (_error, warning) = (format!("error {at} "), format!("warning {at} "));
        makes(|m| put(m, 4e9), &warning, "4000000000");
        fine(|m| put(m, -0.0));
    }
}

#[test]
fn a_respawn_area_needs_a_box_of_at_least_one_inside_the_map() {
    let row = "respawn_areas/0: Respawn areas row 0: ";
    let error = format!("error {row}");
    makes(|m| m.respawns[0].boxes.clear(), &error, "no box");
    let row = "respawn_areas/0/boxes/0: Respawn areas row 0, Boxes row 0: ";
    let (error, warning) = (format!("error {row}"), format!("warning {row}"));
    for small in [
        [1.0, 0.0, 1.0, 1.9, 0.0, 5.0],
        [1.0, 0.0, 1.0, 5.0, 0.0, 1.0],
        [5.0, 0.0, 1.0, 1.0, 0.0, 5.0],
    ] {
        makes(|m| m.respawns[0].boxes[0] = small, &error, "less than 1");
    }
    for outside in [
        [-0.5, 0.0, 1.0, 4.0, 0.0, 5.0],
        [1.0, 0.0, 1.0, 16.0, 0.0, 5.0],
        [1.0, 0.0, 14.0, 4.0, 0.0, 16.5],
    ] {
        makes(
            |m| m.respawns[0].boxes[0] = outside,
            &warning,
            "outside the map",
        );
    }
    fine(|m| m.respawns[0].boxes[0] = [14.5, 0.0, 0.0, 15.5, 0.0, 1.0]);
}

#[test]
fn too_many_of_one_monster_in_an_area() {
    let row = |k| format!("monster_areas/0/monsters/{k}: Monster areas row 0, Monsters row {k}: ");
    let count = |n| move |m: &mut ServerMap| m.areas[0].monsters[0].1 = n;
    let (error, warning) = (format!("error {}", row(0)), format!("warning {}", row(0)));
    makes(count(4_000_000_000), &error, "4000000000");
    makes(count(10_001), &error, "10001");
    makes(count(10_000), &warning, "10000");
    makes(count(51), &warning, "51");
    fine(count(50));
    // Two rows of one monster count together, and the row that makes it too many is named.
    let warning = format!("warning {}", row(1));
    makes(|m| m.areas[0].monsters.push((12, 1)), &warning, "51");
    fine(|m| m.areas[0].monsters.push((13, 50)));
}

#[test]
fn an_old_row_with_too_many_hides_no_new_one() {
    let mut opened = map();
    opened.areas[0].monsters = vec![(12, 5), (12, 20_000)];
    for (count, says) in [(4_000_000_000, "4000020005"), (1, "20006")] {
        let mut now = opened.clone();
        now.areas[0].monsters.push((12, count));
        let found = errors(&now, &opened);
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(found[0].contains("Monsters row 2: ") && found[0].contains(says));
    }
    // Fewer of them: the old row is still the old one.
    let mut now = opened.clone();
    now.areas[0].monsters.remove(0);
    assert_eq!(errors(&now, &opened), [""; 0]);
    let mut opened = map();
    opened.areas[0].monsters[0].1 = 60;
    let mut now = opened.clone();
    now.areas[0].monsters.push((12, 1));
    let (found, old) = issues(&now, &opened);
    assert_eq!((found.len(), old), (2, 1));
}

#[test]
fn a_monster_area_with_no_open_cell() {
    let at = "warning monster_areas/0: Monster areas row 0: ";
    let area = |corners: [f32; 6]| move |m: &mut ServerMap| m.areas[0].corners = corners;
    let says = "no monster appears";
    makes(area([2.0, 0.0, 0.5, 4.9, 0.0, 0.5]), at, says);
    fine(area([2.0, 0.0, 0.5, 5.0, 0.0, 0.5]));
    fine(area([2.0, 0.0, 0.0, 4.0, 0.0, 2.0]));
    // A corner before the map: only the cells of the map count.
    makes(area([-5.0, 0.0, 3.0, -2.0, 0.0, 9.0]), at, says);
    fine(area([-5.0, 0.0, 3.0, 2.0, 0.0, 9.0]));
    makes(area([16.0, 0.0, 0.0, 30.0, 0.0, 5.0]), at, says);
}

/// 2,000,000,000 x 2,000,000,000 cells, all but 256 of them outside the map.
#[test]
fn a_huge_area_is_checked_at_once() {
    let mut now = map();
    now.walls = vec![0xff; 32];
    now.areas[0].corners = [-1e9, 0.0, -1e9, 1e9, 0.0, 1e9];
    let opened = now.clone();
    let started = std::time::Instant::now();
    let found = lines(&now, &opened);
    assert!(found.iter().any(|l| l.contains("no monster appears")));
    assert!(started.elapsed().as_secs() < 2);
}

#[test]
fn a_guard_that_starts_in_a_wall() {
    let at = "warning npcs/0: NPCs row 0: ";
    let first = |x: f32| move |m: &mut ServerMap| m.npcs[0].points[0][0] = x;
    makes(first(2.5), at, "never moves");
    makes(first(-3.0), at, "never moves");
    fine(first(4.0));
    // Only a guard walks, and an NPC without a point is left out.
    fine(|m| {
        m.npcs[0].kind = 7;
        m.npcs[0].points[0][0] = 2.5;
    });
    fine(|m| m.npcs[0].points.clear());
}

/// One old error of every kind that blocks.
fn faulty() -> ServerMap {
    let mut map = map();
    map.areas[0].corners[1] = f32::from_bits(0x7fc0_1234);
    map.areas[0].monsters = vec![(12, 20_000)];
    map.respawns[0].boxes.push([1.0, 0.0, 1.0, 1.0, 0.0, 1.0]);
    map.respawns[0].boxes.push([1.0, 0.0, 1.0, 99.0, 0.0, 9.0]);
    map.respawns.push(RespawnArea {
        faction: 1,
        unread: 0,
        boxes: vec![],
    });
    map
}

fn errors(now: &ServerMap, opened: &ServerMap) -> Vec<String> {
    let mut found = lines(now, opened);
    found.retain(|l| l.starts_with("error"));
    found
}

#[test]
fn an_error_of_the_opened_file_never_blocks() {
    let opened = faulty();
    assert_eq!(lines(&opened, &map()).len(), 5);
    assert_eq!(errors(&opened, &map()).len(), 4);
    assert_eq!(lines(&opened, &opened).len(), 5);
    assert_eq!(errors(&opened, &opened), [""; 0]);

    // Another change: rows before it, a row after it, an area with an old monster moved, a portal's levels.
    let mut now = opened.clone();
    now.areas.insert(0, map().areas[0].clone());
    now.areas.push(map().areas[0].clone());
    now.respawns.insert(0, map().respawns[0].clone());
    now.respawns[1].boxes.remove(0);
    now.portals[0].min_level = 9;
    assert_eq!(errors(&now, &opened), [""; 0]);
    now.areas[1].corners[0] = 2.0;
    let found = errors(&now, &opened);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("row 1: y0"), "the row itself changed");
    now.areas[1].corners[1] = 0.0;
    assert_eq!(errors(&now, &opened), [""; 0], "its monsters did not");
}

#[test]
fn a_new_error_like_an_old_one_blocks_and_is_the_one_named() {
    let small = [1.0, 0.0, 1.0, 1.0, 0.0, 1.0];
    let mut opened = map();
    opened.respawns.push(map().respawns[0].clone());
    opened.respawns[1].boxes = vec![small];
    // Typed in a row before the old one.
    let mut now = opened.clone();
    now.respawns[0].boxes.push(small);
    let found = errors(&now, &opened);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("Respawn areas row 0, Boxes row 1"));
    // A copy of the whole area, at the end.
    let mut now = opened.clone();
    now.respawns.push(opened.respawns[1].clone());
    let found = errors(&now, &opened);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("Respawn areas row 2, Boxes row 0"));
}

#[test]
fn errors_come_first_then_what_is_new() {
    let mut opened = map();
    opened.areas[0].monsters[0].1 = 60;
    let mut now = opened.clone();
    now.npcs[0].points[0][0] = 2.5;
    now.respawns[0].boxes.clear();
    let found = lines(&now, &opened);
    let start = |n: usize| found[n].split(':').next().unwrap_or_default();
    assert_eq!(
        [start(0), start(1), start(2)],
        [
            "error respawn_areas/0",
            "warning npcs/0",
            "warning monster_areas/0/monsters/0"
        ]
    );
}
