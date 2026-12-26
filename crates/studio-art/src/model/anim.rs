//! Character animations (ANIM) and the client's posing.
//!
//! [`decode_animation`] decodes a clip. [`sample_frame`] poses a frame: per bone, the
//! local bind; rotation keys replace its 3x3 (keeping its translation row), position keys replace its translation; the
//! global is `local * global[parent]`. Playback runs at 30 frames a second.
//!
//! The format has no scale keys: a rotated bone loses any scale its local bind had.

use super::math::{Mat4, lerp3, mirror_matrix, multiply, rotation_quaternion, slerp};

/// Playback frames per second (`frame += seconds * 30`).
pub const FRAMES_PER_SECOND: f32 = 30.0;

/// A decoded clip.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Animation {
    /// Always [`FRAMES_PER_SECOND`].
    pub fps: f32,
    /// `last_frame / fps`: playback runs from frame 0 to `last_frame`.
    pub duration_seconds: f32,
    /// Stored, but no sampling or playback code reads it.
    pub first_frame: i32,
    pub last_frame: u32,
    /// How far behind the frame the key scan looks: 1 for an "ANI_V2" source, 2 otherwise.
    pub key_offset: u32,
    /// One track per bone, in file order (parents always earlier).
    pub tracks: Vec<Track>,
}

/// One bone of a clip.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    /// The bone number: the palette entry of a mesh this clip poses.
    pub joint: usize,
    /// `None` for a root.
    pub parent: Option<usize>,
    /// The clip's own start pose of the bone (row-major). Not the mesh's rest pose: never use it as one
    /// (`verify-models.json` 2c).
    pub bind: Mat4,
    /// `bind * inverse(parent bind)`, precomputed.
    pub local_bind: Mat4,
    /// Strictly increasing signed frames (clips start at -1 or -23).
    pub rotations: Vec<RotationKey>,
    pub translations: Vec<TranslationKey>,
}

/// A rotation key: `(x, y, z, w)`, `w` the scalar, normalised.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationKey {
    pub frame: i32,
    pub rotation: [f32; 4],
}

/// A translation key.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationKey {
    pub frame: i32,
    pub value: [f32; 3],
}

/// A bone's matrices at one frame (row-major, row vectors).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JointPose {
    pub local: Mat4,
    /// `local * global[parent]`: the pose the palette multiplies.
    pub global: Mat4,
}

/// Every bone at one frame.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pose {
    /// The frame sampled, after clamping.
    pub frame: f32,
    pub joints: Vec<JointPose>,
}

/// `ClampClipFrame`: a non-finite or negative frame is 0, then at most `last_frame`.
pub fn clamp_frame(frame: f32, last_frame: u32) -> f32 {
    if !frame.is_finite() || frame < 0.0 {
        return 0.0;
    }
    frame.min(last_frame as f32)
}

/// `OriginalKey`: the first key above `frame - offset`, capped at the last; then
/// one step back when that key is above the frame itself.
fn original_key(frames: impl Fn(usize) -> i32, count: usize, frame: f32, offset: u32) -> usize {
    let probe = frame - offset as f32;
    // The frames increase, so the client's scan from the first key is a search by halves: a long clip is not read again
    // for every frame.
    let (mut index, mut end) = (0, count.saturating_sub(1));
    while index < end {
        let middle = index.midpoint(end);
        if frames(middle) as f32 <= probe {
            index = middle + 1;
        } else {
            end = middle;
        }
    }
    if index > 0 && frames(index) as f32 > frame {
        index -= 1;
    }
    index
}

/// `Fraction(first, last, frame)`: 0 for equal frames, otherwise unclamped.
fn fraction(first: i32, last: i32, frame: f32) -> f32 {
    if first == last {
        0.0
    } else {
        (frame - first as f32) / (last as f32 - first as f32)
    }
}

/// The rotation the client gives a bone at an already clamped `frame`, as `LocalBoneMatrix` finds it; `None` for a
/// bone with no rotation key, which keeps the rotation of its start pose.
pub fn rotation_at(
    track: &Track,
    last_frame: u32,
    key_offset: u32,
    frame: f32,
) -> Option<[f32; 4]> {
    let keys = &track.rotations;
    if keys.is_empty() {
        return None;
    }
    let a = original_key(|i| keys[i].frame, keys.len(), frame, key_offset);
    let first = &keys[a];
    let mut rotation = first.rotation;
    let back = keys[keys.len() - 1].frame;
    if back as f32 > frame && a + 1 < keys.len() {
        let next = &keys[a + 1];
        // The rotation's last segment ends at the clip's end frame.
        let end = if a + 2 == keys.len() {
            last_frame as i32
        } else {
            next.frame
        };
        rotation = slerp(rotation, next.rotation, fraction(first.frame, end, frame));
    }
    Some(rotation)
}

/// The position the client gives a bone at an already clamped `frame`; `None` for a bone with no translation key,
/// which keeps the position of its start pose.
pub fn translation_at(track: &Track, key_offset: u32, frame: f32) -> Option<[f32; 3]> {
    let keys = &track.translations;
    if keys.is_empty() {
        return None;
    }
    let a = original_key(|i| keys[i].frame, keys.len(), frame, key_offset);
    let first = &keys[a];
    let mut position = first.value;
    let back = keys[keys.len() - 1].frame;
    if back as f32 > frame && a + 1 < keys.len() {
        let next = &keys[a + 1];
        position = lerp3(
            position,
            next.value,
            fraction(first.frame, next.frame, frame),
        );
    }
    Some(position)
}

/// `LocalBoneMatrix` for one bone at an already clamped frame.
pub(super) fn local_bone_matrix(
    track: &Track,
    last_frame: u32,
    key_offset: u32,
    frame: f32,
) -> Mat4 {
    let mut local = track.local_bind;
    if let Some(rotation) = rotation_at(track, last_frame, key_offset, frame) {
        local = rotation_quaternion(rotation);
        local[12] = track.local_bind[12];
        local[13] = track.local_bind[13];
        local[14] = track.local_bind[14];
        local[15] = 1.0;
    }
    if let Some(position) = translation_at(track, key_offset, frame) {
        local[12] = position[0];
        local[13] = position[1];
        local[14] = position[2];
        local[15] = 1.0;
    }
    local
}

/// `CharacterAnimation::Evaluate(frame)`: every bone's local and global matrix at
/// `frame` (clamped into the clip). A bone left NaN by its clip stays NaN, as in the client.
pub fn sample_frame(animation: &Animation, frame: f32) -> Pose {
    let frame = clamp_frame(frame, animation.last_frame);
    let mut joints: Vec<JointPose> = Vec::with_capacity(animation.tracks.len());
    for track in &animation.tracks {
        let local = local_bone_matrix(track, animation.last_frame, animation.key_offset, frame);
        let global = match track.parent.and_then(|p| joints.get(p)) {
            Some(parent) => multiply(&local, &parent.global),
            None => local,
        };
        joints.push(JointPose { local, global });
    }
    Pose { frame, joints }
}

/// The pose `seconds` after the clip starts: frame `seconds * 30`, clamped (a looping preview wraps `seconds` with
/// [`advance`] first).
pub fn sample(animation: &Animation, seconds: f32) -> Pose {
    sample_frame(animation, seconds * FRAMES_PER_SECOND)
}

/// Converts a client-space pose for a right-handed, column-vector renderer: every matrix mirrored with
/// [`super::math::mirror_matrix`]. Use it with a model converted by [`super::to_right_handed`].
pub fn mirror_pose(pose: &mut Pose) {
    for joint in &mut pose.joints {
        mirror_matrix(&mut joint.local);
        mirror_matrix(&mut joint.global);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::math::IDENTITY;

    fn track(
        parent: Option<usize>,
        rotations: Vec<RotationKey>,
        translations: Vec<TranslationKey>,
    ) -> Track {
        Track {
            joint: 0,
            parent,
            bind: IDENTITY,
            local_bind: IDENTITY,
            rotations,
            translations,
        }
    }

    fn rot_y(angle: f32) -> [f32; 4] {
        [0.0, (angle / 2.0).sin(), 0.0, (angle / 2.0).cos()]
    }

    fn clip(tracks: Vec<Track>, last_frame: u32, key_offset: u32) -> Animation {
        Animation {
            fps: 30.0,
            duration_seconds: last_frame as f32 / 30.0,
            first_frame: 0,
            last_frame,
            key_offset,
            tracks,
        }
    }

    #[test]
    fn original_key_looks_key_offset_frames_back_then_steps_back() {
        let frames = [0, 10, 20];
        let f = |i: usize| frames[i];
        // offset 2 at frame 11: probe 9 -> index 1 (10 > 9), key 10 <= 11 keeps 1.
        assert_eq!(original_key(f, 3, 11.0, 2), 1);
        // frame 21, offset 2: probe 19 -> scan stops at index 2 (20 > 19); 20 <= 21 keeps 2.
        assert_eq!(original_key(f, 3, 21.0, 2), 2);
        // frame 11, offset 1: probe 10 -> 10 <= 10 so index 2; 20 > 11 steps back to 1.
        assert_eq!(original_key(f, 3, 11.0, 1), 1);
        // frame 10.5, offset 2: probe 8.5 -> index 1; 10 <= 10.5 keeps 1.
        assert_eq!(original_key(f, 3, 10.5, 2), 1);
        // frame 9, offset 2: probe 7 -> index 1; 10 > 9 steps back to 0.
        assert_eq!(original_key(f, 3, 9.0, 2), 0);
    }

    #[test]
    fn the_last_rotation_segment_ends_at_the_clip_end() {
        let keys = vec![
            RotationKey {
                frame: 0,
                rotation: rot_y(0.0),
            },
            RotationKey {
                frame: 10,
                rotation: rot_y(1.0),
            },
        ];
        let a = clip(vec![track(None, keys, vec![])], 20, 2);
        // Frame 5 lies in the only segment, which ends at last_frame 20: fraction 0.25, not 0.5.
        let pose = sample_frame(&a, 5.0);
        let expected = rotation_quaternion(slerp(rot_y(0.0), rot_y(1.0), 0.25));
        for (x, y) in pose.joints[0].local.iter().zip(expected.iter()) {
            assert!((x - y).abs() < 1e-6);
        }
        // From the last key on, the key is held.
        let held = sample_frame(&a, 15.0);
        let last = rotation_quaternion(rot_y(1.0));
        for (x, y) in held.joints[0].local.iter().zip(last.iter()) {
            assert!((x - y).abs() < 1e-6);
        }
    }

    #[test]
    fn positions_lerp_to_the_next_key_and_rotations_keep_the_bind_translation() {
        let mut t = track(
            None,
            vec![RotationKey {
                frame: 0,
                rotation: rot_y(0.0),
            }],
            vec![],
        );
        t.local_bind[12] = 3.0;
        let mut u = track(
            Some(0),
            vec![],
            vec![
                TranslationKey {
                    frame: 0,
                    value: [0.0, 0.0, 0.0],
                },
                TranslationKey {
                    frame: 10,
                    value: [0.0, 10.0, 0.0],
                },
                TranslationKey {
                    frame: 20,
                    value: [0.0, 20.0, 0.0],
                },
            ],
        );
        u.joint = 1;
        let a = clip(vec![t, u], 30, 2);
        let pose = sample_frame(&a, 5.0);
        assert_eq!(pose.joints[0].local[12], 3.0);
        assert!((pose.joints[1].local[13] - 5.0).abs() < 1e-6);
        // The child's global adds the parent's translation.
        assert!((pose.joints[1].global[12] - 3.0).abs() < 1e-6);
    }

    /// The client's own expectations: a root keyed at
    /// frames 0 and 20 (x 0 and 10) and a child whose bind is the translation x = 2 (`Matrix(animation, 2)`).
    fn client_clip(key_offset: u32, first_key: i32) -> Animation {
        let mut child_bind = IDENTITY;
        child_bind[12] = 2.0;
        let root = track(
            None,
            vec![],
            vec![
                TranslationKey {
                    frame: first_key,
                    value: [0.0; 3],
                },
                TranslationKey {
                    frame: 20,
                    value: [10.0, 0.0, 0.0],
                },
            ],
        );
        let mut child = track(Some(0), vec![], vec![]);
        child.joint = 1;
        child.bind = child_bind;
        child.local_bind = child_bind;
        clip(vec![root, child], 20, key_offset)
    }

    #[test]
    fn the_clients_animation_expectations_hold() {
        let x =
            |a: &Animation, frame: f32, bone: usize| sample_frame(a, frame).joints[bone].global[12];
        let near = |a: f32, b: f32| (a - b).abs() < 0.0001;
        let c = client_clip(2, 0);
        // interpolation and hierarchy.
        assert!(near(x(&c, 12.0, 0), 6.0) && near(x(&c, 12.0, 1), 8.0));
        // 1275-1280: frame 0 samples the first key; out-of-clip frames are clamped.
        assert!(near(x(&c, 0.0, 0), 0.0));
        assert_eq!(x(&c, -1.0, 0), x(&c, 0.0, 0));
        assert_eq!(x(&c, 21.0, 0), x(&c, 20.0, 0));
        assert_eq!(x(&c, f32::NAN, 0), x(&c, 0.0, 0));
        // 1294-1295: "ANI_V2" (key offset 1) at frame 11.
        assert!(near(x(&client_clip(1, 0), 11.0, 1), 7.5));
        // 1307-1309: signed key frames (a first key at -1).
        let signed = client_clip(2, -1);
        assert!(near(x(&signed, 1.0, 0), 20.0 / 21.0) && near(x(&signed, 12.0, 0), 130.0 / 21.0));
        // 1312-1330: keys 0..3 at x 0, 1, 2, 4: frame 2.5 scans to key 1 and extrapolates 1 -> 2 to 2.5; frame 3 holds
        // the scanned key 2.
        let keys = [(0, 0.0), (1, 1.0), (2, 2.0), (3, 4.0)]
            .iter()
            .map(|&(frame, x)| TranslationKey {
                frame,
                value: [x, 0.0, 0.0],
            })
            .collect();
        let dense = clip(vec![track(None, vec![], keys)], 3, 2);
        assert!(near(x(&dense, 2.5, 0), 2.5));
        assert!(near(x(&dense, 3.0, 0), 2.0));
        // 1339-1344: a NaN bind element is kept and sampling does not fail.
        let mut nan = client_clip(2, 0);
        nan.tracks[1].local_bind[5] = f32::NAN;
        assert_eq!(sample_frame(&nan, 5.0).joints.len(), 2);
    }
}
