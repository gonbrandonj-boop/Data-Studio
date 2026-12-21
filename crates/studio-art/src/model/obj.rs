//! Wavefront `.obj` models with their `.mtl` and pictures, taken as a `.glb` item is: each part a static mesh in the
//! client's space ([`super::glb`]'s conversion: Z turned over, triangles turned back, the picture's top row first).
//!
//! Read: `v`, `vt`, `vn`, `f` (polygons cut into triangles by their ears, negative indices from the end), `g`/`o` (a part each),
//! `usemtl`/`mtllib` with `Kd` and `map_Kd` (`Kd` tints the picture). Every other statement is passed over. A statement that is malformed is
//! refused with its line number. Every count is bounded before it is kept.

use std::collections::HashMap;
use std::io::{Cursor, ErrorKind};
use std::sync::Arc;

use serde_json::json;

use super::PreviewMesh;
use super::glb::pack::Pack;
use super::glb::{MAX_TOTAL_TRIANGLES, MAX_TOTAL_VERTICES};
use super::texture_ref::EmbeddedImage;
use crate::error::{FormatError, Result};
use crate::texture::codec::encode_png;

/// The largest `.obj` read.
pub const MAX_OBJ_BYTES: u64 = 128 * 1024 * 1024;
/// The largest `.mtl` or picture read beside it.
pub const MAX_SIDE_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// The most `v`, `vt` or `vn` statements of one file.
const MAX_ELEMENTS: usize = 4_000_000;
/// The most corners of one face.
const MAX_CORNERS: usize = 256;
/// The most parts (group and material pairs).
const MAX_PARTS: usize = 256;
/// The widest side of a picture, as a `.glb`'s base colour.
const MAX_SIDE: u32 = 2048;

/// One group drawn with one material.
pub struct ObjPart {
    /// `group` or `group/material`.
    pub name: String,
    pub mesh: PreviewMesh,
    pub image: Arc<EmbeddedImage>,
    /// What the picture is: its file, its `Kd` colour, or white.
    pub picture: String,
}

pub struct ObjModel {
    pub parts: Vec<ObjPart>,
    /// What was passed over or not found, in words.
    pub notes: Vec<String>,
}

fn fail<T>(line: usize, message: impl std::fmt::Display) -> Result<T> {
    Err(FormatError::invalid(format!("OBJ line {line}: {message}")))
}

/// A part as read: the client-space mesh is made at the end.
struct RawPart {
    group: String,
    material: Option<String>,
    positions: Vec<f32>,
    uvs: Vec<f32>,
    /// NaN where the corner named no normal.
    normals: Vec<f32>,
    indices: Vec<u32>,
    /// (v, vt, vn) to the part's vertex.
    seen: HashMap<(usize, Option<usize>, Option<usize>), u32>,
}

/// The geometry of an `.obj`, and the `.mtl` files it names.
pub struct Parsed {
    parts: Vec<RawPart>,
    pub mtllibs: Vec<String>,
    pub notes: Vec<String>,
}

fn floats<const N: usize>(line: usize, words: &[&str], least: usize) -> Result<[f32; N]> {
    if words.len() < least {
        return fail(
            line,
            format!("{least} numbers are needed, {} given", words.len()),
        );
    }
    let mut out = [0.0; N];
    for (slot, word) in out.iter_mut().zip(words) {
        *slot = match word.parse::<f32>() {
            Ok(x) if x.is_finite() => x,
            _ => return fail(line, format!("\"{word}\" is not a finite number")),
        };
    }
    Ok(out)
}

/// A 1-based or negative index into `count` elements, as a 0-based one.
fn element(line: usize, word: &str, count: usize, what: &str) -> Result<usize> {
    let Ok(i) = word.parse::<i64>() else {
        return fail(line, format!("\"{word}\" is not an index"));
    };
    let at = match i {
        1.. => usize::try_from(i - 1).ok(),
        ..0 => usize::try_from(i.unsigned_abs())
            .ok()
            .and_then(|back| count.checked_sub(back)),
        0 => None,
    };
    match at.filter(|a| *a < count) {
        Some(a) => Ok(a),
        None => fail(
            line,
            format!("{what} {i} is outside the {count} given so far"),
        ),
    }
}

/// `points`, a polygon, as triangles of its corners in its own winding: ears clipped on the plane it lies most along, so
/// a concave polygon is cut right. A polygon with no area, or one that crosses itself, is fanned from its first corner.
pub fn ears(points: &[[f32; 3]]) -> Vec<[usize; 3]> {
    let n = points.len();
    let fan = || (1..n.saturating_sub(1)).map(|k| [0, k, k + 1]).collect();
    // Newell's normal: its largest axis is the one the polygon is flattest across.
    let mut normal = [0.0f64; 3];
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % n];
        for (k, axis) in normal.iter_mut().enumerate() {
            let (a, b) = ((k + 1) % 3, (k + 2) % 3);
            *axis += (f64::from(p[a]) - f64::from(q[a])) * (f64::from(p[b]) + f64::from(q[b]));
        }
    }
    let drop = (0..3).fold(0, |best, k| {
        if normal[k].abs() > normal[best].abs() {
            k
        } else {
            best
        }
    });
    if n == 3 || normal[drop] == 0.0 {
        return fan();
    }
    let (a, b) = ((drop + 1) % 3, (drop + 2) % 3);
    let flat: Vec<[f64; 2]> = points
        .iter()
        .map(|p| [f64::from(p[a]), f64::from(p[b])])
        .collect();
    // The flattened polygon turns the way its normal points: its ears turn that way too.
    let turn = normal[drop].signum();
    let cross = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while left.len() > 3 {
        let m = left.len();
        // From the second corner on: a convex polygon is cut as a fan from its first corner, as exporters mean it.
        let ear = (1..=m).map(|k| k % m).find(|&i| {
            let [p, c, q] = [left[(i + m - 1) % m], left[i], left[(i + 1) % m]];
            let [p, c, q] = [flat[p], flat[c], flat[q]];
            cross(p, c, q) * turn > 0.0
                && left.iter().all(|&o| {
                    let o = flat[o];
                    o == p
                        || o == c
                        || o == q
                        || !(cross(p, c, o) * turn >= 0.0
                            && cross(c, q, o) * turn >= 0.0
                            && cross(q, p, o) * turn >= 0.0)
                })
        });
        let Some(i) = ear else {
            return fan();
        };
        out.push([left[(i + m - 1) % m], left[i], left[(i + 1) % m]]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

/// The rest of a statement as one name (names may hold spaces), with `\` as `/`.
fn rest(words: &[&str]) -> String {
    words.join(" ").replace('\\', "/")
}

impl Parsed {
    fn part(&mut self, line: usize, group: &str, material: Option<&String>) -> Result<usize> {
        let found = self
            .parts
            .iter()
            .position(|p| p.group == group && p.material.as_ref() == material);
        if let Some(i) = found {
            return Ok(i);
        }
        if self.parts.len() == MAX_PARTS {
            return fail(
                line,
                format!("more than {MAX_PARTS} group and material pairs"),
            );
        }
        self.parts.push(RawPart {
            group: group.to_owned(),
            material: material.cloned(),
            positions: Vec::new(),
            uvs: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            seen: HashMap::new(),
        });
        Ok(self.parts.len() - 1)
    }
}

/// The geometry of `bytes`, an `.obj`.
pub fn parse(bytes: &[u8]) -> Result<Parsed> {
    if bytes.len() as u64 > MAX_OBJ_BYTES {
        return Err(FormatError::invalid("OBJ: the file is larger than 128 MiB"));
    }
    let mut out = Parsed {
        parts: Vec::new(),
        mtllibs: Vec::new(),
        notes: Vec::new(),
    };
    let (mut v, mut vt, mut vn) = (
        Vec::<[f32; 3]>::new(),
        Vec::<[f32; 2]>::new(),
        Vec::<[f32; 3]>::new(),
    );
    let (mut group, mut material) = ("default".to_owned(), None::<String>);
    let (mut vertices, mut triangles, mut skipped) = (0usize, 0usize, 0usize);
    for (n, raw) in bytes.split(|b| *b == b'\n').enumerate() {
        let line = n + 1;
        let text = String::from_utf8_lossy(raw);
        let text = text.split('#').next().unwrap_or_default();
        let words: Vec<&str> = text.split_whitespace().collect();
        let Some((&keyword, args)) = words.split_first() else {
            continue;
        };
        match keyword {
            "v" | "vt" | "vn" if v.len().max(vt.len()).max(vn.len()) >= MAX_ELEMENTS => {
                return fail(
                    line,
                    format!("more than {MAX_ELEMENTS} {keyword} statements"),
                );
            }
            "v" => v.push(floats(line, args, 3)?),
            "vt" => vt.push(floats(line, args, 1)?),
            "vn" => vn.push(floats(line, args, 3)?),
            "g" | "o" => {
                group = if args.is_empty() {
                    "default".to_owned()
                } else {
                    rest(args)
                }
            }
            "usemtl" if args.is_empty() => return fail(line, "usemtl names no material"),
            "usemtl" => material = Some(rest(args)),
            "mtllib" if args.is_empty() => return fail(line, "mtllib names no file"),
            "mtllib" => out.mtllibs.push(rest(args)),
            "f" => {
                if args.len() < 3 || args.len() > MAX_CORNERS {
                    return fail(
                        line,
                        format!("a face has 3 to {MAX_CORNERS} corners, not {}", args.len()),
                    );
                }
                let p = out.part(line, &group, material.as_ref())?;
                let part = &mut out.parts[p];
                let mut corners = Vec::with_capacity(args.len());
                let mut points = Vec::with_capacity(args.len());
                for word in args {
                    let mut fields = word.split('/');
                    let pos = element(line, fields.next().unwrap_or_default(), v.len(), "vertex")?;
                    let uv = match fields.next() {
                        None | Some("") => None,
                        Some(w) => Some(element(line, w, vt.len(), "texture coordinate")?),
                    };
                    let normal = match fields.next() {
                        None | Some("") => None,
                        Some(w) => Some(element(line, w, vn.len(), "normal")?),
                    };
                    if fields.next().is_some() {
                        return fail(
                            line,
                            format!("the corner \"{word}\" has more than 3 indices"),
                        );
                    }
                    let key = (pos, uv, normal);
                    let index = match part.seen.get(&key) {
                        Some(i) => *i,
                        None => {
                            vertices += 1;
                            if vertices > MAX_TOTAL_VERTICES {
                                return fail(
                                    line,
                                    format!("more than {MAX_TOTAL_VERTICES} vertices"),
                                );
                            }
                            let i = u32::try_from(part.seen.len()).unwrap_or(u32::MAX);
                            part.positions.extend(v[pos]);
                            part.uvs.extend(uv.map_or([0.0, 0.0], |t| vt[t]));
                            part.normals.extend(normal.map_or([f32::NAN; 3], |t| vn[t]));
                            part.seen.insert(key, i);
                            i
                        }
                    };
                    corners.push(index);
                    points.push(v[pos]);
                }
                triangles += corners.len() - 2;
                if triangles > MAX_TOTAL_TRIANGLES {
                    return fail(line, format!("more than {MAX_TOTAL_TRIANGLES} triangles"));
                }
                for [a, b, c] in ears(&points) {
                    part.indices.extend([corners[a], corners[b], corners[c]]);
                }
            }
            // Smoothing groups: the normals given, or made from the faces, are used as they are.
            "s" => {}
            _ => skipped += 1,
        }
    }
    if skipped > 0 {
        out.notes.push(format!("{skipped} statements of the .obj not drawn (lines, points, curves or others) were passed over"));
    }
    out.parts.retain(|p| !p.indices.is_empty());
    if out.parts.is_empty() {
        return Err(FormatError::invalid("OBJ: the file has no face"));
    }
    Ok(out)
}

/// What an `.mtl` gives each material: its `Kd` colour and its `map_Kd` file.
#[derive(Default, Clone)]
pub struct Mtl {
    pub colour: Option<[f32; 3]>,
    pub map: Option<String>,
}

/// The materials of `bytes`, an `.mtl`, by name.
pub fn parse_mtl(bytes: &[u8]) -> Result<HashMap<String, Mtl>> {
    let mut out: HashMap<String, Mtl> = HashMap::new();
    let mut current: Option<String> = None;
    for (n, raw) in bytes.split(|b| *b == b'\n').enumerate() {
        let line = n + 1;
        let text = String::from_utf8_lossy(raw);
        let text = text.split('#').next().unwrap_or_default();
        let words: Vec<&str> = text.split_whitespace().collect();
        let Some((&keyword, args)) = words.split_first() else {
            continue;
        };
        match keyword {
            "newmtl" if args.is_empty() => {
                return fail(line, "the .mtl's newmtl names no material");
            }
            "newmtl" => {
                let name = rest(args);
                out.entry(name.clone()).or_default();
                current = Some(name);
            }
            "Kd" | "map_Kd" if current.is_none() => {
                return fail(line, format!("the .mtl's {keyword} comes before newmtl"));
            }
            "Kd" => {
                let colour = floats(line, args, 3)?;
                if let Some(m) = current.as_ref().and_then(|c| out.get_mut(c)) {
                    m.colour = Some(colour.map(|c| c.clamp(0.0, 1.0)));
                }
            }
            "map_Kd" => {
                // Options (-s 1 1 1 and so on) come first: the file is then the last word.
                let file = match args.first() {
                    None => return fail(line, "the .mtl's map_Kd names no file"),
                    Some(w) if w.starts_with('-') => {
                        args.last().map(|l| rest(&[*l])).unwrap_or_default()
                    }
                    Some(_) => rest(args),
                };
                if let Some(m) = current.as_ref().and_then(|c| out.get_mut(c)) {
                    m.map = Some(file);
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

/// `name` as a path inside the `.obj`'s folder, or why it is not one.
pub fn beside(name: &str) -> std::result::Result<String, String> {
    let name = name.replace('\\', "/");
    let rooted = name.starts_with('/') || name.contains(':');
    if name.is_empty() || rooted || name.split('/').any(|p| p == "..") {
        return Err(format!("\"{name}\" is not a file beside the .obj"));
    }
    Ok(name)
}

/// A PNG, JPEG, BMP or TGA, its size checked before its pixels are read.
pub(super) fn read_image(bytes: &[u8], name: &str) -> Result<EmbeddedImage> {
    let bad = |e: &dyn std::fmt::Display| FormatError::invalid(format!("The picture {name}: {e}"));
    let open = || image::ImageReader::new(Cursor::new(bytes)).with_guessed_format();
    let (width, height) = open()
        .map_err(|e| bad(&e))?
        .into_dimensions()
        .map_err(|e| bad(&e))?;
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(bad(&format!(
            "{width} x {height} is not 1 to {MAX_SIDE} a side"
        )));
    }
    let pixels = open().map_err(|e| bad(&e))?.decode().map_err(|e| bad(&e))?;
    Ok(EmbeddedImage {
        width,
        height,
        rgba: pixels.into_rgba8().into_raw(),
    })
}

fn colour_image(c: [f32; 3]) -> EmbeddedImage {
    let byte = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    EmbeddedImage {
        width: 1,
        height: 1,
        rgba: vec![byte(c[0]), byte(c[1]), byte(c[2]), 255],
    }
}

/// `image` with every pixel's red, green and blue times `c`.
fn tinted(image: &EmbeddedImage, c: [f32; 3]) -> EmbeddedImage {
    let mut rgba = image.rgba.clone();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        for (channel, times) in pixel.iter_mut().zip(c) {
            *channel = (f32::from(*channel) * times).round() as u8;
        }
    }
    EmbeddedImage {
        width: image.width,
        height: image.height,
        rgba,
    }
}

/// The normals the part does not give, from the faces around each vertex.
fn with_normals(p: &mut RawPart) {
    let point = |list: &[f32], i: u32| [0, 1, 2].map(|k| list[i as usize * 3 + k]);
    let mut made = vec![0.0f32; p.normals.len()];
    for t in p.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| point(&p.positions, i));
        let (u, w) = (
            [0, 1, 2].map(|k| b[k] - a[k]),
            [0, 1, 2].map(|k| c[k] - a[k]),
        );
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        for i in t {
            (0..3).for_each(|k| made[*i as usize * 3 + k] += n[k]);
        }
    }
    for (given, made) in p
        .normals
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(made.as_chunks::<3>().0)
    {
        if given[0].is_nan() {
            let length = made.iter().map(|x| x * x).sum::<f32>().sqrt();
            *given = if length > 0.0 {
                made.map(|x| x / length)
            } else {
                [0.0, 1.0, 0.0]
            };
        }
    }
}

/// The part in the client's space: Z turned over, triangles turned back, `vt`'s bottom row last; missing normals from
/// the faces around each vertex.
fn to_mesh(mut p: RawPart) -> PreviewMesh {
    with_normals(&mut p);
    for list in [&mut p.positions, &mut p.normals] {
        list.iter_mut().skip(2).step_by(3).for_each(|z| *z = -*z);
    }
    p.uvs
        .iter_mut()
        .skip(1)
        .step_by(2)
        .for_each(|v| *v = 1.0 - *v);
    p.indices
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .for_each(|t| t.swap(1, 2));
    let name = match &p.material {
        Some(m) => format!("{}/{m}", p.group),
        None => p.group.clone(),
    };
    PreviewMesh {
        name,
        positions: p.positions,
        normals: p.normals,
        uvs: p.uvs,
        colors: Vec::new(),
        lightmap_uvs: Vec::new(),
        lightmap: None,
        unlit: false,
        indices: p.indices,
        texture: None,
        skin: None,
    }
}

/// Reads a side file: an error of kind `NotFound` when it is not there.
pub type Open<'a> = dyn FnMut(&str) -> std::io::Result<Vec<u8>> + 'a;

/// The parts of the `.obj` `bytes` as the file has them, each with what it is drawn with (in words, and the picture),
/// and what was passed over: its `.mtl` files and pictures are read through `open` by their paths beside it.
#[allow(clippy::type_complexity)]
fn drawn(
    bytes: &[u8],
    open: &mut Open,
) -> Result<(Vec<(RawPart, String, Arc<EmbeddedImage>)>, Vec<String>)> {
    let parsed = parse(bytes)?;
    let mut notes = parsed.notes;
    let mut materials: HashMap<String, Mtl> = HashMap::new();
    for lib in &parsed.mtllibs {
        let path = beside(lib).map_err(FormatError::invalid)?;
        match open(&path) {
            Ok(b) => materials.extend(parse_mtl(&b)?),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                notes.push(format!(
                    "The material file {path} is not beside the .obj: its parts are drawn white"
                ));
            }
            Err(e) => return Err(FormatError::invalid(format!("{path}: {e}"))),
        }
    }
    let mut pictures: HashMap<String, Arc<EmbeddedImage>> = HashMap::new();
    let mut parts = Vec::with_capacity(parsed.parts.len());
    for raw in parsed.parts {
        let mtl = raw
            .material
            .as_ref()
            .and_then(|m| materials.get(m))
            .cloned();
        if let (Some(m), None, true) = (&raw.material, &mtl, !materials.is_empty()) {
            notes.push(format!("The material {m} is in no .mtl: drawn white"));
        }
        let mtl = mtl.unwrap_or_default();
        let (picture, image) = match (&mtl.map, mtl.colour) {
            (Some(map), colour) => {
                let path = beside(map).map_err(FormatError::invalid)?;
                let image = match pictures.get(&path) {
                    Some(known) => known.clone(),
                    None => {
                        let bytes = open(&path).map_err(|e| {
                            FormatError::invalid(format!("The picture {path}: {e}"))
                        })?;
                        let image = Arc::new(read_image(&bytes, &path)?);
                        pictures.insert(path.clone(), image.clone());
                        image
                    }
                };
                // `Kd` tints `map_Kd`, as the format says.
                match colour.filter(|c| *c != [1.0; 3]) {
                    Some(c) => (
                        format!("{path} times the colour {} {} {}", c[0], c[1], c[2]),
                        Arc::new(tinted(&image, c)),
                    ),
                    None => (path, image),
                }
            }
            (None, Some(c)) => (
                format!("the colour {} {} {}", c[0], c[1], c[2]),
                Arc::new(colour_image(c)),
            ),
            (None, None) => ("white".to_owned(), Arc::new(colour_image([1.0; 3]))),
        };
        parts.push((raw, picture, image));
    }
    Ok((parts, notes))
}

/// The `.obj` `bytes`, its `.mtl` files and pictures read through `open` by their paths beside it.
pub fn decode(bytes: &[u8], open: &mut Open) -> Result<ObjModel> {
    let (drawn, notes) = drawn(bytes, open)?;
    let mut parts = Vec::with_capacity(drawn.len());
    for (raw, picture, image) in drawn {
        let mesh = to_mesh(raw);
        parts.push(ObjPart {
            name: mesh.name.clone(),
            mesh,
            image,
            picture,
        });
    }
    Ok(ObjModel { parts, notes })
}

/// The `.obj` `bytes` as a `.glb`, for the readers that take a `.glb` ([`super::glb::to_original`]): each part a
/// primitive of one mesh, as the file has it (an `.obj` is taken as glTF's space is: right-handed, Y up, a unit a
/// metre), `vt`'s bottom row turned to the top, and its picture, tinted by `Kd`, kept in the file. An `.obj` holds no
/// skeleton and no movement, so what comes of it never has one.
pub fn to_glb(bytes: &[u8], open: &mut Open) -> Result<(Vec<u8>, Vec<String>)> {
    let (drawn, notes) = drawn(bytes, open)?;
    let mut pack = Pack::default();
    let mut pictures: Vec<(Arc<EmbeddedImage>, usize)> = Vec::new();
    let mut primitives = Vec::with_capacity(drawn.len());
    for (mut raw, _, image) in drawn {
        if raw.indices.is_empty() {
            continue;
        }
        with_normals(&mut raw);
        raw.uvs
            .iter_mut()
            .skip(1)
            .step_by(2)
            .for_each(|v| *v = 1.0 - *v);
        let known = pictures.iter().find(|(p, _)| Arc::ptr_eq(p, &image));
        let material = match known {
            Some((_, material)) => *material,
            None => {
                let png = encode_png(image.width, image.height, &image.rgba)?;
                let picture = pack.picture(&png, "image/png");
                pack.materials.push(json!({
                    "pbrMetallicRoughness": {
                        "baseColorTexture": { "index": picture }, "metallicFactor": 0, "roughnessFactor": 1
                    },
                    "doubleSided": true
                }));
                pictures.push((image, pack.materials.len() - 1));
                pack.materials.len() - 1
            }
        };
        primitives.push(json!({
            "attributes": {
                "POSITION": pack.bounded(&raw.positions, "VEC3", 3),
                "NORMAL": pack.floats(&raw.normals, "VEC3", 3),
                "TEXCOORD_0": pack.floats(&raw.uvs, "VEC2", 2),
            },
            "indices": pack.indices(&raw.indices), "mode": 4, "material": material
        }));
    }
    if primitives.is_empty() {
        return Err(FormatError::invalid("OBJ: the file has no face"));
    }
    pack.meshes.push(json!({ "primitives": primitives }));
    pack.nodes.push(json!({ "mesh": 0 }));
    Ok((pack.finish(&[0], "Data Studio, from an .obj")?, notes))
}

#[cfg(test)]
#[path = "obj_tests.rs"]
mod tests;
