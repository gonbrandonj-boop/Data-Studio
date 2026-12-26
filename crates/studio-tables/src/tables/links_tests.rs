//! Links that lead nowhere ([`super`]), in tables of the built-in layout.

use super::*;
use crate::fb::{BaseType, Scalar};
use crate::tables::labels::Label;
use crate::tables::legacy_layout::{LAYOUT, schema, store};
use crate::tables::rules_for;

/// Rows 1 to 9 of each target it has, all named "x".
struct Names(&'static [Target]);

impl LabelSource for Names {
    fn label(&self, target: Target, key: u64) -> Option<Label> {
        let row = match target {
            Target::Item => key.checked_sub(1 << 8)?,
            Target::Npc => key.checked_sub(1 << 16)?,
            _ => key,
        };
        (1..10).contains(&row).then(|| Label {
            name: "x".to_owned(),
            server: None,
            note: None,
        })
    }

    fn covers(&self, target: Target) -> bool {
        self.0.contains(&target)
    }
}

const ALL: &[Target] = &[
    Target::Item,
    Target::Npc,
    Target::Quest,
    Target::Monster,
    Target::PlayerSkill,
    Target::Map,
];

enum V {
    N(u64),
    Ids(&'static [u16]),
    Pairs(&'static [(u8, u8)]),
    Rows(Vec<Table>),
}

fn row(object: &str, values: Vec<(&str, V)>) -> Table {
    let s = schema().unwrap();
    let find = |name: &str| {
        let is = |o: &crate::fb::Object| o.short_name() == name;
        s.objects.iter().position(is).unwrap()
    };
    let at = find(object);
    let mut out = Table::new(at, s.objects[at].fields.len());
    for (name, value) in values {
        let i = s.objects[at].field_index(name).unwrap();
        let base = s.objects[at].fields[i].ty.base;
        out.fields[i] = Some(match value {
            V::N(n) => Value::Scalar(Scalar::new(base, n)),
            V::Ids(ids) => Value::Vector(Vector::Scalars {
                base: BaseType::UShort,
                bytes: ids.iter().flat_map(|id| id.to_le_bytes()).collect(),
            }),
            V::Pairs(pairs) => Value::Vector(Vector::Structs {
                object: find("ShopItem"),
                bytes: pairs.iter().flat_map(|&(t, id)| [t, id]).collect(),
            }),
            V::Rows(rows) => Value::Vector(Vector::Tables(rows)),
        });
    }
    out
}

fn look(id: [u8; 4], root: Table, names: &Names) -> (TableDocument, Links) {
    let doc = TableDocument::from_root(id, LAYOUT, &store().unwrap(), root).unwrap();
    let found = links(&doc, rules_for(&id).unwrap(), names, &|| false).unwrap();
    (doc, found.unwrap())
}

/// One NPC and two quests; `npc` is the second quest's start, `mob` its monster, `before` the quest before it.
fn quests(
    shop: &'static [(u8, u8)],
    starts: &'static [u16],
    npc: u64,
    mob: u64,
    before: u64,
) -> Table {
    let seller = row(
        "Npc",
        vec![
            ("key", V::N((1 << 16) | 1)),
            ("shop_items", V::Pairs(shop)),
            ("start_quests", V::Ids(starts)),
        ],
    );
    let second = row(
        "Quest",
        vec![
            ("id", V::N(2)),
            ("start_npc_type", V::N(npc >> 16)),
            ("start_npc_template_id", V::N(npc & 0xFFFF)),
            ("required_mob_id1", V::N(mob)),
            ("previous_quest_id", V::N(before)),
        ],
    );
    let first = row("Quest", vec![("id", V::N(1))]);
    row(
        "NpcQuestTable",
        vec![
            ("npcs", V::Rows(vec![seller])),
            ("quests", V::Rows(vec![first, second])),
        ],
    )
}

fn places(found: &Links) -> Vec<(String, Target)> {
    let step = |s: &Step| match s {
        Step::Index(i) => i.to_string(),
        Step::Field(f) => f.clone(),
    };
    let path = |b: &Broken| b.path.iter().map(step).collect::<Vec<_>>().join("/");
    let mut out: Vec<_> = found.broken.iter().map(|b| (path(b), b.target)).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn at(path: &str, target: Target) -> (String, Target) {
    (path.to_owned(), target)
}

#[test]
fn one_broken_link_of_each_kind_is_found_at_its_place() {
    let root = quests(&[(1, 5), (1, 200)], &[1, 77], (1 << 16) | 50, 60, 40);
    let (doc, found) = look(*b"NPCQ", root, &Names(ALL));
    assert_eq!(
        places(&found),
        [
            at("npcs/0/shop_items/1/type_id", Target::Item),
            at("npcs/0/start_quests/1", Target::Quest),
            at("quests/1/previous_quest_id", Target::Quest),
            at("quests/1/required_mob_id1", Target::Monster),
            at("quests/1/start_npc_template_id", Target::Npc),
        ]
    );
    let item = found.broken.iter().find(|b| b.target == Target::Item);
    assert_eq!(item.unwrap().why, "no item has key 456 (1, 200)");
    assert_eq!(found.checked, 7);
    let rules = rules_for(b"NPCQ").unwrap();
    assert_eq!(row_key(&doc, rules, "npcs", 0).as_deref(), Some("65537"));

    let skill = row(
        "Skill",
        vec![("id", V::N(1)), ("previous_skill_id", V::N(33))],
    );
    let group = row("SkillGroup", vec![("levels", V::Rows(vec![skill]))]);
    let root = row("SkillTable", vec![("skills", V::Rows(vec![group]))]);
    let (_, found) = look(*b"SKIL", root, &Names(ALL));
    assert_eq!(
        places(&found),
        [at(
            "skills/0/levels/0/previous_skill_id",
            Target::PlayerSkill
        )]
    );
}

#[test]
fn values_for_none_and_links_that_find_their_row_are_not_listed() {
    // An item of type 0, NPC (7, 0) and quest 9999 are the data's "none"; 0 is empty.
    let root = quests(&[(0, 0), (0, 86), (1, 5)], &[0, 1], 7 << 16, 0, 9999);
    let (_, found) = look(*b"NPCQ", root, &Names(ALL));
    assert_eq!((places(&found), found.checked), (Vec::new(), 2));

    let root = quests(&[(1, 5)], &[2], (1 << 16) | 1, 3, 1);
    let (_, found) = look(*b"NPCQ", root, &Names(ALL));
    assert_eq!((places(&found), found.checked), (Vec::new(), 5));
}

#[test]
fn a_link_to_a_table_that_is_not_there_is_not_checked_and_never_broken() {
    let root = quests(&[(1, 200)], &[77], (1 << 16) | 50, 60, 0);
    let (_, found) = look(*b"NPCQ", root, &Names(&[Target::Quest]));
    assert_eq!(places(&found), [at("npcs/0/start_quests/0", Target::Quest)]);
    let missing = [Target::Item, Target::Npc, Target::Monster].map(|t| (t, 1));
    assert_eq!(found.not_checked, HashMap::from(missing));
}

#[test]
fn the_places_that_name_one_row_are_found_and_no_other() {
    // The merchant sells item 1:5 twice and 1:6 once; quest 2 starts at NPC (1, 1).
    let root = quests(
        &[(1, 5), (0, 0), (1, 6), (1, 5)],
        &[1, 2],
        (1 << 16) | 1,
        0,
        1,
    );
    let doc = TableDocument::from_root(*b"NPCQ", LAYOUT, &store().unwrap(), root).unwrap();
    let rules = rules_for(b"NPCQ").unwrap();
    let step = |s: &Step| match s {
        Step::Index(i) => i.to_string(),
        Step::Field(f) => f.clone(),
    };
    let of = |target, key| -> Vec<String> {
        let found = users(&doc, rules, target, key, &|| false).unwrap().unwrap();
        let text = |p: &Path| p.iter().map(step).collect::<Vec<_>>().join("/");
        found.iter().map(text).collect()
    };
    assert_eq!(
        of(Target::Item, (1 << 8) | 5),
        ["npcs/0/shop_items/0/type_id", "npcs/0/shop_items/3/type_id"]
    );
    assert_eq!(
        of(Target::Item, (1 << 8) | 6),
        ["npcs/0/shop_items/2/type_id"]
    );
    assert_eq!(of(Target::Item, (1 << 8) | 7), Vec::<String>::new());
    // The empty slot is no item, whatever is asked for.
    assert_eq!(of(Target::Item, 0), Vec::<String>::new());
    assert_eq!(
        of(Target::Quest, 1),
        ["npcs/0/start_quests/0", "quests/1/previous_quest_id"]
    );
    assert_eq!(
        of(Target::Npc, (1 << 16) | 1),
        ["quests/1/start_npc_template_id"]
    );
    assert!(
        users(&doc, rules, Target::Item, 261, &|| true)
            .unwrap()
            .is_none()
    );
}

#[test]
fn it_stops_when_asked() {
    let root = quests(&[(1, 200)], &[77], 0, 0, 0);
    let doc = TableDocument::from_root(*b"NPCQ", LAYOUT, &store().unwrap(), root).unwrap();
    let rules = rules_for(b"NPCQ").unwrap();
    let stopped = links(&doc, rules, &Names(ALL), &|| true).unwrap();
    assert!(stopped.is_none());
}

/// Every reference of a table is listed once, with the row it names, and what [`users`] finds of one row is exactly
/// the listed references to it.
#[test]
fn every_reference_is_listed_with_the_row_it_names() {
    // The merchant sells 1:5 twice and 1:6; one slot is empty and one holds the data's "no item" (0, 86).
    let root = quests(
        &[(1, 5), (0, 0), (1, 6), (1, 5), (0, 86)],
        &[1, 2],
        (1 << 16) | 1,
        7,
        9999,
    );
    let doc = TableDocument::from_root(*b"NPCQ", LAYOUT, &store().unwrap(), root).unwrap();
    let rules = rules_for(b"NPCQ").unwrap();
    let found = edges(&doc, rules, &|| false).unwrap().unwrap();
    let step = |s: &Step| match s {
        Step::Index(i) => i.to_string(),
        Step::Field(f) => f.clone(),
    };
    let text = |p: &Path| p.iter().map(step).collect::<Vec<_>>().join("/");
    let listed: Vec<_> = (found.iter())
        .map(|e| (text(&e.path), e.target, e.key))
        .collect();
    assert_eq!(
        listed,
        [
            ("npcs/0/start_quests/0".to_owned(), Target::Quest, 1),
            ("npcs/0/start_quests/1".to_owned(), Target::Quest, 2),
            ("npcs/0/shop_items/0/type_id".to_owned(), Target::Item, 261),
            ("npcs/0/shop_items/2/type_id".to_owned(), Target::Item, 262),
            ("npcs/0/shop_items/3/type_id".to_owned(), Target::Item, 261),
            (
                "quests/1/start_npc_template_id".to_owned(),
                Target::Npc,
                (1 << 16) | 1
            ),
            ("quests/1/required_mob_id1".to_owned(), Target::Monster, 7),
        ],
        "the empty slot, item (0, 86) and quest 9999 are no references"
    );
    // The reverse lookup of each row named is the listed references to it, no more and no fewer.
    for (target, key) in [
        (Target::Item, 261),
        (Target::Item, 262),
        (Target::Quest, 1),
        (Target::Quest, 2),
        (Target::Npc, (1 << 16) | 1),
        (Target::Monster, 7),
    ] {
        let by_users = users(&doc, rules, target, key, &|| false).unwrap().unwrap();
        let by_edges: Vec<Path> = (found.iter())
            .filter(|e| (e.target, e.key) == (target, key))
            .map(|e| e.path.clone())
            .collect();
        assert_eq!(by_users, by_edges, "{target:?} {key}");
    }
    assert!(edges(&doc, rules, &|| true).unwrap().is_none());
}
