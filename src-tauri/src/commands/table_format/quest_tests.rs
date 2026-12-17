//! Quests opened from the disk in another episode's form. Episode 6's NpcQuest.SData is offered
//! Episode 8's files (its name is their body's) and is written over a folder of Episode 8's seven files as new files,
//! never into a client; that pair opened again lists the other five languages going back to Episode 6, which comes back
//! byte for byte; Episode 4's 3-result file changes by Save a copy only.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::npc_quest::{NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use studio_formats::sdata::{Kind, envelope, episode};

use super::db_tests::new_files;
use super::switch::{How, format_menu, switch_format};
use super::{FormatTo, change_format, format_targets, format_undo};
use crate::commands::table_files::open_file;
use crate::state::AppState;

const LANGUAGES: [&str; 6] = ["BRAZIL", "FRANCE", "GERMANY", "ITALY", "SPAIN", "USA"];

/// Episode 6's quests in the envelope: a merchant, and quests 1 and 2 of 6 results, the first rewarding item 3:4.
fn ep6() -> Vec<u8> {
    let mut groups = vec![Vec::new(); 13];
    groups[0].push(NpcRecord {
        fixed: std::array::from_fn(|i| u8::from(i < 2)),
        texts: [b"Ann".to_vec(), b"Hello.".to_vec()],
        shop: Vec::new(),
        gates: Vec::new(),
        links: Default::default(),
    });
    let quest = |id: u16, name: &str| QuestRecord {
        id,
        texts: [name.as_bytes().to_vec(), b"Go there.".to_vec()],
        fixed: std::array::from_fn(|i| (i % 7) as u8),
        results: (0..6)
            .map(|r| QuestResult {
                fixed: std::array::from_fn(|i| match (r, i) {
                    (0, 22) => 3,
                    (0, 23) => 4,
                    (0, 24) => 1,
                    (0, 14) => 50,
                    _ => 0,
                }),
                response: if r == 0 {
                    b"Done.".to_vec()
                } else {
                    Vec::new()
                },
            })
            .collect(),
        npc_texts: vec![b"Talk.".to_vec(); 4],
    };
    let file = NpcQuestFile {
        groups,
        items: vec![Default::default(); 256 * 256],
        quests: vec![quest(1, "First"), quest(2, "Second")],
    };
    envelope::seal(&file.write()).unwrap()
}

/// Episode 8's seven quest files in `dir`, with no NPC and no quest.
fn ep8(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let body = vec![0; 4 * (13 + 2 * 256 * 256 + 1)];
    std::fs::write(dir.join("NpcQuest.SData"), envelope::seal(&body).unwrap()).unwrap();
    for language in LANGUAGES {
        let name = format!("NpcQuestTrans_{language}.SData");
        std::fs::write(dir.join(name), vec![0; 4 * 14]).unwrap();
    }
}

fn ids(state: &AppState, table: u64) -> Vec<&'static str> {
    let targets = format_targets(state, table).unwrap().targets;
    targets.iter().map(|t| t.id).collect()
}

fn menu(state: &AppState, table: u64) -> Vec<(&'static str, bool, How)> {
    let items = format_menu(state, table).unwrap().items;
    items.iter().map(|i| (i.id, i.current, i.how)).collect()
}

#[test]
fn episode_6s_quests_go_into_episode_8s_files_and_come_back_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let state = super::tests::state(dir.path());
    let at = dir.path().join("ep6");
    std::fs::create_dir_all(&at).unwrap();
    let bytes = ep6();
    std::fs::write(at.join("NpcQuest.SData"), &bytes).unwrap();
    let table = open_file(&state, &at.join("NpcQuest.SData"))
        .unwrap()
        .table_id;
    assert_eq!(ids(&state, table), ["ep4", "ep5", "ep6", "ep8"]);
    let (copy, here) = (How::Copy, How::Here);
    assert_eq!(
        menu(&state, table),
        [
            ("ep4", false, copy),
            ("ep5", false, copy),
            ("ep6", true, here),
            ("ep8", false, copy)
        ]
    );

    let no_base = new_files(&dir.path().join("x"), None);
    let why = change_format(&state, table, "ep8", &no_base, true).unwrap_err();
    assert!(why.message.contains("NpcQuest.SData"), "{}", why.message);
    assert!(change_format(&state, table, "ep8", &FormatTo::Client, true).is_err());
    let npc = dir.path().join("Npc");
    ep8(&npc);
    let into = |out: &str| new_files(&dir.path().join(out), Some(&npc));
    let made = change_format(&state, table, "ep8", &into("once"), false).unwrap();
    assert!(made.lost.is_empty(), "{:?}", made.lost);
    let said = made.filled.join("\n");
    assert!(
        said.contains("2 new quests (1, 2)") && said.contains("all six languages"),
        "{said}"
    );
    assert_eq!(made.written.len(), 7);
    assert_eq!(format_undo(&state, &made.written).unwrap().len(), 7);
    assert!(made.written.iter().all(|w| !w.path.exists()));

    let made = change_format(&state, table, "ep8", &into("as8"), false).unwrap();
    let pair = dir.path().join("as8").join("NpcQuest.SData");
    let eight = open_file(&state, &pair).unwrap().table_id;
    assert_eq!(ids(&state, eight), ["ep4", "ep5", "ep6"]);
    assert_eq!(
        menu(&state, eight),
        [
            ("ep4", false, copy),
            ("ep5", false, copy),
            ("ep6", false, copy),
            ("ep8", true, copy)
        ]
    );
    let back = dir.path().join("back");
    let six = change_format(&state, eight, "ep6", &new_files(&back, None), false).unwrap();
    assert_eq!(six.lost.len(), 5, "{:?}", six.lost);
    assert!(
        six.lost
            .iter()
            .all(|l| l.ends_with("holds one language: USA's)")),
        "{:?}",
        six.lost
    );
    let again = std::fs::read(back.join("NpcQuest.SData")).unwrap();
    assert!(again == bytes, "EP6 to EP8 to EP6 byte for byte");
    assert_eq!(made.written.len(), 7);
}

#[test]
fn episode_4s_quests_change_by_save_a_copy_only() {
    let dir = tempfile::tempdir().unwrap();
    let state = super::tests::state(dir.path());
    let source = [("NpcQuest.SData".to_owned(), ep6())];
    let old = episode::change(Kind::NpcQuest, &source, "ep4", None, &[]).unwrap();
    let at = dir.path().join("ep4");
    std::fs::create_dir_all(&at).unwrap();
    std::fs::write(at.join("NpcQuest.SData"), &old.outputs[0].bytes).unwrap();
    let table = open_file(&state, &at.join("NpcQuest.SData"))
        .unwrap()
        .table_id;
    let copy = How::Copy;
    // Episode 4's and 5's quests are one form, plain and sealed: this plain file ticks Episode 4's alone.
    assert_eq!(
        menu(&state, table),
        [
            ("ep4", true, copy),
            ("ep5", false, copy),
            ("ep6", false, copy),
            ("ep8", false, copy)
        ]
    );
    let why = switch_format(&state, table, "ep6", true, None).unwrap_err();
    assert!(why.message.contains("use Save a copy"), "{}", why.message);
    let out = dir.path().join("as6");
    let made = change_format(&state, table, "ep6", &new_files(&out, None), false).unwrap();
    assert!(made.lost.is_empty(), "{:?}", made.lost);
    assert!(
        made.filled[0].starts_with("reward 1 count: 1 in 2 of 6"),
        "{:?}",
        made.filled
    );
    let written = std::fs::read(out.join("NpcQuest.SData")).unwrap();
    assert!(written == source[0].1, "EP6 to EP4 to EP6 byte for byte");
}
