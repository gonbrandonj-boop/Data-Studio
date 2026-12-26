//! Models (MESH, CLTH, SMOD, VANI, DUNG) and animations (ANIM), decoded for a read-only 3D
//! preview. The studio never edits or writes models.
//!
//! Every decoder holds the file to the checks of the game's own reader for its kind
//! and, for the scene kinds, to what the scene loader does before it draws. A file the client refuses is refused with the
//! client's reason, word for word. One studio wording: a MESH kind other than 0 or 1, which each of
//! the client's two readers refuses as "not mine". Fields are read by name through the table layout ([`fields`]); no
//! slot or offset is hard-coded.
//!
//! The decoded data stays in the client's space: left-handed, Y up, row vectors (`v * M`), clockwise front faces,
//! models facing local -Z. [`to_right_handed`] converts a
//! model for three.js; [`math::mirror_matrix`] and [`anim::mirror_pose`] convert sampled poses.
//!
//! What a mesh carries is all the preview gets: a character mesh has no texture (MLT/ITM/MON tables pick it),
//! no bone names and no bone hierarchy (parents come only from a clip).

pub mod anim;
mod assemble;
pub mod atlas;
mod convert;
pub mod fbx;
pub mod fbx_host;
pub mod glb;
pub mod math;
pub mod obj;
pub mod skin;
pub mod texture_ref;

pub use anim::{
    Animation, JointPose, Pose, RotationKey, Track, TranslationKey, mirror_pose, sample,
    sample_frame,
};
pub use assemble::{AssemblyPart, HeldAt, assemble, assemble_held};
pub use convert::to_right_handed;
pub use skin::{SkinnedGeometry, skin_mesh};
pub use texture_ref::{TextureRef, asset_ref};

/// Which model a preview came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelKind {
    /// MESH kind 0: a .3DC skinned character, monster, NPC, mount or wing part.
    CharacterMesh,
    /// MESH kind 1: a .3DO weapon, shield, drop or missile.
    AttachmentMesh,
    /// CLTH: a cloak cloth mesh.
    ClothMesh,
    /// SMOD: a static building, shape, tree, grass or object model.
    StaticModel,
    /// VANI: a vertex-frame animated world model.
    MorphModel,
    /// DUNG: a dungeon octree.
    Dungeon,
}

/// The space a preview's numbers are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Space {
    /// The client's: left-handed, Y up, row vectors, clockwise front faces.
    Client,
    /// After [`to_right_handed`]: right-handed, Y up, Z mirrored, counter-clockwise front faces.
    RightHanded,
}

/// A decoded model, ready to upload as plain buffers.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewModel {
    pub kind: ModelKind,
    pub space: Space,
    pub meshes: Vec<PreviewMesh>,
    /// The mesh's palette (character meshes only).
    pub skeleton: Option<Skeleton>,
    /// The box of every finite position in the meshes' buffers (zeros when there is none). SMOD and DUNG buffers keep
    /// only indexed vertices, as the loader does; a MESH, CLTH or VANI buffer is the file's whole vertex list, which may
    /// hold vertices no triangle uses.
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    /// Textures the meshes name (scene kinds only); [`PreviewMesh::texture`] indexes this list.
    pub textures: Vec<TextureRef>,
    /// `Some(true)` when the client culls back faces for this kind, `Some(false)` when it draws both sides, `None` when
    /// the map's placement list decides (SMOD).
    pub cull_back_faces: Option<bool>,
    /// VANI frame timing and which frame the meshes show.
    pub morph: Option<MorphInfo>,
    /// .3DO vertex frames (only `Item\3DO\arrow.3DO` ships any).
    pub vertex_animation: Option<VertexAnimation>,
    /// What the preview shows differently from the game, and data quirks found.
    pub notes: Vec<String>,
}

/// One drawable mesh: flat buffers, three floats per position and normal, two per UV.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewMesh {
    pub name: String,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub uvs: Vec<f32>,
    /// Per-vertex D3DCOLOR `0xAARRGGBB` as stored (SMOD, VANI, DUNG; empty otherwise).
    pub colors: Vec<u32>,
    /// DUNG only: the second UV set (stage 1, the lightmap), two per vertex, NaN replaced by 0 as the loader does.
    pub lightmap_uvs: Vec<f32>,
    /// DUNG only: the mesh's lightmap index when the client uses it (`0 <= lightmap < lightmap_count`).
    pub lightmap: Option<u32>,
    /// A cloak's cloth: drawn as its texture is, without light (stage 0 SELECTARG1 texture).
    pub unlit: bool,
    /// A triangle list.
    pub indices: Vec<u32>,
    /// Index into [`PreviewModel::textures`]; `None` draws untextured.
    pub texture: Option<usize>,
    pub skin: Option<Skin>,
}

/// Four joints and four weights per vertex. The client skins with three (bytes 0..2 of `bones`, `weight`, `weight2`,
/// `weight3`); the fourth slot is joint 0 with weight 0. Weights are as stored: the client never
/// renormalises them, and NaN or 1.000003 weights ship.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skin {
    pub joints: Vec<u16>,
    pub weights: Vec<f32>,
}

/// A character mesh's palette: one inverse bind matrix per bone.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skeleton {
    pub joints: Vec<Joint>,
}

/// One palette bone. The mesh stores no names and no hierarchy, so `name` is the bone number and `parent` is `None`;
/// a clip's tracks give the parents.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    /// Row-major `_11.._44`, as stored.
    pub inverse_bind: [f32; 16],
}

/// VANI frame timing.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MorphInfo {
    pub frame_count: u32,
    pub frame_milliseconds: i32,
    /// The frame the meshes show.
    pub frame: u32,
}

/// .3DO vertex frames, played by [`sample_vertex_animation`].
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VertexAnimation {
    pub span: i32,
    pub frames: Vec<VertexFrame>,
}

/// One vertex frame: every vertex's position and normal.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VertexFrame {
    pub key: i32,
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
}

/// Recomputes [`PreviewModel::bounds_min`] / `bounds_max` from the finite positions of every mesh.
pub(crate) fn update_bounds(model: &mut PreviewModel) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for mesh in &model.meshes {
        for p in mesh.positions.as_chunks::<3>().0.iter() {
            if p.iter().all(|v| v.is_finite()) {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    if lo[0] > hi[0] {
        lo = [0.0; 3];
        hi = [0.0; 3];
    }
    model.bounds_min = lo;
    model.bounds_max = hi;
}
