//! A row added to or removed from an Episode 8 table in a client reaches every
//! language. The save writes the data file and all of its text files as one change of the client's list: a new quest,
//! NPC or monster gets the saved language's texts in the other languages, the rows each language had keep its own, a
//! removed row leaves them all, and the quests' languages keep the counts the game checks.
//! One Undo takes all of it back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;

use super::changes;
use super::changes_tests::kept;
use super::route::tests::entry;
use super::tables_tests::{DATA, GER, USA, ep8_client, f, opened, replaces, set, table};
use crate::commands::tables::{StageResult, close_table, stage, with_doc, with_edit};
use crate::state::AppState;

const QUESTS: &str = r"Npc\NpcQuest.SData";
const QUESTS_USA: &str = r"Npc\NpcQuestTrans_USA.SData";
const QUESTS_GER: &str = r"Npc\NpcQuestTrans_GERMANY.SData";

/// The texts of the column `column` of the list `list` of the table `path` opens, each row's; the table is closed again.
pub(super) fn column(
    state: &AppState,
    id: u64,
    path: &str,
    list: &str,
    column: &str,
) -> Vec<String> {
    let info = table(state, id, path);
    let texts = with_doc(state, info.table_id, |doc| {
        let view = doc
            .session
            .view(&[f(list)], 0, usize::MAX, "", None, None)?;
        let at = view.columns.iter().position(|c| c.key == column).unwrap();
        Ok(view.rows.iter().map(|r| r.cells[at].text.clone()).collect())
    })
    .unwrap();
    close_table(state, info.table_id, true).unwrap();
    texts
}

/// Opens `path`, appends a row to `list` with `field` set to `value` (and the id `id`, when given), and stages it.
pub(super) fn add(
    state: &AppState,
    client: u64,
    path: &str,
    list: &str,
    id: Option<&str>,
    value: &str,
) -> StageResult {
    let info = table(state, client, path);
    let mut at = 0;
    with_edit(state, info.table_id, |doc| {
        at = doc.session.insert_row(&[f(list)], None, None)?;
        Ok(())
    })
    .unwrap();
    let row = |field: &str| [f(list), Step::Index(at), f(field)];
    if let Some(id) = id {
        set(state, info.table_id, &row("id"), id);
    }
    let name = if list == "monsters" {
        "display_name"
    } else {
        "name"
    };
    set(state, info.table_id, &row(name), value);
    let staged = stage(state, info.table_id).unwrap();
    close_table(state, info.table_id, true).unwrap();
    staged
}

/// Opens `path`, removes the last row of `list`, and stages it.
fn remove_last(state: &AppState, client: u64, path: &str, list: &str) -> StageResult {
    let info = table(state, client, path);
    with_edit(state, info.table_id, |doc| {
        let last = doc.session.view(&[f(list)], 0, 1, "", None, None)?.count - 1;
        doc.session.remove_rows(&[f(list)], &[last])?;
        Ok(())
    })
    .unwrap();
    let staged = stage(state, info.table_id).unwrap();
    close_table(state, info.table_id, true).unwrap();
    staged
}

/// The entries the list's last change replaced, sorted, and whether they were staged as one change.
fn last_change(state: &AppState, id: u64) -> (Vec<usize>, bool) {
    let list = kept(state, id);
    let group = list.changes.last().and_then(|s| s.with.or(Some(s.id)));
    let mut entries: Vec<usize> = (replaces(&list).into_iter())
        .filter(|&(_, with)| with.is_some() && with == group)
        .map(|(e, _)| e)
        .collect();
    entries.sort_unstable();
    let together = !entries.is_empty();
    (entries, together)
}

fn sorted(mut entries: Vec<usize>) -> Vec<usize> {
    entries.sort_unstable();
    entries
}

/// A quest added in English is written into the German texts too, in English, as one change with the data file
/// and the English texts; the save names the three files. One Undo takes all three back.
#[test]
fn a_quest_added_in_english_reaches_every_language_as_one_change_that_one_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let staged = add(&state, id, QUESTS, "quests", Some("7"), "Wolf hunt");
    assert_eq!(
        staged.files,
        [
            "NpcQuest.SData",
            "NpcQuestTrans_USA.SData",
            "NpcQuestTrans_GERMANY.SData"
        ]
    );
    let german = staged
        .warnings
        .iter()
        .find(|w| w.message.contains("NpcQuestTrans_GERMANY"));
    assert!(
        german.is_some(),
        "the save says which languages got English texts: {:?}",
        staged.warnings
    );
    assert!(
        !(staged.warnings.iter()).any(|w| w.message.contains("still has the old ones")),
        "no language is left behind: {:?}",
        staged.warnings
    );
    let at = |path: &str| entry(&state, id, path);
    let (entries, together) = last_change(&state, id);
    assert!(
        together && entries == sorted(vec![at(QUESTS), at(QUESTS_USA), at(QUESTS_GER)]),
        "{entries:?}"
    );
    assert_eq!(
        column(&state, id, QUESTS_GER, "quests", "name"),
        ["Wolf hunt"]
    );
    assert_eq!(
        column(&state, id, QUESTS_USA, "quests", "name"),
        ["Wolf hunt"]
    );

    let one = kept(&state, id).changes[0].id;
    changes::undo(&state, id, one).unwrap();
    assert!(
        replaces(&kept(&state, id)).is_empty(),
        "one Undo takes back all three"
    );
    assert!(column(&state, id, QUESTS_GER, "quests", "name").is_empty());
}

/// Each language keeps its own texts of the quests it had. A German name stays German when English adds a
/// quest; a removed quest leaves both languages, whose counts stay equal.
#[test]
fn existing_quests_keep_each_language_s_texts_and_a_removed_one_leaves_them_all() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    add(&state, id, QUESTS, "quests", Some("7"), "Wolf hunt");
    let info = table(&state, id, QUESTS_GER);
    set(
        &state,
        info.table_id,
        &[f("quests"), Step::Index(0), f("name")],
        "Wolfsjagd",
    );
    stage(&state, info.table_id).unwrap();
    close_table(&state, info.table_id, true).unwrap();

    add(&state, id, QUESTS, "quests", Some("8"), "Bear hunt");
    assert_eq!(
        column(&state, id, QUESTS_GER, "quests", "name"),
        ["Wolfsjagd", "Bear hunt"]
    );
    assert_eq!(
        column(&state, id, QUESTS_USA, "quests", "name"),
        ["Wolf hunt", "Bear hunt"]
    );

    let staged = remove_last(&state, id, QUESTS_GER, "quests");
    assert_eq!(staged.files.len(), 3, "{:?}", staged.files);
    assert_eq!(
        column(&state, id, QUESTS_GER, "quests", "name"),
        ["Wolfsjagd"]
    );
    assert_eq!(
        column(&state, id, QUESTS_USA, "quests", "name"),
        ["Wolf hunt"]
    );
}

/// For the `DB*` tables: a monster added in English gets its English name in the German text file, as one change
/// with the data file and the English texts; the monster the German file had keeps its German name. A removed monster
/// leaves both.
#[test]
fn a_monster_added_reaches_every_language_and_a_removed_one_leaves_them_all() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let staged = add(&state, id, DATA, "monsters", None, "Bear");
    assert_eq!(
        staged.files,
        [
            "DBMonsterData.SData",
            "DBMonsterText_USA.SData",
            "DBMonsterText_GER.SData"
        ]
    );
    let at = |path: &str| entry(&state, id, path);
    let (entries, together) = last_change(&state, id);
    assert!(
        together && entries == sorted(vec![at(DATA), at(USA), at(GER)]),
        "{entries:?}"
    );
    assert_eq!(
        column(&state, id, GER, "monsters", "display_name"),
        ["Wolf (de)", "Bear"]
    );

    remove_last(&state, id, GER, "monsters");
    assert_eq!(
        column(&state, id, GER, "monsters", "display_name"),
        ["Wolf (de)"]
    );
    assert_eq!(
        column(&state, id, USA, "monsters", "display_name"),
        ["Wolf"]
    );
}

/// A save that adds and removes no row leaves the other languages alone: one file changes, staged alone, and the save
/// names that file, not the table's.
#[test]
fn an_edited_name_changes_only_its_own_language() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let info = table(&state, id, DATA);
    set(
        &state,
        info.table_id,
        &[f("monsters"), Step::Index(0), f("display_name")],
        "Wolf King",
    );
    let staged = stage(&state, info.table_id).unwrap();
    assert_eq!(staged.files, ["DBMonsterText_USA.SData"]);
    let staged: Vec<usize> = replaces(&kept(&state, id))
        .into_iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(staged, [entry(&state, id, USA)]);
}

/// Real: an item added to `BinarySData`'s items in German reaches the six languages' DBItemText files as one
/// change with the data file, and each language finds it by its German name until it is translated. The sample is only
/// read; the change list is in a temporary profile.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_item_added_in_german_reaches_all_six_languages() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let state = super::route::tests::state(profile.path());
    let id = crate::commands::legacy_open::open(&state, &samples.join("EP8").join("data.saf"))
        .unwrap()
        .id;
    let info = table(&state, id, r"data\BinarySData\DBItemText_GER.SData");
    let items = [f("items")];
    // An item goes after the row before it, of that row's type: the first type with a free id takes it.
    with_edit(&state, info.table_id, |doc| {
        let count = doc.session.view(&items, 0, 1, "", None, None)?.count;
        let at = (1..count)
            .step_by(97)
            .find_map(|at| doc.session.insert_row(&items, Some(at), None).ok());
        let at = at.expect("an item type with a free id");
        doc.session
            .set(&[f("items"), Step::Index(at), f("name")], "Testschwert")?;
        Ok(())
    })
    .unwrap();
    let staged = stage(&state, info.table_id).unwrap();
    close_table(&state, info.table_id, true).unwrap();
    assert_eq!(staged.files.len(), 7, "{:?}", staged.files);
    // GER's 9 missing items stay missing, and the save says so.
    let gap = (staged.warnings.iter()).find(|w| {
        w.message
            .contains("no row for some of the table's rows already")
    });
    let gap = gap.map(|w| w.message.as_str()).unwrap_or_default();
    assert!(
        gap.ends_with("still have none there: GER 9"),
        "{:?}",
        staged.warnings
    );
    for language in ["USA", "BRZ", "FRC", "GER", "ITA", "SPN"] {
        let path = format!(r"data\BinarySData\DBItemText_{language}.SData");
        let names = column(&state, id, &path, "items", "name");
        let found = names.iter().filter(|n| *n == "Testschwert").count();
        assert_eq!(found, 1, "{language}");
    }
}

/// German lacks a monster English has (as the samples' GER lacks 9 items). A monster added in English reaches
/// German too, the gap stays, and the save says so in the same words.
#[test]
fn a_save_that_keeps_a_language_s_gap_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut client = ep8_client();
    client[0].1[2].1 = super::route::ep8_tests::ep8(&["id", "name"], &[]);
    let (state, id) = opened(dir.path(), &client);
    let staged = add(&state, id, DATA, "monsters", None, "Bear");
    assert_eq!(staged.files.len(), 3, "{:?}", staged.files);
    let said: Vec<&str> = staged.warnings.iter().map(|w| w.message.as_str()).collect();
    let gap = "some text files had no row for some of the table's rows already, and those rows still have none there: \
               GER 1";
    assert!(said.contains(&gap), "{said:?}");
    // Monster 0 still has no German name; the new one has the English.
    assert_eq!(
        column(&state, id, GER, "monsters", "display_name"),
        ["", "Bear"]
    );
}
