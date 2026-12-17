//! One primitive, in the client's space.

use serde_json::Value;

use super::clip::transform;
use super::read::{Document, at, fail, index};
use super::skeleton::{SkinBones, determinant};
use super::{Budget, INDEX_BYTES, MATRIX_BYTES, VERTEX_BYTES};
use crate::error::Result;
use crate::model::math::{IDENTITY, Mat4, mirror_matrix};
use crate::model::{PreviewMesh, Skin};

const MAX_VERTICES: usize = 65_535;
const MAX_TRIANGLES: usize = 200_000;
pub const MAX_TOTAL_VERTICES: usize = 200_000;
pub const MAX_TOTAL_TRIANGLES: usize = 300_000;

/// How a primitive is read.
pub(super) struct How<'a> {
    pub label: &'a str,
    /// An item's: its node's transform, baked into the vertices. It has no skin.
    pub global: Option<Mat4>,
    /// A character's or an item's file keeps its own winding.
    pub player: bool,
    /// The mesh is marked as in the game's order already.
    pub game_winding: bool,
}

/// The inverse transpose of `m`'s rotation and scale, times the determinant: it keeps a normal's direction. The length
/// differs from the client's, which its shaders and ours both normalise.
fn cofactors(m: &Mat4) -> Mat4 {
    let minor = |a: usize, b: usize, c: usize, d: usize| m[a] * m[d] - m[b] * m[c];
    let mut out = IDENTITY;
    out[0] = minor(5, 6, 9, 10);
    out[1] = -minor(4, 6, 8, 10);
    out[2] = minor(4, 5, 8, 9);
    out[4] = -minor(1, 2, 9, 10);
    out[5] = minor(0, 2, 8, 10);
    out[6] = -minor(0, 1, 8, 9);
    out[8] = minor(1, 2, 5, 6);
    out[9] = -minor(0, 2, 4, 6);
    out[10] = minor(0, 1, 4, 5);
    if determinant(m) < 0.0 {
        for x in &mut out[..12] {
            *x = -*x;
        }
    }
    out
}

/// The three largest of a vertex's weights, by their places, each divided by their sum; one that is not above 0 is 0.
/// `None` when no weight is above 0.
pub(super) fn strongest(weights: &[f32]) -> Option<[(usize, f32); 3]> {
    let mut slots = [0, 1, 2, 3];
    slots.sort_by(|&a, &b| weights[b].total_cmp(&weights[a]));
    let kept = [slots[0], slots[1], slots[2]].map(|from| (from, weights[from].max(0.0)));
    let sum: f32 = kept.iter().map(|(_, w)| w).sum();
    (sum > 0.0).then(|| kept.map(|(from, w)| (from, w / sum)))
}

/// A vertex's three largest influences as bones and weights that add up to 1.
fn influences(
    joints: &[u32],
    weights: &[f32],
    skin: &SkinBones,
    label: &str,
    v: usize,
) -> Result<([u16; 4], [f32; 4])> {
    let Some(strongest) = strongest(weights) else {
        return fail(format!("GLB model: {label} vertex {v} has no skin weight"));
    };
    let (mut bones, mut kept) = ([0u16; 4], [0f32; 4]);
    for (slot, (from, weight)) in strongest.into_iter().enumerate() {
        if weight == 0.0 {
            continue;
        }
        let Some(&bone) = skin.bones.get(joints[from] as usize) else {
            return fail(format!(
                "GLB model: {label} vertex {v} uses JOINTS_0 index {} outside its skin's {} joints",
                joints[from],
                skin.bones.len()
            ));
        };
        bones[slot] = bone as u16; // at most 256 bones
        kept[slot] = weight;
    }
    Ok((bones, kept))
}

/// Whether the triangles are wound against their normals, counted as the client counts.
pub(super) fn against_normals(positions: &[f32], normals: &[f32], indices: &[u32]) -> bool {
    let point = |list: &[f32], i: u32| [0, 1, 2].map(|c| list[i as usize * 3 + c]);
    let agreement: i64 = indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| point(positions, i));
            let (u, v) = (
                [0, 1, 2].map(|k| b[k] - a[k]),
                [0, 1, 2].map(|k| c[k] - a[k]),
            );
            let n = point(normals, t[0]);
            let dot = (u[1] * v[2] - u[2] * v[1]) * n[0]
                + (u[2] * v[0] - u[0] * v[2]) * n[1]
                + (u[0] * v[1] - u[1] * v[0]) * n[2];
            if dot >= 0.0 { 1 } else { -1 }
        })
        .sum();
    agreement < 0
}

/// The mesh, and whether its triangles face against its normals, which then win.
pub(super) fn read_mesh(
    doc: &Document,
    primitive: &Value,
    skin: &SkinBones,
    how: &How,
    budget: &mut Budget,
) -> Result<(PreviewMesh, bool)> {
    let label = how.label;
    if let Some(mode) = primitive
        .get("mode")
        .map(index)
        .transpose()?
        .filter(|m| *m != 4)
    {
        return fail(format!(
            "GLB model: {label} has mode {mode}; only TRIANGLES (4) is supported"
        ));
    }
    let attributes = at(primitive, "attributes")?;
    let attribute = |name: &str| index(at(attributes, name)?);
    let position = attribute("POSITION")?;
    let count = doc.count(position)?;
    if count == 0 || count > MAX_VERTICES {
        return fail(format!(
            "GLB model: {label} has {count} vertices; a part holds 1 to {MAX_VERTICES}"
        ));
    }
    let index_accessor = index(at(primitive, "indices")?)?;
    let index_count = doc.count(index_accessor)?;
    if index_count == 0 || !index_count.is_multiple_of(3) || index_count / 3 > MAX_TRIANGLES {
        return fail(format!(
            "GLB model: {label} has {index_count} indices; a part holds 1 to {MAX_TRIANGLES} triangles"
        ));
    }
    budget.vertices += count;
    budget.triangles += index_count / 3;
    if budget.vertices > MAX_TOTAL_VERTICES {
        return fail(format!(
            "GLB model has more than {MAX_TOTAL_VERTICES} vertices over all its parts (the limit)"
        ));
    }
    if budget.triangles > MAX_TOTAL_TRIANGLES {
        return fail(format!(
            "GLB model has more than {MAX_TOTAL_TRIANGLES} triangles over all its parts (the limit)"
        ));
    }
    let binds = skin.palette.joints.len() * MATRIX_BYTES;
    budget.add(
        count * VERTEX_BYTES + index_count * INDEX_BYTES + binds,
        label,
    )?;
    if how.global.is_some() && attributes.get("NORMAL").is_none() {
        return fail(format!(
            "GLB model: {label} has no NORMAL; an item's reflection needs its normals"
        ));
    }

    let mut positions = doc.floats(position, 3)?;
    let mut normals = doc.floats(attribute("NORMAL")?, 3)?;
    let uvs = doc.floats(attribute("TEXCOORD_0")?, 2)?;
    let (joints, weights) = match how.global {
        None => (
            doc.integers(attribute("JOINTS_0")?, 4)?,
            doc.floats(attribute("WEIGHTS_0")?, 4)?,
        ),
        Some(_) => (Vec::new(), Vec::new()),
    };
    let skinned = how.global.map_or(count * 4, |_| 0);
    if normals.len() != count * 3
        || uvs.len() != count * 2
        || joints.len() != skinned
        || weights.len() != skinned
    {
        return fail(format!(
            "GLB model: {label} attributes do not all hold {count} vertices"
        ));
    }
    for v in positions.iter_mut().skip(2).step_by(3) {
        *v = -*v;
    }
    for v in normals.iter_mut().skip(2).step_by(3) {
        *v = -*v;
    }
    let mut mirrored = false;
    if let Some(mut bake) = how.global {
        mirror_matrix(&mut bake);
        mirrored = determinant(&bake) < 0.0;
        let turn = cofactors(&bake);
        for (list, by) in [(&mut positions, &bake), (&mut normals, &turn)] {
            for p in list.as_chunks_mut::<3>().0 {
                *p = transform(*p, by);
                if !p.iter().all(|x| x.is_finite()) {
                    return fail(format!(
                        "GLB model: {label} is not finite under its node's transform"
                    ));
                }
            }
        }
    }
    let mut bones = Skin {
        joints: Vec::with_capacity(skinned),
        weights: Vec::with_capacity(skinned),
    };
    let vertices = joints
        .as_chunks::<4>()
        .0
        .iter()
        .zip(weights.as_chunks::<4>().0);
    for (v, (joints, weights)) in vertices.enumerate() {
        let (joints, weights) = influences(joints, weights, skin, label, v)?;
        bones.joints.extend(joints);
        bones.weights.extend(weights);
    }
    let mut indices = doc.integers(index_accessor, 1)?;
    if let Some(outside) = indices.iter().find(|i| **i as usize >= count) {
        return fail(format!(
            "GLB model: {label} index {outside} is outside its {count} vertices"
        ));
    }
    // The mirror reversed the winding: a player's file is turned back, unless its node mirrors too; a model's is turned
    // to agree with its normals.
    let turn = if how.player {
        !mirrored
    } else {
        !how.game_winding && against_normals(&positions, &normals, &indices)
    };
    if turn {
        for t in indices.as_chunks_mut::<3>().0 {
            t.swap(1, 2);
        }
    }
    // glTF's own side is the one the mirror turns over, so a file that needs no turn says two things.
    let against = !how.player && !how.game_winding && !turn;
    let mesh = PreviewMesh {
        name: label.to_owned(),
        positions,
        normals,
        uvs,
        colors: Vec::new(),
        lightmap_uvs: Vec::new(),
        lightmap: None,
        unlit: false,
        indices,
        texture: None,
        skin: how.global.is_none().then_some(bones),
    };
    Ok((mesh, against))
}
