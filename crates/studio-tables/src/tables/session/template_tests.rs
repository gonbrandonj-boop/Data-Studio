#![allow(clippy::unwrap_used)]

use super::create_tests::{item_file, monster_file, open, skill_file};
use super::*;
use crate::fb::{Value, Vector};

fn at(list: &str) -> Vec<Step> {
    vec![Step::Field(list.to_owned())]
}

fn cell(s: &Session, list: &[Step], row: usize, key: &str) -> String {
    let v = s.view(list, 0, 1000, "", None, None).unwrap();
    let column = v.columns.iter().position(|c| c.key == key).unwrap();
    v.rows[row].cells[column].text.clone()
}

#[test]
fn a_kept_item_makes_a_new_one_after_the_first_is_gone_without_its_old_id() {
    let items = at("items");
    let (mut first, ..) = open("Item.SData", &item_file());
    let kept = first.template(&items, 1, false).unwrap(); // 1:3 Axe
    let row = first.kept_row(&items, 1, &kept, false).unwrap();
    let field = |name| {
        let object = first.schema().object(row.object).unwrap();
        row.fields[object.field_index(name).unwrap()].clone()
    };
    for id in ["key", "record08", "record09"] {
        assert!(field(id).is_none(), "{id}");
    }
    let Some(Value::Vector(Vector::Scalars { bytes, .. })) =
        field(crate::tables::item_record::RECORD)
    else {
        panic!("no record");
    };
    for (at, byte) in crate::tables::item_record::ids(0, 0) {
        assert_eq!(bytes[at], byte, "record byte {at}");
    }
    // What a copy of the item itself would be.
    let key = 1 << 8 | 9;
    let copied = first
        .create_row(&items, Some(1 << 8), Some(key), Some(1), "Big Axe")
        .unwrap();
    let copy = first.rows_of(&items).unwrap()[copied].fields.clone();

    let (mut s, ..) = open("Item.SData", &item_file());
    s.remove_rows(&items, &[1]).unwrap();
    let count = s.view(&items, 0, 1, "", None, None).unwrap().count;
    let new = s
        .create_kept(
            &items,
            Some(1 << 8),
            Some(1 << 8 | 9),
            &kept,
            false,
            "Big Axe",
        )
        .unwrap();
    assert_eq!(cell(&s, &items, new, "key"), (1 << 8 | 9).to_string());
    assert_eq!(cell(&s, &items, new, "record08"), "1");
    assert_eq!(cell(&s, &items, new, "record09"), "9");
    assert_eq!(cell(&s, &items, new, "name_text"), "Big Axe");
    assert_eq!(s.rows_of(&items).unwrap()[new].fields, copy);
    assert!(s.undo().unwrap());
    assert_eq!(s.view(&items, 0, 1, "", None, None).unwrap().count, count);
}

#[test]
fn a_kept_skill_and_monster_take_the_next_id() {
    let skills = at("skills");
    let (mut s, ..) = open("Skill.SData", &skill_file());
    let kept = s.template(&skills, 0, false).unwrap();
    let copied = s.create_row(&skills, None, None, Some(0), "Wave").unwrap();
    let copy = s.rows_of(&skills).unwrap()[copied].fields.clone();
    s.undo().unwrap();
    let made = s
        .create_kept(&skills, None, None, &kept, false, "Wave")
        .unwrap();
    // The same row as a copy makes, its 15 levels and their ids included.
    assert_eq!(made, copied);
    assert_eq!(s.rows_of(&skills).unwrap()[made].fields, copy);

    let monsters = at("monsters");
    let (mut m, ..) = open("Monster.SData", &monster_file());
    let kept_monster = m.template(&monsters, 0, false).unwrap();
    let len = m.rows_of(&monsters).unwrap().len();
    let new = m
        .create_kept(&monsters, None, None, &kept_monster, false, "Wolf")
        .unwrap();
    assert_eq!(new, len);
}

#[test]
fn a_template_of_another_table_type_or_episode_or_a_broken_one_is_refused() {
    let (items, skills) = (at("items"), at("skills"));
    let (mut s, ..) = open("Item.SData", &item_file());
    let (skill, ..) = open("Skill.SData", &skill_file());
    let axe = s.template(&items, 1, false).unwrap();
    let broken = Template {
        bytes: "AAAA".into(),
        ..axe.clone()
    };
    let of_skill = skill.template(&skills, 0, false).unwrap();
    for (kept, like, older, why) in [
        (&of_skill, 1, false, "of another table"),
        (&axe, 1, true, "of another table"),
        (&axe, 3, false, "an item of type 1, not 3"),
        (&broken, 1, false, "cannot be read"),
    ] {
        let e = s.create_kept(&items, Some(like << 8), None, kept, older, "New");
        let e = e.unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
    assert!(!s.can_undo());
    assert!(s.template(&items, 99, false).is_err());
}
