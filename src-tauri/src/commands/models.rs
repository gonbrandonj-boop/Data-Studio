//! The model viewer's documents: a mesh, an animation or an effect opened by the client commands
//! ([`crate::commands::legacy_models`], [`crate::commands::legacy_stage`]), its frames, textures and poses. Read-only.
//! Models are converted once to three.js's right-handed space; mesh buffers go to the window as binary.

use std::sync::Arc;

use serde::Serialize;
use studio_formats::effect::{self, EffectMesh, EffectSummary, EntryLookup, ThreeDeFile};
use studio_formats::model::{self, Animation, PreviewMesh, PreviewModel, anim};
use studio_formats::texture::codec::decode_level;
use studio_formats::texture::ktx2::level_size;
use tauri::State;
use tauri::ipc::Response;

use crate::commands::legacy_stage::kept::{Kept, Key};
use crate::commands::textures::load;
use crate::error::{CommandError, CommandResult};
use crate::state::{AppState, OpenArchive};

/// What an open file decoded to.
pub enum Decoded {
    Model(Box<PreviewModel>),
    Animation(Box<Animation>),
    /// A 3DE also keeps its file, so frames are evaluated at any clock as the client evaluates them.
    Effect {
        summary: Box<EffectSummary>,
        mesh: Option<Box<EffectMesh>>,
        file: Option<Box<ThreeDeFile>>,
    },
}

pub struct ModelDoc {
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub decoded: Decoded,
    /// Resolved texture / effect-mesh references, by the index the UI uses.
    pub textures: Vec<Option<Located>>,
    pub meshes: Vec<Option<Located>>,
    /// The alpha byte per mesh of a table row's parts; empty for a file opened by itself.
    pub alphas: Vec<u8>,
    /// Put together from a table row's parts ([`crate::commands::legacy_stage`]): never the document of `entry` alone.
    pub look: bool,
}

/// An archive entry a reference resolves to.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Located {
    pub archive_id: u64,
    pub entry: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshSummary {
    pub name: String,
    pub vertices: usize,
    pub triangles: usize,
    pub texture: Option<usize>,
    pub skinned: bool,
    pub colors: bool,
    /// Drawn without light (a cloak's cloth).
    pub unlit: bool,
    /// The alpha byte its table draws it with ([`ModelDoc::alphas`]).
    pub alpha: Option<u8>,
    /// A dungeon's lightmap for this mesh: `World\Dungeon\<base>\<base>_L<n>`.
    pub lightmap: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefView {
    pub name: String,
    pub path: Option<String>,
    pub problem: Option<String>,
    pub resolved: Option<Located>,
    /// The resolved entry's display name.
    pub entry_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub model_id: u64,
    pub archive_id: u64,
    pub entry: usize,
    pub title: String,
    pub schema_id: String,
    pub layout: String,
    /// "model", "animation" or "effect".
    pub view: String,
    /// The model kind or effect kind.
    pub kind: String,
    pub meshes: Vec<MeshSummary>,
    pub textures: Vec<RefView>,
    /// Effect meshes (EFT) referenced by records.
    pub mesh_refs: Vec<RefView>,
    pub bounds: Option<([f32; 3], [f32; 3])>,
    pub cull_back_faces: Option<bool>,
    pub morph: Option<model::MorphInfo>,
    pub animation: Option<AnimationSummary>,
    pub effect: Option<EffectSummary>,
    /// A 3DE effect mesh's keyframes (the mesh is mesh 0).
    pub effect_frames: Option<Vec<i32>>,
    pub joints: usize,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationSummary {
    pub fps: f32,
    pub duration_seconds: f32,
    pub first_frame: i32,
    pub last_frame: u32,
    pub key_offset: u32,
    pub bones: usize,
    pub rotation_keys: usize,
    pub translation_keys: usize,
}

fn model_kind(m: &PreviewModel) -> String {
    format!("{:?}", m.kind)
}

fn lookup_view(
    name: String,
    lookup: Option<&EntryLookup>,
    resolved: Option<Located>,
    entry_name: Option<String>,
) -> RefView {
    RefView {
        path: lookup.map(|l| l.path.clone()),
        problem: lookup.and_then(|l| l.refused.map(str::to_owned)),
        entry_name,
        resolved,
        name,
    }
}

fn info(id: u64, d: &ModelDoc) -> ModelInfo {
    let mut out = ModelInfo {
        model_id: id,
        archive_id: d.archive_id,
        entry: d.entry,
        title: d.title.clone(),
        schema_id: String::new(),
        layout: String::new(),
        view: String::new(),
        kind: String::new(),
        meshes: Vec::new(),
        textures: Vec::new(),
        mesh_refs: Vec::new(),
        bounds: None,
        cull_back_faces: None,
        morph: None,
        animation: None,
        effect: None,
        effect_frames: None,
        joints: 0,
        notes: Vec::new(),
    };
    match &d.decoded {
        Decoded::Model(m) => {
            out.view = "model".into();
            out.kind = model_kind(m);
            out.meshes = m
                .meshes
                .iter()
                .enumerate()
                .map(|(i, x)| MeshSummary {
                    name: x.name.clone(),
                    vertices: x.positions.len() / 3,
                    triangles: x.indices.len() / 3,
                    texture: x.texture,
                    skinned: x.skin.is_some(),
                    colors: !x.colors.is_empty(),
                    unlit: x.unlit,
                    alpha: d.alphas.get(i).copied(),
                    lightmap: x.lightmap,
                })
                .collect();
            out.bounds = Some((m.bounds_min, m.bounds_max));
            out.cull_back_faces = m.cull_back_faces;
            out.morph = m.morph;
            out.joints = m.skeleton.as_ref().map_or(0, |s| s.joints.len());
            out.notes = m.notes.clone();
        }
        Decoded::Animation(a) => {
            out.view = "animation".into();
            out.kind = "Animation".into();
            out.joints = a.tracks.len();
            out.animation = Some(AnimationSummary {
                fps: a.fps,
                duration_seconds: a.duration_seconds,
                first_frame: a.first_frame,
                last_frame: a.last_frame,
                key_offset: a.key_offset,
                bones: a.tracks.len(),
                rotation_keys: a.tracks.iter().map(|t| t.rotations.len()).sum(),
                translation_keys: a.tracks.iter().map(|t| t.translations.len()).sum(),
            });
        }
        Decoded::Effect { summary, mesh, .. } => {
            out.view = "effect".into();
            out.kind = match summary.as_ref() {
                EffectSummary::Effect(_) => "Effect (EFT)",
                EffectSummary::ThreeDe(_) => "Effect mesh (3DE)",
                EffectSummary::Seff(_) => "Effect set (SEFF)",
            }
            .into();
            if let Some(m) = mesh {
                out.meshes = vec![MeshSummary {
                    name: "3DE".into(),
                    vertices: m.vertex_count,
                    triangles: m.triangle_count,
                    texture: None,
                    skinned: false,
                    colors: false,
                    unlit: false,
                    alpha: None,
                    lightmap: None,
                }];
                out.bounds = m.bounds.as_ref().map(|b| (b.min, b.max));
                out.effect_frames = Some(m.frames.iter().map(|f| f.keyframe).collect());
            }
            out.effect = Some((**summary).clone());
        }
    }
    out
}

/// What the viewer shows of `d`, opened as `id`; `name` names an entry of its archive. The caller gives the file's type
/// and layout.
pub(crate) fn model_info(id: u64, d: &ModelDoc, name: &dyn Fn(usize) -> String) -> ModelInfo {
    let mut out = info(id, d);
    (out.textures, out.mesh_refs) = refs_for(d, name);
    out
}

fn refs_for(d: &ModelDoc, name: &dyn Fn(usize) -> String) -> (Vec<RefView>, Vec<RefView>) {
    let named = |at: &Option<Located>| at.map(|l| name(l.entry));
    match &d.decoded {
        Decoded::Model(m) => (
            m.textures
                .iter()
                .zip(&d.textures)
                .map(|(t, r)| RefView {
                    name: t.name.clone(),
                    path: t.path.clone(),
                    problem: t.problem.clone(),
                    entry_name: named(r),
                    resolved: *r,
                })
                .collect(),
            Vec::new(),
        ),
        Decoded::Effect { summary, .. } => match summary.as_ref() {
            EffectSummary::Effect(e) => (
                e.textures
                    .iter()
                    .zip(&d.textures)
                    .map(|(t, r)| lookup_view(t.name.text.clone(), Some(&t.lookup), *r, named(r)))
                    .collect(),
                e.meshes
                    .iter()
                    .zip(&d.meshes)
                    .map(|(m, r)| lookup_view(m.name.text.clone(), Some(&m.lookup), *r, named(r)))
                    .collect(),
            ),
            EffectSummary::Seff(s) => (
                s.textures
                    .iter()
                    .zip(&d.textures)
                    .map(|(t, r)| lookup_view(t.name.clone(), t.lookup.as_ref(), *r, named(r)))
                    .collect(),
                Vec::new(),
            ),
            EffectSummary::ThreeDe(_) => (Vec::new(), Vec::new()),
        },
        Decoded::Animation(_) => (Vec::new(), Vec::new()),
    }
}

pub(crate) fn read_bytes(
    archive: &OpenArchive,
    entry: usize,
    staged: Option<std::path::PathBuf>,
) -> CommandResult<Vec<u8>> {
    Ok(match staged {
        Some(p) => std::fs::read(&p)
            .map_err(|e| CommandError::new("io", format!("{}: {e}", p.display())))?,
        None => archive.pack.read_entry(entry)?,
    })
}

fn with_doc<T>(
    state: &AppState,
    id: u64,
    f: impl FnOnce(&ModelDoc) -> CommandResult<T>,
) -> CommandResult<T> {
    let docs = state.models();
    let d = docs
        .get(&id)
        .ok_or_else(|| CommandError::not_found(format!("model {id} is not open")))?;
    f(d)
}

/// Packs mesh buffers for the UI: header (u32 vertex count, u32 index count, u32 flags: 1 normals, 2 uvs, 4 colours,
/// 8 lightmap uvs), then f32 positions (xyz), f32 normals (xyz), f32 uvs (uv), u32 colours (0xAARRGGBB), f32 lightmap
/// uvs (uv, a dungeon's only), u32 indices. Non-finite positions (shipped NaN data the client cannot draw) become 0 and
/// their triangles are dropped; non-finite normals and uvs become 0.
fn pack(
    positions: &[f32],
    normals: &[f32],
    uvs: &[f32],
    colors: &[u32],
    lightmap_uvs: &[f32],
    indices: &[u32],
) -> Vec<u8> {
    let v = positions.len() / 3;
    let bad: Vec<bool> = positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| !p.iter().all(|x| x.is_finite()))
        .collect();
    let kept: Vec<u32> = indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| t.iter().all(|&i| (i as usize) < v && !bad[i as usize]))
        .flatten()
        .copied()
        .collect();
    let has_n = normals.len() == v * 3;
    let has_uv = uvs.len() == v * 2;
    let has_c = colors.len() == v;
    let has_lightmap = !lightmap_uvs.is_empty() && lightmap_uvs.len() == v * 2;
    let flags = u32::from(has_n)
        | (u32::from(has_uv) << 1)
        | (u32::from(has_c) << 2)
        | (u32::from(has_lightmap) << 3);
    let mut out = Vec::with_capacity(12 + v * 44 + kept.len() * 4);
    for w in [v as u32, kept.len() as u32, flags] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
    for x in positions.iter().take(v * 3) {
        out.extend_from_slice(&finite(*x).to_le_bytes());
    }
    if has_n {
        for x in normals {
            out.extend_from_slice(&finite(*x).to_le_bytes());
        }
    }
    if has_uv {
        for x in uvs {
            out.extend_from_slice(&finite(*x).to_le_bytes());
        }
    }
    if has_c {
        for c in colors {
            out.extend_from_slice(&c.to_le_bytes());
        }
    }
    if has_lightmap {
        for x in lightmap_uvs {
            out.extend_from_slice(&finite(*x).to_le_bytes());
        }
    }
    for i in kept {
        out.extend_from_slice(&i.to_le_bytes());
    }
    out
}

fn pack_mesh(x: &PreviewMesh) -> Vec<u8> {
    pack(
        &x.positions,
        &x.normals,
        &x.uvs,
        &x.colors,
        &x.lightmap_uvs,
        &x.indices,
    )
}

/// Every mesh of the document, packed as: u32 mesh count, then per mesh u32 byte length and its buffers (see [`pack`]).
/// `clock` evaluates a 3DE at a mesh clock in keyframe units, as the game does (positions mirrored on Z; the game draws
/// 3DE double-sided, so winding does not matter). Without it, the document as decoded.
#[tauri::command]
pub async fn model_frame(
    state: State<'_, AppState>,
    model_id: u64,
    clock: Option<f32>,
) -> CommandResult<Response> {
    let meshes = with_doc(&state, model_id, |d| match &d.decoded {
        Decoded::Model(m) => Ok(m.meshes.iter().map(pack_mesh).collect::<Vec<_>>()),
        Decoded::Effect {
            mesh: Some(m),
            file,
            ..
        } => {
            let indices: Vec<u32> = m.indices.iter().map(|&i| u32::from(i)).collect();
            let (positions, uvs): (Vec<f32>, Vec<f32>) = match (clock, file) {
                (Some(c), Some(f)) => {
                    let v = effect::three_de::evaluate(f, c, 1.0);
                    (
                        v.iter().flat_map(|p| p.position).collect(),
                        v.iter().flat_map(|p| [p.u, p.v]).collect(),
                    )
                }
                _ => (m.positions.clone(), m.uvs.clone()),
            };
            let mirrored: Vec<f32> = positions
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], -p[2]])
                .collect();
            Ok(vec![pack(&mirrored, &[], &uvs, &[], &[], &indices)])
        }
        _ => Err(CommandError::new("invalid_input", "this entry has no mesh")),
    })?;
    let mut out = Vec::with_capacity(4 + meshes.iter().map(|m| m.len() + 4).sum::<usize>());
    out.extend_from_slice(&(meshes.len() as u32).to_le_bytes());
    for m in meshes {
        out.extend_from_slice(&(m.len() as u32).to_le_bytes());
        out.extend_from_slice(&m);
    }
    Ok(Response::new(out))
}

/// A referenced texture's level 0 for the viewer: u32 width, u32 height, u32 has-alpha (some texel below 255), then
/// RGBA. `slot` is an index into the model's (or effect's) texture references.
#[tauri::command]
pub async fn model_texture(
    state: State<'_, AppState>,
    model_id: u64,
    slot: usize,
) -> CommandResult<Response> {
    texture_level(&state, model_id, slot)
        .await
        .map(Response::new)
}

pub(crate) fn texture_bytes(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let alpha = rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
    let mut out = Vec::with_capacity(12 + rgba.len());
    for v in [width, height, u32::from(alpha)] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(rgba);
    out
}

/// [`model_texture`] on the app state.
pub(crate) async fn texture_level(
    state: &AppState,
    model_id: u64,
    slot: usize,
) -> CommandResult<Vec<u8>> {
    located_level(state, texture_located(state, model_id, slot)?).await
}

/// Where the picture `slot` of the open model `model_id` is in its client.
pub(crate) fn texture_located(
    state: &AppState,
    model_id: u64,
    slot: usize,
) -> CommandResult<Located> {
    with_doc(state, model_id, |d| {
        d.textures
            .get(slot)
            .copied()
            .flatten()
            .ok_or_else(|| CommandError::not_found("this texture is not in this client"))
    })
}

/// Level 0 of the texture at `located`, its staged replacement when there is one.
pub(crate) async fn located_level(state: &AppState, located: Located) -> CommandResult<Vec<u8>> {
    let archive = state.archive(located.archive_id)?;
    // A picture being painted is drawn as its document has it, by every view that wears it.
    if let Some((w, h, rgba)) =
        crate::legacy::paint_doc::shown(state, &archive, located.archive_id, located.entry)
    {
        return Ok(texture_bytes(w, h, &rgba));
    }
    let staged = state.staged_replacement(located.archive_id, located.entry);
    // A body's textures are asked again at each look of a pick: each is decoded once while the client is the same.
    let key = Key::of(
        state,
        &archive,
        located.archive_id,
        located.entry,
        String::new(),
    );
    if let Some(kept) = key.as_ref().and_then(|k| TEXTURES.get(k)) {
        return Ok(Vec::clone(&kept));
    }
    let level = tauri::async_runtime::spawn_blocking(move || -> CommandResult<Vec<u8>> {
        let bytes = read_bytes(&archive, located.entry, staged)?;
        let name = archive.pack.display_name(located.entry);
        let (_, t) = load(&bytes, &name)?;
        let (w, h) = level_size(t.width, t.height, 0);
        let rgba = decode_level(
            t.format,
            w,
            h,
            t.levels
                .first()
                .ok_or_else(|| CommandError::new("invalid_data", "texture has no levels"))?,
        )?;
        Ok(texture_bytes(w, h, &rgba))
    })
    .await
    .map_err(|e| CommandError::new("internal", format!("texture task failed: {e}")))??;
    if let Some(key) = key {
        TEXTURES.keep(key, Arc::new(level.clone()));
    }
    Ok(level)
}

/// Decoded textures kept: a few bodies' worth.
static TEXTURES: Kept<Vec<u8>> = Kept::new(48);

/// An animation's skeleton at `seconds` (sampled as the client samples, 30 frames a second, mirrored to right-handed):
/// u32 joint count, then i32 parent per joint (-1 for a root), then f32 xyz of each joint's global position.
#[tauri::command]
pub async fn model_pose(
    state: State<'_, AppState>,
    model_id: u64,
    seconds: f32,
) -> CommandResult<Response> {
    with_doc(&state, model_id, |d| {
        let Decoded::Animation(a) = &d.decoded else {
            return Err(CommandError::new(
                "invalid_input",
                "this entry is not an animation",
            ));
        };
        let mut pose = anim::sample(a, seconds);
        anim::mirror_pose(&mut pose);
        let n = pose.joints.len();
        let mut out = Vec::with_capacity(4 + n * 16);
        out.extend_from_slice(&(n as u32).to_le_bytes());
        for i in 0..n {
            let parent = a
                .tracks
                .get(i)
                .and_then(|t| t.parent)
                .map_or(-1i32, |p| p as i32);
            out.extend_from_slice(&parent.to_le_bytes());
        }
        for j in &pose.joints {
            // Row vectors: the translation is the fourth row.
            for k in [12usize, 13, 14] {
                let x = j.global[k];
                out.extend_from_slice(&(if x.is_finite() { x } else { 0.0 }).to_le_bytes());
            }
        }
        Ok(Response::new(out))
    })
}

#[tauri::command]
pub fn model_close(state: State<'_, AppState>, model_id: u64) -> CommandResult<()> {
    state.models().remove(&model_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use studio_formats::model::{ModelKind, Space};

    use super::*;

    /// A .3DO as `decode_preview` leaves it: one mesh, no texture named.
    fn attachment_mesh() -> PreviewModel {
        PreviewModel {
            kind: ModelKind::AttachmentMesh,
            space: Space::RightHanded,
            meshes: vec![PreviewMesh {
                name: "mesh".to_owned(),
                positions: vec![0.0; 9],
                normals: Vec::new(),
                uvs: vec![0.0; 6],
                colors: Vec::new(),
                lightmap_uvs: Vec::new(),
                lightmap: None,
                unlit: false,
                indices: vec![0, 1, 2],
                texture: None,
                skin: None,
            }],
            skeleton: None,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            textures: Vec::new(),
            cull_back_faces: Some(false),
            morph: None,
            vertex_animation: None,
            notes: Vec::new(),
        }
    }

    fn words(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// Read by `parseMesh` (api.ts): only a dungeon's mesh has the lightmap's UVs, after the colours.
    #[test]
    fn a_dungeon_frame_carries_the_lightmap_uvs_and_other_models_keep_their_bytes() {
        let mut mesh = attachment_mesh().meshes.remove(0);
        mesh.colors = vec![7, 8, 9];
        let mut plain = words(&[3, 3, 2 | 4]);
        plain.extend([0; 15 * 4]);
        plain.extend(words(&[7, 8, 9, 0, 1, 2]));
        assert_eq!(pack_mesh(&mesh), plain);

        mesh.lightmap_uvs = vec![0.5, 1.0, 0.0, f32::NAN, 0.25, 2.0];
        let mut lit = words(&[3, 3, 2 | 4 | 8]);
        lit.extend([0; 15 * 4]);
        lit.extend(words(&[7, 8, 9]));
        lit.extend(words(&[0.5f32, 1.0, 0.0, 0.0, 0.25, 2.0].map(f32::to_bits)));
        lit.extend(words(&[0, 1, 2]));
        assert_eq!(pack_mesh(&mesh), lit);
    }
}
