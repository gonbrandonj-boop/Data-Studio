//! CPU skinning exactly as the client's vertex shader does it.
//!
//! `palette[b] = inverse_bind[b] * pose[b].global` (a character
//! mesh has no attachment bone). `VSSkin` sums three slots without
//! skipping any:
//!
//! `skinned = (p,1)·palette[b0]·w0 + (p,1)·palette[b1]·w1 + (p,1)·palette[b2]·w2`
//!
//! and hands the whole float4 to `mul(skinned, transform)`. The projective transform and the rasteriser's divide make
//! the drawn point `skinned.xyz / skinned.w`; with affine palettes `skinned.w` is `w0 + w1 + w2`, so the position the
//! player sees is the weighted average with the weights scaled to sum 1, although the stored weights are never changed.
//! A vertex whose `skinned` is not finite, or whose `w` is not positive, cannot be drawn: its triangles are left out
//! (for NaN this is what the GPU does; for a non-positive `w` the client's clipper may
//! still show a sliver, which this does not reproduce).
//!
//! The divide by `w` is derived from the shader code above, not compared with a client render: it only matters for
//! vertices whose weights do not sum to 1 (21,889 of 2,900,271 character-mesh vertices), and the end-to-end check
//! (`tests/models.rs`, the vehicle pair) uses a mesh whose weights all sum to 1. This is the rasterised image only: the
//! client's CPU paths sum `XMVector3TransformCoord` terms without that divide (picking)
//! and also skip zero-weight slots (the shadow extent).
//!
//! Normals: `n' = n·(float3x3)palette[b0]·w0 + ...`, no inverse transpose, not normalised.

use super::anim::Pose;
use super::math::{Mat4, multiply};
use super::{Joint, PreviewMesh, Skeleton};
use crate::error::{FormatError, Result};

/// A skinned mesh: positions and normals per vertex, and the triangles the client can draw.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinnedGeometry {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    /// Vertices that cannot be drawn (non-finite, or `w <= 0`).
    pub hidden_vertices: usize,
}

/// Skins `mesh` with `skeleton`'s inverse binds and `pose`'s globals. The mesh, skeleton and pose must be in the same
/// space (all client space, or all converted: the formula holds for mirrored matrices). A pose with fewer bones than
/// the palette is refused, as the client refuses such a pairing ("Entity animation has fewer bones than its mesh").
pub fn skin_mesh(mesh: &PreviewMesh, skeleton: &Skeleton, pose: &Pose) -> Result<SkinnedGeometry> {
    skin_to(mesh, &skeleton.joints, pose)
}

/// [`skin_mesh`] with the palette's bones alone.
pub(super) fn skin_to(
    mesh: &PreviewMesh,
    palette: &[Joint],
    pose: &Pose,
) -> Result<SkinnedGeometry> {
    let skin = mesh
        .skin
        .as_ref()
        .ok_or_else(|| FormatError::invalid("the mesh has no skin"))?;
    if pose.joints.len() < palette.len() {
        return Err(FormatError::invalid(
            "Entity animation has fewer bones than its mesh",
        ));
    }
    let palette: Vec<Mat4> = palette
        .iter()
        .zip(&pose.joints)
        .map(|(j, p)| multiply(&j.inverse_bind, &p.global))
        .collect();
    let count = mesh.positions.len() / 3;
    if mesh.normals.len() != count * 3
        || skin.joints.len() != count * 4
        || skin.weights.len() != count * 4
    {
        return Err(FormatError::invalid(
            "the mesh's buffers disagree on its vertex count",
        ));
    }
    let mut positions = Vec::with_capacity(count * 3);
    let mut normals = Vec::with_capacity(count * 3);
    let mut drawable = Vec::with_capacity(count);
    for v in 0..count {
        let p = [
            mesh.positions[3 * v],
            mesh.positions[3 * v + 1],
            mesh.positions[3 * v + 2],
            1.0,
        ];
        let n = [
            mesh.normals[3 * v],
            mesh.normals[3 * v + 1],
            mesh.normals[3 * v + 2],
        ];
        let mut s = [0f32; 4];
        let mut sn = [0f32; 3];
        for slot in 0..3 {
            let bone = usize::from(skin.joints[4 * v + slot]);
            let w = skin.weights[4 * v + slot];
            let m = palette
                .get(bone)
                .ok_or_else(|| FormatError::invalid("mesh vertex names a missing bone"))?;
            for c in 0..4 {
                s[c] += (p[0] * m[c] + p[1] * m[4 + c] + p[2] * m[8 + c] + p[3] * m[12 + c]) * w;
            }
            for c in 0..3 {
                sn[c] += (n[0] * m[c] + n[1] * m[4 + c] + n[2] * m[8 + c]) * w;
            }
        }
        let ok = s.iter().all(|x| x.is_finite()) && s[3] > 0.0;
        drawable.push(ok);
        if ok {
            positions.extend_from_slice(&[s[0] / s[3], s[1] / s[3], s[2] / s[3]]);
        } else {
            positions.extend_from_slice(&[f32::NAN; 3]);
        }
        normals.extend_from_slice(&sn);
    }
    let indices = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| {
            t.iter()
                .all(|&i| drawable.get(i as usize).copied().unwrap_or(false))
        })
        .flatten()
        .copied()
        .collect();
    Ok(SkinnedGeometry {
        positions,
        normals,
        indices,
        hidden_vertices: drawable.iter().filter(|d| !**d).count(),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::model::anim::JointPose;
    use crate::model::math::IDENTITY;
    use crate::model::{Joint, Skin};

    fn mesh(weights: [f32; 3]) -> PreviewMesh {
        PreviewMesh {
            name: "m".into(),
            positions: vec![1.0, 2.0, 3.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            normals: vec![0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0],
            uvs: vec![0.0; 6],
            colors: vec![],
            lightmap_uvs: vec![],
            lightmap: None,
            unlit: false,
            indices: vec![0, 1, 2],
            texture: None,
            skin: Some(Skin {
                joints: vec![0, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0],
                weights: vec![
                    weights[0], weights[1], weights[2], 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
                ],
            }),
        }
    }

    fn skeleton() -> Skeleton {
        Skeleton {
            joints: (0..2)
                .map(|i| Joint {
                    name: format!("bone {i}"),
                    parent: None,
                    inverse_bind: IDENTITY,
                })
                .collect(),
        }
    }

    fn pose(shift: f32) -> Pose {
        let mut moved = IDENTITY;
        moved[13] = shift;
        Pose {
            frame: 0.0,
            joints: vec![
                JointPose {
                    local: IDENTITY,
                    global: IDENTITY,
                },
                JointPose {
                    local: moved,
                    global: moved,
                },
            ],
        }
    }

    #[test]
    fn blends_by_weight_and_divides_by_the_summed_w() {
        let g = skin_mesh(&mesh([0.5, 0.5, 0.0]), &skeleton(), &pose(2.0)).unwrap();
        assert_eq!(&g.positions[0..3], &[1.0, 3.0, 3.0]);
        // Weights summing to 2 are divided out, as the projective divide does.
        let g = skin_mesh(&mesh([1.0, 1.0, 0.0]), &skeleton(), &pose(2.0)).unwrap();
        assert_eq!(&g.positions[0..3], &[1.0, 3.0, 3.0]);
        // ...but normals keep the raw sum.
        assert_eq!(&g.normals[0..3], &[0.0, 2.0, 0.0]);
    }

    #[test]
    fn a_nan_weight_hides_its_triangles() {
        let g = skin_mesh(&mesh([f32::NAN, 0.0, 0.0]), &skeleton(), &pose(1.0)).unwrap();
        assert!(g.indices.is_empty());
        assert_eq!(g.hidden_vertices, 1);
    }

    #[test]
    fn a_short_pose_is_refused() {
        let mut p = pose(0.0);
        p.joints.pop();
        assert!(skin_mesh(&mesh([1.0, 0.0, 0.0]), &skeleton(), &p).is_err());
    }
}
