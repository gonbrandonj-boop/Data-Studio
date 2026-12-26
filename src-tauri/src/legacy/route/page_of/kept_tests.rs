//! What becomes of a page chosen by hand when keeping it goes wrong: a save that cannot write the choice on, kept
//! choices an import cannot read, a project file that cannot be saved, a table of the same texts opened after the
//! change that is undone, two texts of equal bytes read in two pages, and two studios at once.
//! Every file here is made up: no game's file was read.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs::{File, OpenOptions};
use std::io::{BufRead as _, BufReader, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

use studio_formats::tables::Step;

use super::super::file_pages;
use super::super::tests::{client_of, entry, state};
use super::report_tests::{
    CASH, CHINESE, DATA, KOREAN, USA, cash_named, f, languages, loose, names_file, now, stored,
    table, told,
};
use super::*;
use crate::commands::compare::{self, Other};
use crate::commands::legacy_open::open;
use crate::commands::table_files::{FileSaved, open_file, save_file};
use crate::commands::tables::{ImportChoices, close_table, import_plan, set_code_page, with_edit};
use crate::legacy::pairs::{self, PairKind};
use crate::legacy::pairs_tests::{experience, fixture, npc_quest};
use crate::legacy::route::pages::{opened_since, put_pages, set_pages, set_table_page};

/// Windows: others may read the file, and neither write, replace nor delete it.
const SHARE_READ: u32 = 1;

/// The file `file` held open by another program: it reads, and cannot be replaced until this is dropped.
fn hold(file: &Path) -> File {
    (OpenOptions::new().read(true).share_mode(SHARE_READ))
        .open(file)
        .unwrap()
}

/// The file the choices for table files on the disk are kept in.
fn choices_in(dir: &Path) -> PathBuf {
    dir.join("profile").join("table-pages.json")
}

/// The first product of the open table named anew, and the table saved over its file.
fn rename_and_save(state: &AppState, id: u64, name: &str) -> FileSaved {
    with_edit(state, id, |doc| {
        let at = [f("products"), Step::Index(0), f("name")];
        Ok(doc.session.set(&at, name)?)
    })
    .unwrap();
    save_file(state, id).unwrap()
}

/// A save writes the file, and the page kept for it by hand cannot be written on: the save says so, the page is still
/// the file's when it is opened again, and once the choices can be written it is kept for the next studio too.
#[test]
fn a_choice_a_save_could_not_keep_on_is_said_and_not_lost() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    let held = hold(&choices_in(dir.path()));
    let saved = rename_and_save(&state, info.table_id, "Potion");
    let said: Vec<&str> = saved.warnings.iter().map(|w| &w.message[..]).collect();
    assert!(
        said.first()
            .is_some_and(|w| w.contains("Cash.SData") && w.contains("code page")),
        "{said:?}"
    );
    close_table(&state, info.table_id, true).unwrap();
    // Still held: the table opens in the page chosen for it all the same.
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
    close_table(&state, again.table_id, true).unwrap();
    drop(held);
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
    // The studio started again: that opening kept the choice on.
    let next = super::super::tests::state(&dir.path().join("profile"));
    let again = open_file(&next, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
}

/// Another program's bytes in the file are another file still, also after such a save.
#[test]
fn a_choice_remembered_after_a_save_is_not_given_to_other_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    let held = hold(&choices_in(dir.path()));
    rename_and_save(&state, info.table_id, "Potion");
    close_table(&state, info.table_id, true).unwrap();
    drop(held);
    std::fs::write(&path, cash_named(&stored("GBK", &CHINESE[1..]))).unwrap();
    let again = open_file(&state, &path).unwrap();
    assert_ne!(again.page_from, PageFrom::Table);
}

/// So for a backup put back, which writes the file outside a save.
#[test]
fn a_backup_put_back_says_when_the_choice_could_not_be_kept_on() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let backup = dir.path().join("Cash.SData.bak");
    std::fs::write(&backup, cash_named(&stored("GBK", &CHINESE[1..]))).unwrap();
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    let held = hold(&choices_in(dir.path()));
    let put =
        crate::commands::table_backups::put_back(&state, info.table_id, &backup, false).unwrap();
    drop(held);
    let sent = serde_json::to_value(&put).unwrap();
    let why = sent["pageNotKept"].as_str().unwrap_or_default();
    assert!(why.contains("code page"), "{sent}");
    let again = open_file(&state, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
}

/// And for a paired save into the server's file.
#[test]
fn a_paired_save_says_when_the_choice_for_the_servers_file_could_not_be_kept_on() {
    let name = stored("EUC-KR", &KOREAN[..1]).remove(0);
    let file = npc_quest(2, |file| file.quests[0].texts[0].clone_from(&name)).write();
    let made = fixture(file.clone(), file, false);
    let server = made.data.join("NpcQuest.SData");
    let opened = open_file(&made.state, &server).unwrap();
    set_pages(&made.state, &[opened.table_id], "EUC-KR").unwrap();
    close_table(&made.state, opened.table_id, true).unwrap();
    let choices = made.state.profile.as_ref().unwrap();
    let held = hold(&choices.join("table-pages.json"));
    let pair = pairs::open(&made.state, made.id, PairKind::NpcQuest)
        .unwrap()
        .pair;
    pairs::set(pair, pairs::Side::Both, &experience(0, 0), "42").unwrap();
    let saved = pairs::save(&made.state, pair).unwrap();
    pairs::close(pair);
    drop(held);
    assert!(
        saved.message.contains("could not be kept"),
        "{}",
        saved.message
    );
    let again = open_file(&made.state, &server).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
    close_table(&made.state, again.table_id, true).unwrap();
}

/// A page is chosen for a table, then the other table of the same text file is opened and takes it as the kept choice.
/// The Undo and the Redo of the change name that table too, so both go together and the choice goes with them.
#[test]
fn the_undo_of_a_page_reaches_a_table_of_the_same_texts_opened_since() {
    let dir = tempfile::tempdir().unwrap();
    let one = stored("EUC-KR", &KOREAN[..1]);
    let (state, id) = languages(dir.path(), &one, &one);
    let data = table(&state, id, DATA);
    let was = (data.code_page.clone(), (data.page_from, data.page_unsure));
    let data = data.table_id;
    let before = [data];
    set_pages(&state, &[data], "EUC-KR").unwrap();
    assert_eq!(opened_since(&state, &[data], &before), []);
    let text = table(&state, id, USA).table_id;
    assert_eq!(now(&state, text), ("EUC-KR", PageFrom::Table));
    assert_eq!(opened_since(&state, &[data], &before), [(text, data)]);
    // One that was open at the change and is no part of it (it kept its own page) stays out of it.
    assert_eq!(opened_since(&state, &[data], &[data, text]), []);
    let pages = [(data, was.0.clone()), (text, was.0.clone())];
    assert_eq!(
        put_pages(&state, &pages, Some(&[was.1, was.1])).unwrap(),
        None
    );
    for of in [data, text] {
        assert_ne!(now(&state, of).1, PageFrom::Table, "table {of}");
    }
    let kept = of_table(&state, id, entry(&state, id, DATA));
    assert_ne!(kept.from, PageFrom::Table, "the choice went with the Undo");
}

/// The kept choices of table files do not read: a language file may have a page chosen by hand, so the page its import
/// reads it in is a guess, as it is when the file is opened.
#[test]
fn an_import_while_the_kept_choices_cannot_be_read_says_its_page_is_a_guess() {
    let dir = tempfile::tempdir().unwrap();
    let french = stored("windows-1252", &["Épée du chevalier"]);
    let (state, id) = languages(dir.path(), &french, &french);
    let open = table(&state, id, USA).table_id;
    let file = dir.path().join("DBMonsterText_GER.SData");
    std::fs::write(&file, names_file(&stored("EUC-KR", &KOREAN))).unwrap();
    let choices = ImportChoices {
        format: None,
        header: None,
        mapping: None,
        add: false,
    };
    let plan = || import_plan(&state, open, &[f("monsters")], &file, &choices).unwrap();
    assert!(!plan().page_unsure, "its texts tell EUC-KR");
    std::fs::write(choices_in(dir.path()), b"{ this is no list of choices").unwrap();
    let plan = plan();
    assert_eq!(
        (plan.code_page.as_deref(), plan.page_unsure),
        (Some("EUC-KR"), true)
    );
}

/// The project file cannot be written: the project keeps the page it had, in the studio as in the file, and so does
/// every open table.
#[test]
fn a_projects_page_that_could_not_be_saved_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    let project = crate::project::Project {
        dir: dir.path().join("project"),
        manifest: crate::project::ProjectManifest {
            format_version: crate::project::MANIFEST_VERSION,
            name: "p".to_owned(),
            client_root: dir.path().join("client"),
            archives: Vec::new(),
            text_code_page: None,
            created_ms: 0,
            modified_ms: 0,
        },
    };
    project.save().unwrap();
    crate::commands::project::set_open(&state, &project).unwrap();
    let file = std::fs::read_dir(&project.dir).unwrap().next().unwrap();
    let held = hold(&file.unwrap().path());
    let before = now(&state, info.table_id);
    assert!(set_code_page(&state, "EUC-KR").is_err());
    assert_eq!(state.project().unwrap().manifest, project.manifest);
    assert_eq!(now(&state, info.table_id), before);
    drop(held);
    set_code_page(&state, "EUC-KR").unwrap();
    let saved = crate::project::Project::open(&project.dir).unwrap();
    assert_eq!(saved.manifest.text_code_page.as_deref(), Some("EUC-KR"));
    assert_eq!(state.project().unwrap().manifest, saved.manifest);
}

/// Two made-up clients with one and the same mall table, the second's read in another page by hand.
fn one_table_in_two_pages(dir: &Path) -> (AppState, u64, u64) {
    let state = state(&dir.join("profile"));
    let [here, there] = ["here", "there"].map(|name| {
        let files = vec![("Cash.SData", cash_named(&stored("GBK", &CHINESE)))];
        let sah = client_of(&dir.join(name), &[("data", files)]);
        open(&state, &sah).unwrap().id
    });
    set_table_page(&state, there, entry(&state, there, CASH), Some("EUC-KR")).unwrap();
    (state, here, there)
}

/// The bytes are the same and the names are not: each line shows what each side shows.
#[test]
fn a_comparison_lists_equal_bytes_that_read_as_two_texts() {
    let dir = tempfile::tempdir().unwrap();
    let (state, here, there) = one_table_in_two_pages(dir.path());
    let index = |id| hex::encode(state.archive(id).unwrap().pack.client().index_sha256());
    let id = table(&state, here, CASH).table_id;
    let other = Other::Entry {
        archive_id: there,
        entry: entry(&state, there, CASH),
        index: index(there),
        own: index(here),
    };
    let run = compare::start(&state, id, &other).unwrap().run;
    let found = compare::page(&state, id, run, 0, 100).unwrap();
    let names: Vec<_> = found.changes.iter().filter(|c| c.field == "name").collect();
    let shown: Vec<&str> = names.iter().map(|c| &c.now[..]).collect();
    assert_eq!(shown, CHINESE);
    assert!(names.iter().all(|c| c.was != c.now), "{names:?}");
}

/// So the list of what two clients differ in names that table, and one read alike in both is still the same.
#[test]
fn the_comparison_of_two_clients_lists_a_table_read_in_two_pages() {
    let dir = tempfile::tempdir().unwrap();
    let (state, here, there) = one_table_in_two_pages(dir.path());
    let compared = || {
        let cancel = AtomicBool::new(false);
        crate::legacy::compare::compare(&state, here, there, &cancel, &mut |_, _| {})
            .unwrap()
            .unwrap()
    };
    let found = compared();
    assert_eq!((found.changed, found.same), (1, 0), "{:?}", found.files);
    // The same with the table open, which is then looked at as it is open.
    let id = table(&state, there, CASH).table_id;
    assert_eq!(compared().changed, 1);
    close_table(&state, id, true).unwrap();
    set_table_page(&state, there, entry(&state, there, CASH), None).unwrap();
    let found = compared();
    assert_eq!((found.changed, found.same), (0, 1), "{:?}", found.files);
}

/// The profile the other studio of [`two_studios_at_once_keep_each_others_choices`] is given.
const OTHER_PROFILE: &str = "STUDIO_TEST_KEPT_PAGES";
const READY: &str = "the other studio is ready";
/// So many files each of the two studios chooses a page for.
/// Another studio opens the file between a save's write and the stamp that save gives the kept choice: it finds the
/// choice, and takes nothing away.
#[test]
fn a_studio_that_opens_a_file_in_the_middle_of_anothers_save_leaves_its_choice() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    let kept_as = file_pages::kept_as(&path);
    // The save as far as its write: what it is about to write is said first, then the file has those bytes.
    let new = cash_named(&stored("GBK", &CHINESE[1..]));
    file_pages::writing(&state, &path, &new);
    std::fs::write(&path, &new).unwrap();
    let other = super::super::tests::state(&profile);
    let theirs = open_file(&other, &path).unwrap();
    assert_eq!(told(&theirs), ("EUC-KR", PageFrom::Table, false));
    // The save's own end has nothing more to say, and a studio started later finds the choice.
    let stamp = file_pages::stamp(&new);
    assert_eq!(file_pages::saved(&state, &kept_as, stamp), None);
    let later = super::super::tests::state(&profile);
    let again = open_file(&later, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
    // What was said before the write is not kept beside the stamp once the file has it.
    let kept = std::fs::read_to_string(choices_in(dir.path())).unwrap();
    assert!(!kept.contains("\"next\""), "{kept}");
    // Bytes that are neither those before nor those written are another file still.
    std::fs::write(&path, cash_named(&stored("GBK", &CHINESE[2..]))).unwrap();
    let last = super::super::tests::state(&profile);
    assert_ne!(open_file(&last, &path).unwrap().page_from, PageFrom::Table);
    assert!(!file_pages::may_be_chosen(&last, &kept_as));
}

/// A save that is refused because the file changed on disk says nothing for the bytes it did not write: what the
/// other studio said for the write that changed the file stays, and the kept page is still the file's.
#[test]
fn a_save_that_is_refused_leaves_what_another_studio_said_for_its_write() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    // The other studio is in the middle of its save: said, written, the stamp not given yet.
    let other = super::super::tests::state(&profile);
    let new = cash_named(&stored("GBK", &CHINESE[1..]));
    file_pages::writing(&other, &path, &new);
    std::fs::write(&path, &new).unwrap();
    // This studio saves its own edit of the bytes it opened: refused, and the file is the other studio's.
    with_edit(&state, info.table_id, |doc| {
        let at = [f("products"), Step::Index(0), f("name")];
        Ok(doc.session.set(&at, "Potion")?)
    })
    .unwrap();
    let no = save_file(&state, info.table_id).unwrap_err();
    assert!(no.message.contains("changed on disk"), "{}", no.message);
    assert_eq!(std::fs::read(&path).unwrap(), new);
    let later = super::super::tests::state(&profile);
    let again = open_file(&later, &path).unwrap();
    assert_eq!(told(&again), ("EUC-KR", PageFrom::Table, false));
}

/// A choice found for other bytes is taken away only as it was found: one that another studio gave a new stamp
/// meanwhile, or is about to, is that studio's file's.
#[test]
fn a_choice_another_studio_kept_on_meanwhile_is_not_taken_away() {
    let dir = tempfile::tempdir().unwrap();
    let (state, path, info) = loose(dir.path(), &stored("GBK", &CHINESE));
    set_pages(&state, &[info.table_id], "EUC-KR").unwrap();
    let kept_as = file_pages::kept_as(&path);
    let (page, seen) = file_pages::chosen(&state, &kept_as).unwrap();
    let other = super::super::tests::state(&dir.path().join("profile"));
    // About to write it: said before the write.
    file_pages::writing(&other, &kept_as, b"what the other studio writes");
    assert!(!file_pages::outdated(&state, &kept_as, &seen).unwrap());
    assert!(file_pages::may_be_chosen(&state, &kept_as));
    // Saved it: the choice has that file's stamp.
    file_pages::choose(&other, &kept_as, page, "later".to_owned()).unwrap();
    assert!(!file_pages::outdated(&state, &kept_as, &seen).unwrap());
    assert!(file_pages::may_be_chosen(&state, &kept_as));
    // As it was found: it goes.
    assert!(file_pages::outdated(&state, &kept_as, &["later".to_owned()]).unwrap());
    assert!(!file_pages::may_be_chosen(&state, &kept_as));
    assert!(!file_pages::outdated(&state, &kept_as, &["later".to_owned()]).unwrap());
}

const EACH: usize = 60;

/// Chooses a page for [`EACH`] files named by `whose`, one after another.
fn choose_many(state: &AppState, whose: &str) {
    let page = CodePage::from_label("GBK").unwrap();
    for n in 0..EACH {
        let file = PathBuf::from(format!(r"C:\made up\{whose}{n}.SData"));
        file_pages::choose(state, &file, page, format!("{whose}{n}")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Two studios (this test program run again, a second process) choose pages for files of their own at once, in one
/// profile: every choice of both is kept.
#[test]
fn two_studios_at_once_keep_each_others_choices() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    std::fs::create_dir_all(&profile).unwrap();
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args([
            "legacy::route::page_of::kept_tests::other_studio",
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(OTHER_PROFILE, &profile)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(other.stdout.take().unwrap()).lines();
    assert!(
        said.by_ref()
            .map_while(Result::ok)
            .any(|l| l.contains(READY)),
        "the other studio did not start"
    );
    other.stdin.take().unwrap().write_all(b"go\n").unwrap();
    let state = state(&profile);
    choose_many(&state, "here");
    said.map_while(Result::ok).for_each(drop);
    assert!(other.wait().unwrap().success());
    let lost: Vec<String> = ["here", "there"]
        .iter()
        .flat_map(|whose| (0..EACH).map(move |n| format!("{whose}{n}")))
        .filter(|name| {
            let file = PathBuf::from(format!(r"C:\made up\{name}.SData"));
            !file_pages::may_be_chosen(&state, &file)
        })
        .collect();
    assert!(lost.is_empty(), "{} lost: {lost:?}", lost.len());
}

/// The other studio of [`two_studios_at_once_keep_each_others_choices`]. Run alone it does nothing.
#[test]
#[ignore = "the other studio of a test, started by it"]
fn other_studio() {
    let Some(profile) = std::env::var_os(OTHER_PROFILE) else {
        return;
    };
    let state = state(Path::new(&profile));
    println!("{READY}");
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_line(&mut String::new()).unwrap();
    choose_many(&state, "there");
}
