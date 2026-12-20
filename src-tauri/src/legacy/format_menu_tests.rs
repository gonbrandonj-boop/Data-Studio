//! The Format menu of an old client's table. One Item.SData is one format: Episode 6's and Episode 8's legacy file are the same bytes, one entry ticked for
//! either client's file. And Episode 8's BinarySData read in its client with its text file is a source for every other
//! format, as the same files opened from the disk are. Four real clients are only read: their files go into a mini client
//! in a temporary folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::crypto::sha256;
use studio_formats::sah::testing::mini_client;
use studio_formats::sah::{self, Edit, Sah};
use studio_formats::sdata::envelope;
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::episode::SHSTUDIO;
use studio_formats::sdata::item::{EP54_RECORD, EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::tables::text::CodePage;
use tauri::async_runtime::block_on;

use super::changes_tests::kept;
use super::format_set_real_tests::{FIRST, at, read};
use super::real_tests::{listing, samples};
use super::route::bytes_now;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::table_files::open_file;
use crate::commands::table_format::switch::{How, MenuItem, format_menu, switch_format};
use crate::commands::table_format::{FormatResult, FormatTo, change_format, format_targets};
use crate::commands::tables::open_table;
use crate::state::AppState;

/// The format Episode 6's and Episode 8's legacy Item.SData are, as the menu names it.
const BOTH: &str = "Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record)";

/// Items 1:1 and 1:2 in records of `record` bytes, plain.
fn items(record: usize) -> Vec<u8> {
    let item = |id: u8| {
        let mut fixed = vec![0u8; record];
        (fixed[0], fixed[1], fixed[14], fixed[15]) = (1, id, 1, 1);
        ItemRecord {
            texts: [b"Sword\0".to_vec(), vec![0]],
            fixed,
        }
    };
    let groups = vec![vec![item(1), item(2)]];
    ItemFile { record, groups }.write()
}

/// `Item\Item.SData`, `bytes`, opened in a client of its own in `dir`, and its Format menu.
fn menu_of(dir: &Path, bytes: Vec<u8>) -> (AppState, u64, Vec<MenuItem>) {
    let state = state(&dir.join("profile"));
    let sah = client_of(
        &dir.join("client"),
        &[("Item", vec![("Item.SData", bytes)])],
    );
    let id = open(&state, &sah).unwrap().id;
    let at = entry(&state, id, r"Item\Item.SData");
    let table = block_on(open_table(&state, id, at)).unwrap().table_id;
    let menu = format_menu(&state, table).unwrap().items;
    (state, table, menu)
}

fn ticked(menu: &[MenuItem]) -> Vec<&'static str> {
    menu.iter().filter(|i| i.current).map(|i| i.id).collect()
}

/// An Episode 8 client's legacy Item.SData and an Episode 6 one, 134 bytes a record in the envelope as both clients keep
/// it, tick one format, named with both episodes; either id still changes the table (into its own form: nothing
/// changes). No item format says "encrypted"; the shStudio layout and Episode 8's BinarySData say their notes.
#[test]
fn an_episode_8_and_an_episode_6_clients_item_sdata_each_tick_one_format() {
    for client in ["EP8", "EP6"] {
        let dir = tempfile::tempdir().unwrap();
        let sealed = envelope::seal(&items(EP64_RECORD)).unwrap();
        let (state, table, menu) = menu_of(&dir.path().join(client), sealed);
        let ids: Vec<&str> = menu.iter().map(|i| i.id).collect();
        assert_eq!(ids, ["ep4", "ep5", "ep6-132", "ep6", "ep8-db"], "{client}");
        assert_eq!(ticked(&menu), ["ep6"], "{client}: {menu:?}");
        assert_eq!(menu[3].label, BOTH, "{client}");
        assert!(
            menu.iter().all(|i| !i.label.contains("encrypted")),
            "{menu:?}"
        );
        assert_eq!(menu[2].note, Some(SHSTUDIO));
        assert!(
            (menu[4].note).is_some_and(|n| n.contains("written over Episode 8's own files")),
            "{menu:?}"
        );
        assert!(menu.iter().all(|i| i.reason.is_none()), "{menu:?}");
        for id in ["ep6", "ep8"] {
            let dry = switch_format(&state, table, id, true, None).unwrap();
            assert!(dry.same && dry.lost.is_empty(), "{client} {id}");
        }
    }
}

/// The two 81-byte forms differ in their envelope alone (Episode 4's plain, Episode 5's sealed): a file ticks the one of
/// its envelope, and the other, which a change here cannot make (it keeps the envelope, R-T36-1), goes to Save a copy.
#[test]
fn an_81_byte_item_sdata_ticks_the_form_of_its_envelope_alone() {
    for (sealed, own, other) in [(false, "ep4", "ep5"), (true, "ep5", "ep4")] {
        let dir = tempfile::tempdir().unwrap();
        let plain = items(EP54_RECORD);
        let bytes = match sealed {
            true => envelope::seal(&plain).unwrap(),
            false => plain,
        };
        let (_, _, menu) = menu_of(dir.path(), bytes);
        assert_eq!(ticked(&menu), [own], "{menu:?}");
        let how = |id: &str| menu.iter().find(|i| i.id == id).unwrap().how;
        assert_eq!(how(other), How::Copy, "{menu:?}");
        assert_eq!(how("ep6"), How::Here, "{menu:?}");
    }
}

/// A mini client of Episode 8's sample (its `BinarySData` whole) in a new state, with `added` (a sample, its file and
/// where it goes in the mini) added to it.
fn mini(
    samples: &Path,
    dir: &Path,
    added: &[(&str, &str, &str)],
) -> (AppState, u64, tempfile::TempDir) {
    let mini = mini_client(&samples.join("EP8"), FIRST).unwrap();
    let sah = mini.path().join("data.sah");
    let index = Sah::read(&sah).unwrap();
    let edits: Vec<Edit> = (added.iter())
        .map(|(sample, path, to)| Edit::Add {
            path: to.as_bytes().to_vec(),
            bytes: read(&samples.join(sample), path),
        })
        .collect();
    if !edits.is_empty() {
        let opened = sha256(&std::fs::read(&sah).unwrap());
        let at = "2026-12-12 12.00.00";
        sah::apply(&sah, super::save::episode_of(&index), &opened, at, &edits).unwrap();
    }
    let state = state(&dir.join("profile"));
    let id = open(&state, &sah).unwrap().id;
    (state, id, mini)
}

/// On four real clients (`STUDIO_LEGACY_SAMPLES`; unset, it skips): Episode 6's client's Item.SData and Episode 8's
/// legacy one each tick one format, Episode 6's and Episode 8's legacy file, in the envelope.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_episode_6_and_8_item_sdata_each_tick_one_format() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let dir = tempfile::tempdir().unwrap();
    let (ep6, ep8) = (r"data\Ep6\Item.SData", r"data\Item\Item.SData");
    let added = [
        ("EP6", r"Item\Item.SData", ep6),
        ("EP8", r"Item\Item.SData", ep8),
    ];
    let (state, id, _mini) = mini(&samples, dir.path(), &added);
    for path in [ep6, ep8] {
        let table = block_on(open_table(&state, id, at(&state, id, path)))
            .unwrap()
            .table_id;
        let menu = format_menu(&state, table).unwrap();
        assert_eq!(ticked(&menu.items), ["ep6"], "{path}: {:?}", menu.items);
        let own = menu.items.iter().find(|i| i.current).unwrap();
        assert_eq!(own.label, BOTH, "{path}");
        assert_eq!(menu.sealed, Some(true), "{path}");
        assert!(menu.items.iter().all(|i| i.reason.is_none()), "{path}");
        eprintln!("{path}: one format ticked, {}", own.label);
    }
    assert_eq!(
        listing(&samples),
        before,
        "nothing was written in the samples"
    );
}

/// `table` saved as Episode 6's Item.SData, a new file in `out`.
fn as_ep6(state: &AppState, table: u64, out: &Path) -> FormatResult {
    std::fs::create_dir_all(out).unwrap();
    let to = FormatTo::NewFile {
        dir: Some(out.to_path_buf()),
        base: None,
    };
    change_format(state, table, "ep6", &to, false).unwrap()
}

/// On four real clients: Episode 8's client's `BinarySData\DBItemData.SData`, read with its text file in the client,
/// has its menu with nothing greyed, and Save a copy as Episode 6's Item.SData gives the bytes, and lists, that the same
/// files copied to the disk give; nothing goes into the client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_real_episode_8_clients_dbitemdata_saves_a_copy_as_its_files_from_the_disk_do() {
    let Some(samples) = samples() else { return };
    let before = listing(&samples);
    let dir = tempfile::tempdir().unwrap();
    let (state, id, _mini) = mini(&samples, dir.path(), &[]);
    let path = r"data\BinarySData\DBItemData.SData";
    let table = block_on(open_table(&state, id, at(&state, id, path)))
        .unwrap()
        .table_id;
    let menu = format_menu(&state, table).unwrap().items;
    assert_eq!(ticked(&menu), ["ep8-db"], "{menu:?}");
    assert!(menu.iter().all(|i| i.reason.is_none()), "{menu:?}");

    // The same files on the disk: the data file and its text files, as the client holds them.
    let disk = dir.path().join("disk");
    std::fs::create_dir_all(&disk).unwrap();
    let archive = state.archive(id).unwrap();
    for i in 0..archive.pack.entries().len() {
        let name = archive.pack.display_name(i);
        let (folder, file) = name.rsplit_once('\\').unwrap_or(("", &name));
        let items = Ep8Format::of_name(file, CodePage::default())
            .is_some_and(|(f, _)| f.data == "DBItemData");
        if items && folder.to_ascii_lowercase().ends_with("binarysdata") {
            std::fs::write(disk.join(file), bytes_now(&state, id, i).unwrap()).unwrap();
        }
    }
    let file = open_file(&state, &disk.join("DBItemData.SData"))
        .unwrap()
        .table_id;
    let client = as_ep6(&state, table, &dir.path().join("from client"));
    let disk = as_ep6(&state, file, &dir.path().join("from disk"));
    assert_eq!((&client.lost, &client.filled), (&disk.lost, &disk.filled));
    let bytes = |r: &FormatResult| std::fs::read(&r.written[0].path).unwrap();
    assert!(bytes(&client) == bytes(&disk), "the same bytes");
    assert!(kept(&state, id).changes.is_empty(), "nothing in the client");
    assert_eq!(
        listing(&samples),
        before,
        "nothing was written in the samples"
    );
    eprintln!(
        "EP8 client's DBItemData as Episode 6's Item.SData: {} bytes, as from the disk ({} lines not kept)",
        bytes(&client).len(),
        client.lost.len()
    );
}

/// lg-51: Save a copy's list names the same formats as the menu: Episode 6's and Episode 8's legacy Item.SData are one
/// entry there too, never two choices that write the same bytes.
#[test]
fn save_a_copys_list_names_one_item_sdata_once() {
    let dir = tempfile::tempdir().unwrap();
    let sealed = envelope::seal(&items(EP64_RECORD)).unwrap();
    let (state, table, menu) = menu_of(dir.path(), sealed);
    let list = format_targets(&state, table).unwrap().targets;
    let ids: Vec<&str> = list.iter().map(|t| t.id).collect();
    assert_eq!(ids, menu.iter().map(|i| i.id).collect::<Vec<_>>());
    assert_eq!(list[3].label, BOTH);
    assert_eq!(list[2].note, Some(SHSTUDIO));
}
