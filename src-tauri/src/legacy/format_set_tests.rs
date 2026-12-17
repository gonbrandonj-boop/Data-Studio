//! A client's table changed into a format of several files (Episode 8's BinarySData, or Episode 8's
//! quests with their six text files) goes into its own client as one change of its list, over the client's own files
//! of those names, and Undo takes it back whole. The staged bytes are those the new-file path
//! writes over a folder of the same files. A file the client lacks, or one of the set that does not read, stages
//! nothing; a client whose index is not Episode 8's takes it with a warning.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::{Kind, envelope, episode};
use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::changes::{self, Change, ChangeList};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::quest_format_tests::ep6_file;
use super::route::ep8_tests::{ep8, monsters, names};
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::table_format::switch::format_menu;
use crate::commands::table_format::{FormatResult, FormatTo, change_format, format_targets};
use crate::commands::tables::{open_table, stage, with_doc, with_edit};
use crate::state::AppState;

const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];
const QUEST_LANGUAGES: [&str; 6] = ["BRAZIL", "FRANCE", "GERMANY", "ITALY", "SPAIN", "USA"];

/// Files of a folder, by name.
type Files = Vec<(String, Vec<u8>)>;

/// DBItemData of `items`: type, id, level and cast time.
fn db_items(items: &[[i64; 4]]) -> Vec<u8> {
    let rows: Vec<&[i64]> = items.iter().map(|r| &r[..]).collect();
    ep8(&["itemtype", "itemtypeid", "level", "casttime"], &rows)
}

/// A DBItemText file naming each item of `items` (type, id, name) `<name> <lang>`.
fn item_texts(lang: &str, items: &[(i64, i64, &str)]) -> Vec<u8> {
    let mut out = ep8(&["itemtype", "itemtypeid", "itemname", "text"], &[]);
    out.truncate(out.len() - 4);
    out.extend((items.len() as u32).to_le_bytes());
    for (kind, id, name) in items {
        out.extend(kind.to_le_bytes());
        out.extend(id.to_le_bytes());
        for text in [format!("{name} {lang}").into_bytes(), Vec::new()] {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text);
        }
    }
    out
}

/// Episode 8's seven item files: items 1:1 and 1:2, the second with a cast time.
fn item_set() -> Files {
    let items = [(1, 1, "Sword"), (1, 2, "Axe")];
    let mut files = vec![(
        "DBItemData.SData".to_owned(),
        db_items(&[[1, 1, 3, 0], [1, 2, 4, 700]]),
    )];
    for l in LANGUAGES {
        files.push((format!("DBItemText_{l}.SData"), item_texts(l, &items)));
    }
    files
}

/// Episode 8's legacy Item.SData with item 1:1 alone, as BinarySData's own make it.
pub(crate) fn item_sdata() -> Vec<u8> {
    let source = [
        ("DBItemData.SData".to_owned(), db_items(&[[1, 1, 3, 0]])),
        (
            "DBItemText_USA.SData".to_owned(),
            item_texts("USA", &[(1, 1, "Sword")]),
        ),
    ];
    let made = episode::change(Kind::Item, &source, "ep8", None, &[]).unwrap();
    made.outputs[0].bytes.clone()
}

/// Episode 8's seven monster files: monster 0, named in each language.
fn monster_set() -> Files {
    let mut files = vec![("DBMonsterData.SData".to_owned(), monsters())];
    for l in LANGUAGES {
        files.push((
            format!("DBMonsterText_{l}.SData"),
            names(format!("Wolf {l}").as_bytes()),
        ));
    }
    files
}

/// Episode 8's quests with no NPC and no quest, and their six text files; `misfit`, a language whose file holds one
/// merchant, which does not fit them.
fn quest_set(misfit: Option<&str>) -> Files {
    let body = vec![0; 4 * (13 + 2 * 256 * 256 + 1)];
    let mut files = vec![("NpcQuest.SData".to_owned(), body)];
    for l in QUEST_LANGUAGES {
        let mut trans = u32::from(misfit == Some(l)).to_le_bytes().to_vec();
        trans.resize(4 * 14, 0);
        files.push((format!("NpcQuestTrans_{l}.SData"), trans));
    }
    files
}

/// An old client in `dir` (Episode 8's folders, version 0) holding `folders`, open in a new state.
fn client(dir: &Path, folders: &[(&str, &Files)]) -> (AppState, u64) {
    let listed: Vec<_> = (folders.iter())
        .map(|(folder, files)| {
            let files = files.iter().map(|(n, b)| (n.as_str(), b.clone()));
            (*folder, files.collect::<Vec<_>>())
        })
        .collect();
    let state = state(&dir.join("profile"));
    let sah = client_of(&dir.join("EP8"), &listed);
    let id = open(&state, &sah).unwrap().id;
    (state, id)
}

/// The table of the client's entry `path`, opened.
fn table(state: &AppState, id: u64, path: &str) -> u64 {
    block_on(open_table(state, id, entry(state, id, path)))
        .unwrap()
        .table_id
}

/// The Replaces of `list`: each entry and the first change of its set.
fn replaces(list: &ChangeList) -> Vec<(usize, Option<u64>)> {
    (list.changes.iter())
        .filter_map(|s| match &s.change {
            Change::Replace { entry, .. } => Some((*entry, s.with)),
            _ => None,
        })
        .collect()
}

/// The copy the list keeps for entry `at`.
fn copy_of(state: &AppState, id: u64, at: usize) -> Vec<u8> {
    let list = kept(state, id);
    let file = (list.changes.iter())
        .find_map(|s| match &s.change {
            Change::Replace { entry, copy, .. } if *entry == at => Some(copy.file.clone()),
            _ => None,
        })
        .unwrap();
    std::fs::read(work(state, id).join("changes").join(file)).unwrap()
}

/// Nothing staged and no copy left in the place's folder.
fn nothing_staged(state: &AppState, id: u64) {
    assert!(kept(state, id).changes.is_empty());
    let copies = work(state, id).join("changes");
    let left = std::fs::read_dir(&copies).map_or(0, Iterator::count);
    assert_eq!(left, 0, "{}", copies.display());
}

/// The table `table` changed into `target` into its client: what it said, after a dry run that stages nothing and
/// lists what the format cannot hold.
fn into_client(state: &AppState, id: u64, table: u64, target: &str) -> FormatResult {
    let dry = change_format(state, table, target, &FormatTo::Client, true).unwrap();
    assert!(dry.staged.is_none() && !dry.added);
    assert!(
        kept(state, id).changes.is_empty(),
        "a dry run stages nothing"
    );
    change_format(state, table, target, &FormatTo::Client, false).unwrap()
}

/// The set `files` of the client's folder `folder` was staged as one change, each file as the new-file path writes the
/// table over a folder of the same files; Undo takes every file back.
fn one_change_as_new_files(
    dir: &Path,
    (state, id, table): (&AppState, u64, u64),
    (folder, files): (&str, &Files),
    target: &str,
    changed: usize,
) {
    let entries: Vec<usize> = (files.iter())
        .map(|(name, _)| entry(state, id, &format!(r"{folder}\{name}")))
        .collect();
    let list = kept(state, id);
    let together = replaces(&list);
    assert_eq!(together.len(), changed, "{list:?}");
    assert!(together.iter().all(|&(at, _)| entries.contains(&at)));
    if changed > 1 {
        let group = together[0].1;
        assert!(group.is_some() && together.iter().all(|&(_, with)| with == group));
    }

    let base = dir.join("base");
    std::fs::create_dir_all(&base).unwrap();
    for (name, bytes) in files {
        std::fs::write(base.join(name), bytes).unwrap();
    }
    let out = dir.join("new");
    std::fs::create_dir_all(&out).unwrap();
    let to = FormatTo::NewFile {
        dir: Some(out),
        base: Some(base),
    };
    let made = change_format(state, table, target, &to, false).unwrap();
    assert_eq!(made.written.len(), files.len());
    for ((name, was), &at) in files.iter().zip(&entries) {
        let written = (made.written.iter())
            .find(|w| w.path.ends_with(name))
            .unwrap();
        let new = std::fs::read(&written.path).unwrap();
        let staged = together.iter().any(|&(e, _)| e == at);
        let now = if staged {
            copy_of(state, id, at)
        } else {
            was.clone()
        };
        assert!(now == new, "{name}: the staged bytes are the new file's");
    }

    changes::undo(state, id, list.changes[0].id).unwrap();
    assert!(kept(state, id).changes.is_empty());
    for ((name, was), &at) in files.iter().zip(&entries) {
        let now = super::route::bytes_now(state, id, at).unwrap();
        assert!(now == *was, "{name}: Undo gives it back");
    }
}

#[test]
fn an_item_table_goes_into_its_clients_binarysdata_as_one_change_that_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let set = item_set();
    let legacy: Files = vec![("Item.SData".to_owned(), item_sdata())];
    let (state, id) = client(dir.path(), &[("BinarySData", &set), ("Item", &legacy)]);
    let sah = std::fs::read(dir.path().join("EP8").join("data.sah")).unwrap();
    let saf = std::fs::read(dir.path().join("EP8").join("data.saf")).unwrap();
    let item = table(&state, id, r"Item\Item.SData");

    let targets = format_targets(&state, item).unwrap();
    let db = targets.targets.iter().find(|t| t.id == "ep8-db").unwrap();
    assert_eq!(
        db.replaces.as_deref(),
        Some(r"Data\BinarySData\DBItemData.SData and its six text files")
    );
    let one = targets.targets.iter().find(|t| t.id == "ep6").unwrap();
    assert_eq!(
        one.replaces, None,
        "a one-file format replaces the table's own"
    );

    let made = into_client(&state, id, item, "ep8-db");
    assert!(made.added && !made.taken && made.own_kept && made.written.is_empty());
    assert!(
        made.lost.iter().any(|l| l.contains("1:2")),
        "item 1:2, which the table lacks, is listed: {:?}",
        made.lost
    );
    let staged = made.staged.unwrap();
    assert_eq!(staged.files.len(), 7, "{:?}", staged.files);
    let said: Vec<&str> = staged.warnings.iter().map(|w| w.message.as_str()).collect();
    assert!(
        said.iter().any(|w| w.contains("not known as Episode 8's")),
        "R-T33-12: a version-0 client takes it, with a warning: {said:?}"
    );
    assert_eq!(
        std::fs::read(dir.path().join("EP8").join("data.sah")).unwrap(),
        sah
    );
    assert!(std::fs::read(dir.path().join("EP8").join("data.saf")).unwrap() == saf);

    one_change_as_new_files(
        dir.path(),
        (&state, id, item),
        ("BinarySData", &set),
        "ep8-db",
        7,
    );
}

#[test]
fn a_monster_edit_goes_into_dbmonsterdata_alone_as_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let set = monster_set();
    let source = [
        (set[0].0.clone(), set[0].1.clone()),
        (set[6].0.clone(), set[6].1.clone()),
    ];
    let made = episode::change(Kind::Monster, &source, "ep8", None, &[]).unwrap();
    let legacy: Files = vec![("Monster.SData".to_owned(), made.outputs[0].bytes.clone())];
    let (state, id) = client(dir.path(), &[("BinarySData", &set), ("Monster", &legacy)]);
    let monster = table(&state, id, r"Monster\Monster.SData");
    let level = [
        Step::Field("monsters".to_owned()),
        Step::Index(0),
        Step::Field("level".to_owned()),
    ];
    with_edit(&state, monster, |doc| Ok(doc.session.set(&level, "9")?)).unwrap();

    let made = into_client(&state, id, monster, "ep8-db");
    assert!(made.added);
    assert_eq!(made.staged.unwrap().files, ["DBMonsterData.SData"]);
    one_change_as_new_files(
        dir.path(),
        (&state, id, monster),
        ("BinarySData", &set),
        "ep8-db",
        1,
    );
}

#[test]
fn episode_6s_quests_go_into_the_clients_npc_pair_as_one_change() {
    let dir = tempfile::tempdir().unwrap();
    let set = quest_set(None);
    let six: Files = vec![(
        "NpcQuest.SData".to_owned(),
        envelope::seal(&ep6_file().write()).unwrap(),
    )];
    let (state, id) = client(dir.path(), &[("Npc", &set), ("Ep6", &six)]);
    let quests = table(&state, id, r"Ep6\NpcQuest.SData");
    let targets = format_targets(&state, quests).unwrap();
    let ep8 = targets.targets.iter().find(|t| t.id == "ep8").unwrap();
    assert_eq!(
        ep8.replaces.as_deref(),
        Some(r"Data\Npc\NpcQuest.SData and its six text files")
    );

    let made = into_client(&state, id, quests, "ep8");
    // The table's own Ep6\NpcQuest.SData is not one of the set, and its Save goes on.
    assert!(made.added && made.own_kept);
    assert_eq!(made.staged.unwrap().files.len(), 7);
    one_change_as_new_files(dir.path(), (&state, id, quests), ("Npc", &set), "ep8", 7);
}

#[test]
fn a_set_the_client_lacks_a_file_of_or_with_a_file_that_does_not_read_stages_nothing() {
    let legacy: Files = vec![("Item.SData".to_owned(), item_sdata())];
    let mut lacking = item_set();
    lacking.retain(|(name, _)| name != "DBItemText_SPN.SData");
    let mut unread = item_set();
    unread[3].1 = b"not a table".to_vec();
    for (set, words) in [
        (
            lacking,
            r"this client has no Data\BinarySData\DBItemText_SPN.SData",
        ),
        (
            unread,
            r"(into this client over its Data\BinarySData\DBItemData.SData and its six text files). Nothing",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (state, id) = client(dir.path(), &[("BinarySData", &set), ("Item", &legacy)]);
        let item = table(&state, id, r"Item\Item.SData");
        for dry in [true, false] {
            let why = change_format(&state, item, "ep8-db", &FormatTo::Client, dry).unwrap_err();
            assert!(why.message.contains(words), "{}", why.message);
            nothing_staged(&state, id);
        }
    }

    // A text file of the client's quests that does not fit them refuses the whole set, naming it (R-T33d-2).
    let dir = tempfile::tempdir().unwrap();
    let set = quest_set(Some("GERMANY"));
    let six: Files = vec![("NpcQuest.SData".to_owned(), ep6_file().write())];
    let (state, id) = client(dir.path(), &[("Npc", &set), ("Ep6", &six)]);
    let quests = table(&state, id, r"Ep6\NpcQuest.SData");
    let why = change_format(&state, quests, "ep8", &FormatTo::Client, false).unwrap_err();
    assert!(
        why.message.contains("NpcQuestTrans_GERMANY.SData"),
        "{}",
        why.message
    );
    nothing_staged(&state, id);
}

/// A set over a file another tab holds unsaved edits of stages nothing and names that tab, which keeps its
/// edit; once that tab saves, the set stages.
#[test]
fn a_set_over_a_tab_with_unsaved_edits_stages_nothing_until_that_tab_saves() {
    let dir = tempfile::tempdir().unwrap();
    let set = monster_set();
    let source = [
        (set[0].0.clone(), set[0].1.clone()),
        (set[6].0.clone(), set[6].1.clone()),
    ];
    let made = episode::change(Kind::Monster, &source, "ep8", None, &[]).unwrap();
    let legacy: Files = vec![("Monster.SData".to_owned(), made.outputs[0].bytes.clone())];
    let (state, id) = client(dir.path(), &[("BinarySData", &set), ("Monster", &legacy)]);
    let level = [
        Step::Field("monsters".to_owned()),
        Step::Index(0),
        Step::Field("level".to_owned()),
    ];
    let db = table(&state, id, r"BinarySData\DBMonsterData.SData");
    with_edit(&state, db, |doc| Ok(doc.session.set(&level, "7")?)).unwrap();
    let monster = table(&state, id, r"Monster\Monster.SData");
    with_edit(&state, monster, |doc| Ok(doc.session.set(&level, "9")?)).unwrap();

    let title = with_doc(&state, db, |doc| Ok(doc.title.clone())).unwrap();
    let why = change_format(&state, monster, "ep8-db", &FormatTo::Client, false).unwrap_err();
    assert!(
        why.message.contains(&title) && why.message.contains("save or close them first"),
        "{}",
        why.message
    );
    nothing_staged(&state, id);
    assert!(
        with_doc(&state, db, |doc| Ok(doc.session.dirty())).unwrap(),
        "the edit stays"
    );

    stage(&state, db).unwrap();
    let made = change_format(&state, monster, "ep8-db", &FormatTo::Client, false).unwrap();
    assert!(made.added, "{:?}", made.staged);
}

/// An Episode 6 quest file with stray NpcQuestTrans files beside it is read as its one file, and its Format
/// menu ticks Episode 6 alone.
#[test]
fn an_old_quest_file_beside_stray_text_files_ticks_its_own_form_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut npc = quest_set(None);
    npc[0].1 = ep6_file().write();
    let (state, id) = client(dir.path(), &[("Npc", &npc)]);
    let quests = table(&state, id, r"Npc\NpcQuest.SData");
    let menu = format_menu(&state, quests).unwrap().items;
    let ticked: Vec<&str> = menu.iter().filter(|i| i.current).map(|i| i.id).collect();
    assert_eq!(ticked, ["ep6"], "{menu:?}");
}
