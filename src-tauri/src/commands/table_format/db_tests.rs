//! Episode 8's BinarySData items opened from the disk (DBItemData with its USA texts) saved as
//! Item.SData, and that Item.SData saved over a folder of Episode 8's seven item files as new files: an unchanged table
//! gives the seven back byte for byte; a dry run writes nothing; the target needs its folder, never goes into a client,
//! and Undo removes all seven.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use studio_formats::sdata::envelope;
use studio_formats::sdata::item::ItemFile;

use super::{FormatTo, change_format, format_targets, format_undo};
use crate::commands::table_files::open_file;

const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];

/// An Episode 8 table: a 0x80-byte head, the column names, the rows of 8-byte cells.
pub(super) fn table(columns: &[&str], rows: &[[i64; 4]]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    out.extend(rows.iter().flatten().flat_map(|c| c.to_le_bytes()));
    out
}

/// A text file of items 1:1 and 1:2, named `Sword <lang>` and `Axe <lang>`.
fn texts(lang: &str) -> Vec<u8> {
    let mut out = table(&["itemtype", "itemtypeid", "itemname", "text"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&2u32.to_le_bytes());
    for (id, name) in [(1i64, format!("Sword {lang}")), (2, format!("Axe {lang}"))] {
        out.extend_from_slice(&1i64.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
        for text in [name.as_bytes(), b""] {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text);
        }
    }
    out
}

/// DBItemData (item 1:2 with a cast time) and its six text files in `dir`.
pub(super) fn binary_sdata(dir: &Path) -> Vec<(String, Vec<u8>)> {
    std::fs::create_dir_all(dir).unwrap();
    let columns = ["itemtype", "itemtypeid", "level", "casttime"];
    let mut files = vec![(
        "DBItemData.SData".to_owned(),
        table(&columns, &[[1, 1, 3, 0], [1, 2, 4, 700]]),
    )];
    for lang in LANGUAGES {
        files.push((format!("DBItemText_{lang}.SData"), texts(lang)));
    }
    for (name, bytes) in &files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    files
}

pub(super) fn new_files(dir: &Path, base: Option<&Path>) -> FormatTo {
    std::fs::create_dir_all(dir).unwrap();
    FormatTo::NewFile {
        dir: Some(dir.to_path_buf()),
        base: base.map(Path::to_path_buf),
    }
}

#[test]
fn episode_8s_db_items_become_item_sdata_and_back_over_their_folder() {
    let dir = tempfile::tempdir().unwrap();
    let state = super::tests::state(dir.path());
    let folder = dir.path().join("BinarySData");
    let files = binary_sdata(&folder);
    let db = open_file(&state, &folder.join("DBItemData.SData"))
        .unwrap()
        .table_id;
    let ids: Vec<&str> = format_targets(&state, db)
        .unwrap()
        .targets
        .iter()
        .map(|t| t.id)
        .collect();
    assert!(ids.contains(&"ep6") && !ids.contains(&"ep8-db"), "{ids:?}");

    let out = dir.path().join("as134");
    let made = change_format(&state, db, "ep6", &new_files(&out, None), false).unwrap();
    assert_eq!(made.lost[0], "cast_time: 1 item (1:2)");
    let others = ["BRZ", "FRC", "GER", "ITA", "SPN"].map(|l| {
        format!(
            "texts in DBItemText_{l}.SData (Item.SData holds one language: DBItemText_USA.SData's)"
        )
    });
    assert_eq!(
        made.lost[1..],
        others,
        "the languages the table does not hold, a line each"
    );
    let item = std::fs::read(out.join("Item.SData")).unwrap();
    let file = ItemFile::parse(&envelope::open(&item).unwrap()).unwrap();
    assert_eq!(file.groups[0][1].texts[0], b"Axe USA\0");
    let mine = || new_files(&dir.path().join("again"), Some(&folder));
    assert!(
        change_format(&state, db, "ep8-db", &mine(), true).is_err(),
        "it is that format already"
    );

    let wide = open_file(&state, &out.join("Item.SData")).unwrap().table_id;
    let no_base = change_format(
        &state,
        wide,
        "ep8-db",
        &new_files(&dir.path().join("x"), None),
        true,
    )
    .unwrap_err();
    assert!(
        no_base.message.contains("DBItemData.SData"),
        "{}",
        no_base.message
    );
    assert!(change_format(&state, wide, "ep8-db", &FormatTo::Client, true).is_err());
    let dry = change_format(&state, wide, "ep8-db", &mine(), true).unwrap();
    assert!(
        dry.lost.is_empty() && dry.written.is_empty(),
        "{:?}",
        dry.lost
    );
    assert_eq!(
        std::fs::read_dir(dir.path().join("again")).unwrap().count(),
        0,
        "a dry run writes nothing"
    );

    let made = change_format(&state, wide, "ep8-db", &mine(), false).unwrap();
    assert_eq!(made.written.len(), 7);
    for ((name, bytes), written) in files.iter().zip(&made.written) {
        assert!(written.path.ends_with(name), "{}", written.path.display());
        assert!(
            std::fs::read(&written.path).unwrap() == *bytes,
            "{name}: byte for byte"
        );
    }
    let refused = change_format(
        &state,
        wide,
        "ep8-db",
        &new_files(&folder, Some(&folder)),
        false,
    );
    assert!(refused.is_err(), "never over the files it is written from");
    assert_eq!(format_undo(&state, &made.written).unwrap().len(), 7);
    assert!(made.written.iter().all(|w| !w.path.exists()));
}
