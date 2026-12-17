//! The materials. The preview draws the base colour; the normal,
//! metallic-roughness and emissive maps are held to the client's checks and limits only.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::sync::Arc;

use serde_json::Value;

use super::Budget;
use super::read::{Document, at, fail, index, nth, number, text};
use crate::error::Result;
use crate::model::texture_ref::EmbeddedImage;
use crate::texture::TexFormat;
use crate::texture::codec::box_filter_half;

const MAX_BASE_COLOUR_SIDE: u32 = 2048;
const MAX_MAP_SIDE: u32 = 1024;

/// What a primitive is drawn with.
pub(super) struct Material {
    pub label: String,
    pub image: Arc<EmbeddedImage>,
    /// As a table's alpha byte: 0 cuts out, 1 is opaque.
    pub alpha: u8,
}

/// The images and the factors (as bits) that make a texture.
type Key = (Vec<Option<usize>>, Vec<u64>);

/// The file's textures: materials of the same images and factors share one, and the budget counts it once.
pub(super) struct Textures {
    /// Decoded images by index and side limit.
    images: HashMap<(usize, u32), Arc<EmbeddedImage>>,
    base: HashMap<Key, Arc<EmbeddedImage>>,
    maps: HashSet<Key>,
}

fn member<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    value?.get(key)
}

/// A factor, 0 to 1.
fn factor(value: Option<&Value>, fallback: f32) -> Result<f32> {
    value.map_or(Ok(fallback), |v| Ok(number(v)?.clamp(0.0, 1.0) as f32))
}

fn factors<const N: usize>(value: Option<&Value>, fallback: f32) -> Result<[f32; N]> {
    let mut out = [fallback; N];
    if let Some(value) = value {
        for (i, x) in out.iter_mut().enumerate() {
            *x = factor(Some(nth(value, i)?), fallback)?;
        }
    }
    Ok(out)
}

fn key(images: &[Option<usize>], factors: &[f32], cutoff: f64) -> Key {
    let bits = factors.iter().map(|f| u64::from(f.to_bits()));
    (images.to_vec(), bits.chain([cutoff.to_bits()]).collect())
}

/// Every byte value times `factor`.
fn scaled(factor: f32) -> [u8; 256] {
    std::array::from_fn(|value| (value as f32 * factor).round() as u8)
}

/// Every colour byte times a linear factor: the bytes are gamma-encoded.
fn scaled_colour(factor: f32) -> [u8; 256] {
    scaled(factor.powf(1.0 / 2.2))
}

/// The RGBA bytes of a texture with its whole mip chain.
fn chain_bytes((width, height): (u32, u32)) -> usize {
    TexFormat::Rgba8.chain_bytes(width, height)
}

/// A map's size; one texel without a map.
fn size_of(image: Option<&Arc<EmbeddedImage>>) -> (u32, u32) {
    image.map_or((1, 1), |i| (i.width, i.height))
}

/// The image a texture reference names.
fn image_of(doc: &Document, reference: Option<&Value>, map: &str) -> Result<Option<usize>> {
    let Some(reference) = reference else {
        return Ok(None);
    };
    let set = reference.get("texCoord").map_or(Ok(0), index)?;
    if set != 0 {
        return fail(format!(
            "GLB model: {map} reads texture coordinate set {set}; only TEXCOORD_0 is supported"
        ));
    }
    if member(reference.get("extensions"), "KHR_texture_transform").is_some() {
        return fail(format!(
            "GLB model: {map} uses KHR_texture_transform, which is not supported"
        ));
    }
    let texture = nth(at(&doc.gltf, "textures")?, index(at(reference, "index")?)?)?;
    index(at(texture, "source")?).map(Some)
}

/// A PNG or JPEG, its size checked before its pixels are read.
fn read_image(bytes: &[u8], max_side: u32, map: &str, budget: &Budget) -> Result<EmbeddedImage> {
    let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        image::ImageFormat::Png
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        image::ImageFormat::Jpeg
    } else {
        return fail(format!("GLB model: {map}: Model image is not PNG or JPEG"));
    };
    let open = || image::ImageReader::with_format(Cursor::new(bytes), format);
    let (width, height) = open()
        .into_dimensions()
        .or_else(|e| fail(format!("GLB model: {map}: {e}")))?;
    let image = format!("GLB model: {map}: Model image {width}x{height}");
    if width == 0 || height == 0 {
        return fail(format!("{image} has no pixels"));
    }
    if width > max_side || height > max_side {
        return fail(format!("{image} exceeds maxSide {max_side}"));
    }
    budget.check(chain_bytes((width, height)), map)?;
    let pixels = open()
        .decode()
        .or_else(|e| fail(format!("GLB model: {map}: {e}")))?;
    Ok(EmbeddedImage {
        width,
        height,
        rgba: pixels.into_rgba8().into_raw(),
    })
}

/// `ResampleTexture`: bilinear, texel centres on texel centres.
fn resample(rgba: &[u8], (w, h): (u32, u32), (width, height): (u32, u32)) -> Vec<u8> {
    let place = |i: u32, from: u32, to: u32| {
        let at = ((i as f32 + 0.5) * from as f32 / to as f32 - 0.5).max(0.0);
        let first = (at as u32).min(from - 1);
        let next = (first + 1).min(from - 1);
        (first as usize, next as usize, at - first as f32)
    };
    let mut out = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let (y0, y1, fy) = place(y, h, height);
        for x in 0..width {
            let (x0, x1, fx) = place(x, w, width);
            for channel in 0..4 {
                let texel =
                    |x: usize, y: usize| f32::from(rgba[(y * w as usize + x) * 4 + channel]);
                let top = texel(x0, y0) + (texel(x1, y0) - texel(x0, y0)) * fx;
                let bottom = texel(x0, y1) + (texel(x1, y1) - texel(x0, y1)) * fx;
                out.push((top + (bottom - top) * fy).round() as u8);
            }
        }
    }
    out
}

/// The emissive colour times its factor, for a texture of `size`: that many texels, or one without a map.
fn emissive(map: Option<&Arc<EmbeddedImage>>, factor: [f32; 3], size: (u32, u32)) -> Vec<u8> {
    let mut rgba = vec![255; 4];
    if let Some(map) = map {
        // The level of its chain within twice the size, so that no texel is skipped.
        let (mut w, mut h, mut level) = (map.width, map.height, Cow::Borrowed(&map.rgba));
        while w > size.0 * 2 || h > size.1 * 2 {
            let (hw, hh, half) = box_filter_half(w, h, &level);
            (w, h, level) = (hw, hh, Cow::Owned(half));
        }
        rgba = if (w, h) == size {
            level.into_owned()
        } else {
            resample(&level, (w, h), size)
        };
    }
    let tables = factor.map(scaled_colour);
    for texel in rgba.as_chunks_mut::<4>().0 {
        for (value, table) in texel.iter_mut().zip(&tables) {
            *value = table[usize::from(*value)];
        }
    }
    rgba
}

/// The base colour with its factor, its cutoff and the hue of its light.
fn bake(
    map: Option<Arc<EmbeddedImage>>,
    glow: Option<&Arc<EmbeddedImage>>,
    (width, height): (u32, u32),
    colour: [f32; 4],
    light: [f32; 3],
    cutoff: f64,
) -> EmbeddedImage {
    let mut rgba = match map {
        Some(map) => map.rgba.clone(),
        None => vec![255; width as usize * height as usize * 4],
    };
    let [r, g, b, a] = colour;
    let mut tables = [
        scaled_colour(r),
        scaled_colour(g),
        scaled_colour(b),
        scaled(a),
    ];
    for value in &mut tables[3] {
        if f64::from(*value) < cutoff * 255.0 {
            *value = 0;
        }
    }
    let lights = emissive(glow, light, (width, height));
    let lights = lights.as_chunks::<4>().0;
    for (i, texel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        for (value, table) in texel.iter_mut().zip(&tables) {
            *value = table[usize::from(*value)];
        }
        // A lit texel turns to the light's hue by its strength.
        let [r, g, b, _] = lights[if lights.len() == 1 { 0 } else { i }];
        let strength = f32::from(r.max(g).max(b));
        if strength > 0.0 {
            for (value, light) in texel.iter_mut().zip([r, g, b]) {
                let (from, hue) = (f32::from(*value), f32::from(light) * 255.0 / strength);
                *value = (from + (hue - from) * strength / 255.0).round() as u8;
            }
        }
    }
    EmbeddedImage {
        width,
        height,
        rgba,
    }
}

impl Textures {
    pub fn new() -> Self {
        Self {
            images: HashMap::new(),
            base: HashMap::new(),
            maps: HashSet::new(),
        }
    }

    fn decoded(
        &mut self,
        doc: &Document,
        image: Option<usize>,
        max_side: u32,
        map: &str,
        budget: &Budget,
    ) -> Result<Option<Arc<EmbeddedImage>>> {
        let Some(image) = image else {
            return Ok(None);
        };
        if let Some(known) = self.images.get(&(image, max_side)) {
            return Ok(Some(known.clone()));
        }
        let read = Arc::new(read_image(doc.image(image)?, max_side, map, budget)?);
        self.images.insert((image, max_side), read.clone());
        Ok(Some(read))
    }

    /// Material `which` of the file, or glTF's default one.
    pub fn read(
        &mut self,
        doc: &Document,
        which: Option<usize>,
        budget: &mut Budget,
    ) -> Result<Material> {
        let material = match which {
            Some(i) => Some(nth(at(&doc.gltf, "materials")?, i)?),
            None => None,
        };
        let label = match (which, member(material, "name")) {
            (Some(i), Some(name)) => format!("material {i} \"{}\"", text(name)),
            (Some(i), None) => format!("material {i}"),
            _ => "the default material".to_owned(),
        };
        let mode = member(material, "alphaMode").map_or("OPAQUE", text);
        if !matches!(mode, "OPAQUE" | "MASK") {
            return fail(format!(
                "GLB model: {label} has alphaMode \"{mode}\"; only OPAQUE and MASK are supported"
            ));
        }
        let mask = mode == "MASK";
        let image = self.read_maps(doc, material, mask, &label, budget)?;
        Ok(Material {
            label,
            image,
            alpha: u8::from(!mask),
        })
    }

    fn read_maps(
        &mut self,
        doc: &Document,
        material: Option<&Value>,
        mask: bool,
        label: &str,
        budget: &mut Budget,
    ) -> Result<Arc<EmbeddedImage>> {
        let pbr = member(material, "pbrMetallicRoughness");
        let colour: [f32; 4] = factors(member(pbr, "baseColorFactor"), 1.0)?;
        let light: [f32; 3] = factors(member(material, "emissiveFactor"), 0.0)?;
        let roughness = factor(member(pbr, "roughnessFactor"), 1.0)?;
        let metallic = factor(member(pbr, "metallicFactor"), 1.0)?;
        // The game cuts out below 0.01: a higher cutoff is baked into the alpha.
        let given = member(material, "alphaCutoff").map_or(Ok(0.5), number)?;
        let cutoff = given.clamp(0.0, 1.0);
        let cutoff = if mask && cutoff > 0.01 { cutoff } else { 0.0 };

        let base_map = format!("{label} base colour map");
        let light_map = format!("{label} emissive map");
        let base_image = image_of(doc, member(pbr, "baseColorTexture"), &base_map)?;
        let light_image = image_of(doc, member(material, "emissiveTexture"), &light_map)?
            .filter(|_| light.iter().any(|f| *f > 0.0));
        let of = key(
            &[base_image, light_image],
            &[&colour[..], &light].concat(),
            cutoff,
        );
        let texture = match self.base.get(&of) {
            Some(known) => known.clone(),
            None => {
                let map = self.decoded(doc, base_image, MAX_BASE_COLOUR_SIDE, &base_map, budget)?;
                let glow = self.decoded(doc, light_image, MAX_MAP_SIDE, &light_map, budget)?;
                // Without a base colour image the emissive one gives the size its hue needs.
                let size = size_of(map.as_ref().or(glow.as_ref()));
                let lit_only = map.is_none() && glow.is_some();
                let what = if lit_only { &light_map } else { &base_map };
                budget.add(chain_bytes(size), what)?;
                let baked = Arc::new(bake(map, glow.as_ref(), size, colour, light, cutoff));
                self.base.insert(of, baked.clone());
                baked
            }
        };

        let normal_map = format!("{label} normal map");
        let pbr_map = format!("{label} metallic-roughness map");
        let normal_image = image_of(doc, member(material, "normalTexture"), &normal_map)?;
        let pbr_image = image_of(doc, member(pbr, "metallicRoughnessTexture"), &pbr_map)?;
        let of = key(
            &[normal_image, pbr_image, light_image],
            &[&[roughness, metallic], &light[..]].concat(),
            0.0,
        );
        if self.maps.insert(of) {
            let normal = self.decoded(doc, normal_image, MAX_MAP_SIDE, &normal_map, budget)?;
            let packed = self.decoded(doc, pbr_image, MAX_MAP_SIDE, &pbr_map, budget)?;
            let glow = self.decoded(doc, light_image, MAX_MAP_SIDE, &light_map, budget)?;
            // The material map is as wide and as high as the larger of its two sources.
            let (a, b) = (size_of(packed.as_ref()), size_of(glow.as_ref()));
            budget.add(
                chain_bytes(size_of(normal.as_ref())) + chain_bytes((a.0.max(b.0), a.1.max(b.1))),
                &format!("{label} normal, metallic-roughness and emissive maps"),
            )?;
        }
        Ok(texture)
    }
}
