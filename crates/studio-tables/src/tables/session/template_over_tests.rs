#![allow(clippy::unwrap_used)]

use super::create_tests::{item_file, monster_file, open};
use super::template::Template;
use super::*;

fn at(list: &str) -> Vec<Step> {
    vec![Step::Field(list.to_owned())]
}

/// Every cell of every row by its column's key.
fn rows(s: &Session, list: &str) -> Vec<Vec<(String, String)>> {
    let v = s.view(&at(list), 0, 100, "", None, None).unwrap();
    let row = |r: &RowView| {
        let cells = r.cells.iter().map(|c| c.text.clone());
        v.columns.iter().map(|c| c.key.clone()).zip(cells).collect()
    };
    v.rows.iter().map(row).collect()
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

const AXE: u64 = 1 << 8 | 3;

/// The Short Sword (1:1) as a template, kept from a table of its own.
fn sword() -> Template {
    let (first, ..) = open("Item.SData", &item_file());
    first.template(&at("items"), 0, false).unwrap()
}

/// The items with the Short Sword's level changed after the template was kept: what is written is the template's.
fn changed() -> Session {
    let (mut s, ..) = open("Item.SData", &item_file());
    let level = [
        at("items"),
        vec![Step::Index(0), Step::Field("required_level".into())],
    ]
    .concat();
    s.set(&level, "77").unwrap();
    s.mark_saved();
    s
}

#[test]
fn a_template_over_a_row_of_its_type_keeps_that_rows_number_and_is_one_undo_step() {
    let (kept, items) = (sword(), at("items"));
    let (source, ..) = open("Item.SData", &item_file());
    let sword = rows(&source, "items")[0].clone();
    let mut s = changed();
    let before = rows(&s, "items");
    s.template_over(&items, (&kept, false), 1, AXE, " Blade ")
        .unwrap();
    let after = rows(&s, "items");
    assert_eq!(after.len(), before.len(), "no row is added or lost");
    for ((key, now), (was, kept)) in after[1].iter().zip(before[1].iter().zip(&sword)) {
        match key.as_str() {
            "name" | "name_text" => assert_eq!(now, "Blade", "{key}"),
            k if OWN.contains(&k) => assert_eq!(now, &was.1, "{key} stays the row's own"),
            _ => assert_eq!(now, &kept.1, "{key} is the template's"),
        }
    }
    let level = |row: &[(String, String)]| {
        let found = row.iter().find(|(k, _)| k == "required_level");
        found.unwrap().1.clone()
    };
    assert_eq!(
        (level(&after[0]), level(&after[1])),
        ("77".into(), "5".into())
    );
    assert_eq!((&after[0], &after[2]), (&before[0], &before[2]));
    assert_eq!(s.unsaved(), 1);
    s.undo().unwrap();
    assert_eq!(rows(&s, "items"), before);
    assert!(!s.dirty());
}

/// The bytes of the record of the item at `row`, as the table shows them.
fn record(s: &Session, row: usize) -> Vec<String> {
    let path = [at("items"), raw(row)[1..3].to_vec()].concat();
    let v = s.view(&path, 0, 200, "", None, None).unwrap();
    v.rows.iter().map(|r| r.cells[0].text.clone()).collect()
}

/// Byte 126 of the record of the item at `row` (a mount's riding): no column holds it.
fn raw(row: usize) -> Vec<Step> {
    vec![
        Step::Field("items".into()),
        Step::Index(row),
        Step::Field("fixed_record".into()),
        Step::Index(126),
    ]
}

#[test]
fn a_template_over_a_row_carries_the_record_bytes_no_column_holds() {
    let items = at("items");
    let (mut first, ..) = open("Item.SData", &item_file());
    first.set(&raw(0), "9").unwrap();
    let kept = first.template(&items, 0, false).unwrap();
    let wanted = record(&first, 0);

    let (mut s, ..) = open("Item.SData", &item_file());
    let before = record(&s, 1);
    assert_ne!(before[126], "9");
    // Shown first: the byte is one of the values that change, before and after.
    let told = s
        .template_over_preview(&items, (&kept, false), (1, AXE), "Blade")
        .unwrap();
    let byte = (told.changes.iter()).find(|c| c.inside.as_deref() == Some("byte 126"));
    let byte = byte.unwrap();
    assert_eq!(
        (&*byte.column, &*byte.before, &*byte.after),
        ("fixed_record", &*before[126], "9")
    );
    assert_eq!(record(&s, 1), before, "a preview changes nothing");

    s.template_over(&items, (&kept, false), 1, AXE, "Blade")
        .unwrap();
    let after = record(&s, 1);
    for (at, now) in after.iter().enumerate() {
        match at {
            // The row's own type and id (`item_record::ids`).
            0 | 1 | 14 | 15 => assert_eq!(now, &before[at], "byte {at} stays the row's own"),
            _ => assert_eq!(now, &wanted[at], "byte {at} is the template's"),
        }
    }
    assert_eq!(s.unsaved(), 1, "one step");
    s.undo().unwrap();
    assert_eq!(record(&s, 1), before);
    assert!(!s.dirty());
}

#[test]
fn a_preview_on_a_full_undo_list_costs_no_step_and_leaves_a_saved_table_saved() {
    let items = at("items");
    let (mut first, ..) = open("Item.SData", &item_file());
    first.set(&raw(0), "9").unwrap();
    let kept = first.template(&items, 0, false).unwrap();

    let (mut s, ..) = open("Item.SData", &item_file());
    let level = [
        items.clone(),
        vec![Step::Index(0), Step::Field("required_level".into())],
    ]
    .concat();
    // One step short of a full list: the preview's second step is the one that would push the oldest off.
    for n in 0..super::MAX_UNDO - 1 {
        s.set(&level, &(n % 200 + 1).to_string()).unwrap();
    }
    s.mark_saved();
    let (before, revision) = (rows(&s, "items"), s.revision());
    let told = s
        .template_over_preview(&items, (&kept, false), (1, AXE), "Blade")
        .unwrap();
    assert!(
        told.changes
            .iter()
            .any(|c| c.inside.as_deref() == Some("byte 126"))
    );
    assert_eq!(rows(&s, "items"), before);
    assert_eq!(s.revision(), revision);
    assert!(!s.dirty() && s.unsaved() == 0, "a look is no change");
    let mut steps = 0;
    while s.undo().unwrap() {
        steps += 1;
    }
    assert_eq!(
        steps,
        super::MAX_UNDO - 1,
        "every step is still there to take back"
    );
}

#[test]
fn a_template_is_refused_over_another_type_another_item_than_shown_or_without_a_name() {
    let (kept, items) = (sword(), at("items"));
    let mut s = changed();
    let (before, revision) = (rows(&s, "items"), s.revision());
    let refused = |s: &mut Session, t: &Template, to, key, name: &str| {
        s.template_over(&items, (t, false), to, key, name)
            .unwrap_err()
            .to_string()
    };
    let said = refused(&mut s, &kept, 2, 3 << 8 | 1, "Blade");
    assert!(said.contains("an item of type 1, not 3"), "{said}");
    assert!(refused(&mut s, &kept, 1, 1 << 8 | 4, "Blade").contains("the list changed"));
    assert!(refused(&mut s, &kept, 9, AXE, "Blade").contains("not in the list"));
    assert!(refused(&mut s, &kept, 1, AXE, "  ").contains("name"));
    let elsewhere = Template {
        of: "MONS:monsters:Monster:00000000:windows-1252".into(),
        ..kept.clone()
    };
    assert!(refused(&mut s, &elsewhere, 1, AXE, "Blade").contains("another table"));
    let broken = Template {
        bytes: "AA==".into(),
        ..kept.clone()
    };
    assert!(refused(&mut s, &broken, 1, AXE, "Blade").contains("cannot be read"));
    // A refusal leaves the table as it was, counted as it was: no row stays behind from the read of the template.
    assert_eq!(rows(&s, "items"), before);
    assert_eq!(s.revision(), revision);
    assert!(!s.dirty() && s.unsaved() == 0);

    let (mut monsters, ..) = open("Monster.SData", &monster_file());
    let wolf = monsters.template(&at("monsters"), 0, false).unwrap();
    let e = monsters
        .template_over(&at("monsters"), (&wolf, false), 1, 1, "Wolf")
        .unwrap_err();
    assert!(e.to_string().contains("only an item"), "{e}");
}

#[test]
fn the_preview_tells_every_value_that_would_change_and_changes_nothing() {
    let (kept, items) = (sword(), at("items"));
    let mut s = changed();
    let (before, revision) = (rows(&s, "items"), s.revision());
    let told = s
        .template_over_preview(&items, (&kept, false), (1, AXE), "Blade")
        .unwrap();
    assert_eq!(rows(&s, "items"), before);
    assert_eq!(s.revision(), revision, "what the page read is still good");
    assert!(!s.dirty() && s.unsaved() == 0);
    assert_eq!((told.id, told.at), (AXE, 1));

    s.template_over(&items, (&kept, false), 1, AXE, "Blade")
        .unwrap();
    let after = rows(&s, "items");
    let differs = (before[1].iter().zip(&after[1])).filter(|(was, now)| was.1 != now.1);
    let written: Vec<_> = differs
        .map(|(was, now)| (now.0.clone(), was.1.clone(), now.1.clone()))
        .collect();
    let shown: Vec<_> = (told.changes.iter())
        .map(|c| (c.column.clone(), c.before.clone(), c.after.clone()))
        .collect();
    assert!(!written.is_empty());
    assert_eq!(shown, written, "what was shown is what was written");
    assert_eq!(told.replaced, Some(written.len()));
    // The record is told by its bytes that no column holds, in place of its one cell.
    let raw = item_record::unnamed(record(&s, 1).len()).len();
    assert_eq!(told.copied, before[1].len() - 1 + raw - written.len());
    // A refusal is told by the preview with the same words, and changes nothing either.
    let e = s
        .template_over_preview(&items, (&kept, false), (2, 3 << 8 | 1), "Blade")
        .unwrap_err();
    assert!(e.to_string().contains("an item of type 1, not 3"), "{e}");
    assert_eq!(rows(&s, "items"), after);
}
