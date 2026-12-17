//! A .glb written from what the client's readers give: Z mirrored, the picture as a PNG, and read again by [`decode`]
//! before it is given, so a file is never made that shows something else.

use serde_json::{Value, json};

use super::clip::{MAX_CLIP_KEYS, START};
use super::mesh::{against_normals, strongest};
use super::read::fail;
use super::skeleton::{determinant, quaternion, row_length};
use super::{GlbKind, GlbPart, MAX_DECODED_BYTES, MAX_JOINTS, decode};
use crate::error::Result;
use crate::legacy::ani::original_inverse;
use crate::model::anim::{
    Animation, FRAMES_PER_SECOND, Pose, Track, local_bone_matrix, sample_frame,
};
use crate::model::assemble::bones_used;
use crate::model::math::{Mat4, mirror_matrix, multiply, rotation_quaternion};
use crate::model::texture_ref::EmbeddedImage;
use crate::model::{PreviewMesh, Skeleton, Skin, skin_mesh};
use crate::texture::codec::encode_png;

// Component types and buffer targets, by their glTF numbers.
const FLOAT: u32 = 5126;
const U16: u32 = 5123;
const U8: u32 = 5121;
const VERTICES: u32 = 34962;
const INDICES: u32 = 34963;

/// How far a bone or a vertex may come back from where the game has it, as the client's export holds itself to.
const NEAR: f32 = 1e-3;
/// Farther out than any bone of the game: a pet of Episode 6 and 8 has one past 1,000,000, which comes back exactly.
const FAR: f32 = 1e9;

/// How far below 0 a weight is still 0.
const ROUNDING: f32 = 1e-4;

/// A mesh in the client's space, its picture, and a table's alpha byte: 0 cuts out, any other is opaque.
#[derive(Clone, Copy)]
pub struct Drawn<'a> {
    pub mesh: &'a PreviewMesh,
    pub image: &'a EmbeddedImage,
    pub alpha: u8,
}

/// What a node holds of a bone's matrix, in the file's space.
#[derive(Clone, Copy)]
struct Local {
    moved: [f32; 3],
    turned: [f32; 4],
    scaled: [f32; 3],
}

impl Local {
    /// The bone `track` of `clip` at `frame`; `None` where it is flat or not
    /// a number. A bone with rotation keys plays at scale 1.
    fn of(clip: &Animation, track: &Track, frame: u32) -> Option<Self> {
        let mut m = local_bone_matrix(track, clip.last_frame, clip.key_offset, frame as f32);
        mirror_matrix(&mut m);
        let mut scaled = [0, 1, 2].map(|row| row_length(&m, row));
        if determinant(&m) < 0.0 {
            scaled[2] = -scaled[2];
        }
        for row in 0..3 {
            for column in 0..3 {
                m[row * 4 + column] /= scaled[row];
            }
        }
        let turned = quaternion(&m);
        let length = turned.iter().map(|x| x * x).sum::<f32>().sqrt();
        let out = Self {
            moved: [m[12], m[13], m[14]],
            turned: turned.map(|x| x / length),
            scaled: match track.rotations.is_empty() {
                true => scaled,
                false => [1.0; 3],
            },
        };
        let numbers = out.moved.iter().chain(&out.turned).chain(&out.scaled);
        numbers.copied().all(f32::is_finite).then_some(out)
    }

    fn matrix(&self) -> Mat4 {
        let mut m = rotation_quaternion(self.turned);
        for row in 0..3 {
            for column in 0..3 {
                m[row * 4 + column] *= self.scaled[row];
            }
        }
        m[12..15].copy_from_slice(&self.moved);
        m
    }
}

/// A bone of the file: node `its number + 1`, below the root.
struct Bone {
    parent: Option<usize>,
    rest: Local,
}

fn no_joint<T>(clip: &str, bone: usize, frame: u32) -> Result<T> {
    fail(format!(
        "{clip}: bone {bone} at frame {frame} is flat or not a number, which no .glb joint holds"
    ))
}

/// The skeleton's bones at its frame 0, then those only a later clip has, at that clip's.
fn bones_of(skeleton: &Animation, clips: &[(&str, &Animation)]) -> Result<Vec<Bone>> {
    let mut bones: Vec<Bone> = Vec::new();
    for (name, clip) in [("skeleton", skeleton)].iter().chain(clips) {
        for (b, track) in clip.tracks.iter().enumerate() {
            match bones.get(b) {
                Some(bone) if bone.parent != track.parent => {
                    return fail(format!(
                        "{name}: bone {b} hangs from another bone than in the skeleton"
                    ));
                }
                Some(_) => {}
                None => match Local::of(clip, track, 0) {
                    Some(rest) => bones.push(Bone {
                        parent: track.parent,
                        rest,
                    }),
                    None => return no_joint(name, b, 0),
                },
            }
        }
    }
    if bones.len() > MAX_JOINTS {
        return fail(format!(
            "The clips have {} bones; a .glb the game reads holds at most {MAX_JOINTS}",
            bones.len()
        ));
    }
    Ok(bones)
}

/// The file's lists, and its binary chunk.
#[derive(Default)]
struct File<'a> {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    nodes: Vec<Value>,
    skins: Vec<Value>,
    animations: Vec<Value>,
    meshes: Vec<Value>,
    materials: Vec<Value>,
    images: Vec<Value>,
    /// The pictures written, each once.
    pictures: Vec<&'a EmbeddedImage>,
}

fn bytes_of(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// `values` with every third one negated: points and directions mirrored on Z.
fn mirrored(values: &[f32]) -> Vec<f32> {
    let turned = |(i, v): (usize, &f32)| if i % 3 == 2 { -v } else { *v };
    values.iter().enumerate().map(turned).collect()
}

/// Refuses a number of `values` no .glb holds, naming its vertex: some `.3DO` normals are not finite.
fn finite(values: &[f32], width: usize, name: &str, what: &str) -> Result<()> {
    match values.iter().position(|v| !v.is_finite()) {
        Some(at) => fail(format!(
            "{name}: vertex {}'s {what} is not a number, which a .glb cannot hold",
            at / width
        )),
        None => Ok(()),
    }
}

/// The normals at length 1, as glTF asks of them. One without a direction points up: the game gives it no light of its
/// own, and a .glb cannot hold it.
fn unit(normals: &[f32]) -> Vec<f32> {
    let one = |n: &[f32; 3]| {
        let length = n.iter().map(|x| x * x).sum::<f32>().sqrt();
        match n.map(|x| x / length) {
            unit if unit.iter().all(|x| x.is_finite()) && length > 0.0 => unit,
            _ => [0.0, 1.0, 0.0],
        }
    };
    normals.as_chunks::<3>().0.iter().flat_map(one).collect()
}

/// The bones and weights the client uses of a vertex each ([`strongest`]), the fourth none. Refused: a weight below 0, and
/// a vertex without one above it.
fn influences(name: &str, skin: &Skin) -> Result<Skin> {
    finite(&skin.weights, 4, name, "weight")?;
    let mut out = Skin {
        joints: Vec::with_capacity(skin.joints.len()),
        weights: Vec::with_capacity(skin.weights.len()),
    };
    let vertices = (skin.joints.as_chunks::<4>().0.iter()).zip(skin.weights.as_chunks::<4>().0);
    for (v, (joints, weights)) in vertices.enumerate() {
        // 36 meshes of Episode 6 hold a weight a hair below 0: it is written as 0.
        if let Some(low) = weights.iter().find(|w| **w < -ROUNDING) {
            return fail(format!(
                "{name}: vertex {v} has a weight below 0, {low}, which a .glb cannot hold"
            ));
        }
        let Some(kept) = strongest(weights) else {
            return fail(format!("{name}: vertex {v} has no skin weight"));
        };
        // glTF asks for joint 0 where the weight is 0.
        let joint = |(from, weight): (usize, f32)| if weight == 0.0 { 0 } else { joints[from] };
        out.joints.extend(kept.map(joint).iter().chain(&[0]));
        out.weights.extend(kept.map(|k| k.1).iter().chain(&[0.0]));
    }
    Ok(out)
}

impl<'a> File<'a> {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let mut view =
            json!({ "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len() });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.bin.extend_from_slice(bytes);
        self.views.push(view);
        self.views.len() - 1
    }

    fn accessor(
        &mut self,
        bytes: &[u8],
        (component, kind): (u32, &str),
        count: usize,
        target: Option<u32>,
    ) -> usize {
        let view = self.view(bytes, target);
        self.accessors.push(json!({
            "bufferView": view, "componentType": component, "count": count, "type": kind
        }));
        self.accessors.len() - 1
    }

    /// Points, with the box glTF asks of them.
    fn points(&mut self, values: &[f32]) -> usize {
        let points = values.as_chunks::<3>().0;
        let side = |pick: fn(f32, f32) -> f32| {
            [0, 1, 2].map(|c| points.iter().map(|p| p[c]).reduce(pick).unwrap_or_default())
        };
        let (low, high) = (side(f32::min), side(f32::max));
        let at = self.accessor(
            &bytes_of(values),
            (FLOAT, "VEC3"),
            points.len(),
            Some(VERTICES),
        );
        self.accessors[at]["min"] = json!(low);
        self.accessors[at]["max"] = json!(high);
        at
    }

    fn material(&mut self, image: &'a EmbeddedImage, alpha: u8) -> Result<usize> {
        let known = self.pictures.iter().position(|p| *p == image);
        let picture = match known {
            Some(at) => at,
            None => {
                let png = encode_png(image.width, image.height, &image.rgba)?;
                let view = self.view(&png, None);
                self.images
                    .push(json!({ "bufferView": view, "mimeType": "image/png" }));
                self.pictures.push(image);
                self.pictures.len() - 1
            }
        };
        // Both sides, as the game's skin pipeline does not cull.
        let mut material = json!({
            "pbrMetallicRoughness": {
                "baseColorTexture": { "index": picture }, "metallicFactor": 0, "roughnessFactor": 1
            },
            "doubleSided": true
        });
        if alpha == 0 {
            material["alphaMode"] = json!("MASK");
            material["alphaCutoff"] = json!(0.01);
        }
        self.materials.push(material);
        Ok(self.materials.len() - 1)
    }

    /// Adds `drawn` as a mesh and a node that draws it; the node's number. The mirror reverses the winding. A `player`'s
    /// file (a worn part, an item) turns every triangle back. Any other turns them only when they would go against
    /// their normals, and is marked when it does not, so that the client keeps the order.
    fn part(
        &mut self,
        name: &str,
        drawn: &Drawn<'a>,
        player: bool,
        skin: Option<usize>,
    ) -> Result<usize> {
        let mesh = drawn.mesh;
        let count = mesh.positions.len() / 3;
        let whole = mesh.positions.len() == count * 3
            && mesh.normals.len() == count * 3
            && mesh.uvs.len() == count * 2
            && mesh.indices.len().is_multiple_of(3)
            && mesh.indices.iter().all(|i| (*i as usize) < count);
        if !whole {
            return fail(format!(
                "{name}: every vertex needs a position, a normal and a UV, and every triangle three of the vertices"
            ));
        }
        finite(&mesh.positions, 3, name, "position")?;
        finite(&mesh.normals, 3, name, "normal")?;
        finite(&mesh.uvs, 2, name, "UV")?;
        let (positions, normals) = (mirrored(&mesh.positions), mirrored(&unit(&mesh.normals)));
        let turn = player || against_normals(&positions, &normals, &mesh.indices);
        let mut indices = Vec::with_capacity(mesh.indices.len() * 2);
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            for i in if turn { [a, c, b] } else { [a, b, c] } {
                let Ok(i) = u16::try_from(i) else {
                    return fail(format!("{name} has more than 65,535 vertices"));
                };
                indices.extend(i.to_le_bytes());
            }
        }
        let mut attributes = json!({
            "POSITION": self.points(&positions),
            "NORMAL": self.accessor(&bytes_of(&normals), (FLOAT, "VEC3"), count, Some(VERTICES)),
            "TEXCOORD_0": self.accessor(&bytes_of(&mesh.uvs), (FLOAT, "VEC2"), count, Some(VERTICES)),
        });
        if skin.is_some() {
            let Some(held) = (mesh.skin.as_ref())
                .filter(|s| s.joints.len() == count * 4 && s.weights.len() == count * 4)
            else {
                return fail(format!("{name}: every vertex needs its bones and weights"));
            };
            let held = influences(name, held)?;
            let mut joints = Vec::with_capacity(count * 4);
            for joint in &held.joints {
                let Ok(joint) = u8::try_from(*joint) else {
                    return fail(format!(
                        "{name}: a vertex follows bone {joint}, past {MAX_JOINTS}"
                    ));
                };
                joints.push(joint);
            }
            let weights = bytes_of(&held.weights);
            attributes["JOINTS_0"] =
                json!(self.accessor(&joints, (U8, "VEC4"), count, Some(VERTICES)));
            attributes["WEIGHTS_0"] =
                json!(self.accessor(&weights, (FLOAT, "VEC4"), count, Some(VERTICES)));
        }
        let indices = self.accessor(&indices, (U16, "SCALAR"), mesh.indices.len(), Some(INDICES));
        let material = self.material(drawn.image, drawn.alpha)?;
        let mut out = json!({
            "name": name,
            "primitives": [{ "attributes": attributes, "indices": indices, "material": material }]
        });
        if !turn {
            out["extras"] = json!({ "STUDIO_game_winding": true });
        }
        self.meshes.push(out);
        let mut node = json!({ "name": name, "mesh": self.meshes.len() - 1 });
        if let Some(skin) = skin {
            node["skin"] = json!(skin);
        }
        self.nodes.push(node);
        Ok(self.nodes.len() - 1)
    }

    /// The root and the bones below it.
    fn skeleton(&mut self, bones: &[Bone]) {
        let below = |parent: Option<usize>| -> Vec<usize> {
            let children = bones.iter().enumerate().filter(|(_, b)| b.parent == parent);
            children.map(|(b, _)| b + 1).collect()
        };
        self.nodes
            .push(json!({ "name": "root", "children": below(None) }));
        for (b, Bone { rest, .. }) in bones.iter().enumerate() {
            let mut node = json!({
                "name": format!("bone{b}"),
                "translation": rest.moved, "rotation": rest.turned, "scale": rest.scaled
            });
            let children = below(Some(b));
            if !children.is_empty() {
                node["children"] = json!(children);
            }
            self.nodes.push(node);
        }
    }

    /// A mesh's inverse binds, for the first bones. In a whole model (`all`) the other bones join its skin at their
    /// rest, or they would be none; no vertex follows them.
    fn skin(&mut self, name: &str, palette: &Skeleton, bones: &[Bone], all: bool) -> Result<usize> {
        let mut binds = Vec::new();
        for joint in &palette.joints {
            if !joint.inverse_bind.iter().all(|v| v.is_finite()) {
                return fail(format!(
                    "{name}: {}'s inverse bind is not a number",
                    joint.name
                ));
            }
            let mut bind = joint.inverse_bind;
            mirror_matrix(&mut bind);
            binds.push(bind);
        }
        if all {
            let mut rest: Vec<Mat4> = Vec::with_capacity(bones.len());
            for bone in bones {
                let local = bone.rest.matrix();
                rest.push(match bone.parent.and_then(|p| rest.get(p)) {
                    Some(parent) => multiply(&local, parent),
                    None => local,
                });
            }
            binds.extend(rest.iter().skip(binds.len()).map(original_inverse));
        }
        let matrices = self.accessor(
            &bytes_of(binds.as_flattened()),
            (FLOAT, "MAT4"),
            binds.len(),
            None,
        );
        let joints: Vec<_> = (1..=binds.len()).collect();
        self.skins
            .push(json!({ "inverseBindMatrices": matrices, "joints": joints }));
        Ok(self.skins.len() - 1)
    }

    /// `clip` at every frame, 30 a second: a bone's channels only where the clip keys it or it leaves its
    /// rest, and always one, so that the file keeps the clip's length.
    fn clip(&mut self, name: &str, clip: &Animation, bones: &[Bone]) -> Result<()> {
        let frames = clip.last_frame as usize + 1;
        // The bones bound the work, their channels what the file may hold.
        let fits = |count: usize, what: &str| match frames * count > MAX_CLIP_KEYS {
            true => fail(format!(
                "{name}: {count} {what} over {frames} frames are more than {MAX_CLIP_KEYS} keys, the most a .glb clip of the game holds"
            )),
            false => Ok(()),
        };
        fits(clip.tracks.len(), "bones")?;
        let times: Vec<f32> = (0..frames).map(|f| f as f32 / FRAMES_PER_SECOND).collect();
        let input = self.accessor(&bytes_of(&times), (FLOAT, "SCALAR"), frames, None);
        self.accessors[input]["min"] = json!([0.0]);
        self.accessors[input]["max"] = json!([times[frames - 1]]);
        let (mut samplers, mut channels) = (Vec::new(), Vec::new());
        for (b, (track, Bone { rest, .. })) in clip.tracks.iter().zip(bones).enumerate() {
            let (mut moved, mut turned, mut scaled) = (Vec::new(), Vec::new(), Vec::new());
            let mut last = rest.turned;
            for frame in 0..=clip.last_frame {
                let Some(mut pose) = Local::of(clip, track, frame) else {
                    return no_joint(name, b, frame);
                };
                // The same turn by the sign nearer the last: a reader blends the short way.
                if pose
                    .turned
                    .iter()
                    .zip(last)
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    < 0.0
                {
                    pose.turned = pose.turned.map(|x| -x);
                }
                last = pose.turned;
                moved.extend(pose.moved);
                turned.extend(pose.turned);
                scaled.extend(pose.scaled);
            }
            let leaves = |values: &[f32], rest: &[f32], by: f32| {
                let rest = rest.iter().cycle();
                values.iter().zip(rest).any(|(a, b)| (a - b).abs() > by)
            };
            let reach = rest
                .moved
                .iter()
                .map(|x| x * x)
                .sum::<f32>()
                .sqrt()
                .max(1.0);
            let turns = !track.rotations.is_empty() || leaves(&turned, &rest.turned, 1e-5);
            let scales = leaves(&scaled, &rest.scaled, 1e-4);
            let moves = !track.translations.is_empty()
                || leaves(&moved, &rest.moved, 1e-5 * reach)
                || (b + 1 == clip.tracks.len() && channels.is_empty() && !turns);
            for (path, kind, written, values) in [
                ("translation", "VEC3", moves, moved),
                ("rotation", "VEC4", turns, turned),
                ("scale", "VEC3", scales, scaled),
            ] {
                if written {
                    let output = self.accessor(&bytes_of(&values), (FLOAT, kind), frames, None);
                    channels.push(json!({
                        "sampler": samplers.len(), "target": { "node": b + 1, "path": path }
                    }));
                    samplers.push(json!({ "input": input, "output": output }));
                }
            }
            fits(channels.len(), "moving parts of bones")?;
        }
        // The decoder refuses more than this; checked per clip, so no list of long clips fills the memory first.
        if self.bin.len() > 2 * MAX_DECODED_BYTES {
            return fail("The model's clips are too large for a .glb the game reads");
        }
        // Other programs leave extras alone; `to_original` makes the clip's own start poses of them again.
        let start: Vec<f32> = clip.tracks.iter().flat_map(|t| t.bind).collect();
        self.animations.push(json!({
            "name": name, "samplers": samplers, "channels": channels, "extras": { START: start }
        }));
        Ok(())
    }

    /// The whole file, its scene showing the nodes `roots`.
    fn finish(mut self, roots: &[usize]) -> Result<Vec<u8>> {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let textures: Vec<_> = (0..self.images.len())
            .map(|i| json!({ "sampler": 0, "source": i }))
            .collect();
        let mut gltf = json!({
            "asset": { "version": "2.0", "generator": "Data Studio" },
            "scene": 0,
            "scenes": [{ "nodes": roots }],
            "samplers": [{ "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 }],
            "buffers": [{ "byteLength": self.bin.len() }],
        });
        // glTF allows no empty list.
        for (key, list) in [
            ("nodes", self.nodes),
            ("skins", self.skins),
            ("animations", self.animations),
            ("meshes", self.meshes),
            ("materials", self.materials),
            ("textures", textures),
            ("images", self.images),
            ("accessors", self.accessors),
            ("bufferViews", self.views),
        ] {
            if !list.is_empty() {
                gltf[key] = list.into();
            }
        }
        container(&gltf, self.bin)
    }
}

/// A `.glb` of `gltf` and its binary chunk.
pub(super) fn container(gltf: &Value, mut bin: Vec<u8>) -> Result<Vec<u8>> {
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut text = gltf.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let size = |n: usize| {
        u32::try_from(n).or_else(|_| fail("The model is too large for a .glb").map(|()| 0))
    };
    let mut out = b"glTF\x02\0\0\0".to_vec();
    out.extend(size(28 + text.len() + bin.len())?.to_le_bytes());
    for (tag, chunk) in [(b"JSON", text), (b"BIN\0", bin)] {
        out.extend(size(chunk.len())?.to_le_bytes());
        out.extend(tag);
        out.extend(chunk);
    }
    Ok(out)
}

/// Refuses a part read back as another than `drawn`.
fn check_part(name: &str, made: &GlbPart, drawn: &Drawn) -> Result<()> {
    let (is, was) = (&made.mesh, drawn.mesh);
    // Read again, a weight is divided by a sum that is 1 but for rounding.
    let held = match (&is.skin, &was.skin) {
        (Some(is), Some(was)) => {
            let was = influences(name, was)?;
            let near = |(a, b): (&f32, &f32)| (a - b).abs() <= 1e-6;
            is.joints == was.joints
                && is.weights.len() == was.weights.len()
                && is.weights.iter().zip(&was.weights).all(near)
        }
        // An item's file holds no bones.
        (made, _) => made.is_none(),
    };
    let same = held
        && is.positions == was.positions
        && is.normals == unit(&was.normals)
        && is.uvs == was.uvs
        && is.indices == was.indices
        && *made.image == *drawn.image
        && (made.alpha == 0) == (drawn.alpha == 0);
    if !same {
        return fail(format!(
            "{name} would not come back from the .glb as it is: nothing was made"
        ));
    }
    Ok(())
}

/// An item's mesh (a `.3DO`) as a `.glb`. Its vertex frames, when it has any, are not written.
pub fn item(name: &str, drawn: &Drawn) -> Result<Vec<u8>> {
    let mut file = File::default();
    let node = file.part(name, drawn, true, None)?;
    let out = file.finish(&[node])?;
    check_part(name, &decode(&out, GlbKind::Item)?.parts[0], drawn)?;
    Ok(out)
}

/// How far apart two numbers are; no number is as far as can be.
pub(super) fn apart((a, b): (&f32, &f32)) -> f32 {
    match (a - b).abs() {
        d if d.is_nan() => f32::INFINITY,
        d => d,
    }
}

/// Refuses a part whose vertices stand elsewhere in the pose `is` than the game's `was` puts them.
fn check_stand(
    what: &str,
    (made, is): (&GlbPart, &Pose),
    (mesh, palette, was): (&PreviewMesh, &Skeleton, &Pose),
) -> Result<()> {
    let points = skin_mesh(&made.mesh, &made.palette, is)?.positions;
    let wanted = skin_mesh(mesh, palette, was)?.positions;
    match points.iter().zip(&wanted).position(|p| apart(p) >= NEAR) {
        Some(at) => fail(format!(
            "{what}: vertex {} would stand more than {NEAR} from where the game has it: nothing was made",
            at / 3
        )),
        None => Ok(()),
    }
}

/// Refuses a pose that comes back with a bone of `was` elsewhere.
pub(super) fn check_pose(clip: &str, is: &Pose, was: &Pose) -> Result<()> {
    for (b, joint) in was.joints.iter().enumerate() {
        if !joint.global.iter().all(|x| x.abs() <= FAR) {
            return fail(format!(
                "{clip}: bone {b} at frame {} stands more than {FAR} from the model's middle",
                was.frame
            ));
        }
        let apart = match is.joints.get(b) {
            Some(made) => (made.global.iter().zip(&joint.global))
                .map(apart)
                .fold(0.0, f32::max),
            None => f32::INFINITY,
        };
        if apart >= NEAR {
            return fail(format!(
                "{clip}: bone {b} at frame {} would play {apart} from the game's pose, past {NEAR}; a .glb joint turns \
                 and moves but does not scale, and a number far from 0 is rounded",
                was.frame
            ));
        }
    }
    Ok(())
}

/// Skinned meshes with their palettes, over the bones of `skeleton` (the idle clip) at its frame 0, and the clips by
/// name: a monster's whole model ([`GlbKind::Entity`]), a worn part without clips ([`GlbKind::Part`]) or one clip
/// without parts ([`GlbKind::Clip`]), which is its own skeleton.
pub fn model(
    kind: GlbKind,
    skeleton: &Animation,
    parts: &[(Drawn, &Skeleton)],
    clips: &[(&str, &Animation)],
) -> Result<Vec<u8>> {
    let bones = bones_of(skeleton, clips)?;
    let mut file = File::default();
    file.skeleton(&bones);
    let names: Vec<_> = (0..parts.len()).map(|p| format!("part{p}")).collect();
    let fewest =
        (clips.iter().map(|(_, clip)| clip.tracks.len())).fold(skeleton.tracks.len(), usize::min);
    // A worn part keeps only the bones its vertices name, as the game cuts it.
    let cut = |(drawn, palette): &(Drawn, &Skeleton)| {
        let used = match (&drawn.mesh.skin, kind) {
            (Some(skin), GlbKind::Part) => bones_used(skin),
            _ => palette.joints.len(),
        };
        Skeleton {
            joints: palette.joints.iter().take(used).cloned().collect(),
        }
    };
    let palettes: Vec<_> = parts.iter().map(cut).collect();
    for ((name, (drawn, _)), palette) in names.iter().zip(parts).zip(&palettes) {
        if palette.joints.len() > fewest {
            return fail(format!(
                "{name} has {} bones and a clip moves only {fewest}: the game refuses such a model",
                palette.joints.len()
            ));
        }
        let skin = file.skin(name, palette, &bones, kind == GlbKind::Entity)?;
        let node = file.part(name, drawn, kind != GlbKind::Entity, Some(skin))?;
        if let Some(children) = file.nodes[0]["children"].as_array_mut() {
            children.push(json!(node));
        }
    }
    for (name, clip) in clips {
        file.clip(name, clip, &bones)?;
    }
    let out = file.finish(&[0])?;

    let made = decode(&out, kind)?;
    let rest = Animation {
        fps: FRAMES_PER_SECOND,
        duration_seconds: 0.0,
        first_frame: 0,
        last_frame: 0,
        key_offset: 1,
        tracks: made.bones,
    };
    let (is, was) = (sample_frame(&rest, 0.0), sample_frame(skeleton, 0.0));
    check_pose("The rest pose", &is, &was)?;
    for (((name, (drawn, _)), palette), part) in
        (names.iter().zip(parts).zip(&palettes)).zip(&made.parts)
    {
        check_part(name, part, drawn)?;
        check_stand(name, (part, &is), (drawn.mesh, palette, &was))?;
    }
    for ((name, clip), read) in clips.iter().zip(&made.clips) {
        let animation = &read.animation;
        if animation.last_frame != clip.last_frame {
            return fail(format!(
                "{name} would end at another frame: nothing was made"
            ));
        }
        for frame in 0..=clip.last_frame {
            let pose = |of| sample_frame(of, frame as f32);
            let (is, was) = (pose(animation), pose(clip));
            check_pose(name, &is, &was)?;
            if ![0, clip.last_frame / 2, clip.last_frame].contains(&frame) {
                continue;
            }
            for ((part, (drawn, _)), palette) in made.parts.iter().zip(parts).zip(&palettes) {
                let what = format!("{name} at frame {frame}, {}", part.mesh.name);
                check_stand(&what, (part, &is), (drawn.mesh, palette, &was))?;
            }
        }
    }
    Ok(out)
}

/// A skeleton for a mesh with no clip at hand: each bone free, where the mesh's own vertices stand as stored.
pub fn standing(palette: &Skeleton) -> Animation {
    let track = |(joint, bone): (usize, &crate::model::Joint)| {
        let bind = original_inverse(&bone.inverse_bind);
        Track {
            joint,
            parent: None,
            bind,
            local_bind: bind,
            rotations: Vec::new(),
            translations: Vec::new(),
        }
    };
    Animation {
        fps: FRAMES_PER_SECOND,
        duration_seconds: 0.0,
        first_frame: 0,
        last_frame: 0,
        key_offset: 1,
        tracks: palette.joints.iter().enumerate().map(track).collect(),
    }
}

#[cfg(test)]
#[path = "write_real_tests.rs"]
mod real_tests;
#[cfg(test)]
#[path = "write_tests.rs"]
pub(super) mod tests;
