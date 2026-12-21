//! The check of a client's tables against the client's rules ([`super`]), on a client made here.

use std::sync::atomic::AtomicBool;

use studio_formats::sdata::envelope;
use studio_formats::sdata::npc_quest::{NpcQuestFile, QuestRecord, QuestResult};
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::*;
use crate::commands::legacy_open::open;
use crate::commands::tables::{open_table, with_edit};
use crate::legacy::route::tests::{client_of, entry, state};

const QUESTS: &str = r"NPC\NpcQuest.SData";

/// An `NpcQuest.SData` without NPCs whose quests have the numbers `ids`, each named after its place.
fn quests(ids: &[u16]) -> Vec<u8> {
    let quest = |(n, id): (usize, &u16)| QuestRecord {
        id: *id,
        texts: [format!("Errand {n}\0").into_bytes(), b"\0".to_vec()],
        fixed: [0; 87],
        results: vec![
            QuestResult {
                fixed: [0; 33],
                response: b"\0".to_vec(),
            };
            6
        ],
        npc_texts: vec![b"\0".to_vec(); 4],
    };
    let file = NpcQuestFile {
        groups: vec![Vec::new(); 13],
        items: vec![Default::default(); 256 * 256],
        quests: ids.iter().enumerate().map(quest).collect(),
    };
    envelope::seal(&file.write()).unwrap()
}

/// An Episode 6 client in `dir` with these quests, opened.
fn client(dir: &std::path::Path, state: &AppState, ids: &[u16]) -> u64 {
    let folders = [("NPC", vec![("NpcQuest.SData", quests(ids))])];
    let sah = client_of(&dir.join("EP6"), &folders);
    open(state, &sah).unwrap().id
}

fn checked(state: &AppState, id: u64) -> LinkCheck {
    let check = check_client(state, id, &AtomicBool::new(false), &mut |_, _| {});
    check.unwrap().unwrap()
}

#[test]
fn a_row_the_client_cannot_reach_is_found_in_a_table_nobody_opened_with_its_place_and_name() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = client(dir.path(), &state, &[1, 2, 2]);

    let check = checked(&state, id);
    assert_eq!((check.checked, check.found), (1, 1), "{:?}", check.broken);
    assert_eq!(check.tables.len(), 1);
    let (table, line) = (&check.tables[0], &check.broken[0]);
    assert_eq!(
        (table.title.as_str(), table.found),
        (r"Data\NPC\NpcQuest.SData", 1)
    );
    assert_eq!(table.archive_id, Some(id));
    assert_eq!(table.entry, entry(&state, id, QUESTS));
    assert!(line.severity.is_some());
    assert_eq!(check.errors, usize::from(line.severity == Some("error")));
    // A quest is found by its place: the third must have the number 3.
    assert!(
        line.why.contains("the client looks for id 3 there"),
        "{}",
        line.why
    );
    assert!(
        matches!(&line.path[..], [Step::Field(list), Step::Index(2), ..] if list == "quests"),
        "{:?}",
        line.path
    );
    assert_eq!(line.name.as_deref(), Some("Errand 2"));
    let words = match check.errors {
        0 => "1 table checked, 0 errors, 1 warning",
        _ => "1 table checked, 1 error, 0 warnings",
    };
    assert_eq!(summary(&check), words);
    // The line names the number's own field, which the grid stands on.
    assert_eq!(line.path.last(), Some(&Step::Field("id".to_owned())));
}

#[test]
fn an_open_table_is_checked_with_its_edits_and_a_clean_client_has_no_lines() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = client(dir.path(), &state, &[1, 2, 2]);
    let at = entry(&state, id, QUESTS);
    let info = block_on(open_table(&state, id, at)).unwrap();
    let path = |field: &str| {
        vec![
            Step::Field("quests".to_owned()),
            Step::Index(2),
            Step::Field(field.to_owned()),
        ]
    };
    with_edit(&state, info.table_id, |doc| {
        Ok(doc.session.set(&path("id"), "3")?)
    })
    .unwrap();
    let check = checked(&state, id);
    assert_eq!((check.checked, check.found, check.errors), (1, 0, 0));
    assert!(check.tables.is_empty() && check.broken.is_empty() && check.unread.is_empty());

    // Taken back: the table in the app is the one that is checked, not the file.
    with_edit(&state, info.table_id, |doc| Ok(doc.session.undo()?)).unwrap();
    assert_eq!(checked(&state, id).found, 1);
}

#[test]
fn a_cancelled_check_gives_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let id = client(dir.path(), &state, &[1]);
    let check = check_client(&state, id, &AtomicBool::new(true), &mut |_, _| {});
    assert!(check.unwrap().is_none());
}

/// The rules on the old clients' own tables, read only. What they find is printed. Needs `STUDIO_LEGACY_SAMPLES`.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn old_clients_tables_are_checked_against_their_rules() {
    let Some(samples) = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(std::path::PathBuf::from)
    else {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    };
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let work = tempfile::tempdir().unwrap();
        let state = state(work.path());
        let sah = samples.join(client).join("data.sah");
        let id = open(&state, &sah).unwrap().id;
        let check = checked(&state, id);
        let by_table: Vec<_> = check.tables.iter().map(|t| (&t.title, t.found)).collect();
        let first: Vec<_> = check.broken.iter().take(6).map(|b| &b.why).collect();
        eprintln!(
            "{client}: {}; {by_table:?}; unread {:?}; first {first:#?}",
            summary(&check),
            check.unread
        );
        assert!(check.checked >= 5, "{client}");
        // Every line is of a table in the list, and the list counts no more than was found.
        assert!(check.broken.iter().all(|b| b.table < check.tables.len()));
        let lines: usize = check.tables.iter().map(|t| t.found).sum();
        assert_eq!(lines, check.found, "{client}");
    }
}
