//! A .glb back in the old client's own formats: its meshes as `.3DC` or `.3DO`, its pictures as `.DDS`, its clips as
//! `.ANI`, and what those cannot hold, by name. The file comes from a stranger: only [`decode`] reads it, with the
//! client's own limits, and nothing outside it is opened.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::Value;

use super::read::{Document, at, fail, index, items, list, nth, read_glb, text};
use super::write::{apart, check_pose};
use super::{CLIP_NAMES, GlbClip, GlbKind, GlbModel, GlbPart, MAX_ENTITY_PARTS, decode, preview};
use crate::error::Result;
#[cfg(test)]
use crate::legacy::{Reader, read as read_mesh};
use crate::legacy::{ani, ani_write, mesh_write};
use crate::model::anim::{Animation, Track, sample_frame};
use crate::model::assemble::bones_used;
use crate::model::atlas;
use crate::model::math::{lerp3, slerp};
use crate::model::texture_ref::EmbeddedImage;
use crate::model::{Joint, PreviewMesh, Skeleton, Skin};
use crate::texture::import::{Image, Stored, read_image};
use crate::texture::legacy_write::{Form, Own, Written, level0, write, write_form, write_new};

/// The most vertices a mesh's 16-bit triangles can name.
const MAX_VERTICES: usize = 65_535;
/// The most triangles the old readers take in one mesh.
const MAX_TRIANGLES: usize = 200_000;
/// How far apart two inverse binds of one bone may be and still be one.
const SAME_BIND: f32 = 1e-4;
/// How far a key may be from the blend of its neighbours and still be left out: a hundredth of what a bone may be off.
const SAME_KEY: f32 = 1e-5;
/// How far a bone of a worn part may rest from where its body has it, unseen.
const SAME_STAND: f32 = 0.01;
/// The most frames between two keys written.
const SPAN: usize = 64;
/// The most frames of a clip that are compared with the .glb's, spread over it.
const CHECKED: usize = 1000;
/// How much of a name from the file is shown.
const NAME: usize = 60;

/// One mesh of the old client, and the picture it is drawn with.
pub struct Part {
    /// The .glb's materials in it, by name.
    pub materials: String,
    /// A `.3DC` with three weights (444), or a `.3DO` for an item.
    pub mesh: Vec<u8>,
    /// How many bones a clip must move for it.
    pub bones: usize,
    /// Whether the .glb cuts out its clear pixels.
    pub cuts_out: bool,
    image: Arc<EmbeddedImage>,
}

impl Part {
    /// Whether its picture is white and whole, as a mesh without one is exported.
    pub fn is_white(&self) -> bool {
        self.image.rgba.iter().all(|v| *v == 255)
    }

    /// Its pixels for a row that cuts out clear ones (`cuts`) or does not.
    fn pixels(&self, cuts: bool) -> Vec<u8> {
        let mut rgba = self.image.rgba.clone();
        if cuts && !self.cuts_out {
            rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        }
        rgba
    }

    /// Whether `other` draws as its picture does.
    pub fn shows(&self, other: &EmbeddedImage, cuts: bool) -> bool {
        (other.width, other.height) == (self.image.width, self.image.height)
            && same_look(&other.rgba, &self.pixels(cuts), cuts)
    }
}

/// What a .glb gives an old client.
pub struct Original {
    pub parts: Vec<Part>,
    /// For a whole model only those with a place in the game ([`CLIP_NAMES`]).
    pub clips: Vec<GlbClip>,
    /// The file's bones at rest; none for an item.
    pub bones: Vec<Track>,
    /// What the old formats do not hold, each in words.
    pub lost: Vec<String>,
    /// An item's meshes had several pictures: they were packed into one, and the UVs of its one mesh are places in
    /// that packed picture and in no other.
    pub packed: bool,
}

/// A name of the file, short enough to show.
fn short(name: &str) -> String {
    match name.char_indices().nth(NAME) {
        Some((at, _)) => format!("{}...", &name[..at]),
        None => name.to_owned(),
    }
}

/// The .glb `bytes` as `parts` meshes and its clips; without a number, as many as it draws. Meshes past that number are
/// put together when they share one picture, and refused by their materials' names when they do not: a row draws a mesh
/// with one picture. `body`: the idle clip of the body a worn part goes on, which its bones must fit.
pub fn read(
    bytes: &[u8],
    kind: GlbKind,
    wanted: Option<usize>,
    body: Option<&Animation>,
) -> Result<Original> {
    let made = decode(bytes, kind)?;
    body.map_or(Ok(()), |idle| made.check_worn(idle))?;
    let doc = read_glb(bytes)?;
    let mut lost = losses(&doc, kind)?;
    lost.extend(made.parts.iter().filter(|p| p.against).map(|p| {
        format!(
            "In {}: the side its triangles face, which is not the side of its normals: the normals were followed",
            p.mesh.name
        )
    }));
    lost.extend(body.and_then(|idle| stands_elsewhere(&made, idle)));
    let mut clips = made.clips;
    if matches!(kind, GlbKind::Entity | GlbKind::Clip) {
        lost.extend(clips.iter().filter(|c| !c.whole).map(|c| {
            format!(
                "The clip \"{}\": what it does between whole frames (30 a second), and jumps without a blend",
                short(&c.name)
            )
        }));
    }
    if kind == GlbKind::Entity {
        let dropped = clips.extract_if(.., |c| !CLIP_NAMES.contains(&c.name.as_str()));
        lost.extend(dropped.map(|c| {
            format!(
                "The clip \"{}\": the game plays only {}",
                short(&c.name),
                CLIP_NAMES.join(", ")
            )
        }));
    }
    let mut parts = made.parts;
    let mut packed = false;
    if kind == GlbKind::Item && parts.len() > 1 {
        let (one, notes, moved) = one_item(parts)?;
        lost.extend(notes);
        parts = vec![one];
        packed = moved;
    }
    let parts = match kind {
        GlbKind::Clip => Vec::new(),
        _ => (together(parts, wanted)?.into_iter())
            .map(|p| written_part(p, kind))
            .collect::<Result<_>>()?,
    };
    Ok(Original {
        parts,
        clips,
        bones: made.bones,
        lost,
        packed,
    })
}

/// Where the bones of a worn part rest otherwise than the body they go on stands: the game only asks for the same parents
/// and scale, so the mesh is drawn as far off.
fn stands_elsewhere(made: &GlbModel, idle: &Animation) -> Option<String> {
    let followed: HashSet<u16> = made.parts.iter().flat_map(|p| used(&p.mesh)).collect();
    let (is, body) = (sample_frame(&made.idle(), 0.0), sample_frame(idle, 0.0));
    let off = |b: &usize| {
        let pair = is.joints[*b].global.iter().zip(&body.joints[*b].global);
        followed.contains(&(*b as u16)) && pair.into_iter().any(|p| apart(p) > SAME_STAND)
    };
    let off: Vec<usize> = (0..is.joints.len().min(body.joints.len()))
        .filter(off)
        .collect();
    let more = match off.len() {
        0 => return None,
        1 => " stands".to_owned(),
        n => format!(" and {} more stand", n - 1),
    };
    Some(format!(
        "How the .glb rests: bone{}{more} elsewhere than in the character's idle clip, so the mesh may be drawn \
         out of its place",
        off[0]
    ))
}

/// An item's primitives as its one mesh (a `.3DO` holds one, drawn with the one picture its row names): their pictures
/// packed into one ([`atlas::pack`]) and their UVs moved into it. Cut out when any part is, its opaque parts' pictures
/// then made wholly opaque. What packing lost, in words, and whether there were several pictures, so that the UVs
/// were moved (one picture alone is kept as it is, with its UVs).
fn one_item(parts: Vec<GlbPart>) -> Result<(GlbPart, Vec<String>, bool)> {
    let cuts_out = parts.iter().any(|p| p.alpha == 0);
    let opaque = |part: &GlbPart| -> Arc<EmbeddedImage> {
        if !cuts_out || part.alpha == 0 {
            return part.image.clone();
        }
        let mut rgba = part.image.rgba.clone();
        rgba.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p[3] = 255);
        Arc::new(EmbeddedImage {
            width: part.image.width,
            height: part.image.height,
            rgba,
        })
    };
    let images: Vec<Arc<EmbeddedImage>> = parts.iter().map(opaque).collect();
    let pieces: Vec<atlas::Piece> = (parts.iter().zip(&images))
        .map(|(part, image)| atlas::Piece {
            name: &part.mesh.name,
            uvs: &part.mesh.uvs,
            image,
        })
        .collect();
    let packed = atlas::pack(&pieces).map_err(|why| {
        crate::error::FormatError::invalid(format!(
            "The item's {} meshes cannot share one picture: {}",
            parts.len(),
            why.join("; ")
        ))
    })?;
    let mut out = parts.into_iter();
    let Some(mut one) = out.next() else {
        return fail("The .glb has no mesh");
    };
    let mut uvs = packed.uvs.into_iter();
    one.mesh.uvs = uvs.next().unwrap_or_default();
    for (mut part, moved) in out.zip(uvs) {
        part.mesh.uvs = moved;
        join(&mut one, part);
    }
    let (vertices, triangles) = (one.mesh.positions.len() / 3, one.mesh.indices.len() / 3);
    if vertices > MAX_VERTICES || triangles > MAX_TRIANGLES {
        return fail(format!(
            "The item's meshes together have {vertices} vertices and {triangles} triangles: a .3DO holds at most \
             {MAX_VERTICES} and {MAX_TRIANGLES}"
        ));
    }
    one.image = Arc::new(packed.image);
    one.alpha = if cuts_out { 0 } else { one.alpha };
    // The packer says so first whenever it packed; that first line is the caller's to word.
    let moved = !packed.notes.is_empty();
    Ok((one, packed.notes.into_iter().skip(1).collect(), moved))
}

/// `parts` as `wanted` of them, in order: while there are too many, one joins an earlier one it shares a picture with.
fn together(parts: Vec<GlbPart>, wanted: Option<usize>) -> Result<Vec<GlbPart>> {
    let count = parts.len();
    let wanted = wanted.unwrap_or(count.min(MAX_ENTITY_PARTS));
    let mut over = count.saturating_sub(wanted);
    let mut out: Vec<GlbPart> = Vec::new();
    for part in parts {
        let into = (out.iter_mut()).filter(|_| over > 0).find(|o| {
            (Arc::ptr_eq(&o.image, &part.image) || o.image == part.image) && fits(o, &part)
        });
        match into {
            Some(into) => {
                join(into, part);
                over -= 1;
            }
            None => out.push(part),
        }
    }
    if out.len() == wanted {
        return Ok(out);
    }
    let names: Vec<_> = out.iter().take(12).map(|p| short(&p.material)).collect();
    let names = names.join(", ");
    let s = |n: usize| if n == 1 { "" } else { "s" };
    fail(match out.len() > wanted {
        true => format!(
            "The .glb draws {} meshes with their own pictures ({names}), and here there is a place for {wanted}. Meshes \
             are put together only when they share one picture, are cut out alike, stand on the same bones and have \
             no more than 65,535 vertices and 200,000 triangles.",
            out.len()
        ),
        false => format!(
            "The .glb draws {count} mesh{} ({names}), and the row draws {wanted} part{}.",
            if count == 1 { "" } else { "es" },
            s(wanted)
        ),
    })
}

/// Whether `b`'s mesh can join `a`'s: as opaque as it, few enough vertices and triangles, and the same inverse bind for every bone.
fn fits(a: &GlbPart, b: &GlbPart) -> bool {
    let vertices = (a.mesh.positions.len() + b.mesh.positions.len()) / 3;
    let triangles = (a.mesh.indices.len() + b.mesh.indices.len()) / 3;
    let both = &used(&a.mesh) & &used(&b.mesh);
    let bind = |part: &GlbPart, bone: u16| {
        (part.palette.joints.get(usize::from(bone))).map(|j| j.inverse_bind)
    };
    a.alpha == b.alpha
        && vertices <= MAX_VERTICES
        && triangles <= MAX_TRIANGLES
        && (both.iter()).all(|&bone| match (bind(a, bone), bind(b, bone)) {
            (Some(a), Some(b)) => a.iter().zip(&b).all(|p| apart(p) <= SAME_BIND),
            _ => false,
        })
}

/// The bones a mesh's vertices follow.
fn used(mesh: &PreviewMesh) -> HashSet<u16> {
    let followed = mesh
        .skin
        .iter()
        .flat_map(|s| s.joints.iter().zip(&s.weights));
    followed
        .filter(|(_, w)| **w > 0.0)
        .map(|(j, _)| *j)
        .collect()
}

/// Puts `part` behind the vertices of `into` ([`fits`]).
fn join(into: &mut GlbPart, part: GlbPart) {
    for bone in used(&part.mesh) {
        let bone = usize::from(bone);
        if let Some(from) = part.palette.joints.get(bone)
            && let Some(to) = into.palette.joints.get_mut(bone)
            && !used(&into.mesh).contains(&(bone as u16))
        {
            *to = from.clone();
        }
    }
    let first = (into.mesh.positions.len() / 3) as u32;
    let PreviewMesh {
        positions,
        normals,
        uvs,
        indices,
        skin,
        ..
    } = part.mesh;
    into.mesh.positions.extend(positions);
    into.mesh.normals.extend(normals);
    into.mesh.uvs.extend(uvs);
    into.mesh.indices.extend(indices.iter().map(|i| i + first));
    if let (Some(to), Some(Skin { joints, weights })) = (&mut into.mesh.skin, skin) {
        to.joints.extend(joints);
        to.weights.extend(weights);
    }
    if !into.material.contains(&part.material) {
        into.material = format!("{}, {}", into.material, part.material);
    }
}

fn written_part(part: GlbPart, kind: GlbKind) -> Result<Part> {
    let bones = part.mesh.skin.as_ref().map_or(0, bones_used);
    let mut joints: Vec<Joint> = part.palette.joints;
    joints.truncate(bones);
    let skinned = kind != GlbKind::Item;
    let model = preview(part.mesh, skinned.then_some(Skeleton { joints }));
    Ok(Part {
        materials: short(&part.material),
        mesh: match skinned {
            true => mesh_write::character(&model)?,
            false => mesh_write::item(&model, b"mesh")?,
        },
        bones,
        cuts_out: part.alpha == 0,
        image: part.image,
    })
}

/// `clip` as an `.ANI`: `ANI_V2` (`v2`), or the form without a signature. Its bones start as the clip the studio
/// exported had them, when that is still where the .glb has them, else as the .glb rests.
pub fn clip(clip: &GlbClip, v2: bool) -> Result<Vec<u8>> {
    let source = &clip.animation;
    let made = |mut animation: Animation| -> Result<Vec<u8>> {
        animation.key_offset = if v2 { 1 } else { 2 };
        let bytes = ani_write::write(&animation)?;
        let is = ani::read(&bytes)?;
        for frame in (0..=source.last_frame).step_by(source.last_frame as usize / CHECKED + 1) {
            let frame = frame as f32;
            // What the .glb's bones past the written ones do, no key of the clip says.
            let (made, wanted) = (sample_frame(&is, frame), sample_frame(source, frame));
            check_pose(&short(&clip.name), &wanted, &made)?;
        }
        Ok(bytes)
    };
    let starts = [own_start(clip), Some(source.clone())];
    let mut last = fail("The clip holds nothing");
    for start in starts.into_iter().flatten() {
        // Few keys, as the game's own clips have: without the signature the game blends between two frames only from keys
        // two or more frames apart. Every key, where few ones are not near enough.
        for few in [true, false] {
            let mut animation = start.clone();
            for track in &mut animation.tracks {
                thin(track, few, v2);
            }
            last = made(animation);
            if last.is_ok() {
                return last;
            }
        }
    }
    last
}

/// Leaves `track`, which has a key on every frame, only the keys (`few`) whose blend gives the others.
fn thin(track: &mut Track, few: bool, v2: bool) {
    if few {
        track.rotations = kept(&track.rotations, |a, b, t, is| {
            let made = slerp(a.rotation, b.rotation, t);
            // One turn has two signs.
            let sign = made
                .iter()
                .zip(&is.rotation)
                .map(|(a, b)| a * b)
                .sum::<f32>();
            let is = is.rotation.map(|x| x * sign.signum());
            made.iter().zip(&is).all(|p| apart(p) <= SAME_KEY)
        });
        track.translations = kept(&track.translations, |a, b, t, is| {
            let far = is.value.iter().fold(1.0, |far: f32, x| far.max(x.abs()));
            let made = lerp3(a.value, b.value, t);
            made.iter()
                .zip(&is.value)
                .all(|p| apart(p) <= SAME_KEY * far)
        });
    }
    if !v2 {
        end_again(&mut track.rotations, |k| &mut k.frame);
        end_again(&mut track.translations, |k| &mut k.frame);
    }
}

/// Without the signature the client starts from the key before the frame's when that is one frame away, and from the last
/// key's frame on it blends no more: one more key behind it, or the last frame would show the one before.
fn end_again<K: Copy>(keys: &mut Vec<K>, frame: impl Fn(&mut K) -> &mut i32) {
    if let [.., mut before, mut last] = keys[..]
        && *frame(&mut last) - *frame(&mut before) == 1
    {
        *frame(&mut last) += 1;
        keys.push(last);
    }
}

/// The keys of `all`, one a frame, without those that `near` finds on the way between two others; at most [`SPAN`]
/// frames are left to one blend, which bounds the work.
fn kept<K: Copy>(all: &[K], near: impl Fn(&K, &K, f32, &K) -> bool) -> Vec<K> {
    let mut out: Vec<K> = all.first().copied().into_iter().collect();
    let mut from = 0;
    while from + 1 < all.len() {
        let on_the_way = |to: &usize| {
            (from + 1..*to).all(|i| {
                let t = (i - from) as f32 / (to - from) as f32;
                near(&all[from], &all[*to], t, &all[i])
            })
        };
        let reach = all.len().min(from + SPAN + 1);
        from = (from + 2..reach)
            .take_while(on_the_way)
            .last()
            .unwrap_or(from + 1);
        out.push(all[from]);
    }
    out
}

/// `clip` over the bones it was exported with, in their own start poses.
fn own_start(clip: &GlbClip) -> Option<Animation> {
    let binds = clip.start.as_ref()?;
    let mut own = clip.animation.clone();
    let moved = |t: &Track| !t.rotations.is_empty() || !t.translations.is_empty();
    if own.tracks.get(binds.len()..)?.iter().any(moved) {
        return None;
    }
    own.tracks.truncate(binds.len());
    for (track, bind) in own.tracks.iter_mut().zip(binds) {
        track.bind = *bind;
    }
    Some(own)
}

/// The picture of a file of the client, for a .glb and to compare with.
pub fn embedded(bytes: &[u8], extension: &str) -> Result<EmbeddedImage> {
    let image = read_image(bytes, extension)?;
    Ok(EmbeddedImage {
        width: image.width,
        height: image.height,
        rgba: level0(&image)?,
    })
}

/// `part`'s picture for a row that cuts out clear pixels (`cuts`) or does not, in the place of `old`, the bytes of a file
/// with this extension: a DDS as DXT1 or DXT5, 32-bit where the old one is or the sides ask for it; any other kind as it
/// was. Without `old` (a new file), or with an empty one, the extension says the kind. Refused: an old file of no kind that is written
/// here, which may be no picture at all. `None`: `old` shows that picture already.
pub fn picture(
    part: &Part,
    cuts: bool,
    old: Option<&[u8]>,
    extension: &str,
) -> Result<Option<Written>> {
    let new = old.is_none();
    let old = old.unwrap_or_default();
    if embedded(old, extension).is_ok_and(|old| part.shows(&old, cuts)) {
        return Ok(None);
    }
    let EmbeddedImage { width, height, .. } = *part.image;
    let image = Image {
        width,
        height,
        stored: Stored::Rgba(vec![part.pixels(cuts)]),
        kind: String::new(),
    };
    let whole = width.is_multiple_of(4) && height.is_multiple_of(4);
    let kind = match old {
        [] => Own::from_extension(extension),
        _ => Own::of(old),
    };
    let mut made = match (kind, Form::of(old)) {
        (Some(Own::Dds), Some(Form::Dds32 | Form::Dds24)) => write_form(old, &image, Form::Dds32),
        (Some(Own::Dds), _) if !whole => write_form(&[], &image, Form::Dds32),
        (Some(Own::Dds), _) => write_new(Own::Dds, &image),
        (Some(kind @ (Own::Tga | Own::Bmp)), _) if old.is_empty() => write_new(kind, &image),
        _ if new => fail("only a .dds, .tga or .bmp is made as a new picture"),
        _ if old.is_empty() => {
            fail("the file there is empty, and only a .dds, .tga or .bmp is filled")
        }
        _ => write(old, &image),
    }?;
    made.notes.extend(stored_anew(old, &made.bytes));
    Ok(Some(made))
}

/// What a DDS in the place of another is stored as, where that is another way.
fn stored_anew(old: &[u8], new: &[u8]) -> Vec<String> {
    let smaller = |bytes: &[u8]| {
        let count = bytes.get(28..32)?.first_chunk().copied()?;
        Some(u32::from_le_bytes(count).saturating_sub(1))
    };
    if Own::of(old) != Some(Own::Dds) {
        return Vec::new();
    }
    let name = |bytes: &[u8]| Form::of(bytes).map_or("another kind of DDS", Form::name);
    let mut out = Vec::new();
    if name(old) != name(new) {
        out.push(format!("It is a {} now; it was {}.", name(new), name(old)));
    }
    if let (Some(was), Some(is)) = (smaller(old), smaller(new))
        && was != is
    {
        out.push(format!(
            "It holds {is} smaller sizes of itself for drawing from afar now; it had {was}."
        ));
    }
    out
}

/// Whether two pictures draw alike: a row that does not cut out draws no pixel's clearness.
fn same_look(a: &[u8], b: &[u8], cuts: bool) -> bool {
    a.len() == b.len()
        && (a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0))
            .all(|(a, b)| a[..3] == b[..3] && (!cuts || a[3] == b[3]))
}

/// What the file holds and the old formats do not: by material, by mesh, by clip.
fn losses(doc: &Document, kind: GlbKind) -> Result<Vec<String>> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    let nodes = list(&doc.gltf, "nodes");
    let meshes = nodes.iter().filter_map(|n| n.get("mesh"));
    if kind == GlbKind::Clip {
        if meshes.count() > 0 {
            out.push("Its meshes: a clip holds movement only".to_owned());
        }
    } else {
        for mesh in meshes {
            let i = index(mesh)?;
            let mesh = nth(at(&doc.gltf, "meshes")?, i)?;
            for (n, primitive) in items(at(mesh, "primitives")?).iter().enumerate() {
                if let Some(which) = primitive.get("material").map(index).transpose()?
                    && seen.insert(which)
                {
                    let material = nth(at(&doc.gltf, "materials")?, which)?;
                    out.extend(of_material(doc, which, material)?);
                }
                let name = mesh.get("name").map_or("", text);
                let name = match name {
                    "" => format!("mesh {i} primitive {n}"),
                    name => format!("mesh {i} \"{}\" primitive {n}", short(name)),
                };
                out.extend(of_primitive(doc, &name, primitive, kind)?);
            }
        }
    }
    let clips = list(&doc.gltf, "animations");
    if matches!(kind, GlbKind::Part | GlbKind::Item) {
        let names = clips
            .iter()
            .take(12)
            .map(|c| short(c.get("name").map_or("", text)));
        let names: Vec<_> = names.collect();
        if !names.is_empty() {
            out.push(format!(
                "Its clips ({}): the row draws a mesh only",
                names.join(", ")
            ));
        }
        return Ok(out);
    }
    Ok(out)
}

/// The maps and settings of a material that are not its base colour.
fn of_material(doc: &Document, which: usize, material: &Value) -> Result<Option<String>> {
    let has = |of: Option<&Value>, key: &str| of.is_some_and(|o| o.get(key).is_some());
    let pbr = material.get("pbrMetallicRoughness");
    let extensions = material.get("extensions").and_then(Value::as_object);
    let glows = list(material, "emissiveFactor")
        .iter()
        .any(|f| f.as_f64() > Some(0.0));
    let cutoff = material.get("alphaCutoff").map_or(Some(0.5), Value::as_f64);
    let cut = cutoff
        .filter(|c| *c > 0.01)
        .filter(|_| material.get("alphaMode").map(text) == Some("MASK"));
    let mut lost: Vec<String> = [
        (has(Some(material), "normalTexture"), "its normal map"),
        (
            has(pbr, "metallicRoughnessTexture"),
            "its metal and roughness map",
        ),
        (has(Some(material), "occlusionTexture"), "its shadow map"),
        (glows, "its glow (the colour stays in the picture)"),
        (
            ends(doc, pbr)?,
            "its picture's edges (the game repeats a picture)",
        ),
    ]
    .into_iter()
    .filter(|(there, _)| *there)
    .map(|(_, what)| what.to_owned())
    .collect();
    lost.extend(
        cut.map(|c| format!("its alpha cutoff {c:.2} (clearer pixels are cut out of the picture)")),
    );
    let others = extensions.into_iter().flat_map(|e| e.keys());
    let others = others.take(8);
    lost.extend(others.map(|k| format!("its \"{}\"", short(k))));
    let name = material.get("name").map_or("", text);
    Ok((!lost.is_empty())
        .then(|| format!("Material {which} \"{}\": {}", short(name), lost.join(", "))))
}

/// Whether the colour picture of `pbr` ends or turns round at its edges.
fn ends(doc: &Document, pbr: Option<&Value>) -> Result<bool> {
    const REPEAT: u64 = 10497;
    let Some(picture) = pbr.and_then(|p| p.get("baseColorTexture")) else {
        return Ok(false);
    };
    let texture = nth(at(&doc.gltf, "textures")?, index(at(picture, "index")?)?)?;
    let Some(sampler) = texture.get("sampler") else {
        return Ok(false);
    };
    let sampler = nth(at(&doc.gltf, "samplers")?, index(sampler)?)?;
    let other = |key| sampler.get(key).is_some_and(|w| w.as_u64() != Some(REPEAT));
    Ok(other("wrapS") || other("wrapT"))
}

/// The weights past three and the lists of a primitive the game has no place for.
fn of_primitive(
    doc: &Document,
    name: &str,
    primitive: &Value,
    kind: GlbKind,
) -> Result<Option<String>> {
    let attributes = at(primitive, "attributes")?;
    let has = |key: &str| attributes.get(key).is_some();
    let mut lost = Vec::new();
    if kind == GlbKind::Item {
        // It has no bones: the reader looks at no weights.
    } else if has("WEIGHTS_1") {
        lost.push("bones past the three strongest of a vertex".to_owned());
    } else if let Some(weights) = attributes.get("WEIGHTS_0") {
        let weights = doc.floats(index(weights)?, 4)?;
        let four = weights.as_chunks::<4>().0.iter();
        match four.filter(|w| w.iter().all(|w| *w > 0.0)).count() {
            0 => {}
            n => lost.push(format!("the weakest of four bones of {n} vertices")),
        }
    }
    for (there, what) in [
        (has("TEXCOORD_1"), "its second UVs"),
        (has("COLOR_0"), "its vertex colours"),
        (!list(primitive, "targets").is_empty(), "its shape keys"),
    ] {
        if there {
            lost.push(what.to_owned());
        }
    }
    Ok((!lost.is_empty()).then(|| format!("In {name}: {}", lost.join(", "))))
}

#[cfg(test)]
#[path = "to_original_tests.rs"]
mod tests;
