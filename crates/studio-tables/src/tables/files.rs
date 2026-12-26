//! The files the tables name: the meshes, textures and clips of the character tables ([`named`]), the icon sheets of
//! items, skills and products ([`sheets`]), and the models items, monsters and NPCs pick ([`picks`]). Each by the
//! routes the grid and F6 use. Which rows of a character table something draws says [`Uses`]. Nothing is opened here.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::TableDocument;
use super::characters::{CharFile, HAIR, ItemUse, item_rows, item_uses, stem};
use super::icons::{IconCell, IconRule, row_icon};
use super::looks::{
    FIRST_PET, HELMET, ItemLook, NO_MODEL, PARTS, action_clip, costume_rows_of, item_row_look,
    mesh_path, monster_model, wing_catalog, worn_part,
};
use super::model_choices::{Group, Pick, Source, row_pick};
use super::models::{bytes, int, item_model_assets, item_row_model, name_bytes, tables};
use super::path::{Path, Step};
use super::text::show_utf8;
use crate::error::Result;
use crate::fb::Table;
use crate::table_kind::fourcc_text;

/// A file a row names, by its path in the pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The row.
    pub path: Path,
    pub file: String,
}

/// What a character table names.
#[derive(Debug, Default)]
pub struct CharFiles {
    /// By its rows.
    pub rows: Vec<Named>,
    /// Every mesh and texture of its lists, also one that no row uses, and the textures of dropped items.
    pub listed: Vec<String>,
}

/// A costume of the costume table.
#[derive(Debug, Clone)]
pub struct Costume {
    /// Its table's place in the documents given to [`Uses::read`], and its row there.
    pub doc: usize,
    pub row: usize,
    /// The part rows it draws.
    parts: [usize; 6],
    /// The items that are it, by their key.
    pub items: Vec<u64>,
}

/// What draws a row of a character table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Something else than a costume does: a monster, an NPC, a bare body, or `item`.
    pub alone: bool,
    /// The first item that does, not as a costume.
    pub item: Option<u64>,
    pub costumes: Vec<usize>,
}

impl Drawn {
    pub fn by(item: Option<u64>) -> Self {
        Self {
            alone: true,
            item,
            costumes: Vec::new(),
        }
    }
}

/// The rows of the character tables that the items, monsters, NPCs and costumes draw.
#[derive(Debug, Default)]
pub struct Uses {
    items: Vec<ItemUse>,
    costumes: HashMap<usize, Costume>,
    monsters: HashSet<usize>,
    npcs: HashSet<usize>,
    /// Of `Character\Wing`, and of the second wing folder, `Character\WingEp8`.
    wings: [HashSet<usize>; 2],
    /// The monster templates that wing items name, and which of the two catalogs each reads.
    worn: HashMap<usize, [bool; 2]>,
}

impl Uses {
    /// Reads them from `docs`. `sdata`: an old client's, whose wings are all in `Character\Wing`. `last_row`: whether
    /// the costume table at that place in `docs` is Episode 8's own, where the last record of a costume model is the
    /// one the game takes ([`costume_rows_of`]); the older file's is the first.
    pub fn read(
        docs: &[&TableDocument],
        sdata: bool,
        last_row: &dyn Fn(usize) -> bool,
    ) -> Result<Self> {
        let of = |id: &'static [u8; 4]| docs.iter().filter(move |d| d.schema_id == *id);
        let mut out = Self::default();
        let mut templates = HashSet::new();
        for doc in of(b"ITEM") {
            let (schema, root) = (&doc.schema, &doc.root);
            out.items.extend(item_uses(doc));
            let list = [Step::Field("items".to_owned())];
            for row in 0..tables(schema, root, "items")?.len() {
                let look = item_row_model("ITEM", schema, root, &list, row)
                    .and_then(|(kind, model)| item_row_look(schema, root, row, kind, model));
                match look {
                    Ok((ItemLook::Pet { model }, _)) => {
                        templates.insert(FIRST_PET + model);
                    }
                    Ok((ItemLook::Wing { monster, episode8 }, _)) => {
                        out.worn.entry(monster).or_default()[usize::from(episode8 && !sdata)] =
                            true;
                        templates.insert(monster);
                    }
                    _ => {}
                }
            }
        }
        let costumes = docs.iter().enumerate();
        for (at, doc) in costumes.filter(|(_, d)| d.schema_id == *b"DLCL") {
            let records = tables(&doc.schema, &doc.root, "records")?;
            for (row, record) in records.iter().enumerate() {
                let Ok(model) = usize::try_from(int(&doc.schema, record, "index")?) else {
                    continue;
                };
                let last = last_row(at);
                let Some(parts) = costume_rows_of(&doc.schema, &doc.root, model, last)? else {
                    continue;
                };
                let costume = Costume {
                    doc: at,
                    row,
                    parts,
                    items: Vec::new(),
                };
                match out.costumes.get(&model) {
                    // The first table that has the model keeps it; within Episode 8's, a later row replaces it.
                    Some(held) if held.doc != at || !last => {}
                    _ => {
                        out.costumes.insert(model, costume);
                    }
                }
            }
        }
        for item in &out.items {
            let model = item.is_costume();
            if let Some(costume) = model.and_then(|model| out.costumes.get_mut(&model)) {
                costume.items.push(item.key);
            }
        }
        for doc in of(b"MONS") {
            let rows = tables(&doc.schema, &doc.root, "monsters")?;
            for (id, row) in rows.iter().enumerate() {
                if unnamed(doc, row) && !templates.contains(&id) {
                    continue;
                }
                let (model, level) = monster_model(&doc.schema, &doc.root, id)?;
                if level == 1000 {
                    for episode8 in out.wing_lists(id) {
                        out.wings[usize::from(episode8)].insert(model);
                    }
                } else {
                    out.monsters.insert(model);
                }
            }
        }
        for doc in of(b"NACT").chain(of(b"NPCQ").filter(|_| sdata)) {
            for (_, pick) in picks(doc, sdata, &out)? {
                if pick.model != NO_MODEL {
                    out.npcs.insert(pick.model);
                }
            }
        }
        Ok(out)
    }

    /// Whether the wings of template `id` read `Character\WingEp8`: both, as its items say; one that no item names reads
    /// the old list.
    fn wing_lists(&self, id: usize) -> impl Iterator<Item = bool> + use<> {
        let [old, new] = self.worn.get(&id).copied().unwrap_or([true, false]);
        [(old, false), (new, true)]
            .into_iter()
            .filter_map(|(read, episode8)| read.then_some(episode8))
    }

    pub fn costume(&self, model: usize) -> Option<&Costume> {
        self.costumes.get(&model)
    }

    /// The rows of the character table `doc` at `path` that something draws, each with what does; `None` when the tables do not say: the player picks a hair and a face, and the game's code names an action
    /// by its number.
    pub fn of(&self, doc: &TableDocument, path: &str) -> Option<HashMap<usize, Drawn>> {
        if doc.schema_id == *b"ALT_" {
            return None;
        }
        let file = CharFile::of(path);
        let models = |of: &HashSet<usize>| of.iter().map(|row| (*row, Drawn::by(None))).collect();
        let mut rows: HashMap<usize, Drawn> = HashMap::new();
        match file {
            CharFile::Part { part, .. } if part == HAIR || PARTS[part] == "face" => return None,
            CharFile::Part { part, .. } if part != HELMET => {
                // The bare part.
                rows.insert(0, Drawn::by(None));
            }
            CharFile::Part { .. } | CharFile::Item(_) | CharFile::Mounts(_) => {}
            CharFile::Monsters => return Some(models(&self.monsters)),
            CharFile::Npcs => return Some(models(&self.npcs)),
            CharFile::Wings => return Some(models(&self.wings[0])),
            CharFile::Other if stem(path) == stem(wing_catalog(1000, true).1) => {
                return Some(models(&self.wings[1]));
            }
            CharFile::Other => {}
        }
        for (row, item) in item_rows(file, &self.items) {
            rows.entry(row).or_insert_with(|| Drawn::by(Some(item)));
        }
        if let CharFile::Part { body, part } = file {
            let worn: BTreeSet<usize> = self.items.iter().filter_map(|i| i.costume(body)).collect();
            for model in worn {
                if let Some(costume) = self.costumes.get(&model) {
                    let drawn = rows.entry(costume.parts[part]).or_default();
                    drawn.costumes.push(model);
                }
            }
        }
        Some(rows)
    }

    /// Every item and costume that draws a row of the character table `doc` at `path`, one line for each: what
    /// [`Uses::of`] gathers per row, with all of them and not the first alone. A monster's, an NPC's and a wing's
    /// rows are named by their own picks ([`picks`]) and are not repeated here; `None` where [`Uses::of`] is.
    pub fn drawn_by(&self, doc: &TableDocument, path: &str) -> Option<Vec<(usize, By)>> {
        if doc.schema_id == *b"ALT_" {
            return None;
        }
        let file = CharFile::of(path);
        if let CharFile::Part { part, .. } = file
            && (part == HAIR || PARTS[part] == "face")
        {
            return None;
        }
        let mut out: Vec<(usize, By)> = item_rows(file, &self.items)
            .map(|(row, item)| (row, By::Item(item)))
            .collect();
        if let CharFile::Part { body, part } = file {
            let worn: BTreeSet<usize> = self.items.iter().filter_map(|i| i.costume(body)).collect();
            for model in worn {
                if let Some(costume) = self.costumes.get(&model) {
                    out.push((costume.parts[part], By::Costume(model)));
                }
            }
        }
        Some(out)
    }
}

/// What draws a row of a character table ([`Uses::drawn_by`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum By {
    /// The item of this key.
    Item(u64),
    /// The costume of this number.
    Costume(usize),
}

fn step(list: &str, row: usize) -> Path {
    vec![Step::Field(list.to_owned()), Step::Index(row)]
}

/// The files of the character table `doc` (`MLT_`, `ITM_`, `MON_`, `ALT_`), which lies in `folder`; `None` for any other
/// table.
pub fn named(doc: &TableDocument, folder: &str) -> Result<Option<CharFiles>> {
    let (schema, root) = (&doc.schema, &doc.root);
    let id = &doc.schema_id;
    let mut out = CharFiles::default();
    let mut add = |list: &str, row: usize, file: String| {
        let path = step(list, row);
        out.rows.push(Named { path, file });
    };
    match id {
        b"MLT_" | b"ITM_" => {
            for row in 0..tables(schema, root, "entries")?.len() {
                // An entry without a mesh draws nothing.
                let files = match id {
                    b"MLT_" => worn_part(folder, schema, root, row)?.map(|p| (p.mesh, p.texture)),
                    _ => item_model_assets(u32::try_from(row).unwrap_or(u32::MAX), schema, root)
                        .ok()
                        .map(|(mesh, texture, _)| (mesh, texture)),
                };
                let Some((mesh, texture)) = files else {
                    continue;
                };
                for file in std::iter::once(mesh).chain(texture) {
                    if !file.ends_with('\\') {
                        add("entries", row, file);
                    }
                }
            }
            let own = if id == b"MLT_" { "3DC" } else { "3DO" };
            for mesh in tables(schema, root, "meshes")? {
                let name = name_bytes(schema, mesh, "bytes")?;
                // Dropped, an item has the texture of its mesh's name.
                if let Some((drop, "3DO" | "3do")) = name.rsplit_once('.') {
                    out.listed.push(format!("{folder}\\DDS\\{drop}.DDS"));
                }
                out.listed.push(mesh_path(folder, own, &name));
            }
            for texture in tables(schema, root, "textures")? {
                let name = name_bytes(schema, texture, "bytes")?;
                out.listed.push(format!("{folder}\\DDS\\{name}"));
            }
        }
        b"MON_" => {
            for (row, record) in tables(schema, root, "records")?.iter().enumerate() {
                for part in tables(schema, record, "parts")? {
                    let mesh = name_bytes(schema, part, "mesh")?;
                    if mesh.is_empty() {
                        continue;
                    }
                    let file = mesh_path(folder, "3DC", &mesh);
                    // A .glb brings its own textures.
                    let own = super::looks::is_glb(&file);
                    add("records", row, file);
                    let texture = name_bytes(schema, part, "texture")?;
                    if !own && !texture.is_empty() {
                        add("records", row, format!("{folder}\\DDS\\{texture}"));
                    }
                }
                for clip in tables(schema, record, "animations")? {
                    let clip = name_bytes(schema, clip, "bytes")?;
                    if !matches!(clip.as_str(), "" | "LOAD") {
                        add("records", row, mesh_path(folder, "ANI", &clip));
                    }
                }
            }
        }
        b"ALT_" => {
            for row in 0..tables(schema, root, "actions")?.len() {
                if let Some(clip) = action_clip(folder, schema, root, row)? {
                    add("actions", row, clip);
                }
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(out))
}

/// The icon sheet of each row of `doc` that has an icon.
pub fn sheets(doc: &TableDocument) -> Result<Vec<(Path, IconCell)>> {
    let schema = &doc.schema;
    let rows = |list: &str| tables(schema, &doc.root, list);
    let mut out = Vec::new();
    let mut add = |at: Path, rule: IconRule, row: &Table| {
        out.extend(row_icon(rule, schema, row).map(|cell| (at, cell)));
    };
    match &doc.schema_id {
        b"ITEM" => {
            for (i, row) in rows("items")?.iter().enumerate() {
                add(step("items", i), IconRule::Item, row);
            }
        }
        b"CASH" => {
            for (i, row) in rows("products")?.iter().enumerate() {
                add(step("products", i), IconRule::Mall, row);
            }
        }
        b"SKIL" => {
            for list in ["skills", "npc_skills"] {
                for (i, group) in rows(list)?.iter().enumerate() {
                    for (n, level) in tables(schema, group, "levels")?.iter().enumerate() {
                        let at = [step(list, i), step("levels", n)].concat();
                        add(at, IconRule::SkillLevel, level);
                    }
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

/// The model each row of `doc` picks, for the rows the game draws one for. `sdata`: an old client's `NpcQuest.SData`.
pub fn picks(doc: &TableDocument, sdata: bool, uses: &Uses) -> Result<Vec<(Path, Pick)>> {
    let (schema, root) = (&doc.schema, &doc.root);
    let list = match &doc.schema_id {
        b"ITEM" => "items",
        b"MONS" => "monsters",
        b"NACT" => "actors",
        b"NPCQ" if sdata => "npcs",
        _ => return Ok(Vec::new()),
    };
    let id = fourcc_text(&doc.schema_id);
    let at = [Step::Field(list.to_owned())];
    let mut out = Vec::new();
    for (row, values) in tables(schema, root, list)?.iter().enumerate() {
        // A free row of a list whose rows are found by their place.
        if list == "monsters" && unnamed(doc, values) {
            continue;
        }
        if let Some(Ok(pick)) = row_pick(&id, schema, root, &at, row, sdata) {
            if pick.group != Group::Wing {
                out.push((step(list, row), pick));
                continue;
            }
            for episode8 in uses.wing_lists(row) {
                let source = Source::File(wing_catalog(1000, episode8).1.to_owned());
                let pick = Pick {
                    source,
                    ..pick.clone()
                };
                out.push((step(list, row), pick));
            }
        }
    }
    Ok(out)
}

fn unnamed(doc: &TableDocument, row: &Table) -> bool {
    use crate::fb::Value;
    match super::models::slot(&doc.schema, row, "display_name") {
        Ok((Some(Value::String(name)), _)) => show_utf8(name).trim().is_empty(),
        Ok((Some(_), _)) => bytes(&doc.schema, row, "display_name")
            .is_ok_and(|b| b.iter().all(|b| matches!(b, 0 | b' '))),
        _ => true,
    }
}
