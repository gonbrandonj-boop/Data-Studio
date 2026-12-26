//! A made-up old client's tables with references planted from a seed, and the list of what was planted: every
//! reference the tables hold, where it is, what it names and how it stands. The list is made as the tables are
//! written, not read back from them, so what the index finds can be held against it line for line. Nothing of a real
//! client is in it.

use std::collections::{HashMap, HashSet};

use studio_formats::fb::{BaseType, Scalar, Schema, Table, Value, Vector};
use studio_formats::tables::TableDocument;
use studio_formats::tables::labels::Target;
use studio_formats::tables::legacy_layout::{LAYOUT, schema, store};

use super::graph::{Node, Read, State};
use super::links::Place;

/// One reference written into a table.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Planted {
    pub table: &'static str,
    /// Its field, steps joined by `/`.
    pub path: String,
    /// The table or struct of the rule it is a reference by, and the rule's last field.
    pub rule: (&'static str, &'static str),
    /// The record whose row holds it, where rows of that list are records.
    pub holder: Option<Node>,
    pub to: Node,
    pub state: State,
}

pub(crate) struct Fixture {
    pub read: Vec<Read>,
    pub planted: Vec<Planted>,
    /// The rows there are, by what they are.
    pub rows: HashMap<Target, HashSet<u64>>,
}

pub(crate) const ITEMS: &str = r"Item\Item.SData";
pub(crate) const MONSTERS: &str = r"Monster\Monster.SData";
pub(crate) const SKILLS: &str = r"Character\Skill.SData";
pub(crate) const SETS: &str = r"Item\SetItem.SData";
pub(crate) const COSTUMES: &str = r"Item\DualLayerClothes.SData";
pub(crate) const MALL: &str = r"Item\Cash.SData";
pub(crate) const QUESTS: &str = r"NPC\NpcQuest.SData";
pub(crate) const SIGILS: &str = r"BinarySData\DBSigilData.SData";

/// The item types the made-up items are of: some of two digits, which an enchant material can name; 140 is a sigil's
/// item and 150 a costume.
const ITEM_TYPES: [u64; 7] = [10, 11, 25, 38, 44, 140, 150];
/// A sigil's item is of this type, its number the item's id.
const SIGIL_TYPE: u64 = 140;
/// A type no made-up item has.
const NO_SUCH_TYPE: u64 = 12;
const NPC_TYPES: [u64; 3] = [1, 2, 3];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    fn one_in(&mut self, n: u64) -> bool {
        self.below(n) == 0
    }
}

struct Maker {
    s: Schema,
    rng: Rng,
    scale: u64,
    planted: Vec<Planted>,
    rows: HashMap<Target, HashSet<u64>>,
}

impl Maker {
    fn object(&self, name: &str) -> usize {
        let is = |o: &studio_formats::fb::Object| o.short_name() == name;
        self.s.objects.iter().position(is).unwrap()
    }

    fn row(&self, object: &str) -> Table {
        let at = self.object(object);
        Table::new(at, self.s.objects[at].fields.len())
    }

    fn put(&self, table: &mut Table, field: &str, value: Value) {
        let at = self.s.objects[table.object].field_index(field).unwrap();
        table.fields[at] = Some(value);
    }

    fn n(&self, table: &mut Table, field: &str, n: u64) {
        let at = self.s.objects[table.object].field_index(field).unwrap();
        let base = self.s.objects[table.object].fields[at].ty.base;
        table.fields[at] = Some(Value::Scalar(Scalar::new(base, n)));
    }

    fn text(&self, table: &mut Table, field: &str, text: &str) {
        let at = self.s.objects[table.object].field_index(field).unwrap();
        let value = match self.s.objects[table.object].fields[at].ty.base {
            BaseType::String => Value::String(text.as_bytes().to_vec()),
            _ => Value::Vector(Vector::Scalars {
                base: BaseType::UByte,
                bytes: text.as_bytes().to_vec(),
            }),
        };
        table.fields[at] = Some(value);
    }

    fn structs(&self, object: &str, rows: &[Vec<(&str, u64)>]) -> Value {
        let at = self.object(object);
        let of = &self.s.objects[at];
        let mut bytes = vec![0u8; of.bytesize * rows.len()];
        for (i, row) in rows.iter().enumerate() {
            for (name, value) in row {
                let field = &of.fields[of.field_index(name).unwrap()];
                let size = field.ty.base.size();
                let start = i * of.bytesize + usize::from(field.offset);
                bytes[start..start + size].copy_from_slice(&value.to_le_bytes()[..size]);
            }
        }
        Value::Vector(Vector::Structs { object: at, bytes })
    }

    fn ids(list: &[u64]) -> Value {
        Value::Vector(Vector::Scalars {
            base: BaseType::UShort,
            bytes: list
                .iter()
                .flat_map(|&id| (id as u16).to_le_bytes())
                .collect(),
        })
    }

    /// A key of `target` to write: mostly a row there is, now and then one there is not, and sometimes none (0).
    fn pick(&mut self, target: Target) -> Option<u64> {
        if self.rng.one_in(10) {
            return None;
        }
        let n = self.scale;
        let missing = self.rng.one_in(8);
        let r = self.rng.next();
        let at = r % n;
        Some(match (target, missing) {
            (Target::Item, false) => {
                (ITEM_TYPES[(r >> 8) as usize % ITEM_TYPES.len()] << 8) | (at + 1)
            }
            (Target::Item, true) => (NO_SUCH_TYPE << 8) | (at + 1),
            (Target::Npc, false) => {
                (NPC_TYPES[(r >> 8) as usize % NPC_TYPES.len()] << 16) | (at + 1)
            }
            (Target::Npc, true) => (4 << 16) | (at + 1),
            // Monster 0 cannot be named: 0 is "none".
            (Target::Monster, false) => 1 + r % (3 * n - 1),
            (Target::Monster, true) => 3 * n + 7 + at,
            (Target::Quest, false) => 1 + r % (2 * n),
            (Target::Quest, true) => 2 * n + 10 + at,
            (Target::PlayerSkill | Target::Set | Target::Costume, false) => at + 1,
            (Target::PlayerSkill | Target::Set | Target::Costume, true) => n + 5 + at,
            (other, _) => unreachable!("{other:?} is not picked"),
        })
    }

    fn plant(
        &mut self,
        table: &'static str,
        path: String,
        rule: (&'static str, &'static str),
        holder: Option<Node>,
        to: Node,
    ) {
        let state = match to.0 {
            Target::Map => State::NamedOnly,
            target => match self.rows.get(&target).is_some_and(|r| r.contains(&to.1)) {
                true => State::Found,
                false => State::Missing,
            },
        };
        self.planted.push(Planted {
            table,
            path,
            rule,
            holder,
            to,
            state,
        });
    }

    fn there(&mut self, target: Target, keys: impl Iterator<Item = u64>) {
        self.rows.entry(target).or_default().extend(keys);
    }

    fn doc(&self, id: [u8; 4], root: Table) -> TableDocument {
        TableDocument::from_root(id, LAYOUT, &store().unwrap(), root).unwrap()
    }

    fn items(&mut self) -> TableDocument {
        let mut rows = Vec::new();
        for kind in ITEM_TYPES {
            for id in 1..=self.scale {
                let key = (kind << 8) | id;
                let at = rows.len();
                let holder = Some((Target::Item, key));
                let mut item = self.row("Item");
                self.n(&mut item, "key", key);
                self.text(&mut item, "name_text", &format!("Made-up item {kind}:{id}"));
                // The game reads the set's number from the record, at byte 80 of at least 98.
                let mut record = vec![0u8; 98];
                if let Some(set) = self.pick(Target::Set) {
                    record[80..82].copy_from_slice(&(set as u16).to_le_bytes());
                    let path = format!("items/{at}/fixed_record");
                    self.plant(
                        ITEMS,
                        path,
                        ("Item", "fixed_record"),
                        holder,
                        (Target::Set, set),
                    );
                }
                self.put(
                    &mut item,
                    "fixed_record",
                    Value::Vector(Vector::Scalars {
                        base: BaseType::UByte,
                        bytes: record,
                    }),
                );
                match kind {
                    // A costume's model is its row of the costume table.
                    150 => {
                        if let Some(model) = self.pick(Target::Costume) {
                            self.n(&mut item, "model", model);
                            let path = format!("items/{at}/model");
                            self.plant(
                                ITEMS,
                                path,
                                ("Item", "model"),
                                holder,
                                (Target::Costume, model),
                            );
                        }
                    }
                    _ => {
                        let model = self.rng.below(900);
                        self.n(&mut item, "model", model);
                    }
                }
                // An enchant material: five digits, two of type and three of id.
                if let Some(material) = self.pick(Target::Item).filter(|k| k >> 8 < 100) {
                    self.n(
                        &mut item,
                        "record20",
                        (material >> 8) * 1000 + (material & 255),
                    );
                    let path = format!("items/{at}/record20");
                    self.plant(
                        ITEMS,
                        path,
                        ("Item", "record20"),
                        holder,
                        (Target::Item, material),
                    );
                }
                rows.push(item);
            }
        }
        let mut root = self.row("ItemTable");
        self.put(&mut root, "items", Value::Vector(Vector::Tables(rows)));
        self.doc(*b"ITEM", root)
    }

    fn monsters(&self) -> TableDocument {
        let rows = (0..3 * self.scale).map(|n| {
            let mut monster = self.row("Monster");
            self.text(
                &mut monster,
                "display_name",
                &format!("Made-up monster {n}"),
            );
            monster
        });
        let rows = rows.collect();
        let mut root = self.row("MonsterTable");
        self.put(&mut root, "monsters", Value::Vector(Vector::Tables(rows)));
        self.doc(*b"MONS", root)
    }

    fn skills(&mut self) -> TableDocument {
        let mut groups = Vec::new();
        for id in 1..=self.scale {
            let mut levels = Vec::new();
            for level in 0..2 {
                let mut skill = self.row("Skill");
                self.text(
                    &mut skill,
                    "name",
                    &format!("Made-up skill {id} Lv{}", level + 1),
                );
                if let Some(before) = self.pick(Target::PlayerSkill) {
                    self.n(&mut skill, "previous_skill_id", before);
                    let path = format!("skills/{}/levels/{level}/previous_skill_id", id - 1);
                    let holder = Some((Target::PlayerSkill, id));
                    let rule = ("Skill", "previous_skill_id");
                    self.plant(SKILLS, path, rule, holder, (Target::PlayerSkill, before));
                }
                levels.push(skill);
            }
            let mut group = self.row("SkillGroup");
            self.n(&mut group, "id", id);
            self.put(&mut group, "levels", Value::Vector(Vector::Tables(levels)));
            groups.push(group);
        }
        let mut root = self.row("SkillTable");
        self.put(&mut root, "skills", Value::Vector(Vector::Tables(groups)));
        self.doc(*b"SKIL", root)
    }

    fn sets(&mut self) -> TableDocument {
        let mut rows = Vec::new();
        for id in 1..=self.scale {
            let mut members = Vec::new();
            for slot in 0..4 {
                let Some(item) = self.pick(Target::Item) else {
                    members.push(vec![("first", 0), ("second", 0)]);
                    continue;
                };
                members.push(vec![("first", item >> 8), ("second", item & 255)]);
                let path = format!("sets/{}/members/{slot}/second", id - 1);
                let holder = Some((Target::Set, id));
                self.plant(
                    SETS,
                    path,
                    ("Pair16", "second"),
                    holder,
                    (Target::Item, item),
                );
            }
            let mut set = self.row("SetItem");
            self.n(&mut set, "id", id);
            self.text(&mut set, "name", &format!("Made-up set {id}"));
            let members = self.structs("Pair16", &members);
            self.put(&mut set, "members", members);
            rows.push(set);
        }
        let mut root = self.row("SetItemTable");
        self.put(&mut root, "sets", Value::Vector(Vector::Tables(rows)));
        self.doc(*b"SETI", root)
    }

    fn costumes(&self) -> TableDocument {
        let rows = (1..=self.scale).map(|index| {
            let mut costume = self.row("DualLayerClothes");
            self.n(&mut costume, "index", index);
            costume
        });
        let rows = rows.collect();
        let mut root = self.row("DualLayerClothesTable");
        self.put(&mut root, "records", Value::Vector(Vector::Tables(rows)));
        self.doc(*b"DLCL", root)
    }

    fn mall(&mut self) -> TableDocument {
        let mut rows = Vec::new();
        for n in 0..self.scale {
            let mut items = Vec::new();
            for slot in 0..3 {
                let Some(item) = self.pick(Target::Item) else {
                    items.push(vec![("item_id", 0), ("count", 0)]);
                    continue;
                };
                items.push(vec![
                    ("item_id", (item >> 8) * 1000 + (item & 255)),
                    ("count", 1),
                ]);
                let path = format!("products/{n}/items/{slot}/item_id");
                self.plant(
                    MALL,
                    path,
                    ("CashItem", "item_id"),
                    None,
                    (Target::Item, item),
                );
            }
            let mut product = self.row("CashProduct");
            self.text(&mut product, "name", &format!("Made-up bundle {n}"));
            self.text(&mut product, "code", &format!("MB{n:05}"));
            let items = self.structs("CashItem", &items);
            self.put(&mut product, "items", items);
            rows.push(product);
        }
        let mut root = self.row("CashTable");
        self.put(&mut root, "products", Value::Vector(Vector::Tables(rows)));
        self.doc(*b"CASH", root)
    }

    fn sigils(&mut self) -> TableDocument {
        let mut rows = Vec::new();
        for at in 0..self.scale {
            // Mostly the item there is; now and then a number no item of the type has.
            let id = match self.rng.one_in(8) {
                true => self.scale + 3,
                false => at + 1,
            };
            let mut sigil = self.row("Sigil");
            self.n(&mut sigil, "sigil", id);
            let path = format!("records/{at}/sigil");
            let to = (Target::Item, (SIGIL_TYPE << 8) | id);
            self.plant(SIGILS, path, ("Sigil", "sigil"), None, to);
            rows.push(sigil);
        }
        let mut root = self.row("SigilTable");
        self.put(&mut root, "records", Value::Vector(Vector::Tables(rows)));
        self.doc(*b"SIGL", root)
    }

    /// A list of quest numbers at `path`, each planted; a 0 among them is no quest.
    fn quest_ids(
        &mut self,
        count: u64,
        path: &str,
        rule: (&'static str, &'static str),
        holder: Option<Node>,
    ) -> Value {
        let mut ids = Vec::new();
        for at in 0..count {
            let id = self.pick(Target::Quest).unwrap_or(0);
            ids.push(id);
            if id != 0 {
                self.plant(
                    QUESTS,
                    format!("{path}/{at}"),
                    rule,
                    holder,
                    (Target::Quest, id),
                );
            }
        }
        Self::ids(&ids)
    }

    /// A list of items a quest starts with, asks for or gives, at `path`, each planted.
    fn quest_items(&mut self, count: u64, path: &str, holder: Option<Node>) -> Value {
        let mut rows = Vec::new();
        for at in 0..count {
            let Some(item) = self.pick(Target::Item) else {
                rows.push(vec![("type", 0), ("type_id", 0), ("count", 0)]);
                continue;
            };
            rows.push(vec![
                ("type", item >> 8),
                ("type_id", item & 255),
                ("count", 1),
            ]);
            let path = format!("{path}/{at}/type_id");
            self.plant(
                QUESTS,
                path,
                ("QuestItem", "type_id"),
                holder,
                (Target::Item, item),
            );
        }
        self.structs("QuestItem", &rows)
    }

    fn npcs_and_quests(&mut self) -> TableDocument {
        let mut npcs = Vec::new();
        for kind in NPC_TYPES {
            for template in 1..=self.scale {
                let key = (kind << 16) | template;
                let at = npcs.len();
                let holder = Some((Target::Npc, key));
                let mut npc = self.row("Npc");
                self.n(&mut npc, "key", key);
                self.n(&mut npc, "type", kind);
                self.n(&mut npc, "template_id", template);
                self.text(&mut npc, "name", &format!("Made-up NPC {kind}:{template}"));
                let mut goods = Vec::new();
                for slot in 0..5 {
                    let Some(item) = self.pick(Target::Item) else {
                        goods.push(vec![("type", 0), ("type_id", 0)]);
                        continue;
                    };
                    goods.push(vec![("type", item >> 8), ("type_id", item & 255)]);
                    let path = format!("npcs/{at}/shop_items/{slot}/type_id");
                    self.plant(
                        QUESTS,
                        path,
                        ("ShopItem", "type_id"),
                        holder,
                        (Target::Item, item),
                    );
                }
                let goods = self.structs("ShopItem", &goods);
                self.put(&mut npc, "shop_items", goods);
                if self.rng.one_in(4) {
                    let map = self.rng.below(60);
                    let mut gate = self.row("Gate");
                    self.n(&mut gate, "map", map);
                    self.put(&mut npc, "gates", Value::Vector(Vector::Tables(vec![gate])));
                    let path = format!("npcs/{at}/gates/0/map");
                    self.plant(QUESTS, path, ("Gate", "map"), holder, (Target::Map, map));
                }
                let starts = format!("npcs/{at}/start_quests");
                let starts = self.quest_ids(2, &starts, ("Npc", "start_quests"), holder);
                self.put(&mut npc, "start_quests", starts);
                let ends = format!("npcs/{at}/end_quests");
                let ends = self.quest_ids(2, &ends, ("Npc", "end_quests"), holder);
                self.put(&mut npc, "end_quests", ends);
                npcs.push(npc);
            }
        }
        let mut links = Vec::new();
        for at in 0..self.scale {
            let mut link = self.row("ItemQuestLink");
            if let Some(item) = self.pick(Target::Item) {
                self.n(&mut link, "key", item);
                let path = format!("item_links/{at}/key");
                self.plant(
                    QUESTS,
                    path,
                    ("ItemQuestLink", "key"),
                    None,
                    (Target::Item, item),
                );
            }
            let starts = format!("item_links/{at}/start_quests");
            let starts = self.quest_ids(1, &starts, ("ItemQuestLink", "start_quests"), None);
            self.put(&mut link, "start_quests", starts);
            let ends = format!("item_links/{at}/end_quests");
            let ends = self.quest_ids(1, &ends, ("ItemQuestLink", "end_quests"), None);
            self.put(&mut link, "end_quests", ends);
            links.push(link);
        }
        let mut quests = Vec::new();
        for id in 1..=2 * self.scale {
            let at = id - 1;
            let holder = Some((Target::Quest, id));
            let mut quest = self.row("Quest");
            self.n(&mut quest, "id", id);
            self.text(&mut quest, "name", &format!("Made-up errand {id}"));
            for (kind, template, rule) in [
                (
                    "start_npc_type",
                    "start_npc_template_id",
                    ("Quest", "start_npc_template_id"),
                ),
                (
                    "end_npc_type",
                    "end_npc_template_id",
                    ("Quest", "end_npc_template_id"),
                ),
            ] {
                if let Some(npc) = self.pick(Target::Npc) {
                    self.n(&mut quest, kind, npc >> 16);
                    self.n(&mut quest, template, npc & 0xFFFF);
                    let path = format!("quests/{at}/{template}");
                    self.plant(QUESTS, path, rule, holder, (Target::Npc, npc));
                }
            }
            if let Some(item) = self.pick(Target::Item) {
                self.n(&mut quest, "start_item_type", item >> 8);
                self.n(&mut quest, "start_item_type_id", item & 255);
                let path = format!("quests/{at}/start_item_type_id");
                let rule = ("Quest", "start_item_type_id");
                self.plant(QUESTS, path, rule, holder, (Target::Item, item));
            }
            let given = self.quest_items(2, &format!("quests/{at}/start_items"), holder);
            self.put(&mut quest, "start_items", given);
            let asked = self.quest_items(2, &format!("quests/{at}/required_items"), holder);
            self.put(&mut quest, "required_items", asked);
            if let Some(before) = self.pick(Target::Quest) {
                self.n(&mut quest, "previous_quest_id", before);
                let path = format!("quests/{at}/previous_quest_id");
                let rule = ("Quest", "previous_quest_id");
                self.plant(QUESTS, path, rule, holder, (Target::Quest, before));
            }
            for (field, rule) in [
                ("required_mob_id1", ("Quest", "required_mob_id1")),
                ("required_mob_id2", ("Quest", "required_mob_id2")),
            ] {
                if let Some(monster) = self.pick(Target::Monster) {
                    self.n(&mut quest, field, monster);
                    let path = format!("quests/{at}/{field}");
                    self.plant(QUESTS, path, rule, holder, (Target::Monster, monster));
                }
            }
            let mut results = Vec::new();
            for result in 0..2 {
                let mut row = self.row("QuestResult");
                let path = format!("quests/{at}/results/{result}/reward_items");
                let rewards = self.quest_items(2, &path, holder);
                self.put(&mut row, "reward_items", rewards);
                if let Some(next) = self.pick(Target::Quest) {
                    self.n(&mut row, "next_quest_id", next);
                    let path = format!("quests/{at}/results/{result}/next_quest_id");
                    let rule = ("QuestResult", "next_quest_id");
                    self.plant(QUESTS, path, rule, holder, (Target::Quest, next));
                }
                results.push(row);
            }
            self.put(
                &mut quest,
                "results",
                Value::Vector(Vector::Tables(results)),
            );
            quests.push(quest);
        }
        let mut root = self.row("NpcQuestTable");
        self.put(&mut root, "npcs", Value::Vector(Vector::Tables(npcs)));
        self.put(
            &mut root,
            "item_links",
            Value::Vector(Vector::Tables(links)),
        );
        self.put(&mut root, "quests", Value::Vector(Vector::Tables(quests)));
        self.doc(*b"NPCQ", root)
    }
}

/// The made-up client of `seed`, with `scale` rows of each kind's smallest list (an item type's items, a type's
/// NPCs, the sets, the skills…): the same tables and the same list for the same two numbers.
pub(crate) fn fixture(seed: u64, scale: u64) -> Fixture {
    assert!((2..=250).contains(&scale), "an id is a byte and 0 is none");
    let mut m = Maker {
        s: schema().unwrap(),
        rng: Rng(seed | 1),
        scale,
        planted: Vec::new(),
        rows: HashMap::new(),
    };
    let n = scale;
    // The rows there are, before any reference is written: a reference's state is known as it is planted.
    m.there(
        Target::Item,
        ITEM_TYPES
            .into_iter()
            .flat_map(|t| (1..=n).map(move |id| (t << 8) | id)),
    );
    m.there(Target::Monster, 0..3 * n);
    m.there(
        Target::Npc,
        NPC_TYPES
            .into_iter()
            .flat_map(|t| (1..=n).map(move |id| (t << 16) | id)),
    );
    m.there(Target::Quest, 1..=2 * n);
    m.there(Target::PlayerSkill, 1..=n);
    m.there(Target::Set, 1..=n);
    m.there(Target::Costume, 1..=n);
    let docs = [
        (ITEMS, m.items()),
        (MONSTERS, m.monsters()),
        (SKILLS, m.skills()),
        (SETS, m.sets()),
        (COSTUMES, m.costumes()),
        (MALL, m.mall()),
        (QUESTS, m.npcs_and_quests()),
        (SIGILS, m.sigils()),
    ];
    let read = docs.into_iter().enumerate().map(|(entry, (title, doc))| {
        let place = Place {
            title: title.to_owned(),
            entry,
            ..Place::default()
        };
        (place, Ok(doc))
    });
    Fixture {
        read: read.collect(),
        planted: m.planted,
        rows: m.rows,
    }
}
