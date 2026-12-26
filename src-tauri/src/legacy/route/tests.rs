//! An old client's tables open through the built-in layout, with no layouts folder.
//! Editable in the client and as a file on the disk, read only in any other archive, never saved nor copied
//! through their table documents.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use studio_formats::sah::{Folder, Sah, SahFile};
use studio_formats::sdata::ep8_file::Ep8Format;
use studio_formats::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};
use studio_formats::sdata::{self, envelope};
use studio_formats::tables::legacy_layout::{self, LAYOUT};
use studio_formats::tables::text::CodePage;
use studio_formats::tables::{Step, TableDocument};
use tauri::async_runtime::block_on;

use crate::commands::legacy_open::open;
use crate::commands::tables::{open_table, set_code_page, with_doc, with_edit};
use crate::state::AppState;

pub(in crate::legacy) fn file(saf: &mut Vec<u8>, name: &[u8], bytes: &[u8]) -> SahFile {
    let offset = saf.len() as u64;
    saf.extend(bytes);
    SahFile {
        name: [name, b"\0"].concat(),
        offset,
        size: u32::try_from(bytes.len()).unwrap(),
        kept: 0,
    }
}

fn folder(name: &[u8], files: Vec<SahFile>) -> Folder {
    Folder {
        name: [name, b"\0"].concat(),
        files,
        folders: Vec::new(),
    }
}

/// An Episode 6 `Item.SData`, enveloped, with one sword.
fn item_sdata() -> Vec<u8> {
    item_sdata_named(b"Sword")
}

/// An Episode 6 `Item.SData`, enveloped, with one item named `name`.
pub(super) fn item_sdata_named(name: &[u8]) -> Vec<u8> {
    items_named(&[name.to_vec()])
}

/// An Episode 6 `Item.SData`, enveloped, with one item of type 1 for each of `names`, in order.
pub(super) fn items_named(names: &[Vec<u8>]) -> Vec<u8> {
    let record = |(n, name): (usize, &Vec<u8>)| {
        let mut fixed = vec![0u8; EP64_RECORD];
        (fixed[0], fixed[1], fixed[4]) = (1, n as u8 + 1, 5);
        ItemRecord {
            texts: [[&name[..], b"\0"].concat(), Vec::new()],
            fixed,
        }
    };
    let items = ItemFile {
        record: EP64_RECORD,
        groups: vec![names.iter().enumerate().map(record).collect()],
    };
    envelope::seal(&items.write()).unwrap()
}

/// An Episode 6 client in `dir`: `Item\Item.SData` ([`item_sdata`]) and `Table\item table`, a table document that
/// carries the built-in layout's id.
fn client(dir: &Path) -> PathBuf {
    let store = legacy_layout::store().unwrap();
    let sealed = item_sdata();
    let page = CodePage::default();
    let (doc, _) = sdata::file::open("Item.SData", &sealed, LAYOUT, &store, page).unwrap();
    let folders = [
        ("Item", vec![("Item.SData", sealed)]),
        ("Table", vec![("item table", doc)]),
    ];
    client_of(dir, &folders)
}

/// Folders of an old client's index, in order: each one's name and its files (a name and the bytes), in order.
pub(crate) type Folders<'a> = [(&'a str, Vec<(&'a str, Vec<u8>)>)];

/// An old client in `dir` whose index lists `folders` under its root.
pub(crate) fn client_of(dir: &Path, folders: &Folders<'_>) -> PathBuf {
    let mut saf = Vec::new();
    let mut listed = Vec::new();
    for (name, files) in folders {
        let files = files
            .iter()
            .map(|(n, bytes)| file(&mut saf, n.as_bytes(), bytes));
        listed.push(folder(name.as_bytes(), files.collect()));
    }
    let index = Sah {
        version: 0,
        reserved: [0; 40],
        root: Folder {
            name: b"\0".to_vec(),
            files: Vec::new(),
            folders: listed,
        },
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(dir.join("data.saf"), saf).unwrap();
    dir.join("data.sah")
}

pub(crate) fn state(profile: &Path) -> AppState {
    let mut state = AppState::default();
    state.profile = Some(profile.to_path_buf());
    state
}

/// The entry of the open archive `id` named `path` (any case).
pub(crate) fn entry(state: &AppState, id: u64, path: &str) -> usize {
    let archive = state.archive(id).unwrap();
    (0..archive.pack.entries().len())
        .find(|&i| archive.pack.display_name(i).eq_ignore_ascii_case(path))
        .unwrap()
}

/// What a folder holds at its top level, with sizes and times.
fn listing(dir: &Path) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let meta = e.metadata().unwrap();
            (e.path(), meta.len(), meta.modified().ok())
        })
        .collect();
    out.sort();
    out
}

/// With no project and no layouts folder, an old client's `Item.SData` opens through the built-in layout, editable;
/// a table file beside it, though it carries the built-in layout's id, is not decoded through it.
#[test]
fn an_old_clients_item_sdata_opens_editable_with_no_layouts_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = client(&dir.path().join("EP6"));
    let before = listing(&dir.path().join("EP6"));
    let id = open(&state, &client).unwrap().id;
    let info = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Item\Item.SData"),
    ))
    .unwrap();
    assert_eq!(
        (info.schema_id.as_str(), info.layout.as_str()),
        ("ITEM", "5DA7A001")
    );
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    assert_eq!(info.format, ".SData of an old client");
    with_doc(&state, info.table_id, |doc| {
        let rows = doc.session.row(&[Step::Field("items".to_owned())], 0);
        assert!(rows.is_some());
        Ok(())
    })
    .unwrap();
    with_edit(&state, info.table_id, |_| Ok(())).unwrap();

    let refused = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Table\item table"),
    ));
    assert_eq!(refused.unwrap_err().code, "invalid_input");
    assert_eq!(listing(&dir.path().join("EP6")), before);
}

/// An old client's folder of extracted files, which has no layouts folder, opens as its client: its
/// `Item.SData` opens through the built-in layout editable, as in the client, and nothing in the folder changes until
/// Save.
#[test]
fn an_extracted_folders_item_sdata_opens_editable_as_in_its_client() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let client = client(&dir.path().join("EP6"));
    let data = dir.path().join("Mine").join("Data");
    std::fs::create_dir_all(data.join("Item")).unwrap();
    let archive = studio_formats::sah::Sah::read(&client).unwrap();
    let saf = studio_formats::sah::Saf::open(&client.with_file_name("data.saf")).unwrap();
    let (_, file) = archive
        .files()
        .into_iter()
        .find(|(p, _)| p.ends_with(b"Item.SData"))
        .unwrap();
    std::fs::write(
        data.join("Item").join("Item.SData"),
        saf.read(file.offset, file.size).unwrap(),
    )
    .unwrap();
    let before = listing(&data.join("Item"));
    let id = crate::legacy::extract::open_folder(&state, &data, Some(false))
        .unwrap()
        .id;
    assert!(state.project().is_err());
    let info = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Item\Item.SData"),
    ))
    .unwrap();
    assert_eq!(
        (info.schema_id.as_str(), info.layout.as_str()),
        ("ITEM", "5DA7A001")
    );
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    assert_eq!(listing(&data.join("Item")), before);
}

fn samples() -> Option<PathBuf> {
    let dir = std::env::var_os("STUDIO_LEGACY_SAMPLES").map(PathBuf::from);
    if dir.is_none() {
        panic!("STUDIO_LEGACY_SAMPLES is not set");
    }
    dir
}

/// Real (`STUDIO_LEGACY_SAMPLES`): EP6's and EP4's `Item.SData` open from their archives, with no project and no
/// layouts folder, editable; nothing is written beside either client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_item_sdata_opens_from_the_archive_with_no_layouts_folder() {
    let Some(samples) = samples() else { return };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    for name in ["EP6", "EP4"] {
        let before = listing(&samples.join(name));
        let id = open(&state, &samples.join(name).join("data.saf"))
            .unwrap()
            .id;
        let info = block_on(open_table(
            &state,
            id,
            entry(&state, id, r"Item\Item.SData"),
        ))
        .unwrap();
        assert_eq!(info.layout, "5DA7A001", "{name}");
        assert!(info.editable && info.read_only_reason.is_none(), "{name}");
        let rows = with_doc(&state, info.table_id, |doc| {
            let list = [Step::Field("items".to_owned())];
            Ok(doc.session.view(&list, 0, 1, "", None, None)?.count)
        })
        .unwrap();
        println!("{name} Item.SData: {rows} items");
        assert!(rows > 1000, "{name}: {rows}");
        assert_eq!(listing(&samples.join(name)), before, "{name}");
    }
}

/// Real (`STUDIO_LEGACY_SAMPLES`): from EP8's archive, its set data file opens with the English text file beside
/// it, and the German text file with that data file, as the same files open from a folder (`ep8_files`): editable,
/// the two saved together into the client.
#[test]
#[ignore = "needs STUDIO_LEGACY_SAMPLES, the folder of the sample clients"]
fn the_samples_episode_8_files_open_with_the_files_beside_them() {
    let Some(samples) = samples() else { return };
    let profile = tempfile::tempdir().unwrap();
    let state = state(profile.path());
    let id = open(&state, &samples.join("EP8").join("data.saf"))
        .unwrap()
        .id;
    let at = |file: &str| entry(&state, id, &format!(r"data\BinarySData\{file}"));
    let archive = state.archive(id).unwrap();
    let read = |file: &str| archive.pack.read_entry(at(file)).unwrap();
    let (store, page) = (legacy_layout::store().unwrap(), CodePage::default());
    let (format, _) = Ep8Format::of_name("DBSetItemData.SData", page).unwrap();
    let data = read("DBSetItemData.SData");
    for (file, texts) in [
        ("DBSetItemData.SData", "DBSetItemText_USA.SData"),
        ("DBSetItemText_GER.SData", "DBSetItemText_GER.SData"),
    ] {
        let table = format
            .open(&data, Some(&read(texts)), LAYOUT, &store)
            .unwrap();
        let expected = TableDocument::decode(&table, &store).unwrap().root;
        let info = block_on(open_table(&state, id, at(file))).unwrap();
        assert!(info.editable && info.read_only_reason.is_none(), "{file}");
        with_doc(&state, info.table_id, |doc| {
            assert!(doc.session.doc.root == expected, "{file}");
            Ok(())
        })
        .unwrap();
    }
}

/// The first item's `name` (a string, decoded when the table opened) and `name_text` (its bytes, shown in the code
/// page), as the grid shows them.
pub(super) fn item_names(state: &AppState, table: u64) -> [String; 2] {
    with_doc(state, table, |doc| {
        let items = [Step::Field("items".to_owned())];
        let view = doc.session.view(&items, 0, 1, "", None, None)?;
        let cell = |key: &str| {
            let at = view.columns.iter().position(|c| c.key == key).unwrap();
            view.rows[0].cells[at].text.clone()
        };
        Ok([cell("name"), cell("name_text")])
    })
    .unwrap()
}

/// A code page switch reads an old client's `.SData` from its archive again in the new code
/// page, so its names and its byte texts show the same letters; the document stays the same one, editable.
#[test]
fn a_code_page_switch_reads_an_archives_old_table_again() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let folders = [("Item", vec![("Item.SData", item_sdata_named(b"Mo\xE4"))])];
    let client = client_of(&dir.path().join("EP6"), &folders);
    let id = open(&state, &client).unwrap().id;
    let at = entry(&state, id, r"Item\Item.SData");
    let info = block_on(open_table(&state, id, at)).unwrap();
    assert_eq!(item_names(&state, info.table_id), ["Moä", "Moä"]);

    assert_eq!(
        set_code_page(&state, "windows-1251").unwrap().code_page,
        "windows-1251"
    );
    assert_eq!(item_names(&state, info.table_id), ["Moд", "Moд"]);
    let again = block_on(open_table(&state, id, at)).unwrap();
    assert_eq!(again.table_id, info.table_id);
    assert_eq!(again.code_page, "windows-1251");
    assert!(again.editable && again.read_only_reason.is_none());
}
