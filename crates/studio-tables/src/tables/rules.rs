//! The client's rules for each root the editor may change, ported from its decoders
//! and the C++ structs they fill. A saved file must pass the same
//! checks the game applies, so every rule here cites the line that enforces it.
//!
//! Anything without a rule is treated conservatively: a vector keeps its length (only its elements change) and a
//! `string` is UTF-8 text. Roots without rules are decoded read-only.

use serde::Serialize;

use super::labels::{Formula, KeyOf, LabelRule, RefRule, Target};

/// How a field may be edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "len", rename_all = "camelCase")]
pub enum FieldKind {
    /// `string`: UTF-8 text the decoder checks (`Wide`, `MB_ERR_INVALID_CHARS`); any length.
    Utf8Text,
    /// `[ubyte]` client code-page text, copied verbatim; any length.
    CodePageText,
    /// A vector whose length the decoder requires (`Fill<N>`, or a size check against a `std::array`).
    Fixed(usize),
    /// A vector of any length.
    Variable,
    /// Raw bytes kept as they are; any length is accepted by the decoder.
    Opaque,
    /// A value shown only; the rule's note says where it is changed.
    Locked,
    /// A number from 0 to this, the most its reader keeps.
    UpTo(usize),
    /// A percent from 0 to 100 with up to 4 decimals.
    Percent,
    /// A whole number that holds the bits of a float from 0 to this; it is shown and typed as that float.
    FloatBits(usize),
}

/// How rows of the main list are identified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "by", rename_all = "camelCase")]
pub enum Identity {
    /// A key field the decoder requires to be unique (`std::map` emplace). The client's encoder writes rows in
    /// ascending key order, so the editor saves them in that order.
    UniqueKey { field: &'static str },
    /// An id field looked up first-match in file order; duplicates are accepted but later ones are unreachable.
    FirstMatchId { field: &'static str },
    /// An id field whose last match in file order counts; duplicates are accepted but earlier ones are unreachable.
    LastMatchId { field: &'static str },
    /// The row's position is its id; other data refers to rows by position, so rows are added at the end and only
    /// the last row may be removed.
    Position,
    /// Found by position, and the row's id field must equal its 1-based position (`id - 1` is the index the client
    /// looks at); a row whose id does not match is unreachable. Rows are added at the end with the next id.
    IdIsPosition { field: &'static str },
    /// Found by a text field (code-page bytes), first match in file order; duplicates and empty values are never
    /// found. The order of rows carries no other meaning.
    FirstMatchText { field: &'static str },
    /// Found by these fields together, which must be unique (the server's tables).
    Together { fields: &'static [&'static str] },
    /// Rows are referred to by their position from outside the file (a world's portals by the server's request index,
    /// its named boxes by label files): their count and order are locked. Values inside a row may change; rows are
    /// never inserted, removed or moved.
    Locked,
    /// Found by nothing: any row may be added or removed, so a row number means nothing outside the open document.
    Free,
    /// Neither the rows nor their values may change here; `why` says it (the list's field is [`FieldKind::Locked`]).
    ShownOnly { why: &'static str },
}

/// Values a row's nested list must repeat (a skill group's 15 levels each hold the group's id and their own level).
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InnerIds {
    /// The nested list of tables.
    pub list: &'static str,
    /// Field of each nested row that holds the row's id (its 1-based position).
    pub id: &'static str,
    /// Field of each nested row that holds its own 1-based position.
    pub level: &'static str,
    /// A fixed value for the first nested row instead of 1 (NPC skills: level 100).
    pub first_level: Option<u64>,
}

/// The main row list of a root.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowRule {
    /// Field of the root table holding the rows.
    pub field: &'static str,
    pub identity: Identity,
    /// What refers to these rows, for the editor's warnings.
    pub referenced_by: &'static str,
    /// Ids the rows' nested list repeats, set on new and duplicated rows and checked by validation.
    pub inner: Option<InnerIds>,
    /// Where each row's own name is (its row name in the grid), for lists whose rows have one.
    pub label: Option<LabelRule>,
    /// The entity these rows are and how a row is keyed, when ids elsewhere name them
    /// ([`super::labels::name_index`]). Two lists may name the same entity (MNPL and MONS, NPCQ and NACT).
    pub names: Option<(Target, KeyOf)>,
}

/// A field rule: `object` is the table or struct's short name.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldRule {
    pub object: &'static str,
    pub field: &'static str,
    pub kind: FieldKind,
    /// A note shown with the column (what the value means, or what else reads it).
    pub note: &'static str,
}

/// Everything the editor knows about one schema id.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RootRules {
    pub schema_id: &'static str,
    pub rows: &'static [RowRule],
    pub fields: &'static [FieldRule],
    /// Fields that hold the id of another entity, with the client's key formula.
    pub refs: &'static [RefRule],
    /// Creation orders of the client's hand-written encoder for this root, so new rows encode to exactly the bytes
    /// the client writes (tables it builds with `MakeX` follow declared order and need none).
    #[serde(skip)]
    pub recipes: crate::fb::Recipes<'static>,
    /// Root-level notes shown above the table.
    pub notes: &'static [&'static str],
    /// Checks of the whole document beyond field shapes and row identities (the client's decoder and loader rules
    /// for the root), run by [`super::Session::validate`]: an `error` blocks saving. The second argument is the entry
    /// name the document was opened from ([`super::Session::entry_name`]), when known.
    #[serde(skip)]
    pub semantic: Option<SemanticCheck>,
}

/// A root's whole-document check ([`RootRules::semantic`]): the document and the entry name it was opened from.
pub type SemanticCheck = fn(&super::TableDocument, Option<&str>) -> Vec<super::Issue>;

impl RootRules {
    pub fn field(&self, object: &str, field: &str) -> Option<&FieldRule> {
        self.fields
            .iter()
            .find(|r| r.object == object && r.field == field)
    }
}

pub(super) const fn f(
    object: &'static str,
    field: &'static str,
    kind: FieldKind,
    note: &'static str,
) -> FieldRule {
    FieldRule {
        object,
        field,
        kind,
        note,
    }
}

pub(super) const fn r(
    object: &'static str,
    fields: &'static [&'static str],
    target: Target,
    formula: Formula,
) -> RefRule {
    RefRule {
        object,
        fields,
        target,
        formula,
    }
}

/// A row name read from `path`, kept whole.
pub(super) const fn name_at(path: &'static [&'static str]) -> Option<LabelRule> {
    Some(LabelRule {
        path,
        strip_suffix: None,
    })
}

use crate::fb::Make::{Child, Elements};
use FieldKind::{CodePageText, Fixed, Locked, Opaque, Utf8Text, Variable};

/// Episode 8's monster colour, the built-in layout's own fields after the client's `Monster`: shown, and kept
/// as Monster.SData has it.
const COLOUR: &str = "Episode 8's colour, kept as Monster.SData has it: a 36-byte file keeps each monster's, a 31-byte \
                      file holds none";
/// The rules for every editable root.
pub const ROOTS: &[RootRules] = &[
    RootRules {
        schema_id: "ITEM",
        rows: &[RowRule {
            field: "items",
            identity: Identity::UniqueKey { field: "key" },
            referenced_by: "item ids everywhere: key = (type << 8) | id",
            inner: None,
            // The tooltip's name; `name` is its UTF-8 copy for chat lines.
            label: name_at(&["name_text"]),
            names: Some((Target::Item, KeyOf::Field("key"))),
        }],
        refs: &[
            r("Item", &["fixed_record"], Target::Set, Formula::SetIdAt(80)),
            r(
                "Item",
                &["key", "model"],
                Target::Costume,
                Formula::CostumeModel,
            ),
            r("Item", &["record20"], Target::Item, Formula::MaterialId),
        ],
        fields: &[
            f("ItemTable", "items", Variable, ""),
            f("Item", "name", Utf8Text, ""),
            f("Item", "jobs", Fixed(6), ""),
            f("Item", "restore", Fixed(3), "HP, SP, MP"),
            f(
                "Item",
                "name_text",
                CodePageText,
                "the name the tooltip shows",
            ),
            f("Item", "description", CodePageText, ""),
            f(
                "Item",
                "fixed_record",
                Opaque,
                "the 134-byte EP6.4 record; the tooltip, mounts and wings read these bytes, not the columns, so keep them in step",
            ),
        ],
        semantic: None,
        recipes: &[],
        notes: &[
            "A row removed here comes back if the pack still holds Item\\item.SData: the client merges its rows in.",
            "On the world path ItemAddOptionData.xml overwrites record_a8 for the keys it lists: its CriticalHitDamage column, which the tooltip shows as critical damage in percent.",
        ],
    },
    RootRules {
        schema_id: "MONS",
        rows: &[RowRule {
            field: "monsters",
            identity: Identity::Position,
            referenced_by: "the monster id is the row number (MNPL, maps, FunctionalPetSize.xml, the server)",
            inner: None,
            // Combat lines and quest objectives.
            label: name_at(&["display_name"]),
            names: Some((Target::Monster, KeyOf::Position)),
        }],
        refs: &[],
        fields: &[
            f("MonsterTable", "monsters", Variable, ""),
            f(
                "Monster",
                "display_name",
                Utf8Text,
                "the nameplate table (MNPL) overrides the shown name",
            ),
            f("Monster", "colortype", Locked, COLOUR),
            f("Monster", "colorhue", Locked, COLOUR),
            f("Monster", "colorsaturation", Locked, COLOUR),
            f("Monster", "colorlight", Locked, COLOUR),
        ],
        semantic: None,
        recipes: &[],
        notes: &[
            "HP, AI, the attack skills, Obelisk and the quest item are columns of an old client's table only: the studio's own table has no place for them, and the client reads the HP only from the legacy file.",
            "model must be below the Monster.MON catalog size or the monster fails to load.",
        ],
    },
    RootRules {
        schema_id: "CASH",
        rows: &[RowRule {
            field: "products",
            identity: Identity::FirstMatchText { field: "code" },
            referenced_by: "the product code (packets 0x2602/0x2603, FindCashProduct); categories are rebuilt from product order at every load",
            inner: None,
            // A row name only: products are found by code, never by an id.
            label: name_at(&["name"]),
            names: None,
        }],
        refs: &[r(
            "CashItem",
            &["item_id"],
            Target::Item,
            Formula::CashItemId,
        )],
        fields: &[
            f("CashTable", "products", Variable, ""),
            f("CashProduct", "name", CodePageText, ""),
            f(
                "CashProduct",
                "code",
                CodePageText,
                "sent in packets 0x2602/0x2603; at most 21 bytes can match",
            ),
            f("CashProduct", "text90", CodePageText, ""),
            f(
                "CashProduct",
                "items",
                Fixed(24),
                "item id = type * 1000 + type id",
            ),
        ],
        semantic: None,
        recipes: &[],
        notes: &["category 99 hides a product; 0 and values from 0x80000000 are not listed."],
    },
    RootRules {
        schema_id: "SETI",
        rows: &[RowRule {
            field: "sets",
            identity: Identity::FirstMatchId { field: "id" },
            referenced_by: "an item's set id",
            inner: None,
            label: name_at(&["name"]),
            names: Some((Target::Set, KeyOf::Field("id"))),
        }],
        refs: &[r(
            "Pair16",
            &["first", "second"],
            Target::Item,
            Formula::ItemPair,
        )],
        fields: &[
            f("SetItemTable", "sets", Variable, ""),
            f("SetItem", "name", CodePageText, ""),
            f(
                "SetItem",
                "members",
                Fixed(13),
                "(item type, type id) pairs",
            ),
            f("SetItem", "bonuses", Fixed(13), ""),
            f(
                "SetBonus",
                "text",
                CodePageText,
                "read only when present is true",
            ),
        ],
        semantic: None,
        recipes: &[(
            "SetItem",
            &[
                Elements("bonuses"),
                Child("name"),
                Child("members"),
                Child("bonuses"),
            ],
        )],
        notes: &[],
    },
    // The lists of the built-in layout; a game's own layout keeps the file as `bytes`.
    RootRules {
        schema_id: "GILD",
        rows: &[
            RowRule {
                field: "services",
                identity: Identity::Locked,
                referenced_by: "the file has 36 of them, each read by its place",
                inner: None,
                label: None,
                names: None,
            },
            RowRule {
                field: "npcs",
                identity: Identity::Locked,
                referenced_by: "the file has 24 of them, each read by its place",
                inner: None,
                label: None,
                names: None,
            },
            RowRule {
                field: "prices",
                identity: Identity::Locked,
                referenced_by: "the file has these three numbers once",
                inner: None,
                label: None,
                names: None,
            },
        ],
        fields: &[
            f(
                "GuildHouseTable",
                "bytes",
                Opaque,
                "the legacy GuildHouse.SData bytes (648 for a full table); the game reads them field by field and keeps built-in values past the end",
            ),
            f(
                "GuildHouseTable",
                "rest",
                Opaque,
                "the bytes after a full file's 648, or the whole of a shorter file, kept as they are",
            ),
            f(
                "GuildHousePrices",
                "unknown",
                FieldKind::UpTo(0xFFFF_FFFF),
                "the file's first number; what reads it is not known",
            ),
            f(
                "GuildHouseService",
                "text",
                FieldKind::UpTo(0xFFFF),
                "the number of the line of the client's messages that names the service",
            ),
            f(
                "GuildHouseService",
                "kind",
                FieldKind::UpTo(255),
                "the NPC type the service is of: 1 a merchant, 2 a gate keeper",
            ),
            f(
                "GuildHouseNpc",
                "npc",
                FieldKind::UpTo(0xFFFF_FFFF),
                "an NPC's id; the server's GuildHouse.ini names the same NPCs for each faction",
            ),
        ],
        refs: &[],
        semantic: None,
        recipes: &[],
        notes: &[
            "The fields are as the public Parsec library reads the file; the game's own reader was not read for their names. A file shorter than 648 bytes is kept as its bytes.",
        ],
    },
    RootRules {
        schema_id: "SKIL",
        rows: &[
            RowRule {
                field: "skills",
                identity: Identity::IdIsPosition { field: "id" },
                referenced_by: "skill ids: FindSkill looks only at group id - 1",
                inner: Some(InnerIds {
                    list: "levels",
                    id: "id",
                    level: "level",
                    first_level: None,
                }),
                // Names live on each level ("X Lv1" .. "X Lv8"); the group is named after its first.
                label: Some(LabelRule {
                    path: &["levels", "0", "name"],
                    strip_suffix: Some(" Lv1"),
                }),
                names: Some((Target::PlayerSkill, KeyOf::PositionPlusOne)),
            },
            RowRule {
                field: "npc_skills",
                identity: Identity::IdIsPosition { field: "id" },
                referenced_by: "monster skill ids: FindSkill looks only at group id - 1",
                inner: Some(InnerIds {
                    list: "levels",
                    id: "id",
                    level: "level",
                    first_level: Some(100),
                }),
                // Only level 0 is used.
                label: name_at(&["levels", "0", "name"]),
                names: Some((Target::NpcSkill, KeyOf::PositionPlusOne)),
            },
        ],
        refs: &[r(
            "Skill",
            &["previous_skill_id"],
            Target::PlayerSkill,
            Formula::PlayerSkillId,
        )],
        fields: &[
            f("SkillTable", "skills", Variable, ""),
            f("SkillTable", "npc_skills", Variable, ""),
            f(
                "SkillGroup",
                "levels",
                Fixed(15),
                "the 15 levels of the skill",
            ),
            f("Skill", "name", CodePageText, ""),
            f("Skill", "description", CodePageText, ""),
            f("Skill", "job_flags", Fixed(6), ""),
            f("Skill", "weapon_eligibility", Fixed(16), ""),
            f(
                "Skill",
                "ability_types",
                Fixed(10),
                "pairs with ability_values by position",
            ),
            f("Skill", "ability_values", Fixed(10), ""),
        ],
        semantic: None,
        recipes: &[],
        notes: &[
            "The server-side numbers (damage, heal, defence, HP limit) are columns of an old client's table only: in the studio's own table they are deprecated and not shown.",
        ],
    },
    RootRules {
        schema_id: "KILL",
        rows: &[],
        fields: &[
            f("KillStatusTable", "countries", Fixed(2), "0 light, 1 fury"),
            f(
                "KillStatusCountry",
                "levels",
                Variable,
                "position is the slot; keep slot 0 as the zero level and blessing values ascending",
            ),
            f("KillStatusLevel", "bonuses", Fixed(28), ""),
        ],
        refs: &[],
        semantic: None,
        recipes: &[],
        notes: &[
            "Each country needs at least one level: the client reads the last level's blessing as the full blessing.",
        ],
    },
    RootRules {
        schema_id: "DLCL",
        rows: &[RowRule {
            field: "records",
            identity: Identity::FirstMatchId { field: "index" },
            referenced_by: "an item's model (the costume in equipment slot 15)",
            inner: None,
            // No names of their own: costumes are named after their items (labels::costume_names).
            label: None,
            names: None,
        }],
        refs: &[],
        fields: &[
            f("DualLayerClothesTable", "records", Variable, ""),
            f(
                "DualLayerClothes",
                "parts",
                Fixed(6),
                "upper, hands, lower, feet, face, head",
            ),
        ],
        semantic: None,
        recipes: &[],
        notes: &[],
    },
    RootRules {
        schema_id: "TRMD",
        rows: &[RowRule {
            field: "records",
            // The client's loop stops at the first match.
            identity: Identity::FirstMatchId { field: "id" },
            referenced_by: "a character's transformation",
            inner: None,
            label: None,
            names: None,
        }],
        refs: &[],
        fields: &[
            f("TransformModelTable", "records", Variable, ""),
            f(
                "TransformModel",
                "parts",
                Fixed(6),
                // The client of 2026: 0x140074CC0 turns each of the six 0s into "no row".
                "upper, hands, lower, feet, face, head: rows of the lists of whoever is transformed; 0 draws no part",
            ),
        ],
        semantic: None,
        recipes: &[],
        notes: &[],
    },
    RootRules {
        schema_id: "TRWP",
        rows: &[RowRule {
            field: "records",
            identity: Identity::LastMatchId { field: "type" },
            referenced_by: "the item type of a transformed character's weapon",
            inner: None,
            label: None,
            names: None,
        }],
        refs: &[],
        fields: &[f(
            "TransformWeaponModelTable",
            "records",
            Variable,
            "weapon: the Alliance of Light's model; weapon1: the Union of Fury's",
        )],
        semantic: None,
        recipes: &[],
        notes: &[],
    },
    super::ep8_sigils::SIGILS,
    super::ep8_sigils::SIGIL_EFFECTS,
    super::ep8_sigils::WEAPON_SKINS,
    // No table of its own: an Episode 8 table the studio has no form for, by the columns its file names
    // (`sdata/ep8_own.rs`). What a column means, and by which one the game finds a row, the file does not say.
    RootRules {
        schema_id: "COLS",
        rows: &[RowRule {
            field: "records",
            identity: Identity::Free,
            referenced_by: "whatever the game reads this table for: the file does not say",
            inner: None,
            label: None,
            names: None,
        }],
        refs: &[],
        fields: &[f("ColumnsTable", "records", Variable, "")],
        semantic: None,
        recipes: &[],
        notes: &[
            "The studio has no form for this table: it is shown by the columns its own file names. A cell is a whole \
             number, as the file holds it, and nothing else is checked: what a column means, which values the game \
             takes, and by which column it finds a row, the file does not say.",
        ],
    },
    // Not the client's: the studio's own table for Npc\PriestTalk.SData, in the built-in layout only.
    RootRules {
        schema_id: "PRST",
        rows: &[RowRule {
            field: "entries",
            identity: Identity::Locked,
            referenced_by: "they are the file's entries, section by section, as the file has them",
            inner: None,
            label: None,
            names: None,
        }],
        refs: &[],
        fields: &[
            f(
                "PriestTalk",
                "section",
                Locked,
                "the section the entry is in, as the file has it",
            ),
            f(
                "PriestTalk",
                "light_text",
                Utf8Text,
                "the Alliance of Light's priest; written in the chosen code page (the file's is Korean, 949)",
            ),
            f(
                "PriestTalk",
                "fury_text",
                Utf8Text,
                "the Union of Fury's priest; written in the chosen code page (the file's is Korean, 949)",
            ),
        ],
        semantic: None,
        recipes: &[],
        notes: &[
            "The studio's own table: no client reads PriestTalk.SData. Texts and values change; sections and rows stay as the file has them.",
        ],
    },
    // Not the client's either: the old server's monsters as shStudio keeps them, in the built-in layout only.
    RootRules {
        schema_id: "MONX",
        rows: &[RowRule {
            field: "monsters",
            identity: Identity::FirstMatchId { field: "mobid" },
            referenced_by: "MobID, which the server's maps, drops and quests go by",
            inner: None,
            label: name_at(&["mobname"]),
            names: None,
        }],
        refs: &[
            r(
                "MonsterEx",
                &["attacktype1"],
                Target::NpcSkill,
                Formula::NpcSkillId,
            ),
            r(
                "MonsterEx",
                &["attacktype2"],
                Target::NpcSkill,
                Formula::NpcSkillId,
            ),
            r(
                "MonsterEx",
                &["attacktype3"],
                Target::NpcSkill,
                Formula::NpcSkillId,
            ),
        ],
        fields: &[
            f("MonsterExTable", "monsters", Variable, ""),
            f(
                "MonsterEx",
                "mobname",
                Utf8Text,
                "written in the chosen code page",
            ),
            f(
                "MonsterEx",
                "image",
                FieldKind::UpTo(0xFFFF),
                "the client's model number; not in the server's database",
            ),
            f(
                "MonsterEx",
                "unused",
                Locked,
                "two bytes behind the model number, kept as the file has them: what they mean is not known",
            ),
        ],
        semantic: Some(crate::sdata::monster_ex::checks::check),
        recipes: &[],
        notes: &[
            "The old server's monsters and their drops, as shStudio keeps them in monsterEx.SData. No client reads this file: the server takes the values from its database, by the script.",
        ],
    },
    RootRules {
        schema_id: "NPCQ",
        rows: &[
            RowRule {
                field: "npcs",
                identity: Identity::UniqueKey { field: "key" },
                referenced_by: "NPC key = (type << 16) | template id",
                inner: None,
                // The decoder keys NPCs by the stored key, which FindNpc looks up as
                // NpcKey(type, template id).
                label: name_at(&["name"]),
                names: Some((Target::Npc, KeyOf::Field("key"))),
            },
            RowRule {
                field: "item_links",
                identity: Identity::UniqueKey { field: "key" },
                referenced_by: "item key = (type << 8) | type id",
                inner: None,
                label: None,
                names: None,
            },
            RowRule {
                field: "quests",
                identity: Identity::IdIsPosition { field: "id" },
                referenced_by: "quest ids: FindQuest resolves id N to row N - 1; next_quest_id is compared with id",
                inner: None,
                // FindQuest ignores the stored id.
                label: name_at(&["name"]),
                names: Some((Target::Quest, KeyOf::PositionPlusOne)),
            },
        ],
        // Not references: the client does not read QuestResult.need_item_id, and need_mob_id picks the counter of
        // required_mob_id1 (1) or required_mob_id2 (other non-zero).
        refs: &[
            r(
                "ShopItem",
                &["type", "type_id"],
                Target::Item,
                Formula::ItemPair,
            ),
            r("Npc", &["start_quests"], Target::Quest, Formula::QuestId),
            r("Npc", &["end_quests"], Target::Quest, Formula::QuestId),
            r("ItemQuestLink", &["key"], Target::Item, Formula::ItemKey),
            r(
                "ItemQuestLink",
                &["start_quests"],
                Target::Quest,
                Formula::QuestId,
            ),
            r(
                "ItemQuestLink",
                &["end_quests"],
                Target::Quest,
                Formula::QuestId,
            ),
            r(
                "Quest",
                &["start_npc_type", "start_npc_template_id"],
                Target::Npc,
                Formula::NpcPair,
            ),
            r(
                "Quest",
                &["end_npc_type", "end_npc_template_id"],
                Target::Npc,
                Formula::NpcPair,
            ),
            r(
                "Quest",
                &["start_item_type", "start_item_type_id"],
                Target::Item,
                Formula::ItemPair,
            ),
            r(
                "QuestItem",
                &["type", "type_id"],
                Target::Item,
                Formula::ItemPair,
            ),
            r(
                "Quest",
                &["previous_quest_id"],
                Target::Quest,
                Formula::QuestId,
            ),
            r(
                "QuestResult",
                &["next_quest_id"],
                Target::Quest,
                Formula::QuestId,
            ),
            r(
                "Quest",
                &["required_mob_id1"],
                Target::Monster,
                Formula::MonsterRow,
            ),
            r(
                "Quest",
                &["required_mob_id2"],
                Target::Monster,
                Formula::MonsterRow,
            ),
            // The client only loads a gatekeeper destination's map (it shows the label and sends the slot; the server
            // moves the player): the field is the map id of GateDestination.map.
            r("Gate", &["map"], Target::Map, Formula::MapId),
        ],
        fields: &[
            f("NpcQuestTable", "npcs", Variable, ""),
            f("NpcQuestTable", "item_links", Variable, ""),
            f("NpcQuestTable", "quests", Variable, ""),
            f(
                "NpcQuestTable",
                "partial_reason",
                CodePageText,
                "a decoder diagnostic; normally empty",
            ),
            f("Npc", "name", Utf8Text, ""),
            f("Npc", "greeting", Utf8Text, ""),
            f(
                "Npc",
                "shop_items",
                Variable,
                "position is identity: the buy request sends the index, so keep empty slots in place",
            ),
            f("Npc", "gates", Variable, "gatekeepers have 3"),
            f("Npc", "start_quests", Variable, "quest ids"),
            f("Npc", "end_quests", Variable, "quest ids"),
            f(
                "Gate",
                "label",
                Utf8Text,
                "an empty label disables the destination",
            ),
            f("ItemQuestLink", "start_quests", Variable, "quest ids"),
            f("ItemQuestLink", "end_quests", Variable, "quest ids"),
            f("Quest", "name", Utf8Text, ""),
            f("Quest", "description", Utf8Text, ""),
            f("Quest", "job_allowed", Fixed(6), ""),
            f("Quest", "party_flags", Fixed(7), ""),
            f("Quest", "start_items", Fixed(3), ""),
            f("Quest", "required_items", Fixed(3), ""),
            f("Quest", "results", Fixed(6), "result slot i is meaningful"),
            f("Quest", "npc_texts", Fixed(4), ""),
            f("QuestResult", "reward_items", Fixed(3), ""),
            f("QuestResult", "response", Utf8Text, ""),
        ],
        semantic: None,
        recipes: &[
            (
                "NpcQuestTable",
                &[
                    Elements("npcs"),
                    Elements("item_links"),
                    Elements("quests"),
                    Child("npcs"),
                    Child("item_links"),
                    Child("quests"),
                    Child("partial_reason"),
                ],
            ),
            (
                "Npc",
                &[
                    Elements("gates"),
                    Child("name"),
                    Child("greeting"),
                    Child("shop_items"),
                    Child("gates"),
                    Child("start_quests"),
                    Child("end_quests"),
                ],
            ),
            // MakeItemQuestLink(fbb, key, CreateVector(start), CreateVector(end)): MSVC evaluates call arguments right
            // to left, so the end list is created first.
            (
                "ItemQuestLink",
                &[Child("end_quests"), Child("start_quests")],
            ),
            (
                "Quest",
                &[
                    Elements("results"),
                    Elements("npc_texts"),
                    Child("name"),
                    Child("description"),
                    Child("job_allowed"),
                    Child("party_flags"),
                    Child("start_items"),
                    Child("required_items"),
                    Child("results"),
                    Child("npc_texts"),
                ],
            ),
        ],
        notes: &[
            "NPC names, models and movement also live in the NPC actor table (NACT); the client does not check that the two agree.",
        ],
    },
];

/// The rules for a schema id, if the editor may change that root.
pub fn rules_for(schema_id: &[u8; 4]) -> Option<&'static RootRules> {
    let mut rules = ROOTS
        .iter()
        .chain(super::characters::CHAR_ROOTS)
        .chain(super::server_map::map_rules());
    rules.find(|r| r.schema_id.as_bytes() == schema_id)
}

/// Episode 4's and 5's own skill and quest files (`sdata/skill_old.rs`, `sdata/npc_quest_old.rs`): the old
/// client's count of a skill's levels or a quest's results, put before the studio's own so [`RootRules::field`]
/// finds it first.
const OLD_FORMS: [(&[u8; 4], FieldRule); 3] = [
    (
        b"SKIL",
        f(
            "SkillGroup",
            "levels",
            Fixed(3),
            "the 3 levels of a skill in Episode 4's Skill.SData and NpcSkill.SData, as the old client reads them",
        ),
    ),
    (
        b"SKIL",
        f(
            "SkillGroup",
            "levels",
            Fixed(9),
            "the 9 levels of a skill in Episode 5's Skill.SData and NpcSkill.SData, as the old client reads them",
        ),
    ),
    (
        b"NPCQ",
        f(
            "Quest",
            "results",
            Fixed(3),
            "the 3 results of a quest in Episode 4's and 5's NpcQuest.SData, as the old client reads them",
        ),
    ),
];

/// Shown above a table in an old form ([`OLD_FORMS`]).
const OLD_NOTE: &str = "An Episode 4 or 5 file: its skills hold 3 or 9 levels and its quests 3 results, as the old \
                        client reads them. It is saved back to its own file only: the studio's own format has 15 levels and \
                        6 results.";

/// The rules of the old form of `schema_id` whose skills hold `len` levels, or whose quests hold `len` results
/// ([`OLD_FORMS`]); `None` for any other. Only a table opened from such a file takes them
/// (`sdata::file::SDataFormat::old_rules`): everything else keeps the studio's own ([`rules_for`]).
pub fn old_form(schema_id: &[u8; 4], len: usize) -> Option<&'static RootRules> {
    static FORMS: std::sync::LazyLock<Vec<RootRules>> = std::sync::LazyLock::new(|| {
        let form = |(id, rule): &(&[u8; 4], FieldRule)| {
            let base = rules_for(id)?;
            let fields = std::iter::once(*rule).chain(base.fields.iter().copied());
            let notes = std::iter::once(OLD_NOTE).chain(base.notes.iter().copied());
            // Made once and kept, like the rules beside them.
            Some(RootRules {
                fields: fields.collect::<Vec<_>>().leak(),
                notes: notes.collect::<Vec<_>>().leak(),
                ..*base
            })
        };
        OLD_FORMS.iter().filter_map(form).collect()
    });
    let old = |r: &&RootRules| r.fields.first().is_some_and(|f| f.kind == Fixed(len));
    FORMS
        .iter()
        .find(|r| r.schema_id.as_bytes() == schema_id && old(r))
}
