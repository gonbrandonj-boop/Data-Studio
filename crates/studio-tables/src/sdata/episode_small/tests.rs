//! Small-table formats over synthetic files: the same body in each client's envelope (GuildHouse.SData never in
//! one); a client without the file refused in words; Episode 8's BinarySData small tables to the legacy file with
//! the values it cannot hold listed, and the legacy file written over Episode 8's own files, each row keeping its
//! six texts; DB -> legacy -> DB byte for byte.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::sdata::cash::{CashFile, CashRecord, HEAD};
use crate::sdata::episode::{Change, base_of, change, form, row_of, sealed, targets};
use crate::sdata::priest_talk::{PriestTalkEntry, PriestTalkFile};
use crate::sdata::set_item::{SetItemFile, SetRecord, bonus_text};
use crate::sdata::{Kind, envelope, plain};

type Files = Vec<(String, Vec<u8>)>;

const LANGUAGES: [&str; 6] = ["BRZ", "FRC", "GER", "ITA", "SPN", "USA"];
const KINDS: [Kind; 6] = [
    Kind::Cash,
    Kind::KillStatus,
    Kind::GuildHouse,
    Kind::SetItem,
    Kind::DualLayerClothes,
    Kind::PriestTalk,
];

/// An Episode 8 table: a 0x80-byte head, the column names, the rows of 8-byte cells (a ProductCode column holds the row's
/// code: a length byte, then the bytes).
fn table(columns: &[String], rows: &[(Vec<i64>, &[u8])]) -> Vec<u8> {
    let mut out = vec![0; 0x80];
    out.extend_from_slice(&(columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (cells, code) in rows {
        let mut cells = cells.iter();
        for name in columns {
            if name == "ProductCode" {
                out.push(code.len() as u8);
                out.extend_from_slice(code);
            } else {
                out.extend_from_slice(&cells.next().unwrap().to_le_bytes());
            }
        }
    }
    out
}

/// A text file: `header`'s columns, each row its key and its texts.
fn texts(header: &[&str], rows: &[(i64, Vec<String>)]) -> Vec<u8> {
    let names: Vec<String> = header.iter().map(|s| (*s).to_owned()).collect();
    let mut out = table(&names, &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (key, strings) in rows {
        out.extend_from_slice(&key.to_le_bytes());
        for s in strings {
            out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            out.extend_from_slice(s.as_bytes());
        }
    }
    out
}

/// The list's line for a set of the files whose second bonus is not the table's.
const KEPT_BONUS: &str = "seteff2 (not kept: Episode 8's row of the same id keeps its own in each language it has one, \
                          even where the set's numbers differ): 1 set (1)";

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn lines(change: &Change) -> Vec<String> {
    change.lost.iter().map(|l| l.line()).collect()
}

// --- the legacy files ---

/// A product's 136 bytes: +0x08, the category, the icon, the price, its first item and count.
fn head(goods: u32, category: u32, icon: u32, price: u32, item: u32, count: u8) -> [u8; HEAD] {
    let mut head = [0; HEAD];
    for (at, v) in [goods, category, icon, price, item].into_iter().enumerate() {
        head[4 * at..4 * at + 4].copy_from_slice(&v.to_le_bytes());
    }
    head[20] = count;
    head
}

fn product(head: [u8; HEAD], texts: [&[u8]; 3]) -> CashRecord {
    CashRecord {
        head,
        texts: texts.map(<[u8]>::to_vec),
    }
}

fn set(id: u16, name: &[u8], first: [u16; 2]) -> SetRecord {
    let mut members = [[0; 2]; 13];
    members[0] = first;
    SetRecord {
        id,
        name: name.to_vec(),
        members,
        bonuses: core::array::from_fn(|k| {
            if k == 1 {
                b"+5 STR\0".to_vec()
            } else {
                b"0\0".to_vec()
            }
        }),
    }
}

fn clothes_file(rows: &[[u16; 7]]) -> Vec<u8> {
    let mut out = (rows.len() as u32).to_le_bytes().to_vec();
    out.extend(rows.iter().flatten().flat_map(|w| w.to_le_bytes()));
    out
}

/// A plain body of each small table, as its legacy file stores it.
fn legacy(kind: Kind) -> Vec<u8> {
    match kind {
        Kind::Cash => CashFile {
            products: vec![product(
                head(1, 2, 3, 100, 500, 1),
                [b"Potion\0\0", b"PC1\0\0", b"Heals\0\0"],
            )],
        }
        .write()
        .unwrap(),
        Kind::KillStatus => {
            let mut out = 2u32.to_le_bytes().to_vec();
            for country in [0, 1] {
                let mut record = [0u8; 25];
                (record[0], record[1], record[7], record[8]) = (country, 3, 4, 20);
                out.extend_from_slice(&record);
            }
            out
        }
        Kind::GuildHouse => (0..=255u8).cycle().take(648).collect(),
        Kind::SetItem => SetItemFile {
            sets: vec![set(1, b"Knight\0", [1, 10])],
        }
        .write()
        .unwrap(),
        Kind::DualLayerClothes => clothes_file(&[[1, 10, 11, 12, 13, 0, 14]]),
        _ => PriestTalkFile {
            sections: vec![vec![PriestTalkEntry {
                value: 1,
                light_text: b"Light\0".to_vec(),
                fury_text: b"Fury\0".to_vec(),
            }]],
        }
        .write(),
    }
}

// --- Episode 8's BinarySData ---

fn cash_columns() -> Vec<String> {
    let mut columns = names(&[
        "goods_id",
        "type",
        "icon",
        "Multi_BuyCost1",
        "Multi_BuyCost2",
    ]);
    for k in 1..=24 {
        columns.extend([format!("ItemID{k}"), format!("ItemCount{k}")]);
    }
    columns.push("ProductCode".to_owned());
    columns
}

/// A row of DBItemSellData's 53 numbers: goods_id, type, icon, the two prices, the first item and count.
fn sell_row(cells: [i64; 7]) -> Vec<i64> {
    let mut row = cells.to_vec();
    row.resize(53, 0);
    row
}

/// DBItemSellData (products 1 and 2, with a second price of 7 and 9) and its six text files, `Potion <LANG>` and
/// `Elixir <LANG>`.
fn sell_base() -> Vec<(String, Vec<u8>)> {
    let rows = [
        (sell_row([1, 2, 3, 100, 7, 500, 1]), &b"PC1"[..]),
        (sell_row([2, 1, 4, 50, 9, 600, 2]), b"PC2"),
    ];
    let mut files = vec![(
        "DBItemSellData.SData".to_owned(),
        table(&cash_columns(), &rows),
    )];
    for lang in LANGUAGES {
        let rows = [
            (1, vec![format!("Potion {lang}"), format!("Heals {lang}")]),
            (
                2,
                vec![format!("Elixir {lang}"), format!("Restores {lang}")],
            ),
        ];
        files.push((
            format!("DBItemSellText_{lang}.SData"),
            texts(&["ProductName", "text"], &rows),
        ));
    }
    files
}

fn set_columns() -> Vec<String> {
    let mut columns = names(&["id"]);
    for k in 1..=13 {
        columns.extend([format!("category{k}"), format!("number{k}")]);
    }
    columns
}

fn set_texts(lang: &str, ids: &[i64]) -> Vec<u8> {
    let mut header = vec!["id".to_owned(), "name".to_owned()];
    header.extend((1..=13).map(|k| format!("seteff{k}")));
    let header: Vec<&str> = header.iter().map(String::as_str).collect();
    let row = |&id: &i64| {
        let bonus = |k: usize| {
            if k == 2 {
                format!("+{id} STR {lang}")
            } else {
                "0".to_owned()
            }
        };
        let strings = std::iter::once(format!("Set {id} {lang}")).chain((1..=13).map(bonus));
        (id, strings.collect())
    };
    texts(&header, &ids.iter().map(row).collect::<Vec<_>>())
}

/// DBSetItemData: set 1 with its first member 1:`number`, set 2 with 2:20; and the six text files.
fn set_base(number: i64) -> Vec<(String, Vec<u8>)> {
    let row = |id: i64, category: i64, number: i64| {
        let mut row = vec![id, category, number];
        row.resize(27, 0);
        (row, &b""[..])
    };
    let rows = [row(1, 1, number), row(2, 2, 20)];
    let mut files = vec![(
        "DBSetItemData.SData".to_owned(),
        table(&set_columns(), &rows),
    )];
    for lang in LANGUAGES {
        files.push((
            format!("DBSetItemText_{lang}.SData"),
            set_texts(lang, &[1, 2]),
        ));
    }
    files
}

fn clothes_base(top: i64) -> Vec<(String, Vec<u8>)> {
    let columns = names(&["id", "top", "hand", "bottom", "shoe", "empty", "helmet"]);
    let rows = [
        (vec![5, top, 11, 12, 13, 0, 14], &b""[..]),
        (vec![6, 20, 21, 22, 23, 0, 24], b""),
    ];
    vec![(
        "DBDualLayerClothesData.SData".to_owned(),
        table(&columns, &rows),
    )]
}

fn usa(files: &[(String, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    vec![files[0].clone(), files[6].clone()]
}

fn named(file: &str, bytes: Vec<u8>) -> [(String, Vec<u8>); 1] {
    [(file.to_owned(), bytes)]
}

// --- the tests ---

#[test]
fn the_same_body_goes_to_each_client_in_its_envelope() {
    for kind in KINDS {
        let body = legacy(kind);
        let present = targets(kind).iter().filter(|t| t.file == kind.file_name());
        let present: Vec<_> = present.filter(|t| !t.label.contains("has no")).collect();
        assert!(present.len() >= 2, "{kind:?}: {present:?}");
        for target in present {
            let own = kind != Kind::GuildHouse && sealed(target.episode, target.file);
            let states: &[bool] = if kind == Kind::GuildHouse {
                &[false]
            } else {
                &[false, true]
            };
            for &enveloped in states {
                let source = if enveloped {
                    envelope::seal(&body).unwrap()
                } else {
                    body.clone()
                };
                let made = change(
                    kind,
                    &named(kind.file_name(), source.clone()),
                    target.id,
                    None,
                    &[],
                )
                .unwrap();
                assert!(
                    made.same && made.lost.is_empty() && made.filled.is_empty(),
                    "{kind:?} {}",
                    target.id
                );
                let [out] = &made.outputs[..] else {
                    panic!("{kind:?}: one file")
                };
                assert_eq!(out.name, target.file);
                assert_eq!(
                    plain(kind, &out.bytes).unwrap(),
                    body,
                    "{kind:?} {}: the same body",
                    target.id
                );
                assert_eq!(
                    envelope::is_enveloped(&out.bytes),
                    own,
                    "{kind:?} {}: its envelope",
                    target.id
                );
                if enveloped == own {
                    assert_eq!(out.bytes, source, "{kind:?} {}: kept as it is", target.id);
                }
                // A Replace keeps the entry's envelope; GuildHouse.SData is read raw, never in one.
                let kept = change(
                    kind,
                    &named(kind.file_name(), source),
                    target.id,
                    Some(!own),
                    &[],
                )
                .unwrap();
                let want = !own && kind != Kind::GuildHouse;
                assert_eq!(
                    envelope::is_enveloped(&kept.outputs[0].bytes),
                    want,
                    "{kind:?} {}",
                    target.id
                );
            }
        }
    }
}

#[test]
fn a_client_without_the_file_is_refused_in_words() {
    let refused = [
        (
            Kind::GuildHouse,
            "ep4",
            "Episode 4's client has no GuildHouse.SData",
        ),
        (
            Kind::SetItem,
            "ep4",
            "Episode 4's client has no SetItem.SData",
        ),
        (
            Kind::SetItem,
            "ep5",
            "Episode 5's client has no SetItem.SData",
        ),
        (
            Kind::DualLayerClothes,
            "ep4",
            "Episode 4's client has no DualLayerClothes.SData",
        ),
        (
            Kind::DualLayerClothes,
            "ep5",
            "Episode 5's client has no DualLayerClothes.SData",
        ),
    ];
    for (kind, target, words) in refused {
        let source = named(kind.file_name(), legacy(kind));
        let error = change(kind, &source, target, None, &[])
            .unwrap_err()
            .to_string();
        assert!(error.contains(words), "{kind:?} {target}: {error}");
        let label = targets(kind).iter().find(|t| t.id == target).unwrap().label;
        assert!(label.contains("its client has no"), "{label}");
    }
}

#[test]
fn a_clothes_part_of_70000_is_listed_before_the_legacy_file_is_written() {
    let source = clothes_base(70_000);
    let made = change(Kind::DualLayerClothes, &source, "ep6", None, &[]).unwrap();
    assert_eq!(
        lines(&made),
        ["top (too large for its 2 bytes in DualLayerClothes.SData): 1 record (5)"]
    );
    let body = plain(Kind::DualLayerClothes, &made.outputs[0].bytes).unwrap();
    assert!(envelope::is_enveloped(&made.outputs[0].bytes));
    assert_eq!(body.len(), 4 + 2 * 14);
    assert_eq!(
        &body[4..8],
        [
            5,
            0,
            (70_000u32 & 0xFF) as u8,
            (70_000u32 >> 8 & 0xFF) as u8
        ]
    );
    assert!(!made.same);
}

#[test]
fn a_small_table_offers_its_clients_and_never_a_table_document() {
    assert!(
        KINDS
            .iter()
            .all(|&k| targets(k).iter().all(|t| t.file.ends_with(".SData")))
    );
    let ids = |kind: Kind| {
        form(kind, &named(kind.file_name(), legacy(kind)))
            .unwrap()
            .targets
    };
    assert_eq!(ids(Kind::PriestTalk), ["ep4", "ep5", "ep6", "ep8"]);
    assert_eq!(ids(Kind::GuildHouse), ["ep5", "ep6", "ep8"]);
    assert_eq!(ids(Kind::SetItem), ["ep6", "ep8"]);
    assert_eq!(ids(Kind::Cash), ["ep4", "ep5", "ep6", "ep8"]);
    assert_eq!(
        ids(Kind::KillStatus),
        ["ep4", "ep5", "ep6", "ep8", "ep8-db"]
    );
    let killed = form(
        Kind::KillStatus,
        &named("KillStatus.SData", legacy(Kind::KillStatus)),
    )
    .unwrap();
    assert_eq!(killed.row, Some(25));
    assert_eq!(row_of(Kind::DualLayerClothes, "ep6"), Some(14));
    assert_eq!(row_of(Kind::DualLayerClothes, "ep4"), None);
    assert_eq!(row_of(Kind::DualLayerClothes, "ep8-db"), None);
    assert_eq!(row_of(Kind::KillStatus, "ep8-db"), Some(25));
    assert_eq!(base_of(Kind::Cash, "ep8-db").len(), 7);
    assert_eq!(base_of(Kind::SetItem, "ep8-db")[0], "DBSetItemData.SData");
    assert_eq!(
        base_of(Kind::DualLayerClothes, "ep8-db"),
        ["DBDualLayerClothesData.SData"]
    );
    assert!(base_of(Kind::KillStatus, "ep8-db").is_empty());
    let db = form(Kind::DualLayerClothes, &clothes_base(1)).unwrap();
    assert_eq!(db.targets, ["ep8-db"]);
    let error = change(
        Kind::DualLayerClothes,
        &clothes_base(1),
        "ep8-db",
        None,
        &[],
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("already Episode 8's BinarySData"),
        "{error}"
    );
    let note = targets(Kind::Cash)
        .iter()
        .find(|t| t.id == "ep8-db")
        .unwrap()
        .note
        .unwrap();
    assert!(!note.contains("no client reads"), "{note}");
}

#[test]
fn cash_into_the_db_keeps_each_rows_six_texts_and_gives_a_new_product_its_own_in_all_six() {
    let file = CashFile {
        products: vec![
            product(
                head(1, 2, 3, 100, 500, 1),
                [b"Potion X\0", b"PC1\0", b"Heals USA\0"],
            ),
            product(
                head(3, 1, 5, 75, 700, 3),
                [b"Bomb\0", b"PC3\0", b"Explodes\0"],
            ),
            product(head(4, 1, 6, 80, 800, 4), [b"Rune\0", b"PC4\0", b"Moves\0"]),
        ],
    };
    let source = named("Cash.SData", file.write().unwrap());
    let base = sell_base();
    let made = change(Kind::Cash, &source, "ep8-db", None, &base).unwrap();
    assert_eq!(made.outputs.len(), 7);
    assert_eq!(
        lines(&made),
        [
            "ProductName (not kept: Episode 8's row of the same unknown08 keeps its own in each language it has one, even \
             where the product's numbers differ): 1 product (1)",
            "products of Episode 8's files the table does not have (removed from them): 1 product (2)",
        ]
    );
    // The dialog says it before the list does (Important 2): a product of an id the files have keeps their texts.
    let note = targets(Kind::Cash)[4].note.unwrap();
    assert!(note.contains("keeps Episode 8's name and texts"), "{note}");
    let filled = made.filled.join("\n");
    for words in [
        "Multi_BuyCost2 of 1 product (1): Episode 8's row of the same id keeps its own",
        "texts of 2 products with no text row yet in some or all six languages (3, 4)",
    ] {
        assert!(filled.contains(words), "{words}: {filled}");
    }
    // New products take nothing from a removed one (2), and their second price is their first.
    assert!(
        !filled.contains("took the columns") && !filled.contains("are 0"),
        "{filled}"
    );
    // Episode 8's files read back as the legacy file, in French: product 1 keeps its French texts, product 3 has its own.
    let frc = [made.outputs[0].clone(), made.outputs[2].clone()];
    let frc: Vec<(String, Vec<u8>)> = frc.into_iter().map(|o| (o.name, o.bytes)).collect();
    assert!(frc[1].0.contains("FRC"));
    let back = change(Kind::Cash, &frc, "ep4", None, &[]).unwrap();
    let back = CashFile::parse(&back.outputs[0].bytes).unwrap();
    assert_eq!(back.products[0].texts[0], b"Potion FRC\0");
    assert_eq!(
        back.products[1].texts,
        [
            b"Bomb\0".to_vec(),
            b"PC3\0".to_vec(),
            b"Explodes\0".to_vec()
        ]
    );
    assert_eq!(back.products[1].head, head(3, 1, 5, 75, 700, 3));
}

#[test]
fn db_to_legacy_and_back_gives_episode_8s_files_byte_for_byte() {
    let cases: [(Kind, Files, &str); 3] = [
        (Kind::Cash, sell_base(), "ep8"),
        (Kind::SetItem, set_base(10), "ep6"),
        (Kind::DualLayerClothes, clothes_base(10), "ep8"),
    ];
    for (kind, base, target) in cases {
        let source = if base.len() == 7 {
            usa(&base)
        } else {
            base.clone()
        };
        let legacy = change(kind, &source, target, None, &[]).unwrap();
        let lost = lines(&legacy);
        let price = "1 column Cash.SData has no place for (Multi_BuyCost2): 2 products (1, 2)";
        assert!(
            lost.iter()
                .all(|l| l.starts_with("texts in ") || l == price),
            "{kind:?}: {lost:?}"
        );
        let again = named(kind.file_name(), legacy.outputs[0].bytes.clone());
        let made = change(kind, &again, "ep8-db", None, &base).unwrap();
        assert!(made.lost.is_empty(), "{kind:?}: {:?}", lines(&made));
        let made: Vec<(String, Vec<u8>)> = made
            .outputs
            .into_iter()
            .map(|o| (o.name, o.bytes))
            .collect();
        assert_eq!(made, base, "{kind:?}");
    }
}

#[test]
fn a_set_value_over_65535_is_listed_and_a_set_into_the_db_keeps_its_texts() {
    let made = change(Kind::SetItem, &usa(&set_base(70_000)), "ep8", None, &[]).unwrap();
    let lost = lines(&made);
    assert_eq!(
        lost[0],
        "number1 (too large for its 2 bytes in SetItem.SData): 1 set (1)"
    );
    assert!(
        lost[1].starts_with("texts in DBSetItemText_BRZ.SData, "),
        "{lost:?}"
    );

    let file = SetItemFile {
        sets: vec![set(1, b"Set 1 USA\0", [1, 10]), set(3, b"Guard\0", [3, 30])],
    };
    let source = named("SetItem.SData", file.write().unwrap());
    let made = change(Kind::SetItem, &source, "ep8-db", None, &set_base(10)).unwrap();
    assert_eq!(
        lines(&made),
        [
            KEPT_BONUS,
            "sets of Episode 8's files the table does not have (removed from them): 1 set (2)",
        ]
    );
    let ger: Vec<(String, Vec<u8>)> = [&made.outputs[0], &made.outputs[3]]
        .iter()
        .map(|o| (o.name.clone(), o.bytes.clone()))
        .collect();
    let back = change(Kind::SetItem, &ger, "ep6", None, &[]).unwrap();
    let back = SetItemFile::parse(&plain(Kind::SetItem, &back.outputs[0].bytes).unwrap()).unwrap();
    assert_eq!(back.sets[0].name, b"Set 1 GER\0");
    assert_eq!(back.sets[1].name, b"Guard\0");
    assert_eq!(back.sets[1].bonuses[1], b"+5 STR\0");
    assert_eq!(back.sets[1].members[0], [3, 30]);
}

#[test]
fn clothes_into_the_db_list_the_removed_rows_and_a_db_target_needs_its_base() {
    let source = named(
        "DualLayerClothes.SData",
        clothes_file(&[[5, 10, 11, 12, 13, 0, 14], [7, 1, 2, 3, 4, 0, 5]]),
    );
    let made = change(
        Kind::DualLayerClothes,
        &source,
        "ep8-db",
        None,
        &clothes_base(10),
    )
    .unwrap();
    assert_eq!(
        lines(&made),
        ["records of Episode 8's files the table does not have (removed from them): 1 record (6)"]
    );
    assert_eq!(made.outputs.len(), 1);
    let mut high = clothes_file(&[[5, 10, 11, 12, 13, 0, 14], [6, 20, 21, 22, 23, 0, 24]]);
    high[2] = 1;
    let high = named("DualLayerClothes.SData", high);
    let made = change(
        Kind::DualLayerClothes,
        &high,
        "ep8-db",
        None,
        &clothes_base(10),
    )
    .unwrap();
    assert_eq!(
        lines(&made),
        [
            "the record count's high word (1), which the game does not read (Episode 8's files have no place for it)"
        ]
    );
    let error = change(Kind::DualLayerClothes, &source, "ep8-db", None, &[]).unwrap_err();
    assert!(error.to_string().contains("choose the folder"), "{error}");
    let cash = named("Cash.SData", legacy(Kind::Cash));
    let error = change(Kind::Cash, &cash, "ep8-db", None, &sell_base()[..6]).unwrap_err();
    assert!(
        error.to_string().contains("DBItemSellText_USA.SData"),
        "{error}"
    );
}

/// A bonus stored with no bytes is no bonus: into Episode 8's files it is "0", as
/// `ep8_tables.rs` `set_record` writes it, never "" (read back as a bonus); one taken off a set
/// of the files is listed, as every other text that row keeps (Important 1).
#[test]
fn a_bonus_of_no_bytes_goes_into_the_db_as_0_and_one_taken_off_a_set_of_the_files_is_listed() {
    let (mut kept, mut new) = (set(1, b"Set 1 USA\0", [1, 10]), set(3, b"Guard\0", [3, 30]));
    kept.bonuses[1] = Vec::new();
    new.bonuses[1] = Vec::new();
    let file = SetItemFile {
        sets: vec![kept, new],
    };
    let source = named("SetItem.SData", file.write().unwrap());
    let made = change(Kind::SetItem, &source, "ep8-db", None, &set_base(10)).unwrap();
    assert_eq!(
        lines(&made),
        [
            KEPT_BONUS,
            "sets of Episode 8's files the table does not have (removed from them): 1 set (2)",
        ]
    );
    let outputs: Files = made
        .outputs
        .into_iter()
        .map(|o| (o.name, o.bytes))
        .collect();
    let back = change(Kind::SetItem, &usa(&outputs), "ep6", None, &[]).unwrap();
    let back = SetItemFile::parse(&plain(Kind::SetItem, &back.outputs[0].bytes).unwrap()).unwrap();
    assert_eq!(
        back.sets[0].bonuses[1], b"+1 STR USA\0",
        "the row keeps its own"
    );
    assert_eq!(back.sets[1].bonuses[1], b"0\0");
    assert_eq!(bonus_text(&back.sets[1].bonuses[1]), None, "still no bonus");
}

/// Products of different texts sharing an id are refused naming each id and how many products hold it; an id of the
/// files' text rows is not one, as its row keeps its own texts (concern 1).
#[test]
fn cash_products_sharing_an_id_with_different_texts_are_refused_naming_each_id() {
    let p = |goods: u32, name: &[u8]| product(head(goods, 1, 1, 10, 1, 1), [name, b"PC\0", b"T\0"]);
    let products = vec![
        p(9, b"A\0"),
        p(9, b"B\0"),
        p(7, b"C\0"),
        p(7, b"D\0"),
        p(7, b"E\0"),
        p(1, b"F\0"),
        p(1, b"G\0"),
        p(5, b"H\0"),
        p(5, b"H\0"),
    ];
    let source = named("Cash.SData", CashFile { products }.write().unwrap());
    let error = change(Kind::Cash, &source, "ep8-db", None, &sell_base()).unwrap_err();
    assert!(
        error.to_string().contains(
            "2 unknown08 values are held by products with different texts, and Episode 8 keeps one text for each: \
             give each of those products its own unknown08 (7: 3 products, 9: 2 products)"
        ),
        "{error}"
    );
}
