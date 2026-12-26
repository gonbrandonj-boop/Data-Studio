//! An Episode 8 table the studio has no form for, opened by the columns its file names: which files are, what the
//! grid gets, and that a save changes only the cells that were changed.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::envelope;
use super::ep8_file::Ep8Format;
use super::fields::{new_row, object_of, set_int, signed_of, tables_mut, tables_of};
use crate::fb::{Value, Vector};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;

const NAME: &str = "DBMysteryData.SData";

/// An Episode 8 data file: a zeroed 128-byte header, the column names, the rows of 8-byte cells.
fn file(columns: &[&str], rows: &[&[i64]]) -> Vec<u8> {
    let mut out = vec![0u8; 128];
    out.extend((columns.len() as u32).to_le_bytes());
    for c in columns {
        out.push(c.len() as u8);
        out.extend(c.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((rows.len() as u32).to_le_bytes());
    for r in rows {
        out.extend(r.iter().flat_map(|v| v.to_le_bytes()));
    }
    out
}

/// `plain` in the envelope Episode 8 keeps its tables in: the body's CRC32 at 44, its padded length at 48.
fn db(plain: &[u8]) -> Vec<u8> {
    let mut out = envelope::seal(b"").unwrap()[..envelope::HEADER].to_vec();
    let mut body = plain.to_vec();
    body.resize(plain.len().next_multiple_of(16), 0);
    out[40..44].fill(0);
    out[44..48].copy_from_slice(&envelope::crc32(plain).to_le_bytes());
    out[48..52].copy_from_slice(&(body.len() as u32).to_le_bytes());
    envelope::encrypt(&mut body);
    [out, body].concat()
}

fn format(name: &str, bytes: &[u8]) -> Option<Ep8Format> {
    Ep8Format::of_bytes(name, bytes, CodePage::default())
}

/// The document of `bytes` and the store it was opened with.
fn opened(bytes: &[u8]) -> (Ep8Format, TableDocument, crate::tables::LayoutStore) {
    let store = store().unwrap();
    let format = format(NAME, bytes).unwrap();
    let table = format.open(bytes, None, LAYOUT, &store).unwrap();
    let doc = TableDocument::decode(&table, &store).unwrap();
    (format, doc, store)
}

fn saved(format: Ep8Format, doc: &TableDocument, bytes: &[u8]) -> crate::error::Result<Vec<u8>> {
    // A save has a store of its own, which knows nothing of the file's columns yet.
    let store = store().unwrap();
    let made = format.write(doc, bytes, None, &store, &mut Vec::new())?;
    assert!(made.1.is_none());
    Ok(made.0)
}

const COLUMNS: [&str; 4] = ["zeta", "id", "Grade_2", "bonus"];
const ROWS: [&[i64]; 3] = [
    &[1, 10, -1, i64::MAX],
    &[2, 20, 0, i64::MIN],
    &[3, 30, 7, 0],
];

#[test]
fn only_a_file_no_table_goes_by_and_that_names_number_columns_is_opened_by_them() {
    let bytes = file(&COLUMNS, &ROWS);
    assert!(format(NAME, &bytes).unwrap().own_columns());
    // In Episode 8's envelope too, and whatever it is called.
    assert!(format("Anything at all.SData", &db(&bytes)).is_some());
    // A name a table goes by, new or old, keeps its own reader.
    for known in [
        "DBItemData.SData",
        "DBWeaponSkinData (2).SData",
        "Item.SData",
        "Cash.SData",
    ] {
        assert!(format(known, &bytes).is_none(), "{known}");
    }
    let refused = [
        ("a text column", file(&["id", "ProductCode"], &[])),
        ("a column twice", file(&["id", "id"], &[&[1, 2]])),
        (
            "a column twice but for its capitals",
            file(&["id", "ID"], &[&[1, 2]]),
        ),
        (
            "the older tables' envelope",
            envelope::seal(&bytes).unwrap(),
        ),
        ("the older tables' envelope with a length at 48", {
            let mut older = envelope::seal(&bytes).unwrap();
            let length = (older.len() - envelope::HEADER) as u32;
            older[48..52].copy_from_slice(&length.to_le_bytes());
            assert!(envelope::open(&older).is_ok() && envelope::open_db(&older).is_ok());
            older
        }),
        (
            "a name of other signs",
            file(&["id", "my column"], &[&[1, 2]]),
        ),
        ("no name", file(&["id", ""], &[&[1, 2]])),
        ("bytes after the rows", [bytes.clone(), vec![9; 4]].concat()),
        ("a cut row", bytes[..bytes.len() - 3].to_vec()),
        (
            "an older table",
            [&3u32.to_le_bytes()[..], &[7u8; 60]].concat(),
        ),
        ("nothing", Vec::new()),
    ];
    for (what, bytes) in refused {
        assert!(format(NAME, &bytes).is_none(), "{what}");
    }
}

#[test]
fn the_rows_have_the_files_columns_in_its_order_and_every_number_whole() {
    let (_, doc, _) = opened(&file(&COLUMNS, &ROWS));
    assert_eq!(&doc.schema_id, b"COLS");
    let row = doc
        .schema
        .object(object_of(&doc.schema, "Columns").unwrap())
        .unwrap();
    let declared: Vec<&str> = (row.declared.iter())
        .map(|&i| row.fields[i].name.as_str())
        .collect();
    assert_eq!(declared, COLUMNS);
    let records = tables_of(&doc.schema, &doc.root, "records").unwrap();
    assert_eq!(records.len(), ROWS.len());
    for (record, cells) in records.iter().zip(ROWS) {
        for (name, cell) in COLUMNS.iter().zip(cells) {
            assert_eq!(
                signed_of(&doc.schema, record, name).unwrap(),
                *cell,
                "{name}"
            );
        }
    }
    // A table of no rows opens too.
    let (_, empty, _) = opened(&file(&COLUMNS, &[]));
    assert!(
        tables_of(&empty.schema, &empty.root, "records")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_save_gives_the_file_back_and_an_edit_changes_only_its_cell() {
    let bytes = file(&COLUMNS, &ROWS);
    let (format, mut doc, _) = opened(&bytes);
    assert_eq!(saved(format, &doc, &bytes).unwrap(), bytes);
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, "records").unwrap();
    set_int(&schema, &mut rows[1], "Grade_2", (-5i64) as u64).unwrap();
    let edited = saved(format, &doc, &bytes).unwrap();
    // Row 1, the third column: 8 bytes of the 4 * 8 a row has.
    let cell = bytes.len() - 2 * 32 + 16;
    let mut want = bytes.clone();
    want[cell..cell + 8].copy_from_slice(&(-5i64).to_le_bytes());
    assert_eq!(edited, want);
}

#[test]
fn rows_are_added_and_taken_out_and_the_count_follows() {
    let bytes = file(&COLUMNS, &ROWS);
    let (format, mut doc, _) = opened(&bytes);
    let schema = doc.schema.clone();
    let mut added = new_row(&schema, object_of(&schema, "Columns").unwrap()).unwrap();
    set_int(&schema, &mut added, "id", 40).unwrap();
    let Some(Value::Vector(Vector::Tables(rows))) = doc.root.fields.iter_mut().flatten().next()
    else {
        panic!("no records");
    };
    rows.remove(0);
    rows.push(added);
    let made = saved(format, &doc, &bytes).unwrap();
    let want: [&[i64]; 3] = [ROWS[1], ROWS[2], &[0, 40, 0, 0]];
    assert_eq!(made, file(&COLUMNS, &want));
}

#[test]
fn a_file_in_episode_8s_envelope_is_saved_in_it_again_with_its_checksum_and_length() {
    let plain = file(&COLUMNS, &ROWS);
    let bytes = db(&plain);
    assert_eq!(envelope::open_db(&bytes).unwrap(), plain, "the game's form");
    let (format, mut doc, _) = opened(&bytes);
    assert_eq!(saved(format, &doc, &bytes).unwrap(), bytes);
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, "records").unwrap();
    set_int(&schema, &mut rows[0], "bonus", 12).unwrap();
    let made = saved(format, &doc, &bytes).unwrap();
    // The envelope's own reader takes it: the checksum and the length are the new body's.
    let want: [&[i64]; 3] = [&[1, 10, -1, 12], ROWS[1], ROWS[2]];
    assert_eq!(envelope::open_db(&made).unwrap(), file(&COLUMNS, &want));
    // A row more makes the body longer than its last block held.
    let Some(Value::Vector(Vector::Tables(rows))) = doc.root.fields.iter_mut().flatten().next()
    else {
        panic!("no records");
    };
    rows.push(new_row(&schema, object_of(&schema, "Columns").unwrap()).unwrap());
    let longer = saved(format, &doc, &bytes).unwrap();
    let want: [&[i64]; 4] = [&[1, 10, -1, 12], ROWS[1], ROWS[2], &[0, 0, 0, 0]];
    assert_eq!(envelope::open_db(&longer).unwrap(), file(&COLUMNS, &want));
}

#[test]
fn zeros_after_the_rows_of_a_plain_file_stay_and_a_table_of_no_rows_gets_one() {
    let padded = [file(&COLUMNS, &ROWS), vec![0; 7]].concat();
    let (format, mut doc, _) = opened(&padded);
    assert_eq!(saved(format, &doc, &padded).unwrap(), padded);
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, "records").unwrap();
    set_int(&schema, &mut rows[2], "zeta", 9).unwrap();
    let want: [&[i64]; 3] = [ROWS[0], ROWS[1], &[9, 30, 7, 0]];
    assert_eq!(
        saved(format, &doc, &padded).unwrap(),
        [file(&COLUMNS, &want), vec![0; 7]].concat()
    );

    let empty = file(&COLUMNS, &[]);
    let (format, mut doc, _) = opened(&empty);
    assert_eq!(saved(format, &doc, &empty).unwrap(), empty);
    let schema = doc.schema.clone();
    let mut row = new_row(&schema, object_of(&schema, "Columns").unwrap()).unwrap();
    set_int(&schema, &mut row, "bonus", 5).unwrap();
    let list = crate::sdata::fields::object_of(&schema, "ColumnsTable").unwrap();
    let at = schema.object(list).unwrap().field_index("records").unwrap();
    doc.root.fields[at] = Some(Value::Vector(Vector::Tables(vec![row])));
    assert_eq!(
        saved(format, &doc, &empty).unwrap(),
        file(&COLUMNS, &[&[0, 0, 0, 5]])
    );
}

#[test]
fn a_wide_table_opens_and_saves_every_column_at_its_own_place() {
    let names: Vec<String> = (0..600).map(|i| format!("c{i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let cells: Vec<i64> = (0..600).map(|i| i * 3 - 7).collect();
    let bytes = file(&names, &[&cells, &cells]);
    let (format, mut doc, _) = opened(&bytes);
    let records = tables_of(&doc.schema, &doc.root, "records").unwrap();
    // c10 sorts before c2 among the fields: each is still its own column.
    for at in [0, 2, 10, 99, 100, 599] {
        assert_eq!(
            signed_of(&doc.schema, &records[1], names[at]).unwrap(),
            cells[at],
            "{at}"
        );
    }
    assert_eq!(saved(format, &doc, &bytes).unwrap(), bytes);
    let schema = doc.schema.clone();
    let rows = tables_mut(&schema, &mut doc.root, "records").unwrap();
    set_int(&schema, &mut rows[1], "c10", 1).unwrap();
    let mut changed = cells.clone();
    changed[10] = 1;
    assert_eq!(
        saved(format, &doc, &bytes).unwrap(),
        file(&names, &[&cells, &changed])
    );
}

#[test]
fn a_table_is_not_saved_over_a_file_with_other_columns() {
    let bytes = file(&COLUMNS, &ROWS);
    let (format, doc, _) = opened(&bytes);
    for other in [
        file(&["zeta", "id", "Grade_2"], &[&[1, 2, 3]]),
        file(&["zeta", "id", "Grade_2", "other"], &[&[1, 2, 3, 4]]),
    ] {
        let why = saved(format, &doc, &other).unwrap_err().to_string();
        assert!(why.contains("other columns than this one names"), "{why}");
    }
}
