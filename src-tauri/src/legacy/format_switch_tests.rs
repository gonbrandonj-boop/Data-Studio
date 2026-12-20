//! An old client's item table changed into another episode's format in place. The change
//! writes nothing; Save (and auto-save's path: the checks, then the stage) stages one Replace whose bytes are those of
//! "into the client" for the same target; Undo of the change and Save stage the table's own form again; Save warns when
//! the client's own file has rows of another length, in the words of the client's index.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use studio_formats::sah::{Folder, Saf, Sah, SahFile, name_text};
use studio_formats::sdata::file::SDataFormat;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile};
use studio_formats::sdata::{Kind, envelope};
use studio_formats::tables::{Base, Step};
use tauri::async_runtime::block_on;

use super::changes::Change;
use super::changes_more1_tests::work;
use super::changes_table::client_bytes;
use super::changes_tests::kept;
use super::format_tests::ep5_items;
use super::real_tests::samples;
use super::route::tests::{client_of, entry, state};
use super::tables_tests::{DATA, ep8_client, f, opened, set, table as open_entry};
use crate::commands::legacy_open::open;
use crate::commands::table_format::switch::{
    How, client_warning, format_menu, said, switch_format,
};
use crate::commands::table_format::{FormatTo, change_format};
use crate::commands::tables::{
    close_table, info, open_table, stage, undo, validate, with_doc, with_edit,
};
use crate::state::AppState;

const ITEMS: &str = r"Item\Item.SData";

fn level() -> [Step; 3] {
    [
        Step::Field("items".to_owned()),
        Step::Index(1),
        Step::Field("required_level".to_owned()),
    ]
}

/// The client whose index is `sah` opened, and its item table with item 1:2's level set to 70.
fn edited(state: &AppState, sah: &Path) -> (u64, u64) {
    let id = open(state, sah).unwrap().id;
    let at = entry(state, id, ITEMS);
    let table = block_on(open_table(state, id, at)).unwrap().table_id;
    with_edit(state, table, |doc| Ok(doc.session.set(&level(), "70")?)).unwrap();
    (id, table)
}

fn ep5_client(dir: &Path) -> PathBuf {
    client_of(dir, &[("Item", vec![("Item.SData", ep5_items())])])
}

/// The bytes of the last change in the client `id`'s list, a Replace.
fn last_copy(state: &AppState, id: u64) -> Vec<u8> {
    let list = kept(state, id);
    let Change::Replace { copy, .. } = &list.changes.last().unwrap().change else {
        panic!("{list:?}");
    };
    std::fs::read(work(state, id).join("changes").join(&copy.file)).unwrap()
}

fn dirty(state: &AppState, table: u64) -> bool {
    with_doc(state, table, |doc| Ok(doc.session.dirty())).unwrap()
}

fn format(state: &AppState, table: u64) -> String {
    with_doc(state, table, |doc| Ok(info(table, doc).format)).unwrap()
}

/// The format the menu ticks: one, formats of the same bytes joined under their first id (`ep6` for
/// Episode 6's and 8's legacy Item.SData, `ep5` for Episode 5's and 6's monsters).
fn current(state: &AppState, table: u64) -> Vec<&'static str> {
    let menu = format_menu(state, table).unwrap();
    menu.items
        .iter()
        .filter(|i| i.current)
        .map(|i| i.id)
        .collect()
}

#[test]
fn an_81_table_switched_to_134_saves_one_replace_equal_to_33as_change_into_the_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (one, switched) = edited(&state, &ep5_client(&dir.path().join("one")));
    let (two, copied) = edited(&state, &ep5_client(&dir.path().join("two")));
    assert_eq!(current(&state, switched), ["ep5"]);
    assert_eq!(format_menu(&state, switched).unwrap().sealed, Some(true));
    assert_eq!(client_warning(&state, switched).unwrap(), None);
    let own_form = client_bytes(&state, switched).unwrap().unwrap().own;

    let made = switch_format(&state, switched, "ep6", false, None).unwrap();
    assert!(made.lost.is_empty() && made.state.unwrap().dirty);
    assert!(
        kept(&state, one).changes.is_empty(),
        "the change writes nothing"
    );
    assert_eq!(current(&state, switched), ["ep6"]);
    // The header names the format its save writes now.
    assert_eq!(format(&state, switched), ".SData, Episode 5 and 6");
    let words = "This client reads Item.SData as 81 bytes a row; you are saving 134 bytes a row.";
    assert_eq!(made.warning.as_deref(), Some(words));
    assert_eq!(
        client_warning(&state, switched).unwrap().as_deref(),
        Some(words)
    );

    // Auto-save's path: the checks find no error, then the stage.
    let issues = validate(&state, switched).unwrap();
    assert!(issues.iter().all(|i| i.severity != "error"), "{issues:?}");
    stage(&state, switched).unwrap();
    assert_eq!(kept(&state, one).changes.len(), 1);
    assert!(!dirty(&state, switched));
    change_format(&state, copied, "ep6", &FormatTo::Client, false).unwrap();
    let ours = last_copy(&state, one);
    assert_eq!(
        ours,
        last_copy(&state, two),
        "33a's bytes for the same target"
    );
    let file = ItemFile::parse(&envelope::open(&ours).unwrap()).unwrap();
    assert_eq!((file.record, file.groups[0][1].fixed[4]), (EP64_RECORD, 70));

    // Undo of the change after the save, and Save: the table's own form again, its edit kept.
    undo(&state, switched).unwrap();
    assert!(dirty(&state, switched));
    assert_eq!(current(&state, switched), ["ep5"]);
    assert_eq!(client_warning(&state, switched).unwrap(), None);
    // Its save starts from the entry as read at the change: the client's own form.
    assert_eq!(format(&state, switched), ".SData, Episode 5.4");
    stage(&state, switched).unwrap();
    assert_eq!(last_copy(&state, one), own_form);
}

#[test]
fn a_switch_after_an_edit_it_did_not_see_is_refused_and_the_table_keeps_everything() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (id, table) = edited(&state, &ep5_client(&dir.path().join("EP5")));
    let dry = switch_format(&state, table, "ep6", true, None).unwrap();
    with_edit(&state, table, |doc| Ok(doc.session.set(&level(), "71")?)).unwrap();
    let before = client_bytes(&state, table).unwrap().unwrap().own;
    assert!(switch_format(&state, table, "ep6", false, Some(dry.revision)).is_err());
    assert_eq!(client_bytes(&state, table).unwrap().unwrap().own, before);
    assert!(kept(&state, id).changes.is_empty());
}

/// A client of one file, Episode 8's legacy `Item\Item.SData`, copied out of the sample (which is only read) with the
/// sample's own index head (its version says Episode 8).
fn ep8_items(samples: &Path, dir: &Path) -> PathBuf {
    let client = samples.join("EP8");
    let sample = Sah::read(&client.join("data.sah")).unwrap();
    let saf = Saf::open(&client.join("data.saf")).unwrap();
    let named = |name: &[u8], want: &str| {
        String::from_utf8_lossy(name_text(name)).eq_ignore_ascii_case(want)
    };
    let folder = (sample.root.folders.iter())
        .find(|f| named(&f.name, "Item"))
        .unwrap();
    let file = folder
        .files
        .iter()
        .find(|f| named(&f.name, "Item.SData"))
        .unwrap();
    let bytes = saf.read(file.offset, file.size).unwrap();
    let index = Sah {
        root: Folder {
            name: sample.root.name.clone(),
            files: Vec::new(),
            folders: vec![Folder {
                name: folder.name.clone(),
                files: vec![SahFile {
                    offset: 0,
                    ..file.clone()
                }],
                folders: Vec::new(),
            }],
        },
        tail: vec![0; 8],
        ..sample
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.saf"), bytes).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    dir.join("data.sah")
}

/// Real (`STUDIO_LEGACY_SAMPLES`; unset, it skips): the Episode 8 client's legacy item table changed to 81 bytes a row
/// in place: Save's words name EP8 by its index; Undo gives back the table exactly and the words go.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_episode_8_client_says_it_reads_134_bytes_a_row() {
    let Some(samples) = samples() else { return };
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = ep8_items(&samples, &dir.path().join("EP8"));
    let id = open(&state, &sah).unwrap().id;
    // Its path starts with the sample's root folder's name, when it has one.
    let archive = state.archive(id).unwrap();
    let named = |i: &usize| {
        let name = archive.pack.display_name(*i).to_ascii_lowercase();
        name == ITEMS.to_ascii_lowercase()
            || name.ends_with(&format!("\\{}", ITEMS.to_ascii_lowercase()))
    };
    let at = (0..archive.pack.entries().len()).find(named).unwrap();
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let before = client_bytes(&state, table).unwrap().unwrap();
    assert_eq!(
        before.own, before.was,
        "an unchanged table saves the entry as it is"
    );
    assert_eq!(current(&state, table), ["ep6"]);

    let dry = switch_format(&state, table, "ep5", true, None).unwrap();
    assert!(!dry.lost.is_empty());
    let made = switch_format(&state, table, "ep5", false, Some(dry.revision)).unwrap();
    assert_eq!(made.lost, dry.lost);
    assert_eq!(
        made.warning.as_deref(),
        Some("This EP8 client reads Item.SData as 134 bytes a row; you are saving 81 bytes a row.")
    );
    let own = client_bytes(&state, table).unwrap().unwrap().own;
    let file = ItemFile::parse(&envelope::open(&own).unwrap()).unwrap();
    assert_eq!(file.record, EP54_RECORD);
    assert!(kept(&state, id).changes.is_empty());

    undo(&state, table).unwrap();
    assert_eq!(
        client_bytes(&state, table).unwrap().unwrap().own,
        before.own
    );
    assert!(!dirty(&state, table));
    assert_eq!(client_warning(&state, table).unwrap(), None);
}

/// A check that fails gives words that say so, and Save asks with them; the change never reports it, since
/// it takes `said`, which cannot fail. An open client keeps data.saf locked and a client whose entry is damaged does not
/// open, so the check is made to fail by closing the table.
#[test]
fn a_check_that_fails_says_so_and_save_asks() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (_, table) = edited(&state, &ep5_client(&dir.path().join("EP5")));
    let made = switch_format(&state, table, "ep6", false, None).unwrap();
    assert!(made.state.is_some() && made.warning.is_some());
    close_table(&state, table, false).unwrap();
    let words = said(&state, table).unwrap();
    let start = "The studio could not check which format this client reads (";
    assert!(words.starts_with(start), "{words}");
}

/// A client whose index is Episode 8's reads Episode 8's 134 bytes a row, whatever its data.saf holds.
#[test]
fn an_episode_8_client_is_warned_by_its_episodes_form_not_its_files() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = ep5_client(&dir.path().join("EP8"));
    let mut index = Sah::read(&sah).unwrap();
    index.version = 1;
    std::fs::write(&sah, index.to_bytes().unwrap()).unwrap();
    let (_, table) = edited(&state, &sah);
    let words =
        "This EP8 client reads Item.SData as 134 bytes a row; you are saving 81 bytes a row.";
    assert_eq!(
        client_warning(&state, table).unwrap().as_deref(),
        Some(words)
    );
    switch_format(&state, table, "ep6", false, None).unwrap();
    assert_eq!(client_warning(&state, table).unwrap(), None);
}

/// The paired stage (a table with its text file) never saves a table whose format was changed here: refused in
/// words, nothing staged, the edits kept.
#[test]
fn a_table_saved_with_its_texts_is_not_staged_in_another_format() {
    let dir = tempfile::tempdir().unwrap();
    let (state, id) = opened(dir.path(), &ep8_client());
    let paired = open_entry(&state, id, DATA).table_id;
    set(
        &state,
        paired,
        &[f("monsters"), Step::Index(0), f("level")],
        "70",
    );
    with_doc(&state, paired, |doc| {
        let format = SDataFormat {
            kind: Kind::Monster,
            sealed: false,
            ep54: false,
            page: doc.session.code_page,
            old: None,
        };
        let base = Base {
            file: Arc::from(Vec::new()),
            format: Some(format),
        };
        Ok(doc
            .session
            .reread(doc.session.doc.clone(), Some(base), None)?)
    })
    .unwrap();
    let why = stage(&state, paired).unwrap_err().message;
    assert!(
        why.contains("was changed into another format here"),
        "{why}"
    );
    assert!(why.contains("Nothing was staged"), "{why}");
    assert!(kept(&state, id).changes.is_empty());
    assert!(dirty(&state, paired));
}

/// Episode 4's and 5's skills have rows of one length (116), so the client warning compares
/// their levels too. An EP5 client's `Skill.SData` (9 levels) staged as Episode 4's (3) and opened again from that
/// copy: Save asks, in the words of the levels, and auto-save's hold (`said`) waits on the same words.
#[test]
fn an_episode_5_client_is_warned_of_3_levels_a_skill_where_the_rows_are_alike() {
    use studio_formats::sdata::episode;
    use studio_formats::sdata::skill::{LEVELS, SkillFile, SkillRecord};

    const SKILLS: &str = r"Character\Skill.SData";
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let level = |l: usize| SkillRecord {
        name: format!("Slash {l}\0").into_bytes(),
        description: vec![0],
        tail: std::array::from_fn(|i| if i == 0 && l < 9 { l as u8 + 1 } else { 0 }),
    };
    let wide = SkillFile {
        skills: vec![(0..LEVELS).map(level).collect()],
    };
    let source = [("Skill.SData".to_owned(), wide.write())];
    let ep5 = episode::change(Kind::Skill, &source, "ep5", Some(true), &[]).unwrap();
    let sah = client_of(
        &dir.path().join("EP5"),
        &[(
            "Character",
            vec![("Skill.SData", ep5.outputs[0].bytes.clone())],
        )],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, SKILLS);
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    assert_eq!(client_warning(&state, table).unwrap(), None);

    let made = change_format(&state, table, "ep4", &FormatTo::Client, false).unwrap();
    assert!(made.staged.is_some(), "{:?}", made.lost);
    close_table(&state, table, false).unwrap();
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let words = "This client reads Skill.SData with 9 levels a skill; you are saving 3.";
    assert_eq!(
        client_warning(&state, table).unwrap().as_deref(),
        Some(words)
    );
    assert_eq!(said(&state, table).as_deref(), Some(words));
    // A table under Episode 4's rules changes only by Save a copy (R-T36-5).
    let menu = format_menu(&state, table).unwrap();
    assert!(
        menu.items.iter().all(|i| i.how == How::Copy),
        "{:?}",
        menu.items
    );
}

/// An EP8 client's 36-byte `Monster.SData` switched in place to Episode 6's 31 bytes. The
/// colour list comes first; then Save warns in the words of the rows, and auto-save's hold (`said`) waits on them.
#[test]
fn an_episode_8_clients_monsters_switched_to_31_bytes_warn_and_hold_auto_save() {
    use studio_formats::sdata::monster::{MonsterFile, MonsterRecord};

    const MONSTERS: &str = r"Monster\Monster.SData";
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let record = |name: &[u8], level: u8| MonsterRecord {
        name: name.to_vec(),
        tail: std::array::from_fn(|i| if i == 2 { level } else { 0 }),
    };
    let wide = MonsterFile {
        monsters: vec![record(b"Wolf\0", 3), record(b"Orc\0", 9)],
        colours: vec![[1, 0, 0, 50, 0], [1, 7, 0, 50, 0]],
    };
    let bytes = envelope::seal(&wide.write()).unwrap();
    let sah = client_of(
        &dir.path().join("EP8"),
        &[("Monster", vec![("Monster.SData", bytes)])],
    );
    let mut index = Sah::read(&sah).unwrap();
    index.version = 1;
    std::fs::write(&sah, index.to_bytes().unwrap()).unwrap();
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, MONSTERS);
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    assert_eq!(current(&state, table), ["ep8"]);
    assert_eq!(client_warning(&state, table).unwrap(), None);

    let dry = switch_format(&state, table, "ep6", true, None).unwrap();
    assert_eq!(
        dry.lost,
        ["colorhue (a 31-byte record has no colour; the game draws 0): 1 monster (1)"]
    );
    let made = switch_format(&state, table, "ep6", false, Some(dry.revision)).unwrap();
    assert!(made.state.unwrap().dirty);
    assert!(
        kept(&state, id).changes.is_empty(),
        "the change writes nothing"
    );
    assert_eq!(current(&state, table), ["ep5"]);
    let words =
        "This EP8 client reads Monster.SData as 36 bytes a row; you are saving 31 bytes a row.";
    assert_eq!(made.warning.as_deref(), Some(words));
    assert_eq!(said(&state, table).as_deref(), Some(words));
}
