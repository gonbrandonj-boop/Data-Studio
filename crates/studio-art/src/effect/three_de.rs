//! A `.3DE` effect mesh, decoded into a [`ThreeDeFile`] and evaluated as the game does ([`evaluate`]).
//!
//! What the client draws is the frames, never the file vertices:
//! positions and UVs interpolate between keyframes, positions are scaled by the particle size, UVs are not. A triangle
//! list of 16-bit indices, drawn with `D3DCULL_NONE` in
//! Direct3D 9 row-vector space. The vertex has no normal: effect vertices are position,
//! diffuse and UV only.

use std::cmp::Ordering;

use super::{RawText, Warning};

/// `ThreeDeVertex`: a file vertex; `unused` is never read.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreeDeVertex {
    pub position: [f32; 3],
    pub unused: i32,
    pub u: f32,
    pub v: f32,
}

/// `ThreeDeFrameVertex`.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreeDeFrameVertex {
    pub position: [f32; 3],
    pub u: f32,
    pub v: f32,
}

/// `ThreeDeFrame`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreeDeFrame {
    pub keyframe: i32,
    pub vertices: Vec<ThreeDeFrameVertex>,
}

/// `ThreeDeFile`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreeDeFile {
    /// Read and never used: the EFT record picks the texture.
    pub texture: Vec<u8>,
    pub vertices: Vec<ThreeDeVertex>,
    pub faces: Vec<[u16; 3]>,
    /// The last key the mesh clock reaches before it loops or holds.
    pub max_keyframe: i32,
    pub frames: Vec<ThreeDeFrame>,
}

/// `EvaluateThreeDe(file, clock, scale)`: the frame vertices at `clock` (keyframe
/// units), positions multiplied by `scale`. The key search starts at the first key above `clock - 2`, then steps back
/// one key while that key is above the clock; at or past the last key, or with one frame, the found key is held;
/// otherwise positions and UVs interpolate linearly, each step rounded to f32 as the client's FPU does.
///
/// A NaN `clock` with two or more frames is not evaluated (empty result): every comparison of the client's search is
/// false, so it stops on the last frame, neither steps back nor holds, and reads the frame after the last one.
pub fn evaluate(file: &ThreeDeFile, clock: f32, scale: f32) -> Vec<ThreeDeFrameVertex> {
    let frames = &file.frames;
    if frames.is_empty() || (clock.is_nan() && frames.len() > 1) {
        return Vec::new();
    }
    let probe = clock - 2.0f32;
    let mut frame = 0usize;
    while frame + 1 < frames.len()
        && f64::from(frames[frame].keyframe).partial_cmp(&f64::from(probe))
            != Some(Ordering::Greater)
    {
        frame += 1;
    }
    if f64::from(frames[frame].keyframe) > f64::from(clock) && frame > 0 {
        frame -= 1;
    }
    let current = &frames[frame];
    let last = frames.len() - 1;
    if frames.len() == 1 || f64::from(frames[last].keyframe) <= f64::from(clock) {
        return current
            .vertices
            .iter()
            .map(|s| ThreeDeFrameVertex {
                position: [
                    s.position[0] * scale,
                    s.position[1] * scale,
                    s.position[2] * scale,
                ],
                u: s.u,
                v: s.v,
            })
            .collect();
    }
    // With a non-NaN clock the search above always leaves a next key here; the guard keeps a broken invariant from
    // indexing past the frames.
    let Some(next) = frames.get(frame + 1) else {
        return Vec::new();
    };
    let key = current.keyframe as f32;
    let elapsed = clock - key;
    let span = next.keyframe as f32 - key;
    let t = elapsed / span;
    current
        .vertices
        .iter()
        .zip(&next.vertices)
        .map(|(from, to)| {
            let mut position = [0f32; 3];
            for (axis, p) in position.iter_mut().enumerate() {
                let delta = to.position[axis] - from.position[axis];
                let step = delta * t;
                *p = (from.position[axis] + step) * scale;
            }
            let du = (to.u - from.u) * t;
            let dv = (to.v - from.v) * t;
            ThreeDeFrameVertex {
                position,
                u: du + from.u,
                v: dv + from.v,
            }
        })
        .collect()
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

fn bounds<'a>(points: impl IntoIterator<Item = &'a [f32; 3]>) -> Option<Bounds> {
    let mut out: Option<Bounds> = None;
    for p in points {
        let b = out.get_or_insert(Bounds { min: *p, max: *p });
        for axis in 0..3 {
            b.min[axis] = b.min[axis].min(p[axis]);
            b.max[axis] = b.max[axis].max(p[axis]);
        }
    }
    out
}

/// A 3DE summarised for the inspector.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreeDeSummary {
    /// "V vertices, F triangles, K frames, keys k0..kN (max keyframe M)".
    pub line: String,
    /// The stored texture name, never used by the client.
    pub texture: RawText,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub frame_count: usize,
    pub keyframes: Vec<i32>,
    pub max_keyframe: i32,
    /// The box of the first frame's positions.
    pub frame0_bounds: Option<Bounds>,
    /// How many file vertices carry a non-zero `unused` word (never read).
    pub unused_nonzero: usize,
    pub warnings: Vec<Warning>,
}

/// The summary of a decoded 3DE.
pub fn summarize(file: &ThreeDeFile) -> ThreeDeSummary {
    let keyframes: Vec<i32> = file.frames.iter().map(|f| f.keyframe).collect();
    let mut warnings = Vec::new();
    if let Some(i) = keyframes.windows(2).position(|k| k[1] <= k[0]) {
        warnings.push(Warning {
            code: "keyframesNotIncreasing",
            message: format!(
                "frame {} key {} is not after frame {i} key {}: interpolation divides by their difference",
                i + 1,
                keyframes[i + 1],
                keyframes[i]
            ),
        });
    }
    let finite = file.frames.iter().all(|f| {
        f.vertices
            .iter()
            .all(|v| v.position.iter().all(|p| p.is_finite()) && v.u.is_finite() && v.v.is_finite())
    });
    if !finite {
        warnings.push(Warning {
            code: "nonFiniteFrameValue",
            message: "a frame holds a non-finite position or UV (the legacy reader refuses these; the table reader \
                      does not check)"
                .to_owned(),
        });
    }
    // The mesh clock loops or holds once it is above max_keyframe (EftMeshClock): a key above it is never reached.
    let highest = keyframes.iter().copied().max().unwrap_or(0);
    if file.max_keyframe < highest {
        warnings.push(Warning {
            code: "keysPastMaxKeyframe",
            message: format!(
                "max keyframe {} is below the key {highest}: the mesh clock loops or holds before reaching it",
                file.max_keyframe
            ),
        });
    }
    // The particle clock starts at 0. Below a first key above 0 the search stays on the first
    // two keys and interpolates with t < 0: the pose is extrapolated, not the first frame's.
    if let [first, _, ..] = keyframes.as_slice()
        && *first > 0
    {
        warnings.push(Warning {
            code: "firstKeyAboveZero",
            message: format!(
                "the first key is {first}: from clock 0 up to it the pose is extrapolated backwards from the first two keys"
            ),
        });
    }
    let frame0_bounds = file
        .frames
        .first()
        .and_then(|f| bounds(f.vertices.iter().map(|v| &v.position)));
    let keys = match (keyframes.first(), keyframes.last()) {
        (Some(a), Some(b)) if keyframes.len() > 1 => format!("keys {a}..{b}"),
        (Some(a), _) => format!("key {a}"),
        _ => "no keys".to_owned(),
    };
    ThreeDeSummary {
        line: format!(
            "{} vertices, {} triangles, {} frames, {keys} (max keyframe {})",
            file.vertices.len(),
            file.faces.len(),
            file.frames.len(),
            file.max_keyframe
        ),
        texture: RawText::new(&file.texture),
        vertex_count: file.vertices.len(),
        triangle_count: file.faces.len(),
        frame_count: file.frames.len(),
        keyframes,
        max_keyframe: file.max_keyframe,
        frame0_bounds,
        unused_nonzero: file.vertices.iter().filter(|v| v.unused != 0).count(),
        warnings,
    }
}

/// One frame of an [`EffectMesh`], ready for a vertex buffer.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectMeshFrame {
    pub keyframe: i32,
    /// x, y, z per vertex.
    pub positions: Vec<f32>,
    /// u, v per vertex.
    pub uvs: Vec<f32>,
}

/// A 3DE as buffers for a preview, in the client's model space with no conversion: row vectors (`point * matrix`), a
/// left-handed, Y-up world (the world camera is `XMMatrixLookAtLH` with up `(0, 1, 0)`), no V flip (UVs as stored, D3D top-left origin), indices as stored.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectMesh {
    /// x, y, z per vertex: `EvaluateThreeDe(file, 0, 1)`, what a particle with a new mesh clock and size 1 draws
    /// (the particle clock starts at 0).
    pub positions: Vec<f32>,
    /// u, v per vertex at clock 0 (not scaled).
    pub uvs: Vec<f32>,
    /// Always `None`: 3DE vertices carry no normal and effect vertices are unlit (position, diffuse, UV).
    pub normals: Option<Vec<f32>>,
    /// A triangle list of 16-bit indices.
    pub indices: Vec<u16>,
    pub vertex_count: usize,
    pub triangle_count: usize,
    /// Every keyframe for animation; between keys positions and UVs interpolate linearly ([`evaluate`]).
    pub frames: Vec<EffectMeshFrame>,
    pub max_keyframe: i32,
    /// The box of every frame's positions.
    pub bounds: Option<Bounds>,
    /// 3DE batches are drawn with `D3DCULL_NONE`.
    pub double_sided: bool,
}

/// The preview buffers of a decoded 3DE.
pub fn mesh(file: &ThreeDeFile) -> EffectMesh {
    let at_zero = evaluate(file, 0.0, 1.0);
    let flat = |v: &[ThreeDeFrameVertex]| -> (Vec<f32>, Vec<f32>) {
        (
            v.iter().flat_map(|p| p.position).collect(),
            v.iter().flat_map(|p| [p.u, p.v]).collect(),
        )
    };
    let (positions, uvs) = flat(&at_zero);
    let frames = file
        .frames
        .iter()
        .map(|f| {
            let (positions, uvs) = flat(&f.vertices);
            EffectMeshFrame {
                keyframe: f.keyframe,
                positions,
                uvs,
            }
        })
        .collect();
    EffectMesh {
        positions,
        uvs,
        normals: None,
        indices: file.faces.iter().flatten().copied().collect(),
        vertex_count: file.vertices.len(),
        triangle_count: file.faces.len(),
        frames,
        max_keyframe: file.max_keyframe,
        bounds: bounds(
            file.frames
                .iter()
                .flat_map(|f| f.vertices.iter().map(|v| &v.position)),
        ),
        double_sided: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(keys: &[(i32, f32)]) -> ThreeDeFile {
        ThreeDeFile {
            texture: Vec::new(),
            vertices: vec![ThreeDeVertex {
                position: [0.0; 3],
                unused: 0,
                u: 0.0,
                v: 0.0,
            }],
            faces: Vec::new(),
            max_keyframe: keys.last().map_or(0, |k| k.0),
            frames: keys
                .iter()
                .map(|&(keyframe, x)| ThreeDeFrame {
                    keyframe,
                    vertices: vec![ThreeDeFrameVertex {
                        position: [x, 0.0, 0.0],
                        u: x,
                        v: 0.0,
                    }],
                })
                .collect(),
        }
    }

    #[test]
    fn evaluation_interpolates_holds_and_scales_like_the_client() {
        let f = file(&[(0, 0.0), (10, 10.0), (20, 30.0)]);
        assert_eq!(evaluate(&f, 0.0, 1.0)[0].position[0], 0.0);
        assert_eq!(evaluate(&f, 5.0, 1.0)[0].position[0], 5.0);
        let at15 = evaluate(&f, 15.0, 2.0)[0];
        assert_eq!(at15.position[0], 40.0, "positions scale");
        assert_eq!(at15.u, 20.0, "UVs do not");
        assert_eq!(
            evaluate(&f, 25.0, 1.0)[0].position[0],
            30.0,
            "held past the last key"
        );
        assert_eq!(
            evaluate(&file(&[(3, 7.0)]), 0.0, 1.0)[0].position[0],
            7.0,
            "one frame is held"
        );
        // A first key above the clock extrapolates backwards (t < 0), as the client's search does.
        assert_eq!(
            evaluate(&file(&[(5, 5.0), (10, 10.0)]), 0.0, 1.0)[0].position[0],
            0.0
        );
        // A NaN clock would read past the frames in the client: nothing, and no panic. One frame is still held.
        assert!(evaluate(&f, f32::NAN, 1.0).is_empty());
        assert_eq!(evaluate(&file(&[(3, 7.0)]), f32::NAN, 1.0).len(), 1);
        // Infinite clocks hold the last key or extrapolate; neither panics.
        assert_eq!(evaluate(&f, f32::INFINITY, 1.0)[0].position[0], 30.0);
        assert_eq!(evaluate(&f, f32::NEG_INFINITY, 1.0).len(), 1);
        // Equal keys divide by zero as the client does (no panic).
        assert_eq!(
            evaluate(&file(&[(0, 0.0), (0, 1.0), (5, 2.0)]), 0.0, 1.0).len(),
            1
        );
    }

    #[test]
    fn mesh_buffers_follow_the_frames() {
        let mut f = file(&[(0, 1.0), (10, 2.0)]);
        f.faces.push([0, 0, 0]);
        let m = mesh(&f);
        assert_eq!(m.positions, vec![1.0, 0.0, 0.0]);
        assert_eq!(m.uvs, vec![1.0, 0.0]);
        assert_eq!(m.indices, vec![0, 0, 0]);
        assert_eq!(m.frames.len(), 2);
        assert!(m.normals.is_none() && m.double_sided);
        assert_eq!(m.bounds.map(|b| b.max[0]), Some(2.0));
        let s = summarize(&f);
        assert_eq!(s.keyframes, vec![0, 10]);
        assert!(s.warnings.is_empty());
        let s = summarize(&file(&[(10, 0.0), (10, 1.0)]));
        assert_eq!(s.warnings[0].code, "keyframesNotIncreasing");
        assert_eq!(s.warnings[1].code, "firstKeyAboveZero");
        let codes = |s: ThreeDeSummary| s.warnings.iter().map(|w| w.code).collect::<Vec<_>>();
        assert!(
            codes(summarize(&file(&[(3, 7.0)]))).is_empty(),
            "one frame is held"
        );
        let mut past = file(&[(0, 0.0), (20, 1.0), (10, 2.0)]);
        past.max_keyframe = 10;
        assert_eq!(
            codes(summarize(&past)),
            ["keyframesNotIncreasing", "keysPastMaxKeyframe"],
            "the highest key counts, not the last"
        );
    }
}
