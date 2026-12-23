//! A transformation weapon table's own row on the stage: the model a transformed character's weapon of the row's type
//! is drawn with, for either faction (the client of 2026, 0x140074E50 and 0x14014D2E0).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use studio_formats::tables::Step;
use studio_formats::tables::session::FieldEdit;

use super::tests::{Opened, item_mesh, list};
use super::{SkinLook, looked_at, target};

const WEAPONS: &str = r"BinarySData\DBTransformWeaponModelData.SData";

/// `BinarySData\DBTransformWeaponModelData.SData`: a table of whole numbers under the game's own column names.
fn weapons(records: &[[i64; 3]]) -> Vec<u8> {
    let columns = ["type", "weapon", "weapon1"];
    let mut out = vec![0; 0x80];
    out.extend((columns.len() as u32).to_le_bytes());
    for name in columns {
        out.push(name.len() as u8);
        out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    }
    out.extend((records.len() as u32).to_le_bytes());
    out.extend(records.iter().flatten().flat_map(|v| v.to_le_bytes()));
    out
}

fn client(records: &[[i64; 3]]) -> (Opened, u64) {
    // The small client has the sword's mesh; record 0's is added.
    let other = (r"Item\3DO\other.3DO", item_mesh());
    let o = Opened::with(None, vec![(WEAPONS, weapons(records)), other]);
    let table = o.table(WEAPONS);
    (o, table)
}

/// Every mesh drawn, by its file name.
fn meshes(t: &super::ClientTarget) -> Vec<&str> {
    (t.parts.iter())
        .map(|p| p.mesh.rsplit('\\').next().unwrap_or_default())
        .collect()
}

const FURY: SkinLook = SkinLook {
    model: None,
    fury: Some(true),
};

#[test]
fn a_row_draws_its_types_record_for_the_alliance_and_for_the_union_when_asked() {
    // Type 1 is `Item\01.ITM`: record 0 `other.3DO`, record 1 the sword.
    let (o, table) = client(&[[1, 0, 1]]);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!((t.kind, t.worn), ("held", false));
    assert_eq!(meshes(&t), ["other.3DO"]);
    let t = looked_at(&o.state, table, &list("records"), 0, &[], None, FURY).unwrap();
    assert_eq!(meshes(&t), ["sword.3DO"]);
}

#[test]
fn a_number_typed_and_not_applied_is_drawn_as_typed() {
    let (o, table) = client(&[[1, 0, 1]]);
    let typed = FieldEdit {
        path: vec![Step::Field("weapon".to_owned())],
        text: "1".to_owned(),
    };
    let t = target(&o.state, table, &list("records"), 0, &[typed], None).unwrap();
    assert_eq!(meshes(&t), ["sword.3DO"]);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), ["other.3DO"]);
}

#[test]
fn a_number_past_the_types_list_draws_nothing_and_says_why() {
    let (o, table) = client(&[[1, 7, 1]]);
    let e = target(&o.state, table, &list("records"), 0, &[], None).unwrap_err();
    assert!(e.message.contains(r"Item\01.ITM"), "{}", e.message);
    assert!(e.message.contains("draws nothing"), "{}", e.message);
}

#[test]
fn each_faction_is_drawn_or_refused_by_its_own_number() {
    // The Union of Fury's number is past the list: the Alliance's still draws.
    let (o, table) = client(&[[1, 1, 9]]);
    let t = target(&o.state, table, &list("records"), 0, &[], None).unwrap();
    assert_eq!(meshes(&t), ["sword.3DO"]);
    let e = looked_at(&o.state, table, &list("records"), 0, &[], None, FURY).unwrap_err();
    assert!(e.message.contains("draws nothing"), "{}", e.message);
}

#[test]
fn a_shields_type_is_asked_for_like_a_weapons() {
    // The small client has no list for shields: the row is taken to that list, and refused there.
    let (o, table) = client(&[[19, 0, 0], [34, 0, 0]]);
    for (row, path) in [(0, r"Item\19.ITM"), (1, r"Item\34.ITM")] {
        let e = target(&o.state, table, &list("records"), row, &[], None).unwrap_err();
        assert!(e.message.contains(path), "{}", e.message);
        assert!(!e.message.contains("no weapon reaches"), "{}", e.message);
    }
}

#[test]
fn a_type_the_game_never_asks_for_is_refused_in_words() {
    // 45 is a weapon type whose base type is 1: the game asks for row 1, never for 45. 16 is a helmet.
    let (o, table) = client(&[[45, 0, 1], [16, 0, 1]]);
    for row in 0..2 {
        let e = target(&o.state, table, &list("records"), row, &[], None).unwrap_err();
        assert!(
            e.message.contains("no weapon reaches the row of type"),
            "{}",
            e.message
        );
    }
    let e = target(&o.state, table, &list("records"), 5, &[], None).unwrap_err();
    assert!(
        e.message
            .contains("the transformation weapon table has no row 5"),
        "{}",
        e.message
    );
}
