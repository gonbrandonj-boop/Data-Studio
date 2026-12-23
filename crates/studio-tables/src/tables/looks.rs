//! What a table row draws when it is no weapon or shield, by the client's own routes: armour and costumes on a
//! character, cloaks, pets, mounts and wings; monsters and NPCs. Each step names files; nothing is opened here. Weapons
//! and shields are [`super::models`]'.

use serde::{Deserialize, Serialize};

use super::icons::item_category;
use super::item_types::base_item_type;
use super::models::{
    NO_OWN_MODEL, bytes, int, item_model_alpha, mapping_mesh, mapping_name, name_bytes, tables,
};
use super::path::Step;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};

/// The body's tables in the client's order, then the headgear's: a costume's six parts
/// follow it.
pub const PARTS: [&str; 6] = ["upper", "hand", "lower", "foot", "face", "helmet"];
/// The headgear, which hides the hair.
pub const HELMET: usize = 5;
/// The face's place in [`PARTS`].
pub const FACE: usize = 4;

/// What a row draws. The UI keeps it with the tab and sends it back with the [`Body`] the user picks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ItemLook {
    /// Row `model` of the body's `<stem>_<PARTS[part]>.MLT`.
    Armour { part: usize, model: usize },
    /// The `DualLayerClothes` record whose index is `model`.
    Costume { model: usize },
    /// The six rows of a `TransformModel` record, in [`PARTS`] order (the game's own columns: top, hand, bottom, shoe,
    /// empty, helmet): rows of the transformed character's own lists, 0 for no part. Read in the client of 2026:
    /// 0x140074CC0 turns each 0 into -1, and 0x1400750E0 takes every list by the character's own race, sex and build.
    Transform { parts: [usize; 6] },
    /// Control record `model` of the body's cloak profile.
    Cloak { model: usize },
    /// Monster template 4000 + `model`.
    Pet { model: usize },
    /// Record `model` of the rider's race's vehicle catalog.
    Mount { model: usize },
    /// Monster template `monster`.
    Wing { monster: usize, episode8: bool },
    /// Record `model` of `Monster\Monster.MON`. `pet`: a pet's template, which needs no walk and run clips.
    Monster { model: usize, pet: bool },
    /// Record `model` of `Character\Wing\Wing.MON`.
    WingRow { model: usize },
    /// Record `model` of `Npc\Npc.MON`.
    Npc { model: usize },
    /// Row `model` of the body's `<stem>_hair.MLT`.
    Hair { model: usize },
    /// Record `model` of the model catalog at `entry` of the open archive `archive_id`, whoever uses it.
    #[serde(rename_all = "camelCase")]
    Record {
        archive_id: u64,
        entry: usize,
        model: usize,
    },
    /// Record `model` of the item table at `entry` of the open archive `archive_id`, a weapon or shield whose mesh is a
    /// `.glb`.
    #[serde(rename_all = "camelCase")]
    Held {
        archive_id: u64,
        entry: usize,
        model: usize,
    },
}

fn dword(fixed: &[u8], at: usize) -> u32 {
    fixed
        .get(at..at + 4)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The look of an item type, its `model` and its 134-byte fixed record. The type's equipment slot picks the route;
/// rings, name looks, effects and unworn items draw no model.
pub fn item_look(
    schema: &Schema,
    item_type: u8,
    model: u32,
    fixed: &[u8],
) -> std::result::Result<ItemLook, String> {
    let item_type = base_item_type(schema, item_type);
    let recorded = fixed.first().map(|t| base_item_type(schema, *t));
    let model = model as usize;
    let armour = |part| Ok(ItemLook::Armour { part, model });
    match item_category(u32::from(item_type)) {
        16 | 31 => armour(HELMET),
        17 | 32 => armour(0),
        18 | 33 => armour(2),
        20 | 35 => armour(1),
        21 | 36 => armour(3),
        24 | 39 => Ok(ItemLook::Cloak { model }),
        // An Episode 8 record (byte 95) keeps its model in byte 2.
        42 | 125 if fixed.len() >= 134 && matches!(recorded, Some(42 | 125)) => {
            Ok(ItemLook::Mount {
                model: usize::from(if fixed[95] != 0 { fixed[2] } else { fixed[122] }),
            })
        }
        42 | 125 => {
            Err("this mount's fixed record is not a mount's, so the game builds none".into())
        }
        120 | 123 => Ok(ItemLook::Pet { model }),
        121 | 221 => {
            let monster = dword(fixed, 114);
            if !matches!(recorded, Some(121 | 221)) || monster == 0 {
                return Err(
                    "this wing's fixed record names no monster, so the game draws none".into(),
                );
            }
            Ok(ItemLook::Wing {
                monster: (monster & 0xffff) as usize,
                episode8: item_type == 121,
            })
        }
        150 | 151 => Ok(ItemLook::Costume { model }),
        _ => Err(NO_OWN_MODEL.to_owned()),
    }
}

/// The look of row `row` of the item table ([`super::models::item_row_model`] gave its type and model) and the body it
/// opens on.
pub fn item_row_look(
    schema: &Schema,
    root: &Table,
    row: usize,
    item_type: u8,
    model: u32,
) -> std::result::Result<(ItemLook, Body), String> {
    let read = || -> Result<_> {
        let item = tables(schema, root, "items")?
            .get(row)
            .ok_or_else(|| FormatError::invalid(format!("row {row} is not in the list")))?;
        let byte = |name| int(schema, item, name).map(|v| u8::try_from(v).unwrap_or(u8::MAX));
        Ok((
            bytes(schema, item, "fixed_record")?,
            Body::for_item(
                byte("family")?,
                bytes(schema, item, "jobs")?,
                byte("special")?,
            ),
        ))
    };
    let (fixed, body) = read().map_err(|e| e.to_string())?;
    Ok((item_look(schema, item_type, model, fixed)?, body))
}

/// The first pet's monster template.
pub const FIRST_PET: usize = 4000;

/// The NPC model that is none.
pub const NO_MODEL: usize = 55;

/// The look of row `row` of the monsters (a template of level
/// 1000 is a wing's) or the NPC actors; `None` on any other
/// list.
pub fn creature_row_look(
    schema_id: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
) -> Option<std::result::Result<ItemLook, String>> {
    let [Step::Field(field)] = list else {
        return None;
    };
    let npc = match (schema_id, field.as_str()) {
        ("MONS", "monsters") => false,
        ("NACT", "actors") => true,
        _ => return None,
    };
    let read = || -> Result<(usize, i64)> {
        let record = tables(schema, root, field)?
            .get(row)
            .ok_or_else(|| FormatError::invalid(format!("row {row} is not in the list")))?;
        let model = usize::try_from(int(schema, record, "model")?)
            .map_err(|_| FormatError::invalid("model is negative"))?;
        let level = if npc {
            0
        } else {
            int(schema, record, "level")?
        };
        Ok((model, level))
    };
    Some(match read() {
        Ok((model, _)) if npc => npc_look(model),
        Ok((model, level)) => Ok(monster_look(row, model, level)),
        Err(e) => Err(e.to_string()),
    })
}

/// Record `model` of `Npc\Npc.MON`, as `LoadNpcModel` draws it.
fn npc_look(model: usize) -> std::result::Result<ItemLook, String> {
    match model {
        NO_MODEL => Err("NPC model 55 is the game's \"no model\"".to_owned()),
        model => Ok(ItemLook::Npc { model }),
    }
}

/// [`npc_look`] of a number as a table stores it.
fn npc_model_look(model: i64) -> std::result::Result<ItemLook, String> {
    npc_look(usize::try_from(model).map_err(|_| format!("NPC model {model} is negative"))?)
}

/// Field `field` of row `row` of the NPCs of an NpcQuest table.
fn npc_value(schema: &Schema, root: &Table, row: usize, field: &str) -> Result<i64> {
    let npc = tables(schema, root, "npcs")?
        .get(row)
        .ok_or_else(|| FormatError::invalid(format!("row {row} is not in the list")))?;
    int(schema, npc, field)
}

/// The body of row `row` of the NPCs of an `NPC\NpcQuest.SData`: its own Portrait model, for that file keeps one number
/// for both (the client reads the same bytes for the NPC's actor, when there is no NPC actor table).
pub fn sdata_npc_look(
    schema: &Schema,
    root: &Table,
    row: usize,
) -> std::result::Result<ItemLook, String> {
    npc_model_look(npc_value(schema, root, row, "model").map_err(|e| e.to_string())?)
}

/// The picture an NPC's windows show for its Portrait model `model` (an NPC quest table's `model`):
/// `interface\NpcFace\<model>.tga`, which the client loads for 0 to 65535 only. A number without one shows none.
pub fn npc_face_path(model: i64) -> std::result::Result<String, String> {
    u16::try_from(model)
        .map(|model| format!(r"interface\NpcFace\{model}.tga"))
        .map_err(|_| {
            format!("the game loads portraits 0 to 65535 only, so it shows none for {model}")
        })
}

/// The look of monster template `id`, whose record names `model` and `level` ([`monster_model`]).
pub fn monster_look(id: usize, model: usize, level: i64) -> ItemLook {
    match level {
        1000 => ItemLook::WingRow { model },
        _ => ItemLook::Monster {
            model,
            pet: id >= FIRST_PET,
        },
    }
}

/// The character a look is drawn on; a pet, wing, monster or NPC ignores it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Body {
    /// 0 Human, 1 Elf, 2 Vail, 3 Deatheater.
    pub race: u8,
    pub job: u8,
    pub sex: u8,
}

/// The race of each class, Light then Fury.
const CLASS_RACES: [[u8; 6]; 2] = [[0, 0, 1, 1, 1, 0], [3, 3, 2, 3, 2, 2]];

fn family_allows(family: u8, race: u8) -> bool {
    match family {
        0 => race == 0,
        1 => race == 1,
        2 => matches!(race, 0 | 1),
        3 => race == 3,
        4 => race == 2,
        5 => matches!(race, 3 | 2),
        _ => true,
    }
}

impl Body {
    /// Whether a character with this body may wear an item: a class its race has, the item's family rule, its jobs
    /// and its sex.
    pub fn may_wear(&self, family: u8, jobs: &[bool; 6], special: u8) -> bool {
        let job = usize::from(self.job);
        CLASS_RACES
            .iter()
            .any(|races| races.get(job) == Some(&self.race))
            && family_allows(family, self.race)
            && jobs.get(job) == Some(&true)
            && !((special == 0x40 && self.sex != 0) || (special == 0x41 && self.sex != 1))
    }

    /// The first class that may wear the item: its family rule and
    /// its jobs; the first its family rule allows when no job passes. A man, unless
    /// `special` keeps the item for women.
    pub fn for_item(family: u8, jobs: &[u8], special: u8) -> Body {
        let classes = CLASS_RACES.iter().flat_map(|races| races.iter().zip(0u8..));
        let allowed: Vec<(u8, u8)> = classes
            .map(|(&race, job)| (race, job))
            .filter(|(race, _)| family_allows(family, *race))
            .collect();
        let worn = allowed
            .iter()
            .find(|(_, job)| jobs.get(usize::from(*job)).is_some_and(|j| *j != 0));
        let (race, job) = *worn.or(allowed.first()).unwrap_or(&(0, 0));
        Body {
            race,
            job,
            sex: u8::from(special == 0x41),
        }
    }

    /// The folder in `Character` and the name its tables start with.
    pub fn profile(&self) -> std::result::Result<(&'static str, &'static str), String> {
        const NAMES: [[[&str; 2]; 2]; 4] = [
            [["humf", "humm"], ["huwf", "huwm"]],
            [["elmr", "elmm"], ["elwr", "elwm"]],
            [["vimr", "vimm"], ["viwr", "viwm"]],
            [["demf", "demr"], ["dewf", "dewr"]],
        ];
        const FOLDERS: [&str; 4] = ["Human", "Elf", "Vile", "DeathEater"];
        if self.race > 3 || self.job > 5 || self.sex > 1 {
            return Err("Unsupported roster race/class/sex/body size".into());
        }
        let race = usize::from(self.race);
        Ok((
            FOLDERS[race],
            NAMES[race][usize::from(self.sex)][usize::from(self.alternate())],
        ))
    }

    /// Whether its job is one of the race's second profile.
    pub fn alternate(&self) -> bool {
        match self.race {
            0 | 3 => self.job > 1,
            1 => !matches!(self.job, 2 | 3),
            _ => self.job > 3,
        }
    }

    /// `Vehicle\…`: the catalog of the rider's race.
    pub fn vehicle_catalog(&self) -> std::result::Result<&'static str, String> {
        const CATALOGS: [&str; 4] = [
            r"Vehicle\Vehicle_Hu_01.MON",
            r"Vehicle\vehicle_El_01.MON",
            r"Vehicle\Vehicle_Vi_01.MON",
            r"Vehicle\Vehicle_De_01.MON",
        ];
        CATALOGS
            .get(usize::from(self.race))
            .copied()
            .ok_or_else(|| "Mount race outside the four vehicle catalogs".to_owned())
    }
}

/// The files of one part, as pack paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartFiles {
    pub mesh: String,
    /// `None`: drawn white.
    pub texture: Option<String>,
    pub alpha: u8,
}

/// A name the client takes for a `.glb` file.
pub fn is_glb(name: &str) -> bool {
    name.len() >= 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".glb")
}

/// The names row `row` of a model list has for its files, empty ones too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowNames {
    pub parts: Vec<PartNames>,
    /// By animation slot; an action's one clip.
    pub clips: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartNames {
    pub mesh: String,
    pub texture: String,
    /// `None` in a catalog, whose pictures always cut out.
    pub alpha: Option<u8>,
}

impl RowNames {
    /// Every mesh and clip it names.
    pub fn files(&self) -> impl Iterator<Item = &String> {
        let meshes = self.parts.iter().map(|p| &p.mesh);
        let named = |name: &&String| !matches!(name.as_str(), "" | "LOAD");
        meshes.chain(&self.clips).filter(named)
    }
}

/// The names of row `row` of a model list; `None` for another table and for a row it does not have or that draws nothing.
pub fn row_names(
    schema_id: &str,
    schema: &Schema,
    root: &Table,
    row: usize,
) -> Result<Option<RowNames>> {
    let mut out = RowNames::default();
    match schema_id {
        "MON_" => {
            let Some(record) = tables(schema, root, "records")?.get(row) else {
                return Ok(None);
            };
            for part in tables(schema, record, "parts")? {
                out.parts.push(PartNames {
                    mesh: name_bytes(schema, part, "mesh")?,
                    texture: name_bytes(schema, part, "texture")?,
                    alpha: None,
                });
            }
            for clip in tables(schema, record, "animations")? {
                out.clips.push(name_bytes(schema, clip, "bytes")?);
            }
        }
        "MLT_" | "ITM_" => {
            let Some(mesh) = mapping_mesh(schema, root, row)? else {
                return Ok(None);
            };
            let texture = mapping_name(schema, root, row, "texture", "textures")?;
            let record = u32::try_from(row).unwrap_or(u32::MAX);
            out.parts.push(PartNames {
                mesh,
                texture: texture.unwrap_or_default(),
                alpha: item_model_alpha(record, schema, root).ok().flatten(),
            });
        }
        "ALT_" => {
            let Some(action) = tables(schema, root, "actions")?.get(row) else {
                return Ok(None);
            };
            out.clips.push(name_bytes(schema, action, "clip")?);
        }
        _ => return Ok(None),
    }
    Ok(Some(out))
}

/// What the files of row `row` of a model list are: `GLB` when it names one, else `Original`. `None` for another list and
/// for a row that names no file.
pub fn row_form(
    schema_id: &str,
    list: &[Step],
    schema: &Schema,
    root: &Table,
    row: usize,
) -> Option<&'static str> {
    let [Step::Field(field)] = list else {
        return None;
    };
    let rows = match schema_id {
        "MON_" => "records",
        "MLT_" | "ITM_" => "entries",
        "ALT_" => "actions",
        _ => return None,
    };
    if field != rows {
        return None;
    }
    let names = row_names(schema_id, schema, root, row).ok()??;
    if names.files().any(|name| is_glb(name)) {
        return Some("GLB");
    }
    names.files().next().map(|_| "Original")
}

pub(super) fn mesh_path(folder: &str, original: &str, name: &str) -> String {
    format!(
        "{folder}\\{}\\{name}",
        if is_glb(name) { "GLB" } else { original }
    )
}

fn name_at(schema: &Schema, names: &[Table], at: i64) -> Result<Option<String>> {
    match usize::try_from(at).ok().and_then(|at| names.get(at)) {
        Some(name) => name_bytes(schema, name, "bytes").map(Some),
        None => Ok(None),
    }
}

/// Row `row` of a body table (`loadMappedPart`), its files under `folder`
/// (`Character\<race folder>`). `None` when the row is past the table or names no mesh: the client draws nothing there.
pub fn worn_part(
    folder: &str,
    schema: &Schema,
    root: &Table,
    row: usize,
) -> Result<Option<PartFiles>> {
    let Some(entry) = tables(schema, root, "entries")?.get(row) else {
        return Ok(None);
    };
    let mesh = name_at(
        schema,
        tables(schema, root, "meshes")?,
        int(schema, entry, "mesh")?,
    )?;
    let texture = name_at(
        schema,
        tables(schema, root, "textures")?,
        int(schema, entry, "texture")?,
    )?;
    Ok(mesh.map(|mesh| PartFiles {
        mesh: mesh_path(folder, "3DC", &mesh),
        texture: texture.map(|t| format!("{folder}\\DDS\\{t}")),
        alpha: u8::try_from(int(schema, entry, "alpha").unwrap_or(0)).unwrap_or(1),
    }))
}

/// The clip of action `row` of a body; `None` for an action it does not have.
pub fn action_clip(
    folder: &str,
    schema: &Schema,
    root: &Table,
    row: usize,
) -> Result<Option<String>> {
    let Some(action) = tables(schema, root, "actions")?.get(row) else {
        return Ok(None);
    };
    let clip = name_bytes(schema, action, "clip")?;
    Ok((!clip.is_empty()).then(|| mesh_path(folder, "ANI", &clip)))
}

/// The clips of every action of a body, the idle one first and each once; an action without one is left out.
pub fn action_clips(folder: &str, schema: &Schema, root: &Table) -> Result<Vec<String>> {
    let mut clips = Vec::new();
    for row in 0..tables(schema, root, "actions")?.len() {
        clips.extend(action_clip(folder, schema, root, row)?);
    }
    Ok(clip_order(None, clips))
}

/// The idle clip, then every other clip once (a name in any case is one file to the pack's lookup).
pub fn clip_order(idle: Option<String>, clips: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for clip in idle.into_iter().chain(clips) {
        if !out.iter().any(|known| known.eq_ignore_ascii_case(&clip)) {
            out.push(clip);
        }
    }
    out
}

/// The `.glb` a catalog record names: one file holds the whole model,
/// so it is then the record's only file, and a mesh names it. Whether the record names one.
pub fn entity_glb(clips: &[String], meshes: &[String]) -> std::result::Result<bool, String> {
    let names = || {
        let clips = clips.iter().filter(|clip| *clip != "LOAD");
        clips.chain(meshes).filter(|name| !name.is_empty())
    };
    let Some(glb) = names().find(|name| is_glb(name)) else {
        return Ok(false);
    };
    if let Some(other) = names().find(|name| is_glb(name) && !name.eq_ignore_ascii_case(glb)) {
        return Err(format!(
            "names two GLB files, {glb} and {other}; one file holds the whole model"
        ));
    }
    if names().any(|name| !is_glb(name)) {
        return Err(format!(
            "mixes {glb} with original 3DC or ANI files; their skeletons are unrelated"
        ));
    }
    if meshes.iter().all(String::is_empty) {
        return Err(format!("names a GLB clip, {glb}, without a GLB mesh"));
    }
    Ok(true)
}

/// The animation slots a catalog's loader keeps, the only ones a `.glb` needs a clip for: a wing's idle,
/// an NPC's first attack, idle and fidget (one that walks
/// its route also walks and runs, which no catalog says), every slot of the others.
pub(super) fn kept_slot(wing: bool, folder: &str, slot: usize) -> bool {
    let folder = folder.to_ascii_lowercase();
    if wing || folder.starts_with(r"character\wing") {
        return slot == 6;
    }
    folder != "npc" || matches!(slot, 2 | 6 | 8)
}

/// A catalog record's parts and clips. The client draws nothing unless every file here is in a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityFiles {
    pub parts: Vec<PartFiles>,
    pub idle: String,
    /// Every clip the record names with its animation slot, the idle one too.
    pub clips: Vec<(usize, String)>,
    /// The clips its loader keeps ([`kept_slot`]), the idle one too: the only ones the game plays and holds to its
    /// parts' bones, each with its animation slot.
    pub loaded: Vec<(usize, String)>,
    /// For a `.glb`, which is then the one part and every clip: the animation slots it needs a clip for.
    pub glb_slots: Vec<usize>,
}

/// Record `record` of a `.MON` catalog, its files under `folder`.
/// Refused where the client draws nothing: past the catalog, without geometry, with more than 10 parts,
/// without the idle clip 6 (pets, mounts, NPCs, wings), a monster without the walk and run clips 0 and 1, a wing
/// whose render byte is not 255. Entity parts never set an alpha byte: 0.
pub fn entity_files(
    look: &ItemLook,
    folder: &str,
    schema: &Schema,
    root: &Table,
    record: usize,
) -> Result<EntityFiles> {
    let nothing = |why: &str| {
        FormatError::invalid(format!(
            "{why} (record {record} of the {folder} catalog), so the game draws nothing"
        ))
    };
    let record = tables(schema, root, "records")?
        .get(record)
        .ok_or_else(|| nothing("the model is outside its catalog"))?;
    let wing = matches!(look, ItemLook::Wing { .. } | ItemLook::WingRow { .. });
    if wing && int(schema, record, "raw_render_byte")? != 255 {
        return Err(nothing("a wing's render byte must be 255"));
    }
    let plain = |name: &str, what: &str| {
        if matches!(name, "" | "." | "..") || name.contains(['\\', '/', ':']) {
            return Err(nothing(&format!("\"{name}\" is no {what} file name")));
        }
        Ok(())
    };
    let records = tables(schema, record, "parts")?;
    if records.len() > 10 {
        return Err(nothing("the model has more than 10 parts"));
    }
    let (mut parts, mut meshes) = (Vec::new(), Vec::new());
    for part in records {
        let mesh = name_bytes(schema, part, "mesh")?;
        if mesh.is_empty() {
            continue;
        }
        let texture = name_bytes(schema, part, "texture")?;
        plain(&mesh, "mesh")?;
        // A .glb brings its own textures.
        let own = is_glb(&mesh);
        if !own {
            plain(&texture, "texture")?;
        }
        parts.push(PartFiles {
            mesh: mesh_path(folder, "3DC", &mesh),
            texture: (!own).then(|| format!("{folder}\\DDS\\{texture}")),
            alpha: 0,
        });
        meshes.push(mesh);
    }
    if parts.is_empty() {
        return Err(nothing("the model has no geometry"));
    }
    let (mut clips, mut kept, mut glb_slots) = (Vec::new(), Vec::new(), Vec::new());
    let mut loaded = Vec::new();
    for (slot, clip) in tables(schema, record, "animations")?.iter().enumerate() {
        let clip = name_bytes(schema, clip, "bytes")?;
        if matches!(clip.as_str(), "" | "LOAD") {
            clips.push(None);
            continue;
        }
        plain(&clip, "clip")?;
        let path = mesh_path(folder, "ANI", &clip);
        clips.push(Some(path.clone()));
        if kept_slot(wing, folder, slot) {
            loaded.push((slot, path));
            kept.push(clip);
            glb_slots.push(slot);
        }
    }
    let named = |at: usize, what: &str| {
        clips
            .get(at)
            .cloned()
            .flatten()
            .ok_or_else(|| nothing(&format!("the model has no {what} clip {at}")))
    };
    if matches!(look, ItemLook::Monster { pet: false, .. }) {
        named(0, "walk")?;
        named(1, "run")?;
    }
    if entity_glb(&kept, &meshes).map_err(|why| nothing(&format!("the model {why}")))? {
        parts.truncate(1);
    } else {
        glb_slots.clear();
    }
    Ok(EntityFiles {
        parts,
        idle: named(6, "idle")?,
        clips: (clips.into_iter().enumerate())
            .filter_map(|(slot, clip)| Some((slot, clip?)))
            .collect(),
        loaded,
        glb_slots,
    })
}

/// The name of each record of a `.MON` catalog, by its number, as its grid names it: its first part's mesh, empty for a
/// record without a part.
pub fn catalog_names(schema: &Schema, root: &Table) -> Result<Vec<String>> {
    tables(schema, root, "records")?
        .iter()
        .map(|record| match tables(schema, record, "parts")?.first() {
            Some(part) => name_bytes(schema, part, "mesh"),
            None => Ok(String::new()),
        })
        .collect()
}

/// A monster template's catalog index and level (the monster table).
pub fn monster_model(schema: &Schema, root: &Table, id: usize) -> Result<(usize, i64)> {
    let monster = tables(schema, root, "monsters")?.get(id).ok_or_else(|| {
        FormatError::invalid(format!(
            "monster {id} is not in the monster table, so the game draws nothing"
        ))
    })?;
    let model = usize::try_from(int(schema, monster, "model")?).unwrap_or(usize::MAX);
    Ok((model, int(schema, monster, "level")?))
}

/// The folder and catalog of a wing's monster.
pub fn wing_catalog(level: i64, episode8: bool) -> (&'static str, &'static str) {
    match (level == 1000, episode8) {
        (false, _) => ("Monster", r"Monster\Monster.MON"),
        (true, true) => (r"Character\WingEp8", r"Character\WingEp8\Wing.MON"),
        (true, false) => (r"Character\Wing", r"Character\Wing\Wing.MON"),
    }
}

/// The six body rows of costume `model` (the costume table), the first record that has it.
/// `None` without a record: the client then draws no body at all.
pub fn costume_rows(schema: &Schema, root: &Table, model: usize) -> Result<Option<[usize; 6]>> {
    costume_rows_of(schema, root, model, false)
}

/// [`costume_rows`], of the last record that has the model when `last`: Episode 8's `DBDualLayerClothesData`, whose
/// loader lets a later row of an id replace an earlier one (the client of 2026, 0x140057560).
pub fn costume_rows_of(
    schema: &Schema,
    root: &Table,
    model: usize,
    last: bool,
) -> Result<Option<[usize; 6]>> {
    let mut found = None;
    for record in tables(schema, root, "records")? {
        if usize::try_from(int(schema, record, "index")?) != Ok(model) {
            continue;
        }
        found = Some(record);
        if !last {
            break;
        }
    }
    found
        .map(|record| {
            six_parts(schema, record).ok_or_else(|| {
                FormatError::invalid(format!("costume {model} does not name six parts"))
            })
        })
        .transpose()
}

/// The six body rows of record `row` of a transformation table ([`ItemLook::Transform`]).
pub fn transform_rows(schema: &Schema, root: &Table, row: usize) -> Result<[usize; 6]> {
    let records = tables(schema, root, "records")?;
    let record = records.get(row).ok_or_else(|| {
        FormatError::invalid(format!("the transformation table has no row {row}"))
    })?;
    six_parts(schema, record)
        .ok_or_else(|| FormatError::invalid(format!("row {row} does not name six parts")))
}

/// A record's six `parts`; `None` when it has fewer.
pub fn six_parts(schema: &Schema, record: &Table) -> Option<[usize; 6]> {
    let parts = bytes(schema, record, "parts").ok()?;
    let mut rows = [0; 6];
    if parts.len() < 12 {
        return None;
    }
    for (row, pair) in rows.iter_mut().zip(parts.as_chunks::<2>().0) {
        *row = usize::from(u16::from_le_bytes(*pair));
    }
    Some(rows)
}

/// The rows a body draws: 0 for a bare part, face 0, with the look's own part or a
/// costume's six in their place. `None` in the helmet's place draws the hair's row 0 alone. A transformation draws
/// its own six alone, none where it has 0 ([`ItemLook::Transform`]).
pub fn body_rows(look: &ItemLook, costume: Option<[usize; 6]>) -> [Option<usize>; 6] {
    if let ItemLook::Transform { parts } = *look {
        return parts.map(|row| (row != 0).then_some(row));
    }
    let mut rows = [Some(0), Some(0), Some(0), Some(0), Some(0), None];
    if let Some(costume) = costume {
        rows = costume.map(Some);
    } else if let ItemLook::Armour { part, model } = *look
        && let Some(row) = rows.get_mut(part)
    {
        *row = Some(model);
    }
    rows
}

/// One part a body draws ([`body_parts`]): its name ([`PARTS`] or `hair`), its files, and whether it is the look's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyPart {
    pub name: &'static str,
    pub files: PartFiles,
    pub own: bool,
}

/// The parts a body draws for `look`, read from its six part lists and its hair
/// list (`lists`, in [`PARTS`] order then the hair's, its files under `folder`; `None`, a list the client lacks, draws
/// nothing there). Refused, in words: the look's own part, which the game would not
/// draw either. Shared by the studio's own F6 (`gather_worn`) and an old client's rows (`legacy::looks`).
pub fn body_parts(
    look: &ItemLook,
    costume: Option<[usize; 6]>,
    (folder, stem): (&str, &str),
    lists: &[Option<(&Schema, &Table)>],
) -> Result<std::result::Result<Vec<BodyPart>, String>> {
    let row_files = |list: usize, row: usize| match lists.get(list).copied().flatten() {
        Some((schema, root)) => worn_part(folder, schema, root, row),
        None => Ok(None),
    };
    let mut out = Vec::new();
    let mut headgear = false;
    for (i, row) in body_rows(look, costume).into_iter().enumerate() {
        let Some(row) = row else { continue };
        let own = matches!(look, ItemLook::Armour { part, .. } if *part == i);
        match row_files(i, row)? {
            Some(files) => {
                headgear |= i == HELMET;
                out.push(BodyPart {
                    name: PARTS[i],
                    files,
                    own,
                });
            }
            None if own => {
                return Ok(Err(format!(
                    "{stem}_{}.MLT has no mesh for model {row}: the game draws nothing there on this character",
                    PARTS[i]
                )));
            }
            None => {}
        }
    }
    // Headgear hides the hair; a costume loads none, and a transformation empties the place it shares with the helmet
    // (0x1400750E0).
    if !headgear && costume.is_none() && !matches!(look, ItemLook::Transform { .. }) {
        let (row, own) = match *look {
            ItemLook::Hair { model } => (model, true),
            _ => (0, false),
        };
        match row_files(PARTS.len(), row)? {
            Some(files) => out.push(BodyPart {
                name: "hair",
                files,
                own,
            }),
            None if own => {
                return Ok(Err(format!(
                    "{stem}_hair.MLT has no mesh for hair {row}: the game draws none on this character"
                )));
            }
            None => {}
        }
    }
    Ok(Ok(out))
}

/// What a cloak draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloakFiles {
    /// The simulated cloth.
    pub cloth: String,
    /// The mesh skinned to the body.
    pub fixed: Option<String>,
    /// Index into the race's texture list.
    pub texture: i64,
}

/// One control record.
pub(super) const CONTROL: usize = 0x20C;

/// The cloak profile of a body without upper armour, its folder and the race's texture list.
pub fn cloak_paths(body: &Body) -> std::result::Result<[String; 3], String> {
    let (folder, stem) = body.profile()?;
    let race = ["HU", "EL", "VI", "DE"][usize::from(body.race)];
    Ok([
        format!(r"cloak\Character\{folder}\1_{stem}.pc"),
        format!(r"cloak\Character\{folder}"),
        format!(r"cloak\clothTexture\CLOTH_TEXTHRE_{race}.CTL"),
    ])
}

/// [`cloak_files`] from control record `model`'s numbers (its cloth mesh, texture and skinned mesh; `None`: the record
/// is outside the profile), read from wherever the profile keeps them.
pub fn cloak_of(
    folder: &str,
    schema: &Schema,
    root: &Table,
    model: usize,
    control: Option<[i64; 3]>,
) -> Result<CloakFiles> {
    let nothing = |why: &str| {
        FormatError::invalid(format!(
            "{why} (cloak {model} of the {folder} profile), so the game draws no cloak"
        ))
    };
    let [cloth_at, texture, fixed_at] =
        control.ok_or_else(|| nothing("the cloak is outside the profile"))?;
    let mesh = |list: &str, at: i64| -> Result<Option<String>> {
        match usize::try_from(at)
            .ok()
            .and_then(|at| tables(schema, root, list).ok()?.get(at))
        {
            Some(mesh) => name_bytes(schema, mesh, "asset_name").map(Some),
            None => Ok(None),
        }
    };
    let cloth =
        mesh("base_meshes", cloth_at)?.ok_or_else(|| nothing("the profile has no cloth mesh"))?;
    Ok(CloakFiles {
        cloth: format!("{folder}\\3DC\\{cloth}"),
        fixed: mesh("cloth_meshes", fixed_at)?.map(|name| mesh_path(folder, "3DC\\Static", &name)),
        texture,
    })
}

/// Texture `at` of a race's cloak list.
pub fn cloak_texture(
    body: &Body,
    schema: &Schema,
    root: &Table,
    at: i64,
) -> Result<Option<String>> {
    let race = ["hu", "el", "vi", "de"][usize::from(body.race.min(3))];
    Ok(name_at(schema, tables(schema, root, "names")?, at)?
        .map(|name| format!(r"cloak\clothtexture\{race}\{name}")))
}

#[cfg(test)]
pub(super) mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::fb::{BaseType, Scalar, Value, Vector};
    use crate::tables::models::tests::{field, object};

    /// A field's value; each table gets a schema object of its own.
    pub(in crate::tables) enum V<'a> {
        Int(i32),
        Bytes(&'a [u8]),
        Tables(Vec<Vec<(&'a str, V<'a>)>>),
    }
    use V::{Bytes, Int, Tables};

    fn add(schema: &mut Schema, fields: Vec<(&str, V)>) -> Table {
        let at = schema.objects.len();
        let mut table = Table::new(at, fields.len());
        let declared = fields
            .iter()
            .zip(0..)
            .map(|((name, _), id)| field(name, BaseType::Vector, BaseType::None, -1, id));
        schema.objects.push(object("T", declared.collect()));
        for (slot, (_, value)) in table.fields.iter_mut().zip(fields) {
            *slot = Some(match value {
                Int(v) => Value::Scalar(Scalar::new(BaseType::Int, u64::from(v as u32))),
                Bytes(bytes) => Value::Vector(Vector::Scalars {
                    base: BaseType::UByte,
                    bytes: bytes.to_vec(),
                }),
                Tables(rows) => Value::Vector(Vector::Tables(
                    rows.into_iter().map(|row| add(schema, row)).collect(),
                )),
            });
        }
        table
    }

    pub(in crate::tables) fn doc(fields: Vec<(&str, V)>) -> (Schema, Table) {
        let mut schema = Schema {
            objects: Vec::new(),
            root_table: None,
            old_client: false,
            columns: Vec::new(),
        };
        let root = add(&mut schema, fields);
        (schema, root)
    }

    pub(in crate::tables) fn names<'a>(field: &'a str, names: &[&'a str]) -> V<'a> {
        Tables(
            names
                .iter()
                .map(|n| vec![(field, Bytes(n.as_bytes()))])
                .collect(),
        )
    }

    #[test]
    fn a_body_table_row_names_its_files() {
        let entry = |mesh, texture, alpha| {
            vec![
                ("mesh", Int(mesh)),
                ("texture", Int(texture)),
                ("alpha", Int(alpha)),
            ]
        };
        let (schema, root) = doc(vec![
            ("meshes", names("bytes", &["a.3DC", "b.GLB"])),
            ("textures", names("bytes", &["a.dds"])),
            (
                "entries",
                Tables(vec![entry(0, 0, 2), entry(1, -1, 0), entry(-1, 0, 0)]),
            ),
        ]);
        let part = |row| worn_part(r"Character\Elf", &schema, &root, row).unwrap();
        let a = part(0).unwrap();
        assert_eq!(a.mesh, r"Character\Elf\3DC\a.3DC");
        assert_eq!(a.texture.as_deref(), Some(r"Character\Elf\DDS\a.dds"));
        assert_eq!(a.alpha, 2);
        let b = part(1).unwrap();
        assert_eq!(
            (b.mesh.as_str(), &b.texture),
            (r"Character\Elf\GLB\b.GLB", &None)
        );
        // No mesh, and past the table: the game draws nothing there.
        assert_eq!((part(2), part(3)), (None, None));
    }

    #[test]
    fn a_catalog_record_needs_geometry_and_the_idle_clip() {
        let part = |mesh: &'static str, texture: &'static str| {
            vec![
                ("mesh", Bytes(mesh.as_bytes())),
                ("texture", Bytes(texture.as_bytes())),
            ]
        };
        let m = || part("m.3DC", "m.dds");
        let record = |parts, walk: &'static str, idle: &'static str, render| {
            let run = if is_glb(idle) { idle } else { "run.ANI" };
            let clips = names("bytes", &[walk, run, "LOAD", "", "", "", idle]);
            vec![
                ("parts", Tables(parts)),
                ("animations", clips),
                ("raw_render_byte", Int(render)),
            ]
        };
        let stand = "stand.ANI";
        let (schema, root) = doc(vec![(
            "records",
            Tables(vec![
                record(vec![part("", "x.dds"), m()], "walk.ANI", stand, 255),
                record(vec![m()], "LOAD", stand, 254),
                record(vec![part("", "")], "", stand, 255),
                record(vec![m()], "", "LOAD", 255),
                record(vec![part("m.3DC", "")], "", stand, 255),
                record(vec![part(r"..\m.3DC", "m.dds")], "", stand, 255),
                record((0..11).map(|_| m()).collect(), "", stand, 255),
                record(
                    vec![part("m.glb", ""), part("m.glb", "")],
                    "M.GLB",
                    "m.glb",
                    255,
                ),
                record(vec![part("m.glb", ""), m()], "", "m.glb", 255),
                record(vec![part("m.glb", "")], "", "n.glb", 255),
                record(vec![m()], "", "m.glb", 255),
            ]),
        )]);
        let files = |look: ItemLook, record| entity_files(&look, "Vehicle", &schema, &root, record);
        let mount = ItemLook::Mount { model: 0 };
        let [monster, pet] = [false, true].map(|pet| ItemLook::Monster { model: 0, pet });
        let wing_row = ItemLook::WingRow { model: 0 };
        let wing = ItemLook::Wing {
            monster: 0,
            episode8: false,
        };
        let first = files(mount, 0).unwrap();
        assert_eq!(first.idle, r"Vehicle\ANI\stand.ANI");
        assert_eq!(
            first.clips,
            [(0, "walk"), (1, "run"), (6, "stand")]
                .map(|(slot, c)| (slot, format!(r"Vehicle\ANI\{c}.ANI")))
        );
        assert_eq!(first.parts.len(), 1);
        assert_eq!(first.parts[0].mesh, r"Vehicle\3DC\m.3DC");
        assert_eq!(
            first.parts[0].texture.as_deref(),
            Some(r"Vehicle\DDS\m.dds")
        );
        assert_eq!(first.loaded, first.clips);
        assert_eq!(files(monster, 0).unwrap(), first);
        // A wing loads its idle clip alone.
        let idle_only = EntityFiles {
            loaded: vec![(6, first.idle.clone())],
            ..first.clone()
        };
        assert_eq!(files(wing, 0).unwrap(), idle_only);
        // Only a monster needs to walk, and only a wing needs the plain render byte.
        assert!(files(mount, 1).is_ok());
        assert!(files(pet, 1).is_ok());
        // One .glb is the whole model, with a clip for every slot its loader keeps.
        let glb = files(mount, 7).unwrap();
        assert_eq!((glb.parts.len(), &glb.parts[0].texture), (1, &None));
        assert_eq!(glb.parts[0].mesh, r"Vehicle\GLB\m.glb");
        assert_eq!(glb.glb_slots, [0, 1, 6]);
        assert_eq!(files(wing, 7).unwrap().glb_slots, [6]);
        let npc = entity_files(&ItemLook::Npc { model: 7 }, "Npc", &schema, &root, 7);
        assert_eq!(npc.unwrap().glb_slots, [6]);
        for (look, record, why) in [
            (monster, 1, "no walk clip 0"),
            (wing, 1, "render byte"),
            (wing_row, 1, "render byte"),
            (mount, 2, "no geometry"),
            (mount, 3, "no idle clip 6"),
            (mount, 4, "no texture file name"),
            (mount, 5, "no mesh file name"),
            (mount, 6, "more than 10 parts"),
            (mount, 8, "mixes m.glb with original 3DC or ANI files"),
            (mount, 9, "names two GLB files, n.glb and m.glb"),
            (mount, 10, "mixes m.glb"),
            (mount, 11, "outside its catalog"),
        ] {
            let refused = files(look, record).unwrap_err().to_string();
            assert!(refused.contains(why), "record {record}: {refused}");
        }
    }

    #[test]
    fn a_monster_or_npc_row_draws_its_catalog_record() {
        let rows = |models: &[(i32, i32)]| {
            Tables(
                models
                    .iter()
                    .map(|(m, level)| vec![("model", Int(*m)), ("level", Int(*level))])
                    .collect(),
            )
        };
        let (schema, root) = doc(vec![
            ("monsters", rows(&[(12, 1000), (55, 80)])),
            ("actors", rows(&[(7, 1000), (55, 80)])),
        ]);
        let look = |id, field: &str, row| {
            creature_row_look(id, &schema, &root, &[Step::Field(field.into())], row)
        };
        assert_eq!(
            look("MONS", "monsters", 1),
            Some(Ok(ItemLook::Monster {
                model: 55,
                pet: false
            }))
        );
        // A template of level 1000 is a wing's: its model is in another catalog.
        assert_eq!(
            look("MONS", "monsters", 0),
            Some(Ok(ItemLook::WingRow { model: 12 }))
        );
        assert_eq!(
            look("NACT", "actors", 0),
            Some(Ok(ItemLook::Npc { model: 7 }))
        );
        assert!(matches!(look("NACT", "actors", 1), Some(Err(_))));
        assert!(matches!(look("MONS", "monsters", 2), Some(Err(_))));
        assert_eq!(look("ITEM", "monsters", 0), None);
        assert_eq!(creature_row_look("MONS", &schema, &root, &[], 0), None);
        // A pet or wing goes through the monster table.
        assert_eq!(monster_model(&schema, &root, 0).unwrap(), (12, 1000));
        assert!(monster_model(&schema, &root, 2).is_err());
    }

    #[test]
    fn a_catalog_names_each_record_by_its_first_mesh() {
        let part = |mesh: &'static [u8]| vec![("mesh", Bytes(mesh)), ("texture", Bytes(b"t.dds"))];
        let record = |parts| vec![("parts", Tables(parts))];
        let records = vec![
            record(vec![part(b"NPC_elf_wom1.3DC"), part(b"NPC_hair.3DC")]),
            record(vec![]),
            record(vec![part(b"NPC_elf_wom2.3DC")]),
        ];
        let (schema, root) = doc(vec![("records", Tables(records))]);
        assert_eq!(
            catalog_names(&schema, &root).unwrap(),
            ["NPC_elf_wom1.3DC", "", "NPC_elf_wom2.3DC"]
        );
        let (schema, root) = doc(vec![("npcs", Tables(vec![]))]);
        assert!(catalog_names(&schema, &root).is_err());
    }

    #[test]
    fn an_npc_body_past_npc_mon_says_so() {
        let part = vec![("mesh", Bytes(b"m.3DC")), ("texture", Bytes(b"m.dds"))];
        let clips = names("bytes", &["", "", "", "", "", "", "stand.ANI"]);
        let record = vec![("parts", Tables(vec![part])), ("animations", clips)];
        let (schema, root) = doc(vec![("records", Tables(vec![record]))]);
        let files = |model| entity_files(&ItemLook::Npc { model }, "Npc", &schema, &root, model);
        assert!(files(0).is_ok());
        let past = files(3).unwrap_err().to_string();
        assert!(
            past.contains("outside its catalog") && past.contains("record 3 of the Npc catalog"),
            "{past}"
        );
    }

    #[test]
    fn an_npc_of_an_npcquest_sdata_is_drawn_by_its_portrait_model() {
        let npc = |model| vec![("key", Int(0x1_0001)), ("model", Int(model))];
        let (schema, root) = doc(vec![("npcs", Tables(vec![npc(38), npc(55), npc(-1)]))]);
        let body = |row| sdata_npc_look(&schema, &root, row);
        assert_eq!(body(0), Ok(ItemLook::Npc { model: 38 }));
        assert!(body(1).unwrap_err().contains("55"));
        assert!(body(2).is_err());
        assert!(body(3).is_err());
    }

    #[test]
    fn a_portrait_model_names_a_picture_of_the_npc_face_folder() {
        assert_eq!(npc_face_path(38).unwrap(), r"interface\NpcFace\38.tga");
        assert_eq!(npc_face_path(0).unwrap(), r"interface\NpcFace\0.tga");
        assert_eq!(
            npc_face_path(65535).unwrap(),
            r"interface\NpcFace\65535.tga"
        );
        for model in [-1, 65536] {
            assert!(npc_face_path(model).unwrap_err().contains("0 to 65535"));
        }
    }

    #[test]
    fn the_ui_sends_a_look_back_as_it_got_it() {
        let look = (
            ItemLook::Wing {
                monster: 9,
                episode8: true,
            },
            Body {
                race: 1,
                job: 2,
                sex: 1,
            },
        );
        let json = serde_json::to_string(&look).unwrap();
        assert_eq!(
            json,
            r#"[{"kind":"wing","monster":9,"episode8":true},{"race":1,"job":2,"sex":1}]"#
        );
        assert_eq!(
            serde_json::from_str::<(ItemLook, Body)>(&json).unwrap(),
            look
        );
    }

    #[test]
    fn a_costume_is_found_by_its_index_not_its_place() {
        let parts = [1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 0, 1];
        let record = |index, parts| vec![("index", Int(index)), ("parts", Bytes(parts))];
        let (schema, root) = doc(vec![(
            "records",
            Tables(vec![record(7, &parts), record(0, &parts[..10])]),
        )]);
        let rows = |model| costume_rows(&schema, &root, model);
        assert_eq!(rows(7).unwrap(), Some([1, 2, 3, 4, 5, 256]));
        assert_eq!(rows(1).unwrap(), None);
        assert!(rows(0).is_err());
    }

    fn own_schema() -> Schema {
        Schema {
            objects: Vec::new(),
            root_table: None,
            old_client: false,
            columns: Vec::new(),
        }
    }

    fn record(item_type: u8) -> Vec<u8> {
        let mut fixed = vec![0; 134];
        fixed[0] = item_type;
        fixed
    }

    #[test]
    fn each_item_type_takes_the_route_of_its_equipment_slot() {
        let schema = own_schema();
        let look = |t| item_look(&schema, t, 7, &record(t));
        for (part, types) in [
            (HELMET, &[16, 31, 66, 72, 170][..]),
            (0, &[17, 32, 67, 73]),
            (2, &[18, 33, 68, 74]),
            (1, &[20, 35, 70, 76]),
            (3, &[21, 36, 71, 77]),
        ] {
            for &t in types {
                assert_eq!(look(t), Ok(ItemLook::Armour { part, model: 7 }), "type {t}");
            }
        }
        for t in [24, 39] {
            assert_eq!(look(t), Ok(ItemLook::Cloak { model: 7 }));
        }
        for t in [120, 123] {
            assert_eq!(look(t), Ok(ItemLook::Pet { model: 7 }));
        }
        for t in [150, 151] {
            assert_eq!(look(t), Ok(ItemLook::Costume { model: 7 }));
        }
        // Rings, necklaces, bracelets, weapon skins, name looks and effects draw no model of their own.
        for t in [22, 23, 40, 25, 100, 152, 153, 154, 155, 169, 251] {
            assert_eq!(look(t), Err(NO_OWN_MODEL.to_owned()), "type {t}");
        }
    }

    #[test]
    fn mounts_and_wings_read_their_fixed_record() {
        let schema = own_schema();
        let mut mount = record(42);
        (mount[2], mount[122]) = (9, 33);
        assert_eq!(
            item_look(&schema, 42, 1, &mount),
            Ok(ItemLook::Mount { model: 33 })
        );
        mount[95] = 1;
        assert_eq!(
            item_look(&schema, 42, 1, &mount),
            Ok(ItemLook::Mount { model: 9 })
        );
        assert!(item_look(&schema, 125, 1, &record(1)).is_err());
        assert!(item_look(&schema, 42, 1, &[42]).is_err());

        let mut wing = record(221);
        assert!(item_look(&schema, 221, 1, &wing).is_err());
        wing[114..118].copy_from_slice(&0x0001_1234u32.to_le_bytes());
        let look = |episode8| {
            Ok(ItemLook::Wing {
                monster: 0x1234,
                episode8,
            })
        };
        assert_eq!(item_look(&schema, 221, 1, &wing), look(false));
        wing[0] = 121;
        assert_eq!(item_look(&schema, 121, 1, &wing), look(true));
        assert!(item_look(&schema, 121, 1, &[]).is_err());
    }

    #[test]
    fn a_body_is_the_first_class_that_may_wear_the_item() {
        let body = |family, jobs: [u8; 6]| {
            let b = Body::for_item(family, &jobs, 0);
            assert_eq!(b.sex, 0);
            (b.race, b.job, b.profile().unwrap().1)
        };
        assert_eq!(body(6, [1; 6]), (0, 0, "humf"));
        assert_eq!(body(0, [0, 0, 0, 0, 0, 1]), (0, 5, "humm"));
        // Both Light races, mages only: the Elf.
        assert_eq!(body(2, [0, 0, 0, 0, 1, 0]), (1, 4, "elmm"));
        assert_eq!(body(5, [0, 0, 1, 0, 0, 0]), (2, 2, "vimr"));
        assert_eq!(body(3, [0, 0, 0, 1, 0, 0]), (3, 3, "demr"));
        assert_eq!(body(4, [0; 6]), (2, 2, "vimr"));
        let woman = Body {
            race: 1,
            job: 3,
            sex: 1,
        };
        assert_eq!(woman.profile(), Ok(("Elf", "elwr")));
        let fifth = Body { race: 4, ..woman };
        assert!(fifth.profile().is_err() && fifth.vehicle_catalog().is_err());
        assert!(cloak_paths(&fifth).is_err());
        assert_eq!(
            cloak_paths(&woman).unwrap()[0],
            r"cloak\Character\Elf\1_elwr.pc"
        );
        // Special 0x41 is for women, 0x40 for men.
        assert_eq!([0x40, 0x41].map(|s| Body::for_item(6, &[1], s).sex), [0, 1]);
    }

    #[test]
    fn a_body_wears_one_part_or_a_whole_costume() {
        let bare = Some(0);
        let armour = |part| body_rows(&ItemLook::Armour { part, model: 9 }, None);
        assert_eq!(armour(1), [bare, Some(9), bare, bare, bare, None]);
        assert_eq!(armour(HELMET), [bare, bare, bare, bare, bare, Some(9)]);
        // Only looks the studio made name a part; any other index changes nothing.
        assert_eq!(armour(99), [bare, bare, bare, bare, bare, None]);
        // A transformation: its own six, none where it has 0.
        assert_eq!(
            body_rows(
                &ItemLook::Transform {
                    parts: [44, 43, 0, 43, 0, 54]
                },
                None
            ),
            [Some(44), Some(43), None, Some(43), None, Some(54)]
        );
        assert_eq!(
            body_rows(&ItemLook::Costume { model: 9 }, Some([1, 2, 3, 4, 5, 6])),
            [1, 2, 3, 4, 5, 6].map(Some)
        );
    }

    #[test]
    fn wings_of_level_1000_monsters_have_their_own_catalogs() {
        assert_eq!(wing_catalog(1000, false).1, r"Character\Wing\Wing.MON");
        assert_eq!(wing_catalog(1000, true).0, r"Character\WingEp8");
        assert_eq!(wing_catalog(60, true), ("Monster", r"Monster\Monster.MON"));
    }
}
