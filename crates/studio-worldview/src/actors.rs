//! Monsters and NPCs: each template's model found as the game finds it, through the workspace's public looks
//! (`studio_art::legacy::looks`): a monster's id is its row of the monster table (`BinarySData\DBMonsterData.SData`
//! on Episode 8, else `Monster\Monster.SData`), an NPC's type and id its row of `NPC\NpcQuest.SData`; the row's model
//! record names the parts, which are put together posed at the first frame of the model's idle clip.

use std::collections::HashMap;
use std::sync::Arc;

use studio_formats::fb::Value;
use studio_formats::file_name::decode_ansi;
use studio_formats::legacy::looks::{self, EP8_MONSTERS, MONSTERS, Wanted, in_client};
use studio_formats::legacy::{self, ani, reader_of};
use studio_formats::model::{AssemblyPart, PreviewModel, assemble, asset_ref, sample};
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::fields::{get, int_of, tables_of};
use studio_formats::tables::legacy_layout::{LAYOUT, store};
use studio_formats::tables::looks::{Body, ItemLook, NO_MODEL, monster_look, monster_model};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{LayoutStore, TableDocument, raw_file};

use crate::scene::{Builder, Client, Mesh, Model, Texture};

/// The NPC table whose rows name each NPC's model.
const NPCS: &str = r"NPC\NpcQuest.SData";

/// Which monster or NPC a template is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Who {
    Monster(u16),
    Npc(u8, u16),
}

impl Who {
    /// The renderer's name for its model.
    pub fn key(self) -> String {
        match self {
            Who::Monster(id) => format!("monster {id}"),
            Who::Npc(kind, id) => format!("npc {kind}:{id}"),
        }
    }
}

/// A template as drawn: its model (or `None`: a marker stands for it, for the reason `why`), and its name and level.
pub struct Template {
    pub model: Option<(Model, Vec<Texture>)>,
    /// The model's first mesh file, for a pick.
    pub file: String,
    pub why: Option<String>,
    pub name: String,
    pub level: u32,
}

/// The client's tables, each read once.
pub struct Tables {
    store: Option<LayoutStore>,
    page: Option<CodePage>,
    read: HashMap<String, Option<Arc<TableDocument>>>,
}

impl Tables {
    pub fn new() -> Self {
        Self {
            store: store().ok(),
            page: CodePage::from_label("windows-1252").ok(),
            read: HashMap::new(),
        }
    }

    /// The table at `path` in `client`, read as the game reads it; `None` when the client has no such file.
    fn table(&mut self, client: &Client, path: &str) -> Result<Option<Arc<TableDocument>>, String> {
        let key = path.to_ascii_lowercase();
        if let Some(found) = self.read.get(&key) {
            return Ok(found.clone());
        }
        let made = match client.read(in_client(path).as_bytes(), &[]) {
            None => None,
            Some(bytes) => Some(Arc::new(self.open(client, path, &bytes)?)),
        };
        self.read.insert(key, made.clone());
        Ok(made)
    }

    fn open(&self, client: &Client, path: &str, bytes: &[u8]) -> Result<TableDocument, String> {
        let (store, page) = match (&self.store, self.page) {
            (Some(store), Some(page)) => (store, page),
            _ => return Err("the built-in table layout does not read".into()),
        };
        let words = |e: studio_formats::FormatError| format!("{path}: {e}");
        let (folder, name) = path.rsplit_once('\\').unwrap_or(("", path));
        let extension = name.rsplit_once('.').map_or("", |(_, e)| e);
        if let Some(schema) = raw_file::schema_of(extension) {
            let table = raw_file::open(schema, bytes, LAYOUT, store).map_err(words)?;
            return TableDocument::decode(&table, store).map_err(words);
        }
        // An Episode 8 table with its texts beside it (English first); the old file's reading when that refuses.
        let mut newer = None;
        if let Some((format, false)) = Ep8Format::of_name(name, page) {
            let texts = format.texts.and_then(|t| {
                [
                    format!("{folder}\\{t}_USA.SData"),
                    format!("{folder}\\{t}.SData"),
                ]
                .iter()
                .find_map(|p| client.read(in_client(p).as_bytes(), &[]))
            });
            match format.open(bytes, texts.as_deref(), LAYOUT, store) {
                Ok(table) => return TableDocument::decode(&table, store).map_err(words),
                Err(e) => newer = Some(words(e)),
            }
        }
        match studio_formats::sdata::file::open(name, bytes, LAYOUT, store, page) {
            Ok((table, _)) => TableDocument::decode(&table, store).map_err(words),
            Err(e) => Err(newer.unwrap_or_else(|| words(e))),
        }
    }
}

/// `who`'s template, read from `client`. Never fails: what does not draw has a reason.
pub fn template(client: &Client, tables: &mut Tables, who: Who) -> Template {
    let (look, name, level) = match look_of(client, tables, who) {
        Ok(found) => found,
        Err(why) => return unread(why, String::new(), 0),
    };
    match model_of(client, tables, &look) {
        Ok((model, textures, file)) => Template {
            model: Some((model, textures)),
            file,
            why: None,
            name,
            level,
        },
        Err(why) => unread(why, name, level),
    }
}

fn unread(why: String, name: String, level: u32) -> Template {
    Template {
        model: None,
        file: String::new(),
        why: Some(why),
        name,
        level,
    }
}

/// The look of `who`, and its name and level (a monster's).
fn look_of(
    client: &Client,
    tables: &mut Tables,
    who: Who,
) -> Result<(ItemLook, String, u32), String> {
    match who {
        Who::Monster(id) => {
            let doc = match tables.table(client, EP8_MONSTERS)? {
                Some(doc) => doc,
                None => tables
                    .table(client, MONSTERS)?
                    .ok_or_else(|| format!("{MONSTERS} is not in this client"))?,
            };
            let id = usize::from(id);
            let (model, level) =
                monster_model(&doc.schema, &doc.root, id).map_err(|e| e.to_string())?;
            let row = tables_of(&doc.schema, &doc.root, "monsters")
                .ok()
                .and_then(|rows| rows.get(id));
            let name = row
                .and_then(|row| get(&doc.schema, row, "display_name").ok().flatten())
                .map_or(String::new(), |v| match v {
                    Value::String(bytes) => {
                        String::from_utf8(bytes.clone()).unwrap_or_else(|_| decode_ansi(bytes))
                    }
                    _ => String::new(),
                });
            let level = u32::try_from(level).unwrap_or(0);
            Ok((monster_look(id, model, i64::from(level)), name, level))
        }
        Who::Npc(kind, id) => {
            let doc = tables
                .table(client, NPCS)?
                .ok_or_else(|| format!("{NPCS} is not in this client"))?;
            let rows = tables_of(&doc.schema, &doc.root, "npcs").map_err(|e| e.to_string())?;
            let cell = |row, name| int_of(&doc.schema, row, name).ok();
            let model = rows
                .iter()
                .find(|row| {
                    cell(row, "type") == Some(u64::from(kind))
                        && cell(row, "template_id") == Some(u64::from(id))
                })
                .and_then(|row| cell(row, "model"))
                .ok_or_else(|| format!("NPC {kind}:{id} is not in {NPCS}"))?;
            let model = usize::try_from(model).unwrap_or(usize::MAX);
            if model == NO_MODEL {
                return Err(format!("NPC {kind}:{id} has the game's \"no model\""));
            }
            Ok((ItemLook::Npc { model }, String::new(), 0))
        }
    }
}

/// The parts `look` names, read and put together posed at the first frame of its idle clip (as stored when that
/// clip does not read), with their textures, and the first part's file.
fn model_of(
    client: &Client,
    tables: &mut Tables,
    look: &ItemLook,
) -> Result<(Model, Vec<Texture>, String), String> {
    let wanted = Wanted::Look {
        look: *look,
        body: Body::default(),
        bodies: None,
    };
    let drawn = looks::drawn(&wanted, &mut |path: &str| tables.table(client, path))?;
    let mut parts = Vec::with_capacity(drawn.parts.len());
    for part in &drawn.parts {
        let reader = reader_of(&part.mesh)
            .ok_or_else(|| format!("{} is no mesh an old client reads", part.mesh))?;
        let bytes = client
            .read(in_client(&part.mesh).as_bytes(), &[])
            .ok_or_else(|| format!("{} is not in this client", part.mesh))?;
        let model = legacy::read(reader, &bytes, client.episode8, 0)
            .map_err(|e| format!("{}: {e}", part.mesh))?
            .model;
        parts.push(AssemblyPart {
            name: part.mesh.clone(),
            model,
            texture: part
                .texture
                .as_deref()
                .map(|t| asset_ref(in_client(t).as_bytes())),
            unlit: false,
        });
    }
    let file = drawn
        .parts
        .first()
        .map(|p| p.mesh.rsplit('\\').next().unwrap_or(&p.mesh).to_owned())
        .ok_or("its model names no mesh")?;
    let pose = drawn.clips.first().and_then(|clip| {
        let bytes = client.read(in_client(clip).as_bytes(), &[])?;
        Some(sample(&ani::read(&bytes).ok()?, 0.0))
    });
    let assembled: PreviewModel = pose
        .and_then(|pose| assemble(&parts, Some(&pose), false).ok())
        .map_or_else(|| assemble(&parts, None, false), Ok)
        .map_err(|e| e.to_string())?;
    let mut builder = Builder::new(client);
    let model = builder
        .convert(&assembled)
        .ok_or("its meshes draw nothing")?;
    Ok((model, builder.textures, file))
}

/// A small upright box standing on its place, coloured `argb`: what stands for a monster or NPC without a model.
pub fn marker(argb: u32) -> Model {
    let (w, h) = (0.4f32, 2.0f32);
    let colour = f32::from_bits(argb);
    let corners = [
        [-w, 0.0, -w],
        [w, 0.0, -w],
        [w, 0.0, w],
        [-w, 0.0, w],
        [-w, h, -w],
        [w, h, -w],
        [w, h, w],
        [-w, h, w],
    ];
    let vertices = corners
        .iter()
        .map(|p| {
            let n = crate::view::unit(*p).unwrap_or([0.0, 1.0, 0.0]);
            [p[0], p[1], p[2], n[0], n[1], n[2], 0.0, 0.0, colour]
        })
        .collect();
    let indices = vec![
        0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7, 3,
        3, 7, 4, 3, 4, 0,
    ];
    let meshes = vec![Mesh {
        vertices,
        indices,
        texture: None,
    }];
    Model {
        shape: crate::pick::Shape::of(&meshes, [-w, 0.0, -w], [w, h, w]),
        meshes,
        center: [0.0, h / 2.0, 0.0],
        radius: h / 2.0 + 0.1,
        grass: false,
        instances: Vec::new(),
    }
}

/// The instance of a model standing at `place`, facing `degrees` (0 toward +z, 90 toward +x): the models' own front
/// is their -z, as the studio's crowd places them.
pub fn standing(place: [f32; 3], degrees: f32) -> [f32; 12] {
    let a = degrees.to_radians();
    let forward = [-a.sin(), 0.0, -a.cos()];
    let right = [forward[2], 0.0, -forward[0]];
    [
        right[0], right[1], right[2], 0.0, 1.0, 0.0, forward[0], forward[1], forward[2], place[0],
        place[1], place[2],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_standing_instance_is_upright_and_turned() {
        let i = standing([1.0, 2.0, 3.0], 90.0);
        // Facing +x: the model's -z axis points along +x.
        assert!((i[6] + 1.0).abs() < 1e-6 && i[8].abs() < 1e-6, "{i:?}");
        assert_eq!(&i[3..6], &[0.0, 1.0, 0.0]);
        assert_eq!(&i[9..], &[1.0, 2.0, 3.0]);
        let m = marker(0xFFFF_0000);
        assert!(m.meshes[0].indices.iter().all(|&k| (k as usize) < 8));
    }
}
