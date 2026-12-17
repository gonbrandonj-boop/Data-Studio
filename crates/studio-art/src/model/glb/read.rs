//! The container and its accessors: a bounded JSON header, reads that stay inside the
//! binary chunk, embedded images only. The JSON is serde_json's: a name's `\u` escapes are decoded, where the client
//! writes `?`.

use serde_json::Value;

use crate::error::{FormatError, Result};
use crate::model::math::{IDENTITY, Mat4, multiply, rotation_quaternion};

const MAX_ACCESSOR_ELEMENTS: usize = 12_000_000;
const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
const MAX_OBJECT_MEMBERS: usize = 256;
const MAX_DEPTH: usize = 64;

pub(super) fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(FormatError::invalid(message.into()))
}

pub(super) struct Document<'a> {
    pub gltf: Value,
    pub bin: &'a [u8],
}

pub(super) fn at<'a>(value: &'a Value, key: &str) -> Result<&'a Value> {
    value
        .get(key)
        .map_or_else(|| fail(format!("glTF: missing \"{key}\"")), Ok)
}

/// Element `i` of an array.
pub(super) fn nth(value: &Value, i: usize) -> Result<&Value> {
    value
        .as_array()
        .and_then(|a| a.get(i))
        .map_or_else(|| fail("glTF: index out of range"), Ok)
}

pub(super) fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The elements of an optional member.
pub(super) fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value.get(key).map_or(&[], items)
}

pub(super) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

pub(super) fn number(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .map_or_else(|| fail("glTF: expected a number"), Ok)
}

pub(super) fn index(value: &Value) -> Result<usize> {
    let n = number(value)?;
    if !(0.0..=1e9).contains(&n) || n.fract() != 0.0 {
        return fail("glTF: invalid index");
    }
    Ok(n as usize)
}

fn optional_index(value: &Value, key: &str) -> Result<usize> {
    value.get(key).map_or(Ok(0), index)
}

fn check_members(value: &Value, depth: usize) -> Result<()> {
    if depth > MAX_DEPTH {
        return fail(format!("glTF JSON: nested deeper than {MAX_DEPTH}"));
    }
    let inner = |v| check_members(v, depth + 1);
    match value {
        Value::Object(o) if o.len() > MAX_OBJECT_MEMBERS => fail(format!(
            "glTF JSON: an object has more than {MAX_OBJECT_MEMBERS} members (the limit)"
        )),
        Value::Object(o) => o.values().try_for_each(inner),
        Value::Array(a) => a.iter().try_for_each(inner),
        _ => Ok(()),
    }
}

pub(super) fn read_glb(bytes: &[u8]) -> Result<Document<'_>> {
    let u32_at = |at: usize| match bytes.get(at..at + 4) {
        Some(b) => Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        None => fail("GLB: truncated"),
    };
    if u32_at(0)? != 0x4654_6C67 || u32_at(4)? != 2 || u32_at(8)? as usize != bytes.len() {
        return fail("GLB: not a glTF 2.0 binary");
    }
    let (mut gltf, mut bin): (Option<Value>, &[u8]) = (None, &[]);
    let mut pos = 12;
    while pos < bytes.len() {
        let (length, kind) = (u32_at(pos)? as usize, u32_at(pos + 4)?);
        let Some(data) = bytes.get(pos + 8..pos + 8 + length) else {
            return fail("GLB: chunk outside the file");
        };
        if kind == 0x4E4F_534A && gltf.is_none() {
            if length > MAX_JSON_BYTES {
                return fail("GLB: JSON chunk is larger than the 16 MiB limit");
            }
            let json = serde_json::from_str(&String::from_utf8_lossy(data));
            gltf = Some(json.or_else(|e| fail(format!("glTF JSON: {e}")))?);
        } else if kind == 0x004E_4942 && bin.is_empty() {
            bin = data;
        }
        pos += 8 + length;
    }
    let Some(gltf) = gltf else {
        return fail("GLB: no JSON chunk");
    };
    check_members(&gltf, 0)?;
    if list(&gltf, "buffers")
        .iter()
        .any(|b| b.get("uri").is_some())
    {
        return fail("glTF: external and data-URI buffers are not supported");
    }
    Ok(Document { gltf, bin })
}

struct Accessor<'a> {
    /// The whole buffer view.
    bytes: &'a [u8],
    offset: usize,
    count: usize,
    stride: usize,
    component: usize,
    size: usize,
    normalized: bool,
}

impl<'a> Accessor<'a> {
    /// The bytes of every component, `width` per element.
    fn components(&self, width: usize) -> impl Iterator<Item = &'a [u8]> {
        let (bytes, offset, stride, size) = (self.bytes, self.offset, self.stride, self.size);
        (0..self.count).flat_map(move |i| {
            (0..width).map(move |c| &bytes[offset + i * stride + c * size..][..size])
        })
    }
}

impl<'a> Document<'a> {
    /// Buffer view `i` and its stride, 0 when its elements are packed.
    fn view(&self, i: usize) -> Result<(&'a [u8], usize)> {
        let view = nth(at(&self.gltf, "bufferViews")?, i)?;
        if optional_index(view, "buffer")? != 0 {
            return fail("glTF: only the GLB binary buffer is supported");
        }
        let offset = optional_index(view, "byteOffset")?;
        let length = index(at(view, "byteLength")?)?;
        match self.bin.get(offset..offset + length) {
            Some(bytes) => Ok((bytes, optional_index(view, "byteStride")?)),
            None => fail("glTF: buffer view outside the binary chunk"),
        }
    }

    pub fn count(&self, accessor: usize) -> Result<usize> {
        index(at(nth(at(&self.gltf, "accessors")?, accessor)?, "count")?)
    }

    fn locate(&self, accessor: usize, width: usize) -> Result<Accessor<'a>> {
        let a = nth(at(&self.gltf, "accessors")?, accessor)?;
        if a.get("sparse").is_some() {
            return fail("glTF: sparse accessors are not supported");
        }
        let kind = text(at(a, "type")?);
        let components = match kind {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            _ => 0,
        };
        if components != width {
            return fail(format!(
                "glTF: accessor type \"{kind}\" does not hold {width} components"
            ));
        }
        let component = index(at(a, "componentType")?)?;
        let size = match component {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return fail("glTF: unsupported component type"),
        };
        let count = index(at(a, "count")?)?;
        let offset = optional_index(a, "byteOffset")?;
        let (bytes, stride) = self.view(index(at(a, "bufferView")?)?)?;
        let stride = if stride == 0 { width * size } else { stride };
        if count > MAX_ACCESSOR_ELEMENTS {
            return fail(format!(
                "glTF: accessor has more than {MAX_ACCESSOR_ELEMENTS} elements (the limit)"
            ));
        }
        if stride < width * size {
            return fail("glTF: buffer view stride is smaller than the accessor element");
        }
        if count > 0 && offset + (count - 1) * stride + width * size > bytes.len() {
            return fail("glTF: accessor outside its buffer view");
        }
        Ok(Accessor {
            bytes,
            offset,
            count,
            stride,
            component,
            size,
            normalized: a.get("normalized") == Some(&Value::Bool(true)),
        })
    }

    /// An accessor's floats: float data, or normalized unsigned bytes and shorts as 0 to 1.
    pub fn floats(&self, accessor: usize, width: usize) -> Result<Vec<f32>> {
        let a = self.locate(accessor, width)?;
        let packed = a.normalized && matches!(a.component, 5121 | 5123);
        if a.component != 5126 && !packed {
            return fail("glTF: attributes must be float or normalized unsigned integers");
        }
        a.components(width)
            .map(|b| {
                let value = match *b {
                    [x] => f32::from(x) / 255.0,
                    [x, y] => f32::from(u16::from_le_bytes([x, y])) / 65535.0,
                    _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                };
                if value.is_finite() {
                    Ok(value)
                } else {
                    fail("glTF: non-finite vertex data")
                }
            })
            .collect()
    }

    /// An accessor's unsigned integers.
    pub fn integers(&self, accessor: usize, width: usize) -> Result<Vec<u32>> {
        let a = self.locate(accessor, width)?;
        if !matches!(a.component, 5121 | 5123 | 5125) {
            return fail("glTF: unsupported integer type");
        }
        Ok(a.components(width)
            .map(|b| b.iter().rev().fold(0, |n, &x| n << 8 | u32::from(x)))
            .collect())
    }

    /// The bytes of an embedded image.
    pub fn image(&self, i: usize) -> Result<&'a [u8]> {
        let image = nth(at(&self.gltf, "images")?, i)?;
        let Some(view) = image.get("bufferView") else {
            return fail("glTF: only images embedded in the GLB are supported");
        };
        Ok(self.view(index(view)?)?.0)
    }
}

fn finite_matrix(m: Mat4) -> Result<Mat4> {
    if m.iter().all(|x| x.is_finite()) {
        Ok(m)
    } else {
        fail("glTF: non-finite node transform")
    }
}

/// A node's own transform. glTF stores columns for column vectors: the same sixteen floats are the client's rows for
/// row vectors.
pub(super) fn node_matrix(node: &Value) -> Result<Mat4> {
    fn read<const N: usize>(node: &Value, key: &str, mut out: [f32; N]) -> Result<[f32; N]> {
        if let Some(value) = node.get(key) {
            for (i, x) in out.iter_mut().enumerate() {
                *x = number(nth(value, i)?)? as f32;
            }
        }
        Ok(out)
    }
    if node.get("matrix").is_some() {
        return finite_matrix(read(node, "matrix", IDENTITY)?);
    }
    let t = read(node, "translation", [0.0; 3])?;
    let s = read(node, "scale", [1.0; 3])?;
    let mut m = rotation_quaternion(read(node, "rotation", [0.0, 0.0, 0.0, 1.0])?);
    for row in 0..3 {
        for column in 0..3 {
            m[row * 4 + column] *= s[row];
        }
        m[12 + row] = t[row];
    }
    finite_matrix(m)
}

/// `local` under `parent`, both as [`node_matrix`] gives them.
pub(super) fn under(local: &Mat4, parent: &Mat4) -> Result<Mat4> {
    finite_matrix(multiply(local, parent))
}
