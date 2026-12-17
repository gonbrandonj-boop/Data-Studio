//! Several meshes shown as the one model the client draws them as: a character's parts, a monster's, mount's or wing's.

use super::skin::skin_to;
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

/// Puts `parts` together, every skinned mesh posed by `pose` (all in client space). `worn`: a mesh keeps only the
/// palette its vertices use, as the client cuts a character's; an entity's pose must have a bone for the whole palette. Without a
/// pose, and for a cloak's cloth, the vertices stay as stored.
pub fn assemble(parts: &[AssemblyPart], pose: Option<&Pose>, worn: bool) -> Result<PreviewModel> {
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
    for part in parts {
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
            let posed = match (pose, &part.model.skeleton, &mesh.skin) {
                (Some(pose), Some(skeleton), Some(skin)) => {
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
