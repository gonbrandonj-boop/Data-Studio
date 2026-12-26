//! What an old client's item or monster row draws, found as the game client finds it: the routes of
//! [`crate::tables::models`] and [`crate::tables::looks`] (each cited there), with the old client's own `.ITM`, `.MLT`,
//! `.MON` and `Monster.SData`, every mesh read by the reader the client gives it ([`super::reader_of`]). Nothing is
//! opened here: the caller reads each table file a route names ([`Tables`]). A row of the client's own `.MON`,
//! `.ITM`, `.MLT` or `.ALT` draws the files it names itself ([`Wanted::Own`]), and a row names the clips that move it
//! ([`Drawn::clips`]), which [`super::ani`] reads. Armour, a costume, a cloak and a body part list's row are
//! drawn on a whole character ([`body_parts`]).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::hold::{self, Hold};
use super::{Reader, reader_of};
use crate::fb::{Schema, Table};
use crate::sdata::fields::{bytes_of, int_of, signed_of, tables_of};
use crate::tables::TableDocument;
use crate::tables::characters::{CharFile, char_row_look, record_note};
use crate::tables::looks::{
    Body, FACE, FIRST_PET, HELMET, ItemLook, PARTS, PartFiles, action_clip, action_clips,
    body_parts, body_rows, clip_order, cloak_of, cloak_paths, cloak_texture, costume_rows_of,
    creature_row_look, entity_files, item_row_look, monster_model, sdata_npc_look, six_parts,
    transform_rows, wing_catalog,
};
use crate::tables::models::{item_model_assets, item_model_table, item_row_model};
use crate::tables::path::Step;

#[cfg(test)]
mod tests;

/// The monster templates the client reads: exactly `data\Monster\Monster.SData`.
pub const MONSTERS: &str = r"Monster\Monster.SData";
/// The monsters' model catalog: exactly `data\Monster\Monster.MON`.
pub const MONSTER_MODELS: &str = r"Monster\Monster.MON";
/// The NPC model catalog `LoadNpcModel` reads.
pub const NPC_MODELS: &str = r"Npc\Npc.MON";
/// Episode 8's monster templates, which its client reads instead of `Monster.SData` (EP8 00442130, v68 00570D50; the
/// `Monster.SData` beside it is an older revision), in its `BinarySData` folder.
pub const EP8_MONSTERS: &str = r"BinarySData\DBMonsterData.SData";
/// The newer Episode 8 client's weapon skins: by skin and weapon type, the model each faction sees (0x140059640).
pub const WEAPON_SKINS: &str = r"BinarySData\DBWeaponSkinData.SData";
/// The costumes the client reads: `data\Item\DualLayerClothes.SData`; without it, none.
pub const COSTUMES: &str = r"Item\DualLayerClothes.SData";
/// Episode 8's costumes, which its client reads instead (EP8 00443710).
pub const EP8_COSTUMES: &str = r"BinarySData\DBDualLayerClothesData.SData";

/// Why a list other than an item's or a monster's, or a character file's own, draws nothing here.
pub const ONLY_ITEMS_AND_MONSTERS: &str = "only the item, monster, NPC, costume, weapon skin and transformation lists of an old client, and the rows of its \
     .MON, .ITM, .MLT and .ALT files, draw a model here";

/// One mesh a row draws: its file in the client, the reader the client reads it with, the texture it is drawn with
/// (`None`: drawn white) and its alpha byte. `hold`: held by the character the other parts are, where the game draws
/// it ([`held_on`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub mesh: String,
    pub reader: Reader,
    pub texture: Option<String>,
    pub alpha: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<Hold>,
}

/// What a row draws.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawn {
    pub parts: Vec<Part>,
    /// Files the client draws nothing without, never read here: a catalog record's clips.
    pub needed: Vec<String>,
    /// A part's texture missing from the client: `true`, the client draws nothing (a catalog record's
    /// part files are all needed); `false`, that part is drawn white.
    pub textures_needed: bool,
    /// Where the page draws it otherwise than the game does, in words for the stage.
    pub notes: Vec<String>,
    /// The clips that move it, the idle one first, each once (an entity's: those its loader keeps, `kept_slot`); none:
    /// it stands as its files store it.
    pub clips: Vec<String>,
    /// An entity's clips as its record names them: the animation slot, and its file.
    pub slots: Vec<(usize, String)>,
    /// Worn on a body: a part keeps only the bones its vertices use; otherwise the clip must move every bone.
    pub worn: bool,
    /// The parts (by place) the game leaves out when their mesh is not in the client (a cloak's skinned mesh): the body
    /// around the row's own part. Any other part missing refuses the row.
    pub optional: Vec<usize>,
}

/// What a row asks for, read from the row alone (a draft in it too).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
    /// Record `record` of the weapon or shield table `table` (`Item\NN.ITM`).
    Weapon { table: String, record: u32 },
    /// A weapon skin: the record of `table` its [`WEAPON_SKINS`] row gives.
    Skin { table: String, skin: Skin },
    /// A row that names a model of `table` for each faction, the Alliance of Light's and then the Union of Fury's: a
    /// transformation's weapon (Episode 8's `TransformWeaponModel`) or a weapon skin table's own row. A side is its
    /// record, or why the row draws nothing for that faction.
    Sided { table: String, sides: [Side; 2] },
    /// What any other row draws, on `body` when it is worn. `bodies`: an item's the page may draw it on instead, those
    /// that may wear it ([`wearers`]), `body` first.
    Look {
        look: ItemLook,
        body: Body,
        bodies: Option<Vec<Body>>,
    },
    /// A row of the client's own `.MON`, `.ITM` or `.ALT`: the files it names itself and what the stage calls it.
    Own { drawn: Drawn, kind: &'static str },
}

/// One faction's model of a [`Wanted::Sided`] row: the record, or why nothing is drawn.
pub type Side = std::result::Result<u32, String>;

/// A weapon skin item: its skin (DBItemData's `arg10`, record bytes 114-117), the weapon type it is drawn on and
/// whether the Union of Fury's model is drawn (its faction 3 to 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skin {
    pub skin: u32,
    pub weapon: u8,
    pub fury: bool,
    /// Faction 6, for both: drawn as the Alliance of Light sees it unless `fury` is set for it.
    pub both: bool,
}

/// The newer Episode 8 client's sigils: no model, set into an earring or a weapon skin (DBSigilData's host).
pub const SIGIL: u8 = 140;
pub const SIGIL_DRAWS_NONE: &str = "A sigil has no model: the game sets it into an earring or a weapon skin and shows only its icon";

/// The weapon type a skin of `item_type` is drawn on: 200 + n is weapon type n, 219 and 234 the shields.
pub fn skin_weapon(item_type: u8) -> Option<u8> {
    match item_type {
        201..=215 | 219 | 234 => Some(item_type - 200),
        _ => None,
    }
}

/// A table file of the client by its path, read as the game reads it; `None` when the client has no such file.
pub type Tables<'a> =
    dyn FnMut(&str) -> std::result::Result<Option<Arc<TableDocument>>, String> + 'a;

/// What row `row` of the list `list` of a table (`schema_id`, `schema`, `root`) at `path` in the client asks for: an
/// item's (Item.SData's `items`), a monster's (Monster.SData's `monsters`) or a character file's own ([`own`]). `Err`:
/// why nothing is drawn.
pub fn wanted(
    schema_id: &str,
    path: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
) -> std::result::Result<Wanted, String> {
    if let Some(own) = own(schema_id, path, schema, root, list, row) {
        return own;
    }
    // An NpcQuest.SData's NPC: its Portrait model is its body too (`sdata_npc_look`).
    if schema_id == "NPCQ" && matches!(list, [Step::Field(f)] if f == "npcs") {
        return Ok(Wanted::Look {
            look: sdata_npc_look(schema, root, row)?,
            body: Body::default(),
            bodies: None,
        });
    }
    // A costume table's own row: the six rows it names, on a whole body. The record says nothing of who wears it (the
    // costume's item does), so every character is offered.
    if schema_id == "DLCL" && matches!(list, [Step::Field(f)] if f == "records") {
        let model = costume_model(schema, root, row).map_err(|e| e.to_string())?;
        let bodies = wearing(ANY_FAMILY, &[true; 6], 0);
        return Ok(Wanted::Look {
            look: ItemLook::Costume { model },
            body: bodies.first().copied().unwrap_or_default(),
            bodies: Some(bodies),
        });
    }
    // A transformation table's own row (Episode 8): its six rows, taken from the lists of whoever is transformed
    // ([`ItemLook::Transform`]), so every character is offered.
    if schema_id == "TRMD" && matches!(list, [Step::Field(f)] if f == "records") {
        let parts = transform_rows(schema, root, row).map_err(|e| e.to_string())?;
        let bodies = wearing(ANY_FAMILY, &[true; 6], 0);
        return Ok(Wanted::Look {
            look: ItemLook::Transform { parts },
            body: bodies.first().copied().unwrap_or_default(),
            bodies: Some(bodies),
        });
    }
    if schema_id == "TRWP" && matches!(list, [Step::Field(f)] if f == "records") {
        return transform_weapon(schema, root, row);
    }
    if schema_id == "WSKN" && matches!(list, [Step::Field(f)] if f == "records") {
        return skin_row(schema, root, row);
    }
    let items = schema_id == "ITEM" && matches!(list, [Step::Field(f)] if f == "items");
    if !items {
        return match creature_row_look(schema_id, schema, root, list, row) {
            Some(look) if schema_id == "MONS" => Ok(Wanted::Look {
                look: look?,
                body: Body::default(),
                bodies: None,
            }),
            _ => Err(ONLY_ITEMS_AND_MONSTERS.to_owned()),
        };
    }
    let (item_type, model) = item_row_model(schema_id, schema, root, list, row)?;
    if item_type == SIGIL {
        return Err(SIGIL_DRAWS_NONE.to_owned());
    }
    if let Some(weapon) = skin_weapon(item_type) {
        let read = || -> crate::Result<(Vec<u8>, u64)> {
            let item = &tables_of(schema, root, "items")?[row];
            Ok((
                bytes_of(schema, item, "fixed_record")?,
                int_of(schema, item, "family")?,
            ))
        };
        let (fixed, family) = read().map_err(|e| e.to_string())?;
        let skin = fixed
            .get(114..118)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        return Ok(Wanted::Skin {
            table: item_model_table(weapon)?,
            skin: Skin {
                skin,
                weapon,
                fury: (3..=5).contains(&family),
                both: family == 6,
            },
        });
    }
    // `ResolveCharacterAttachment` holds a weapon or shield; any other type is worn
    // or carried by its equipment slot.
    if let Ok(table) = item_model_table(item_type) {
        return Ok(Wanted::Weapon {
            table,
            record: model,
        });
    }
    let (look, body) = item_row_look(schema, root, row, item_type, model)?;
    let worn = matches!(
        look,
        ItemLook::Armour { .. }
            | ItemLook::Costume { .. }
            | ItemLook::Cloak { .. }
            | ItemLook::Mount { .. }
    );
    let bodies = if worn {
        Some(wearers(schema, root, row, body).map_err(|e| e.to_string())?)
    } else {
        None
    };
    Ok(Wanted::Look { look, body, bodies })
}

/// The bodies that may wear item row `row` (`Body::may_wear`: `ItemFamilyAllowed`, `ItemSexAllowed`, `ItemJobAllowed`),
/// `first` ([`Body::for_item`]) first; when none may, those its
/// family rule allows, as `for_item` falls back to them.
fn wearers(schema: &Schema, root: &Table, row: usize, first: Body) -> crate::Result<Vec<Body>> {
    let Some(item) = tables_of(schema, root, "items")?.get(row) else {
        return Ok(vec![first]);
    };
    let byte = |name| int_of(schema, item, name).map(|v| u8::try_from(v).unwrap_or(u8::MAX));
    let (family, special) = (byte("family")?, byte("special")?);
    let mut jobs = [false; 6];
    for (job, value) in jobs.iter_mut().zip(bytes_of(schema, item, "jobs")?) {
        *job = value != 0;
    }
    let mut out = wearing(family, &jobs, special);
    if out.is_empty() {
        out = wearing(family, &[true; 6], special);
    }
    out.retain(|b| *b != first);
    out.insert(0, first);
    Ok(out)
}

/// The characters that may hold the weapon or shield of row `row` ([`held_on`]): an item's, those that may wear it,
/// the first class that may first ([`wearers`]). A row of another list that names a weapon's model (a
/// transformation's, a weapon skin table's) says nothing of who holds it: every character.
pub fn holders(
    schema_id: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
) -> Vec<Body> {
    let any = || wearing(ANY_FAMILY, &[true; 6], 0);
    if !(schema_id == "ITEM" && matches!(list, [Step::Field(f)] if f == "items")) {
        return any();
    }
    let read = || -> crate::Result<Option<Vec<Body>>> {
        let Some(item) = tables_of(schema, root, "items")?.get(row) else {
            return Ok(None);
        };
        let byte = |name| int_of(schema, item, name).map(|v| u8::try_from(v).unwrap_or(u8::MAX));
        let jobs = bytes_of(schema, item, "jobs")?;
        let first = Body::for_item(byte("family")?, &jobs, byte("special")?);
        wearers(schema, root, row, first).map(Some)
    };
    read().ok().flatten().unwrap_or_else(any)
}

/// A family every race passes ([`Body::may_wear`]).
const ANY_FAMILY: u8 = u8::MAX;

/// The characters there are (a race with a class it has, man and woman) that may wear an item of this family rule,
/// these jobs and this `special`.
fn wearing(family: u8, jobs: &[bool; 6], special: u8) -> Vec<Body> {
    let all = (0..4u8).flat_map(|race| {
        (0..6u8).flat_map(move |job| (0..2u8).map(move |sex| Body { race, job, sex }))
    });
    all.filter(|b| b.may_wear(family, jobs, special)).collect()
}

/// The costume model (`index`) of record `row` of a costume table.
fn costume_model(schema: &Schema, root: &Table, row: usize) -> crate::Result<usize> {
    let records = tables_of(schema, root, "records")?;
    let record = records.get(row).ok_or_else(|| {
        crate::error::FormatError::invalid(format!("the costume table has no row {row}"))
    })?;
    Ok(usize::try_from(int_of(schema, record, "index")?).unwrap_or(usize::MAX))
}

/// Of a costume table, the row the game takes for the costume model of row `row`: the first that has it, or the last
/// when `last` (Episode 8's own table, [`costume_rows_of`]). `None`: `row` itself, or no such row.
pub fn costume_taken(schema: &Schema, root: &Table, row: usize, last: bool) -> Option<usize> {
    let records = tables_of(schema, root, "records").ok()?;
    let model = int_of(schema, records.get(row)?, "index").ok()?;
    let same = |r: &&Table| int_of(schema, r, "index").ok() == Some(model);
    let taken = match last {
        true => records.iter().rposition(|r| same(&r))?,
        false => records.iter().position(|r| same(&r))?,
    };
    (taken != row).then_some(taken)
}

/// The types whose rows of the transformation weapon table the game asks for: a weapon's base type, or a shield's.
const HELD_TYPES: [u8; 17] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 19, 34];

/// Row `row` of a transformation weapon table. Read in the client of 2026: a transformed character's weapon is looked
/// up by its base type (0x140074E50, the types of 0x14023F1E0), its model number becomes the row's `weapon` (Alliance
/// of Light) or `weapon1` (Union of Fury), and the weapon is built again from the list of its own type with that
/// number (0x14014D2E0), 0 included: a number past the list draws nothing.
fn transform_weapon(
    schema: &Schema,
    root: &Table,
    row: usize,
) -> std::result::Result<Wanted, String> {
    let read = || -> crate::Result<Option<[u64; 3]>> {
        let records = tables_of(schema, root, "records")?;
        let Some(record) = records.get(row) else {
            return Ok(None);
        };
        Ok(Some([
            int_of(schema, record, "type")?,
            int_of(schema, record, "weapon")?,
            int_of(schema, record, "weapon1")?,
        ]))
    };
    let [kind, light, fury] = read()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("the transformation weapon table has no row {row}"))?;
    let held = u8::try_from(kind).ok().filter(|t| HELD_TYPES.contains(t));
    let Some(held) = held else {
        return Err(format!(
            "the game asks this table for a weapon's base type (1 to 15) or a shield's (19, 34): no weapon reaches the \
             row of type {kind}, and nothing is drawn for it"
        ));
    };
    let record = |n: u64| Ok(u32::try_from(n).unwrap_or(u32::MAX));
    Ok(Wanted::Sided {
        table: item_model_table(held)?,
        sides: [record(light), record(fury)],
    })
}

/// Row `row` of the weapon skin table itself ([`WEAPON_SKINS`]): the model each faction sees on a weapon of the row's
/// type, by the rules [`skinned`] reads a skin item's row with. A model of 0 keeps the equipped weapon's own, so the
/// skin draws nothing for that faction. A row the game's loader drops ([`dropped`]) draws nothing for either.
fn skin_row(schema: &Schema, root: &Table, row: usize) -> std::result::Result<Wanted, String> {
    let read = || -> crate::Result<Option<[i64; 4]>> {
        let records = tables_of(schema, root, "records")?;
        let Some(record) = records.get(row) else {
            return Ok(None);
        };
        let cell = |name| signed_of(schema, record, name);
        Ok(Some([
            cell("skin")?,
            cell("type")?,
            cell("weapon")?,
            cell("weapon1")?,
        ]))
    };
    let [skin, kind, light, fury] = read()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("the weapon skin table has no row {row}"))?;
    let held = u8::try_from(kind).ok().filter(|t| HELD_TYPES.contains(t));
    let Some(held) = held else {
        return Err(format!(
            "a weapon skin is drawn on a weapon's item type (1 to 15) or a shield's (19, 34): no skin item reaches \
             the row of type {kind}, and nothing is drawn for it"
        ));
    };
    if !(1..=i64::from(u32::MAX)).contains(&skin) {
        return Err(format!(
            "this row's skin {skin} is not 1 to 4294967295: the game drops the row, and draws no skin of it"
        ));
    }
    if let Some(why) = dropped([light, fury]) {
        return Err(format!("this row's {why}"));
    }
    let side = |model: i64, who: &str| match u32::try_from(model) {
        Ok(model) if model != 0 => Ok(model),
        _ => Err(format!(
            "this row's model for {who} is 0: the game draws the equipped weapon's own model, and the skin none"
        )),
    };
    Ok(Wanted::Sided {
        table: item_model_table(held)?,
        sides: [
            side(light, "the Alliance of Light"),
            side(fury, "the Union of Fury"),
        ],
    })
}

/// Why the game's loader drops a weapon skin row whole, for both factions (the client of 2026, 0x140059640; the
/// table's own check says the same of it) for its models: one of either faction that is not 0 to 65535.
fn dropped(models: [i64; 2]) -> Option<String> {
    let model = models.into_iter().find(|m| !(0..=0xFFFF).contains(m))?;
    Some(format!(
        "model {model} is not 0 to 65535: the game drops the row, and draws no skin of it for either faction"
    ))
}

/// The face that row `row` of a costume table names, when it is not 0. Episode 8's table has the column (`empty`) and
/// its game does not read it: wearing a costume, a character keeps its own face (the client of 2026, 0x140074700).
pub fn costume_face(schema: &Schema, root: &Table, row: usize) -> Option<usize> {
    let records = tables_of(schema, root, "records").ok()?;
    let face = six_parts(schema, records.get(row)?)?[FACE];
    (face != 0).then_some(face)
}

/// A pack path without Episode 8's leading `data\`: the paths the client's lookup takes.
pub fn in_client(path: &str) -> &str {
    match path.get(..5) {
        Some(head) if head.eq_ignore_ascii_case("data\\") => &path[5..],
        _ => path,
    }
}

/// What row `row` of a character file's own list draws: a `.MON` record, an `.ITM`
/// record, an `.MLT` row on its whole body (the studio's own look of it,
/// the list itself is read by [`drawn`], draft and all, from `tables`) or an `.ALT` action's clip.
/// `None`: no such list.
fn own(
    schema_id: &str,
    path: &str,
    schema: &Schema,
    root: &Table,
    list: &[Step],
    row: usize,
) -> Option<std::result::Result<Wanted, String>> {
    let [Step::Field(field)] = list else {
        return None;
    };
    let path = in_client(path);
    let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
    let file = CharFile::of(path);
    let made = match (schema_id, field.as_str()) {
        ("MON_", "records") => own_record(file, folder, schema, root, row),
        ("ITM_", "entries") => {
            let record = u32::try_from(row).unwrap_or(u32::MAX);
            item_model_assets(record, schema, root)
                .map_err(|why| format!("{path}: {why}, so the game draws nothing"))
                .and_then(|(mesh, texture, alpha)| {
                    let part = part(PartFiles {
                        mesh,
                        texture,
                        alpha: alpha.unwrap_or_default(),
                    })?;
                    Ok(Wanted::Own {
                        drawn: Drawn {
                            parts: vec![part],
                            ..Drawn::default()
                        },
                        kind: "held",
                    })
                })
        }
        ("MLT_", "entries") => match char_row_look(schema_id, path, (0, 0), list, row) {
            Some((look, body)) => Ok(Wanted::Look {
                look,
                body,
                bodies: None,
            }),
            None => Err(format!(
                "{path} is no body part list the game names, so no body wears its rows"
            )),
        },
        ("ALT_", "actions") => match action_clip(folder, schema, root, row) {
            Ok(Some(clip)) => Ok(Wanted::Own {
                drawn: Drawn {
                    clips: vec![clip],
                    ..Drawn::default()
                },
                kind: "clip",
            }),
            Ok(None) => Err("the body does not have this action".to_owned()),
            Err(e) => Err(e.to_string()),
        },
        _ => return None,
    };
    Some(made)
}

/// Record `row` of a `.MON` catalog, its files under `folder`: drawn as the game draws it, with what the game asks of
/// the catalog beyond that said (`record_note`).
fn own_record(
    file: CharFile,
    folder: &str,
    schema: &Schema,
    root: &Table,
    row: usize,
) -> std::result::Result<Wanted, String> {
    // Whoever uses the catalog: no monster's or wing's own rule (`char_row_look`).
    let look = ItemLook::Record {
        archive_id: 0,
        entry: 0,
        model: row,
    };
    let files = entity_files(&look, folder, schema, root, row).map_err(|e| e.to_string())?;
    let note = record_note(file, schema, root, row).map_err(|e| e.to_string())?;
    let drawn = Drawn {
        parts: files
            .parts
            .into_iter()
            .map(part)
            .collect::<Result<_, _>>()?,
        clips: clip_order(
            Some(files.idle),
            files.loaded.iter().map(|(_, c)| c.clone()),
        ),
        slots: files.loaded,
        needed: files.clips.into_iter().map(|(_, clip)| clip).collect(),
        textures_needed: true,
        notes: note.map(str::to_owned).into_iter().collect(),
        ..Drawn::default()
    };
    Ok(Wanted::Own {
        drawn,
        kind: "monster",
    })
}

/// The clips of every action of the body's action list at `path` (empty actions are none), each once; when the client
/// has no such list, a note says what the game does: it reads the list for every body and draws none without it.
/// The row is drawn here anyway, as its files store it.
pub(super) fn body_clips(
    path: &str,
    tables: &mut Tables<'_>,
) -> std::result::Result<(Vec<String>, Option<String>), String> {
    let Some(doc) = tables(path)? else {
        return Ok((
            Vec::new(),
            Some(format!(
                "{path} is not in this client: the game draws no body without it. Here the row stands as its files \
                 store it."
            )),
        ));
    };
    let folder = path.rsplit_once('\\').map_or("", |(folder, _)| folder);
    let clips = action_clips(folder, &doc.schema, &doc.root).map_err(|e| e.to_string())?;
    Ok((clips, None))
}

/// The files `wanted` draws, its tables read with `tables`. `Err`: why the client draws nothing.
pub fn drawn(wanted: &Wanted, tables: &mut Tables<'_>) -> std::result::Result<Drawn, String> {
    let (look, body) = match wanted {
        Wanted::Weapon { table, record } => return weapon(table, *record, tables),
        Wanted::Skin { table, skin } => return skinned(table, *skin, tables),
        Wanted::Sided { table, sides } => return weapon(table, sides[0].clone()?, tables),
        Wanted::Look { look, body, .. } => (look, body),
        Wanted::Own { drawn, .. } => return Ok(drawn.clone()),
    };
    let (folder, catalog, record) = match *look {
        ItemLook::Armour { .. }
        | ItemLook::Hair { .. }
        | ItemLook::Costume { .. }
        | ItemLook::Transform { .. }
        | ItemLook::Cloak { .. } => return worn(look, body, tables),
        ItemLook::Monster { model, .. } => ("Monster", MONSTER_MODELS.to_owned(), model),
        ItemLook::WingRow { model } => wing(1000, model),
        ItemLook::Wing { monster, .. } => {
            let (model, level) = template(monster, tables)?;
            wing(level, model)
        }
        // `FunctionalPetTemplateBase` + the item's model.
        ItemLook::Pet { model } => {
            let (record, _) = template(FIRST_PET + model, tables)?;
            ("Monster", MONSTER_MODELS.to_owned(), record)
        }
        ItemLook::Mount { model } => ("Vehicle", body.vehicle_catalog()?.to_owned(), model),
        ItemLook::Npc { model } => ("Npc", NPC_MODELS.to_owned(), model),
        ItemLook::Record { .. } | ItemLook::Held { .. } => {
            return Err(ONLY_ITEMS_AND_MONSTERS.to_owned());
        }
    };
    entity(look, folder, &catalog, record, tables)
}

/// A wing's folder and catalog. An old client's wings are only in `data\Character\Wing` (00431680);
/// `Character\WingEp8` is the folder of Episode 8's wings.
fn wing(level: i64, model: usize) -> (&'static str, String, usize) {
    let (folder, catalog) = wing_catalog(level, false);
    (folder, catalog.to_owned(), model)
}

/// `path` read with `tables`; refused when the client does not hold it.
fn table(path: &str, tables: &mut Tables<'_>) -> std::result::Result<Arc<TableDocument>, String> {
    tables(path)?.ok_or_else(|| format!("{path} is not in this client, so the game draws nothing"))
}

/// Template `id` of the monster table the client reads (Episode 8's [`EP8_MONSTERS`], else [`MONSTERS`]): its catalog
/// record and level.
fn template(id: usize, tables: &mut Tables<'_>) -> std::result::Result<(usize, i64), String> {
    let monsters = match tables(EP8_MONSTERS)? {
        Some(doc) => doc,
        None => table(MONSTERS, tables)?,
    };
    monster_model(&monsters.schema, &monsters.root, id).map_err(|e| e.to_string())
}

/// The reader of `files`' mesh; refused for a `.glb`, which an old client does not read.
fn part(files: PartFiles) -> std::result::Result<Part, String> {
    let reader = reader_of(&files.mesh)
        .ok_or_else(|| format!("{} is no mesh an old client reads", files.mesh))?;
    Ok(Part {
        mesh: files.mesh,
        reader,
        texture: files.texture,
        alpha: files.alpha,
        hold: None,
    })
}

/// The model of `skin`'s row of [`WEAPON_SKINS`], record of `table`. A row the game drops, a skin with no row or a model
/// of 0 draws the equipped weapon's own: the skin alone draws nothing.
fn skinned(table: &str, skin: Skin, tables: &mut Tables<'_>) -> std::result::Result<Drawn, String> {
    let Skin {
        skin: id,
        weapon: kind,
        fury,
        both,
    } = skin;
    let doc = tables(WEAPON_SKINS)?.ok_or_else(|| {
        format!("{WEAPON_SKINS} is not in this client: the game draws no weapon skin")
    })?;
    let read = || -> crate::Result<Option<[i64; 2]>> {
        for row in tables_of(&doc.schema, &doc.root, "records")? {
            let cell = |name| signed_of(&doc.schema, row, name);
            if cell("skin")? == i64::from(id) && cell("type")? == i64::from(kind) {
                return Ok(Some([cell("weapon")?, cell("weapon1")?]));
            }
        }
        Ok(None)
    };
    let models = read().map_err(|e| e.to_string())?;
    // A model of the other faction that the loader refuses takes the row from this one too.
    if let Some(why) = models.and_then(dropped) {
        return Err(format!("skin {id}'s {why}"));
    }
    let model = models.map(|models| models[usize::from(fury)]);
    let own = "the game draws the equipped weapon's own model, and the skin none";
    let model = match model {
        None => {
            return Err(format!(
                "{WEAPON_SKINS} has no row of skin {id} for weapon type {kind}: {own}"
            ));
        }
        Some(0) => {
            return Err(format!(
                "skin {id}'s model for weapon type {kind} is 0: {own}"
            ));
        }
        Some(m) => u32::try_from(m)
            .ok()
            .filter(|m| *m <= 0xFFFF)
            .ok_or_else(|| {
                format!("skin {id}'s model {m} is not 0 to 65535: the game drops its row")
            })?,
    };
    let mut drawn = weapon(table, model, tables)?;
    if both {
        let side = if fury {
            "the Union of Fury"
        } else {
            "the Alliance of Light"
        };
        drawn
            .notes
            .push(format!("Both factions may use it: drawn as {side} sees it"));
    }
    Ok(drawn)
}

/// Record `record` of `Item\NN.ITM`, its `.3DO` and the
/// record's texture (drawn white when it names none).
fn weapon(path: &str, record: u32, tables: &mut Tables<'_>) -> std::result::Result<Drawn, String> {
    let doc = table(path, tables)?;
    let (mesh, texture, alpha) = item_model_assets(record, &doc.schema, &doc.root)
        .map_err(|why| format!("{path}: {why}, so the game draws nothing"))?;
    let part = part(PartFiles {
        mesh,
        texture,
        alpha: alpha.unwrap_or_default(),
    })?;
    Ok(Drawn {
        parts: vec![part],
        ..Drawn::default()
    })
}

/// `look` on the whole of `body`: its six part lists and its
/// hair list (`<stem>_<part>.MLT`) give row 0 of each other part and face 0, the
/// look's own row or a costume's six in their place, and the hair unless headgear hides it ([`body_parts`]); moved by
/// the body's actions, a cloak's cloth by the game alone ([`cloak`]). A list the client lacks draws nothing there.
fn worn(
    look: &ItemLook,
    body: &Body,
    tables: &mut Tables<'_>,
) -> std::result::Result<Drawn, String> {
    let (race, stem) = body.profile()?;
    let folder = format!(r"Character\{race}");
    let mut drawn = dressed(look, body, tables)?;
    if let ItemLook::Cloak { model } = *look {
        cloak(&mut drawn, body, model, tables)?;
    } else {
        let (clips, note) = body_clips(&format!(r"{folder}\{stem}_action.alt"), tables)?;
        drawn.clips = clips;
        drawn.notes.extend(note);
    }
    Ok(drawn)
}

/// The parts of `body` with `look` on it ([`worn`]), unmoved: every part that is not the look's own is `optional`. A
/// look that names no part of a body (a weapon's) gives the bare body, all of it optional.
fn dressed(
    look: &ItemLook,
    body: &Body,
    tables: &mut Tables<'_>,
) -> std::result::Result<Drawn, String> {
    let (race, stem) = body.profile()?;
    let folder = format!(r"Character\{race}");
    let costume = match *look {
        ItemLook::Costume { model } => Some(costume(model, tables)?),
        _ => None,
    };
    let mut docs = Vec::new();
    for name in PARTS.iter().chain(&["hair"]) {
        docs.push(tables(&format!(r"{folder}\{stem}_{name}.MLT"))?);
    }
    let lists: Vec<_> = docs
        .iter()
        .map(|d| d.as_deref().map(|d| (&*d.schema, &d.root)))
        .collect();
    let found = body_parts(look, costume, (&folder, stem), &lists).map_err(|e| e.to_string())?;
    let mut drawn = Drawn {
        worn: true,
        ..Drawn::default()
    };
    if let Some(rows) = named_rows(look, costume) {
        drawn.notes.extend(past_the_end(stem, &docs, rows));
    }
    drawn.notes.extend(transform_notes(look, body, stem));
    for found in found? {
        if !found.own {
            drawn.optional.push(drawn.parts.len());
        }
        drawn.parts.push(part(found.files)?);
    }
    Ok(drawn)
}

/// Why a row that is no weapon or shield is not drawn held.
pub const ONLY_HELD: &str = "only a weapon or a shield is held by a character";

/// `wanted`, a weapon or a shield, held by `body` as the game draws it ([`hold`]): the bare body (row 0 of each part
/// and hair 0, as a new character stands) with the item at its hand's bone. `clips`: the clip of the action the
/// item's type stands ready in, then those of the actions it attacks with, each once. `Err`: why it is not drawn so.
pub fn held_on(
    wanted: &Wanted,
    body: &Body,
    tables: &mut Tables<'_>,
) -> std::result::Result<Drawn, String> {
    let (Wanted::Weapon { table, .. } | Wanted::Skin { table, .. } | Wanted::Sided { table, .. }) =
        wanted
    else {
        return Err(ONLY_HELD.to_owned());
    };
    let item = drawn(wanted, tables)?;
    held_item(item, table, body, tables)
}

/// [`held_on`] for what a record of the model table `table` (`Item\NN.ITM`) draws, `item`: the table's own row too.
pub fn held_item(
    mut item: Drawn,
    table: &str,
    body: &Body,
    tables: &mut Tables<'_>,
) -> std::result::Result<Drawn, String> {
    let (race, stem) = body.profile()?;
    let category = hold::category(table).ok_or_else(|| ONLY_HELD.to_owned())?;
    let at = hold::hold(stem, category).ok_or_else(|| ONLY_HELD.to_owned())?;
    // The game draws what is equipped second in the other hand when it is of one of these two types (00415cf2):
    // only the row's own item is drawn here.
    if matches!(category, 5 | 15) {
        item.notes.push(
            "The game can draw a second weapon of this type in the character's other hand; only the weapon hand's \
             is drawn here."
                .to_owned(),
        );
    }
    // The body around the item: a held item names no part of it, so each is the body's own row 0, left out where the
    // client lacks it, as the game leaves it out.
    let bare = ItemLook::Held {
        archive_id: 0,
        entry: 0,
        model: 0,
    };
    let mut out = dressed(&bare, body, tables)?;
    let folder = format!(r"Character\{race}");
    let list = format!(r"{folder}\{stem}_action.alt");
    let Some(actions) = tables(&list)? else {
        return Err(format!(
            "{list} is not in this client: the game draws no body without it, and the hand is a bone of the body's \
             motion"
        ));
    };
    let stance = hold::stance(category);
    let clip =
        |row| action_clip(&folder, &actions.schema, &actions.root, row).map_err(|e| e.to_string());
    let ready = clip(stance.ready)?.ok_or_else(|| {
        format!(
            "action {} of {list}, which the game stands in with this item, names no clip",
            stance.ready
        )
    })?;
    let mut attacks = Vec::new();
    for row in stance.attacks {
        attacks.extend(clip(row)?);
    }
    out.clips = clip_order(Some(ready), attacks);
    for mut part in item.parts.drain(..) {
        part.hold = Some(at);
        out.parts.push(part);
    }
    out.notes.append(&mut item.notes);
    Ok(out)
}

/// The six rows a costume (its `costume` rows) or a transformation names of its own, in [`PARTS`] order; `None` for a
/// look that names one part or none.
fn named_rows(look: &ItemLook, costume: Option<[usize; 6]>) -> Option<[Option<usize>; 6]> {
    match look {
        ItemLook::Transform { .. } => Some(body_rows(look, None)),
        _ => costume.map(|rows| rows.map(Some)),
    }
}

/// What the game does with a transformation's rows that the picture cannot show, on `body` (its files start with
/// `stem`). Read in the client of 2026, 0x1400750E0: with no row it empties the places of the hands, the
/// lower part, the face and the head and leaves the upper part and the feet as they were; the head's row is taken
/// from the helmet list for a Human always, for another race while a costume is on or the character wears a helmet
/// with the game's VIDEO/HELMET setting on (read at 0x14017E800), and from the hair list otherwise. That it is the
/// helmet's slot whose item is asked is inferred from the slot order: the costume's slot, 15 places on, is the one
/// 0x140074940 reads.
fn transform_notes(look: &ItemLook, body: &Body, stem: &str) -> Vec<String> {
    let ItemLook::Transform { parts } = *look else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let kept: Vec<&str> = [(0, "Upper"), (3, "Feet")]
        .into_iter()
        .filter_map(|(part, name)| (parts[part] == 0).then_some(name))
        .collect();
    if !kept.is_empty() {
        let are = if kept.len() > 1 { "are" } else { "is" };
        out.push(format!(
            "{} {are} 0: the game changes nothing there, so the character keeps what it wears; nothing is drawn here.",
            kept.join(" and ")
        ));
    }
    if body.race != 0 && parts[HELMET] != 0 {
        out.push(format!(
            "Head is taken from {stem}_helmet.MLT here. The game does that for a Human always; for this race it does \
             while the character wears a helmet and helmets are shown, or wears a costume, and otherwise takes that \
             row of {stem}_hair.MLT."
        ));
    }
    out
}

/// The rows a costume or a transformation names (`rows`, in [`PARTS`] order; `None`: no part) that are past the end of
/// the lists `docs` of the body whose files start with `stem`: the game draws nothing there, and no file is missing
/// to say so. A list the client lacks says nothing.
fn past_the_end(
    stem: &str,
    docs: &[Option<Arc<TableDocument>>],
    rows: [Option<usize>; 6],
) -> Vec<String> {
    let mut out = Vec::new();
    for ((name, doc), row) in PARTS.iter().zip(docs).zip(rows) {
        let Some(row) = row else { continue };
        let entries = doc
            .as_deref()
            .and_then(|d| tables_of(&d.schema, &d.root, "entries").ok());
        if let Some(count) = entries.map(|e| e.len()).filter(|count| row >= *count) {
            out.push(format!(
                "{stem}_{name}.MLT has {count} rows: its row {row} draws nothing on this character."
            ));
        }
    }
    out
}

/// What [`worn`] says of the rows a costume or a transformation names, for a body that draws nothing of it and so is
/// refused: the rows past the end of `body`'s lists, and a transformation's notes. None for another look, or when the
/// costume's record or the body cannot be read.
pub fn row_gaps(look: &ItemLook, body: &Body, tables: &mut Tables<'_>) -> Vec<String> {
    let Ok((race, stem)) = body.profile() else {
        return Vec::new();
    };
    let costume = match *look {
        ItemLook::Costume { model } => costume(model, tables).ok(),
        _ => None,
    };
    let Some(rows) = named_rows(look, costume) else {
        return Vec::new();
    };
    let docs: Vec<_> = (PARTS.iter())
        .map(|name| {
            tables(&format!(r"Character\{race}\{stem}_{name}.MLT"))
                .ok()
                .flatten()
        })
        .collect();
    let mut out = past_the_end(stem, &docs, rows);
    out.extend(transform_notes(look, body, stem));
    out
}

/// The six body rows of costume `model` in the table the client reads (Episode 8's [`EP8_COSTUMES`], else
/// [`COSTUMES`], none without it): without its record the game draws no body. Of two records with the model, Episode
/// 8's table gives the last and the older file the first ([`costume_rows_of`]).
fn costume(model: usize, tables: &mut Tables<'_>) -> std::result::Result<[usize; 6], String> {
    let (doc, last) = match tables(EP8_COSTUMES)? {
        Some(doc) => (doc, true),
        None => {
            let doc = tables(COSTUMES)?.ok_or_else(|| {
                format!("{COSTUMES} is not in this client, so the game finds no costume {model} and draws no body")
            })?;
            (doc, false)
        }
    };
    let mut rows = costume_rows_of(&doc.schema, &doc.root, model, last)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| {
            format!("the costume table has no record {model}, so the game draws no body")
        })?;
    if last {
        // Episode 8's game leaves the face as the character has it, whatever the row's fifth column says (the client
        // of 2026, 0x140074700): the body here has face 0.
        rows[FACE] = 0;
    }
    Ok(rows)
}

/// Cloak `model` on `body`: control record `model` of the profile of a body without upper armour (`1_<stem>.pc`;
/// an old client's `.pc` keeps its records as `capes`), its cloth required, its skinned mesh left out when
/// missing, both with the race list's texture.
fn cloak(
    drawn: &mut Drawn,
    body: &Body,
    model: usize,
    tables: &mut Tables<'_>,
) -> std::result::Result<(), String> {
    let [profile, folder, textures] = cloak_paths(body)?;
    let list = tables(&textures)?;
    let doc = tables(&profile)?
        .ok_or_else(|| format!("{profile} is not in this client, so the game draws no cloak"))?;
    let (schema, root) = (&*doc.schema, &doc.root);
    let read = || -> crate::Result<_> {
        let control = match tables_of(schema, root, "capes")?.get(model) {
            Some(cape) => {
                let number = |name| int_of(schema, cape, name).map(|v| i64::from(v as u32 as i32));
                Some([number("mesh")?, number("texture")?, number("static_mesh")?])
            }
            None => None,
        };
        let files = cloak_of(&folder, schema, root, model, control)?;
        let texture = match &list {
            Some(t) => cloak_texture(body, &t.schema, &t.root, files.texture)?,
            None => None,
        };
        Ok((files, texture))
    };
    let (files, texture) = read().map_err(|e| e.to_string())?;
    let cloth = |mesh| PartFiles {
        mesh,
        texture: texture.clone(),
        alpha: 0,
    };
    drawn.parts.push(part(cloth(files.cloth))?);
    if let Some(fixed) = files.fixed {
        drawn.optional.push(drawn.parts.len());
        drawn.parts.push(part(cloth(fixed))?);
    }
    drawn.notes.push(
        "The game moves the cloth; it and the character are shown as their files store them."
            .to_owned(),
    );
    Ok(())
}

/// `LoadEntityModelAt`: record `record` of `catalog`, its files under `folder`.
fn entity(
    look: &ItemLook,
    folder: &str,
    catalog: &str,
    record: usize,
    tables: &mut Tables<'_>,
) -> std::result::Result<Drawn, String> {
    let doc = table(catalog, tables)?;
    let files =
        entity_files(look, folder, &doc.schema, &doc.root, record).map_err(|e| e.to_string())?;
    Ok(Drawn {
        parts: files
            .parts
            .into_iter()
            .map(part)
            .collect::<Result<_, _>>()?,
        clips: clip_order(
            Some(files.idle),
            files.loaded.iter().map(|(_, c)| c.clone()),
        ),
        slots: files.loaded,
        needed: files.clips.into_iter().map(|(_, clip)| clip).collect(),
        textures_needed: true,
        ..Drawn::default()
    })
}
