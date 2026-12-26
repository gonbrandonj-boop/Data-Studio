//! The built-in layout: the form of every legacy table and character list as the game client reads it, its field ids
//! in declaration order, at a reserved layout id. An old client's tables open through it with no layouts folder: the
//! studio's readers and writers of the legacy files set and read fields by name, so a layout is only the grid's shape.
//! Nothing is ever written in it as a table document (the studio refuses a table document in this layout), and it is
//! never read from or compared with the layouts folder.
//!
//! Each block of [`FBS`] is named by the legacy file it mirrors field for field, and by the Episode 8 files it also
//! comes from. Two parts are the studio's own, each marked "Not the client's": Episode 8's monster colour and the old
//! server's numbers after the client's `Monster` fields, the skills' server numbers live where the client's table has
//! them deprecated, and the PriestTalk and MonsterEx tables, for files no client reads. A field may have a default
//! (`= 1`), as flatc reads it.

use super::LayoutStore;
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Object, Schema, Type};

#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod tests;

/// The reserved layout id: neither 0, the layouts folder's id for the unshuffled schema, nor, but for a chance of one
/// in 2^32, the id of any other layout. A table document that drew it would be refused by the studio's writers, never
/// mixed up.
pub const LAYOUT: u32 = 0x5DA7_A001;

/// Every legacy table and list, as the client declares it.
const FBS: &str = r#"
// Set item members.
struct Pair16 { first: ushort; second: ushort; }

// Item\Item.SData. EP8: DBItemData, DBItemText. The server has no reader of the file
// (items come from the database).
table Item {
  key: ushort;
  model: ubyte;
  name: string;
  attack_range: ushort;
  icon: ubyte;
  stroke: ubyte;
  special: ubyte;
  required_level: ushort;
  family: ubyte;
  jobs: [ubyte];
  mode: ubyte;
  quality: ushort;
  stack_maximum: ubyte;
  word24: ushort;
  record26: ubyte;
  record69: ubyte;
  record5c: uint;
  record50: uint;
  record08: ubyte;
  record4c: uint;
  slots: ubyte;
  weapon_effect: ushort;
  record16: ushort;
  record1c: ushort;
  record1e: ushort;
  record20: uint;
  record27: ubyte;
  record2a: ubyte;
  record54: ushort;
  record18: ushort;
  restore: [ushort];
  record09: ubyte;
  name_text: [ubyte];
  description: [ubyte];
  fixed_record: [ubyte];
  record_a8: int;
  // Episode 8 DBItemData "casttime" (v68 0x56E0A0 stores it at record +0x90); 0 for a legacy Item.SData.
  cast_time: uint;
}
table ItemTable { items: [Item]; }

// Monster\Monster.SData. EP8: Monsters. The server has no reader of the file (the database).
table Monster {
  model: ushort;
  level: ushort;
  movement_speed: ubyte;
  element: ubyte;
  walk_milliseconds: uint;
  run_milliseconds: uint;
  walk_distance: ubyte;
  run_distance: ubyte;
  display_name: string;
  source_size: ubyte;
  classification: ubyte;
  attack_kinds: ubyte;
  second_attack_kinds: ubyte;
  third_attack_kinds: ubyte;
  functional_pet: bool;
  dyeing_size: float;
  point_shop_size: float;
  particle_effect_size: float;
  effect_height_3d: float;
  effect_size_3d: float;
  // Not the client's: Episode 8's Monster.SData colour, bytes 31, 32-33, 34 and 35 of its 36-byte records.
  // A monster without one draws as type 1, hue 0, saturation
  // 50, light 0, so those are the defaults.
  colortype: ubyte = 1;
  colorhue: ushort;
  colorsaturation: ubyte = 50;
  colorlight: ubyte;
  // Not the client's: the old server's numbers of the 31 bytes (sdata/monster.rs SERVER_SLOTS), at 4, 5-8, 22, 24, 26,
  // 28 and 29-30.
  ai: ubyte;
  hp: uint;
  attacktype1: ubyte;
  attacktype2: ubyte;
  attacktype3: ubyte;
  attackplus3: ubyte;
  questitem: ushort;
}
table MonsterTable { monsters: [Monster]; }

// Character\Skill.SData and Monster\NpcSkill.SData. EP8: Skills. The server has no reader of the file (the database).
table Skill {
  id: ushort;
  level: ubyte;
  name: [ubyte];
  description: [ubyte];
  record_level: ubyte;
  icon: ushort;
  animation_selector: ubyte;
  unknown04: ushort;
  unknown06: ubyte;
  unknown07: ushort;
  required_character_level: ushort;
  race_faction_selector: ubyte;
  job_flags: [ubyte];
  required_grow_mode: ubyte;
  learn_cost: ubyte;
  type_show: ubyte;
  type_attack: ubyte;
  type_effect: ubyte;
  type_detail: ushort;
  weapon_eligibility: [ubyte];
  sp_cost: ushort;
  mp_cost: ushort;
  ready_time: ubyte;
  reset_time: ushort;
  attack_range: ubyte;
  status_type: ubyte;
  attribute: ubyte;
  disable_related: ushort;
  previous_skill_id: ushort;
  success_type: ubyte;
  success_value: ubyte;
  target_type: ubyte;
  apply_range: ubyte;
  multi_attack: ubyte;
  keep_time: ushort;
  weapon1: ubyte;
  weapon2: ubyte;
  weapon_value: ubyte;
  bag: ubyte;
  aggro: ushort;
  // Live here, deprecated in the client's table (roadmap #13): the server's numbers, which the legacy file holds.
  damage_type: ubyte;
  damage_hp: ushort;
  damage_sp: ushort;
  damage_mp: ushort;
  time_damage_type: ubyte;
  time_damage_hp: ushort;
  time_damage_sp: ushort;
  time_damage_mp: ushort;
  added_damage_hp: ushort;
  added_damage_sp: ushort;
  added_damage_mp: ushort;
  ability_types: [ubyte];
  ability_values: [ushort];
  heal_hp: ushort;
  heal_sp: ushort;
  heal_mp: ushort;
  periodic_heal_hp: ushort;
  periodic_heal_sp: ushort;
  periodic_heal_mp: ushort;
  defense_type: ubyte;
  defense_value: ubyte;
  limit_hp: ubyte;
  fix_range: ubyte;
  change_type: ushort;
  change_level: ushort;
  // Episode 8 DBSkillData "tacticzonebound" (v68 0x573C02, record +0x98); 0 for a legacy Skill.SData.
  tactic_zone_bound: ubyte;
}
table SkillGroup { id: ushort; levels: [Skill]; }
table SkillTable { skills: [SkillGroup]; npc_skills: [SkillGroup]; }

// NPC\NpcQuest.SData. EP8: NpcQuest (NpcQuestTrans). The server reads the NPCs, their item links and the quests from it.
struct ShopItem { type: ubyte; type_id: ubyte; }
table Gate { map: ushort; x: float; y: float; z: float; label: string; base_cost: uint; }
table Npc {
  key: uint;
  type: ubyte;
  template_id: ushort;
  merchant_subtype: ubyte;
  model: int;
  movement_distance: int;
  movement_timing: int;
  country: int;
  name: string;
  greeting: string;
  shop_items: [ShopItem];
  gates: [Gate];
  start_quests: [ushort];
  end_quests: [ushort];
}
struct QuestItem { type: ubyte; type_id: ubyte; count: ubyte; }
table QuestResult {
  need_mob_id: ushort;
  need_mob_count: ubyte;
  need_item_id: ubyte;
  need_item_count: ubyte;
  need_time: uint;
  need_hg: ushort;
  need_vg: short;
  need_og: ubyte;
  experience: uint;
  gold: uint;
  reward_items: [QuestItem];
  next_quest_id: ushort;
  response: string;
}
table Quest {
  id: ushort;
  name: string;
  description: string;
  minimum_level: ushort;
  maximum_level: ushort;
  faction: ubyte;
  growth: ubyte;
  male_allowed: ubyte;
  female_allowed: ubyte;
  job_allowed: [ubyte];
  hg: ushort;
  vg: short;
  cg: ubyte;
  og: ubyte;
  ig: ubyte;
  previous_quest_id: ushort;
  party_flags: [ubyte];
  minimum_time: uint;
  time: uint;
  start_time: uint;
  keep_time: uint;
  receive_time: uint;
  start_type: ubyte;
  start_npc_type: ubyte;
  start_npc_template_id: ushort;
  start_item_type: ubyte;
  start_item_type_id: ubyte;
  start_items: [QuestItem];
  end_type: ubyte;
  end_npc_type: ubyte;
  end_npc_template_id: ushort;
  required_items: [QuestItem];
  pvp_kills: ubyte;
  required_mob_id1: ushort;
  required_mob_count1: ubyte;
  required_mob_id2: ushort;
  required_mob_count2: ubyte;
  result_type: ubyte;
  result_user_select: ubyte;
  results: [QuestResult];
  npc_texts: [string];
}
table ItemQuestLink { key: ushort; start_quests: [ushort]; end_quests: [ushort]; }
table NpcQuestTable {
  npcs: [Npc];
  item_links: [ItemQuestLink];
  quests: [Quest];
  partial_reason: [ubyte];
}

// Cash.SData. EP8: Cash (DBItemSellData). The server has no reader of the file (the database).
struct CashItem { item_id: uint; count: ubyte; }
table CashProduct {
  name: [ubyte];
  code: [ubyte];
  text90: [ubyte];
  unknown08: uint;
  category: uint;
  icon: uint;
  price: uint;
  items: [CashItem];
}
table CashTable { products: [CashProduct]; }

// Item\SetItem.SData. EP8: SetItems.
table SetBonus { present: bool; text: [ubyte]; }
table SetItem { id: ushort; name: [ubyte]; members: [Pair16]; bonuses: [SetBonus]; }
table SetItemTable { sets: [SetItem]; }

// Character\KillStatus.SData. The server reads it too.
table KillStatusLevel { slot: uint; bless_value: uint; index: uint; bonuses: [uint]; }
table KillStatusCountry { levels: [KillStatusLevel]; }
table KillStatusTable { countries: [KillStatusCountry]; }

// Item\DualLayerClothes.SData. EP8: DualLayerClothes.
table DualLayerClothes { index: ushort; parts: [ushort]; }
table DualLayerClothesTable { records: [DualLayerClothes]; }

// Npc\GuildHouse.SData, which the client reads raw (ps0032 0x57A500): 648 bytes when full, three numbers, 36 service
// levels of 15 bytes and 24 NPC ids. The fields and what they are called are the public Parsec library's
// (github.com/matigramirez/Parsec, src/Parsec/Shaiya/GuildHouse: GuildHouse.cs, GuildHouseNpcInfo.cs,
// GuildHouseNpc.cs); the client's reader was not read for them. `rest`: a full file's bytes after those, or the whole
// of a shorter file, kept as they are.
table GuildHousePrices { unknown: uint; house_price: uint; service_price: uint; }
table GuildHouseService {
  price_rate: ubyte;
  level: ubyte;
  mix_percent: ubyte;
  mix_decrease: ubyte;
  min_rank: ubyte;
  icon: ushort;
  text: ushort;
  upgrade_price: ushort;
  service_price: ushort;
  kind: ubyte;
  group: ubyte;
}
table GuildHouseNpc { npc: uint; }
table GuildHouseTable {
  prices: [GuildHousePrices];
  services: [GuildHouseService];
  npcs: [GuildHouseNpc];
  rest: [ubyte];
}

// The .MLT, .ITM and .ALT lists.
table MappingEntry {
  mesh: int;
  texture: int;
  alpha: uint;
  effect: int;
  has_trail: bool;
  trail_color: uint;
  trail_base: float;
  trail_tip: float;
}
table Name { bytes: [ubyte]; }
// DCHR / MLT_ or ITM_: CharacterMapping from a .MLT (DecodeCharacterMapping) or a .ITM (DecodeCharacterItemMapping).
table Mapping { meshes: [Name]; textures: [Name]; entries: [MappingEntry]; }
// DCHR / ALT_: every entry of a .ALT action table in order, empty ones included (they only hold a name).
table ActionEntry { clip: [ubyte]; end_mode: uint; next: uint; trail_start: float; trail_end: float; }
table ActionTable { actions: [ActionEntry]; }

// The .MON lists.
table ModelPart { mesh: [ubyte]; texture: [ubyte]; }
struct ModelEvent { bone: uint; effect: uint; }
table ModelRecord {
  raw_render_byte: ubyte;
  animations: [Name];
  sounds: [Name];
  has_extended_reference: bool;
  extended_reference: [ubyte];
  parts: [ModelPart];
  raw_parameter: uint;
  events: [ModelEvent];
}
table ModelCatalog { records: [ModelRecord]; }

// A cloak\Character profile (.pc) and a cloak\ClothTexture list (.CTL).
table ClothMeshRef { identifier: uint; asset_name: [ubyte]; }
table ClothProfile {
  base_meshes: [ClothMeshRef];
  controls: [ubyte];
  cloth_meshes: [ClothMeshRef];
  // Not the client's: the control records the client keeps as bytes, one row each. A .pc read here
  // holds them there and none in controls.
  capes: [ClothCape];
}
// Not the client's: one 0x20C-byte control record, its numbers by their place (+0x00 mesh, +0x04
// texture, +0x0C static mesh), then its other bytes.
table ClothCape {
  mesh: int;
  texture: int;
  mass_mode: int;
  static_mesh: int;
  columns: int;
  rows: int;
  attach_column: int;
  attach_row: int;
  attach_column_span: int;
  attach_row_span: int;
  rest: [ubyte];
}
table ClothTextureList { names: [Name]; }

// A cloak\Emblem list (.dat).
table EmblemList { count: int; names: [Name]; }

// Episode 8's DBTransformModelData and DBTransformWeaponModelData (no legacy file).
table TransformModel { id: uint; parts: [ushort]; }
table TransformModelTable { records: [TransformModel]; }
table TransformWeaponModel { type: uint; weapon: ushort; weapon1: ushort; }
table TransformWeaponModelTable { records: [TransformWeaponModel]; }

// Episode 8's DBSigilData, DBSigilEffectData and DBWeaponSkinData (no legacy file): each cell a whole 8-byte number.
table Sigil { sigil: long; family: long; familyname: long; unique: long; host: long; }
table SigilTable { records: [Sigil]; }
table SigilEffect { id: long; owner: long; ownerid: long; count: long; cond: long; condvalue: long; condvalue2: long;
  kind: long; p1: long; p2: long; p3: long; p4: long; p5: long; }
table SigilEffectTable { records: [SigilEffect]; }
table WeaponSkin { skin: long; type: long; weapon: long; weapon1: long; }
table WeaponSkinTable { records: [WeaponSkin]; }

// Not a table of its own: an Episode 8 table the studio has no form for, by the columns its file names
// (`sdata/ep8_own.rs`). A row's fields are the file's columns, each a whole 8-byte number, given when it is opened.
table Columns { }
table ColumnsTable { records: [Columns]; }

// Not the client's: Npc\PriestTalk.SData, which no client reads (`sdata/priest_talk.rs`). One row per
// entry; `section` numbers its section from 1.
table PriestTalk { section: uint; value: ubyte; light_text: string; fury_text: string; }
table PriestTalkTable { entries: [PriestTalk]; }

// Not the client's: the old server's monsterEx.SData, which no client reads (`sdata/monster_ex.rs`). The server's
// `Mobs` columns in their order, the model and a leftover word before them, its `MobItems` as nine places, and Episode 8's
// colour as `Monster` has it.
table MonsterEx {
  mobid: uint;
  mobname: string;
  image: ushort;
  unused: ushort;
  level: ushort;
  exp: ushort;
  ai: ubyte;
  money1: ushort;
  money2: ushort;
  questitemid: ushort;
  hp: int;
  sp: ushort;
  mp: ushort;
  dex: ushort;
  wis: ushort;
  luc: ushort;
  day: ubyte;
  size: ubyte;
  attrib: ubyte;
  defense: ushort;
  magic: ushort;
  resiststate1: ubyte;
  resiststate2: ubyte;
  resiststate3: ubyte;
  resiststate4: ubyte;
  resiststate5: ubyte;
  resiststate6: ubyte;
  resiststate7: ubyte;
  resiststate8: ubyte;
  resiststate9: ubyte;
  resiststate10: ubyte;
  resiststate11: ubyte;
  resiststate12: ubyte;
  resiststate13: ubyte;
  resiststate14: ubyte;
  resiststate15: ubyte;
  resistskill1: ubyte;
  resistskill2: ubyte;
  resistskill3: ubyte;
  resistskill4: ubyte;
  resistskill5: ubyte;
  resistskill6: ubyte;
  normaltime: int;
  normalstep: ubyte;
  chasetime: int;
  chasestep: ubyte;
  chaserange: ubyte;
  attacktype1: ushort;
  attacktime1: int;
  attackrange1: ubyte;
  attack1: ushort;
  attackplus1: ushort;
  attackattrib1: ubyte;
  attackspecial1: ubyte;
  attackok1: ubyte;
  attacktype2: ushort;
  attacktime2: int;
  attackrange2: ubyte;
  attack2: ushort;
  attackplus2: ushort;
  attackattrib2: ubyte;
  attackspecial2: ubyte;
  attackok2: ubyte;
  attacktype3: ushort;
  attacktime3: int;
  attackrange3: ubyte;
  attack3: ushort;
  attackplus3: ushort;
  attackattrib3: ubyte;
  attackspecial3: ubyte;
  attackok3: ubyte;
  grade1: ushort;
  rate1: uint;
  grade2: ushort;
  rate2: uint;
  grade3: ushort;
  rate3: uint;
  grade4: ushort;
  rate4: uint;
  grade5: ushort;
  rate5: uint;
  grade6: ushort;
  rate6: uint;
  grade7: ushort;
  rate7: uint;
  grade8: ushort;
  rate8: uint;
  grade9: ushort;
  rate9: uint;
  colortype: ubyte = 1;
  colorhue: ushort;
  colorsaturation: ubyte = 50;
  colorlight: ubyte;
}
table MonsterExTable { monsters: [MonsterEx]; }
"#;

/// A table or struct as the schema text declares it: its name, whether it is a struct, and its fields in order (name,
/// type as written, deprecated).
type Declared = (String, bool, Vec<(String, String, bool)>);

/// The built-in layout's schema: one object per table and struct of [`FBS`], fields sorted by name as a `.bfbs` holds
/// them, ids in declaration order.
pub fn schema() -> Result<Schema> {
    build(&declarations(FBS)?)
}

/// The layout as the original files declare it, for tests: no field of the studio's own in `Monster`, and the
/// skills' server numbers deprecated, as the client declares them.
#[cfg(test)]
pub(crate) fn game_schema() -> Result<Schema> {
    use crate::sdata::{monster, skill};
    let mut declared = declarations(FBS)?;
    for (name, _, fields) in &mut declared {
        match name.as_str() {
            "Monster" => fields.retain(|f| {
                let own = monster::COLOUR_SLOTS.iter().chain(monster::SERVER_SLOTS);
                own.clone().all(|s| s.0 != f.0)
            }),
            "Skill" => fields.iter_mut().for_each(|f| {
                f.2 = skill::SERVER_SLOTS.iter().any(|s| s.0 == f.0);
            }),
            _ => {}
        }
    }
    Ok(Schema {
        old_client: false,
        ..build(&declared)?
    })
}

/// The schema of the layout text `text`, for tests of a table kept another way than the built-in layout keeps it.
#[cfg(test)]
pub(crate) fn schema_of(text: &str) -> Result<Schema> {
    build(&declarations(text)?)
}

/// A store that holds the built-in layout alone, under [`LAYOUT`], and has no folder: no other layout is read from
/// anywhere.
pub fn store() -> Result<LayoutStore> {
    let store = LayoutStore::default();
    store.insert(LAYOUT, schema()?);
    Ok(store)
}

/// The tables and structs of `text`, a FlatBuffers schema text as the client writes it: `//` comments, a `namespace`
/// line, `table` and `struct` blocks, the `(deprecated)` attribute.
fn declarations(text: &str) -> Result<Vec<Declared>> {
    let text: Vec<&str> = text
        .lines()
        .map(|line| line.split("//").next().unwrap_or_default())
        .collect();
    let mut out = Vec::new();
    for block in text.join("\n").split_terminator('}') {
        if block.trim().is_empty() {
            continue;
        }
        let bad = || {
            FormatError::invalid(format!(
                "the built-in layout: cannot read {:?}",
                block.trim()
            ))
        };
        let (head, body) = block.split_once('{').ok_or_else(bad)?;
        // A statement before the block ends with `;`.
        let head = head.rsplit(';').next().unwrap_or_default().trim();
        let (keyword, name) = head.split_once(char::is_whitespace).ok_or_else(bad)?;
        if !matches!(keyword, "table" | "struct") {
            return Err(bad());
        }
        let fields = body
            .split(';')
            .filter(|f| !f.trim().is_empty())
            .map(|f| {
                let (name, ty) = f.split_once(':').ok_or_else(bad)?;
                let deprecated = ty.contains("(deprecated)");
                let ty = ty.replace("(deprecated)", "").trim().to_owned();
                Ok((name.trim().to_owned(), ty, deprecated))
            })
            .collect::<Result<_>>()?;
        out.push((name.trim().to_owned(), keyword == "struct", fields));
    }
    Ok(out)
}

/// The scalar type `name` stands for in the schema text.
fn scalar(name: &str) -> Option<BaseType> {
    Some(match name {
        "bool" => BaseType::Bool,
        "ubyte" => BaseType::UByte,
        "ushort" => BaseType::UShort,
        "short" => BaseType::Short,
        "int" => BaseType::Int,
        "uint" => BaseType::UInt,
        "long" => BaseType::Long,
        "float" => BaseType::Float,
        "string" => BaseType::String,
        _ => return None,
    })
}

/// The schema of `declared`, as flatc lays it out: a table's field `id` in the vtable slot `4 + 2 * id`, a struct's fields
/// each at the next offset aligned to its size and the struct padded to its widest field.
fn build(declared: &[Declared]) -> Result<Schema> {
    let index_of = |text: &str| -> Result<i32> {
        declared
            .iter()
            .position(|d| d.0 == text)
            .and_then(|i| i32::try_from(i).ok())
            .ok_or_else(|| FormatError::invalid(format!("the built-in layout: no type {text}")))
    };
    let ty = |text: &str| -> Result<Type> {
        let (base, element, index) = match text.strip_prefix('[').and_then(|t| t.strip_suffix(']'))
        {
            Some(inner) => match scalar(inner) {
                Some(element) => (BaseType::Vector, element, -1),
                None => (BaseType::Vector, BaseType::Obj, index_of(inner)?),
            },
            None => match scalar(text) {
                Some(base) => (base, BaseType::None, -1),
                None => (BaseType::Obj, BaseType::None, index_of(text)?),
            },
        };
        Ok(Type {
            base,
            element,
            index,
            fixed_length: 0,
        })
    };
    let mut objects = Vec::with_capacity(declared.len());
    for (name, is_struct, declared_fields) in declared {
        let mut fields = Vec::with_capacity(declared_fields.len());
        for ((field, text, deprecated), id) in declared_fields.iter().zip(0u16..) {
            let (text, default) = match text.split_once('=') {
                Some((text, default)) => (
                    text.trim(),
                    default.trim().parse().map_err(|_| {
                        FormatError::invalid(format!("the built-in layout: {field} = {default}"))
                    })?,
                ),
                None => (text.as_str(), 0),
            };
            fields.push(Field {
                name: field.clone(),
                ty: ty(text)?,
                id,
                offset: 4 + 2 * id,
                default_integer: default,
                default_real: 0.0,
                deprecated: *deprecated,
                required: false,
                optional: false,
                padding: 0,
                order: None,
            });
        }
        let (mut bytesize, mut minalign) = (0usize, 1);
        for field in fields.iter_mut().filter(|_| *is_struct) {
            if !field.ty.base.is_scalar() {
                return Err(FormatError::invalid(format!(
                    "the built-in layout: struct {name} holds {}, which is no scalar",
                    field.name
                )));
            }
            let size = field.ty.base.size();
            minalign = minalign.max(size);
            let at = bytesize.next_multiple_of(size);
            field.offset = u16::try_from(at).map_err(|_| {
                FormatError::invalid(format!("the built-in layout: struct {name} is too large"))
            })?;
            bytesize = at + size;
        }
        fields.sort_by(|a, b| a.name.cmp(&b.name));
        let mut order: Vec<usize> = (0..fields.len()).collect();
        order.sort_by_key(|&i| fields[i].id);
        objects.push(Object {
            name: name.to_owned(),
            fields,
            is_struct: *is_struct,
            minalign,
            bytesize: bytesize.next_multiple_of(minalign),
            declared: order,
        });
    }
    Ok(Schema {
        objects,
        root_table: None,
        old_client: true,
        columns: Vec::new(),
    })
}
