//! Episode 8's tables of numbers with no legacy file: sigils, their effects and weapon skins (as the transform
//! tables): opened into the grid, saved back byte for byte, and one edited cell changing only its own bytes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::ep8_file::Ep8Format;
use super::fields::{bytes_of, int_of, set_int, tables_mut, tables_of};
use crate::tables::TableDocument;
use crate::tables::legacy_layout::{LAYOUT, store};
use crate::tables::text::CodePage;

/// An Episode 8 data file as the client has these: a zeroed 128-byte header, the column names, the rows.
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

/// `name`'s file opened, saved unchanged, then with the first row's `field` set to `value`: the bytes of each save.
fn round_trip(
    name: &str,
    bytes: &[u8],
    field: &str,
    value: u64,
) -> (TableDocument, Vec<u8>, Vec<u8>) {
    let store = store().unwrap();
    let (format, text) = Ep8Format::of_name(name, CodePage::default()).unwrap();
    assert!(!text);
    let table = format.open(bytes, None, LAYOUT, &store).unwrap();
    let mut doc = TableDocument::decode(&table, &store).unwrap();
    let same = format
        .write(&doc, bytes, None, &store, &mut Vec::new())
        .unwrap()
        .0;
    let schema = doc.schema.clone();
    set_int(
        &schema,
        &mut tables_mut(&schema, &mut doc.root, "records").unwrap()[0],
        field,
        value,
    )
    .unwrap();
    let edited = format
        .write(&doc, bytes, None, &store, &mut Vec::new())
        .unwrap()
        .0;
    (doc, same, edited)
}

/// A file's name, its columns, its rows and the column one edit changes.
type Case<'a> = (&'a str, &'a [&'a str], &'a [&'a [i64]], &'a str);

#[test]
fn sigils_sigil_effects_and_weapon_skins_open_and_save_back() {
    let cases: [Case; 3] = [
        (
            "DBSigilData.SData",
            &["sigil", "family", "familyname", "unique", "host"],
            &[&[1, 0, 0, 0, 1], &[2, 1, 7400, 1, 1]],
            "familyname",
        ),
        (
            "DBSigilEffectData.SData",
            &[
                "id",
                "owner",
                "ownerid",
                "count",
                "cond",
                "condvalue",
                "condvalue2",
                "kind",
                "p1",
                "p2",
                "p3",
                "p4",
                "p5",
            ],
            &[
                &[1, 1, 2, 0, 0, 0, 0, 1, 18, 5, 0, 0, 0],
                &[2, 2, 1, 2, -1, 0, 0, 2, 4, 3, 0, 0, 0],
            ],
            "p2",
        ),
        (
            "DBWeaponSkinData.SData",
            &["skin", "type", "weapon", "weapon1"],
            &[&[1, 13, 152, 165], &[2, 8, 141, 154]],
            "weapon1",
        ),
    ];
    for (name, columns, rows, field) in cases {
        let bytes = file(columns, rows);
        let (doc, same, edited) = round_trip(name, &bytes, field, 77);
        assert_eq!(same, bytes, "{name} saved unchanged");
        let records = super::fields::tables_of(&doc.schema, &doc.root, "records").unwrap();
        assert_eq!(records.len(), rows.len(), "{name}");
        assert_eq!(
            int_of(&doc.schema, &records[1], columns[2]).unwrap() as i64,
            rows[1][2],
            "{name}"
        );
        let at = columns.iter().position(|c| c == &field).unwrap();
        let cell = bytes.len() - rows.len() * columns.len() * 8 + at * 8;
        let mut want = bytes.clone();
        want[cell..cell + 8].copy_from_slice(&77i64.to_le_bytes());
        assert_eq!(edited, want, "{name}: only the edited cell changes");
    }
}

/// The real files of a newer Episode 8 client, in the folder `STUDIO_EP8_NEW`: each opens and saves back byte for byte.
#[test]
#[ignore = "needs the newer Episode 8 files"]
fn the_real_new_tables_save_back_byte_for_byte() {
    let dir = std::path::PathBuf::from(
        std::env::var_os("STUDIO_EP8_NEW").expect("STUDIO_EP8_NEW is not set"),
    );
    for name in [
        "DBSigilData",
        "DBSigilEffectData",
        "DBWeaponSkinData",
        "DBTransformModelData",
        "DBTransformWeaponModelData",
    ] {
        let bytes = std::fs::read(dir.join(format!("{name}.SData"))).unwrap();
        let store = store().unwrap();
        let (format, _) = Ep8Format::of_name(name, CodePage::default()).unwrap();
        let table = format
            .open(&bytes, None, LAYOUT, &store)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let doc = TableDocument::decode(&table, &store).unwrap();
        let back = format
            .write(&doc, &bytes, None, &store, &mut Vec::new())
            .unwrap()
            .0;
        assert_eq!(back, bytes, "{name}");
        println!(
            "{name}: {} rows",
            super::fields::tables_of(&doc.schema, &doc.root, "records")
                .unwrap()
                .len()
        );
    }
}

/// The newer client's DBItemData (`STUDIO_EP8_ITEMS`, its CRC32 not of its body): it opens, each weapon skin shows its
/// skin in `arg10`.
#[test]
#[ignore = "needs the newer client's DBItemData.SData"]
fn the_newer_clients_items_open_with_their_skins() {
    let bytes = std::fs::read(std::env::var_os("STUDIO_EP8_ITEMS").unwrap()).unwrap();
    let store = store().unwrap();
    let (format, _) = Ep8Format::of_name("DBItemData.SData", CodePage::default()).unwrap();
    let doc =
        TableDocument::decode(&format.open(&bytes, None, LAYOUT, &store).unwrap(), &store).unwrap();
    let items = tables_of(&doc.schema, &doc.root, "items").unwrap();
    let skin = (items.iter())
        .find(|r| int_of(&doc.schema, r, "key").unwrap() == (213 << 8) | 1)
        .unwrap();
    let record = bytes_of(&doc.schema, skin, "fixed_record").unwrap();
    assert_eq!(u32::from_le_bytes(record[114..118].try_into().unwrap()), 1);
    assert_eq!(items.len(), 28_723);
}
