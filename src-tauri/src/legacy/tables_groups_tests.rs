//! The files of a table saved as one change stay one
//! change. A later save of one of them joins it, so one Undo takes back the whole set, never the quests without their
//! texts (the game refuses to start when one language holds another number of them). A lone
//! change such a save takes the place of is named on the change's rows before Undo takes it back too. Found again in an
//! index another program wrote part of the set into, the set stays whole; and the list's save refuses quest texts that
//! would not fit, naming the file, with nothing written.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::crypto::sha256;
use studio_formats::sah::Edit;
use studio_formats::tables::Step;

use super::changes::{self, Change};
use super::changes_tests::{AT, kept};
use super::route::{self, tests::entry};
use super::tables::{self, Part};
use super::tables_languages_tests::{add, column};
use super::tables_tests::{DATA, GER, USA, ep8_client, f, opened, set, table};
use crate::commands::legacy_open::open;
use crate::commands::tables::{close_table, stage, with_edit};
use crate::state::AppState;

const QUESTS: &str = r"Npc\NpcQuest.SData";
const QUESTS_USA: &str = r"Npc\NpcQuestTrans_USA.SData";
const QUESTS_GER: &str = r"Npc\NpcQuestTrans_GERMANY.SData";

/// Why each of `Npc\`'s quest text files does not fit its quests, as the tables page says it.
fn misfits(state: &AppState, id: u64) -> Vec<Option<String>> {
    let list = tables::list(state, id).unwrap();
    let quests = (list.tables.iter())
        .find(|t| t.path.eq_ignore_ascii_case(r"Data\Npc\NpcQuest.SData"))
        .unwrap();
    quests.texts.iter().map(|t| t.misfit.clone()).collect()
}

/// The number of the list's change that replaces `path`.
fn change_of(state: &AppState, id: u64, path: &str) -> u64 {
    let at = entry(state, id, path);
    (kept(state, id).changes.iter())
        .find(|s| matches!(&s.change, Change::Replace { entry, .. } if *entry == at))
        .map(|s| s.id)
        .unwrap()
}

/// Adds quest 7 in English, then renames it there: the rename saves the English texts alone. Gives what that save said.
fn add_then_rename(state: &AppState, id: u64) -> Vec<String> {
    add(state, id, QUESTS, "quests", Some("7"), "Wolf hunt");
    let info = table(state, id, QUESTS_USA);
    set(
        state,
        info.table_id,
        &[f("quests"), Step::Index(0), f("name")],
        "Wolf hunt II",
    );
    let staged = stage(state, info.table_id).unwrap();
    close_table(state, info.table_id, true).unwrap();
    assert_eq!(staged.files, ["NpcQuestTrans_USA.SData"]);
    staged.warnings.into_iter().map(|w| w.message).collect()
}

/// Undo of the rename takes back the quest it was saved onto, in every file, so the quests and
/// their texts keep one count.
#[test]
fn undoing_a_rename_saved_after_an_add_takes_the_add_back_too() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    add_then_rename(&state, id);
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 3, "{:?}", list.changes);
    let group = list.changes[0].with;
    assert!(group.is_some() && list.changes.iter().all(|s| s.with == group));
    let rows = changes::view(&state, id).unwrap().rows;
    assert!(
        rows.iter().all(|r| r.text.contains(changes::TOGETHER)),
        "{rows:?}"
    );

    changes::undo(&state, id, change_of(&state, id, QUESTS_USA)).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(misfits(&state, id), [None, None]);
    assert!(table(&state, id, QUESTS).editable);
}

/// The rename, saved alone onto the add, says it joins the add; every row of the set names it, so each
/// row's Undo asks first (its `also`); the add's own rows have no lone change of their own.
#[test]
fn a_lone_save_that_joins_a_set_says_so_and_each_row_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let said = add_then_rename(&state, id);
    assert!(
        said.iter()
            .any(|w| w.contains("the new change joins it: its Undo takes them all back")),
        "{said:?}"
    );
    let rows = changes::view(&state, id).unwrap().rows;
    assert_eq!(rows.len(), 3, "{rows:?}");
    for row in &rows {
        let also = row.also.as_deref().unwrap_or_default();
        assert!(
            also.starts_with("the change saved alone that joined them: Replace Data\\Npc\\NpcQuestTrans_USA.SData"),
            "{also}"
        );
        assert!(row.text.ends_with(also), "{}", row.text);
    }
    let lone = kept(&state, id).changes;
    assert_eq!(
        lone.iter().filter(|s| s.joined).count(),
        1,
        "only the rename joined: {lone:?}"
    );
}

/// Undo of the add, from its data file, takes back the rename saved onto it.
#[test]
fn undoing_an_add_takes_back_a_rename_saved_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    add_then_rename(&state, id);
    changes::undo(&state, id, change_of(&state, id, QUESTS)).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(misfits(&state, id), [None, None]);
    assert!(column(&state, id, QUESTS_USA, "quests", "name").is_empty());
}

/// A German name saved alone, then a monster added in English. The German file of the add
/// holds the German name, so the add's Undo takes it back too: each row of the add says so, before Undo is pressed.
#[test]
fn a_lone_edit_an_add_takes_the_place_of_is_named_on_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let info = table(&state, id, GER);
    set(
        &state,
        info.table_id,
        &[f("monsters"), Step::Index(0), f("display_name")],
        "Wolfskoenig",
    );
    stage(&state, info.table_id).unwrap();
    close_table(&state, info.table_id, true).unwrap();
    let added = add(&state, id, DATA, "monsters", None, "Bear");
    assert_eq!(added.files.len(), 3, "{:?}", added.files);
    let said = added.warnings.iter().map(|w| w.message.as_str());
    assert!(
        said.clone().any(|w| w.contains("takes it back too")),
        "{:?}",
        said.collect::<Vec<_>>()
    );

    let rows = changes::view(&state, id).unwrap().rows;
    assert_eq!(rows.len(), 3, "{rows:?}");
    for row in &rows {
        assert!(
            row.text.contains("the earlier change one of them took the place of: Replace Data\\BinarySData\\DBMonsterText_GER.SData"),
            "{}",
            row.text
        );
        let also = row.also.as_deref().unwrap_or_default();
        assert!(also.contains("DBMonsterText_GER.SData"), "{also}");
    }
    changes::undo(&state, id, rows[0].id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert_eq!(
        column(&state, id, GER, "monsters", "display_name"),
        ["Wolf (de)"]
    );
    assert_eq!(
        column(&state, id, USA, "monsters", "display_name"),
        ["Wolf"]
    );
}

/// The change list's rebase: another program wrote the add's quest file into the client, but not its texts. The set is
/// kept whole (its quest file on the file the client has now), so a save writes the texts that fit it and one Undo
/// still takes back all three.
#[test]
fn a_set_another_program_wrote_part_of_stays_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    add(&state, id, QUESTS, "quests", Some("7"), "Wolf hunt");
    let quests = entry(&state, id, QUESTS);
    let bytes = route::bytes_now(&state, id, quests).unwrap();
    let sah = state.archive(id).unwrap().pack.path().to_path_buf();
    crate::commands::archive::close(&state, id).unwrap();
    let pin = sha256(&std::fs::read(&sah).unwrap());
    let edit = Edit::Replace {
        entry: quests,
        bytes,
    };
    studio_formats::sah::apply(&sah, None, &pin, "2026-12-11 10.00.00", &[edit]).unwrap();
    let id = open(&state, &sah).unwrap().id;

    // The list is found again in the client's new index.
    let rows = changes::view(&state, id).unwrap().rows;
    assert_eq!(rows.len(), 3, "{rows:?}");
    let list = kept(&state, id);
    assert_eq!(list.changes.len(), 3, "{:?}", list.changes);
    let group = list.changes[0].with;
    let whole = list
        .changes
        .iter()
        .all(|s| s.with == group && s.lost.is_none());
    assert!(group.is_some() && whole, "{:?}", list.changes);
    assert_eq!(misfits(&state, id), [None, None]);
    changes::undo(&state, id, change_of(&state, id, QUESTS_GER)).unwrap();
    assert!(kept(&state, id).changes.is_empty());
}

/// The list's save checks each quest set it writes: German texts that would not fit the quests (staged through Task
/// 33's door) refuse it by name, and nothing is written into the client.
#[test]
fn the_list_s_save_refuses_quest_texts_that_would_not_fit() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let ger = entry(&state, id, QUESTS_GER);
    let was = sha256(&route::bytes_now(&state, id, ger).unwrap());
    let mut bad = 1u32.to_le_bytes().to_vec();
    bad.resize(4 * 14, 0);
    tables::stage_files(
        &state,
        id,
        vec![Part {
            entry: ger,
            was,
            bytes: bad,
        }],
    )
    .unwrap()
    .unwrap();
    let sah = state.archive(id).unwrap().pack.path().to_path_buf();
    let before = std::fs::read(&sah).unwrap();

    let seen = changes::view(&state, id).unwrap().index_sha256;
    let out = super::save::save(&state, id, &seen, AT).unwrap();
    assert!(!out.saved, "{}", out.message);
    assert!(
        out.message.contains("NpcQuestTrans_GERMANY.SData"),
        "{}",
        out.message
    );
    assert!(out.message.contains("Nothing was saved"), "{}", out.message);
    assert_eq!(std::fs::read(&sah).unwrap(), before);
    assert_eq!(kept(&state, id).changes.len(), 1);
}

/// The list's save checks language by language.
/// In `BinarySData`'s damaged quests (the English texts do not fit them), French texts that would stop fitting refuse
/// the save by name, with nothing written; English texts mended to fit are saved.
#[test]
fn a_damaged_set_keeps_its_fitting_languages_and_can_be_mended() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let texts = |path: &str, merchants: u32| {
        let at = entry(&state, id, path);
        let was = sha256(&route::bytes_now(&state, id, at).unwrap());
        let mut bytes = merchants.to_le_bytes().to_vec();
        bytes.resize(4 * 14, 0);
        let part = Part {
            entry: at,
            was,
            bytes,
        };
        tables::stage_files(&state, id, vec![part])
            .unwrap()
            .unwrap();
    };
    let save = || {
        let seen = changes::view(&state, id).unwrap().index_sha256;
        super::save::save(&state, id, &seen, AT).unwrap()
    };
    let sah = state.archive(id).unwrap().pack.path().to_path_buf();
    let before = std::fs::read(&sah).unwrap();

    texts(r"BinarySData\NpcQuestTrans_FRANCE.SData", 1);
    let out = save();
    assert!(!out.saved, "{}", out.message);
    assert!(
        out.message
            .contains("NpcQuestTrans_FRANCE.SData would not fit NpcQuest.SData"),
        "{}",
        out.message
    );
    // The refusal names the change to undo (m-c).
    assert!(
        out.message
            .contains("undo the change of NpcQuestTrans_FRANCE.SData that leaves it so"),
        "{}",
        out.message
    );
    assert_eq!(std::fs::read(&sah).unwrap(), before);

    let france = changes::view(&state, id).unwrap().rows[0].id;
    changes::undo(&state, id, france).unwrap();
    texts(r"BinarySData\NpcQuestTrans_USA.SData", 0);
    let out = save();
    assert!(out.saved, "{}", out.message);
}

/// Real (`STUDIO_LEGACY_SAMPLES`), a quest added to EP8's own `Npc\`
/// quests in English and renamed there; Undo of the rename takes the add back too, and all six languages fit, as before.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_quest_added_renamed_and_undone_leaves_all_six_languages_fitting() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let state = super::route::tests::state(profile.path());
    let id = open(&state, &samples.join("EP8").join("data.saf"))
        .unwrap()
        .id;
    let usa = r"data\Npc\NpcQuestTrans_USA.SData";
    let info = table(&state, id, usa);
    let mut at = 0;
    with_edit(&state, info.table_id, |doc| {
        at = doc.session.insert_row(&[f("quests")], None, None)?;
        Ok(())
    })
    .unwrap();
    let name = [f("quests"), Step::Index(at), f("name")];
    set(&state, info.table_id, &name, "Studio quest");
    assert_eq!(stage(&state, info.table_id).unwrap().files.len(), 7);
    set(&state, info.table_id, &name, "Studio quest, renamed");
    let renamed = stage(&state, info.table_id).unwrap();
    close_table(&state, info.table_id, true).unwrap();
    assert_eq!(renamed.files, ["NpcQuestTrans_USA.SData"]);
    assert_eq!(kept(&state, id).changes.len(), 7);

    changes::undo(&state, id, change_of(&state, id, usa)).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert!(
        misfits(&state, id).iter().all(Option::is_none),
        "{:?}",
        misfits(&state, id)
    );
}
