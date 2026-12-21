//! A `.glb` written out as an Autodesk `.fbx`, version 7.4 as text, and its pictures as files beside it. The text
//! form is the one 3ds Max, Maya and MotionBuilder read and a person can check; Blender reads only the binary form, and
//! takes the `.glb` itself.
//!
//! Written: the node tree in glTF's own space (Y up, right-handed, a unit a metre, which the file says), each mesh
//! with its normals and UVs a corner (V turned over: an FBX picture's first row is its bottom) and a material a
//! primitive, a skin as a cluster a joint with the bind the `.glb` has, a bind pose, and every animation as curves
//! keyed where the `.glb` keys it. A bone's turn is written as three angles (X, then Y, then Z), each key the nearest
//! to the one before, so that a reader that blends angles does not spin the long way round.
//!
//! [`crate::model::fbx`] reads what is written here back to the same model; the tests hold it to that.

use std::collections::BTreeMap;
use std::fmt::Write;

use serde_json::Value;

use super::read::{Document, at, fail, index, list, read_glb, text};
use crate::error::Result;
use crate::model::anim::FRAMES_PER_SECOND;

/// One second in an FBX file's time.
const SECOND: i64 = 46_186_158_000;
/// How near a frame of the game a key must be to be written on it.
const ON_FRAME: f64 = 1e-3;
/// Past this, the middle angle stands on its end and the two others turn about one line: nothing of the matrix says
/// them apart any more. Short of it, three angles are the turn to more places than a float holds, however near.
const ON_END: f64 = 1.0 - 1e-12;

type Mat = [f64; 16];

/// What an `.fbx` of a `.glb` is.
pub struct AsFbx {
    /// The `.fbx` first, then its pictures (`<stem>_<n>.png` or `.jpg`), each with its bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// What the `.glb` holds that the `.fbx` does not, in words.
    pub lost: Vec<String>,
}

fn numbers<T: std::fmt::Display>(values: &[T]) -> String {
    let words: Vec<String> = values.iter().map(T::to_string).collect();
    format!("*{} {{\n\t\t\ta: {}\n\t\t}}", values.len(), words.join(","))
}

/// A name as an FBX string holds it: no quote and no line break.
pub(super) fn name_of(value: Option<&Value>, or: String) -> String {
    let given = value.map_or("", text);
    let clean: String = given
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != ':')
        .take(60)
        .collect();
    if clean.is_empty() { or } else { clean }
}

fn triple(value: Option<&Value>, or: [f64; 3]) -> Result<[f64; 3]> {
    let Some(given) = value.and_then(Value::as_array) else {
        return Ok(or);
    };
    let mut out = or;
    if given.len() != 3 {
        return fail("glTF: a node's translation or scale is not three numbers");
    }
    for (slot, v) in out.iter_mut().zip(given) {
        *slot = v
            .as_f64()
            .filter(|x| x.is_finite())
            .map_or_else(|| fail("glTF: non-finite node transform"), Ok)?;
    }
    Ok(out)
}

/// A turn of length one; no turn when it has no length.
fn unit(q: [f64; 4]) -> [f64; 4] {
    let length = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if length > 0.0 && length.is_finite() {
        q.map(|v| v / length)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// A quaternion as the matrix that turns a column.
fn turn_matrix(q: [f64; 4]) -> [[f64; 3]; 3] {
    let [x, y, z, w] = unit(q);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// The angles, in degrees, of a turn made about X, then Y, then Z (an FBX node's own order); of the turns that are
/// the same, the one whose angles are nearest `last`.
fn angles(q: [f64; 4], last: [f64; 3]) -> [f64; 3] {
    let m = turn_matrix(q);
    let found = if m[2][0].abs() < ON_END {
        [
            m[2][1].atan2(m[2][2]),
            (-m[2][0]).asin(),
            m[1][0].atan2(m[0][0]),
        ]
    } else {
        [
            (-m[1][2]).atan2(m[1][1]),
            (-m[2][0]).clamp(-1.0, 1.0).asin(),
            0.0,
        ]
    }
    .map(f64::to_degrees);
    // The same turn by its other three angles.
    let other = [found[0] + 180.0, 180.0 - found[1], found[2] + 180.0];
    let near = |angles: [f64; 3]| {
        let mut out = angles;
        for (a, was) in out.iter_mut().zip(last) {
            *a -= ((*a - was) / 360.0).round() * 360.0;
        }
        out
    };
    let far = |a: &[f64; 3]| a.iter().zip(last).map(|(a, b)| (a - b).abs()).sum::<f64>();
    let (one, two) = (near(found), near(other));
    if far(&two) + 1e-9 < far(&one) {
        two
    } else {
        one
    }
}

/// The inverse of a matrix that moves, turns and scales (its last row 0 0 0 1), sixteen numbers a column after another.
fn inverse(m: &Mat) -> Result<Mat> {
    let a = |r: usize, c: usize| m[c * 4 + r];
    let cofactor = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        a(r1, c1) * a(r2, c2) - a(r1, c2) * a(r2, c1)
    };
    let det = (0..3).map(|c| a(0, c) * cofactor(0, c)).sum::<f64>();
    if !det.is_finite() || det.abs() < 1e-30 {
        return fail("glTF: a bone's inverse bind cannot be turned back (it has no volume)");
    }
    let mut out = [0.0; 16];
    for r in 0..3 {
        for c in 0..3 {
            // The transpose of the cofactors, over the determinant.
            out[c * 4 + r] = cofactor(c, r) / det;
        }
    }
    for r in 0..3 {
        out[12 + r] = -(0..3).map(|c| out[c * 4 + r] * a(c, 3)).sum::<f64>();
    }
    out[15] = 1.0;
    Ok(out)
}

/// A node of the `.glb`.
struct Node {
    name: String,
    moved: [f64; 3],
    turned: [f64; 4],
    scaled: [f64; 3],
    parent: Option<usize>,
    mesh: Option<usize>,
    skin: Option<usize>,
    joint: bool,
}

fn nodes_of(gltf: &Value) -> Result<Vec<Node>> {
    let values = list(gltf, "nodes");
    let mut nodes = Vec::with_capacity(values.len());
    for (i, value) in values.iter().enumerate() {
        if value.get("matrix").is_some() {
            return fail("glTF: a node placed by a matrix is not written as an .fbx");
        }
        let mut turned = [0.0, 0.0, 0.0, 1.0];
        if let Some(given) = value.get("rotation").and_then(Value::as_array) {
            for (slot, v) in turned.iter_mut().zip(given) {
                *slot = v.as_f64().unwrap_or(f64::NAN);
            }
            if given.len() != 4 || turned.iter().any(|x| !x.is_finite()) {
                return fail("glTF: non-finite node transform");
            }
        }
        nodes.push(Node {
            name: name_of(value.get("name"), format!("node{i}")),
            moved: triple(value.get("translation"), [0.0; 3])?,
            turned,
            scaled: triple(value.get("scale"), [1.0; 3])?,
            parent: None,
            mesh: value.get("mesh").map(index).transpose()?,
            skin: value.get("skin").map(index).transpose()?,
            joint: false,
        });
    }
    for (i, value) in values.iter().enumerate() {
        for child in list(value, "children") {
            match nodes.get_mut(index(child)?) {
                Some(node) if node.parent.is_none() => node.parent = Some(i),
                _ => return fail("glTF: a child node is missing or has two parents"),
            }
        }
    }
    for skin in list(gltf, "skins") {
        for joint in list(skin, "joints") {
            match nodes.get_mut(index(joint)?) {
                Some(node) => node.joint = true,
                None => return fail("glTF: a skin joint is not a node"),
            }
        }
    }
    Ok(nodes)
}

// The numbers the objects of the file go by: a kind's thousand-millions, then its place.
const MODEL: usize = 1_000_000;
const ATTRIBUTE: usize = 2_000_000;
const GEOMETRY: usize = 3_000_000;
const MATERIAL: usize = 4_000_000;
const TEXTURE: usize = 5_000_000;
const VIDEO: usize = 6_000_000;
const SKIN: usize = 7_000_000;
const CLUSTER: usize = 8_000_000;
const POSE: usize = 9_000_000;
const MOTION: usize = 10_000_000;
const CURVE: usize = 11_000_000;

#[derive(Default)]
struct Out {
    objects: String,
    links: String,
    /// How many objects of each kind, for the file's own table of them.
    counts: BTreeMap<&'static str, usize>,
}

impl Out {
    fn count(&mut self, kind: &'static str) {
        *self.counts.entry(kind).or_default() += 1;
    }

    fn link(&mut self, child: usize, parent: usize) {
        let _ = writeln!(self.links, "\tC: \"OO\",{child},{parent}");
    }

    fn link_to(&mut self, child: usize, parent: usize, property: &str) {
        let _ = writeln!(self.links, "\tC: \"OP\",{child},{parent}, \"{property}\"");
    }
}

/// The vertices of all primitives of a mesh, one after another, in the file's own space; V turned over (the first
/// row of an `.fbx`'s or an `.obj`'s picture is its bottom).
#[derive(Default)]
pub(super) struct Joined {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    joints: Vec<u32>,
    weights: Vec<f32>,
    /// Three corners a triangle.
    pub corners: Vec<u32>,
    /// The primitive of each triangle.
    pub of: Vec<usize>,
    /// Per primitive: its material in the `.glb`.
    pub materials: Vec<Option<usize>>,
}

impl Joined {
    /// How many vertices no triangle names.
    pub fn idle(&self) -> usize {
        let mut used = vec![false; self.positions.len() / 3];
        for corner in &self.corners {
            used[*corner as usize] = true;
        }
        used.iter().filter(|u| !**u).count()
    }
}

/// What to say of `idle` vertices no triangle names, in a file of the kind `ending`.
pub(super) fn idle_said(idle: usize, ending: &str) -> Option<String> {
    (idle > 0).then(|| {
        format!(
            "{idle} {} no triangle uses: the .{ending} holds {}, but a program that reads a mesh by its faces, the \
             studio among them, leaves {} out",
            if idle == 1 { "vertex" } else { "vertices" },
            if idle == 1 { "it" } else { "them" },
            if idle == 1 { "it" } else { "them" },
        )
    })
}

pub(super) fn joined(doc: &Document, mesh: &Value, skinned: bool) -> Result<Joined> {
    let mut out = Joined::default();
    for (p, primitive) in list(mesh, "primitives").iter().enumerate() {
        if primitive.get("mode").map(index).transpose()?.unwrap_or(4) != 4 {
            return fail("glTF: only triangle lists are written as an .fbx");
        }
        let attributes = at(primitive, "attributes")?;
        let first = (out.positions.len() / 3) as u32;
        let positions = doc.floats(index(at(attributes, "POSITION")?)?, 3)?;
        let count = positions.len() / 3;
        let normals = match attributes.get("NORMAL") {
            Some(a) => doc.floats(index(a)?, 3)?,
            None => [0.0, 1.0, 0.0].repeat(count),
        };
        let uvs = match attributes.get("TEXCOORD_0") {
            Some(a) => doc.floats(index(a)?, 2)?,
            None => vec![0.0; count * 2],
        };
        if normals.len() != count * 3 || uvs.len() != count * 2 {
            return fail("glTF: a primitive's normals or UVs are not one a vertex");
        }
        if skinned {
            let joints = doc.integers(index(at(attributes, "JOINTS_0")?)?, 4)?;
            let weights = doc.floats(index(at(attributes, "WEIGHTS_0")?)?, 4)?;
            if joints.len() != count * 4 || weights.len() != count * 4 {
                return fail("glTF: a primitive's joints or weights are not four a vertex");
            }
            out.joints.extend(joints);
            out.weights.extend(weights);
        }
        let corners = match primitive.get("indices") {
            Some(a) => doc.integers(index(a)?, 1)?,
            None => (0..count as u32).collect(),
        };
        if corners.len() % 3 != 0 || corners.iter().any(|c| *c as usize >= count) {
            return fail("glTF: a primitive's triangles name a vertex it does not have");
        }
        out.of.extend(std::iter::repeat_n(p, corners.len() / 3));
        out.corners.extend(corners.iter().map(|c| c + first));
        out.positions.extend(positions);
        out.normals.extend(normals);
        // An FBX picture's first row is its bottom.
        out.uvs.extend(
            uvs.as_chunks::<2>()
                .0
                .iter()
                .flat_map(|t| [t[0], 1.0 - t[1]]),
        );
        out.materials
            .push(primitive.get("material").map(index).transpose()?);
    }
    let numbers = [&out.positions, &out.normals, &out.uvs, &out.weights];
    if numbers
        .iter()
        .any(|list| list.iter().any(|v| !v.is_finite()))
    {
        return fail("glTF: a mesh holds what is not a number");
    }
    Ok(out)
}

/// The geometry of node `n`: its mesh's triangles, a normal and a UV a corner, a material slot a triangle.
fn geometry(out: &mut Out, n: usize, name: &str, mesh: &Joined, slots: &[usize]) {
    let polygons: Vec<i64> = mesh
        .corners
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|t| [i64::from(t[0]), i64::from(t[1]), -i64::from(t[2]) - 1])
        .collect();
    let normals: Vec<f32> = mesh
        .corners
        .iter()
        .flat_map(|c| {
            let at = *c as usize * 3;
            [mesh.normals[at], mesh.normals[at + 1], mesh.normals[at + 2]]
        })
        .collect();
    let slot_of: Vec<usize> = mesh.of.iter().map(|p| slots[*p]).collect();
    let _ = write!(
        out.objects,
        r#"	Geometry: {id}, "Geometry::{name}", "Mesh" {{
		Vertices: {}
		PolygonVertexIndex: {}
		GeometryVersion: 124
		LayerElementNormal: 0 {{
			Version: 101
			Name: ""
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "Direct"
			Normals: {}
		}}
		LayerElementUV: 0 {{
			Version: 101
			Name: "UVMap"
			MappingInformationType: "ByPolygonVertex"
			ReferenceInformationType: "IndexToDirect"
			UV: {}
			UVIndex: {}
		}}
		LayerElementMaterial: 0 {{
			Version: 101
			Name: ""
			MappingInformationType: "ByPolygon"
			ReferenceInformationType: "IndexToDirect"
			Materials: {}
		}}
		Layer: 0 {{
			Version: 100
			LayerElement:  {{
				Type: "LayerElementNormal"
				TypedIndex: 0
			}}
			LayerElement:  {{
				Type: "LayerElementUV"
				TypedIndex: 0
			}}
			LayerElement:  {{
				Type: "LayerElementMaterial"
				TypedIndex: 0
			}}
		}}
	}}
"#,
        numbers(&mesh.positions),
        numbers(&polygons),
        numbers(&normals),
        numbers(&mesh.uvs),
        numbers(&mesh.corners),
        numbers(&slot_of),
        id = GEOMETRY + n,
    );
    out.count("Geometry");
    out.link(GEOMETRY + n, MODEL + n);
}

/// The skin of node `n`: a cluster a joint, with the vertices it moves and the bind the `.glb` has. The pose the
/// skin was bound in, for [`bind_pose`].
fn skin(
    out: &mut Out,
    doc: &Document,
    n: usize,
    which: usize,
    mesh: &Joined,
) -> Result<Vec<(usize, Mat)>> {
    let skin = super::read::nth(at(&doc.gltf, "skins")?, which)?;
    let joints: Vec<usize> = list(skin, "joints")
        .iter()
        .map(index)
        .collect::<Result<_>>()?;
    let binds = match skin.get("inverseBindMatrices") {
        Some(a) => doc.floats(index(a)?, 16)?,
        None => [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]
        .repeat(joints.len()),
    };
    if binds.len() != joints.len() * 16 {
        return fail("glTF: a skin does not have one inverse bind a joint");
    }
    let _ = writeln!(
        out.objects,
        "\tDeformer: {}, \"Deformer::skin{n}\", \"Skin\" {{\n\t\tVersion: 101\n\t\tLink_DeformAcuracy: 50\n\t}}",
        SKIN + n
    );
    out.count("Deformer");
    out.link(SKIN + n, GEOMETRY + n);
    let mut pose = Vec::with_capacity(joints.len());
    for (slot, joint) in joints.iter().enumerate() {
        let (mut vertices, mut weights) = (Vec::new(), Vec::new());
        for (v, (four, held)) in (mesh.joints.as_chunks::<4>().0.iter())
            .zip(mesh.weights.as_chunks::<4>().0)
            .enumerate()
        {
            let weight: f32 = (four.iter().zip(held))
                .filter(|(j, w)| **j as usize == slot && **w > 0.0)
                .map(|(_, w)| *w)
                .sum();
            if weight > 0.0 {
                vertices.push(v);
                weights.push(weight);
            }
        }
        let mut bind = [0.0; 16];
        for (to, from) in bind.iter_mut().zip(&binds[slot * 16..slot * 16 + 16]) {
            *to = f64::from(*from);
        }
        let world = inverse(&bind)?;
        let id = CLUSTER + out.counts.get("Deformer").copied().unwrap_or_default();
        let _ = writeln!(
            out.objects,
            "\tDeformer: {id}, \"SubDeformer::\", \"Cluster\" {{\n\t\tVersion: 100\n\t\tUserData: \"\", \"\""
        );
        if !vertices.is_empty() {
            let _ = writeln!(
                out.objects,
                "\t\tIndexes: {}\n\t\tWeights: {}",
                numbers(&vertices),
                numbers(&weights)
            );
        }
        let _ = writeln!(
            out.objects,
            "\t\tTransform: {}\n\t\tTransformLink: {}\n\t}}",
            numbers(&bind),
            numbers(&world)
        );
        out.count("Deformer");
        out.link(id, SKIN + n);
        out.link(MODEL + joint, id);
        pose.push((*joint, world));
    }
    Ok(pose)
}

/// The pose the skins were bound in: each bone once, and each skinned mesh where it stands (the origin).
fn bind_pose(out: &mut Out, bones: &BTreeMap<usize, Mat>) {
    if bones.is_empty() {
        return;
    }
    let _ = writeln!(
        out.objects,
        "\tPose: {POSE}, \"Pose::BindPose\", \"BindPose\" {{\n\t\tType: \"BindPose\"\n\t\tVersion: 100\n\t\tNbPoseNodes: {}",
        bones.len()
    );
    for (node, world) in bones {
        let _ = writeln!(
            out.objects,
            "\t\tPoseNode:  {{\n\t\t\tNode: {}\n\t\t\tMatrix: {}\n\t\t}}",
            MODEL + node,
            numbers(world)
                .replace("\n\t\t\t", "\n\t\t\t\t")
                .replace("\n\t\t}", "\n\t\t\t}")
        );
    }
    let _ = writeln!(out.objects, "\t}}");
    out.count("Pose");
}

/// A key's time: on its frame of the game when it is one, else to the nearest of the file's own ticks.
fn ticks(seconds: f32) -> i64 {
    let frame = f64::from(seconds) * f64::from(FRAMES_PER_SECOND);
    if (frame - frame.round()).abs() < ON_FRAME {
        return frame.round() as i64 * (SECOND / FRAMES_PER_SECOND as i64);
    }
    (f64::from(seconds) * SECOND as f64).round() as i64
}

/// Three curves of one property of a node: `values` is three numbers a key; `stepped` keys hold until the next.
fn curves(
    out: &mut Out,
    layer: usize,
    node: usize,
    kind: (&str, &str),
    (times, stepped): (&[i64], bool),
    values: &[f64],
) {
    let made = out.counts.get("AnimationCurveNode").copied();
    let id = CURVE + made.unwrap_or_default() * 4;
    let first = values.get(..3).unwrap_or(&[0.0; 3]);
    let _ = writeln!(
        out.objects,
        "\tAnimationCurveNode: {id}, \"AnimCurveNode::{}\", \"\" {{\n\t\tProperties70:  {{\n\t\t\tP: \"d|X\", \"Number\", \"\", \"A\",{}\n\t\t\tP: \"d|Y\", \"Number\", \"\", \"A\",{}\n\t\t\tP: \"d|Z\", \"Number\", \"\", \"A\",{}\n\t\t}}\n\t}}",
        kind.0, first[0], first[1], first[2]
    );
    out.count("AnimationCurveNode");
    out.link(id, layer);
    out.link_to(id, MODEL + node, kind.1);
    // A key's flag: 2 holds its value, 4 goes straight to the next.
    let flag = if stepped { 2 } else { 4 };
    for (axis, name) in ["d|X", "d|Y", "d|Z"].iter().enumerate() {
        let of: Vec<f64> = values.iter().skip(axis).step_by(3).copied().collect();
        let _ = writeln!(
            out.objects,
            "\tAnimationCurve: {}, \"AnimCurve::\", \"\" {{\n\t\tDefault: {}\n\t\tKeyVer: 4008\n\t\tKeyTime: {}\n\t\tKeyValueFloat: {}\n\t\tKeyAttrFlags: {}\n\t\tKeyAttrDataFloat: {}\n\t\tKeyAttrRefCount: {}\n\t}}",
            id + axis + 1,
            of.first().copied().unwrap_or_default(),
            numbers(times),
            numbers(&of),
            numbers(&[flag]),
            numbers(&[0, 0, 0, 0]),
            numbers(&[times.len()]),
        );
        out.count("AnimationCurve");
        out.link_to(id + axis + 1, id, name);
    }
}

/// A turn's keys with one more on every frame of the game between them, each the short way round from key to key (a
/// `.glb` blends turns so; an `.fbx` blends their angles, which is another path between keys far apart).
fn on_every_frame(times: &[f32], turns: &[[f64; 4]]) -> (Vec<i64>, Vec<[f64; 4]>) {
    let frame = SECOND / FRAMES_PER_SECOND as i64;
    let (mut at, mut out): (Vec<i64>, Vec<[f64; 4]>) = (Vec::new(), Vec::new());
    for (time, turn) in times.iter().zip(turns) {
        let now = ticks(*time);
        if let (Some(from), Some(last)) = (at.last().copied(), out.last().copied()) {
            let dot: f64 = last.iter().zip(turn).map(|(a, b)| a * b).sum();
            // The same turn by the sign nearer the last.
            let to = turn.map(|x| if dot < 0.0 { -x } else { x });
            let angle = dot.abs().min(1.0).acos();
            let mut between = (from / frame + 1) * frame;
            while between < now {
                let t = (between - from) as f64 / (now - from) as f64;
                let (a, b) = match angle.sin() {
                    s if s > 1e-6 => (((1.0 - t) * angle).sin() / s, (t * angle).sin() / s),
                    _ => (1.0 - t, t),
                };
                at.push(between);
                out.push(std::array::from_fn(|i| last[i] * a + to[i] * b));
                between += frame;
            }
        }
        at.push(now);
        out.push(*turn);
    }
    (at, out)
}

/// One channel of an animation as curves of its node.
fn channel(
    out: &mut Out,
    doc: &Document,
    layer: usize,
    animation: &Value,
    channel: &Value,
    nodes: &[Node],
) -> Result<i64> {
    let target = at(channel, "target")?;
    let node = index(at(target, "node")?)?;
    let Some(of) = nodes.get(node) else {
        return fail("glTF: an animation moves a node the file does not have");
    };
    let Some(sampler) = list(animation, "samplers").get(index(at(channel, "sampler")?)?) else {
        return fail("glTF: an animation channel names a sampler the file does not have");
    };
    let stepped = match sampler.get("interpolation").map_or("LINEAR", text) {
        "LINEAR" => false,
        "STEP" => true,
        other => {
            return fail(format!(
                "glTF: an animation of {other} keys is not written as an .fbx"
            ));
        }
    };
    let seconds = doc.floats(index(at(sampler, "input")?)?, 1)?;
    if seconds.iter().any(|t| !t.is_finite() || *t < 0.0) || !seconds.is_sorted_by(|a, b| a < b) {
        return fail("glTF: an animation's key times do not go forward");
    }
    let output = index(at(sampler, "output")?)?;
    let wide = |values: Vec<f32>| values.iter().map(|v| f64::from(*v)).collect::<Vec<f64>>();
    let mut times: Vec<i64> = seconds.iter().map(|t| ticks(*t)).collect();
    let (kind, values) = match text(at(target, "path")?) {
        "translation" => (("T", "Lcl Translation"), wide(doc.floats(output, 3)?)),
        "scale" => (("S", "Lcl Scaling"), wide(doc.floats(output, 3)?)),
        "rotation" => {
            let turns: Vec<[f64; 4]> = (doc.floats(output, 4)?.as_chunks::<4>().0.iter())
                .map(|q| unit(q.map(f64::from)))
                .collect();
            if turns.len() != seconds.len() {
                return fail("glTF: an animation does not have one value a key");
            }
            let turns = match stepped {
                true => turns,
                false => {
                    let dense = on_every_frame(&seconds, &turns);
                    times = dense.0;
                    dense.1
                }
            };
            let mut last = angles(of.turned, [0.0; 3]);
            let mut values = Vec::with_capacity(turns.len() * 3);
            for turn in turns {
                last = angles(turn, last);
                values.extend(last);
            }
            (("R", "Lcl Rotation"), values)
        }
        other => {
            return fail(format!(
                "glTF: an animation of \"{other}\" is not written as an .fbx"
            ));
        }
    };
    if values.len() != times.len() * 3 || values.iter().any(|v| !v.is_finite()) {
        return fail("glTF: an animation does not have one number a key");
    }
    curves(out, layer, node, kind, (&times, stepped), &values);
    Ok(times.last().copied().unwrap_or_default())
}

/// Every animation of the `.glb` as a stack of one layer.
fn animations(out: &mut Out, doc: &Document, nodes: &[Node]) -> Result<()> {
    for (a, animation) in list(&doc.gltf, "animations").iter().enumerate() {
        let (stack, layer) = (MOTION + a * 2, MOTION + a * 2 + 1);
        let name = name_of(animation.get("name"), format!("clip{a}"));
        let mut end = 0;
        for one in list(animation, "channels") {
            end = end.max(channel(out, doc, layer, animation, one, nodes)?);
        }
        let _ = writeln!(
            out.objects,
            "\tAnimationStack: {stack}, \"AnimStack::{name}\", \"\" {{\n\t\tProperties70:  {{\n\t\t\tP: \"LocalStart\", \"KTime\", \"Time\", \"\",0\n\t\t\tP: \"ReferenceStart\", \"KTime\", \"Time\", \"\",0\n\t\t\tP: \"LocalStop\", \"KTime\", \"Time\", \"\",{end}\n\t\t\tP: \"ReferenceStop\", \"KTime\", \"Time\", \"\",{end}\n\t\t}}\n\t}}\n\tAnimationLayer: {layer}, \"AnimLayer::{name}\", \"\" {{\n\t}}"
        );
        out.count("AnimationStack");
        out.count("AnimationLayer");
        out.link(layer, stack);
    }
    Ok(())
}

/// The materials of the `.glb`, each picture a file beside the `.fbx`; the files.
fn materials(out: &mut Out, doc: &Document, stem: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    let images = list(&doc.gltf, "images").len();
    let mut names = Vec::with_capacity(images);
    for i in 0..images {
        let data = doc.image(i)?;
        let ending = if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
            "jpg"
        } else {
            "png"
        };
        let name = format!("{stem}_{i}.{ending}");
        let _ = writeln!(
            out.objects,
            "\tVideo: {video}, \"Video::picture{i}\", \"Clip\" {{\n\t\tType: \"Clip\"\n\t\tProperties70:  {{\n\t\t\tP: \"Path\", \"KString\", \"XRefUrl\", \"\", \"{name}\"\n\t\t}}\n\t\tUseMipMap: 0\n\t\tFilename: \"{name}\"\n\t\tRelativeFilename: \"{name}\"\n\t}}\n\tTexture: {texture}, \"Texture::picture{i}\", \"\" {{\n\t\tType: \"TextureVideoClip\"\n\t\tVersion: 202\n\t\tTextureName: \"Texture::picture{i}\"\n\t\tMedia: \"Video::picture{i}\"\n\t\tFileName: \"{name}\"\n\t\tRelativeFilename: \"{name}\"\n\t}}",
            video = VIDEO + i,
            texture = TEXTURE + i,
        );
        out.count("Video");
        out.count("Texture");
        out.link(VIDEO + i, TEXTURE + i);
        files.push((name.clone(), data.to_vec()));
        names.push(name);
    }
    for (m, material) in list(&doc.gltf, "materials").iter().enumerate() {
        let pbr = material.get("pbrMetallicRoughness");
        let mut colour = [1.0; 3];
        if let Some(given) = pbr
            .and_then(|p| p.get("baseColorFactor"))
            .and_then(Value::as_array)
        {
            for (slot, v) in colour.iter_mut().zip(given) {
                *slot = v.as_f64().unwrap_or(1.0);
            }
        }
        let _ = writeln!(
            out.objects,
            "\tMaterial: {}, \"Material::{}\", \"\" {{\n\t\tVersion: 102\n\t\tShadingModel: \"lambert\"\n\t\tMultiLayer: 0\n\t\tProperties70:  {{\n\t\t\tP: \"DiffuseColor\", \"Color\", \"\", \"A\",{},{},{}\n\t\t}}\n\t}}",
            MATERIAL + m,
            name_of(material.get("name"), format!("material{m}")),
            colour[0],
            colour[1],
            colour[2]
        );
        out.count("Material");
        let picture = pbr
            .and_then(|p| p.get("baseColorTexture"))
            .map(|t| index(at(t, "index")?))
            .transpose()?
            .map(|t| {
                index(at(
                    super::read::nth(at(&doc.gltf, "textures")?, t)?,
                    "source",
                )?)
            })
            .transpose()?;
        if let Some(picture) = picture.filter(|p| *p < images) {
            out.link_to(TEXTURE + picture, MATERIAL + m, "DiffuseColor");
            // Cut out where the picture is clear: the same picture is the material's transparency.
            if material.get("alphaMode").map(text) == Some("MASK") {
                out.link_to(TEXTURE + picture, MATERIAL + m, "TransparentColor");
            }
        }
    }
    Ok(files)
}

fn header(counts: &BTreeMap<&'static str, usize>) -> String {
    let mut out = String::from(
        r#"; FBX 7.4.0 project file
; Written by Data Studio
FBXHeaderExtension:  {
	FBXHeaderVersion: 1003
	FBXVersion: 7400
	Creator: "Data Studio"
}
GlobalSettings:  {
	Version: 1000
	Properties70:  {
		P: "UpAxis", "int", "Integer", "",1
		P: "UpAxisSign", "int", "Integer", "",1
		P: "FrontAxis", "int", "Integer", "",2
		P: "FrontAxisSign", "int", "Integer", "",1
		P: "CoordAxis", "int", "Integer", "",0
		P: "CoordAxisSign", "int", "Integer", "",1
		P: "OriginalUpAxis", "int", "Integer", "",1
		P: "OriginalUpAxisSign", "int", "Integer", "",1
		P: "UnitScaleFactor", "double", "Number", "",100
		P: "OriginalUnitScaleFactor", "double", "Number", "",100
		P: "TimeMode", "enum", "", "",6
	}
}
Documents:  {
	Count: 1
	Document: 999, "", "Scene" {
		RootNode: 0
	}
}
References:  {
}
Definitions:  {
	Version: 100
"#,
    );
    let total: usize = counts.values().sum::<usize>() + 1;
    let _ = writeln!(
        out,
        "\tCount: {total}\n\tObjectType: \"GlobalSettings\" {{\n\t\tCount: 1\n\t}}"
    );
    for (kind, count) in counts {
        let _ = writeln!(out, "\tObjectType: \"{kind}\" {{\n\t\tCount: {count}\n\t}}");
    }
    out.push_str("}\n");
    out
}

/// The `.glb` `bytes` as an `.fbx` named `stem` and its pictures beside it.
pub fn write(bytes: &[u8], stem: &str) -> Result<AsFbx> {
    let doc = read_glb(bytes)?;
    let nodes = nodes_of(&doc.gltf)?;
    let mut out = Out::default();
    let mut files = materials(&mut out, &doc, stem)?;
    let known = list(&doc.gltf, "materials").len();
    let mut bones: BTreeMap<usize, Mat> = BTreeMap::new();
    let mut plain = false;
    let mut idle = 0usize;
    for (n, node) in nodes.iter().enumerate() {
        let kind = match (node.mesh, node.joint) {
            (Some(_), _) => "Mesh",
            (None, true) => "LimbNode",
            (None, false) => "Null",
        };
        // A skinned mesh stands at the origin: its bones place its vertices, as a .glb's reader has it.
        let skinned = node.mesh.is_some() && node.skin.is_some();
        let (moved, turned, scaled) = match skinned {
            true => ([0.0; 3], [0.0; 3], [1.0; 3]),
            false => (node.moved, angles(node.turned, [0.0; 3]), node.scaled),
        };
        let _ = writeln!(
            out.objects,
            "\tModel: {}, \"Model::{}\", \"{kind}\" {{\n\t\tVersion: 232\n\t\tProperties70:  {{\n\t\t\tP: \"Lcl Translation\", \"Lcl Translation\", \"\", \"A\",{},{},{}\n\t\t\tP: \"Lcl Rotation\", \"Lcl Rotation\", \"\", \"A\",{},{},{}\n\t\t\tP: \"Lcl Scaling\", \"Lcl Scaling\", \"\", \"A\",{},{},{}\n\t\t}}\n\t\tShading: T\n\t\tCulling: \"CullingOff\"\n\t}}",
            MODEL + n,
            node.name,
            moved[0],
            moved[1],
            moved[2],
            turned[0],
            turned[1],
            turned[2],
            scaled[0],
            scaled[1],
            scaled[2]
        );
        out.count("Model");
        out.link(
            MODEL + n,
            if skinned {
                0
            } else {
                node.parent.map_or(0, |p| MODEL + p)
            },
        );
        if kind == "LimbNode" {
            let _ = writeln!(
                out.objects,
                "\tNodeAttribute: {}, \"NodeAttribute::{}\", \"LimbNode\" {{\n\t\tTypeFlags: \"Skeleton\"\n\t}}",
                ATTRIBUTE + n,
                node.name
            );
            out.count("NodeAttribute");
            out.link(ATTRIBUTE + n, MODEL + n);
        }
        let Some(mesh) = node.mesh else {
            continue;
        };
        let mesh = joined(
            &doc,
            super::read::nth(at(&doc.gltf, "meshes")?, mesh)?,
            skinned,
        )?;
        idle += mesh.idle();
        // The node's materials, each once, in the order its primitives name them; a primitive with none is plain white.
        let mut order: Vec<Option<usize>> = Vec::new();
        let mut slots = Vec::with_capacity(mesh.materials.len());
        for material in &mesh.materials {
            let material = material.filter(|m| *m < known);
            let slot = order
                .iter()
                .position(|m| *m == material)
                .unwrap_or_else(|| {
                    order.push(material);
                    order.len() - 1
                });
            slots.push(slot);
        }
        for material in order {
            plain |= material.is_none();
            out.link(MATERIAL + material.unwrap_or(known), MODEL + n);
        }
        geometry(&mut out, n, &node.name, &mesh, &slots);
        if let (true, Some(which)) = (skinned, node.skin) {
            for (joint, world) in skin(&mut out, &doc, n, which, &mesh)? {
                bones.entry(joint).or_insert(world);
            }
            let mut origin = [0.0; 16];
            (origin[0], origin[5], origin[10], origin[15]) = (1.0, 1.0, 1.0, 1.0);
            bones.insert(n, origin);
        }
    }
    if plain {
        let _ = writeln!(
            out.objects,
            "\tMaterial: {}, \"Material::white\", \"\" {{\n\t\tVersion: 102\n\t\tShadingModel: \"lambert\"\n\t\tMultiLayer: 0\n\t}}",
            MATERIAL + known
        );
        out.count("Material");
    }
    bind_pose(&mut out, &bones);
    animations(&mut out, &doc, &nodes)?;

    let mut lost = Vec::new();
    lost.extend(idle_said(idle, "fbx"));
    let extras = |of: &str, key: &str| {
        list(&doc.gltf, of)
            .iter()
            .any(|v| v.get("extras").and_then(|e| e.get(key)).is_some())
    };
    if extras("animations", super::clip::START) {
        lost.push(
            "The start pose each clip keeps for the client's own file: an .fbx has no place for it, so a clip made from \
             this .fbx starts from the bones' rest"
                .to_owned(),
        );
    }
    if extras("meshes", "STUDIO_game_winding") {
        lost.push(
            "The mark that a mesh's triangles are kept in the game's own order: from this .fbx they are turned to \
             agree with their normals"
                .to_owned(),
        );
    }
    let clear = |m: &Value| {
        let colour = m
            .get("pbrMetallicRoughness")
            .and_then(|p| p.get("baseColorFactor"));
        colour
            .and_then(|c| c.get(3))
            .and_then(Value::as_f64)
            .is_some_and(|a| a < 1.0)
    };
    if list(&doc.gltf, "materials").iter().any(clear) {
        lost.push(
            "How see-through a material's own colour is: the .fbx keeps the colour, and the cut-out of a picture"
                .to_owned(),
        );
    }
    let text = format!(
        "{}Objects:  {{\n{}}}\nConnections:  {{\n{}}}\n",
        header(&out.counts),
        out.objects,
        out.links
    );
    files.insert(0, (format!("{stem}.fbx"), text.into_bytes()));
    Ok(AsFbx { files, lost })
}

#[cfg(test)]
#[path = "to_fbx_tests.rs"]
pub(super) mod tests;
