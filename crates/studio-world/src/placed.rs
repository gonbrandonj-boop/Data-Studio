//! What is wrong with the models placed on the client's map: a row the game makes no rotation of, two rows that are
//! one model in one place, and, on a field, a row off the field, above its ground or under it.
//!
//! Only the first is the game's own (`placement_basis`, the loader's arithmetic). The distances of the others are
//! the studio's rulings: the game has no such check, so each problem says the distance it measured and nobody takes
//! it for the game's word. A row is measured at its own point (where the file places the model), not at the model's
//! lowest corner: this crate reads no model files.

use std::collections::HashMap;

use studio_formats::legacy::world_write::ground::height_at;
use studio_formats::world::scene::{PlacementOutcome, World, placement_basis};

use crate::Half;
use crate::problems::Found;

/// The client page's layer of each placement list (`PLACEMENT_LISTS`' order), and what the page calls a row of it.
const LISTS: [(&str, &str); 7] = [
    ("pl:0", "Building"),
    ("pl:1", "Shape"),
    ("pl:2", "Tree"),
    ("pl:3", "Grass"),
    ("pl:4", "VAni (type 3)"),
    ("pl:5", "VAni (type 0)"),
    ("pl:6", "Dungeon part"),
];
/// Two rows of one model nearer than this on every axis, facing within [`SAME_WAY`] of each other, are one twice.
const SAME_PLACE: f32 = 0.02;
/// The cosine of one degree.
const SAME_WAY: f32 = 0.999_847_7;
/// A row this far above the ground under it is said to float; this far under it, to be buried. Trees and grass
/// stand on the ground; a building, a shape or a moving model may stand on another, on a wall or over water, so only
/// a distance no model's own height explains is said.
const FLOATS: [f32; 7] = [60.0, 60.0, 6.0, 3.0, 60.0, 60.0, f32::INFINITY];
const BURIED: [f32; 7] = [30.0, 30.0, 6.0, 3.0, 30.0, 30.0, f32::INFINITY];
/// The most rows one rule names in one list; the rest are counted in one line.
const MOST_OF_A_KIND: usize = 100;

/// One rule's findings in one list: the first [`MOST_OF_A_KIND`] each a problem, the others counted.
struct Kind<'a> {
    found: &'a mut Found,
    layer: &'static str,
    rule: &'static str,
    said: usize,
    more: usize,
    first_more: usize,
}

impl<'a> Kind<'a> {
    fn new(found: &'a mut Found, layer: &'static str, rule: &'static str) -> Self {
        Kind {
            found,
            layer,
            rule,
            said: 0,
            more: 0,
            first_more: 0,
        }
    }

    fn add(&mut self, row: usize, words: String) {
        if self.said < MOST_OF_A_KIND {
            self.said += 1;
            return self
                .found
                .add(Half::Client, self.layer, row, self.rule, words);
        }
        if self.more == 0 {
            self.first_more = row;
        }
        self.more += 1;
    }

    /// The line for the rows not named, if any: it goes to the first of them.
    fn end(self, what: &str) {
        if self.more > 0 {
            let words = format!(
                "{} more {what}: row {} is the first of them",
                self.more, self.first_more
            );
            self.found
                .add(Half::Client, self.layer, self.first_more, self.rule, words);
        }
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `v` at length one; `None` when it has no length or is not a number.
fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let long = dot(v, v).sqrt();
    (long.is_finite() && long > 0.0).then(|| [v[0] / long, v[1] / long, v[2] / long])
}

/// A row as the checks read it: its model, its point, the way it faces and its up.
#[derive(Clone, Copy)]
struct Row {
    model: u64,
    at: [f32; 3],
    forward: [f32; 3],
    up: [f32; 3],
}

/// The most rows of one model kept for one cell of [`twice`].
const MOST_IN_A_CELL: usize = 64;

/// The rows that are an earlier row again: the same model, the same point within [`SAME_PLACE`], the same facing
/// within a degree. Each with the earlier row it repeats.
fn twice(rows: &[Row]) -> Vec<(usize, usize)> {
    // By model and the cell of its point, twice SAME_PLACE a side: a row's twin is in its cell or one beside it,
    // with room for the rounding of the division.
    let cell = |v: f32| (v / (2.0 * SAME_PLACE)).floor() as i64;
    let same_way = |a: [f32; 3], b: [f32; 3]| match (unit(a), unit(b)) {
        (Some(a), Some(b)) => dot(a, b) >= SAME_WAY,
        // Two rows with no direction at all are as alike as rows get.
        (None, None) => true,
        _ => false,
    };
    let mut cells: HashMap<(u64, [i64; 3]), Vec<usize>> = HashMap::new();
    let mut out = Vec::new();
    for (i, a) in rows.iter().enumerate() {
        if !a.at.iter().all(|v| v.is_finite()) {
            continue;
        }
        let at = a.at.map(cell);
        // The earliest row before this one that it repeats: a row that repeats several is said once, with that one.
        let mut first: Option<usize> = None;
        for beside in 0..27i64 {
            let step = [beside % 3 - 1, beside / 3 % 3 - 1, beside / 9 - 1];
            let key = [0, 1, 2].map(|n| at[n].saturating_add(step[n]));
            for &j in cells.get(&(a.model, key)).into_iter().flatten() {
                if first.is_some_and(|f| j >= f) {
                    break;
                }
                let b = rows[j];
                let near = (0..3).all(|n| (a.at[n] - b.at[n]).abs() <= SAME_PLACE);
                if near && same_way(a.forward, b.forward) && same_way(a.up, b.up) {
                    first = Some(j);
                    break;
                }
            }
        }
        out.extend(first.map(|j| (i, j)));
        // shortcut: past MOST_IN_A_CELL rows of one model in one cell the later ones are not compared with each
        // other (a file made to cost the square of its rows); each is still compared with the first of them.
        let own = cells.entry((a.model, at)).or_default();
        if own.len() < MOST_IN_A_CELL {
            own.push(i);
        }
    }
    out
}

/// What is wrong with the rows of one list. `ground`: a field's side and heights. `float` and `buried`: the distances
/// said (infinite: not measured).
#[allow(clippy::too_many_arguments)]
fn list(
    found: &mut Found,
    layer: &'static str,
    name: &str,
    rows: &[Row],
    placements: impl Fn(usize) -> PlacementOutcome,
    ground: Option<(usize, &[u16])>,
    float: f32,
    buried: f32,
) {
    // A rotation the game cannot make. `Throws` is the one that stops the whole map loading: the save refuses it
    // too, so it is met only in a file made elsewhere.
    let mut turn = Kind::new(found, layer, "bad-rotation");
    for (i, r) in rows.iter().enumerate() {
        let numbers = r.at.iter().chain(&r.forward).chain(&r.up);
        if !numbers.clone().all(|v| v.is_finite()) {
            turn.add(
                i,
                format!("{name} {i}: a value of its place is not a number"),
            );
            continue;
        }
        match placements(i) {
            PlacementOutcome::Placed(_) => {}
            PlacementOutcome::Degenerate => turn.add(
                i,
                format!("{name} {i}: its forward and up make no rotation (one has no length, or they point the same way), so the game draws nothing of it"),
            ),
            PlacementOutcome::Throws => turn.add(
                i,
                format!("{name} {i}: its forward and up make no rotation the game's loader accepts: the map would not load"),
            ),
        }
    }
    turn.end(&format!("rows of {layer} have no rotation"));

    let mut again = Kind::new(found, layer, "placed-twice");
    for (i, first) in twice(rows) {
        again.add(
            i,
            format!("{name} {i}: the same model in the same place as row {first}"),
        );
    }
    again.end("rows are a model placed twice");

    let Some((side, heights)) = ground else {
        return;
    };
    let on: Vec<Option<f32>> = (rows.iter())
        .map(|r| height_at(side, heights, r.at[0], r.at[2]))
        .collect();
    let mut off = Kind::new(found, layer, "off-map");
    for (i, r) in rows.iter().enumerate() {
        if on[i].is_none() && r.at.iter().all(|v| v.is_finite()) {
            off.add(i, format!("{name} {i}: it stands off the field"));
        }
    }
    off.end("rows stand off the field");
    let mut above = Kind::new(found, layer, "floating");
    for (i, r) in rows.iter().enumerate() {
        let by = on[i].map_or(0.0, |g| r.at[1] - g);
        if by > float {
            above.add(
                i,
                format!("{name} {i}: its point is {by:.1} above the ground under it (more than {float} is said)"),
            );
        }
    }
    above.end("rows are far above the ground");
    let mut under = Kind::new(found, layer, "underground");
    for (i, r) in rows.iter().enumerate() {
        let by = on[i].map_or(0.0, |g| g - r.at[1]);
        if by > buried {
            under.add(
                i,
                format!(
                    "{name} {i}: its point is {by:.1} under the ground (more than {buried} is said)"
                ),
            );
        }
    }
    under.end("rows are far under the ground");
}

/// The problems of the placed models of `world`: its seven placement lists and its objects.
pub(crate) fn placed(world: &World, found: &mut Found) {
    let side = (world.heights.len() as f64).sqrt() as usize;
    let ground = (world.field && side >= 2 && side * side == world.heights.len())
        .then_some((side, world.heights.as_slice()));
    let v = |p: studio_formats::world::codec::Vec3| [p.x, p.y, p.z];
    for (k, l) in world.placements.iter().enumerate().take(LISTS.len()) {
        let rows: Vec<Row> = (l.rows.iter())
            .map(|r| Row {
                model: u64::from(r.index),
                at: v(r.placement.position),
                forward: v(r.placement.forward),
                up: v(r.placement.up),
            })
            .collect();
        let (layer, name) = LISTS[k];
        list(
            found,
            layer,
            name,
            &rows,
            |i| placement_basis(&l.rows[i].placement),
            ground,
            FLOATS[k],
            BURIED[k],
        );
    }
    // The objects (ladders and the like) name their model by its file: the same file is the same model.
    let mut names: Vec<&[u8]> = world.objects.iter().map(|o| o.model.as_slice()).collect();
    names.sort_unstable();
    names.dedup();
    let rows: Vec<Row> = (world.objects.iter())
        .map(|o| Row {
            model: names.binary_search(&o.model.as_slice()).unwrap_or(0) as u64,
            at: v(o.placement.position),
            forward: v(o.placement.forward),
            up: v(o.placement.up),
        })
        .collect();
    list(
        found,
        "objects",
        "Object",
        &rows,
        |i| placement_basis(&world.objects[i].placement),
        ground,
        f32::INFINITY,
        f32::INFINITY,
    );
}
