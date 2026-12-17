//! An `.EFT` effect decoded into an [`EftFile`], then summarised with the meanings the runtime gives each field. A
//! field whose meaning the client does not define is shown raw.

use super::lookup::{EntryLookup, effect_mesh_lookup_in, effect_texture_lookup};
use super::{RawText, Warning};

/// `EftColorKey`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftColorKey {
    pub rgba: [f32; 4],
    /// Seconds of particle age.
    pub time: f32,
}

/// `EftVelocityKey`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftVelocityKey {
    pub value: f32,
    pub time: f32,
}

/// `EftSizeKey`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftSizeKey {
    pub minimum: f32,
    pub maximum: f32,
    pub time: f32,
}

/// One emitter, every field as the file stores it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftRecord {
    pub name: Vec<u8>,
    pub randomize_velocity: [i32; 3],
    pub continue_emission: i32,
    pub destination_blend: i32,
    pub motion_mode: i32,
    pub source_blend: i32,
    pub animation_loop: i32,
    pub mesh_index: i32,
    pub mesh_animation: i32,
    pub frame_interval: f32,
    pub maximum_rate: f32,
    pub maximum_lifetime: f32,
    pub minimum_rate: f32,
    pub minimum_lifetime: f32,
    pub emission_duration: f32,
    pub angular_speed: f32,
    pub unknown44: f32,
    pub spawn_half_extents: [f32; 3],
    pub acceleration: [f32; 3],
    pub position: [f32; 3],
    pub minimum_velocity: [f32; 3],
    pub maximum_velocity: [f32; 3],
    pub base_axis: i32,
    pub acceleration_enabled: i32,
    pub attraction_enabled: i32,
    pub attraction_target: [f32; 3],
    pub attraction_strength: f32,
    pub random_spin: i32,
    pub spin_enabled: i32,
    pub spin_speed: f32,
    pub rotation_axis: i32,
    pub ef3_render_fields: [u32; 2],
    pub color_keys: Vec<EftColorKey>,
    pub velocity_keys: Vec<EftVelocityKey>,
    pub size_keys: Vec<EftSizeKey>,
    pub alternate_uv: i32,
    pub initial_angle_axis: i32,
    pub minimum_angle_degrees: i32,
    pub maximum_angle_degrees: i32,
    pub texture_ids: Vec<i32>,
}

/// `EftSequenceEntry`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftSequenceEntry {
    pub effect_id: i32,
    pub time: f32,
}

/// `EftSequence`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftSequence {
    pub name: Vec<u8>,
    pub entries: Vec<EftSequenceEntry>,
}

/// `EftFile` without the runtime-loaded meshes.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftFile {
    pub signature: Vec<u8>,
    pub meshes: Vec<Vec<u8>>,
    pub textures: Vec<Vec<u8>>,
    pub records: Vec<EftRecord>,
    pub sequences: Vec<EftSequence>,
}

// ---------------------------------------------------------------------------------------------------------------
// Summary
// ---------------------------------------------------------------------------------------------------------------

/// An EFT summarised for the inspector.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EftSummary {
    /// `EFT`, `EF2` or `EF3`.
    pub signature: String,
    /// One line: "EF3: R records, M meshes, T textures, S sequences".
    pub line: String,
    /// The folder the mesh lookups use: `<EFT folder>\3DE\`, `Effect\3DE\` unless the EFT's
    /// path was given ([`super::summarize_at`]).
    pub mesh_folder: String,
    pub meshes: Vec<MeshRef>,
    pub textures: Vec<TextureRef>,
    pub records: Vec<RecordSummary>,
    pub sequences: Vec<SequenceSummary>,
    /// Every warning of the file, its records and sequences.
    pub warning_count: usize,
}

/// One `meshes` name: a 3DE loaded from `<EFT folder>\3DE\<name>`. A mesh that does not load
/// leaves a null entry and the EFT still loads.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshRef {
    pub index: usize,
    pub name: RawText,
    pub lookup: EntryLookup,
    /// Records whose `mesh_index` selects this mesh.
    pub records: Vec<usize>,
}

/// One `textures` name: a file under `Effect\DDS`, selected by the records' texture ids.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextureRef {
    pub index: usize,
    pub name: RawText,
    pub lookup: EntryLookup,
    /// Records whose `texture_ids` name this texture.
    pub records: Vec<usize>,
}

/// How a record draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawKind {
    /// Camera- or axis-aligned textured quads.
    Billboard,
    /// `mesh_animation == 0` with a mesh: the whole 3DE is drawn once per particle instead of billboards (when the
    /// mesh loads; otherwise billboards).
    MeshPerParticle,
    /// `mesh_animation != 0` with a mesh: the 3DE's animated last vertex moves the spawn point; particles are
    /// billboards.
    MeshSpawnPath,
}

/// The emission of a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EmissionKind {
    /// Particles per second, sampled each tick, at most 200 births per tick.
    Rate,
    /// `minimum_rate == maximum_rate == 1` with `continue_emission == 0`: one particle once the duration has run out.
    OneAfterDuration,
    /// `minimum_rate == maximum_rate == 1` with `continue_emission != 0`: one particle per tick after the duration
    /// (frame-rate dependent).
    OnePerTickAfterDuration,
    /// `emission_duration <= 0` with `continue_emission == 0`: the first tick finds no particle and ends the instance.
    Nothing,
}

/// A record: every stored field plus the client-defined meaning of its enums and flags.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordSummary {
    pub index: usize,
    pub name: RawText,
    pub line: String,
    pub draw: DrawKind,
    /// The mesh `mesh_index` selects, when it is in `meshes` (`<= -1` or past the list is no mesh).
    pub mesh: Option<usize>,
    pub emission: EmissionKind,
    /// `Sample(min, max) = min + |max - min| * rand / 32767`: the interval a lifetime is
    /// drawn from. A lifetime `<= 0` never ages or retires.
    pub lifetime_range: [f32; 2],
    /// `linear`, `orbitXZ`, `orbitYX`, `orbitZY`, or `none` for any other value.
    pub motion: &'static str,
    /// `ground`, `upright`, `instanceWorld`, or `cameraFacing` for any other value.
    pub base_axis: &'static str,
    pub blend: Blend,
    /// `x`, `y`, `z` for 1/2/3, `none` otherwise.
    pub rotation_axis: &'static str,
    /// `x`, `y`, `z` for 1/2/3, `none` otherwise.
    pub initial_angle_axis: &'static str,
    /// The texture names the flipbook steps through, by index into the file's textures (`None` for an id outside
    /// the list: a NULL texture is bound and the record still draws).
    pub texture_frames: Vec<Option<usize>>,
    /// EF3 word 0 != 0: Z-write for per-particle meshes. The client calls the EF3 words'
    /// complete behaviour unverified.
    pub depth_write: bool,
    /// EF3 word 1 == 1: billboards are projected onto the ground; never for a
    /// per-particle mesh, which is tested first.
    pub ground_projection: bool,
    pub record: EftRecord,
    pub warnings: Vec<Warning>,
}

/// The two blend factors (indices into game.exe's 0075AF2C table, D3DBLEND = index + 1).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blend {
    pub source: i32,
    pub destination: i32,
    /// The D3DBLEND names of the stored indices (`None` outside 0..12).
    pub source_name: Option<&'static str>,
    pub destination_name: Option<&'static str>,
    /// The source and destination colour factors the client draws with (`BlendFactors`),
    /// or `None` when it builds no pipeline and skips the batch.
    pub drawn_as: Option<[&'static str; 2]>,
    /// Destination index 1 (ONE): the test the client's remaster uses for glowing (additive) batches.
    pub additive: bool,
}

/// One sequence: the records it spawns and when.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SequenceSummary {
    pub index: usize,
    pub name: RawText,
    pub entries: Vec<EftSequenceEntry>,
    /// The largest entry time in seconds, 0 when every time is at most 0 or the list is empty (NaN times are left
    /// out). The instance's start delay is the entry time plus the caller's delay.
    pub span: f32,
    /// The first entry whose effect id is outside the records: most play paths stop the list there, `PlaceFree` skips
    /// only that entry.
    pub first_invalid_entry: Option<usize>,
    pub line: String,
    pub warnings: Vec<Warning>,
}

/// D3DBLEND names of the 0075AF2C indices 0..12.
pub const BLEND_NAMES: [&str; 13] = [
    "ZERO",
    "ONE",
    "SRCCOLOR",
    "INVSRCCOLOR",
    "SRCALPHA",
    "INVSRCALPHA",
    "DESTALPHA",
    "INVDESTALPHA",
    "DESTCOLOR",
    "INVDESTCOLOR",
    "SRCALPHASAT",
    "BOTHSRCALPHA",
    "BOTHINVSRCALPHA",
];

/// The factor `Factor(index)` gives: the table, where BOTHSRCALPHA / BOTHINVSRCALPHA
/// draw as SRCALPHA / INVSRCALPHA (the client's documented shortcut).
fn factor(index: i32) -> Option<&'static str> {
    let i = usize::try_from(index).ok()?;
    match i {
        11 => Some("SRCALPHA"),
        12 => Some("INVSRCALPHA"),
        _ => BLEND_NAMES.get(i).copied(),
    }
}

/// `BlendFactors`: source 11 / 12 override both factors; otherwise both indices must be
/// in the table.
pub fn blend(source: i32, destination: i32) -> Blend {
    let name = |i: i32| {
        usize::try_from(i)
            .ok()
            .and_then(|i| BLEND_NAMES.get(i).copied())
    };
    let drawn_as = match source {
        11 => Some(["SRCALPHA", "INVSRCALPHA"]),
        12 => Some(["INVSRCALPHA", "SRCALPHA"]),
        _ => factor(source).zip(factor(destination)).map(|(s, d)| [s, d]),
    };
    Blend {
        source,
        destination,
        source_name: name(source),
        destination_name: name(destination),
        drawn_as,
        additive: destination == 1,
    }
}

fn axis_name(axis: i32) -> &'static str {
    match axis {
        1 => "x",
        2 => "y",
        3 => "z",
        _ => "none",
    }
}

/// `Sample(a, b)` covers `a .. a + |b - a|`.
fn sample_range(a: f32, b: f32) -> [f32; 2] {
    if a == b {
        [a, a]
    } else {
        [a, a + (b - a).abs()]
    }
}

/// `a > b` with C++ semantics for NaN (false), as the client compares.
fn greater(a: f32, b: f32) -> bool {
    a.partial_cmp(&b) == Some(std::cmp::Ordering::Greater)
}

fn warn(out: &mut Vec<Warning>, code: &'static str, message: String) {
    out.push(Warning { code, message });
}

fn fmt3(v: [f32; 3]) -> String {
    format!("({}, {}, {})", v[0], v[1], v[2])
}

fn record_summary(file: &EftFile, index: usize, r: &EftRecord) -> RecordSummary {
    let mut w = Vec::new();
    let mesh = usize::try_from(r.mesh_index)
        .ok()
        .filter(|&m| m < file.meshes.len());
    let draw = match (mesh, r.mesh_animation) {
        (None, _) => DrawKind::Billboard,
        (Some(_), 0) => DrawKind::MeshPerParticle,
        (Some(_), _) => DrawKind::MeshSpawnPath,
    };
    if r.mesh_index > -1 && mesh.is_none() {
        warn(
            &mut w,
            "meshIndexOutOfRange",
            format!(
                "mesh index {} is past the {} meshes: no mesh",
                r.mesh_index,
                file.meshes.len()
            ),
        );
    }
    let emission = if r.emission_duration <= 0.0 && r.continue_emission == 0 {
        EmissionKind::Nothing
    } else if r.minimum_rate == 1.0 && r.maximum_rate == 1.0 {
        if r.continue_emission == 0 {
            EmissionKind::OneAfterDuration
        } else {
            EmissionKind::OnePerTickAfterDuration
        }
    } else {
        EmissionKind::Rate
    };
    if emission == EmissionKind::Nothing {
        warn(
            &mut w,
            "emitsNothing",
            "emission duration <= 0 with continue emission 0: the record emits nothing".to_owned(),
        );
    }
    let rate = sample_range(r.minimum_rate, r.maximum_rate);
    if emission == EmissionKind::Rate && !greater(rate[1], 0.0) {
        warn(
            &mut w,
            "rateNotPositive",
            format!(
                "the rate sample {}..{} is never positive: no births",
                rate[0], rate[1]
            ),
        );
    }
    // min > max samples above min (Sample uses |max - min|).
    let mut reversed = Vec::new();
    if r.minimum_rate > r.maximum_rate {
        reversed.push("rate".to_owned());
    }
    if r.minimum_lifetime > r.maximum_lifetime {
        reversed.push("lifetime".to_owned());
    }
    for (axis, name) in ["x", "y", "z"].iter().enumerate() {
        if r.minimum_velocity[axis] > r.maximum_velocity[axis] {
            reversed.push(format!("velocity {name}"));
        }
    }
    // The spawn box samples Sample(-half, +half) per axis: a negative half extent is a
    // reversed range, drawn from |half|..3|half|.
    for (axis, name) in ["x", "y", "z"].iter().enumerate() {
        if -r.spawn_half_extents[axis] > r.spawn_half_extents[axis] {
            reversed.push(format!("spawn half extent {name}"));
        }
    }
    // A random spin samples Sample(0, spin_speed): a negative speed spins the other way. The
    // spin only advances with spin_enabled and only turns for rotation axis 1..3, so only then is it shown.
    if r.random_spin != 0
        && r.spin_enabled != 0
        && (1..=3).contains(&r.rotation_axis)
        && 0.0 > r.spin_speed
    {
        reversed.push("random spin 0..spin speed".to_owned());
    }
    for (i, k) in r.size_keys.iter().enumerate() {
        if k.minimum > k.maximum {
            reversed.push(format!("size key {i}"));
        }
    }
    if !reversed.is_empty() {
        warn(
            &mut w,
            "rangeReversed",
            format!(
                "minimum above maximum ({}): Sample draws from min..2*min-max, not between them",
                reversed.join(", ")
            ),
        );
    }
    // The initial angle is applied only for initial-angle axis 1..3.
    if r.minimum_angle_degrees > r.maximum_angle_degrees && (1..=3).contains(&r.initial_angle_axis)
    {
        warn(
            &mut w,
            "angleRangeWraps",
            format!(
                "minimum angle {} above maximum {}: the angle is drawn from [{}, 360] or [0, {}]",
                r.minimum_angle_degrees,
                r.maximum_angle_degrees,
                r.minimum_angle_degrees,
                r.maximum_angle_degrees
            ),
        );
    }
    if r.color_keys.len() == 1 {
        warn(
            &mut w,
            "singleColorKey",
            "one colour key: a key applies only when a next key exists, so the particle stays transparent black"
                .to_owned(),
        );
    }
    let times = |name: &str, t: &[f32], w: &mut Vec<Warning>| {
        if let Some(i) = t.windows(2).position(|p| !greater(p[1], p[0])) {
            warn(
                w,
                "keyTimesNotIncreasing",
                format!(
                    "{name} key {} time {} is not after key {i} time {}: the slope divides by their difference",
                    i + 1,
                    t[i + 1],
                    t[i]
                ),
            );
        }
    };
    times(
        "colour",
        &r.color_keys.iter().map(|k| k.time).collect::<Vec<_>>(),
        &mut w,
    );
    times(
        "size",
        &r.size_keys.iter().map(|k| k.time).collect::<Vec<_>>(),
        &mut w,
    );
    times(
        "velocity",
        &r.velocity_keys.iter().map(|k| k.time).collect::<Vec<_>>(),
        &mut w,
    );
    let motion = match r.motion_mode {
        0 => "linear",
        1 => "orbitXZ",
        2 => "orbitYX",
        3 => "orbitZY",
        _ => "none",
    };
    if motion == "none" {
        warn(
            &mut w,
            "motionModeUnknown",
            format!(
                "motion mode {}: the motion switch is skipped and position never integrates (drawn at position + velocity)",
                r.motion_mode
            ),
        );
    }
    let base_axis = match r.base_axis {
        1 => "ground",
        2 => "upright",
        3 => "instanceWorld",
        _ => "cameraFacing",
    };
    let blend = blend(r.source_blend, r.destination_blend);
    if blend.drawn_as.is_none() {
        warn(
            &mut w,
            "blendNotDrawn",
            format!(
                "blend {}/{} is outside the 0..12 table: no pipeline, the batch is skipped",
                r.source_blend, r.destination_blend
            ),
        );
    }
    let texture_frames: Vec<Option<usize>> = r
        .texture_ids
        .iter()
        .map(|&id| {
            usize::try_from(id)
                .ok()
                .filter(|&i| i < file.textures.len())
        })
        .collect();
    if r.texture_ids.is_empty() {
        warn(
            &mut w,
            "noTexture",
            "no texture ids: drawn with a NULL texture".to_owned(),
        );
    } else if texture_frames.iter().any(Option::is_none) {
        let bad: Vec<String> = r
            .texture_ids
            .iter()
            .zip(&texture_frames)
            .filter(|(_, f)| f.is_none())
            .map(|(id, _)| id.to_string())
            .collect();
        warn(
            &mut w,
            "textureIdOutOfRange",
            format!(
                "texture id {} outside the {} textures: drawn with a NULL texture on that frame",
                bad.join(", "),
                file.textures.len()
            ),
        );
    }
    let depth_write = r.ef3_render_fields[0] != 0;
    let ground_projection = r.ef3_render_fields[1] == 1;

    let mut parts = vec![match (draw, mesh) {
        (DrawKind::MeshPerParticle, Some(m)) => {
            format!("mesh per particle '{}'", super::lossy(&file.meshes[m]))
        }
        (DrawKind::MeshSpawnPath, Some(m)) => {
            format!("animated-mesh spawn '{}'", super::lossy(&file.meshes[m]))
        }
        _ => "billboard".to_owned(),
    }];
    parts.push(match emission {
        EmissionKind::Rate => format!(
            "rate {}..{}/s for {} s{}",
            r.minimum_rate,
            r.maximum_rate,
            r.emission_duration,
            if r.continue_emission != 0 {
                " (+continuous)"
            } else {
                ""
            }
        ),
        EmissionKind::OneAfterDuration => format!("1 particle after {} s", r.emission_duration),
        EmissionKind::OnePerTickAfterDuration => {
            format!("1 per tick after {} s", r.emission_duration)
        }
        EmissionKind::Nothing => "emits nothing".to_owned(),
    });
    let life = sample_range(r.minimum_lifetime, r.maximum_lifetime);
    parts.push(format!(
        "life {}..{} s{}",
        life[0],
        life[1],
        if life[0] <= 0.0 {
            " (never retires if <= 0)"
        } else {
            ""
        }
    ));
    parts.push(format!(
        "box +-{} at {}",
        fmt3(r.spawn_half_extents),
        fmt3(r.position)
    ));
    // Velocity is sampled per axis at birth, again every tick on a randomize axis.
    let random_axes: Vec<&str> = ["x", "y", "z"]
        .iter()
        .zip(r.randomize_velocity)
        .filter(|(_, flag)| *flag != 0)
        .map(|(axis, _)| *axis)
        .collect();
    parts.push(format!(
        "vel {}..{}{}",
        fmt3(r.minimum_velocity),
        fmt3(r.maximum_velocity),
        if random_axes.is_empty() {
            String::new()
        } else {
            format!(" (resampled each tick on {})", random_axes.join(","))
        }
    ));
    parts.push(format!("motion {motion}"));
    if r.acceleration_enabled != 0 {
        parts.push(format!("accel {}", fmt3(r.acceleration)));
    }
    if r.attraction_enabled != 0 {
        parts.push(format!(
            "attract {} x{}",
            fmt3(r.attraction_target),
            r.attraction_strength
        ));
    }
    parts.push(base_axis.to_owned());
    // The stored names, then what BlendFactors draws: source 11 / 12 override an out-of-table destination,
    // so "not drawn" follows drawn_as, never the names alone.
    let stored =
        |name: Option<&str>, index: i32| name.map_or_else(|| index.to_string(), str::to_owned);
    parts.push(match blend.drawn_as {
        Some([s, d]) => format!(
            "blend {}/{}{}{}",
            stored(blend.source_name, r.source_blend),
            stored(blend.destination_name, r.destination_blend),
            if blend.source_name == Some(s) && blend.destination_name == Some(d) {
                String::new()
            } else {
                format!(" (drawn as {s}/{d})")
            },
            if blend.additive { " (additive)" } else { "" }
        ),
        None => format!(
            "blend {}/{} (not drawn)",
            r.source_blend, r.destination_blend
        ),
    });
    if r.texture_ids.len() > 1 {
        parts.push(format!(
            "flipbook {} frames @{} s {}",
            r.texture_ids.len(),
            r.frame_interval,
            if r.animation_loop != 0 {
                "loop"
            } else {
                "hold"
            }
        ));
    } else if let Some(Some(t)) = texture_frames.first() {
        parts.push(format!("texture '{}'", super::lossy(&file.textures[*t])));
    }
    // Spin turns only for rotation axis 1..3.
    if r.spin_enabled != 0 {
        parts.push(if (1..=3).contains(&r.rotation_axis) {
            format!(
                "spin {} {} rad/s{}",
                axis_name(r.rotation_axis),
                r.spin_speed,
                if r.random_spin != 0 { " (random)" } else { "" }
            )
        } else {
            format!("spin enabled, rotation axis {}: no spin", r.rotation_axis)
        });
    }
    // The angle is an integer degree sample, applied when non-zero for axis 1..3.
    if (1..=3).contains(&r.initial_angle_axis) {
        parts.push(format!(
            "initial angle {}..{} deg about {}",
            r.minimum_angle_degrees,
            r.maximum_angle_degrees,
            axis_name(r.initial_angle_axis)
        ));
    }
    if r.alternate_uv != 0 {
        parts.push("mirror UV".to_owned());
    }
    // EF3 word 0 is read only for a per-particle mesh, and word 1 only for billboards.
    if depth_write {
        parts.push(match draw {
            DrawKind::MeshPerParticle => "Z-write".to_owned(),
            _ => "EF3 word 0 set (Z-write applies to per-particle meshes only)".to_owned(),
        });
    }
    if ground_projection {
        parts.push(match draw {
            DrawKind::MeshPerParticle => {
                "EF3 word 1 = 1 (ground projection only if the mesh does not load)".to_owned()
            }
            _ => "ground projection".to_owned(),
        });
    }
    RecordSummary {
        index,
        name: RawText::new(&r.name),
        line: format!("#{index} '{}': {}", super::lossy(&r.name), parts.join(", ")),
        draw,
        mesh,
        emission,
        lifetime_range: life,
        motion,
        base_axis,
        blend,
        rotation_axis: axis_name(r.rotation_axis),
        initial_angle_axis: axis_name(r.initial_angle_axis),
        texture_frames,
        depth_write,
        ground_projection,
        record: r.clone(),
        warnings: w,
    }
}

fn sequence_summary(file: &EftFile, index: usize, s: &EftSequence) -> SequenceSummary {
    let records = file.records.len();
    let valid = |e: &EftSequenceEntry| usize::try_from(e.effect_id).is_ok_and(|i| i < records);
    let first_invalid_entry = s.entries.iter().position(|e| !valid(e));
    let span = s.entries.iter().map(|e| e.time).fold(0.0f32, f32::max);
    let mut warnings = Vec::new();
    if let Some(i) = first_invalid_entry {
        warn(
            &mut warnings,
            "effectIdOutOfRange",
            format!(
                "entry {i} names effect {} of {records} records: most play paths stop the list there, PlaceFree skips it",
                s.entries[i].effect_id
            ),
        );
    }
    let entries: Vec<String> = s
        .entries
        .iter()
        .map(|e| {
            format!(
                "rec {} @{:.2}s{}",
                e.effect_id,
                e.time,
                if valid(e) { "" } else { " (invalid)" }
            )
        })
        .collect();
    SequenceSummary {
        index,
        name: RawText::new(&s.name),
        entries: s.entries.clone(),
        span,
        first_invalid_entry,
        line: format!(
            "seq {index} '{}': {} entries [{}], span {span}",
            super::lossy(&s.name),
            s.entries.len(),
            entries.join(", ")
        ),
        warnings,
    }
}

/// The summary of a decoded EFT whose meshes are looked up under `mesh_folder` (`Effect\3DE\` for an EFT directly in
/// `Effect`; see [`super::lookup::effect_mesh_folder`]).
pub fn summarize(file: &EftFile, mesh_folder: &[u8]) -> EftSummary {
    let records: Vec<RecordSummary> = file
        .records
        .iter()
        .enumerate()
        .map(|(i, r)| record_summary(file, i, r))
        .collect();
    let sequences: Vec<SequenceSummary> = file
        .sequences
        .iter()
        .enumerate()
        .map(|(i, s)| sequence_summary(file, i, s))
        .collect();
    let meshes = file
        .meshes
        .iter()
        .enumerate()
        .map(|(i, name)| MeshRef {
            index: i,
            name: RawText::new(name),
            lookup: effect_mesh_lookup_in(mesh_folder, name),
            records: records
                .iter()
                .filter(|r| r.mesh == Some(i))
                .map(|r| r.index)
                .collect(),
        })
        .collect();
    let textures = file
        .textures
        .iter()
        .enumerate()
        .map(|(i, name)| TextureRef {
            index: i,
            name: RawText::new(name),
            lookup: effect_texture_lookup(name),
            records: records
                .iter()
                .filter(|r| r.texture_frames.contains(&Some(i)))
                .map(|r| r.index)
                .collect(),
        })
        .collect();
    let signature = super::lossy(&file.signature);
    let warning_count = records.iter().map(|r| r.warnings.len()).sum::<usize>()
        + sequences.iter().map(|s| s.warnings.len()).sum::<usize>();
    EftSummary {
        line: format!(
            "{signature}: {} records, {} meshes, {} textures, {} sequences",
            file.records.len(),
            file.meshes.len(),
            file.textures.len(),
            file.sequences.len()
        ),
        signature,
        mesh_folder: super::lossy(mesh_folder),
        meshes,
        textures,
        records,
        sequences,
        warning_count,
    }
}
