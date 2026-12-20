//! A small dungeon made here, with every kind of floor: what can be stood on, its storeys, and its small map.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::super::{Collision, Mesh, Object, Vertex};
use super::*;

/// The two triangles of a level or sloping rectangle from (`x0`, `z0`) to (`x1`, `z1`), `y0` high along `z0` and `y1`
/// along `z1`, facing up.
fn quad(x0: f32, z0: f32, x1: f32, z1: f32, y0: f32, y1: f32) -> Vec<Tri> {
    let (a, b, c, d) = ([x0, y0, z0], [x0, y1, z1], [x1, y1, z1], [x1, y0, z0]);
    vec![[a, b, c], [a, c, d]]
}

fn turned(tris: Vec<Tri>) -> Vec<Tri> {
    tris.into_iter().map(|[a, b, c]| [a, c, b]).collect()
}

fn collision(tris: &[Tri]) -> Collision {
    Collision {
        positions: tris.iter().flatten().copied().collect(),
        indices: (0..tris.len() as u16 * 3).collect(),
    }
}

fn vertex(p: [f32; 3], n: [f32; 3]) -> Vertex {
    let mut v = [0u32; 11];
    (0..3).for_each(|k| (v[k], v[3 + k]) = (p[k].to_bits(), n[k].to_bits()));
    v
}

/// What is drawn: `tris`, each corner with the normal `n`.
fn drawn(tris: &[Tri], n: [f32; 3]) -> Object {
    Object {
        texture: 0,
        meshes: vec![Mesh {
            lightmap: 0,
            vertices: tris.iter().flatten().map(|&p| vertex(p, n)).collect(),
            indices: (0..tris.len() as u16 * 3).collect(),
        }],
        solid: None,
    }
}

fn doc(objects: Vec<Object>, collision_tris: Option<&[Tri]>) -> Doc {
    let mut name = vec![0u8; super::super::NAME];
    name[..5].copy_from_slice(b"a.dds");
    let doc = Doc {
        bounds: [[-100.0; 3], [100.0; 3]],
        names: vec![name],
        lightmaps: 0,
        root: (
            1,
            Some(Node {
                points: [[0.0; 3], [-100.0; 3], [100.0; 3], [-100.0; 3], [100.0; 3]],
                objects,
                collision: collision_tris.map(collision),
                children: (0..8).map(|_| (0, None)).collect(),
            }),
        ),
    };
    // As the client reads it.
    Doc::parse(&doc.write().unwrap()).unwrap()
}

/// A ground floor at 0, an upper floor at 10 over half of it, a ramp and a staircase between them, a bridge and a
/// balcony at 10, a platform at 5, a room underground at -8, the upper floor's ceiling side, and a wall.
fn storeyed() -> Vec<Tri> {
    let mut t = quad(0.0, 0.0, 40.0, 40.0, 0.0, 0.0); // ground floor
    t.extend(quad(0.0, 0.0, 20.0, 40.0, 10.0, 10.0)); // upper floor, over the ground floor's half
    t.extend(turned(quad(0.0, 0.0, 20.0, 40.0, 9.5, 9.5))); // its underside: a ceiling
    t.extend(quad(40.0, 0.0, 44.0, 20.0, 0.0, 10.0)); // a ramp: 10 up over 20, 26.6 degrees
    for step in 0..5u8 {
        // a staircase: treads 2 deep, 2 apart in height, with upright risers
        let (z, y) = (40.0 + f32::from(step) * 2.0, f32::from(step) * 2.0 + 2.0);
        t.extend(quad(0.0, z, 4.0, z + 2.0, y, y));
        t.push([[0.0, y - 2.0, z], [0.0, y, z], [4.0, y, z]]);
    }
    t.extend(quad(20.0, 18.0, 40.0, 22.0, 10.0, 10.0)); // a bridge over the ground floor
    t.extend(quad(-4.0, 0.0, 0.0, 40.0, 10.0, 10.0)); // a balcony past the ground floor's edge
    t.extend(quad(30.0, 30.0, 34.0, 34.0, 5.0, 5.0)); // a platform
    t.extend(quad(0.0, 0.0, 40.0, 40.0, -8.0, -8.0)); // a room under the ground floor
    t.push([[40.0, 0.0, 0.0], [40.0, 10.0, 0.0], [40.0, 0.0, 40.0]]); // a wall
    t.extend(quad(50.0, 0.0, 51.0, 1.0, 0.0, 2.0)); // 63.4 degrees: too steep
    t
}

#[test]
fn a_triangle_is_stood_on_when_it_faces_up_no_steeper_than_sixty_degrees() {
    let rise = |degrees: f64| {
        let r = degrees.to_radians();
        normal(&[
            [0.0, 0.0, 0.0],
            [0.0, r.sin() as f32, r.cos() as f32],
            [1.0, 0.0, 0.0],
        ])
    };
    assert_eq!(kind_of(rise(0.0)), Some(Kind::Flat));
    assert_eq!(kind_of(rise(14.0)), Some(Kind::Flat));
    assert_eq!(kind_of(rise(16.0)), Some(Kind::Slope));
    assert_eq!(kind_of(rise(59.0)), Some(Kind::Slope));
    assert_eq!(kind_of(rise(61.0)), Some(Kind::Wall));
    assert_eq!(kind_of(rise(90.0)), Some(Kind::Wall));
    assert_eq!(kind_of(rise(119.0)), Some(Kind::Wall));
    assert_eq!(kind_of(rise(121.0)), Some(Kind::Ceiling));
    assert_eq!(kind_of(rise(180.0)), Some(Kind::Ceiling));
    assert!(walkable(rise(59.0)) && !walkable(rise(61.0)) && !walkable(rise(180.0)));
    // The same triangle wound the other way faces down: the winding is the facing.
    assert_eq!(
        kind_of(normal(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]])),
        Some(Kind::Ceiling)
    );
    // No area, no kind.
    assert_eq!(kind_of(normal(&[[1.0; 3], [1.0; 3], [2.0; 3]])), None);
}

#[test]
fn every_kind_of_floor_is_told_from_walls_and_ceilings() {
    let tris = storeyed();
    let floors = doc(Vec::new(), Some(&tris)).floors(None);
    assert_eq!(floors.source, FloorSource::Collision);
    assert_eq!(floors.triangles, tris);
    let count = |k: Kind| floors.kinds.iter().filter(|x| **x == k).count();
    // Level: ground, upper, five treads, bridge, balcony, platform, underground: two triangles each.
    assert_eq!(count(Kind::Flat), 2 * (2 + 5 + 4));
    assert_eq!(count(Kind::Slope), 2, "the ramp");
    assert_eq!(count(Kind::Ceiling), 2, "the upper floor's underside");
    assert_eq!(
        count(Kind::Wall),
        5 + 1 + 2,
        "risers, the wall, the too steep"
    );
    assert_eq!(floors.counts.collision, tris.len());
    assert_eq!(floors.counts.collision_walkable, 2 * 11 + 2);
    assert_eq!(floors.bounds, Some(([-4.0, -8.0, 0.0], [51.0, 10.0, 50.0])));
}

#[test]
fn the_storeys_are_where_the_level_floor_lies_with_a_band_each() {
    let floors = doc(Vec::new(), Some(&storeyed())).floors(None);
    let heights: Vec<f32> = floors.levels.iter().map(|l| l.floor).collect();
    // The platform at 5 and the treads hold too little floor to be storeys.
    assert_eq!(heights, [-8.0, 0.0, 10.0]);
    let [under, ground, upper] = floors.levels[..] else {
        panic!()
    };
    assert_eq!((under.from, under.to), (-9.0, -1.0));
    assert_eq!((ground.from, ground.to), (-1.0, 9.0));
    assert_eq!((upper.from, upper.to), (9.0, 11.0));
    assert_eq!(under.area, 1600.0);
    // The ground floor's band holds the ground, the platform, the treads below 9 and the ramp.
    let ramp = 4.0 * (20.0f32 * 20.0 + 10.0 * 10.0).sqrt();
    assert!(
        (ground.area - (1600.0 + 16.0 + 4.0 * 8.0 + ramp)).abs() < 0.01,
        "{}",
        ground.area
    );
    // The upper band holds the upper floor, the bridge, the balcony and the top tread.
    assert_eq!(upper.area, 800.0 + 80.0 + 160.0 + 8.0);
}

#[test]
fn nearer_level_floors_are_one_storey_and_a_dungeon_of_no_level_floor_has_none() {
    let mut t = quad(0.0, 0.0, 10.0, 10.0, 0.0, 0.0);
    t.extend(quad(10.0, 0.0, 19.0, 10.0, 3.0, 3.0));
    let floors = doc(Vec::new(), Some(&t)).floors(None);
    assert_eq!(floors.levels.len(), 1);
    assert_eq!(floors.levels[0].floor, 0.0, "the larger names the storey");
    assert_eq!(floors.levels[0].area, 190.0);
    let wall = [[[0.0, 0.0, 0.0], [0.0, 5.0, 0.0], [5.0, 0.0, 0.0]]];
    let none = doc(Vec::new(), Some(&wall)).floors(Some(FloorSource::Collision));
    assert!(none.levels.is_empty());
    assert_eq!(none.kinds, [Kind::Wall]);
}

#[test]
fn what_is_drawn_is_the_floor_only_where_no_collision_can_be_stood_on_and_only_as_its_normals_bear_out()
 {
    let floor = quad(0.0, 0.0, 10.0, 10.0, 2.0, 2.0);
    let wrong = quad(20.0, 0.0, 30.0, 10.0, 2.0, 2.0);
    // The second is wound as a floor but its normals say it faces down: not borne out, so never a floor.
    let objects = || {
        vec![
            drawn(&floor, [0.0, 1.0, 0.0]),
            drawn(&wrong, [0.0, -1.0, 0.0]),
        ]
    };
    // No collision: what is drawn.
    let bare = doc(objects(), None).floors(None);
    assert_eq!(bare.source, FloorSource::Drawn);
    assert_eq!(bare.triangles, floor);
    assert_eq!((bare.counts.drawn, bare.counts.drawn_unverified), (4, 2));
    assert_eq!(bare.levels.len(), 1);
    // A collision of walls only: still what is drawn.
    let wall = [[[0.0, 0.0, 0.0], [0.0, 5.0, 0.0], [5.0, 0.0, 0.0]]];
    assert_eq!(
        doc(objects(), Some(&wall)).floors(None).source,
        FloorSource::Drawn
    );
    // A collision with a floor: the collision, whatever is drawn; the other source on request.
    let own = quad(0.0, 0.0, 4.0, 4.0, 7.0, 7.0);
    let both = doc(objects(), Some(&own));
    assert_eq!(both.floors(None).source, FloorSource::Collision);
    assert_eq!(both.floors(None).triangles, own);
    assert_eq!(both.floors(Some(FloorSource::Drawn)).triangles, floor);
}

#[test]
fn both_is_the_collision_and_what_is_drawn_in_the_nodes_that_have_none() {
    // The root has a floor's collision and draws a table over it; a child node draws a deck and has no collision.
    let (floor, table, deck) = (
        quad(0.0, 0.0, 40.0, 40.0, 0.0, 0.0),
        quad(10.0, 10.0, 12.0, 12.0, 1.0, 1.0),
        quad(0.0, 0.0, 40.0, 40.0, 20.0, 20.0),
    );
    let mut made = doc(vec![drawn(&table, [0.0, 1.0, 0.0])], Some(&floor));
    let root = made.root.1.as_mut().unwrap();
    root.children[0] = (
        1,
        Some(Node {
            points: root.points,
            objects: vec![drawn(&deck, [0.0, 1.0, 0.0])],
            collision: None,
            children: (0..8).map(|_| (0, None)).collect(),
        }),
    );
    let made = Doc::parse(&made.write().unwrap()).unwrap();
    let heights = |source| {
        let f = made.floors(source);
        let mut h: Vec<i32> = f.triangles.iter().map(|t| t[0][1] as i32).collect();
        h.dedup();
        (f.source, h, f.levels.len())
    };
    assert_eq!(heights(None), (FloorSource::Collision, vec![0], 1));
    assert_eq!(
        heights(Some(FloorSource::Drawn)),
        (FloorSource::Drawn, vec![1, 20], 1)
    );
    // The table stands in a node with collision, so it is left to the collision; the deck is a second storey.
    assert_eq!(
        heights(Some(FloorSource::Both)),
        (FloorSource::Both, vec![0, 20], 2)
    );
    let counts = made.floors(Some(FloorSource::Both)).counts;
    assert_eq!((counts.nodes, counts.nodes_with_collision), (2, 1));
}

#[test]
fn floors_at_the_farthest_heights_the_reader_lets_in_are_counted_without_a_fault() {
    // The reader refuses a number past a million either way (`smod::float`): the storeys of a file that goes
    // that far are still counted, and its small map still drawn.
    const FAR: f32 = 1_000_000.0;
    let mut tris = quad(0.0, 0.0, 40.0, 40.0, 0.0, 0.0);
    tris.extend(quad(0.0, 0.0, 40.0, 40.0, FAR, FAR));
    tris.extend(quad(0.0, 0.0, 40.0, 40.0, -FAR, -FAR));
    let floors = doc(vec![], Some(&tris)).floors(None);
    assert_eq!(floors.kinds.len(), 6);
    let heights: Vec<f32> = floors.levels.iter().map(|l| l.floor).collect();
    assert_eq!(heights, [-FAR, 0.0, FAR]);
    assert_eq!(floors.minimap(-1.0, 1.0, 8).rgba.len(), 8 * 8 * 4);
}

#[test]
fn the_small_map_shows_a_band_from_above_with_the_far_edge_first() {
    let floors = doc(Vec::new(), Some(&storeyed())).floors(None);
    let [_, ground, upper] = floors.levels[..] else {
        panic!()
    };
    let side = 128u32;
    let map = floors.minimap(upper.from, upper.to, side);
    assert_eq!((map.side, map.rgba.len()), (side, 128 * 128 * 4));
    // The pixel of a place on the map.
    let pixel = |x: f32, z: f32| {
        let per = map.size / side as f32;
        let (col, row) = (((x - map.x) / per) as usize, ((z - map.z) / per) as usize);
        let at = ((side as usize - 1 - row) * side as usize + col) * 4;
        [
            map.rgba[at],
            map.rgba[at + 1],
            map.rgba[at + 2],
            map.rgba[at + 3],
        ]
    };
    // The upper band: the upper floor, the bridge and the balcony are there; the ground floor past them is not.
    assert_eq!(pixel(10.0, 20.0)[3], 255);
    assert_eq!(pixel(30.0, 20.0)[3], 255, "the bridge");
    assert_eq!(pixel(-2.0, 20.0)[3], 255, "the balcony");
    assert_eq!(
        pixel(30.0, 10.0)[3],
        0,
        "the ground floor is below the band"
    );
    // The ground band: the whole ground floor, the ramp amber, the platform lighter than the floor around it.
    let low = floors.minimap(ground.from, ground.to, side);
    let pixel = |x: f32, z: f32| {
        let per = low.size / side as f32;
        let (col, row) = (((x - low.x) / per) as usize, ((z - low.z) / per) as usize);
        let at = ((side as usize - 1 - row) * side as usize + col) * 4;
        [
            low.rgba[at],
            low.rgba[at + 1],
            low.rgba[at + 2],
            low.rgba[at + 3],
        ]
    };
    let (floor, platform, ramp) = (pixel(10.0, 20.0), pixel(32.0, 32.0), pixel(42.0, 6.0));
    assert_eq!(
        floor[3], 255,
        "under the upper floor, the ground floor is seen in its own band"
    );
    assert!(floor[0] == floor[1] && floor[1] == floor[2], "{floor:?}");
    assert!(platform[0] > floor[0], "{platform:?} {floor:?}");
    assert!(ramp[0] > ramp[2] && ramp[3] == 255, "{ramp:?}");
    assert_eq!(pixel(48.0, 45.0)[3], 0, "no floor there");
    // Both pictures show the same square of the map, so one lies over the other.
    assert_eq!((map.x, map.z, map.size), (low.x, low.z, low.size));
    // A band with no floor is clear, and a side is held to the most.
    assert!(
        floors
            .minimap(100.0, 200.0, 16)
            .rgba
            .iter()
            .all(|b| *b == 0)
    );
    assert_eq!(floors.minimap(0.0, 1.0, 1_000_000).side, MOST_MINIMAP);
    assert_eq!(floors.minimap(0.0, 1.0, 0).side, 1);
}

#[test]
fn reading_the_floors_leaves_the_dungeon_as_it_was() {
    let d = doc(
        vec![drawn(&quad(0.0, 0.0, 5.0, 5.0, 1.0, 1.0), [0.0, 1.0, 0.0])],
        Some(&storeyed()),
    );
    let before = d.write().unwrap();
    let _ = (
        d.floors(None),
        d.floors(Some(FloorSource::Drawn)).minimap(-10.0, 20.0, 64),
    );
    assert_eq!(d.write().unwrap(), before);
}
