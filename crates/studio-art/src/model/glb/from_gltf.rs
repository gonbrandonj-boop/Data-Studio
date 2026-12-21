//! A `.gltf` put together as one `.glb`: its JSON as it is, and what it keeps outside it (its `.bin` buffers and its
//! pictures, beside it or as `data:` URIs) brought into one binary chunk. Nothing of the model is read here:
//! [`super::decode`] reads what comes of it like any `.glb`.
//!
//! The file comes from a stranger: a URI is taken only as a file in the `.gltf`'s own folder (or below it), and every
//! size is bounded before it is kept.

use std::io::ErrorKind;

use serde_json::{Value, json};

use super::read::{at, fail, index, list};
use super::write::container;
use crate::error::Result;
use crate::model::obj::{Open, beside, read_image};
use crate::texture::codec::encode_png;

/// The largest `.gltf` read: the JSON a `.glb` may hold.
pub const MAX_GLTF_BYTES: u64 = 16 * 1024 * 1024;
/// The largest buffer or picture read beside it.
pub const MAX_SIDE_FILE_BYTES: u64 = 128 * 1024 * 1024;
/// All that is brought into the one chunk.
const MAX_TOTAL_BYTES: usize = 256 * 1024 * 1024;
const MAX_BUFFERS: usize = 256;
const MAX_IMAGES: usize = 1024;

/// What a picture is in a `.glb`: a PNG or a JPEG as it is, any other picture the studio reads as a PNG.
pub(crate) fn as_glb_picture(bytes: &[u8], name: &str) -> Result<(Vec<u8>, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok((bytes.to_vec(), "image/png"));
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Ok((bytes.to_vec(), "image/jpeg"));
    }
    let image = read_image(bytes, name)?;
    Ok((
        encode_png(image.width, image.height, &image.rgba)?,
        "image/png",
    ))
}

/// The bytes of a `data:` URI's base64 text.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut held, mut bits) = (0u32, 0);
    for c in text.bytes().filter(|c| *c != b'=') {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        held = held << 6 | u32::from(six);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// A URI's `%20` and the like as the characters they stand for.
fn unescaped(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What `uri` names: the bytes of a `data:` URI, or the file of that path beside the `.gltf`.
fn fetch(uri: &str, what: &str, open: &mut Open) -> Result<Vec<u8>> {
    if let Some(data) = uri.strip_prefix("data:") {
        let text = data.split_once(";base64,").map(|(_, text)| text);
        return match text.and_then(base64) {
            Some(bytes) => Ok(bytes),
            None => fail(format!("glTF: {what} is a data: URI that is not base64")),
        };
    }
    let path = match beside(&unescaped(uri)) {
        Ok(path) => path,
        Err(_) => {
            return fail(format!(
                "glTF: {what} is at \"{uri}\", which is not a file beside the .gltf"
            ));
        }
    };
    match open(&path) {
        Ok(bytes) => Ok(bytes),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fail(format!("glTF: {what}, {path}, is not beside the .gltf"))
        }
        Err(e) => fail(format!("glTF: {what}, {path}: {e}")),
    }
}

/// `more` at the end of `bin`, on a fourth byte; where it starts.
fn append(bin: &mut Vec<u8>, more: &[u8]) -> Result<usize> {
    bin.resize(bin.len().next_multiple_of(4), 0);
    if bin.len() + more.len() > MAX_TOTAL_BYTES {
        return fail(format!(
            "glTF: its buffers and pictures are more than {} MiB together",
            MAX_TOTAL_BYTES / 1024 / 1024
        ));
    }
    let start = bin.len();
    bin.extend_from_slice(more);
    Ok(start)
}

/// The `.gltf` `bytes` as a `.glb`, what it keeps outside it read through `open` by its path beside it.
pub fn to_glb(bytes: &[u8], open: &mut Open) -> Result<Vec<u8>> {
    if bytes.len() as u64 > MAX_GLTF_BYTES {
        return fail("glTF: the .gltf is larger than the 16 MiB limit");
    }
    let mut gltf: Value =
        serde_json::from_slice(bytes).or_else(|e| fail(format!("glTF JSON: {e}")))?;
    if !gltf.is_object() {
        return fail("glTF JSON: not an object");
    }
    let buffers = list(&gltf, "buffers").to_vec();
    if buffers.len() > MAX_BUFFERS || list(&gltf, "images").len() > MAX_IMAGES {
        return fail(format!(
            "glTF: more than {MAX_BUFFERS} buffers or {MAX_IMAGES} images (the limits)"
        ));
    }
    let mut bin = Vec::new();
    // Where each buffer starts in the one chunk.
    let mut starts = Vec::with_capacity(buffers.len());
    for (i, buffer) in buffers.iter().enumerate() {
        let what = format!("buffer {i}");
        let Some(uri) = buffer.get("uri").and_then(Value::as_str) else {
            return fail(format!(
                "glTF: {what} names no file: a .gltf has no binary chunk of its own"
            ));
        };
        let data = fetch(uri, &what, open)?;
        let length = index(at(buffer, "byteLength")?)?;
        let Some(data) = data.get(..length) else {
            return fail(format!(
                "glTF: {what} holds {} bytes, fewer than the {length} the .gltf says",
                data.len()
            ));
        };
        starts.push(append(&mut bin, data)?);
    }
    if let Some(views) = gltf.get_mut("bufferViews").and_then(Value::as_array_mut) {
        for view in views {
            let buffer = index(at(view, "buffer")?)?;
            let Some(start) = starts.get(buffer) else {
                return fail("glTF: a buffer view names a buffer the file does not have");
            };
            let offset = view.get("byteOffset").map_or(Ok(0), index)?;
            view["buffer"] = json!(0);
            view["byteOffset"] = json!(start + offset);
        }
    }
    // A picture outside the file becomes a buffer view of its own.
    let mut views = Vec::new();
    let known = list(&gltf, "bufferViews").len();
    if let Some(images) = gltf.get_mut("images").and_then(Value::as_array_mut) {
        for (i, image) in images.iter_mut().enumerate() {
            let Some(uri) = image.get("uri").and_then(Value::as_str) else {
                continue;
            };
            let what = format!("image {i}");
            let (picture, mime) = as_glb_picture(&fetch(uri, &what, open)?, &what)?;
            let start = append(&mut bin, &picture)?;
            views.push(json!({ "buffer": 0, "byteOffset": start, "byteLength": picture.len() }));
            *image = match image.get("name") {
                Some(name) => {
                    json!({ "name": name, "bufferView": known + views.len() - 1, "mimeType": mime })
                }
                None => json!({ "bufferView": known + views.len() - 1, "mimeType": mime }),
            };
        }
    }
    if !views.is_empty() {
        match gltf.get_mut("bufferViews").and_then(Value::as_array_mut) {
            Some(all) => all.extend(views),
            None => gltf["bufferViews"] = views.into(),
        }
    }
    bin.resize(bin.len().next_multiple_of(4), 0);
    gltf["buffers"] = json!([{ "byteLength": bin.len() }]);
    container(&gltf, bin)
}

#[cfg(test)]
#[path = "from_gltf_tests.rs"]
mod tests;
