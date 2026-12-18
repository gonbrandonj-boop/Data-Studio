//! What the model field of an item, monster or NPC row picks from (the record editor's model picker): the catalog the
//! game reads the row's number in, found by F6's own routes ([`super::models`], [`super::looks`]), the name of each of
//! its records, and how many rows of the table name each one. Nothing is opened here: the caller reads the catalog a
//! [`Pick`] names, from the project or from an old client.

use std::collections::BTreeMap;

use super::looks::{
    Body, CONTROL, FIRST_PET, ItemLook, PARTS, catalog_names, cloak_paths, item_row_look,
    wing_catalog,
};
use super::models::{
    NO_OWN_MODEL, bytes, int, item_model_table, item_row_model, mapping_mesh, name_bytes, slot,
    tables,
};
use super::path::Step;
use super::text::show_utf8;
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table, Value};

/// Where a row's catalog is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A file, by the path the game's lookup takes.
    File(String),
    /// The monster templates: the studio's own monster table; an old client's `Monster.SData` (Episode 8's
    /// `DBMonsterData.SData`).
    Monsters,
    /// The costumes: the studio's own costume table; an old client's `DualLayerClothes.SData` (or Episode 8's).
    Costumes,
}

/// How a catalog's records are listed and named.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Records {
    /// A `.MON` catalog's `records`, by their first part's mesh ([`catalog_names`]).
    Entities,
    /// An `.ITM` or `.MLT` list's `entries`, by their mesh ([`mapping_mesh`]).
    Mapping,
    /// The monster templates from [`FIRST_PET`] on, by their name: a pet's model n is template 4000 + n.
    Pets,
    /// The costume records, by their `index`.
    Costumes,
    /// A cloak profile's control records, by their cloth mesh.
    Cloaks,
}

impl Records {
    /// The list of the catalog's table its records are rows of; `None`: they are no rows (a profile's controls).
    pub fn list(self) -> Option<&'static str> {
        match self {
            Self::Entities | Self::Costumes => Some("records"),
            Self::Mapping => Some("entries"),
            Self::Pets => Some("monsters"),
            Self::Cloaks => None,
        }
    }
}

/// Rows of one table that pick from one catalog, whichever body wears them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Group {
    /// Weapons or shields of one `Item\NN.ITM`.
    Held(String),
    /// Armour of one part ([`PARTS`]).
    Armour(usize),
    Costume,
    Cloak,
    Pet,
    Mount,
    Monster,
    /// Monster templates of level 1000.
    Wing,
    Npc,
}

/// What a row's model field picks from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub group: Group,
    pub source: Source,
    pub records: Records,
    /// The number the row names now.
    pub model: usize,
    /// Whose list it is when every body has its own, or what else there is to know of it, in words.
    pub note: Option<String>,
}

/// One record of a catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The number a model field names it by.
    pub model: usize,
    /// Its row in the catalog's list ([`Records::list`]).
    pub row: Option<usize>,
    pub name: String,
}

/// A wing's Model field: the game draws the monster of its Wing model instead.
const WING: &str = "A wing draws the monster its Wing model names (record bytes 114-117), not this \
                    field: pick the wing's look there";

/// The newer Episode 8 client's weapon skin's and sigil's Model field, which the game does not read.
const SKIN: &str = "A weapon skin draws the model its DBWeaponSkinData row gives (its Skin, record bytes 114-117) on \
                    the weapon type it is made for, not this field: change the model there";
const SIGIL: &str = "A sigil has no model: the game sets it into an earring or a weapon skin and shows only its icon";

/// The catalog row `row` of the list `list` picks its model from. `sdata`: the table is an `NpcQuest.SData`, whose NPC's
/// Portrait model is its body too. `None`: the list has no model field the picker serves (an NPC quest table NPC's
/// Portrait model is a picture). `Err`: why the game reads no catalog for this row's number.
pub fn row_pick(
    schema_id: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
    sdata: bool,
) -> Option<std::result::Result<Pick, String>> {
    let [Step::Field(field)] = list else {
        return None;
    };
    Some(match (schema_id, field.as_str()) {
        ("ITEM", "items") => item_pick(schema, root, list, row),
        ("MONS", "monsters") => monster_pick(schema, root, row),
        // 55 draws no body and is still a number of the catalog the field names.
        ("NACT", "actors") => row_model(schema, root, field, row).map(npc_pick),
        ("NPCQ", "npcs") if sdata => row_model(schema, root, field, row).map(npc_pick),
        _ => return None,
    })
}

/// How many rows of the list name each record of `group`'s catalog: every row asked as [`row_pick`] asks it.
pub fn uses(
    schema_id: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    sdata: bool,
    group: &Group,
) -> BTreeMap<usize, u32> {
    let [Step::Field(field)] = list else {
        return BTreeMap::new();
    };
    let count = tables(schema, root, field).map_or(0, <[Table]>::len);
    let mut uses = BTreeMap::new();
    for row in 0..count {
        if let Some(Ok(pick)) = row_pick(schema_id, schema, root, list, row, sdata)
            && pick.group == *group
        {
            *uses.entry(pick.model).or_insert(0) += 1;
        }
    }
    uses
}

/// Every record of a catalog read as `records`, in its order.
pub fn records(records: Records, schema: &Schema, root: &Table) -> Result<Vec<Record>> {
    let numbered = |names: Vec<String>| {
        let named = names.into_iter().enumerate();
        named
            .map(|(i, name)| Record {
                model: i,
                row: Some(i),
                name,
            })
            .collect()
    };
    Ok(match records {
        Records::Entities => numbered(catalog_names(schema, root)?),
        Records::Mapping => {
            let count = tables(schema, root, "entries")?.len();
            let names = (0..count).map(|i| Ok(mapping_mesh(schema, root, i)?.unwrap_or_default()));
            numbered(names.collect::<Result<_>>()?)
        }
        // `FunctionalPetTemplateBase` + the item's model.
        Records::Pets => {
            let templates = tables(schema, root, "monsters")?
                .iter()
                .enumerate()
                .skip(FIRST_PET);
            templates
                .map(|(row, m)| {
                    let name = display_name(schema, m)?;
                    Ok(Record {
                        model: row - FIRST_PET,
                        row: Some(row),
                        name,
                    })
                })
                .collect::<Result<_>>()?
        }
        // `FindDualLayerClothes` finds a costume by its index; one below 0 is never found.
        // DLCL rows have no names of their own: the command names each by the item that wears it
        // (`labels::costume_names`); these, its six part rows, name one that no item names.
        Records::Costumes => {
            let mut found = Vec::new();
            for (row, record) in tables(schema, root, "records")?.iter().enumerate() {
                let Ok(model) = usize::try_from(int(schema, record, "index")?) else {
                    continue;
                };
                let parts = bytes(schema, record, "parts")?;
                let rows = parts
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| u16::from_le_bytes(*p).to_string());
                let name = match parts.len() >= 12 {
                    true => format!("Part rows {}", rows.take(6).collect::<Vec<_>>().join(", ")),
                    false => String::new(),
                };
                found.push(Record {
                    model,
                    row: Some(row),
                    name,
                });
            }
            found
        }
        // A control record's cloth mesh is its first dword.
        Records::Cloaks => {
            let meshes = tables(schema, root, "base_meshes")?;
            let controls = bytes(schema, root, "controls")?;
            let mut found = Vec::new();
            for (model, control) in controls.as_chunks::<CONTROL>().0.iter().enumerate() {
                let at = i32::from_le_bytes([control[0], control[1], control[2], control[3]]);
                let name = match usize::try_from(at).ok().and_then(|at| meshes.get(at)) {
                    Some(mesh) => name_bytes(schema, mesh, "asset_name")?,
                    None => String::new(),
                };
                found.push(Record {
                    model,
                    row: None,
                    name,
                });
            }
            found
        }
    })
}

/// A monster template's name: a string or, in an old client's table, Windows-1252 bytes.
fn display_name(schema: &Schema, monster: &Table) -> Result<String> {
    match slot(schema, monster, "display_name")?.0 {
        Some(Value::String(text)) => Ok(show_utf8(text)),
        _ => name_bytes(schema, monster, "display_name"),
    }
}

/// The `model` of row `row` of the list `field`.
fn row_model(
    schema: &Schema,
    root: &Table,
    field: &str,
    row: usize,
) -> std::result::Result<usize, String> {
    let read = || -> Result<i64> {
        let record = tables(schema, root, field)?
            .get(row)
            .ok_or_else(|| FormatError::invalid(format!("row {row} is not in the list")))?;
        int(schema, record, "model")
    };
    let model = read().map_err(|e| e.to_string())?;
    usize::try_from(model).map_err(|_| format!("model {model} is negative"))
}

/// Record `model` of a `.MON` catalog.
fn entity(group: Group, catalog: &str, model: usize, note: Option<String>) -> Pick {
    let source = Source::File(catalog.to_owned());
    Pick {
        group,
        source,
        records: Records::Entities,
        model,
        note,
    }
}

fn npc_pick(model: usize) -> Pick {
    entity(Group::Npc, r"Npc\Npc.MON", model, None)
}

/// A monster template's model; a template of level 1000 is a wing's.
fn monster_pick(schema: &Schema, root: &Table, row: usize) -> std::result::Result<Pick, String> {
    let model = row_model(schema, root, "monsters", row)?;
    let read = || int(schema, &tables(schema, root, "monsters")?[row], "level");
    let level = read().map_err(|e| e.to_string())?;
    let (_, catalog) = wing_catalog(level, false);
    Ok(match level {
        1000 => {
            // True of an old client too, whose wings read only `data\Character\Wing`;
            // the second wing folder, WingEp8, is said by the command.
            let note = "A template of level 1000 is a wing's: its model is a record of the wings' catalog, \
                        Character\\Wing\\Wing.MON.";
            entity(Group::Wing, catalog, model, Some(note.to_owned()))
        }
        _ => entity(Group::Monster, catalog, model, None),
    })
}

/// An item row's catalog by its type, as F6 draws it: a weapon or shield's `Item\NN.ITM`, else its equipment slot's.
fn item_pick(
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
) -> std::result::Result<Pick, String> {
    let (item_type, model) = item_row_model("ITEM", schema, root, list, row)?;
    if let Ok(table) = item_model_table(item_type) {
        let group = Group::Held(table.clone());
        let model = model as usize;
        return Ok(Pick {
            group,
            source: Source::File(table),
            records: Records::Mapping,
            model,
            note: None,
        });
    }
    match item_type {
        201..=215 | 219 | 234 => return Err(SKIN.to_owned()),
        140 => return Err(SIGIL.to_owned()),
        _ => {}
    }
    let (look, body) = item_row_look(schema, root, row, item_type, model)?;
    let who = wearer(&body);
    let own = |path: &str| {
        format!(
            "The {who}'s list ({path}). Every body has its own; the game draws this row of the wearer's."
        )
    };
    let file = |path: String| Source::File(path);
    Ok(match look {
        // `<name>_<part>.MLT` of the wearer's profile.
        ItemLook::Armour { part, model } => {
            let (folder, stem) = body.profile()?;
            let path = format!(r"Character\{folder}\{stem}_{}.MLT", PARTS[part]);
            let note = Some(own(&path));
            Pick {
                group: Group::Armour(part),
                source: file(path),
                records: Records::Mapping,
                model,
                note,
            }
        }
        ItemLook::Costume { model } => Pick {
            group: Group::Costume,
            source: Source::Costumes,
            records: Records::Costumes,
            model,
            note: None,
        },
        // `CloakProfilePath`: the control record is the cloak's model.
        ItemLook::Cloak { model } => {
            let [path, ..] = cloak_paths(&body)?;
            let note = Some(format!(
                "The {who}'s cloak profile without upper armour ({path}). Every body and upper armour has its own; the \
                 game reads this control record of the wearer's."
            ));
            Pick {
                group: Group::Cloak,
                source: file(path),
                records: Records::Cloaks,
                model,
                note,
            }
        }
        ItemLook::Pet { model } => Pick {
            group: Group::Pet,
            source: Source::Monsters,
            records: Records::Pets,
            model,
            note: None,
        },
        // `DecodeMountItemRecord`: only an Episode 8 record (byte 95) reads byte 2.
        ItemLook::Mount { model } => {
            if episode8_mount(schema, root, row) == Some(false) {
                return Err("This mount is not an Episode 8 one: the game takes its model from record byte 122 \
, not from this field"
                    .to_owned());
            }
            let path = body.vehicle_catalog()?;
            let race = RACES[usize::from(body.race)];
            let note = format!(
                "The {race} riders' vehicles ({path}). Each race has its own; the game draws this row of the rider's race's."
            );
            entity(Group::Mount, path, model, Some(note))
        }
        ItemLook::Wing { .. } => return Err(WING.to_owned()),
        _ => return Err(NO_OWN_MODEL.to_owned()),
    })
}

/// Whether item row `row`'s fixed record is an Episode 8 mount's (byte 95 set).
fn episode8_mount(schema: &Schema, root: &Table, row: usize) -> Option<bool> {
    let item = tables(schema, root, "items").ok()?.get(row)?;
    bytes(schema, item, "fixed_record")
        .ok()?
        .get(95)
        .map(|b| *b != 0)
}

const RACES: [&str; 4] = ["Human", "Elf", "Vail", "Deatheater"];

/// "Human man Fighter": the body a list is shown for, in words.
fn wearer(body: &Body) -> String {
    const CLASSES: [[&str; 6]; 2] = [
        ["Fighter", "Defender", "Ranger", "Archer", "Mage", "Priest"],
        [
            "Warrior", "Guardian", "Assassin", "Hunter", "Pagan", "Oracle",
        ],
    ];
    let race = usize::from(body.race).min(3);
    let side = usize::from(matches!(body.race, 2 | 3));
    let class = CLASSES[side]
        .get(usize::from(body.job))
        .copied()
        .unwrap_or("character");
    let sex = if body.sex == 1 { "woman" } else { "man" };
    format!("{} {sex} {class}", RACES[race])
}

#[cfg(test)]
mod tests;
