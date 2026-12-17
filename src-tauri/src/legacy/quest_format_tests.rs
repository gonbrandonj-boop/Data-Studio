//! A client's quest table has no change in place, and
//! its Format menu ticks its form, the old file's or Episode 8's pair's as the client holds it;
//! Save in another format "Into this client" is one Replace of its own entry, in the entry's envelope and with the
//! table's unsaved edit, that Undo takes back; Episode 8's into a client lacking Episode 8's quest files is refused
//! before anything is staged; an Episode 8 client's quest pair is a source as its files from the disk are.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::sdata::npc_quest::{NpcQuestFile, NpcRecord, QuestRecord, QuestResult};
use studio_formats::sdata::{Kind, envelope, episode};
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::changes::{self, Change};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::table_format::switch::{How, client_warning, format_menu, switch_format};
use crate::commands::table_format::{FormatTo, change_format, format_targets};
use crate::commands::tables::{close_table, open_table, stage, with_edit};

const QUESTS: &str = r"NPC\NpcQuest.SData";

/// Episode 6's quests: an NPC, and quests 1 and 2 of 6 results, the first rewarding item 3:4.
pub(super) fn ep6_file() -> NpcQuestFile {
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
    NpcQuestFile {
        groups,
        items: vec![Default::default(); 256 * 256],
        quests: vec![quest(1, "First"), quest(2, "Second")],
    }
}

fn level() -> [Step; 3] {
    [
        Step::Field("quests".to_owned()),
        Step::Index(1),
        Step::Field("minimum_level".to_owned()),
    ]
}

/// Quest 2's minimum level in the Replace's `copy`, read in 6 results whatever its form.
fn minimum(copy: &[u8]) -> [u8; 2] {
    let source = [("NpcQuest.SData".to_owned(), copy.to_vec())];
    let six = episode::change(Kind::NpcQuest, &source, "ep6", None, &[]).unwrap();
    let file = NpcQuestFile::parse(&envelope::open(&six.outputs[0].bytes).unwrap()).unwrap();
    [file.quests[1].fixed[0], file.quests[1].fixed[1]]
}

/// A client whose `NPC\NpcQuest.SData` is `bytes`, its quest table edited and changed into `target` in the client.
fn into_the_client(label: &str, bytes: Vec<u8>, target: &str) {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let files = [("NPC", vec![("NpcQuest.SData", bytes.clone())])];
    let sah = client_of(&dir.path().join(label), &files);
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, QUESTS);
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    // Settled from the client's data: a quest file with no text files beside it is the old form,
    // its Format menu ticks it and makes every other form by Save a copy; Save's check never asks for quests.
    let menu = format_menu(&state, table).unwrap().items;
    let ticked: Vec<&str> = menu.iter().filter(|i| i.current).map(|i| i.id).collect();
    // Episode 4's quests are plain, Episode 5's of the same form sealed: one is ticked.
    let own: &[&str] = if label == "EP4" { &["ep4"] } else { &["ep6"] };
    assert_eq!(ticked, own, "{label}");
    assert!(
        menu.iter()
            .all(|i| i.reason.is_none() && (i.current || i.how == How::Copy)),
        "{label}: {menu:?}"
    );
    assert_eq!(client_warning(&state, table).unwrap(), None, "{label}");
    for t in ["ep4", "ep5", "ep6", "ep8"] {
        if let Ok(s) = switch_format(&state, table, t, false, None) {
            assert!(s.same, "{label}: {t} changed in place");
        }
    }
    with_edit(&state, table, |doc| Ok(doc.session.set(&level(), "33")?)).unwrap();
    let why = change_format(&state, table, "ep8", &FormatTo::Client, false).unwrap_err();
    assert!(
        why.message
            .contains("NpcQuest.SData and its six text files")
            && why.message.contains("this client has no"),
        "{}",
        why.message
    );
    let dry = change_format(&state, table, target, &FormatTo::Client, true).unwrap();
    assert!(
        dry.staged.is_none() && kept(&state, id).changes.is_empty(),
        "{label}"
    );

    let made = change_format(&state, table, target, &FormatTo::Client, false).unwrap();
    assert!(made.added, "{label}");
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 1, "{label}: one Replace");
    let Change::Replace { entry: e, copy, .. } = &list.changes[0].change else {
        panic!("{list:?}");
    };
    assert_eq!(*e, at);
    let copy = std::fs::read(work(&state, id).join("changes").join(&copy.file)).unwrap();
    let sealed = (
        envelope::is_enveloped(&copy),
        envelope::is_enveloped(&bytes),
    );
    assert_eq!(sealed.0, sealed.1, "{label}: the entry's envelope");
    assert_eq!(
        minimum(&copy),
        33u16.to_le_bytes(),
        "{label}: the unsaved edit"
    );
    assert!(
        stage(&state, table).is_err(),
        "{label}: its own Save after the change"
    );
    close_table(&state, table, false).unwrap();
    changes::undo(&state, id, list.changes[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(
        super::route::bytes_now(&state, id, at).unwrap(),
        bytes,
        "{label}: Undo"
    );
}

#[test]
fn a_clients_quests_go_into_it_as_one_replace_that_undo_takes_back() {
    let six = envelope::seal(&ep6_file().write()).unwrap();
    let source = [("NpcQuest.SData".to_owned(), six.clone())];
    let four = episode::change(Kind::NpcQuest, &source, "ep4", None, &[]).unwrap();
    into_the_client("EP4", four.outputs[0].bytes.clone(), "ep6");
    into_the_client("EP6", six, "ep4");
}

#[test]
fn an_episode_8_clients_quest_pair_is_a_source_as_its_files_from_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(&dir.path().join("EP8"), &super::tables_tests::ep8_client());
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Npc\NpcQuest.SData");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    // Read with its text files, it is Episode 8's pair: that form is ticked, and Save's check asks
    // nothing. As its files from the disk, it is a source for every other form, by Save a copy.
    let menu = format_menu(&state, table).unwrap().items;
    let ticked: Vec<&str> = menu.iter().filter(|i| i.current).map(|i| i.id).collect();
    assert_eq!(ticked, ["ep8"]);
    assert!(
        menu.iter()
            .all(|i| i.reason.is_none() && (i.current || i.how == How::Copy)),
        "{menu:?}"
    );
    assert_eq!(client_warning(&state, table).unwrap(), None);
    let targets = format_targets(&state, table).unwrap();
    let ids: Vec<&str> = targets.targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6"]);
    assert_eq!(targets.client, None);
    assert!(change_format(&state, table, "ep6", &FormatTo::Client, false).is_err());
    assert!(kept(&state, id).changes.is_empty());
}
