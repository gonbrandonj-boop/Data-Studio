//! A field's ground edited from the 3D view. A brush stroke is one edit of a box of heights, kept as what it added to
//! each sample; a paint stroke is a box of ground slots. Roads and rivers ([`Line`]) and rule-made places ([`Rule`])
//! are layers kept apart: the latest edit of each line or rule wins, and all of them are laid over the hand work after
//! every other edit, so a road moved or a rule run again never loses the sculpting under it, and a rule never moves a
//! place marked as placed or moved by hand. Saved, they are flattened into the `.wld`. The lightmaps and the minimap
//! are not rebuilt: the studio has no evidence of how the game makes them, so they show the ground as it was.

use serde::{Deserialize, Serialize};
use studio_formats::legacy::world_write::ground::{
    self as g, Area, CELL, KEEP, STEP, add_places, ground, height_at, lift_places, set_heights_in,
    set_slots_in,
};
use studio_formats::legacy::world_write::{Form, check_name};
use studio_formats::tables::text::{CodePage, parse_codepage};
use tauri::AppHandle;
use tauri::ipc::Response;

use super::{Op, bad, edit};
use crate::error::CommandResult;
use crate::legacy::changes::refuse;
use crate::state::AppState;

/// The most points a line holds, places a rule makes, and bytes a line's or rule's name holds.
const MOST_POINTS: usize = 256;
const MOST_PLACES: usize = 5_000;
const MOST_NAME: usize = 64;
/// How wide a line may be, and how far it may lie below or above the ground it follows, in game units.
const WIDTH: std::ops::RangeInclusive<f32> = 1.0..=512.0;
const DEPTH: std::ops::RangeInclusive<f32> = -200.0..=200.0;

/// One brush stroke: what it added to each height of the box from sample (`x`, `z`), `w` samples wide, row by row.
/// `follow`: the places on the changed ground keep their height above it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stroke {
    pub x: usize,
    pub z: usize,
    pub w: usize,
    pub rise: Vec<i16>,
    #[serde(default)]
    pub follow: bool,
}

/// One paint stroke: the slot of each sample of the box, row by row; 255 leaves a sample as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Paint {
    pub x: usize,
    pub z: usize,
    pub w: usize,
    pub slots: Vec<u8>,
}

/// A road or river, by its name `line`: the ground along `points` (game x and z) is brought to the line, which runs
/// from the ground's height under each point to the next, `depth` below it, over `width`, blended into the ground beside
/// it over as much again; the ground under it painted with `slot`. No points: the line is taken away.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub line: String,
    pub points: Vec<[f32; 2]>,
    pub width: f32,
    #[serde(default)]
    pub depth: f32,
    #[serde(default)]
    pub slot: Option<u8>,
    #[serde(default)]
    pub follow: bool,
}

/// One place a rule makes: game x and z, its height above the ground, its turn in radians, and whether it was placed
/// or moved by hand (a rule run again keeps it as it is).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub x: f32,
    pub z: f32,
    #[serde(default)]
    pub lift: f32,
    #[serde(default)]
    pub turn: f32,
    #[serde(default)]
    pub hand: bool,
    /// Which of the rule's models stands here: 0 its first (`list`, `name`), k the one before `more[k]`'s end.
    #[serde(default, skip_serializing_if = "is_first")]
    pub of: u8,
}

fn is_first(of: &u8) -> bool {
    *of == 0
}

/// One more model of a rule that places several: its placement list and file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub list: String,
    pub name: String,
}

/// The most models one rule places.
const MOST_ASSETS: usize = 16;

/// The places rule `rule` makes of file `name` in placement list `list`, each standing on the ground as it is after
/// every other edit. A rule of a group of models names the others in `more`; each place says which it is (`Spot::of`).
/// `weights` are how often the rule took each model when it was run (its first, then `more`'s): nothing here reads
/// them but the check, and the tool that runs the rule again takes them, so that the same seed gives the same places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub rule: String,
    pub list: String,
    pub name: String,
    pub places: Vec<Spot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Asset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weights: Vec<f64>,
}

/// Brush stroke `s` applied.
pub(super) fn stroke(episode8: bool, bytes: &mut Vec<u8>, s: &Stroke) -> CommandResult<()> {
    let was = ground(episode8, bytes).map_err(bad)?;
    let area = Area::of(was.side, s.x, s.z, s.w, s.rise.len()).map_err(bad)?;
    let mut now = was.heights.clone();
    // A stroke says what it adds to each height. On the ground it was made on, none of its heights leaves the
    // ground's range (the brush stops there); on other ground one may, and it is refused: never rounded into it.
    for (k, rise) in samples(area, was.side).zip(&s.rise) {
        let raised = i32::from(now[k]) + i32::from(*rise);
        now[k] = u16::try_from(raised).map_err(|_| {
            refuse(format!(
                "The stroke would put the ground at {:.2} at sample {}, {}: its heights go from {} to {}. The ground \
                 is not as it was when the stroke was made",
                f64::from(raised) * f64::from(STEP) - 200.0,
                k % was.side,
                k / was.side,
                g::LOWEST,
                g::HIGHEST
            ))
        })?;
    }
    let boxed: Vec<u16> = samples(area, was.side).map(|k| now[k]).collect();
    set_heights_in(episode8, bytes, area, &boxed).map_err(bad)?;
    if s.follow {
        lift_places(episode8, bytes, area, &was.heights, &now).map_err(bad)?;
    }
    Ok(())
}

/// Paint stroke `p` applied.
pub(super) fn paint(episode8: bool, bytes: &mut Vec<u8>, p: &Paint) -> CommandResult<()> {
    let side = ground(episode8, bytes).map_err(bad)?.side;
    let area = Area::of(side, p.x, p.z, p.w, p.slots.len()).map_err(bad)?;
    set_slots_in(episode8, bytes, area, &p.slots).map_err(bad)?;
    Ok(())
}

fn samples(area: Area, side: usize) -> impl Iterator<Item = usize> {
    (area.z..area.z + area.h).flat_map(move |r| (r * side + area.x)..(r * side + area.x + area.w))
}

/// The latest edit of each line and each rule, in the order each was first made.
pub(super) fn latest(ops: &[Op]) -> (Vec<&Line>, Vec<&Rule>) {
    let (mut lines, mut rules): (Vec<&Line>, Vec<&Rule>) = (Vec::new(), Vec::new());
    for op in ops {
        match op {
            Op::Line(l) => match lines.iter_mut().find(|x| x.line == l.line) {
                Some(x) => *x = l,
                None => lines.push(l),
            },
            Op::Scatter(r) => match rules.iter_mut().find(|x| x.rule == r.rule) {
                Some(x) => *x = r,
                None => rules.push(r),
            },
            _ => {}
        }
    }
    (lines, rules)
}

/// The lines, then the rules, of `ops` laid over `bytes`, which every other edit of `ops` has made.
pub(super) fn layers(
    form: Form,
    page: CodePage,
    bytes: &mut Vec<u8>,
    ops: &[Op],
) -> CommandResult<()> {
    let (lines, rules) = latest(ops);
    if lines.is_empty() && rules.is_empty() {
        return Ok(());
    }
    let Form::World { episode8 } = form else {
        return Err(refuse("Only a field's .wld has ground"));
    };
    for l in lines.into_iter().filter(|l| !l.points.is_empty()) {
        line(episode8, bytes, l)
            .map_err(|e| refuse(format!("The line {}: {}", l.line, e.message)))?;
    }
    // A rule emptied (taken away) is checked as any other: what the tab keeps of it is what was sent.
    for r in rules {
        rule(episode8, page, bytes, r)
            .map_err(|e| refuse(format!("The rule {}: {}", r.rule, e.message)))?;
    }
    Ok(())
}

/// The distance from `p` to the segment `a`-`b`, and how far along it the nearest point lies (0 to 1).
fn to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> (f32, f32) {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let long = dx * dx + dz * dz;
    let t = match long > 0.0 {
        true => (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / long).clamp(0.0, 1.0),
        false => 0.0,
    };
    ((p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dz), t)
}

fn checked_name(name: &str, what: &str) -> CommandResult<()> {
    match name.is_empty() || name.len() > MOST_NAME {
        true => Err(refuse(format!(
            "A {what} needs a name of 1 to {MOST_NAME} bytes"
        ))),
        false => Ok(()),
    }
}

/// Line `l` drawn into the ground.
fn line(episode8: bool, bytes: &mut Vec<u8>, l: &Line) -> CommandResult<()> {
    checked_name(&l.line, "line")?;
    if l.points.len() > MOST_POINTS || !WIDTH.contains(&l.width) || !DEPTH.contains(&l.depth) {
        return Err(refuse(format!(
            "A line holds at most {MOST_POINTS} points, is 1 to 512 units wide and lies at most 200 units below or above the ground"
        )));
    }
    let was = ground(episode8, bytes).map_err(bad)?;
    let side = was.side;
    let levels = (l.points.iter())
        .map(|p| height_at(side, &was.heights, p[0], p[1]))
        .collect::<Option<Vec<f32>>>()
        .ok_or_else(|| refuse("a point of it is outside the field"))?;
    let (half, reach) = (l.width / 2.0, l.width);
    let low = |k: usize| l.points.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min) - reach;
    let high = |k: usize| {
        l.points
            .iter()
            .map(|p| p[k])
            .fold(f32::NEG_INFINITY, f32::max)
            + reach
    };
    let cell = |v: f32| ((v / CELL).floor().max(0.0) as usize).min(side - 1);
    let (x0, z0, x1, z1) = (
        cell(low(0)),
        cell(low(1)),
        cell(high(0)) + 1,
        cell(high(1)) + 1,
    );
    let area = Area::of(
        side,
        x0,
        z0,
        x1.min(side) - x0,
        (x1.min(side) - x0) * (z1.min(side) - z0),
    )
    .map_err(bad)?;
    let mut now = was.heights.clone();
    let mut slots = vec![KEEP; area.w * area.h];
    for (n, k) in samples(area, side).enumerate() {
        let p = [(k % side) as f32 * CELL, (k / side) as f32 * CELL];
        let near = (l.points.windows(2).enumerate())
            .map(|(i, w)| (i, to_segment(p, w[0], w[1])))
            .chain((l.points.len() == 1).then(|| (0, to_segment(p, l.points[0], l.points[0]))))
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0));
        let Some((i, (d, t))) = near.filter(|n| n.1.0 <= reach) else {
            continue;
        };
        let next = levels.get(i + 1).copied().unwrap_or(levels[i]);
        let target = levels[i] + (next - levels[i]) * t - l.depth;
        let weight = match d <= half {
            true => 1.0,
            false => {
                let s = 1.0 - (d - half) / (reach - half);
                s * s * (3.0 - 2.0 * s)
            }
        };
        let here = f32::from(was.heights[k]) * STEP - 200.0;
        let y = here + (target - here) * weight;
        // A level the ground cannot stand at, or one that is no number, is refused: never rounded into its range.
        now[k] = g::raw_height(y).map_err(|why| {
            refuse(format!(
                "{why}, where the line would put it at sample {}, {}. Give the line less depth there",
                k % side,
                k / side
            ))
        })?;
        if d <= half {
            slots[n] = l.slot.unwrap_or(KEEP);
        }
    }
    let boxed: Vec<u16> = samples(area, side).map(|k| now[k]).collect();
    set_heights_in(episode8, bytes, area, &boxed).map_err(bad)?;
    set_slots_in(episode8, bytes, area, &slots).map_err(bad)?;
    if l.follow {
        lift_places(episode8, bytes, area, &was.heights, &now).map_err(bad)?;
    }
    Ok(())
}

/// Rule `r`'s places added, each standing on the ground.
fn rule(episode8: bool, page: CodePage, bytes: &mut Vec<u8>, r: &Rule) -> CommandResult<()> {
    checked_name(&r.rule, "rule")?;
    if r.more.len() >= MOST_ASSETS {
        return Err(refuse(format!(
            "A rule places at most {MOST_ASSETS} models"
        )));
    }
    // The rule's models: its first, then the others, each with the list it goes in.
    let assets: Vec<(&str, &str)> = std::iter::once((r.list.as_str(), r.name.as_str()))
        .chain(r.more.iter().map(|a| (a.list.as_str(), a.name.as_str())))
        .collect();
    if (assets.iter()).any(|(list, _)| !(list.starts_with("place") && list.len() == 6)) {
        return Err(refuse("A rule places models of a placement list"));
    }
    if r.places.len() > MOST_PLACES {
        return Err(refuse(format!("A rule makes at most {MOST_PLACES} places")));
    }
    if (r.places.iter()).any(|s| usize::from(s.of) >= assets.len()) {
        return Err(refuse("a place of it names a model the rule does not have"));
    }
    if !r.weights.is_empty()
        && (r.weights.len() != assets.len() || r.weights.iter().any(|w| !w.is_finite() || *w < 0.0))
    {
        return Err(refuse(
            "its weights are not one for each model, each 0 or more",
        ));
    }
    // Every model's name, one no place uses too: the rule is kept as sent, and run again it may place that one.
    let mut names = Vec::with_capacity(assets.len());
    for (_, name) in &assets {
        let name = parse_codepage(name, page).map_err(bad)?;
        if name.is_empty() {
            return Err(refuse("a model of it has no name"));
        }
        check_name(&name, false).map_err(bad)?;
        names.push(name);
    }
    if r.places.is_empty() {
        return Ok(());
    }
    let now = ground(episode8, bytes).map_err(bad)?;
    // Everything is checked before a row is added: a refused rule changes nothing.
    let mut adds = Vec::with_capacity(assets.len());
    for (k, ((list, _), name)) in assets.iter().zip(names).enumerate() {
        let places = (r.places.iter())
            .filter(|s| usize::from(s.of) == k)
            .map(|s| {
                let y = height_at(now.side, &now.heights, s.x, s.z)?;
                let (sin, cos) = s.turn.sin_cos();
                Some([s.x, y + s.lift, s.z, sin, 0.0, cos, 0.0, 1.0, 0.0])
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| refuse("a place of it is outside the field"))?;
        if !places.is_empty() {
            adds.push((*list, name, places));
        }
    }
    let was = bytes.clone();
    for (list, name, places) in &adds {
        if let Err(e) = add_places(episode8, bytes, list, name, places) {
            *bytes = was; // a list that takes no more rows: none of the rule's are kept
            return Err(bad(e));
        }
    }
    Ok(())
}

/// The ground of field `entry` with the tab's edits `ops`, in the form `legacy_map_terrain` gives it: side, extent,
/// each height in the game's units, each slot.
fn edited_ground(
    state: &AppState,
    id: u64,
    entry: usize,
    base: Option<&str>,
    mut ops: Vec<Op>,
) -> CommandResult<Vec<u8>> {
    let e = edit(state, id, (entry, None), base, &mut ops, false)?;
    let Form::World { episode8 } = e.form else {
        return Err(refuse("Only a field's .wld has ground"));
    };
    let g::Ground {
        side,
        heights,
        slots,
        ..
    } = ground(episode8, &e.bytes).map_err(bad)?;
    let (side, extent) = (side as u32, (side as u32 - 1) * 2);
    let mut out = Vec::with_capacity(8 + heights.len() * 5 + 3);
    out.extend_from_slice(&side.to_le_bytes());
    out.extend_from_slice(&extent.to_le_bytes());
    for h in heights {
        out.extend_from_slice(&(f32::from(h) * STEP - 200.0).to_le_bytes());
    }
    out.extend_from_slice(&slots);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
    Ok(out)
}

/// The ground of field `entry` of the open client `archive_id` with the tab's edits `ops`.
#[tauri::command]
pub async fn legacy_map_ground_edit(
    app: AppHandle,
    archive_id: u64,
    entry: usize,
    base: Option<String>,
    ops: Vec<Op>,
) -> CommandResult<Response> {
    let bytes = crate::state::on_state(&app, move |state| {
        edited_ground(state, archive_id, entry, base.as_deref(), ops)
    })
    .await?;
    Ok(Response::new(bytes))
}

#[cfg(test)]
#[path = "map_edit_ground_tests.rs"]
mod tests;
