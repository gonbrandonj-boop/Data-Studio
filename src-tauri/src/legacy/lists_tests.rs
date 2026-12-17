//! In an old client, a `.CTL` name typed, a cape row pasted over another in the `.pc` and a cursor
//! replaced with a hotspot set are each saved as one Replace in the client's change list, whose copy differs
//! from the entry only in the bytes the edit owns; data.sah and data.saf wait for the list's save.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::texture::import::{Image, Stored};
use studio_formats::texture::legacy_write::{Own, write_new};
use tauri::async_runtime::block_on;

use super::own_format::replace_texture_with;
use super::route::tests::{client_of, entry, state};
use crate::commands::legacy_open::open;
use crate::commands::tables::open_table;
use crate::commands::textures::open_texture;
use crate::state::AppState;

const PC: &str = r"Cloth\cloak.pc";
const CUR: &str = r"Cursor\01.cur";
const CAPE: usize = 0x20C;

/// A name record of `size` bytes: the name, its end, then what an older tool left after it.
fn record(name: &str, size: usize) -> Vec<u8> {
    let mut r = name.as_bytes().to_vec();
    r.push(0);
    r.resize(size, 0xCD);
    r
}

/// A cloak profile of 3 base meshes, 28 capes (each its own numbers, then bytes of its own) and 24 cloth meshes.
fn profile() -> Vec<u8> {
    let mesh = |id: u32, name: String| [id.to_le_bytes().to_vec(), record(&name, 0x80)].concat();
    let mut out = 3u32.to_le_bytes().to_vec();
    (0..3).for_each(|i| out.extend(mesh(i, format!("cloak_{i}.3dc"))));
    out.extend(28u32.to_le_bytes());
    for i in 0..28i32 {
        let numbers = [0, i, 0, i % 24, 4, 9, 2, 2, 1, 1];
        let mut cape: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
        cape.extend((cape.len()..CAPE).map(|b| (b as u8) ^ (i as u8)));
        out.extend(cape);
    }
    out.extend(24u32.to_le_bytes());
    (0..24).for_each(|i| out.extend(mesh(100 + i, format!("static_{i:02}.3dc"))));
    out
}

/// A 24-bit 4x4 cursor, hotspot 0, 0, its pixels opaque.
fn cursor() -> Vec<u8> {
    let mut out = vec![0, 0, 2, 0, 1, 0, 4, 4, 0, 0, 0, 0, 0, 0];
    out.extend(104u32.to_le_bytes());
    out.extend(22u32.to_le_bytes());
    for v in [40u32, 4, 8] {
        out.extend(v.to_le_bytes());
    }
    out.extend([1, 0, 24, 0]);
    out.extend([0u8; 24]);
    out.extend((0..48u8).map(|i| i * 5));
    out.extend([0u8; 16]);
    out
}

/// An emblem list of `names`, as the clients hold them: a count, then 0x104-byte records.
fn emblems(names: &[&str]) -> Vec<u8> {
    let mut out = (names.len() as i32).to_le_bytes().to_vec();
    names.iter().for_each(|n| out.extend(record(n, 0x104)));
    out
}

/// Whether the client's table list shows `shown` (`Data\...`) for the archive path `path`.
fn listed_as(shown: &str, path: &str) -> bool {
    shown
        .to_ascii_lowercase()
        .ends_with(&path.to_ascii_lowercase())
}

/// A `.dat` is an emblem list only under `cloak\emblem\`. A text `.dat` elsewhere opens as a plain file (it needs a
/// layouts folder) and is not listed; the emblem list opens editable. The client's cloak lists are a set of their own.
#[test]
fn a_dat_elsewhere_is_no_emblem_list_and_the_cloak_lists_are_their_own_set() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let sah = client_of(
        &dir.path().join("EP5b"),
        &[
            (
                "Interface",
                vec![("Setting.dat", b"[Setting]\r\nwindow=1\r\n".to_vec())],
            ),
            (
                "Emblem",
                vec![("EmblemList.dat", emblems(&["lion.dds", "rose.dds"]))],
            ),
            ("Cloth", vec![("cloak.pc", profile())]),
        ],
    );
    let id = open(&state, &sah).unwrap().id;
    let text = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Interface\Setting.dat"),
    ));
    assert_eq!(text.unwrap_err().code, "invalid_input");
    // Under `Emblem\` but not `cloak\Emblem\`: not the client's emblem list either.
    let loose = block_on(open_table(
        &state,
        id,
        entry(&state, id, r"Emblem\EmblemList.dat"),
    ));
    assert_eq!(loose.unwrap_err().code, "invalid_input");
    let list = super::tables::list(&state, id).unwrap();
    let set = |path: &str| {
        let row = list.tables.iter().find(|t| listed_as(&t.path, path));
        row.map(|t| serde_json::to_value(t.set).unwrap())
    };
    assert_eq!(set(r"Interface\Setting.dat"), None);
    assert_eq!(set(PC), Some(serde_json::json!("cloak")));
}

/// The client's own emblem list, `cloak\Emblem\EmblemList.dat`, opens editable and is a cloak list.
#[test]
fn the_emblem_list_under_cloak_emblem_opens_editable() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let mut saf = Vec::new();
    let file = super::route::tests::file;
    let emblem = file(
        &mut saf,
        b"EmblemList.dat",
        &emblems(&["lion.dds", "rose.dds"]),
    );
    let index = studio_formats::sah::Sah {
        version: 0,
        reserved: [0; 40],
        root: studio_formats::sah::Folder {
            name: b"\0".to_vec(),
            files: Vec::new(),
            folders: vec![studio_formats::sah::Folder {
                name: b"cloak".to_vec(),
                files: Vec::new(),
                folders: vec![studio_formats::sah::Folder {
                    name: b"Emblem".to_vec(),
                    files: vec![emblem],
                    folders: Vec::new(),
                }],
            }],
        },
        tail: vec![0; 8],
        keyed: None,
        protection: None,
    };
    let ep = dir.path().join("EP6");
    std::fs::create_dir_all(&ep).unwrap();
    std::fs::write(ep.join("data.sah"), index.to_bytes().unwrap()).unwrap();
    std::fs::write(ep.join("data.saf"), saf).unwrap();
    let id = open(&state, &ep.join("data.sah")).unwrap().id;
    let path = r"cloak\Emblem\EmblemList.dat";
    let info = block_on(open_table(&state, id, entry(&state, id, path))).unwrap();
    assert!(info.editable && info.read_only_reason.is_none(), "{info:?}");
    assert_eq!(info.schema_id, "EMBL");
    let list = super::tables::list(&state, id).unwrap();
    let row = list
        .tables
        .iter()
        .find(|t| listed_as(&t.path, path))
        .unwrap();
    assert_eq!(
        serde_json::to_value(row.set).unwrap(),
        serde_json::json!("cloak")
    );
}

/// A cloak list typed into the Open dialog is refused in true words, and nothing is written.
#[test]
fn a_cloak_list_on_the_disk_is_refused_in_true_words() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let path = dir.path().join("cloak.pc");
    std::fs::write(&path, profile()).unwrap();
    let refused = crate::commands::table_files::open_file(&state, &path).unwrap_err();
    assert!(
        refused.message.contains("open it from its client"),
        "{}",
        refused.message
    );
    assert_eq!(std::fs::read(&path).unwrap(), profile());
}

/// While a cursor's replacement waits, the texture's view gives the hotspot it was built with, so
/// the editor shows it in locked boxes; with no replacement it gives none.
#[test]
fn a_waiting_cursor_replacement_names_its_hotspot() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(&dir.path().join("profile"));
    let cur = cursor();
    let sah = client_of(
        &dir.path().join("EP8"),
        &[("Cursor", vec![("01.cur", cur.clone())])],
    );
    let id = open(&state, &sah).unwrap().id;
    let texture = block_on(open_texture(&state, id, entry(&state, id, CUR))).unwrap();
    let shown = |state: &AppState| {
        let docs = state.textures();
        let info = crate::commands::textures::info(
            texture.texture_id,
            docs.get(&texture.texture_id).unwrap(),
        );
        serde_json::to_value(info).unwrap()["hotspot"].clone()
    };
    assert_eq!(shown(&state), serde_json::Value::Null);
    let rgba = studio_formats::legacy::cursor::read(&cur).unwrap().rgba;
    let png = Image {
        width: 4,
        height: 4,
        stored: Stored::Rgba(vec![rgba]),
        kind: "PNG".into(),
    };
    let file = dir.path().join("same.png");
    std::fs::write(&file, write_new(Own::Png, &png).unwrap().bytes).unwrap();
    block_on(replace_texture_with(
        &state,
        texture.texture_id,
        file,
        Some([3, 2]),
    ))
    .unwrap();
    assert_eq!(shown(&state), serde_json::json!([3, 2]));
}
