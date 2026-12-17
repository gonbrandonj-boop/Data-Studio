//! The clips: sampled at every frame, 30 a second.

use serde_json::Value;

use super::read::{Document, at, fail, index, items, nth, text};
use super::skeleton::{Bones, is_one, node_name, quaternion};
use super::{
    BONE_BYTES, Budget, MAX_JOINTS, POSITION_KEY_BYTES, ROTATION_KEY_BYTES, SCALE_TOLERANCE,
};
use crate::error::Result;
use crate::model::anim::{Animation, FRAMES_PER_SECOND, RotationKey, TranslationKey};
use crate::model::math::{Mat4, lerp3, mirror_quaternion, slerp};

pub(super) const MAX_CLIP_KEYS: usize = 1_000_000;
pub(super) const MAX_TOTAL_KEYS: usize = 9 * MAX_CLIP_KEYS;
const FPS: f64 = FRAMES_PER_SECOND as f64;

/// Where an animation's `extras` keep the client clip's own start poses, sixteen numbers a bone.
pub(super) const START: &str = "STUDIO_bind";

/// The start poses an animation keeps ([`START`]); `None` without them, or when they are not whole matrices of numbers.
pub(super) fn start_poses(animation: &Value) -> Option<Vec<Mat4>> {
    let numbers = animation.get("extras")?.get(START)?.as_array()?;
    let (binds, []) = numbers.as_chunks::<16>() else {
        return None;
    };
    let bind = |of: &[Value; 16]| -> Option<Mat4> {
        let mut out = [0.0; 16];
        for (to, from) in out.iter_mut().zip(of) {
            *to = Some(from.as_f64()? as f32).filter(|x| x.is_finite())?;
        }
        Some(out)
    };
    if binds.is_empty() || binds.len() > MAX_JOINTS {
        return None;
    }
    binds.iter().map(bind).collect()
}

/// One sampler's keys, `width` floats each.
pub(super) struct Keys {
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    width: usize,
    step: bool,
}

impl Keys {
    /// Whether every key is on one of the game's frames and blends into the next.
    fn whole(&self) -> bool {
        let off = |t: &f32| (t * FRAMES_PER_SECOND - (t * FRAMES_PER_SECOND).round()).abs() > 0.01;
        !self.step && !self.times.iter().any(off)
    }
}

pub(super) fn same(a: [f32; 4], b: [f32; 4], tolerance: f32) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= tolerance)
}

impl Keys {
    /// A key's translation (the fourth number 0), or its rotation made unit; a zero rotation is none.
    pub fn key(&self, key: usize) -> [f32; 4] {
        let v = &self.values[key * self.width..];
        if self.width == 3 {
            return [v[0], v[1], v[2], 0.0];
        }
        let q = [v[0], v[1], v[2], v[3]];
        let square: f32 = q.iter().map(|x| x * x).sum();
        if square < 1e-12 {
            return [0.0, 0.0, 0.0, 1.0];
        }
        q.map(|x| x / square.sqrt())
    }

    fn sample(&self, seconds: f64) -> [f32; 4] {
        // frame / 30 as a float is often just above the same division in double.
        let reach = seconds + 0.01 / FPS;
        let next = self.times.partition_point(|t| f64::from(*t) <= reach);
        if next == 0 {
            return self.key(0);
        }
        let from = self.key(next - 1);
        if next == self.times.len() || self.step {
            return from;
        }
        let (start, end) = (f64::from(self.times[next - 1]), f64::from(self.times[next]));
        let fraction = ((seconds - start) / (end - start)).clamp(0.0, 1.0) as f32;
        let to = self.key(next);
        if self.width == 4 {
            return slerp(from, to, fraction);
        }
        let [x, y, z] = lerp3([from[0], from[1], from[2]], [to[0], to[1], to[2]], fraction);
        [x, y, z, 0.0]
    }
}

/// `keys` counts the clip's keys, the budget's the file's.
pub(super) fn read_track(
    doc: &Document,
    sampler: &Value,
    width: usize,
    clip: &str,
    keys: &mut usize,
    budget: &mut Budget,
) -> Result<Keys> {
    let mode = sampler.get("interpolation").map_or("LINEAR", text);
    if !matches!(mode, "LINEAR" | "STEP") {
        return fail(format!(
            "GLB model: clip \"{clip}\" uses {mode} interpolation; only LINEAR and STEP are supported"
        ));
    }
    let input = index(at(sampler, "input")?)?;
    let count = doc.count(input)?;
    *keys += count;
    if *keys > MAX_CLIP_KEYS {
        return fail(format!(
            "GLB model: clip \"{clip}\" has more than {MAX_CLIP_KEYS} keys (the limit)"
        ));
    }
    budget.keys += count;
    if budget.keys > MAX_TOTAL_KEYS {
        return fail(format!(
            "GLB model has more than {MAX_TOTAL_KEYS} keys over all its clips (the limit)"
        ));
    }
    let times = doc.floats(input, 1)?;
    let values = doc.floats(index(at(sampler, "output")?)?, width)?;
    if times.is_empty() || values.len() != times.len() * width {
        return fail(format!(
            "GLB model: clip \"{clip}\" has a sampler whose times and values differ in count"
        ));
    }
    if times[0] < 0.0 || times.windows(2).any(|t| t[1] <= t[0]) {
        return fail(format!(
            "GLB model: clip \"{clip}\" has key times that do not increase from 0"
        ));
    }
    Ok(Keys {
        times,
        values,
        width,
        step: mode == "STEP",
    })
}

/// `XMQuaternionMultiply`: `a`, then `b`.
fn then(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        b[3] * a[0] + b[0] * a[3] + b[1] * a[2] - b[2] * a[1],
        b[3] * a[1] - b[0] * a[2] + b[1] * a[3] + b[2] * a[0],
        b[3] * a[2] + b[0] * a[1] - b[1] * a[0] + b[2] * a[3],
        b[3] * a[3] - b[0] * a[0] - b[1] * a[1] - b[2] * a[2],
    ]
}

pub(super) fn transform(p: [f32; 3], m: &Mat4) -> [f32; 3] {
    [0, 1, 2].map(|c| p[0] * m[c] + p[1] * m[4 + c] + p[2] * m[8 + c] + m[12 + c])
}

#[derive(Default)]
struct BoneKeys {
    rotation: Option<Keys>,
    translation: Option<Keys>,
    /// A scaled joint whose scale channel holds 1.
    unscaled: bool,
}

/// The channels of a clip by bone, how many there are, and the last key's time.
fn read_channels(
    doc: &Document,
    bones: &Bones,
    animation: &Value,
    name: &str,
    budget: &mut Budget,
) -> Result<(Vec<BoneKeys>, usize, f64, bool)> {
    let nodes = at(&doc.gltf, "nodes")?;
    let samplers = at(animation, "samplers")?;
    let mut tracks: Vec<BoneKeys> = bones.bones.iter().map(|_| BoneKeys::default()).collect();
    let (mut keys, mut channels, mut duration, mut whole) = (0, 0, 0f64, true);
    for channel in items(at(animation, "channels")?) {
        let target = at(channel, "target")?;
        let Some(node) = target.get("node").map(index).transpose()? else {
            continue;
        };
        let Some(&bone) = bones.bone_of.get(node) else {
            return fail(format!(
                "GLB model: clip \"{name}\" animates node {node}, which does not exist"
            ));
        };
        let above = bones.above[node];
        if bone.is_none() && !above {
            continue;
        }
        let joint = if above { "" } else { "joint " };
        let subject = format!("{joint}{}", node_name(nodes, node));
        let path = text(at(target, "path")?);
        if !matches!(path, "rotation" | "translation" | "scale") {
            return fail(format!(
                "GLB model: clip \"{name}\" animates \"{path}\" of {subject}; only rotation and translation are supported"
            ));
        }
        let sampler = nth(samplers, index(at(channel, "sampler")?)?)?;
        let width = if path == "rotation" { 4 } else { 3 };
        let track = read_track(doc, sampler, width, name, &mut keys, budget)?;
        duration = duration.max(track.times.last().copied().map_or(0.0, f64::from));
        let rest = bones.rest_scale[node];
        if path == "scale" {
            let holds = |scale: [f32; 3]| {
                track.values.iter().enumerate().all(|(i, value)| {
                    let axis = scale[i % 3];
                    (value - axis).abs() <= SCALE_TOLERANCE * axis.abs()
                })
            };
            if holds(rest) {
                continue;
            }
            match bone {
                Some(bone) if !above && !is_one(rest) && !bones.named && holds([1.0; 3]) => {
                    tracks[bone].unscaled = true;
                    continue;
                }
                _ => {}
            }
            let why = if above {
                "a node above the skeleton keeps its rest scale within 0.0001 of it"
            } else if is_one(rest) {
                "joints keep scale 1 within 0.0001"
            } else if bones.named {
                "a joint at a rest scale keeps it within 0.0001"
            } else {
                "a joint at a rest scale keeps it within 0.0001, or 1 where the clip turns it"
            };
            return fail(format!(
                "GLB model: clip \"{name}\" scales {subject}; {why}"
            ));
        }
        let Some(bone) = bone else {
            return fail(format!(
                "GLB model: clip \"{name}\" animates {subject}, which has no bone"
            ));
        };
        // Every channel of a named bone at a rest scale holds its rest: dropped, the bone plays its scaled bind.
        if !above && bones.named && !is_one(rest) {
            continue;
        }
        let slot = if path == "rotation" {
            &mut tracks[bone].rotation
        } else {
            &mut tracks[bone].translation
        };
        whole &= track.whole();
        if slot.replace(track).is_some() {
            return fail(format!(
                "GLB model: clip \"{name}\" has two {path} channels for {subject}"
            ));
        }
        channels += 1;
    }
    Ok((tracks, channels, duration, whole))
}

/// The clip, and whether it is all on the game's own frames.
pub(super) fn read_clip(
    doc: &Document,
    bones: &Bones,
    animation: &Value,
    name: &str,
    budget: &mut Budget,
) -> Result<(Animation, bool)> {
    let (tracks, channels, duration, whole) = read_channels(doc, bones, animation, name, budget)?;
    // A rotation key carries no scale, so a clip that turns a scaled joint of a model keys its scale at 1.
    for (node, bone) in bones.bone_of.iter().enumerate() {
        let rest = bones.rest_scale[node];
        let Some(bone) = bone.filter(|_| !bones.named && !bones.above[node] && !is_one(rest))
        else {
            continue;
        };
        let (turned, unscaled) = (tracks[bone].rotation.is_some(), tracks[bone].unscaled);
        let subject =
            || Ok::<_, crate::error::FormatError>(node_name(at(&doc.gltf, "nodes")?, node));
        if turned && !unscaled {
            return fail(format!(
                "GLB model: clip \"{name}\" turns joint {}, which rests at scale {rest:?}; a turned joint plays at scale 1, so the clip keys its scale at 1",
                subject()?
            ));
        }
        if unscaled && !turned {
            return fail(format!(
                "GLB model: clip \"{name}\" keys the scale of joint {} at 1 without turning it; a joint the clip does not turn plays its rest scale",
                subject()?
            ));
        }
    }

    let frames = (duration * FPS - 0.01).ceil().max(0.0);
    if (frames + 1.0) * channels.max(1) as f64 > MAX_CLIP_KEYS as f64 {
        return fail(format!(
            "GLB model: clip \"{name}\" needs more than {MAX_CLIP_KEYS} keys (the limit) at 30 frames per second"
        ));
    }
    let last_frame = frames as u32;
    let keys = last_frame as usize + 1;
    let key_bytes: usize = tracks
        .iter()
        .map(|t| {
            keys * (if t.rotation.is_some() {
                ROTATION_KEY_BYTES
            } else {
                0
            } + if t.translation.is_some() {
                POSITION_KEY_BYTES
            } else {
                0
            })
        })
        .sum();
    let bytes = bones.bones.len() * BONE_BYTES + key_bytes;
    budget.add(bytes, &format!("clip \"{name}\""))?;

    let mut out = bones.bones.clone();
    for (bone, track) in tracks.iter().enumerate() {
        let refuse = |frame| {
            fail(format!(
                "GLB model: clip \"{name}\" gives {} a key that is not finite at frame {frame}",
                bones.names[bone]
            ))
        };
        // A root bone's keys compose with the rest folded into it.
        let fold = bones.fold[bone].as_ref();
        for frame in 0..=last_frame as i32 {
            let seconds = f64::from(frame) / FPS;
            if let Some(keys) = &track.rotation {
                let mut rotation = mirror_quaternion(keys.sample(seconds));
                if let Some(fold) = fold {
                    rotation = then(rotation, quaternion(fold));
                }
                if !rotation.iter().all(|x| x.is_finite()) {
                    return refuse(frame);
                }
                out[bone].rotations.push(RotationKey { frame, rotation });
            }
            if let Some(keys) = &track.translation {
                let [x, y, z, _] = keys.sample(seconds).map(|v| v * bones.scale[bone]);
                let mut value = [x, y, -z];
                if let Some(fold) = fold {
                    value = transform(value, fold);
                }
                if !value.iter().all(|x| x.is_finite()) {
                    return refuse(frame);
                }
                out[bone].translations.push(TranslationKey { frame, value });
            }
        }
    }
    let clip = Animation {
        fps: FRAMES_PER_SECOND,
        duration_seconds: last_frame as f32 / FRAMES_PER_SECOND,
        first_frame: 0,
        last_frame,
        // Keys sit on every frame: 1 selects the frame's own key.
        key_offset: 1,
        tracks: out,
    };
    Ok((clip, whole))
}
