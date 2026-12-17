//! A new NPC joins the group of its kind (NPCQ `npcs`), and the NPC and skill lists show the values inside their rows:
//! an NPC's quest, goods and destination counts and names, a skill's level 1. Built in memory through the legacy
//! layout, as the public edition opens NpcQuest.SData and Skill.SData.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::npc_quest::{Gate, NpcQuestFile, NpcRecord};
use crate::sdata::skill::{LEVELS, SkillFile, SkillRecord, TAIL};
use crate::sdata::{envelope, file};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;
use crate::tables::{GridView, LayoutStore, Session, Step};

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn npc(group: u8, id: u16, name: &str) -> NpcRecord {
    let mut fixed = [0; 20];
    fixed[0] = group;
    fixed[1..3].copy_from_slice(&id.to_le_bytes());
    fixed[4] = 42; // the model
    let gate = |label: &str| Gate {
        fixed: [0; 18],
        label: format!("{label}\0").into_bytes(),
    };
    NpcRecord {
        fixed,
        texts: [format!("{name}\0").into_bytes(), b"Hello\0".to_vec()],
        shop: if group == 1 {
            vec![[1, 2], [3, 4]]
        } else {
            vec![]
        },
        gates: if group == 2 {
            vec![gate("Arktuis Vill"), gate("Apulune"), gate("")]
        } else {
            vec![]
        },
        links: if group == 3 {
            [vec![32, 168, 1226], vec![31, 32, 168, 1225]]
        } else {
            [vec![], vec![]]
        },
    }
}

/// Two merchants, a gate keeper, a blacksmith (group 3) and an NPC of group 13; no quests.
fn npc_file() -> Vec<u8> {
    let mut groups = vec![Vec::new(); 13];
    groups[0] = vec![npc(1, 1, "Erina"), npc(1, 2, "Sonya")];
    groups[1].push(npc(2, 1, "Geneaa"));
    groups[2].push(npc(3, 1, "Duke"));
    groups[12].push(npc(13, 1, "Last"));
    let file = NpcQuestFile {
        groups,
        items: vec![Default::default(); 256 * 256],
        quests: vec![],
    };
    envelope::seal(&file.write()).unwrap()
}

fn open(name: &str, bytes: &[u8]) -> (Session, file::SDataFormat, LayoutStore) {
    let store = store().unwrap();
    let (table, format) = file::open(name, bytes, LAYOUT, &store, CodePage::default()).unwrap();
    let session = Session::open(&table, &store, CodePage::default()).unwrap();
    (session, format, store)
}

fn all(s: &Session, list: &[Step]) -> GridView {
    s.view(list, 0, 1000, "", None, None).unwrap()
}

/// A cell of row `row` by its column's key.
fn cell(v: &GridView, row: usize, key: &str) -> (String, bool) {
    let at = v
        .columns
        .iter()
        .position(|c| c.key == key)
        .unwrap_or_else(|| panic!("no column {key}"));
    let c = &v.rows[row].cells[at];
    (c.text.clone(), c.editable)
}

fn key_of(v: &GridView, row: usize) -> u64 {
    cell(v, row, "key").0.parse().unwrap()
}

#[test]
fn a_new_npc_of_a_kind_joins_that_group_with_its_type_and_type_id() {
    let bytes = npc_file();
    let (mut s, format, store) = open("NpcQuest.SData", &bytes);
    let npcs = [f("npcs")];
    // A merchant: group 1 has places 1 and 2, so the new one is 1:3, right after them.
    let at = s.insert_like(&npcs, None, Some(1 << 16), &[]).unwrap();
    assert_eq!(at, 2);
    let v = all(&s, &npcs);
    assert_eq!(key_of(&v, at), 1 << 16 | 3);
    assert_eq!(cell(&v, at, "type").0, "1");
    assert_eq!(cell(&v, at, "template_id").0, "3");
    // A gate keeper gets its three destinations, empty.
    let gate = s.insert_like(&npcs, None, Some(2 << 16), &[]).unwrap();
    let v = all(&s, &npcs);
    assert_eq!(key_of(&v, gate), 2 << 16 | 2);
    assert_eq!(cell(&v, gate, "gates").0, "[3]");
    // Goods for the new merchant: a slot, then its item; the file takes it.
    let shop = [f("npcs"), Step::Index(at), f("shop_items")];
    let slot = s.insert_row(&shop, None, None).unwrap();
    s.set(&[&shop[..], &[Step::Index(slot), f("type")]].concat(), "7")
        .unwrap();
    s.set(
        &[&shop[..], &[Step::Index(slot), f("type_id")]].concat(),
        "9",
    )
    .unwrap();
    let saved = format
        .write(&s.doc, &bytes, &store, &mut Vec::new())
        .unwrap();
    let back = NpcQuestFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    let merchant = &back.groups[0][2];
    assert_eq!(&merchant.fixed[..3], &[1, 3, 0]);
    assert_eq!(merchant.shop, vec![[7, 9]]);
    assert_eq!(back.groups[1][1].gates.len(), 3);
}

#[test]
fn a_new_npc_with_no_kind_given_joins_the_group_of_the_row_before_it() {
    let bytes = npc_file();
    let (mut s, format, store) = open("NpcQuest.SData", &bytes);
    let npcs = [f("npcs")];
    // After Duke (row 3, group 3), not at the end of group 13.
    let at = s.insert_like(&npcs, Some(4), None, &[]).unwrap();
    let v = all(&s, &npcs);
    assert_eq!(key_of(&v, at), 3 << 16 | 2);
    assert_eq!(cell(&v, at, "type").0, "3");
    assert_eq!(cell(&v, at, "template_id").0, "2");
    assert_eq!(cell(&v, at, "gates").0, "[0]");
    format
        .write(&s.doc, &bytes, &store, &mut Vec::new())
        .unwrap();
}

#[test]
fn a_kind_out_of_the_thirteen_groups_is_refused() {
    let (mut s, _, _) = open("NpcQuest.SData", &npc_file());
    let npcs = [f("npcs")];
    for like in [0, 14 << 16] {
        assert!(
            s.insert_like(&npcs, None, Some(like), &[]).is_err(),
            "{like}"
        );
    }
    assert_eq!(all(&s, &npcs).count, 5);
}

#[test]
fn the_npc_list_shows_quest_goods_and_destination_counts_and_names_read_only() {
    let (s, _, _) = open("NpcQuest.SData", &npc_file());
    let v = all(&s, &[f("npcs")]);
    let (merchant, gate, smith) = (0, 2, 3);
    assert_eq!(
        cell(&v, merchant, "shop_items_count"),
        ("2".to_owned(), false)
    );
    assert_eq!(
        cell(&v, smith, "start_quests_count"),
        ("3".to_owned(), false)
    );
    assert_eq!(cell(&v, smith, "end_quests_count"), ("4".to_owned(), false));
    assert_eq!(cell(&v, smith, "start_quests").0, "32 168 1226");
    assert_eq!(
        cell(&v, gate, "gates[0].label"),
        ("Arktuis Vill".to_owned(), false)
    );
    assert_eq!(cell(&v, gate, "gates[1].label").0, "Apulune");
    assert_eq!(cell(&v, gate, "gates[2].label").0, "");
    // A row without gates shows nothing there.
    assert_eq!(cell(&v, merchant, "gates[0].label").0, "");
    // The stored type and id stay their own editable columns.
    assert_eq!(cell(&v, smith, "type"), ("3".to_owned(), true));
    assert_eq!(cell(&v, smith, "template_id"), ("1".to_owned(), true));
    // Sorted and filtered by them like any column.
    let sorted = s
        .view(
            &[f("npcs")],
            0,
            10,
            "",
            Some(("end_quests_count", true)),
            None,
        )
        .unwrap();
    assert_eq!(sorted.rows[0].index, smith);
    let found = s
        .view(
            &[f("npcs")],
            0,
            10,
            "gates[0].label=\"Arktuis Vill\"",
            None,
            None,
        )
        .unwrap();
    assert_eq!(
        found.rows.iter().map(|r| r.index).collect::<Vec<_>>(),
        [gate]
    );
}

/// Skill 1 (Strength Training: Type 4, icon 1, a Fighter and Ranger skill) and skill 2 (Chakra: Type 82, icon 128),
/// level 1's values as the real Episode 6 Skill.SData has them.
fn skill_file() -> Vec<u8> {
    let level = |name: &str, desc: &str, icon: u8, detail: u8, jobs: [u8; 6]| {
        let mut tail = [0; TAIL];
        tail[0] = 1;
        tail[1] = icon;
        tail[12..18].copy_from_slice(&jobs);
        tail[23] = detail;
        tail[53] = 9; // the previous skill
        SkillRecord {
            name: format!("{name}\0").into_bytes(),
            description: format!("{desc}\0").into_bytes(),
            tail,
        }
    };
    let skill = |name: &str, desc: &str, icon, detail, jobs| {
        (0..LEVELS)
            .map(|_| level(name, desc, icon, detail, jobs))
            .collect()
    };
    let file = SkillFile {
        skills: vec![
            skill("Strength Training", "Attack +10", 1, 4, [1, 0, 1, 0, 0, 0]),
            skill("Chakra", "Attack +50", 128, 82, [1; 6]),
        ],
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn the_skill_list_shows_level_one_values_as_read_only_columns() {
    let bytes = skill_file();
    let (s, format, store) = open("Skill.SData", &bytes);
    let v = all(&s, &[f("skills")]);
    assert_eq!(
        cell(&v, 0, "levels[0].type_detail"),
        ("4".to_owned(), false)
    );
    assert_eq!(cell(&v, 1, "levels[0].type_detail").0, "82");
    assert_eq!(cell(&v, 1, "levels[0].icon").0, "128");
    assert_eq!(cell(&v, 0, "levels[0].animation_selector").0, "0");
    assert_eq!(cell(&v, 0, "levels[0].job_flags").0, "1 0 1 0 0 0");
    assert_eq!(cell(&v, 0, "levels[0].previous_skill_id").0, "9");
    assert_eq!(cell(&v, 0, "levels[0].description").0, "Attack +10");
    // The level's own id and number are the row's: not repeated.
    assert!(
        v.columns
            .iter()
            .all(|c| c.key != "levels[0].id" && c.key != "levels[0].level")
    );
    let found = s
        .view(
            &[f("skills")],
            0,
            10,
            "levels[0].type_detail=82",
            None,
            None,
        )
        .unwrap();
    assert_eq!(found.rows.iter().map(|r| r.index).collect::<Vec<_>>(), [1]);
    // Shown, not written: an unedited save is the file itself.
    assert_eq!(
        format
            .write(&s.doc, &bytes, &store, &mut Vec::new())
            .unwrap(),
        bytes
    );
}

#[test]
fn an_npc_s_quest_ids_are_added_and_removed_in_its_record_and_the_file_takes_them() {
    let bytes = npc_file();
    let (mut s, format, store) = open("NpcQuest.SData", &bytes);
    let smith = 3;
    let starts = [f("npcs"), Step::Index(smith), f("start_quests")];
    // The record editor's Add: a value at the end, then typed; its remove: one value, the others move up.
    let at = s.insert_row(&starts, None, None).unwrap();
    assert_eq!(at, 3);
    s.set(&[&starts[..], &[Step::Index(at)]].concat(), "500")
        .unwrap();
    s.remove_rows(&starts, &[0]).unwrap();
    let saved = format
        .write(&s.doc, &bytes, &store, &mut Vec::new())
        .unwrap();
    let back = NpcQuestFile::parse(&envelope::open(&saved).unwrap()).unwrap();
    let smith = back.groups[2].iter().find(|n| n.fixed[0] == 3).unwrap();
    assert_eq!(smith.links[0], vec![168, 1226, 500]);
    assert_eq!(
        smith.links[1],
        vec![31, 32, 168, 1225],
        "the other list is left alone"
    );
}
