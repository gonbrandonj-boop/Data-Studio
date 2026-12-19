//! Id labels: which fields hold the id of another entity, how the client turns each id into a key, and the names
//! of the rows those keys find.
//!
//! The rule data lives with the other table rules ([`super::rules`]): a row list's own name ([`RowRule::label`]),
//! the entity its rows name and how a row is keyed ([`RowRule::names`]), and each root's reference fields
//! ([`RootRules::refs`]). Every key formula cites the client line that builds or looks up the key.
//!
//! [`RowRule::label`]: super::rules::RowRule::label
//! [`RowRule::names`]: super::rules::RowRule::names

#[cfg(test)]
use crate::table_kind::fourcc_text;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::{Deserialize, Serialize};

use super::document::TableDocument;
use super::icons::item_category;
use super::item_types::base_item_type;
use super::path::{Inline, struct_field};
use super::rules::{RootRules, rules_for};
use super::text::{CodePage, show_codepage, show_utf8};
use crate::error::{FormatError, Result};
use crate::fb::{BaseType, Field, Scalar, Schema, Table, Value, Vector};

/// The kinds of entity an id can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Target {
    /// ITEM rows, by item key `(type << 8) | type id`.
    Item,
    /// Monster templates: MNPL (the nameplate) or MONS rows, by position.
    Monster,
    /// NPCQ `npcs` (or NACT `actors`) rows, by NPC key `(type << 16) | template id`.
    Npc,
    /// NPCQ `quests`: quest id N is row N - 1.
    Quest,
    /// SKIL `skills`: skill id N is group N - 1.
    PlayerSkill,
    /// SKIL `npc_skills`: NPC skill id N (level 100) is group N - 1, an id space of its own.
    NpcSkill,
    /// SETI rows, by set id (the first row with the id).
    Set,
    /// DLCL rows, by `index`; named after the costume items that use them ([`costume_names`]).
    Costume,
    /// Maps, named through the client's map-name table ([`MAP_NAME_MESSAGES`]).
    Map,
    /// SMSG messages, by id.
    Message,
    /// A character table's own `meshes`, by position ([`super::characters`]).
    MeshFile,
    /// A character table's own `textures`, by position.
    TextureFile,
    /// An action table's own `actions`, by position.
    Action,
    /// A drop grade: the server's items that have it (`Items.csv` `Grade`).
    Grade,
}

/// How the client turns a reference field's values into the key of the row it names ([`key_of`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Formula {
    /// `(type, type id)` → item key `(type << 8) | type id`, each half cut to a byte.
    ItemPair,
    /// An item key as stored.
    ItemKey,
    /// The type id of an item of this type (a sigil's number is its item's type id, type 140).
    TypeIdOf(u8),
    /// A mall item id `type * 1000 + type id` → item key, each half cut to a byte.
    CashItemId,
    /// An enchant material: five characters of the value's signed decimal text, two of type and three of type id, each
    /// cut to a byte (`type * 1000 + type id` for types 10 to 99; types 247 to 255 only as a negative number); text of
    /// any other length is no material, item key 0.
    MaterialId,
    /// `(type, template id)` → NPC key `(type << 16) | template id`.
    NpcPair,
    /// A quest id (1-based).
    QuestId,
    /// A monster id: its MONS/MNPL row.
    MonsterRow,
    /// A player skill id (1-based group of `skills`).
    PlayerSkillId,
    /// An NPC skill id (1-based group of `npc_skills`).
    NpcSkillId,
    /// A set id: the little-endian u16 at this offset of an item's record; the values are the record's bytes.
    SetIdAt(usize),
    /// `(item key, model)` → the DLCL index of a costume: the model, for item type 150 only.
    CostumeModel,
    /// A map id.
    MapId,
    /// A drop grade; 0 drops nothing.
    Grade,
    /// A position in a list of the same file; a negative one names nothing.
    FileIndex,
    /// `(end mode, next)` → the action that follows; only end mode 2 follows one.
    NextAction,
}

/// A field holding the id of another entity.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefRule {
    /// The table or struct's short name; every occurrence in the root is a reference.
    pub object: &'static str,
    /// The field, or for a pair the type field and then the id field ([`Formula::field_count`]).
    pub fields: &'static [&'static str],
    pub target: Target,
    pub formula: Formula,
}

/// Where a row's own name is, from the row.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelRule {
    /// Field names, each vector of tables followed by an index (`["levels", "0", "name"]`).
    pub path: &'static [&'static str],
    /// Text removed from the end of the name when it is there (a skill's first level: `" Lv1"`).
    pub strip_suffix: Option<&'static str>,
}

/// How a row of a name source's list is keyed ([`RowRule::names`](super::rules::RowRule::names)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyOf {
    /// An integer field of the row (an absent field has its default).
    Field(&'static str),
    /// The row's position.
    Position,
    /// The row's position plus one.
    PositionPlusOne,
}

/// An item record shorter than this has no tooltip fields, its set id included.
const TOOLTIP_RECORD_MIN: usize = 98;

/// The item type that goes in equipment slot 15, whose model is a DLCL index.
const COSTUME_TYPE: u64 = 150;

/// The key a reference's values name, or `None` when the reference is empty or the values do not fit the formula.
///
/// `values` are the [`RefRule::fields`] in order (a pair's type first; [`Formula::CostumeModel`] takes the item's
/// `key` and `model`), each element of an id list on its own, or for [`Formula::SetIdAt`] the record's bytes. Only
/// an all-zero reference is empty: sentinels such as NPC `(7, 0)`, item `(0, 86)` or quest 9999 keep their key, and
/// map 0 is a map.
pub fn key_of(formula: Formula, values: &[u64]) -> Option<u64> {
    let byte = |v: u64| v & 0xFF;
    match (formula, values) {
        // (type << 8) | id; set members are cast to bytes.
        (Formula::ItemPair, &[t, id]) => (t != 0 || id != 0).then(|| (byte(t) << 8) | byte(id)),
        // Type = (u8)(id / 1000), type id = (u8)(id % 1000).
        (Formula::CashItemId, &[id]) => (id != 0).then(|| (byte(id / 1000) << 8) | byte(id % 1000)),
        (Formula::TypeIdOf(t), &[id]) => (id != 0).then(|| (u64::from(t) << 8) | byte(id)),
        // A remake material: the dword's signed decimal text; five characters are two of type and
        // three of type id, each atoi'd and kept as a byte ("-1234" is type 255, id 234), and any other length is no
        // material.
        (Formula::MaterialId, &[id]) => (id != 0).then(|| {
            let text = (id as u32 as i32).to_string();
            let part = |digits: &str| byte(digits.parse::<i64>().map_or(0, |n| n as u64));
            if text.len() == 5 {
                (part(&text[..2]) << 8) | part(&text[2..])
            } else {
                0
            }
        }),
        (Formula::NpcPair, &[t, id]) => {
            (t != 0 || id != 0).then(|| (byte(t) << 16) | (id & 0xFFFF))
        }
        // Type 150 → slot 15; the slot's item model is the DLCL index.
        (Formula::CostumeModel, &[key, model]) => {
            (key >> 8 == COSTUME_TYPE && model != 0).then_some(model)
        }
        // A little-endian word; records under 98 bytes have none.
        (Formula::SetIdAt(at), record) => {
            if record.len() < TOOLTIP_RECORD_MIN.max(at.saturating_add(2)) {
                return None;
            }
            let id = byte(record[at]) | (byte(record[at + 1]) << 8);
            (id != 0).then_some(id)
        }
        // Map 0 has a name. A file's first row is a row too.
        (Formula::MapId | Formula::FileIndex, &[id]) => Some(id),
        // 0 holds, 1 restarts, 2 follows `next`.
        (Formula::NextAction, &[mode, next]) => (mode == 2).then_some(next),
        (
            Formula::ItemKey
            | Formula::QuestId
            | Formula::MonsterRow
            | Formula::PlayerSkillId
            | Formula::NpcSkillId
            | Formula::Grade,
            &[id],
        ) => (id != 0).then_some(id),
        _ => None,
    }
}

/// The field values that name row `key` under `formula`: the inverse of [`key_of`] (a pair's type first), for the
/// formulas a picker can write. `None` for the set id and costume model, which no key names, and for an enchant
/// material outside types 10 to 99.
pub fn values_of(formula: Formula, key: u64) -> Option<Vec<u64>> {
    match formula {
        Formula::ItemPair => Some(vec![key >> 8, key & 0xFF]),
        Formula::NpcPair => Some(vec![key >> 16, key & 0xFFFF]),
        Formula::CashItemId => Some(vec![(key >> 8) * 1000 + (key & 0xFF)]),
        // Key 0 gives 0, as for a material, so a picker may write it; an item of another type is no sigil.
        Formula::TypeIdOf(t) => (key == 0 || key >> 8 == u64::from(t)).then(|| vec![key & 0xFF]),
        // type * 1000 + type id has five characters for types 10 to 99 only; types 247 to 255 would need a negative
        // number, and the client has no such type.
        Formula::MaterialId => {
            // Key 0 gives 0 so that `Session::ref_rule` counts the rule as writable: without it no search button.
            (key == 0 || (10..=99).contains(&(key >> 8)))
                .then(|| vec![(key >> 8) * 1000 + (key & 0xFF)])
        }
        Formula::NextAction => Some(vec![2, key]),
        Formula::ItemKey
        | Formula::FileIndex
        | Formula::QuestId
        | Formula::MonsterRow
        | Formula::PlayerSkillId
        | Formula::NpcSkillId
        | Formula::Grade
        | Formula::MapId => Some(vec![key]),
        Formula::SetIdAt(_) | Formula::CostumeModel => None,
    }
}

/// True for a name whose text was lost: its Korean text survives only as literal `?` bytes (`???177`, `?? ????ED`).
pub fn is_placeholder(name: &str) -> bool {
    name.contains("??")
}

/// A row's name as stored, copied out of a document by [`read_rows`] and shown later ([`StoredText::show`]): the
/// bytes of a `string` (UTF-8), or of a `[ubyte]` text (code page; shown up to its first NUL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredText {
    Utf8(Vec<u8>),
    CodePage(Vec<u8>),
}

impl StoredText {
    /// The text as [`name_index`] shows it: decoded (`[ubyte]` text with `page`, up to its first NUL; text that does
    /// not decode in the grid's `#` hex form), with the rule's suffix removed.
    pub fn show(&self, rule: &LabelRule, page: CodePage) -> String {
        let mut text = match self {
            Self::Utf8(bytes) => show_utf8(bytes),
            Self::CodePage(bytes) => {
                let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
                show_codepage(&bytes[..end], page)
            }
        };
        if let Some(kept) = rule
            .strip_suffix
            .and_then(|suffix| text.strip_suffix(suffix))
            .map(str::len)
        {
            text.truncate(kept);
        }
        text
    }
}

/// A row of a list as [`read_rows`] copies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRow {
    pub key: u64,
    /// The row's name by each label rule asked for, in order: `None` when a field on the way is absent or an index is
    /// past the end (an empty name).
    pub names: Vec<Option<StoredText>>,
    /// The integer fields asked for, in order (an absent field has its schema default).
    pub ints: Vec<u64>,
}

/// Every row of the root list `field` of `doc`, in order, in one pass: its key by `key`, its name by each of `labels`
/// as stored, and the integer fields `ints`. Nothing is decoded, and each field is looked up by name once per object
/// rather than once per row, so even ITEM's 24k rows (of some 60 fields) are copied quickly: the label index reads an
/// open document this way while it holds the document's lock, and shows the names once it let go
/// ([`StoredText::show`]).
pub fn read_rows(
    doc: &TableDocument,
    field: &str,
    key: KeyOf,
    labels: &[&LabelRule],
    ints: &[&'static str],
) -> Result<Vec<StoredRow>> {
    let schema = &*doc.schema;
    let mut look = Lookup::new(schema);
    let rows = list_rows(schema, &doc.root, field)?;
    let mut out = Vec::with_capacity(rows.len());
    for (position, row) in rows.iter().enumerate() {
        let key = look.row_key(row, key, position)?;
        let mut names = Vec::with_capacity(labels.len());
        for rule in labels {
            names.push(look.stored_text(row, rule)?);
        }
        let mut values = Vec::with_capacity(ints.len());
        for name in ints {
            values.push(look.integer(row, name)?);
        }
        out.push(StoredRow {
            key,
            names,
            ints: values,
        });
    }
    Ok(out)
}

/// The map ids the client names, each with the SMSG message that holds its name: `WorldMapNameMessage`
/// (jump table). Map 80 and every map from 0x56 have no client name; the
/// game prints the number.
pub const MAP_NAME_MESSAGES: &[(u8, u32)] = &[
    (0, 0x13cc),
    (1, 0x13cd),
    (2, 0x13ce),
    (3, 0x13cf),
    (4, 0x13cf),
    (5, 0x13d0),
    (6, 0x13d0),
    (7, 0x13d1),
    (8, 0x13d1),
    (9, 0x13e8),
    (10, 0x13e8),
    (11, 0x13e8),
    (12, 0x13e9),
    (13, 0x13e9),
    (14, 0x13e9),
    (15, 0x13ea),
    (16, 0x13ea),
    (17, 0x13ea),
    (18, 0x13d2),
    (19, 0x13eb),
    (20, 0x13ec),
    (21, 0x13ed),
    (22, 0x13ed),
    (23, 0x13ee),
    (24, 0x13ee),
    (25, 0x13ef),
    (26, 0x13f0),
    (27, 0x13f0),
    (28, 0x13f1),
    (29, 0x13f2),
    (30, 0x13f3),
    (31, 0x13f4),
    (32, 0x13f5),
    (33, 0x13f6),
    (34, 0x13f7),
    (35, 0x13f8),
    (36, 0x13f9),
    (37, 0x1534),
    (38, 0x1535),
    (39, 0x1536),
    (40, 0x1536),
    (41, 0x1537),
    (42, 0x152b),
    (43, 0x14ff),
    (44, 0x1500),
    (45, 0x1502),
    (46, 0x1503),
    (47, 0x1504),
    (48, 0x151d),
    (49, 0x151d),
    (50, 0x151e),
    (51, 0x151f),
    (52, 0x151f),
    (53, 0x1520),
    (54, 0x1520),
    (55, 0x1521),
    (56, 0x1521),
    (57, 0x1522),
    (58, 0x1523),
    (59, 0x1524),
    (60, 0x1525),
    (61, 0x1526),
    (62, 0x1527),
    (63, 0x1528),
    (64, 0x1538),
    (65, 0x1539),
    (66, 0x1539),
    (67, 0x153a),
    (68, 0x1531),
    (69, 0x1532),
    (70, 0x1533),
    (71, 0x153b),
    (72, 0x153c),
    (73, 0x15ac),
    (74, 0x15ad),
    (75, 0x15a4),
    (76, 0x15a5),
    (77, 0x15a6),
    (78, 0x15a7),
    (79, 0x15a8),
    (81, 0x15a9),
    (82, 0x13d0),
    (83, 0x13d0),
    (84, 0x13d1),
    (85, 0x13d1),
];

/// The SMSG message holding map `map`'s name in the client's map-name table ([`MAP_NAME_MESSAGES`]), or `None` for a
/// map the game shows by number.
pub fn map_name_message(map: u64) -> Option<u64> {
    let map = u8::try_from(map).ok()?;
    MAP_NAME_MESSAGES
        .binary_search_by_key(&map, |&(m, _)| m)
        .ok()
        .map(|i| u64::from(MAP_NAME_MESSAGES[i].1))
}

/// Costume names by DLCL index: the type, type id and name of the first item of type 150 whose model is that index, in the ITEM
/// document's row order. The client finds a costume's DLCL row through the model of the item in equipment slot 15;
/// DLCL rows have no names of their own.
/// Anything but an ITEM document gives no names.
pub fn costume_names(item_doc: &TableDocument, page: CodePage) -> HashMap<u64, String> {
    let Some(rule) = rules_for(&item_doc.schema_id)
        .filter(|r| r.schema_id == "ITEM")
        .and_then(|r| r.rows.iter().find(|row| row.field == "items"))
    else {
        return HashMap::new();
    };
    let Some(label) = rule.label else {
        return HashMap::new();
    };
    match read_rows(
        item_doc,
        rule.field,
        KeyOf::Field("key"),
        &[&label],
        &["model"],
    ) {
        Ok(items) => costume_names_of(&item_doc.schema, &items, &label, page),
        Err(_) => HashMap::new(),
    }
}

/// [`costume_names`] from ITEM rows [`read_rows`] read by `key`, with the item label `label` as their first name and
/// `model` as their first integer.
pub fn costume_names_of(
    schema: &Schema,
    items: &[StoredRow],
    label: &LabelRule,
    page: CodePage,
) -> HashMap<u64, String> {
    let mut out = HashMap::new();
    for item in items {
        let (Some(&model), Some(name)) = (item.ints.first(), item.names.first()) else {
            continue;
        };
        let Some(index) = key_of(Formula::CostumeModel, &[base_key(schema, item.key), model])
        else {
            continue;
        };
        if let Entry::Vacant(slot) = out.entry(index) {
            slot.insert(name.as_ref().map_or_else(
                String::new,
                |text| match text.show(label, page) {
                    lost if is_placeholder(&lost) => lost,
                    name => format!("{} {name}", item_code(item.key)),
                },
            ));
        }
    }
    out
}

// ---- labels in the grid ---------------------------------------------------------------------------------------

/// Where the grid's labels come from ([`Session::view`](super::Session::view)): the rows that target keys find. Shared
/// between threads: a long list's search texts are built on several ([`super::session`]).
pub trait LabelSource: Sync {
    /// The row of `target` whose key is `key`, or `None` when no row has it.
    fn label(&self, target: Target, key: u64) -> Option<Label>;

    /// Whether the source has the rows of `target` at all. The ids of a target it does not have get no label rather
    /// than "no row" (its table could not be found).
    fn covers(&self, _target: Target) -> bool {
        true
    }

    /// A name for row `row` of root list `list` from outside the file, shown before the row's own: the items or
    /// monsters that use a model ([`super::characters`]).
    fn row_name(&self, _list: &str, _row: usize) -> Option<String> {
        None
    }

    /// Names what the source answers with: two sources with the same key give the same labels, so a view built from
    /// one can be reused with the other. `None` (the default) says the source cannot tell, and nothing is cached.
    fn cache_key(&self) -> Option<u64> {
        None
    }

    /// Whether names are missing or old because their tables are not read yet (an old client's).
    fn late(&self) -> bool {
        false
    }

    /// Why a table of them could not be read, in a sentence: its ids show their numbers, or the names read before.
    fn failed(&self) -> Option<String> {
        None
    }
}

/// The names of the row an id finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// The client's name ([`name_index`]); empty when the row has none.
    pub name: String,
    /// The server's name, set only when its definition files really rename the row.
    pub server: Option<String>,
    /// A note about the name for the tooltip, such as `copies differ: <other copy>` when the client's two copies of
    /// the name disagree.
    pub note: Option<String>,
}

/// What a cell's label says about its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LabelState {
    /// The id finds a row; the label is its name.
    Resolved,
    /// No row has the id's key; the label is "no row" and the detail gives the key.
    Unresolved,
    /// No row has the id's key, and the key is one the data uses for "nothing" ([`is_sentinel`]); the label is "none".
    Sentinel,
    /// The row's name was lost ([`is_placeholder`]); the label is that name, shown dimmed even when the server names
    /// the row (the detail then has the server's name).
    Placeholder,
    /// The server names the row differently; the label is the client's name and the detail the server's.
    ServerDiffers,
}

/// The label of one cell: the text shown beside the id (never in place of it), its state and its tooltip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellLabel {
    pub text: String,
    pub state: LabelState,
    pub detail: Option<String>,
}

/// The label of an id no row has ([`LabelState::Unresolved`]).
pub const NO_ROW_LABEL: &str = "no row";

/// The label of a drop grade no item has ([`LabelState::Unresolved`]).
pub const NO_ITEM_LABEL: &str = "no item has it";

/// The label of a sentinel id ([`LabelState::Sentinel`]).
pub const NONE_LABEL: &str = "none";

/// The label of a map the client's map-name table does not list ([`LabelState::Unresolved`]): the game shows its
/// number.
pub const NO_CLIENT_NAME_LABEL: &str = "no client name";

/// An id list's label shows this many names, then the count of the rest.
const LIST_NAMES: usize = 3;

/// An id list's tooltip lists this many ids, then the count of the rest.
const LIST_DETAIL: usize = 50;

/// Keys the data uses for "nothing", which no row has in the data (they are the only
/// unresolved references): NPC (7, 0) as a quest's start or end NPC, quests 9999 and 65535 as a previous quest, and
/// items of type 0 (shop slots `(0, 86..=90)`).
pub fn is_sentinel(target: Target, key: u64) -> bool {
    match target {
        Target::Npc => key == 7 << 16,
        Target::Quest => matches!(key, 9999 | 65535),
        Target::Item => key >> 8 == 0,
        _ => false,
    }
}

/// The tooltip of a placeholder name ([`LabelState::Placeholder`]).
const LOST_NAME: &str = "a lost name: only ? bytes are left";

/// `ConsumableCategory`: every enchant material of the server's Items.csv is of it (types 25,
/// 38, 41, 44 and 78), though the game reads only the material's number.
const CONSUMABLE: u8 = 25;
/// The tooltip of an enchant material of another category.
const NO_CONSUMABLE: &str =
    "every enchant material in Items.csv is a consumable; the game reads only the number";

/// The label of one reference: the key `values` give by `formula` ([`key_of`]) and the row `source` finds for it.
/// An empty reference, or one whose target the source does not cover, has no label.
///
/// A lost name ([`is_placeholder`]) is a placeholder even when the server renames the row; the server's name and the
/// source's note ([`Label::note`]) follow in the tooltip, separated by `; `.
pub fn reference_label(
    target: Target,
    formula: Formula,
    values: &[u64],
    source: &dyn LabelSource,
) -> Option<CellLabel> {
    resolve(target, formula, values, source).map(|(label, _)| label)
}

/// [`reference_label`], with the notes about the row's name (the server's name, the source's note) on their own for
/// an id list's tooltip.
fn resolve(
    target: Target,
    formula: Formula,
    values: &[u64],
    source: &dyn LabelSource,
) -> Option<(CellLabel, Vec<String>)> {
    if !source.covers(target) {
        return None;
    }
    let key = key_of(formula, values)?;
    let Some(Label { name, server, note }) = source.label(target, key) else {
        let (text, state, detail) = if target == Target::Map {
            match map_name_message(key) {
                None => (
                    NO_CLIENT_NAME_LABEL,
                    LabelState::Unresolved,
                    format!(
                        "map {key} is not in the client's map-name table: the game \
                         shows its number"
                    ),
                ),
                Some(message) => (
                    NO_ROW_LABEL,
                    LabelState::Unresolved,
                    format!(
                        "map {key} is named by message {message}, which the message \
                         table does not have"
                    ),
                ),
            }
        } else if target == Target::Grade && key != 0 {
            (
                NO_ITEM_LABEL,
                LabelState::Unresolved,
                format!("no item has drop grade {key} on the server: the slot drops nothing"),
            )
        } else if formula == Formula::MaterialId && key == 0 {
            // Only text that is not five characters reads as key 0 (`key_of`): `%d` never writes leading zeros.
            (
                NONE_LABEL,
                LabelState::Sentinel,
                "the game reads an enchant material only as five digits".to_owned(),
            )
        } else if is_sentinel(target, key) {
            (
                NONE_LABEL,
                LabelState::Sentinel,
                format!(
                    "{} {}: the data's value for no {0}",
                    noun(target),
                    key_text(target, key)
                ),
            )
        } else {
            (
                NO_ROW_LABEL,
                LabelState::Unresolved,
                format!("no {} has key {}", noun(target), key_text(target, key)),
            )
        };
        let label = CellLabel {
            text: text.to_owned(),
            state,
            detail: Some(detail),
        };
        return Some((label, Vec::new()));
    };
    let state = if is_placeholder(&name) {
        LabelState::Placeholder
    } else if server.is_some() {
        LabelState::ServerDiffers
    } else {
        LabelState::Resolved
    };
    let notes: Vec<String> = server
        .map(|server| format!("server: {server}"))
        .into_iter()
        .chain(note)
        .collect();
    let lead = (state == LabelState::Placeholder).then(|| LOST_NAME.to_owned());
    let odd = formula == Formula::MaterialId && item_category((key >> 8) as u32) != CONSUMABLE;
    let detail: Vec<String> = (lead.into_iter())
        .chain(odd.then(|| NO_CONSUMABLE.to_owned()))
        .chain(notes.iter().cloned())
        .collect();
    let label = CellLabel {
        // One number holds the item's type and type id: both are shown. A pair has a column for each.
        text: match formula {
            // The words first: a narrow cell cuts off the end of its label.
            Formula::MaterialId if odd => format!("not a consumable: {} {name}", item_code(key)),
            Formula::ItemKey | Formula::CashItemId | Formula::MaterialId | Formula::TypeIdOf(_) => {
                format!("{} {name}", item_code(key))
            }
            _ => name,
        },
        state,
        detail: (!detail.is_empty()).then(|| detail.join("; ")),
    };
    Some((label, notes))
}

/// The labels of `table`'s reference fields under `rules` ([`RootRules::refs`]), each with the field (column) it
/// belongs on: a single field labels itself, a pair its second field, and an id list gets its first names and the
/// count of the rest, with every id in the tooltip. Fields the table's object does not have are skipped.
pub fn table_labels(
    rules: &RootRules,
    schema: &Schema,
    table: &Table,
    source: &dyn LabelSource,
) -> Vec<(&'static str, CellLabel)> {
    match schema.object(table.object) {
        Ok(object) => object_labels(rules, schema, object.short_name(), source, |name| {
            table_values(schema, table, name)
        }),
        Err(_) => Vec::new(),
    }
}

/// The labels of the reference fields of a struct of `object` held in `bytes`, as [`table_labels`].
pub fn struct_labels(
    rules: &RootRules,
    schema: &Schema,
    object: usize,
    bytes: &[u8],
    source: &dyn LabelSource,
) -> Vec<(&'static str, CellLabel)> {
    match schema.object(object) {
        Ok(obj) => object_labels(rules, schema, obj.short_name(), source, |name| {
            struct_values(schema, object, bytes, name)
        }),
        Err(_) => Vec::new(),
    }
}

/// The items in the lists of `table` (a set's pieces, a product's items, a shop's goods), each list's label under its
/// field's name: as an id list's, with the type and type id of each item. Empty places are left out.
pub fn nested_item_labels<'a>(
    rules: &RootRules,
    schema: &'a Schema,
    table: &Table,
    source: &dyn LabelSource,
) -> Vec<(&'a str, CellLabel)> {
    let Ok(object) = schema.object(table.object) else {
        return Vec::new();
    };
    let item = |object: usize, values: &dyn Fn(&str) -> Option<Values>| {
        let object = schema.object(object).ok()?.short_name();
        // An item's enchant material is not the item itself: a list of items is not named by their materials.
        let rule = rules.refs.iter().find(|r| {
            r.object == object && r.target == Target::Item && r.formula != Formula::MaterialId
        })?;
        let one = |field: &&str| match values(field)? {
            Values::One(n) => Some(n),
            Values::List(_) => None,
        };
        let values: Vec<u64> = rule.fields.iter().map(one).collect::<Option<_>>()?;
        let code = item_code(key_of(rule.formula, &values)?);
        let (mut label, notes) = resolve(rule.target, rule.formula, &values, source)?;
        if label.state == LabelState::Sentinel {
            return None;
        }
        if !label.text.starts_with(&code) {
            label.text = format!("{code} {}", label.text);
        }
        Some((String::new(), label, notes))
    };
    let items = |value: &Value| match value {
        Value::Vector(Vector::Tables(rows)) => joined(
            rows.iter()
                .filter_map(|t| item(t.object, &|name| table_values(schema, t, name)))
                .collect(),
        ),
        Value::Vector(Vector::Structs { object, bytes }) => joined(
            bytes
                .chunks_exact(schema.object(*object).ok()?.bytesize.max(1))
                .filter_map(|b| item(*object, &|name| struct_values(schema, *object, b, name)))
                .collect(),
        ),
        _ => None,
    };
    (object.fields.iter().zip(&table.fields))
        .filter_map(|(f, value)| Some((f.name.as_str(), items(value.as_ref()?)?)))
        .collect()
}

/// `45:3`: an item's type and type id, as the game's commands take them.
fn item_code(key: u64) -> String {
    format!("{}:{}", key >> 8, key & 0xFF)
}

/// The six class slots of an item's `jobs` and a quest's `job_allowed` (slot i = job i).
const CLASSES: [&str; 6] = [
    "Fighter / Warrior",
    "Defender / Guardian",
    "Ranger / Assassin",
    "Archer / Hunter",
    "Mage / Pagan",
    "Priest / Oracle",
];

/// Fields whose numbers [`value_label`] names, with the tooltip of the name.
const VALUE_FIELDS: [(&str, &str, &str, &str); 4] = [
    ("ITEM", "Item", "jobs", "Classes that may use the item"),
    ("ITEM", "Item", "family", "Races that may use the item"),
    ("NPCQ", "Quest", "faction", "The quest's faction"),
    (
        "NPCQ",
        "Quest",
        "job_allowed",
        "Classes that may take the quest",
    ),
];

/// The name of a field's numbers, for fields whose values are a fixed code and need no other table. Class slots:
/// the client reads `jobs` and `job_allowed` as six flags, slot i = job i. Races: the item rule's values as the
/// client reads them over the families 0 Human, 1 Elf, 2 Vail, 3 Deatheater.
/// Quest factions as the client reads them.
pub fn value_label(schema_id: &str, object: &str, field: &str, values: &[u64]) -> Option<String> {
    let text = |names: &[&str]| names.join(", ");
    match (schema_id, object, field, values) {
        ("ITEM", "Item", "jobs", v) | ("NPCQ", "Quest", "job_allowed", v) if v.len() == 6 => {
            let on: Vec<&str> = CLASSES
                .iter()
                .zip(v)
                .filter(|(_, n)| **n != 0)
                .map(|(&c, _)| c)
                .collect();
            Some(match on.len() {
                0 => "No class".to_owned(),
                6 => "All classes".to_owned(),
                _ => text(&on),
            })
        }
        ("ITEM", "Item", "family", &[n]) => Some(
            match n {
                0 => "Human",
                1 => "Elf",
                2 => "Human, Elf",
                3 => "Deatheater",
                4 => "Vail",
                5 => "Deatheater, Vail",
                _ => "Any race",
            }
            .to_owned(),
        ),
        ("NPCQ", "Quest", "faction", &[n]) => [
            "Human",
            "Elf",
            "Light",
            "Deatheater",
            "Vail",
            "Fury",
            "Neutral",
        ]
        .get(usize::try_from(n).ok()?)
        .map(|&s| s.to_owned()),
        _ => None,
    }
}

/// The [`value_label`]s of `table`'s fields, each with its column, as [`table_labels`].
pub fn table_value_labels(
    schema_id: &str,
    schema: &Schema,
    table: &Table,
) -> Vec<(&'static str, CellLabel)> {
    let Ok(object) = schema.object(table.object) else {
        return Vec::new();
    };
    VALUE_FIELDS
        .iter()
        .filter(|(id, obj, ..)| *id == schema_id && *obj == object.short_name())
        .filter_map(|&(id, obj, field, detail)| {
            let values = match table_values(schema, table, field)? {
                Values::One(n) => vec![n],
                Values::List(v) => v,
            };
            Some((
                field,
                CellLabel {
                    text: value_label(id, obj, field, &values)?,
                    state: LabelState::Resolved,
                    detail: Some(detail.to_owned()),
                },
            ))
        })
        .collect()
}

/// A row's own name by its list's label rule ([`RowRule::label`](super::rules::RowRule::label)): `None` when it is
/// empty or cannot be read.
pub fn row_name(schema: &Schema, row: &Table, rule: &LabelRule, page: CodePage) -> Option<String> {
    Lookup::new(schema)
        .label_text(row, rule, page)
        .ok()
        .filter(|name| !name.is_empty())
}

/// A field's values as a reference reads them.
pub(super) enum Values {
    /// A scalar; an absent table field reads as its default.
    One(u64),
    /// A scalar vector or array: an id list, or a record's bytes.
    List(Vec<u64>),
}

/// An item's `key` as if of the type it behaves as ([`base_item_type`]).
pub(super) fn base_key(schema: &Schema, key: u64) -> u64 {
    let base = |t| u64::from(base_item_type(schema, t)) << 8 | key & 0xFF;
    u8::try_from(key >> 8).map_or(key, base)
}

/// What a reference of an object holds.
pub(super) enum Held {
    /// One reference's values, as [`key_of`] takes them.
    One(Vec<u64>),
    /// An id list: each id a reference of its own.
    Each(Vec<u64>),
}

/// What the fields of `rule` hold; `None` when the object has them not, or as something else.
pub(super) fn held(
    schema: &Schema,
    rule: &RefRule,
    values: impl Fn(&str) -> Option<Values>,
) -> Option<Held> {
    let set_id = matches!(rule.formula, Formula::SetIdAt(_));
    match rule.fields {
        [field] => match values(field)? {
            Values::List(bytes) if set_id => Some(Held::One(bytes)),
            Values::One(_) if set_id => None,
            Values::One(id) => Some(Held::One(vec![id])),
            Values::List(ids) => Some(Held::Each(ids)),
        },
        [first, second] => match (values(first)?, values(second)?) {
            (Values::One(key), Values::One(model)) if rule.formula == Formula::CostumeModel => {
                Some(Held::One(vec![base_key(schema, key), model]))
            }
            (Values::One(a), Values::One(b)) => Some(Held::One(vec![a, b])),
            _ => None,
        },
        _ => None,
    }
}

fn object_labels(
    rules: &RootRules,
    schema: &Schema,
    object: &str,
    source: &dyn LabelSource,
    values: impl Fn(&str) -> Option<Values>,
) -> Vec<(&'static str, CellLabel)> {
    let mut out = Vec::new();
    for rule in rules.refs.iter().filter(|r| r.object == object) {
        let (target, formula) = (rule.target, rule.formula);
        let label = match held(schema, rule, &values) {
            Some(Held::One(values)) => reference_label(target, formula, &values, source),
            Some(Held::Each(ids)) => list_label(target, formula, &ids, source),
            None => None,
        };
        if let (Some(label), Some(&field)) = (label, rule.fields.last()) {
            out.push((field, label));
        }
    }
    out
}

/// An id list's label: the names of its first [`LIST_NAMES`] ids and the count of the rest, with up to
/// [`LIST_DETAIL`] ids and their names in the tooltip, each followed by its notes (the server's name, the source's
/// note) in parentheses. Empty ids are left out, and a list of none has no label. Its state is the most telling of
/// its ids': unresolved, then a lost name, then a server rename, then a sentinel (a lost name outranks a server
/// rename as it does for one id).
fn list_label(
    target: Target,
    formula: Formula,
    ids: &[u64],
    source: &dyn LabelSource,
) -> Option<CellLabel> {
    let found = |&id: &u64| {
        resolve(target, formula, &[id], source)
            .map(|(label, notes)| (format!("{id} "), label, notes))
    };
    joined(ids.iter().filter_map(found).collect())
}

/// One label of several, each with what its tooltip line starts with, its label and its notes ([`list_label`]).
fn joined(found: Vec<(String, CellLabel, Vec<String>)>) -> Option<CellLabel> {
    if found.is_empty() {
        return None;
    }
    let shown: Vec<&str> = found
        .iter()
        .take(LIST_NAMES)
        .map(|(_, l, _)| l.text.as_str())
        .collect();
    let mut text = shown.join(", ");
    if found.len() > LIST_NAMES {
        text = format!("{text} +{} more", found.len() - LIST_NAMES);
    }
    let state = [
        LabelState::Unresolved,
        LabelState::Placeholder,
        LabelState::ServerDiffers,
        LabelState::Sentinel,
    ]
    .into_iter()
    .find(|s| found.iter().any(|(_, l, _)| l.state == *s))
    .unwrap_or(LabelState::Resolved);
    let mut lines: Vec<String> = found
        .iter()
        .take(LIST_DETAIL)
        .map(|(id, l, notes)| {
            if notes.is_empty() {
                format!("{id}{}", l.text)
            } else {
                format!("{id}{} ({})", l.text, notes.join("; "))
            }
        })
        .collect();
    if found.len() > LIST_DETAIL {
        lines.push(format!("+{} more", found.len() - LIST_DETAIL));
    }
    Some(CellLabel {
        text,
        state,
        detail: Some(lines.join("\n")),
    })
}

/// The values of table field `name` (`None` when the object has no such field or it holds no integers).
pub(super) fn table_values(schema: &Schema, table: &Table, name: &str) -> Option<Values> {
    let (field, value) = field(schema, table, name).ok()?;
    match value {
        Some(Value::Scalar(s)) => s.as_u64().map(Values::One),
        None if field.ty.base.is_integer() => {
            u64::try_from(field.default_integer).ok().map(Values::One)
        }
        Some(Value::Vector(Vector::Scalars { base, bytes })) if base.is_integer() => {
            integers(*base, bytes).map(Values::List)
        }
        _ => None,
    }
}

/// The values of field `name` of a struct of `object` held in `bytes`.
pub(super) fn struct_values(
    schema: &Schema,
    object: usize,
    bytes: &[u8],
    name: &str,
) -> Option<Values> {
    let (start, end, inline) = struct_field(schema, object, name).ok()?;
    let slice = bytes.get(start..end)?;
    match inline {
        Inline::Scalar(base) if base.is_integer() => {
            Scalar::from_le(base, slice).as_u64().map(Values::One)
        }
        Inline::Array {
            element,
            object: None,
            ..
        } if element.is_integer() => integers(element, slice).map(Values::List),
        _ => None,
    }
}

fn integers(base: BaseType, bytes: &[u8]) -> Option<Vec<u64>> {
    bytes
        .chunks_exact(base.size())
        .map(|c| Scalar::from_le(base, c).as_u64())
        .collect()
}

fn noun(target: Target) -> &'static str {
    match target {
        Target::Item => "item",
        Target::Monster => "monster",
        Target::Npc => "NPC",
        Target::Quest => "quest",
        Target::PlayerSkill => "skill",
        Target::NpcSkill => "NPC skill",
        Target::Set => "set",
        Target::Costume => "costume",
        Target::Map => "map",
        Target::Message => "message",
        Target::MeshFile => "mesh file",
        Target::TextureFile => "texture file",
        Target::Action => "action",
        Target::Grade => "grade",
    }
}

/// A key as the user can match it with the cells: an item or NPC key with its (type, id) halves.
fn key_text(target: Target, key: u64) -> String {
    match target {
        Target::Item => format!("{key} ({}, {})", key >> 8, key & 0xFF),
        Target::Npc => format!("{key} ({}, {})", key >> 16, key & 0xFFFF),
        _ => key.to_string(),
    }
}

fn bad(message: impl Into<String>) -> FormatError {
    FormatError::invalid(format!("labels: {}", message.into()))
}

/// Field `name` of `table`'s schema object and its value (`None` when absent); an unknown field is a rule error.
fn field<'a, 's>(
    schema: &'s Schema,
    table: &'a Table,
    name: &str,
) -> Result<(&'s Field, Option<&'a Value>)> {
    let object = schema.object(table.object)?;
    let index = object
        .field_index(name)
        .ok_or_else(|| bad(format!("{} has no field {name}", object.short_name())))?;
    Ok((
        &object.fields[index],
        table.fields.get(index).and_then(Option::as_ref),
    ))
}

/// The rows of the root's list `name` (none when the field is absent).
fn list_rows<'a>(schema: &Schema, root: &'a Table, name: &str) -> Result<&'a [Table]> {
    match field(schema, root, name)?.1 {
        None => Ok(&[]),
        Some(Value::Vector(Vector::Tables(rows))) => Ok(rows),
        Some(_) => Err(bad(format!("{name} is not a list of tables"))),
    }
}

/// Fields of rows found by name, each looked up once per object: the rows of a list are all of one object, and
/// searching a row's fields by name again for every row (ITEM: 24k rows of some 60 fields) costs more than reading
/// the values. Field names come from the rules (`'static`).
struct Lookup<'s> {
    schema: &'s Schema,
    /// (object, field name, field index) of every field looked up so far.
    found: Vec<(usize, &'static str, usize)>,
}

impl<'s> Lookup<'s> {
    fn new(schema: &'s Schema) -> Self {
        Self {
            schema,
            found: Vec::new(),
        }
    }

    /// Field `name` of `table`'s schema object and its value (`None` when absent), as [`field`].
    fn field<'a>(
        &mut self,
        table: &'a Table,
        name: &'static str,
    ) -> Result<(&'s Field, Option<&'a Value>)> {
        let object = self.schema.object(table.object)?;
        let index = match self
            .found
            .iter()
            .find(|&&(o, n, _)| o == table.object && (std::ptr::eq(n, name) || n == name))
        {
            Some(&(_, _, index)) => index,
            None => {
                let index = object
                    .field_index(name)
                    .ok_or_else(|| bad(format!("{} has no field {name}", object.short_name())))?;
                self.found.push((table.object, name, index));
                index
            }
        };
        let field = object
            .fields
            .get(index)
            .ok_or_else(|| bad(format!("{} has no field {name}", object.short_name())))?;
        Ok((field, table.fields.get(index).and_then(Option::as_ref)))
    }

    /// An unsigned integer field of `table`; an absent field has its schema default.
    fn integer(&mut self, table: &Table, name: &'static str) -> Result<u64> {
        let value = match self.field(table, name)? {
            (_, Some(Value::Scalar(s))) => s.as_u64(),
            (f, None) if f.ty.base.is_integer() => u64::try_from(f.default_integer).ok(),
            _ => None,
        };
        value.ok_or_else(|| bad(format!("{name} is not an unsigned integer")))
    }

    fn row_key(&mut self, table: &Table, key: KeyOf, position: usize) -> Result<u64> {
        Ok(match key {
            KeyOf::Field(name) => self.integer(table, name)?,
            KeyOf::Position => position as u64,
            KeyOf::PositionPlusOne => position as u64 + 1,
        })
    }

    /// The row's name by `rule`, as stored: `None` when a field on the way is absent or an index is past the end.
    fn stored_text(&mut self, row: &Table, rule: &LabelRule) -> Result<Option<StoredText>> {
        let (last, steps) = rule
            .path
            .split_last()
            .ok_or_else(|| bad("an empty label path"))?;
        let mut table = row;
        let mut steps = steps.iter();
        while let Some(&step) = steps.next() {
            table = match self.field(table, step)?.1 {
                None => return Ok(None),
                Some(Value::Table(t)) => t,
                Some(Value::Vector(Vector::Tables(items))) => {
                    let index = steps
                        .next()
                        .and_then(|s| s.parse::<usize>().ok())
                        .ok_or_else(|| bad(format!("{step} needs an index in the label path")))?;
                    match items.get(index) {
                        Some(t) => t,
                        None => return Ok(None),
                    }
                }
                Some(_) => return Err(bad(format!("the label path cannot step into {step}"))),
            };
        }
        Ok(match self.field(table, last)?.1 {
            None => None,
            Some(Value::String(bytes)) => Some(StoredText::Utf8(bytes.clone())),
            Some(Value::Vector(Vector::Scalars {
                base: BaseType::UByte,
                bytes,
            })) => Some(StoredText::CodePage(bytes.clone())),
            Some(_) => return Err(bad(format!("{last} is not text"))),
        })
    }

    /// The row's name by `rule`, shown: empty when a field on the way is absent or an index is past the end.
    fn label_text(&mut self, row: &Table, rule: &LabelRule, page: CodePage) -> Result<String> {
        Ok(self
            .stored_text(row, rule)?
            .map_or_else(String::new, |text| text.show(rule, page)))
    }
}

/// The names of every row list of `doc` that is a name source ([`RowRule::names`](super::rules::RowRule::names)),
/// by target and key. Every row gets an entry, an empty or absent name included; when keys repeat, the first row
/// keeps the key, as the client's first-match lookups do. `[ubyte]` names are decoded with `page` up to their first
/// NUL; `string` names are UTF-8. Text that does not decode shows in the grid's `#` hex form.
#[cfg(test)]
pub fn name_index(
    doc: &TableDocument,
    rules: &RootRules,
    page: CodePage,
) -> Result<HashMap<Target, HashMap<u64, String>>> {
    if rules.schema_id.as_bytes() != doc.schema_id.as_slice() {
        return Err(bad(format!(
            "a {} document with the rules of {}",
            fourcc_text(&doc.schema_id),
            rules.schema_id
        )));
    }
    let schema = &*doc.schema;
    let mut look = Lookup::new(schema);
    let mut out: HashMap<Target, HashMap<u64, String>> = HashMap::new();
    for row in rules.rows {
        let Some((target, key)) = row.names else {
            continue;
        };
        let label = row.label.ok_or_else(|| {
            bad(format!(
                "{}.{} names rows but has no label",
                rules.schema_id, row.field
            ))
        })?;
        let names = out.entry(target).or_default();
        for (position, table) in list_rows(schema, &doc.root, row.field)?.iter().enumerate() {
            let key = look.row_key(table, key, position)?;
            if let Entry::Vacant(slot) = names.entry(key) {
                slot.insert(look.label_text(table, &label, page)?);
            }
        }
    }
    Ok(out)
}

/// Every row of the root list `field` of `doc`, in order: its key by `key` and, with `label`, its name read as
/// [`name_index`] reads it (an empty or absent name is `""`). Unlike [`name_index`] every row is kept, repeated keys
/// included, so a caller knows each row's position (the index into the result) and can apply a label rule of its own
/// (ITEM's UTF-8 copy of the name).
#[cfg(test)]
pub fn rows_named(
    doc: &TableDocument,
    field: &str,
    key: KeyOf,
    label: Option<&LabelRule>,
    page: CodePage,
) -> Result<Vec<(u64, Option<String>)>> {
    let labels: Vec<&LabelRule> = label.into_iter().collect();
    Ok(read_rows(doc, field, key, &labels, &[])?
        .into_iter()
        .map(|row| {
            let name = label.map(|rule| {
                row.names
                    .into_iter()
                    .next()
                    .flatten()
                    .map_or_else(String::new, |text| text.show(rule, page))
            });
            (row.key, name)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::fb::{Object, Scalar, Type};
    use crate::tables::LayoutStore;

    use crate::tables::rules::ROOTS;

    #[test]
    fn value_labels_name_classes_races_and_quest_factions() {
        let v = |s, o, f, x: &[u64]| value_label(s, o, f, x);
        assert_eq!(
            v("ITEM", "Item", "jobs", &[1, 0, 0, 0, 1, 0]).as_deref(),
            Some("Fighter / Warrior, Mage / Pagan")
        );
        assert_eq!(
            v("ITEM", "Item", "jobs", &[1; 6]).as_deref(),
            Some("All classes")
        );
        assert_eq!(
            v("ITEM", "Item", "jobs", &[0; 6]).as_deref(),
            Some("No class")
        );
        assert_eq!(v("ITEM", "Item", "jobs", &[1; 5]), None);
        assert_eq!(
            v("ITEM", "Item", "family", &[2]).as_deref(),
            Some("Human, Elf")
        );
        assert_eq!(
            v("ITEM", "Item", "family", &[9]).as_deref(),
            Some("Any race")
        );
        assert_eq!(
            v("NPCQ", "Quest", "faction", &[6]).as_deref(),
            Some("Neutral")
        );
        assert_eq!(v("NPCQ", "Quest", "faction", &[7]), None);
        assert_eq!(
            v("NPCQ", "Quest", "job_allowed", &[1, 0, 0, 0, 0, 1]).as_deref(),
            Some("Fighter / Warrior, Priest / Oracle")
        );
        assert_eq!(v("NPCQ", "Quest", "job_allowed", &[1, 1]), None);
        assert_eq!(v("MONS", "Monster", "element", &[1]), None);
    }

    #[test]
    fn values_of_inverts_key_of() {
        for (f, k) in [
            (Formula::ItemPair, 0x2D01),
            (Formula::ItemKey, 257),
            (Formula::CashItemId, 0x2D05),
            (Formula::MaterialId, (25 << 8) | 43),
            (Formula::NpcPair, (7 << 16) | 42),
            (Formula::QuestId, 9),
            (Formula::MonsterRow, 3),
            (Formula::PlayerSkillId, 12),
            (Formula::NpcSkillId, 4),
            (Formula::TypeIdOf(140), (140 << 8) | 7),
        ] {
            assert_eq!(key_of(f, &values_of(f, k).unwrap()), Some(k), "{f:?}");
        }
        assert_eq!(values_of(Formula::ItemPair, 0x2D01), Some(vec![45, 1]));
        assert_eq!(values_of(Formula::CashItemId, 0x2D05), Some(vec![45_005]));
        assert_eq!(values_of(Formula::SetIdAt(80), 3), None);
    }

    #[test]
    fn item_pair_and_cash_keys() {
        assert_eq!(key_of(Formula::ItemPair, &[1, 1]), Some(257));
        assert_eq!(
            key_of(Formula::CashItemId, &[100_082]),
            Some((100 << 8) | 82)
        );
        assert_eq!(key_of(Formula::ItemPair, &[0, 0]), None);
        assert_eq!(
            key_of(Formula::ItemPair, &[0, 86]),
            Some(86),
            "a type-0 item is a sentinel for the grid to mark, not an empty slot"
        );
        assert_eq!(
            key_of(Formula::ItemPair, &[0x125, 0x101]),
            Some(0x2501),
            "set members are cut to bytes as the tooltip passes them on"
        );
        assert_eq!(key_of(Formula::ItemKey, &[257]), Some(257));
        assert_eq!(key_of(Formula::ItemKey, &[0]), None);
        assert_eq!(key_of(Formula::CashItemId, &[0]), None);
        assert_eq!(
            key_of(Formula::CashItemId, &[1_300]),
            Some((1 << 8) | (300 & 0xFF)),
            "the client casts both halves to bytes"
        );
    }

    #[test]
    fn an_enchant_material_is_read_as_the_client_reads_its_five_digits() {
        let rule = rules_for(b"ITEM")
            .unwrap()
            .refs
            .iter()
            .find(|r| r.fields == ["record20"])
            .expect("record20 names an item");
        assert_eq!((rule.object, rule.target), ("Item", Target::Item));
        let key = |v: u64| key_of(rule.formula, &[v]);
        assert_eq!(key(25_043), Some((25 << 8) | 43));
        assert_eq!(key(0), None);
        assert_eq!(
            key(25_300),
            Some((25 << 8) | (300 & 0xFF)),
            "each part is kept as a byte"
        );
        for none in [1_043, 9_999, 100_043] {
            assert_eq!(key(none), Some(0), "{none} is not five digits: no material");
        }
        assert_eq!(
            key(u64::from(-1_234i32 as u32)),
            Some((0xFF << 8) | 234),
            "the dword is read signed: \"-1234\" is five characters"
        );
        assert_eq!(values_of(rule.formula, (25 << 8) | 43), Some(vec![25_043]));
        assert_eq!(values_of(rule.formula, 0), Some(vec![0]));
    }

    #[test]
    fn an_enchant_material_is_written_back_for_every_item_of_types_10_to_99_only() {
        for t in 1..=255u64 {
            for id in 0..=255u64 {
                let key = (t << 8) | id;
                let values = values_of(Formula::MaterialId, key);
                if (10..=99).contains(&t) {
                    let values = values.unwrap_or_else(|| panic!("{t}:{id}"));
                    assert_eq!(values, [t * 1000 + id]);
                    assert_eq!(key_of(Formula::MaterialId, &values), Some(key), "{t}:{id}");
                } else {
                    // Four or six characters below and above; 247 to 255 only as a negative number.
                    assert_eq!(values, None, "{t}:{id}");
                }
            }
        }
    }

    #[test]
    fn npc_pair_key() {
        assert_eq!(key_of(Formula::NpcPair, &[8, 83]), Some((8 << 16) | 83));
        assert_eq!(
            key_of(Formula::NpcPair, &[7, 0]),
            Some(7 << 16),
            "the (7, 0) sentinel still has a key"
        );
        assert_eq!(key_of(Formula::NpcPair, &[0, 0]), None);
    }

    #[test]
    fn quest_and_skill_ids_are_one_based() {
        assert_eq!(key_of(Formula::QuestId, &[0]), None);
        assert_eq!(key_of(Formula::QuestId, &[1]), Some(1));
        for formula in [
            Formula::PlayerSkillId,
            Formula::NpcSkillId,
            Formula::MonsterRow,
        ] {
            assert_eq!(key_of(formula, &[0]), None, "{formula:?}");
            assert_eq!(key_of(formula, &[7]), Some(7), "{formula:?}");
        }
        assert_eq!(key_of(Formula::QuestId, &[9999]), Some(9999));
        assert_eq!(key_of(Formula::MapId, &[0]), Some(0), "map 0 is a map");
        assert_eq!(key_of(Formula::ItemPair, &[1]), None, "a pair needs two");
        assert_eq!(key_of(Formula::QuestId, &[]), None);
    }

    #[test]
    fn set_ids_and_costume_models() {
        let mut record = vec![0u64; 134];
        record[80] = 0x61;
        assert_eq!(key_of(Formula::SetIdAt(80), &record), Some(97));
        record[81] = 1;
        assert_eq!(key_of(Formula::SetIdAt(80), &record), Some(0x161));
        assert_eq!(
            key_of(Formula::SetIdAt(80), &record[..97]),
            None,
            "a record under 98 bytes has no set id"
        );
        assert_eq!(key_of(Formula::SetIdAt(80), &[0; 134]), None);
        assert_eq!(key_of(Formula::CostumeModel, &[(150 << 8) | 1, 1]), Some(1));
        assert_eq!(
            key_of(Formula::CostumeModel, &[(44 << 8) | 1, 1]),
            None,
            "only type 150 goes in the costume slot"
        );
        assert_eq!(key_of(Formula::CostumeModel, &[(150 << 8) | 7, 0]), None);
    }

    #[test]
    fn placeholders() {
        assert!(is_placeholder("???177"));
        assert!(is_placeholder("?? ????ED"));
        assert!(!is_placeholder("Are you sure?"));
        assert!(!is_placeholder("Long Sword"));
    }

    #[test]
    fn map_names_cover_the_client_table() {
        assert_eq!(MAP_NAME_MESSAGES.len(), 85);
        assert!(MAP_NAME_MESSAGES.iter().all(|&(map, _)| map != 80));
        assert!(MAP_NAME_MESSAGES.iter().all(|&(map, _)| map < 0x56));
        assert!(MAP_NAME_MESSAGES.iter().all(|&(_, id)| id != 0));
        assert!(
            MAP_NAME_MESSAGES.windows(2).all(|w| w[0].0 < w[1].0),
            "one entry per map, in map order"
        );
        for entry in [
            (0, 0x13cc),
            (18, 0x13d2),
            (42, 0x152b),
            (79, 0x15a8),
            (81, 0x15a9),
            (85, 0x13d1),
        ] {
            assert!(MAP_NAME_MESSAGES.contains(&entry), "{entry:?}");
        }
    }

    #[test]
    fn rules_are_consistent() {
        for root in ROOTS.iter() {
            for row in root.rows {
                assert!(
                    row.names.is_none() || row.label.is_some(),
                    "{}.{}: a name source needs a label",
                    root.schema_id,
                    row.field
                );
            }
        }
        let cash = rules_for(b"CASH").unwrap();
        assert!(cash.rows[0].label.is_some() && cash.rows[0].names.is_none());
    }

    // ---- name indexes over in-memory documents ------------------------------------------------------------------

    const LAYOUT: u32 = 0x0BAD_F00D;

    fn ty(base: BaseType, element: BaseType, index: i32) -> Type {
        Type {
            base,
            element,
            index,
            fixed_length: 0,
        }
    }

    fn object(name: &str, fields: &[(&str, Type)]) -> Object {
        let mut fields: Vec<Field> = fields
            .iter()
            .zip(0u16..)
            .map(|((name, ty), id)| Field {
                name: (*name).to_owned(),
                ty: *ty,
                id,
                offset: 4 + 2 * id,
                default_integer: 0,
                default_real: 0.0,
                deprecated: false,
                required: false,
                optional: false,
                padding: 0,
                order: None,
            })
            .collect();
        fields.sort_by(|a, b| a.name.cmp(&b.name));
        let mut declared: Vec<usize> = (0..fields.len()).collect();
        declared.sort_by_key(|&i| fields[i].id);
        Object {
            name: name.to_string(),
            fields,
            is_struct: false,
            minalign: 1,
            bytesize: 0,
            declared,
        }
    }

    /// SkillTable 0, SkillGroup 1, Skill 2, SetItemTable 3, SetItem 4, ItemTable 5, Item 6.
    fn schema() -> Schema {
        let ushort = ty(BaseType::UShort, BaseType::None, -1);
        let bytes = ty(BaseType::Vector, BaseType::UByte, -1);
        let rows = |object| ty(BaseType::Vector, BaseType::Obj, object);
        Schema {
            objects: vec![
                object(
                    "SkillTable",
                    &[("skills", rows(1)), ("npc_skills", rows(1))],
                ),
                object("SkillGroup", &[("id", ushort), ("levels", rows(2))]),
                object("Skill", &[("name", bytes)]),
                object("SetItemTable", &[("sets", rows(4))]),
                object("SetItem", &[("id", ushort), ("name", bytes)]),
                object("ItemTable", &[("items", rows(6))]),
                object(
                    "Item",
                    &[
                        ("key", ushort),
                        ("model", ty(BaseType::UByte, BaseType::None, -1)),
                        ("name_text", bytes),
                    ],
                ),
            ],
            root_table: None,
            old_client: false,
            columns: Vec::new(),
        }
    }

    fn table(schema: &Schema, object: usize, values: Vec<(&str, Value)>) -> Table {
        let obj = &schema.objects[object];
        let mut t = Table::new(object, obj.fields.len());
        for (name, value) in values {
            t.fields[obj.field_index(name).unwrap()] = Some(value);
        }
        t
    }

    fn text(bytes: &[u8]) -> Value {
        Value::Vector(Vector::Scalars {
            base: BaseType::UByte,
            bytes: bytes.to_vec(),
        })
    }

    fn number(base: BaseType, v: u64) -> Value {
        Value::Scalar(Scalar::new(base, v))
    }

    fn rows(items: Vec<Table>) -> Value {
        Value::Vector(Vector::Tables(items))
    }

    fn document(schema_id: [u8; 4], root: Table) -> TableDocument {
        let layouts = LayoutStore::default();
        layouts.insert(LAYOUT, schema());
        TableDocument::from_root(schema_id, LAYOUT, &layouts, root).unwrap()
    }

    fn group(s: &Schema, id: u64, names: &[&[u8]]) -> Table {
        let levels = names
            .iter()
            .map(|n| table(s, 2, vec![("name", text(n))]))
            .collect();
        table(
            s,
            1,
            vec![
                ("id", number(BaseType::UShort, id)),
                ("levels", rows(levels)),
            ],
        )
    }

    fn map(pairs: &[(u64, &str)]) -> HashMap<u64, String> {
        pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect()
    }

    #[test]
    fn skill_names_come_from_the_first_level() {
        let s = schema();
        let skills = vec![
            group(&s, 1, &[b"Strength Training Lv1", b"Strength Training Lv2"]),
            group(&s, 2, &[b"Caf\xe9 Lv1\0\xff\xff"]),
            group(&s, 3, &[]),
        ];
        let npc = vec![group(&s, 1, &[b"Sleep"]), group(&s, 2, &[b"Smash Lv1"])];
        let root = table(
            &s,
            0,
            vec![("skills", rows(skills)), ("npc_skills", rows(npc))],
        );
        let doc = document(*b"SKIL", root);
        let idx = name_index(&doc, rules_for(b"SKIL").unwrap(), CodePage::default()).unwrap();
        assert_eq!(idx.len(), 2);
        assert_eq!(
            idx[&Target::PlayerSkill],
            map(&[(1, "Strength Training"), (2, "Café"), (3, "")]),
            "' Lv1' is removed, code-page text stops at its NUL, a group without levels has an empty name"
        );
        assert_eq!(
            idx[&Target::NpcSkill],
            map(&[(1, "Sleep"), (2, "Smash Lv1")]),
            "NPC skills keep their names whole"
        );
        assert!(
            name_index(&doc, rules_for(b"SETI").unwrap(), CodePage::default()).is_err(),
            "another root's rules are refused"
        );
    }

    #[test]
    fn set_names_keep_the_first_row_with_an_id() {
        let s = schema();
        let set = |id, name: &[u8]| {
            table(
                &s,
                4,
                vec![("id", number(BaseType::UShort, id)), ("name", text(name))],
            )
        };
        let root = table(
            &s,
            3,
            vec![(
                "sets",
                rows(vec![
                    set(5, b"Champion"),
                    set(5, b"Shadowed"),
                    set(9, b"???"),
                ]),
            )],
        );
        let doc = document(*b"SETI", root);
        let idx = name_index(&doc, rules_for(b"SETI").unwrap(), CodePage::default()).unwrap();
        assert_eq!(idx[&Target::Set], map(&[(5, "Champion"), (9, "???")]));

        // Every row, repeated keys included, in order: the caller has each row's position.
        let page = CodePage::default();
        let label = rules_for(b"SETI").unwrap().rows[0].label;
        let named = rows_named(&doc, "sets", KeyOf::Field("id"), label.as_ref(), page).unwrap();
        assert_eq!(
            named,
            [
                (5, Some("Champion".to_owned())),
                (5, Some("Shadowed".to_owned())),
                (9, Some("???".to_owned())),
            ]
        );
        assert_eq!(
            rows_named(&doc, "sets", KeyOf::PositionPlusOne, None, page).unwrap(),
            [(1, None), (2, None), (3, None)],
            "keys only"
        );
        assert!(
            rows_named(&doc, "members", KeyOf::Position, None, page).is_err(),
            "the root has no such list"
        );
    }

    #[test]
    fn item_and_costume_names() {
        let s = schema();
        let item = |key: u64, model: u64, name: &[u8]| {
            table(
                &s,
                6,
                vec![
                    ("key", number(BaseType::UShort, key)),
                    ("model", number(BaseType::UByte, model)),
                    ("name_text", text(name)),
                ],
            )
        };
        let items = vec![
            item((44 << 8) | 1, 1, b"Ring"),
            item((150 << 8) | 1, 1, b"Bunny Costume"),
            item((150 << 8) | 2, 2, b"Honeybee"),
            item((150 << 8) | 3, 0, b"No Model"),
            item((150 << 8) | 4, 1, b"Bunny Costume +10"),
        ];
        let doc = document(*b"ITEM", table(&s, 5, vec![("items", rows(items))]));
        let idx = name_index(&doc, rules_for(b"ITEM").unwrap(), CodePage::default()).unwrap();
        assert_eq!(idx[&Target::Item].len(), 5);
        assert_eq!(idx[&Target::Item][&((150 << 8) | 1)], "Bunny Costume");
        assert_eq!(
            costume_names(&doc, CodePage::default()),
            map(&[(1, "150:1 Bunny Costume"), (2, "150:2 Honeybee")]),
            "the first type-150 item with each model names it; other types never do"
        );
    }

    /// `read_rows` copies keys, stored names and integers in one pass; the names show as `name_index` shows them.
    #[test]
    fn rows_are_copied_in_one_pass_and_shown_later() {
        let s = schema();
        let items = vec![
            table(
                &s,
                6,
                vec![
                    ("key", number(BaseType::UShort, (150 << 8) | 1)),
                    ("model", number(BaseType::UByte, 1)),
                    ("name_text", text(b"Caf\xe9 Costume\0\xff")),
                ],
            ),
            table(&s, 6, vec![("key", number(BaseType::UShort, 257))]),
        ];
        let doc = document(*b"ITEM", table(&s, 5, vec![("items", rows(items))]));
        let page = CodePage::default();
        let label = rules_for(b"ITEM").unwrap().rows[0].label.unwrap();
        let rows = read_rows(&doc, "items", KeyOf::Field("key"), &[&label], &["model"]).unwrap();
        assert_eq!(
            (rows[0].key, rows[0].ints.as_slice()),
            ((150 << 8) | 1, &[1][..])
        );
        assert_eq!(
            rows[0].names[0].as_ref().unwrap().show(&label, page),
            "Café Costume",
            "code-page text stops at its NUL when shown"
        );
        assert_eq!(
            (rows[1].names[0].as_ref(), rows[1].ints.as_slice()),
            (None, &[0][..]),
            "an absent name and an absent integer (its default)"
        );
        assert_eq!(
            costume_names_of(&doc.schema, &rows, &label, page),
            costume_names(&doc, page)
        );
        assert_eq!(
            name_index(&doc, rules_for(b"ITEM").unwrap(), page).unwrap()[&Target::Item],
            map(&[((150 << 8) | 1, "Café Costume"), (257, "")])
        );
        assert!(
            read_rows(&doc, "items", KeyOf::Field("key"), &[], &["weight"]).is_err(),
            "an unknown field is an error"
        );
    }
}
