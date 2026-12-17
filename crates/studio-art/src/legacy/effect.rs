//! Effects: an old client's `.EFT` (EFT; EF2 and EF3 from EP6), `.3DE` and `.Seff`, read as the game client reads them
//! into the `EftFile`, `ThreeDeFile` and `SeffFile` of [`crate::effect`], so the effect inspector shows them.
//! A file the client refuses is refused with the client's words. Every count is held to the bytes
//! left before anything is made for it, so what a file makes in memory stays in proportion to its size. Nothing here
//! writes.

use super::Cursor;
use crate::effect::eft::{
    self, EftColorKey, EftFile, EftRecord, EftSequence, EftSequenceEntry, EftSizeKey,
    EftVelocityKey,
};
use crate::effect::lookup::{EFFECT_MESH_FOLDER, effect_mesh_folder};
use crate::effect::seff::{
    self, SEFF_GROUP_CAPACITY, SEFF_SLOT_COUNT, SeffEffect, SeffFile, SeffGroup,
};
use crate::effect::three_de::{self, ThreeDeFile, ThreeDeFrame, ThreeDeFrameVertex, ThreeDeVertex};
use crate::effect::{EffectMesh, EffectSummary};
use crate::error::{FormatError, Result};
use crate::file_name::encode_ansi;

/// Which of the client's effect readers a file goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `ParseEftFile`.
    Eft,
    /// `ParseThreeDeFile`.
    ThreeDe,
    /// `ParseSeffFile`.
    Seff,
}

/// The reader a file goes to by its extension, or `None` when it is none of the three.
pub fn kind_of(path: &str) -> Option<Kind> {
    let name = path.rsplit(['\\', '/']).next()?;
    Some(
        match name.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
            "eft" => Kind::Eft,
            "3de" => Kind::ThreeDe,
            "seff" => Kind::Seff,
            _ => return None,
        },
    )
}

/// An effect as read: the inspector's summary, a 3DE's preview buffers and file, and in words how it was read.
#[derive(Debug, Clone)]
pub struct Opened {
    pub summary: EffectSummary,
    pub mesh: Option<EffectMesh>,
    pub file: Option<ThreeDeFile>,
    /// The file's own name for its type: `EFT`, `EF2`, `EF3`, `3DE` or `Seff`.
    pub schema: String,
    pub layout: String,
}

fn refuse(words: impl Into<String>) -> FormatError {
    FormatError::invalid(words)
}

/// `Reader::Count(stride)` of both readers: a count below 0, or
/// more than the bytes left hold at `stride` bytes each, is refused with `words`.
fn count(c: &mut Cursor<'_>, stride: usize, words: &str) -> Result<usize> {
    let n = c.i32()?;
    match usize::try_from(n) {
        Ok(n) if n <= c.left() / stride => Ok(n),
        _ => Err(refuse(words)),
    }
}

/// `Reader::Text`: a counted string, one trailing NUL dropped.
fn text(c: &mut Cursor<'_>, words: &str) -> Result<Vec<u8>> {
    let n = count(c, 1, words)?;
    let mut t = c.take(n)?.to_vec();
    if t.last() == Some(&0) {
        t.pop();
    }
    Ok(t)
}

const EFT_COUNT: &str = "Invalid EFT count";

/// `ParseEftFile`: the signature `EFT`, `EF2` or `EF3`, the mesh and texture names, the records
/// (each held to 204 bytes; an EF3 record has two more words after its rotation axis), the
/// sequences, and nothing after them.
pub fn eft(bytes: &[u8]) -> Result<EftFile> {
    eft_spots(bytes).map(|(file, _)| file)
}

/// [`eft`], and for each record where its two EF3 words are or would be: right after its rotation axis.
pub(super) fn eft_spots(bytes: &[u8]) -> Result<(EftFile, Vec<usize>)> {
    let mut c = Cursor::new(bytes, |_| "Truncated EFT field".to_owned());
    let signature = c.take(3)?.to_vec();
    if !matches!(signature.as_slice(), b"EFT" | b"EF2" | b"EF3") {
        return Err(refuse("Unknown EFT signature"));
    }
    let ef3 = signature == b"EF3";
    let mut names = || -> Result<Vec<Vec<u8>>> {
        (0..count(&mut c, 4, EFT_COUNT)?)
            .map(|_| text(&mut c, EFT_COUNT))
            .collect()
    };
    let meshes = names()?;
    let textures = names()?;
    let mut spots = Vec::new();
    let records = (0..count(&mut c, 204, EFT_COUNT)?)
        .map(|_| eft_record(&mut c, ef3, &mut spots))
        .collect::<Result<Vec<_>>>()?;
    let sequences = (0..count(&mut c, 8, EFT_COUNT)?)
        .map(|_| {
            let name = text(&mut c, EFT_COUNT)?;
            let entries = (0..count(&mut c, 8, EFT_COUNT)?)
                .map(|_| {
                    Ok(EftSequenceEntry {
                        effect_id: c.i32()?,
                        time: c.f32()?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(EftSequence { name, entries })
        })
        .collect::<Result<Vec<_>>>()?;
    if c.left() != 0 {
        return Err(refuse("Trailing EFT bytes"));
    }
    let file = EftFile {
        signature,
        meshes,
        textures,
        records,
        sequences,
    };
    Ok((file, spots))
}

/// One record in the client's field order.
fn eft_record(c: &mut Cursor<'_>, ef3: bool, spots: &mut Vec<usize>) -> Result<EftRecord> {
    let name = text(c, EFT_COUNT)?;
    let randomize_velocity = [c.i32()?, c.i32()?, c.i32()?];
    let [
        continue_emission,
        destination_blend,
        motion_mode,
        source_blend,
        animation_loop,
    ] = [c.i32()?, c.i32()?, c.i32()?, c.i32()?, c.i32()?];
    let (mesh_index, mesh_animation) = (c.i32()?, c.i32()?);
    let [frame_interval, maximum_rate, maximum_lifetime, minimum_rate] =
        [c.f32()?, c.f32()?, c.f32()?, c.f32()?];
    let [
        minimum_lifetime,
        emission_duration,
        angular_speed,
        unknown44,
    ] = [c.f32()?, c.f32()?, c.f32()?, c.f32()?];
    let [
        spawn_half_extents,
        acceleration,
        position,
        minimum_velocity,
        maximum_velocity,
    ] = [c.vec3()?, c.vec3()?, c.vec3()?, c.vec3()?, c.vec3()?];
    let [base_axis, acceleration_enabled, attraction_enabled] = [c.i32()?, c.i32()?, c.i32()?];
    let attraction_target = c.vec3()?;
    let attraction_strength = c.f32()?;
    let (random_spin, spin_enabled, spin_speed, rotation_axis) =
        (c.i32()?, c.i32()?, c.f32()?, c.i32()?);
    spots.push(c.at);
    let ef3_render_fields = if ef3 { [c.u32()?, c.u32()?] } else { [0, 0] };
    let color_keys = (0..count(c, 20, EFT_COUNT)?)
        .map(|_| {
            Ok(EftColorKey {
                rgba: [c.f32()?, c.f32()?, c.f32()?, c.f32()?],
                time: c.f32()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let velocity_keys = (0..count(c, 8, EFT_COUNT)?)
        .map(|_| {
            Ok(EftVelocityKey {
                value: c.f32()?,
                time: c.f32()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let size_keys = (0..count(c, 12, EFT_COUNT)?)
        .map(|_| {
            Ok(EftSizeKey {
                minimum: c.f32()?,
                maximum: c.f32()?,
                time: c.f32()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let [
        alternate_uv,
        initial_angle_axis,
        minimum_angle_degrees,
        maximum_angle_degrees,
    ] = [c.i32()?, c.i32()?, c.i32()?, c.i32()?];
    let texture_ids = (0..count(c, 4, EFT_COUNT)?)
        .map(|_| c.i32())
        .collect::<Result<Vec<_>>>()?;
    Ok(EftRecord {
        name,
        randomize_velocity,
        continue_emission,
        destination_blend,
        motion_mode,
        source_blend,
        animation_loop,
        mesh_index,
        mesh_animation,
        frame_interval,
        maximum_rate,
        maximum_lifetime,
        minimum_rate,
        minimum_lifetime,
        emission_duration,
        angular_speed,
        unknown44,
        spawn_half_extents,
        acceleration,
        position,
        minimum_velocity,
        maximum_velocity,
        base_axis,
        acceleration_enabled,
        attraction_enabled,
        attraction_target,
        attraction_strength,
        random_spin,
        spin_enabled,
        spin_speed,
        rotation_axis,
        ef3_render_fields,
        color_keys,
        velocity_keys,
        size_keys,
        alternate_uv,
        initial_angle_axis,
        minimum_angle_degrees,
        maximum_angle_degrees,
        texture_ids,
    })
}

const THREE_DE_COUNT: &str = "Invalid 3DE count";
/// `MaximumFrames`.
const MAXIMUM_FRAMES: i32 = 150;
/// The most frame vertices past a 3DE's end the studio fills with zeros, about 20 MB: a studio limit, not the
/// client's. The samples' largest by this measure is 101 × 102 = 10,302 (EP6's and EP8's `r2_entrancewater_ball.3de`,
/// which the client refuses for another reason).
pub const ZERO_FILL_BUDGET: usize = 1 << 20;

/// `ReadAvailable`: the bytes that are left copied over `value`, the rest of it as it was.
fn available<const N: usize>(c: &mut Cursor<'_>, mut value: [u8; N]) -> [u8; N] {
    let n = N.min(c.left());
    if let Ok(b) = c.take(n) {
        value[..n].copy_from_slice(b);
    }
    value
}

fn available_f32(c: &mut Cursor<'_>) -> f32 {
    f32::from_le_bytes(available(c, [0; 4]))
}

/// `RequireFinite`: only drawn values are checked.
fn require_finite(frame: &ThreeDeFrame) -> Result<()> {
    let finite = |v: &ThreeDeFrameVertex| {
        v.position.iter().all(|p| p.is_finite()) && v.u.is_finite() && v.v.is_finite()
    };
    if frame.vertices.iter().all(finite) {
        Ok(())
    } else {
        Err(refuse("Non-finite 3DE frame value"))
    }
}

/// [`three_de`], with how many of its frames the file does not wholly hold.
fn three_de_read(bytes: &[u8]) -> Result<(ThreeDeFile, usize)> {
    let mut c = Cursor::new(bytes, |_| "Truncated 3DE field".to_owned());
    let texture = text(&mut c, THREE_DE_COUNT)?;
    let vertices = (0..count(&mut c, 24, THREE_DE_COUNT)?)
        .map(|_| {
            Ok(ThreeDeVertex {
                position: c.vec3()?,
                unused: c.i32()?,
                u: c.f32()?,
                v: c.f32()?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut faces = Vec::new();
    for _ in 0..count(&mut c, 6, THREE_DE_COUNT)? {
        let mut face = [0u16; 3];
        for index in &mut face {
            *index = c.u16()?;
            if usize::from(*index) >= vertices.len() {
                return Err(refuse("3DE face index outside the vertex list"));
            }
        }
        faces.push(face);
    }
    let mut max_keyframe = i32::from_le_bytes(available(&mut c, [0; 4]));
    let mut frame_count = i32::from_le_bytes(available(&mut c, [0; 4]));
    if !(0..=MAXIMUM_FRAMES).contains(&frame_count) {
        max_keyframe = 0;
        frame_count = 0;
    }
    let frame_count = frame_count.unsigned_abs() as usize;
    let frame_size = 4 + 20 * vertices.len();
    let short = frame_count - frame_count.min(c.left() / frame_size);
    if short.saturating_mul(vertices.len()) > ZERO_FILL_BUDGET {
        return Err(refuse(format!(
            "The 3DE counts {frame_count} frames of {} vertices, {short} of them past its end: the client would draw \
             them as zeros; the studio fills at most {ZERO_FILL_BUDGET} frame vertices so and does not read this file",
            vertices.len()
        )));
    }
    let mut frames = Vec::with_capacity(frame_count);
    for _ in 0..frame_count {
        let keyframe = i32::from_le_bytes(available(&mut c, [0; 4]));
        let points = (0..vertices.len())
            .map(|_| {
                let p = available(&mut c, [0; 12]);
                let axis = |k: usize| f32::from_le_bytes([p[k], p[k + 1], p[k + 2], p[k + 3]]);
                ThreeDeFrameVertex {
                    position: [axis(0), axis(4), axis(8)],
                    u: available_f32(&mut c),
                    v: available_f32(&mut c),
                }
            })
            .collect();
        let frame = ThreeDeFrame {
            keyframe,
            vertices: points,
        };
        require_finite(&frame)?;
        frames.push(frame);
    }
    if frames.is_empty() {
        let base = ThreeDeFrame {
            keyframe: 0,
            vertices: vertices
                .iter()
                .map(|v| ThreeDeFrameVertex {
                    position: v.position,
                    u: v.u,
                    v: v.v,
                })
                .collect(),
        };
        require_finite(&base)?;
        frames.push(base);
    }
    let file = ThreeDeFile {
        texture,
        vertices,
        faces,
        max_keyframe,
        frames,
    };
    Ok((file, short))
}

/// `ParseSeffFile`: the format, six date words and the record count; then slots 0..999 while
/// fewer records were read, a record whose id is not its slot giving only its id; at most 10 effects a group,
/// a texture name under 128 UTF-16 units ending at its first NUL, and the stretch, lift and last
/// word only above formats 2, 3 and 5. Bytes after the records are not read.
pub fn seff(bytes: &[u8]) -> Result<SeffFile> {
    seff_spots(bytes).map(|(file, _)| file)
}

/// [`seff`], and for each emitter where its last word is or would be: right after its lift.
pub(super) fn seff_spots(bytes: &[u8]) -> Result<(SeffFile, Vec<usize>)> {
    let mut c = Cursor::new(bytes, |_| "Truncated .Seff file".to_owned());
    let byte = |c: &mut Cursor<'_>| -> Result<u8> { Ok(c.take(1)?[0]) };
    let format = c.u32()?;
    let mut timestamp = [0i16; 6];
    for word in &mut timestamp {
        *word = c.u16()? as i16;
    }
    let record_count = c.i32()?;
    let (mut groups, mut spots) = (Vec::new(), Vec::new());
    for slot in 0..SEFF_SLOT_COUNT {
        if groups.len() as i32 >= record_count {
            break;
        }
        let id = c.i32()?;
        if i64::from(id) != i64::from(slot) {
            continue;
        }
        let effects = c.i32()?;
        if effects > SEFF_GROUP_CAPACITY as i32 {
            return Err(refuse("A .Seff group has more than 10 effects"));
        }
        let mut emitters = Vec::new();
        for _ in 0..effects.max(0) {
            let particle_count = c.u32()?;
            let velocity = c.f32()?;
            let (blend_mode, emit_mode, lifetime) = (c.u32()?, c.u32()?, c.u32()?);
            let alpha = c.f32()?;
            let length = c.u32()?;
            if length >= 128 {
                return Err(refuse(
                    "A .Seff texture name overruns its 128-character buffer",
                ));
            }
            let mut texture = (0..length).map(|_| c.u16()).collect::<Result<Vec<_>>>()?;
            if let Some(nul) = texture.iter().position(|&u| u == 0) {
                texture.truncate(nul);
            }
            let color = [byte(&mut c)?, byte(&mut c)?, byte(&mut c)?];
            let origin = c.vec3()?;
            let (spread, size) = (c.f32()?, c.f32()?);
            let local = byte(&mut c)?;
            let rotation_speed = c.f32()?;
            let stretch = if format > 2 { c.f32()? } else { 0.0 };
            let lift = if format > 3 { c.f32()? } else { 0.0 };
            spots.push(c.at);
            let trailing = if format > 5 { c.u32()? } else { 0 };
            emitters.push(SeffEffect {
                particle_count,
                velocity,
                blend_mode,
                emit_mode,
                lifetime,
                alpha,
                texture,
                color,
                origin,
                spread,
                size,
                local,
                rotation_speed,
                stretch,
                lift,
                trailing,
            });
        }
        groups.push(SeffGroup { slot, id, emitters });
    }
    let file = SeffFile {
        format,
        timestamp,
        record_count,
        groups,
    };
    Ok((file, spots))
}

/// What the client reads of a Seff of `format` beyond the fields every format has.
fn seff_layout(format: u32) -> String {
    let extra = match format {
        0..=2 => "no stretch, lift or last word",
        3 => "the stretch",
        4 | 5 => "the stretch and the lift",
        _ => "the stretch, the lift and a last word",
    };
    format!("format {format}: each emitter with {extra}")
}

/// Reads `bytes`, the file at `path` in its client (`data\` before it or not): its extension picks the reader, and an
/// EFT's folder is where its meshes are looked up (`<its folder>\3DE\`).
pub fn read(path: &str, bytes: &[u8]) -> Result<Opened> {
    let kind = kind_of(path).ok_or_else(|| {
        FormatError::Unsupported(format!(
            "{path} is not an effect the client reads: .EFT, .3DE or .Seff"
        ))
    })?;
    let relative = match path.get(..5) {
        Some(head) if head.eq_ignore_ascii_case("data\\") => &path[5..],
        _ => path,
    };
    Ok(match kind {
        Kind::Eft => {
            let file = eft(bytes)?;
            let folder = encode_ansi(relative)
                .map_or_else(|| EFFECT_MESH_FOLDER.to_vec(), |p| effect_mesh_folder(&p));
            let schema = String::from_utf8_lossy(&file.signature).into_owned();
            let layout = match file.signature.as_slice() {
                b"EF3" => "EF3: two more words in each record, after its rotation axis",
                b"EF2" => "EF2: read as EFT",
                _ => "EFT",
            };
            Opened {
                summary: EffectSummary::Effect(eft::summarize(&file, &folder)),
                mesh: None,
                file: None,
                schema,
                layout: layout.to_owned(),
            }
        }
        Kind::ThreeDe => {
            let (file, short) = three_de_read(bytes)?;
            let mut layout = format!("3DE: {} frames", file.frames.len());
            if short > 0 {
                layout += &format!(
                    ", the last {short} not wholly in the file: zeros where it ends, as the client reads them"
                );
            }
            Opened {
                summary: EffectSummary::ThreeDe(three_de::summarize(&file)),
                mesh: Some(three_de::mesh(&file)),
                file: Some(file),
                schema: "3DE".to_owned(),
                layout,
            }
        }
        Kind::Seff => {
            let file = seff(bytes)?;
            Opened {
                summary: EffectSummary::Seff(seff::summarize(&file)),
                mesh: None,
                file: None,
                schema: "Seff".to_owned(),
                layout: seff_layout(file.format),
            }
        }
    })
}

#[cfg(test)]
mod real_tests;
#[cfg(test)]
pub(super) mod tests;

/// `ParseThreeDeFile`: the unused texture name, 24-byte vertices, 16-bit triangles each
/// index below the vertex count, then a max key and a frame count read as far as the file goes; a count
/// outside 0..150 keeps the file vertices as the only frame; bytes after the frames are not
/// read. Frames the file does not hold are zeros where its bytes end, as in 34 of the four samples' 3DE
/// files. Only when more than [`ZERO_FILL_BUDGET`] frame vertices would be zeros is the file refused: no sample comes
/// near it, and a crafted count could otherwise make 150 frames of every vertex out of nothing.
#[cfg(test)]
pub fn three_de(bytes: &[u8]) -> Result<ThreeDeFile> {
    three_de_read(bytes).map(|(file, _)| file)
}
