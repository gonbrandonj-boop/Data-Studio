//! What a quest is tied to ([`Session::quest_links`]), over a small NpcQuest.SData built in memory: NPCs that list
//! it and ones that do not, items that start it, quests before and after it, and numbers that name nothing.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::Session;
use crate::sdata::npc_quest::{NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use crate::sdata::{envelope, file};
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;

/// A merchant with the quests it starts and the ones it ends.
fn npc(id: u16, name: &str, starts: &[u16], ends: &[u16]) -> NpcRecord {
    let mut fixed = [0; 20];
    fixed[0] = 1;
    fixed[1..3].copy_from_slice(&id.to_le_bytes());
    NpcRecord {
        fixed,
        texts: [format!("{name}\0").into_bytes(), b"Hello\0".to_vec()],
        shop: vec![[1, 2]],
        gates: vec![],
        links: [starts.to_vec(), ends.to_vec()],
    }
}

/// What a quest names: the merchants that give and take it, the three quests of "Requires", and the quest each of
/// its first rewards opens.
struct Names {
    start: u16,
    end: u16,
    requires: [u16; 3],
    opens: &'static [u16],
}

fn quest(id: u16, n: &Names) -> QuestRecord {
    let mut fixed = [0; 87];
    for (at, npc) in [(51, n.start), (66, n.end)] {
        fixed[at] = 1;
        fixed[at + 1..at + 3].copy_from_slice(&npc.to_le_bytes());
    }
    // previous_quest_id, hg and vg (npc_quest.rs QUEST_SLOTS).
    for (at, id) in [21, 14, 16].into_iter().zip(n.requires) {
        fixed[at..at + 2].copy_from_slice(&id.to_le_bytes());
    }
    let result = |next: u16| {
        let mut fixed = [0; 33];
        fixed[31..33].copy_from_slice(&next.to_le_bytes());
        QuestResult {
            fixed,
            response: b"\0".to_vec(),
        }
    };
    let next = |i: usize| n.opens.get(i).copied().unwrap_or(0);
    QuestRecord {
        id,
        texts: [format!("Quest {id}\0").into_bytes(), b"\0".to_vec()],
        fixed,
        results: (0..6).map(|i| result(next(i))).collect(),
        npc_texts: vec![b"\0".to_vec(); 4],
    }
}

/// Four merchants and four quests. Quest 1 is given by Ann and taken by Bea, who both list it; Cleo lists it as a
/// start too, and so does item 5:7. Quest 2 requires quest 1, and its second reward opens quest 3. Quest 3 names
/// merchants 1:9 (no NPC) and Dora, who does not list it; it requires quests 1 and 40, and opens quest 77. Quest 4's
/// stored id is 9.
fn open() -> Session {
    let none = Names {
        start: 1,
        end: 2,
        requires: [0; 3],
        opens: &[],
    };
    let mut groups = vec![Vec::new(); 13];
    groups[0] = vec![
        npc(1, "Ann", &[1, 2, 4], &[]),
        npc(2, "Bea", &[], &[1, 2, 4]),
        npc(3, "Cleo", &[1], &[]),
        npc(4, "Dora", &[], &[]),
    ];
    let mut items = vec![<[Vec<u16>; 2]>::default(); 256 * 256];
    items[5 * 256 + 7] = [vec![1], vec![]];
    let quests = vec![
        quest(1, &none),
        quest(
            2,
            &Names {
                requires: [1, 0, 0],
                opens: &[0, 3],
                ..none
            },
        ),
        quest(
            3,
            &Names {
                start: 9,
                end: 4,
                requires: [0, 1, 40],
                opens: &[77],
            },
        ),
        quest(9, &none),
    ];
    let file = NpcQuestFile {
        groups,
        items,
        quests,
    };
    let bytes = envelope::seal(&file.write()).unwrap();
    let store = store().unwrap();
    let (table, _) = file::open(
        "NpcQuest.SData",
        &bytes,
        LAYOUT,
        &store,
        CodePage::default(),
    )
    .unwrap();
    Session::open(&table, &store, CodePage::default()).unwrap()
}

#[test]
fn a_quest_names_its_npcs_and_everything_that_lists_it() {
    let s = open();
    let q = s.quest_links(0).unwrap();
    assert_eq!((q.id, q.stored_id, q.quests), (1, 1, 4));
    let giver = q.start.npc.as_ref().unwrap();
    assert_eq!(
        (giver.number.as_str(), giver.name.as_deref()),
        ("1:1", Some("Ann"))
    );
    assert!(q.start.listed);
    // Cleo offers it too, and so does an item.
    let others: Vec<_> = q
        .start
        .others
        .iter()
        .map(|n| n.name.clone().unwrap())
        .collect();
    assert_eq!((others, q.start.others_found), (vec!["Cleo".to_owned()], 1));
    assert_eq!(
        (q.start.items.clone(), q.start.items_found),
        (vec![5 * 256 + 7], 1)
    );
    let taker = q.end.npc.as_ref().unwrap();
    assert_eq!((taker.number.as_str(), q.end.listed), ("1:2", true));
    assert_eq!(q.end.items_found, 0);
    assert!(q.end.others.is_empty() && q.end.items.is_empty());
    assert!(q.requires.is_empty() && q.unlocks.is_empty());
    // Quests 2 and 3 require it; none opens it.
    let by: Vec<_> = q.required_by.iter().map(|r| (r.id, r.row)).collect();
    assert_eq!(by, [(2, Some(1)), (3, Some(2))]);
    assert_eq!((q.required_by_found, q.unlocked_by_found), (2, 0));
}

#[test]
fn the_quests_before_and_after_are_named_by_their_place() {
    let s = open();
    let q = s.quest_links(1).unwrap();
    let requires: Vec<_> = (q.requires.iter())
        .map(|r| (r.slot, r.quest.id, r.quest.name.clone()))
        .collect();
    assert_eq!(requires, [(0, 1, Some("Quest 1".to_owned()))]);
    // The second reward opens quest 3: the reward is counted from 0.
    let unlocks: Vec<_> = (q.unlocks.iter())
        .map(|u| (u.reward, u.quest.id, u.quest.row))
        .collect();
    assert_eq!(unlocks, [(1, 3, Some(2))]);
    // Quest 3 is opened by quest 2.
    let after = s.quest_links(2).unwrap();
    let by: Vec<_> = after.unlocked_by.iter().map(|r| r.id).collect();
    assert_eq!((by, after.unlocked_by_found), (vec![2], 1));
}

#[test]
fn numbers_that_name_nothing_are_told_apart() {
    let s = open();
    let q = s.quest_links(2).unwrap();
    // No merchant 9: nobody gives it, and no list holds it.
    assert_eq!((q.start.kind, q.start.id), (1, 9));
    assert!(q.start.npc.is_none() && !q.start.listed && q.start.others.is_empty());
    // Dora is there, and does not list it.
    let taker = q.end.npc.as_ref().unwrap();
    assert_eq!((taker.name.as_deref(), q.end.listed), (Some("Dora"), false));
    // Quest 40 and quest 77 are not in the table: the slot and the reward say where they are named.
    let requires: Vec<_> = (q.requires.iter())
        .map(|r| (r.slot, r.quest.id, r.quest.row))
        .collect();
    assert_eq!(requires, [(1, 1, Some(0)), (2, 40, None)]);
    let unlocks: Vec<_> = (q.unlocks.iter())
        .map(|u| (u.reward, u.quest.id, u.quest.row, u.quest.name.clone()))
        .collect();
    assert_eq!(unlocks, [(0, 77, None, None)]);
}

#[test]
fn a_quest_is_found_by_its_place_whatever_id_it_stores() {
    let s = open();
    let q = s.quest_links(3).unwrap();
    assert_eq!((q.id, q.stored_id), (4, 9));
    // Ann and Bea list quest 4, the place: that is this quest.
    assert!(q.start.listed && q.end.listed);
}

#[test]
fn a_row_the_table_has_not_is_refused_and_reading_changes_nothing() {
    let s = open();
    let refused = s.quest_links(4).unwrap_err().to_string();
    assert!(refused.contains("no quest in row 4"), "{refused}");
    // Reading changes nothing.
    assert!(!s.dirty());
}
