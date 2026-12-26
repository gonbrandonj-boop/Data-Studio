//! The number a new row gets by itself, and one chosen (numbers.rs). Built in memory.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::create_tests::{item_file, open};
use crate::sdata::envelope;
use crate::sdata::set_item::{PARTS, SetItemFile, SetRecord};
use crate::tables::legacy_layout::{self, LAYOUT};
use crate::tables::text::CodePage;
use crate::tables::{NextNumber, Session, Step};

fn f(name: &str) -> Step {
    Step::Field(name.to_owned())
}

fn cell(s: &Session, list: &[Step], row: usize, key: &str) -> String {
    let v = s.view(list, 0, 1000, "", None, None).unwrap();
    let at = v.columns.iter().position(|c| c.key == key).unwrap();
    v.rows[row].cells[at].text.clone()
}

/// What a new row at `index` is told to get.
fn next(s: &Session, list: &[Step], index: Option<usize>) -> NextNumber {
    s.next_number(list, index, None).unwrap()
}

#[test]
fn two_new_items_one_after_the_other_undo_and_a_copy_each_get_their_own_number() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let list = [f("items")];
    let like = Some(1 << 8);
    let made = |s: &mut Session| {
        let at = s.create_row(&list, like, None, None, "New").unwrap();
        cell(s, &list, at, "key")
    };
    let first = made(&mut s);
    assert_ne!(first, made(&mut s), "over the rows that are not saved yet");
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(made(&mut s), first, "an undone row's number is free again");
    let copy = s.insert_row(&list, None, Some(0)).unwrap();
    let keys: Vec<_> = (0..s.view(&list, 0, 1000, "", None, None).unwrap().count)
        .map(|row| cell(&s, &list, row, "key"))
        .collect();
    assert_eq!(
        keys.iter().filter(|k| **k == keys[copy]).count(),
        1,
        "{keys:?}"
    );
}

#[test]
fn a_number_given_by_itself_takes_the_next_one_when_it_is_taken_meanwhile() {
    let (mut s, ..) = open("Item.SData", &item_file());
    let list = [f("items")];
    let like = Some(1 << 8);
    let shown = s.new_row_plan(&list, like).unwrap().id;
    s.create_row(&list, like, Some(shown), None, "Other")
        .unwrap();
    let at = s.create_row(&list, like, None, None, "Mine").unwrap();
    assert_ne!(cell(&s, &list, at, "key"), shown.to_string());
    let why = s
        .create_row(&list, like, Some(shown), None, "Mine")
        .unwrap_err();
    assert!(why.to_string().contains("exists already"), "{why}");
}

fn set(id: u16) -> SetRecord {
    SetRecord {
        id,
        name: format!("Set {id}\0").into_bytes(),
        members: [[0; 2]; PARTS],
        bonuses: Default::default(),
    }
}

fn sets(ids: &[u16]) -> Session {
    let file = SetItemFile {
        sets: ids.iter().copied().map(set).collect(),
    };
    open(
        "SetItem.SData",
        &envelope::seal(&file.write().unwrap()).unwrap(),
    )
    .0
}

#[test]
fn a_new_set_takes_the_next_free_id_or_the_one_chosen() {
    let mut s = sets(&[4, 9]);
    let list = [f("sets")];
    let next = s.next_number(&list, None, None).unwrap();
    assert_eq!(
        (next.id.as_str(), next.least, next.most, next.field),
        ("10", 1, 65535, "id")
    );
    let taken: Vec<_> = next.taken.iter().map(|t| (t.key.as_str(), t.row)).collect();
    assert_eq!(taken, [("4", 0), ("9", 1)]);
    assert_eq!(next.taken[1].name.as_deref(), Some("Set 9"));

    let why = s.insert_number(&list, None, None, "9").unwrap_err();
    assert!(why.to_string().contains("id 9 is taken by Set 9"), "{why}");
    assert!(s.insert_number(&list, None, None, "0").is_err());
    assert!(s.insert_number(&list, None, None, "70000").is_err());
    assert_eq!(s.view(&list, 0, 9, "", None, None).unwrap().count, 2);

    let at = s.insert_number(&list, Some(1), None, "7").unwrap();
    assert_eq!((at, cell(&s, &list, 1, "id").as_str()), (1, "7"));
    assert_eq!(s.next_number(&list, None, None).unwrap().id, "10");
}

#[test]
fn past_the_highest_number_the_first_gap_is_the_next_free_one() {
    let mut s = sets(&[1, 2, 65535]);
    let list = [f("sets")];
    assert_eq!(s.next_number(&list, None, None).unwrap().id, "3");
    let at = s.insert_row(&list, None, None).unwrap();
    assert_eq!(cell(&s, &list, at, "id"), "3");
}

#[test]
fn a_list_whose_rows_have_no_number_of_their_own_has_none_to_choose() {
    let (mut s, ..) = open("Item.SData", &item_file());
    assert!(s.next_number(&[f("nothing")], None, None).is_err());
    assert!(s.insert_number(&[f("nothing")], None, None, "1").is_err());
}

#[test]
fn a_code_counts_on_from_the_one_before_it_or_says_why_not() {
    let next = |code: &str| {
        let (s, list) = with(b"CASH", "products", "code", &[code]);
        let n = next(&s, &list, None);
        assert!(n.code && n.field == "code" && n.most == 21);
        n.why
            .map_or(n.id, |why| why.split(':').next().unwrap().to_owned())
    };
    assert_eq!(next("GA0099"), "GA0100");
    assert_eq!(next("9"), "10");
    assert_eq!(
        next("GA"),
        "The code before it, GA, has no number at its end"
    );
    let high = "A18446744073709551615";
    assert!(next(high).ends_with("is too high to count on"));
    assert!(next("ABCDEFGHIJKLMNOPQRST9").ends_with("is longer than 21 letters"));
    assert!(next("").starts_with("There is no code before it"));
}

#[test]
fn a_code_is_chosen_when_it_is_free_and_fits() {
    let (mut s, list) = with(b"CASH", "products", "code", &["GA1"]);
    for wrong in ["ga1", "", "ABCDEFGHIJKLMNOPQRSTUV"] {
        assert!(
            s.insert_number(&list, None, None, wrong).is_err(),
            "{wrong}"
        );
    }
    let at = s.insert_number(&list, None, None, "Sword set").unwrap();
    assert_eq!(cell(&s, &list, at, "code"), "Sword set");
    let at = s.insert_row(&list, None, None).unwrap();
    let why = s.without_code(&list, at).unwrap();
    assert_eq!(
        why,
        "The code before it, Sword set, has no number at its end: type its code"
    );
    assert_eq!(s.without_code(&list, 0), None);
}

#[test]
fn a_place_is_shown_and_not_chosen() {
    let mut s = empty(b"NPCQ");
    let (npcs, quests) = ([f("npcs")], [f("quests")]);
    for _ in 0..2 {
        s.insert_like(&npcs, None, Some(1 << 16), &[]).unwrap();
        s.insert_row(&quests, None, None).unwrap();
    }
    let npc = s.next_number(&npcs, None, Some(1 << 16)).unwrap();
    assert_eq!(
        (npc.id.as_str(), npc.within.as_str(), npc.place),
        ("3", "type 1", true)
    );
    assert_eq!(s.next_number(&npcs, None, Some(2 << 16)).unwrap().id, "1");
    let quest = next(&s, &quests, None);
    assert_eq!(
        (quest.id.as_str(), quest.field, quest.place),
        ("3", "id", true)
    );
    assert!(s.insert_number(&quests, None, None, "9").is_err());
    assert!(s.insert_number(&npcs, None, Some(1 << 16), "3").is_err());
    assert!(s.view(&npcs, 0, 0, "", None, None).unwrap().numbered);
}

fn empty(schema: &[u8; 4]) -> Session {
    let layouts = legacy_layout::store().unwrap();
    Session::new_empty(*schema, LAYOUT, &layouts, CodePage::default()).unwrap()
}

/// Rows of `list` with the cells `fields`, put in as a file of them has them.
fn with(schema: &[u8; 4], list: &str, field: &str, values: &[&str]) -> (Session, [Step; 1]) {
    let (mut s, list) = (empty(schema), [f(list)]);
    for value in values {
        let at = s.insert_row(&list, None, None).unwrap();
        let path = [list[0].clone(), Step::Index(at), f(field)];
        s.set(&path, value).unwrap();
    }
    (s, list)
}

fn key(group: u64, bits: u32, id: u64) -> String {
    (group << bits | id).to_string()
}

#[test]
fn an_items_quests_are_keyed_by_a_type_and_an_id_to_255() {
    let keys = [key(30, 8, 255), key(44, 8, 2)];
    let (mut s, list) = with(b"NPCQ", "item_links", "key", &[&keys[0], &keys[1]]);
    let at = s.insert_row(&list, Some(1), None).unwrap();
    assert_eq!(
        cell(&s, &list, at, "key"),
        key(30, 8, 1),
        "no item has id 0"
    );
    let at = s.insert_row(&list, None, None).unwrap();
    assert_eq!(cell(&s, &list, at, "key"), key(44, 8, 3));
}

#[test]
fn a_kill_level_is_added_at_the_end_and_its_slot_is_its_place() {
    let mut s = empty(b"KILL");
    let list = [f("countries"), Step::Index(0), f("levels")];
    let first = s.view(&list, 0, 1, "", None, None).unwrap().count;
    for at in first..first + 3 {
        assert_eq!(s.insert_row(&list, None, None).unwrap(), at);
        assert_eq!(cell(&s, &list, at, "slot"), at.to_string());
    }
    assert!(s.insert_row(&list, Some(first), None).is_err());
    let copy = s.insert_row(&list, None, Some(first)).unwrap();
    assert_eq!(cell(&s, &list, copy, "slot"), copy.to_string());
}

#[test]
fn a_weapon_of_a_transformation_is_of_an_item_type_to_255() {
    let (s, list) = with(b"TRWP", "records", "type", &["255"]);
    assert_eq!(next(&s, &list, None).most, 255);
}

#[test]
fn a_code_no_longer_fits_or_counts_no_further_is_left_empty() {
    for code in ["ABCDEFGHIJKLMNOPQRST9", "A99999999999999999999"] {
        let (mut s, list) = with(b"CASH", "products", "code", &[code]);
        let at = s.insert_row(&list, None, None).unwrap();
        assert_eq!(cell(&s, &list, at, "code"), "", "{code}");
    }
}

#[test]
fn a_code_that_differs_only_in_its_case_is_taken() {
    let (mut s, list) = with(b"CASH", "products", "code", &["pkg2", "PKG1"]);
    let at = s.insert_row(&list, None, None).unwrap();
    assert_eq!(
        cell(&s, &list, at, "code"),
        "PKG3",
        "the portal reads both as one"
    );
}

#[test]
fn an_undone_row_comes_back_with_its_number_and_a_row_made_instead_takes_it() {
    let mut s = sets(&[4]);
    let list = [f("sets")];
    let at = s.insert_row(&list, None, None).unwrap();
    assert!(s.undo().unwrap() && s.redo().unwrap());
    assert_eq!(cell(&s, &list, at, "id"), "5");
    assert!(s.undo().unwrap());
    s.insert_row(&list, None, None).unwrap();
    assert!(
        !s.redo().unwrap(),
        "the first one can not come back beside it"
    );
}

#[test]
fn records_pasted_over_rows_leave_a_kill_level_its_slot() {
    let over = |top| crate::tables::session::RecordTarget::Over {
        spans: vec![crate::tables::session::Span { top, rows: 1 }],
    };
    let mut s = empty(b"KILL");
    let list = [f("countries"), Step::Index(0), f("levels")];
    let at = s.insert_row(&list, None, None).unwrap();
    s.paste_records(&list, "", &[], None, "slot\n77\n", &over(at))
        .unwrap();
    assert_eq!(cell(&s, &list, at, "slot"), at.to_string());
}

#[test]
fn the_first_quest_link_is_of_an_item_type_and_it_is_said_how_to_have_another() {
    let (mut s, list) = with(b"NPCQ", "item_links", "key", &[]);
    let first = next(&s, &list, None);
    assert_eq!((first.within.as_str(), first.id.as_str()), ("type 1", "1"));
    assert_eq!(
        first.why.as_deref(),
        Some("For an item of another type, type its key in the new row: type × 256 + Type ID")
    );
    let at = s.insert_row(&list, None, None).unwrap();
    s.set(
        &[list[0].clone(), Step::Index(at), f("key")],
        &key(44, 8, 7),
    )
    .unwrap();
    assert_eq!(next(&s, &list, None).within, "type 44");
}

#[test]
fn codes_that_differ_only_in_capitals_are_told_when_the_file_is_checked() {
    let (s, _) = with(b"CASH", "products", "code", &["pkg1", "PKG1", "PKG1", "x"]);
    let told: Vec<_> = s.validate().into_iter().map(|i| i.message).collect();
    let about: Vec<_> = told.iter().filter(|m| m.contains("code ")).collect();
    assert_eq!(
        about,
        [
            "products: code PKG1 (row 1) and pkg1 (row 0) differ only in capitals; the portal reads both as one",
            "products: code PKG1 is used by rows 1 and 2; the client only finds row 1",
        ]
    );
}

#[test]
fn a_pasted_code_that_is_taken_gets_the_next_one_or_none_and_it_is_said() {
    let new = crate::tables::session::RecordTarget::New { at: None };
    let pasted = |codes: &[&str]| {
        let (mut s, list) = with(b"CASH", "products", "code", codes);
        s.paste_records(&list, "", &[], None, &format!("code\n{}\n", codes[0]), &new)
            .unwrap();
        (cell(&s, &list, codes.len(), "code"), s.note.unwrap())
    };
    let (code, note) = pasted(&["GA1"]);
    assert_eq!(code, "GA2");
    assert_eq!(note, "code GA1 is taken: it got the next free one");
    let (code, note) = pasted(&["GA"]);
    assert_eq!(code, "");
    assert_eq!(
        note,
        "code GA is taken. The code before it, GA, has no number at its end: type its code"
    );
}

/// Episode 8's item mall with a product of each goods id of `ids`, and the messages of its check.
fn mall(ids: &[&str]) -> (Session, [Step; 1], Vec<String>) {
    let (mut s, list) = with(b"CASH", "products", "unknown08", ids);
    for row in 0..ids.len() {
        let path = [list[0].clone(), Step::Index(row), f("code")];
        s.set(&path, &format!("P{row}")).unwrap();
    }
    assert!(s.validate().is_empty(), "no other item mall is asked");
    s.rules = crate::tables::ep8_checks::rules(b"CASH");
    let told = s.validate().into_iter().map(|i| i.message).collect();
    (s, list, told)
}

#[test]
fn episode_8s_item_mall_says_which_products_it_does_not_show() {
    assert!(mall(&["1", "3", "2"]).2.is_empty());
    // Product 2 was removed: the last one's number is past the count.
    let (_, _, told) = mall(&["1", "3", "4"]);
    assert_eq!(
        told,
        [
            "Product P2 (row 2) has the goods id 4 and is not shown: the item mall has 3 products and shows only the \
             ids 1 to 3. Give it a free one: 2"
        ]
    );
    let (_, _, told) = mall(&["1", "0", "1", "4"]);
    assert_eq!(told.len(), 2, "{told:?}");
    assert!(told[0].contains("P0 (row 0)") && told[0].contains("P2 (row 2) has it too"));
    assert!(told[1].contains("P1 (row 1) has the goods id 0") && told[1].ends_with("one: 2, 3"));
}

#[test]
fn a_new_product_of_episode_8s_item_mall_gets_a_goods_id_it_shows() {
    let new = crate::tables::session::RecordTarget::New { at: None };
    for (ids, wanted) in [
        (&["1", "2"][..], "3"),
        (&["1", "3"], "2"),
        (&["1", "9"], "2"),
        (&[], "1"),
    ] {
        let (mut s, list, _) = mall(ids);
        let at = s.insert_row(&list, None, None).unwrap();
        assert_eq!(cell(&s, &list, at, "unknown08"), wanted, "{ids:?}");
        s.undo().unwrap();
        if !ids.is_empty() {
            let copy = s.insert_row(&list, None, Some(0)).unwrap();
            assert_eq!(cell(&s, &list, copy, "unknown08"), wanted, "{ids:?}");
            s.undo().unwrap();
            // Pasted: a number another product has is not taken over, a free one is.
            s.paste_records(&list, "", &[], None, "code\tunknown08\nX1\t1\n", &new)
                .unwrap();
            assert_eq!(cell(&s, &list, ids.len(), "unknown08"), wanted, "{ids:?}");
            s.paste_records(&list, "", &[], None, "code\tunknown08\nX2\t5\n", &new)
                .unwrap();
            assert_eq!(cell(&s, &list, ids.len() + 1, "unknown08"), "5", "{ids:?}");
        }
    }
    let (mut s, list) = with(b"CASH", "products", "code", &["A1"]);
    let at = s.insert_row(&list, None, None).unwrap();
    assert_eq!(cell(&s, &list, at, "unknown08"), "0", "any other item mall");
}

#[test]
fn a_blessing_level_that_needs_nothing_is_told_in_episode_8_only() {
    let mut s = empty(b"KILL");
    for side in 0..2 {
        let list = [f("countries"), Step::Index(side), f("levels")];
        for amount in ["0", "5", "0", "9"] {
            let at = s.insert_row(&list, None, None).unwrap();
            let path = [&list[..], &[Step::Index(at), f("bless_value")]].concat();
            s.set(&path, amount).unwrap();
        }
    }
    assert!(s.validate().is_empty());
    s.rules = crate::tables::ep8_checks::rules(b"KILL");
    let told = s.validate();
    assert!(told.iter().all(|i| i.severity == "warning"));
    let told: Vec<_> = told.into_iter().map(|i| i.message).collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(
        told[0],
        "Light, level 2: the blessing needed is 0, and the game stops reading there, so this level and later ones of \
         both sides are lost. Give it the amount it needs"
    );
}

#[test]
fn a_file_of_episode_8_takes_its_checks_by_where_it_is() {
    let body = 0u32.to_le_bytes();
    let (_, format, _) = open("KillStatus.SData", &body);
    for (path, ep8) in [
        (r"data\BinarySData\KillStatus.SData", true),
        ("data/binarysdata/KillStatus.SData", true),
        (r"data\Character\KillStatus.SData", false),
        ("KillStatus.SData", false),
    ] {
        let mut s = empty(b"KILL");
        crate::tables::ep8_checks::of_file(&mut s, Some(format), path);
        assert_eq!(s.rules.unwrap().semantic.is_some(), ep8, "{path}");
    }
    let mut s = empty(b"CASH");
    crate::tables::ep8_checks::of_file(&mut s, None, "DBItemSellData.SData");
    assert!(s.rules.unwrap().semantic.is_some());
    let mut s = empty(b"SETI");
    crate::tables::ep8_checks::of_file(&mut s, None, "DBSetItemData.SData");
    assert!(s.rules.is_some(), "a table without a check keeps its rules");
}

/// A set's bonus is a switch and a text. The file keeps no text of a place that is off, and the client reads the
/// texts "0" and "0.0" as no bonus: neither can be saved, and each refusal says which switch, which text, and what to do.
#[test]
fn a_bonus_whose_switch_and_text_disagree_is_refused_in_words_of_the_switch() {
    let mut record = set(4);
    record.bonuses[1] = b"STR +5\0".to_vec();
    let file = SetItemFile { sets: vec![record] };
    let bytes = envelope::seal(&file.write().unwrap()).unwrap();
    let (mut s, format, layouts) = open("SetItem.SData", &bytes);
    let saved = |s: &Session| {
        let doc = crate::tables::TableDocument::decode(&s.save_bytes(&layouts).unwrap(), &layouts);
        format.write(&doc.unwrap(), &bytes, &layouts, &mut Vec::new())
    };
    assert_eq!(saved(&s).unwrap(), bytes, "untouched, it saves as it was");
    let bonus = |field: &str| {
        let at = [f("sets"), Step::Index(0), f("bonuses"), Step::Index(1)];
        [&at[..], &[f(field)]].concat()
    };
    s.set(&bonus("present"), "false").unwrap();
    let why = saved(&s).unwrap_err().to_string();
    assert!(
        why.contains(
            "set row 0, bonus 2: it is switched off (present), but it has the text \"STR +5\""
        ) && why.contains("switch the bonus on, or empty its text. Nothing was saved"),
        "{why}"
    );
    s.set(&bonus("text"), "").unwrap();
    saved(&s).unwrap();

    s.set(&bonus("present"), "true").unwrap();
    s.set(&bonus("text"), "0").unwrap();
    let why = saved(&s).unwrap_err().to_string();
    assert!(
        why.contains("set row 0, bonus 2: it is switched on (present), but its text is \"0\"")
            && why.contains("type the bonus's text, or switch it off. Nothing was saved"),
        "{why}"
    );
    s.set(&bonus("text"), "DEX +5").unwrap();
    saved(&s).unwrap();
}
