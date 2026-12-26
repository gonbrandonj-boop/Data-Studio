#![allow(clippy::unwrap_used)]

use super::create_tests::{item_file, monster_file, open};
use super::*;

fn at(list: &str) -> Vec<Step> {
    vec![Step::Field(list.to_owned())]
}

/// Every cell of a row by its column's key.
fn row(s: &Session, list: &str, index: usize) -> Vec<(String, String)> {
    let v = s.view(&at(list), 0, 100, "", None, None).unwrap();
    let cells = v.rows[index].cells.iter().map(|c| c.text.clone());
    v.columns.iter().map(|c| c.key.clone()).zip(cells).collect()
}

/// What says which item a row is (its key, and the type and id its record repeats), and its names.
const OWN: [&str; 8] = [
    "type",
    "type_id",
    "item_id",
    "key",
    "record08",
    "record09",
    "name",
    "name_text",
];

#[test]
fn a_copy_over_a_row_of_the_type_keeps_that_rows_number_and_is_one_undo_step() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let items = at("items");
    // The Axe (1:3) gets another level, so the two differ in more than their names.
    let level = [
        items.clone(),
        vec![Step::Index(0), Step::Field("required_level".into())],
    ]
    .concat();
    s.set(&level, "77").unwrap();
    s.mark_saved();
    let (sword, axe) = (row(&s, "items", 0), row(&s, "items", 1));
    s.copy_over(&items, 0, 1, 1 << 8 | 3, "Blade").unwrap();
    let copy = row(&s, "items", 1);
    for ((key, now), (was, source)) in copy.iter().zip(axe.iter().zip(&sword)) {
        match key.as_str() {
            "name" | "name_text" => assert_eq!(now, "Blade", "{key}"),
            k if OWN.contains(&k) => assert_eq!(now, &was.1, "{key} stays the row's own"),
            _ => assert_eq!(now, &source.1, "{key} is the copied item's"),
        }
    }
    assert_eq!(row(&s, "items", 0), sword, "the copied item is as it was");
    assert_eq!(s.unsaved(), 1);
    s.undo().unwrap();
    assert_eq!(row(&s, "items", 1), axe);
    assert!(!s.dirty());
}

#[test]
fn a_copy_over_a_row_carries_the_record_bytes_no_column_holds() {
    // Byte 130 of an item's record (a mount's speed) is in no column: the copy has the copied item's.
    let raw = |row: usize| {
        let step = [
            Step::Index(row),
            Step::Field("fixed_record".into()),
            Step::Index(130),
        ];
        [at("items"), step.to_vec()].concat()
    };
    let record = |s: &Session, row: usize| -> Vec<String> {
        let v = s.view(&raw(row)[..3], 0, 200, "", None, None).unwrap();
        v.rows.iter().map(|r| r.cells[0].text.clone()).collect()
    };
    let (mut s, ..) = open("Item.SData", &item_file());
    s.set(&raw(0), "7").unwrap();
    s.mark_saved();
    let (sword, before) = (record(&s, 0), record(&s, 1));
    assert_ne!(before[130], "7");
    s.copy_over(&at("items"), 0, 1, 1 << 8 | 3, "Blade")
        .unwrap();
    let after = record(&s, 1);
    for (at, now) in after.iter().enumerate() {
        match at {
            0 | 1 | 14 | 15 => assert_eq!(now, &before[at], "byte {at} stays the row's own"),
            _ => assert_eq!(now, &sword[at], "byte {at} is the copied item's"),
        }
    }
    assert_eq!(record(&s, 0), sword, "the copied item is as it was");
    assert_eq!(s.unsaved(), 1, "one step");
    s.undo().unwrap();
    assert_eq!(record(&s, 1), before);
    assert!(!s.dirty());
}

#[test]
fn a_copy_is_refused_into_another_type_another_item_than_shown_itself_or_without_a_name() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let items = at("items");
    let before: Vec<_> = (0..3).map(|i| row(&s, "items", i)).collect();
    let refused = |s: &mut Session, from, to, key, name: &str| {
        s.copy_over(&items, from, to, key, name)
            .unwrap_err()
            .to_string()
    };
    assert!(refused(&mut s, 0, 2, 3 << 8 | 1, "Blade").contains("own item type"));
    assert!(refused(&mut s, 0, 1, 1 << 8 | 4, "Blade").contains("the list changed"));
    assert!(refused(&mut s, 1, 1, 1 << 8 | 3, "Blade").contains("over itself"));
    assert!(refused(&mut s, 0, 1, 1 << 8 | 3, "  ").contains("name"));
    assert!(refused(&mut s, 0, 9, 1 << 8 | 3, "Blade").contains("not in the list"));
    assert_eq!(
        (0..3).map(|i| row(&s, "items", i)).collect::<Vec<_>>(),
        before
    );
    assert!(!s.dirty() && !s.can_undo());

    let (mut monsters, ..) = open("Monster.SData", &monster_file());
    let e = monsters
        .copy_over(&at("monsters"), 0, 1, 1, "Wolf")
        .unwrap_err();
    assert!(e.to_string().contains("only an item"), "{e}");
}
