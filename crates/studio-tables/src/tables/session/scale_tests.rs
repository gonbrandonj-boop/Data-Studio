#![allow(clippy::unwrap_used)]

use super::create_tests::{item_file, monster_file, open};
use super::*;

fn at(list: &str) -> Vec<Step> {
    vec![Step::Field(list.to_owned())]
}

fn texts(s: &Session, list: &str, key: &str) -> Vec<String> {
    let v = s.view(&at(list), 0, 100, "", None, None).unwrap();
    let column = v.columns.iter().position(|c| c.key == key).unwrap();
    (v.rows.iter().map(|r| r.cells[column].text.clone())).collect()
}

fn scale(columns: &[&str], percent: &str, rounding: Rounding) -> Scale {
    Scale {
        columns: columns.iter().map(|c| (*c).to_owned()).collect(),
        percent: percent.to_owned(),
        rounding,
        within: None,
    }
}

/// Wolf (level 3) with 2765 HP, Bear (level 9) with 100.
fn monsters() -> Session {
    let (mut s, ..) = open("Monster.SData", &monster_file());
    for (row, hp) in [(0, "2765"), (1, "100")] {
        let path = [
            at("monsters"),
            vec![Step::Index(row), Step::Field("hp".into())],
        ]
        .concat();
        s.set(&path, hp).unwrap();
    }
    s.mark_saved();
    s
}

#[test]
fn a_level_range_scales_only_its_rows_and_the_preview_says_the_same_without_changing_anything() {
    let mut s = monsters();
    let list = at("monsters");
    let mut by = scale(&["hp"], "110", Rounding::Nearest);
    by.within = Some(Within {
        column: "level".into(),
        from: 1,
        to: 5,
    });
    let revision = s.revision();
    let said = s.scale_preview(&list, &[0, 1], &by).unwrap();
    assert_eq!((said.rows, said.in_range, said.changes), (2, 1, 1));
    let hp = &said.columns[0];
    assert_eq!((hp.changes, hp.rounded, hp.without), (1, 1, 0));
    let first = &hp.sample[0];
    assert_eq!(
        (first.row, first.old.as_str(), first.new.as_str()),
        (0, "2765", "3042")
    );
    assert_eq!(
        (s.revision(), s.dirty()),
        (revision, false),
        "a preview changes nothing"
    );
    assert_eq!(texts(&s, "monsters", "hp"), ["2765", "100"]);

    assert_eq!(s.scale(&list, &[0, 1], &by).unwrap(), 1);
    assert_eq!(texts(&s, "monsters", "hp"), ["3042", "100"]);
    assert_eq!(
        texts(&s, "monsters", "level"),
        ["3", "9"],
        "the range's column is only read"
    );
    // Both ends count, and an empty range is said.
    by.within = Some(Within {
        column: "level".into(),
        from: 9,
        to: 9,
    });
    assert_eq!(s.scale_preview(&list, &[0, 1], &by).unwrap().in_range, 1);
    by.within = Some(Within {
        column: "level".into(),
        from: 9,
        to: 3,
    });
    assert!(s.scale(&list, &[0, 1], &by).is_err());
    by.within = Some(Within {
        column: "display_name".into(),
        from: 1,
        to: 3,
    });
    let e = s.scale(&list, &[0, 1], &by).unwrap_err().to_string();
    assert!(e.contains("whole number"), "{e}");
}

#[test]
fn several_columns_are_one_undo_step_and_down_and_up_round_as_they_say() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let list = at("items");
    let before = (texts(&s, "items", "attack"), texts(&s, "items", "defense"));
    assert_eq!(
        (before.0[0].as_str(), before.1[0].as_str()),
        ("33407", "36491")
    );
    let n = s.scale(
        &list,
        &[0, 2],
        &scale(&["attack", "defense"], "50", Rounding::Down),
    );
    assert_eq!(n.unwrap(), 4);
    assert_eq!(texts(&s, "items", "attack"), ["16703", "33407", "16703"]);
    assert_eq!(texts(&s, "items", "defense"), ["18245", "36491", "18245"]);
    s.undo().unwrap();
    assert_eq!(
        (texts(&s, "items", "attack"), texts(&s, "items", "defense")),
        before
    );
    assert!(!s.can_undo(), "one step");
    s.scale(&list, &[0], &scale(&["attack"], "50", Rounding::Up))
        .unwrap();
    assert_eq!(texts(&s, "items", "attack")[0], "16704");
}

#[test]
fn one_value_out_of_its_range_changes_nothing() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let list = at("items");
    // str is 44201 in two bytes: twice that does not fit, though twice the level does.
    let by = scale(&["required_level", "str"], "200", Rounding::Nearest);
    let e = s.scale(&list, &[0, 1], &by).unwrap_err().to_string();
    assert!(e.contains("str of row 0"), "{e}");
    assert!(s.scale_preview(&list, &[0, 1], &by).is_err());
    assert_eq!(texts(&s, "items", "required_level"), ["5", "40", "12"]);
    assert!(!s.dirty() && !s.can_undo());
}

#[test]
fn what_is_no_number_to_scale_is_refused_in_words() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let list = at("items");
    let refused = |s: &mut Session, columns: &[&str], percent: &str| {
        let by = scale(columns, percent, Rounding::Nearest);
        s.scale(&list, &[0, 1, 2], &by).unwrap_err().to_string()
    };
    assert!(refused(&mut s, &["name"], "110").contains("not a number"));
    assert!(refused(&mut s, &["nope"], "110").contains("no column nope"));
    assert!(refused(&mut s, &["attack", "attack"], "110").contains("twice"));
    assert!(refused(&mut s, &[], "110").contains("1 to 64 columns"));
    assert!(refused(&mut s, &["attack"], "0").contains("0 %"));
    assert!(refused(&mut s, &["attack"], "1.5x").contains("not a percent"));
    // The fields that say which item a row is are never scaled.
    for id in ["key", "type", "type_id"] {
        let by = scale(&[id], "110", Rounding::Nearest);
        assert!(s.scale(&list, &[0], &by).is_err(), "{id}");
    }
    assert!(!s.dirty());
}

#[test]
fn a_row_the_list_does_not_have_is_refused_not_counted_as_missing() {
    let mut s = monsters();
    let before = s.revision();
    let e = s
        .scale(
            &at("monsters"),
            &[0, 999],
            &scale(&["hp"], "200", Rounding::Nearest),
        )
        .unwrap_err()
        .to_string();
    assert!(e.contains("row 999 is not in the list"), "{e}");
    assert_eq!(s.revision(), before);
    let e = s.scale_rows(&at("monsters"), &[999], None).unwrap_err();
    assert!(e.to_string().contains("row 999 is not in the list"), "{e}");
}

#[test]
fn the_rows_of_a_range_are_named_without_a_column_to_scale() {
    let s = monsters();
    let list = at("monsters");
    let levels = texts(&s, "monsters", "level");
    let all: Vec<usize> = (0..levels.len()).collect();
    assert_eq!(s.scale_rows(&list, &all, None).unwrap(), all);
    let level: i64 = levels[1].parse().unwrap();
    let within = Within {
        column: "level".to_owned(),
        from: level,
        to: level,
    };
    let kept = s.scale_rows(&list, &all, Some(&within)).unwrap();
    let same: Vec<usize> = (all.iter().copied())
        .filter(|&r| levels[r] == levels[1])
        .collect();
    assert_eq!(kept, same);
    assert!(kept.contains(&1));
}

#[test]
fn a_hundred_percent_changes_nothing_and_makes_no_undo_step() {
    let mut s = monsters();
    let list = at("monsters");
    let by = scale(&["hp", "level"], "100", Rounding::Nearest);
    let revision = s.revision();
    let said = s.scale_preview(&list, &[0, 1], &by).unwrap();
    assert_eq!((said.changes, said.columns.len()), (0, 2));
    assert_eq!(s.scale(&list, &[0, 1], &by).unwrap(), 0);
    assert_eq!((s.revision(), s.dirty()), (revision, false));
}
