//! An old client's character file saved in another format from Save in another
//! format. A weapon list on the disk becomes IT2 over Episode 8's file of its name, and back to ITM byte for byte; a row
//! that file does not hold alike refuses the change by name and nothing is written; an MO3 model list becomes MO2 and
//! MO4. In a client, IT2 over Episode 8's file is one Replace that Undo takes back, and MO4 to MO2 lists effect file 5
//! first. The Format menu lists the formats, each made by Save in another format: none changes the table in place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use tauri::async_runtime::block_on;

use super::changes::{self, Change};
use super::changes_more1_tests::work;
use super::changes_tests::kept;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::commands::table_format::switch::{How, format_menu, switch_format};
use crate::commands::table_format::{FormatTo, change_format, format_targets};
use crate::commands::tables::{close_table, info, open_table, with_doc};

fn put(out: &mut Vec<u8>, name: &[u8]) {
    out.extend((name.len() as u32).to_le_bytes());
    out.extend(name);
}

/// A weapon list of a bow and an axe and a row of neither (`texture` the axe's); an IT2 row's 32 places (a pandaIT2
/// row's 48) are `fill` plus its row.
pub(super) fn weapons(signature: &[u8], texture: &[u8], fill: u8) -> Vec<u8> {
    let mut out = signature.to_vec();
    for names in [[&b"bow.3DC"[..], b"axe.3DC"], [b"bow.dds", texture]] {
        out.extend(2u32.to_le_bytes());
        names.iter().for_each(|n| put(&mut out, n));
    }
    out.extend(3u32.to_le_bytes());
    for (i, at) in [0, 1, -1].into_iter().enumerate() {
        // Mesh, texture, effect 2, a number the game skips, no trail, alpha 1.
        out.extend([at, at, 2, 9, 0, 1].map(i32::to_le_bytes).concat());
        let bodies = match signature {
            b"IT2" => 32,
            b"pandaIT2" => 48,
            _ => 0,
        };
        out.resize(out.len() + bodies * 32, fill + i as u8);
    }
    out
}

/// A `.MON` of one model, with `fifth` as its effect file 5 in MO3 and MO4.
pub(super) fn models(signature: &[u8; 3], fifth: &[u8]) -> Vec<u8> {
    let mut out = [&signature[..], &1u32.to_le_bytes()].concat();
    put(&mut out, b"Bear");
    out.push(3);
    (0..17).for_each(|_| put(&mut out, b""));
    if signature != b"MO2" {
        put(&mut out, fifth);
    }
    out.extend(1u32.to_le_bytes());
    put(&mut out, b"bear.3DC");
    put(&mut out, b"bear.dds");
    out.extend([7u32, 0].map(u32::to_le_bytes).concat());
    out
}

/// `bytes` written as `dir\name`.
pub(super) fn written(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
    dir.join(name)
}

fn ids(state: &crate::state::AppState, table: u64) -> Vec<&'static str> {
    let targets = format_targets(state, table).unwrap().targets;
    targets.iter().map(|t| t.id).collect()
}

fn new_file(dir: &Path, base: Option<&Path>) -> FormatTo {
    FormatTo::NewFile {
        dir: Some(dir.to_path_buf()),
        base: base.map(Path::to_path_buf),
    }
}

/// The places of each row of an IT2 file of [`weapons`]' three rows.
fn places(it2: &[u8]) -> Vec<&[u8]> {
    let rows = it2.len() - 3 * (24 + 1024);
    (0..3)
        .map(|i| &it2[rows + i * 1048 + 24..rows + (i + 1) * 1048])
        .collect()
}

#[test]
fn a_weapon_list_on_the_disk_becomes_it2_over_episode_8s_file_and_back_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let itm = weapons(b"ITM", b"axe.dds", 0);
    let ep8 = dir.path().join("ep8");
    let base = weapons(b"IT2", b"axe.dds", 40);
    written(&ep8, "01.ITM", &base);
    let table = open_file(&state, &written(&dir.path().join("ep6"), "01.ITM", &itm))
        .unwrap()
        .table_id;
    let targets = format_targets(&state, table).unwrap();
    assert!(targets.client.is_none());
    assert_eq!(ids(&state, table), ["it2"]);
    assert_eq!(targets.targets[0].base, ["01.ITM"]);

    // Without Episode 8's file nothing is made; with it, the dry run says what it fills in and writes nothing.
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let why = change_format(&state, table, "it2", &new_file(&out, None), false).unwrap_err();
    assert!(
        why.message
            .contains("choose the folder of Episode 8's 01.ITM"),
        "{}",
        why.message
    );
    let to = new_file(&out, Some(&ep8));
    let dry = change_format(&state, table, "it2", &to, true).unwrap();
    assert!(dry.lost.is_empty() && dry.written.is_empty() && !dry.same);
    assert_eq!(dry.filled.len(), 1, "{:?}", dry.filled);
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);

    let made = change_format(&state, table, "it2", &to, false).unwrap();
    let it2 = std::fs::read(&made.written[0].path).unwrap();
    assert!(it2.starts_with(b"IT2"));
    assert_eq!(places(&it2), places(&base));
    // The copy opens; as ITM again it is Episode 6's file byte for byte, and says what it leaves out.
    let copy = open_file(&state, &made.written[0].path).unwrap().table_id;
    assert_eq!(ids(&state, copy), ["itm"]);
    let back = dir.path().join("back");
    std::fs::create_dir_all(&back).unwrap();
    let made = change_format(&state, copy, "itm", &new_file(&back, None), false).unwrap();
    assert_eq!(
        made.lost,
        [
            "Where each body holds the weapon is left out, for every row: an ITM file has no place for it"
        ]
    );
    assert!(std::fs::read(&made.written[0].path).unwrap() == itm);
}

#[test]
fn a_row_episode_8s_file_does_not_hold_alike_is_refused_by_name_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let ep8 = dir.path().join("ep8");
    written(&ep8, "01.ITM", &weapons(b"IT2", b"axe_red.dds", 40));
    let itm = weapons(b"ITM", b"axe.dds", 0);
    let table = open_file(&state, &written(&dir.path().join("ep6"), "01.ITM", &itm))
        .unwrap()
        .table_id;
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for dry in [true, false] {
        let why =
            change_format(&state, table, "it2", &new_file(&out, Some(&ep8)), dry).unwrap_err();
        assert!(
            why.message.starts_with("entries 1 (axe.3DC, axe.dds): "),
            "{}",
            why.message
        );
    }
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    // A folder without Episode 8's file of this name: refused in words.
    let why = change_format(&state, table, "it2", &new_file(&out, Some(&out)), true).unwrap_err();
    assert!(why.message.contains("has no 01.ITM"), "{}", why.message);
}

#[test]
fn an_mo3_model_list_becomes_mo2_and_mo4() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let mo3 = models(b"MO3", b"bear.EFT");
    let table = open_file(&state, &written(&dir.path().join("in"), "Npc.MON", &mo3))
        .unwrap()
        .table_id;
    assert_eq!(ids(&state, table), ["mo2", "mo4"]);
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mo2 = change_format(&state, table, "mo2", &new_file(&out, None), true).unwrap();
    assert_eq!(
        mo2.lost,
        [
            "Effect file 5 is left out: an MO2 file has no place for it. Records with a name there (1): 0 (bear.EFT)."
        ]
    );
    let mo4 = change_format(&state, table, "mo4", &new_file(&out, None), false).unwrap();
    assert!(mo4.lost.is_empty() && mo4.filled.is_empty());
    assert!(std::fs::read(&mo4.written[0].path).unwrap() == models(b"MO4", b"bear.EFT"));
    let two = dir.path().join("two");
    std::fs::create_dir_all(&two).unwrap();
    let made = change_format(&state, table, "mo2", &new_file(&two, None), false).unwrap();
    assert!(std::fs::read(&made.written[0].path).unwrap() == models(b"MO2", b""));
    // An MO2 list becomes MO4 with an empty effect file 5 in each model, which the list says it fills in.
    let mo2 = open_file(&state, &made.written[0].path).unwrap().table_id;
    assert_eq!(ids(&state, mo2), ["mo4"]);
    let dry = change_format(&state, mo2, "mo4", &new_file(&out, None), true).unwrap();
    assert!(dry.lost.is_empty() && dry.filled.len() == 1, "{dry:?}");
}

#[test]
fn a_weapon_list_into_its_client_over_episode_8s_file_is_one_replace_that_undo_takes_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let itm = weapons(b"ITM", b"axe.dds", 0);
    let ep8 = dir.path().join("ep8");
    let base = weapons(b"IT2", b"axe.dds", 40);
    written(&ep8, "01.ITM", &base);
    let sah = client_of(
        &dir.path().join("EP6"),
        &[("Item", vec![("01.ITM", itm.clone())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Item\01.ITM");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap();
    assert!(targets.client.unwrap().ends_with(r"Item\01.ITM"));
    assert_eq!(ids(&state, table), ["it2"]);

    // The Format menu: its own format ticked, IT2 made by Save in another format.
    assert!(with_doc(&state, table, |doc| Ok(info(table, doc).formats)).unwrap());
    let menu = format_menu(&state, table).unwrap();
    let items: Vec<_> = menu
        .items
        .iter()
        .map(|i| (i.id, i.current, i.how))
        .collect();
    assert_eq!(items, [("itm", true, How::Here), ("it2", false, How::Copy)]);
    assert!(switch_format(&state, table, "it2", true, None).is_err());

    // Into the client takes Episode 8's file too; a refused change and a dry run stage nothing.
    assert!(change_format(&state, table, "it2", &FormatTo::Client, false).is_err());
    let to = FormatTo::ClientOver { base: ep8 };
    let dry = change_format(&state, table, "it2", &to, true).unwrap();
    assert!(dry.staged.is_none() && dry.lost.is_empty());
    assert!(kept(&state, id).changes.is_empty());

    let made = change_format(&state, table, "it2", &to, false).unwrap();
    assert!(made.added && made.written.is_empty());
    let list = kept(&state, id);
    let [one] = &list.changes[..] else {
        panic!("{list:?}");
    };
    let Change::Replace { entry: e, copy, .. } = &one.change else {
        panic!("{list:?}");
    };
    assert_eq!(*e, at);
    let staged = std::fs::read(work(&state, id).join("changes").join(&copy.file)).unwrap();
    assert!(staged.starts_with(b"IT2"));
    assert_eq!(places(&staged), places(&base));

    // Undo of the change gives the client's bytes back.
    close_table(&state, table, false).unwrap();
    changes::undo(&state, id, one.id).unwrap();
    assert!(kept(&state, id).changes.is_empty());
    assert!(super::route::bytes_now(&state, id, at).unwrap() == itm);
}

#[test]
fn a_model_list_into_its_client_as_mo2_lists_effect_file_5_first() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let mo4 = models(b"MO4", b"wolf.EFT");
    let sah = client_of(
        &dir.path().join("EP8"),
        &[("Monster", vec![("Monster.MON", mo4)])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Monster\Monster.MON");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    assert_eq!(ids(&state, table), ["mo2"]);
    let dry = change_format(&state, table, "mo2", &FormatTo::Client, true).unwrap();
    assert_eq!(
        dry.lost,
        [
            "Effect file 5 is left out: an MO2 file has no place for it. Records with a name there (1): 0 (wolf.EFT)."
        ]
    );
    let made = change_format(&state, table, "mo2", &FormatTo::Client, false).unwrap();
    assert!(made.added);
    let list = kept(&state, id);
    let Change::Replace { copy, .. } = &list.changes[0].change else {
        panic!("{list:?}");
    };
    let staged = std::fs::read(work(&state, id).join("changes").join(&copy.file)).unwrap();
    assert!(staged == models(b"MO2", b""));
}
