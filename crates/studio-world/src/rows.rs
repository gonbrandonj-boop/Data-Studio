//! Each half of a map as lists of rows in words, and what changed between two of them, row by row.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use studio_formats::world::scene::World;
use studio_formats::world::svmap::ServerMap;

/// The most changes kept for one half of one save; the rest are counted.
const MOST_CHANGES: usize = 200;
/// The most values named in one row's change.
const MOST_VALUES: usize = 4;

/// A list of a half: its key (the table's list, or the client page's layer), its name, and each row as named values.
#[derive(Debug, Clone, PartialEq)]
pub struct List {
    pub key: String,
    pub label: String,
    pub rows: Vec<Vec<(String, String)>>,
}

/// One change of a row (or of a whole part, with no row), in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub list: String,
    pub row: Option<usize>,
    pub words: String,
}

fn list(key: &str, label: &str, rows: Vec<Vec<(String, String)>>) -> List {
    List {
        key: key.to_owned(),
        label: label.to_owned(),
        rows,
    }
}

fn named(names: &[&str], values: &[f32]) -> Vec<(String, String)> {
    names
        .iter()
        .zip(values)
        .map(|(n, v)| ((*n).to_owned(), v.to_string()))
        .collect()
}

fn one(name: &str, value: impl ToString) -> (String, String) {
    (name.to_owned(), value.to_string())
}

const XYZ: [&str; 3] = ["x", "y", "z"];
const CORNERS: [&str; 6] = ["x0", "y0", "z0", "x1", "y1", "z1"];

/// The server half's lists, keyed as the table names them.
pub fn server_rows(map: &ServerMap) -> Vec<List> {
    let portals = map.portals.iter().map(|p| {
        let mut row = named(&XYZ, &p.at);
        row.extend([
            one("faction", p.faction),
            one("lowest level", p.min_level),
            one("highest level", p.max_level),
            one("map", p.map),
        ]);
        row.extend(named(&["to x", "to y", "to z"], &p.to));
        row
    });
    let npcs = map.npcs.iter().map(|n| {
        let points: Vec<String> = n
            .points
            .iter()
            .map(|p| format!("{} {} {}", p[0], p[1], p[2]))
            .collect();
        vec![
            one("type", n.kind),
            one("id", n.id),
            one("points", points.join("; ")),
        ]
    });
    let areas = map.areas.iter().map(|a| {
        let mut row = named(&CORNERS, &a.corners);
        let monsters: Vec<String> = a
            .monsters
            .iter()
            .map(|(id, n)| format!("{n} of {id}"))
            .collect();
        row.push(one("monsters", monsters.join(", ")));
        row
    });
    let respawns = map.respawns.iter().map(|r| {
        let boxes: Vec<String> = r.boxes.iter().map(|b| format!("{b:?}")).collect();
        vec![one("faction", r.faction), one("boxes", boxes.join("; "))]
    });
    let named_areas = map.named.iter().map(|n| {
        let mut row = named(&CORNERS, &n.corners);
        row.extend([
            one("name", n.name),
            one("b1", n.b1),
            one("b2", n.b2),
            one("w", n.w),
        ]);
        row
    });
    let objects = map.objects.iter().map(|o| {
        let mut row = named(&XYZ, &o.at);
        row.extend([one("c", o.c), one("d", o.d)]);
        row
    });
    let walls = vec![vec![
        one("size", map.size),
        one(
            "walls",
            hex::encode(&studio_formats::crypto::sha256(&map.walls)[..8]),
        ),
    ]];
    vec![
        list("portals", "Portals", portals.collect()),
        list("npcs", "NPCs", npcs.collect()),
        list("monster_areas", "Monster areas", areas.collect()),
        list("respawn_areas", "Respawn areas", respawns.collect()),
        list(
            "ladders",
            "Ladders",
            map.ladders.iter().map(|l| named(&XYZ, l)).collect(),
        ),
        list("named_areas", "Named areas", named_areas.collect()),
        list("objects", "Other objects", objects.collect()),
        list("walls", "Size and walls", walls),
    ]
}

/// A value as named values: an object's fields by their paths, everything else as one value.
fn flatten(prefix: &str, value: &Value, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(fields) => {
            for (k, v) in fields {
                let name = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix} {k}")
                };
                flatten(&name, v, out);
            }
        }
        Value::String(s) => out.push((prefix.to_owned(), s.clone())),
        other => out.push((prefix.to_owned(), other.to_string())),
    }
}

fn rows_of<T: Serialize>(items: &[T]) -> Vec<Vec<(String, String)>> {
    let row = |item: &T| {
        let mut out = Vec::new();
        match serde_json::to_value(item) {
            Ok(v) => flatten("", &v, &mut out),
            Err(e) => out.push(("row".to_owned(), e.to_string())),
        }
        out
    };
    items.iter().map(row).collect()
}

/// The client half's lists, keyed as the client page's layers name them. The ground is one row: its heights,
/// materials, layers and water by their SHA-256.
pub fn client_rows(world: &World) -> Vec<List> {
    let sha = |bytes: &[u8]| hex::encode(&studio_formats::crypto::sha256(bytes)[..8]);
    let heights: Vec<u8> = world.heights.iter().flat_map(|h| h.to_le_bytes()).collect();
    let layers = serde_json::to_vec(&world.layers).unwrap_or_default();
    let ground = vec![
        one("field", world.field),
        one("extent", world.extent),
        one("heights", sha(&heights)),
        one("materials", sha(&world.materials)),
        one("layers", sha(&layers)),
        one("water", sha(&world.water)),
    ];
    let mut out = vec![
        list("portals", "Portals", rows_of(&world.portals)),
        list("npcs", "NPCs", rows_of(&world.npcs)),
        list("namedBoxes", "Named boxes", rows_of(&world.named_boxes)),
        list(
            "objects",
            "Objects",
            named_rows(&world.objects, |o| text(&o.model)),
        ),
        list("effects", "Effects", rows_of(&world.effects)),
        list("sounds", "Sounds", rows_of(&world.sounds)),
        list("music", "Music zones", rows_of(&world.music_zones)),
        list("soundZones", "Sound zones", rows_of(&world.sound_zones)),
        list("mani", "Moving buildings", rows_of(&world.mani_rows)),
        list("ground", "Ground", vec![ground]),
    ];
    for (i, p) in world.placements.iter().enumerate() {
        // A row is the file it names, not that file's number among this version's names: the same map with its names
        // in another order, or another client's copy of it, is then the same rows.
        let name =
            |r: &studio_formats::world::scene::PlacementRow| match p.names.get(r.index as usize) {
                Some(n) => text(n),
                None => format!("no file (number {})", r.index),
            };
        out.push(list(
            &format!("placements {i}"),
            &format!("Placements {}", i + 1),
            named_rows(&p.rows, name),
        ));
    }
    out
}

/// A file's name as rows are compared by it: its text, in lower case (the client finds a file in either case).
fn text(name: &[u8]) -> String {
    studio_formats::file_name::decode_ansi(name).to_lowercase()
}

/// [`rows_of`], with each row's `model` (the bytes of a name) or `index` (a number among the names) given as the file
/// `name` says the row names.
fn named_rows<T: Serialize>(
    items: &[T],
    name: impl Fn(&T) -> String,
) -> Vec<Vec<(String, String)>> {
    let mut rows = rows_of(items);
    for (row, item) in rows.iter_mut().zip(items) {
        row.retain(|(n, _)| n != "model" && n != "index");
        row.insert(0, one("model", name(item)));
    }
    rows
}

fn row_change(before: &[(String, String)], after: &[(String, String)]) -> Option<String> {
    if before == after {
        return None;
    }
    let was = |name: &str| {
        before
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    let differ: Vec<String> = after
        .iter()
        .filter(|(n, v)| was(n) != Some(v.as_str()))
        .map(|(n, v)| format!("{n} {} to {v}", was(n).unwrap_or("none")))
        .collect();
    let shown = differ.len().min(MOST_VALUES);
    let more = match differ.len() - shown {
        0 => String::new(),
        n => format!(", and {n} more"),
    };
    Some(if differ.is_empty() {
        "changed".to_owned()
    } else {
        differ[..shown].join(", ") + more.as_str()
    })
}

/// What changed from `before` to `after`, row by row in the order of the lists; past [`MOST_CHANGES`] only counted.
/// The second value is how many more there were.
pub fn changes(before: &[List], after: &[List]) -> (Vec<Change>, usize) {
    let mut out = Vec::new();
    let empty = List {
        key: String::new(),
        label: String::new(),
        rows: Vec::new(),
    };
    let keys = after.iter().chain(
        before
            .iter()
            .filter(|b| after.iter().all(|a| a.key != b.key)),
    );
    for l in keys {
        let b = before.iter().find(|x| x.key == l.key).unwrap_or(&empty);
        let a = after.iter().find(|x| x.key == l.key).unwrap_or(&empty);
        for row in 0..a.rows.len().max(b.rows.len()) {
            let words = match (b.rows.get(row), a.rows.get(row)) {
                (Some(was), Some(now)) => match row_change(was, now) {
                    Some(w) => w,
                    None => continue,
                },
                (None, Some(_)) => "added".to_owned(),
                (Some(_), None) => "taken out".to_owned(),
                (None, None) => continue,
            };
            out.push(Change {
                list: l.key.clone(),
                row: Some(row),
                words: format!("{} row {row}: {words}", l.label),
            });
        }
    }
    let more = out.len().saturating_sub(MOST_CHANGES);
    out.truncate(MOST_CHANGES);
    (out, more)
}
