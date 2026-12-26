//! What a user asked of a table's code page, run through the app: a made-up `Cash.SData` of a Chinese client opens
//! right with no choice made; each language file of a table keeps its own page; another file's texts are shown and
//! taken in its own page; a page chosen by hand can be taken back and is kept; and texts that may be wrong are said.
//! Every file here is made up: no game's file was read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use studio_formats::sdata::cash::{CashFile, CashRecord, HEAD};
use studio_formats::sdata::envelope;
use studio_formats::sdata::ep8_translations::Gap;
use studio_formats::tables::Step;
use studio_formats::tables::text::CODE_PAGES;
use tauri::async_runtime::block_on;

use super::super::ep8_tests::ep8;
use super::super::tests::{client_of, entry, state};
use super::*;
use crate::checks::graph;
use crate::commands::compare::{self, Other};
use crate::commands::legacy_open::open;
use crate::commands::table_files::{open_file, save_file};
use crate::commands::tables::{
    ImportChoices, TableInfo, close_table, import_plan, open_table, stage, with_doc, with_edit,
};
use crate::legacy::route::pages::{reset_pages, set_pages, set_table_page};
use crate::legacy::translate::{Sheet, sheet};
use crate::legacy::translations::rows;

/// The first name of the report, as its bytes and as it should read.
const FIRST: (&[u8], &str) = (
    b"\xC8\xAB\xC4\xDC\xBB\xD6\xB8\xB4\xC9\xF1\xCB\xAE\x28\x32\x35\x35\x29",
    "全能恢复神水(255)",
);
const SWIFT: (&[u8], &str) = (
    b"\xD1\xB8\xBC\xB2\xD2\xA9\xCB\xAE\x28\x38\x29",
    "迅疾药水(8)",
);
const ONE_DAY: (&[u8], &str) = (
    b"\xB8\xB1\xB1\xBE\xB5\xD8\xCD\xBC\xBE\xED\xD6\xE1\x28\x31\xCC\xEC\x29",
    "副本地图卷轴(1天)",
);
const THREE_DAYS: (&[u8], &str) = (
    b"\xB8\xB1\xB1\xBE\xB5\xD8\xCD\xBC\xBE\xED\xD6\xE1\x28\x33\xCC\xEC\x29",
    "副本地图卷轴(3天)",
);
const ABOUT: (&[u8], &str) = (
    b"\xCB\xB2\xBC\xE4\xBB\xD6\xB8\xB4HP,SP,MP\xB8\xF775%.",
    "瞬间恢复HP,SP,MP各75%.",
);

pub(super) const CHINESE: [&str; 8] = [
    "骑士之剑",
    "守护者的铠甲",
    "精钢长戟",
    "使用后三十分钟内提高移动速度，死亡后效果消失。",
    "仓库扩展卷轴",
    "小型复活符石",
    "刺客匕首",
    "翡翠手镯",
];

pub(super) const KOREAN: [&str; 8] = [
    "기사의 검",
    "체력 회복 물약",
    "이 아이템은 사용할 수 없습니다",
    "수호자의 갑옷",
    "사냥꾼의 석궁",
    "사용 후 삼십 분 동안 이동 속도가 증가합니다",
    "창고 확장 주문서",
    "작은 부활의 돌",
];

/// A name with one spelling in both pages, whose bytes differ: 大王 in GBK and in EUC-KR.
pub(super) const BOTH: &str = "大王";

pub(super) const CASH: &str = r"data\Cash.SData";

pub(super) fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

pub(super) fn stored(label: &str, texts: &[&str]) -> Vec<Vec<u8>> {
    let page = CodePage::from_label(label).unwrap();
    let one = |t: &&str| page.encode_exact(t).unwrap();
    texts.iter().map(one).collect()
}

/// A made-up `Cash.SData`, enveloped, with a product for each code, name and description.
fn cash(products: &[(String, Vec<u8>, Vec<u8>)]) -> Vec<u8> {
    let product = |(i, (code, name, about)): (usize, &(String, Vec<u8>, Vec<u8>))| {
        let mut head = [0; HEAD];
        head[..4].copy_from_slice(&(i as u32 + 1).to_le_bytes());
        let ended = |t: &[u8]| [t, b"\0"].concat();
        CashRecord {
            head,
            texts: [ended(name), ended(code.as_bytes()), ended(about)],
        }
    };
    let products = products.iter().enumerate().map(product).collect();
    envelope::seal(&CashFile { products }.write().unwrap()).unwrap()
}

/// A made-up `Cash.SData` with a product for each of `names`, `Made_1` and on.
pub(super) fn cash_named(names: &[Vec<u8>]) -> Vec<u8> {
    let one = |(i, name): (usize, &Vec<u8>)| (format!("Made_{}", i + 1), name.clone(), Vec::new());
    cash(&names.iter().enumerate().map(one).collect::<Vec<_>>())
}

/// The made-up table in the place of the reported one: 271 products, mostly plain, the first 30 with plain names, the
/// reported products where the report has them, and [`CHINESE`] among the rest.
fn reported() -> Vec<u8> {
    let mut all: Vec<(String, Vec<u8>, Vec<u8>)> = (0..271)
        .map(|i| {
            (
                format!("Made_{i:05}"),
                format!("Etain Potion {i}").into_bytes(),
                Vec::new(),
            )
        })
        .collect();
    let given = [
        (17, "Drug_00004", FIRST.0, ABOUT.0),
        (20, "Drug_00007", SWIFT.0, &b""[..]),
        (62, "Special_00005", ONE_DAY.0, b""),
        (63, "Special_00006", THREE_DAYS.0, b""),
    ];
    for (at, code, name, about) in given {
        all[at] = (code.to_owned(), name.to_vec(), about.to_vec());
    }
    for (i, name) in stored("GBK", &CHINESE).into_iter().enumerate() {
        all[100 + i * 20].1 = name;
    }
    cash(&all)
}

/// The text of each row of `list` in `column`, of the rows `filter` keeps.
pub(super) fn texts(
    state: &AppState,
    table: u64,
    list: &str,
    column: &str,
    filter: &str,
) -> Vec<String> {
    with_doc(state, table, |doc| {
        let view = (doc.session).view(&[f(list)], 0, 1000, filter, None, None)?;
        let at = view.columns.iter().position(|c| c.key == column).unwrap();
        Ok(view.rows.iter().map(|r| r.cells[at].text.clone()).collect())
    })
    .unwrap()
}

pub(super) fn table(state: &AppState, id: u64, path: &str) -> TableInfo {
    block_on(open_table(state, id, entry(state, id, path))).unwrap()
}

pub(super) fn told(info: &TableInfo) -> (&str, PageFrom, bool) {
    (&info.code_page, info.page_from, info.page_unsure)
}

pub(super) fn now(state: &AppState, table: u64) -> (&'static str, PageFrom) {
    with_doc(state, table, |doc| {
        Ok((doc.session.code_page.label(), doc.page_told.from))
    })
    .unwrap()
}

/// The reported texts are read, and found, in the table open as `info`, with no page chosen.
fn reads_as_reported(state: &AppState, info: &TableInfo) {
    assert_eq!(told(info), ("GBK", PageFrom::Texts, false));
    let id = info.table_id;
    let column = |key: &str| texts(state, id, "products", key, "");
    let (codes, names) = (column("code"), column("name"));
    assert_eq!(names.len(), 271);
    for (at, code, name) in [
        (17, "Drug_00004", FIRST.1),
        (20, "Drug_00007", SWIFT.1),
        (62, "Special_00005", ONE_DAY.1),
        (63, "Special_00006", THREE_DAYS.1),
    ] {
        assert_eq!((&codes[at][..], &names[at][..]), (code, name));
    }
    assert_eq!(column("text90")[17], ABOUT.1);
    assert_eq!(names[0], "Etain Potion 0");
    // Searched for before any page is chosen.
    assert_eq!(texts(state, id, "products", "name", "恢复"), [FIRST.1]);
    assert!(!with_doc(state, id, |doc| Ok(doc.session.dirty())).unwrap());
}

/// The reported case, in a made-up file with the reported bytes: read right on the first open, from the disk and from
/// a client, beside a same-named file of a client in another language, whichever is opened first.
#[test]
fn a_made_up_cash_file_with_the_reported_names_reads_right_on_the_first_open() {
    let dir = tempfile::tempdir().unwrap();
    let loose = dir.path().join("Cash.SData");
    std::fs::write(&loose, reported()).unwrap();
    for first in ["zh", "ko"] {
        let state = state(&dir.path().join(first).join("profile"));
        reads_as_reported(&state, &open_file(&state, &loose).unwrap());
        let client = |name: &str, file: Vec<u8>| {
            let at = dir.path().join(first).join(name);
            let sah = client_of(&at, &[("data", vec![("Cash.SData", file)])]);
            open(&state, &sah).unwrap().id
        };
        let zh = client("zh", reported());
        let ko = client("ko", cash_named(&stored("EUC-KR", &KOREAN)));
        let order = if first == "zh" { [zh, ko] } else { [ko, zh] };
        for id in order {
            table(&state, id, CASH);
        }
        let korean = table(&state, ko, CASH);
        assert_eq!(told(&korean), ("EUC-KR", PageFrom::Texts, false));
        assert_eq!(
            texts(&state, korean.table_id, "products", "name", ""),
            KOREAN
        );
        reads_as_reported(&state, &table(&state, zh, CASH));
    }
    assert!(std::fs::read(&loose).unwrap() == reported());
}

pub(super) const DATA: &str = r"BinarySData\DBMonsterData.SData";
pub(super) const USA: &str = r"BinarySData\DBMonsterText_USA.SData";
pub(super) const GER: &str = r"BinarySData\DBMonsterText_GER.SData";

/// A made-up Episode 8 monster text file: monster 0 and on named by `names`.
pub(super) fn names_file(names: &[Vec<u8>]) -> Vec<u8> {
    let mut out = ep8(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(names.len() as u32).to_le_bytes());
    for (id, name) in names.iter().enumerate() {
        out.extend_from_slice(&(id as i64).to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name);
    }
    out
}

/// [`languages`], the first with every name of [`CHINESE`] (GBK).
pub(super) fn two_languages(dir: &Path, other: &[Vec<u8>]) -> (AppState, u64) {
    languages(dir, &stored("GBK", &CHINESE), other)
}

/// The files of a made-up Episode 8 monster table, by name: eight monsters, named by `first` in the language file the
/// table opens with (USA) and by `other` in the second (GER).
pub(super) fn monster_files(first: &[Vec<u8>], other: &[Vec<u8>]) -> Vec<(&'static str, Vec<u8>)> {
    let ids: Vec<[i64; 5]> = (0..8).map(|id| [id, 100, 1, 0, 1]).collect();
    let ids: Vec<&[i64]> = ids.iter().map(|r| r.as_slice()).collect();
    vec![
        (
            "DBMonsterData.SData",
            ep8(&["id", "hp", "level", "only_ep8", "image"], &ids),
        ),
        ("DBMonsterText_USA.SData", names_file(first)),
        ("DBMonsterText_GER.SData", names_file(other)),
    ]
}

/// A made-up Episode 8 client in `dir`: eight monsters named by `first` in the language file it opens with, and by
/// `other` in the second.
pub(super) fn languages(dir: &Path, first: &[Vec<u8>], other: &[Vec<u8>]) -> (AppState, u64) {
    let state = state(&dir.join("profile"));
    let files = monster_files(first, other);
    let sah = client_of(&dir.join("EP8"), &[("BinarySData", files)]);
    let id = open(&state, &sah).unwrap().id;
    (state, id)
}

/// The first eight texts of language `at` of the sheet.
fn language(sheet: &Sheet, at: usize) -> Vec<&str> {
    let texts = sheet.languages[at].texts.iter().take(8);
    texts.map(|t| t.as_deref().unwrap_or_default()).collect()
}

/// Each language file that tells its page is read in it: what is built already.
#[test]
fn the_sheet_reads_each_made_up_language_file_in_the_page_its_own_texts_tell() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN));
    let found = sheet(&state, id, entry(&state, id, DATA)).unwrap();
    assert_eq!(language(&found, 0), CHINESE);
    assert_eq!(language(&found, 1), KOREAN);
}

/// A language file with too few texts to tell its page, given one by hand in its own table: the sheet reads it so.
#[test]
fn the_sheet_reads_a_language_file_in_the_page_chosen_for_it_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN[..1]));
    let of_ger = table(&state, id, GER).table_id;
    assert_eq!(set_pages(&state, &[of_ger], "EUC-KR").unwrap()[0].why, None);
    assert_eq!(
        texts(&state, of_ger, "monsters", "display_name", "")[0],
        KOREAN[0],
        "the table itself"
    );
    let found = sheet(&state, id, entry(&state, id, DATA)).unwrap();
    assert_eq!(language(&found, 0), CHINESE, "the other language");
    assert_eq!(language(&found, 1)[0], KOREAN[0], "the sheet");
}

/// The sheet gives a language it is unsure of a page of its own, for that language's file alone (the client's page
/// keeps its meaning, the page of all its tables): that must not read the languages that were right in another page.
#[test]
fn a_page_set_for_one_language_of_the_sheet_leaves_the_others_as_they_read() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN[..1]));
    let at = entry(&state, id, DATA);
    assert_eq!(language(&sheet(&state, id, at).unwrap(), 0), CHINESE);
    let ger = entry(&state, id, GER);
    let set = set_table_page(&state, id, ger, Some("EUC-KR")).unwrap();
    assert_eq!((&set.code_page[..], set.from), ("EUC-KR", PageFrom::Table));
    let found = sheet(&state, id, at).unwrap();
    assert_eq!(language(&found, 1)[0], KOREAN[0], "the language it was for");
    assert_eq!(language(&found, 0), CHINESE, "the language that was right");
}

/// A row added in one language reaches the other in that file's own page, or the save is refused: its bytes are never
/// put as they are into a file of another page.
#[test]
fn a_row_added_in_one_language_is_not_put_into_another_in_the_wrong_page() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN));
    let chinese = table(&state, id, USA).table_id;
    with_edit(&state, chinese, |doc| {
        let at = doc.session.insert_row(&[f("monsters")], None, None)?;
        let name = [f("monsters"), Step::Index(at), f("display_name")];
        Ok(doc.session.set(&name, BOTH)?)
    })
    .unwrap();
    // The name has letters in both pages: the save goes through, and the other file has it in its own page.
    stage(&state, chinese).unwrap();
    close_table(&state, chinese, true).unwrap();
    let korean = table(&state, id, GER);
    assert_eq!(korean.code_page, "EUC-KR");
    let names = texts(&state, korean.table_id, "monsters", "display_name", "");
    assert_eq!(names[..8], KOREAN);
    assert_eq!(names[8], BOTH);
}

/// A new row's name that the other language's page has no letters for refuses the save, naming that file: nothing is
/// staged, and the edit stays in the table.
#[test]
fn a_row_whose_name_another_languages_page_cannot_write_refuses_the_save() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN));
    let chinese = table(&state, id, USA).table_id;
    // Simplified characters, which GBK has and EUC-KR has not.
    let only_chinese = "这还没译";
    assert!(
        CodePage::from_label("EUC-KR")
            .unwrap()
            .encode_exact(only_chinese)
            .is_err()
    );
    with_edit(&state, chinese, |doc| {
        let at = doc.session.insert_row(&[f("monsters")], None, None)?;
        let name = [f("monsters"), Step::Index(at), f("display_name")];
        Ok(doc.session.set(&name, only_chinese)?)
    })
    .unwrap();
    let refused = stage(&state, chinese).unwrap_err().message;
    assert!(refused.contains("DBMonsterText_GER.SData"), "{refused}");
    assert!(refused.contains("Nothing was staged"), "{refused}");
    assert!(with_doc(&state, chinese, |doc| Ok(doc.session.dirty())).unwrap());
    let korean = table(&state, id, GER);
    let names = texts(&state, korean.table_id, "monsters", "display_name", "");
    assert_eq!(names, KOREAN, "the other language's file is as it was");
}

/// Two made-up clients with a mall table each, one in Chinese and one in Korean, the Chinese one open; the comparison
/// with the other, started.
fn compared(dir: &Path) -> (AppState, u64, u64) {
    let state = state(&dir.join("profile"));
    let client = |name: &str, names: &[Vec<u8>]| {
        let files = vec![("Cash.SData", cash_named(names))];
        open(&state, &client_of(&dir.join(name), &[("data", files)]))
            .unwrap()
            .id
    };
    let mut korean = KOREAN;
    korean[0] = BOTH;
    let zh = client("zh", &stored("GBK", &CHINESE));
    let ko = client("ko", &stored("EUC-KR", &korean));
    let index = |id| hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    let open_table = table(&state, zh, CASH);
    assert_eq!(open_table.code_page, "GBK");
    let other = Other::Entry {
        archive_id: ko,
        entry: entry(&state, ko, CASH),
        index: index(ko),
        own: index(zh),
    };
    let run = compare::start(&state, open_table.table_id, &other)
        .unwrap()
        .run;
    (state, open_table.table_id, run)
}

#[test]
fn a_comparison_shows_the_other_clients_texts_in_the_page_that_client_tells() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, run) = compared(dir.path());
    let found = compare::page(&state, id, run, 0, 100).unwrap();
    let names = found.changes.iter().filter(|c| c.field == "name");
    let (was, now): (Vec<&str>, Vec<&str>) = names.map(|c| (&c.was[..], &c.now[..])).unzip();
    assert_eq!(now, CHINESE);
    assert_eq!(was[0], BOTH);
    assert_eq!(was[1..], KOREAN[1..]);
}

/// A line taken from a table of another page is the text the other table shows, or is refused.
#[test]
fn a_line_taken_from_another_client_is_the_text_that_client_shows() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id, run) = compared(dir.path());
    let found = compare::page(&state, id, run, 0, 100).unwrap();
    let line = found.changes.iter().find(|c| c.field == "name").unwrap();
    // The first name of the other table has letters in this table's page too: it is taken, as the text it shows.
    assert_eq!(line.was, BOTH);
    compare::take(&state, id, run, found.revision, line.kind, &line.path).unwrap();
    assert_eq!(texts(&state, id, "products", "name", "")[0], BOTH);
}

#[test]
fn find_reads_each_made_up_language_file_in_its_own_page() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN));
    graph::build(&state, id, &AtomicBool::new(false), &mut |_, _| {})
        .unwrap()
        .unwrap();
    let (index, _) = graph::kept(&state, id).unwrap().unwrap();
    assert!(index.find_text(CHINESE[0], None, 5).found > 0, "Chinese");
    assert!(index.find_text(KOREAN[0], None, 5).found > 0, "Korean");
}

/// The report's rows show the compared language's texts: Korean's here, for a monster Chinese has no name for.
#[test]
fn the_translations_report_shows_each_made_up_language_in_its_own_page() {
    let dir = tempfile::tempdir().unwrap();
    let chinese = stored("GBK", &CHINESE[..7]);
    let (state, id) = languages(dir.path(), &chinese, &stored("EUC-KR", &KOREAN));
    let at = entry(&state, id, DATA);
    let missing = rows(&state, id, at, ("GER", "USA"), Gap::Missing, (0, 10)).unwrap();
    assert_eq!(
        (missing.total, &missing.rows[0].base[0][..]),
        (1, KOREAN[7])
    );
}

/// The import of a language file shows a sample before anything is taken: in the file's own page.
#[test]
fn the_import_of_a_made_up_language_file_shows_it_in_its_own_page() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = two_languages(dir.path(), &stored("EUC-KR", &KOREAN));
    let chinese = table(&state, id, USA).table_id;
    let file = dir.path().join("DBMonsterText_GER.SData");
    std::fs::write(&file, names_file(&stored("EUC-KR", &KOREAN))).unwrap();
    let choices = ImportChoices {
        format: None,
        header: None,
        mapping: None,
        add: false,
    };
    let plan = import_plan(&state, chinese, &[f("monsters")], &file, &choices).unwrap();
    assert_eq!(plan.sample[0][1], KOREAN[0], "{:?}", plan.skipped);
}

/// Texts of a made-up mall file on the disk, open in the page they tell.
pub(super) fn loose(dir: &Path, names: &[Vec<u8>]) -> (AppState, PathBuf, TableInfo) {
    let state = state(&dir.join("profile"));
    let path = dir.join("Cash.SData");
    std::fs::write(&path, cash_named(names)).unwrap();
    let info = open_file(&state, &path).unwrap();
    (state, path, info)
}

/// Automatic has a call of its own (`table_reset_pages`): the table takes the page it would open in, and its choice is
/// kept no more.
#[test]
fn a_page_chosen_by_hand_for_one_table_can_be_given_back_to_automatic() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let id = info.table_id;
    assert_eq!(set_pages(&state, &[id], "EUC-KR").unwrap()[0].why, None);
    let reset = reset_pages(&state, &[id]);
    assert_eq!((&reset[0].why, &reset[0].not_kept), (&None, &None));
    assert_eq!(now(&state, id), ("GBK", PageFrom::Texts));
    close_table(&state, id, true).unwrap();
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("GBK", PageFrom::Texts, false));
}

#[test]
fn a_page_chosen_by_hand_for_one_table_is_kept_when_it_is_closed_and_opened_again() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let id = info.table_id;
    assert_eq!(set_pages(&state, &[id], "EUC-KR").unwrap()[0].why, None);
    close_table(&state, id, true).unwrap();
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
}

/// A made-up table written in UTF-8: UTF-8 is offered, and the table opens in it by its own texts. The fourth name is
/// longer than the 50 bytes a mall name has, so the file holds it cut inside its last letter: that does not hide the
/// page, the name is shown as its bytes, and every other name as it was written.
#[test]
fn a_made_up_table_in_utf_8_can_be_read_in_a_page_that_is_offered() {
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<Vec<u8>> = CHINESE.iter().map(|t| t.as_bytes().to_vec()).collect();
    assert!(names[3].len() > 50 && std::str::from_utf8(&names[3][..50]).is_err());
    let (state, _, info) = loose(dir.path(), &names);
    assert!(CODE_PAGES.iter().any(|(label, _)| *label == "UTF-8"));
    assert_eq!(told(&info), ("UTF-8", PageFrom::Texts, false));
    let shown = texts(&state, info.table_id, "products", "name", "");
    assert_eq!(shown.len(), CHINESE.len());
    for (at, (shown, written)) in shown.iter().zip(CHINESE).enumerate() {
        match at {
            3 => assert!(shown.starts_with("#E4 BD BF"), "{shown}"),
            _ => assert_eq!(shown, written),
        }
    }
}

/// A table mostly in one language with a row left in another: the row reads wrong, so the table says so.
#[test]
fn a_made_up_table_with_a_row_in_another_page_says_its_texts_may_be_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let mut names = stored("GBK", &CHINESE);
    names.extend(stored("EUC-KR", &KOREAN[..1]));
    let (state, _, info) = loose(dir.path(), &names);
    let shown = texts(&state, info.table_id, "products", "name", "");
    assert_eq!(shown[..8], CHINESE);
    assert_ne!(shown[8], KOREAN[0]);
    assert!(info.page_unsure, "the last name shows as {}", shown[8]);
}

/// The client cuts a mall name at 50 bytes: one longer is refused, naming the row, the field and the problem, and the
/// file stays.
#[test]
fn a_mall_name_that_is_too_long_is_refused_by_row_field_and_length() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let before = std::fs::read(&path).unwrap();
    let name = [f("products"), Step::Index(3), f("name")];
    let long = "神".repeat(26);
    // The name can be typed; it is the save that refuses it.
    with_edit(&state, info.table_id, |doc| {
        Ok(doc.session.set(&name, &long)?)
    })
    .unwrap();
    let refused = save_file(&state, info.table_id).unwrap_err().message;
    assert!(std::fs::read(&path).unwrap() == before);
    assert!(
        refused.contains("products[3] name"),
        "row and field: {refused}"
    );
    assert!(
        refused.contains("products 3: the name is longer than 50 bytes"),
        "problem: {refused}"
    );
    assert!(refused.contains("nothing was saved"), "{refused}");
    assert!(with_doc(&state, info.table_id, |doc| Ok(doc.session.dirty())).unwrap());
}
