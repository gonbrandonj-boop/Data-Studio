//! The bones and the skins.

use std::collections::BTreeMap;

use serde_json::Value;

use super::clip::{read_track, same};
use super::read::{Document, at, fail, index, items, list, node_matrix, nth, number, text};
use super::{Budget, GlbKind, MATRIX_BYTES, MAX_JOINTS, SCALE_TOLERANCE};
use crate::error::Result;
use crate::model::anim::Track;
use crate::model::math::{IDENTITY, Mat4, mirror_matrix, multiply};
use crate::model::{Joint, Skeleton};

const MAX_NODES_ABOVE: usize = 4096;

pub(super) struct Bones {
    /// Per node: its bone.
    pub bone_of: Vec<Option<usize>>,
    /// Per node: it is no joint and has a joint below it.
    pub above: Vec<bool>,
    /// Per node: the uniform scale of one above a joint, or the scale a joint keeps in its local bind.
    pub rest_scale: Vec<[f32; 3]>,
    /// The joints are the nodes named `bone<N>`.
    pub named: bool,
    /// The rest pose, parents first.
    pub bones: Vec<Track>,
    pub names: Vec<String>,
    /// Per bone: the uniform scale of the nodes above it, folded into its translations and inverse binds.
    pub scale: Vec<f32>,
    /// Per bone: the rigid rest of the nodes above a named root bone, folded into its rest and keys.
    pub fold: Vec<Option<Mat4>>,
}

pub(super) fn node_name(nodes: &Value, node: usize) -> String {
    match nodes.get(node).and_then(|n| n.get("name")) {
        Some(name) => format!("node {node} \"{}\"", text(name)),
        None => format!("node {node}"),
    }
}

/// Each node's parent.
pub(super) fn parents(nodes: &Value) -> Result<Vec<Option<usize>>> {
    let nodes = items(nodes);
    let mut parent = vec![None; nodes.len()];
    for (node, value) in nodes.iter().enumerate() {
        for child in list(value, "children") {
            let child = index(child)?;
            match parent.get_mut(child) {
                Some(slot @ None) => *slot = Some(node),
                _ => {
                    return fail(format!(
                        "GLB model: child node {child} is missing or has two parents"
                    ));
                }
            }
        }
    }
    Ok(parent)
}

/// N of a node named `bone<N>`, at most [`MAX_JOINTS`].
fn named_bone(node: &Value) -> Option<usize> {
    let digits = text(node.get("name")?).strip_prefix("bone")?;
    if digits.is_empty()
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || (digits.len() > 1 && digits.starts_with('0'))
    {
        return None;
    }
    Some(
        digits
            .parse()
            .map_or(MAX_JOINTS, |n: usize| n.min(MAX_JOINTS)),
    )
}

/// The joints: the skins' in their order, or the nodes named `bone<N>` by number.
fn joints(doc: &Document, nodes: &Value, named: bool) -> Result<Vec<usize>> {
    let mut joints = Vec::new();
    if !named {
        for skin in list(&doc.gltf, "skins") {
            for joint in items(at(skin, "joints")?) {
                let node = index(joint)?;
                if node >= items(nodes).len() {
                    return fail(format!("GLB model: skin joint {node} is not a node"));
                }
                joints.push(node);
            }
        }
        let mut seen = std::collections::HashSet::new();
        joints.retain(|node| seen.insert(*node));
        return Ok(joints);
    }
    let mut by_number = BTreeMap::new();
    for (node, value) in items(nodes).iter().enumerate() {
        let Some(bone) = named_bone(value) else {
            continue;
        };
        if bone >= MAX_JOINTS {
            let name = node_name(nodes, node);
            return fail(format!(
                "GLB model: {name} is past the limit of {MAX_JOINTS} bones"
            ));
        }
        if by_number.insert(bone, node).is_some() {
            return fail(format!("GLB model: two nodes are named bone{bone}"));
        }
    }
    if by_number.is_empty() {
        return fail(
            "GLB model has no node named bone0; a player model's bones are its nodes named bone<N>",
        );
    }
    for (bone, node) in by_number {
        if bone != joints.len() {
            return fail(format!(
                "GLB model has bone{bone} but no node named bone{}; named bones run from bone0 without a gap",
                joints.len()
            ));
        }
        joints.push(node);
    }
    Ok(joints)
}

/// The nodes above the joints that are no joints.
fn nodes_above(joints: &[usize], is_joint: &[bool], parent: &[Option<usize>]) -> Result<Vec<bool>> {
    let mut above = vec![false; parent.len()];
    // Per node, the walk that reached it: this walk's own mark again is a cycle, an earlier one's a path already done.
    let mut walk = vec![0; parent.len()];
    for (j, &joint) in joints.iter().enumerate() {
        if walk[joint] != 0 {
            continue;
        }
        walk[joint] = j + 1;
        let mut at = parent[joint];
        while let Some(node) = at {
            if walk[node] == j + 1 {
                return fail("GLB model: the node hierarchy has a cycle");
            }
            if walk[node] != 0 {
                break;
            }
            walk[node] = j + 1;
            above[node] = !is_joint[node];
            at = parent[node];
        }
    }
    let count = above.iter().filter(|a| **a).count();
    if count > MAX_NODES_ABOVE {
        return fail(format!(
            "GLB model has {count} nodes above its joints; the limit is {MAX_NODES_ABOVE}"
        ));
    }
    Ok(above)
}

pub(super) fn row_length(m: &Mat4, row: usize) -> f32 {
    m[row * 4..row * 4 + 3]
        .iter()
        .map(|x| x * x)
        .sum::<f32>()
        .sqrt()
}

fn dot_rows(m: &Mat4, a: usize, b: usize) -> f32 {
    (0..3).map(|c| m[a * 4 + c] * m[b * 4 + c]).sum()
}

pub(super) fn determinant(m: &Mat4) -> f32 {
    m[0] * (m[5] * m[10] - m[6] * m[9]) - m[1] * (m[4] * m[10] - m[6] * m[8])
        + m[2] * (m[4] * m[9] - m[5] * m[8])
}

/// `XMQuaternionRotationMatrix` of a rotation.
pub(super) fn quaternion(m: &Mat4) -> [f32; 4] {
    let (xx, yy, zz) = (m[0], m[5], m[10]);
    // Four times the square of each component; the largest is the safe divisor.
    let squares = [
        1.0 + xx - yy - zz,
        1.0 - xx + yy - zz,
        1.0 - xx - yy + zz,
        1.0 + xx + yy + zz,
    ];
    let largest = (0..4)
        .max_by(|&a, &b| squares[a].total_cmp(&squares[b]))
        .unwrap_or(3);
    let (xy, xz, yz) = (m[1] + m[4], m[2] + m[8], m[6] + m[9]);
    let (xw, yw, zw) = (m[6] - m[9], m[8] - m[2], m[1] - m[4]);
    let products = match largest {
        0 => [squares[0], xy, xz, xw],
        1 => [xy, squares[1], yz, yw],
        2 => [xz, yz, squares[2], zw],
        _ => [xw, yw, zw, squares[3]],
    };
    products.map(|p| p * 0.5 / squares[largest].sqrt())
}

pub(super) fn is_one(scale: [f32; 3]) -> bool {
    scale == [1.0; 3]
}

/// Whether a rotation or translation channel holds its node's rest at every key, the node resting at a scale.
fn holds_scaled_rest(
    doc: &Document,
    node: &Value,
    animation: &Value,
    channel: &Value,
    keys: &mut usize,
    budget: &mut Budget,
) -> Result<bool> {
    let mut m = node_matrix(node)?;
    let lengths = [0, 1, 2].map(|row| row_length(&m, row));
    if lengths.contains(&0.0) || lengths.iter().all(|l| (l - 1.0).abs() <= SCALE_TOLERANCE) {
        return Ok(false);
    }
    for row in 0..3 {
        for column in 0..3 {
            m[row * 4 + column] /= lengths[row];
        }
    }
    let turn = text(at(at(channel, "target")?, "path")?) == "rotation";
    let sampler = nth(at(animation, "samplers")?, index(at(channel, "sampler")?)?)?;
    let name = animation.get("name").map_or("", text);
    let track = read_track(doc, sampler, if turn { 4 } else { 3 }, name, keys, budget)?;
    let rest = quaternion(&m);
    let moved = [m[12], m[13], m[14], 0.0];
    let length = moved.iter().map(|x| x * x).sum::<f32>().sqrt();
    Ok((0..track.times.len()).all(|key| {
        let value = track.key(key);
        if turn {
            same(value, rest, SCALE_TOLERANCE) || same(value, rest.map(|x| -x), SCALE_TOLERANCE)
        } else {
            same(value, moved, SCALE_TOLERANCE * length.max(1.0))
        }
    }))
}

/// A node's mirrored rest local under the uniform scale of the nodes above it, and the scale it hands on.
struct RestLocals<'a> {
    nodes: &'a Value,
    is_joint: &'a [bool],
    moved: &'a [bool],
    named: bool,
    scale: Vec<[f32; 3]>,
}

impl RestLocals<'_> {
    fn local(&mut self, node: usize, scale: f32) -> Result<(Mat4, f32)> {
        let value = nth(self.nodes, node)?;
        let name = node_name(self.nodes, node);
        let mut local = node_matrix(value)?;
        mirror_matrix(&mut local);
        let [x, y, z] = [0, 1, 2].map(|row| row_length(&local, row));
        let (low, high) = (x.min(y).min(z), x.max(y).max(z));
        let uniform = low > 0.0 && (high - low) <= SCALE_TOLERANCE * high;
        let mean = (x + y + z) / 3.0;
        let (mut own, mut kept) = (1.0, [1.0; 3]);
        if !self.is_joint[node] {
            if !uniform {
                return fail(format!(
                    "GLB model: {name} above the skeleton has scale ({x}, {y}, {z}); only a uniform scale can be folded into the bones below it"
                ));
            }
            own = mean;
            for row in 0..3 {
                for column in 0..3 {
                    local[row * 4 + column] /= own;
                }
            }
            self.scale[node] = [own; 3];
        } else if self.named {
            if !self.moved[node] && uniform {
                kept = [mean; 3];
                self.scale[node] = kept;
            }
        } else {
            // A channel replaces the node's scale, so a clip's scale is compared with this one, signs included.
            let mut signs = [x, y, if determinant(&local) < 0.0 { -z } else { z }];
            if let (Some(field), None) = (value.get("scale"), value.get("matrix")) {
                for (i, sign) in signs.iter_mut().enumerate() {
                    *sign = number(nth(field, i)?)? as f32;
                }
            }
            if signs.iter().any(|s| (s - 1.0).abs() > SCALE_TOLERANCE) {
                kept = signs;
                self.scale[node] = kept;
            }
        }
        for moved in &mut local[12..15] {
            *moved *= scale;
        }
        let mut rigid = local;
        for row in 0..3 {
            for column in 0..3 {
                rigid[row * 4 + column] /= kept[row];
            }
        }
        let unit = (0..3).all(|row| (row_length(&rigid, row) - 1.0).abs() <= SCALE_TOLERANCE);
        let square = [(0, 1), (0, 2), (1, 2)]
            .iter()
            .all(|&(a, b)| dot_rows(&rigid, a, b).abs() <= SCALE_TOLERANCE);
        if !unit || !square || determinant(&rigid) <= 0.0 {
            return fail(match (self.is_joint[node], self.named) {
                (true, true) => format!(
                    "GLB model: joint {name} has a rest scale; joints keep scale 1 within 0.0001, or a uniform one when no channel turns or moves them"
                ),
                (true, false) => format!(
                    "GLB model: joint {name} shears or has a zero scale; a joint rests at a rotation, a translation and a scale"
                ),
                _ => format!(
                    "GLB model: {name} above the skeleton mirrors or shears; only a rotation, a translation and a uniform scale can be folded into the bones below it"
                ),
            });
        }
        Ok((local, own))
    }
}

fn is_identity(node: &Value) -> Result<bool> {
    let m = node_matrix(node)?;
    Ok(m.iter().zip(IDENTITY).all(|(a, b)| (a - b).abs() <= 1e-5))
}

/// The union of the skins' joints, parents first. A node above a joint becomes a bone too when it has a transform or a
/// clip moves it. With named bones only the nodes named `bone<N>` are bones: what is above a root bone is folded into it.
pub(super) fn read_skeleton(doc: &Document, kind: GlbKind, budget: &mut Budget) -> Result<Bones> {
    let named = kind != GlbKind::Entity;
    let nodes = at(&doc.gltf, "nodes")?;
    let count = items(nodes).len();
    let parent = parents(nodes)?;
    let joints = joints(doc, nodes, named)?;
    let mut is_joint = vec![false; count];
    for &joint in &joints {
        is_joint[joint] = true;
    }
    let above = nodes_above(&joints, &is_joint, &parent)?;

    // The nodes some clip turns or moves.
    let mut moved = vec![false; count];
    for animation in kind.animations(&doc.gltf) {
        let mut keys = 0;
        for channel in items(at(animation, "channels")?) {
            let target = at(channel, "target")?;
            let path = text(at(target, "path")?);
            let Some(node) = target.get("node").map(index).transpose()? else {
                continue;
            };
            if node < count
                && matches!(path, "rotation" | "translation")
                && !(named
                    && is_joint[node]
                    && holds_scaled_rest(
                        doc,
                        nth(nodes, node)?,
                        animation,
                        channel,
                        &mut keys,
                        budget,
                    )?)
            {
                moved[node] = true;
            }
        }
    }

    let mut has_bone = is_joint.clone();
    for node in 0..count {
        if !named && above[node] && (moved[node] || !is_identity(nth(nodes, node)?)?) {
            has_bone[node] = true;
        }
    }
    let total = has_bone.iter().filter(|b| **b).count();
    if total > MAX_JOINTS {
        return fail(format!(
            "GLB model has {total} bones (its joints and the transformed nodes above them); the limit is {MAX_JOINTS}"
        ));
    }
    let bone_above = |node: usize| {
        let mut at = parent[node];
        while let Some(up) = at.filter(|up| !has_bone[*up]) {
            at = parent[up];
        }
        at
    };

    let mut bone_of = vec![None; count];
    let mut order = Vec::new();
    for &joint in &joints {
        // The nodes above the joint that have no bone yet come before it; a named bone has its number already.
        let mut chain = vec![joint];
        let mut up = bone_above(joint);
        while let Some(node) = up.filter(|n| !named && bone_of[*n].is_none()) {
            chain.push(node);
            up = bone_above(node);
        }
        for node in chain.into_iter().rev() {
            if bone_of[node].is_none() {
                bone_of[node] = Some(order.len());
                order.push(node);
            }
        }
    }

    let mut rest = RestLocals {
        nodes,
        is_joint: &is_joint,
        moved: &moved,
        named,
        scale: vec![[1.0; 3]; count],
    };
    let mut out = Bones {
        bone_of,
        above,
        rest_scale: Vec::new(),
        named,
        bones: Vec::new(),
        names: Vec::new(),
        scale: Vec::new(),
        fold: Vec::new(),
    };
    let mut below: Vec<f32> = Vec::new();
    for node in order {
        let up = bone_above(node);
        let parent_bone = up.and_then(|up| out.bone_of[up]);
        let name = node_name(nodes, node);
        if parent_bone.is_some_and(|p| p >= out.bones.len()) {
            return fail(format!(
                "GLB model: {name} is under {}; a bone's parent has a lower number",
                up.map_or_else(String::new, |up| node_name(nodes, up))
            ));
        }
        let mut scale = parent_bone.map_or(1.0, |p| below[p]);
        let mut fold = None;
        if named {
            // The nodes between this one and the bone above it, nearest first.
            let mut chain = Vec::new();
            let mut at = parent[node];
            while let Some(between) = at.filter(|_| at != up) {
                chain.push(between);
                at = parent[between];
            }
            if up.is_some() {
                for between in chain {
                    if !is_identity(nth(nodes, between)?)? {
                        return fail(format!(
                            "GLB model: {} between two bones has a transform; only the nodes above the root bones may have one",
                            node_name(nodes, between)
                        ));
                    }
                }
            } else if !chain.is_empty() {
                let mut whole = IDENTITY;
                for above in chain.into_iter().rev() {
                    let (local, own) = rest.local(above, scale)?;
                    whole = multiply(&local, &whole);
                    scale *= own;
                }
                fold = Some(whole);
            }
        }
        let (mut local, own) = rest.local(node, scale)?;
        if let Some(fold) = &fold {
            local = multiply(&local, fold);
        }
        let bind = match parent_bone {
            Some(p) => multiply(&local, &out.bones[p].bind),
            None => local,
        };
        if !local.iter().chain(&bind).all(|x| x.is_finite()) {
            return fail(format!(
                "GLB model: {name} has a rest pose that is not finite"
            ));
        }
        out.bones.push(Track {
            joint: out.bones.len(),
            parent: parent_bone,
            bind,
            local_bind: local,
            rotations: Vec::new(),
            translations: Vec::new(),
        });
        out.names.push(name);
        out.scale.push(scale);
        out.fold.push(fold);
        below.push(scale * own);
    }
    out.rest_scale = rest.scale;
    Ok(out)
}

/// A skin's joints as skeleton bones, and one inverse bind per bone of the skeleton.
pub(super) struct SkinBones {
    pub bones: Vec<usize>,
    pub palette: Skeleton,
}

/// One joint per bone, with `bind(bone)` as its inverse bind.
fn palette(bones: usize, bind: impl Fn(usize) -> Mat4) -> Skeleton {
    Skeleton {
        joints: (0..bones)
            .map(|bone| Joint {
                name: bone.to_string(),
                parent: None,
                inverse_bind: bind(bone),
            })
            .collect(),
    }
}

/// `ReadSkin`.
pub(super) fn read_skin(
    doc: &Document,
    bones: &Bones,
    skin: usize,
    budget: &mut Budget,
) -> Result<SkinBones> {
    let value = nth(at(&doc.gltf, "skins")?, skin)?;
    let joints = items(at(value, "joints")?);
    let matrices = match value.get("inverseBindMatrices") {
        Some(accessor) => Some(doc.floats(index(accessor)?, 16)?),
        None => None,
    };
    if let Some(m) = matrices.as_ref().filter(|m| m.len() != joints.len() * 16) {
        return fail(format!(
            "GLB model: skin {skin} has {} inverse bind matrices for {} joints",
            m.len() / 16,
            joints.len()
        ));
    }
    let count = bones.bones.len();
    budget.add(
        count * MATRIX_BYTES,
        &format!("the inverse binds of skin {skin}"),
    )?;
    let mut binds: Vec<Option<Mat4>> = vec![None; count];
    let mut out = Vec::new();
    for (joint, node) in joints.iter().enumerate() {
        let node = index(node)?;
        let Some(bone) = bones.bone_of.get(node) else {
            return fail(format!("GLB model: skin joint {node} is not a node"));
        };
        let Some(bone) = *bone else {
            let name = node_name(at(&doc.gltf, "nodes")?, node);
            return fail(format!(
                "GLB model: skin {skin} joint {name} is not named bone<N>"
            ));
        };
        let name = &bones.names[bone];
        if binds[bone].is_some() {
            return fail(format!("GLB model: skin {skin} lists joint {name} twice"));
        }
        let mut bind = IDENTITY;
        if let Some(m) = &matrices {
            bind.copy_from_slice(&m[joint * 16..joint * 16 + 16]);
            mirror_matrix(&mut bind);
        }
        // The scale of the nodes above the joint follows the inverse bind.
        let scale = bones.scale[bone];
        for row in 0..4 {
            for column in 0..3 {
                bind[row * 4 + column] *= scale;
            }
        }
        if !bind.iter().all(|x| x.is_finite()) {
            return fail(format!(
                "GLB model: skin {skin} gives joint {name} an inverse bind that is not finite"
            ));
        }
        binds[bone] = Some(bind);
        out.push(bone);
    }
    Ok(SkinBones {
        bones: out,
        palette: palette(count, |bone| binds[bone].unwrap_or(IDENTITY)),
    })
}

/// A static part's one bone.
pub(super) fn rigid() -> SkinBones {
    SkinBones {
        bones: vec![0],
        palette: palette(1, |_| IDENTITY),
    }
}
