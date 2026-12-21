//! A `.glb` put together piece by piece, for the readers of other formats ([`crate::model::fbx`]): what they make is
//! read by [`super::decode`] like any `.glb`, so one set of checks and limits holds for every format taken in.

use serde_json::{Value, json};

use super::write::container;
use crate::error::Result;

const FLOAT: u32 = 5126;
const UNSIGNED_SHORT: u32 = 5123;
const UNSIGNED_INT: u32 = 5125;

fn bytes_of<const N: usize, T: Copy>(values: &[T], le: fn(T) -> [u8; N]) -> Vec<u8> {
    values.iter().flat_map(|v| le(*v)).collect()
}

/// The lowest and highest of each of `width` components.
fn bounds(values: &[f32], width: usize) -> (Vec<f32>, Vec<f32>) {
    let side = |pick: fn(f32, f32) -> f32| {
        (0..width)
            .map(|c| {
                let column = values.iter().skip(c).step_by(width).copied();
                column.reduce(pick).unwrap_or_default()
            })
            .collect()
    };
    (side(f32::min), side(f32::max))
}

#[derive(Default)]
pub(crate) struct Pack {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    pub nodes: Vec<Value>,
    pub meshes: Vec<Value>,
    pub materials: Vec<Value>,
    pub skins: Vec<Value>,
    pub animations: Vec<Value>,
}

impl Pack {
    fn view(&mut self, bytes: &[u8]) -> usize {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.views
            .push(json!({ "buffer": 0, "byteOffset": self.bin.len(), "byteLength": bytes.len() }));
        self.bin.extend_from_slice(bytes);
        self.views.len() - 1
    }

    fn accessor(&mut self, bytes: &[u8], component: u32, kind: &str, count: usize) -> usize {
        let view = self.view(bytes);
        self.accessors.push(json!({
            "bufferView": view, "componentType": component, "count": count, "type": kind
        }));
        self.accessors.len() - 1
    }

    /// Floats, `width` to an element of `kind`.
    pub fn floats(&mut self, values: &[f32], kind: &str, width: usize) -> usize {
        let bytes = bytes_of(values, f32::to_le_bytes);
        self.accessor(&bytes, FLOAT, kind, values.len() / width.max(1))
    }

    /// Floats with the lowest and highest of each component, which glTF asks of positions and of key times.
    pub fn bounded(&mut self, values: &[f32], kind: &str, width: usize) -> usize {
        let at = self.floats(values, kind, width);
        let (low, high) = bounds(values, width);
        self.accessors[at]["min"] = json!(low);
        self.accessors[at]["max"] = json!(high);
        at
    }

    pub fn indices(&mut self, values: &[u32]) -> usize {
        let bytes = bytes_of(values, u32::to_le_bytes);
        self.accessor(&bytes, UNSIGNED_INT, "SCALAR", values.len())
    }

    /// Four joints a vertex.
    pub fn joints(&mut self, values: &[u16]) -> usize {
        let bytes = bytes_of(values, u16::to_le_bytes);
        self.accessor(&bytes, UNSIGNED_SHORT, "VEC4", values.len() / 4)
    }

    /// A PNG or JPEG kept in the file; the number of its texture.
    pub fn picture(&mut self, bytes: &[u8], mime: &str) -> usize {
        let view = self.view(bytes);
        self.images
            .push(json!({ "bufferView": view, "mimeType": mime }));
        self.images.len() - 1
    }

    /// The whole file, its scene showing the nodes `roots`.
    pub fn finish(self, roots: &[usize], generator: &str) -> Result<Vec<u8>> {
        let textures: Vec<_> = (0..self.images.len())
            .map(|i| json!({ "sampler": 0, "source": i }))
            .collect();
        let mut gltf = json!({
            "asset": { "version": "2.0", "generator": generator },
            "scene": 0,
            "scenes": [{ "nodes": roots }],
            "samplers": [{ "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 }],
            "buffers": [{ "byteLength": self.bin.len().next_multiple_of(4) }],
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
