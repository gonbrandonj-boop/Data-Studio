//! Autodesk `.fbx` models, binary or text, taken as a `.glb` is: the file is read by ufbx (the reference reader, compiled
//! in) and written out as a `.glb` in memory, which [`super::glb::decode`] then reads with the client's own limits. So a
//! mesh, a skeleton or a clip from an `.fbx` passes every check a `.glb`'s does, and nothing is believed because ufbx
//! said so.
//!
//! What is carried: the node tree in glTF's space (right-handed, Y up, metres: ufbx converts the file's own axes and
//! unit), each mesh cut into triangles a material, positions, normals, the first UV set (V turned over: an FBX picture's
//! first row is its bottom), the first skin of a mesh with the four heaviest bones a vertex, every animation stack
//! sampled at the game's 30 frames a second, and a material's colour picture (kept in the file, or read beside it by its
//! file name alone). What is passed over is said in [`FromFbx::notes`].
//!
//! The file comes from a stranger: it is read below [`MAX_FBX_BYTES`], ufbx's memory is bounded, it opens no other file,
//! and every count is checked before it is kept.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;

use serde_json::{Value, json};
use ufbx::{
    AnimOpts, AnimStack, BakeOpts, BakeStepHandling, CoordinateAxes, FileFormat,
    GeometryTransformHandling, InheritModeHandling, ListOpt, LoadOpts, Material, Matrix, Mesh,
    MeshPart, PivotHandling, PropFlags, PropOverrideDesc, Scene, SkinDeformer, SpaceConversion,
    StringOpt, Texture, Vec3,
};

use super::anim::FRAMES_PER_SECOND;
use super::glb::from_gltf::as_glb_picture;
use super::glb::pack::Pack;
use super::glb::{MAX_TOTAL_TRIANGLES, MAX_TOTAL_VERTICES};
use super::obj::Open;
use crate::error::{FormatError, Result};

/// The largest `.fbx` read.
pub const MAX_FBX_BYTES: u64 = 128 * 1024 * 1024;
/// The largest picture read beside it.
pub const MAX_SIDE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// What ufbx may hold while it reads, and what the scene it gives back may take.
pub(super) const MAX_WORKING_BYTES: usize = 1024 * 1024 * 1024;
pub(super) const MAX_SCENE_BYTES: usize = 512 * 1024 * 1024;
const MAX_NODES: usize = 4096;
const MAX_NODE_DEPTH: u32 = 256;
const MAX_STACKS: usize = 256;
/// The keys of all stacks together.
const MAX_KEYS: usize = 9_000_000;
/// The bones a glTF vertex names.
const INFLUENCES: usize = 4;
/// How much of a name from the file is shown.
const NAME: usize = 60;

/// An `.fbx` as a `.glb`.
pub struct FromFbx {
    pub glb: Vec<u8>,
    /// What the file is, and what of it was passed over, in words.
    pub notes: Vec<String>,
}

fn fail<T>(message: impl std::fmt::Display) -> Result<T> {
    Err(FormatError::invalid(format!("FBX model: {message}")))
}

fn shown(name: &str) -> String {
    name.chars().take(NAME).collect()
}

fn f(x: f64) -> f32 {
    x as f32
}

/// ufbx's affine matrix as glTF's sixteen numbers, a column after another.
fn mat4(m: &Matrix) -> [f32; 16] {
    [
        f(m.m00),
        f(m.m10),
        f(m.m20),
        0.0,
        f(m.m01),
        f(m.m11),
        f(m.m21),
        0.0,
        f(m.m02),
        f(m.m12),
        f(m.m22),
        0.0,
        f(m.m03),
        f(m.m13),
        f(m.m23),
        1.0,
    ]
}

fn options<'a>() -> LoadOpts<'a> {
    let mut opts = LoadOpts {
        // glTF's space.
        target_axes: CoordinateAxes::right_handed_y_up(),
        target_unit_meters: 1.0,
        // No scale or turn is left on the root: the meshes and the bones themselves are in the target space.
        space_conversion: SpaceConversion::ModifyGeometry,
        geometry_transform_handling: GeometryTransformHandling::ModifyGeometry,
        inherit_mode_handling: InheritModeHandling::Compensate,
        pivot_handling: PivotHandling::AdjustToPivot,
        generate_missing_normals: true,
        clean_skin_weights: true,
        // No file but the one given is opened by ufbx: pictures are read here, beside it.
        load_external_files: false,
        ignore_missing_external_files: true,
        file_format: FileFormat::Fbx,
        node_depth_limit: MAX_NODE_DEPTH,
        ..Default::default()
    };
    opts.temp_allocator.memory_limit = MAX_WORKING_BYTES;
    opts.result_allocator.memory_limit = MAX_SCENE_BYTES;
    opts
}

/// The bones of a mesh's first skin: per cluster its place among the joints, and per vertex its joints and weights.
struct Bound {
    /// The nodes of the joints.
    joints: Vec<usize>,
    inverse_binds: Vec<f32>,
    /// Per cluster of the skin: its joint, when it has a bone.
    joint_of: Vec<Option<u16>>,
}

fn bound(skin: &SkinDeformer) -> Result<Bound> {
    let (mut joints, mut inverse_binds, mut joint_of) = (Vec::new(), Vec::new(), Vec::new());
    for cluster in skin.clusters.iter() {
        let Some(bone) = &cluster.bone_node else {
            joint_of.push(None);
            continue;
        };
        let Ok(joint) = u16::try_from(joints.len()) else {
            return fail("a skin has more than 65,535 bones");
        };
        joint_of.push(Some(joint));
        joints.push(bone.element.typed_id as usize);
        inverse_binds.extend(mat4(&cluster.geometry_to_bone));
    }
    Ok(Bound {
        joints,
        inverse_binds,
        joint_of,
    })
}

/// The four heaviest bones of vertex `v`, their weights adding up to one; and whether some were left out.
fn influences(
    skin: &SkinDeformer,
    bound: &Bound,
    v: usize,
) -> ([u16; INFLUENCES], [f32; INFLUENCES], bool) {
    let mut held: Vec<(u16, f32)> = Vec::new();
    if let Some(vertex) = skin.vertices.get(v) {
        let begin = vertex.weight_begin as usize;
        let weights = skin.weights.get(begin..begin + vertex.num_weights as usize);
        for w in weights.unwrap_or_default() {
            let joint = bound.joint_of.get(w.cluster_index as usize).copied();
            if let (Some(Some(joint)), true) = (joint, w.weight > 0.0) {
                held.push((joint, f(w.weight)));
            }
        }
    }
    held.sort_by(|a, b| b.1.total_cmp(&a.1));
    let cut = held.len() > INFLUENCES;
    held.truncate(INFLUENCES);
    let total: f32 = held.iter().map(|h| h.1).sum();
    let (mut joints, mut weights) = ([0; INFLUENCES], [0.0; INFLUENCES]);
    for (slot, (joint, weight)) in held.into_iter().enumerate() {
        joints[slot] = joint;
        weights[slot] = weight / total;
    }
    (joints, weights, cut)
}

/// One material's triangles of a mesh, as glTF's vertex lists.
#[derive(Default)]
struct Primitive {
    positions: Vec<f32>,
    normals: Vec<f32>,
    uvs: Vec<f32>,
    joints: Vec<u16>,
    weights: Vec<f32>,
    indices: Vec<u32>,
    /// Vertices that named more bones than a glTF vertex holds.
    cut: usize,
}

fn primitive(
    mesh: &Mesh,
    part: &MeshPart,
    skin: Option<(&SkinDeformer, &Bound)>,
) -> Result<Primitive> {
    let mut out = Primitive::default();
    // A corner of the file to its vertex here: one for each point with one normal and one UV. By their numbers, not
    // by where the file keeps them: most programs write a normal a corner, and the same one again at every corner
    // of a smooth vertex.
    let mut seen: HashMap<(u32, [u32; 3], [u32; 2]), u32> = HashMap::new();
    // A zero by either sign is one number.
    let bits = |x: f32| (x + 0.0).to_bits();
    let mut corners = vec![0u32; mesh.max_face_triangles * 3];
    let outside = || FormatError::invalid("FBX model: a mesh names a vertex it does not have");
    for face in part.face_indices.iter() {
        let face = *mesh.faces.get(*face as usize).ok_or_else(outside)?;
        if face.num_indices < 3 || corners.len() < (face.num_indices as usize - 2) * 3 {
            continue;
        }
        let triangles = mesh.triangulate_face(&mut corners, face) as usize;
        for &corner in &corners[..triangles * 3] {
            let at = corner as usize;
            let point = *mesh.vertex_indices.get(at).ok_or_else(outside)?;
            let normal = *mesh.vertex_normal.indices.get(at).ok_or_else(outside)?;
            let uv = match mesh.vertex_uv.exists {
                true => *mesh.vertex_uv.indices.get(at).ok_or_else(outside)?,
                false => 0,
            };
            let n = mesh
                .vertex_normal
                .values
                .get(normal as usize)
                .ok_or_else(outside)?;
            let n = [f(n.x), f(n.y), f(n.z)];
            let t = match mesh.vertex_uv.exists {
                true => {
                    let t = mesh.vertex_uv.values.get(uv as usize).ok_or_else(outside)?;
                    [f(t.x), 1.0 - f(t.y)]
                }
                false => [0.0; 2],
            };
            let key = (point, n.map(bits), t.map(bits));
            if let Some(known) = seen.get(&key) {
                out.indices.push(*known);
                continue;
            }
            let Ok(new) = u32::try_from(out.positions.len() / 3) else {
                return fail("a mesh has too many vertices");
            };
            let p = mesh.vertices.get(point as usize).ok_or_else(outside)?;
            out.positions.extend([f(p.x), f(p.y), f(p.z)]);
            out.normals.extend(n);
            if mesh.vertex_uv.exists {
                out.uvs.extend(t);
            }
            if let Some((skin, bound)) = skin {
                let (joints, weights, cut) = influences(skin, bound, point as usize);
                out.joints.extend(joints);
                out.weights.extend(weights);
                out.cut += usize::from(cut);
            }
            seen.insert(key, new);
            out.indices.push(new);
        }
    }
    Ok(out)
}

/// The last part of a path the file names, whichever way its slashes lean.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

struct Pictures<'a, 'o> {
    open: &'a mut Open<'o>,
    /// Per texture of the file: its texture in the `.glb`, or none when it could not be had.
    known: HashMap<u32, Option<usize>>,
    notes: Vec<String>,
}

impl Pictures<'_, '_> {
    /// `texture`'s picture: the one the file keeps, else the file of its name beside the `.fbx`.
    fn texture(&mut self, pack: &mut Pack, texture: &Texture) -> Result<Option<usize>> {
        let id = texture.element.typed_id;
        if let Some(known) = self.known.get(&id) {
            return Ok(*known);
        }
        let named = [
            &texture.relative_filename,
            &texture.filename,
            &texture.absolute_filename,
        ]
        .into_iter()
        .map(|n| file_name(n))
        .find(|n| !n.is_empty())
        .unwrap_or_default();
        let label = match named {
            "" => format!("texture \"{}\"", shown(&texture.element.name)),
            name => shown(name),
        };
        let bytes = if texture.content.is_empty() {
            match (named, (self.open)(named)) {
                ("", _) => None,
                (_, Ok(bytes)) => Some(bytes),
                (_, Err(e)) if e.kind() == ErrorKind::NotFound => None,
                (_, Err(e)) => return fail(format!("the picture {label}: {e}")),
            }
        } else {
            Some(texture.content.to_vec())
        };
        let made = match bytes {
            Some(bytes) => {
                let (bytes, mime) = as_glb_picture(&bytes, &label)?;
                Some(pack.picture(&bytes, mime))
            }
            None => {
                self.notes.push(format!(
                    "The picture {label} is not in the .fbx and not beside it: what it covers is drawn in its material's colour"
                ));
                None
            }
        };
        self.known.insert(id, made);
        Ok(made)
    }

    /// `material` as a glTF one. A picture stands in place of the colour, as an FBX material means it.
    fn material(&mut self, pack: &mut Pack, material: &Material) -> Result<Value> {
        let name = shown(&material.element.name);
        let colour_map = match material.pbr.base_color.texture.is_some() {
            true => &material.pbr.base_color,
            false => &material.fbx.diffuse_color,
        };
        let picture = match &colour_map.texture {
            Some(texture) => self.texture(pack, texture)?,
            None => None,
        };
        let mut pbr = json!({ "metallicFactor": 0, "roughnessFactor": 1 });
        match picture {
            Some(picture) => pbr["baseColorTexture"] = json!({ "index": picture }),
            None => {
                let c = colour_map.value_vec4;
                let one = |x: f64| f(x).clamp(0.0, 1.0);
                let colour = match colour_map.has_value {
                    true => [one(c.x), one(c.y), one(c.z), 1.0],
                    false => [1.0; 4],
                };
                pbr["baseColorFactor"] = json!(colour);
            }
        }
        let mut made = json!({ "name": name, "pbrMetallicRoughness": pbr, "doubleSided": true });
        // A picture on the material's opacity: its clear pixels are cut out, the one transparency the old client has.
        // A classic material names it its transparent colour (3ds Max, Blender), a PBR one its opacity. An .fbx
        // gives no level to cut at, so the picture keeps its alpha as it is and the game cuts where it always does.
        if material.pbr.opacity.texture.is_some()
            || material.fbx.transparency_color.texture.is_some()
        {
            made["alphaMode"] = json!("MASK");
            made["alphaCutoff"] = json!(GAME_CUT);
        }
        Ok(made)
    }
}

/// The meshes of the scene as glTF meshes; and per mesh the skin its nodes take.
fn meshes(scene: &Scene, pack: &mut Pack, pictures: &mut Pictures) -> Result<Vec<Option<usize>>> {
    let (mut triangles, mut vertices) = (0usize, 0usize);
    for mesh in scene.meshes.iter() {
        triangles = triangles.saturating_add(mesh.num_triangles);
    }
    if triangles > MAX_TOTAL_TRIANGLES {
        return fail(format!(
            "{triangles} triangles; the limit is {MAX_TOTAL_TRIANGLES}"
        ));
    }
    let mut material_of: HashMap<u32, usize> = HashMap::new();
    let mut skin_of = Vec::with_capacity(scene.meshes.len());
    let mut cut = 0;
    for mesh in scene.meshes.iter() {
        let name = shown(&mesh.element.name);
        let skin: Option<&SkinDeformer> = mesh.skin_deformers.iter().next().map(|s| &**s);
        if mesh.skin_deformers.len() > 1 {
            pictures.notes.push(format!(
                "The mesh \"{name}\" has {} skins: the first is taken",
                mesh.skin_deformers.len()
            ));
        }
        if !mesh.blend_deformers.is_empty() {
            pictures.notes.push(format!(
                "The mesh \"{name}\" has blend shapes, which the old client has no file for: they are left out"
            ));
        }
        let bound = skin.map(bound).transpose()?;
        let skinned = skin.zip(bound.as_ref());
        let mut primitives = Vec::new();
        for part in mesh.material_parts.iter() {
            let made = primitive(mesh, part, skinned)?;
            if made.indices.is_empty() {
                continue;
            }
            vertices = vertices.saturating_add(made.positions.len() / 3);
            if vertices > MAX_TOTAL_VERTICES {
                return fail(format!(
                    "more than {MAX_TOTAL_VERTICES} vertices (the limit)"
                ));
            }
            cut += made.cut;
            let mut attributes = json!({
                "POSITION": pack.bounded(&made.positions, "VEC3", 3),
                "NORMAL": pack.floats(&made.normals, "VEC3", 3),
            });
            if !made.uvs.is_empty() {
                attributes["TEXCOORD_0"] = json!(pack.floats(&made.uvs, "VEC2", 2));
            }
            if skinned.is_some() {
                attributes["JOINTS_0"] = json!(pack.joints(&made.joints));
                attributes["WEIGHTS_0"] = json!(pack.floats(&made.weights, "VEC4", 4));
            }
            let mut primitive = json!({
                "attributes": attributes, "indices": pack.indices(&made.indices), "mode": 4
            });
            if let Some(material) = mesh.materials.get(part.index as usize) {
                let id = material.element.typed_id;
                let at = match material_of.get(&id) {
                    Some(at) => *at,
                    None => {
                        let made = pictures.material(pack, material)?;
                        pack.materials.push(made);
                        material_of.insert(id, pack.materials.len() - 1);
                        pack.materials.len() - 1
                    }
                };
                primitive["material"] = json!(at);
            }
            primitives.push(primitive);
        }
        // A mesh with no triangle is no glTF mesh: its nodes draw nothing.
        if primitives.is_empty() {
            skin_of.push(None);
            pack.meshes.push(Value::Null);
            continue;
        }
        pack.meshes
            .push(json!({ "name": name, "primitives": primitives }));
        skin_of.push(match bound {
            Some(bound) if !bound.joints.is_empty() => {
                let binds = pack.floats(&bound.inverse_binds, "MAT4", 16);
                pack.skins.push(
                    json!({ "name": name, "joints": bound.joints, "inverseBindMatrices": binds }),
                );
                Some(pack.skins.len() - 1)
            }
            _ => None,
        });
    }
    if cut > 0 {
        pictures.notes.push(format!(
            "{cut} vertices are moved by more than {INFLUENCES} bones: their {INFLUENCES} heaviest are kept, made to add up to one"
        ));
    }
    Ok(skin_of)
}

/// A stack's name as a clip's: what follows the last `|`, which Blender puts after the armature's name.
fn clip_name(stack: &str) -> &str {
    stack.rsplit('|').next().unwrap_or(stack)
}

/// The properties of nodes that `stack` leaves alone though another take keys them, each held at the value the file
/// gives it: what a take does not key stays as the file has it. The library cannot be left to do this: looking a
/// node's property up in a take, it walks past the end of the node's own curves and hands it the next node's curve
/// of that name (`ufbxi_evaluate_props`, ufbx 0.11.8), which moved bones in takes that never keyed them. A property
/// held here is not looked up.
fn held<'a>(scene: &'a Scene, stack: &AnimStack) -> Vec<PropOverrideDesc<'a>> {
    let mut keyed: HashSet<(u32, &str)> = HashSet::new();
    for layer in stack.layers.iter() {
        for prop in layer.anim_props.iter() {
            keyed.insert((prop.element.element_id, &*prop.prop_name));
        }
    }
    let mut out = Vec::new();
    for node in scene.nodes.iter() {
        let id = node.element.element_id;
        for prop in node.element.props.props.iter() {
            if (prop.flags & PropFlags::ANIMATED).any() && !keyed.contains(&(id, &*prop.name)) {
                out.push(PropOverrideDesc {
                    element_id: id,
                    // Lent from the scene: the binding frees a name it is given to own before the library reads it.
                    prop_name: StringOpt::Ref(&prop.name),
                    value: prop.value_vec4,
                    value_str: StringOpt::Unset,
                    value_int: prop.value_int,
                });
            }
        }
    }
    out
}

/// The times of a baked key list within `range`, the take's own start and end, with a key on each of them; and what
/// to take from each so that the take starts at 0. Without a range, the keys' own times.
fn times_of(keys: impl Iterator<Item = f64>, range: Option<(f64, f64)>) -> (Vec<f64>, f64) {
    let keys: Vec<f64> = keys.collect();
    match range {
        Some((begin, end)) if keys.len() > 1 => {
            let inside = keys.into_iter().filter(|t| *t > begin && *t < end);
            (
                [begin].into_iter().chain(inside).chain([end]).collect(),
                begin,
            )
        }
        _ => (keys, 0.0),
    }
}

/// The alpha below which the game cuts a pixel out (what the studio's own `.glb` says of a cut-out picture).
const GAME_CUT: f64 = 0.01;

/// How near where its node stands a value a take never changes must be to be the node's own.
const AT_REST: f64 = 1e-6;

/// Every animation stack, sampled at the game's frames.
fn animations(scene: &Scene, pack: &mut Pack) -> Result<()> {
    if scene.anim_stacks.len() > MAX_STACKS {
        return fail(format!(
            "{} animations; the limit is {MAX_STACKS}",
            scene.anim_stacks.len()
        ));
    }
    let wrong = |e: ufbx::Error| FormatError::invalid(format!("FBX model: {}", e.description));
    let mut keys = 0usize;
    for stack in scene.anim_stacks.iter() {
        let opts = BakeOpts {
            trim_start_time: true,
            resample_rate: f64::from(FRAMES_PER_SECOND),
            // A stepped key is held to the next frame, which is as fine as the game plays.
            step_handling: BakeStepHandling::Ignore,
            ..Default::default()
        };
        // A take with properties to hold is baked as an animation of its layers and them. Such an animation has no
        // start and end of its own, so the take's are applied here.
        let held = held(scene, stack);
        let (baked, range) = if held.is_empty() {
            (
                ufbx::bake_anim(scene, &stack.anim, opts).map_err(wrong)?,
                None,
            )
        } else {
            let layers: Vec<u32> = (stack.layers.iter()).map(|l| l.element.typed_id).collect();
            let anim = ufbx::create_anim(
                scene,
                AnimOpts {
                    layer_ids: ListOpt::Owned(layers),
                    prop_overrides: ListOpt::Owned(held),
                    ..Default::default()
                },
            )
            .map_err(wrong)?;
            let range = Some((stack.time_begin, stack.time_end)).filter(|(a, b)| a < b);
            (ufbx::bake_anim(scene, &anim, opts).map_err(wrong)?, range)
        };
        let (mut samplers, mut channels) = (Vec::new(), Vec::new());
        for node in baked.nodes.iter() {
            let at = node.typed_id as usize;
            if at >= pack.nodes.len() {
                continue;
            }
            let mut channel =
                |times: &[f64], from: f64, values: Vec<f32>, kind: &str, width, path: &str| {
                    let times: Vec<f32> = times.iter().map(|t| f(t - from)).collect();
                    let input = pack.bounded(&times, "SCALAR", 1);
                    let output = pack.floats(&values, kind, width);
                    samplers.push(
                        json!({ "input": input, "output": output, "interpolation": "LINEAR" }),
                    );
                    channels.push(json!({
                        "sampler": samplers.len() - 1, "target": { "node": at, "path": path }
                    }));
                };
            keys = keys
                .saturating_add(node.translation_keys.len())
                .saturating_add(node.rotation_keys.len())
                .saturating_add(node.scale_keys.len());
            if keys > MAX_KEYS {
                return fail(format!("more than {MAX_KEYS} animation keys (the limit)"));
            }
            // What a take holds still where the node itself stands is the node's own, already written: no channel
            // says it again. What it holds still elsewhere (a mirrored bone a clip plays unmirrored) is the clip's.
            let own = scene.nodes.get(at).map(|n| n.local_transform);
            let near = |a: [f64; 3], b: Vec3| {
                [a[0] - b.x, a[1] - b.y, a[2] - b.z]
                    .iter()
                    .all(|d| d.abs() <= AT_REST)
            };
            let moves = &node.translation_keys;
            let stays = node.constant_translation
                && (moves.first().zip(own)).is_some_and(|(k, own)| {
                    near([k.value.x, k.value.y, k.value.z], own.translation)
                });
            if !moves.is_empty() && !stays {
                let (times, from) = times_of(moves.iter().map(|k| k.time), range);
                let values = (times.iter())
                    .map(|t| ufbx::evaluate_baked_vec3(moves, *t))
                    .flat_map(|v| [f(v.x), f(v.y), f(v.z)])
                    .collect();
                channel(&times, from, values, "VEC3", 3, "translation");
            }
            let turns = &node.rotation_keys;
            let stays = node.constant_rotation
                && (turns.first().zip(own)).is_some_and(|(k, own)| {
                    // One turn by either sign.
                    let (q, r) = (k.value, own.rotation);
                    (q.x * r.x + q.y * r.y + q.z * r.z + q.w * r.w).abs() >= 1.0 - AT_REST
                });
            if !turns.is_empty() && !stays {
                let (times, from) = times_of(turns.iter().map(|k| k.time), range);
                let values = (times.iter())
                    .map(|t| ufbx::evaluate_baked_quat(turns, *t))
                    .flat_map(|q| [f(q.x), f(q.y), f(q.z), f(q.w)])
                    .collect();
                channel(&times, from, values, "VEC4", 4, "rotation");
            }
            let sizes = &node.scale_keys;
            let stays = node.constant_scale
                && (sizes.first().zip(own))
                    .is_some_and(|(k, own)| near([k.value.x, k.value.y, k.value.z], own.scale));
            if !sizes.is_empty() && !stays {
                let (times, from) = times_of(sizes.iter().map(|k| k.time), range);
                let values = (times.iter())
                    .map(|t| ufbx::evaluate_baked_vec3(sizes, *t))
                    .flat_map(|v| [f(v.x), f(v.y), f(v.z)])
                    .collect();
                channel(&times, from, values, "VEC3", 3, "scale");
            }
        }
        // A take in which nothing leaves its place is still a take, and has its length: the first node is keyed where
        // it stands, at the take's start and, if it has one, its end.
        if let (true, Some(first)) = (channels.is_empty(), baked.nodes.first()) {
            let at = first.typed_id as usize;
            if let Some(own) = scene.nodes.get(at).filter(|_| at < pack.nodes.len()) {
                let place = own.local_transform.translation;
                let length = f(stack.time_end - stack.time_begin);
                let times = if length > 0.0 {
                    vec![0.0, length]
                } else {
                    vec![0.0]
                };
                let input = pack.bounded(&times, "SCALAR", 1);
                let still = [f(place.x), f(place.y), f(place.z)].repeat(times.len());
                let output = pack.floats(&still, "VEC3", 3);
                samplers
                    .push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
                channels
                    .push(json!({ "sampler": 0, "target": { "node": at, "path": "translation" } }));
            }
        }
        if channels.is_empty() {
            continue;
        }
        pack.animations.push(json!({
            "name": shown(clip_name(&stack.element.name)), "samplers": samplers, "channels": channels
        }));
    }
    Ok(())
}

/// What the file is, for the notes.
fn described(scene: &Scene) -> String {
    let data = &scene.metadata;
    let kind = if data.ascii { "text" } else { "binary" };
    let by = match shown(&data.creator) {
        by if by.is_empty() => String::new(),
        by => format!(", written by {by}"),
    };
    let unit = scene.settings.unit_meters;
    format!(
        "FBX {} ({kind}){by}: one of its units is {unit} m, made 1 here, and its axes are turned to Y up, right-handed",
        data.version
    )
}

/// The `.fbx` `bytes` as a `.glb`, the pictures it does not keep read through `open` by their file names beside it.
pub fn to_glb(bytes: &[u8], open: &mut Open) -> Result<FromFbx> {
    if bytes.len() as u64 > MAX_FBX_BYTES {
        return fail(format!(
            "the file is larger than {} MiB",
            MAX_FBX_BYTES / 1024 / 1024
        ));
    }
    let scene = ufbx::load_memory(bytes, options())
        .map_err(|e| FormatError::invalid(format!("FBX model: {}", e.description)))?;
    if scene.nodes.len() > MAX_NODES {
        return fail(format!(
            "{} nodes; the limit is {MAX_NODES}",
            scene.nodes.len()
        ));
    }
    let mut pack = Pack::default();
    let mut pictures = Pictures {
        open,
        known: HashMap::new(),
        notes: vec![described(&scene)],
    };
    let skin_of = meshes(&scene, &mut pack, &mut pictures)?;
    // A glTF mesh's number: the meshes that draw nothing are not written.
    let mut mesh_at = Vec::with_capacity(pack.meshes.len());
    for mesh in &pack.meshes {
        let drawn = mesh_at.iter().flatten().count();
        mesh_at.push((!mesh.is_null()).then_some(drawn));
    }
    pack.meshes.retain(|m| !m.is_null());

    // A node keeps its number in the file, so a skin's joints and a clip's targets name it as they are.
    for node in scene.nodes.iter() {
        let (t, r, s) = (
            node.local_transform.translation,
            node.local_transform.rotation,
            node.local_transform.scale,
        );
        let mut made = json!({
            "translation": [f(t.x), f(t.y), f(t.z)],
            "rotation": [f(r.x), f(r.y), f(r.z), f(r.w)],
            "scale": [f(s.x), f(s.y), f(s.z)],
        });
        if !node.element.name.is_empty() {
            made["name"] = json!(shown(&node.element.name));
        }
        let children: Vec<u32> = node.children.iter().map(|c| c.element.typed_id).collect();
        if !children.is_empty() {
            made["children"] = json!(children);
        }
        if let Some(mesh) = &node.mesh {
            let of = mesh.element.typed_id as usize;
            if let Some(Some(at)) = mesh_at.get(of) {
                made["mesh"] = json!(at);
                if let Some(Some(skin)) = skin_of.get(of) {
                    made["skin"] = json!(skin);
                }
            }
        }
        pack.nodes.push(made);
    }
    animations(&scene, &mut pack)?;

    let mut notes = pictures.notes;
    for (count, what) in [
        (scene.cameras.len(), "cameras"),
        (scene.lights.len(), "lights"),
        (
            scene.nurbs_curves.len() + scene.nurbs_surfaces.len(),
            "NURBS shapes",
        ),
    ] {
        if count > 0 {
            notes.push(format!("{count} {what} of the file are left out"));
        }
    }
    let root = scene.root_node.element.typed_id as usize;
    Ok(FromFbx {
        glb: pack.finish(&[root], "Data Studio, from an .fbx")?,
        notes,
    })
}

#[cfg(test)]
#[path = "fbx_tests.rs"]
pub(crate) mod tests;
