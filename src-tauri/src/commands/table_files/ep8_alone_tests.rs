//! As it is for Episode 8's quests opened alone on the disk, through
//! [`save_file`] itself: a quest added saves the data file and the one text file it was opened with, says that another
//! language's NpcQuestTrans file still has the old quests, and leaves that file as it was. (A client's save writes every
//! language, `legacy::tables`.)
#![allow(clippy::unwrap_used)]

use studio_formats::sdata::file::{OTHER_TEXTS, on_save};
use studio_formats::tables::Step;

use super::old_forms_tests::state;
use crate::commands::table_files::{open_file, save_file};
use crate::commands::tables::with_edit;

/// The counts of Episode 8's `NpcQuest.SData` with no NPC and no quest: one per group, two per item cell, the quests'.
const NO_QUESTS: usize = 13 + 2 * 256 * 256 + 1;

/// A `NpcQuestTrans` file that fits a `NpcQuest.SData` with no NPC and no quest.
fn no_texts() -> Vec<u8> {
    vec![0; 4 * 14]
}

#[test]
fn quests_saved_alone_on_the_disk_warn_about_the_other_languages() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let npc = dir.path().join("Npc");
    std::fs::create_dir_all(&npc).unwrap();
    std::fs::write(npc.join("NpcQuest.SData"), vec![0; 4 * NO_QUESTS]).unwrap();
    std::fs::write(npc.join("NpcQuestTrans_USA.SData"), no_texts()).unwrap();
    std::fs::write(npc.join("NpcQuestTrans_GERMANY.SData"), no_texts()).unwrap();

    let info = open_file(&state, &npc.join("NpcQuest.SData")).unwrap();
    assert!(info.editable, "{:?}", info.read_only_reason);
    let quests = || Step::Field("quests".to_owned());
    with_edit(&state, info.table_id, |doc| {
        let at = doc.session.insert_row(&[quests()], None, None)?;
        doc.session.set(
            &[quests(), Step::Index(at), Step::Field("id".to_owned())],
            "1",
        )?;
        Ok(())
    })
    .unwrap();
    let saved = save_file(&state, info.table_id).unwrap();
    let warned =
        (saved.warnings.iter()).any(|w| w.message.contains(OTHER_TEXTS) && on_save(&w.message));
    assert!(warned, "{:?}", saved.warnings);
    assert_ne!(
        std::fs::read(npc.join("NpcQuest.SData")).unwrap(),
        vec![0; 4 * NO_QUESTS]
    );
    assert_ne!(
        std::fs::read(npc.join("NpcQuestTrans_USA.SData")).unwrap(),
        no_texts()
    );
    assert_eq!(
        std::fs::read(npc.join("NpcQuestTrans_GERMANY.SData")).unwrap(),
        no_texts()
    );
}
