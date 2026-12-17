use super::*;
use crate::sdata::monster_ex::script;

/// A data file: its columns and rows.
pub(in crate::sdata) fn table(columns: &[&str], rows: &[Vec<i64>]) -> Vec<u8> {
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

/// A text file: each id's name.
pub(in crate::sdata) fn texts(rows: &[(i64, &[u8])]) -> Vec<u8> {
    let mut out = table(&["id", "name"], &[]);
    out.truncate(out.len() - 4);
    out.extend_from_slice(&(rows.len() as u32).to_le_bytes());
    for (id, name) in rows {
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name);
    }
    out
}

/// What the file of `columns` has of monster 2.
fn of_2(columns: &[&str], rows: &[Vec<i64>]) -> Vec<(String, i64)> {
    let file = Ep8Monsters::read(&table(columns, rows), None).unwrap();
    let values = file.values(2).unwrap();
    values.map(|(c, v)| (c.to_owned(), v)).collect()
}

#[test]
fn columns_go_by_the_servers_names_and_an_unknown_one_by_its_own() {
    let columns = [
        "Id",
        "exp",
        "item1",
        "itemdroprate24",
        "state15",
        "skill6",
        "questitem",
        "item01",
        "armor",
    ];
    let had = of_2(&columns, &[vec![2, 750_000, 5, 1_000_000, 1, 641, 9, 7, 8]]);
    let want = [
        ("id", 2),
        ("exp", 750_000),
        ("grade1", 5),
        ("rate24", 1_000_000),
        ("resiststate15", 1),
        ("resistskill6", 641),
        ("questitemid", 9),
        ("item01", 7),
        ("armor", 8),
    ];
    assert_eq!(had, want.map(|(c, v)| (c.to_owned(), v)));
}

#[test]
fn the_chinese_files_first_quest_item_is_the_servers() {
    let columns = [
        "id",
        "questitem1",
        "questitem2",
        "item10",
        "colorhue",
        "level",
        "image",
    ];
    let data = table(&columns, &[vec![2, 11, 12, 0, 0, 0, 0]]);
    let file = Ep8Monsters::read(&data, None).unwrap();
    let row = file.row(2).unwrap();
    assert_eq!(row[file.at("questitemid").unwrap()], 11);
    assert_eq!(file.others().collect::<Vec<_>>(), ["questitem2"]);
    assert_eq!(file.places(), 10);
}

/// The script takes a column by its name, and so does the window: no two columns have one.
#[test]
fn every_column_has_a_name_of_its_own() {
    for (columns, want) in [
        (["id", "item1", "grade1"], ["id", "item1", "grade1"]),
        (["id", "Item1", "item1"], ["id", "grade1", "item1"]),
        (["id", "ID", "exp"], ["id", "id (column 2)", "exp"]),
        (
            ["id", "questitem1", "questitem"],
            ["id", "questitem1", "questitemid"],
        ),
        (
            ["id", "questitemid", "questitem"],
            ["id", "questitemid", "questitem"],
        ),
        (
            ["id (column 3)", "id", "id"],
            ["id (column 3)", "id", "id (column 3) (column 3)"],
        ),
    ] {
        let rows = [vec![2, 2, 2]];
        assert_eq!(of_2(&columns, &rows).len(), 3);
        let names: Vec<String> = of_2(&columns, &rows).into_iter().map(|c| c.0).collect();
        assert_eq!(names, want);
    }
    // What the window shows in a place is what the script writes there.
    let columns = ["id", "grade1", "item1", "rate1"];
    let (sql, _) = script_of(&columns, &[vec![2, 5, 6, 7]], &[]);
    assert!(sql.contains("VALUES (2, 1, 5, 7)"), "{sql}");
    assert_eq!(of_2(&columns, &[vec![2, 5, 6, 7]])[1], ("grade1".into(), 5));
}

#[test]
fn the_last_row_of_an_id_counts() {
    let rows = [vec![2, 1], vec![3, 5], vec![2, 4]];
    assert_eq!(of_2(&["id", "exp"], &rows)[1].1, 4);
    let file = Ep8Monsters::read(&table(&["id", "exp"], &rows), None).unwrap();
    assert_eq!(file.ids().collect::<Vec<_>>(), [3, 2]);
    assert_eq!(file.earlier(), 1);
}

#[test]
fn another_or_a_cut_file_is_refused() {
    let whole = table(&["id", "exp"], &[vec![2, 1]]);
    for cut in [0, 10, 0x80, 0x84, whole.len() - 1] {
        assert!(Ep8Monsters::read(&whole[..cut], None).is_err(), "{cut}");
    }
    assert!(Ep8Monsters::read(&table(&["exp"], &[vec![1]]), None).is_err());
    let mut many = table(&["id"], &[]);
    let at = many.len() - 4;
    many[at..].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(Ep8Monsters::read(&many, None).is_err());
}

#[test]
fn only_the_data_file_goes_by_the_name() {
    for name in ["DBMonsterData.SData", "dbmonsterdata (2).sdata"] {
        assert!(Ep8Monsters::is_named(name), "{name}");
    }
    for name in [
        "DBMonsterDataEx.sdata",
        "DBMonsterText_USA.SData",
        "Monster.SData",
    ] {
        assert!(!Ep8Monsters::is_named(name), "{name}");
    }
}

/// The script of `rows` as text, and what is said of it.
fn script_of(columns: &[&str], rows: &[Vec<i64>], names: &[(i64, &[u8])]) -> (String, String) {
    let file = Ep8Monsters::read(&table(columns, rows), Some(&texts(names))).unwrap();
    let page = CodePage::from_label("gbk").unwrap();
    let (bytes, _, notes) = script::write_ep8(&file, page, "Test").unwrap();
    assert_eq!(bytes[..2], [0xFF, 0xFE]);
    let units = bytes[2..]
        .chunks(2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]));
    let text = char::decode_utf16(units).collect::<std::result::Result<_, _>>();
    (text.unwrap(), notes.join("\n"))
}

#[test]
fn the_script_names_its_columns_and_every_filled_place() {
    let columns = [
        "id",
        "exp",
        "item1",
        "itemdroprate1",
        "item10",
        "itemdroprate10",
        "item11",
        "kill",
    ];
    let rows = [vec![2, 750_000, 5, 6, 7, 8, 0, 3]];
    let (sql, notes) = script_of(&columns, &rows, &[(2, b"O'Neil \xb8\xaf")]);
    assert!(
        sql.contains("INSERT INTO [Mobs] ([MobID], [MobName], [level], [exp], "),
        "{sql}"
    );
    assert!(
        sql.contains("VALUES (2, N'O''Neil 腐', 0, 750000, "),
        "{sql}"
    );
    let place = "INSERT INTO [MobItems] ([MobID], [ItemOrder], [Grade], [DropRate]) VALUES ";
    for values in ["(2, 1, 5, 6)", "(2, 9, 0, 0)", "(2, 10, 7, 8)"] {
        assert!(sql.contains(&format!("{place}{values}")), "{values}: {sql}");
    }
    assert!(!sql.contains("(2, 11,"));
    let order = [
        "SET ANSI_WARNINGS ON",
        "SET XACT_ABORT ON",
        "BEGIN TRANSACTION",
        "TRUNCATE",
        "INSERT",
        "COMMIT",
    ];
    let at = order.map(|w| sql.find(w).unwrap());
    assert!(at.is_sorted(), "{at:?}");
    for said in [
        "2 O'Neil 腐, exp: 750000 (usually up to 32767)",
        "the largest is 6 in places 1 to 6 and 0 in places 7 to 9",
        "1 drop is in places 10 to 11",
        "not in the script: kill",
        "no column for level,",
        "1 name has letters outside English",
    ] {
        assert!(notes.contains(said), "{said}: {notes}");
    }
}

#[test]
fn a_name_the_code_page_cannot_read_or_too_long_for_its_column_is_told() {
    // 21 letters of two UTF-16 units each.
    let sword = b"\x94\x39\xf9\x35".repeat(21);
    let (_, notes) = script_of(
        &["id"],
        &[vec![2], vec![3]],
        &[(2, b"\xff\xff"), (3, &sword)],
    );
    assert!(
        notes.contains("1 name is longer than 40 letters"),
        "{notes}"
    );
    assert!(
        notes.contains("1 name has letters that cannot be read"),
        "{notes}"
    );
}

#[test]
fn a_name_that_would_break_the_script_is_refused() {
    let data = table(&["id"], &[vec![2]]);
    let file = Ep8Monsters::read(&data, Some(&texts(&[(2, b"a\nGO\n")]))).unwrap();
    assert!(script::write_ep8(&file, CodePage::default(), "Test").is_err());
}
