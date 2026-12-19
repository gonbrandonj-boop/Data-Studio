//! What the model field of an item, monster or NPC row picks from (the record editor's model picker): the catalog the
//! game reads the row's number in, found by F6's own routes ([`super::models`], [`super::looks`]), the name of each of
//! its records, and how many rows of the table name each one. Nothing is opened here: the caller reads the catalog a
//! [`Pick`] names, from the project or from an old client.

use std::collections::BTreeMap;

use super::icons::item_category;
use super::looks::{
    Body, CONTROL, FIRST_PET, ItemLook, PARTS, catalog_names, cloak_paths, item_row_look,
    wing_catalog,
};
use super::models::{
    NO_OWN_MODEL, bytes, int, item_model_table, item_row_model, mapping_mesh, name_bytes, slot,
    tables,
};
use super::path::Step;
use super::session::{FieldEdit, Session};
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
    /// The wing templates (level 1000), by their name: a wing's model is a template's number.
    Templates,
    /// A cloak profile's control records, by their cloth mesh.
    Cloaks,
}

impl Records {
    /// The list of the catalog's table its records are rows of; `None`: they are no rows (a profile's controls).
    pub fn list(self) -> Option<&'static str> {
        match self {
            Self::Entities | Self::Costumes => Some("records"),
            Self::Mapping => Some("entries"),
            Self::Pets | Self::Templates => Some("monsters"),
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
    /// Wing items: their model is a monster template (record bytes 114-115).
    WingItem,
    Npc,
    /// Weapon skin items drawn on one `Item\NN.ITM`: their model is their [`WEAPON_SKINS`] row's, not this field.
    Skin(String),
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

/// A wing item's picker: the monster template its record names.
const WING: &str = "The monster template this wing draws (its Wing model, record bytes 114-115): a template of \
                    level 1000 is a wing of the wings' Wing.MON, any other a monster of Monster.MON.";

/// The newer Episode 8 client's weapon skins: a row of `skin` and `type` gives the model each faction sees.
pub const WEAPON_SKINS: &str = r"BinarySData\DBWeaponSkinData.SData";

/// A weapon skin item's [`WEAPON_SKINS`] row: its skin (DBItemData's `arg10`, record bytes 114-117), the weapon type
/// it is drawn on (item type - 200) and the columns of the factions that may use it (`weapon`: the Alliance of
/// Light's model, `weapon1`: the Union of Fury's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkinOf {
    pub skin: u32,
    pub weapon: u8,
    pub columns: &'static [&'static str],
}

/// The newer Episode 8 client's sigil's Model field, which the game does not read.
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
        // Only the wings: a template of level 1000 is drawn from the wings' Wing.MON (`wing_catalog`).
        Records::Templates => {
            let mut wings = Vec::new();
            for (row, m) in tables(schema, root, "monsters")?.iter().enumerate() {
                if int(schema, m, "level")? == 1000 {
                    let name = display_name(schema, m)?;
                    wings.push(Record {
                        model: row,
                        row: Some(row),
                        name,
                    });
                }
            }
            wings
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
        // A control record's cloth mesh is its first dword. An old client's `.pc` keeps its records as `capes`, each
        // its `mesh` (as the cloak is drawn, `legacy::looks::cloak`), and no control bytes.
        Records::Cloaks => {
            let meshes = tables(schema, root, "base_meshes")?;
            let capes = tables(schema, root, "capes").unwrap_or_default();
            let at: Vec<i64> = match capes.is_empty() {
                true => bytes(schema, root, "controls")?
                    .as_chunks::<CONTROL>()
                    .0
                    .iter()
                    .map(|c| i64::from(i32::from_le_bytes([c[0], c[1], c[2], c[3]])))
                    .collect(),
                false => capes
                    .iter()
                    .map(|cape| int(schema, cape, "mesh").map(|v| i64::from(v as u32 as i32)))
                    .collect::<Result<_>>()?,
            };
            let mut found = Vec::new();
            for (model, at) in at.into_iter().enumerate() {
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
    if let Some(of) = skin_of(schema, root, row, item_type)? {
        return skin_pick(of);
    }
    if item_type == 140 {
        return Err(SIGIL.to_owned());
    }
    // `item_look` draws a wing's template from the low word of bytes 114-117; one of 0 is still picked from.
    if matches!(item_category(u32::from(item_type)), 121 | 221) {
        let read = || -> Result<usize> {
            let item = tables(schema, root, "items")?
                .get(row)
                .ok_or_else(|| FormatError::invalid(format!("row {row} is not in the list")))?;
            let fixed = bytes(schema, item, "fixed_record")?;
            Ok(fixed
                .get(114..116)
                .map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]]))))
        };
        return Ok(Pick {
            group: Group::WingItem,
            source: Source::Monsters,
            records: Records::Templates,
            model: read().map_err(|e| e.to_string())?,
            note: Some(WING.to_owned()),
        });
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
        _ => return Err(NO_OWN_MODEL.to_owned()),
    })
}

/// What item row `row` of type `item_type` draws when it is a weapon skin (types 201-215, 219, 234); `None`: it is none.
/// Its faction (`family`) picks the columns, as the game draws them: 3 to 5 the Union of Fury's, 6 both, else the
/// Alliance of Light's.
pub fn skin_of(
    schema: &Schema,
    root: &Table,
    row: usize,
    item_type: u8,
) -> std::result::Result<Option<SkinOf>, String> {
    if !matches!(item_type, 201..=215 | 219 | 234) {
        return Ok(None);
    }
    let read = || -> Result<(u32, i64)> {
        let item = tables(schema, root, "items")?
            .get(row)
            .ok_or_else(|| FormatError::invalid(format!("row {row} is not in the list")))?;
        let fixed = bytes(schema, item, "fixed_record")?;
        let skin = fixed
            .get(114..118)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        Ok((skin, int(schema, item, "family")?))
    };
    let (skin, family) = read().map_err(|e| e.to_string())?;
    let columns: &[&str] = match family {
        3..=5 => &["weapon1"],
        6 => &["weapon", "weapon1"],
        _ => &["weapon"],
    };
    Ok(Some(SkinOf {
        skin,
        weapon: item_type - 200,
        columns,
    }))
}

/// A weapon skin's model is a record of its weapon type's `Item\NN.ITM`, kept in its [`WEAPON_SKINS`] row; one without
/// a skin number has no row to keep it in.
fn skin_pick(of: SkinOf) -> std::result::Result<Pick, String> {
    let SkinOf { skin, weapon, .. } = of;
    if skin == 0 {
        return Err("This weapon skin has no skin number yet (its Skin, record bytes 114-117, is 0): give it one, \
                    then its model can be chosen"
            .to_owned());
    }
    let table = item_model_table(weapon)?;
    Ok(Pick {
        group: Group::Skin(table.clone()),
        source: Source::File(table),
        records: Records::Mapping,
        model: 0,
        note: Some(format!(
            "The model is stored in DBWeaponSkinData (skin {skin}, type {weapon}), not in this item's record."
        )),
    })
}

/// The row of a [`WEAPON_SKINS`] table (`records`) for `skin` on weapon type `weapon`; the first, as there should be
/// one only.
pub fn skin_row(schema: &Schema, root: &Table, skin: u32, weapon: u8) -> Result<Option<usize>> {
    for (at, row) in tables(schema, root, "records")?.iter().enumerate() {
        if int(schema, row, "skin")? == i64::from(skin)
            && int(schema, row, "type")? == i64::from(weapon)
        {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// Writes `model` as `column` (`weapon` or `weapon1`) of the [`WEAPON_SKINS`] row of `skin` on weapon type `weapon`, as
/// one undo step of `session`; with no such row, a new one at the end holds it (the other faction's model 0: its own
/// weapon). Returns the row.
pub fn set_skin_model(
    session: &mut Session,
    skin: u32,
    weapon: u8,
    column: &str,
    model: u16,
) -> Result<usize> {
    if !matches!(column, "weapon" | "weapon1") {
        return Err(FormatError::invalid(format!(
            "{column} is no model of a weapon skin"
        )));
    }
    let list = [Step::Field("records".to_owned())];
    let found = skin_row(&session.doc.schema, &session.doc.root, skin, weapon)?;
    if let Some(row) = found {
        let path = [
            &list[..],
            &[Step::Index(row), Step::Field(column.to_owned())],
        ]
        .concat();
        session.set(&path, &model.to_string())?;
        return Ok(row);
    }
    let cell = |name: &str, text: String| FieldEdit {
        path: vec![Step::Field(name.to_owned())],
        text,
    };
    let edits = [
        cell("skin", skin.to_string()),
        cell("type", weapon.to_string()),
        cell(column, model.to_string()),
    ];
    session.insert_set(&list, &edits)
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
