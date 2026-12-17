//! Episode 8's `DBItemData` with its six text files and items, over synthetic
//! files: DB -> 134 lists the cast time; 134 -> DB keeps each existing row's six texts, lists a source name none of
//! them has, gives a new row its one text in all six, keeps the row counts equal; DB -> 134 -> DB gives the files back.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::change;
use crate::sdata::Kind;
use crate::sdata::item::{EP64_RECORD, ItemFile, ItemRecord};

const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];

/// An Episode 8 table: a 0x80-byte head, the column names, the rows of 8-byte cells.
fn table(columns: &[&str], rows: &[Vec<i64>]) -> Vec<u8> {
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

/// A text file of the two item keys: each row's name and description.
fn texts(rows: &[((i64, i64), &str)]) -> Vec<u8> {
    let mut out = table(&["itemtype", "itemtypeid", "itemname", "text"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for ((t, id), name) in rows {
        out.extend_from_slice(&t.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
        for text in [name.as_bytes(), b""] {
            out.extend_from_slice(&(text.len() as u32).to_le_bytes());
            out.extend_from_slice(text);
        }
    }
    out
}

/// Items 1:1 (level 3) and 1:2 (level 4, cast time 700), named in each language `<name> <LANG>`.
fn base() -> Vec<(String, Vec<u8>)> {
    let columns = ["itemtype", "itemtypeid", "level", "casttime"];
    let data = table(&columns, &[vec![1, 1, 3, 0], vec![1, 2, 4, 700]]);
    let mut files = vec![("DBItemData.SData".to_owned(), data)];
    for lang in LANGUAGES {
        let rows = [
            ((1, 1), format!("Sword {lang}")),
            ((1, 2), format!("Axe {lang}")),
        ];
        let rows: Vec<((i64, i64), &str)> = rows.iter().map(|(k, n)| (*k, n.as_str())).collect();
        files.push((format!("DBItemText_{lang}.SData"), texts(&rows)));
    }
    files
}

fn source_db() -> Vec<(String, Vec<u8>)> {
    let files = base();
    vec![files[0].clone(), files[6].clone()]
}

fn record(level: u8, t: u8, id: u8) -> Vec<u8> {
    let mut fixed = vec![0; EP64_RECORD];
    (fixed[0], fixed[1], fixed[4], fixed[14], fixed[15]) = (t, id, level, t, t);
    fixed
}

fn item(name: &str, fixed: Vec<u8>) -> ItemRecord {
    ItemRecord {
        texts: [[name.as_bytes(), &[0]].concat(), vec![0]],
        fixed,
    }
}

#[test]
fn a_db_table_becomes_134_and_lists_its_cast_time() {
    let made = change(Kind::Item, &source_db(), "ep6", Some(false), &[]).unwrap();
    let cast = made.lost.iter().find(|l| l.what == "cast_time").unwrap();
    assert_eq!(cast.rows, ["1:2"]);
    assert_eq!(made.outputs[0].name, "Item.SData");
    let file = ItemFile::parse(&made.outputs[0].bytes).unwrap();
    assert_eq!(file.groups[0][0].fixed[4], 3);
    assert_eq!(file.groups[0][1].texts[0], b"Axe USA\0");
}

#[test]
fn a_134_table_into_the_db_keeps_each_rows_six_texts_and_gives_a_new_row_its_text_in_all_six() {
    let file = ItemFile {
        record: EP64_RECORD,
        groups: vec![vec![
            item("Sword USA", record(9, 1, 1)),
            item("Hammer", record(4, 1, 2)),
            item("Bow", record(5, 1, 3)),
        ]],
    };
    let source = [("Item.SData".to_owned(), file.write())];
    let made = change(Kind::Item, &source, "ep8-db", None, &base()).unwrap();
    let name = made
        .lost
        .iter()
        .find(|l| l.what.starts_with("name"))
        .unwrap();
    assert_eq!(name.rows, ["1:2"], "{:?}", made.lost);
    assert!(
        name.what
            .contains("keeps its own name in each language it has one")
    );
    assert!(
        made.filled.iter().any(|f| f.contains("cast_time")),
        "{:?}",
        made.filled
    );
    let names: Vec<&str> = made.outputs.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(names.len(), 7, "{names:?}");
    for (i, lang) in LANGUAGES.iter().enumerate() {
        let text = &made.outputs[i + 1];
        assert_eq!(text.name, format!("DBItemText_{lang}.SData"));
        let rows = [
            ((1, 1), format!("Sword {lang}")),
            ((1, 2), format!("Axe {lang}")),
            ((1, 3), "Bow".to_owned()),
        ];
        let rows: Vec<((i64, i64), &str)> = rows.iter().map(|(k, n)| (*k, n.as_str())).collect();
        assert_eq!(
            text.bytes,
            texts(&rows),
            "{lang}: three rows in every language"
        );
    }
    // Back as 134: the level edit, and item 1:2 keeps its cast time in the data file.
    let back = [made.outputs[0].clone(), made.outputs[6].clone()];
    let back = [
        (back[0].name.clone(), back[0].bytes.clone()),
        (back[1].name.clone(), back[1].bytes.clone()),
    ];
    let wide = change(Kind::Item, &back, "ep6", Some(false), &[]).unwrap();
    let cast = wide.lost.iter().find(|l| l.what == "cast_time").unwrap();
    assert_eq!(cast.rows, ["1:2"]);
    let file = ItemFile::parse(&wide.outputs[0].bytes).unwrap();
    assert_eq!(file.groups[0][0].fixed[4], 9);
}

#[test]
fn db_to_134_and_back_gives_the_db_files_byte_for_byte() {
    let wide = change(Kind::Item, &source_db(), "ep6", Some(false), &[]).unwrap();
    let source = [("Item.SData".to_owned(), wide.outputs[0].bytes.clone())];
    let back = change(Kind::Item, &source, "ep8-db", None, &base()).unwrap();
    assert!(back.lost.is_empty(), "{:?}", back.lost);
    let files: Vec<(String, Vec<u8>)> = back
        .outputs
        .into_iter()
        .map(|o| (o.name, o.bytes))
        .collect();
    assert_eq!(files, base());
}

#[test]
fn episode_8_binarysdata_needs_its_base() {
    let source = [(
        "Item.SData".to_owned(),
        ItemFile {
            record: EP64_RECORD,
            groups: vec![],
        }
        .write(),
    )];
    let why = change(Kind::Item, &source, "ep8-db", None, &[])
        .unwrap_err()
        .to_string();
    assert!(why.contains("DBItemData.SData"), "{why}");
}

/// DB -> 134 names, a line each, the five languages Item.SData does not hold.
#[test]
fn db_to_134_names_the_languages_item_sdata_does_not_hold() {
    let made = change(Kind::Item, &source_db(), "ep6", Some(false), &[]).unwrap();
    let others: Vec<String> = (made.lost.iter())
        .filter(|l| l.what.starts_with("texts in DBItemText_"))
        .map(|l| l.line())
        .collect();
    assert_eq!(others.len(), 5, "{:?}", made.lost);
    for (line, lang) in others.iter().zip(["BRZ", "FRC", "GER", "ITA", "SPN"]) {
        assert!(
            line.starts_with(&format!("texts in DBItemText_{lang}.SData")),
            "{line}"
        );
        assert!(line.contains("DBItemText_USA.SData"), "{line}");
    }
}

/// A row new to DBItemData with a text row in one language (a text without an item) keeps that
/// row and gets the table's text in the other five; the columns no field reads, 0 in a new row, are named.
#[test]
fn a_new_row_gets_the_tables_text_where_it_has_no_row_and_its_zeroed_columns_are_named() {
    let mut base = base();
    let columns = ["itemtype", "itemtypeid", "level", "casttime", "bonus"];
    base[0].1 = table(&columns, &[vec![1, 1, 3, 0, 5], vec![1, 2, 4, 700, 0]]);
    base[3].1 = texts(&[
        ((1, 1), "Sword GER"),
        ((1, 2), "Axe GER"),
        ((1, 3), "Bogen"),
    ]);
    let file = ItemFile {
        record: EP64_RECORD,
        groups: vec![vec![
            item("Sword USA", record(9, 1, 1)),
            item("Axe USA", record(4, 1, 2)),
            item("Bow", record(5, 1, 3)),
        ]],
    };
    let source = [("Item.SData".to_owned(), file.write())];
    let made = change(Kind::Item, &source, "ep8-db", None, &base).unwrap();
    assert!(
        !made.lost.iter().any(|l| l.rows.iter().any(|r| r == "1:3")),
        "{:?}",
        made.lost
    );
    assert!(
        made.filled
            .iter()
            .any(|f| f.starts_with("bonus: 0 for 1 new item (1:3)")),
        "{:?}",
        made.filled
    );
    for (i, lang) in LANGUAGES.iter().enumerate() {
        let third = if *lang == "GER" { "Bogen" } else { "Bow" };
        let rows = [
            ((1, 1), format!("Sword {lang}")),
            ((1, 2), format!("Axe {lang}")),
            ((1, 3), third.to_owned()),
        ];
        let rows: Vec<((i64, i64), &str)> = rows.iter().map(|(k, n)| (*k, n.as_str())).collect();
        assert_eq!(made.outputs[i + 1].bytes, texts(&rows), "{lang}");
    }
}
