//! Dungeons (`.DG`) read as the client's `ParseDungeon` reads them and drawn
//! as `DungeonGeometry` builds them.

use super::Cursor;
use super::smod::{Parts, Vertex, count, indices, position, reader, text, texture_notes, vector};
use crate::error::{FormatError, Result};
use crate::model::texture_ref::scene_texture;
use crate::model::{ModelKind, PreviewModel, Space, TextureRef};

fn invalid(message: impl Into<String>) -> FormatError {
    FormatError::invalid(message)
}

struct Mesh {
    lightmap: i32,
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

struct Object {
    texture: usize,
    meshes: Vec<Mesh>,
}

#[derive(Default)]
struct Node {
    objects: Vec<Object>,
    /// The collision mesh's vertex count and indices, when its flag is set.
    collision: Option<(usize, Vec<u16>)>,
}

struct Parser<'a, 'b> {
    r: &'b mut Cursor<'a>,
    textures: usize,
    nodes: Vec<Node>,
}

impl Parser<'_, '_> {
    /// One octree node and, after it, the children its eight flags name, depth first.
    fn node(&mut self, depth: u32) -> Result<()> {
        if depth > 32 || self.nodes.len() >= 10000 {
            return Err(invalid("Login DG octree budget exceeded"));
        }
        let r = &mut *self.r;
        // The centre and the two boxes' corners: checked positions, not drawn.
        for _ in 0..5 {
            vector(r)?;
        }
        let mut node = Node::default();
        for _ in 0..count(r, 10000, 8)? {
            let texture = r.u32()? as usize;
            if texture >= self.textures {
                return Err(invalid("Invalid DG texture index"));
            }
            let mut meshes = Vec::new();
            for _ in 0..count(r, 10000, 12)? {
                let lightmap = r.i32()?;
                let n = count(r, 65536, 44)?;
                let vertices = (0..n)
                    .map(|i| super::smod::vertex(r, i, n, true))
                    .collect::<Result<Vec<_>>>()?;
                meshes.push(Mesh {
                    lightmap,
                    vertices,
                    indices: indices(r)?,
                });
            }
            node.objects.push(Object { texture, meshes });
        }
        let flag = r.u32()?;
        if flag > 1 {
            return Err(invalid("Unsupported login DG collision flag"));
        }
        if flag == 1 {
            let n = count(r, 65536, 12)?;
            for i in 0..n {
                position(r, true, i, n)?;
            }
            node.collision = Some((n, indices(r)?));
        }
        self.nodes.push(node);
        for _ in 0..8 {
            let child = self.r.i32()?;
            if child < 0 {
                return Err(invalid("Negative login DG child flag"));
            }
            if child != 0 {
                self.node(depth + 1)?;
            }
        }
        Ok(())
    }
}

/// A dungeon's octree, its texture names and lightmap count, drawn as the client draws it.
pub(super) fn read(bytes: &[u8]) -> Result<(PreviewModel, String)> {
    let mut r = reader(bytes)?;
    let (_box_min, _box_max) = (vector(&mut r)?, vector(&mut r)?);
    let names = (0..count(&mut r, 10000, 256)?)
        .map(|_| text(&mut r, 256))
        .collect::<Result<Vec<_>>>()?;
    // 005CC213: LightmapCount (+0x208).
    let lightmap_count = r.i32()?;
    if lightmap_count > 1024 {
        return Err(invalid("Login DG lightmap count budget exceeded"));
    }
    let root = r.i32()?;
    if root < 0 {
        return Err(invalid("Negative login DG root flag"));
    }
    let mut parser = Parser {
        r: &mut r,
        textures: names.len(),
        nodes: Vec::new(),
    };
    if root != 0 {
        parser.node(0)?;
    }
    let nodes = parser.nodes;
    if r.left() != 0 {
        return Err(invalid("Unknown trailing login geometry bytes"));
    }

    // DungeonGeometry: a lightmap count of 0 or less loads no lightmap (005C9C8F).
    let lightmaps = lightmap_count.max(0);
    // An empty name is never looked up: its meshes draw untextured.
    let textures: Vec<TextureRef> = names
        .iter()
        .map(|n| {
            let mut t = scene_texture(n);
            if n.is_empty() {
                (t.path, t.problem) = (None, None);
            }
            t
        })
        .collect();
    let mut parts = Parts::default();
    parts.dungeon = true;
    let (mut drawn, mut dropped, mut collision_meshes) = (Vec::new(), 0usize, 0usize);
    for (ni, node) in nodes.iter().enumerate() {
        for (oi, object) in node.objects.iter().enumerate() {
            for (mi, mesh) in object.meshes.iter().enumerate() {
                parts.add(mesh.vertices.len(), &mesh.indices)?;
                let name = format!("node {ni} object {oi} mesh {mi}");
                match parts.finish(name, &mesh.vertices, &mesh.indices) {
                    Some(mut part) => {
                        // An empty name draws untextured.
                        part.texture =
                            (!names[object.texture].is_empty()).then_some(object.texture);
                        // The lightmap is used only when 0 <= index < LightmapCount.
                        part.lightmap = (0..lightmaps)
                            .contains(&mesh.lightmap)
                            .then_some(mesh.lightmap as u32);
                        drawn.push(part);
                    }
                    None => dropped += 1,
                }
            }
        }
        if let Some((n, indices)) = &node.collision {
            parts.add(*n, indices)?;
            collision_meshes += 1;
        }
    }
    let mut notes = vec![format!(
        "dungeon: {} octree nodes; back faces are culled. Lightmaps ({lightmaps}) are separate files, \
         <dir>\\<base>\\<base>_L<index>.dds with <base> the DG name minus its last 3 characters; a missing one binds \
         white",
        nodes.len()
    )];
    if dropped > 0 {
        notes.push(format!(
            "{dropped} render meshes have no triangles and are not drawn"
        ));
    }
    if collision_meshes > 0 {
        notes.push(format!(
            "{collision_meshes} collision meshes are never drawn"
        ));
    }
    texture_notes(&textures, &mut notes);
    Ok((
        PreviewModel {
            kind: ModelKind::Dungeon,
            space: Space::Client,
            meshes: drawn,
            skeleton: None,
            bounds_min: [0.0; 3],
            bounds_max: [0.0; 3],
            textures,
            cull_back_faces: Some(true),
            morph: None,
            vertex_animation: None,
            notes,
        },
        format!(
            "{} octree nodes, {} textures, {lightmaps} lightmaps, 44-byte vertices",
            nodes.len(),
            names.len()
        ),
    ))
}
