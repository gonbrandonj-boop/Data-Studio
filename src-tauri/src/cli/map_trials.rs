//! The map check's longer trials, each run with the editor's own edits ([`crate::legacy::map_edit::applied`]: the
//! writer and the proof a save uses) on a copy of a map's bytes: a place moved, turned, tilted, copied and removed;
//! a field's ground given a layer, another texture, a brush stroke, paint and coverage; a dungeon's layout read and
//! its storeys found; a field given a water layout of its own beside one other maps share. Every step is saved to
//! the trials' scratch file and read again, every edit is taken back as the tab's Undo takes it back (the list
//! applied without it) and made again, and each trial ends byte for byte as the file. No file of the client is
//! written.

use std::collections::HashMap;

use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::world::read_wld;
use studio_formats::legacy::world_write::{self as ww, Form, ground::ground};
use studio_formats::legacy::{coverage, dungeon_write, water_write};

use super::map_check::Scratch;
use super::map_cli::MOST_MAP_BYTES;
use super::source::Source;
use crate::legacy::map_edit::cover::{Layer, Painted};
use crate::legacy::map_edit::ground::{Paint, Stroke};
use crate::legacy::map_edit::water::{FOLDER as WATER_FOLDER, Own};
use crate::legacy::map_edit::{Also, Op, applied};

/// The names the trials give what they add: no known client has them.
const TRIAL_TEXTURE: &str = "studio-map-check.dds";
const TRIAL_TEXTURE_2: &str = "studio-map-check-2.dds";
const TRIAL_WATER: &str = "studio-map-check.wtr";

/// The client a map is a file of, for the trials that read its other files.
pub(super) struct Client<'a> {
    pub source: &'a Source,
    /// The map's path in the client.
    pub name: &'a str,
    /// Each water layout's name in lower case, with the maps of the client that name it.
    pub water: &'a HashMap<String, Vec<String>>,
}

/// The maps of `source` by the water layout each names (in lower case): read from each map's start alone.
/// With how many maps could not be asked (not read, or with no start a water layout's name is read from): those are
/// in no list, and the report says how many.
pub(super) fn water_users(source: &Source) -> (HashMap<String, Vec<String>>, usize) {
    let mut users: HashMap<String, Vec<String>> = HashMap::new();
    let mut unasked = 0;
    for (at, name) in source.names().iter().enumerate() {
        if !name.to_lowercase().ends_with(".wld") {
            continue;
        }
        let named = (source.read(at, MOST_MAP_BYTES).map_err(drop))
            .and_then(|bytes| ww::water_name(&bytes).map_err(drop));
        let Ok(named) = named else {
            unasked += 1;
            continue;
        };
        if let Some(named) = named.filter(|n| !n.is_empty()) {
            let key = decode_ansi(&named).to_lowercase();
            users.entry(key).or_default().push(name.clone());
        }
    }
    (users, unasked)
}

fn words(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// What [`walk`] asks of one step: its number from 1, the map before it and the map after it, as read again.
pub(super) type Step<'a> = dyn Fn(usize, &[u8], &[u8]) -> Result<(), String> + 'a;

/// Each edit of `ops` made in turn on `bytes`, saved to the scratch file and read again, and checked by `check`
/// (the step's number from 1, the map before it and the map after it, as read again); then every edit taken back, the
/// last first, each time giving the map as it was before that edit, down to the file itself; then every edit made
/// again, each time giving the map as it was saved.
pub(super) fn walk(
    form: Form,
    bytes: &[u8],
    ops: &[Op],
    scratch: &Scratch,
    check: &Step<'_>,
) -> Result<(), String> {
    let mut states = vec![bytes.to_vec()];
    for k in 1..=ops.len() {
        let made = applied(form, bytes, &ops[..k]).map_err(|e| e.message)?;
        let saved = scratch.saved(&made)?;
        if saved != made {
            return Err(format!("step {k} was not saved as it was made"));
        }
        if let Form::World { episode8 } = form {
            read_wld(&saved, episode8).map_err(|e| format!("step {k} does not open again: {e}"))?;
        }
        check(k, &states[k - 1], &saved).map_err(|why| format!("step {k}: {why}"))?;
        states.push(saved);
    }
    for k in (0..ops.len()).rev() {
        let back = applied(form, bytes, &ops[..k]).map_err(|e| e.message)?;
        if back != states[k] {
            return Err(format!(
                "edit {} taken back, the map is not as it was before it",
                k + 1
            ));
        }
    }
    if scratch.saved(&states[0])? != bytes {
        return Err("with every edit taken back, the map is not the file".to_owned());
    }
    for k in 1..=ops.len() {
        if applied(form, bytes, &ops[..k]).map_err(|e| e.message)? != states[k] {
            return Err(format!(
                "edit {k} made again, the map is not as it was saved"
            ));
        }
    }
    Ok(())
}

fn set(list: &str, row: usize, values: &[(&str, f32)]) -> Op {
    let mut values = values.iter().map(|(c, v)| ((*c).to_owned(), v.to_string()));
    let (column, value) = values.next().unwrap_or_default();
    Op::Set {
        list: list.to_owned(),
        row,
        column,
        value,
        also: values
            .map(|(column, value)| Also { column, value })
            .collect(),
        held: None,
        was: Vec::new(),
    }
}

/// A row's place as the file holds it: position, forward and up.
fn place_of(
    bytes: &[u8],
    episode8: bool,
    list: usize,
    row: usize,
) -> Result<(u32, [f32; 9]), String> {
    let world = read_wld(bytes, episode8).map_err(words)?;
    let rows = &world.placements.get(list).ok_or("no such list")?.rows;
    let r = rows.get(row).ok_or("no such row")?;
    let p = &r.placement;
    let at = [
        p.position.x,
        p.position.y,
        p.position.z,
        p.forward.x,
        p.forward.y,
        p.forward.z,
        p.up.x,
        p.up.y,
        p.up.z,
    ];
    Ok((r.index, at))
}

fn same(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// The first place of the first placement list that has one: moved, turned a quarter about its height, tilted thirty
/// degrees, copied, and the one it was copied from taken out; each step saved and opened again, each edit undone and
/// redone.
pub(super) fn edits(
    form: Form,
    bytes: &[u8],
    map: &ww::Map,
    scratch: &Scratch,
) -> Result<String, String> {
    let Form::World { episode8 } = form else {
        return Ok("skipped: not a map".to_owned());
    };
    let Some(list) = (map.lists.iter()).find(|l| l.key.starts_with("place") && !l.rows.is_empty())
    else {
        return Ok("skipped: the map has no place".to_owned());
    };
    if let Err(why) = ww::proof::accounted(form, bytes) {
        return Ok(format!(
            "skipped: the map takes no added or removed rows ({why})"
        ));
    }
    let n: usize = (list.key["place".len()..].parse()).map_err(|_| "a list of no number")?;
    let world = read_wld(bytes, episode8).map_err(words)?;
    let (index, was) = place_of(bytes, episode8, n, 0)?;
    let name = (world.placements[n].names.get(index as usize)).ok_or("a place of no file")?;
    if !name.iter().all(|b| (0x20..0x7f).contains(b)) || name.is_empty() {
        return Ok(
            "skipped: the first place's file has a name of other than plain characters".to_owned(),
        );
    }
    let name = decode_ansi(name);
    let count = world.placements[n].rows.len();
    // The nine numbers of a place, by the names its columns have.
    let c: Vec<&str> = list.columns.iter().skip(1).take(9).map(|c| c.key).collect();
    if c.len() != 9 {
        return Err("a place of other than nine numbers".to_owned());
    }
    let moved = [was[0] + 1.0, was[2] + 1.0];
    if !moved.iter().all(|v| v.is_finite()) || moved == [was[0], was[2]] {
        return Ok("skipped: the first place takes no step of one unit".to_owned());
    }
    // A quarter turn about the height: what faced along z faces along x.
    let turned = [was[5], was[4], -was[3]];
    // Thirty degrees up: forward and up stay of length one and square to each other.
    let (sin, cos) = (0.5f32, 0.866_025_4f32);
    let tilted = [0.0, sin, cos, 0.0, cos, -sin];
    let key = list.key;
    let ops = vec![
        set(key, 0, &[(c[0], moved[0]), (c[2], moved[1])]),
        set(
            key,
            0,
            &[(c[3], turned[0]), (c[4], turned[1]), (c[5], turned[2])],
        ),
        set(
            key,
            0,
            &[
                (c[3], tilted[0]),
                (c[4], tilted[1]),
                (c[5], tilted[2]),
                (c[6], tilted[3]),
                (c[7], tilted[4]),
                (c[8], tilted[5]),
            ],
        ),
        Op::Add {
            list: key.to_owned(),
            name,
            like: Some(0),
            place: None,
            held: None,
        },
        Op::RemoveRow {
            list: key.to_owned(),
            row: 0,
            held: None,
            with_server: None,
        },
    ];
    let end = [
        moved[0], was[1], moved[1], tilted[0], tilted[1], tilted[2], tilted[3], tilted[4],
        tilted[5],
    ];
    let rows = |b: &[u8]| -> Result<usize, String> {
        Ok(read_wld(b, episode8).map_err(words)?.placements[n]
            .rows
            .len())
    };
    let check = |k: usize, _: &[u8], now: &[u8]| -> Result<(), String> {
        let first = place_of(now, episode8, n, 0);
        let is = |want: &[f32], from: usize| match &first {
            Ok((_, at)) if same(&at[from..from + want.len()], want) => Ok(()),
            Ok((_, at)) => Err(format!(
                "the place reads {:?}, not {want:?}",
                &at[from..from + want.len()]
            )),
            Err(why) => Err(why.clone()),
        };
        match k {
            1 => is(&[moved[0], was[1], moved[1]], 0),
            2 => is(&turned, 3),
            3 => is(&tilted, 3),
            4 => {
                // The copy is a row more, of the same file, standing as the place it was copied from.
                let (i, copy) = place_of(now, episode8, n, count)?;
                match rows(now)? == count + 1 && i == index && same(&copy, &end) {
                    true => Ok(()),
                    false => Err("the copy is not the place it was copied from".to_owned()),
                }
            }
            _ => {
                // The place it was copied from is gone: the copy is the list's last row.
                let (i, copy) = place_of(now, episode8, n, count - 1)?;
                match rows(now)? == count && i == index && same(&copy, &end) {
                    true => Ok(()),
                    false => {
                        Err("with the first place taken out, the copy is not the last".to_owned())
                    }
                }
            }
        }
    };
    walk(form, bytes, &ops, scratch, &check)?;
    Ok("ok: moved, turned, tilted, copied and removed; five edits undone and redone".to_owned())
}

/// A field's ground: a layer added in its next slot, its first layer given another texture, a brush stroke of
/// heights, a stroke of paint, and, when the client holds the map's coverage, a stroke on one coverage texture; each
/// step saved and opened again, each edit undone and redone.
pub(super) fn terrain(
    form: Form,
    bytes: &[u8],
    client: Option<&Client<'_>>,
    scratch: &Scratch,
) -> Result<String, String> {
    let Form::World { episode8 } = form else {
        return Ok("skipped: not a map".to_owned());
    };
    let world = read_wld(bytes, episode8).map_err(words)?;
    if !world.field {
        return Ok("skipped: a dungeon has no ground".to_owned());
    }
    let was = ground(episode8, bytes).map_err(words)?;
    if was.side == 0
        || was.heights.len() != was.side * was.side
        || was.slots.len() != was.heights.len()
    {
        return Err("the field's ground is not a square of samples".to_owned());
    }
    let (mut ops, mut done, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    // What each step is, by its number.
    let mut steps: Vec<&str> = Vec::new();
    let count = world.layers.len();
    let added = count < coverage::SLOTS;
    if added {
        ops.push(Op::Layer(Layer {
            slot: count,
            texture: TRIAL_TEXTURE.to_owned(),
            tile: 8.0,
        }));
        steps.push("add");
        done.push("a layer added");
    } else {
        left_out.push("no layer added: the field has all eight");
    }
    let first = world.layers.iter().position(|l| !l.texture.is_empty());
    let tile = first
        .map(|s| world.layers[s].tile_size + 1.0)
        .filter(|t| t.is_finite() && *t > 0.0);
    if let (Some(slot), Some(tile)) = (first, tile) {
        ops.push(Op::Layer(Layer {
            slot,
            texture: TRIAL_TEXTURE_2.to_owned(),
            tile,
        }));
        steps.push("replace");
        done.push("a layer's texture replaced");
    } else {
        left_out.push("no layer replaced: the field has none with a texture");
    }
    // A box of four by four samples in the middle of the field.
    let (side, w) = (was.side, 4.min(was.side));
    let (x, z) = ((side - w) / 2, (side - w) / 2);
    let boxed =
        move |at: usize| (z..z + w).contains(&(at / side)) && (x..x + w).contains(&(at % side));
    // Raised by 50, or lowered where that would pass the highest a sample holds: the way every sample of the box
    // stays in what a sample holds. A box that holds both the lowest and the highest ground is not sculpted.
    let held = || {
        (0..side * side)
            .filter(|&k| boxed(k))
            .map(|k| was.heights[k])
    };
    let (low, top) = (held().min().unwrap_or(0), held().max().unwrap_or(0));
    let rise: i16 = match (top <= u16::MAX - 50, low >= 50) {
        (true, _) => 50,
        (false, true) => -50,
        (false, false) => 0,
    };
    if rise == 0 {
        left_out.push(
            "no sculpting: the middle of the field holds both the lowest and the highest ground",
        );
    } else {
        ops.push(Op::Ground(Stroke {
            x,
            z,
            w,
            rise: vec![rise; w * w],
            follow: false,
        }));
        steps.push("sculpt");
        done.push("the ground sculpted");
    }
    // Painted with the layer just added, else with a textured slot the first sample of the box does not hold.
    let other = (0..count.min(coverage::SLOTS))
        .find(|&s| !world.layers[s].texture.is_empty() && was.slots[z * side + x] != s as u8);
    let paint = if added { Some(count) } else { other };
    if let Some(slot) = paint {
        ops.push(Op::Paint(Paint {
            x,
            z,
            w,
            slots: vec![slot as u8; w * w],
        }));
        steps.push("paint");
        done.push("the ground painted");
    } else {
        left_out.push("no paint: the field has one textured slot");
    }
    // One coverage texture of the map's first tile, when the client holds one.
    let cover = client.and_then(|c| covered(c).transpose()).transpose()?;
    let cover_words;
    match &cover {
        Some(c) => {
            ops.push(Op::Cover(Painted {
                covers: vec![c.stroke.clone()],
                grid: None,
            }));
            steps.push("cover");
            cover_words = format!("coverage painted ({})", c.name);
            done.push(&cover_words);
        }
        None => left_out.push(
            "no coverage painted: no coverage texture of the map's first tile was found that is square and four \
             texels wide or more",
        ),
    }
    let slot_of = |l: &Op| match l {
        Op::Layer(l) => l.slot,
        _ => 0,
    };
    let check = |k: usize, before: &[u8], now: &[u8]| -> Result<(), String> {
        let read = read_wld(now, episode8).map_err(words)?;
        let g = ground(episode8, now).map_err(words)?;
        let op = &ops[k - 1];
        match steps[k - 1] {
            "add" | "replace" => {
                let (slot, Op::Layer(l)) = (slot_of(op), op) else {
                    return Err("not a layer".to_owned());
                };
                let got = read.layers.get(slot).ok_or("the slot is not there")?;
                // The layer added, when one was, is the first step: every step after it reads a slot more.
                match got.texture == l.texture.as_bytes()
                    && got.tile_size.to_bits() == l.tile.to_bits()
                    && read.layers.len() == count + usize::from(added)
                {
                    true => Ok(()),
                    false => Err(format!("slot {} does not read as it was set", slot + 1)),
                }
            }
            "sculpt" => {
                let b = ground(episode8, before).map_err(words)?;
                let wrong = (0..side * side).find(|&at| {
                    let want =
                        i32::from(b.heights[at]) + if boxed(at) { i32::from(rise) } else { 0 };
                    i32::from(g.heights[at]) != want
                });
                wrong.map_or(Ok(()), |at| {
                    Err(format!("height {at} is not as the stroke left it"))
                })
            }
            "paint" => {
                let b = ground(episode8, before).map_err(words)?;
                let slot = paint.unwrap_or_default() as u8;
                let wrong = (0..side * side)
                    .find(|&at| g.slots[at] != if boxed(at) { slot } else { b.slots[at] });
                wrong.map_or(Ok(()), |at| {
                    Err(format!("sample {at} is not as the paint left it"))
                })
            }
            // A stroke of coverage that names no sample of the slot grid changes no byte of the map file.
            _ => match now == before {
                true => Ok(()),
                false => Err("the coverage stroke changed the map file".to_owned()),
            },
        }
    };
    walk(form, bytes, &ops, scratch, &check)?;
    if let Some(c) = &cover {
        c.proven(scratch)?;
    }
    let n = ops.len();
    let mut out = format!("ok: {}; {n} edits undone and redone", done.join(", "));
    if !left_out.is_empty() {
        out.push_str(&format!(" ({})", left_out.join("; ")));
    }
    Ok(out)
}

/// One coverage texture of a map with the stroke the trial lays on it.
struct Covered {
    name: String,
    bytes: Vec<u8>,
    stroke: coverage::Cover,
    value: u8,
}

/// The first coverage texture the client holds for the map's first tile, with a stroke over its first block of four
/// by four texels: full where the block's first texel is less than half, else none.
fn covered(client: &Client<'_>) -> Result<Option<Covered>, String> {
    let Some((folder, map)) = coverage::folder_of(client.name) else {
        return Ok(None);
    };
    for slot in 0..coverage::SLOTS {
        let name = format!("{folder}\\{}", coverage::file_name(&map, 0, 0, slot));
        let Some(at) = client.source.find(&name) else {
            continue;
        };
        let bytes = client.source.read(at, MOST_MAP_BYTES)?;
        let (c, plane) = coverage::alpha(&bytes)
            .map_err(|e| format!("{name} does not read as coverage: {e}"))?;
        if c.width != c.height || c.width < 4 {
            continue;
        }
        let value = if plane[0] >= 128 { 0 } else { 255 };
        let stroke = coverage::Cover {
            slot: slot as u8,
            side: c.width,
            x: 0,
            z: 0,
            w: 4,
            alpha: vec![i16::from(value); 16],
        };
        stroke.check().map_err(words)?;
        return Ok(Some(Covered {
            name,
            bytes,
            stroke,
            value,
        }));
    }
    Ok(None)
}

impl Covered {
    /// The stroke laid on the texture as a save lays it, saved to the scratch file and read again: it still reads as
    /// coverage of its size, the block painted holds the stroke, every texel outside it is as it was, and the file is
    /// as long as before. With no stroke, no byte of the texture changes: that is what taking the stroke back leaves.
    fn proven(&self, scratch: &Scratch) -> Result<(), String> {
        let (c, was) = coverage::alpha(&self.bytes).map_err(words)?;
        if coverage::painted(&self.bytes, &was).map_err(words)? != self.bytes {
            return Err(format!(
                "{} painted with what it holds is not the file",
                self.name
            ));
        }
        let mut plane = was.clone();
        self.stroke.lay(&mut plane, (0, 0));
        let painted = coverage::painted(&self.bytes, &plane).map_err(words)?;
        let saved = scratch.saved(&painted)?;
        let (again, now) = coverage::alpha(&saved)
            .map_err(|e| format!("{} painted does not open again: {e}", self.name))?;
        let side = c.width as usize;
        if (again.width, again.height) != (c.width, c.height)
            || saved.len() != self.bytes.len()
            || now.len() != was.len()
        {
            return Err(format!("{} painted is of another size", self.name));
        }
        let wrong = (0..now.len()).find(|&k| {
            let inside = k % side < 4 && k / side < 4;
            now[k] != if inside { self.value } else { was[k] }
        });
        match wrong {
            Some(k) => Err(format!(
                "{}: texel {k} is not as the stroke left it",
                self.name
            )),
            None => Ok(()),
        }
    }
}

/// A dungeon's layout (its `.dg`), found in the client by the name the map gives it: read by the client's reader,
/// written back byte for byte, and its storeys found.
pub(super) fn dungeon(
    form: Form,
    bytes: &[u8],
    client: Option<&Client<'_>>,
) -> Result<String, String> {
    let Form::World { episode8 } = form else {
        return Ok("skipped: not a map".to_owned());
    };
    let world = read_wld(bytes, episode8).map_err(words)?;
    if world.field {
        return Ok("skipped: a field has no dungeon layout".to_owned());
    }
    let name = decode_ansi(&world.layout);
    let Some(client) = client else {
        return Ok(format!(
            "skipped: {name} is read from the map's client, and none was named"
        ));
    };
    let Some(at) = client.source.find_named(&name) else {
        return Ok(format!("skipped: the client has no {name}"));
    };
    let layout = client.source.read(at, MOST_MAP_BYTES)?;
    // A layout the client holds and the reader refuses fails the trial: whether the file is damaged or the reader
    // is, it is not a dungeon that was tried.
    let doc =
        dungeon_write::Doc::parse(&layout).map_err(|e| format!("{name} is not read ({e})"))?;
    if doc.write().map_err(words)? != layout {
        return Err(format!("{name} is not written back byte for byte"));
    }
    let floors = doc.floors(None);
    let storeys: Vec<String> = floors
        .levels
        .iter()
        .map(|l| format!("{:.1}", l.floor))
        .collect();
    Ok(format!(
        "ok: {name} written back byte for byte; {} storey(s) at {} from {:?} ({} of {} collision triangles and {} drawn \
         ones in {} nodes)",
        storeys.len(),
        match storeys.is_empty() {
            true => "no height".to_owned(),
            false => storeys.join(", "),
        },
        floors.source,
        floors.counts.collision_walkable,
        floors.counts.collision,
        floors.counts.drawn,
        floors.counts.nodes
    ))
}

/// A field that names a water layout given one of its own, as the editor does it: the map names the new layout, the
/// copy holds the tile size that was set and reads as a layout, and the layout it was copied from, with every other
/// map that names it, is as it was. Undone, the map is the file.
pub(super) fn water(
    form: Form,
    bytes: &[u8],
    client: Option<&Client<'_>>,
    scratch: &Scratch,
) -> Result<String, String> {
    let Form::World { .. } = form else {
        return Ok("skipped: not a map".to_owned());
    };
    let Some(from) = ww::water_name(bytes)
        .map_err(words)?
        .filter(|n| !n.is_empty())
    else {
        return Ok("skipped: the map names no water layout".to_owned());
    };
    let from = decode_ansi(&from);
    let Some(client) = client else {
        return Ok(format!(
            "skipped: {from} is read from the map's client, and none was named"
        ));
    };
    let path = format!("{WATER_FOLDER}\\{from}");
    let Some(at) = client.source.find(&path) else {
        return Ok(format!("skipped: the client has no {path}"));
    };
    let shared = client.source.read(at, MOST_MAP_BYTES)?;
    // As a dungeon's layout: one the client holds and the reader refuses fails the trial.
    let layout = water_write::read(&shared).map_err(|e| format!("{path} is not read ({e})"))?;
    let others: Vec<&String> = (client.water.get(&from.to_lowercase()).into_iter().flatten())
        .filter(|m| !m.eq_ignore_ascii_case(client.name))
        .collect();
    if client
        .source
        .find(&format!("{WATER_FOLDER}\\{TRIAL_WATER}"))
        .is_some()
    {
        return Err(format!(
            "the client holds a {TRIAL_WATER}: the trial would take its name"
        ));
    }
    let tile = layout.tile + 1.0;
    let op = Op::Water(Own {
        from: from.clone(),
        to: TRIAL_WATER.to_owned(),
        tile: Some(tile),
        ..Own::default()
    });
    let check = |_: usize, _: &[u8], now: &[u8]| -> Result<(), String> {
        let named = ww::water_name(now).map_err(words)?.unwrap_or_default();
        match named == TRIAL_WATER.as_bytes() {
            true => Ok(()),
            false => Err(format!(
                "the map names {}, not its own layout",
                decode_ansi(&named)
            )),
        }
    };
    walk(form, bytes, std::slice::from_ref(&op), scratch, &check)?;
    // The copy the save would write beside the shared one.
    let own = water_write::with_tile(&shared, tile).map_err(words)?;
    let own = scratch.saved(&own)?;
    let again = water_write::read(&own)
        .map_err(|e| format!("the map's own layout does not open again: {e}"))?;
    if again.tile.to_bits() != tile.to_bits()
        || (again.color, again.interval, &again.textures)
            != (layout.color, layout.interval, &layout.textures)
    {
        return Err("the map's own layout holds other than the tile size that was set".to_owned());
    }
    // The shared layout is not what the edit writes: the map's own copy is, under its own name. (The trial writes no
    // file of the client, so the shared one and the maps that name it are not read again: nothing here could have
    // changed them.)
    Ok(format!(
        "ok: given a layout of its own with a tile size of {tile} (was {}), a copy under its own name; the shared \
         {from}, which {} other map(s) name, is not what the edit writes; undone and redone",
        layout.tile,
        others.len()
    ))
}
