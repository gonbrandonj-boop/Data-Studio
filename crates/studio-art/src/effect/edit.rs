//! An `.EFT` effect with other values: what the window sends ([`Edits`]) put into the decoded file ([`apply`]), and that
//! file put into a table document. An old client's raw file is written by [`crate::legacy::effect_write`].
//! Every value nobody touched keeps its bits, a NaN and a -0 too. Refused, with the reason: what the game's reader or
//! emitter would not take.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::eft::{BLEND_NAMES, EftColorKey, EftFile, EftRecord, EftSizeKey, EftVelocityKey};
use crate::error::{FormatError, Result};
use crate::file_name::encode_ansi;
use crate::tables::characters::bad_name;

/// A number as JSON brings it: none where the file holds a NaN or an infinity.
type Number = Option<f64>;

/// What was changed in an effect, and nothing else.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Edits {
    pub records: Vec<RecordEdit>,
    /// Sequence, its entry and when that emitter starts in it.
    pub starts: Vec<(usize, usize, Number)>,
    /// Texture names added behind the file's own.
    pub textures: Vec<String>,
}

/// The values of one emitter that were changed; a list is given whole.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RecordEdit {
    pub index: usize,
    /// By the field's name as [`EftRecord`] is sent; a single value is a list of one.
    pub values: BTreeMap<String, Vec<Number>>,
    /// Red, green, blue, alpha and time.
    pub color_keys: Option<Vec<[Number; 5]>>,
    /// Value and time.
    pub velocity_keys: Option<Vec<[Number; 2]>>,
    /// Smallest, largest and time.
    pub size_keys: Option<Vec<[Number; 3]>>,
    pub texture_ids: Option<Vec<i32>>,
}

/// The values of a field, to be read or set.
pub(crate) enum Cell<'a> {
    Int(&'a mut [i32]),
    Word(&'a mut [u32]),
    Real(&'a mut [f32]),
}

impl Cell<'_> {
    pub(crate) fn bits(&self) -> Vec<u32> {
        match self {
            Self::Int(v) => v.iter().map(|n| *n as u32).collect(),
            Self::Word(v) => v.to_vec(),
            Self::Real(v) => v.iter().map(|n| n.to_bits()).collect(),
        }
    }
}

/// The last field before the keys: the rest of [`cells`] stands behind them in a raw record.
pub(crate) const BEFORE_KEYS: &str = "ef3RenderFields";

/// Every plain field of a record by its name as it is sent, in the order a raw one holds them.
pub(crate) fn cells(r: &mut EftRecord) -> Vec<(&'static str, Cell<'_>)> {
    use std::slice::from_mut as one;
    vec![
        ("randomizeVelocity", Cell::Int(&mut r.randomize_velocity)),
        ("continueEmission", Cell::Int(one(&mut r.continue_emission))),
        ("destinationBlend", Cell::Int(one(&mut r.destination_blend))),
        ("motionMode", Cell::Int(one(&mut r.motion_mode))),
        ("sourceBlend", Cell::Int(one(&mut r.source_blend))),
        ("animationLoop", Cell::Int(one(&mut r.animation_loop))),
        ("meshIndex", Cell::Int(one(&mut r.mesh_index))),
        ("meshAnimation", Cell::Int(one(&mut r.mesh_animation))),
        ("frameInterval", Cell::Real(one(&mut r.frame_interval))),
        ("maximumRate", Cell::Real(one(&mut r.maximum_rate))),
        ("maximumLifetime", Cell::Real(one(&mut r.maximum_lifetime))),
        ("minimumRate", Cell::Real(one(&mut r.minimum_rate))),
        ("minimumLifetime", Cell::Real(one(&mut r.minimum_lifetime))),
        (
            "emissionDuration",
            Cell::Real(one(&mut r.emission_duration)),
        ),
        ("angularSpeed", Cell::Real(one(&mut r.angular_speed))),
        ("unknown44", Cell::Real(one(&mut r.unknown44))),
        ("spawnHalfExtents", Cell::Real(&mut r.spawn_half_extents)),
        ("acceleration", Cell::Real(&mut r.acceleration)),
        ("position", Cell::Real(&mut r.position)),
        ("minimumVelocity", Cell::Real(&mut r.minimum_velocity)),
        ("maximumVelocity", Cell::Real(&mut r.maximum_velocity)),
        ("baseAxis", Cell::Int(one(&mut r.base_axis))),
        (
            "accelerationEnabled",
            Cell::Int(one(&mut r.acceleration_enabled)),
        ),
        (
            "attractionEnabled",
            Cell::Int(one(&mut r.attraction_enabled)),
        ),
        ("attractionTarget", Cell::Real(&mut r.attraction_target)),
        (
            "attractionStrength",
            Cell::Real(one(&mut r.attraction_strength)),
        ),
        ("randomSpin", Cell::Int(one(&mut r.random_spin))),
        ("spinEnabled", Cell::Int(one(&mut r.spin_enabled))),
        ("spinSpeed", Cell::Real(one(&mut r.spin_speed))),
        ("rotationAxis", Cell::Int(one(&mut r.rotation_axis))),
        (BEFORE_KEYS, Cell::Word(&mut r.ef3_render_fields)),
        ("alternateUv", Cell::Int(one(&mut r.alternate_uv))),
        (
            "initialAngleAxis",
            Cell::Int(one(&mut r.initial_angle_axis)),
        ),
        (
            "minimumAngleDegrees",
            Cell::Int(one(&mut r.minimum_angle_degrees)),
        ),
        (
            "maximumAngleDegrees",
            Cell::Int(one(&mut r.maximum_angle_degrees)),
        ),
    ]
}

/// The keys of a record's colors, speeds and sizes as rows of numbers, the time last.
pub(crate) type KeyRows = (Vec<[f32; 5]>, Vec<[f32; 2]>, Vec<[f32; 3]>);

pub(crate) fn key_rows(r: &EftRecord) -> KeyRows {
    let color = |k: &EftColorKey| {
        let [r, g, b, a] = k.rgba;
        [r, g, b, a, k.time]
    };
    (
        r.color_keys.iter().map(color).collect(),
        (r.velocity_keys.iter())
            .map(|k| [k.value, k.time])
            .collect(),
        (r.size_keys.iter())
            .map(|k| [k.minimum, k.maximum, k.time])
            .collect(),
    )
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

/// `now` over `was`, whose bits stay when nothing changed.
fn real(was: Option<f32>, now: Number) -> std::result::Result<f32, &'static str> {
    match (was, now) {
        (Some(was), None) if !was.is_finite() => Ok(was),
        (_, None) => Err("is empty or not a number"),
        (Some(was), Some(now)) if now as f32 == was => Ok(was),
        (_, Some(now)) if !(now as f32).is_finite() => Err("is too large"),
        (_, Some(now)) => Ok(now as f32),
    }
}

/// The keys `now` over the list `was`: one that is there already keeps its bits, also in another place.
fn keys<const N: usize>(
    was: &[[f32; N]],
    now: &[[Number; N]],
    what: &str,
) -> Result<Vec<[f32; N]>> {
    let same = |was: &[f32; N], now: &[Number; N]| {
        was.iter().zip(now).all(|(was, now)| match now {
            Some(now) => *now as f32 == *was,
            None => !was.is_finite(),
        })
    };
    let one = |(i, row): (usize, &[Number; N])| {
        let here = was.get(i).filter(|old| same(old, row));
        if let Some(old) = here.or_else(|| was.iter().find(|old| same(old, row))) {
            return Ok(*old);
        }
        let old = was.get(i).filter(|_| was.len() == now.len());
        let mut out = [0.0; N];
        for (c, (out, now)) in out.iter_mut().zip(row).enumerate() {
            *out = real(old.map(|old| old[c]), *now)
                .map_err(|why| refuse(format!("a value of {what} key {i} {why}")))?;
        }
        Ok(out)
    };
    let out: Vec<_> = now.iter().enumerate().map(one).collect::<Result<_>>()?;
    // A slope divides by the time between two keys. What the file had before is not refused.
    let back = |rows: &[[f32; N]]| {
        let pairs = rows.windows(2);
        pairs.filter(|p| p[1][N - 1] <= p[0][N - 1]).count()
    };
    if back(&out) > back(was) {
        return Err(refuse(format!(
            "the times of the {what} keys must go up: two at one time are not possible"
        )));
    }
    Ok(out)
}

fn put(cell: &mut Cell<'_>, now: &[Number]) -> std::result::Result<(), &'static str> {
    const LENGTH: &str = "has another number of values";
    const WHOLE: &str = "must be a whole number of 32 bits";
    let whole = |n: &Number| n.filter(|n| n.fract() == 0.0).ok_or(WHOLE);
    match cell {
        Cell::Real(v) if v.len() == now.len() => {
            for (v, now) in v.iter_mut().zip(now) {
                *v = real(Some(*v), *now)?;
            }
        }
        Cell::Int(v) if v.len() == now.len() => {
            for (v, now) in v.iter_mut().zip(now) {
                let n = whole(now)?;
                let fits = (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&n);
                *v = fits.then_some(n as i32).ok_or(WHOLE)?;
            }
        }
        Cell::Word(v) if v.len() == now.len() => {
            for (v, now) in v.iter_mut().zip(now) {
                let n = whole(now)?;
                let fits = (0.0..=f64::from(u32::MAX)).contains(&n);
                *v = fits.then_some(n as u32).ok_or(WHOLE)?;
            }
        }
        _ => return Err(LENGTH),
    }
    Ok(())
}

/// The highest rate a change may set, in pictures a second. The highest of EP4 to EP8 is 6,000 (measured over every
/// `.EFT`); the game makes 200 in one step at most.
const MOST_RATE: f64 = 100_000.0;

/// The most pictures an emitter is asked for in a second (`EftEmitter::Sample`: from the first value up).
pub(crate) fn most_a_second(r: &EftRecord) -> f64 {
    let [low, high] = [f64::from(r.minimum_rate), f64::from(r.maximum_rate)];
    low + (high - low).abs()
}

/// Whether an emitter goes on making pictures of which some never go: one whose life is not above 0 (a NaN too)
/// does not age, so the game holds more of them the longer it plays.
pub(crate) fn never_empties(r: &EftRecord) -> bool {
    r.continue_emission != 0 && r.minimum_lifetime.max(0.0) == 0.0 && most_a_second(r) > 0.0
}

/// What the game does not take of `r`, of what is another than in `was`.
fn check(was: &EftRecord, r: &EftRecord, file: &EftFile) -> Result<()> {
    let blends = [
        ("source", was.source_blend, r.source_blend),
        ("destination", was.destination_blend, r.destination_blend),
    ];
    for (what, was, now) in blends {
        if was != now && usize::try_from(now).map_or(true, |n| n >= BLEND_NAMES.len()) {
            return Err(refuse(format!(
                "{what} blend {now}: the game draws 0 to {} only",
                BLEND_NAMES.len() - 1
            )));
        }
    }
    let outside = |at: i32, list: &[Vec<u8>]| usize::try_from(at).map_or(true, |n| n >= list.len());
    if was.mesh_index != r.mesh_index && r.mesh_index != -1 && outside(r.mesh_index, &file.meshes) {
        return Err(refuse(format!(
            "mesh {}: the file names {} (-1 is none)",
            r.mesh_index,
            file.meshes.len()
        )));
    }
    let new = |id: &&i32| outside(**id, &file.textures) && !was.texture_ids.contains(*id);
    if let Some(id) = r.texture_ids.iter().find(new) {
        return Err(refuse(format!(
            "texture {id}: the file names {}, counted from 0",
            file.textures.len()
        )));
    }
    // `Simulate` stops the game when rate times seconds is no 32-bit number.
    let rates = |r: &EftRecord| [r.minimum_rate.to_bits(), r.maximum_rate.to_bits()];
    let far = |r: &EftRecord| most_a_second(r).abs().max(f64::from(r.minimum_rate).abs());
    if rates(was) != rates(r) && far(r) > MOST_RATE {
        return Err(refuse(
            "the rate is more than 100,000 pictures a second: the most in a client of EP4 to EP8 is 6,000, and at far \
             more the game stops with an error",
        ));
    }
    if never_empties(r) && !never_empties(was) {
        return Err(refuse(
            "it goes on after its emission time (loop), so its life must be more than 0: at 0 or less a picture never \
             goes, and the game would hold more and more of them",
        ));
    }
    if file.signature != b"EF3" && was.ef3_render_fields != r.ef3_render_fields {
        return Err(refuse("only an EF3 effect holds the two EF3 values"));
    }
    Ok(())
}

/// `was` with `edits`.
pub fn apply(was: &EftFile, edits: &Edits) -> Result<EftFile> {
    let mut out = was.clone();
    for name in &edits.textures {
        let bytes = encode_ansi(name);
        let why = match bytes.as_deref() {
            None => Some(
                "has a character Windows-1252 cannot hold, in which the studio reads and writes file names",
            ),
            Some([]) => Some("is empty"),
            Some(b) => bad_name(b),
        };
        if let Some(why) = why {
            return Err(refuse(format!("the texture name \"{name}\" {why}")));
        }
        out.textures.extend(bytes);
    }
    for edit in &edits.records {
        let at = |why: String| refuse(format!("Emitter {}: {why}", edit.index));
        let old = (was.records.get(edit.index)).ok_or_else(|| at("there is none".to_owned()))?;
        let mut r = old.clone();
        for (name, now) in &edit.values {
            let mut all = cells(&mut r);
            let cell = all.iter_mut().find(|(field, _)| field == name);
            let (_, cell) = cell.ok_or_else(|| at(format!("it has no value {name}")))?;
            put(cell, now).map_err(|why| at(format!("{name} {why}")))?;
        }
        let (color, velocity, size) = key_rows(old);
        let told = |e: FormatError| at(e.to_string());
        if let Some(now) = &edit.color_keys {
            r.color_keys = (keys(&color, now, "color").map_err(told)?.into_iter())
                .map(|[r, g, b, a, time]| EftColorKey {
                    rgba: [r, g, b, a],
                    time,
                })
                .collect();
        }
        if let Some(now) = &edit.velocity_keys {
            r.velocity_keys = (keys(&velocity, now, "speed").map_err(told)?.into_iter())
                .map(|[value, time]| EftVelocityKey { value, time })
                .collect();
        }
        if let Some(now) = &edit.size_keys {
            r.size_keys = (keys(&size, now, "size").map_err(told)?.into_iter())
                .map(|[minimum, maximum, time]| EftSizeKey {
                    minimum,
                    maximum,
                    time,
                })
                .collect();
        }
        if let Some(now) = &edit.texture_ids {
            r.texture_ids.clone_from(now);
        }
        check(old, &r, &out).map_err(told)?;
        out.records[edit.index] = r;
    }
    for &(sequence, entry, time) in &edits.starts {
        let place = (out.sequences.get_mut(sequence)).and_then(|s| s.entries.get_mut(entry));
        let place =
            place.ok_or_else(|| refuse(format!("Sequence {sequence} has no emitter {entry}")))?;
        place.time = real(Some(place.time), time).map_err(|why| {
            refuse(format!(
                "Sequence {sequence}: the start of emitter {entry} {why}"
            ))
        })?;
    }
    Ok(out)
}

/// The bits of every value of a record, its lists by their lengths too.
fn bits(r: &EftRecord) -> Vec<u32> {
    let (color, velocity, size) = key_rows(r);
    let mut plain = r.clone();
    let mut out: Vec<u32> = (cells(&mut plain).iter())
        .flat_map(|(_, c)| c.bits())
        .collect();
    out.extend([color.len(), velocity.len(), size.len()].map(|n| n as u32));
    out.extend(color.iter().flatten().map(|v| v.to_bits()));
    out.extend(velocity.iter().flatten().map(|v| v.to_bits()));
    out.extend(size.iter().flatten().map(|v| v.to_bits()));
    out.extend(r.texture_ids.iter().map(|id| *id as u32));
    out
}

/// Whether two effects are one, bit for bit: a NaN is itself, and 0 is not -0.
pub fn same(a: &EftFile, b: &EftFile) -> bool {
    let records = |f: &EftFile| -> Vec<_> {
        (f.records.iter())
            .map(|r| (r.name.clone(), bits(r)))
            .collect()
    };
    let sequences = |f: &EftFile| -> Vec<_> {
        let entries = |s: &super::eft::EftSequence| -> Vec<_> {
            (s.entries.iter())
                .map(|e| (e.effect_id, e.time.to_bits()))
                .collect()
        };
        (f.sequences.iter())
            .map(|s| (s.name.clone(), entries(s)))
            .collect()
    };
    (&a.signature, &a.meshes, &a.textures) == (&b.signature, &b.meshes, &b.textures)
        && records(a) == records(b)
        && sequences(a) == sequences(b)
}

/// The refusal of a file that does not read back as it was meant.
pub(crate) fn not_the_same() -> FormatError {
    refuse("The effect does not read back as it was edited: nothing was made")
}
