//! An old client's map made ready to draw: its terrain, its placed models and their textures, read with the workspace's
//! public readers from a `data.sah`/`data.saf` pair or a folder of the client's files. A model or texture that is
//! missing or does not read is skipped and counted, never fatal.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use studio_formats::archive::ClientArchive;
use studio_formats::archive::folder::list_folder;
use studio_formats::file_name::{basename, encode_ansi, fold, id_of};
use studio_formats::legacy::{self, reader_of};
use studio_formats::model::texture_ref::original_dds_name;
use studio_formats::texture::import::read_image;
use studio_formats::texture::legacy_read::client_alpha;
use studio_formats::texture::legacy_write::level0;
use studio_formats::world::scene::{
    PLACEMENT_LISTS, PlacementKind, PlacementOutcome, TERRAIN_CELL, World, WorldModel,
    placement_basis,
};

use crate::effects::{Effects, PartOf, Record, Row, factor};
use crate::pick::{Shape, placed};
use crate::protocol::Open;
use crate::view::{V3, add, cross, scale, sub, unit};

/// The most grass placed; beyond it every n-th is kept.
const MOST_GRASS: usize = 100_000;

/// The largest texture side uploaded (Direct3D 11's limit).
const MOST_TEXTURE_SIDE: u32 = 16384;

#[derive(Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The terrain cells of one material slot.
pub struct Part {
    pub texture: Option<usize>,
    /// World units per texture repeat.
    pub tile: f32,
    pub indices: Vec<u32>,
}

pub struct Terrain {
    pub side: u32,
    pub heights: Vec<f32>,
    /// Position, normal.
    pub vertices: Vec<[f32; 6]>,
    pub parts: Vec<Part>,
}

#[derive(Clone)]
pub struct Mesh {
    /// Position, normal, uv, then the vertex colour's bits (`0xAARRGGBB`).
    pub vertices: Vec<[f32; 9]>,
    pub indices: Vec<u32>,
    pub texture: Option<usize>,
}

#[derive(Clone)]
pub struct Model {
    pub meshes: Vec<Mesh>,
    /// Model-space centre and radius of its box.
    pub center: V3,
    pub radius: f32,
    /// One per placement: right, up, forward, position.
    pub instances: Vec<[f32; 12]>,
    /// Placed by the grass list: drawn near the eye only.
    pub grass: bool,
    /// Its box and triangles, for a pick.
    pub shape: Arc<Shape>,
}

/// A placement a `pick` can name.
#[derive(Debug, Clone, PartialEq)]
pub struct Pickable {
    pub list: u8,
    pub kind: String,
    pub row: u32,
    pub model: String,
    pub center: V3,
    pub radius: f32,
    /// Its placement (right, up, forward, position) and its model's shape: what the pick tests after the sphere.
    pub instance: [f32; 12],
    pub shape: Arc<Shape>,
}

pub struct Scene {
    pub map: u16,
    /// The field's side in game units; 0 for a dungeon.
    pub side: u32,
    pub terrain: Option<Terrain>,
    pub textures: Vec<Texture>,
    pub models: Vec<Model>,
    pub picks: Vec<Pickable>,
    /// Fog start and end, in world units.
    pub fog: [f32; 2],
    /// The map's effects, when its effect file reads.
    pub effects: Option<Effects>,
    pub skipped_models: u32,
    pub skipped_textures: u32,
}

impl Scene {
    /// The ground's height at `x`, `z` (0 off the field or in a dungeon).
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        self.terrain.as_ref().map_or(0.0, |t| t.height_at(x, z))
    }
}

impl Terrain {
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let last = self.side.saturating_sub(1) as f32;
        let (c, r) = (
            (x / TERRAIN_CELL).clamp(0.0, last),
            (z / TERRAIN_CELL).clamp(0.0, last),
        );
        let at = |r: f32, c: f32| {
            let i = r as usize * self.side as usize + c as usize;
            self.heights.get(i).copied().unwrap_or(0.0)
        };
        let (c0, r0) = (c.floor(), r.floor());
        let (c1, r1) = ((c0 + 1.0).min(last), (r0 + 1.0).min(last));
        let (fc, fr) = (c - c0, r - r0);
        let near = at(r0, c0) * (1.0 - fc) + at(r0, c1) * fc;
        let far = at(r1, c0) * (1.0 - fc) + at(r1, c1) * fc;
        near * (1.0 - fr) + far * fr
    }
}

/// An opened client: its files by name, and its files by their last name for textures kept elsewhere.
pub struct Client {
    archive: ClientArchive,
    ids: HashMap<u64, usize>,
    names: HashMap<Vec<u8>, usize>,
    pub(crate) episode8: bool,
}

/// Used by the archive to tell that the file it holds is the one its path names.
fn is_at(file: &std::fs::File, path: &Path) -> std::io::Result<bool> {
    Ok(same_file::Handle::from_path(path)? == same_file::Handle::from_file(file.try_clone()?)?)
}

impl Client {
    /// A `data.sah`, a `data.saf` (its `data.sah` beside it) or a folder of a client's files.
    pub fn open(source: &Path) -> Result<Self, String> {
        let archive = if source.is_dir() {
            let listing = list_folder(source).map_err(|e| e.to_string())?;
            ClientArchive::from_extracted(source, &listing, 0)
        } else {
            let extension = source.extension().and_then(|e| e.to_str());
            if !extension
                .is_some_and(|e| e.eq_ignore_ascii_case("sah") || e.eq_ignore_ascii_case("saf"))
            {
                return Err(
                    "This view reads old clients only (data.sah, data.saf or a data folder)".into(),
                );
            }
            ClientArchive::from_sah_with_keys(&source.with_extension("sah"), is_at, &[])
        }
        .map_err(|e| e.to_string())?;
        let episode8 = !archive.client().is_folder() && archive.client().index().version == 1;
        let mut ids = HashMap::new();
        let mut names = HashMap::new();
        for (i, entry) in archive.entries().iter().enumerate() {
            if entry.id != 0 {
                ids.insert(entry.id, i);
                names.insert(fold(basename(&entry.name)), i);
            }
        }
        Ok(Self {
            archive,
            ids,
            names,
            episode8,
        })
    }

    /// The entry named `path` (any case), under a root folder `data` too.
    fn find(&self, path: &[u8]) -> Option<usize> {
        let under_data = [b"data\\".as_slice(), path].concat();
        (self
            .ids
            .get(&id_of(path))
            .or_else(|| self.ids.get(&id_of(&under_data))))
        .copied()
    }

    /// The file `path`, or the first of its last names found anywhere in the client.
    pub(crate) fn read(&self, path: &[u8], elsewhere: &[&[u8]]) -> Option<Vec<u8>> {
        let entry = self.find(path).or_else(|| {
            elsewhere
                .iter()
                .find_map(|name| self.names.get(&fold(name)).copied())
        })?;
        self.archive.read_entry(entry).ok()
    }

    /// The numbers of the client's `world\<n>.wld` maps, rising.
    #[cfg(test)]
    pub fn maps(&self) -> Vec<u16> {
        let mut maps: Vec<u16> = (0..self.archive.entries().len())
            .filter_map(|i| {
                let name = self.archive.display_name(i).to_ascii_lowercase();
                let name = name.strip_prefix("data\\").unwrap_or(&name);
                name.strip_prefix("world\\")?
                    .strip_suffix(".wld")?
                    .parse()
                    .ok()
            })
            .collect();
        maps.sort_unstable();
        maps.dedup();
        maps
    }
}

/// Reads the map `open` names and makes it ready to draw.
pub fn load(open: &Open) -> Result<(Scene, Client), String> {
    let client = Client::open(&open.source)?;
    let name = format!("world\\{}.wld", open.map);
    let bytes = match &open.world {
        Some(world) => {
            let file = world
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            if !file.eq_ignore_ascii_case(&format!("{}.wld", open.map)) {
                return Err(format!(
                    "world must be named {0}.wld, the file of map {0}",
                    open.map
                ));
            }
            std::fs::read(world).map_err(|e| format!("{}: {e}", world.display()))?
        }
        None => client
            .read(name.as_bytes(), &[])
            .ok_or_else(|| format!("This client has no map {} ({name} is not in it)", open.map))?,
    };
    let world = match legacy::world::read(&name, &bytes, client.episode8) {
        Ok(opened) => match opened.value {
            WorldModel::World(world) => world,
            _ => return Err(format!("{name} is not a map")),
        },
        Err(e) => return Err(format!("Map {} does not read: {e}", open.map)),
    };
    let scene = Builder::new(&client).build(open.map, &world);
    Ok((scene, client))
}

/// Makes a scene, reading each model and texture once.
pub(crate) struct Builder<'a> {
    client: &'a Client,
    pub(crate) textures: Vec<Texture>,
    texture_at: HashMap<Vec<u8>, Option<usize>>,
    models: Vec<Model>,
    model_at: HashMap<Vec<u8>, Option<usize>>,
    skipped_models: u32,
    skipped_textures: u32,
}

impl<'a> Builder<'a> {
    pub(crate) fn new(client: &'a Client) -> Self {
        Self {
            client,
            textures: Vec::new(),
            texture_at: HashMap::new(),
            models: Vec::new(),
            model_at: HashMap::new(),
            skipped_models: 0,
            skipped_textures: 0,
        }
    }

    fn build(mut self, map: u16, world: &World) -> Scene {
        let terrain = self.terrain(world);
        let mut picks = Vec::new();
        for (list, info) in PLACEMENT_LISTS.iter().enumerate() {
            let Some(placed) = world.placements.get(list) else {
                continue;
            };
            let kind = serde_json::to_value(info.kind)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
            let grass = info.kind == PlacementKind::Grass;
            // A field can place hundreds of thousands of grass: every n-th is kept, as the studio does.
            let step = if grass {
                placed.rows.len().div_ceil(MOST_GRASS).max(1)
            } else {
                1
            };
            for (row, place) in placed.rows.iter().enumerate().step_by(step) {
                let Some(name) = placed.names.get(place.index as usize) else {
                    continue;
                };
                let path = [info.folder.as_bytes(), b"\\", name].concat();
                let Some((center, radius, instance, shape)) = self.place(&path, &place.placement)
                else {
                    continue;
                };
                if let (true, Some(model)) = (grass, self.model(&path)) {
                    self.models[model].grass = true;
                }
                picks.push(Pickable {
                    list: list as u8,
                    kind: kind.clone(),
                    row: row as u32,
                    model: studio_formats::file_name::decode_ansi(name),
                    center,
                    radius,
                    instance,
                    shape,
                });
            }
        }
        for object in &world.objects {
            let path = [b"Entity\\Object\\".as_slice(), &object.model].concat();
            self.place(&path, &object.placement);
        }
        if !world.field && !world.layout.is_empty() {
            let path = [b"World\\Dungeon\\".as_slice(), &world.layout].concat();
            if let Some(model) = self.model(&path) {
                self.models[model]
                    .instances
                    .push([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
            }
        }
        let water = self.water(world);
        let effects = match self.effects(world) {
            Some(mut effects) => {
                effects.water = water;
                Some(effects)
            }
            None => water.map(|water| Effects {
                records: Vec::new(),
                rows: Vec::new(),
                water: Some(water),
                clock: 0.0,
            }),
        };
        let side = if terrain.is_some() { world.extent } else { 0 };
        let fog = match (world.fog_start, world.fog_end) {
            (start, end) if start.is_finite() && end.is_finite() && 0.0 <= start && start < end => {
                [start, end]
            }
            _ => [side.max(1024) as f32 * 0.4, side.max(1024) as f32],
        };
        self.models.retain(|m| !m.instances.is_empty());
        Scene {
            map,
            side,
            terrain,
            textures: self.textures,
            models: self.models,
            picks,
            fog,
            effects,
            skipped_models: self.skipped_models,
            skipped_textures: self.skipped_textures,
        }
    }

    /// Places the model `path`: its world-space bounding sphere, its instance and its shape, or `None` when it is not
    /// drawn.
    fn place(
        &mut self,
        path: &[u8],
        placement: &studio_formats::world::codec::Object,
    ) -> Option<(V3, f32, [f32; 12], Arc<Shape>)> {
        let PlacementOutcome::Placed(basis) = placement_basis(placement) else {
            return None;
        };
        let model = self.model(path)?;
        let v = |v: studio_formats::world::codec::Vec3| [v.x, v.y, v.z];
        let (right, up, forward, position) = (
            v(basis.right),
            v(basis.up),
            v(basis.forward),
            v(basis.position),
        );
        let model = &mut self.models[model];
        let instance = [
            right[0],
            right[1],
            right[2],
            up[0],
            up[1],
            up[2],
            forward[0],
            forward[1],
            forward[2],
            position[0],
            position[1],
            position[2],
        ];
        model.instances.push(instance);
        let center = placed(&instance, model.center);
        Some((center, model.radius, instance, model.shape.clone()))
    }

    /// The model `path`, read once; `None` (counted once) when it is missing or does not read.
    fn model(&mut self, path: &[u8]) -> Option<usize> {
        let key = fold(path);
        if let Some(found) = self.model_at.get(&key) {
            return *found;
        }
        let made = self.read_model(path);
        if made.is_none() {
            self.skipped_models += 1;
        }
        let at = made.map(|model| {
            self.models.push(model);
            self.models.len() - 1
        });
        self.model_at.insert(key, at);
        at
    }

    fn read_model(&mut self, path: &[u8]) -> Option<Model> {
        let text = studio_formats::file_name::decode_ansi(path);
        let reader = reader_of(&text)?;
        let bytes = self.client.read(path, &[])?;
        let model = legacy::read(reader, &bytes, self.client.episode8, 0)
            .ok()?
            .model;
        self.convert(&model)
    }

    /// `model`'s meshes as drawn, each texture read once; `None` when no mesh draws.
    pub(crate) fn convert(&mut self, model: &studio_formats::model::PreviewModel) -> Option<Model> {
        let textures: Vec<Option<usize>> = (model.textures.iter())
            .map(|t| {
                let path = t.path.as_deref().and_then(encode_ansi)?;
                self.texture(&path, &[&t.name_bytes])
            })
            .collect();
        let meshes = model
            .meshes
            .iter()
            .filter(|m| !m.indices.is_empty())
            .map(|m| Mesh {
                vertices: (0..m.positions.len() / 3)
                    .map(|k| {
                        let p = &m.positions[k * 3..k * 3 + 3];
                        let n = m.normals.get(k * 3..k * 3 + 3).unwrap_or(&[0.0, 1.0, 0.0]);
                        let uv = m.uvs.get(k * 2..k * 2 + 2).unwrap_or(&[0.0, 0.0]);
                        let colour = m.colors.get(k).copied().unwrap_or(0xFFFF_FFFF);
                        [
                            p[0],
                            p[1],
                            p[2],
                            n[0],
                            n[1],
                            n[2],
                            uv[0],
                            uv[1],
                            f32::from_bits(colour),
                        ]
                    })
                    .collect(),
                indices: m.indices.clone(),
                texture: m.texture.and_then(|t| textures.get(t).copied().flatten()),
            })
            .filter(|m| m.indices.iter().all(|&i| (i as usize) < m.vertices.len()))
            .collect::<Vec<_>>();
        if meshes.is_empty() {
            return None;
        }
        let (lo, hi) = (model.bounds_min, model.bounds_max);
        let center = scale(add(lo, hi), 0.5);
        let radius = (dot3(sub(hi, lo)).sqrt() * 0.5).max(0.5);
        Some(Model {
            shape: Shape::of(&meshes, lo, hi),
            meshes,
            center,
            radius,
            instances: Vec::new(),
            grass: false,
        })
    }

    /// The texture `path` (or one of the `elsewhere` last names anywhere in the client), read once.
    fn texture(&mut self, path: &[u8], elsewhere: &[&[u8]]) -> Option<usize> {
        let key = fold(path);
        if let Some(found) = self.texture_at.get(&key) {
            return *found;
        }
        let made = self.read_texture(path, elsewhere);
        if made.is_none() {
            self.skipped_textures += 1;
        }
        let at = made.map(|texture| {
            self.textures.push(texture);
            self.textures.len() - 1
        });
        self.texture_at.insert(key, at);
        at
    }

    fn read_texture(&self, path: &[u8], elsewhere: &[&[u8]]) -> Option<Texture> {
        let mut names = vec![basename(path)];
        names.extend(elsewhere.iter().map(|n| basename(n)));
        let bytes = self.client.read(path, &names)?;
        let name = studio_formats::file_name::decode_ansi(path);
        let extension = name.rsplit_once('.').map_or("dds", |(_, e)| e);
        let image = read_image(&bytes, extension).ok()?;
        let mut rgba = level0(&image).ok()?;
        client_alpha(&bytes, &mut rgba);
        let fits = (1..=MOST_TEXTURE_SIDE).contains(&image.width)
            && (1..=MOST_TEXTURE_SIDE).contains(&image.height)
            && rgba.len() == image.width as usize * image.height as usize * 4;
        fits.then_some(Texture {
            width: image.width,
            height: image.height,
            rgba,
        })
    }

    /// The map's effect rows, each playing its sequence of the map's effect file (`Effect\<name>`, else the name
    /// anywhere in the client); `None` when there are none or the file does not read.
    fn effects(&mut self, world: &World) -> Option<Effects> {
        use studio_formats::effect::eft::summarize;
        use studio_formats::effect::lookup::effect_mesh_folder;
        if world.effects.is_empty() || world.effect_file.is_empty() {
            return None;
        }
        let path = [b"Effect\\".as_slice(), &world.effect_file].concat();
        let bytes = self.client.read(&path, &[basename(&world.effect_file)])?;
        let eft = legacy::effect::eft(&bytes).ok()?;
        let summary = summarize(&eft, &effect_mesh_folder(&path));
        // Each `.3DE` the records name, read once.
        let meshes: Vec<Option<crate::effects::Mesh>> = (summary.meshes.iter())
            .map(|m| {
                let path = encode_ansi(&m.lookup.path)?;
                let bytes = self.client.read(&path, &[])?;
                let mesh = legacy::effect::read(&m.lookup.path, &bytes).ok()?.mesh?;
                let mut frames: Vec<_> = (mesh.frames.into_iter())
                    .map(|f| (f.keyframe as f32, f.positions, f.uvs))
                    .collect();
                if frames.is_empty() {
                    frames.push((0.0, mesh.positions, mesh.uvs));
                }
                Some(crate::effects::Mesh {
                    frames,
                    indices: mesh.indices,
                })
            })
            .collect();
        let records = (summary.records.iter())
            .map(|r| Record {
                eft: r.record.clone(),
                frames: (r.texture_frames.iter())
                    .map(|t| {
                        let name = eft.textures.get((*t)?)?;
                        let path = [b"Effect\\DDS\\".as_slice(), name].concat();
                        self.texture(&path, &[])
                    })
                    .collect(),
                blend: r
                    .blend
                    .drawn_as
                    .and_then(|[s, d]| Some([factor(s)?, factor(d)?])),
                mesh: r.mesh.and_then(|m| meshes.get(m).cloned().flatten()),
            })
            .collect();
        let rows = (world.effects.iter().enumerate())
            .filter_map(|(k, row)| {
                let placement = studio_formats::world::codec::Object {
                    position: row.position,
                    forward: row.forward,
                    up: row.up,
                };
                let PlacementOutcome::Placed(b) = placement_basis(&placement) else {
                    return None;
                };
                let sequence = eft.sequences.get(usize::try_from(row.sequence).ok()?)?;
                let parts = (sequence.entries.iter())
                    .map_while(|e| {
                        let record = usize::try_from(e.effect_id).ok()?;
                        (record < eft.records.len()).then_some(PartOf {
                            record,
                            delay: e.time,
                        })
                    })
                    .collect();
                let v = |v: studio_formats::world::codec::Vec3| [v.x, v.y, v.z];
                let (r, u, f, p) = (v(b.right), v(b.up), v(b.forward), v(b.position));
                let basis = [
                    r[0], r[1], r[2], u[0], u[1], u[2], f[0], f[1], f[2], p[0], p[1], p[2],
                ];
                Some(Row::new(basis, parts, k as u32))
            })
            .collect();
        Some(Effects {
            records,
            rows,
            water: None,
            clock: 0.0,
        })
    }

    /// The `.wtr` the world names (`World\\<name>`, else the name anywhere), its frames from `Entity\\Water`.
    fn water(&mut self, world: &World) -> Option<crate::effects::Water> {
        if world.water.is_empty() {
            return None;
        }
        let path = [b"World\\".as_slice(), &world.water].concat();
        let bytes = self.client.read(&path, &[basename(&world.water)])?;
        let name = studio_formats::file_name::decode_ansi(&path);
        let WorldModel::WaterLayout(layout) =
            legacy::world::read(&name, &bytes, self.client.episode8)
                .ok()?
                .value
        else {
            return None;
        };
        let frames = (layout.textures.iter())
            .map(|t| {
                let path = [b"Entity\\Water\\".as_slice(), t].concat();
                (!t.is_empty()).then(|| self.texture(&path, &[])).flatten()
            })
            .collect();
        Some(crate::effects::Water {
            frames,
            colour: layout.color,
            interval: layout.interval,
            tile: layout.tile,
        })
    }

    /// The field's grid: one vertex per sample, the cells grouped by their material slot.
    fn terrain(&mut self, world: &World) -> Option<Terrain> {
        let t = world.terrain()?;
        let side = t.side as usize;
        let heights = t.heights_y();
        let at = |r: usize, c: usize| heights[r.min(side - 1) * side + c.min(side - 1)];
        let vertices = (0..side * side)
            .map(|i| {
                let (r, c) = (i / side, i % side);
                let dx = at(r, c + 1) - at(r, c.saturating_sub(1));
                let dz = at(r + 1, c) - at(r.saturating_sub(1), c);
                let normal = unit(cross(
                    [0.0, dz, 2.0 * TERRAIN_CELL],
                    [2.0 * TERRAIN_CELL, dx, 0.0],
                ))
                .unwrap_or([0.0, 1.0, 0.0]);
                [
                    c as f32 * TERRAIN_CELL,
                    heights[i],
                    r as f32 * TERRAIN_CELL,
                    normal[0],
                    normal[1],
                    normal[2],
                ]
            })
            .collect();
        let mut parts: Vec<Part> = (world.layers.iter())
            .map(|layer| {
                let texture = (!layer.texture.is_empty())
                    .then(|| {
                        let dds = original_dds_name(&layer.texture, 5);
                        let path = [b"Terrain\\detail\\".as_slice(), &dds].concat();
                        self.texture(&path, &[&layer.texture])
                    })
                    .flatten();
                Part {
                    texture,
                    tile: if layer.tile_size > 0.0 {
                        layer.tile_size
                    } else {
                        8.0
                    },
                    indices: Vec::new(),
                }
            })
            .collect();
        // Cells whose slot names no layer are drawn plain.
        parts.push(Part {
            texture: None,
            tile: 8.0,
            indices: Vec::new(),
        });
        let plain = parts.len() - 1;
        for r in 0..side - 1 {
            for c in 0..side - 1 {
                let corner = (r * side + c) as u32;
                let slot = usize::from(t.materials[r * side + c]).min(plain);
                let (a, b, d, e) = (
                    corner,
                    corner + 1,
                    corner + side as u32,
                    corner + side as u32 + 1,
                );
                parts[slot].indices.extend_from_slice(&[a, d, b, b, d, e]);
            }
        }
        parts.retain(|p| !p.indices.is_empty());
        Some(Terrain {
            side: t.side,
            heights,
            vertices,
            parts,
        })
    }
}

fn dot3(v: V3) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}
