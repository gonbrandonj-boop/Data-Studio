//! glTF 2.0 binary models (`.glb`), taken in place of a 3DC, 3DO or ANI.
//! A name that ends in `.glb` is read raw from the `GLB` folder beside the original one, into the client's space.

mod clip;
mod material;
mod mesh;
mod read;
mod skeleton;
#[cfg(test)]
mod tests;
pub mod to_original;
pub mod write;

pub use mesh::{MAX_TOTAL_TRIANGLES, MAX_TOTAL_VERTICES};
use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use self::material::Textures;
use self::mesh::{How, read_mesh};
use self::read::{at, fail, index, items, list, node_matrix, nth, read_glb, text, under};
use self::skeleton::{SkinBones, node_name, parents, read_skeleton, read_skin, rigid};
use super::anim::{Animation, FRAMES_PER_SECOND, Track};
use super::math::Mat4;
use super::texture_ref::EmbeddedImage;
use super::{ModelKind, PreviewMesh, PreviewModel, Skeleton, Space};
use crate::error::Result;

const MAX_JOINTS: usize = 256;
const MAX_PARTS: usize = 256;
const MAX_CLIPS: usize = 256;
/// What the game takes for one catalog model, its files and what they hold (`LoadEntityModelAt`).
pub const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;
/// A MON record's parts.
const MAX_ENTITY_PARTS: usize = 10;
const SCALE_TOLERANCE: f32 = 1e-4;
// The client's `sizeof` of what a file decodes to.
const MATRIX_BYTES: usize = 64;
const BONE_BYTES: usize = 184;
const ROTATION_KEY_BYTES: usize = 20;
const POSITION_KEY_BYTES: usize = 16;
const VERTEX_BYTES: usize = 48;
const INDEX_BYTES: usize = 2;

/// The clip each animation slot of a MON record plays.
pub const CLIP_NAMES: [&str; 9] = [
    "walk", "run", "attack1", "attack2", "attack3", "death", "idle", "hit", "fidget",
];

/// What a file is read for (`GlbDecodeOptions`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlbKind {
    /// A MON record's whole model: skinned meshes and named clips.
    Entity,
    /// A character's part over its skeleton, the nodes named `bone<N>`; its clips are not read.
    Part,
    /// A weapon or shield: one static primitive.
    Item,
    /// A map's static model: static primitives, each with its own picture (the importer packs them into one).
    Static,
    /// A character's clip: exactly one animation; its meshes are not read.
    Clip,
}

impl GlbKind {
    fn animations(self, gltf: &Value) -> &[Value] {
        match self {
            GlbKind::Entity | GlbKind::Clip => list(gltf, "animations"),
            GlbKind::Part | GlbKind::Item | GlbKind::Static => &[],
        }
    }
}

/// The file-wide totals.
#[derive(Default)]
struct Budget {
    vertices: usize,
    triangles: usize,
    bytes: usize,
    keys: usize,
}

impl Budget {
    /// Refuses `what` when `amount` more decoded bytes do not fit.
    fn check(&self, amount: usize, what: &str) -> Result<()> {
        if amount > MAX_DECODED_BYTES - self.bytes {
            return fail(format!(
                "GLB model: {what} exceeds the decoded size limit of {MAX_DECODED_BYTES} bytes (64 MiB)"
            ));
        }
        Ok(())
    }

    fn add(&mut self, amount: usize, what: &str) -> Result<()> {
        self.check(amount, what)?;
        self.bytes += amount;
        Ok(())
    }
}

/// One primitive and what it is drawn with.
pub struct GlbPart {
    pub mesh: PreviewMesh,
    /// One inverse bind per bone of the file.
    pub palette: Skeleton,
    pub image: Arc<EmbeddedImage>,
    /// As a table's alpha byte: 0 cuts out, 1 is opaque.
    pub alpha: u8,
    material: String,
    /// Its triangles faced against its normals, and were turned to agree with them.
    against: bool,
}

pub struct GlbClip {
    pub name: String,
    pub animation: Animation,
    /// The start pose each bone had in the client's own clip, as the studio's export keeps it: no other program reads it.
    start: Option<Vec<Mat4>>,
    /// Every key is on one of the game's frames, and none jumps.
    whole: bool,
}

pub struct GlbModel {
    pub parts: Vec<GlbPart>,
    /// The rest pose; empty for an item.
    pub bones: Vec<Track>,
    pub clips: Vec<GlbClip>,
}

/// A node's transform under all its parents'.
fn node_global(nodes: &Value, parent: &[Option<usize>], node: usize) -> Result<Mat4> {
    let mut global = node_matrix(nth(nodes, node)?)?;
    let (mut up, mut steps) = (parent[node], 0);
    while let Some(node) = up {
        steps += 1;
        if steps > parent.len() {
            return fail("GLB model: the node hierarchy has a cycle");
        }
        global = under(&global, &node_matrix(nth(nodes, node)?)?)?;
        up = parent[node];
    }
    Ok(global)
}

fn check_extensions(gltf: &Value, kind: GlbKind) -> Result<()> {
    // These change only primitives or images, which a clip's decode never reads.
    const MESH_ONLY: [&str; 5] = [
        "KHR_draco_mesh_compression",
        "KHR_mesh_quantization",
        "KHR_texture_basisu",
        "EXT_texture_webp",
        "EXT_texture_avif",
    ];
    for extension in list(gltf, "extensionsRequired") {
        let name = text(extension);
        if !(kind == GlbKind::Clip && MESH_ONLY.contains(&name)) {
            return fail(format!(
                "GLB model requires the glTF extension \"{name}\", which is not supported"
            ));
        }
    }
    Ok(())
}

/// Reads a file as `kind`.
pub fn decode(bytes: &[u8], kind: GlbKind) -> Result<GlbModel> {
    let doc = read_glb(bytes)?;
    check_extensions(&doc.gltf, kind)?;
    let animations = kind.animations(&doc.gltf);
    let count = animations.len();
    if kind == GlbKind::Clip && count != 1 {
        return fail(format!(
            "GLB model has {count} animations; a clip file holds exactly one animation"
        ));
    }
    if count > MAX_CLIPS {
        return fail(format!(
            "GLB model has {count} animations; the limit is {MAX_CLIPS}"
        ));
    }
    let mut budget = Budget::default();
    // A static file has no skeleton: its nodes only place its meshes.
    let skeleton = match kind {
        GlbKind::Item | GlbKind::Static => None,
        _ => Some(read_skeleton(&doc, kind, &mut budget)?),
    };
    let nodes = at(&doc.gltf, "nodes")?;
    let mut drawn = Vec::new();
    for (node, value) in items(nodes).iter().enumerate() {
        if let Some(mesh) = value.get("mesh").filter(|_| kind != GlbKind::Clip) {
            let i = index(mesh)?;
            let mesh = nth(at(&doc.gltf, "meshes")?, i)?;
            drawn.push((node, value, i, mesh, items(at(mesh, "primitives")?)));
        }
    }
    let mut parent = Vec::new();
    if skeleton.is_none() {
        parent = parents(nodes)?;
        let primitives: usize = drawn.iter().map(|(.., p)| p.len()).sum();
        if primitives > 1 && kind == GlbKind::Item {
            return fail(format!(
                "GLB model: an ITM model is one primitive; this file has {primitives}"
            ));
        }
    }

    let mut textures = Textures::new();
    let mut skins: HashMap<usize, Arc<SkinBones>> = HashMap::new();
    let mut parts = Vec::new();
    for (node, value, mesh_index, mesh, primitives) in drawn {
        let refuse = |why: &str| {
            let name = node_name(nodes, node);
            fail(format!("GLB model: {name} draws a mesh {why}"))
        };
        let skin = match (&skeleton, value.get("skin")) {
            (None, None) => Arc::new(rigid()),
            (None, Some(_)) => return refuse("with a skin; an ITM model is static"),
            (Some(_), None) => return refuse("without a skin"),
            (Some(bones), Some(skin)) => {
                let skin = index(skin)?;
                match skins.get(&skin) {
                    Some(known) => known.clone(),
                    None => {
                        let read = Arc::new(read_skin(&doc, bones, skin, &mut budget)?);
                        skins.insert(skin, read.clone());
                        read
                    }
                }
            }
        };
        let marked = mesh
            .get("extras")
            .and_then(|e| e.get("STUDIO_game_winding"));
        for (i, primitive) in primitives.iter().enumerate() {
            if parts.len() == MAX_PARTS {
                return fail(format!(
                    "GLB model has more than {MAX_PARTS} skinned primitives (the limit)"
                ));
            }
            let global = match skeleton {
                None => Some(node_global(nodes, &parent, node)?),
                Some(_) => None,
            };
            let how = How {
                label: &format!("mesh {mesh_index} primitive {i}"),
                global,
                player: kind != GlbKind::Entity,
                game_winding: marked == Some(&Value::Bool(true)),
            };
            let (mesh, against) = read_mesh(&doc, primitive, &skin, &how, &mut budget)?;
            let which = primitive.get("material").map(index).transpose()?;
            let material = textures.read(&doc, which, &mut budget)?;
            parts.push(GlbPart {
                mesh,
                palette: skin.palette.clone(),
                image: material.image,
                alpha: material.alpha,
                material: material.label,
                against,
            });
        }
    }
    if parts.is_empty() && kind != GlbKind::Clip {
        return fail(match skeleton {
            None => "GLB model has no mesh",
            Some(_) => "GLB model has no skinned mesh",
        });
    }

    let mut clips: Vec<GlbClip> = Vec::new();
    for (i, value) in animations.iter().enumerate() {
        let name = value.get("name").map_or("", text);
        if name.is_empty() && kind != GlbKind::Clip {
            return fail(format!("GLB model: animation {i} has no name"));
        }
        if clips.iter().any(|c| c.name == name) {
            return fail(format!("GLB model: two animations are named \"{name}\""));
        }
        if let Some(bones) = &skeleton {
            let (animation, whole) = clip::read_clip(&doc, bones, value, name, &mut budget)?;
            clips.push(GlbClip {
                name: name.to_owned(),
                animation,
                start: clip::start_poses(value),
                whole,
            });
        }
    }
    Ok(GlbModel {
        parts,
        bones: skeleton.map_or_else(Vec::new, |s| s.bones),
        clips,
    })
}

impl GlbModel {
    pub fn clip(&self, name: &str) -> Option<&GlbClip> {
        self.clips.iter().find(|c| c.name == name)
    }

    /// What the loader asks of a part a character wears: its own bones, and no vertex on one the idle clip does not
    /// have.
    pub fn check_worn(&self, idle: &Animation) -> Result<()> {
        check_skeleton(&self.bones, idle)?;
        let joints = self.parts.iter().filter_map(|p| p.mesh.skin.as_ref());
        let used = joints.flat_map(|s| &s.joints).max().map_or(0, |j| j + 1);
        let bones = idle.tracks.len();
        if usize::from(used) > bones {
            return fail(format!(
                "its vertices use {used} bones; character action 0 has {bones}"
            ));
        }
        Ok(())
    }

    /// The idle clip, else the first one, else the rest pose.
    pub fn idle(&self) -> Animation {
        match self.clip("idle").or(self.clips.first()) {
            Some(clip) => clip.animation.clone(),
            None => Animation {
                fps: FRAMES_PER_SECOND,
                duration_seconds: 0.0,
                first_frame: 0,
                last_frame: 0,
                key_offset: 1,
                tracks: self.bones.clone(),
            },
        }
    }
}

/// One mesh as a model, with bones as a `.3DC` and without as a `.3DO`.
fn preview(mesh: PreviewMesh, skeleton: Option<Skeleton>) -> PreviewModel {
    let skinned = skeleton.is_some();
    PreviewModel {
        kind: match skinned {
            true => ModelKind::CharacterMesh,
            false => ModelKind::AttachmentMesh,
        },
        space: Space::Client,
        meshes: vec![mesh],
        skeleton,
        bounds_min: [0.0; 3],
        bounds_max: [0.0; 3],
        textures: Vec::new(),
        cull_back_faces: Some(skinned),
        morph: None,
        vertex_animation: None,
        notes: Vec::new(),
    }
}

fn bone_name(bone: Option<usize>) -> String {
    bone.map_or_else(|| "none".to_owned(), |b| format!("bone{b}"))
}

/// The scale a bone plays at along an axis: a rotation key replaces its local bind's.
fn played_scale(bone: &Track, row: usize) -> f32 {
    if !bone.rotations.is_empty() {
        return 1.0;
    }
    let axis = &bone.local_bind[row * 4..row * 4 + 3];
    axis.iter().map(|x| x * x).sum::<f32>().sqrt()
}

/// A file's bones against the character's idle clip.
fn check_skeleton(bones: &[Track], idle: &Animation) -> Result<()> {
    for (i, bone) in bones.iter().enumerate() {
        let (name, parent) = (bone_name(Some(i)), bone_name(bone.parent));
        // A bone past the character's has a lower-numbered parent or none: the decoder keeps that rule for every bone.
        let Some(own) = idle.tracks.get(i) else {
            continue;
        };
        if bone.parent != own.parent {
            let own = bone_name(own.parent);
            return fail(format!(
                "{name}'s parent is {parent}; the character's is {own}"
            ));
        }
        for row in 0..3 {
            let (file, own) = (played_scale(bone, row), played_scale(own, row));
            if (file - own).abs() > 1e-3 || !(file - own).is_finite() {
                return fail(format!(
                    "{name} plays at scale {file}; the character's plays at {own}"
                ));
            }
        }
    }
    Ok(())
}
