//! Episode 8's tables in an old client. The list names the game's set (`BinarySData`), the
//! older `.SData` files shipped beside it, and a damaged quest set, whose texts do not fit its quests: that set opens read
//! only and says why. A table and the text file it was read with are saved as one change of the client's list, which
//! Undo takes back whole; a text file changed since the table opened refuses the save, and nothing is staged.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::crypto::sha256;
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::changes::{self, Change, ChangeList};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::route::ep8_tests::{monsters, names};
use super::route::tests::{Folders, client_of, entry, state};
use super::tables::{self, DAMAGED, Part, TableSet};
use crate::commands::legacy_open::open;
use crate::commands::tables::{TableInfo, close_table, open_table, stage, with_doc, with_edit};
use crate::state::AppState;

pub(super) const DATA: &str = r"BinarySData\DBMonsterData.SData";
pub(super) const USA: &str = r"BinarySData\DBMonsterText_USA.SData";
pub(super) const GER: &str = r"BinarySData\DBMonsterText_GER.SData";

/// A folder's files, by name, with their bytes.
type Files = Vec<(&'static str, Vec<u8>)>;

/// The counts of Episode 8's `NpcQuest.SData` with no NPC and no quest: one per group, two per item cell, the quests'.
const NO_QUESTS: usize = 13 + 2 * 256 * 256 + 1;

/// Episode 8's `NpcQuest.SData` with no NPC and no quest.
pub(super) fn quests() -> Vec<u8> {
    vec![0; 4 * NO_QUESTS]
}

/// A `NpcQuestTrans` file whose first group holds `merchants` rows: 0 fits [`quests`], any other count does not.
fn trans(merchants: u32) -> Vec<u8> {
    let mut out = merchants.to_le_bytes().to_vec();
    out.resize(4 * 14, 0);
    out
}

/// An Episode 8 client: the game's monsters with English and German names, its quests twice (`BinarySData`'s with an
/// English text file that does not fit, `Npc`'s whose texts fit), and the older monster file shipped beside them.
pub(super) fn ep8_client() -> Vec<(&'static str, Files)> {
    vec![
        (
            "BinarySData",
            vec![
                ("DBMonsterData.SData", monsters()),
                ("DBMonsterText_USA.SData", names(b"Wolf")),
                ("DBMonsterText_GER.SData", names(b"Wolf (de)")),
                ("NpcQuest.SData", quests()),
                ("NpcQuestTrans_USA.SData", trans(1)),
                ("NpcQuestTrans_FRANCE.SData", trans(0)),
            ],
        ),
        (
            "Npc",
            vec![
                ("NpcQuest.SData", quests()),
                ("NpcQuestTrans_USA.SData", trans(0)),
                ("NpcQuestTrans_GERMANY.SData", trans(0)),
            ],
        ),
        (
            "Monster",
            vec![
                ("Monster.SData", b"an older monster file".to_vec()),
                ("Monster.MON", b"a model list".to_vec()),
            ],
        ),
    ]
}

/// A state with the client of `folders` open, and its id.
pub(super) fn opened(dir: &std::path::Path, folders: &Folders<'_>) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let client = client_of(&dir.join("EP8"), folders);
    let id = open(&state, &client).unwrap().id;
    (state, id)
}

pub(super) fn table(state: &AppState, id: u64, path: &str) -> TableInfo {
    block_on(open_table(state, id, entry(state, id, path))).unwrap()
}

pub(super) fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

pub(super) fn set(state: &AppState, table: u64, path: &[Step], value: &str) {
    with_edit(state, table, |doc| Ok(doc.session.set(path, value)?)).unwrap();
}

/// The text the grid shows in the column `column` of the first monster.
fn first(state: &AppState, table: u64, column: &str) -> String {
    with_doc(state, table, |doc| {
        let view = doc.session.view(&[f("monsters")], 0, 1, "", None, None)?;
        let at = view.columns.iter().position(|c| c.key == column).unwrap();
        Ok(view.rows[0].cells[at].text.clone())
    })
    .unwrap()
}

/// The Replaces of `list`, each with its entry and the change it was staged with.
pub(super) fn replaces(list: &ChangeList) -> Vec<(usize, Option<u64>)> {
    (list.changes.iter())
        .filter_map(|s| match &s.change {
            Change::Replace { entry, .. } => Some((*entry, s.with)),
            _ => None,
        })
        .collect()
}

/// The copy the list keeps for entry `entry`.
fn copy_of(state: &AppState, id: u64, list: &ChangeList, entry: usize) -> Vec<u8> {
    let file = (list.changes.iter())
        .find_map(|s| match &s.change {
            Change::Replace { entry: e, copy, .. } if *e == entry => Some(copy.file.clone()),
            _ => None,
        })
        .unwrap();
    std::fs::read(work(state, id).join("changes").join(file)).unwrap()
}

/// EP8's list and labels: the game's tables in `BinarySData` with their text files by language, the live quests in
/// `Npc`, the older `.SData` "also shipped", the rest as other tables; `BinarySData`'s quests named damaged, with why.
#[test]
fn episode_8_s_list_names_its_two_sets_and_the_damaged_quests() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let list = tables::list(&state, id).unwrap();
    assert!(list.ep8);
    let row = |path: &str| {
        (list.tables.iter())
            .find(|t| t.path.eq_ignore_ascii_case(&format!(r"Data\{path}")))
            .unwrap_or_else(|| panic!("{path} is not listed: {:?}", list.tables))
    };
    let monsters = row(r"BinarySData\DBMonsterData.SData");
    assert_eq!(monsters.set, TableSet::Game);
    let languages: Vec<&str> = monsters.texts.iter().map(|t| t.language.as_str()).collect();
    assert_eq!(languages, ["USA", "GER"], "English first, then by name");
    assert_eq!(monsters.texts[1].entry, entry(&state, id, GER));
    assert!(monsters.damaged.is_none());
    // A text file is listed with its table, never as one of its own.
    assert!(!list.tables.iter().any(|t| t.path.contains("DBMonsterText")));

    let damaged = row(r"BinarySData\NpcQuest.SData");
    let why = damaged.damaged.as_deref().unwrap();
    assert!(why.contains("NpcQuestTrans_USA"), "{why}");
    assert!(why.contains("1 rows where NpcQuest has 0"), "{why}");
    let fits: Vec<(&str, bool)> = (damaged.texts.iter())
        .map(|t| (t.language.as_str(), t.misfit.is_none()))
        .collect();
    assert_eq!(fits, [("USA", false), ("FRANCE", true)]);

    let live = row(r"Npc\NpcQuest.SData");
    assert_eq!(
        live.set,
        TableSet::Game,
        "the quests the game opens (README:178)"
    );
    assert!(live.damaged.is_none());
    assert_eq!(row(r"Monster\Monster.SData").set, TableSet::Shipped);
    assert_eq!(row(r"Monster\Monster.MON").set, TableSet::Other);
}

/// A client with no `BinarySData`: its `.SData` files are the game's, and nothing is "also shipped".
#[test]
fn a_client_before_episode_8_lists_its_sdata_as_the_game_s() {
    let dir = tempfile::tempdir().unwrap();
    let folders = [(
        "Monster",
        vec![
            ("Monster.SData", b"monsters".to_vec()),
            ("Monster.MON", b"models".to_vec()),
        ],
    )];
    let (state, id) = opened(dir.path(), &folders);
    let list = tables::list(&state, id).unwrap();
    assert!(!list.ep8);
    let sets: Vec<(&str, TableSet)> = (list.tables.iter())
        .map(|t| (t.path.as_str(), t.set))
        .collect();
    assert_eq!(
        sets,
        [
            (r"Data\Monster\Monster.MON", TableSet::Other),
            (r"Data\Monster\Monster.SData", TableSet::Game)
        ]
    );
}

/// The damaged set read only: `BinarySData`'s quests, opened by their data file or by the text file that does not fit,
/// open read only (with the texts that do) and say why; `Npc`'s, whose texts all fit, open editable.
#[test]
fn the_damaged_quests_open_read_only_and_say_why() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    for path in [
        r"BinarySData\NpcQuest.SData",
        r"BinarySData\NpcQuestTrans_USA.SData",
        r"BinarySData\NpcQuestTrans_FRANCE.SData",
    ] {
        let info = table(&state, id, path);
        assert!(!info.editable, "{path}");
        assert_eq!(info.read_only_reason.as_deref(), Some(DAMAGED), "{path}");
        let refused = with_edit(&state, info.table_id, |_| Ok(()));
        assert!(refused.is_err(), "{path}");
    }
    let live = table(&state, id, r"Npc\NpcQuest.SData");
    assert!(live.editable && live.read_only_reason.is_none(), "{live:?}");
}

/// A table and its texts saved from the client are two Replaces staged as one change: the data file's copy holds the
/// new level, the text file's the new name; data.sah waits for the list's save. Opened again, the table reads both
/// copies. Undo of either Replace takes both back.
#[test]
fn a_table_and_its_texts_are_staged_as_one_change_that_undo_takes_back_whole() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let sah = std::fs::read(dir.path().join("EP8").join("data.sah")).unwrap();
    let info = table(&state, id, DATA);
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    set(
        &state,
        info.table_id,
        &[f("monsters"), Step::Index(0), f("display_name")],
        "Wolf King",
    );
    set(
        &state,
        info.table_id,
        &[f("monsters"), Step::Index(0), f("level")],
        "70",
    );
    let staged = stage(&state, info.table_id).unwrap();
    assert!(!staged.state.dirty);

    let list = kept(&state, id);
    let (data, usa) = (entry(&state, id, DATA), entry(&state, id, USA));
    let together = replaces(&list);
    assert_eq!(together.len(), 2, "{list:?}");
    assert!(together.iter().any(|&(e, _)| e == data) && together.iter().any(|&(e, _)| e == usa));
    assert!(
        together[0].1.is_some() && together[0].1 == together[1].1,
        "{together:?}"
    );
    let texts = copy_of(&state, id, &list, usa);
    assert!(texts.windows(9).any(|w| w == b"Wolf King"));
    assert_ne!(copy_of(&state, id, &list, data), monsters());
    assert_eq!(
        std::fs::read(dir.path().join("EP8").join("data.sah")).unwrap(),
        sah
    );
    let view = changes::view(&state, id).unwrap();
    assert!(
        view.rows
            .iter()
            .all(|r| r.text.ends_with(changes::TOGETHER)),
        "{:?}",
        view.rows
    );

    close_table(&state, info.table_id, true).unwrap();
    let again = table(&state, id, DATA);
    assert_eq!(first(&state, again.table_id, "display_name"), "Wolf King");
    assert_eq!(first(&state, again.table_id, "level"), "70");
    close_table(&state, again.table_id, true).unwrap();

    let one = list.changes[0].id;
    changes::undo(&state, id, one).unwrap();
    assert!(replaces(&kept(&state, id)).is_empty(), "Undo takes both");
    let back = table(&state, id, DATA);
    assert_eq!(first(&state, back.table_id, "display_name"), "Wolf");
}

/// The German text file opens its table in German, and its save stages the data file with the German texts; the
/// English text file is left as it was.
#[test]
fn a_table_opened_in_german_saves_its_german_texts() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let info = table(&state, id, GER);
    assert!(info.editable, "{info:?}");
    assert_eq!(first(&state, info.table_id, "display_name"), "Wolf (de)");
    set(
        &state,
        info.table_id,
        &[f("monsters"), Step::Index(0), f("display_name")],
        "Wolfskönig",
    );
    stage(&state, info.table_id).unwrap();
    let list = kept(&state, id);
    let staged: Vec<usize> = replaces(&list).into_iter().map(|(e, _)| e).collect();
    let (data, ger) = (entry(&state, id, DATA), entry(&state, id, GER));
    assert_eq!(staged, [ger], "only the file that changed: {list:?}");
    assert_eq!(replaces(&list)[0].1, None, "one change alone is no group");
    assert!(!staged.contains(&data));
}

/// Both files are checked: a text file staged from another tab since this table opened refuses its save. Nothing is
/// staged, and the edit stays in the table.
#[test]
fn a_text_file_changed_since_the_table_opened_refuses_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let by_data = table(&state, id, DATA);
    let by_texts = table(&state, id, USA);
    set(
        &state,
        by_texts.table_id,
        &[f("monsters"), Step::Index(0), f("display_name")],
        "Fox",
    );
    stage(&state, by_texts.table_id).unwrap();
    let before = kept(&state, id);
    set(
        &state,
        by_data.table_id,
        &[f("monsters"), Step::Index(0), f("level")],
        "71",
    );
    let refused = stage(&state, by_data.table_id).unwrap_err();
    assert!(
        refused.message.contains("Nothing was staged"),
        "{refused:?}"
    );
    assert_eq!(kept(&state, id), before);
    with_doc(&state, by_data.table_id, |doc| {
        assert!(doc.session.dirty());
        Ok(())
    })
    .unwrap();
}

/// Any number of files staged as one change; one file not as its caller read it refuses them all.
#[test]
fn files_staged_together_are_one_change_and_one_stale_file_refuses_all() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let archive = state.archive(id).unwrap();
    let part = |path: &str, bytes: &[u8]| {
        let at = entry(&state, id, path);
        let was = sha256(&archive.pack.read_entry(at).unwrap());
        Part {
            entry: at,
            was,
            bytes: bytes.to_vec(),
        }
    };
    let stale = Part {
        was: [7; 32],
        ..part(GER, b"three")
    };
    let refused = tables::stage_files(&state, id, vec![part(DATA, b"one"), stale]).unwrap_err();
    assert!(
        refused.message.contains("Nothing was staged"),
        "{refused:?}"
    );
    assert!(replaces(&kept(&state, id)).is_empty());

    let parts = vec![part(DATA, b"one"), part(USA, b"two"), part(GER, b"three")];
    tables::stage_files(&state, id, parts).unwrap().unwrap();
    let list = kept(&state, id);
    let together = replaces(&list);
    assert_eq!(together.len(), 3);
    assert!(
        together
            .iter()
            .all(|&(_, with)| with.is_some() && with == together[0].1)
    );
    assert_eq!(copy_of(&state, id, &list, entry(&state, id, GER)), b"three");
}

/// Real (`STUDIO_LEGACY_SAMPLES`): EP8's tables page lists `BinarySData`'s tables as the game's, each with its six
/// languages, the older `.SData` as shipped, and `BinarySData`'s quests as damaged: five of their six text files hold
/// 456 merchants where the quests have 459 (formats-audit.md, question 5), and opened by their data file or by one of
/// those text files they are read only and say why. `Npc\`'s quests, whose six languages fit, open editable; a table
/// opens in German by its German text file.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_episode_8_lists_its_two_sets_and_opens_the_damaged_quests_read_only() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP8").join("data.saf"))
        .unwrap()
        .id;
    let started = std::time::Instant::now();
    let list = tables::list(&state, id).unwrap();
    eprintln!("EP8's tables listed in {:?}", started.elapsed());
    assert!(list.ep8);
    let row = |path: &str| {
        (list.tables.iter())
            .find(|t| t.path.eq_ignore_ascii_case(path))
            .unwrap_or_else(|| panic!("{path} is not listed"))
    };
    let items = row(r"Data\BinarySData\DBItemData.SData");
    assert_eq!(items.set, TableSet::Game);
    let languages: Vec<&str> = items.texts.iter().map(|t| t.language.as_str()).collect();
    assert_eq!(languages, ["USA", "BRZ", "FRC", "GER", "ITA", "SPN"]);
    assert_eq!(row(r"Data\Item\Item.SData").set, TableSet::Shipped);
    assert_eq!(row(r"Data\Monster\Monster.MON").set, TableSet::Other);

    let live = row(r"Data\Npc\NpcQuest.SData");
    assert_eq!(live.set, TableSet::Game);
    assert_eq!(live.texts.len(), 6);
    assert!(live.damaged.is_none(), "{:?}", live.damaged);
    let damaged = row(r"Data\BinarySData\NpcQuest.SData");
    let why = damaged.damaged.as_deref().unwrap();
    assert!(why.contains("456 rows where NpcQuest has 459"), "{why}");
    let fit: Vec<&str> = (damaged.texts.iter())
        .filter(|t| t.misfit.is_none())
        .map(|t| t.language.as_str())
        .collect();
    assert_eq!(fit, ["FRANCE"], "{why}");

    let at = |file: &str| entry(&state, id, &format!(r"data\{file}"));
    for path in [
        r"BinarySData\NpcQuest.SData",
        r"BinarySData\NpcQuestTrans_USA.SData",
    ] {
        let info = block_on(open_table(&state, id, at(path))).unwrap();
        assert!(!info.editable, "{path}");
        assert_eq!(info.read_only_reason.as_deref(), Some(DAMAGED), "{path}");
    }
    for path in [r"Npc\NpcQuest.SData", r"BinarySData\DBItemText_GER.SData"] {
        let info = block_on(open_table(&state, id, at(path))).unwrap();
        assert!(
            info.editable && info.read_only_reason.is_none(),
            "{path}: {info:?}"
        );
    }
}

/// Real: `Npc\`'s quests in the sample, which is only read (every change goes to the change list in a
/// temporary profile). A quest added in English, then two taken out, reach all six languages: each save stages the data
/// file and the six text files as one change, and after it every language's NpcQuestTrans file opens with the quests
/// and holds as many of them, as the client checks.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_live_quests_add_and_remove_in_all_six_languages() {
    let Some(samples) = super::real_tests::samples() else {
        return;
    };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP8").join("data.saf"))
        .unwrap()
        .id;
    let info = table(&state, id, r"data\Npc\NpcQuest.SData");
    let quests = [f("quests")];
    let count = || {
        with_doc(&state, info.table_id, |doc| {
            Ok(doc.session.view(&quests, 0, 1, "", None, None)?.count)
        })
        .unwrap()
    };
    let all_fit = |when: &str| {
        let list = tables::list(&state, id).unwrap();
        let live = (list.tables.iter())
            .find(|t| t.path.eq_ignore_ascii_case(r"Data\Npc\NpcQuest.SData"))
            .unwrap();
        assert_eq!(live.texts.len(), 6, "{when}");
        for text in &live.texts {
            assert!(
                text.misfit.is_none(),
                "{when}: {}: {:?}",
                text.language,
                text.misfit
            );
        }
    };
    let was = count();
    with_edit(&state, info.table_id, |doc| {
        let at = doc.session.insert_row(&quests, None, None)?;
        doc.session
            .set(&[f("quests"), Step::Index(at), f("name")], "A test quest")?;
        Ok(())
    })
    .unwrap();
    let staged = stage(&state, info.table_id).unwrap();
    assert_eq!(staged.files.len(), 7, "{:?}", staged.files);
    let together = replaces(&kept(&state, id));
    assert!(
        together.len() == 7
            && together
                .iter()
                .all(|&(_, with)| with.is_some() && with == together[0].1)
    );
    assert_eq!(count(), was + 1);
    all_fit("after a quest was added");

    with_edit(&state, info.table_id, |doc| {
        let last = doc.session.view(&quests, 0, 1, "", None, None)?.count - 1;
        doc.session.remove_rows(&quests, &[last])?;
        doc.session.remove_rows(&quests, &[last - 1])?;
        Ok(())
    })
    .unwrap();
    let staged = stage(&state, info.table_id).unwrap();
    assert_eq!(staged.files.len(), 7, "{:?}", staged.files);
    assert_eq!(count(), was - 1);
    all_fit("after two quests were removed");
}

/// The guild house has no file in `BinarySData`: Episode 8's game reads the one in `Npc` (ps0032 0x57A500).
#[test]
fn episode_8s_guild_house_is_one_of_the_games_tables() {
    let dir = tempfile::tempdir().unwrap();
    let mut folders = ep8_client();
    folders[1].1.push(("GuildHouse.SData", vec![0; 648]));
    let (state, id) = opened(dir.path(), &folders);
    let list = tables::list(&state, id).unwrap();
    let house = (list.tables.iter()).find(|t| t.path.ends_with("GuildHouse.SData"));
    assert_eq!(house.unwrap().set, TableSet::Game);
}

/// Episode 8's item mall opened in its client has that game's checks: a product past the count is not shown.
#[test]
fn episode_8s_item_mall_opened_in_its_client_names_a_product_not_shown() {
    let head = |columns: &[&str]| {
        let mut out = vec![0; 0x80];
        out.extend((columns.len() as u32).to_le_bytes());
        for name in columns {
            out.push(name.len() as u8);
            out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
        }
        out.extend(1u32.to_le_bytes());
        out
    };
    let mut data = head(&["ProductCode", "goods_id"]);
    data.extend(b"\x02P1");
    data.extend(5i64.to_le_bytes());
    let mut text = head(&["ProductName", "text"]);
    text.extend(5i64.to_le_bytes());
    text.extend([0; 8]);
    let dir = tempfile::tempdir().unwrap();
    let files = vec![
        ("DBItemSellData.SData", data),
        ("DBItemSellText_USA.SData", text),
    ];
    let (state, id) = opened(dir.path(), &[("BinarySData", files)]);
    let mall = table(&state, id, r"BinarySData\DBItemSellData.SData");
    let told = with_doc(&state, mall.table_id, |doc| Ok(doc.session.validate())).unwrap();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].message.contains("goods id 5 and is not shown"));
}

/// The list is kept: asked again it is not made again, until a change is staged or the client opens again; each then
/// lists what is now. (Another code page makes it again too: with no project, it is the default one here.)
#[test]
fn the_list_is_kept_until_a_change_is_staged_or_the_client_opens_again() {
    let made = || tables::LISTS_MADE.with(std::cell::Cell::get);
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let quests = |state: &AppState| {
        let list = tables::list(state, id).unwrap();
        let row = list.tables.iter().find(|t| {
            t.path
                .eq_ignore_ascii_case(r"Data\BinarySData\NpcQuest.SData")
        });
        row.unwrap().damaged.is_some()
    };
    let first = made();
    assert!(quests(&state), "its English texts do not fit");
    assert!(quests(&state));
    assert_eq!(made(), first + 1, "asked again, it is kept");

    // Texts that fit, staged: the quests are no longer damaged.
    let usa = entry(&state, id, r"BinarySData\NpcQuestTrans_USA.SData");
    let was = sha256(&state.archive(id).unwrap().pack.read_entry(usa).unwrap());
    let fits = Part {
        entry: usa,
        was,
        bytes: trans(0),
    };
    tables::stage_files(&state, id, vec![fits])
        .unwrap()
        .unwrap();
    assert!(!quests(&state), "staged texts that fit");
    assert_eq!(made(), first + 2);
    assert!(!quests(&state));
    assert_eq!(made(), first + 2);

    // The client opened again: another archive under the same id.
    let archive = state.archive(id).unwrap();
    let again = crate::state::OpenArchive {
        pack: studio_formats::archive::ClientArchive::from_sah_with_keys(
            archive.pack.path(),
            crate::legacy::build_pin::is_at,
            &[],
        )
        .unwrap(),
        rows: archive.rows.clone(),
        canonical: archive.canonical.clone(),
    };
    state
        .archives
        .write()
        .unwrap()
        .insert(id, std::sync::Arc::new(again));
    assert!(!quests(&state));
    assert_eq!(made(), first + 3, "opened again");
}
