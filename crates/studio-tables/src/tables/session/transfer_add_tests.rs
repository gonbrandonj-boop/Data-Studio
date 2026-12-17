//! An import that adds the rows the table does not have (transfer_add.rs).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::create_tests::{item_file, monster_file, open, skill_file};
use super::{ImportPlan, Session, TableFormat};
use crate::fb::{Scalar, Table, Value, Vector};
use crate::sdata::cash::{CashFile, CashRecord, HEAD};
use crate::sdata::envelope;
use crate::tables::Step;

fn items() -> Vec<Step> {
    vec![Step::Field("items".to_owned())]
}

fn plan(s: &mut Session, text: &str) -> ImportPlan {
    s.import_plan_adding(&items(), text, TableFormat::Csv, None, None)
        .unwrap()
}

fn import(s: &mut Session, text: &str) -> super::Result<usize> {
    let token = plan(s, text).token;
    s.import_previewed_adding(&items(), text, TableFormat::Csv, None, None, &token)
}

fn said(plan: &ImportPlan) -> Vec<&str> {
    plan.problems.iter().map(|p| p.message.as_str()).collect()
}

/// `key name_text required_level` of every item.
fn table(s: &Session) -> Vec<String> {
    let view = s.view(&items(), 0, 100, "", None, None).unwrap();
    let at = |key: &str| view.columns.iter().position(|c| c.key == key).unwrap();
    let columns = [at("key"), at("name_text"), at("required_level")];
    let row = |r: &super::RowView| columns.map(|c| r.cells[c].text.clone()).join(" ");
    view.rows.iter().map(row).collect()
}

const FILE: &str =
    "key,name_text,required_level\n257,Renamed,5\n258,New Sword,7\n513,New Spear,9\n";

#[test]
fn rows_the_table_lacks_are_added_in_one_step_and_the_plan_changes_nothing() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let (before, revision) = (table(&s), s.revision());
    let planned = plan(&mut s, FILE);
    assert!(planned.problems.is_empty(), "{:?}", planned.problems);
    assert_eq!((planned.rows, planned.changes, planned.added), (3, 1, 2));
    assert_eq!(planned.skipped[0].items, ["258", "513"]);
    assert_eq!((table(&s), s.revision()), (before.clone(), revision));
    assert!(!s.can_undo());

    assert_eq!(import(&mut s, FILE).unwrap(), 1);
    let now = [
        "257 Renamed 5",
        "258 New Sword 7",
        "259 Axe 40",
        "513 New Spear 9",
        "769 Bow 12",
    ];
    assert_eq!(table(&s), now);
    // The key is in the item's record too, where the client reads it.
    let view = s.view(&items(), 1, 1, "", None, None).unwrap();
    let cell = |key: &str| {
        let at = view.columns.iter().position(|c| c.key == key).unwrap();
        view.rows[0].cells[at].text.clone()
    };
    assert_eq!([cell("record08"), cell("record09")], ["1", "2"]);
    assert!(s.undo().unwrap());
    assert_eq!(table(&s), before);
    assert!(!s.can_undo());
}

#[test]
fn without_the_choice_an_unknown_key_stays_an_error() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let list = items();
    let csv = TableFormat::Csv;
    let plain = s.import_plan(&list, FILE, csv, None, None).unwrap();
    let no = ["line 3: no row has key 258", "line 4: no row has key 513"];
    assert_eq!(said(&plain), no);
    assert_eq!(plain.added, 0);
    // The two plans do not stand for each other.
    let other = s.import_previewed_adding(&list, FILE, csv, None, None, &plain.token);
    assert!(other.unwrap_err().to_string().contains("preview again"));
}

#[test]
fn a_key_twice_or_out_of_range_and_a_wrong_value_refuse_the_file() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let before = table(&s);
    for (text, why) in [
        (
            "key,name_text\n258,A\n258,B\n",
            "line 3: 258 is already added by line 2",
        ),
        (
            "key,name_text\n258,A\n0258,B\n",
            "line 3: 258 is already added by line 2",
        ),
        ("key,name_text\n256,A\n", "line 2: 256 is no item key"),
        ("key,name_text\n99999999999,A\n", "line 2: key: "),
        ("key,name_text\n0x101,A\n", "line 2: key: "),
        ("key,name_text\n,A\n", "line 2: key: "),
        ("key,required_level\n258,many\n", "line 2: required_level: "),
        (
            "key,record09\n258,9\n",
            "line 2: the new row would have record09 2, not 9",
        ),
    ] {
        let planned = plan(&mut s, text);
        let first = said(&planned)[0].to_owned();
        assert!(first.starts_with(why), "{text:?}: {first}");
        assert_eq!(import(&mut s, text).unwrap_err().to_string(), first);
        assert_eq!(table(&s), before);
        assert!(!s.can_undo());
    }
}

/// An exported file (`#` and the key) with lines added to it: an empty `#`, or one after the last.
#[test]
fn an_exported_file_takes_new_lines_and_a_moved_row_stays_an_error() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let text = "#,key,name_text\n0,257,Sword\n,258,A\n3,260,B\n";
    let planned = plan(&mut s, text);
    assert!(planned.problems.is_empty(), "{:?}", planned.problems);
    assert_eq!((planned.changes, planned.added), (1, 2));
    let moved = "#,key,name_text\n1,258,A\n9,259,B\n";
    let planned = plan(&mut s, moved);
    let wrong = ["line 2: row 1 has key 259, not 258", "line 3: no row 9"];
    assert_eq!(said(&planned), wrong);
}

/// Where the number is the place, only the next one is new; a skill needs levels, which no line has.
#[test]
fn a_monster_goes_at_the_end_and_a_skill_is_refused() {
    let csv = TableFormat::Csv;
    let (mut s, ..) = open("Monster.SData", &monster_file());
    let list = vec![Step::Field("monsters".to_owned())];
    let count = s.view(&list, 0, 100, "", None, None).unwrap().count;
    let text = format!("#,display_name\n0,First\n{count},Wolf\n,Bear\n");
    let planned = s.import_plan_adding(&list, &text, csv, None, None).unwrap();
    assert!(planned.problems.is_empty(), "{:?}", planned.problems);
    assert_eq!((planned.changes, planned.added), (1, 2));
    let token = &planned.token;
    s.import_previewed_adding(&list, &text, csv, None, None, token)
        .unwrap();
    let total = |s: &Session| s.view(&list, 0, 100, "", None, None).unwrap().count;
    assert_eq!(total(&s), count + 2);
    s.undo().unwrap();
    assert_eq!(total(&s), count);
    let text = format!("#,display_name\n{},Wolf\n", count + 5);
    let planned = s.import_plan_adding(&list, &text, csv, None, None).unwrap();
    let why = format!("line 2: rows here are numbered by their place: the next new one is {count}");
    assert_eq!(said(&planned), [why]);

    let (mut s, ..) = open("Skill.SData", &skill_file());
    let list = vec![Step::Field("skills".to_owned())];
    let planned = s
        .import_plan_adding(&list, "id\n900\n", csv, None, None)
        .unwrap();
    let why = said(&planned)[0];
    assert!(why.starts_with("line 2: no row can be added here"), "{why}");
}

/// The rows of the list `field`, to fill a table without a file.
fn rows_at<'a>(s: &'a mut Session, field: &str) -> &'a mut Vec<Table> {
    let root = s.doc.schema.object(s.doc.root_object).unwrap();
    let at = root.field_index(field).unwrap();
    match s.doc.root.fields[at].as_mut() {
        Some(Value::Vector(Vector::Tables(rows))) => rows,
        _ => panic!("no {field}"),
    }
}

/// An item table with these keys, in this order.
fn items_of(keys: impl IntoIterator<Item = u64>) -> Session {
    let (mut s, ..) = open("Item.SData", &item_file());
    let first = rows_at(&mut s, "items")[0].clone();
    let object = s.doc.schema.object(first.object).unwrap();
    let at = object.field_index("key").unwrap();
    let base = object.fields[at].ty.base;
    *rows_at(&mut s, "items") = (keys.into_iter())
        .map(|key| {
            let mut row = first.clone();
            row.fields[at] = Some(Value::Scalar(Scalar::new(base, key)));
            row
        })
        .collect();
    s
}

#[test]
#[ignore = "a measurement"]
fn five_thousand_lines_into_a_hundred_thousand_rows() {
    let even = (1..=255u64).flat_map(|t| (1..=127).map(move |i| t << 8 | (2 * i)));
    // A key is 16-bit: the rest share the last even one.
    let keys = even.chain(std::iter::repeat(0xFFFE)).take(100_000);
    let mut s = items_of(keys);
    let new = (1..=255u64).flat_map(|t| (0..=127).map(move |i| t << 8 | (2 * i + 1)));
    let lines: String = (new.take(5_000))
        .map(|k| format!("{k},Item {k},7\n"))
        .collect();
    let text = format!("key,name_text,required_level\n{lines}");
    let start = std::time::Instant::now();
    let planned = plan(&mut s, &text);
    assert_eq!((said(&planned).first(), planned.added), (None, 5_000));
    println!("plan: {:?}", start.elapsed());
    let start = std::time::Instant::now();
    import(&mut s, &text).unwrap();
    println!("plan and import: {:?}", start.elapsed());
    let start = std::time::Instant::now();
    s.undo().unwrap();
    println!("undo: {:?}", start.elapsed());
}

/// A code is text: 0100 is not 100, as the client and the matcher compare it.
#[test]
fn a_text_key_stays_as_typed() {
    let product = |code: &[u8]| CashRecord {
        head: [0; HEAD],
        texts: [b"A\0".to_vec(), code.to_vec(), Vec::new()],
    };
    let products = vec![product(b"7\0")];
    let body = CashFile { products }.write().unwrap();
    let (mut s, ..) = open("Cash.SData", &envelope::seal(&body).unwrap());
    let (list, csv) = ([Step::Field("products".to_owned())], TableFormat::Csv);
    let text = "code,name\n0100,B\n100,C\n07,D\n7,E\n";
    let planned = s.import_plan_adding(&list, text, csv, None, None).unwrap();
    assert!(planned.problems.is_empty(), "{:?}", planned.problems);
    assert_eq!(planned.added_keys, ["0100", "100", "07"]);
    s.import_previewed_adding(&list, text, csv, None, None, &planned.token)
        .unwrap();
    let rows: Vec<usize> = (0..4).collect();
    let codes = s.column_texts(&list, &rows, "code").unwrap();
    assert_eq!(codes, ["7", "0100", "100", "07"]);
    assert_eq!(s.column_texts(&list, &rows, "name").unwrap()[0], "E");
}

/// As "Create new" says it (create.rs), with the line.
#[test]
fn a_full_monster_table_refuses_the_line_that_is_one_too_many() {
    let (mut s, ..) = open("Monster.SData", &monster_file());
    let list = vec![Step::Field("monsters".to_owned())];
    let rows = rows_at(&mut s, "monsters");
    let first = rows[0].clone();
    rows.resize(65_535, first);
    let text = "#,display_name\n,Last\n,One too many\n";
    let csv = TableFormat::Csv;
    let planned = s.import_plan_adding(&list, text, csv, None, None).unwrap();
    let said = said(&planned);
    assert_eq!(said, ["line 3: Monster.SData holds at most 65536 monsters"]);
}

/// Each line goes where a single new item with its key would, whatever the order of the rows and of the lines.
#[test]
fn many_new_keys_go_where_one_would() {
    let there = [0x0103, 0x0201, 0x0105, 0x0301, 0x0302];
    let mut s = items_of(there);
    let new = [0x0304, 0x0104, 0x0401, 0x0101, 0x0202, 0x0303, 0x0106];
    let mut keys = there.to_vec();
    for key in new {
        keys.insert(super::create::item_place(&keys, key), key);
    }
    let lines: String = new.iter().map(|k| format!("{k},N\n")).collect();
    import(&mut s, &format!("key,name_text\n{lines}")).unwrap();
    assert_eq!(s.scalars_of(&items(), "key").unwrap(), keys);
}
