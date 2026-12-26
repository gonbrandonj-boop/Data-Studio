//! Each table document as its Episode 8 files. The files the table was from are read as the legacy table they stand
//! for, the table document is written onto that, and what differs goes back into the files.

use std::collections::HashMap;

use super::cash::{self, CashFile, CashRecord, HEAD, ITEMS};
use super::ep8::{Db, Held, Record, Spec, with_nul, without_nul};
use super::fields::{
    Slot, bytes_of, cut, int, int_of, is_set, list, live_slots, object_of, store, tables_of,
};
use super::file::OLD_PRICE;
use super::item::{self, EP64_RECORD, ItemFile, ItemRecord, NO_PLACE, only_in_table, sample};
use super::kill_status::{self, KillStatusFile};
use super::monster::{self, MonsterFile, MonsterRecord};
use super::npc_quest::{self, NpcQuestFile};
use super::set_item::{self, PARTS, SetItemFile, SetRecord};
use super::skill::{self, LEVELS, MAX_SKILLS, SkillFile, SkillRecord};
use super::{
    CASH, DLCL, GILD, ITEM, KILL, MONS, NPCQ, Output, SETI, SIGE, SIGL, SKIL, TRMD, TRWP, WSKN,
};
use super::{ep8_columns, plain_tables};
use crate::error::{FormatError, Result};
use crate::fb::{Schema, Table};
use crate::tables::TableDocument;
use crate::tables::text::CodePage;

/// `ItemFields`, and the cast time after the record.
const ITEM_FIELDS: &str = "itemtype:1 itemtypeid:1 image:1 icon:1 level:2 country:1 attackfighter:1 defensefighter:1 \
    patrolrogue:1 shootrogue:1 attackmage:1 defensemage:1 grow:1 itemtype:1 itemtype:1 str:2 dex:2 rec:2 int:2 wis:2 \
    luc:4 vg:2 og:1 ig:1 range:2 attacktime:1 attrib:1 special:1 slot:1 quality:2 effect1:2 effect2:2 effect3:2 \
    effect4:2 consthp:2 constsp:2 constmp:2 conststr:2 constdex:2 constrec:2 constint:2 constwis:2 constluc:2 speed:1 \
    exp:1 buy:4 sell:4 grade:2 drop:2 server:1 count:1 duration:4 extduration:1 secoption:1 optionrate:1 buymethod:1 \
    maxlevel:1 weaponpart:1 dyeingtype:1 arg3:1 arg4:1 usecontype:1 useconvar:4 moneytype:4 itemskill:4 itemupgrade:4 \
    arg10:4 genecount:4 arg12:4 spellbookexp:4 spellbookdurability:4 casttime:4";

const MONSTER_FIELDS: &str = "image:2 level:2 ai:1 hp:4 day:1 size:1 attrib:1 normaltime:4 normalstep:1 chasetime:4 \
    chasestep:1 attacktype1:1 attackani1:1 attacktype2:1 attackani2:1 attacktype3:1 attackani3:1 attackplus3:1 \
    questitem:2";

/// `SkillFields`, and the tactic zone bound after the record.
const SKILL_FIELDS: &str = "skilllevel:1 image:2 ani:1 effect:2 toggletype:1 sound:2 level:2 country:1 attackfighter:1 \
    defensefighter:1 patrolrogue:1 shootrogue:1 attackmage:1 defensemage:1 grow:1 point:1 typeshow:1 typeattack:1 \
    typeeffect:1 type:2 needweapon1:1 needweapon2:1 needweapon3:1 needweapon4:1 needweapon5:1 needweapon6:1 \
    needweapon7:1 needweapon8:1 needweapon9:1 needweapon10:1 needweapon11:1 needweapon12:1 needweapon13:1 \
    needweapon14:1 needweapon15:1 shield:1 sp:2 mp:2 readytime:1 resettime:2 attackrange:1 statetype:1 attribtype:1 \
    disable:2 prevskill:2 successtype:1 successvalue:1 targettype:1 applyrange:1 multiattack:1 keeptime:2 weapon1:1 \
    weapon2:1 weaponvalue:1 bag:1 arrow:2 damagetype:1 damage1:2 damage2:2 damage3:2 timedamagetype:1 timedamage1:2 \
    timedamage2:2 timedamage3:2 adddamage1:2 adddamage2:2 adddamage3:2 abilitytype1:1 abilityvalue1:2 abilitytype2:1 \
    abilityvalue2:2 abilitytype3:1 abilityvalue3:2 abilitytype4:1 abilityvalue4:2 abilitytype5:1 abilityvalue5:2 \
    abilitytype6:1 abilityvalue6:2 abilitytype7:1 abilityvalue7:2 abilitytype8:1 abilityvalue8:2 abilitytype9:1 \
    abilityvalue9:2 abilitytype10:1 abilityvalue10:2 heal1:2 heal2:2 heal3:2 timeheal1:2 timeheal2:2 timeheal3:2 \
    defencetype:1 defencevalue:1 limithp:1 fixrange:1 changetype:2 changelevel:2 tacticzonebound:1";

/// Those of them whose cells hold more than their byte of the record: a list of the file itself has them whole
/// (`ep8_columns.rs`).
pub(crate) const MONSTER_WIDE: &[&str] = &[
    "ai",
    "attacktype1",
    "attacktype2",
    "attacktype3",
    "attackplus3",
];

/// The monsters' and skills' columns the table document does not keep: the record's fields at the places of
/// `monster::SERVER_SLOTS` and `skill::SERVER_SLOTS`, in the record's order (`server_numbers.rs` holds the two
/// together). The game loads them; whether it uses them is not known.
pub(crate) const MONSTER_UNKEPT: &[&str] = &[
    "ai",
    "hp",
    "attacktype1",
    "attacktype2",
    "attacktype3",
    "attackplus3",
    "questitem",
];
pub(crate) const SKILL_UNKEPT: &[&str] = &[
    "damagetype",
    "damage1",
    "damage2",
    "damage3",
    "timedamagetype",
    "timedamage1",
    "timedamage2",
    "timedamage3",
    "adddamage1",
    "adddamage2",
    "adddamage3",
    "heal1",
    "heal2",
    "heal3",
    "timeheal1",
    "timeheal2",
    "timeheal3",
    "defencetype",
    "defencevalue",
    "limithp",
];

const PARTS_FIELDS: &str = "top:2 hand:2 bottom:2 shoe:2 empty:2 helmet:2";

/// `column:width` fields one after the other.
fn fields(list: &str) -> Vec<(String, usize, usize)> {
    let mut at = 0;
    list.split_whitespace()
        .filter_map(|field| {
            let (name, width) = field.split_once(':')?;
            let width = width.parse().ok()?;
            at += width;
            Some((name.to_owned(), at - width, width))
        })
        .collect()
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|&n| n.to_owned()).collect()
}

/// Every value of an item's 134-byte record, and the cast time: (column, offset, width).
pub(crate) fn item_fields() -> Vec<(String, usize, usize)> {
    fields(ITEM_FIELDS)
}

/// Every value of a monster's 31-byte record and of a skill level's 138-byte one, as [`item_fields`].
pub(crate) fn monster_fields() -> Vec<(String, usize, usize)> {
    fields(MONSTER_FIELDS)
}

pub(crate) fn skill_fields() -> Vec<(String, usize, usize)> {
    fields(SKILL_FIELDS)
}

pub(super) fn items() -> Spec {
    Spec {
        data: "DBItemData",
        text: "DBItemText",
        keys: &["itemtype", "itemtypeid"],
        fields: fields(ITEM_FIELDS),
        unkept: &[],
        texts: names(&["itemname", "text"]),
        keyed: Some(|key| key.iter().all(|k| (1..=255).contains(k))),
    }
}

pub(super) fn monsters() -> Spec {
    Spec {
        data: "DBMonsterData",
        text: "DBMonsterText",
        keys: &["id"],
        fields: fields(MONSTER_FIELDS),
        unkept: MONSTER_UNKEPT,
        texts: names(&["name"]),
        // Monster.SData counts its records in 16 bits.
        keyed: Some(|key| (0..0xFFFF).contains(&key[0])),
    }
}

pub(super) fn skills(npc: bool) -> Spec {
    let (data, text) = if npc {
        ("DBNpcSkillData", "DBNpcSkillText")
    } else {
        ("DBSkillData", "DBSkillText")
    };
    Spec {
        data,
        text,
        keys: &["id", "skilllevel"],
        fields: fields(SKILL_FIELDS),
        unkept: SKILL_UNKEPT,
        texts: names(&["name", "text"]),
        keyed: Some(|key| {
            (1..=i64::from(MAX_SKILLS)).contains(&key[0]) && (1..=LEVELS as i64).contains(&key[1])
        }),
    }
}

pub(super) fn sets() -> Spec {
    let members: Vec<String> = (1..=PARTS)
        .map(|k| format!("category{k}:2 number{k}:2"))
        .collect();
    Spec {
        data: "DBSetItemData",
        text: "DBSetItemText",
        keys: &["id"],
        fields: fields(&format!("id:2 {}", members.join(" "))),
        unkept: &[],
        texts: std::iter::once("name".to_owned())
            .chain((1..=PARTS).map(|k| format!("seteff{k}")))
            .collect(),
        keyed: None,
    }
}

pub(super) fn products() -> Spec {
    let items: Vec<String> = (1..=ITEMS)
        .map(|k| format!("ItemID{k}:4 ItemCount{k}:1"))
        .collect();
    Spec {
        data: "DBItemSellData",
        text: "DBItemSellText",
        keys: &["goods_id"],
        fields: fields(&format!(
            "goods_id:4 type:4 icon:4 Multi_BuyCost1:4 {}",
            items.join(" ")
        )),
        unkept: &[],
        texts: names(&["ProductName", "ProductCode", "text"]),
        keyed: None,
    }
}

/// A table of numbers found by `key`, its first column.
fn plain(data: &'static str, key: &'static [&'static str], list: &str) -> Spec {
    Spec {
        data,
        text: "",
        keys: key,
        fields: fields(list),
        unkept: &[],
        texts: Vec::new(),
        keyed: None,
    }
}

pub(super) fn clothes() -> Spec {
    let list = format!("id:2 {PARTS_FIELDS}");
    plain("DBDualLayerClothesData", &["id"], &list)
}

/// The fields of a table of numbers only Episode 8 has.
type Numbers = (Spec, &'static [(&'static str, Slot)], [u8; 4], &'static str);

/// Each column a whole 8-byte cell, in order: the fields of the record and where they are.
macro_rules! cells {
    ($($name:literal),*) => {{
        const NAMES: &[&str] = &[$($name),*];
        const SLOTS: &[(&str, Slot)] = &{
            let mut slots = [("", int(0, 8)); NAMES.len()];
            let mut i = 0;
            while i < NAMES.len() {
                slots[i] = (NAMES[i], int(i * 8, 8));
                i += 1;
            }
            slots
        };
        SLOTS
    }};
}

/// The tables of numbers only Episode 8 has, by data file: the spec, the record's fields, its table kind and the record's
/// name in the layout.
pub(super) fn numbers_table(data: &str) -> Option<Numbers> {
    const MODELS: &[(&str, Slot)] = &[("id", int(0, 4)), ("parts", list(4, 2, 6, 2))];
    const WEAPONS: &[(&str, Slot)] = &[
        ("type", int(0, 4)),
        ("weapon", int(4, 2)),
        ("weapon1", int(6, 2)),
    ];
    // Rows are matched by their first column, as the transform tables' are.
    let whole = |data: &'static str,
                 key: &'static [&'static str],
                 slots: &'static [(&'static str, Slot)]| {
        let list: Vec<String> = slots.iter().map(|(n, _)| format!("{n}:8")).collect();
        plain(data, key, &list.join(" "))
    };
    Some(match data {
        "DBTransformModelData" => (
            plain(data_of(data)?, &["id"], &format!("id:4 {PARTS_FIELDS}")),
            MODELS,
            TRMD,
            "TransformModel",
        ),
        "DBTransformWeaponModelData" => (
            plain(data_of(data)?, &["type"], "type:4 weapon:2 weapon1:2"),
            WEAPONS,
            TRWP,
            "TransformWeaponModel",
        ),
        "DBSigilData" => {
            let slots = cells!("sigil", "family", "familyname", "unique", "host");
            (
                whole("DBSigilData", &["sigil"], slots),
                slots,
                SIGL,
                "Sigil",
            )
        }
        "DBSigilEffectData" => {
            let slots = cells!(
                "id",
                "owner",
                "ownerid",
                "count",
                "cond",
                "condvalue",
                "condvalue2",
                "kind",
                "p1",
                "p2",
                "p3",
                "p4",
                "p5"
            );
            (
                whole("DBSigilEffectData", &["id"], slots),
                slots,
                SIGE,
                "SigilEffect",
            )
        }
        "DBWeaponSkinData" => {
            let slots = cells!("skin", "type", "weapon", "weapon1");
            (
                whole("DBWeaponSkinData", &["skin"], slots),
                slots,
                WSKN,
                "WeaponSkin",
            )
        }
        _ => return None,
    })
}

/// `data` as the static name its spec keeps.
fn data_of(data: &str) -> Option<&'static str> {
    ["DBTransformModelData", "DBTransformWeaponModelData"]
        .into_iter()
        .find(|d| *d == data)
}

fn array<const N: usize>(fixed: &[u8]) -> Result<[u8; N]> {
    fixed
        .get(..N)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| FormatError::invalid("a record is too short"))
}

/// Monster.SData as the Episode 8 files give it; an id they lack is an empty record.
pub(super) fn monster_file(records: &[Record]) -> Result<MonsterFile> {
    let mut monsters = Vec::new();
    for r in records {
        let id = r.key[0] as usize;
        if monsters.len() <= id {
            monsters.resize_with(id + 1, || MonsterRecord {
                name: Vec::new(),
                tail: [0; monster::TAIL],
            });
        }
        monsters[id] = MonsterRecord {
            name: with_nul(&r.texts[0]),
            tail: array(&r.fixed)?,
        };
    }
    Ok(MonsterFile {
        monsters,
        colours: Vec::new(),
    })
}

/// Skill.SData or NpcSkill.SData; a level the files lack is an empty record.
pub(super) fn skill_file(records: &[Record]) -> Result<SkillFile> {
    let empty = SkillRecord {
        name: Vec::new(),
        description: Vec::new(),
        tail: [0; skill::TAIL],
    };
    let mut skills = Vec::new();
    for r in records {
        let (id, level) = (r.key[0] as usize, r.key[1] as usize);
        if skills.len() < id {
            skills.resize(id, vec![empty.clone(); LEVELS]);
        }
        skills[id - 1][level - 1] = SkillRecord {
            name: with_nul(&r.texts[0]),
            description: with_nul(&r.texts[1]),
            tail: array(&r.fixed)?,
        };
    }
    Ok(SkillFile { skills })
}

/// item.SData; a place the files lack is an empty record.
pub(super) fn item_file(records: &[Record]) -> ItemFile {
    let mut groups: Vec<Vec<ItemRecord>> = Vec::new();
    for r in records {
        let (group, id) = (r.key[0] as usize, r.key[1] as usize);
        if groups.len() < group {
            groups.resize_with(group, Vec::new);
        }
        let group = &mut groups[group - 1];
        if group.len() < id {
            // A slot no item is in: each text its NUL alone, as the clients' files have an empty text.
            group.resize_with(id, || ItemRecord {
                texts: [vec![0], vec![0]],
                fixed: vec![0; EP64_RECORD],
            });
        }
        group[id - 1] = ItemRecord {
            texts: [with_nul(&r.texts[0]), with_nul(&r.texts[1])],
            fixed: r.fixed[..EP64_RECORD].to_vec(),
        };
    }
    ItemFile {
        record: EP64_RECORD,
        groups,
    }
}

pub(super) fn set_file(records: &[Record]) -> SetItemFile {
    let word = |r: &Record, at: usize| u16::from_le_bytes([r.fixed[at], r.fixed[at + 1]]);
    let sets = records.iter().map(|r| SetRecord {
        id: word(r, 0),
        name: with_nul(&r.texts[0]),
        members: core::array::from_fn(|k| [word(r, 2 + 4 * k), word(r, 4 + 4 * k)]),
        bonuses: core::array::from_fn(|k| with_nul(&r.texts[1 + k])),
    });
    SetItemFile {
        sets: sets.collect(),
    }
}

pub(super) fn cash_file(records: &[Record]) -> Result<CashFile> {
    let product = |r: &Record| {
        Ok(CashRecord {
            head: array::<HEAD>(&r.fixed)?,
            texts: core::array::from_fn(|t| with_nul(&r.texts[t])),
        })
    };
    Ok(CashFile {
        products: records.iter().map(product).collect::<Result<_>>()?,
    })
}

/// A number field, 0 when the layout lacks it.
fn extra(schema: &Schema, row: &Table, name: &str) -> Result<u64> {
    if is_set(schema, row, name)? {
        int_of(schema, row, name)
    } else {
        Ok(0)
    }
}

/// `spec` of rows saved from a table in `schema`: nothing is unkept when its rows of `object` hold the server's numbers.
fn kept_by(schema: &Schema, object: &str, mut spec: Spec) -> Result<Spec> {
    let object = object_of(schema, object)?;
    let servers = [monster::SERVER_SLOTS, skill::SERVER_SLOTS].concat();
    if !live_slots(schema, object, &servers)?.is_empty() {
        spec.unkept = &[];
    }
    Ok(spec)
}

/// Moves `from` to `to` but for what has a column in Episode 8.
fn keep_notes(from: Vec<String>, to: &mut Vec<String>) {
    to.extend(from.into_iter().filter(|n| !n.contains(NO_PLACE)));
}

/// The Episode 8 files of the table document `doc`, made from `files`, the ones it was from. A file whose values the
/// table still has comes back byte for byte.
pub(super) fn from_doc(
    doc: &TableDocument,
    files: &[Held],
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Vec<Output>> {
    let (schema, root) = (&*doc.schema, &doc.root);
    let one = |name: &str| {
        files
            .iter()
            .find(|f| f.name() == name)
            .ok_or_else(|| FormatError::invalid(format!("its source has no {name}")))
    };
    match doc.schema_id {
        ITEM => item_tables(schema, root, files, page, notes),
        MONS => {
            let mut db = Db::open(kept_by(schema, "Monster", monsters())?, files)?;
            db.more = ep8_columns::values(doc, db.data())?;
            let base = monster_file(&db.held()?)?;
            let made = monster::from_doc(schema, root, Some(&base), page, notes)?;
            let record = |(id, m): (usize, &MonsterRecord)| Record {
                key: vec![id as i64],
                fixed: m.tail.to_vec(),
                texts: vec![without_nul(&m.name)],
            };
            let new: Vec<Record> = made.monsters.iter().enumerate().map(record).collect();
            db.write(&new, notes)
        }
        SKIL => {
            let mut out = skill_tables(schema, root, false, files, notes)?;
            out.extend(skill_tables(schema, root, true, files, notes)?);
            Ok(out)
        }
        SETI => {
            let db = Db::open(sets(), files)?;
            let id = |row| Ok(vec![i64::from(int_of(schema, row, "id")? as u16)]);
            let ids = tables_of(schema, root, "sets")?.iter().map(id);
            let base = set_file(&db.lined_up(&ids.collect::<Result<Vec<_>>>()?, &[])?);
            let made = set_item::from_doc(schema, root, Some(&base))?;
            let new: Vec<Record> = made.sets.iter().map(set_record).collect();
            db.write(&new, notes)
        }
        CASH => {
            let db = Db::open(products(), files)?;
            let id = |row| Ok(vec![i64::from(int_of(schema, row, "unknown08")? as u32)]);
            let rows = tables_of(schema, root, "products")?;
            let ids = rows.iter().map(id).collect::<Result<Vec<_>>>()?;
            let codes = rows.iter().map(|row| bytes_of(schema, row, "code"));
            let codes = codes.collect::<Result<Vec<_>>>()?;
            let was = db.lined_up(&ids, &codes)?;
            let made = cash::from_doc(schema, root, Some(&cash_file(&was)?), notes)?;
            // An edited code, or a new product at a removed one's goods id: nothing in the files tells which.
            let other = |i: &usize| was[*i].key == ids[*i] && cut(&was[*i].texts[1]) != codes[*i];
            let other = (0..ids.len()).filter(other);
            let other: Vec<String> = other.map(|i| ids[i][0].to_string()).collect();
            if !other.is_empty() {
                notes.push(format!(
                    "products {}: the goods id had another code before. Each {OLD_PRICE} and the old \
                     texts in the other languages. If it is a new product: delete the old one, save, then add the \
                     new one",
                    sample(&other)
                ));
            }
            let record = |p: &CashRecord| Record {
                key: vec![i64::from(u32::from_le_bytes([
                    p.head[0], p.head[1], p.head[2], p.head[3],
                ]))],
                fixed: p.head.to_vec(),
                texts: p.texts.iter().map(|t| without_nul(t)).collect(),
            };
            let new: Vec<Record> = made.products.iter().map(record).collect();
            db.write(&new, notes)
        }
        DLCL => {
            let body = plain_tables::clothes_from_doc(schema, root)?;
            let rows = body[4..].as_chunks::<14>().0;
            let new: Vec<Record> = rows.iter().map(|r| numbers(r, 2)).collect();
            Db::open(clothes(), files)?.write(&new, notes)
        }
        TRMD | TRWP | SIGL | SIGE | WSKN => {
            let data = match doc.schema_id {
                TRMD => "DBTransformModelData",
                TRWP => "DBTransformWeaponModelData",
                SIGL => "DBSigilData",
                SIGE => "DBSigilEffectData",
                _ => "DBWeaponSkinData",
            };
            let (spec, slots, _, _) =
                numbers_table(data).ok_or_else(|| FormatError::invalid("no table of numbers"))?;
            let width = slots.first().map_or(4, |(_, slot)| match slot {
                Slot::Int { width, .. } => *width,
                Slot::List { width, .. } => *width,
            });
            let record = |row: &Table| {
                let mut raw = vec![0; spec.size()];
                store(schema, row, &mut raw, slots)?;
                Ok(numbers(&raw, width))
            };
            let rows = tables_of(schema, root, "records")?.iter();
            let new: Vec<Record> = rows.map(record).collect::<Result<_>>()?;
            Db::open(spec, files)?.write(&new, notes)
        }
        KILL => {
            let file = one("KillStatus.SData")?;
            let body = file.legacy();
            let base = KillStatusFile::parse(body)?;
            let made = kill_status::from_doc(schema, root, Some(&base), notes)?;
            // What follows the last record stays.
            let rest = body.get(base.write().len()..).unwrap_or_default();
            Ok(vec![file.with_legacy(&[&made.write(), rest].concat())?])
        }
        GILD => {
            let bytes = plain_tables::guild_from_doc(schema, root)?;
            Ok(vec![one("GuildHouse.SData")?.with_legacy(&bytes)?])
        }
        NPCQ => {
            let file = one("NpcQuest.SData")?;
            let texts = files
                .iter()
                .find(|f| f.name().starts_with("NpcQuestTrans"))
                .ok_or_else(|| FormatError::invalid("its source has no NpcQuestTrans"))?;
            let (base, rest) = NpcQuestFile::parse_ep8(file.legacy(), &texts.body)?;
            let made = npc_quest::from_doc(schema, root, Some(&base), page, notes)?;
            npc_quest::room(&made, &base)?;
            let (body, mut strings) = made.write_ep8();
            strings.extend_from_slice(rest);
            if NpcQuestFile::parse_ep8(&body, &strings)?.0.write_ep8() != made.write_ep8() {
                return Err(FormatError::invalid(
                    "the quests do not read back as written",
                ));
            }
            Ok(vec![file.with_legacy(&body)?, texts.with_legacy(&strings)?])
        }
        _ => Err(FormatError::Unsupported(
            "no Episode 8 file holds this table".to_owned(),
        )),
    }
}

/// A record of numbers alone, its key the first `width` bytes.
fn numbers(raw: &[u8], width: usize) -> Record {
    Record {
        key: vec![super::fields::read_int(raw, 0, width) as i64],
        fixed: raw.to_vec(),
        texts: Vec::new(),
    }
}

pub(super) fn set_record(s: &SetRecord) -> Record {
    let words = std::iter::once(s.id).chain(s.members.iter().flatten().copied());
    // An absent bonus is "0", as the live file has it: an empty text reads as a bonus.
    let bonus = |b: &Vec<u8>| {
        if b.is_empty() {
            b"0".to_vec()
        } else {
            without_nul(b)
        }
    };
    Record {
        key: vec![i64::from(s.id)],
        fixed: words.flat_map(u16::to_le_bytes).collect(),
        texts: std::iter::once(without_nul(&s.name))
            .chain(s.bonuses.iter().map(bonus))
            .collect(),
    }
}

fn item_tables(
    schema: &Schema,
    root: &Table,
    files: &[Held],
    page: CodePage,
    notes: &mut Vec<String>,
) -> Result<Vec<Output>> {
    let db = Db::open(items(), files)?;
    let base = item_file(&db.held()?);
    let mut own = Vec::new();
    let made = item::from_doc(schema, root, Some(&base), page, &mut own)?;
    keep_notes(own, notes);
    let rows = tables_of(schema, root, "items")?;
    only_in_table(notes, schema, "items", &["record_a8"], rows)?;
    let mut cast_times = HashMap::new();
    for row in rows {
        cast_times.insert(
            int_of(schema, row, "key")?,
            extra(schema, row, "cast_time")? as u32,
        );
    }
    let mut copies = Vec::new();
    let record = |(key, item): (u16, &ItemRecord)| {
        let [id, group] = key.to_le_bytes();
        let mut fixed = item.fixed.clone();
        // The key says which item it is; the record only repeats it, so a copied item's old type and id do not count.
        if item.fixed.iter().any(|&b| b != 0) && (fixed[15], fixed[1]) != (group, id) {
            copies.push(format!("{group}:{id}"));
        }
        (fixed[0], fixed[1]) = (group, id);
        fixed[14..16].fill(group);
        let cast_time = cast_times.get(&u64::from(key)).copied().unwrap_or(0);
        fixed.extend_from_slice(&cast_time.to_le_bytes());
        Record {
            key: vec![i64::from(group), i64::from(id)],
            fixed,
            texts: item.texts.iter().map(|t| without_nul(t)).collect(),
        }
    };
    let new: Vec<Record> = made.keyed().map(record).collect();
    if !copies.is_empty() {
        notes.push(format!(
            "{} items have another type or id in record08 or record09 than in their key; the key's was written ({})",
            copies.len(),
            item::sample(&copies)
        ));
    }
    db.write(&new, notes)
}

pub(super) fn skill_tables(
    schema: &Schema,
    root: &Table,
    npc: bool,
    files: &[Held],
    notes: &mut Vec<String>,
) -> Result<Vec<Output>> {
    let db = Db::open(kept_by(schema, "Skill", skills(npc))?, files)?;
    let field = if npc { "npc_skills" } else { "skills" };
    let groups = tables_of(schema, root, field)?;
    if groups.is_empty() {
        notes.push(format!(
            "the table has no {field}, so their files are the original ones"
        ));
        return Ok(db.originals());
    }
    let base = skill_file(&db.held()?)?;
    let mut own = Vec::new();
    let made = skill::from_doc(schema, root, npc, Some(&base), &mut own)?;
    keep_notes(own, notes);
    let mut bounds = HashMap::new();
    for group in groups {
        let id = int_of(schema, group, "id")?;
        for (l, row) in tables_of(schema, group, "levels")?.iter().enumerate() {
            let bound = extra(schema, row, "tactic_zone_bound")? as u8;
            bounds.insert((id as usize, l + 1), bound);
        }
    }
    let mut new = Vec::new();
    for (g, levels) in made.skills.iter().enumerate() {
        for (l, level) in levels.iter().enumerate() {
            let mut record = Record {
                key: vec![g as i64 + 1, l as i64 + 1],
                fixed: level.tail.to_vec(),
                texts: vec![without_nul(&level.name), without_nul(&level.description)],
            };
            record
                .fixed
                .push(bounds.get(&(g + 1, l + 1)).copied().unwrap_or(0));
            new.push(record);
        }
    }
    db.write(&new, notes)
}
