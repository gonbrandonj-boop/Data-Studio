//! A change of NPC numbers over the tables that point at them: the NPC action table, the quests, the server's and the client's maps.
//! Open ones change together and one Undo takes all of it back; closed ones are named and stay as they are.
#![allow(clippy::unwrap_used)]

use std::sync::atomic::AtomicBool;

use studio_formats::sdata::envelope;
use studio_formats::sdata::npc_quest::{NpcQuestFile, NpcRecord, QuestRecord, QuestResult};

use crate::checks::links::{NpcFix, check_client};
use crate::commands::legacy_open::open;
use crate::legacy::route::tests::{client_of, state};
use studio_formats::tables::session::NpcWrong;

/// NpcQuest.SData with three merchants, whose records say the numbers `ids`; the one quest is merchant 3's.
fn sdata(ids: [u16; 3]) -> Vec<u8> {
    let npc = |id: u16| {
        let mut fixed = [0; 20];
        fixed[0] = 1;
        fixed[1..3].copy_from_slice(&id.to_le_bytes());
        NpcRecord {
            fixed,
            texts: [b"N\0".to_vec(), b"\0".to_vec()],
            shop: vec![],
            gates: vec![],
            links: [vec![], vec![]],
        }
    };
    let mut fixed = [0; 87];
    (fixed[51], fixed[52]) = (1, 3);
    fixed[66] = 7;
    let result = QuestResult {
        fixed: [0; 33],
        response: b"\0".to_vec(),
    };
    let quest = QuestRecord {
        id: 1,
        texts: [b"Q\0".to_vec(), b"\0".to_vec()],
        fixed,
        results: vec![result; 6],
        npc_texts: vec![b"\0".to_vec(); 4],
    };
    let mut groups = vec![Vec::new(); 13];
    groups[0] = ids.into_iter().map(npc).collect();
    let file = NpcQuestFile {
        groups,
        items: vec![Default::default(); 256 * 256],
        quests: vec![quest],
    };
    envelope::seal(&file.write()).unwrap()
}

#[test]
fn check_links_finds_a_wrong_number_in_an_old_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let folders = [("NPC", vec![("NpcQuest.SData", sdata([1, 7, 3]))])];
    let sah = client_of(&dir.path().join("EP6"), &folders);
    let id = open(&state, &sah).unwrap().id;
    let check = check_client(&state, id, &AtomicBool::new(false), &mut |_, _| {});
    let check = check.unwrap().unwrap();
    let npcs: Vec<_> = check.broken.iter().filter_map(|b| b.npc.clone()).collect();
    assert_eq!(
        npcs,
        [NpcFix {
            kind: 1,
            wrong: NpcWrong::Mismatch
        }],
        "{:?}",
        check.broken
    );
    assert_eq!(check.npc_numbers, 1);
}
