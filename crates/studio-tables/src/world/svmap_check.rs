//! What is wrong with a server map by the server's own rules. The table's Check, every
//! save and the 3D page use it. An error the opened file has already is a warning: it never blocks a save.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use super::svmap::{self, ServerMap};
use crate::tables::{Issue, Path, Step};

/// The server makes every monster of an area when it starts.
const MOST: u64 = 10_000;
/// The most of one monster in an area of today's maps.
const USUAL: u64 = 50;
/// The type of an NPC that walks its points.
const GUARD: u32 = 8;
// A list's field, and its name in the window (`MAP_LISTS` in tableNames.ts).
type List = (&'static str, &'static str);
const AREAS: List = ("monster_areas", "Monster areas");
const MONSTERS: List = ("monsters", "Monsters");
const NPCS: List = ("npcs", "NPCs");
const POINTS: List = ("points", "Points");
const PORTALS: List = ("portals", "Portals");
const RESPAWNS: List = ("respawn_areas", "Respawn areas");
const BOXES: List = ("boxes", "Boxes");
const LADDERS: List = ("ladders", "Ladders");
const NAMED: List = ("named_areas", "Named areas");
const OBJECTS: List = ("objects", "Other objects");

const CORNERS: [&str; 6] = ["x0", "y0", "z0", "x1", "y1", "z1"];
const POINT: [&str; 4] = ["x", "y", "z", "angle"];

#[derive(Clone, Copy, PartialEq)]
enum Level {
    /// Breaks any server.
    Any,
    Warning,
}

struct Problem {
    /// Its rule's name, which stays the same.
    rule: &'static str,
    level: Level,
    path: Path,
    /// The list and the row, as the window names them.
    at: String,
    what: String,
    /// The kind of problem, and the bits of the row it is in: the same in the opened file is the same problem.
    key: (String, Vec<u32>),
    /// A hash of the whole row of the map's list.
    whole: u64,
    old: bool,
}

/// A problem `issues` gives, and whether the opened file has it too.
pub struct Found {
    pub rule: &'static str,
    pub old: bool,
    pub issue: Issue,
}

/// What is wrong with `now`: errors, new warnings, and last what the opened file has too, with the number of those. `opened`
/// is the file as it was opened, also after a save: an error can not be saved first and then count as old.
pub fn issues(now: &ServerMap, opened: &ServerMap) -> (Vec<Issue>, usize) {
    let found = found(now, opened);
    let already = found.iter().filter(|f| f.old).count();
    (found.into_iter().map(|f| f.issue).collect(), already)
}

/// [`issues`], each with its rule.
pub fn found(now: &ServerMap, opened: &ServerMap) -> Vec<Found> {
    let mut found = problems(now);
    let (mut old, mut rows) = (HashMap::new(), HashSet::new());
    let before = match found.is_empty() {
        true => Vec::new(),
        false => problems(opened),
    };
    for problem in before {
        *old.entry(problem.key).or_insert(0usize) += 1;
        rows.insert(problem.whole);
    }
    // As often as the opened file has it, and rows nobody changed first: a new one like it is then the one that is named.
    for unchanged in [true, false] {
        for problem in &mut found {
            if rows.contains(&problem.whole) == unchanged
                && let Some(left) = old.get_mut(&problem.key).filter(|left| **left > 0)
            {
                *left -= 1;
                problem.old = true;
            }
        }
    }
    let blocks = |p: &Problem| p.level == Level::Any && !p.old;
    found.sort_by_key(|p| (!blocks(p), p.old));
    let issue = |p: Problem| Found {
        rule: p.rule,
        old: p.old,
        issue: Issue {
            severity: if blocks(&p) { "error" } else { "warning" },
            message: p.at + p.what.as_str(),
            path: p.path,
        },
    };
    found.into_iter().map(issue).collect()
}

fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|v| v.to_bits()).collect()
}

/// A row of the map's lists while its problems are written down.
struct Rows<'a> {
    found: &'a mut Vec<Problem>,
    list: List,
    index: usize,
    whole: u64,
}

impl<'a> Rows<'a> {
    fn new(found: &'a mut Vec<Problem>, list: List, index: usize, whole: &[u32]) -> Self {
        let mut hash = DefaultHasher::new();
        whole.hash(&mut hash);
        Self {
            found,
            list,
            index,
            whole: hash.finish(),
        }
    }

    /// A problem of the row, or of row `inner` of a list in it. `row` is the bits of the one it is in.
    fn add(
        &mut self,
        rule: &'static str,
        level: Level,
        inner: Option<(List, usize)>,
        row: &[u32],
        what: String,
    ) {
        self.add_as(rule, (what.clone(), row.to_vec()), level, inner, what);
    }

    /// As [`Rows::add`], when the problem can be the same with other words or in another row.
    fn add_as(
        &mut self,
        rule: &'static str,
        key: (String, Vec<u32>),
        level: Level,
        inner: Option<(List, usize)>,
        what: String,
    ) {
        let (mut path, mut at) = (Path::new(), Vec::new());
        for ((field, name), index) in std::iter::once((self.list, self.index)).chain(inner) {
            path.extend([Step::Field(field.to_owned()), Step::Index(index)]);
            at.push(format!("{name} row {index}"));
        }
        self.found.push(Problem {
            rule,
            level,
            path,
            at: at.join(", ") + ": ",
            what,
            key,
            whole: self.whole,
            old: false,
        });
    }

    /// Whether the numbers are finite; a problem for each that is not, or that is too large for the server: it makes whole
    /// numbers of 32 bits of x and z.
    fn numbers(
        &mut self,
        inner: Option<(List, usize)>,
        row: &[u32],
        names: &[&str],
        values: &[f32],
    ) -> bool {
        let advice = "type another number";
        for (name, value) in names.iter().zip(values) {
            if !value.is_finite() {
                let what = format!("{name} is no number ({value}): {advice}");
                self.add("not-a-number", Level::Any, inner, row, what);
            } else if value.abs() >= 2_147_483_648.0 {
                let what = format!("{name} is {value}, which is out of range: {advice}");
                self.add("out-of-range", Level::Warning, inner, row, what);
            }
        }
        values.iter().all(|v| v.is_finite())
    }
}

/// Whether a monster can appear in an area: the server tries `x0 + i`, `z0 + j`. Only steps
/// inside the map are looked at, however large the area is.
fn has_open_cell(map: &ServerMap, corners: &[f32; 6]) -> bool {
    let (width, depth) = svmap::spawn_size(corners);
    let steps = |from: f32, len: i32| {
        let from = f64::from(from);
        let first = (-from - 1.0).max(0.0) as i64;
        let end = (f64::from(map.size) - from + 1.0).min(f64::from(len)) as i64;
        (first..end).map(move |i| (from + i as f64) as f32)
    };
    steps(corners[2], depth).any(|z| steps(corners[0], width).any(|x| map.walkable(x, z)))
}

fn problems(map: &ServerMap) -> Vec<Problem> {
    let mut found = Vec::new();
    areas(map, &mut found);
    npcs(map, &mut found);
    for (i, p) in map.portals.iter().enumerate() {
        let mut place = bits(&[p.at, p.to].concat());
        place.extend([p.faction, p.map]);
        let mut row = Rows::new(&mut found, PORTALS, i, &place);
        row.numbers(None, &place, &POINT[..3], &p.at);
        row.numbers(None, &place, &["to_x", "to_y", "to_z"], &p.to);
    }
    respawns(map, &mut found);
    for (i, l) in map.ladders.iter().enumerate() {
        let mut row = Rows::new(&mut found, LADDERS, i, &bits(l));
        row.numbers(None, &bits(l), &POINT[..3], l);
    }
    for (i, n) in map.named.iter().enumerate() {
        let mut row = Rows::new(&mut found, NAMED, i, &bits(&n.corners));
        row.numbers(None, &bits(&n.corners), &CORNERS, &n.corners);
    }
    for (i, o) in map.objects.iter().enumerate() {
        let mut row = Rows::new(&mut found, OBJECTS, i, &bits(&o.at));
        row.numbers(None, &bits(&o.at), &POINT[..3], &o.at);
    }
    found
}

fn areas(map: &ServerMap, found: &mut Vec<Problem>) {
    for (i, area) in map.areas.iter().enumerate() {
        let corners = bits(&area.corners);
        let monsters = area.monsters.iter().flat_map(|m| [m.0 as u32, m.1]);
        let whole: Vec<u32> = corners.iter().copied().chain(monsters).collect();
        let mut row = Rows::new(found, AREAS, i, &whole);
        if row.numbers(None, &corners, &CORNERS, &area.corners)
            && !has_open_cell(map, &area.corners)
        {
            let what = "all of it is wall or outside the map, so no monster appears: move it or make it larger";
            row.add(
                "area-in-wall",
                Level::Warning,
                None,
                &corners,
                what.to_owned(),
            );
        }
        let mut totals: HashMap<i32, u64> = HashMap::new();
        for (k, &(id, count)) in area.monsters.iter().enumerate() {
            let (at, monster) = (Some((MONSTERS, k)), [id as u32, count]);
            let total = totals.entry(id).or_default();
            *total += u64::from(count);
            // Every row that adds to too many, so an old one hides no new one; the total is not what makes it that row.
            let (rule, level, kind, what) = match *total {
                _ if count == 0 => continue,
                n if n > MOST => (
                    "too-many-monsters",
                    Level::Any,
                    "too many",
                    format!(
                        "{total} of monster {id} in one area, and the server makes all of them when it starts: keep it at \
                         {MOST} or less"
                    ),
                ),
                n if n > USUAL => (
                    "many-monsters",
                    Level::Warning,
                    "a lot",
                    format!(
                        "{total} of monster {id} in one area is a lot (the game's maps have up to {USUAL}): check the count"
                    ),
                ),
                _ => continue,
            };
            row.add_as(rule, (kind.to_owned(), monster.to_vec()), level, at, what);
        }
    }
}

fn npcs(map: &ServerMap, found: &mut Vec<Problem>) {
    for (i, npc) in map.npcs.iter().enumerate() {
        let points: Vec<u32> = npc.points.iter().flat_map(|p| bits(p)).collect();
        let whole = [&[npc.kind, npc.id], &points[..]].concat();
        let mut row = Rows::new(found, NPCS, i, &whole);
        let mut finite = true;
        for (k, p) in npc.points.iter().enumerate() {
            finite &= row.numbers(Some((POINTS, k)), &bits(p), &POINT, p);
        }
        // It never thinks.
        if let Some(p) = npc.points.first().filter(|_| npc.kind == GUARD && finite)
            && !map.walkable(p[0], p[2])
        {
            let what = "this guard starts in a wall, so it never moves: move its first point";
            row.add(
                "guard-in-wall",
                Level::Warning,
                None,
                &whole,
                what.to_owned(),
            );
        }
    }
}

fn respawns(map: &ServerMap, found: &mut Vec<Problem>) {
    for (i, area) in map.respawns.iter().enumerate() {
        let own = [area.faction, area.unread];
        let boxes: Vec<u32> = area.boxes.iter().flat_map(|b| bits(b)).collect();
        let mut row = Rows::new(found, RESPAWNS, i, &[&own, &boxes[..]].concat());
        // The server divides by the number of boxes, and by a box's width and depth.
        if area.boxes.is_empty() {
            let what = "it has no box, and the server fails when it puts a dead player there: add a box or remove the row";
            row.add("respawn-no-box", Level::Any, None, &own, what.to_owned());
        }
        for (k, b) in area.boxes.iter().enumerate() {
            let (at, bits) = (Some((BOXES, k)), bits(b));
            if !row.numbers(at, &bits, &CORNERS, b) {
                continue;
            }
            let long = |from: f32, to: f32| f64::from(to) - f64::from(from) >= 1.0;
            if !long(b[0], b[3]) || !long(b[2], b[5]) {
                let what = "it is less than 1 wide or deep, so the server fails or puts a dead player beside it: make x1 and \
                            z1 at least 1 more than x0 and z0";
                row.add("respawn-box-small", Level::Any, at, &bits, what.to_owned());
            }
            let size = map.size as f32;
            if ![b[0], b[2], b[3], b[5]]
                .iter()
                .all(|v| (0.0..size).contains(v))
            {
                let what = format!(
                    "it reaches outside the map: keep x and z at 0 or more and below {size}"
                );
                row.add("respawn-box-outside", Level::Warning, at, &bits, what);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
