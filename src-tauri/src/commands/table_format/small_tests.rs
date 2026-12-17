//! The small tables opened from the disk. Episode 8's DBDualLayerClothesData offers each client's
//! DualLayerClothes.SData, lists a part too large for its 2 bytes before anything is written and refuses Episode 4 in
//! words; a GuildHouse.SData goes to Episode 8 as it is and never to Episode 4.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::switch::{How, format_menu, kind_of, switch_format};
use super::tests::state;
use super::{FormatTo, change_format, format_targets};
use crate::commands::table_files::open_file;
use crate::commands::tables::with_doc;
use studio_formats::sdata::Kind;

/// DBDualLayerClothesData: record 5 with its top part 70,000, record 6.
fn clothes() -> Vec<u8> {
    let columns = ["id", "top", "hand", "bottom", "shoe", "empty", "helmet"];
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&2u32.to_le_bytes());
    let rows: [[i64; 7]; 2] = [[5, 70_000, 11, 12, 13, 0, 14], [6, 20, 21, 22, 23, 0, 24]];
    out.extend(rows.iter().flatten().flat_map(|c| c.to_le_bytes()));
    out
}

fn new_file(dir: &std::path::Path) -> FormatTo {
    FormatTo::NewFile {
        dir: Some(dir.to_path_buf()),
        base: None,
    }
}

#[test]
fn a_db_clothes_table_lists_a_part_of_70000_first_and_refuses_episode_4_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("ep8");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("DBDualLayerClothesData.SData");
    std::fs::write(&path, clothes()).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    assert_eq!(
        with_doc(&state, table, |doc| Ok(kind_of(doc))).unwrap(),
        Some(Kind::DualLayerClothes)
    );
    let targets = format_targets(&state, table).unwrap().targets;
    let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5", "ep6"], "not the table's own files");

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let error = change_format(&state, table, "ep4", &new_file(&out), true).unwrap_err();
    assert!(
        error
            .message
            .contains("Episode 4's client has no DualLayerClothes.SData"),
        "{}",
        error.message
    );
    let dry = change_format(&state, table, "ep6", &new_file(&out), true).unwrap();
    assert_eq!(
        dry.lost,
        ["top (too large for its 2 bytes in DualLayerClothes.SData): 1 record (5)"]
    );
    assert_eq!(
        std::fs::read_dir(&out).unwrap().count(),
        0,
        "a dry run writes nothing"
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        clothes(),
        "the table's file is unchanged"
    );
}

#[test]
fn a_guild_house_goes_to_episode_8_as_it_is_and_never_to_episode_4() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("ep5");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("GuildHouse.SData");
    let bytes: Vec<u8> = (0..=255u8).cycle().take(648).collect();
    std::fs::write(&path, &bytes).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap().targets;
    let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4", "ep5"]);
    assert!(
        targets[0]
            .label
            .contains("its client has no GuildHouse.SData"),
        "{}",
        targets[0].label
    );

    // The Format menu: every client's file is its form, one format of the same bytes; a change
    // in place there changes nothing.
    let menu = format_menu(&state, table).unwrap().items;
    let current: Vec<&str> = menu.iter().filter(|i| i.current).map(|i| i.id).collect();
    assert_eq!(current, ["ep5"]);
    assert_eq!(
        menu[1].label,
        "Episode 5, Episode 6 and Episode 8's legacy file (GuildHouse.SData)"
    );
    assert!(menu.iter().all(|i| i.how == How::Here));
    assert!(
        switch_format(&state, table, "ep8", true, None)
            .unwrap()
            .same
    );

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let error = change_format(&state, table, "ep4", &new_file(&out), false).unwrap_err();
    assert_eq!(error.message, "Episode 4's client has no GuildHouse.SData");
    assert_eq!(
        std::fs::read_dir(&out).unwrap().count(),
        0,
        "nothing was written"
    );
    let made = change_format(&state, table, "ep8", &new_file(&out), false).unwrap();
    assert!(made.same && made.lost.is_empty() && made.filled.is_empty());
    assert_eq!(made.written.len(), 1);
    assert_eq!(
        std::fs::read(&made.written[0].path).unwrap(),
        bytes,
        "the same bytes, never in the envelope"
    );
}

/// `alone` line (one file with the kind's own name is offered every target) meets KillStatus.SData,
/// whose Episode 8 BinarySData target has that name too: a KillStatus.SData from the disk is offered all five clients'
/// forms, none of them written over other files, and its Episode 8 BinarySData file is its own bytes; a DB table is
/// never offered its own files back.
#[test]
fn a_kill_status_from_the_disk_is_offered_episode_8s_binarysdata_as_its_own_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let folder = dir.path().join("ep8");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("KillStatus.SData");
    let mut bytes = 2u32.to_le_bytes().to_vec();
    for country in [0u8, 1] {
        let mut record = [0u8; 25];
        (record[0], record[1], record[7], record[8]) = (country, 3, 4, 20);
        bytes.extend_from_slice(&record);
    }
    std::fs::write(&path, &bytes).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap().targets;
    let ids: Vec<&str> = targets.iter().map(|t| t.id).collect();
    assert_eq!(ids, ["ep4"]);
    assert!(
        targets
            .iter()
            .all(|t| t.base.is_empty() && t.file == "KillStatus.SData")
    );

    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = change_format(&state, table, "ep8-db", &new_file(&out), false).unwrap();
    assert!(made.same && made.lost.is_empty() && made.filled.is_empty());
    assert_eq!(std::fs::read(&made.written[0].path).unwrap(), bytes);

    let db = folder.join("DBDualLayerClothesData.SData");
    std::fs::write(&db, clothes()).unwrap();
    let table = open_file(&state, &db).unwrap().table_id;
    let targets = format_targets(&state, table).unwrap().targets;
    assert!(
        targets.iter().all(|t| t.id != "ep8-db"),
        "not its own files"
    );
}

/// DBDualLayerClothesData has no text files, and the words asking for Episode 8's folder say so (concern 3).
#[test]
fn clothes_into_episode_8s_binarysdata_ask_for_a_folder_without_text_files() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path());
    let path = dir.path().join("DualLayerClothes.SData");
    let mut bytes = 1u32.to_le_bytes().to_vec();
    bytes.extend(
        [5u16, 1, 2, 3, 4, 0, 5]
            .iter()
            .flat_map(|w| w.to_le_bytes()),
    );
    std::fs::write(&path, &bytes).unwrap();
    let table = open_file(&state, &path).unwrap().table_id;
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let error = change_format(&state, table, "ep8-db", &new_file(&out), true).unwrap_err();
    assert_eq!(
        error.message,
        "choose the folder of Episode 8's own files this is written over (DBDualLayerClothesData.SData, which has no \
         text files)"
    );
    assert_eq!(
        super::files_named(&[
            "DBSetItemData.SData".to_owned(),
            "DBSetItemText_BRZ.SData".to_owned()
        ]),
        "DBSetItemData.SData and its six text files"
    );
}
