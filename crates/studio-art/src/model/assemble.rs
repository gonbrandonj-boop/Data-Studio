//! Several meshes shown as the one model the client draws them as: a character's parts, a monster's, mount's or wing's.

use super::math::{Mat4, multiply};
use super::skin::{SkinnedGeometry, skin_to};
use super::{Pose, PreviewMesh, PreviewModel, Skin, TextureRef, update_bounds};
use crate::error::{FormatError, Result};

/// One part: its decoded mesh file, what it is called, and the texture its table draws it with.
#[derive(Clone)]
pub struct AssemblyPart {
    pub name: String,
    pub model: PreviewModel,
    pub texture: Option<TextureRef>,
    /// The plain texture is shown; a mesh that is already unlit stays so.
    pub unlit: bool,
}

/// How many of a palette's bones, from the first, a mesh's vertices name.
pub(super) fn bones_used(skin: &Skin) -> usize {
    (skin.joints.as_chunks::<4>().0.iter())
        .flat_map(|joints| &joints[..3])
        .max()
        .map_or(0, |joint| usize::from(*joint) + 1)
}

/// Where a part a character holds is drawn: with `local`, then bone `bone` of the pose, in no skin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeldAt {
    pub bone: usize,
    pub local: Mat4,
}

/// A mesh's vertices drawn rigidly with `at.local * pose[at.bone]` (row vectors), as an old client's game draws what
/// a hand holds (EP5 004288b0: the bone's matrix in the pose, before any inverse bind). A normal turns with the
/// matrix's 3x3, as a skinned one does. A pose without that bone is refused; a bone its clip leaves undefined draws
/// nothing, as a vertex skinned to one is not drawn.
fn rigid(mesh: &PreviewMesh, pose: &Pose, at: &HeldAt) -> Result<SkinnedGeometry> {
    let joint = pose.joints.get(at.bone).ok_or_else(|| {
        FormatError::invalid(format!(
            "the clip moves {} bones and the hand is its bone {}",
            pose.joints.len(),
            at.bone
        ))
    })?;
    let m = multiply(&at.local, &joint.global);
    let seen = m.iter().all(|x| x.is_finite());
    let count = mesh.positions.len() / 3;
    let mut positions = Vec::with_capacity(count * 3);
    for p in mesh.positions.as_chunks::<3>().0 {
        for c in 0..3 {
            positions.push(match seen {
                true => p[0] * m[c] + p[1] * m[4 + c] + p[2] * m[8 + c] + m[12 + c],
                false => f32::NAN,
            });
        }
    }
    let mut normals = Vec::with_capacity(mesh.normals.len());
    for n in mesh.normals.as_chunks::<3>().0 {
        for c in 0..3 {
            normals.push(n[0] * m[c] + n[1] * m[4 + c] + n[2] * m[8 + c]);
        }
    }
    Ok(SkinnedGeometry {
        positions,
        normals,
        indices: if seen {
            mesh.indices.clone()
        } else {
            Vec::new()
        },
        hidden_vertices: if seen { 0 } else { count },
    })
}

/// Puts `parts` together, every skinned mesh posed by `pose` (all in client space). `worn`: a mesh keeps only the
/// palette its vertices use, as the client cuts a character's; an entity's pose must have a bone for the whole palette. Without a
/// pose, and for a cloak's cloth, the vertices stay as stored.
pub fn assemble(parts: &[AssemblyPart], pose: Option<&Pose>, worn: bool) -> Result<PreviewModel> {
    assemble_held(parts, pose, worn, &[])
}

/// [`assemble`], some parts held by the character the others are: part `i` with `held[i]` is drawn at its bone of
/// the pose ([`HeldAt`]); without a pose it stays as stored, like every part.
pub fn assemble_held(
    parts: &[AssemblyPart],
    pose: Option<&Pose>,
    worn: bool,
    held: &[Option<HeldAt>],
) -> Result<PreviewModel> {
    let first = &parts
        .first()
        .ok_or_else(|| FormatError::invalid("there is no part to draw"))?
        .model;
    let mut out = PreviewModel {
        kind: first.kind,
        space: first.space,
        meshes: Vec::new(),
        skeleton: None,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        textures: Vec::new(),
        cull_back_faces: Some(true),
        morph: None,
        vertex_animation: None,
        notes: Vec::new(),
    };
    for (i, part) in parts.iter().enumerate() {
        let at = held.get(i).copied().flatten();
        if part.model.cull_back_faces != Some(true) {
            out.cull_back_faces = Some(false);
        }
        let texture = part.texture.as_ref().map(|texture| {
            out.textures
                .iter()
                .position(|known| known == texture)
                .unwrap_or_else(|| {
                    out.textures.push(texture.clone());
                    out.textures.len() - 1
                })
        });
        for mesh in &part.model.meshes {
            let posed = match (pose, at, &part.model.skeleton, &mesh.skin) {
                (Some(pose), Some(at), ..) => Some(rigid(mesh, pose, &at)?),
                (Some(pose), None, Some(skeleton), Some(skin)) => {
                    let used = match worn {
                        true => bones_used(skin).min(skeleton.joints.len()),
                        false => skeleton.joints.len(),
                    };
                    Some(skin_to(mesh, &skeleton.joints[..used], pose)?)
                }
                _ => None,
            };
            // What posing makes new is not copied first: this runs for every frame of a clip.
            let (positions, normals, indices) = match posed {
                Some(posed) => (posed.positions, posed.normals, posed.indices),
                None => (
                    mesh.positions.clone(),
                    mesh.normals.clone(),
                    mesh.indices.clone(),
                ),
            };
            out.meshes.push(PreviewMesh {
                name: part.name.clone(),
                positions,
                normals,
                uvs: mesh.uvs.clone(),
                colors: mesh.colors.clone(),
                lightmap_uvs: mesh.lightmap_uvs.clone(),
                lightmap: mesh.lightmap,
                unlit: mesh.unlit || part.unlit,
                indices,
                texture,
                skin: None,
            });
        }
    }
    update_bounds(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::model::math::IDENTITY;
    use crate::model::{Joint, JointPose, ModelKind, Skeleton, Skin, Space, asset_ref};

    /// A triangle on bone 1 of a palette of `bones`.
    fn part(name: &str, bones: usize, texture: Option<&str>) -> AssemblyPart {
        let mesh = PreviewMesh {
            name: "mesh".into(),
            positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            normals: vec![0.0; 9],
            uvs: vec![0.0; 6],
            colors: vec![],
            lightmap_uvs: vec![],
            lightmap: None,
            unlit: false,
            indices: vec![0, 1, 2],
            texture: None,
            skin: (bones > 0).then(|| Skin {
                joints: [1, 0, 0, 0].repeat(3),
                weights: [1.0, 0.0, 0.0, 0.0].repeat(3),
            }),
        };
        let joint = |i: usize| Joint {
            name: i.to_string(),
            parent: None,
            inverse_bind: IDENTITY,
        };
        AssemblyPart {
            name: name.into(),
            model: PreviewModel {
                kind: ModelKind::CharacterMesh,
                space: Space::Client,
                meshes: vec![mesh],
                skeleton: (bones > 0).then(|| Skeleton {
                    joints: (0..bones).map(joint).collect(),
                }),
                bounds_min: [0.0; 3],
                bounds_max: [0.0; 3],
                textures: vec![],
                cull_back_faces: Some(bones > 0),
                morph: None,
                vertex_animation: None,
                notes: vec!["no texture".into()],
            },
            texture: texture.map(|t| asset_ref(t.as_bytes())),
            unlit: false,
        }
    }

    /// Two bones, the second raised by 5.
    fn pose() -> Pose {
        let mut raised = IDENTITY;
        raised[13] = 5.0;
        Pose {
            frame: 0.0,
            joints: [IDENTITY, raised]
                .map(|m| JointPose {
                    local: m,
                    global: m,
                })
                .into(),
        }
    }

    #[test]
    fn parts_are_posed_together_and_share_a_texture() {
        // The first part's palette is longer than the pose; its vertices use two bones.
        let parts = || {
            vec![
                part("upper", 9, Some(r"a\b.dds")),
                part("lower", 2, Some(r"a\b.dds")),
                part("cloth", 0, None),
            ]
        };
        // A monster's clip must move its mesh's whole palette.
        assert!(assemble(&parts(), Some(&pose()), false).is_err());
        let m = assemble(&parts(), Some(&pose()), true).unwrap();
        let seen: Vec<_> = m
            .meshes
            .iter()
            .map(|x| (x.name.as_str(), x.positions[1], x.texture))
            .collect();
        assert_eq!(
            seen,
            [
                ("upper", 5.0, Some(0)),
                ("lower", 5.0, Some(0)),
                ("cloth", 0.0, None)
            ]
        );
        assert_eq!(m.textures.len(), 1);
        assert_eq!((m.bounds_min[1], m.bounds_max[1]), (0.0, 6.0));
        // The cloth draws both sides, so the model does.
        assert_eq!(m.cull_back_faces, Some(false));
        assert!(m.notes.is_empty());
    }

    #[test]
    fn a_held_part_is_drawn_at_its_bone_of_the_pose_and_the_body_is_skinned_as_before() {
        // The hand is bone 1, raised by 5; what it holds is turned a quarter round Z first: +X becomes +Y.
        let mut turn = IDENTITY;
        (turn[0], turn[1], turn[4], turn[5]) = (0.0, 1.0, -1.0, 0.0);
        let hand = Some(HeldAt {
            bone: 1,
            local: turn,
        });
        let mut blade = part("blade", 0, None);
        blade.model.meshes[0].normals = [1.0, 0.0, 0.0].repeat(3);
        let parts = [part("upper", 2, None), blade];
        let m = assemble_held(&parts, Some(&pose()), true, &[None, hand]).unwrap();
        // The body as `assemble` poses it; the blade's (1, 0, 0) at (0, 1 + 5, 0), its normal turned with it.
        assert_eq!(m.meshes[0].positions[1], 5.0);
        assert_eq!(m.meshes[1].positions[..6], [0.0, 5.0, 0.0, 0.0, 6.0, 0.0]);
        assert_eq!(m.meshes[1].normals[..3], [0.0, 1.0, 0.0]);
        assert_eq!(m.meshes[1].indices, [0, 1, 2]);
        // Without a pose it stays as stored, with the same meshes: the view is the same document, posed or not.
        let still = assemble_held(&parts, None, true, &[None, hand]).unwrap();
        assert_eq!(
            still.meshes[1].positions[..6],
            [0.0, 0.0, 0.0, 1.0, 0.0, 0.0]
        );
        assert_eq!(still.meshes.len(), m.meshes.len());
        // A clip without the hand's bone is refused in words; a bone the clip leaves undefined draws nothing.
        let far = Some(HeldAt {
            bone: 7,
            local: IDENTITY,
        });
        let why = assemble_held(&parts, Some(&pose()), true, &[None, far]).unwrap_err();
        assert!(why.to_string().contains("bone 7"), "{why}");
        let mut lost = pose();
        lost.joints[1].global[12] = f32::NAN;
        let unposed = HeldAt {
            bone: 1,
            local: IDENTITY,
        };
        let none = assemble_held(&parts[1..], Some(&lost), true, &[Some(unposed)]).unwrap();
        assert!(none.meshes[0].indices.is_empty());
        // `assemble` is the same with nothing held.
        assert_eq!(
            assemble(&parts, Some(&pose()), true).unwrap().meshes[1].positions[..3],
            [0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn an_unlit_part_or_mesh_is_unlit_and_the_others_are_not() {
        let mut collar = part("cloak", 0, None);
        collar.unlit = true;
        let mut cloth = part("cloth", 0, None);
        cloth.model.meshes[0].unlit = true;
        let m = assemble(&[part("upper", 0, None), collar, cloth], None, true).unwrap();
        let unlit: Vec<_> = m.meshes.iter().map(|x| x.unlit).collect();
        assert_eq!(unlit, [false, true, true]);
    }

    #[test]
    fn without_a_pose_the_vertices_stay_as_stored_and_no_part_is_refused() {
        let m = assemble(&[part("upper", 2, None)], None, true).unwrap();
        assert_eq!(m.meshes[0].positions[1], 0.0);
        assert_eq!(m.cull_back_faces, Some(true));
        assert!(assemble(&[], None, true).is_err());
        let mut short = pose();
        short.joints.pop();
        assert!(assemble(&[part("upper", 2, None)], Some(&short), true).is_err());
    }
}
