//! An old client's `.MON` or `.ITM` file changed into another format in
//! place from the Format menu, on the disk and in a client: MO2 to MO4, MO4 to MO2, MO3 to MO2 or MO4, IT2 or pandaIT2
//! to ITM. What changes is listed first and a dry run changes nothing (Cancel); the change is one Undo; Save writes the
//! new form, the edits in it, byte for byte as Save in another format makes it. ITM to IT2 needs Episode 8's file of the
//! name, so it stays in that dialog. Into its client, a weapon list made IT2 there is the tab's own file.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::tables::Step;
use tauri::async_runtime::block_on;

use super::changes::Change;
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::raw_format_tests::{models, weapons, written};
use super::real_tests::samples;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::table_files::{open_file, save_file};
use crate::commands::table_format::switch::{How, format_menu, said, switch_format};
use crate::commands::table_format::{FormatTo, change_format};
use crate::commands::tables::{
    close_table, info, open_table, redo, stage, undo, with_doc, with_edit,
};
use crate::state::AppState;

/// Each change in place: the file's name, its bytes, the format chosen and the signature the table has then.
fn switches() -> Vec<(&'static str, Vec<u8>, &'static str, &'static str)> {
    vec![
        ("Npc.MON", models(b"MO2", b""), "mo4", "MO4"),
        ("Npc.MON", models(b"MO4", b"wolf.EFT"), "mo2", "MO2"),
        ("Npc.MON", models(b"MO3", b"wolf.EFT"), "mo2", "MO2"),
        ("Npc.MON", models(b"MO3", b"wolf.EFT"), "mo4", "MO4"),
        ("01.ITM", weapons(b"IT2", b"axe.dds", 40), "itm", "ITM"),
        ("01.ITM", weapons(b"pandaIT2", b"axe.dds", 40), "itm", "ITM"),
    ]
}

fn cell(list: &str, field: &str) -> Vec<Step> {
    vec![
        Step::Field(list.to_owned()),
        Step::Index(0),
        Step::Field(field.to_owned()),
    ]
}

/// One edit the save must keep: the first model's first part's mesh, or the first weapon's alpha.
fn edit(state: &AppState, table: u64, name: &str) {
    let mesh = [
        cell("records", "parts"),
        vec![Step::Index(0), Step::Field("mesh".to_owned())],
    ]
    .concat();
    let (path, value) = match name.ends_with(".MON") {
        true => (mesh, "wolf.3DC"),
        false => (cell("entries", "alpha"), "2"),
    };
    with_edit(state, table, |doc| Ok(doc.session.set(&path, value)?)).unwrap();
}

fn format(state: &AppState, table: u64) -> String {
    with_doc(state, table, |doc| Ok(info(table, doc).format)).unwrap()
}

fn revision(state: &AppState, table: u64) -> u64 {
    with_doc(state, table, |doc| Ok(doc.session.revision())).unwrap()
}

fn dirty(state: &AppState, table: u64) -> bool {
    with_doc(state, table, |doc| Ok(doc.session.dirty())).unwrap()
}

/// The menu's formats: each one's id, whether it is the table's, and how it is made.
fn menu(state: &AppState, table: u64) -> Vec<(&'static str, bool, How)> {
    let items = format_menu(state, table).unwrap().items;
    items.iter().map(|i| (i.id, i.current, i.how)).collect()
}

/// What Save in another format makes of the table in the format `target`, as a new file in `out`, and what it lists.
fn dialogs(state: &AppState, table: u64, target: &str, out: &Path) -> (Vec<u8>, Vec<String>) {
    std::fs::create_dir_all(out).unwrap();
    let to = FormatTo::NewFile {
        dir: Some(out.to_path_buf()),
        base: None,
    };
    let made = change_format(state, table, target, &to, false).unwrap();
    (std::fs::read(&made.written[0].path).unwrap(), made.lost)
}

/// The table `table` changed into `target` in place: listed first, a dry run changing nothing, one Undo taking it back,
/// and the change made again (Redo); `then` is the signature the header names after it.
fn switched(state: &AppState, table: u64, target: &str, lost: &[String], then: &str) {
    let (own, before) = (format(state, table), revision(state, table));
    let ours = menu(state, table);
    assert!(ours.contains(&(target, false, How::Here)), "{ours:?}");
    let dry = switch_format(state, table, target, true, None).unwrap();
    assert_eq!(dry.lost, lost);
    assert!(dry.state.is_none() && dry.revision == before);
    // Cancel after the list: the table is as it was.
    assert_eq!(
        (format(state, table), revision(state, table)),
        (own.clone(), before)
    );

    let made = switch_format(state, table, target, false, Some(dry.revision)).unwrap();
    assert_eq!(made.lost, lost);
    assert!(made.state.unwrap().dirty);
    assert!(
        format(state, table).contains(&format!("({then})")),
        "{}",
        format(state, table)
    );
    assert!(menu(state, table).contains(&(target, true, How::Here)));
    // One Undo: the table's own format again (a client's header names it now, as the other tables' do).
    undo(state, table).unwrap();
    assert_eq!(menu(state, table), ours);
    assert!(!format(state, table).contains(&format!("({then})")));
    redo(state, table).unwrap();
    assert!(format(state, table).contains(&format!("({then})")));
}

#[test]
fn a_file_on_the_disk_changes_format_in_place_and_saves_as_the_dialog_makes_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    for (n, (name, bytes, target, then)) in switches().into_iter().enumerate() {
        let path = written(&dir.path().join(format!("in{n}")), name, &bytes);
        let table = open_file(&state, &path).unwrap().table_id;
        edit(&state, table, name);
        let (made, lost) = dialogs(&state, table, target, &dir.path().join(format!("out{n}")));
        switched(&state, table, target, &lost, then);
        save_file(&state, table).unwrap();
        assert!(std::fs::read(&path).unwrap() == made, "{name} {target}");
        assert!(!dirty(&state, table));
        // Opened again, the file is in its new format.
        close_table(&state, table, false).unwrap();
        let again = open_file(&state, &path).unwrap().format;
        assert!(again.contains(&format!("({then})")), "{again}");
    }
}

#[test]
fn a_clients_file_changes_format_in_place_and_its_save_stages_what_the_dialog_makes() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    for (n, (name, bytes, target, then)) in switches().into_iter().enumerate() {
        let folder = if name.ends_with(".MON") {
            "Monster"
        } else {
            "Item"
        };
        let sah = client_of(
            &dir.path().join(format!("client{n}")),
            &[(folder, vec![(name, bytes.clone())])],
        );
        let id = open(&state, &sah).unwrap().id;
        let at = entry(&state, id, &format!("{folder}\\{name}"));
        let table = block_on(open_table(&state, id, at)).unwrap().table_id;
        edit(&state, table, name);
        let (made, lost) = dialogs(&state, table, target, &dir.path().join(format!("out{n}")));
        assert_eq!(said(&state, table), None);
        switched(&state, table, target, &lost, then);
        assert!(
            kept(&state, id).changes.is_empty(),
            "a change in place stages nothing"
        );
        // Save asks first: the client's own file is in another format.
        let own =
            String::from_utf8_lossy(&bytes[..if bytes.starts_with(b"panda") { 8 } else { 3 }])
                .into_owned();
        let words = format!("This client's data.saf holds {name} as {own}; you are saving {then}.");
        assert_eq!(said(&state, table).as_deref(), Some(words.as_str()));
        stage(&state, table).unwrap();
        let list = kept(&state, id);
        let Change::Replace { copy, .. } = &list.changes[0].change else {
            panic!("{list:?}");
        };
        let staged = std::fs::read(work(&state, id).join("changes").join(&copy.file)).unwrap();
        assert!(staged == made, "{name} {target}");
        assert!(!dirty(&state, table));
    }
}

#[test]
fn a_weapon_list_becomes_it2_by_the_dialog_only() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = written(
        &dir.path().join("in"),
        "01.ITM",
        &weapons(b"ITM", b"axe.dds", 0),
    );
    let table = open_file(&state, &path).unwrap().table_id;
    assert_eq!(
        menu(&state, table),
        [("itm", true, How::Here), ("it2", false, How::Copy)]
    );
    let why = switch_format(&state, table, "it2", true, None)
        .unwrap_err()
        .message;
    assert!(why.contains("Episode 8's 01.ITM"), "{why}");
    assert_eq!(revision(&state, table), 0);
}

#[test]
fn into_its_client_a_weapon_list_made_it2_is_the_tabs_own_file_and_a_model_list_made_mo2_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let ep8 = dir.path().join("ep8");
    let base = weapons(b"IT2", b"axe.dds", 40);
    written(&ep8, "01.ITM", &base);
    let sah = client_of(
        &dir.path().join("EP6"),
        &[
            ("Item", vec![("01.ITM", weapons(b"ITM", b"axe.dds", 0))]),
            ("Monster", vec![("Npc.MON", models(b"MO4", b"wolf.EFT"))]),
        ],
    );
    let id = open(&state, &sah).unwrap().id;
    let open_at = |path: &str| {
        block_on(open_table(&state, id, entry(&state, id, path)))
            .unwrap()
            .table_id
    };

    let weapons = open_at(r"Item\01.ITM");
    edit(&state, weapons, "01.ITM");
    let made = change_format(
        &state,
        weapons,
        "it2",
        &FormatTo::ClientOver { base: ep8 },
        false,
    )
    .unwrap();
    assert!(made.added && made.taken && !made.staged.unwrap().state.dirty);
    assert!(
        !dirty(&state, weapons),
        "the tab holds the staged file, its edit in it"
    );
    // Its next save goes on from that file: IT2, with Episode 8's places.
    with_edit(&state, weapons, |doc| {
        Ok(doc.session.set(&cell("entries", "alpha"), "1")?)
    })
    .unwrap();
    stage(&state, weapons).unwrap();
    let list = kept(&state, id);
    let Change::Replace { copy, .. } = &list.changes.last().unwrap().change else {
        panic!("{list:?}");
    };
    let staged = std::fs::read(work(&state, id).join("changes").join(&copy.file)).unwrap();
    assert!(
        staged.starts_with(b"IT2") && staged[staged.len() - 1024..] == base[base.len() - 1024..]
    );

    // MO4 to MO2 leaves effect file 5 out, which the tab still shows: it stays as it was, its edit unsaved.
    let npc = open_at(r"Monster\Npc.MON");
    edit(&state, npc, "Npc.MON");
    let made = change_format(&state, npc, "mo2", &FormatTo::Client, false).unwrap();
    assert!(made.added && !made.taken && made.staged.unwrap().state.dirty);
    assert!(dirty(&state, npc));
}

/// Real (`STUDIO_LEGACY_SAMPLES`): every client's `.MON` changed in place into its other format (MO2 to MO4, MO4 to
/// MO2) and every Episode 8 `.ITM` into ITM, each saved as a file in a temporary folder: byte for byte what Save in
/// another format makes of it. Each file is read from its client's data.saf; nothing is written there.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn every_real_model_and_weapon_list_changes_in_place_and_saves_as_the_dialog_makes_it() {
    let Some(samples) = samples() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let (mut models, mut weapons) = (0, 0);
    for client in ["EP4", "EP5", "EP6", "EP8"] {
        let at = samples.join(client);
        let index = studio_formats::sah::Sah::read(&at.join("data.sah")).unwrap();
        let saf = studio_formats::sah::Saf::open(&at.join("data.saf")).unwrap();
        for (path, file) in index.files() {
            let path = studio_formats::file_name::decode_ansi(&path);
            let lower = path.to_ascii_lowercase();
            let target = match (lower.rsplit('.').next(), client) {
                (Some("mon"), _) => "mon",
                (Some("itm"), "EP8") => "itm",
                _ => continue,
            };
            let bytes = saf.read(file.offset, file.size).unwrap();
            let name = path.rsplit('\\').next().unwrap();
            let n = models + weapons;
            let on_disk = written(&dir.path().join(format!("in{n}")), name, &bytes);
            let table = open_file(&state, &on_disk).unwrap().table_id;
            let (target, then) = match (target, &bytes[..3]) {
                ("itm", _) => ("itm", "ITM"),
                (_, b"MO2") => ("mo4", "MO4"),
                _ => ("mo2", "MO2"),
            };
            let (made, lost) = dialogs(&state, table, target, &dir.path().join(format!("out{n}")));
            let dry = switch_format(&state, table, target, true, None).unwrap();
            assert_eq!(dry.lost, lost, "{client} {path}");
            switch_format(&state, table, target, false, Some(dry.revision)).unwrap();
            assert!(
                format(&state, table).contains(&format!("({then})")),
                "{client} {path}"
            );
            save_file(&state, table).unwrap();
            assert!(std::fs::read(&on_disk).unwrap() == made, "{client} {path}");
            close_table(&state, table, false).unwrap();
            match target {
                "itm" => weapons += 1,
                _ => models += 1,
            }
        }
    }
    println!(
        "{models} model lists and {weapons} weapon lists changed in place and saved as the dialog makes them"
    );
    assert_eq!((models, weapons), (66, 17));
}
