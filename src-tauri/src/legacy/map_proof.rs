//! What each edit of a map owns, for the proof a save makes of it (`world_write::proof`): against the file as it
//! was just before the edit, nothing changed but what is named here, and every value it set holds what was typed.
//! An edit that fails its proof is refused with every edit kept; nothing is written.

use studio_formats::legacy::world_write::proof::{Added, Allowed, accounted, prove};
use studio_formats::legacy::world_write::{self as ww, Form, ground::STANDING};
use studio_formats::tables::text::{CodePage, parse_codepage};

use super::{Op, ground};
use crate::error::{CommandError, CommandResult};

/// The code of an edit whose proof failed.
pub(crate) const UNPROVEN: &str = "unproven";

/// Whether `op` puts rows in or takes them out, or may make a row longer or shorter: the edits that move bytes.
pub(super) fn structural(op: &Op) -> bool {
    match op {
        Op::Add { .. }
        | Op::Delete { .. }
        | Op::AddBox { .. }
        | Op::AppendRow { .. }
        | Op::RemoveRow { .. }
        | Op::Replace { .. }
        | Op::Layer(_) => true,
        Op::Scatter(r) => !r.places.is_empty(),
        // A zone's text is counted, so its row grows and shrinks with it.
        Op::Set { column, also, .. } => column == "text" || also.iter().any(|a| a.column == "text"),
        Op::Rename { .. }
        | Op::Heights { .. }
        | Op::Ground(_)
        | Op::Paint(_)
        | Op::Line(_)
        | Op::Cover(_)
        | Op::Water(_) => false,
    }
}

/// Refused, with nothing changed, when `bytes` cannot be accounted for byte by byte: no row is put in such a file or
/// taken out of it, since what lies around the row could not be proven kept. Values can still be set in it.
pub(super) fn gate(form: Form, title: &str, bytes: &[u8]) -> CommandResult<()> {
    accounted(form, bytes).map(|_| ()).map_err(|why| {
        CommandError::new(
            UNPROVEN,
            format!(
                "{title} takes no added or removed rows: {why}. Nothing was changed. Values of the rows it has can \
                 still be set."
            ),
        )
    })
}

/// The height of every place that stands on the ground may change: the places follow it.
fn follow(a: &mut Allowed) {
    for key in STANDING {
        a.rows(key).columns.push("y".to_owned());
    }
}

/// A place a row is added at when its edit names none: at 0, facing along z, upright (`apply`'s).
const NO_PLACE: [f32; 9] = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0];
/// An NPC row's bytes before its patrol count (`map_edit_rows.rs`).
const NPC_FIXED: usize = 24;
/// What a new sound's radius is, and a new music zone's box round its place: half its side, how far below the place
/// it starts and how far above it ends (`world_write/added.rs`).
const NEW_SOUND_RADIUS: f32 = 10.0;
const NEW_ZONE: (f32, f32, f32) = (32.0, 50.0, 200.0);
/// The highest level a new portal is for (`world_write/rows.rs` `PortalOwn::default`).
const NEW_PORTAL_HIGHEST: u16 = 999;
/// The bytes of a sound row, a music zone row and a portal row (`layout.rs`).
const SOUND_ROW: usize = 20;
const ZONE_ROW: usize = 36;
const PORTAL_ROW: usize = 556;

/// Where `name` is among the names of name list `key` (the client does not tell the case of letters), else the place
/// after the last, and whether it is new there.
fn named(map: &ww::Map, bytes: &[u8], key: &str, name: &[u8]) -> Option<(usize, bool)> {
    let names = map.name_list(key).ok()?;
    let found =
        (names.slots.iter()).position(|&s| ww::slot_text(bytes, s).eq_ignore_ascii_case(name));
    Some((found.unwrap_or(names.slots.len()), found.is_none()))
}

/// The bytes row `row` of `list` holds, when the list has it.
fn row_bytes<'a>(list: &ww::List, bytes: &'a [u8], row: usize) -> Option<&'a [u8]> {
    bytes.get(*list.rows.get(row)?..*list.ends.get(row)?)
}

/// A value of an added row: the column's key and the bytes it holds.
fn said(key: &str, bytes: impl Into<Vec<u8>>) -> (String, Option<Vec<u8>>) {
    (key.to_owned(), Some(bytes.into()))
}

/// A file's index as a row stores it.
fn word(index: usize) -> Option<[u8; 4]> {
    u32::try_from(index).ok().map(u32::to_le_bytes)
}

/// The nine values of a place, each under its column of `list`: those after its first column, or its first nine.
fn placed(list: &ww::List, skip: usize, place: [f32; 9]) -> Vec<(String, Option<Vec<u8>>)> {
    (list.columns.iter().skip(skip).take(9))
        .zip(place)
        .map(|(c, v)| said(c.key, v.to_le_bytes()))
        .collect()
}

/// A row an edit adds, and the name it adds with it: the name list's key and the name.
type RowAndName = (Added, Option<(&'static str, Vec<u8>)>);

/// The row an `Add` puts after the last of its list, and the name it adds: what the edit says of each.
fn added_file(
    map: &ww::Map,
    before: &[u8],
    page: CodePage,
    (list, name): (&str, &str),
    like: Option<usize>,
    place: Option<[f32; 9]>,
) -> Option<RowAndName> {
    let l = map.list(list).ok()?;
    let name = parse_codepage(name, page).ok()?;
    let copied = like.and_then(|k| row_bytes(l, before, k));
    if list == "effects" {
        let sequence: i32 = std::str::from_utf8(&name).ok()?.trim().parse().ok()?;
        let mut cells = placed(l, 0, place.unwrap_or(NO_PLACE));
        cells.push(said("sequence", sequence.to_le_bytes()));
        let rest = copied.map(<[u8]>::to_vec);
        return Some((Added { cells, rest }, None));
    }
    if ww::ADDED_LISTS.contains(&list) {
        // A music zone or a sound: its file and where it is; a zone's box is laid round the place by the writer.
        let key = l.names?;
        let (index, new) = named(map, before, key, &name)?;
        let [x, y, z, ..] = place.unwrap_or(NO_PLACE);
        let mut cells = vec![said("file", word(index)?)];
        // What the row holds beside its file and its place: row `like`'s, else what a new one starts with.
        let mut rest = match copied {
            Some(row) => row.to_vec(),
            None => vec![
                0;
                if list == "sounds" {
                    SOUND_ROW
                } else {
                    ZONE_ROW
                }
            ],
        };
        match list {
            "sounds" => {
                cells.extend([("x", x), ("y", y), ("z", z)].map(|(k, v)| said(k, v.to_le_bytes())));
                if copied.is_none() {
                    rest.get_mut(16..20)?
                        .copy_from_slice(&NEW_SOUND_RADIUS.to_le_bytes());
                }
            }
            _ => {
                // A zone copied keeps its size and its heights, centred on the place; a new one is a box round it.
                let (half_x, half_z, low, high) = match copied {
                    Some(row) => {
                        let f = |k: usize| {
                            Some(f32::from_le_bytes(
                                row.get(k * 4..k * 4 + 4)?.try_into().ok()?,
                            ))
                        };
                        ((f(3)? - f(0)?) / 2.0, (f(5)? - f(2)?) / 2.0, f(1)?, f(4)?)
                    }
                    None => (NEW_ZONE.0, NEW_ZONE.0, y - NEW_ZONE.1, y + NEW_ZONE.2),
                };
                let sides = [x - half_x, low, z - half_z, x + half_x, high, z + half_z];
                let keys = ["minX", "minY", "minZ", "maxX", "maxY", "maxZ"];
                cells.extend(
                    keys.iter()
                        .zip(sides)
                        .map(|(k, v)| said(k, v.to_le_bytes())),
                );
            }
        }
        let rest = Some(rest);
        return Some((Added { cells, rest }, new.then_some((key, name))));
    }
    // A placement or an object: its file's index, then the place: the one given, else row `like`'s, else none.
    let key = map.name_list(list).ok()?.key;
    let (index, new) = named(map, before, key, &name)?;
    let place = match (place, copied) {
        (Some(place), _) => place,
        (None, Some(row)) => {
            let mut place = NO_PLACE;
            for (v, c) in place.iter_mut().zip(l.columns.iter().skip(1).take(9)) {
                *v = f32::from_le_bytes(row.get(c.at..c.at + 4)?.try_into().ok()?);
            }
            place
        }
        (None, None) => NO_PLACE,
    };
    let mut row = word(index)?.to_vec();
    place.iter().for_each(|v| row.extend(v.to_le_bytes()));
    let added = Added {
        cells: Vec::new(),
        rest: Some(row),
    };
    Some((added, new.then_some((key, name))))
}

/// The row an `AppendRow` puts after the last portal or NPC.
fn appended(map: &ww::Map, before: &[u8], list: &str, like: Option<usize>) -> Option<Added> {
    let l = map.list(list).ok()?;
    let copied = match like {
        Some(k) => Some(row_bytes(l, before, k)?),
        None => None,
    };
    match list {
        // An NPC: row `like`'s type, id, place and angle, else zeros; then no patrol point.
        "npcs" => {
            let mut row = match copied {
                Some(row) => row.get(..NPC_FIXED)?.to_vec(),
                None => vec![0; NPC_FIXED],
            };
            row.extend(0u32.to_le_bytes());
            Some(Added {
                cells: Vec::new(),
                rest: Some(row),
            })
        }
        // A portal, whole: row `like`'s values, else a box of no size at 0 to map 0 for both sides at levels 0 to
        // 999; and nothing in the bytes no value stands in (its two texts and its map's high byte, `rows.rs` `FILL`).
        "portals" => {
            let mut row = match copied {
                Some(row) => row.to_vec(),
                None => {
                    let mut row = vec![0; PORTAL_ROW];
                    row.get_mut(538..540)?
                        .copy_from_slice(&NEW_PORTAL_HIGHEST.to_le_bytes());
                    row
                }
            };
            row.get_mut(28..532)?.fill(0);
            *row.get_mut(543)? = 0;
            Some(Added {
                cells: Vec::new(),
                rest: Some(row),
            })
        }
        _ => None,
    }
}

/// The row an `AddBox` puts after the last sound zone or named box, whole, and the sound names it adds.
fn added_box(
    map: &ww::Map,
    before: &[u8],
    page: CodePage,
    list: &str,
    (minimum, maximum): ([f32; 3], [f32; 3]),
    names: &[String],
    kind: Option<u32>,
) -> Option<(Added, Vec<Vec<u8>>)> {
    let names = (names.iter())
        .map(|n| parse_codepage(n, page).ok())
        .collect::<Option<Vec<Vec<u8>>>>()?;
    let mut row: Vec<u8> = (minimum.iter().chain(&maximum))
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let mut new: Vec<Vec<u8>> = Vec::new();
    match (list, names.as_slice()) {
        ("soundZones", _) => {
            let held = map.name_list("sounds").ok()?.slots.len();
            row.extend(word(names.len())?);
            for name in &names {
                let index = match named(map, before, "sounds", name)? {
                    (at, false) => at,
                    (_, true) => {
                        let among = new.iter().position(|n| n.eq_ignore_ascii_case(name));
                        held + among.unwrap_or_else(|| {
                            new.push(name.clone());
                            new.len() - 1
                        })
                    }
                };
                row.extend(i32::try_from(index).ok()?.to_le_bytes());
            }
        }
        // Unturned, its name alone in its 256 bytes, the 256 the reader passes over empty, its type, four zeros.
        ("areas", [name]) if name.len() < 256 => {
            row.extend(0f32.to_le_bytes());
            let mut slot = [0u8; 256];
            slot[..name.len()].copy_from_slice(name);
            row.extend(slot);
            row.extend([0u8; 256]);
            row.extend(kind.unwrap_or(0).to_le_bytes());
            row.extend([0u8; 4]);
        }
        _ => return None,
    }
    let added = Added {
        cells: Vec::new(),
        rest: Some(row),
    };
    Some((added, new))
}

/// The rows of `list` whose first word is `file`: the places of a file (a moving building's first word is its
/// building).
fn naming(map: &ww::Map, before: &[u8], list: &str, file: usize) -> Vec<usize> {
    let Ok(l) = map.list(list) else {
        return Vec::new();
    };
    let first = |row: usize| {
        (row_bytes(l, before, row).and_then(|b| b.get(..4)))
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    (0..l.rows.len())
        .filter(|&row| first(row) == Some(file))
        .collect()
}

/// A row whose edit could not be read here for what it says: counted, so the list still holds exactly one more, and
/// nothing said of what it holds. The writer refuses such an edit before any proof is made of it.
fn unsaid() -> Added {
    Added::default()
}

/// What `op` owns in the file `before` it. A line or a rule owns nothing here: they are laid after every other edit
/// ([`laid`]).
pub(super) fn owned(form: Form, page: CodePage, before: &[u8], op: &Op) -> Allowed {
    let mut a = Allowed::default();
    let Ok(map) = ww::map(form, before) else {
        return a;
    };
    match op {
        Op::Set {
            list,
            row,
            column,
            value,
            also,
            ..
        } => {
            let columns = map.list(list).map(|l| l.columns).unwrap_or(&[]);
            let set =
                std::iter::once((column, value)).chain(also.iter().map(|a| (&a.column, &a.value)));
            for (column, value) in set {
                // What the value is as the file stores it; an edit the writer refused is not proven at all.
                let holds = match columns.iter().find(|c| c.key == column).map(|c| c.kind) {
                    Some(ww::Kind::Text | ww::Kind::Tail) => parse_codepage(value, page).ok(),
                    Some(kind) => ww::number(kind, value).ok(),
                    None => None,
                };
                a.rows(list).cells.push((*row, column.clone(), holds));
            }
        }
        Op::Rename {
            names, at, name, ..
        } => a
            .names(names)
            .changed
            .push((*at, parse_codepage(name, page).ok())),
        Op::Add {
            list,
            name,
            like,
            place,
            ..
        } => match added_file(&map, before, page, (list, name), *like, *place) {
            Some((row, new)) => {
                a.rows(list).added.push(row);
                if let Some((key, name)) = new {
                    a.names(key).added.push(name);
                }
            }
            None => a.rows(list).added.push(unsaid()),
        },
        Op::Delete { list, at, .. } => {
            a.rows(list).gone = naming(&map, before, list, *at);
            // A building goes with its moving buildings (`delete_file`).
            if list == "place0" {
                a.rows("mani").gone = naming(&map, before, "mani", *at);
            }
            // Its name goes only when it is the list's last: no other file's number moves.
            let names = map.name_list(list).map_or(0, |n| n.slots.len());
            a.names(list).last_removed = *at + 1 == names;
        }
        Op::AddBox {
            list,
            minimum,
            maximum,
            names,
            kind,
        } => match added_box(&map, before, page, list, (*minimum, *maximum), names, *kind) {
            Some((row, new)) => {
                a.rows(list).added.push(row);
                if !new.is_empty() {
                    a.names("sounds").added = new;
                }
            }
            None => a.rows(list).added.push(unsaid()),
        },
        Op::AppendRow { list, like, .. } => {
            let row = appended(&map, before, list, *like).unwrap_or_else(unsaid);
            a.rows(list).added.push(row);
        }
        Op::RemoveRow { list, row, .. } => a.rows(list).gone = vec![*row],
        Op::Replace {
            list, rows, name, ..
        } => {
            // The rows' file is the new one's index among the list's names (after the last when it is new there);
            // an effect's sequence is the number typed.
            let name = parse_codepage(name, page).ok();
            let (column, holds, new) = match (list.as_str(), &name) {
                ("effects", Some(name)) => {
                    let sequence =
                        (std::str::from_utf8(name).ok()).and_then(|t| t.trim().parse::<i32>().ok());
                    ("sequence", sequence.map(|s| s.to_le_bytes().to_vec()), None)
                }
                ("effects", None) => ("sequence", None, None),
                (_, Some(name)) => {
                    let key = map.list(list).ok().and_then(|l| l.names);
                    match key.and_then(|key| Some((key, named(&map, before, key, name)?))) {
                        Some((key, (index, new))) => (
                            "file",
                            word(index).map(|w| w.to_vec()),
                            new.then(|| (key, name.clone())),
                        ),
                        None => ("file", None, None),
                    }
                }
                (_, None) => ("file", None, None),
            };
            for row in rows {
                (a.rows(list).cells).push((*row, column.to_owned(), holds.clone()));
            }
            if let Some((key, name)) = new {
                a.names(key).added.push(name);
            }
        }
        Op::Heights { .. } => a.heights = true,
        Op::Ground(s) => {
            a.heights = true;
            if s.follow {
                follow(&mut a);
            }
        }
        Op::Paint(_) => a.slots = true,
        Op::Cover(p) => a.slots = p.grid.is_some(),
        Op::Layer(_) => a.layers = true,
        Op::Water(o) => a
            .names(ww::WATER)
            .changed
            .push((0, Some(o.to.as_bytes().to_vec()))),
        Op::Line(_) | Op::Scatter(_) => {}
    }
    a
}

/// What the lines and rules of `ops` own together, laid as they are after every other edit (`ground::layers`) on
/// the file `before` them: a line the heights and the slots, and a rule each place it makes, in the order they are
/// made: its model's index among the list's names (a new name after the last), where it stands and how it is
/// turned. Its height is the ground's there, with the rule's lift, and is not said here.
pub(super) fn laid(form: Form, page: CodePage, before: &[u8], ops: &[Op]) -> Allowed {
    let mut a = Allowed::default();
    let (lines, rules) = ground::latest(ops);
    for l in lines.into_iter().filter(|l| !l.points.is_empty()) {
        a.heights = true;
        a.slots = true;
        if l.follow {
            follow(&mut a);
        }
    }
    let Ok(map) = ww::map(form, before) else {
        return a;
    };
    // Each list's names as the rules before this one left them.
    let mut names: Vec<(&str, Vec<Vec<u8>>)> = Vec::new();
    for r in rules.into_iter().filter(|r| !r.places.is_empty()) {
        let assets = std::iter::once((r.list.as_str(), r.name.as_str()))
            .chain(r.more.iter().map(|m| (m.list.as_str(), m.name.as_str())));
        for (k, (list, name)) in assets.enumerate() {
            let spots: Vec<_> = (r.places.iter())
                .filter(|s| usize::from(s.of) == k)
                .collect();
            if spots.is_empty() {
                continue;
            }
            let said_of = (|| {
                let name = parse_codepage(name, page).ok()?;
                let at = match names.iter().position(|(key, _)| *key == list) {
                    Some(at) => at,
                    None => {
                        let held = map.name_list(list).ok()?;
                        let held = (held.slots.iter())
                            .map(|&s| ww::slot_text(before, s).to_vec())
                            .collect();
                        names.push((list, held));
                        names.len() - 1
                    }
                };
                let held = &mut names[at].1;
                let found = held.iter().position(|n| n.eq_ignore_ascii_case(&name));
                let index = found.unwrap_or(held.len());
                if found.is_none() {
                    held.push(name.clone());
                }
                Some((word(index)?, found.is_none().then_some(name)))
            })();
            let Some((index, new)) = said_of else {
                (a.rows(list).added).extend(spots.iter().map(|_| unsaid()));
                continue;
            };
            if let Some(name) = new {
                a.names(list).added.push(name);
            }
            for s in spots {
                let (sin, cos) = s.turn.sin_cos();
                let facing = [
                    ("x", Some(s.x)),
                    ("y", None),
                    ("z", Some(s.z)),
                    ("forwardX", Some(sin)),
                    ("forwardY", Some(0.0)),
                    ("forwardZ", Some(cos)),
                    ("upX", Some(0.0)),
                    ("upY", Some(1.0)),
                    ("upZ", Some(0.0)),
                ];
                let mut cells = vec![said("file", index)];
                cells.extend(
                    facing.map(|(k, v)| (k.to_owned(), v.map(|v: f32| v.to_le_bytes().to_vec()))),
                );
                a.rows(list).added.push(Added { cells, rest: None });
            }
        }
    }
    a
}

/// Proves edit `number` (`what`: its words for a refusal) from `before` to `after`.
pub(super) fn proven(
    form: Form,
    (before, after): (&[u8], &[u8]),
    allowed: &Allowed,
    what: &str,
) -> CommandResult<()> {
    prove(form, before, after, allowed).map_err(|why| {
        CommandError::new(
            UNPROVEN,
            format!(
                "{what} did not pass the check a save makes of every edit: {why}. Nothing was written, and the \
                 edits are still here."
            ),
        )
    })
}
