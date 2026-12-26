//! Acceptance, in the app: a client's table opens in the page its texts tell; a small table takes what its client's
//! large tables tell; a page chosen for a client is that client's alone and outlives its closing; a table with edits
//! keeps its page; what is typed in a told page is written in it; and no file changes because a page was told or chosen.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::super::tests::{client_of, entry, item_names, items_named, state};
use super::*;
use crate::commands::legacy_open::open;
use crate::commands::table_files::{open_file, save_file};
use crate::commands::tables::{TableInfo, open_table, set_code_page, with_doc};
use crate::legacy::route::pages::set_pages;

const CHINESE: [&str; 8] = [
    "全能恢复药水",
    "骑士之剑",
    "守护者的铠甲",
    "精钢长戟",
    "使用后三十分钟内提高移动速度，死亡后效果消失。",
    "仓库扩展卷轴",
    "小型复活符石",
    "刺客匕首",
];

const KOREAN: [&str; 8] = [
    "기사의 검",
    "체력 회복 물약",
    "이 아이템은 사용할 수 없습니다",
    "수호자의 갑옷",
    "사냥꾼의 석궁",
    "사용 후 삼십 분 동안 이동 속도가 증가합니다",
    "창고 확장 주문서",
    "작은 부활의 돌",
];

fn stored(label: &str, texts: &[&str]) -> Vec<Vec<u8>> {
    let page = CodePage::from_label(label).unwrap();
    texts
        .iter()
        .map(|t| page.encode_exact(t).unwrap())
        .collect()
}

const LARGE: &str = r"Item\Item.SData";
const SMALL: &str = r"Item\Item (2).SData";

/// An old client in `dir`: its item table named by `large`, when there is one, and a second, small item table named by
/// `small`, which is none of the tables a client's page is told from.
fn client(dir: &Path, large: Option<&[Vec<u8>]>, small: &[Vec<u8>]) -> PathBuf {
    let mut files = Vec::new();
    if let Some(names) = large {
        files.push(("Item.SData", items_named(names)));
    }
    files.push(("Item (2).SData", items_named(small)));
    client_of(dir, &[("Item", files)])
}

fn table(state: &AppState, id: u64, path: &str) -> TableInfo {
    block_on(open_table(state, id, entry(state, id, path))).unwrap()
}

/// The table's page, where it came from and whether its texts may be shown wrong, as the window is told.
fn told(info: &TableInfo) -> (&str, PageFrom, bool) {
    (&info.code_page, info.page_from, info.page_unsure)
}

fn now(state: &AppState, table: u64) -> (&'static str, PageFrom) {
    with_doc(state, table, |doc| {
        Ok((doc.session.code_page.label(), doc.page_told.from))
    })
    .unwrap()
}

fn files(dir: &Path) -> [Vec<u8>; 2] {
    ["data.sah", "data.saf"].map(|f| std::fs::read(dir.join(f)).unwrap())
}

fn type_name(state: &AppState, id: u64, name: &str) {
    let field = |f: &str| Step::Field(f.to_owned());
    let at = [field("items"), Step::Index(0), field("name_text")];
    with_doc(state, id, |doc| Ok(doc.session.set(&at, name)?)).unwrap();
}

#[test]
fn a_clients_table_opens_in_the_page_its_texts_tell_and_no_file_changes() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let at = dir.path().join("zh");
    let sah = client(
        &at,
        Some(&stored("GBK", &CHINESE)),
        &stored("GBK", &CHINESE[..1]),
    );
    let before = files(&at);
    let id = open(&state, &sah).unwrap().id;

    let large = table(&state, id, LARGE);
    assert_eq!(told(&large), ("GBK", PageFrom::Texts, false));
    assert_eq!(item_names(&state, large.table_id), [CHINESE[0], CHINESE[0]]);
    // One name is too little to tell a page: the small table takes what the client's large table told.
    let small = table(&state, id, SMALL);
    assert_eq!(told(&small), ("GBK", PageFrom::ClientTexts, false));
    assert_eq!(item_names(&state, small.table_id), [CHINESE[0], CHINESE[0]]);

    for t in [large.table_id, small.table_id] {
        assert!(!with_doc(&state, t, |doc| Ok(doc.session.dirty())).unwrap());
    }
    assert!(files(&at) == before);
}

#[test]
fn a_table_whose_page_nothing_tells_opens_as_before_and_says_when_it_may_be_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    // No large table, and one Chinese name: nothing tells the page.
    let sah = client(&dir.path().join("a"), None, &stored("GBK", &CHINESE[..1]));
    let id = open(&state, &sah).unwrap().id;
    assert_eq!(
        told(&table(&state, id, SMALL)),
        ("windows-1252", PageFrom::Default, true)
    );
    // Plain names say nothing and are shown right in any page.
    let plain = [b"Short Sword".to_vec(), b"Leather Cap".to_vec()];
    let sah = client(&dir.path().join("b"), Some(&plain), &plain);
    let id = open(&state, &sah).unwrap().id;
    for path in [LARGE, SMALL] {
        assert_eq!(
            told(&table(&state, id, path)),
            ("windows-1252", PageFrom::Default, false)
        );
    }
    // Western names that fit Windows-1252 are not said to be wrong.
    let german = stored("windows-1252", &["Weißer Bär", "Königin"]);
    let sah = client(&dir.path().join("c"), None, &german);
    let id = open(&state, &sah).unwrap().id;
    let info = table(&state, id, SMALL);
    assert_eq!(told(&info), ("windows-1252", PageFrom::Default, false));
    assert_eq!(
        item_names(&state, info.table_id),
        ["Weißer Bär", "Weißer Bär"]
    );
}

#[test]
fn a_page_chosen_for_a_client_is_that_clients_alone_and_outlives_its_closing() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (zh, ko) = (dir.path().join("zh"), dir.path().join("ko"));
    let chinese = client(
        &zh,
        Some(&stored("GBK", &CHINESE)),
        &stored("GBK", &CHINESE[..1]),
    );
    let korean = client(
        &ko,
        Some(&stored("EUC-KR", &KOREAN)),
        &stored("EUC-KR", &KOREAN[..1]),
    );
    let before = (files(&zh), files(&ko));
    let (a, b) = (
        open(&state, &chinese).unwrap().id,
        open(&state, &korean).unwrap().id,
    );
    let (of_a, of_b) = (
        table(&state, a, LARGE).table_id,
        table(&state, b, LARGE).table_id,
    );
    assert_eq!(now(&state, of_a), ("GBK", PageFrom::Texts));
    assert_eq!(now(&state, of_b), ("EUC-KR", PageFrom::Texts));

    let done = choose(&state, a, Some("Big5")).unwrap();
    assert_eq!(
        (done.chosen.as_deref(), &done.code_page[..], done.from),
        (Some("Big5"), "Big5", PageFrom::Client)
    );
    assert_eq!((done.changed, done.kept), (vec![of_a], None));
    assert_eq!(now(&state, of_a), ("Big5", PageFrom::Client));
    // The other client and its open table are as they were, and so is what it is asked later.
    assert_eq!(now(&state, of_b), ("EUC-KR", PageFrom::Texts));
    assert_eq!(
        told(&table(&state, b, SMALL)),
        ("EUC-KR", PageFrom::ClientTexts, false)
    );
    assert_eq!(of_client(&state, b).page.label(), "EUC-KR");
    // A table of the client opened later takes the chosen page, whatever its texts say.
    assert_eq!(
        told(&table(&state, a, SMALL)),
        ("Big5", PageFrom::Client, false)
    );

    // Closed and opened again, under another id, the client still has its page.
    crate::commands::archive::close(&state, a).unwrap();
    let a = open(&state, &chinese).unwrap().id;
    let of_a = table(&state, a, LARGE);
    assert_eq!(told(&of_a), ("Big5", PageFrom::Client, false));

    // Automatic again: its tables take what their texts say.
    let done = choose(&state, a, None).unwrap();
    assert_eq!(
        (done.chosen, &done.code_page[..], done.from),
        (None, "GBK", PageFrom::ClientTexts)
    );
    assert_eq!(done.changed, [of_a.table_id]);
    assert_eq!(now(&state, of_a.table_id), ("GBK", PageFrom::Texts));
    assert_eq!(item_names(&state, of_a.table_id), [CHINESE[0], CHINESE[0]]);
    assert_eq!(now(&state, of_b), ("EUC-KR", PageFrom::Texts));

    assert!(choose(&state, a, Some("klingon")).is_err());
    assert_eq!(now(&state, of_a.table_id), ("GBK", PageFrom::Texts));
    assert!((files(&zh), files(&ko)) == before);
}

#[test]
fn a_table_with_edits_or_a_page_of_its_own_keeps_it_when_its_clients_page_is_chosen() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client(
        &dir.path().join("zh"),
        Some(&stored("GBK", &CHINESE)),
        &stored("GBK", &CHINESE[..1]),
    );
    let id = open(&state, &sah).unwrap().id;
    let (typed, own) = (
        table(&state, id, LARGE).table_id,
        table(&state, id, SMALL).table_id,
    );
    type_name(&state, typed, "剑");
    assert_eq!(set_pages(&state, &[own], "Shift_JIS").unwrap()[0].why, None);
    assert_eq!(now(&state, own), ("Shift_JIS", PageFrom::Table));

    let done = choose(&state, id, Some("Big5")).unwrap();
    assert!(done.changed.is_empty(), "{:?}", done.changed);
    let kept = done.kept.unwrap();
    assert!(
        kept.starts_with(
            "The client's code page is now Big5, but 1 table keeps its page: Item\\Item.SData."
        ),
        "{kept}"
    );
    assert_eq!(now(&state, typed), ("GBK", PageFrom::Texts));
    assert_eq!(item_names(&state, typed), ["剑", "剑"]);
    assert!(with_doc(&state, typed, |doc| Ok(doc.session.dirty())).unwrap());
    assert_eq!(now(&state, own), ("Shift_JIS", PageFrom::Table));
}

#[test]
fn the_projects_page_leaves_the_tables_of_a_client_with_a_page_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let (a, b) = (
        open(
            &state,
            &client(&dir.path().join("a"), Some(&names), &names[..1]),
        )
        .unwrap()
        .id,
        open(
            &state,
            &client(&dir.path().join("b"), Some(&names), &names[..1]),
        )
        .unwrap()
        .id,
    );
    let (of_a, of_b) = (
        table(&state, a, LARGE).table_id,
        table(&state, b, LARGE).table_id,
    );
    choose(&state, a, Some("Big5")).unwrap();
    let done = set_code_page(&state, "windows-1251").unwrap();
    assert_eq!((done.changed, done.kept), (vec![of_b], None));
    assert_eq!(now(&state, of_a), ("Big5", PageFrom::Client));
    assert_eq!(now(&state, of_b), ("windows-1251", PageFrom::Project));
}

/// The project's page comes after a page chosen for a table and after one chosen for its client: it replaces neither,
/// and a table of such a client that kept its own page for its edits is not the project's to change either.
#[test]
fn the_projects_page_leaves_a_table_with_a_page_of_its_own_and_every_table_of_a_client_with_one() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let opened = |name: &str| {
        let sah = client(&dir.path().join(name), Some(&names), &names);
        open(&state, &sah).unwrap().id
    };
    let (a, b) = (opened("a"), opened("b"));
    // In a: a table with a name typed and not saved, which keeps its page when the client's is chosen.
    let edited = table(&state, a, LARGE).table_id;
    type_name(&state, edited, "圣骑士之剑");
    let chosen = choose(&state, a, Some("Big5")).unwrap();
    assert!(chosen.kept.is_some_and(|k| k.contains("1 table keeps its")));
    assert_eq!(now(&state, edited), ("GBK", PageFrom::Texts));
    // In b: one table given a page by hand, and one left as it opened.
    let (by_hand, plain) = (
        table(&state, b, LARGE).table_id,
        table(&state, b, SMALL).table_id,
    );
    assert_eq!(
        set_pages(&state, &[by_hand], "EUC-KR").unwrap()[0].why,
        None
    );
    let done = set_code_page(&state, "windows-1251").unwrap();
    assert_eq!((done.changed, done.kept), (vec![plain], None));
    assert_eq!(now(&state, edited), ("GBK", PageFrom::Texts));
    assert_eq!(now(&state, by_hand), ("EUC-KR", PageFrom::Table));
    assert_eq!(now(&state, plain), ("windows-1251", PageFrom::Project));
}

/// The search reads a client's tables and shows their names: each in the page the table itself is shown in, and again
/// once that page is another, so a name found is the name the table shows.
#[test]
fn the_search_shows_a_tables_names_in_the_page_the_table_is_shown_in() {
    use std::sync::atomic::AtomicBool;

    use crate::checks::graph::{build, kept};
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let sah = client(&dir.path().join("zh"), Some(&names), &names[..1]);
    let id = open(&state, &sah).unwrap().id;
    let finds = |typed: &str| {
        let (graph, said) = kept(&state, id).unwrap().unwrap();
        (graph.find_text(typed, None, 5).found > 0, said.stale)
    };
    let read = || {
        let built = build(&state, id, &AtomicBool::new(false), &mut |_, _| {}).unwrap();
        assert!(built.is_some());
    };
    read();
    assert_eq!(finds("骑士之剑"), (true, false), "closed: as it would open");
    // Shown in Korean by hand: what was read is late, and read again it holds the names as the table shows them now.
    let large = table(&state, id, LARGE).table_id;
    assert_eq!(finds("骑士之剑"), (true, false), "opened, not changed");
    assert_eq!(set_pages(&state, &[large], "EUC-KR").unwrap()[0].why, None);
    let shown = with_doc(&state, large, |doc| {
        let list = [Step::Field("items".into())];
        let view = doc.session.view(&list, 1, 1, "", None, None)?;
        let at = view.columns.iter().position(|c| c.key == "name_text");
        Ok(view.rows[0].cells[at.unwrap()].text.clone())
    })
    .unwrap();
    assert_ne!(shown, "骑士之剑");
    assert!(
        finds("骑士之剑").1,
        "late once the table is shown otherwise"
    );
    read();
    assert_eq!(finds(&shown), (true, false));
    assert!(!finds("骑士之剑").0);
}

/// What the search read of a client is late once a project with a code page is opened over it, and once that project
/// is closed again: its tables would open in another page now, and no table was open to say so.
#[test]
fn the_search_is_late_once_a_project_gives_the_client_another_page_or_takes_it_away() {
    use std::sync::atomic::AtomicBool;

    use crate::checks::graph::{build, kept};
    use crate::project::{MANIFEST_VERSION, Project, ProjectManifest};
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let sah = client(&dir.path().join("zh"), Some(&names), &names[..1]);
    let id = open(&state, &sah).unwrap().id;
    let read = || {
        let built = build(&state, id, &AtomicBool::new(false), &mut |_, _| {}).unwrap();
        assert!(built.is_some());
    };
    let finds = |typed: &str| {
        let (graph, said) = kept(&state, id).unwrap().unwrap();
        (graph.find_text(typed, None, 5).found > 0, said.stale)
    };
    read();
    assert_eq!(finds("骑士之剑"), (true, false));
    let project = Project {
        dir: dir.path().join("project"),
        manifest: ProjectManifest {
            format_version: MANIFEST_VERSION,
            name: "p".to_owned(),
            client_root: dir.path().join("zh"),
            archives: Vec::new(),
            text_code_page: Some("windows-1251".to_owned()),
            created_ms: 0,
            modified_ms: 0,
        },
    };
    crate::commands::project::set_open(&state, &project).unwrap();
    assert_eq!(of_client(&state, id).from, PageFrom::Project);
    assert!(finds("骑士之剑").1, "late under the project's page");
    read();
    assert_eq!(
        finds("骑士之剑"),
        (false, false),
        "read as its tables open now"
    );
    *state.project.write().unwrap() = None;
    assert!(finds("骑士之剑").1, "late once the project is closed");
    read();
    assert_eq!(finds("骑士之剑"), (true, false));
}

/// The names a map or a reference column shows of a client's table are those the table shows: once it is shown in
/// another page they are late, and read again they are as the table has them.
#[test]
fn the_names_a_map_shows_follow_the_page_their_table_is_shown_in() {
    use crate::legacy::map_names::OwnNames;
    use studio_formats::tables::labels::{LabelSource, Target};
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let sah = client(&dir.path().join("zh"), Some(&names), &names[..1]);
    let id = open(&state, &sah).unwrap().id;
    let own = OwnNames::Client(id, vec![Target::Item]);
    let large = table(&state, id, LARGE).table_id;
    let has = |named: &crate::legacy::map_names::Named, name: &str| {
        named.all(Target::Item).any(|(_, n)| n == name)
    };
    assert!(has(&own.read(&state), "骑士之剑"));
    assert!(!own.now(&state).late());
    assert_eq!(set_pages(&state, &[large], "EUC-KR").unwrap()[0].why, None);
    assert!(
        own.now(&state).late(),
        "late once the table is shown otherwise"
    );
    let again = own.read(&state);
    assert!(!again.late() && !has(&again, "骑士之剑"));
}

/// A client is read whole when its turn comes ([`crate::turns`]): while every turn is taken the reading of its names
/// and of its index wait, a reading stopped meanwhile reads nothing, and both are read once a turn is free.
#[test]
fn a_clients_reading_waits_its_turn_and_one_stopped_meanwhile_reads_nothing() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Barrier, mpsc};
    use std::time::Duration;

    use crate::checks::graph::build;
    use crate::legacy::map_names::OwnNames;
    use studio_formats::tables::labels::{LabelSource, Target};

    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let sah = client(&dir.path().join("zh"), Some(&names), &names[..1]);
    let id = open(&state, &sah).unwrap().id;
    let own = OwnNames::Client(id, vec![Target::Item]);
    let (named, built) = (AtomicBool::new(false), AtomicBool::new(false));
    let free = Barrier::new(crate::turns::AT_ONCE + 1);
    let (taken, all_taken) = mpsc::channel();
    std::thread::scope(|scope| {
        for _ in 0..crate::turns::AT_ONCE {
            let (taken, free) = (taken.clone(), &free);
            scope.spawn(move || {
                let _turn = crate::turns::take();
                taken.send(()).unwrap();
                free.wait();
            });
        }
        for _ in 0..crate::turns::AT_ONCE {
            all_taken.recv().unwrap();
        }
        // Stopped while it waits: nothing of the client is read.
        let mut told = 0;
        let stopped = build(&state, id, &AtomicBool::new(true), &mut |_, _| told += 1);
        assert!(stopped.unwrap().is_none() && told == 0);
        let reader = scope.spawn(|| {
            let read = own.read(&state);
            named.store(true, Ordering::SeqCst);
            let index = build(&state, id, &AtomicBool::new(false), &mut |_, _| {});
            built.store(true, Ordering::SeqCst);
            (read.late(), index.unwrap().is_some())
        });
        std::thread::sleep(Duration::from_millis(200));
        assert!(!named.load(Ordering::SeqCst), "the names wait for a turn");
        assert!(!built.load(Ordering::SeqCst));
        free.wait();
        assert_eq!(reader.join().unwrap(), (false, true));
    });
    assert!(named.load(Ordering::SeqCst) && built.load(Ordering::SeqCst));
}

/// What a client's large tables tell is asked again once its change list moved: a table replaced there can make it a
/// client of another language, and a small table opened after that takes the page they tell now.
#[test]
fn what_a_clients_tables_tell_is_read_again_once_its_change_list_moves() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let names = stored("GBK", &CHINESE);
    let sah = client(&dir.path().join("zh"), Some(&names), &names[..1]);
    let id = open(&state, &sah).unwrap().id;
    assert_eq!(of_client(&state, id).page.label(), "GBK");
    let korean = dir.path().join("in").join("Item.SData");
    std::fs::create_dir_all(korean.parent().unwrap()).unwrap();
    std::fs::write(&korean, items_named(&stored("EUC-KR", &KOREAN))).unwrap();
    let seen = hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    let at = entry(&state, id, LARGE);
    crate::legacy::import::replace(&state, id, &seen, at, &korean).unwrap();
    let now = of_client(&state, id);
    assert_eq!(
        (now.page.label(), now.from),
        ("EUC-KR", PageFrom::ClientTexts)
    );
}

/// What is typed in the page a table told is written in that page, with every other name's bytes as they were, into
/// the client's change list; the client's own files stay as they were.
#[test]
fn a_name_typed_in_a_told_page_is_written_in_it_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let at = dir.path().join("zh");
    let names = stored("GBK", &CHINESE);
    let sah = client(&at, Some(&names), &names[..1]);
    let before = files(&at);
    let id = open(&state, &sah).unwrap().id;
    let large = table(&state, id, LARGE).table_id;
    type_name(&state, large, "圣骑士之剑");
    let made = crate::legacy::changes_table::client_bytes(&state, large)
        .unwrap()
        .unwrap()
        .own;
    let open_bytes = studio_formats::sdata::envelope::open(&made).unwrap();
    let has = |text: &[u8]| open_bytes.windows(text.len()).any(|w| w == text);
    assert!(
        has(&stored("GBK", &["圣骑士之剑"])[0]),
        "the typed name, in GBK"
    );
    assert!(!has(&names[0]), "the name it replaced");
    assert!(names[1..].iter().all(|n| has(n)), "every other name");
    assert!(!has("圣骑士之剑".as_bytes()), "not as UTF-8");

    crate::commands::tables::stage(&state, large).unwrap();
    assert!(files(&at) == before, "the client's files");
    // Closed and opened again, from the change list, it tells the same page and shows what was typed.
    crate::commands::tables::close_table(&state, large, false).unwrap();
    let again = table(&state, id, LARGE);
    assert_eq!(told(&again), ("GBK", PageFrom::Texts, false));
    assert_eq!(
        item_names(&state, again.table_id),
        ["圣骑士之剑", "圣骑士之剑"]
    );
}

/// A table file on the disk, outside any client: it tells its page the same way, can be shown in another one by hand,
/// and is written in the page it is shown in; the file changes only at its own save.
#[test]
fn a_table_file_on_the_disk_tells_its_page_and_can_be_shown_in_another() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = dir.path().join("Item.SData");
    let written = items_named(&stored("GBK", &CHINESE));
    std::fs::write(&path, &written).unwrap();
    let info = open_file(&state, &path).unwrap();
    let id = info.table_id;
    assert_eq!(told(&info), ("GBK", PageFrom::Texts, false));
    assert_eq!(item_names(&state, id), [CHINESE[0], CHINESE[0]]);

    // By hand, to a page that reads every name too, and back: the names follow, no byte of the file changes.
    assert_eq!(set_pages(&state, &[id], "EUC-KR").unwrap()[0].why, None);
    assert_eq!(now(&state, id), ("EUC-KR", PageFrom::Table));
    let page = |state: &AppState| {
        with_doc(state, id, |doc| {
            Ok(doc.file.as_ref().unwrap().format.page())
        })
        .unwrap()
    };
    assert_eq!(page(&state).map(|p| p.label()), Some("EUC-KR"));
    assert_ne!(item_names(&state, id)[0], CHINESE[0]);
    assert_eq!(set_pages(&state, &[id], "GBK").unwrap()[0].why, None);
    assert_eq!(item_names(&state, id), [CHINESE[0], CHINESE[0]]);
    assert!(std::fs::read(&path).unwrap() == written);
    assert!(!with_doc(&state, id, |doc| Ok(doc.session.dirty())).unwrap());

    // Saved with nothing typed it is the same file; a name typed is written in the page it is shown in.
    type_name(&state, id, "圣骑士之剑");
    save_file(&state, id).unwrap();
    let saved = studio_formats::sdata::envelope::open(&std::fs::read(&path).unwrap()).unwrap();
    let has = |text: &[u8]| saved.windows(text.len()).any(|w| w == text);
    let names = stored("GBK", &CHINESE);
    assert!(has(&stored("GBK", &["圣骑士之剑"])[0]) && !has(&names[0]));
    assert!(names[1..].iter().all(|n| has(n)));
    // With what was typed still in its Undo, it keeps its page.
    let why = set_pages(&state, &[id], "Big5").unwrap().remove(0).why;
    assert!(why.is_some(), "a saved file with Undo steps");
    assert_eq!(now(&state, id).0, "GBK");
}

/// Writes the two small clients the real-window run opens, into the folder `STUDIO_PAGE_CLIENTS` names: `zh`, named in
/// Simplified Chinese (GBK), and `ko`, named in Korean (EUC-KR); `one`, with one Chinese name and nothing that tells
/// its page; and `file\\Item.SData`, a table file of no client. Made here, of no game's files.
#[test]
#[ignore = "needs STUDIO_PAGE_CLIENTS, a folder to write two small clients into"]
fn writes_the_clients_of_two_languages_for_the_window() {
    let Some(dir) = std::env::var_os("STUDIO_PAGE_CLIENTS").map(PathBuf::from) else {
        return;
    };
    for (name, label, texts) in [("zh", "GBK", &CHINESE), ("ko", "EUC-KR", &KOREAN)] {
        let names = stored(label, texts);
        let sah = client(&dir.join(name), Some(&names), &names[..1]);
        assert!(sah.is_file());
    }
    // A client nothing tells the page of, and a table file outside any client.
    let chinese = stored("GBK", &CHINESE);
    assert!(client(&dir.join("one"), None, &chinese[..1]).is_file());
    std::fs::create_dir_all(dir.join("file")).unwrap();
    std::fs::write(dir.join("file").join("Item.SData"), items_named(&chinese)).unwrap();
}
